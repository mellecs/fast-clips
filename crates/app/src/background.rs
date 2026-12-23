use anyhow::Result;
use clap::ValueEnum;

#[derive(Clone, Copy, ValueEnum)]
pub enum Action {
    /// Activa y arranca
    On,
    /// Para y desactiva
    Off,
    /// Muestra el estado y los últimos mensajes
    Status,
}

#[cfg(target_os = "linux")]
pub fn run(action: Action) -> Result<()> {
    use fast_clip_platform::autostart::{self, UNIT, systemctl};

    match action {
        Action::On => {
            crate::open::quit()?; // Una copia suelta impediría arrancar el servicio.
            autostart::set(true)?;
            systemctl(&["restart", UNIT])?;
            println!(
                "Grabando en segundo plano, también al iniciar sesión. Para quitarlo: fast-clip background off"
            );
        }
        Action::Off if autostart::is_enabled() => {
            systemctl(&["stop", UNIT])?;
            autostart::set(false)?;
            println!("Grabación en segundo plano desactivada.");
        }
        Action::Off => println!("No estaba activada."),
        Action::Status => {
            // `status` devuelve un código distinto de 0 si está parado: no es un fallo.
            std::process::Command::new("systemctl")
                .args(["--user", "--no-pager", "status", UNIT])
                .status()?;
        }
    }
    Ok(())
}

#[cfg(windows)]
pub fn run(action: Action) -> Result<()> {
    use fast_clip_platform::autostart;

    match action {
        Action::On => {
            autostart::set(true)?;
            crate::open::start()?;
            println!(
                "Grabando en segundo plano, también al iniciar sesión. Para quitarlo: fast-clip background off"
            );
        }
        Action::Off => {
            autostart::set(false)?;
            crate::open::quit()?;
            println!("Grabación en segundo plano desactivada.");
        }
        Action::Status => {
            let yes_no = |on| if on { "sí" } else { "no" };
            println!("Al iniciar sesión: {}", yes_no(autostart::is_enabled()));
            println!("En marcha: {}", yes_no(crate::open::running().is_some()));
            let log = fast_clip_platform::cache_dir()?.join("daemon.log");
            let text = std::fs::read_to_string(log).unwrap_or_default();
            let lines: Vec<&str> = text.lines().collect();
            for line in &lines[lines.len().saturating_sub(10)..] {
                println!("  {line}");
            }
        }
    }
    Ok(())
}
