//! Animaciones al ritmo del monitor en Linux con X11.
//!
//! Sin esto se quedan en 60 FPS o menos por tres motivos independientes:
//! 1. GTK espera a que el escritorio confirme cada fotograma antes de dibujar otro.
//! 2. GTK, si no espera, dibuja como mucho a 60 FPS.
//! 3. WebKit pide el ritmo del monitor al kernel. Con el driver de Nvidia en X11 no lo
//!    encuentra, y usa un reloj fijo de 60. Aquí se le da uno con el ritmo real.

use std::{
    ffi::{CStr, c_char, c_int, c_long, c_void},
    sync::{
        LazyLock,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

use gtk::{
    cairo, gdk,
    glib::{
        self,
        translate::{ToGlibPtr, from_glib_full, from_glib_none},
    },
    prelude::*,
};
use tao::{platform::unix::WindowExtUnix, window::Window};
use webkit2gtk::WebViewExt;
use webkit2gtk_sys as webkit;
use wry::WebViewExtUnix;

/// En Wayland no hace nada: ahí GTK y WebKit ya siguen al monitor.
pub fn window(window: &Window) {
    let window = window.gtk_window();
    window.realize();
    let Some(window) = window
        .window()
        .and_then(|w| w.downcast::<gdkx11::X11Window>().ok())
    else {
        return;
    };
    window.set_frame_sync_enabled(false);
    let window: &gdk::Window = window.upcast_ref();
    // SAFETY: la función tiene la firma que pide GDK y vive todo el programa.
    unsafe { gdk::ffi::gdk_window_set_invalidate_handler(window.to_glib_none().0, Some(paint_now)) }
}

/// GDK avisa de que hay algo que pintar: se pinta enseguida, sin su reloj de 60.
/// WebKit no manda otro fotograma hasta que se pinta este, así que no se acumulan.
unsafe extern "C" fn paint_now(
    window: *mut gdk::ffi::GdkWindow,
    _: *mut cairo::ffi::cairo_region_t,
) {
    static PENDING: AtomicBool = AtomicBool::new(false);
    if PENDING.swap(true, Relaxed) {
        return;
    }
    // SAFETY: GDK pasa una ventana viva; la referencia la conserva hasta pintar.
    let window: gdk::Window = unsafe { from_glib_none(window) };
    glib::idle_add_local_full(glib::Priority::HIGH, move || {
        PENDING.store(false, Relaxed);
        if !window.is_destroyed() {
            // SAFETY: la ventana sigue viva y este es el hilo de GTK.
            unsafe { gdk::ffi::gdk_window_process_updates(window.to_glib_none().0, 1) };
        }
        glib::ControlFlow::Break
    });
}

/// Quita la preferencia de WebKit por quedarse cerca de 60 en monitores más rápidos.
pub fn webview(webview: &wry::WebView) {
    let Some(settings) = WebViewExt::settings(&webview.webview()) else {
        return;
    };
    // SAFETY: la lista es nuestra hasta soltarla y sus elementos viven con ella.
    unsafe {
        let features = webkit::webkit_settings_get_all_features();
        for i in 0..webkit::webkit_feature_list_get_length(features) {
            let feature = webkit::webkit_feature_list_get(features, i);
            let name = CStr::from_ptr(webkit::webkit_feature_get_identifier(feature));
            if name
                .to_bytes()
                .starts_with(b"PreferPageRenderingUpdatesNear60FPS")
            {
                webkit::webkit_settings_set_feature_enabled(settings.to_glib_none().0, feature, 0);
            }
        }
        webkit::webkit_feature_list_unref(features);
    }
}

// ---------- Reloj del monitor para WebKit ----------
//
// WebKit (DisplayVBlankMonitorDRM.cpp) busca el monitor con estas funciones de libdrm.
// Al estar también en el programa, el enlazador usa estas, que llaman a las originales
// y solo cambian la respuesta si el driver es el de Nvidia y no dice qué monitor usa.

/// Primeros campos de `drmModeConnector`; el resto no se toca.
#[repr(C)]
pub struct Connector {
    id: u32,
    encoder: u32,
    kind: u32,
    kind_id: u32,
    connection: c_int,
}

#[repr(C)]
pub struct Encoder {
    id: u32,
    kind: u32,
    crtc: u32,
    possible_crtcs: u32,
    possible_clones: u32,
}

/// Primeros campos de `drmModeRes`.
#[repr(C)]
struct Resources {
    framebuffers_count: c_int,
    framebuffers: *mut u32,
    crtcs_count: c_int,
    crtcs: *mut u32,
}

/// Primeros campos de `drmVersion`.
#[repr(C)]
struct Version {
    numbers: [c_int; 3],
    name_length: c_int,
    name: *const c_char,
}

#[repr(C)]
pub struct VBlank {
    kind: u32,
    sequence: u32,
    signal: c_long,
    reserved: c_long,
}

const CONNECTED: c_int = 1;
/// Identificadores propios, lejos de los que usa el kernel.
const OURS: u32 = 0x4643_0000;
const MONITORS: usize = 4;

/// Hercios de cada monitor simulado; 0 si no se simula.
static RATES: [AtomicU32; MONITORS] = [const { AtomicU32::new(0) }; MONITORS];
static CRTCS: [AtomicU32; MONITORS] = [const { AtomicU32::new(0) }; MONITORS];

/// La función original de libdrm.
macro_rules! original {
    ($name:literal as $kind:ty) => {{
        static FOUND: LazyLock<usize> = LazyLock::new(|| {
            // SAFETY: el nombre acaba en cero.
            unsafe { libc::dlsym(libc::RTLD_NEXT, $name.as_ptr()) as usize }
        });
        assert!(*FOUND != 0, "falta una función de libdrm");
        // SAFETY: es la función de ese nombre, con su firma de libdrm.
        unsafe { std::mem::transmute::<usize, $kind>(*FOUND) }
    }};
}

fn is_nvidia(fd: c_int) -> bool {
    let get = original!(c"drmGetVersion" as unsafe extern "C" fn(c_int) -> *mut Version);
    let free = original!(c"drmFreeVersion" as unsafe extern "C" fn(*mut Version));
    // SAFETY: libdrm devuelve nulo o una versión válida hasta liberarla.
    unsafe {
        let version = get(fd);
        if version.is_null() {
            return false;
        }
        let name = (*version).name;
        let nvidia = !name.is_null() && CStr::from_ptr(name).to_bytes() == b"nvidia-drm";
        free(version);
        nvidia
    }
}

/// Nombre («DP-0») y hercios de un monitor según X11.
fn monitor(index: usize) -> Option<(String, u32)> {
    let display = gdk::Display::default().filter(|d| d.is::<gdkx11::X11Display>())?;
    let index = i32::try_from(index).ok()?;
    let rate = display.monitor(index)?.refresh_rate();
    let screen = display.default_screen();
    // SAFETY: la pantalla vive durante la llamada y el texto pasa a ser nuestro.
    let name: Option<glib::GString> = unsafe {
        from_glib_full(gdk::ffi::gdk_screen_get_monitor_plug_name(
            screen.to_glib_none().0,
            index,
        ))
    };
    Some((name?.into(), (u32::try_from(rate).ok()? + 500) / 1000))
}

/// «DP-0» → («DP», 0)
fn split(name: &str) -> Option<(&str, u32)> {
    let (kind, id) = name.rsplit_once('-')?;
    Some((kind, id.parse().ok()?))
}

/// # Safety
/// Como la de libdrm. WebKit la llama desde el hilo de GTK.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn drmModeGetConnector(fd: c_int, id: u32) -> *mut Connector {
    let real =
        original!(c"drmModeGetConnector" as unsafe extern "C" fn(c_int, u32) -> *mut Connector);
    // SAFETY: mismos argumentos; se comprueba que no sea nulo antes de usarlo.
    let connector = unsafe { real(fd, id) };
    if let Some(connector) = unsafe { connector.as_mut() }
        && connector.connection == CONNECTED
        && connector.encoder == 0
        && gtk::is_initialized_main_thread()
        && is_nvidia(fd)
    {
        impersonate(fd, connector);
    }
    connector
}

/// El conector n.º `i` pasa a llamarse como el monitor n.º `i` de X11. Da igual si es
/// otro: WebKit solo necesita que el nombre exista, y los hercios los pregunta a GTK.
fn impersonate(fd: c_int, connector: &mut Connector) {
    static SEEN: [AtomicU32; MONITORS] = [const { AtomicU32::new(0) }; MONITORS];
    let Some(i) = SEEN.iter().position(|seen| {
        seen.load(Relaxed) == connector.id
            || seen
                .compare_exchange(0, connector.id, Relaxed, Relaxed)
                .is_ok()
    }) else {
        return;
    };
    let Some((name, rate)) = monitor(i) else {
        return;
    };
    let Some((_, number)) = split(&name) else {
        return;
    };
    let get = original!(c"drmModeGetResources" as unsafe extern "C" fn(c_int) -> *mut Resources);
    let free = original!(c"drmModeFreeResources" as unsafe extern "C" fn(*mut Resources));
    // SAFETY: libdrm devuelve nulo o una lista válida hasta liberarla.
    let crtc = unsafe {
        let resources = get(fd);
        if resources.is_null() {
            return;
        }
        let list = &*resources;
        let crtc = (i < list.crtcs_count as usize).then(|| *list.crtcs.add(i));
        free(resources);
        crtc
    };
    let Some(crtc) = crtc.filter(|_| rate > 0) else {
        return;
    };
    CRTCS[i].store(crtc, Relaxed);
    RATES[i].store(rate, Relaxed);
    connector.encoder = OURS + i as u32;
    connector.kind = OURS + i as u32;
    connector.kind_id = number;
}

fn ours(id: u32) -> Option<usize> {
    id.checked_sub(OURS)
        .map(|i| i as usize)
        .filter(|i| *i < MONITORS)
}

/// # Safety
/// Como la de libdrm.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn drmModeGetConnectorTypeName(kind: u32) -> *const c_char {
    // Los tipos de conector de X11 con Nvidia; WebKit compara el texto exacto.
    const KINDS: [&CStr; 6] = [c"DP", c"HDMI", c"DVI-D", c"DVI-I", c"VGA", c"LVDS"];
    if let Some(i) = ours(kind) {
        let name = monitor(i).map(|(name, _)| name).unwrap_or_default();
        let wanted = split(&name).map_or("", |(kind, _)| kind);
        return KINDS
            .iter()
            .find(|k| k.to_bytes() == wanted.as_bytes())
            .map_or(c"".as_ptr(), |k| k.as_ptr());
    }
    let real =
        original!(c"drmModeGetConnectorTypeName" as unsafe extern "C" fn(u32) -> *const c_char);
    // SAFETY: mismos argumentos.
    unsafe { real(kind) }
}

