//! Windows: FFmpeg captura y codifica en la GPU y entrega MPEG-TS por una
//! tubería. El búfer vive en la memoria de este proceso.

use std::{
    io::Read,
    path::PathBuf,
    process::{ChildStdout, Command},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use fast_clip_core::{
    clip,
    config::Config,
    encoder::{Encoder, Kind},
    mpegts::Buffer,
    process,
};

use super::{Recorder, ScreenChanged, child::Guarded};
use crate::{
    audio::{self, Clock},
    monitors::{self, Monitor},
};

const START_TIMEOUT: Duration = Duration::from_secs(10);
/// Lo que tarda como mucho en salir codificado el instante en que se pulsa la tecla.
const SAVE_WAIT: Duration = Duration::from_secs(2);

/// Cómo llegan los fotogramas al codificador, de mejor a peor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Capture {
    /// Sin salir de la GPU.
    Direct,
    /// Capturados y escalados en la GPU, pero codificados desde la RAM.
    Copied,
    /// Para FFmpeg anterior a la versión 8, sin `gfxcapture`.
    Duplication,
}

pub struct Ffmpeg {
    child: Guarded,
    buffer: Arc<Mutex<Buffer>>,
    clock: Clock,
    monitor: Monitor,
    monitor_name: Option<String>,
    clips_dir: PathBuf,
}

impl Ffmpeg {
    pub fn start(
        config: &Config,
        monitor: &Monitor,
        size: (u32, u32),
        encoder: &Encoder,
    ) -> Result<Self> {
        let mut result = Err(anyhow::anyhow!("sin forma de capturar"));
        for capture in [Capture::Direct, Capture::Copied, Capture::Duplication] {
            if capture == Capture::Direct && encoder.kind == Kind::Cpu {
                continue;
            }
            result = Self::start_with(capture, config, monitor, size, encoder);
            match &result {
                Ok(_) => break,
                Err(e) => eprintln!("Captura {capture:?}: {e:#}"),
            }
        }
        result
    }

    fn start_with(
        capture: Capture,
        config: &Config,
        monitor: &Monitor,
        size: (u32, u32),
        encoder: &Encoder,
    ) -> Result<Self> {
        // La duplicación solo funciona en la tarjeta a la que está conectada la pantalla.
        let adapter = match (&encoder.device, capture) {
            (Some(device), Capture::Direct | Capture::Copied) => device.clone(),
            _ => monitor.adapter.to_string(),
        };
        let clock = Clock::now();
        let mut command = Command::new("ffmpeg");
        command
            .args(["-hide_banner", "-loglevel", "error"])
            .args(["-init_hw_device", &format!("d3d11va=screen:{adapter}")])
            .args(["-filter_hw_device", "screen"])
            .args(["-probesize", "32", "-analyzeduration", "0"])
            .args(["-f", "f32le"])
            .args(["-ar", &audio::RATE.to_string()])
            .args(["-ac", &audio::CHANNELS.to_string(), "-i", "pipe:0"])
            .arg("-filter_complex")
            .arg(graph(capture, config.fps, monitor, size, encoder, &clock))
            .args(["-map", "[v]", "-map", "0:a"])
            .args(encoder.video_args(config))
            .args(["-c:a", "aac", "-b:a", "160k"])
            // Sin márgenes añadidos: las marcas de tiempo son las de `clock`.
            .args(["-muxdelay", "0", "-muxpreload", "0", "-flush_packets", "1"])
            .args(["-f", "mpegts", "pipe:1"]);

        let mut child = Guarded::spawn(command, crate::cache_dir()?.join("recorder.log"))?;
        let (input, output) = child
            .pipes()
            .with_context(|| fast_clip_core::t!("FFmpeg sin tuberías", "FFmpeg has no pipes"))?;
        audio::feed(input, clock, config.microphone)?;
        let buffer = Arc::new(Mutex::new(Buffer::new(config.buffer_seconds)));
        receive(output, buffer.clone())?;

        let mut recorder = Self {
            child,
            buffer,
            clock,
            monitor: monitor.clone(),
            monitor_name: config.monitor.clone(),
            clips_dir: config.clips_dir()?,
        };
        let start = Instant::now();
        while recorder.buffer().is_empty() {
            recorder.child.check()?;
            ensure!(
                start.elapsed() < START_TIMEOUT,
                fast_clip_core::t!(
                    "FFmpeg no está produciendo vídeo",
                    "FFmpeg is not producing video"
                )
            );
            thread::sleep(Duration::from_millis(20));
        }
        Ok(recorder)
    }

