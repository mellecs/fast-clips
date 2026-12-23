//! Tarjetas gráficas del equipo y codificadores de FFmpeg que les corresponden.

use std::fmt;
#[cfg(target_os = "linux")]
use std::{fs, path::Path};

use fast_clip_core::encoder::{Encoder, Kind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gpu {
    pub vendor: Vendor,
    /// En Windows, el nombre de la tarjeta.
    pub driver: String,
    /// Nodo con el que se usa, p. ej. /dev/dri/renderD128. En Windows, su número.
    pub node: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vendor {
    Nvidia,
    Amd,
    Intel,
    Other,
}

impl Vendor {
    fn from_pci(id: u32) -> Self {
        match id {
            0x10de => Self::Nvidia,
            0x1002 => Self::Amd,
            0x8086 => Self::Intel,
            _ => Self::Other,
        }
    }
}

impl fmt::Display for Vendor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Nvidia => "Nvidia",
            Self::Amd => "AMD",
            Self::Intel => "Intel",
            Self::Other => "Otra",
        })
    }
}

#[cfg(windows)]
pub fn list() -> Vec<Gpu> {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
    };

    // SAFETY: llamadas sin punteros propios.
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return Vec::new();
    };
    (0..)
        .map_while(|i| Some((i, unsafe { factory.EnumAdapters1(i) }.ok()?)))
        .filter_map(|(i, card)| {
            let info = unsafe { card.GetDesc1() }.ok()?;
            let hardware = info.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0;
            hardware.then(|| Gpu {
                vendor: Vendor::from_pci(info.VendorId),
                driver: String::from_utf16_lossy(&info.Description)
                    .trim_end_matches('\0')
                    .to_owned(),
                node: i.to_string(),
            })
        })
        .collect()
}

#[cfg(target_os = "linux")]
pub fn list() -> Vec<Gpu> {
    read(Path::new("/sys/class/drm"))
}

#[cfg(target_os = "linux")]
fn read(drm: &Path) -> Vec<Gpu> {
    let Ok(entries) = fs::read_dir(drm) else {
        return Vec::new();
    };
    let mut gpus: Vec<Gpu> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            name.starts_with("renderD").then_some(())?;
            let device = entry.path().join("device");
            let vendor = fs::read_to_string(device.join("vendor")).unwrap_or_default();
            let uevent = fs::read_to_string(device.join("uevent")).unwrap_or_default();
            Some(Gpu {
                vendor: Vendor::from_pci(
                    u32::from_str_radix(vendor.trim().trim_start_matches("0x"), 16).unwrap_or(0),
                ),
                driver: uevent
                    .lines()
                    .find_map(|l| l.strip_prefix("DRIVER="))
                    .unwrap_or("desconocido")
                    .to_owned(),
                node: format!("/dev/dri/{name}"),
            })
        })
        .collect();
    gpus.sort_by(|a, b| a.node.cmp(&b.node));
    gpus
}

/// Codificadores por GPU que merece la pena probar, en orden de preferencia.
pub fn encoders(gpus: &[Gpu]) -> Vec<Encoder> {
    if cfg!(windows) {
        // El nodo es la tarjeta en la que se captura. Las integradas, al final.
        return [
            (Vendor::Nvidia, Kind::Nvenc),
            (Vendor::Amd, Kind::Amf),
            (Vendor::Intel, Kind::QuickSync),
        ]
        .into_iter()
        .flat_map(|(vendor, kind)| {
            gpus.iter()
                .filter(move |g| g.vendor == vendor)
                .map(move |g| Encoder::on(kind, &g.node))
        })
        .collect();
    }
    // NVENC no usa el nodo: se prueba siempre, y si no hay Nvidia falla al momento.
    let mut all = vec![Encoder::new(Kind::Nvenc)];
    let mut add = |kind, fits: fn(&Gpu) -> bool| {
        all.extend(
            gpus.iter()
                .filter(|g| fits(g))
                .map(|g| Encoder::on(kind, &g.node)),
        );
    };
    // El driver oficial de Nvidia no tiene VAAPI; el libre (nouveau), sí.
    add(Kind::Vaapi, |g| g.driver != "nvidia");
    add(Kind::VaapiLowPower, |g| g.vendor == Vendor::Intel);
    add(Kind::QuickSync, |g| g.vendor == Vendor::Intel);
    all
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn finds_every_gpu_of_a_hybrid_laptop() {
        let drm = std::env::temp_dir().join(format!("fast-clip-drm-{}", std::process::id()));
        for (name, vendor, driver) in [
            ("renderD129", "0x10de\n", "nvidia"),
            ("renderD128", "0x8086\n", "i915"),
            ("renderD130", "0x1002\n", "amdgpu"),
            ("card0", "0x8086\n", "i915"),
        ] {
            let device = drm.join(name).join("device");
            fs::create_dir_all(&device).unwrap();
            fs::write(device.join("vendor"), vendor).unwrap();
            fs::write(
                device.join("uevent"),
                format!("DRIVER={driver}\nPCI_ID=1:2\n"),
            )
            .unwrap();
        }
        let gpus = read(&drm);
        fs::remove_dir_all(&drm).unwrap();

        let vendors: Vec<_> = gpus.iter().map(|g| g.vendor).collect();
        assert_eq!(vendors, [Vendor::Intel, Vendor::Nvidia, Vendor::Amd]);
        assert_eq!(
            encoders(&gpus),
            [
                Encoder::new(Kind::Nvenc),
                Encoder::on(Kind::Vaapi, "/dev/dri/renderD128"),
                Encoder::on(Kind::Vaapi, "/dev/dri/renderD130"),
                Encoder::on(Kind::VaapiLowPower, "/dev/dri/renderD128"),
                Encoder::on(Kind::QuickSync, "/dev/dri/renderD128"),
            ]
        );
    }

    #[test]
    fn works_without_gpu() {
        assert!(read(Path::new("/no/existe")).is_empty());
        assert_eq!(encoders(&[]), [Encoder::new(Kind::Nvenc)]);
    }
}
