use std::str::FromStr;

use nutype::nutype;
use serde::Serialize;

use super::Error;

#[nutype(
    validate(predicate = |s| !s.is_empty() && s.len() <= 4096 && !s.contains('\0')),
    derive(Debug, Clone, AsRef, FromStr, Serialize)
)]
pub struct UiName(String);

#[nutype(
    validate(predicate = |s| s.len() <= 16384 && !s.contains('\0')),
    derive(Debug, Clone, AsRef, FromStr, Serialize)
)]
pub struct InputText(String);

#[derive(Debug, Clone)]
pub enum UiAction {
    Tree { window: Option<UiName> },
    Invoke { window: UiName, name: UiName },
    Click { x: i32, y: i32 },
    Type(InputText),
    Key(KeyCombo),
}

#[derive(Debug, Clone, Serialize)]
#[serde(transparent)]
pub struct KeyCombo(Vec<u16>);

impl FromStr for KeyCombo {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let invalid = || {
            Error::InvalidRequest("expected modifiers Ctrl/Alt/Shift/Win followed by one key, such as Ctrl+Shift+S, Enter, or F5".into())
        };
        let parts: Vec<_> = value.split('+').collect();
        if parts.len() > 5 {
            return Err(invalid());
        }
        let mut keys = Vec::new();
        for modifier in &parts[..parts.len() - 1] {
            let key = match modifier.to_ascii_lowercase().as_str() {
                "ctrl" => 0x11,
                "alt" => 0x12,
                "shift" => 0x10,
                "win" => 0x5b,
                _ => return Err(invalid()),
            };
            if keys.contains(&key) {
                return Err(invalid());
            }
            keys.push(key);
        }
        let key = parts[parts.len() - 1].to_ascii_lowercase();
        let code = match key.as_str() {
            "enter" => 0x0d,
            "tab" => 0x09,
            "esc" | "escape" => 0x1b,
            "space" => 0x20,
            "backspace" => 0x08,
            "delete" => 0x2e,
            "insert" => 0x2d,
            "home" => 0x24,
            "end" => 0x23,
            "pageup" => 0x21,
            "pagedown" => 0x22,
            "left" => 0x25,
            "up" => 0x26,
            "right" => 0x27,
            "down" => 0x28,
            _ if key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric() => {
                u16::from(key.as_bytes()[0].to_ascii_uppercase())
            }
            _ => key
                .strip_prefix('f')
                .and_then(|number| number.parse::<u16>().ok())
                .filter(|number| (1..=24).contains(number))
                .map(|number| 0x6f + number)
                .ok_or_else(invalid)?,
        };
        keys.push(code);
        Ok(Self(keys))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_combinations_require_distinct_modifiers_and_one_supported_key() {
        assert_eq!(
            "Ctrl+Shift+S".parse::<KeyCombo>().unwrap().0,
            [0x11, 0x10, 0x53]
        );
        assert_eq!("alt+F4".parse::<KeyCombo>().unwrap().0, [0x12, 0x73]);
        for value in [
            "",
            "Ctrl",
            "Ctrl+Ctrl+A",
            "A+B",
            "Ctrl+",
            "F25",
            "Ctrl+Alt+Shift+Win+A+B",
        ] {
            assert!(value.parse::<KeyCombo>().is_err(), "{value}");
        }
    }
}
