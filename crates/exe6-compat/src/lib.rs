//! Compatibility with the original game: its numbers for EXE6's content
//! (content/exe6/compat, docs/design/content-model-v2.md §6), and what reads
//! them.
//!
//! - [`Compat`]: the tables, content key to the original's numbers (chip
//!   ids, action numbers, object slots, weapon routines, NameIDs, asset
//!   numbers...). [`Compat::of_content`] reads a content's; `Compat::exe6`
//!   is this repository's, built in (the `builtin` feature: tools and
//!   tests; the app reads the compat of the content it plays).
//! - [`codec`]: the game's setup records (navi stats, battle folders, chip
//!   hands, transformation requests, battle settings, the set's stages, SP
//!   deletion times) to the engine's types and back, for traces, real saves
//!   and link data.
//! - `trace` (feature `trace`): golden traces recorded from the original,
//!   replayed through the engine and compared with it.
//! - [`unlocks`]: what a save unlocks on the custom screen (Beast Out, the
//!   Crosses its flags own), as EXE6's rules' setup states it (the
//!   Crosses as a list).
//! - [`save`]: an EXE6 save file, and what a player's setup reads of it.
//! - [`version`]: Gregar or Falzar, as the original tells them apart (the
//!   engine knows a version by the name the rules declare).
//!
//! The engine never reads any of it: this crate depends on `saito-battle`,
//! never the other way (a test guards it), and content (Luau) can't load
//! compat's TOML.

#![forbid(unsafe_code)]

pub mod codec;
pub mod export;
pub mod import;
pub mod forms;
#[cfg(feature = "trace")]
pub mod trace;
pub mod save;
pub mod unlocks;
pub mod version;

pub use unlocks::Unlocks;
pub use version::GameVersion;

use saito_battle::Battle;
use saito_battle::kinds::player::{NaviAction, navi_action};
use saito_battle::object::{ObjectRef, Pool};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

/// The original's object type number of a pool (1, 3, 4: the `T1`, `T3`,
/// `T4` the traces print).
pub fn pool_type(pool: Pool) -> u8 {
    match pool {
        Pool::Actor => 1,
        Pool::Attack => 3,
        Pool::Effect => 4,
    }
}

/// A chip: its id, and the action and subtype its record names (the
/// latter two documentation).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChipEntry {
    pub id: u16,
    pub action: u8,
    pub subtype: u8,
}

/// A navi: its number (NaviStats+0x29) and NameID.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NaviEntry {
    pub navi: u8,
    pub name_id: u16,
}

/// One of MegaMan's forms: its number (NaviStats+0x2C) and NameID (the
/// base form has none of its own: MegaMan's).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormEntry {
    pub form: u8,
    #[serde(default)]
    pub name_id: Option<u16>,
}

/// An object kind: the object slot it fills (what the traces compare),
/// and the positions the trace comparison skips.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KindEntry {
    /// "actor", "attack" or "effect".
    pub pool: String,
    pub index: u8,
    /// Its position is register garbage until its init places it.
    #[serde(default)]
    pub scratch_position: bool,
    /// Its position is garbage while it has no sprite (header flag
    /// NO_SPRITE_UPDATE): the charge glow before its first update.
    #[serde(default)]
    pub scratch_position_without_sprite: bool,
    /// The fraction of its Z is register garbage.
    #[serde(default)]
    pub scratch_z_fraction: bool,
    /// Header-flag bits its spawner loads from the console's open bus (the
    /// boulder's `sub_80D2430` reads the byte from an address in the BIOS):
    /// the last BIOS opcode fetched, which an interrupt landing just before
    /// the read changes, so the two consoles of a battle can disagree on
    /// them. The engine keeps one value; the comparison skips these bits.
    #[serde(default)]
    pub open_bus_flags: u8,
    /// The actor-list entry type that places it (`off_80073A0`).
    #[serde(default)]
    pub actor_list_entry: Option<u8>,
}

