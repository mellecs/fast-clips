//! Grabación continua con búfer en RAM y guardado sin recomprimir.

use std::{fmt, path::PathBuf};

use anyhow::Result;
use fast_clip_core::encoder::Preference;

mod child;
#[cfg_attr(windows, path = "windows.rs")]
mod ffmpeg;
#[cfg(target_os = "linux")]
mod gsr;
mod starter;

#[cfg(target_os = "linux")]
pub use gsr::Program as GpuScreenRecorder;
pub use starter::Starter;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    /// Captura en la GPU. Preferido, pero solo existe en Linux.
    GpuScreenRecorder,
    /// En Linux es el plan B: la captura pasa por la CPU.
    Ffmpeg,
}

/// Una forma de grabar: con qué programa y quién codifica.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    pub backend: Backend,
    pub gpu: bool,
}

impl fmt::Display for Plan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let program = match self.backend {
            Backend::GpuScreenRecorder => "gpu-screen-recorder",
            Backend::Ffmpeg => "FFmpeg",
        };
        let encoder = if self.gpu { "la GPU" } else { "el procesador" };
        write!(f, "{program} con {encoder}")
    }
}

/// Formas de grabar, de la que menos molesta al juego a la que más.
pub fn plans(backend: Option<Backend>, preference: Preference) -> Vec<Plan> {
    [true, false]
        .into_iter()
        .filter(|&gpu| !gpu || preference == Preference::Auto)
        .flat_map(|gpu| {
            [Backend::GpuScreenRecorder, Backend::Ffmpeg].map(|backend| Plan { backend, gpu })
        })
        .filter(|plan| cfg!(target_os = "linux") || plan.backend == Backend::Ffmpeg)
        .filter(|plan| backend.is_none_or(|b| b == plan.backend))
        .collect()
}

pub trait Recorder {
    /// Guarda lo que hay en el búfer y sigue grabando.
    fn save(&mut self) -> Result<PathBuf>;
    /// Error si la grabación se ha parado por su cuenta.
    fn check(&mut self) -> Result<()>;
}

pub struct Started {
    pub recorder: Box<dyn Recorder>,
    /// Quién codifica y con qué calidad, para enseñárselo al usuario. Separado
    /// con « · »: la interfaz traduce la primera parte.
    pub description: String,
}

/// La pantalla ya no es la que se grababa: no es un fallo del grabador.
#[derive(Debug)]
pub struct ScreenChanged;

impl fmt::Display for ScreenChanged {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&fast_clip_core::t!(
            "la pantalla ha cambiado",
            "the display has changed"
        ))
    }
}

impl std::error::Error for ScreenChanged {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_goes_before_cpu() {
        let names = |backend, preference| {
            plans(backend, preference)
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        };
        #[cfg(windows)]
        assert_eq!(
            names(None, Preference::Auto),
            ["FFmpeg con la GPU", "FFmpeg con el procesador"]
        );
        #[cfg(target_os = "linux")]
        assert_eq!(
            names(None, Preference::Auto),
            [
                "gpu-screen-recorder con la GPU",
                "FFmpeg con la GPU",
                "gpu-screen-recorder con el procesador",
                "FFmpeg con el procesador",
            ]
        );
        assert_eq!(
            names(Some(Backend::Ffmpeg), Preference::Cpu),
            ["FFmpeg con el procesador"]
        );
    }
}
