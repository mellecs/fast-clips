use std::{
    fs, io,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::{encoder::Preference, language::Language, shortcut::Shortcut, t};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Toma los colores del clip abierto o del más reciente.
    Clips,
    Grafito,
    Noche,
    Brasa,
    Oceano,
    Bosque,
    Aurora,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub hotkey: Shortcut,
    pub buffer_seconds: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate_mbps: u32,
    /// "auto" usa la GPU si se puede; "cpu", siempre el procesador.
    pub encoder: Preference,
    /// Sonido al detectar el atajo.
    pub sound: bool,
    pub microphone: bool,
    /// Sin valor: el del sistema.
    pub language: Language,
    /// Colores del fondo.
    pub theme: Theme,
    /// Sin valor: lo que diga el sistema.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub animations: Option<bool>,
    /// Barra lateral solo con iconos.
    pub compact: bool,
    /// Volumen del reproductor, de 0 a 100.
    pub volume: u8,
    /// Permite abrir los enlaces desde otros equipos de la red local.
    pub lan_links: bool,
    pub link_port: u16,
    /// Pantalla que se graba, p. ej. "DP-0". Sin valor: la principal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monitor: Option<String>,
    /// Sin valor: carpeta "fast-clip" dentro de Vídeos.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clips_dir: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey: Shortcut::default(),
            buffer_seconds: 30,
            height: 1080,
            fps: 60,
            bitrate_mbps: 18,
            encoder: Preference::Auto,
            sound: true,
            microphone: false,
            language: Language::default(),
            theme: Theme::Clips,
            animations: None,
            compact: false,
            volume: 100,
            lan_links: false,
            link_port: 47810,
            monitor: None,
            clips_dir: None,
        }
    }
}

impl Config {
    pub fn default_path() -> Result<PathBuf> {
        let dirs = directories::ProjectDirs::from("", "", "fast-clip").with_context(|| {
            t!(
                "no se encuentra la carpeta personal del usuario",
                "your home folder was not found"
            )
        })?;
        Ok(dirs.config_dir().join("config.toml"))
    }

