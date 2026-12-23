//! Sonido corto de confirmación: dentro del juego no se ve nada más.

use std::{fs, path::PathBuf};

use anyhow::Result;

const RATE: u32 = 48_000;

#[derive(Debug, Clone, Copy)]
pub enum Sound {
    /// Notas ascendentes.
    Saved,
    /// Notas descendentes.
    Failed,
}

pub struct Chime {
    saved: PathBuf,
    failed: PathBuf,
}

impl Chime {
    pub fn new() -> Result<Self> {
        let dir = crate::cache_dir()?;
        let (saved, failed) = (dir.join("saved.wav"), dir.join("failed.wav"));
        fs::write(&saved, wav(880.0, 1318.5))?;
        fs::write(&failed, wav(440.0, 277.2))?;
        Ok(Self { saved, failed })
    }

    fn file(&self, sound: Sound) -> &PathBuf {
        match sound {
            Sound::Saved => &self.saved,
            Sound::Failed => &self.failed,
        }
    }

    /// Suena sin bloquear a quien llama.
    #[cfg(target_os = "linux")]
    pub fn play(&self, sound: Sound) -> Result<()> {
        use std::process::{Command, Stdio};
        for player in ["pw-play", "paplay", "aplay"] {
            let spawned = Command::new(player)
                .arg(self.file(sound))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            if let Ok(mut child) = spawned {
                // Se recoge al terminar para no dejar procesos zombis.
                std::thread::spawn(move || child.wait());
                return Ok(());
            }
        }
        anyhow::bail!("no hay reproductor de sonido (pw-play, paplay o aplay)")
    }

    #[cfg(windows)]
    pub fn play(&self, sound: Sound) -> Result<()> {
        use windows::{
            Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT},
            core::PCWSTR,
        };
        let path = crate::wide(self.file(sound).as_os_str());
        let flags = SND_ASYNC | SND_FILENAME | SND_NODEFAULT;
        let ok = unsafe { PlaySoundW(PCWSTR(path.as_ptr()), None, flags) };
        anyhow::ensure!(ok.as_bool(), "Windows no pudo reproducir el sonido");
        Ok(())
    }
}

/// Dos notas seguidas, mono de 16 bits.
fn wav(first: f32, second: f32) -> Vec<u8> {
    let note = |hz: f32, seconds: f32| {
        let total = (RATE as f32 * seconds) as u32;
        (0..total).map(move |i| {
            let t = i as f32 / RATE as f32;
            // Entrada y salida suaves para que no chasquee.
            let volume = (t / 0.005).min(1.0) * (1.0 - i as f32 / total as f32);
            ((t * hz * std::f32::consts::TAU).sin() * volume * 0.35 * f32::from(i16::MAX)) as i16
        })
    };
    let samples: Vec<u8> = note(first, 0.09)
        .chain(note(second, 0.18))
        .flat_map(i16::to_le_bytes)
        .collect();
    let size = samples.len() as u32;

    let mut out = Vec::with_capacity(44 + samples.len());
    out.extend(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes()); // PCM
    out.extend(1u16.to_le_bytes()); // mono
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    out.extend(samples);
    out
}
