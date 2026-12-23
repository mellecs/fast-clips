//! Icono en la bandeja mientras se graba, aunque la ventana esté cerrada.

use fast_clip_core::t;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::Tray;
#[cfg(windows)]
pub use windows::Tray;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Open,
    Pause(bool),
    Quit,
}

/// Lo que enseña el icono.
#[derive(Default)]
struct State {
    text: String,
    paused: bool,
}

/// Textos del menú, en el idioma actual: abrir, pausar o reanudar, y salir.
fn labels(paused: bool) -> [String; 3] {
    [
        t!("Abrir fastclips", "Open fastclips"),
        if paused {
            t!("Reanudar la grabación", "Resume recording")
        } else {
            t!("Pausar la grabación", "Pause recording")
        },
        t!("Salir", "Quit"),
    ]
}
