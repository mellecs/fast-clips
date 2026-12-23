//! Sonido del sistema (WASAPI en modo loopback) y micrófono, mezclados en un
//! flujo continuo: si no suena nada, Windows no entrega datos y se rellena con silencio.

use std::{
    collections::VecDeque,
    io::Write,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::Result;
use windows::Win32::{
    Media::Audio::{
        AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR, AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
        AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, EDataFlow, IAudioCaptureClient, IAudioClient,
        IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, eCapture, eConsole,
        eRender,
    },
    System::{
        Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree},
        Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
    },
};

pub const RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;

/// Lo que se espera a los datos de Windows antes de dar un instante por cerrado.
const MARGIN: u64 = RATE as u64 / 10;
/// Desfase a partir del cual se recoloca el sonido de golpe.
const JUMP: i64 = RATE as i64 / 20;
/// Desfase que se corrige muestra a muestra, sin que se oiga.
const DRIFT: i64 = RATE as i64 / 1000;
const CHECK_DEVICE: Duration = Duration::from_secs(1);

/// Instante cero de la grabación en los dos relojes que hacen falta.
#[derive(Clone, Copy)]
pub struct Clock {
    /// Contador de rendimiento, en unidades de 100 ns, como lo da WASAPI.
    counter: u64,
    /// Hora del sistema en microsegundos, como la da FFmpeg.
    pub unix_micros: u128,
}

impl Clock {
    pub fn now() -> Self {
        Self {
            counter: counter(),
            unix_micros: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_micros(),
        }
    }

    pub fn seconds(&self) -> f64 {
        (counter() - self.counter) as f64 / 1e7
    }

    fn frame_at(&self, counter: u64) -> u64 {
        counter.saturating_sub(self.counter) * u64::from(RATE) / 10_000_000
    }
}

fn counter() -> u64 {
    let (mut value, mut frequency) = (0, 0);
    // SAFETY: solo escriben en las variables que reciben; no fallan desde Windows XP.
    unsafe {
        let _ = QueryPerformanceCounter(&mut value);
        let _ = QueryPerformanceFrequency(&mut frequency);
    }
    (value as u128 * 10_000_000 / frequency.max(1) as u128) as u64
}

/// Escribe en `output` muestras f32 a tiempo real hasta que se cierre.
pub fn feed(mut output: impl Write + Send + 'static, clock: Clock, microphone: bool) -> Result<()> {
    thread::Builder::new().name("audio".into()).spawn(move || {
        // SAFETY: este hilo no usa COM para nada más.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut sources = vec![Source::new(eRender)];
        if microphone {
            sources.push(Source::new(eCapture));
        }
        let mut mixer = Mixer::default();
        loop {
            for source in &mut sources {
                source.poll(&clock, &mut mixer);
            }
            let ready = clock.frame_at(counter()).saturating_sub(MARGIN);
            if output.write_all(&mixer.take_until(ready)).is_err() {
                return; // El grabador se ha cerrado.
            }
            thread::sleep(Duration::from_millis(10));
        }
    })?;
    Ok(())
}

/// Suma varias fuentes sobre una misma línea de tiempo.
#[derive(Default)]
struct Mixer {
    /// Posición de la primera muestra pendiente.
    first: u64,
    pending: VecDeque<[f32; CHANNELS]>,
}

impl Mixer {
    fn add(&mut self, at: u64, frames: impl Iterator<Item = [f32; CHANNELS]>) {
        for (position, frame) in (at..).zip(frames) {
            let Some(i) = position.checked_sub(self.first) else {
                continue; // Llega tarde: ese instante ya se ha enviado.
            };
            let i = i as usize;
            if i >= self.pending.len() {
                self.pending.resize(i + 1, [0.0; CHANNELS]);
            }
            for (sum, sample) in self.pending[i].iter_mut().zip(frame) {
                *sum += sample;
            }
        }
    }

    fn take_until(&mut self, end: u64) -> Vec<u8> {
        let count = end.saturating_sub(self.first) as usize;
        if count > self.pending.len() {
            self.pending.resize(count, [0.0; CHANNELS]);
        }
        self.first += count as u64;
        self.pending
            .drain(..count)
            .flatten()
            .flat_map(|sample| sample.clamp(-1.0, 1.0).to_le_bytes())
            .collect()
    }
}

struct Source {
    flow: EDataFlow,
    device: Option<Device>,
    next_check: Instant,
}

struct Device {
    id: String,
    client: IAudioClient,
    capture: IAudioCaptureClient,
    /// Dónde va la próxima muestra.
    next: Option<u64>,
}

impl Source {
    fn new(flow: EDataFlow) -> Self {
        Self {
            flow,
            device: None,
            next_check: Instant::now(),
        }
    }

