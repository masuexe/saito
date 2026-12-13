//! Compatibility with EXE1's original games (`AREE` US and `AREJ` Japan):
//! their numbers for EXE1's content (`content/exe1/compat`), and what reads them.
//!
//! - [`Compat`]: tables mapping content keys to ROM numbers — `ChipTable`
//!   entries (`0x1C` B, no MB, no `'*'`), assets (`SpritePointersList` `0..=344`),
//!   text encodings (`DialogueFont`, `first_control = 0xE5`), 12 NetBattle arenas,
//!   ROM address shifts (`AREJ - AREE`), 5 object pools (Attacks = Pool 2, Effects = Pool 3),
//!   Armors (`Normal = 0, Heat = 2, Aqua = 3, Wood = 4`), and 3 panel types (`normal`, `cracked`, `broken`).
//! - [`codec`]: EXE1's binary records — the `0x70`-byte `BattleNaviStats` block
//!   (`0x020075F0 + 0x70 * side`), `0x10`-byte SIO packets (`0x01`, `0x02`, `0x04`),
//!   and `0x1C`-byte `ChipDataTable` entry.
//! - [`setup`]: translating EXE1 [`Armor`] into engine setup facts.
//! - [`save`]: EXE1's `0x2308`-byte SRAM image (`sum + 0x16` checksum at `+0x03F0`,
//!   US `"ROCKMAN EXE 20010727"` and JP `"ROCKMAN EXE 20010120"` signatures at `+0x03FC`,
//!   30×2 B active folder at `+0x01C0`, Buster, Armor, HP/HPMemory, PET Battery).
//! - [`import`]: turn the active folder, armor and stats into a match side.
//! - [`export`]: write a build to a Japanese GBA save.
//! - [`trace`]: EXE1 mGBA differential trace recordings and round oracle.

#![forbid(unsafe_code)]

pub mod codec;
pub mod export;
pub mod import;
pub mod save;
pub mod setup;
pub mod trace;

use saito_battle::field::PanelType;
use saito_content_api::Pool;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

/// EXE1's game content root (`content/exe1`).
pub const ROOT: &str = "exe1";

/// EXE1's 5 elements (`ChipTable +0x05`, `obj +0x1A`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
#[repr(u8)]
pub enum Element {
    Null = 0,
    Elec = 1,
    Fire = 2,
    Aqua = 3,
    Wood = 4,
}

impl Element {
    /// Convert from raw element byte (`0..=4`).
    pub fn from_u8(v: u8) -> Option<Element> {
        match v {
            0 => Some(Element::Null),
            1 => Some(Element::Elec),
            2 => Some(Element::Fire),
            3 => Some(Element::Aqua),
            4 => Some(Element::Wood),
            _ => None,
        }
    }

    /// Canonical lowercase name (`null`, `elec`, `fire`, `aqua`, `wood`).
    pub fn name(self) -> &'static str {
        match self {
            Element::Null => "null",
            Element::Elec => "elec",
            Element::Fire => "fire",
            Element::Aqua => "aqua",
            Element::Wood => "wood",
        }
    }
}

/// EXE1's 4 playable Armors (`gPlayerState +0x17 = key_item - 0x42`).
/// Note: value `1` (`ElecArmr`) does not exist in `AREE` or `AREJ`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
#[repr(u8)]
pub enum Armor {
    #[default]
    Normal = 0,
    Heat = 2,
    Aqua = 3,
    Wood = 4,
}

impl Armor {
    /// Convert from raw armor byte (`0, 2, 3, 4`).
    pub fn from_u8(v: u8) -> Option<Armor> {
        match v {
            0 => Some(Armor::Normal),
            2 => Some(Armor::Heat),
            3 => Some(Armor::Aqua),
            4 => Some(Armor::Wood),
            _ => None,
        }
    }

    /// Canonical lowercase armor key matching `content/exe1/navis/megaman/forms/`.
    pub fn name(self) -> &'static str {
        match self {
            Armor::Normal => "normal",
            Armor::Heat => "heat",
            Armor::Aqua => "aqua",
            Armor::Wood => "wood",
        }
    }

    /// Element assigned to `obj[+0x1A]` while wearing this Armor.
    pub fn element(self) -> Element {
        match self {
            Armor::Normal => Element::Null,
            Armor::Heat => Element::Fire,
            Armor::Aqua => Element::Aqua,
            Armor::Wood => Element::Wood,
        }
    }
}

