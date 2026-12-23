//! Codificadores H.264 de FFmpeg. Que FFmpeg los liste no implica que funcionen
//! (depende de GPU y driver), así que se prueban codificando de verdad.

use std::{fmt, time::Duration};

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::{config::Config, process};

/// Lo que elige el usuario.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Preference {
    /// La GPU si se puede; si no, el procesador.
    #[default]
    Auto,
    Cpu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Nvenc,
    Amf,
    QuickSync,
    Vaapi,
    /// Algunas Intel modernas solo ofrecen este modo.
    VaapiLowPower,
    Cpu,
}

/// Un codificador en una GPU concreta: puede haber varias.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Encoder {
    pub kind: Kind,
    /// Nodo de la GPU, p. ej. /dev/dri/renderD128. Solo VAAPI y QuickSync.
    pub device: Option<String>,
}

const TEST_SECONDS: u32 = 5;
/// Velocidad mínima, en múltiplos del tiempo real.
pub const GPU_SPEED: f32 = 1.0;
/// El procesador lo comparte con el juego: necesita margen.
pub const CPU_SPEED: f32 = 2.0;

impl Encoder {
    pub const CPU: Self = Self {
        kind: Kind::Cpu,
        device: None,
    };

    pub fn new(kind: Kind) -> Self {
        Self { kind, device: None }
    }

    pub fn on(kind: Kind, device: &str) -> Self {
        Self {
            kind,
            device: Some(device.to_owned()),
        }
    }

    fn ffmpeg_name(&self) -> &'static str {
        match self.kind {
            Kind::Nvenc => "h264_nvenc",
            Kind::Amf => "h264_amf",
            Kind::QuickSync => "h264_qsv",
            Kind::Vaapi | Kind::VaapiLowPower => "h264_vaapi",
            Kind::Cpu => "libx264",
        }
    }

    /// Opciones que van antes de las entradas.
    pub fn device_args(&self) -> Vec<String> {
        let option = match self.kind {
            Kind::Vaapi | Kind::VaapiLowPower => "-vaapi_device",
            Kind::QuickSync => "-qsv_device",
            _ => return Vec::new(),
        };
        self.device
            .iter()
            .flat_map(|device| [option.to_owned(), device.clone()])
            .collect()
    }

    /// Filtro final que deja la imagen en el formato que espera el codificador.
    pub fn filter(&self) -> &'static str {
        match self.kind {
            Kind::Vaapi | Kind::VaapiLowPower => "format=nv12,hwupload",
            _ => "format=nv12",
        }
    }

    /// Codificador y calidad, con un fotograma clave por segundo.
    pub fn video_args(&self, config: &Config) -> Vec<String> {
        let rate = format!("{}M", config.bitrate_mbps);
        let keyframes = config.fps.to_string();
        let mut args = vec!["-c:v", self.ffmpeg_name(), "-b:v", &rate, "-maxrate", &rate];
        args.extend(["-bufsize", &rate, "-g", &keyframes]);
        match self.kind {
            Kind::Cpu => args.extend(["-preset", "veryfast"]),
            Kind::VaapiLowPower => args.extend(["-low_power", "1"]),
            _ => {}
        }
        args.into_iter().map(Into::into).collect()
    }

    fn test_args(&self, config: &Config) -> Vec<String> {
        let mut args: Vec<String> = ["-hide_banner", "-nostdin", "-loglevel", "error"]
            .map(Into::into)
            .into();
        args.extend(self.device_args());
        let width = (config.height * 16 / 9).next_multiple_of(2);
        args.extend([
            "-f".into(),
            "lavfi".into(),
            "-i".into(),
            format!(
                "testsrc2=size={width}x{}:rate={}:duration={TEST_SECONDS}",
                config.height, config.fps
            ),
            "-vf".into(),
            self.filter().into(),
        ]);
        args.extend(self.video_args(config));
        args.extend(["-f", "null", "-"].map(Into::into));
        args
    }

    /// Codifica unos segundos de imagen sintética con la calidad configurada.
    /// Devuelve cuántas veces más rápido que en tiempo real ha ido.
    pub fn test(&self, config: &Config) -> Result<f32> {
        let args = self.test_args(config);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        // Pasado este tiempo ya es demasiado lento: no hace falta esperar más.
        let limit = Duration::from_secs(u64::from(TEST_SECONDS) + 3);
        let out = process::run("ffmpeg", &args, limit)?;
        if !out.status.success() {
            bail!(
                "{}",
                out.stderr
                    .lines()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or("error sin detalles")
            );
        }
        Ok(TEST_SECONDS as f32 / out.elapsed.as_secs_f32())
    }
}