    /// Lee la configuración; si el archivo no existe, usa los valores por defecto.
    pub fn load(path: &Path) -> Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => {
                return Err(e)
                    .with_context(|| t!("no se puede leer {}", "cannot read {}", path.display()));
            }
        };
        Self::parse(&text).with_context(|| {
            t!(
                "configuración no válida en {}",
                "invalid settings in {}",
                path.display()
            )
        })
    }

    fn parse(text: &str) -> Result<Self> {
        let mut table: toml::Table = toml::from_str(text)?;
        // Hasta la fase 4 había dos interruptores en vez de temas.
        table.remove("glass");
        if let Some(tint) = table.remove("glass_tint")
            && tint.as_bool() == Some(false)
        {
            table.entry("theme").or_insert("grafito".into());
        }
        let config: Self = table.try_into()?;
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<()> {
        let config = self;
        ensure!(
            (5..=600).contains(&config.buffer_seconds),
            t!(
                "buffer_seconds debe estar entre 5 y 600",
                "buffer_seconds must be between 5 and 600"
            )
        );
        ensure!(
            (360..=4320).contains(&config.height),
            t!(
                "height debe estar entre 360 y 4320",
                "height must be between 360 and 4320"
            )
        );
        ensure!(
            (15..=240).contains(&config.fps),
            t!(
                "fps debe estar entre 15 y 240",
                "fps must be between 15 and 240"
            )
        );
        ensure!(
            (1..=200).contains(&config.bitrate_mbps),
            t!(
                "bitrate_mbps debe estar entre 1 y 200",
                "bitrate_mbps must be between 1 and 200"
            )
        );
        ensure!(
            config.volume <= 100,
            t!(
                "volume debe estar entre 0 y 100",
                "volume must be between 0 and 100"
            )
        );
        if let Some(dir) = &config.clips_dir {
            ensure!(
                dir.is_absolute(),
                t!(
                    "clips_dir debe ser una ruta completa",
                    "clips_dir must be a full path"
                )
            );
        }
        Ok(())
    }

    /// Sustituye el archivo de una vez, sin dejarlo nunca a medias.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let temporary = path.with_extension("toml.new");
        fs::write(&temporary, toml::to_string(self)?)?;
        fs::rename(&temporary, path)
            .with_context(|| t!("no se puede guardar {}", "cannot save {}", path.display()))
    }

    /// Crea el archivo. Falla si ya existe, para no pisar cambios del usuario.
    pub fn create(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut file = fs::File::create_new(path)
            .with_context(|| t!("no se puede crear {}", "cannot create {}", path.display()))?;
        io::Write::write_all(&mut file, toml::to_string(self)?.as_bytes())?;
        Ok(())
    }

    pub fn clips_dir(&self) -> Result<PathBuf> {
        if let Some(dir) = &self.clips_dir {
            return Ok(dir.clone());
        }
        let dirs = directories::UserDirs::new().with_context(|| {
            t!(
                "no se encuentra la carpeta personal del usuario",
                "your home folder was not found"
            )
        })?;
        let videos = dirs
            .video_dir()
            .map_or_else(|| dirs.home_dir().join("Videos"), Path::to_owned);
        Ok(videos.join("fast-clip"))
    }

    /// Tamaño del vídeo para una pantalla dada: respeta su proporción, no
    /// amplía y usa `height` como límite del lado corto (vale en vertical).
    pub fn video_size(&self, width: u32, height: u32) -> (u32, u32) {
        let short = width.min(height).max(1);
        let limit = self.height.min(short);
        let scale = |side: u32| (side * limit / short) & !1;
        (scale(width), scale(height))
    }

    /// La calidad pedida y otras más ligeras, sin subir nunca ningún valor.
    pub fn qualities(&self) -> Vec<Self> {
        let load = |height: u32, fps: u32| f64::from(height * height * fps);
        let mut all = vec![self.clone()];
        for (height, fps) in [(720, 60), (720, 30), (480, 30)] {
            let (height, fps) = (height.min(self.height), fps.min(self.fps));
            let share = load(height, fps) / load(self.height, self.fps);
            let bitrate = (f64::from(self.bitrate_mbps) * share).round() as u32;
            let quality = Self {
                height,
                fps,
                bitrate_mbps: bitrate.max(4).min(self.bitrate_mbps),
                ..self.clone()
            };
            if all.last() != Some(&quality) {
                all.push(quality);
            }
        }
        all
    }

    /// RAM aproximada del búfer en MB (vídeo; el audio añade menos de 1 MB cada 30 s).
    pub fn buffer_megabytes(&self) -> u32 {
        self.buffer_seconds * self.bitrate_mbps / 8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_file_keeps_defaults() {
        let config = Config::parse("hotkey = \"Ctrl+F9\"\nbuffer_seconds = 60").unwrap();
        assert_eq!(config.hotkey.to_string(), "Ctrl+F9");
        assert_eq!((config.buffer_seconds, config.fps), (60, 60));
    }

    #[test]
    fn serialized_defaults_parse_back() {
        let text = toml::to_string(&Config::default()).unwrap();
        assert_eq!(Config::parse(&text).unwrap(), Config::default());
    }

    #[test]
    fn old_glass_switches_become_a_theme() {
        let theme = |text| Config::parse(text).unwrap().theme;
        assert_eq!(theme("glass = true\nglass_tint = true"), Theme::Clips);
        assert_eq!(theme("glass = false\nglass_tint = false"), Theme::Grafito);
        assert_eq!(theme("theme = \"oceano\""), Theme::Oceano);
    }

    #[test]
    fn rejects_typos_and_out_of_range() {
        assert!(Config::parse("bufer_seconds = 60").is_err());
        assert!(Config::parse("buffer_seconds = 0").is_err());
        assert!(Config::parse("hotkey = \"F99\"").is_err());
    }

    #[test]
    fn video_size_keeps_proportions() {
        let config = Config::default();
        assert_eq!(config.video_size(1920, 1080), (1920, 1080));
        assert_eq!(config.video_size(3840, 2160), (1920, 1080));
        assert_eq!(config.video_size(3440, 1440), (2580, 1080));
        assert_eq!(config.video_size(1080, 1920), (1080, 1920));
        assert_eq!(config.video_size(1366, 768), (1366, 768));
    }

    #[test]
    fn lighter_qualities_never_go_up() {
        let list = |height, fps, bitrate_mbps| {
            let config = Config {
                height,
                fps,
                bitrate_mbps,
                ..Config::default()
            };
            let all = config.qualities();
            all.iter()
                .map(|c| (c.height, c.fps, c.bitrate_mbps))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            list(1080, 60, 18),
            [(1080, 60, 18), (720, 60, 8), (720, 30, 4), (480, 30, 4)]
        );
        assert_eq!(list(720, 30, 3), [(720, 30, 3), (480, 30, 3)]);
        assert_eq!(list(360, 15, 2), [(360, 15, 2)]);
    }

    #[test]
    fn default_buffer_is_small() {
        assert_eq!(Config::default().buffer_megabytes(), 67);
    }
}