/// # Safety
/// Como la de libdrm: quien llama lo libera con `drmModeFreeEncoder`, que usa `free`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn drmModeGetEncoder(fd: c_int, id: u32) -> *mut Encoder {
    if let Some(i) = ours(id) {
        // SAFETY: memoria propia, a cero, del tamaño justo; se comprueba si es nula.
        unsafe {
            let encoder = libc::calloc(1, size_of::<Encoder>()).cast::<Encoder>();
            if let Some(encoder) = encoder.as_mut() {
                encoder.id = id;
                encoder.crtc = CRTCS[i].load(Relaxed);
            }
            return encoder;
        }
    }
    let real = original!(c"drmModeGetEncoder" as unsafe extern "C" fn(c_int, u32) -> *mut Encoder);
    // SAFETY: mismos argumentos.
    unsafe { real(fd, id) }
}

/// # Safety
/// Como la de libdrm. WebKit la llama en bucle desde un hilo, solo mientras hay animaciones.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn drmWaitVBlank(fd: c_int, request: *mut VBlank) -> c_int {
    // SAFETY: WebKit pasa una petición válida.
    let (kind, count) = unsafe { ((*request).kind, (*request).sequence) };
    let rate = RATES
        .get(crtc_index(kind))
        .map_or(0, |rate| rate.load(Relaxed));
    if rate == 0 {
        let real = original!(c"drmWaitVBlank" as unsafe extern "C" fn(c_int, *mut c_void) -> c_int);
        // SAFETY: mismos argumentos.
        return unsafe { real(fd, request.cast()) };
    }
    if count > 0 {
        std::thread::sleep(until_next(START.elapsed(), rate));
    }
    0
}