/// EXE1's battle object pool slot counts (`8` actors, `32` attacks, `32` effects).
pub fn pool_slots(pool: Pool) -> usize {
    match pool {
        Pool::Actor => 8,
        Pool::Attack => 32,
        Pool::Effect => 32,
    }
}

/// The engine [`Pool`] of an EXE1 object pool index (`1` Actor, `2` Attack, `3` Effect).
/// Unlike EXE2+, EXE1 places Attacks in Pool 2 and Effects in Pool 3.
pub fn pool_of_type(t: u8) -> Option<Pool> {
    match t {
        1 => Some(Pool::Actor),
        2 => Some(Pool::Attack),
        3 => Some(Pool::Effect),
        _ => None,
    }
}

/// The EXE1 object pool index of an engine [`Pool`].
pub fn type_of_pool(p: Pool) -> u8 {
    match p {
        Pool::Actor => 1,
        Pool::Attack => 2,
        Pool::Effect => 3,
    }
}

/// A chip's class in `content/exe1/compat/chips.toml` (`standard`, `navi`, `pa`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChipClass {
    #[default]
    Standard,
    Navi,
    Pa,
}

/// A chip entry (`chips.toml`): decoded from EXE1's `0x1C`-byte `ChipDataTable`
/// (`AREE 0x08007D70` / `AREJ 0x08007D3C`).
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

/// EXE1's asset names (`assets.toml`).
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

/// EXE1's text encodings (`text.toml`): US (`AREE`) and JP (`AREJ`), `first_control = 0xE5`.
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

/// An EXE1 panel type (`panels.toml`): `0=normal`, `1=cracked`, `2=broken`.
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

/// EXE1's battle status bits (`rules.toml`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleNumbers {
    #[serde(default)]
    pub statuses: BTreeMap<String, u8>,
}

/// One of EXE1's 12 NetBattle arenas (`stages.toml`, `gBattleState +0x0D`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StageEntry {
    pub index: u8,
    pub background: u8,
    pub name: String,
}

/// Address shifts of `AREJ` relative to `AREE` in `games.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameAddresses {
    #[serde(default)]
    pub code_shift: i32,
    #[serde(default)]
    pub save_shift: i32,
}

/// `games.toml`: `AREJ` relative to `AREE`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Games {
    pub jp: GameAddresses,
}

/// An object kind (`kinds.toml`): EXE1's pool and index.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KindEntry {
    pub pool: String,
    pub index: u8,
}

/// What EXE1's records name by number (`records.toml`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordNumbers {
    #[serde(default)]
    pub navis: BTreeMap<String, u8>,
    #[serde(default)]
    pub armors: BTreeMap<String, u8>,
    #[serde(default)]
    pub elements: BTreeMap<String, u8>,
    #[serde(default)]
    pub barriers: BTreeMap<String, u8>,
}

/// EXE1's compat tables (`content/exe1/compat`).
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

