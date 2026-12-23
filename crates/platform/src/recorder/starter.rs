//! Pone en marcha un plan de grabación. Recuerda lo que ya ha comprobado, para
//! no repetir las pruebas cada vez que cambia la resolución.

use anyhow::{Context, Result};
use fast_clip_core::{
    config::Config,
    encoder::{self, Encoder},
    t,
};

#[cfg(target_os = "linux")]
use super::gsr;
use super::{Backend, Plan, Started, ffmpeg::Ffmpeg};
use crate::{gpu, monitors};

type Quality = (u32, u32, u32);

/// Solo guarda los aciertos: un fallo puede ser pasajero, p. ej. al encender el equipo.
#[derive(Default)]
pub struct Starter {
    #[cfg(target_os = "linux")]
    program: Option<gsr::Program>,
    gpu: Option<(Quality, Encoder)>,
    cpu: Option<(Quality, Quality)>,
}

impl Starter {
    /// Al soltar el grabador se detiene. Debe llamarse desde un hilo que dure tanto
    /// como la grabación: Linux mata a los procesos hijos cuando ese hilo termina.
    pub fn start(&mut self, plan: Plan, config: &Config) -> Result<Started> {
        let monitor = monitors::select(config.monitor.as_deref())?;
        std::fs::create_dir_all(config.clips_dir()?)?;
        #[cfg(target_os = "linux")]
        if plan.backend == Backend::GpuScreenRecorder
            && self.program.as_ref().is_none_or(|p| !p.gpu)
        {
            self.program = Some(gsr::Program::find()?);
        }

        let (encoder, config) = if plan.gpu {
            let encoder = match plan.backend {
                Backend::GpuScreenRecorder => None,
                Backend::Ffmpeg => Some(self.gpu_encoder(config)?),
            };
            (encoder, config.clone())
        } else {
            (Some(Encoder::CPU), self.cpu_quality(config)?)
        };
        let config = &config;
        let size = config.video_size(monitor.output_width.into(), monitor.output_height.into());

        #[cfg(target_os = "linux")]
        let program = self.program.as_ref();
        #[cfg(windows)]
        let program = None::<()>;
        let (recorder, who): (Box<dyn super::Recorder>, _) = match (plan.backend, program) {
            #[cfg(target_os = "linux")]
            (Backend::GpuScreenRecorder, Some(program)) => {
                anyhow::ensure!(
                    !plan.gpu || program.gpu,
                    t!(
                        "la GPU no codifica H.264 con su driver actual",
                        "the GPU cannot encode H.264 with its current driver"
                    )
                );
                let who = if plan.gpu {
                    program.vendor.clone()
                } else {
                    Encoder::CPU.to_string()
                };
                let recorder = gsr::Gsr::start(config, &monitor, size, program, plan.gpu)?;
                (Box::new(recorder), who)
            }
            _ => {
                let encoder = encoder.with_context(|| t!("sin codificador", "no encoder"))?;
                let who = encoder.to_string();
                match Ffmpeg::start(config, &monitor, size, &encoder) {
                    Ok(recorder) => (Box::new(recorder), who),
                    Err(e) => {
                        self.gpu = None; // Puede haber dejado de funcionar.
                        return Err(e);
                    }
                }
            }
        };
        let (width, height) = size;
        Ok(Started {
            recorder,
            description: format!("{who} · {width}x{height} · {} FPS", config.fps),
        })
    }

    fn gpu_encoder(&mut self, config: &Config) -> Result<Encoder> {
        let quality = quality(config);
        if let Some((known, encoder)) = &self.gpu
            && *known == quality
        {
            return Ok(encoder.clone());
        }
        let encoder = encoder::pick(&gpu::encoders(&gpu::list()), |e| e.test(config))
            .with_context(|| {
                t!(
                    "ninguna GPU codifica H.264 a esta calidad",
                    "no GPU can encode H.264 at this quality"
                )
            })?;
        self.gpu = Some((quality, encoder.clone()));
        Ok(encoder)
    }

    /// Configuración con la calidad que aguanta el procesador.
    fn cpu_quality(&mut self, config: &Config) -> Result<Config> {
        let wanted = quality(config);
        let (height, fps, bitrate_mbps) = match &self.cpu {
            Some((known, best)) if *known == wanted => *best,
            _ => {
                let best =
                    encoder::cpu_quality(config, |c| Encoder::CPU.test(c)).with_context(|| {
                        t!(
                            "el procesador no llega ni a la calidad mínima",
                            "the processor cannot keep up even at the lowest quality"
                        )
                    })?;
                let best = quality(&best);
                self.cpu = Some((wanted, best));
                best
            }
        };
        Ok(Config {
            height,
            fps,
            bitrate_mbps,
            ..config.clone()
        })
    }
}

fn quality(config: &Config) -> Quality {
    (config.height, config.fps, config.bitrate_mbps)
}
