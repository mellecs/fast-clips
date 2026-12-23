//! gpu-screen-recorder en modo replay, controlado por su socket IPC.

use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use fast_clip_core::{clip, config::Config, process, t};

use super::{Recorder, child::Guarded};
use crate::monitors::Monitor;

const FLATPAK_ID: &str = "com.dec05eba.gpu_screen_recorder";
const START_TIMEOUT: Duration = Duration::from_secs(15);
const SETTLE_TIME: Duration = Duration::from_millis(1500);
const SAVE_TIMEOUT: Duration = Duration::from_secs(20);

pub struct Gsr {
    child: Guarded,
    socket: PathBuf,
    clips_dir: PathBuf,
}

impl Gsr {
    pub fn start(
        config: &Config,
        monitor: &Monitor,
        (width, height): (u32, u32),
        program: &Program,
        gpu: bool,
    ) -> Result<Self> {
        let mut command = Command::new(program.command[0]);
        command.args(&program.command[1..]);
        let clips_dir = config.clips_dir()?;
        // Escribiría en una copia privada de la carpeta y el clip se perdería.
        ensure!(
            program.command.len() == 1 || flatpak_sees(&clips_dir),
            t!(
                "el Flatpak de gpu-screen-recorder no puede guardar en {}",
                "the gpu-screen-recorder Flatpak cannot save to {}",
                clips_dir.display()
            )
        );
        // En la carpeta personal: el Flatpak no ve /tmp ni /run del sistema.
        let cache = crate::cache_dir()?;
        let socket = cache.join("recorder.sock");
        let _ = fs::remove_file(&socket);

        let audio = if config.microphone {
            "default_output|default_input"
        } else {
            "default_output"
        };
        command
            .args(["-w", &monitor.name, "-s", &format!("{width}x{height}")])
            .args([
                "-f",
                &config.fps.to_string(),
                "-k",
                "h264",
                "-encoder",
                if gpu { "gpu" } else { "cpu" },
            ])
            .args([
                "-bm",
                "cbr",
                "-q",
                &(config.bitrate_mbps * 1000).to_string(),
                "-keyint",
                "1",
            ])
            .args([
                "-a",
                audio,
                "-ac",
                "aac",
                "-c",
                "mp4",
                "-v",
                "no",
                "-exclude-metadata",
                "yes",
            ])
            .args([
                "-r",
                &config.buffer_seconds.to_string(),
                "-replay-storage",
                "ram",
            ])
            .arg("-ipc")
            .arg(&socket)
            .arg("-o")
            .arg(&clips_dir);

        let child = Guarded::spawn(command, cache.join("recorder.log"))?;
        let mut recorder = Self {
            child,
            socket,
            clips_dir,
        };
        let start = Instant::now();
        while UnixStream::connect(&recorder.socket).is_err() {
            recorder.child.check()?;
            ensure!(
                start.elapsed() < START_TIMEOUT,
                t!(
                    "gpu-screen-recorder no empezó a tiempo",
                    "gpu-screen-recorder did not start in time"
                )
            );
            thread::sleep(Duration::from_millis(50));
        }
        // El socket responde antes de empezar a capturar, y ahí aún puede fallar:
        // p. ej., Nvidia no deja que dos programas capturen la pantalla a la vez.
        let ready = Instant::now();
        while ready.elapsed() < SETTLE_TIME {
            thread::sleep(Duration::from_millis(50));
            recorder.child.check()?;
        }
        Ok(recorder)
    }
}

impl Recorder for Gsr {
    fn save(&mut self) -> Result<PathBuf> {
        self.child.check()?;
        let saved = PathBuf::from(request(&self.socket, "save-replay")?);
        clip::ensure_not_empty(&saved)?;
        // Su nombre solo distingue segundos: se cambia para no pisar el siguiente.
        let path = clip::new_path(&self.clips_dir);
        fs::rename(&saved, &path)?;
        Ok(path)
    }

    fn check(&mut self) -> Result<()> {
        self.child.check()
    }
}

impl Drop for Gsr {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.socket);
    }
}

fn request(socket: &Path, name: &str) -> Result<String> {
    let mut stream = UnixStream::connect(socket)
        .with_context(|| t!("el grabador no responde", "the recorder is not responding"))?;
    stream.set_read_timeout(Some(SAVE_TIMEOUT))?;
    writeln!(stream, "{}", serde_json::json!({ "id": 1, "name": name }))?;
    let mut line = String::new();
    BufReader::new(stream)
        .read_line(&mut line)
        .with_context(|| {
            t!(
                "el grabador no contestó a tiempo",
                "the recorder did not answer in time"
            )
        })?;
    parse_reply(&line)
}