/// A stage: the battle settings records (`BattleSettingsList1`) it is, its
/// panel layout's number and the address its actor list goes by.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StageEntry {
    pub settings: Vec<u8>,
    pub layout: u8,
    pub actor_list: u32,
}

/// The consoles' games (games.toml): what a console's traces and link
/// records carry that is its game's own. Every other table numbers the US
/// Falzar ROM's.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Games {
    #[serde(default)]
    pub gregar: GameAddresses,
    #[serde(default, rename = "jp-falzar")]
    pub jp_falzar: GameAddresses,
    #[serde(default, rename = "jp-gregar")]
    pub jp_gregar: GameAddresses,
}

/// Where a game's ROM has what the Falzar ROM's compat numbers by address.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameAddresses {
    /// How far after Falzar's this game's stage actor lists are (a battle
    /// settings record's bytes 12..16).
    #[serde(default)]
    pub actor_lists: u32,
    /// Kinds whose Z fraction is their spawner's address: by kind key, the
    /// Falzar ROM's address and this game's.
    #[serde(default)]
    pub spawner_z_fractions: BTreeMap<String, [u32; 2]>,
    /// Kinds whose panel Y is the low byte of a routine's address: by kind
    /// key, the Falzar ROM's and this game's.
    #[serde(default)]
    pub panel_ys: BTreeMap<String, [u8; 2]>,
    /// Kinds spawned with a routine's address as their X (a register their
    /// spawner left): by kind key, the Falzar ROM's address and this
    /// game's.
    #[serde(default)]
    pub spawner_xs: BTreeMap<String, [u32; 2]>,
    /// Kinds of `spawner_z_fractions` that drop from that Z to height 0
    /// (`sub_8001330`'s velocity, then gravity each tick): while they drop,
    /// this game's other address gives another velocity, so another Z (the
    /// same again once they land: the velocity takes up the difference).
    #[serde(default)]
    pub spawner_z_drops: BTreeMap<String, SpawnerZDrop>,
}

/// How a `spawner_z_drops` kind drops: in `ticks` ticks (its timer counts
/// them down), falling by `gravity` (16.16) a tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpawnerZDrop {
    pub ticks: i32,
    pub gravity: i32,
}

/// A console's game: the US Falzar or Gregar, or the Japanese ones (EXE6).
/// (None is the default: a console's game is the one something states.)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Game {
    Falzar,
    Gregar,
    JpFalzar,
    JpGregar,
}

impl Game {
    /// A trace's names for it: the version ("falzar", "gregar") and the
    /// region ("us", "jp"). None for any other name: no game stands for
    /// one a trace doesn't state.
    pub fn of_names(version: &str, region: &str) -> Option<Game> {
        match (version, region) {
            ("falzar", "us") => Some(Game::Falzar),
            ("gregar", "us") => Some(Game::Gregar),
            ("falzar", "jp") => Some(Game::JpFalzar),
            ("gregar", "jp") => Some(Game::JpGregar),
            _ => None,
        }
    }
}

impl Games {
    /// What `game`'s ROM has where the US Falzar's compat has its numbers
    /// (None for the US Falzar itself).
    fn of(&self, game: Game) -> Option<&GameAddresses> {
        match game {
            Game::Falzar => None,
            Game::Gregar => Some(&self.gregar),
            Game::JpFalzar => Some(&self.jp_falzar),
            Game::JpGregar => Some(&self.jp_gregar),
        }
    }

    /// A stage's actor list as `game`'s ROM addresses it, by Falzar's
    /// address (the one stages.toml has).
    pub fn actor_list(&self, game: Game, falzar: u32) -> u32 {
        falzar + self.of(game).map_or(0, |g| g.actor_lists)
    }

    /// An object's Z as a `game` console has it: a Z that is a spawner's
    /// Falzar address, or whose fraction is that address's low half (the
    /// content keeps the Falzar ROM's), has that game's.
    pub fn z(&self, game: Game, z: i32) -> i32 {
        let Some(g) = self.of(game) else { return z };
        let addresses = || g.spawner_z_fractions.values();
        if let Some([_, other]) = addresses().find(|[falzar, _]| *falzar == z as u32) {
            return *other as i32;
        }
        let fraction = z as u32 & 0xFFFF;
        match addresses().find(|[falzar, _]| falzar & 0xFFFF == fraction) {
            Some([_, other]) => ((z as u32 & !0xFFFF) | (other & 0xFFFF)) as i32,
            None => z,
        }
    }

