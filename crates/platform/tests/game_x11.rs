//! Detección del juego activo, en el servidor X aislado de scripts/test-hotkey.sh.
#![cfg(target_os = "linux")]

use std::process::Command;

use fast_clip_platform::game::linux::active_on;
use x11rb::{
    connection::Connection,
    protocol::xproto::{AtomEnum, ConnectionExt as _, PropMode},
    wrapper::ConnectionExt as _,
};

#[test]
#[ignore = "requiere scripts/test-hotkey.sh"]
fn names_the_active_game() {
    let display = std::env::var("FAST_CLIP_TEST_DISPLAY").expect("usa scripts/test-hotkey.sh");
    let (conn, screen) = x11rb::connect(Some(&display)).unwrap();
    let root = conn.setup().roots[screen].root;
    let atom = |name: &str| {
        conn.intern_atom(false, name.as_bytes())
            .unwrap()
            .reply()
            .unwrap()
            .atom
    };
    let window = conn.generate_id().unwrap();
    conn.create_window(
        0,
        window,
        root,
        0,
        0,
        9,
        9,
        0,
        x11rb::protocol::xproto::WindowClass::COPY_FROM_PARENT,
        0,
        &Default::default(),
    )
    .unwrap();
    let numbers = |w, name: &str, kind: AtomEnum, value: u32| {
        conn.change_property32(PropMode::REPLACE, w, atom(name), kind, &[value])
            .unwrap()
            .check()
            .unwrap();
    };
    let title = |text: &str| {
        conn.change_property8(
            PropMode::REPLACE,
            window,
            atom("_NET_WM_NAME"),
            atom("UTF8_STRING"),
            text.as_bytes(),
        )
        .unwrap()
        .check()
        .unwrap();
    };
    let class = |text: &[u8]| {
        conn.change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            text,
        )
        .unwrap()
        .check()
        .unwrap();
    };
    let active = || active_on(Some(&display)).unwrap();

    numbers(root, "_NET_ACTIVE_WINDOW", AtomEnum::WINDOW, 0);
    assert_eq!(active(), None, "sin ventana activa");
    numbers(root, "_NET_ACTIVE_WINDOW", AtomEnum::WINDOW, window);
    title("Mi juego ñ");
    class(b"juego\0juego\0");
    assert_eq!(active(), None, "en ventana y sin Steam");
    numbers(
        window,
        "_NET_WM_STATE",
        AtomEnum::ATOM,
        atom("_NET_WM_STATE_FULLSCREEN"),
    );
    assert_eq!(active().as_deref(), Some("Mi juego ñ"));
    class(b"Navigator\0firefox-esr\0");
    assert_eq!(active(), None, "navegador a pantalla completa");

    // Identificador inexistente: se usa el título aunque no se sepa el nombre.
    let mut child = Command::new("sleep")
        .arg("30")
        .env("SteamAppId", "4294967295")
        .spawn()
        .unwrap();
    numbers(window, "_NET_WM_PID", AtomEnum::CARDINAL, child.id());
    std::thread::sleep(std::time::Duration::from_millis(100));
    let name = active();
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(name.as_deref(), Some("Mi juego ñ"));
}
