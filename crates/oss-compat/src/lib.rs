//! Operate Shooting Star's DS numbers. The 32-byte chip table includes
//! lock-on categories and uses a separate byte value for the wildcard.
#![forbid(unsafe_code)]

pub mod import;
pub mod save;

use saito_battle::content::{ChipCode, Element};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

pub const ROOT: &str = "oss";
pub const GAME_CODE: &str = "B6XJ";

/// 0x1A is reserved. In particular it cannot be passed straight to ChipCode.
pub fn decode_code(raw: u8) -> Option<ChipCode> {
    match raw {
        0..=25 => Some(ChipCode(raw)),
        0x1b => Some(ChipCode::ASTERISK),
        _ => None,
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chip {
    pub id: u8,
    pub name: String,
    pub codes: Vec<ChipCode>,
    pub element: Element,
    pub rarity: u8,
    pub library: u8,
    pub lock_on: u16,
    pub power: u16,
}

#[derive(Clone, Debug)]
pub struct Compat {
    chips: BTreeMap<String, Chip>,
    keys: BTreeMap<u8, String>,
}

impl Compat {
    pub fn of_content(content: &Path) -> Result<Self, String> {
        let file = content.join(ROOT).join("compat/chips.toml");
        let text = saito_files::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let chips: BTreeMap<String, Chip> = toml::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
        let mut keys = BTreeMap::new();
        for (key, chip) in &chips {
            if let Some(other) = keys.insert(chip.id, key.clone()) {
                return Err(format!("{other} and {key} share chip ID {}", chip.id));
            }
        }
        Ok(Self { chips, keys })
    }

    pub fn chips(&self) -> impl Iterator<Item = (&str, &Chip)> {
        self.chips.iter().map(|(name, chip)| (name.as_str(), chip))
    }

    pub fn key(&self, number: u8) -> Option<&str> {
        self.keys.get(&number).map(String::as_str)
    }

    pub fn card(&self, number: u8, raw_code: u8) -> Option<(&str, ChipCode)> {
        let key = self.key(number)?;
        let chip = self.chips.get(key)?;
        let code = decode_code(raw_code)?;
        (chip.library != 0xff && chip.codes.contains(&code)).then_some((key, code))
    }
}