    /// What a `game` console adds to the Z of a `kind` object that drops
    /// from its spawner's address (`spawner_z_drops`), at `z` with `timer`
    /// ticks left to land: the content's drop starts from the content's
    /// address, the console's from its own. (Its starting height's whole
    /// part is the one whose drop reaches `z` after that many ticks.)
    pub fn drop_z_offset(&self, game: Game, kind: &str, z: i32, timer: u16) -> i32 {
        let Some(g) = self.of(game) else { return 0 };
        let (Some(d), Some(&[ours, theirs])) = (g.spawner_z_drops.get(kind), g.spawner_z_fractions.get(kind)) else {
            return 0;
        };
        let t = d.ticks - timer as i32;
        if !(1..=d.ticks).contains(&t) {
            return 0;
        }
        let drop = (d.ticks * d.ticks).wrapping_mul(d.gravity) >> 1;
        let at = |start: i32| {
            let v = start.wrapping_neg().wrapping_sub(drop) / d.ticks;
            start.wrapping_add(t * v).wrapping_add(d.gravity.wrapping_mul(t * (t - 1) / 2))
        };
        let start = |whole: i32, address: u32| (whole << 16) | (address & 0xFFFF) as i32;
        (-0x100..0x100)
            .find(|&whole| at(start(whole, ours)) == z)
            .map_or(0, |whole| at(start(whole, theirs)).wrapping_sub(z))
    }

    /// An object's X as a `game` console has it: a kind's whose X is a
    /// routine's Falzar address (`spawner_xs`) has that game's.
    pub fn x(&self, game: Game, kind: &str, x: i32) -> i32 {
        match self.of(game).and_then(|g| g.spawner_xs.get(kind)) {
            Some(&[falzar, other]) if x as u32 == falzar => other as i32,
            _ => x,
        }
    }

    /// An object's panel Y as a `game` console has it: a kind's whose is a
    /// routine's address byte (`panel_ys`) is that game's.
    pub fn panel_y(&self, game: Game, kind: &str, y: u8) -> u8 {
        match self.of(game).and_then(|g| g.panel_ys.get(kind)) {
            Some(&[falzar, other]) if y == falzar => other,
            _ => y,
        }
    }
}

/// Records a setup names by byte.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Records {
    /// The save's SP navi deletion-time slots (`byte_203EB00`), by index.
    #[serde(default)]
    pub sp_slots: BTreeMap<String, u8>,
    /// The rocks a stage places, by the argument of the actor list's
    /// entry (`byte_80CF934`'s row).
    #[serde(default)]
    pub rock_variants: BTreeMap<String, u8>,
    /// The projectile's variants a navi's stats name as a shot program
    /// (NaviStats+0x4D, +0x4F), by the row of `off_80C4C78`.
    #[serde(default)]
    pub projectile_variants: BTreeMap<String, u8>,
    /// The barriers a navi's stats name as its first barrier (NaviStats+
    /// 0x06), by the type `sub_801A7CC` takes.
    #[serde(default)]
    pub barriers: BTreeMap<String, u8>,
}

