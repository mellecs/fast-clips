mod background;
mod daemon;
mod doctor;
mod open;

use std::{process::ExitCode, time::Duration};

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use fast_clip_core::config::Config;
use fast_clip_platform::{
    hotkey::{HotkeyListener, Wait},
    sound::{Chime, Sound},
};

#[derive(Parser)]
#[command(
    name = "fast-clip",
    version,
    about = "Guarda los últimos segundos de tu partida"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Abre la ventana (es lo que se hace sin escribir nada)
    Open,
    /// Empieza a grabar en segundo plano sin abrir la ventana
    #[command(hide = true)]
    Start,
    /// Cierra la grabación en segundo plano hasta la próxima vez
    Quit,
    /// Graba en segundo plano y guarda un clip con cada pulsación del atajo
    Record {
        /// Grabador que se usa; por defecto, el mejor disponible
        #[arg(long, value_enum)]
        backend: Option<daemon::BackendArg>,
    },
    /// Deja la grabación activa sin terminal, también al iniciar sesión
    Background {
        #[arg(value_enum)]
        action: background::Action,
    },
    /// Comprueba herramientas, codificadores, pantallas y atajo
    Doctor,
    /// Escucha el atajo global y avisa cada vez que se pulsa
    Hotkey,
    /// Muestra la configuración
    Config {
        /// Crea el archivo con los valores por defecto
        #[arg(long)]
        init: bool,
    },
}

fn main() -> Result<ExitCode> {
    let cli = Cli::parse();
    let path = Config::default_path()?;
    match cli.command.unwrap_or(Command::Open) {
        Command::Open => open::run()?,
        Command::Start => open::start()?,
        Command::Quit => println!(
            "{}",
            if open::quit()? {
                "fastclips se ha cerrado."
            } else {
                "No estaba en marcha."
            }
        ),
        Command::Doctor => return Ok(doctor::run(&Config::load(&path)?)),
        Command::Record { backend } => daemon::run(Config::load(&path)?, backend)?,
        Command::Background { action } => background::run(action)?,
        Command::Hotkey => listen(&Config::load(&path)?)?,
        Command::Config { init } => {
            if init {
                Config::default().create(&path)?;
            }
            println!(
                "Archivo: {}{}",
                path.display(),
                if path.exists() {
                    ""
                } else {
                    " (no existe; valores por defecto)"
                }
            );
            println!("{:#?}", Config::load(&path)?);
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn listen(config: &Config) -> Result<()> {
    let listener = HotkeyListener::start(config.hotkey)?;
    let chime = config.sound.then(Chime::new).transpose()?;
    println!(
        "Escuchando {}. Pruébalo dentro de un juego; Ctrl+C para salir.",
        config.hotkey
    );
    let mut count = 0;
    loop {
        match listener.wait(Duration::from_secs(3600)) {
            Wait::Pressed => {
                count += 1;
                if let Some(Err(e)) = chime.as_ref().map(|c| c.play(Sound::Saved)) {
                    eprintln!("Sin sonido: {e:#}");
                }
                println!("{} detectado ({count})", config.hotkey);
            }
            Wait::TimedOut => {}
            Wait::Closed => bail!("se perdió la conexión con el sistema"),
        }
    }
}
