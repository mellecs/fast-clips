//! Duración y miniaturas con las herramientas de FFmpeg.

use std::{path::Path, time::Duration};

use anyhow::{Context, Result, ensure};

use crate::{process, t};

const TIMEOUT: Duration = Duration::from_secs(20);

pub fn duration(clip: &Path) -> Result<f64> {
    let clip = clip.to_str().with_context(|| {
        t!(
            "ruta con caracteres no válidos",
            "path with invalid characters"
        )
    })?;
    let args = [
        "-v",
        "error",
        "-show_entries",
        "format=duration",
        "-of",
        "csv=p=0",
        clip,
    ];
    let out = process::run("ffprobe", &args, TIMEOUT)?;
    ensure!(out.status.success(), "ffprobe: {}", out.stderr.trim());
    out.stdout
        .trim()
        .parse()
        .with_context(|| t!("duración desconocida", "unknown duration"))
}

/// Fotograma cercano al final: la jugada suele estar justo antes de pulsar la tecla.
pub fn thumbnail(clip: &Path, output: &Path, duration: f64) -> Result<()> {
    let at = format!("{:.2}", duration * 0.85);
    let clip = clip.to_str().with_context(|| {
        t!(
            "ruta con caracteres no válidos",
            "path with invalid characters"
        )
    })?;
    let temporary = output.with_extension("tmp.jpg");
    let target = temporary.to_str().with_context(|| {
        t!(
            "ruta con caracteres no válidos",
            "path with invalid characters"
        )
    })?;
    // Un solo hilo, para no quitarle procesador al juego.
    let args = [
        "-nostdin",
        "-v",
        "error",
        "-y",
        "-threads",
        "1",
        "-ss",
        &at,
        "-i",
        clip,
        "-frames:v",
        "1",
        "-vf",
        "scale=640:360:force_original_aspect_ratio=increase:force_divisible_by=2,crop=640:360",
        "-q:v",
        "4",
        target,
    ];
    let out = process::run("ffmpeg", &args, TIMEOUT)?;
    ensure!(out.status.success(), "ffmpeg: {}", out.stderr.trim());
    std::fs::rename(&temporary, output)
        .with_context(|| t!("no se creó la miniatura", "the thumbnail was not created"))
}