/// The original's numbers of rule definitions (rules.toml): only
/// `gen-content check` reads them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleNumbers {
    /// Beast Out lock-on modes (`jt_8026584`), by key.
    #[serde(default)]
    pub lockon: BTreeMap<String, u8>,
    /// Statuses (`off_80209EC`): a hit's status byte, by key.
    #[serde(default)]
    pub statuses: BTreeMap<String, u8>,
    /// The identities with a key of their own (the field objects', and
    /// the navi chips' navis' for what they wear): the NameID of each, by
    /// key (a navi's and a form's is in navis.toml and forms.toml).
    #[serde(default)]
    pub identities: BTreeMap<String, u16>,
    /// The rules' roles (rules/roles.luau), by role name: the effect
    /// (`byte_80E0398`), hit spark (`byte_80E0804`), hit region
    /// (`PanelOffsetListsPointerTable`) and collision type
    /// (`byte_8019C7C`) number the original's routines name each by.
    #[serde(default)]
    pub effects: BTreeMap<String, u8>,
    #[serde(default)]
    pub sparks: BTreeMap<String, u8>,
    #[serde(default)]
    pub regions: BTreeMap<String, u8>,
    #[serde(default)]
    pub collision: BTreeMap<String, u8>,
    /// Likewise the sound and music (the song table's entries) and the
    /// banner (`pt_801EF84`) each role of those groups names.
    #[serde(default)]
    pub sounds: BTreeMap<String, u16>,
    #[serde(default)]
    pub music: BTreeMap<String, u16>,
    #[serde(default)]
    pub banners: BTreeMap<String, u8>,
    /// And the sprite each role of `sprites` names, as "cc-ii" (the
    /// category's byte offset and the index, as assets.toml writes one).
    #[serde(default)]
    pub sprites: BTreeMap<String, String>,
}

/// Asset names and the ROM's numbers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assets {
    /// "cc-ii": the sprite category's byte offset and the index, in hex.
    #[serde(default)]
    pub sprites: BTreeMap<String, String>,
    /// Song-table entries (music and sound effects share it).
    #[serde(default)]
    pub sounds: BTreeMap<String, u16>,
    #[serde(default)]
    pub backgrounds: BTreeMap<String, u8>,
    /// Banner ids (a multiple of 4).
    #[serde(default)]
    pub banners: BTreeMap<String, u8>,
    #[serde(default)]
    pub mugshots: BTreeMap<String, u8>,
}

/// The game's text encoding: what each byte below `first_control` draws,
/// and what the dialogue font draws past them (bytes 0xE0-0xE3, then the
/// two-byte codes E4 00 on).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Text {
    pub glyphs: Vec<String>,
    pub first_control: u8,
    #[serde(default)]
    pub dialogue_glyphs: Vec<String>,
    /// The Japanese ROMs' encoding (JP Falzar and Gregar share it): their
    /// fonts' glyphs, in the same shape.
    #[serde(default)]
    pub jp: Encoding,
}

/// A text encoding of other ROMs than the US ones (`Text::jp`): what each
/// byte below `Text::first_control` draws, and the dialogue font's glyphs
/// past them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Encoding {
    pub glyphs: Vec<String>,
    #[serde(default)]
    pub dialogue_glyphs: Vec<String>,
}

/// The NaviCust programs' numbers (navicust.toml).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NaviCustNumbers {
    pub programs: BTreeMap<String, u8>,
}

/// content/exe6/compat: the original's numbers by content key. Every map
/// is key to numbers. One key may have several numbers (a weapon's alias
/// routines, a stage's settings records), and several actions may share a
/// number (the chips of one action handler); otherwise a number belongs to
/// one key: two definitions with one number is an error when the tables
/// are read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Compat {
    pub chips: BTreeMap<String, ChipEntry>,
    pub actions: BTreeMap<String, u8>,
    pub navis: BTreeMap<String, NaviEntry>,
    pub forms: BTreeMap<String, FormEntry>,
    pub weapons: BTreeMap<String, Vec<u8>>,
    pub kinds: BTreeMap<String, KindEntry>,
    pub stages: BTreeMap<String, StageEntry>,
    pub records: Records,
    pub rules: RuleNumbers,
    pub assets: Assets,
    pub text: Text,
    pub games: Games,
    /// The patch cards by the number a Japanese save's card list holds
    /// (patch-cards.toml).
    pub patch_cards: BTreeMap<String, u8>,
    /// The NaviCust programs by their number (navicust.toml): a part id
    /// is 4 x the number + its color variant.
    pub navicust: NaviCustNumbers,
    /// The kinds by the slot they fill: the first by key, where several
    /// of the content's kinds are one of the original's objects (each user
    /// of a shared object making its own kind), which agree on the slot.
    slots: BTreeMap<(Pool, u8), String>,
    /// The game whose ids it numbers (`exe6`): its keys are those ids, local
    /// to the game (`minibomb`; docs/design/content-model-v2.md §4.0).
    pub root: String,
}

