//! Todo lo que depende del sistema: teclas globales, pantallas, sonido y grabación.

#[cfg(windows)]
mod audio;
pub mod autostart;
pub mod game;
pub mod gpu;
pub mod hotkey;
pub mod monitors;
pub mod recorder;
pub mod sound;
pub mod trash;
pub mod tray;

/// Texto para las funciones de Windows, terminado en cero.
#[cfg(windows)]
fn wide(text: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    text.encode_wide().chain([0]).collect()
}

/// Carpeta para archivos que se pueden volver a crear (socket, registro, sonidos).
pub fn cache_dir() -> anyhow::Result<std::path::PathBuf> {
    use anyhow::Context;
    let dirs = directories::ProjectDirs::from("", "", "fast-clip").with_context(|| {
        fast_clip_core::t!(
            "no se encuentra la carpeta personal del usuario",
            "your home folder was not found"
        )
    })?;
    std::fs::create_dir_all(dirs.cache_dir())?;
    Ok(dirs.cache_dir().to_owned())
}
