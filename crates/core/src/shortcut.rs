//! Atajo de teclado en una forma neutra que cada sistema traduce a la suya.

use std::{fmt, str::FromStr};

use anyhow::{Result, bail};

use crate::t;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// F1 a F24.
    Function(u8),
    /// Letra, número o signo impreso en la tecla, en mayúscula si la tiene.
    Char(char),
    /// Número del teclado numérico.
    Numpad(u8),
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    Pause,
    PrintScreen,
    ScrollLock,
    Space,
    Tab,
    Enter,
    Backspace,
    Delete,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    ContextMenu,
    NumpadAdd,
    NumpadSubtract,
    NumpadMultiply,
    NumpadDivide,
    NumpadDecimal,
    NumpadEnter,
}

const NAMED: &[(&str, Key)] = &[
    ("Insert", Key::Insert),
    ("Home", Key::Home),
    ("End", Key::End),
    ("PageUp", Key::PageUp),
    ("PageDown", Key::PageDown),
    ("Pause", Key::Pause),
    ("PrintScreen", Key::PrintScreen),
    ("ScrollLock", Key::ScrollLock),
    ("Space", Key::Space),
    ("Tab", Key::Tab),
    ("Enter", Key::Enter),
    ("Backspace", Key::Backspace),
    ("Delete", Key::Delete),
    ("ArrowUp", Key::ArrowUp),
    ("ArrowDown", Key::ArrowDown),
    ("ArrowLeft", Key::ArrowLeft),
    ("ArrowRight", Key::ArrowRight),
    ("ContextMenu", Key::ContextMenu),
    ("NumpadAdd", Key::NumpadAdd),
    ("NumpadSubtract", Key::NumpadSubtract),
    ("NumpadMultiply", Key::NumpadMultiply),
    ("NumpadDivide", Key::NumpadDivide),
    ("NumpadDecimal", Key::NumpadDecimal),
    ("NumpadEnter", Key::NumpadEnter),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Shortcut {
    pub modifiers: Modifiers,
    pub key: Key,
}

impl Default for Shortcut {
    fn default() -> Self {
        Self {
            modifiers: Modifiers::default(),
            key: Key::Function(8),
        }
    }
}

impl FromStr for Shortcut {
    type Err = anyhow::Error;

    fn from_str(text: &str) -> Result<Self> {
        // El último trozo es la tecla, que puede ser el propio «+».
        let text = text.trim();
        let split = match text.strip_suffix('+') {
            Some(rest) if rest.is_empty() || rest.trim_end().ends_with('+') => rest.len(),
            _ => text.rfind('+').map_or(0, |i| i + 1),
        };
        let (parts, key) = text.split_at(split);
        let key = parse_key(key.trim())?;
        let parts = parts.split('+').map(str::trim).filter(|p| !p.is_empty());
        let mut modifiers = Modifiers::default();
        for part in parts {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => modifiers.ctrl = true,
                "alt" => modifiers.alt = true,
                "shift" => modifiers.shift = true,
                "super" | "win" | "meta" => modifiers.meta = true,
                _ => bail!(t!(
                    "modificador desconocido en el atajo: «{part}»",
                    "unknown modifier in the shortcut: “{part}”"
                )),
            }
        }
        Ok(Self { modifiers, key })
    }
}

fn parse_key(text: &str) -> Result<Key> {
    if let Some((_, key)) = NAMED
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(text))
    {
        return Ok(*key);
    }
    if let Some(digits) = text.strip_prefix(['F', 'f'])
        && let Ok(n @ 1..=24) = digits.parse()
    {
        return Ok(Key::Function(n));
    }
    if let Some(digit) = text.strip_prefix("Numpad")
        && let Ok(n @ 0..=9) = digit.parse()
    {
        return Ok(Key::Numpad(n));
    }
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if is_printed(c) => Ok(Key::Char(uppercase(c))),
        _ => bail!(t!("tecla desconocida: «{text}»", "unknown key: “{text}”")),
    }
}

/// Latin-1 visible: lo que trae impreso un teclado occidental.
fn is_printed(c: char) -> bool {
    matches!(c, '!'..='~' | '¡'..='ÿ') && c != '\u{ad}'
}

fn uppercase(c: char) -> char {
    // «ß» y «ÿ» no tienen una mayúscula de un solo carácter en Latin-1.
    c.to_uppercase()
        .next()
        .filter(|&u| is_printed(u) && c != 'ß')
        .unwrap_or(c)
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let m = self.modifiers;
        for (on, name) in [
            (m.ctrl, "Ctrl"),
            (m.alt, "Alt"),
            (m.shift, "Shift"),
            (m.meta, "Super"),
        ] {
            if on {
                write!(f, "{name}+")?;
            }
        }
        match self.key {
            Key::Function(n) => write!(f, "F{n}"),
            Key::Char(c) => write!(f, "{c}"),
            Key::Numpad(n) => write!(f, "Numpad{n}"),
            key => {
                let (name, _) = NAMED
                    .iter()
                    .find(|(_, k)| *k == key)
                    .expect("tecla con nombre");
                f.write_str(name)
            }
        }
    }
}

impl TryFrom<String> for Shortcut {
    type Error = anyhow::Error;
    fn try_from(text: String) -> Result<Self> {
        text.parse()
    }
}

impl From<Shortcut> for String {
    fn from(shortcut: Shortcut) -> Self {
        shortcut.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        for text in [
            "F8",
            "F24",
            "Ctrl+Alt+F9",
            "Alt+S",
            "Ctrl+Shift+5",
            "Super+PageUp",
            "PrintScreen",
            "W",
            "Shift+Ñ",
            "+",
            "Ctrl++",
            "Numpad5",
            "NumpadAdd",
            "Ctrl+Space",
            "<",
        ] {
            assert_eq!(text.parse::<Shortcut>().unwrap().to_string(), text);
        }
        for (text, clean) in [
            (" control + f8 ", "Ctrl+F8"),
            ("ñ", "Ñ"),
            ("ctrl + +", "Ctrl++"),
        ] {
            assert_eq!(text.parse::<Shortcut>().unwrap().to_string(), clean);
        }
        assert_eq!(Shortcut::default().to_string(), "F8");
    }

    #[test]
    fn rejects_bad_shortcuts() {
        for text in ["", " ", "F0", "F25", "Ctrl+", "Hyper+F8", "Numpad12", "漢"] {
            assert!(text.parse::<Shortcut>().is_err(), "{text}");
        }
    }
}
