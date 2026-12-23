use std::{process::ExitCode, time::Duration};

use fast_clip_core::{
    config::Config,
    encoder::{CPU_SPEED, Encoder, GPU_SPEED},
    process,
};
use fast_clip_platform::{gpu, hotkey::HotkeyListener, monitors};

#[derive(Default)]
struct Report {
    failed: bool,
}

impl Report {
    fn section(&self, title: &str) {
        println!("\n{title}");
    }
    fn ok(&self, name: &str, detail: impl std::fmt::Display) {
        println!("  ✓ {name}: {detail}");
    }
    fn note(&self, name: &str, detail: impl std::fmt::Display) {
        println!("  · {name}: {detail}");
    }
    fn fail(&mut self, name: &str, detail: impl std::fmt::Display) {
        self.failed = true;
        println!("  ✗ {name}: {detail}");
    }
}

/// Termina con código 1 si falta algo imprescindible.
pub fn run(config: &Config) -> ExitCode {
    let mut report = Report::default();

    report.section("Herramientas");
    let ffmpeg = version("ffmpeg", &["-version"]);
    match &ffmpeg {
        Some(version) => report.ok("FFmpeg", version),
        None => report.fail("FFmpeg", "no encontrado; instálalo y vuelve a probar"),
    }
    #[cfg(target_os = "linux")]
    match fast_clip_platform::recorder::GpuScreenRecorder::find() {
        Ok(gsr) if gsr.gpu => report.ok("gpu-screen-recorder", format!("graba con {}", gsr.vendor)),
        Ok(_) => report.note(
            "gpu-screen-recorder",
            "la GPU no codifica H.264 con su driver actual",
        ),
        Err(e) => report.note("gpu-screen-recorder", format!("{e:#}")),
    }

    let gpus = gpu::list();
    report.section("Tarjetas gráficas");
    for g in &gpus {
        let detail = if cfg!(windows) {
            format!("{}, tarjeta {}", g.driver, g.node)
        } else {
            format!("driver {}, {}", g.driver, g.node)
        };
        report.ok(&g.vendor.to_string(), detail);
    }
    if gpus.is_empty() {
        report.note("Ninguna", "se usará el procesador");
    }

    report.section("Pantallas");
    match monitors::list() {
        Ok(list) if !list.is_empty() => {
            for m in list {
                let primary = if m.primary { ", principal" } else { "" };
                report.ok(
                    &m.name,
                    format!(
                        "{}x{} a {:.0} Hz{primary}",
                        m.output_width, m.output_height, m.hz
                    ),
                );
            }
        }
        Ok(_) => report.fail("Pantallas", "ninguna activa"),
        Err(e) => report.fail("Pantallas", format!("{e:#}")),
    }

    report.section(&format!(
        "Codificadores H.264 de FFmpeg ({}p, {} FPS, {} Mbps)",
        config.height, config.fps, config.bitrate_mbps
    ));
    if ffmpeg.is_some() {
        check_encoders(config, &gpus, &mut report);
    } else {
        report.note("Omitido", "requiere FFmpeg");
    }

    report.section("Atajo y búfer");
    let wayland = std::env::var("XDG_SESSION_TYPE").is_ok_and(|s| s == "wayland");
    match HotkeyListener::start(config.hotkey) {
        Ok(_) if wayland => report.fail(
            "Atajo",
            "en Wayland solo llega desde ventanas XWayland; usa una sesión X11",
        ),
        Ok(_) => report.ok("Atajo", format!("{} disponible", config.hotkey)),
        Err(e) => report.fail("Atajo", format!("{e:#}")),
    }
    report.ok(
        "Búfer",
        format!(
            "{} s, unos {} MB de RAM",
            config.buffer_seconds,
            config.buffer_megabytes()
        ),
    );

    println!(
        "\n{}",
        if report.failed {
            "Hay problemas que resolver (✗)."
        } else {
            "Todo lo imprescindible funciona."
        }
    );
    if report.failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn check_encoders(config: &Config, gpus: &[gpu::Gpu], report: &mut Report) {
    let mut works = false;
    let test = |encoder: &Encoder, config: &Config, wanted: f32, report: &Report| {
        let name = match &encoder.device {
            Some(device) if cfg!(windows) => format!("{encoder} en la tarjeta {device}"),
            Some(device) => format!("{encoder} en {device}"),
            None => encoder.to_string(),
        };
        match encoder.test(config) {
            Ok(speed) if speed >= wanted => {
                report.ok(&name, format!("funciona, {speed:.1}x tiempo real"));
                true
            }
            Ok(speed) => {
                report.note(&name, format!("demasiado lento, {speed:.1}x tiempo real"));
                false
            }
            Err(e) => {
                report.note(&name, format!("no disponible ({e:#})"));
                false
            }
        }
    };
    for encoder in gpu::encoders(gpus) {
        works |= test(&encoder, config, GPU_SPEED, report);
    }
    for quality in config.qualities() {
        if quality != *config {
            report.note(
                "Más ligero",
                format!("{}p a {} FPS", quality.height, quality.fps),
            );
        }
        if test(&Encoder::CPU, &quality, CPU_SPEED, report) {
            works = true;
            break;
        }
    }
    if !works {
        report.fail("Codificador", "ninguno va con holgura en este equipo");
    }
}

fn version(program: &str, args: &[&str]) -> Option<String> {
    let out = process::run(program, args, Duration::from_secs(10)).ok()?;
    let line = out.stdout.lines().next()?;
    let line = line.split(" Copyright").next().unwrap_or(line);
    out.status.success().then(|| line.to_owned())
}
