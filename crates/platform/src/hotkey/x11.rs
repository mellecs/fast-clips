//! X11 mediante eventos "raw" de XInput2.
//!
//! No se usa XGrabKey (ni `global-hotkey`, que se basa en él) porque deja de
//! recibir la tecla cuando un juego captura el teclado. Los eventos raw llegan
//! siempre, sin sondeo periódico y sin quitarle la tecla al juego.

use std::{
    sync::Arc,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use super::OnPress;
use anyhow::{Context, Result, ensure};
use fast_clip_core::{
    shortcut::{Key, Modifiers, Shortcut},
    t,
};
use x11rb::{
    COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT,
    connection::Connection,
    protocol::{
        Event,
        xinput::{self, ConnectionExt as _, XIEventMask},
        xproto::{
            ClientMessageEvent, ConnectionExt as _, CreateWindowAux, EventMask, KeyButMask, Window,
            WindowClass,
        },
    },
    rust_connection::RustConnection,
};

const XI_ALL_MASTER_DEVICES: u16 = 1;
/// Si se perdiera el evento de soltar, la tecla vuelve a contar pasado este tiempo.
const STUCK_AFTER: Duration = Duration::from_secs(1);

pub struct Backend {
    conn: Arc<RustConnection>,
    wake_window: Window,
    thread: Option<JoinHandle<()>>,
}

impl Backend {
    pub fn start(display: Option<&str>, shortcut: Shortcut, mut on_press: OnPress) -> Result<Self> {
        let (conn, screen) = x11rb::connect(display).with_context(|| {
            t!(
                "no hay conexión con el servidor X11",
                "no connection to the X11 server"
            )
        })?;
        let root = conn.setup().roots[screen].root;

        let version = conn
            .xinput_xi_query_version(2, 2)?
            .reply()
            .with_context(|| {
                t!(
                    "el servidor X no admite XInput2",
                    "the X server does not support XInput2"
                )
            })?;
        ensure!(
            (version.major_version, version.minor_version) >= (2, 1),
            t!(
                "hace falta XInput 2.1 o posterior",
                "XInput 2.1 or later is required"
            )
        );

        let keycodes = find_keycodes(&conn, shortcut.key)?;
        ensure!(
            !keycodes.is_empty(),
            t!(
                "tu teclado no tiene la tecla de {shortcut}",
                "your keyboard has no key for {shortcut}"
            )
        );

        conn.xinput_xi_select_events(
            root,
            &[xinput::EventMask {
                deviceid: XI_ALL_MASTER_DEVICES,
                mask: vec![XIEventMask::RAW_KEY_PRESS | XIEventMask::RAW_KEY_RELEASE],
            }],
        )?
        .check()?;

        // Ventana invisible que solo sirve para despertar al hilo al cerrar.
        let wake_window = conn.generate_id()?;
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            wake_window,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            COPY_FROM_PARENT,
            &CreateWindowAux::new(),
        )?
        .check()?;

        let conn = Arc::new(conn);
        let thread = thread::Builder::new().name("hotkey".into()).spawn({
            let conn = conn.clone();
            move || {
                // Al terminar se suelta `on_press`, y así se avisa.
                let _ = listen(&conn, root, wake_window, shortcut, keycodes, &mut on_press);
            }
        })?;
        Ok(Self {
            conn,
            wake_window,
            thread: Some(thread),
        })
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        let event = ClientMessageEvent::new(32, self.wake_window, 1u32, [0u32; 5]);
        let sent = self
            .conn
            .send_event(false, self.wake_window, EventMask::NO_EVENT, event)
            .is_ok()
            && self.conn.flush().is_ok();
        // Si la conexión ha caído, el hilo ya sale solo con su propio error.
        if let Some(thread) = self.thread.take()
            && sent
        {
            let _ = thread.join();
        }
    }
}