/// The files, in the order they are read.
pub const FILES: [&str; 13] = [
    "chips.toml",
    "actions.toml",
    "navis.toml",
    "forms.toml",
    "weapons.toml",
    "kinds.toml",
    "stages.toml",
    "records.toml",
    "rules.toml",
    "assets.toml",
    "text.toml",
    "games.toml",
    "patch-cards.toml",
];

/// The game EXE6's compat numbers.
pub const ROOT: &str = "exe6";

/// This repository's compat (content/exe6/compat), built in (the `builtin` feature: tools and tests; the app reads
/// the compat of the content it plays, [`Compat::of_content`]).
#[cfg(feature = "builtin")]
const EXE6: [(&str, &str); 14] = [
    ("chips.toml", include_str!("../../../content/exe6/compat/chips.toml")),
    ("actions.toml", include_str!("../../../content/exe6/compat/actions.toml")),
    ("navis.toml", include_str!("../../../content/exe6/compat/navis.toml")),
    ("forms.toml", include_str!("../../../content/exe6/compat/forms.toml")),
    ("weapons.toml", include_str!("../../../content/exe6/compat/weapons.toml")),
    ("kinds.toml", include_str!("../../../content/exe6/compat/kinds.toml")),
    ("stages.toml", include_str!("../../../content/exe6/compat/stages.toml")),
    ("records.toml", include_str!("../../../content/exe6/compat/records.toml")),
    ("rules.toml", include_str!("../../../content/exe6/compat/rules.toml")),
    ("assets.toml", include_str!("../../../content/exe6/compat/assets.toml")),
    ("text.toml", include_str!("../../../content/exe6/compat/text.toml")),
    ("games.toml", include_str!("../../../content/exe6/compat/games.toml")),
    ("patch-cards.toml", include_str!("../../../content/exe6/compat/patch-cards.toml")),
    ("navicust.toml", include_str!("../../../content/exe6/compat/navicust.toml")),
];

impl Compat {
    /// The original's number for `kind` asset `name` (assets.toml's: a
    /// sprite's category and index as one, `0xCCII`): what the engine's
    /// asset of that name is, by the content's name for it.
    pub fn asset_number(&self, kind: saito_content_api::AssetKind, name: &str) -> Option<u16> {
        use saito_content_api::AssetKind;
        let a = &self.assets;
        match kind {
            AssetKind::Sprite => a.sprites.get(name).and_then(|s| s.parse::<saito_content_api::SpriteNumber>().ok()).map(|s| u16::from_be_bytes([s.category, s.index])),
            AssetKind::Sound => a.sounds.get(name).copied(),
            AssetKind::Banner => a.banners.get(name).map(|&n| n as u16),
            AssetKind::Background => a.backgrounds.get(name).map(|&n| n as u16),
            AssetKind::Mugshot => a.mugshots.get(name).map(|&n| n as u16),
        }
    }

    /// The name assets.toml gives `kind` asset number `n`.
    pub fn asset_name(&self, kind: saito_content_api::AssetKind, n: u16) -> Option<&str> {
        use saito_content_api::AssetKind;
        let a = &self.assets;
        fn find(m: &BTreeMap<String, u8>, n: u16) -> Option<&str> {
            m.iter().find(|&(_, &v)| v as u16 == n).map(|(k, _)| k.as_str())
        }
        match kind {
            AssetKind::Sprite => a
                .sprites
                .iter()
                .find(|(_, v)| v.parse::<saito_content_api::SpriteNumber>().is_ok_and(|s| u16::from_be_bytes([s.category, s.index]) == n))
                .map(|(k, _)| k.as_str()),
            AssetKind::Sound => a.sounds.iter().find(|&(_, &v)| v == n).map(|(k, _)| k.as_str()),
            AssetKind::Banner => find(&a.banners, n),
            AssetKind::Background => find(&a.backgrounds, n),
            AssetKind::Mugshot => find(&a.mugshots, n),
        }
    }
}

