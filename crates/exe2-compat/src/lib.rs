//! Compatibility with EXE2's original games (`AE2E` US and `AE2J` Japan):
//! their numbers for EXE2's content (`content/exe2/compat`), and what reads them.
//!
//! - [`Compat`]: tables mapping content keys to ROM numbers — all 316 chip
//!   entries, assets, text encodings (`first_control = 0xE5`), rules, 8 NetBattle
//!   stages, ROM shifts, object kinds, navi actions, record numbers
//!   (styles/elements/navis/barriers), and 10 panel types (`5 = magnet`).
//! - [`codec`]: EXE2's binary records — the `0x80`-byte `BattleNaviStats` block,
//!   10 panel types, `0x24`-byte turn chip block, and `0x10`-byte SIO link packets.
//! - [`save`]: EXE2's `0x3A78`-byte save image (and dual-slot SRAM `.sav` dumps),
//!   `"ROCKMANEXE2 20011016"` signature (`+0x1198`), `sum + 0x16` checksum
//!   (`+0x114C`), 3 folders (`+0x0AB0`), Regular chip slots (`+0x0DDD..+0x0DDF`), Style
//!   byte (`+0x0DC1`), owned Styles (`+0x0F00..+0x0F19`), and PowerUP stats.
//! - [`setup`]: translating EXE2 Style into engine setup facts.
//! - [`import`]: importing an EXE2 `.sav` file into a [`saito_match::Side`].
//! - [`export`]: exporting a [`saito_match::Side`] into an EXE2 `.sav` file.

#![forbid(unsafe_code)]

#[cfg(test)]
mod characterization;
pub mod codec;
pub mod export;
pub mod import;
pub mod save;
pub mod setup;

use saito_battle::field::PanelType;
use saito_content_api::Pool;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

/// EXE2's game content root (`content/exe2`).
pub const ROOT: &str = "exe2";

/// EXE2's 6 Style types (`(style_byte >> 3) & 0x07`, verified at `0x0801114C` US).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
#[repr(u8)]
pub enum StyleType {
    Normal = 0,
    Guts = 1,
    Custom = 2,
    Team = 3,
    Shield = 4,
    Hub = 5,
}

impl StyleType {
    /// Convert from raw 3-bit style type number (`0..=5`).
    pub fn from_u8(v: u8) -> Option<StyleType> {
        match v {
            0 => Some(StyleType::Normal),
            1 => Some(StyleType::Guts),
            2 => Some(StyleType::Custom),
            3 => Some(StyleType::Team),
            4 => Some(StyleType::Shield),
            5 => Some(StyleType::Hub),
            _ => None,
        }
    }

    /// Canonical lowercase name (`normal`, `guts`, `custom`, `team`, `shield`, `hub`).
    pub fn name(self) -> &'static str {
        match self {
            StyleType::Normal => "normal",
            StyleType::Guts => "guts",
            StyleType::Custom => "custom",
            StyleType::Team => "team",
            StyleType::Shield => "shield",
            StyleType::Hub => "hub",
        }
    }
}

/// EXE2's 5 elements (`style_byte & 0x07`, and chip record `+0x06`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
#[repr(u8)]
pub enum Element {
    Null = 0,
    Elec = 1,
    Heat = 2,
    Aqua = 3,
    Wood = 4,
}

impl Element {
    /// Convert from raw element number (`0..=4`).
    pub fn from_u8(v: u8) -> Option<Element> {
        match v {
            0 => Some(Element::Null),
            1 => Some(Element::Elec),
            2 => Some(Element::Heat),
            3 => Some(Element::Aqua),
            4 => Some(Element::Wood),
            _ => None,
        }
    }

    /// Canonical lowercase name (`null`, `elec`, `heat`, `aqua`, `wood`).
    pub fn name(self) -> &'static str {
        match self {
            Element::Null => "null",
            Element::Elec => "elec",
            Element::Heat => "heat",
            Element::Aqua => "aqua",
            Element::Wood => "wood",
        }
    }
}

