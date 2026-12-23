//! Búfer en memoria de un MPEG-TS: lo corta en los fotogramas clave y descarta lo antiguo.

use std::{collections::VecDeque, sync::Arc};

const PACKET: usize = 188;
const TICKS: f64 = 90_000.0;
/// Las marcas de tiempo tienen 33 bits: vuelven a cero cada 26 horas.
const WRAP: u64 = 1 << 33;

struct Segment {
    start: u64,
    data: Arc<[u8]>,
}

pub struct Buffer {
    seconds: f64,
    /// Bytes de un paquete todavía incompleto.
    partial: Vec<u8>,
    /// Tablas que describen las pistas; hacen falta al principio de cada clip.
    pat: Vec<u8>,
    pmt: Vec<u8>,
    segments: VecDeque<Segment>,
    /// Segmento que se está recibiendo.
    open: Vec<u8>,
    open_start: Option<u64>,
    /// Hasta dónde llega el último fotograma completo de `open`.
    open_complete: usize,
    /// Marca del último fotograma recibido, quizá a medias.
    receiving: Option<u64>,
    latest: Option<u64>,
}

impl Buffer {
    pub fn new(seconds: u32) -> Self {
        Self {
            seconds: seconds.into(),
            partial: Vec::new(),
            pat: Vec::new(),
            pmt: Vec::new(),
            segments: VecDeque::new(),
            open: Vec::new(),
            open_start: None,
            open_complete: 0,
            receiving: None,
            latest: None,
        }
    }

    pub fn push(&mut self, mut bytes: &[u8]) {
        if !self.partial.is_empty() {
            let missing = (PACKET - self.partial.len()).min(bytes.len());
            self.partial.extend_from_slice(&bytes[..missing]);
            bytes = &bytes[missing..];
            if self.partial.len() < PACKET {
                return;
            }
            let packet = std::mem::take(&mut self.partial);
            self.packet(&packet);
        }
        let (packets, rest) = bytes.as_chunks::<PACKET>();
        for packet in packets {
            self.packet(packet);
        }
        self.partial.extend_from_slice(rest);
    }

    /// Segundo hasta el que hay vídeo completo, según el reloj de la grabación.
    pub fn has_reached(&self, second: f64) -> bool {
        let target = (second * TICKS) as u64 % WRAP;
        self.latest
            .is_some_and(|latest| elapsed(target, latest) < WRAP / 2)
    }

    pub fn is_empty(&self) -> bool {
        self.latest.is_none()
    }

    /// Los últimos segundos, listos para leerse seguidos. Empieza en un fotograma
    /// clave, así que puede durar algo más de lo pedido.
    pub fn last_seconds(&self) -> Vec<Arc<[u8]>> {
        let (Some(latest), Some(open_start)) = (self.latest, self.open_start) else {
            return Vec::new();
        };
        let mut chunks = vec![Arc::from(&self.open[..self.open_complete])];
        let mut start = open_start;
        for segment in self.segments.iter().rev() {
            if self.covers(start, latest) {
                break;
            }
            chunks.push(segment.data.clone());
            start = segment.start;
        }
        chunks.push([&self.pat[..], &self.pmt[..]].concat().into());
        chunks.reverse();
        chunks
    }

    fn covers(&self, start: u64, latest: u64) -> bool {
        let covered = elapsed(start, latest);
        covered < WRAP / 2 && covered as f64 >= self.seconds * TICKS
    }

    fn packet(&mut self, packet: &[u8]) {
        let pid = u16::from_be_bytes([packet[1] & 0x1f, packet[2]]);
        let starts = packet[1] & 0x40 != 0;
        let adaptation = packet[3] & 0x20 != 0;
        let payload_at = if adaptation {
            5 + usize::from(packet[4])
        } else {
            4
        };
        let payload = packet.get(payload_at..).unwrap_or_default();

        if pid == 0 {
            self.pat = packet.to_vec();
        } else if starts && Some(pid) == pmt_pid(&self.pat) {
            self.pmt = packet.to_vec();
        } else if starts && let Some(pts) = video_pts(payload) {
            let key = adaptation && packet[4] > 0 && packet[5] & 0x40 != 0;
            self.frame(pts, key);
        }
        if self.open_start.is_some() {
            self.open.extend_from_slice(packet);
        }
    }

