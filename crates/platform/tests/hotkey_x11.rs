//! Pruebas con pulsaciones simuladas. Capturan el teclado, así que solo corren
//! en el servidor X aislado de `scripts/test-hotkey.sh`, nunca en tu sesión.
#![cfg(target_os = "linux")]

use std::{thread::sleep, time::Duration};

use fast_clip_platform::hotkey::{HotkeyListener, Wait};
use x11rb::{
    connection::Connection,
    protocol::{
        xproto::{ConnectionExt as _, GrabMode, GrabStatus},
        xtest::ConnectionExt as _,
    },
    rust_connection::RustConnection,
};

const F8: u8 = 74;
const F9: u8 = 75;
const CTRL: u8 = 37;
const SHIFT: u8 = 50;

struct Keyboard {
    conn: RustConnection,
    root: u32,
    display: String,
}

impl Keyboard {
    fn new() -> Self {
        let display = std::env::var("FAST_CLIP_TEST_DISPLAY").expect("usa scripts/test-hotkey.sh");
        let (conn, screen) = x11rb::connect(Some(&display)).unwrap();
        let root = conn.setup().roots[screen].root;
        Self {
            conn,
            root,
            display,
        }
    }
    fn send(&self, key: u8, down: bool) {
        self.conn
            .xtest_fake_input(if down { 2 } else { 3 }, key, 0, self.root, 0, 0, 0)
            .unwrap()
            .check()
            .unwrap();
    }
    fn tap(&self, key: u8) {
        self.send(key, true);
        sleep(Duration::from_millis(30));
        self.send(key, false);
    }
    fn listen(&self, shortcut: &str) -> HotkeyListener {
        HotkeyListener::start_on(Some(&self.display), shortcut.parse().unwrap()).unwrap()
    }
}

fn presses(listener: &HotkeyListener) -> usize {
    std::iter::from_fn(|| {
        (listener.wait(Duration::from_millis(200)) == Wait::Pressed).then_some(())
    })
    .count()
}

// Un solo test: el teclado es compartido y no admite pruebas en paralelo.
#[test]
#[ignore = "requiere scripts/test-hotkey.sh"]
fn global_hotkey() {
    let kb = Keyboard::new();
    let f8 = kb.listen("F8");

    kb.tap(F8);
    assert_eq!(presses(&f8), 1, "pulsación simple");
    kb.tap(F9);
    assert_eq!(presses(&f8), 0, "otra tecla");
    for _ in 0..5 {
        kb.tap(F8);
        sleep(Duration::from_millis(30));
    }
    assert_eq!(presses(&f8), 5, "cinco pulsaciones rápidas");

    kb.send(F8, true);
    sleep(Duration::from_millis(1500));
    kb.send(F8, false);
    assert_eq!(presses(&f8), 1, "mantener la tecla cuenta una vez");

    kb.send(SHIFT, true);
    kb.tap(F8);
    kb.send(SHIFT, false);
    assert_eq!(presses(&f8), 1, "F8 mientras se corre con Shift");

    let grab = kb
        .conn
        .grab_keyboard(true, kb.root, 0u32, GrabMode::ASYNC, GrabMode::ASYNC)
        .unwrap()
        .reply()
        .unwrap();
    assert_eq!(grab.status, GrabStatus::SUCCESS);
    kb.tap(F8);
    assert_eq!(presses(&f8), 1, "un juego ha capturado el teclado");
    kb.conn.ungrab_keyboard(0u32).unwrap().check().unwrap();

    let ctrl_f8 = kb.listen("Ctrl+F8");
    kb.tap(F8);
    assert_eq!(presses(&ctrl_f8), 0, "falta Ctrl");
    kb.send(CTRL, true);
    kb.tap(F8);
    kb.send(CTRL, false);
    assert_eq!(presses(&ctrl_f8), 1, "Ctrl+F8");

    // Teclas menos habituales: espacio, letra, teclado numérico y flechas.
    for (name, code) in [("Space", 65), ("Q", 24), ("Numpad5", 84), ("ArrowUp", 111)] {
        let listener = kb.listen(name);
        kb.tap(code);
        assert_eq!(presses(&listener), 1, "{name}");
        kb.tap(F9);
        assert_eq!(presses(&listener), 0, "{name} con otra tecla");
    }

    // No debe quedarse colgado al cerrar.
    drop(ctrl_f8);
    drop(f8);
}

#[test]
fn missing_display_is_an_error() {
    assert!(HotkeyListener::start_on(Some(":250"), "F8".parse().unwrap()).is_err());
}