/// An EXE2 Style: `StyleType × Element × Level (1..=3)`, packed into save byte
/// `0x0DC1` as `((level - 1) << 6) | (kind << 3) | element` (`0x0801114C` US).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Style {
    pub kind: StyleType,
    pub element: Element,
    /// Style level (`1..=3` for V1..V3; Normal and HubStyle use `1` = raw `0`).
    pub level: u8,
}

impl Style {
    pub const NORMAL: Style = Style { kind: StyleType::Normal, element: Element::Null, level: 1 };
    pub const HUB: Style = Style { kind: StyleType::Hub, element: Element::Null, level: 1 };

    /// Pack into EXE2's byte representation `((level - 1) << 6) | (kind << 3) | element`.
    pub const fn pack(self) -> u8 {
        let lvl = if self.level >= 1 && self.level <= 3 { self.level - 1 } else { 0 };
        (lvl << 6) | ((self.kind as u8) << 3) | (self.element as u8)
    }

    /// Unpack from EXE2's byte representation `((level - 1) << 6) | (kind << 3) | element`.
    pub fn unpack(byte: u8) -> Option<Style> {
        let raw_lvl = byte >> 6;
        if raw_lvl > 2 {
            return None;
        }
        let kind = StyleType::from_u8((byte >> 3) & 0x07)?;
        let element = Element::from_u8(byte & 0x07)?;
        match kind {
            StyleType::Normal | StyleType::Hub if element != Element::Null => return None,
            StyleType::Guts | StyleType::Custom | StyleType::Team | StyleType::Shield
                if element == Element::Null =>
            {
                return None;
            }
            _ => {}
        }
        Some(Style { kind, element, level: raw_lvl + 1 })
    }
}

/// EXE2's battle object pool slot counts (`0x08002CBC` 8 actors, `0x08002FEC` 32 attacks, `0x08003424` 32 effects).
pub fn pool_slots(pool: Pool) -> usize {
    match pool {
        Pool::Actor => 8,
        Pool::Attack => 32,
        Pool::Effect => 32,
    }
}

/// The pool of an EXE2 object type number (`1` actor, `3` attack, `4` effect).
pub fn pool_of_type(t: u8) -> Option<Pool> {
    match t {
        1 => Some(Pool::Actor),
        3 => Some(Pool::Attack),
        4 => Some(Pool::Effect),
        _ => None,
    }
}

/// The EXE2 object type number of a pool.
pub fn type_of_pool(p: Pool) -> u8 {
    match p {
        Pool::Actor => 1,
        Pool::Attack => 3,
        Pool::Effect => 4,
    }
}

/// A chip's class in `content/exe2/compat/chips.toml` (`standard`, `mega`, `giga`, `pa`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChipClass {
    #[default]
    Standard,
    Mega,
    Giga,
    Pa,
}

/// A chip entry (`chips.toml`): extracted from EXE2's `316 × 0x20`-byte chip table
/// (`0x0800E450` US / `0x0800E2FC` JP).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChipEntry {
    pub id: u16,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub codes: Vec<String>,
    #[serde(default)]
    pub element: String,
    #[serde(default)]
    pub power: u16,
    #[serde(default)]
    pub mb: u8,
    #[serde(default)]
    pub rarity: u8,
    #[serde(default)]
    pub class: ChipClass,
    #[serde(default)]
    pub family: u8,
    #[serde(default)]
    pub subfamily: u8,
    #[serde(default)]
    pub library: u16,
    #[serde(default)]
    pub flags: u8,
}

/// EXE2's asset names (`assets.toml`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssetNames {
    #[serde(default)]
    pub sprites: BTreeMap<String, String>,
    #[serde(default)]
    pub sounds: BTreeMap<String, u16>,
    #[serde(default)]
    pub backgrounds: BTreeMap<String, u8>,
    #[serde(default)]
    pub banners: BTreeMap<String, u8>,
}

/// EXE2's text encodings (`text.toml`): US (`glyphs`: `0x00..=0x68`) and JP
/// (`jp.glyphs`: `0x00..=0xE4`, `first_control = 0xE5`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Text {
    pub first_control: u8,
    pub glyphs: Vec<String>,
    #[serde(default)]
    pub dialogue_glyphs: Vec<String>,
    #[serde(default)]
    pub jp: Encoding,
}