impl fmt::Display for Encoder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.kind {
            Kind::Nvenc => "Nvidia (NVENC)",
            Kind::Amf => "AMD (AMF)",
            Kind::QuickSync => "Intel (QuickSync)",
            Kind::Vaapi => "Tarjeta gráfica (VAAPI)",
            Kind::VaapiLowPower => "Tarjeta gráfica (VAAPI de bajo consumo)",
            Kind::Cpu => "Procesador",
        })
    }
}

/// El primero que funciona a tiempo real.
pub fn pick(encoders: &[Encoder], test: impl Fn(&Encoder) -> Result<f32>) -> Option<Encoder> {
    encoders
        .iter()
        .find(|e| test(e).is_ok_and(|speed| speed >= GPU_SPEED))
        .cloned()
}

/// La mejor calidad que el procesador aguanta: la pedida o una más baja.
/// Si ninguna va con holgura, vale la más baja que llegue a tiempo real.
pub fn cpu_quality(config: &Config, test: impl Fn(&Config) -> Result<f32>) -> Option<Config> {
    let mut last = None;
    for quality in config.qualities() {
        match test(&quality) {
            Ok(speed) if speed >= CPU_SPEED => return Some(quality),
            Ok(speed) if speed >= 1.0 => last = Some(quality),
            _ => {}
        }
    }
    last
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardware_encoders_use_their_gpu() {
        let config = Config::default();
        let args = Encoder::on(Kind::Vaapi, "/dev/dri/renderD129")
            .test_args(&config)
            .join(" ");
        assert!(args.contains("-vaapi_device /dev/dri/renderD129") && args.contains("hwupload"));
        assert!(args.contains("size=1920x1080:rate=60") && !args.contains("low_power"));
        let args = Encoder::on(Kind::QuickSync, "/dev/dri/renderD128")
            .test_args(&config)
            .join(" ");
        assert!(args.contains("-qsv_device /dev/dri/renderD128") && !args.contains("hwupload"));
    }

    #[test]
    fn picks_the_first_that_really_works() {
        let all = [Kind::Nvenc, Kind::Vaapi, Kind::QuickSync].map(Encoder::new);
        let picked = pick(&all, |e| match e.kind {
            Kind::Nvenc => bail!("sin driver"),
            Kind::Vaapi => Ok(0.6),
            _ => Ok(3.0),
        });
        assert_eq!(picked, Some(Encoder::new(Kind::QuickSync)));
        assert_eq!(pick(&all, |_| bail!("nada")), None);
    }

    #[test]
    fn slow_cpu_lowers_quality() {
        // Velocidad inversamente proporcional a los píxeles por segundo.
        let cpu = |power: f32| {
            cpu_quality(&Config::default(), |c| {
                Ok(power * (1080.0 * 1080.0 * 60.0) / (c.height * c.height * c.fps) as f32)
            })
            .map(|c| (c.height, c.fps))
        };
        assert_eq!(cpu(5.0), Some((1080, 60)));
        assert_eq!(cpu(1.2), Some((720, 60)));
        assert_eq!(cpu(0.5), Some((720, 30)));
        assert_eq!(cpu(0.12), Some((480, 30)));
        assert_eq!(cpu(0.01), None);
    }
}
