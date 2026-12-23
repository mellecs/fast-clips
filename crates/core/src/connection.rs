//! Cómo encuentra la ventana al proceso que graba: puerto y clave de acceso.

use std::{
    fs,
    io::Write,
    net::{Ipv4Addr, SocketAddr, TcpStream},
    path::PathBuf,
    time::Duration,
};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// Clase de la ventana en Windows, para encontrarla desde otro proceso.
pub const WINDOW_CLASS: &str = "fast-clip-window";

/// Por aquí se le habla en Linux a la ventana abierta: «show» o «close».
#[cfg(unix)]
pub fn window_socket() -> Result<PathBuf> {
    Ok(Connection::path()?.with_file_name("window.sock"))
}

/// Falso si no hay ninguna ventana abierta.
#[cfg(unix)]
pub fn tell_window(order: &str) -> bool {
    window_socket()
        .and_then(|path| Ok(std::os::unix::net::UnixStream::connect(path)?))
        .is_ok_and(|mut stream| stream.write_all(order.as_bytes()).is_ok())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Connection {
    pub port: u16,
    pub key: String,
}

impl Connection {
    fn path() -> Result<PathBuf> {
        let dirs = directories::ProjectDirs::from("", "", "fast-clip")
            .context("no se encuentra la carpeta personal del usuario")?;
        let dir = dirs.runtime_dir().unwrap_or(dirs.cache_dir());
        fs::create_dir_all(dir)?;
        Ok(dir.join("connection.json"))
    }

    pub fn load() -> Result<Self> {
        Ok(serde_json::from_slice(&fs::read(Self::path()?)?)?)
    }

    /// Solo el usuario puede leerlo: la clave da acceso a toda la biblioteca.
    pub fn save(&self) -> Result<()> {
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options
            .open(Self::path()?)?
            .write_all(&serde_json::to_vec(self)?)?;
        Ok(())
    }

    pub fn is_alive(&self) -> bool {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, self.port));
        TcpStream::connect_timeout(&address, Duration::from_millis(300)).is_ok()
    }

    pub fn origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn entry_url(&self) -> String {
        format!("{}/?key={}", self.origin(), self.key)
    }
}

/// 128 bits aleatorios en hexadecimal.
pub fn random_token() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("el sistema da números aleatorios");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
