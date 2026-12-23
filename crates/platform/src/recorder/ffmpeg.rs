//! Plan B: FFmpeg guarda segmentos de 1 s en RAM (tmpfs) y reutiliza los
//! archivos en círculo. Al guardar se unen con `-c copy`.

use std::{
    fs,
    path::PathBuf,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use fast_clip_core::{clip, config::Config, encoder::Encoder, process, segments, t};

use super::{Recorder, ScreenChanged, child::Guarded};
use crate::monitors::{self, Monitor};

const LIST: &str = "list.csv";
const START_TIMEOUT: Duration = Duration::from_secs(15);

pub struct Ffmpeg {
    child: Guarded,
    dir: PathBuf,
    monitor: Monitor,
    monitor_name: Option<String>,
    clips_dir: PathBuf,
    seconds: u32,
}

impl Ffmpeg {
    pub fn start(
        config: &Config,
        monitor: &Monitor,
        (width, height): (u32, u32),
        encoder: &Encoder,
    ) -> Result<Self> {
        let runtime = std::env::var_os("XDG_RUNTIME_DIR")
            .with_context(|| t!("falta XDG_RUNTIME_DIR", "XDG_RUNTIME_DIR is missing"))?;
        let dir = PathBuf::from(runtime).join("fast-clip-segments");
        let _ = fs::remove_dir_all(&dir); // Restos de una ejecución anterior.
        fs::create_dir_all(&dir)?;

        let display =
            std::env::var("DISPLAY").with_context(|| t!("falta DISPLAY", "DISPLAY is missing"))?;
        let keep = config.buffer_seconds + 1;

        let mut command = Command::new("ffmpeg");
        command
            .args(["-hide_banner", "-nostdin", "-loglevel", "error"])
            .args(encoder.device_args())
            .args(["-thread_queue_size", "64", "-f", "x11grab"])
            .args(["-framerate", &config.fps.to_string()])
            .args([
                "-video_size",
                &format!("{}x{}", monitor.width, monitor.height),
            ])
            .args(["-i", &format!("{display}+{},{}", monitor.x, monitor.y)])
            .args([
                "-thread_queue_size",
                "1024",
                "-f",
                "pulse",
                "-i",
                "@DEFAULT_MONITOR@",
            ]);
        if config.microphone {
            command
                .args([
                    "-thread_queue_size",
                    "1024",
                    "-f",
                    "pulse",
                    "-i",
                    "@DEFAULT_SOURCE@",
                ])
                .args([
                    "-filter_complex",
                    "[1:a][2:a]amix=inputs=2:normalize=0[a]",
                    "-map",
                    "[a]",
                ]);
        } else {
            command.args(["-map", "1:a"]);
        }
        command
            .args([
                "-map",
                "0:v",
                "-vf",
                &format!(
                    "fps={},scale={width}:{height},setsar=1,{}",
                    config.fps,
                    encoder.filter()
                ),
            ])
            .args(encoder.video_args(config))
            .args(["-c:a", "aac", "-b:a", "160k"])
            .args([
                "-f",
                "segment",
                "-segment_format",
                "mpegts",
                "-segment_time",
                "1",
            ])
            // Margen de archivos para que no se pisen mientras se unen.
            .args(["-segment_wrap", &(keep + 10).to_string()])
            .args([
                "-segment_list_type",
                "csv",
                "-segment_list_size",
                &keep.to_string(),
            ])
            .arg("-segment_list")
            .arg(dir.join(LIST))
            .arg(dir.join("%04d.ts"));

        let child = Guarded::spawn(command, crate::cache_dir()?.join("recorder.log"))?;
        let mut recorder = Self {
            child,
            dir,
            monitor: monitor.clone(),
            monitor_name: config.monitor.clone(),
            clips_dir: config.clips_dir()?,
            seconds: config.buffer_seconds,
        };
        recorder.wait_for_new_segment("")?;
        Ok(recorder)
    }

    fn list(&self) -> String {
        fs::read_to_string(self.dir.join(LIST)).unwrap_or_default()
    }

    /// Espera a que se cierre un segmento; devuelve la lista actualizada.
    fn wait_for_new_segment(&mut self, before: &str) -> Result<String> {
        let start = Instant::now();
        loop {
            let list = self.list();
            if list != before && !segments::covering(&list, 1.0).is_empty() {
                return Ok(list);
            }
            self.child.check()?;
            ensure!(
                start.elapsed() < START_TIMEOUT,
                t!(
                    "FFmpeg no está produciendo vídeo",
                    "FFmpeg is not producing video"
                )
            );
            thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Recorder for Ffmpeg {
    fn save(&mut self) -> Result<PathBuf> {
        // Hasta 1 s de espera, para incluir el instante en que se pulsó la tecla.
        let list = self.wait_for_new_segment(&self.list())?;
        // Los segmentos comparten reloj, así que basta con leerlos seguidos. El
        // demuxer «concat» sumaría duraciones y dejaría un salto en cada unión.
        let names = segments::covering(&list, self.seconds.into());
        let files: Vec<_> = names
            .iter()
            .map(|name| self.dir.join(name).to_string_lossy().into_owned())
            .collect();
        let input = format!("concat:{}", files.join("|"));

        let path = clip::new_path(&self.clips_dir);
        let output = path.to_string_lossy();
        let args = [
            "-hide_banner",
            "-nostdin",
            "-loglevel",
            "error",
            "-n",
            "-i",
            &input,
            "-c",
            "copy",
            "-movflags",
            "+faststart",
            &output,
        ];
        let out = process::run("ffmpeg", &args, Duration::from_secs(20))?;
        ensure!(
            out.status.success(),
            "FFmpeg no pudo unir el clip: {}",
            out.stderr.trim()
        );
        clip::ensure_not_empty(&path)?;
        Ok(path)
    }

    fn check(&mut self) -> Result<()> {
        // x11grab graba una zona fija: si un juego cambia la resolución, hay que empezar de nuevo.
        let now = monitors::select(self.monitor_name.as_deref())?;
        ensure!(now == self.monitor, ScreenChanged);
        self.child.check()
    }
}

impl Drop for Ffmpeg {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}