static START: LazyLock<Instant> = LazyLock::new(Instant::now);

/// Hasta el siguiente múltiplo del periodo: así los retrasos no se acumulan.
fn until_next(now: Duration, rate: u32) -> Duration {
    let period = 1_000_000_000 / u128::from(rate);
    Duration::from_nanos((period - now.as_nanos() % period) as u64)
}

/// Monitor al que se refiere la petición, según las marcas de libdrm.
fn crtc_index(kind: u32) -> usize {
    const SECONDARY: u32 = 0x2000_0000;
    const HIGH: u32 = 0x3e;
    if kind & SECONDARY != 0 {
        1
    } else {
        ((kind & HIGH) >> 1) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_monitor_names() {
        assert_eq!(split("DP-0"), Some(("DP", 0)));
        assert_eq!(split("DVI-D-1"), Some(("DVI-D", 1)));
        assert_eq!(split("raro"), None);
    }

    #[test]
    fn finds_the_monitor_of_a_request() {
        assert_eq!(crtc_index(1), 0);
        assert_eq!(crtc_index(1 | 0x2000_0000), 1);
        assert_eq!(crtc_index(1 | (3 << 1)), 3);
    }

    #[test]
    fn waits_for_the_next_tick() {
        assert_eq!(until_next(Duration::ZERO, 100), Duration::from_millis(10));
        assert_eq!(
            until_next(Duration::from_millis(37), 100),
            Duration::from_millis(3)
        );
    }
}
