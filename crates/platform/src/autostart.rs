//! Arranque con la sesión: un servicio de usuario de systemd en Linux y la
//! clave «Run» del registro en Windows.

#[cfg(target_os = "linux")]
mod imp {
    use std::{
        fs,
        path::{Path, PathBuf},
        process::Command,
    };

    use anyhow::{Context, Result, ensure};

    pub const UNIT: &str = "fast-clip.service";

    pub fn systemctl(args: &[&str]) -> Result<()> {
        let out = Command::new("systemctl")
            .arg("--user")
            .args(args)
            .output()
            .with_context(|| fast_clip_core::t!("hace falta systemd", "systemd is required"))?;
        ensure!(
            out.status.success(),
            fast_clip_core::t!(
                "falló «systemctl --user {}»: {}",
                "“systemctl --user {}” failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&out.stderr).trim()
            )
        );
        Ok(())
    }

    fn unit_path() -> Result<PathBuf> {
        let dirs = directories::BaseDirs::new().with_context(|| {
            fast_clip_core::t!(
                "no se encuentra la carpeta personal del usuario",
                "your home folder was not found"
            )
        })?;
        Ok(dirs.config_dir().join("systemd/user").join(UNIT))
    }

    pub fn is_enabled() -> bool {
        unit_path().is_ok_and(|p| p.exists())
    }

    pub fn enable(program: &Path) -> Result<()> {
        let unit = unit_path()?;
        fs::create_dir_all(unit.parent().expect("tiene carpeta"))?;
        fs::write(&unit, unit_text(&program.to_string_lossy()))?;
        systemctl(&["daemon-reload"])?;
        systemctl(&["enable", UNIT])
    }

    pub fn disable() -> Result<()> {
        systemctl(&["disable", UNIT])?;
        fs::remove_file(unit_path()?)?;
        systemctl(&["daemon-reload"])
    }

    fn unit_text(program: &str) -> String {
        // systemd interpreta %, $, \ y " dentro de ExecStart.
        let program = program
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('%', "%%")
            .replace('$', "$$");
        format!(
            "[Unit]\nDescription=fastclips: últimos segundos de partida\nPartOf=graphical-session.target\n\
             After=graphical-session.target\n\n[Service]\nExecStart=\"{program}\" record\nRestart=on-failure\n\
             RestartSec=5\n\n[Install]\nWantedBy=graphical-session.target\n"
        )
    }

    #[test]
    fn escapes_the_program_path() {
        assert!(unit_text("/a b/50%").contains("ExecStart=\"/a b/50%%\" record\n"));
    }
}

#[cfg(target_os = "linux")]
pub use imp::{UNIT, is_enabled, systemctl};

/// Cambia solo el arranque automático; no toca la grabación en curso.
#[cfg(target_os = "linux")]
pub fn set(on: bool) -> anyhow::Result<()> {
    match (on, is_enabled()) {
        (true, _) => imp::enable(&std::env::current_exe()?),
        (false, true) => imp::disable(),
        (false, false) => Ok(()),
    }
}

#[cfg(windows)]
pub use registry::{is_enabled, set};

#[cfg(windows)]
mod registry {
    use anyhow::{Context, Result};
    use windows::{
        Win32::System::Registry::{
            HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW,
            RegSetKeyValueW,
        },
        core::{PCWSTR, w},
    };

    const KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
    const VALUE: PCWSTR = w!("fastclips");

    pub fn is_enabled() -> bool {
        // SAFETY: sin búfer, solo dice si el valor existe.
        unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                KEY,
                VALUE,
                RRF_RT_REG_SZ,
                None,
                None,
                None,
            )
        }
        .is_ok()
    }

    /// Cambia solo el arranque automático; no toca la grabación en curso.
    pub fn set(on: bool) -> Result<()> {
        if !on {
            if is_enabled() {
                // SAFETY: los textos son constantes acabadas en cero.
                unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, KEY, VALUE) }
                    .ok()
                    .with_context(|| {
                        fast_clip_core::t!(
                            "no se puede quitar el arranque automático",
                            "cannot turn off starting with the session"
                        )
                    })?;
            }
            return Ok(());
        }
        // `fast-clip` abriría una consola al iniciar sesión; el de la ventana, no.
        let program = std::env::current_exe()?.with_file_name("fast-clip-window.exe");
        let command = format!("\"{}\" --background", program.display());
        let command = crate::wide(command.as_ref());
        // SAFETY: el tamaño, en bytes, es el de `command`.
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                KEY,
                VALUE,
                REG_SZ.0,
                Some(command.as_ptr().cast()),
                size_of_val(&command[..]) as u32,
            )
        }
        .ok()
        .with_context(|| {
            fast_clip_core::t!(
                "no se puede activar el arranque automático",
                "cannot turn on starting with the session"
            )
        })
    }
}