    /// Empieza un fotograma, luego el anterior está completo.
    fn frame(&mut self, pts: u64, key: bool) {
        if let Some(previous) = self.receiving.replace(pts) {
            // Con fotogramas B, las marcas no llegan en orden.
            if self
                .latest
                .is_none_or(|latest| elapsed(latest, previous) < WRAP / 2)
            {
                self.latest = Some(previous);
            }
        }
        self.open_complete = self.open.len();
        if !key {
            if self.open_start.is_none() {
                self.receiving = None; // Sin fotograma clave no se puede ver.
            }
            return;
        }
        if let Some(start) = self.open_start.replace(pts) {
            self.segments.push_back(Segment {
                start,
                data: Arc::from(&self.open[..]),
            });
            self.open.clear();
            self.open_complete = 0;
        }
        let Some(latest) = self.latest else { return };
        while self
            .segments
            .get(1)
            .is_some_and(|second| self.covers(second.start, latest))
        {
            self.segments.pop_front();
        }
    }
}

fn elapsed(from: u64, to: u64) -> u64 {
    to.wrapping_sub(from) % WRAP
}

fn pmt_pid(pat: &[u8]) -> Option<u16> {
    // Cabecera (4), puntero (1), sección (8) y número de programa (2).
    let entry = pat.get(15..17)?;
    Some(u16::from_be_bytes([entry[0] & 0x1f, entry[1]]))
}

/// `None` si lo que empieza no es un fotograma de vídeo.
fn video_pts(pes: &[u8]) -> Option<u64> {
    let p = pes.get(..14)?;
    let is_video = p[..3] == [0, 0, 1] && p[3] & 0xf0 == 0xe0;
    (is_video && p[7] & 0x80 != 0).then(|| {
        u64::from(p[9] >> 1 & 7) << 30
            | u64::from(p[10]) << 22
            | u64::from(p[11] >> 1) << 15
            | u64::from(p[12]) << 7
            | u64::from(p[13] >> 1)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(pid: u16, starts: bool, key: bool, payload: &[u8]) -> Vec<u8> {
        let mut p = vec![0x47, (pid >> 8) as u8 | u8::from(starts) << 6, pid as u8];
        p.extend([0x30, 1, u8::from(key) << 6]);
        p.extend(payload);
        p.resize(PACKET, 0xff);
        p
    }

    fn pes(stream: u8, pts: u64) -> Vec<u8> {
        let mut p = vec![0, 0, 1, stream, 0, 0, 0x80, 0x80, 5];
        p.extend([
            (pts >> 29) as u8 & 0x0e | 0x21,
            (pts >> 22) as u8,
            (pts >> 14) as u8 | 1,
            (pts >> 7) as u8,
            (pts << 1) as u8 | 1,
        ]);
        p
    }

    /// Diez fotogramas por segundo, clave cada segundo, un paquete de sonido por fotograma.
    fn stream(from: u64, seconds: u64) -> Vec<u8> {
        let mut pat = vec![0x47, 0x40, 0, 0x10, 0];
        pat.extend([0, 0xb0, 13, 0, 1, 0xc1, 0, 0, 0, 1, 0xf0, 0]);
        pat.resize(PACKET, 0xff);
        let mut all = [pat, packet(0x1000, true, false, b"pmt")].concat();
        for i in 0..seconds * 10 {
            let pts = (from + i * 9_000) % WRAP;
            all.extend(packet(0x100, true, i % 10 == 0, &pes(0xe0, pts)));
            all.extend(packet(0x100, false, false, b"resto"));
            all.extend(packet(0x101, true, true, &pes(0xc0, pts)));
        }
        all
    }

    fn check(from: u64) {
        let mut buffer = Buffer::new(3);
        for piece in stream(from, 20).chunks(1000) {
            buffer.push(piece);
        }
        let start = from as f64 / TICKS;
        assert!(buffer.has_reached(start + 19.8));
        assert!(!buffer.has_reached(start + 19.95));
        assert!(buffer.segments.len() <= 4);

        let clip = buffer.last_seconds();
        assert_eq!(clip[0].len(), 2 * PACKET, "faltan las tablas");
        // Del segundo 16 al fotograma 19,8, cada uno con sus tres paquetes.
        let packets: usize = clip[1..].iter().map(|c| c.len() / PACKET).sum();
        assert_eq!(packets, 39 * 3);
        assert_eq!(video_pts(&clip[1][6..]), Some((from + 16 * 90_000) % WRAP));
    }

    #[test]
    fn keeps_the_last_seconds() {
        check(0);
    }

    #[test]
    fn survives_the_clock_wrapping() {
        check(WRAP - 17 * 90_000);
    }

    #[test]
    fn starts_at_a_key_frame() {
        let mut buffer = Buffer::new(3);
        // Sin las tablas ni el primer fotograma clave.
        buffer.push(&stream(0, 1)[5 * PACKET..]);
        assert!(buffer.is_empty() && buffer.last_seconds().is_empty());
    }
}
