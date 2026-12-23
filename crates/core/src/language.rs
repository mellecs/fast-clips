//! Idioma de lo que lee el usuario. Los textos de la interfaz están en `app.js`;
//! aquí, los mensajes que le llegan desde Rust.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Es,
    En,
}

/// El del sistema: español si lo está, e inglés para todos los demás.
impl Default for Language {
    fn default() -> Self {
        match sys_locale::get_locale() {
            Some(locale) if !locale.to_lowercase().starts_with("es") => Self::En,
            _ => Self::Es,
        }
    }
}

impl Language {
    pub fn code(self) -> &'static str {
        match self {
            Self::Es => "es",
            Self::En => "en",
        }
    }
}

static ENGLISH: AtomicBool = AtomicBool::new(false);

/// Idioma de todo el proceso a partir de ahora.
pub fn set(language: Language) {
    ENGLISH.store(language == Language::En, Relaxed);
}

pub fn current() -> Language {
    if ENGLISH.load(Relaxed) {
        Language::En
    } else {
        Language::Es
    }
}

/// Como `format!`, con el texto en español y en inglés.
#[macro_export]
macro_rules! t {
    ($es:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        match $crate::language::current() {
            $crate::language::Language::Es => format!($es $(, $arg)*),
            $crate::language::Language::En => format!($en $(, $arg)*),
        }
    };
}

const CLIP: [&str; 2] = ["Clip de las ", "Clip at "];

/// Título que se pone solo: `Clip de las 20:15`.
pub fn clip_title(time: &str) -> String {
    format!("{}{time}", CLIP[usize::from(ENGLISH.load(Relaxed))])
}

/// Pasa al idioma actual los títulos automáticos; los del usuario no se tocan.
pub fn localized_title(title: String) -> String {
    let time = CLIP.iter().find_map(|prefix| title.strip_prefix(prefix));
    match time.map(str::as_bytes) {
        Some([a, b, b':', c, d]) if [a, b, c, d].iter().all(|n| n.is_ascii_digit()) => {
            clip_title(&title[title.len() - 5..])
        }
        _ => title,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_automatic_titles_follow_the_language() {
        let title = |text: &str| localized_title(text.into());
        assert_eq!(title("Clip at 20:15"), "Clip de las 20:15");
        assert_eq!(title("Clip de las 20:15"), "Clip de las 20:15");
        for own in ["Clip at 20:15!", "Clip at home", "Clip at ñañ", "Ace"] {
            assert_eq!(title(own), own);
        }
    }
}