/// The Japanese ROM's encoding (`Text::jp`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Encoding {
    pub glyphs: Vec<String>,
    #[serde(default)]
    pub dialogue_glyphs: Vec<String>,
}

/// An EXE2 panel type (`panels.toml`): 10 panel types (`0..=9`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelEntry {
    pub name: String,
    pub flags: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PanelsFile {
    types: BTreeMap<String, PanelEntry>,
}

/// EXE2's battle status byte numbers (`rules.toml`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleNumbers {
    #[serde(default)]
    pub statuses: BTreeMap<String, u8>,
}

/// One of EXE2's 8 NetBattle backgrounds, independent of the 64 arena records (`stages.toml`, `0x0802B78C` US / `0x0802B608` JP).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StageEntry {
    pub index: u8,
    pub background: u8,
    pub name: String,
}

/// An object kind (`kinds.toml`): EXE2's pool and index.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KindEntry {
    pub pool: String,
    pub index: u8,
}

/// Address shifts of `AE2J` relative to `AE2E` in `games.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameAddresses {
    pub settings: i32,
    #[serde(default)]
    pub code_upper: i32,
}

/// `games.toml`: `AE2J` relative to `AE2E`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Games {
    pub jp: GameAddresses,
}

/// What EXE2's records name by number (`records.toml`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordNumbers {
    #[serde(default)]
    pub navis: BTreeMap<String, u8>,
    #[serde(default)]
    pub styles: BTreeMap<String, u8>,
    #[serde(default)]
    pub elements: BTreeMap<String, u8>,
    #[serde(default)]
    pub barriers: BTreeMap<String, u8>,
}

/// EXE2's compat tables (`content/exe2/compat`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Compat {
    pub chips: BTreeMap<String, ChipEntry>,
    pub chip_keys: BTreeMap<u16, String>,
    pub assets: AssetNames,
    pub text: Text,
    pub rules: RuleNumbers,
    pub stages: BTreeMap<String, StageEntry>,
    pub games: Games,
    pub kinds: BTreeMap<String, KindEntry>,
    pub actions: BTreeMap<String, u8>,
    pub records: RecordNumbers,
    pub panels: BTreeMap<u8, PanelEntry>,
}

/// The 10 files of `content/exe2/compat/`.
pub const FILES: [&str; 10] = [
    "chips.toml",
    "assets.toml",
    "text.toml",
    "rules.toml",
    "stages.toml",
    "games.toml",
    "kinds.toml",
    "actions.toml",
    "records.toml",
    "panels.toml",
];

#[cfg(feature = "builtin")]
const EXE2: [(&str, &str); 10] = [
    ("chips.toml", include_str!("../../../content/exe2/compat/chips.toml")),
    ("assets.toml", include_str!("../../../content/exe2/compat/assets.toml")),
    ("text.toml", include_str!("../../../content/exe2/compat/text.toml")),
    ("rules.toml", include_str!("../../../content/exe2/compat/rules.toml")),
    ("stages.toml", include_str!("../../../content/exe2/compat/stages.toml")),
    ("games.toml", include_str!("../../../content/exe2/compat/games.toml")),
    ("kinds.toml", include_str!("../../../content/exe2/compat/kinds.toml")),
    ("actions.toml", include_str!("../../../content/exe2/compat/actions.toml")),
    ("records.toml", include_str!("../../../content/exe2/compat/records.toml")),
    ("panels.toml", include_str!("../../../content/exe2/compat/panels.toml")),
];

fn parse_sprite(id: &str) -> Option<(u8, u8)> {
    let (c, i) = id.split_once('-')?;
    Some((u8::from_str_radix(c, 16).ok()?, u8::from_str_radix(i, 16).ok()?))
}

fn parse_pool(name: &str) -> Option<Pool> {
    match name {
        "actor" => Some(Pool::Actor),
        "attack" => Some(Pool::Attack),
        "effect" => Some(Pool::Effect),
        _ => None,
    }
}

