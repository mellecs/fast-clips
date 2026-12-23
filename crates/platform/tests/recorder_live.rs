//! Graba tu pantalla de verdad unos segundos; los clips se borran al acabar.
//! cargo test -p fast-clip-platform --test recorder_live -- --ignored --test-threads=1

use std::{
    fs,
    thread::sleep,
    time::{Duration, Instant},
};

use fast_clip_core::{config::Config, process};
use fast_clip_platform::recorder::{Backend, Plan, Starter};

fn records_and_saves(backend: Backend, gpu: bool) {
    // En la carpeta personal: el Flatpak no ve el /tmp del sistema.
    let dir = fast_clip_platform::cache_dir()
        .unwrap()
        .join(format!("test-{backend:?}-{gpu}"));
    let config = Config {
        buffer_seconds: 5,
        clips_dir: Some(dir.clone()),
        ..Config::default()
    };
    let started = Starter::default()
        .start(Plan { backend, gpu }, &config)
        .unwrap();
    println!("{}", started.description);
    let mut recorder = started.recorder;
    sleep(Duration::from_secs(8));

    let clips: Vec<_> = (0..2)
        .map(|_| {
            let start = Instant::now();
            let path = recorder.save().unwrap();
            println!("{backend:?}: guardado en {:?}", start.elapsed());
            path
        })
        .collect();
    recorder.check().unwrap();
    drop(recorder);

    assert_ne!(clips[0], clips[1]);
    for clip in &clips {
        let probe = |entry: &str, stream: &str| {
            let args = [
                "-v",
                "error",
                "-select_streams",
                stream,
                "-show_entries",
                entry,
                "-of",
                "csv=p=0",
                clip.to_str().unwrap(),
            ];
            process::run("ffprobe", &args, Duration::from_secs(10))
                .unwrap()
                .stdout
                .trim()
                .to_owned()
        };
        let duration: f64 = probe("format=duration", "v").parse().unwrap();
        println!(
            "{backend:?}: {duration} s, {}",
            probe("stream=codec_name,width,height,avg_frame_rate", "v")
        );
        assert!((4.5..=7.0).contains(&duration), "duración {duration}");
        assert!(probe("stream=codec_name", "v").contains("h264"));
        assert!(probe("stream=codec_name", "a").contains("aac"));
        if backend == Backend::Ffmpeg {
            // Graba a ritmo constante: si baja de 60, hay saltos en las uniones.
            let rate = probe("stream=avg_frame_rate", "v");
            let (frames, time) = rate.split_once('/').unwrap();
            let fps = frames.parse::<f64>().unwrap() / time.parse::<f64>().unwrap();
            assert!(fps > 59.5, "solo {fps:.1} FPS");
        }
        // Decodificar entero detecta uniones defectuosas.
        let out = process::run(
            "ffmpeg",
            &[
                "-v",
                "error",
                "-i",
                clip.to_str().unwrap(),
                "-f",
                "null",
                "-",
            ],
            Duration::from_secs(30),
        )
        .unwrap();
        assert!(
            out.status.success() && out.stderr.trim().is_empty(),
            "{}",
            out.stderr
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[cfg(target_os = "linux")]
#[ignore = "graba la pantalla"]
fn gpu_screen_recorder() {
    records_and_saves(Backend::GpuScreenRecorder, true);
}

#[test]
#[cfg(target_os = "linux")]
#[ignore = "graba la pantalla"]
fn gpu_screen_recorder_cpu() {
    records_and_saves(Backend::GpuScreenRecorder, false);
}

#[test]
#[ignore = "graba la pantalla"]
fn ffmpeg() {
    records_and_saves(Backend::Ffmpeg, true);
}

#[test]
#[ignore = "graba la pantalla"]
fn ffmpeg_cpu() {
    records_and_saves(Backend::Ffmpeg, false);
}