fn listen(
    conn: &RustConnection,
    root: Window,
    wake_window: Window,
    shortcut: Shortcut,
    mut keycodes: Vec<u8>,
    on_press: &mut OnPress,
) -> Result<()> {
    let mut held_since: Option<Instant> = None;
    loop {
        match conn.wait_for_event()? {
            Event::XinputRawKeyPress(e) if is_ours(&keycodes, e.detail) => {
                let now = Instant::now();
                let repeat = held_since.is_some_and(|t| now - t < STUCK_AFTER);
                held_since = Some(now);
                if !repeat && modifiers_held(conn, root, shortcut.modifiers)? && !on_press() {
                    return Ok(());
                }
            }
            Event::XinputRawKeyRelease(e) if is_ours(&keycodes, e.detail) => held_since = None,
            // El usuario ha cambiado la distribución del teclado.
            Event::MappingNotify(_) => keycodes = find_keycodes(conn, shortcut.key)?,
            Event::ClientMessage(e) if e.window == wake_window => return Ok(()),
            _ => {}
        }
    }
}

fn is_ours(keycodes: &[u8], detail: u32) -> bool {
    keycodes.iter().any(|&code| u32::from(code) == detail)
}

fn modifiers_held(conn: &RustConnection, root: Window, wanted: Modifiers) -> Result<bool> {
    if wanted == Modifiers::default() {
        return Ok(true);
    }
    let held = conn.query_pointer(root)?.reply()?.mask;
    Ok([
        (wanted.ctrl, KeyButMask::CONTROL),
        (wanted.alt, KeyButMask::MOD1),
        (wanted.shift, KeyButMask::SHIFT),
        (wanted.meta, KeyButMask::MOD4),
    ]
    .into_iter()
    .all(|(needed, mask)| !needed || held.contains(mask)))
}

fn find_keycodes(conn: &RustConnection, key: Key) -> Result<Vec<u8>> {
    let setup = conn.setup();
    let (min, max) = (setup.min_keycode, setup.max_keycode);
    let mapping = conn.get_keyboard_mapping(min, max - min + 1)?.reply()?;
    let wanted = keysym(key);
    // Primero la tecla tal cual; si no, con Shift: así están los números del
    // teclado numérico y los signos superiores.
    for column in 0..2 {
        let found: Vec<u8> = mapping
            .keysyms
            .chunks(usize::from(mapping.keysyms_per_keycode).max(1))
            .zip(min..=max)
            .filter(|(syms, _)| syms.get(column) == Some(&wanted))
            .map(|(_, code)| code)
            .collect();
        if !found.is_empty() {
            return Ok(found);
        }
    }
    Ok(Vec::new())
}

fn keysym(key: Key) -> u32 {
    match key {
        Key::Function(n) => 0xffbe + u32::from(n) - 1,
        // En Latin-1 el código X11 coincide con el del carácter en minúscula.
        Key::Char(c) => c.to_lowercase().next().map_or(0, u32::from),
        Key::Numpad(n) => 0xffb0 + u32::from(n),
        Key::Insert => 0xff63,
        Key::Home => 0xff50,
        Key::End => 0xff57,
        Key::PageUp => 0xff55,
        Key::PageDown => 0xff56,
        Key::Pause => 0xff13,
        Key::PrintScreen => 0xff61,
        Key::ScrollLock => 0xff14,
        Key::Space => 0x20,
        Key::Tab => 0xff09,
        Key::Enter => 0xff0d,
        Key::Backspace => 0xff08,
        Key::Delete => 0xffff,
        Key::ArrowUp => 0xff52,
        Key::ArrowDown => 0xff54,
        Key::ArrowLeft => 0xff51,
        Key::ArrowRight => 0xff53,
        Key::ContextMenu => 0xff67,
        Key::NumpadAdd => 0xffab,
        Key::NumpadSubtract => 0xffad,
        Key::NumpadMultiply => 0xffaa,
        Key::NumpadDivide => 0xffaf,
        Key::NumpadDecimal => 0xffae,
        Key::NumpadEnter => 0xff8d,
    }
}