impl Compat {
    /// The number patch card `key` is printed with and a Japanese save holds (patch-cards.toml).
    pub fn patch_card_number(&self, key: &str) -> Option<u8> {
        self.patch_cards.get(key).copied()
    }

    /// EXE6's compat, as this repository's content/exe6/compat has it (built in: the `builtin` feature).
    #[cfg(feature = "builtin")]
    pub fn exe6() -> &'static Compat {
        static EXE6_COMPAT: std::sync::OnceLock<Compat> = std::sync::OnceLock::new();
        EXE6_COMPAT.get_or_init(|| {
            Compat::parse(|file| Ok(EXE6.iter().find(|(f, _)| *f == file).map(|(_, t)| t.to_string()).unwrap_or_default()))
                .unwrap_or_else(|e| panic!("content/exe6/compat: {e}"))
        })
    }

    /// EXE6's compat for `content`: EXE6's own (the engine's test content,
    /// which borrows EXE6's modules, writes EXE6's ids: a match plays one
    /// game, docs/design/content-model-v2.md §4.0).
    #[cfg(feature = "builtin")]
    pub fn exe6_for(_content: &saito_battle::Content) -> &'static Compat {
        Compat::exe6()
    }

    /// The compat of the content directory `content` (a bundle's, or the repository's content/): its
    /// `exe6/compat` folder, read.
    pub fn of_content(content: &Path) -> Result<Compat, String> {
        Compat::read(&content.join(ROOT).join("compat"))
    }

    /// Read a compat folder.
    pub fn read(dir: &Path) -> Result<Compat, String> {
        Compat::parse(|file| {
            let path = dir.join(file);
            saito_files::read_to_string(&path).map_err(|e| format!("reading {}: {e}", path.display()))
        })
    }

    /// Parse the files `text` gives by name.
    fn parse(text: impl Fn(&str) -> Result<String, String>) -> Result<Compat, String> {
        fn get<T: serde::de::DeserializeOwned>(text: &impl Fn(&str) -> Result<String, String>, file: &str) -> Result<T, String> {
            toml::from_str(&text(file)?).map_err(|e| format!("{file}: {e}"))
        }
        let mut c = Compat {
            chips: get(&text, "chips.toml")?,
            actions: get(&text, "actions.toml")?,
            navis: get(&text, "navis.toml")?,
            forms: get(&text, "forms.toml")?,
            weapons: get(&text, "weapons.toml")?,
            kinds: get(&text, "kinds.toml")?,
            stages: get(&text, "stages.toml")?,
            records: get(&text, "records.toml")?,
            rules: get(&text, "rules.toml")?,
            assets: get(&text, "assets.toml")?,
            text: get(&text, "text.toml")?,
            games: get(&text, "games.toml")?,
            patch_cards: get(&text, "patch-cards.toml")?,
            navicust: get(&text, "navicust.toml")?,
            slots: BTreeMap::new(),
            root: ROOT.to_string(),
        };
        for (k, e) in &c.kinds {
            let pool = Pool::from_name(&e.pool)
                .ok_or_else(|| format!("kinds.toml: {k}'s pool {:?} is not actor, attack or effect", e.pool))?;
            // (Several kinds may fill one slot, the original's one object
            // that several users of it make each their own of; what the
            // comparison knows of the slot must then be the same.)
            match c.slots.get(&(pool, e.index)) {
                Some(other) if c.kinds[other] != *e => {
                    return Err(format!(
                        "kinds.toml: {k} and {other} both fill {} #{:#04X}, and differ in what the comparison knows of it",
                        e.pool, e.index
                    ));
                }
                Some(_) => {}
                None => {
                    c.slots.insert((pool, e.index), k.clone());
                }
            }
        }
        c.check_unique()?;
        Ok(c)
    }

    /// No number belongs to two keys (but the actions', which share
    /// theirs, and the kinds', checked by slot above).
    fn check_unique(&self) -> Result<(), String> {
        fn unique<'a, V: Ord + std::fmt::Debug>(
            what: &str,
            entries: impl Iterator<Item = (&'a String, V)>,
        ) -> Result<(), String> {
            let mut seen: BTreeMap<V, &String> = BTreeMap::new();
            for (key, v) in entries {
                if let Some(other) = seen.get(&v) {
                    return Err(format!("{what}: {other} and {key} are both {v:#X?}"));
                }
                seen.insert(v, key);
            }
            Ok(())
        }
        unique("chips.toml", self.chips.iter().map(|(k, c)| (k, c.id)))?;
        unique("navis.toml", self.navis.iter().map(|(k, n)| (k, n.navi)))?;
        unique("navis.toml: NameIDs", self.navis.iter().map(|(k, n)| (k, n.name_id)))?;
        unique("forms.toml", self.forms.iter().map(|(k, f)| (k, f.form)))?;
        unique("forms.toml: NameIDs", self.forms.iter().filter_map(|(k, f)| Some((k, f.name_id?))))?;
        unique("weapons.toml: routines", self.weapons.iter().flat_map(|(k, routines)| routines.iter().map(move |&n| (k, n))))?;
        unique("stages.toml: settings records", self.stages.iter().flat_map(|(k, st)| st.settings.iter().map(move |&n| (k, n))))?;
        unique("records.toml: sp_slots", self.records.sp_slots.iter().map(|(k, &n)| (k, n)))?;
        unique("records.toml: rock_variants", self.records.rock_variants.iter().map(|(k, &n)| (k, n)))?;
        unique("records.toml: projectile_variants", self.records.projectile_variants.iter().map(|(k, &n)| (k, n)))?;
        unique("records.toml: barriers", self.records.barriers.iter().map(|(k, &n)| (k, n)))?;
        unique("patch-cards.toml", self.patch_cards.iter().map(|(k, &n)| (k, n)))?;
        unique("navicust.toml", self.navicust.programs.iter().map(|(k, &n)| (k, n)))?;
        unique("rules.toml: lockon", self.rules.lockon.iter().map(|(k, &n)| (k, n)))?;
        unique("rules.toml: statuses", self.rules.statuses.iter().map(|(k, &n)| (k, n)))?;
        unique("assets.toml: sprites", self.assets.sprites.iter().map(|(k, n)| (k, n.clone())))?;
        unique("assets.toml: sounds", self.assets.sounds.iter().map(|(k, &n)| (k, n)))?;
        unique("assets.toml: backgrounds", self.assets.backgrounds.iter().map(|(k, &n)| (k, n)))?;
        unique("assets.toml: banners", self.assets.banners.iter().map(|(k, &n)| (k, n)))?;
        unique("assets.toml: mugshots", self.assets.mugshots.iter().map(|(k, &n)| (k, n)))?;
        Ok(())
    }

    /// EXE6's compat with `file` replaced by `text`, as it reads (for the
    /// tests of what reading rejects).
    #[doc(hidden)]
    #[cfg(feature = "builtin")]
    pub fn exe6_with(file: &str, text: &str) -> Result<Compat, String> {
        Compat::parse(|f| {
            Ok(if f == file { text.to_string() } else { EXE6.iter().find(|(name, _)| *name == f).map(|(_, t)| t.to_string()).unwrap_or_default() })
        })
    }

    /// A definition's id if compat has numbers for it (the game's, or an
    /// engine key), else None (a support pack's anonymous definition,
    /// `exelib:regions#57`: it has no EXE6 number).
    pub fn compat_key<'k>(&self, _content: &saito_battle::Content, key: &'k str) -> Option<&'k str> {
        saito_content_api::keys::root_of(key).is_none().then_some(key)
    }

    /// [`Compat::compat_key`] for messages and lookups that need one: the
    /// key itself when it is a support pack's.
    fn compat_key_or_own<'k>(&self, content: &saito_battle::Content, key: &'k str) -> &'k str {
        self.compat_key(content, key).unwrap_or(key)
    }

    /// The kind that fills an object slot (the first by key, where
    /// several do), and its entry.
    pub fn kind_at(&self, pool: Pool, index: u8) -> Option<(&str, &KindEntry)> {
        let key = self.slots.get(&(pool, index))?;
        Some((key.as_str(), &self.kinds[key]))
    }

    /// The key of the chip with this id.
    pub fn chip_key(&self, id: u16) -> Option<&str> {
        self.chips.iter().find(|(_, c)| c.id == id).map(|(k, _)| k.as_str())
    }

    /// The key of the weapon a routine number names.
    pub fn weapon_key(&self, routine: u8) -> Option<&str> {
        self.weapons.iter().find(|(_, n)| n.contains(&routine)).map(|(k, _)| k.as_str())
    }

    /// The key of the navi with this number.
    pub fn navi_key(&self, navi: u8) -> Option<&str> {
        self.navis.iter().find(|(_, n)| n.navi == navi).map(|(k, _)| k.as_str())
    }

    /// The key of MegaMan's form with this number.
    pub fn form_key(&self, form: u8) -> Option<&str> {
        self.forms.iter().find(|(_, f)| f.form == form).map(|(k, _)| k.as_str())
    }

    /// The key of the stage a battle settings record (by its index in
    /// `BattleSettingsList1`) is.
    pub fn stage_key(&self, settings: u8) -> Option<&str> {
        self.stages.iter().find(|(_, st)| st.settings.contains(&settings)).map(|(k, _)| k.as_str())
    }

    /// The original's object slot for object `r`'s kind. The engine never
    /// learns it: the object records the kind's handle, and compat has the
    /// slot by the kind's key.
    pub fn object_slot(&self, b: &Battle, r: ObjectRef) -> Result<(Pool, u8), String> {
        let kind = b.content.defs.kind(b.objects.get(r).kind);
        let key = self.compat_key_or_own(&b.content, &kind.key);
        let e = self.kinds.get(key).ok_or_else(|| format!("kinds.toml has no {key:?}"))?;
        match Pool::from_name(&e.pool) {
            Some(pool) if pool == kind.pool => Ok((pool, e.index)),
            _ => Err(format!("kinds.toml puts {key} in the {} pool; it is defined in the {}", e.pool, kind.pool.name())),
        }
    }

    /// What a navi runs when its CurAction is the original's `number`: one
    /// of the framework's states, else the rules' own action or the
    /// content action compat gives the number (the first by key, where
    /// several share it). None for a number nothing here has.
    pub fn navi_action_numbered(&self, content: &saito_battle::Content, number: u8) -> Option<NaviAction> {
        use saito_battle::kinds::player::EngineAction;
        if let Some(state) = NaviAction::state(number) {
            return Some(state);
        }
        let keys = || self.actions.iter().filter(|&(_, &n)| n == number).map(|(key, _)| key.as_str());
        if let Some(e) = EngineAction::ALL.into_iter().find(|e| keys().any(|k| k == e.key())) {
            return Some(NaviAction::Engine(e));
        }
        keys().find_map(|key| content.defs.action_by_key(key)).map(NaviAction::Content)
    }

    /// The original's action number for object `r`'s CurAction: a navi's
    /// NaviAction (the framework's states as themselves, the rules'
    /// actions and content's by key), any other object's its own byte.
    pub fn navi_action(&self, b: &Battle, r: ObjectRef) -> Result<u8, String> {
        if b.objects.get(r).actor.is_none() {
            return Ok(b.objects.get(r).action);
        }
        let action = navi_action(b, r);
        if let Some(n) = action.state_number() {
            return Ok(n);
        }
        let key = match action {
            NaviAction::Engine(e) => e.key(),
            NaviAction::Content(h) => self.compat_key_or_own(&b.content, &b.content.defs.action(h).key),
            state => unreachable!("{state:?} is a state"),
        };
        self.actions.get(key).copied().ok_or_else(|| format!("actions.toml has no {key:?}"))
    }
}