    fn buffer(&self) -> MutexGuard<'_, Buffer> {
        self.buffer.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn receive(mut output: ChildStdout, buffer: Arc<Mutex<Buffer>>) -> Result<()> {
    thread::Builder::new()
        .name("recorder".into())
        .spawn(move || {
            let mut bytes = vec![0; 256 * 1024];
            while let Ok(count @ 1..) = output.read(&mut bytes) {
                buffer
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(&bytes[..count]);
            }
        })?;
    Ok(())
}

fn graph(
    capture: Capture,
    fps: u32,
    monitor: &Monitor,
    (width, height): (u32, u32),
    encoder: &Encoder,
    clock: &Clock,
) -> String {
    let source = match capture {
        // Si el juego cambia la resolución, se adapta sin dejar de grabar.
        Capture::Direct | Capture::Copied => format!(
            "gfxcapture=hmonitor={}:max_framerate={fps}:width={width}:height={height}:\
             resize_mode=scale_aspect:scale_mode=bicubic",
            monitor.handle
        ),
        Capture::Duplication => format!("ddagrab=output_idx={}:framerate={fps}", monitor.output),
    };
    // El primer fotograma se coloca en el reloj común; el resto conserva su ritmo.
    let timing = format!(
        "setpts='if(eq(N,0),st(0,RTCTIME-{}));PTS-STARTPTS+ld(0)/1000000/TB',fps={fps}",
        clock.unix_micros
    );
    let delivery = match (capture, encoder.kind) {
        (Capture::Direct, Kind::QuickSync) => {
            ",hwmap=derive_device=qsv,vpp_qsv=format=nv12".to_owned()
        }
        (Capture::Direct, _) => String::new(),
        (Capture::Copied, _) => format!(",hwdownload,format=bgra,{}", encoder.filter()),
        (Capture::Duplication, _) => format!(
            ",hwdownload,format=bgra,scale={width}:{height},setsar=1,{}",
            encoder.filter()
        ),
    };
    format!("{source},{timing}{delivery}[v]")
}

impl Recorder for Ffmpeg {
    fn save(&mut self) -> Result<PathBuf> {
        let pressed = self.clock.seconds();
        let start = Instant::now();
        while !self.buffer().has_reached(pressed) {
            self.child.check()?;
            ensure!(
                start.elapsed() < SAVE_WAIT,
                fast_clip_core::t!("no está llegando vídeo", "no video is arriving")
            );
            thread::sleep(Duration::from_millis(10));
        }
        let video = self.buffer().last_seconds();

        let path = clip::new_path(&self.clips_dir);
        let output = path.to_string_lossy();
        let args = [
            "-hide_banner",
            "-loglevel",
            "error",
            "-n",
            "-f",
            "mpegts",
            "-i",
            "pipe:0",
            "-map",
            "0:v",
            "-map",
            "0:a",
            "-c",
            "copy",
            "-movflags",
            "+faststart",
            &output,
        ];
        let out = process::run_with_input("ffmpeg", &args, video, Duration::from_secs(20))?;
        ensure!(
            out.status.success(),
            "FFmpeg no pudo crear el clip: {}",
            out.stderr.trim()
        );
        clip::ensure_not_empty(&path)?;
        Ok(path)
    }

    fn check(&mut self) -> Result<()> {
        let running = self.child.check();
        let now = monitors::select(self.monitor_name.as_deref())?;
        // Un cambio de resolución no importa mientras FFmpeg siga grabando.
        let same = if running.is_ok() {
            now.name == self.monitor.name
        } else {
            now == self.monitor
        };
        ensure!(same, ScreenChanged);
        running
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_direct_path_stays_in_the_gpu() {
        let monitor = Monitor {
            name: "DISPLAY1".into(),
            x: 0,
            y: 0,
            width: 2560,
            height: 1440,
            output_width: 2560,
            output_height: 1440,
            hz: 144.0,
            primary: true,
            handle: 65537,
            adapter: 0,
            output: 1,
        };
        let graph = |capture, kind| {
            let encoder = Encoder::new(kind);
            graph(capture, 60, &monitor, (1920, 1080), &encoder, &Clock::now())
        };
        let direct = graph(Capture::Direct, Kind::Nvenc);
        assert!(direct.contains("hmonitor=65537") && direct.contains("width=1920:height=1080"));
        assert!(!direct.contains("hwdownload"));
        assert!(graph(Capture::Direct, Kind::QuickSync).contains("derive_device=qsv"));
        assert!(graph(Capture::Copied, Kind::Cpu).contains("hwdownload"));
        let old = graph(Capture::Duplication, Kind::Cpu);
        assert!(old.contains("output_idx=1") && old.contains("scale=1920:1080"));
    }
}
