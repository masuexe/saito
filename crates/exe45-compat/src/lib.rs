//! Rockman EXE 4.5 Real Operation (`BR4J`) compatibility tables.
//!
//! EXE4.5 is built on EXE4's engine with every coded chip carrying only code `A`
//! (`0`), per-class folder limits (3 Standard / 1 Mega max 5 / 1 Giga max 1),
//! and 34 code-independent Program Advance sequences.
#![forbid(unsafe_code)]

use saito_battle::content::{ChipCode, Element};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

pub const ROOT: &str = "exe45";
pub const GAME_CODE: &str = "BR4J";

/// Chip class as recorded in `content/exe45/compat/chips.toml`.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CompatChipClass {
    Standard,
    Mega,
    Giga,
    Dark,
    ProgramAdvance,
}

/// One entry in `content/exe45/compat/chips.toml`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Chip {
    pub id: u16,
    pub name: String,
    pub class: CompatChipClass,
    pub element: Element,
    pub power: u16,
    pub library: u16,
    pub use_cap: u8,
    pub ai_category: u8,
    pub ai_range: u8,
}

/// Loaded EXE4.5 chip compatibility map (`key <-> BR4J chip ID`).
#[derive(Clone, Debug)]
pub struct Compat {
    chips: BTreeMap<String, Chip>,
    keys: BTreeMap<u16, String>,
}

impl Compat {
    pub fn of_content(content: &Path) -> Result<Self, String> {
        let file = content.join(ROOT).join("compat/chips.toml");
        let text = saito_files::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        Self::from_toml(&text)
    }

    pub fn from_toml(text: &str) -> Result<Self, String> {
        let chips: BTreeMap<String, Chip> = toml::from_str(text).map_err(|e| e.to_string())?;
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

    pub fn key(&self, id: u16) -> Option<&str> {
        self.keys.get(&id).map(String::as_str)
    }

    pub fn chip(&self, key: &str) -> Option<&Chip> {
        self.chips.get(key)
    }

    /// EXE4.5 stores every playable chip under code `A` (`0`).
    pub fn card(&self, id: u16) -> Option<(&str, ChipCode)> {
        let key = self.key(id)?;
        let chip = self.chips.get(key)?;
        let playable = matches!(chip.class, CompatChipClass::Standard | CompatChipClass::Mega | CompatChipClass::Giga);
        (playable && chip.library != 0).then_some((key, ChipCode(0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_compat_table_and_maps_code_a() {
        let toml = r#"
[cannon]
id = 1
name = "キャノン"
class = "standard"
element = "null"
power = 40
library = 1
use_cap = 3
ai_category = 46
ai_range = 0
"#;
        let compat = Compat::from_toml(toml).unwrap();
        assert_eq!(compat.key(1), Some("cannon"));
        assert_eq!(compat.card(1), Some(("cannon", ChipCode(0))));
        assert_eq!(compat.card(999), None);
    }

    #[test]
    fn loads_repository_compat_table() {
        let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let compat = Compat::of_content(&content).expect("load real content/exe45/compat/chips.toml");
        assert!(compat.chips().count() >= 300);
        assert_eq!(compat.chip("cannon").unwrap().class, CompatChipClass::Standard);
        assert_eq!(compat.chip("darkneo").unwrap().class, CompatChipClass::ProgramAdvance);
    }

    #[test]
    fn rejects_duplicate_chip_ids() {
        let toml = r#"
[a]
id = 1
name = "A"
class = "standard"
element = "null"
power = 40
library = 1
use_cap = 3
ai_category = 0
ai_range = 0

[b]
id = 1
name = "B"
class = "standard"
element = "null"
power = 40
library = 2
use_cap = 3
ai_category = 0
ai_range = 0
"#;
        assert!(Compat::from_toml(toml).is_err());
    }
}