/// The 10 files of `content/exe1/compat/`.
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
const EXE1: [(&str, &str); 10] = [
    ("chips.toml", include_str!("../../../content/exe1/compat/chips.toml")),
    ("assets.toml", include_str!("../../../content/exe1/compat/assets.toml")),
    ("text.toml", include_str!("../../../content/exe1/compat/text.toml")),
    ("rules.toml", include_str!("../../../content/exe1/compat/rules.toml")),
    ("stages.toml", include_str!("../../../content/exe1/compat/stages.toml")),
    ("games.toml", include_str!("../../../content/exe1/compat/games.toml")),
    ("kinds.toml", include_str!("../../../content/exe1/compat/kinds.toml")),
    ("actions.toml", include_str!("../../../content/exe1/compat/actions.toml")),
    ("records.toml", include_str!("../../../content/exe1/compat/records.toml")),
    ("panels.toml", include_str!("../../../content/exe1/compat/panels.toml")),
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
    /// EXE1's compat compiled into the crate (requires `builtin` feature).
    #[cfg(feature = "builtin")]
    pub fn exe1() -> &'static Compat {
        static EXE1_COMPAT: std::sync::OnceLock<Compat> = std::sync::OnceLock::new();
        EXE1_COMPAT.get_or_init(|| {
            Compat::parse(|file| {
                Ok(EXE1
                    .iter()
                    .find(|(f, _)| *f == file)
                    .map(|(_, t)| (*t).to_string())
                    .unwrap_or_default())
            })
            .unwrap_or_else(|e| panic!("content/exe1/compat: {e}"))
        })
    }

    /// Read `content/exe1/compat` under a content root directory.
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

    pub fn chip_key(&self, id: u16) -> Option<&str> {
        self.chip_keys.get(&id).map(String::as_str)
    }

    pub fn chip(&self, id: u16) -> Option<String> {
        self.chip_key(id).map(String::from)
    }

    pub fn chip_entry(&self, key: &str) -> Option<&ChipEntry> {
        self.chips.get(key)
    }

    pub fn chip_by_id(&self, id: u16) -> Option<&ChipEntry> {
        self.chip_key(id).and_then(|k| self.chips.get(k))
    }

    pub fn panel_type(&self, n: u8) -> Result<PanelType, String> {
        self.panels
            .get(&n)
            .map(|_| PanelType(n))
            .ok_or_else(|| format!("panels.toml has no type {n}"))
    }

    pub fn panel_name(&self, n: u8) -> Result<&str, String> {
        self.panels
            .get(&n)
            .map(|p| p.name.as_str())
            .ok_or_else(|| format!("panels.toml has no type {n}"))
    }

    pub fn stage_by_index(&self, index: u8) -> Option<(&str, &StageEntry)> {
        self.stages.iter().find(|(_, e)| e.index == index).map(|(k, e)| (k.as_str(), e))
    }

    pub fn stage_by_background(&self, background: u8) -> Option<(&str, &StageEntry)> {
        self.stages.iter().find(|(_, e)| e.background == background).map(|(k, e)| (k.as_str(), e))
    }

    pub fn armor_name(&self, n: u8) -> Option<&str> {
        self.records.armors.iter().find(|&(_, &v)| v == n).map(|(k, _)| k.as_str())
    }

    pub fn element_name(&self, n: u8) -> Option<&str> {
        self.records.elements.iter().find(|&(_, &v)| v == n).map(|(k, _)| k.as_str())
    }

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

    pub fn kind(&self, key: &str) -> Option<(Pool, u8)> {
        let e = self.kinds.get(key)?;
        Some((parse_pool(&e.pool)?, e.index))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn armor_enum_rejects_missing_elec_and_maps_elements() {
        assert_eq!(Armor::from_u8(0), Some(Armor::Normal));
        assert_eq!(Armor::from_u8(1), None);
        assert_eq!(Armor::from_u8(2), Some(Armor::Heat));
        assert_eq!(Armor::from_u8(3), Some(Armor::Aqua));
        assert_eq!(Armor::from_u8(4), Some(Armor::Wood));
        assert_eq!(Armor::Heat.element(), Element::Fire);
        assert_eq!(Armor::Aqua.element(), Element::Aqua);
        assert_eq!(Armor::Wood.element(), Element::Wood);
    }

    #[test]
    fn exe1_pool_indices_put_attacks_in_pool2_and_effects_in_pool3() {
        assert_eq!(pool_of_type(1), Some(Pool::Actor));
        assert_eq!(pool_of_type(2), Some(Pool::Attack));
        assert_eq!(pool_of_type(3), Some(Pool::Effect));
        assert_eq!(pool_of_type(4), None);
    }

    #[test]
    fn builtin_compat_loads_and_matches_disk() {
        let c = Compat::exe1();
        assert_eq!(c.chip_key(1), Some("cannon"));
        assert_eq!(c.chip_entry("roll").map(|e| (e.id, e.class)), Some((0xA0, ChipClass::Navi)));
        assert_eq!(c.chip_entry("o-canon1").map(|e| (e.id, e.class)), Some((0xD4, ChipClass::Pa)));
        assert_eq!(c.stages.len(), 12);
        assert_eq!(c.armor_name(2), Some("heat"));
        assert_eq!(c.armor_name(1), None);

        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/exe1/compat");
        assert_eq!(&Compat::read(&dir).unwrap(), c);
    }
}
