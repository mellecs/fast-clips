//! Abre la ventana y, si hace falta, arranca antes el proceso que graba.

use std::{
    fs::OpenOptions,
    io::{Read, Write},
    net::TcpStream,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use fast_clip_core::connection::Connection;

pub fn run() -> Result<()> {
    start()?;
    show_window()
}

/// Si ya hay una ventana abierta, ella misma le cede el sitio.
pub fn show_window() -> Result<()> {
    let window = std::env::current_exe()?
        .with_file_name(format!("fast-clip-window{}", std::env::consts::EXE_SUFFIX));
    let mut child = detached(&mut Command::new(&window))
        .spawn()
        .with_context(|| format!("no se puede abrir {}", window.display()))?;
    // Quien graba sigue vivo cuando se cierra: hay que recogerla.
    thread::spawn(move || child.wait());
    Ok(())
}

/// Empieza a grabar en segundo plano, si no lo está haciendo ya.
pub fn start() -> Result<()> {
    if running().is_none() {
        start_daemon()?;
    }
    Ok(())
}

pub fn running() -> Option<Connection> {
    Connection::load().ok().filter(Connection::is_alive)
}

fn start_daemon() -> Result<()> {
    #[cfg(target_os = "linux")]
    if fast_clip_platform::autostart::is_enabled() {
        use fast_clip_platform::autostart::{UNIT, systemctl};
        systemctl(&["start", UNIT])?;
        return wait_until_ready(|| Ok(()));
    }
    let log = fast_clip_platform::cache_dir()?.join("daemon.log");
    let output = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&log)?;
    let mut child = detached(Command::new(std::env::current_exe()?).arg("record"))
        .stdout(output.try_clone()?)
        .stderr(output)
        .spawn()?;
    wait_until_ready(|| {
        if child.try_wait()?.is_some() {
            bail!(
                "no se pudo empezar a grabar: {}",
                std::fs::read_to_string(&log).unwrap_or_default().trim()
            );
        }
        Ok(())
    })
}

fn wait_until_ready(mut check: impl FnMut() -> Result<()>) -> Result<()> {
    let start = Instant::now();
    while running().is_none() {
        check()?;
        ensure!(
            start.elapsed() < Duration::from_secs(10),
            "fastclips no arrancó a tiempo"
        );
        thread::sleep(Duration::from_millis(30));
    }
    Ok(())
}

/// Que cerrar la terminal no cierre también la app.
fn detached(command: &mut Command) -> &mut Command {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(command, CREATE_NO_WINDOW);
    }
    command
}

/// Cierra el proceso que graba, si hay alguno.
pub fn quit() -> Result<bool> {
    let Some(connection) = running() else {
        return Ok(false);
    };
    let mut stream = TcpStream::connect(("127.0.0.1", connection.port))?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    write!(
        stream,
        "POST /api/quit HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nCookie: fast_clip_key={}\r\nX-Fast-Clip: 1\r\n\
         Content-Length: 0\r\nConnection: close\r\n\r\n",
        connection.port, connection.key
    )?;
    let mut reply = String::new();
    // Puede cortar la conexión al cerrarse: basta con la primera línea.
    let _ = stream.read_to_string(&mut reply);
    ensure!(
        reply.is_empty() || reply.starts_with("HTTP/1.1 204"),
        "no aceptó cerrarse"
    );
    let start = Instant::now();
    while connection.is_alive() {
        ensure!(
            start.elapsed() < Duration::from_secs(5),
            "fastclips no se cerró a tiempo"
        );
        thread::sleep(Duration::from_millis(50));
    }
    Ok(true)
}
