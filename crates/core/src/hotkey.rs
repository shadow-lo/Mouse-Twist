//! Parses key combinations such as `Ctrl+Shift+S` into virtual key codes.

use serde::Deserialize;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(try_from = "String")]
pub struct Hotkey {
    /// The combination as written in the configuration file.
    pub text: String,
    /// Virtual key codes in the order they are pressed.
    pub keys: Vec<u16>,
}

const MODIFIERS: [(&str, u16); 4] = [("ctrl", 0x11), ("shift", 0x10), ("alt", 0x12), ("win", 0x5B)];

const NAMED: [(&str, u16); 22] = [
    ("backspace", 0x08),
    ("tab", 0x09),
    ("enter", 0x0D),
    ("esc", 0x1B),
    ("space", 0x20),
    ("pageup", 0x21),
    ("pagedown", 0x22),
    ("end", 0x23),
    ("home", 0x24),
    ("left", 0x25),
    ("up", 0x26),
    ("right", 0x27),
    ("down", 0x28),
    ("printscreen", 0x2C),
    ("insert", 0x2D),
    ("delete", 0x2E),
    ("plus", 0xBB),
    ("comma", 0xBC),
    ("minus", 0xBD),
    ("period", 0xBE),
    ("menu", 0x5D),
    ("pause", 0x13),
];

fn lookup(table: &[(&str, u16)], name: &str) -> Option<u16> {
    table.iter().find(|(known, _)| *known == name).map(|(_, code)| *code)
}

fn key(name: &str) -> Option<u16> {
    match name.as_bytes() {
        // Letters and digits have the same code as their ASCII capital.
        [c] if c.is_ascii_alphanumeric() => Some(c.to_ascii_uppercase().into()),
        [b'f', digits @ ..] if digits.iter().all(u8::is_ascii_digit) => {
            let number: u16 = name[1..].parse().ok()?;
            (1..=24).contains(&number).then_some(0x6F + number)
        }
        _ => lookup(&NAMED, name),
    }
}

impl Hotkey {
    /// The combination of pressed keys, or `None` if it has no name here or
    /// consists of modifiers only.
    pub fn from_pressed(is_down: impl Fn(u16) -> bool) -> Option<Self> {
        let letters = (0x30..=0x39).chain(0x41..=0x5A).map(|code| (char::from(code as u8).to_string(), code));
        let functions = (1..=24).map(|number| (format!("F{number}"), 0x6F + number));
        let named = NAMED.iter().map(|(name, code)| (capital(name), *code));
        let (last, _) = letters.chain(functions).chain(named).find(|(_, code)| is_down(*code))?;
        let held = MODIFIERS.iter().filter(|(_, code)| is_down(*code)).map(|(name, _)| capital(name));
        held.chain([last]).collect::<Vec<_>>().join("+").try_into().ok()
    }
}

fn capital(name: &str) -> String {
    let (first, rest) = name.split_at(1);
    first.to_ascii_uppercase() + rest
}

impl TryFrom<String> for Hotkey {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let lower = text.to_ascii_lowercase();
        let mut parts: Vec<&str> = lower.split('+').map(str::trim).collect();
        let last = parts.pop().unwrap_or_default();
        let mut keys = Vec::new();
        for part in parts {
            let code = lookup(&MODIFIERS, part)
                .ok_or(format!("\"{text}\" kısayolunda \"{part}\" bilinmiyor; önce Ctrl, Shift, Alt veya Win gelir"))?;
            if keys.contains(&code) {
                return Err(format!("\"{text}\" kısayolunda \"{part}\" iki kez geçiyor"));
            }
            keys.push(code);
        }
        // A modifier may also be used alone, for example Win for the start menu.
        let code = key(last).or_else(|| lookup(&MODIFIERS, last).filter(|code| !keys.contains(code)));
        keys.push(code.ok_or(format!("\"{text}\" kısayolunda \"{last}\" tuşu bilinmiyor"))?);
        Ok(Self { text, keys })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressed_keys_become_text() {
        let pressed = |keys: &[u16]| Hotkey::from_pressed(|code| keys.contains(&code)).map(|hotkey| hotkey.text);
        assert_eq!(pressed(&[0x10, 0x11, 0x53]).as_deref(), Some("Ctrl+Shift+S"));
        assert_eq!(pressed(&[0x73, 0x12]).as_deref(), Some("Alt+F4"));
        assert_eq!(pressed(&[0x21]).as_deref(), Some("Pageup"));
        assert_eq!(pressed(&[0x11]), None);
        assert_eq!(pressed(&[]), None);
    }

    fn keys(text: &str) -> Result<Vec<u16>, String> {
        Hotkey::try_from(text.to_string()).map(|hotkey| hotkey.keys)
    }

    #[test]
    fn combinations_keep_their_order() {
        assert_eq!(keys("Ctrl+Shift+S"), Ok(vec![0x11, 0x10, 0x53]));
        assert_eq!(keys("win + e"), Ok(vec![0x5B, 0x45]));
        assert_eq!(keys("Alt+F4"), Ok(vec![0x12, 0x73]));
        assert_eq!(keys("Ctrl+Plus"), Ok(vec![0x11, 0xBB]));
    }

    #[test]
    fn single_keys_work() {
        assert_eq!(keys("F24"), Ok(vec![0x87]));
        assert_eq!(keys("7"), Ok(vec![0x37]));
        assert_eq!(keys("Win"), Ok(vec![0x5B]));
        assert_eq!(keys("PrintScreen"), Ok(vec![0x2C]));
    }

    #[test]
    fn mistakes_are_reported() {
        for text in ["", "Ctrl+", "Ctrl+Foo", "S+Ctrl", "Ctrl+Ctrl+S", "Ctrl+Ctrl", "F0", "F25", "Ctrl+ş", "Ctrl++"] {
            assert!(keys(text).is_err(), "{text:?}");
        }
    }
}