    /// Sin dispositivo queda en silencio y lo vuelve a intentar cada segundo.
    fn poll(&mut self, clock: &Clock, mixer: &mut Mixer) {
        if Instant::now() >= self.next_check {
            self.next_check = Instant::now() + CHECK_DEVICE;
            // El usuario puede cambiar de altavoces a auriculares en plena partida.
            let current = self.device.as_ref().map(|d| d.id.as_str());
            match default_device(self.flow) {
                Ok((_, id)) if current == Some(&id) => {}
                Ok((device, id)) => self.device = Device::open(self.flow, &device, id).ok(),
                Err(_) => self.device = None,
            }
        }
        if let Some(device) = &mut self.device
            && device.read(clock, mixer).is_err()
        {
            self.device = None;
        }
    }
}

fn default_device(flow: EDataFlow) -> Result<(IMMDevice, String)> {
    // SAFETY: COM está iniciado en este hilo y el texto se copia antes de liberarlo.
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = all.GetDefaultAudioEndpoint(flow, eConsole)?;
        let id = device.GetId()?;
        let text = id.to_string();
        CoTaskMemFree(Some(id.0.cast()));
        Ok((device, text?))
    }
}

impl Device {
    fn open(flow: EDataFlow, device: &IMMDevice, id: String) -> Result<Self> {
        const FLOAT: u16 = 3;
        let align = (CHANNELS * size_of::<f32>()) as u16;
        let format = WAVEFORMATEX {
            wFormatTag: FLOAT,
            nChannels: CHANNELS as u16,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * u32::from(align),
            nBlockAlign: align,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        // Windows convierte desde el formato del dispositivo.
        let mut flags =
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        if flow == eRender {
            flags |= AUDCLNT_STREAMFLAGS_LOOPBACK;
        }
        // SAFETY: `format` vive durante toda la llamada.
        unsafe {
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let one_second = 10_000_000;
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                flags,
                one_second,
                0,
                &format,
                None,
            )?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self {
                id,
                client,
                capture,
                next: None,
            })
        }
    }

    fn read(&mut self, clock: &Clock, mixer: &mut Mixer) -> Result<()> {
        // SAFETY: los datos se leen entre GetBuffer y ReleaseBuffer, y `count` es su tamaño.
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut count, mut flags, mut time) = (std::ptr::null_mut(), 0, 0, 0);
                self.capture
                    .GetBuffer(&mut data, &mut count, &mut flags, None, Some(&mut time))?;
                let has = |flag: i32| flags & flag as u32 != 0;
                let measured =
                    (!has(AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0)).then(|| clock.frame_at(time));
                let (at, skip) = place(self.next, measured);
                if let Some(at) = at {
                    if !has(AUDCLNT_BUFFERFLAGS_SILENT.0) && !data.is_null() {
                        let samples: &[[f32; CHANNELS]] =
                            std::slice::from_raw_parts(data.cast(), count as usize);
                        // Repetir o saltar una muestra sigue la deriva entre relojes.
                        let repeated = samples.first().filter(|_| skip < 0);
                        let rest = samples.iter().skip(skip.max(0) as usize);
                        mixer.add(at, repeated.into_iter().chain(rest).copied());
                    }
                    self.next = Some((at + u64::from(count)).saturating_add_signed(-skip));
                }
                self.capture.ReleaseBuffer(count)?;
            }
        }
        Ok(())
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: el cliente sigue vivo.
        let _ = unsafe { self.client.Stop() };
    }
}

/// Posición de un paquete y cuántas muestras saltar (−1: repetir una). Se colocan
/// seguidos mientras el reloj no diga lo contrario, para no dejar chasquidos.
fn place(next: Option<u64>, measured: Option<u64>) -> (Option<u64>, i64) {
    let (Some(next), Some(measured)) = (next, measured) else {
        return (measured.or(next), 0);
    };
    let late = measured as i64 - next as i64;
    if late.abs() > JUMP {
        (Some(measured), 0)
    } else if late.abs() > DRIFT {
        (Some(next), -late.signum())
    } else {
        (Some(next), 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixes_and_fills_with_silence() {
        let mut mixer = Mixer::default();
        mixer.add(2, [[0.5, 0.25]; 2].into_iter());
        mixer.add(3, [[0.75, 0.25]; 1].into_iter());
        let samples = |bytes: Vec<u8>| -> Vec<f32> {
            bytes
                .as_chunks()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b))
                .collect()
        };
        assert_eq!(
            samples(mixer.take_until(5)),
            [0.0, 0.0, 0.0, 0.0, 0.5, 0.25, 1.0, 0.5, 0.0, 0.0]
        );
        // Lo que llega tarde se descarta, sin mover lo demás.
        mixer.add(4, [[0.1, 0.1], [0.2, 0.2]].into_iter());
        assert_eq!(samples(mixer.take_until(6)), [0.2, 0.2]);
        assert!(mixer.take_until(3).is_empty());
    }

    #[test]
    fn follows_the_clock_without_clicks() {
        assert_eq!(place(None, Some(100)), (Some(100), 0));
        assert_eq!(place(Some(100), None), (Some(100), 0));
        assert_eq!(place(Some(100), Some(130)), (Some(100), 0));
        assert_eq!(place(Some(100), Some(200)), (Some(100), -1));
        assert_eq!(place(Some(200), Some(100)), (Some(200), 1));
        assert_eq!(place(Some(100), Some(48_000)), (Some(48_000), 0));
    }
}