fn parse_reply(line: &str) -> Result<String> {
    let reply: serde_json::Value = serde_json::from_str(line).with_context(|| {
        t!(
            "respuesta no válida del grabador",
            "invalid answer from the recorder"
        )
    })?;
    let data = reply["data"].as_str().unwrap_or_default();
    ensure!(
        reply["result"] == "ok",
        t!(
            "el grabador dio un error: {data}",
            "the recorder reported an error: {data}"
        )
    );
    Ok(data.to_owned())
}

/// gpu-screen-recorder instalado y lo que sabe hacer en este equipo.
pub struct Program {
    command: &'static [&'static str],
    /// La GPU codifica H.264.
    pub gpu: bool,
    pub vendor: String,
}

impl Program {
    /// Versión nativa si admite IPC; si no, el Flatpak.
    pub fn find() -> Result<Self> {
        const NATIVE: &[&str] = &["gpu-screen-recorder"];
        const FLATPAK: &[&str] = &[
            "flatpak",
            "run",
            "--die-with-parent",
            "--command=gpu-screen-recorder",
            FLATPAK_ID,
        ];
        let timeout = Duration::from_secs(10);
        let command = if process::run(NATIVE[0], &["--help"], timeout)
            .is_ok_and(|help| (help.stdout + &help.stderr).contains("-ipc"))
        {
            NATIVE
        } else if process::run("flatpak", &["info", FLATPAK_ID], timeout)
            .is_ok_and(|out| out.status.success())
        {
            FLATPAK
        } else {
            bail!(t!(
                "gpu-screen-recorder no está instalado: flatpak install flathub {FLATPAK_ID}",
                "gpu-screen-recorder is not installed: flatpak install flathub {FLATPAK_ID}"
            ))
        };

        load_nvidia_compute();
        let args = [&command[1..], &["--info"]].concat();
        let info = process::run(command[0], &args, timeout)?;
        ensure!(
            info.status.success(),
            t!(
                "gpu-screen-recorder no funciona en este equipo: {}",
                "gpu-screen-recorder does not work on this computer: {}",
                info.stderr.lines().last().unwrap_or("sin detalles")
            )
        );
        let (gpu, vendor) = parse_info(&info.stdout);
        Ok(Self {
            command,
            gpu,
            vendor,
        })
    }
}

fn flatpak_sees(dir: &Path) -> bool {
    dir.starts_with("/run/media")
        || !["/tmp", "/var", "/run", "/dev"]
            .iter()
            .any(|hidden| dir.starts_with(hidden))
}

/// Recién encendido el equipo falta el módulo que usa NVENC. Un programa normal lo
/// carga solo; el Flatpak no puede y diría que la GPU no codifica.
fn load_nvidia_compute() {
    if Path::new("/dev/nvidiactl").exists() && !Path::new("/dev/nvidia-uvm").exists() {
        let timeout = Duration::from_secs(10);
        if let Err(e) = process::run("nvidia-modprobe", &["-u", "-c=0"], timeout) {
            eprintln!("No se pudo preparar la tarjeta Nvidia: {e:#}");
        }
    }
}

/// Si la GPU codifica H.264, y su marca.
fn parse_info(info: &str) -> (bool, String) {
    let mut section = "";
    let mut gpu = false;
    let mut vendor = "Tarjeta gráfica".to_owned();
    for line in info.lines() {
        if let Some(name) = line.strip_prefix("section=") {
            section = name;
        } else if section == "video_codecs" && line == "h264" {
            gpu = true;
        } else if let ("gpu_info", Some(name)) = (section, line.strip_prefix("vendor|")) {
            vendor = match name {
                "nvidia" => "Nvidia".into(),
                "amd" => "AMD".into(),
                "intel" => "Intel".into(),
                _ => vendor,
            };
        }
    }
    (gpu, vendor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_what_flatpak_can_see() {
        for dir in ["/home/ana/Vídeos", "/mnt/disco/clips", "/run/media/ana/usb"] {
            assert!(flatpak_sees(Path::new(dir)), "{dir}");
        }
        assert!(!flatpak_sees(Path::new("/tmp/clips")));
    }

    #[test]
    fn parses_replies() {
        assert_eq!(
            parse_reply(r#"{"id":1,"result":"ok","data":"/v/a b.mp4"}"#).unwrap(),
            "/v/a b.mp4"
        );
        let error = parse_reply(r#"{"id":1,"result":"error","data":"sin búfer"}"#).unwrap_err();
        assert!(error.to_string().contains("sin búfer"));
        assert!(parse_reply("").is_err());
    }

    #[test]
    fn reads_what_the_gpu_can_do() {
        let info = |codecs| {
            parse_info(&format!(
                "section=gpu_info\nvendor|amd\nsection=video_codecs\n{codecs}section=video_yuv444\nh264\n"
            ))
        };
        assert_eq!(info("h264\nh264_software\n"), (true, "AMD".into()));
        // Algunas distribuciones quitan H.264 del driver de AMD.
        assert_eq!(info("h264_software\nav1\n"), (false, "AMD".into()));
    }
}
