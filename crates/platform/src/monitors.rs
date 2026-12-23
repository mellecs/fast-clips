#[derive(Debug, Clone, PartialEq)]
pub struct Monitor {
    pub name: String,
    pub x: i16,
    pub y: i16,
    /// Tamaño dentro del escritorio.
    pub width: u16,
    pub height: u16,
    /// Tamaño al que se ve. Difiere del anterior cuando el driver escala, p. ej.
    /// un juego a 1440x1080 estirado a 1920x1080.
    pub output_width: u16,
    pub output_height: u16,
    pub hz: f64,
    pub primary: bool,
    /// HMONITOR.
    #[cfg(windows)]
    pub handle: isize,
    /// Tarjeta a la que está conectada y número de salida dentro de ella.
    #[cfg(windows)]
    pub adapter: u32,
    #[cfg(windows)]
    pub output: u32,
}

#[cfg(target_os = "linux")]
pub fn list() -> anyhow::Result<Vec<Monitor>> {
    use x11rb::{
        connection::Connection,
        protocol::randr::{ConnectionExt as _, Rotation},
    };

    let (conn, screen) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen].root;
    let resources = conn.randr_get_screen_resources_current(root)?.reply()?;
    let primary = conn.randr_get_output_primary(root)?.reply()?.output;

    let mut monitors = Vec::new();
    for &output in &resources.outputs {
        let info = conn
            .randr_get_output_info(output, resources.config_timestamp)?
            .reply()?;
        if info.crtc == 0 {
            continue; // Salida sin pantalla activa.
        }
        let crtc = conn
            .randr_get_crtc_info(info.crtc, resources.config_timestamp)?
            .reply()?;
        let mode = resources.modes.iter().find(|m| m.id == crtc.mode);
        let hz = mode.map_or(0.0, |m| {
            f64::from(m.dot_clock) / (f64::from(m.htotal) * f64::from(m.vtotal)).max(1.0)
        });
        let (mut output_width, mut output_height) =
            mode.map_or((crtc.width, crtc.height), |m| (m.width, m.height));
        if crtc
            .rotation
            .intersects(Rotation::ROTATE90 | Rotation::ROTATE270)
        {
            std::mem::swap(&mut output_width, &mut output_height);
        }
        monitors.push(Monitor {
            name: String::from_utf8_lossy(&info.name).into_owned(),
            x: crtc.x,
            y: crtc.y,
            width: crtc.width,
            height: crtc.height,
            output_width,
            output_height,
            hz,
            primary: output == primary,
        });
    }
    if monitors.is_empty() {
        // Algunas máquinas virtuales no anuncian pantallas: se usa el escritorio entero.
        let screen = &conn.setup().roots[screen];
        let (width, height) = (screen.width_in_pixels, screen.height_in_pixels);
        monitors.push(Monitor {
            name: "escritorio".into(),
            x: 0,
            y: 0,
            width,
            height,
            output_width: width,
            output_height: height,
            hz: 0.0,
            primary: true,
        });
    }
    Ok(monitors)
}

#[cfg(windows)]
pub fn list() -> anyhow::Result<Vec<Monitor>> {
    use windows::{
        Win32::Graphics::{
            Dxgi::{CreateDXGIFactory1, IDXGIFactory1},
            Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW},
        },
        core::PCWSTR,
    };

    let mut monitors = Vec::new();
    // SAFETY: las estructuras viven durante las llamadas y el nombre acaba en cero.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        for adapter in 0.. {
            let Ok(card) = factory.EnumAdapters1(adapter) else {
                break;
            };
            for output in 0.. {
                let Ok(screen) = card.EnumOutputs(output) else {
                    break;
                };
                let info = screen.GetDesc()?;
                let mut mode = DEVMODEW {
                    dmSize: size_of::<DEVMODEW>() as u16,
                    ..Default::default()
                };
                // Da el tamaño real, sin la escala de Windows.
                let name = PCWSTR(info.DeviceName.as_ptr());
                if !info.AttachedToDesktop.as_bool()
                    || !EnumDisplaySettingsW(name, ENUM_CURRENT_SETTINGS, &mut mode).as_bool()
                {
                    continue;
                }
                let position = mode.Anonymous1.Anonymous2.dmPosition;
                let (width, height) = (mode.dmPelsWidth as u16, mode.dmPelsHeight as u16);
                monitors.push(Monitor {
                    name: name.to_string()?.trim_start_matches(r"\\.\").to_owned(),
                    x: position.x as i16,
                    y: position.y as i16,
                    width,
                    height,
                    output_width: width,
                    output_height: height,
                    hz: mode.dmDisplayFrequency.into(),
                    // La principal es siempre el origen del escritorio.
                    primary: (position.x, position.y) == (0, 0),
                    handle: info.Monitor.0 as isize,
                    adapter,
                    output,
                });
            }
        }
    }
    Ok(monitors)
}

/// La pantalla pedida por nombre o, sin nombre, la principal.
pub fn select(name: Option<&str>) -> anyhow::Result<Monitor> {
    let mut all = list()?;
    let found = match name {
        Some(name) => all.iter().position(|m| m.name == name),
        None => all
            .iter()
            .position(|m| m.primary)
            .or((!all.is_empty()).then_some(0)),
    };
    match (found, name) {
        (Some(i), _) => Ok(all.swap_remove(i)),
        (None, Some(name)) => {
            let names: Vec<_> = all.iter().map(|m| m.name.as_str()).collect();
            anyhow::bail!(fast_clip_core::t!(
                "no hay ninguna pantalla «{name}»; disponibles: {}",
                "there is no display “{name}”; available: {}",
                names.join(", ")
            ))
        }
        (None, None) => anyhow::bail!(fast_clip_core::t!(
            "no hay ninguna pantalla activa",
            "there is no active display"
        )),
    }
}