impl Compat {
    /// EXE2's compat compiled into the crate (requires `builtin` feature).
    #[cfg(feature = "builtin")]
    pub fn exe2() -> &'static Compat {
        static EXE2_COMPAT: std::sync::OnceLock<Compat> = std::sync::OnceLock::new();
        EXE2_COMPAT.get_or_init(|| {
            Compat::parse(|file| {
                Ok(EXE2
                    .iter()
                    .find(|(f, _)| *f == file)
                    .map(|(_, t)| (*t).to_string())
                    .unwrap_or_default())
            })
            .unwrap_or_else(|e| panic!("content/exe2/compat: {e}"))
        })
    }

    /// Read `content/exe2/compat` under a content root directory.
    pub fn of_content(content: &Path) -> Result<Compat, String> {
        Compat::read(&content.join(ROOT).join("compat"))
    }

    /// Read all compat TOML files from `dir`.
    pub fn read(dir: &Path) -> Result<Compat, String> {
        Compat::parse(|file| {
            let path = dir.join(file);
            saito_files::read_to_string(&path).map_err(|e| format!("reading {}: {e}", path.display()))
        })
    }

    fn parse(text: impl Fn(&str) -> Result<String, String>) -> Result<Compat, String> {
        let chips: BTreeMap<String, ChipEntry> =
            toml::from_str(&text("chips.toml")?).map_err(|e| format!("chips.toml: {e}"))?;
        let mut chip_keys = BTreeMap::new();
        for (k, c) in &chips {
            if let Some(other) = chip_keys.insert(c.id, k.clone()) {
                return Err(format!("chips.toml: {k} and {other} are both chip {:#05x}", c.id));
            }
        }
        let assets: AssetNames =
            toml::from_str(&text("assets.toml")?).map_err(|e| format!("assets.toml: {e}"))?;
        for (name, id) in &assets.sprites {
            parse_sprite(id)
                .ok_or_else(|| format!("assets.toml: sprite {name} is {id:?}, not \"cc-ii\""))?;
        }
        let mut sounds = BTreeMap::new();
        for (name, &id) in &assets.sounds {
            if let Some(other) = sounds.insert(id, name) {
                return Err(format!("assets.toml: sounds {name} and {other} are both {id:#05x}"));
            }
        }
        let text_file: Text =
            toml::from_str(&text("text.toml")?).map_err(|e| format!("text.toml: {e}"))?;
        if text_file.glyphs.len() > text_file.first_control as usize
            || text_file.jp.glyphs.len() > text_file.first_control as usize
        {
            return Err(format!(
                "text.toml: more glyphs than bytes below first_control ({:#04x})",
                text_file.first_control
            ));
        }
        let rules: RuleNumbers =
            toml::from_str(&text("rules.toml")?).map_err(|e| format!("rules.toml: {e}"))?;
        let mut statuses = BTreeMap::new();
        for (k, &n) in &rules.statuses {
            if let Some(other) = statuses.insert(n, k) {
                return Err(format!("rules.toml: statuses {k} and {other} are both {n:#04x}"));
            }
        }
        let stages: BTreeMap<String, StageEntry> =
            toml::from_str(&text("stages.toml")?).map_err(|e| format!("stages.toml: {e}"))?;
        let games: Games =
            toml::from_str(&text("games.toml")?).map_err(|e| format!("games.toml: {e}"))?;
        let kinds: BTreeMap<String, KindEntry> =
            toml::from_str(&text("kinds.toml")?).map_err(|e| format!("kinds.toml: {e}"))?;
        for (k, e) in &kinds {
            parse_pool(&e.pool)
                .ok_or_else(|| format!("kinds.toml: {k}'s pool {:?} is no pool", e.pool))?;
        }
        let actions: BTreeMap<String, u8> =
            toml::from_str(&text("actions.toml")?).map_err(|e| format!("actions.toml: {e}"))?;
        let records: RecordNumbers =
            toml::from_str(&text("records.toml")?).map_err(|e| format!("records.toml: {e}"))?;
        let panels_file: PanelsFile =
            toml::from_str(&text("panels.toml")?).map_err(|e| format!("panels.toml: {e}"))?;
        let mut panels = BTreeMap::new();
        for (n, p) in panels_file.types {
            let n: u8 = n.parse().map_err(|_| format!("panels.toml: type {n:?} is no number"))?;
            panels.insert(n, p);
        }
        Ok(Compat {
            chips,
            chip_keys,
            assets,
            text: text_file,
            rules,
            stages,
            games,
            kinds,
            actions,
            records,
            panels,
        })
    }

    /// Chip key (`cannon`) by chip table id (`0..=315`).
    pub fn chip_key(&self, id: u16) -> Option<&str> {
        self.chip_keys.get(&id).map(String::as_str)
    }

    /// Owned chip key by chip table id.
    pub fn chip(&self, id: u16) -> Option<String> {
        self.chip_key(id).map(String::from)
    }

    /// Chip entry by compat key.
    pub fn chip_entry(&self, key: &str) -> Option<&ChipEntry> {
        self.chips.get(key)
    }

    /// Chip entry by table id.
    pub fn chip_by_id(&self, id: u16) -> Option<&ChipEntry> {
        self.chip_key(id).and_then(|k| self.chips.get(k))
    }

    /// EXE2 panel type `n` (`0..=9`).
    pub fn panel_type(&self, n: u8) -> Result<PanelType, String> {
        self.panels
            .get(&n)
            .map(|_| PanelType(n))
            .ok_or_else(|| format!("panels.toml has no type {n}"))
    }

    /// Panel type name for EXE2 number `n` (`0..=9`).
    pub fn panel_name(&self, n: u8) -> Result<&str, String> {
        self.panels
            .get(&n)
            .map(|p| p.name.as_str())
            .ok_or_else(|| format!("panels.toml has no type {n}"))
    }

    /// NetBattle background key by its draw table index (`0..=7`).
    pub fn stage_by_index(&self, index: u8) -> Option<(&str, &StageEntry)> {
        self.stages.iter().find(|(_, e)| e.index == index).map(|(k, e)| (k.as_str(), e))
    }

    /// NetBattle background key by its background id (`[0, 1, 2, 3, 5, 8, 21, 24]`).
    pub fn stage_by_background(&self, background: u8) -> Option<(&str, &StageEntry)> {
        self.stages.iter().find(|(_, e)| e.background == background).map(|(k, e)| (k.as_str(), e))
    }

    /// Navi key by number (`0` = `"megaman"`).
    pub fn navi_key(&self, n: u8) -> Option<&str> {
        self.records.navis.iter().find(|&(_, &v)| v == n).map(|(k, _)| k.as_str())
    }

    /// Style type name by number (`0..=5`).
    pub fn style_name(&self, n: u8) -> Option<&str> {
        self.records.styles.iter().find(|&(_, &v)| v == n).map(|(k, _)| k.as_str())
    }

    /// Element name by number (`0..=4`).
    pub fn element_name(&self, n: u8) -> Option<&str> {
        self.records.elements.iter().find(|&(_, &v)| v == n).map(|(k, _)| k.as_str())
    }

    /// Barrier key by number (`0` = `Ok(None)`, `0x04..=0x28`).
    pub fn barrier(&self, n: u8) -> Result<Option<String>, String> {
        if n == 0 {
            return Ok(None);
        }
        self.records
            .barriers
            .iter()
            .find(|&(_, &v)| v == n)
            .map(|(k, _)| Some(k.clone()))
            .ok_or_else(|| format!("barrier {n:#04x}"))
    }

    /// Status key by status byte.
    pub fn status(&self, byte: u8) -> Option<String> {
        self.rules.statuses.iter().find(|&(_, &n)| n == byte).map(|(k, _)| k.clone())
    }

    /// Object kind `(Pool, index)` by key.
    pub fn kind(&self, key: &str) -> Option<(Pool, u8)> {
        let e = self.kinds.get(key)?;
        Some((parse_pool(&e.pool)?, e.index))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_packs_and_unpacks_normal_hub_and_elemental_levels() {
        assert_eq!(Style::NORMAL.pack(), 0x00);
        assert_eq!(Style::unpack(0x00), Some(Style::NORMAL));
        assert_eq!(Style::HUB.pack(), 0x28);
        assert_eq!(Style::unpack(0x28), Some(Style::HUB));

        // Normal/Hub with non-null element and elemental styles with null element are invalid
        assert_eq!(Style::unpack(0x01), None);
        assert_eq!(Style::unpack(0x29), None);
        assert_eq!(Style::unpack(1 << 3), None);

        for k in 1u8..=4 {
            let kind = StyleType::from_u8(k).unwrap();
            for e in 1u8..=4 {
                let element = Element::from_u8(e).unwrap();
                for level in 1u8..=3 {
                    let s = Style { kind, element, level };
                    let b = s.pack();
                    assert_eq!(b, ((level - 1) << 6) | (k << 3) | e);
                    assert_eq!(Style::unpack(b), Some(s));
                }
            }
        }
        // Invalid level 4 (raw 3) or style_type >= 6 rejected
        assert_eq!(Style::unpack((3 << 6) | (1 << 3) | 1), None);
        assert_eq!(Style::unpack(6 << 3), None);
    }

    #[test]
    fn builtin_compat_reads_and_validates_exe2_rom_tables() {
        let c = Compat::exe2();
        assert_eq!(c.chips.len(), 316);
        assert_eq!(c.chip_key(1), Some("cannon"));
        assert_eq!(c.chip_entry("cannon").map(|e| (e.power, e.mb)), Some((40, 16)));
        assert_eq!(c.chip_entry("firegspl").map(|e| (e.id, e.class)), Some((261, ChipClass::Giga)));
        assert_eq!(c.chip_entry("gatesp").map(|e| (e.id, e.class)), Some((265, ChipClass::Mega)));
        assert_eq!(c.chip_entry("snctuary").map(|e| (e.id, e.library)), Some((270, 266)));
        assert_eq!(c.chip_entry("darkness").map(|e| (e.id, e.class, e.power)), Some((303, ChipClass::Pa, 3000)));

        assert_eq!(c.assets.sprites.get("megaman").map(String::as_str), Some("00-00"));
        assert_eq!(c.assets.sprites.get("portrait-lan").map(String::as_str), Some("20-00"));
        assert_eq!(c.assets.sprites.get("portrait-megaman").map(String::as_str), Some("20-40"));
        assert_eq!(c.assets.backgrounds.len(), 33);
        assert_eq!(c.assets.banners.len(), 12);
        assert_eq!(c.assets.banners.get("round-start"), Some(&0x2c));

        assert_eq!((c.text.first_control, c.text.glyphs.len()), (0xE5, 0x69));
        assert_eq!(c.text.jp.glyphs.len(), 0xE5);
        assert_eq!(c.text.glyphs[0x0B], "a"); // AE2E lowercase precedes uppercase
        assert_eq!(c.text.glyphs[0x49], "*");

        assert_eq!(c.panels.len(), 10);
        assert_eq!((c.panel_type(5), c.panel_name(5)), (Ok(PanelType(5)), Ok("magnet")));
        assert!(c.panel_type(10).is_err());

        assert_eq!(c.stages.len(), 8);
        for (i, &bg) in [0u8, 1, 2, 3, 5, 8, 21, 24].iter().enumerate() {
            let (_, entry) = c.stage_by_index(i as u8).unwrap();
            assert_eq!(entry.background, bg);
            assert_eq!(c.assets.backgrounds.get(&entry.name), Some(&bg));
        }

        assert_eq!(c.style_name(5), Some("hub"));
        assert_eq!(c.barrier(0x0c), Ok(Some("leafshld".into())));
    }

    #[test]
    fn compat_folder_reads_from_disk_matching_builtin() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/exe2/compat");
        assert_eq!(&Compat::read(&dir).unwrap(), Compat::exe2());
    }
}
