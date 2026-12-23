//! Escucha global de un atajo, con la misma interfaz en todos los sistemas.
//!
//! El atajo salta aunque haya modificadores de más: en un juego es normal
//! pulsar F8 mientras se corre con Shift o se agacha con Ctrl.

use std::{sync::mpsc::Receiver, time::Duration};

use anyhow::Result;
use fast_clip_core::shortcut::Shortcut;

#[cfg(target_os = "linux")]
#[path = "x11.rs"]
mod backend;
#[cfg(windows)]
#[path = "windows.rs"]
mod backend;

/// Se llama en cada pulsación; devuelve `false` para dejar de escuchar. Se
/// suelta cuando termina la escucha, también si se pierde la conexión.
pub type OnPress = Box<dyn FnMut() -> bool + Send>;

/// Escucha activa; termina al soltarla.
pub struct Hotkey {
    _backend: backend::Backend,
}

impl Hotkey {
    /// Vuelve cuando la escucha ya está activa, o con el error que lo impide.
    pub fn start(shortcut: Shortcut, on_press: OnPress) -> Result<Self> {
        Self::start_on(None, shortcut, on_press)
    }

    /// Como `start`, pero en un servidor X concreto (`None` = el de `DISPLAY`).
    /// Windows ignora `display`.
    pub fn start_on(display: Option<&str>, shortcut: Shortcut, on_press: OnPress) -> Result<Self> {
        Ok(Self {
            _backend: backend::Backend::start(display, shortcut, on_press)?,
        })
    }
}

/// Variante que espera las pulsaciones en vez de recibir una llamada.
pub struct HotkeyListener {
    presses: Receiver<()>,
    _hotkey: Hotkey,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Wait {
    Pressed,
    TimedOut,
    /// Se perdió la conexión con el sistema; hay que crear otro listener.
    Closed,
}

impl HotkeyListener {
    pub fn start(shortcut: Shortcut) -> Result<Self> {
        Self::start_on(None, shortcut)
    }

    pub fn start_on(display: Option<&str>, shortcut: Shortcut) -> Result<Self> {
        let (tx, presses) = std::sync::mpsc::channel();
        let hotkey = Hotkey::start_on(display, shortcut, Box::new(move || tx.send(()).is_ok()))?;
        Ok(Self {
            presses,
            _hotkey: hotkey,
        })
    }

    /// Espera una pulsación. Mantener la tecla cuenta como una sola.
    pub fn wait(&self, timeout: Duration) -> Wait {
        use std::sync::mpsc::RecvTimeoutError;
        match self.presses.recv_timeout(timeout) {
            Ok(()) => Wait::Pressed,
            Err(RecvTimeoutError::Timeout) => Wait::TimedOut,
            Err(RecvTimeoutError::Disconnected) => Wait::Closed,
        }
    }
}
