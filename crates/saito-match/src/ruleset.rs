//! A ruleset: which builds may play a match (docs/design/app-ui.md §2.59;
//! docs/design/rules-in-luau.md, "Rulesets"; docs/design/versions.md §2.2,
//! §2.3). Its name, whether each build must be one version's (Versions: one
//! per build, or mixed), and for each of its game's categories the items
//! it doesn't allow: what may be played, and nothing else (open setups is
//! the lobby's setting beside it: the user, "i think closed setup should
//! not be part of the ruleset actually"). It says nothing of how a round
//! plays, so the simulation never reads it.
//!
//! - **The game's categories and presets** ([`Rulesets`], read from the
//!   game's own data, its rules/rulesets module): a category is a fact of
//!   the rules' setup that names definitions, by the fact's name; its
//!   registry, the field of a record that names one and its items are the
//!   fact's type's ([`Category`]). An item is a definition, or one variant
//!   of one where the fact's record chooses one (its `variant`: EXE5's and
//!   EXE6's Bass-Cross MegaMan card, each version's, as a NaviCust
//!   program's color is chosen; [`Item`]). The presets are the game's
//!   rulesets ready-made, in order, the first a player's until they pick
//!   another.
//! - **The game's groups** ([`Group`]): each version of the game as what a
//!   save of it can own that the other's can't (docs/design/versions.md
//!   §2.2). A group is one of the game's builds data's (`build::Group`: its
//!   id, its color, its name in the builds' strings), and its members are
//!   the chips and forms whose own `version` names it (EXE6's Giga chips,
//!   Crosses and Beast forms, the Cybeasts among them; EXE4's and EXE5's
//!   souls and Giga chips) and the variants of its name (Bass-Cross
//!   MegaMan's). A category's items in a group are its quick choice, and a
//!   ruleset of one version per build holds every build to one group.
//! - **A ruleset** ([`Ruleset`]): what it doesn't name is allowed, so a
//!   definition the game gains later is allowed by every ruleset until one
//!   holds it back. A category over a field of a list's records may be held
//!   back per record too, by a field of the record ([`Category::by`]: EXE5's
//!   partners' PartyCust programs, by each partner's navi): an item is then
//!   refused where it is held back for every record or for the record's own
//!   key (a union), and allowing it for every record leaves a record's own
//!   ban standing. As text (a file, the lobby's wire) it names its items by
//!   their names in the game, a variant after its definition's
//!   (`bass-cross-megaman/gregar`: [`Ruleset::banned_names`],
//!   [`Ruleset::of_names`]).
//! - **A build under it** ([`Ruleset::problems`]; `build::Checked::under`):
//!   one problem for each item a category's fact of the build names that
//!   the ruleset doesn't allow, about every entry that names it
//!   ([`Wrong::NotAllowed`]: each copy of a chip), and with one version per
//!   build one where what it holds is more than one group's
//!   ([`Wrong::Mixed`]), read from what the build holds. Nothing is taken
//!   out of a build: one may hold what the ruleset doesn't allow (made under
//!   another, or the ruleset changed since), which is then its problem. (An
//!   editor keeps it from being added: the app's, docs/design/app-ui.md
//!   §2.68.)
//!
//! This module names no game, no category, no version and no fact: they are
//! the game's data, and a fact's definitions are read by its type.

use crate::build::Builds;
use crate::check::Problem;
use crate::facts::{self, Stated};
use crate::{Side, Wrong, ids};
use saito_battle::content::{ChipClass, ChipFlags, Content, PlayerFact};
use serde::{Deserialize, Serialize};
use serde::de::IntoDeserializer;
use saito_content_api::{ChipHandle, Data, DataKey, EntryHandle, FieldType, FormHandle, NaviHandle, Registry};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The text table of the game's strings that names the categories
/// (`category.<fact>`) and the presets (`preset.<id>`). (A group is named
/// as its version is: `build::TEXT_TABLE`'s `version.<id>`.)
pub const TEXT_TABLE: &str = "rulesets";

/// The module of a game's rules that holds its rulesets' data.
const MODULE: &str = "rules/rulesets";

/// The field of a fact's record that chooses its definition's variant (a
/// patch card's: Bass-Cross MegaMan's version), whose variants are the
/// versions the definition's data names ([`variants_of`]).
pub const VARIANT: &str = "variant";

/// The field of a definition's data that says the version a part of it is
/// the variant of that version's (a patch card's effect: an effect only
/// Gregar's Bass-Cross MegaMan has says `version = "gregar"`).
const VARIANT_OF: &str = "version";

/// What a category holds back: a definition of its registry, by handle, or
/// one variant of one (a card each version's ROM gives effects of its own:
/// the variant chosen for it in a build, by its name, a version's id).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Item {
    pub def: u16,
    pub variant: Option<String>,
}

impl Item {
    /// The definition `def` itself.
    pub fn of(def: u16) -> Item {
        Item { def, variant: None }
    }
}

/// What a ruleset may hold back of a build: one fact of the rules' setup
/// that names definitions (a navi, a list of chips in a record with their
/// codes, a list of patch cards, a form, a list of forms), and its items.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Category {
    /// The fact's name, which is the category's too.
    pub fact: String,
    /// The registry its definitions are of (an entry's collection in `of`).
    pub registry: Registry,
    pub of: Option<String>,
    /// The items a build can hold of it: the navis a side can play, the
    /// chips a folder lists (and the game's chips of the classes the category
    /// names besides: the Program Advances EXE4's and EXE5's auto battle data
    /// holds, which no folder does), the forms the fact offers, else the registry's
    /// definitions of the game (those whose data states the field the
    /// category names in `having`: EXE5's team navis' `party`, the navis a
    /// party can hold); a definition with variants, where the fact's record
    /// chooses one, each of its variants in its place.
    pub items: Vec<Item>,
    /// Of a category over a field of a list's records (a path, `outer.inner`):
    /// the field of the outer list's records that keys its bans per record
    /// (EXE5's `party.programs`, by each partner's `navi`), as a ruleset holds
    /// them back for one record's key besides for every record.
    pub by: Option<By>,
    /// The category whose page shows this one's (EXE5's party's): a page
    /// lists no row of its own for it.
    pub within: Option<String>,
}

/// The field a category's bans are kept by per record ([`Category::by`]):
/// its name, and the definitions it names (a navi).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct By {
    pub field: String,
    pub registry: Registry,
    pub of: Option<String>,
}

impl Category {
    /// Its key in the game's strings' [`TEXT_TABLE`].
    pub fn text_key(&self) -> String {
        format!("category.{}", self.fact)
    }
}

/// A version of the game as what only its saves can own (docs/design/versions.md
/// §2.2): its id and color (the builds data's group's), and its members.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub id: String,
    pub color: u32,
    members: BTreeSet<(Registry, u16)>,
    /// Version-exclusive enum choice variants `(fact_name, variant_name)` (e.g. EXE3's `("style_type", "ground")`).
    variants: BTreeSet<(String, String)>,
}

impl Group {
    /// Its name's key in the game's strings' builds table
    /// (`build::TEXT_TABLE`), its version's.
    pub fn text_key(&self) -> String {
        format!("version.{}", self.id)
    }

    /// Whether item `item` of `registry` is the group's: a definition whose
    /// own `version` names it, or a variant of its name.
    pub fn has(&self, registry: Registry, item: &Item) -> bool {
        match &item.variant {
            Some(v) => *v == self.id,
            None => self.members.contains(&(registry, item.def)),
        }
    }

    /// The `(fact, variant)` choice variants exclusive to this version group.
    pub fn variants(&self) -> impl Iterator<Item = (&str, &str)> + '_ {
        self.variants.iter().map(|(f, v)| (f.as_str(), v.as_str()))
    }
}

/// A ruleset's name: a preset's id (worded in each player's language), the
/// name a player gave their own, or the other player's (a lobby's host's,
/// which the joiner holds: a ruleset's name doesn't go over the wire, the
/// user: "ruleset name shouldn't travel to the opponent"; where its rules
/// are a preset's, it is that preset).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Name {
    Preset(String),
    Own(String),
    Theirs,
}

impl Name {
    /// A preset's key in the game's strings' [`TEXT_TABLE`], or the other
    /// player's (`theirs`: "Host's ruleset"); none of a player's own.
    pub fn text_key(&self) -> Option<String> {
        match self {
            Name::Preset(id) => Some(format!("preset.{id}")),
            Name::Theirs => Some("theirs".to_string()),
            Name::Own(_) => None,
        }
    }
}

fn is_all_none(arr: &[Option<u32>; 5]) -> bool {
    arr.iter().all(Option::is_none)
}

/// Optional numeric limit overrides for a custom ruleset (`S-086`).
/// `None` preserves the game's original limit.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    /// Per-name restrictions use local pack names so they survive export and lobby transfer.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub single_copy: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub require_default: BTreeSet<String>,
    /// Standard chip max copies per chip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standard_copies: Option<u32>,
    /// EXE6 per-MB-tier max copies: `[<=19, 20..=29, 30..=39, 40..=49, >=50]` (game defaults: `[5, 4, 3, 2, 1]`).
    #[serde(default, skip_serializing_if = "is_all_none")]
    pub mb_tier_copies: [Option<u32>; 5],
    /// Max copies of a single Mega chip (game default: 1 in EXE4/5, MB-tier in EXE6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mega_copies: Option<u32>,
    /// Max total Mega chips in a folder (`None` = navi's Mega limit).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mega_total: Option<u32>,
    /// Max copies of a single Giga chip (game default: 1 in EXE4/5, MB-tier in EXE6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub giga_copies: Option<u32>,
    /// Max total Giga chips in a folder (`None` = navi's Giga limit).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub giga_total: Option<u32>,
    /// EXE5 / EXE6 Patch card max total MB (game default: 80).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patch_card_mb: Option<u32>,
    /// EXE2 max total `*`-code chips in a folder (`None` = unlimited).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub star_total: Option<u32>,
    /// Regular chip max MB override (`None` = navi's Regular Memory, typically 50 MB; S-213).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regular_mb: Option<u32>,
    /// EXE6 Tag chip pair combined max MB override (`None` = game default 60 MB; S-213).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag_mb: Option<u32>,
    /// EXE5 max copies of a single Dark chip (`None` = game default 1; S-222).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dark_copies: Option<u32>,
    /// EXE5 max total Dark chips in a folder (`None` = game default 3; S-222).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dark_total: Option<u32>,
}

impl Limits {
    pub const EXE6_MB_DEFAULTS: [u32; 5] = [5, 4, 3, 2, 1];
    pub const DEFAULT_STANDARD_COPIES: u32 = 4;
    pub const DEFAULT_MEGA_COPIES: u32 = 1;
    pub const DEFAULT_GIGA_COPIES: u32 = 1;
    pub const DEFAULT_PATCH_CARD_MB: u32 = 80;
    pub const DEFAULT_REGULAR_MB: u32 = 50;
    pub const DEFAULT_TAG_MB: u32 = 60;
    pub const DEFAULT_DARK_COPIES: u32 = 1;
    pub const DEFAULT_DARK_TOTAL: u32 = 3;

    pub fn is_empty(&self) -> bool {
        self.single_copy.is_empty()
            && self.require_default.is_empty()
            && self.standard_copies.is_none()
            && self.mb_tier_copies.iter().all(Option::is_none)
            && self.mega_copies.is_none()
            && self.mega_total.is_none()
            && self.giga_copies.is_none()
            && self.giga_total.is_none()
            && self.patch_card_mb.is_none()
            && self.star_total.is_none()
            && self.regular_mb.is_none()
            && self.tag_mb.is_none()
            && self.dark_copies.is_none()
            && self.dark_total.is_none()
    }

    /// Number of overridden limits relevant to `game`.
    pub fn count_for(&self, game: &str) -> usize {
        let caps = crate::capabilities::for_game(game);
        let mut n = self.single_copy.len() + self.require_default.len();
        let has_mb_tiers = self.mb_tier_copies.iter().any(Option::is_some);
        if caps.mb_tier_copy_limits || has_mb_tiers {
            n += self.mb_tier_copies.iter().filter(|v| v.is_some()).count();
        } else if caps.flat_standard_copy_limit && self.standard_copies.is_some() {
            n += 1;
        }
        if self.mega_copies.is_some() {
            n += 1;
        }
        if self.mega_total.is_some() {
            n += 1;
        }
        if self.giga_copies.is_some() {
            n += 1;
        }
        if self.giga_total.is_some() {
            n += 1;
        }
        if caps.dark_chip_limits && self.dark_copies.is_some() {
            n += 1;
        }
        if caps.dark_chip_limits && self.dark_total.is_some() {
            n += 1;
        }
        if caps.regular_mb_limit && self.regular_mb.is_some() {
            n += 1;
        }
        if caps.tag_mb_limit && self.tag_mb.is_some() {
            n += 1;
        }
        if caps.patch_card_mb_limit && self.patch_card_mb.is_some() {
            n += 1;
        }
        if caps.star_code_limit && self.star_total.is_some() {
            n += 1;
        }
        n
    }

    pub fn mb_tier(mb: u8) -> usize {
        match mb {
            0..=19 => 0,
            20..=29 => 1,
            30..=39 => 2,
            40..=49 => 3,
            _ => 4,
        }
    }

    pub const MAX_NAMES: usize = 256;

    pub fn validate_names(&self, content: &Content, game: &str) -> Result<(), String> {
        if self.single_copy.len().max(self.require_default.len()) > Self::MAX_NAMES {
            return Err("too many named limits".into());
        }
        for name in &self.single_copy {
            if ids::chip(content, game, name).is_none() {
                return Err(format!("unknown chip {name:?}"));
            }
        }
        for name in &self.require_default {
            if !facts::takes(content, name) {
                return Err(format!("unknown fact {name:?}"));
            }
        }
        Ok(())
    }

    /// Overridden per-chip copy limit, or `None` if the game's default applies.
    pub fn effective_copies(&self, game: &str, content: &Content, chip: ChipHandle) -> Option<u32> {
        let limit = self.class_copies(game, content.chip(chip));
        if self.single_copy.contains(ids::local(&content.defs.chip(chip).key)) {
            Some(limit.unwrap_or(1).min(1))
        } else {
            limit
        }
    }

    fn class_copies(&self, game: &str, record: &saito_battle::content::ChipData) -> Option<u32> {
        let caps = crate::capabilities::for_game(game);
        if record.flags.has(ChipFlags::DARK) {
            return caps.dark_chip_limits.then_some(self.dark_copies).flatten();
        }
        let mb_tiered = caps.mb_tier_copy_limits;
        match record.class {
            ChipClass::Standard => {
                if let Some(v) = self.mb_tier_copies[Self::mb_tier(record.mb)] {
                    Some(v)
                } else if !mb_tiered {
                    self.standard_copies
                } else {
                    None
                }
            }
            ChipClass::Mega => {
                self.mega_copies.or_else(|| mb_tiered.then(|| self.mb_tier_copies[Self::mb_tier(record.mb)]).flatten())
            }
            ChipClass::Giga => {
                self.giga_copies.or_else(|| mb_tiered.then(|| self.mb_tier_copies[Self::mb_tier(record.mb)]).flatten())
            }
            _ => None,
        }
    }

    /// Whether any per-chip copy limit override applies in `game`.
    pub fn has_copy_overrides(&self, game: &str) -> bool {
        if !self.single_copy.is_empty() {
            return true;
        }
        let caps = crate::capabilities::for_game(game);
        let dark = caps.dark_chip_limits && self.dark_copies.is_some();
        if caps.mb_tier_copy_limits {
            self.mb_tier_copies.iter().any(Option::is_some) || self.mega_copies.is_some() || self.giga_copies.is_some() || dark
        } else {
            self.mb_tier_copies.iter().any(Option::is_some)
                || self.standard_copies.is_some()
                || self.mega_copies.is_some()
                || self.giga_copies.is_some()
                || dark
        }
    }
}

/// A ruleset: its name, whether each build must be one group's, for each category (by its fact's name) the
/// items it doesn't allow, and optional numeric limit overrides. A category that holds nothing back isn't in
/// `banned`, so two rulesets that allow the same are equal.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Ruleset {
    pub name: Name,
    /// Versions, one per build: what each build holds of the groups is one
    /// group's (a cartridge's). Off: mixed, the allowlists alone say what
    /// may be played.
    pub one_per_build: bool,
    banned: BTreeMap<String, BTreeSet<Item>>,
    /// Of a category kept by a record's field ([`Category::by`]), what it
    /// holds back for the records of each key besides what it holds back for
    /// all. None empty.
    banned_by: BTreeMap<String, KeyedBans>,
    /// Per-category mutually exclusive groups: a build may hold at most one item from each group
    /// (e.g. EXE3 JP rules: HubBatc + BugStop in NaviCust, or V1–V5 of the same Navi chip in Folder).
    exclusive: BTreeMap<String, Vec<BTreeSet<Item>>>,
    /// Optional numeric limit overrides (`S-086`).
    pub limits: Limits,
    /// Whether DS-only content (EXE5 Double Team DS chips/colors/programs/party) is allowed.
    /// Defaults to `false` (GBA).
    pub allow_ds: bool,
    /// EXE3 rule: FoldrBak may only succeed once per round (subsequent uses fizzle).
    pub foldrbak_once: bool,
    /// Per-round Program Advance formation limit override (EXE3 Official / JP rules).
    pub pa_limit: saito_battle::setup::PaLimit,
}

/// What a ruleset holds back of a category per record's key
/// ([`Category::by`]): the registries of its keys and of its items, and each
/// key's items.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct KeyedBans {
    keys: Registry,
    items: Registry,
    of: BTreeMap<u16, BTreeSet<Item>>,
}

/// What a game says of its rulesets (its rules/rulesets module's data) and
/// its groups.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rulesets {
    game: String,
    /// The categories, in the order a ruleset's page lists them.
    pub categories: Vec<Category>,
    /// The groups, in the versions' order.
    pub groups: Vec<Group>,
    /// The rulesets ready-made, in order: the first is a player's until
    /// they pick another.
    pub presets: Vec<Ruleset>,
    /// Build legality data (`rules/legality`: unobtainable and DS-only entries).
    pub legality: crate::legality::Legality,
}

/// A list's items (none of another kind of value).
fn items(d: &Data) -> &[Data] {
    match d {
        Data::List(items) => items,
        _ => &[],
    }
}

/// What a fact names definitions by: its registry, the collection an entry
/// is of, and the field of a record that names one (none: the fact's
/// values are the definitions). None: the fact names no definitions.
///
/// A fact may be a path, `outer.inner`: the field `inner` of each record a
/// list `outer` holds (EXE5's PartyCust programs, `party.programs`: each
/// partner's), the category's items those its records' fields name.
pub fn definitions_of(content: &Content, fact: &str) -> Option<(Registry, Option<String>, Option<String>)> {
    if let Some((outer, inner)) = fact.split_once('.') {
        let field = facts::field(content, outer)?;
        let (FieldType::List(e, _) | FieldType::Array(e, _)) = field.ty else { return None };
        let FieldType::Record(fields) = &**e else { return None };
        let inner = fields.field(fields.index_of(inner)?);
        let element = match &inner.ty {
            FieldType::List(e, _) | FieldType::Array(e, _) => &**e,
            ty => ty,
        };
        return match element {
            FieldType::Ref(registry, of) => Some((*registry, of.clone(), None)),
            _ => None,
        };
    }
    let field = facts::field(content, fact)?;
    let element = match field.ty {
        FieldType::List(e, _) | FieldType::Array(e, _) => &**e,
        ty => ty,
    };
    match element {
        FieldType::Ref(registry, of) => Some((*registry, of.clone(), None)),
        FieldType::Record(fields) => {
            let mut named = fields.fields().iter().filter_map(|f| match &f.ty {
                FieldType::Ref(registry, of) => Some((*registry, of.clone(), Some(f.name.clone()))),
                _ => None,
            });
            let one = named.next()?;
            named.next().is_none().then_some(one)
        }
        _ => None,
    }
}

/// The field `field` of the records of the list a path category `fact`
/// (`outer.inner`) is over, where it names definitions: what keeps the
/// category's bans per record ([`Category::by`]).
fn by_field(content: &Content, fact: &str, field: &str) -> Option<By> {
    let (outer, _) = fact.split_once('.')?;
    let list = facts::field(content, outer)?;
    let (FieldType::List(e, _) | FieldType::Array(e, _)) = list.ty else { return None };
    let FieldType::Record(fields) = &**e else { return None };
    match &fields.field(fields.index_of(field)?).ty {
        FieldType::Ref(registry, of) => Some(By { field: field.to_string(), registry: *registry, of: of.clone() }),
        _ => None,
    }
}

/// Whether fact `fact`'s records choose their definition's variant (a
/// [`VARIANT`] field: EXE5's and EXE6's patch cards).
fn chooses_variants(content: &Content, fact: &str) -> bool {
    let Some(field) = facts::field(content, fact) else { return false };
    let element = match field.ty {
        FieldType::List(e, _) | FieldType::Array(e, _) => &**e,
        ty => ty,
    };
    matches!(element, FieldType::Record(fields) if fields.index_of(VARIANT).is_some())
}

/// The variants of definition `h` of `registry`: the versions its data's
/// parts name ([`VARIANT_OF`]), at any depth, each once, in the order they
/// first come (EXE6's Bass-Cross MegaMan's effects': gregar, falzar). None
/// for most.
pub fn variants_of(content: &Content, registry: Registry, h: u16) -> Vec<String> {
    fn walk(d: &Data, depth: usize, out: &mut Vec<String>) {
        match d {
            Data::Map(entries) => {
                for (k, v) in entries {
                    match (k, v) {
                        // Skip a definition's own top-level `version` (its version group, e.g. EXE4 soul patch cards);
                        // only nested `version` fields inside parts/effects declare per-version variants.
                        (DataKey::Str(k), Data::Str(name)) if depth > 0 && k == VARIANT_OF => {
                            if !out.contains(name) {
                                out.push(name.clone());
                            }
                        }
                        _ => walk(v, depth + 1, out),
                    }
                }
            }
            Data::List(items) => items.iter().for_each(|v| walk(v, depth + 1, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    if let Some(def) = ids::key_of(content, registry, h).and_then(|key| content.defs.definitions.get(registry, key)) {
        walk(&def.spec, 0, &mut out);
    }
    out
}

/// Item `item` of `registry` for a message: its definition's name, and its
/// variant's id after it ("Bass-Cross MegaMan (gregar)").
pub fn shown(content: &Content, registry: Registry, item: &Item) -> String {
    let name = ids::shown(content, registry, item.def);
    match &item.variant {
        Some(v) => format!("{name} ({v})"),
        None => name,
    }
}

/// The items `side`'s fact `fact` (a category's, a path's too) names, in the
/// order they first come, each once (a definition, or the variant chosen): what
/// of a [`Wrong::Mixed`]'s items that fact holds.
pub fn held(content: &Content, side: &Side, fact: &str) -> Vec<Item> {
    let Some((registry, _, field)) = definitions_of(content, fact) else { return Vec::new() };
    named_by(content, side, fact, field.as_deref(), registry).into_iter().map(|(item, _)| item).collect()
}

/// The items `side`'s fact `fact` names, each with the entries of its list it
/// is at, in order (none: the fact is one value), the items in the order they
/// first come, each once: a definition, or where the record chooses its
/// definition's variant and the definition has variants, the variant chosen.
fn named_by(content: &Content, side: &Side, fact: &str, field: Option<&str>, registry: Registry) -> Vec<(Item, Vec<usize>)> {
    // (A path, `outer.inner`: the definitions each record of the list names in its field, at that record's entry.)
    if let Some((outer, inner)) = fact.split_once('.') {
        let Some(Stated::List(records)) = side.facts.get(content, outer) else { return Vec::new() };
        let mut out: Vec<(Item, Vec<usize>)> = Vec::new();
        for (i, record) in records.iter().enumerate() {
            let Stated::Record(fields) = record else { continue };
            let Some((_, value)) = fields.iter().find(|(k, _)| k == inner) else { continue };
            for h in value.defs() {
                let item = Item::of(h);
                match out.iter_mut().find(|(x, _)| *x == item) {
                    Some((_, entries)) => {
                        if !entries.contains(&i) {
                            entries.push(i);
                        }
                    }
                    None => out.push((item, vec![i])),
                }
            }
        }
        return out;
    }
    let Some(value) = side.facts.get(content, fact) else { return Vec::new() };
    let one = |v: &Stated| -> Option<Item> {
        match (v, field) {
            (Stated::Def(_, Some(h)), None) => Some(Item::of(*h)),
            (Stated::Record(fields), Some(name)) => {
                let get = |n: &str| fields.iter().find(|(k, _)| k == n).map(|(_, v)| v);
                let Some(Stated::Def(_, Some(h))) = get(name) else { return None };
                let variant = match get(VARIANT) {
                    Some(Stated::Variant(Some(v))) if variants_of(content, registry, *h).contains(v) => Some(v.clone()),
                    _ => None,
                };
                Some(Item { def: *h, variant })
            }
            _ => None,
        }
    };
    let found: Vec<(Item, Option<usize>)> = match &value {
        Stated::List(list) => list.iter().enumerate().filter_map(|(i, v)| one(v).map(|h| (h, Some(i)))).collect(),
        v => one(v).map(|h| (h, None)).into_iter().collect(),
    };
    let mut out: Vec<(Item, Vec<usize>)> = Vec::new();
    for (item, entry) in found {
        let at = match out.iter().position(|(h, _)| *h == item) {
            Some(at) => at,
            None => {
                out.push((item, Vec::new()));
                out.len() - 1
            }
        };
        out[at].1.extend(entry);
    }
    out
}

impl Ruleset {
    /// A ruleset that allows everything, named `name`, versions mixed.
    pub fn open(name: Name) -> Ruleset {
        Ruleset {
            name,
            one_per_build: false,
            banned: BTreeMap::new(),
            banned_by: BTreeMap::new(),
            exclusive: BTreeMap::new(),
            limits: Limits::default(),
            allow_ds: false,
            foldrbak_once: false,
            pa_limit: saito_battle::setup::PaLimit::Default,
        }
    }

    /// Whether it allows what `other` does: the same Versions, items held back,
    /// mutually exclusive groups, custom numeric limits, DS allowance, and battle
    /// rule overrides, whatever either is named.
    pub fn same_rules(&self, other: &Ruleset) -> bool {
        self.one_per_build == other.one_per_build
            && self.banned == other.banned
            && self.banned_by == other.banned_by
            && self.exclusive == other.exclusive
            && self.limits == other.limits
            && self.allow_ds == other.allow_ds
            && self.foldrbak_once == other.foldrbak_once
            && self.pa_limit == other.pa_limit
    }

    /// Mutually exclusive groups for category `fact` (at most one item per group).
    pub fn exclusive(&self, fact: &str) -> &[BTreeSet<Item>] {
        self.exclusive.get(fact).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Set mutually exclusive groups for category `fact` (empty removes the entry).
    pub fn set_exclusive(&mut self, fact: &str, groups: Vec<BTreeSet<Item>>) {
        let mut groups: Vec<BTreeSet<Item>> = groups.into_iter().filter(|g| g.len() > 1).collect();
        groups.sort();
        groups.dedup();
        if groups.is_empty() {
            self.exclusive.remove(fact);
        } else {
            self.exclusive.insert(fact.to_string(), groups);
        }
    }

    /// Number of adjusted limits and battle-rule overrides shown on the Limits page for `game`.
    pub fn limits_badge_count(&self, game: &str) -> usize {
        let caps = crate::capabilities::for_game(game);
        self.limits.count_for(game)
            + usize::from(caps.foldrbak_once_toggle && self.foldrbak_once)
            + usize::from(caps.pa_limit_toggle && self.pa_limit != saito_battle::setup::PaLimit::Default)
    }

    /// Whether it allows item `item` of category `fact`.
    pub fn allows_item(&self, fact: &str, item: &Item) -> bool {
        !self.banned.get(fact).is_some_and(|b| b.contains(item))
    }

    /// Whether it allows definition `h` of category `fact` itself (of a
    /// definition with variants, see [`Rulesets::allows_def`]).
    pub fn allows(&self, fact: &str, h: u16) -> bool {
        self.allows_item(fact, &Item::of(h))
    }

    /// The items of category `fact` it doesn't allow, in order.
    pub fn banned(&self, fact: &str) -> impl Iterator<Item = &Item> + '_ {
        self.banned.get(fact).into_iter().flatten()
    }

    /// Whether it holds anything back.
    pub fn bans_anything(&self) -> bool {
        !self.banned.is_empty() || !self.banned_by.is_empty()
    }

    /// Whether it allows item `item` of category `fact` in a record of key
    /// `key` (a [`Category::by`] category's: a partner's navi): neither held
    /// back for every record nor for that key's.
    pub fn allows_for(&self, fact: &str, key: u16, item: &Item) -> bool {
        self.allows_item(fact, item) && !self.banned_for(fact, key).any(|i| i == item)
    }

    /// The items of category `fact` it holds back for the records of key
    /// `key` alone (besides what it holds back for all), in order.
    pub fn banned_for(&self, fact: &str, key: u16) -> impl Iterator<Item = &Item> + '_ {
        self.banned_by.get(fact).and_then(|b| b.of.get(&key)).into_iter().flatten()
    }

    /// Allow item `item` of `category` (one kept by a record's field:
    /// [`Category::by`]; of another, nothing changes) in the records of key
    /// `key`, or not; what it holds back for all is left as it is.
    pub fn set_allowed_for(&mut self, category: &Category, key: u16, item: &Item, allowed: bool) {
        let Some(by) = &category.by else { return };
        let fact = &category.fact;
        if allowed {
            if let Some(bans) = self.banned_by.get_mut(fact) {
                if let Some(b) = bans.of.get_mut(&key) {
                    b.remove(item);
                    if b.is_empty() {
                        bans.of.remove(&key);
                    }
                }
                if bans.of.is_empty() {
                    self.banned_by.remove(fact);
                }
            }
        } else {
            let bans = self.banned_by.entry(fact.clone()).or_insert_with(|| KeyedBans { keys: by.registry, items: category.registry, of: BTreeMap::new() });
            bans.of.entry(key).or_default().insert(item.clone());
        }
    }

    /// How many bans it holds of category `fact`: for every record, and for
    /// each key's records.
    pub fn ban_count(&self, fact: &str) -> usize {
        self.banned(fact).count() + self.banned_by.get(fact).map_or(0, |b| b.of.values().map(BTreeSet::len).sum())
    }

    /// Allow item `item` of category `fact`, or not.
    pub fn set_allowed(&mut self, fact: &str, item: &Item, allowed: bool) {
        if allowed {
            if let Some(b) = self.banned.get_mut(fact) {
                b.remove(item);
                if b.is_empty() {
                    self.banned.remove(fact);
                }
            }
        } else {
            self.banned.entry(fact.to_string()).or_default().insert(item.clone());
        }
    }

    /// Allow of `category` its items in `only` and none of the others.
    pub fn allow_only(&mut self, category: &Category, only: &[Item]) {
        self.banned.remove(&category.fact);
        for item in &category.items {
            if !only.contains(item) {
                self.set_allowed(&category.fact, item, false);
            }
        }
    }

    /// Allow of `category` the items of the groups named in `chosen` and
    /// none of the other groups' items; what is no group's stays as it was
    /// (a group's quick choice: Gregar's Crosses, each team's Giga chips).
    pub fn allow_groups(&mut self, rulesets: &Rulesets, category: &Category, chosen: &[&str]) {
        for g in &rulesets.groups {
            for item in rulesets.group_items(category, g) {
                self.set_allowed(&category.fact, &item, chosen.contains(&g.id.as_str()));
            }
        }
    }

    /// The groups of `category` it allows whole, where each of the
    /// category's groups is allowed whole or not at all (none: some group is
    /// allowed in part, or the category has no group's items).
    pub fn groups_chosen<'r>(&self, rulesets: &'r Rulesets, category: &Category) -> Option<Vec<&'r str>> {
        let mut chosen = Vec::new();
        let mut any = false;
        for g in &rulesets.groups {
            let of = rulesets.group_items(category, g);
            if of.is_empty() {
                continue;
            }
            any = true;
            let allowed = of.iter().filter(|h| self.allows_item(&category.fact, h)).count();
            if allowed == of.len() {
                chosen.push(g.id.as_str());
            } else if allowed != 0 {
                return None;
            }
        }
        any.then_some(chosen)
    }

    /// How many of `category`'s items it allows.
    pub fn allowed_count(&self, category: &Category) -> usize {
        category.items.iter().filter(|h| self.allows_item(&category.fact, h)).count()
    }

    /// What is wrong with `side` under this ruleset: for each category, a
    /// problem for each item the side's fact names that it doesn't allow,
    /// about every entry that names it (each copy of a chip, the problem's
    /// entry the first); and with one version per build, one
    /// where what the side holds is more than one group's, about all it holds
    /// of them. None: the ruleset lets the side play.
    pub fn problems(&self, rulesets: &Rulesets, content: &Content, side: &Side) -> Vec<Problem> {
        let mut out = Vec::new();
        for field in &self.limits.require_default {
            if !side.facts.is_default(content, field) {
                out.push(Problem {
                    side: Some(0), field: Some(field.clone()), entry: None, what: Wrong::NotTaken,
                    text: format!("{field} must use its default value"),
                });
            }
        }
        let mut held: Vec<(Registry, Item)> = Vec::new();
        let changes_form = side.stated_navi(content).is_none_or(|n| content.navi(n).changes_form());
        let non_version_form_facts: Vec<&str> = if changes_form {
            Vec::new()
        } else {
            facts::form_facts(content)
                .into_iter()
                .filter(|f| !facts::is_version_form(content, f))
                .map(|f| f.name)
                .collect()
        };
        for category in &rulesets.categories {
            if non_version_form_facts.contains(&category.fact.as_str()) {
                continue;
            }
            let Some((registry, _, field)) = definitions_of(content, &category.fact) else { continue };
            if let Some(by) = &category.by {
                out.extend(self.problems_by(content, side, category, by, registry));
                for (item, _) in named_by(content, side, &category.fact, field.as_deref(), registry) {
                    held.push((registry, item));
                }
                continue;
            }
            let named = named_by(content, side, &category.fact, field.as_deref(), registry);
            for (item, entries) in &named {
                held.push((registry, item.clone()));
                if !self.allows_item(&category.fact, item) {
                    let text = format!("{} isn't allowed ({})", shown(content, registry, item), category.fact);
                    let entry = entries.first().copied();
                    // (Of a path's category, the problem is the outer field's, at the records that hold it.)
                    let field = category.fact.split('.').next().unwrap_or(&category.fact).to_string();
                    out.push(Problem { side: Some(0), field: Some(field), entry, what: Wrong::NotAllowed { registry, item: item.clone(), entries: entries.clone() }, text });
                }
            }
            for group in self.exclusive(&category.fact) {
                let matched: Vec<(&Item, &[usize])> = named
                    .iter()
                    .filter(|(item, _)| group.contains(item))
                    .map(|(item, entries)| (item, entries.as_slice()))
                    .collect();
                if matched.len() > 1 {
                    let items: Vec<Item> = matched.iter().map(|(item, _)| (*item).clone()).collect();
                    let mut entries: Vec<usize> = matched.iter().flat_map(|(_, e)| e.iter().copied()).collect();
                    entries.sort_unstable();
                    entries.dedup();
                    let listed: Vec<String> = items.iter().map(|item| shown(content, registry, item)).collect();
                    let text = format!("{} cannot be used together ({})", listed.join(", "), category.fact);
                    let entry = entries.first().copied();
                    let field = category.fact.split('.').next().unwrap_or(&category.fact).to_string();
                    out.push(Problem { side: Some(0), field: Some(field), entry, what: Wrong::Exclusive { registry, items, entries }, text });
                }
            }
        }
        if self.one_per_build {
            // (Each group with what the side holds of it: registry items and version-exclusive
            // choice variants such as EXE3's Ground/Shadow Style. Where it holds things of more
            // than one group, every one of them is in the mix, none taken for the build's own.)
            let of: Vec<(&Group, Vec<(Registry, Item)>, Vec<String>)> = rulesets
                .groups
                .iter()
                .map(|g| {
                    let items: Vec<(Registry, Item)> = held.iter().filter(|(r, h)| g.has(*r, h)).cloned().collect();
                    let variants: Vec<String> = g
                        .variants
                        .iter()
                        .filter_map(|(fact, variant)| {
                            matches!(side.facts.get(content, fact), Some(Stated::Variant(Some(v))) if v == *variant)
                                .then(|| variant.clone())
                        })
                        .collect();
                    (g, items, variants)
                })
                .filter(|(_, items, variants)| !items.is_empty() || !variants.is_empty())
                .collect();
            if of.len() > 1 {
                let groups: Vec<String> = of.iter().map(|(g, _, _)| g.id.clone()).collect();
                let items: Vec<(Registry, Item)> = of.iter().flat_map(|(_, items, _)| items.iter().cloned()).collect();
                let mut listed: Vec<String> = items.iter().map(|(r, h)| shown(content, *r, h)).collect();
                listed.extend(of.iter().flat_map(|(_, _, variants)| variants.iter().cloned()));
                let text = format!("mixes the versions {} ({})", groups.join(" and "), listed.join(", "));
                out.push(Problem { side: Some(0), field: None, entry: None, what: Wrong::Mixed { groups, items }, text });
            }
        }
        if !self.allow_ds && rulesets.legality.has_ds_only() {
            let ds = &rulesets.legality.ds_only;
            let folder = side.folder(content);
            for (i, slot) in folder.chips.iter().enumerate() {
                if let Some(fc) = slot
                    && ds.has_chip_code(fc.id, fc.code)
                {
                    let name = ids::shown(content, Registry::Chip, fc.id.0);
                    out.push(Problem {
                        side: Some(0),
                        field: Some("folder".to_string()),
                        entry: Some(i),
                        what: Wrong::DsOnly,
                        text: format!("{name} {} is only available in 5DS", fc.code.letter()),
                    });
                }
            }
            if let Some(Stated::List(parts)) = side.facts.get(content, "navicust_programs") {
                for (i, record) in parts.iter().enumerate() {
                    let Stated::Record(fields) = record else { continue };
                    let get = |n: &str| fields.iter().find(|(k, _)| k == n).map(|(_, v)| v);
                    let Some(Stated::Def(Registry::Entry, Some(h))) = get("program") else { continue };
                    let entry = saito_content_api::EntryHandle(*h);
                    let color = match get("color") {
                        Some(Stated::Variant(Some(c))) => c.as_str(),
                        _ => "",
                    };
                    if ds.has_navicust_color(entry, color) {
                        let name = ids::shown(content, Registry::Entry, *h);
                        out.push(Problem {
                            side: Some(0),
                            field: Some("navicust_programs".to_string()),
                            entry: Some(i),
                            what: Wrong::DsOnly,
                            text: format!("{name} ({color}) is only available in 5DS"),
                        });
                    }
                }
            }
            if !ds.patch_cards.is_empty()
                && let Some(Stated::List(items)) = side.facts.get(content, "patch_cards")
            {
                for (i, item) in items.iter().enumerate() {
                    let card_def = match item {
                        Stated::Def(Registry::Entry, Some(h)) => Some(*h),
                        Stated::Record(fields) => fields.iter().find_map(|(k, v)| match (k.as_str(), v) {
                            ("card", Stated::Def(Registry::Entry, Some(h))) => Some(*h),
                            _ => None,
                        }),
                        _ => None,
                    };
                    let Some(h) = card_def else { continue };
                    let entry = saito_content_api::EntryHandle(h);
                    if ds.has_patch_card(entry) && !out.iter().any(|p| p.field.as_deref() == Some("patch_cards") && p.at(i)) {
                        let name = ids::shown(content, Registry::Entry, h);
                        out.push(Problem {
                            side: Some(0),
                            field: Some("patch_cards".to_string()),
                            entry: Some(i),
                            what: Wrong::DsOnly,
                            text: format!("{name} is only available in 5DS"),
                        });
                    }
                }
            }
            for fact in &ds.facts {
                let already = out.iter().any(|p| p.field.as_deref() == Some(fact.as_str()));
                if already {
                    continue;
                }
                let active = match side.facts.get(content, fact) {
                    Some(Stated::List(items)) => !items.is_empty(),
                    Some(Stated::Flag(true)) => true,
                    _ => false,
                };
                if active {
                    out.push(Problem {
                        side: Some(0),
                        field: Some(fact.clone()),
                        entry: None,
                        what: Wrong::DsOnly,
                        text: format!("{fact} is only available in 5DS"),
                    });
                }
            }
        }
        out
    }

    /// The problems of `side` with category `category`, kept by its records'
    /// field `by` ([`Category::by`]): for each item a record holds that is held
    /// back for every record or for the record's key, one about every record
    /// that holds it so, at the first (said for those keys where it is held
    /// back for some alone).
    fn problems_by(&self, content: &Content, side: &Side, category: &Category, by: &By, registry: Registry) -> Vec<Problem> {
        let Some((outer, inner)) = category.fact.split_once('.') else { return Vec::new() };
        let Some(Stated::List(records)) = side.facts.get(content, outer) else { return Vec::new() };
        // (Each item refused, with the records it is refused at and their keys where it is refused for them alone.)
        let mut refused: Vec<(Item, Vec<usize>, Vec<u16>)> = Vec::new();
        for (i, record) in records.iter().enumerate() {
            let Stated::Record(fields) = record else { continue };
            let get = |n: &str| fields.iter().find(|(k, _)| k == n).map(|(_, v)| v);
            let key = match get(&by.field) {
                Some(Stated::Def(_, Some(h))) => Some(*h),
                _ => None,
            };
            let Some(value) = get(inner) else { continue };
            for h in value.defs() {
                let item = Item::of(h);
                let all = !self.allows_item(&category.fact, &item);
                let own = key.is_some_and(|k| self.banned_for(&category.fact, k).any(|i| *i == item));
                if !all && !own {
                    continue;
                }
                let at = match refused.iter().position(|(x, _, _)| *x == item) {
                    Some(at) => at,
                    None => {
                        refused.push((item, Vec::new(), Vec::new()));
                        refused.len() - 1
                    }
                };
                let (_, entries, keys) = &mut refused[at];
                if !entries.contains(&i) {
                    entries.push(i);
                }
                if let Some(k) = key.filter(|_| !all)
                    && !keys.contains(&k)
                {
                    keys.push(k);
                }
            }
        }
        let mut out: Vec<Problem> = refused
            .into_iter()
            .map(|(item, entries, keys)| {
                let shown_item = shown(content, registry, &item);
                let text = if keys.is_empty() {
                    format!("{shown_item} isn't allowed ({})", category.fact)
                } else {
                    let whose: Vec<String> = keys.iter().map(|&k| ids::shown(content, by.registry, k)).collect();
                    format!("{shown_item} isn't allowed for {} ({})", whose.join(", "), category.fact)
                };
                let entry = entries.first().copied();
                Problem { side: Some(0), field: Some(outer.to_string()), entry, what: Wrong::NotAllowed { registry, item, entries }, text }
            })
            .collect();
        // Also enforce `party.programs` bans (global and per-navi) on the lead team navi's `party_programs`.
        if outer == "party"
            && inner == "programs"
            && let Some(Stated::List(own_list)) = side.facts.get(content, "party_programs")
        {
            let key = side.stated_navi(content).map(|n| n.0);
            let mut own_refused: Vec<(Item, Vec<usize>, bool)> = Vec::new();
            for (i, v) in own_list.iter().enumerate() {
                for h in v.defs() {
                    let item = Item::of(h);
                    let all = !self.allows_item(&category.fact, &item);
                    let own = key.is_some_and(|k| self.banned_for(&category.fact, k).any(|x| *x == item));
                    if !all && !own {
                        continue;
                    }
                    let at = match own_refused.iter().position(|(x, _, _)| *x == item) {
                        Some(at) => at,
                        None => {
                            own_refused.push((item, Vec::new(), !all));
                            own_refused.len() - 1
                        }
                    };
                    if !own_refused[at].1.contains(&i) {
                        own_refused[at].1.push(i);
                    }
                }
            }
            for (item, entries, per_navi) in own_refused {
                let shown_item = shown(content, registry, &item);
                let text = match (per_navi, key) {
                    (true, Some(k)) => format!("{shown_item} isn't allowed for {} ({})", ids::shown(content, by.registry, k), category.fact),
                    _ => format!("{shown_item} isn't allowed ({})", category.fact),
                };
                let entry = entries.first().copied();
                out.push(Problem { side: Some(0), field: Some("party_programs".to_string()), entry, what: Wrong::NotAllowed { registry, item, entries }, text });
            }
        }
        out
    }

    /// What it holds back per record, by name: each category kept by a
    /// record's field with anything held back for some key, by its fact's
    /// name, with each key's name (a navi's in the game) and the names of what
    /// it holds back for that key's records, in order. What a file and the
    /// lobby's wire state beside [`Ruleset::banned_names`].
    pub fn banned_by_names(&self, content: &Content) -> Vec<(String, Vec<(String, Vec<String>)>)> {
        self.banned_by
            .iter()
            .map(|(fact, bans)| {
                let keys = bans
                    .of
                    .iter()
                    .filter_map(|(&k, banned)| {
                        let key = ids::name_of(content, bans.keys, k)?.to_string();
                        let names = banned.iter().filter_map(|i| ids::name_of(content, bans.items, i.def).map(str::to_string)).collect();
                        Some((key, names))
                    })
                    .collect();
                (fact.clone(), keys)
            })
            .collect()
    }

    /// What it doesn't allow, by name: each category with anything held
    /// back, by its fact's name, with the names of its items in the game (a
    /// chip's `cannon`, an entry's in its collection; a variant after its
    /// definition's, `bass-cross-megaman/gregar`), in order. What a file and
    /// the lobby's wire state.
    pub fn banned_names(&self, content: &Content) -> Vec<(String, Vec<String>)> {
        self.banned
            .iter()
            .filter_map(|(fact, banned)| {
                let (registry, _, _) = definitions_of(content, fact)?;
                let name = |item: &Item| {
                    let def = ids::name_of(content, registry, item.def)?;
                    Some(match &item.variant {
                        Some(v) => format!("{def}/{v}"),
                        None => def.to_string(),
                    })
                };
                Some((fact.clone(), banned.iter().filter_map(name).collect()))
            })
            .collect()
    }

    /// A ruleset of the game of `rulesets` from its names
    /// ([`Ruleset::banned_names`]'s): an error names a fact that is no
    /// category of the game's or a name its registry hasn't.
    pub fn of_names(
        rulesets: &Rulesets,
        content: &Content,
        name: Name,
        one_per_build: bool,
        banned: &[(String, Vec<String>)],
        banned_by: &[(String, Vec<(String, Vec<String>)>)],
    ) -> Result<Ruleset, String> {
        let mut out = Ruleset::open(name);
        out.one_per_build = one_per_build;
        for (fact, names) in banned {
            let category = rulesets.category(fact).ok_or_else(|| format!("{} has no ruleset category {fact:?}", rulesets.game))?;
            for name in names {
                let def = |n: &str| ids::handle_of(content, &rulesets.game, category.registry, category.of.as_deref(), n);
                let item = match def(name) {
                    Some(h) => Item::of(h),
                    None => {
                        let (n, v) = name.rsplit_once('/').ok_or_else(|| format!("{fact}: {} has no {:?}", rulesets.game, name))?;
                        let h = def(n).ok_or_else(|| format!("{fact}: {} has no {:?}", rulesets.game, n))?;
                        Item { def: h, variant: Some(v.to_string()) }
                    }
                };
                if !category.items.contains(&item) {
                    return Err(format!("{fact}: {name:?} is none of its items"));
                }
                out.set_allowed(fact, &item, false);
            }
        }
        // (A key is one of the category's records' field's: a navi of the category it is shown within, where there
        // is one; an item, one of the category's own.)
        for (fact, keys) in banned_by {
            let category = rulesets.category(fact).ok_or_else(|| format!("{} has no ruleset category {fact:?}", rulesets.game))?;
            let by = category.by.as_ref().ok_or_else(|| format!("{fact}: its bans aren't kept by a record's field"))?;
            let keys_of = category.within.as_deref().and_then(|w| rulesets.category(w)).filter(|w| w.registry == by.registry);
            for (key, names) in keys {
                let k = ids::handle_of(content, &rulesets.game, by.registry, by.of.as_deref(), key).ok_or_else(|| format!("{fact}: {} has no {key:?}", rulesets.game))?;
                if keys_of.is_some_and(|w| !w.items.contains(&Item::of(k))) {
                    return Err(format!("{fact}: {key:?} is none of {}'s items", category.within.as_deref().unwrap_or_default()));
                }
                for name in names {
                    let h = ids::handle_of(content, &rulesets.game, category.registry, category.of.as_deref(), name).ok_or_else(|| format!("{fact}: {} has no {name:?}", rulesets.game))?;
                    if !category.items.contains(&Item::of(h)) {
                        return Err(format!("{fact}: {name:?} is none of its items"));
                    }
                    out.set_allowed_for(category, k, &Item::of(h), false);
                }
            }
        }
        Ok(out)
    }

    /// Mutually exclusive groups per category, by item name in the game (for `.saitoruleset` files and lobby wire).
    pub fn exclusive_names(&self, content: &Content) -> Vec<(String, Vec<Vec<String>>)> {
        self.exclusive
            .iter()
            .filter_map(|(fact, groups)| {
                let (registry, _, _) = definitions_of(content, fact)?;
                let name = |item: &Item| {
                    let def = ids::name_of(content, registry, item.def)?;
                    Some(match &item.variant {
                        Some(v) => format!("{def}/{v}"),
                        None => def.to_string(),
                    })
                };
                let groups: Vec<Vec<String>> = groups
                    .iter()
                    .map(|g| g.iter().filter_map(name).collect::<Vec<_>>())
                    .filter(|g| g.len() > 1)
                    .collect();
                (!groups.is_empty()).then_some((fact.clone(), groups))
            })
            .collect()
    }

    /// Apply mutually exclusive groups by item name (counterpart to [`Ruleset::exclusive_names`]).
    pub fn apply_exclusive_names(
        &mut self,
        rulesets: &Rulesets,
        content: &Content,
        exclusive: &[(String, Vec<Vec<String>>)],
    ) -> Result<(), String> {
        for (fact, raw_groups) in exclusive {
            let category = rulesets.category(fact).ok_or_else(|| format!("{} has no ruleset category {fact:?}", rulesets.game))?;
            let mut groups = Vec::with_capacity(raw_groups.len());
            for names in raw_groups {
                let mut set = BTreeSet::new();
                for name in names {
                    let def = |n: &str| ids::handle_of(content, &rulesets.game, category.registry, category.of.as_deref(), n);
                    let item = match def(name) {
                        Some(h) => Item::of(h),
                        None => {
                            let (n, v) = name.rsplit_once('/').ok_or_else(|| format!("{fact}: {} has no {:?}", rulesets.game, name))?;
                            let h = def(n).ok_or_else(|| format!("{fact}: {} has no {:?}", rulesets.game, n))?;
                            Item { def: h, variant: Some(v.to_string()) }
                        }
                    };
                    if !category.items.contains(&item) {
                        return Err(format!("{fact}: {name:?} is none of its items"));
                    }
                    set.insert(item);
                }
                if set.len() > 1 {
                    groups.push(set);
                }
            }
            self.set_exclusive(fact, groups);
        }
        Ok(())
    }
}

impl Rulesets {
    /// `game`'s rulesets, read from its rules/rulesets module as the content
    /// loaded it, and its groups, from its builds data; an error names what
    /// the module lacks (or that the game has none).
    pub fn of(content: &Arc<Content>, game: &str) -> Result<Rulesets, String> {
        crate::playable(content, game)?;
        let module = format!("{game}:{MODULE}");
        let data = saito_battle::behavior::content_module_data(content, &module).ok_or_else(|| format!("{game} says nothing of its rulesets (no module {MODULE})"))??;
        let builds = Builds::of(content, game)?;
        let mut categories = Vec::new();
        for c in items(data.field("categories")) {
            let Data::Str(fact) = c.field("fact") else { return Err(format!("{module}: a category names its `fact`")) };
            let (registry, of, _) = definitions_of(content, fact).ok_or_else(|| format!("{module}: {fact} is no fact of {game}'s that names definitions"))?;
            let classes: Vec<ChipClass> = items(c.field("classes"))
                .iter()
                .map(|n| n.str().and_then(|n| ChipClass::deserialize(IntoDeserializer::<serde::de::value::Error>::into_deserializer(n)).ok()).ok_or_else(|| format!("{module}: {fact}: {n:?} is no chip class")))
                .collect::<Result<_, String>>()?;
            let having = match c.field("having") {
                Data::Str(h) => Some(h.as_str()),
                Data::Nil => None,
                _ => return Err(format!("{module}: {fact}: its `having` names a field")),
            };
            let defs = category_items(content, game, &builds, fact, registry, of.as_deref(), &classes, having)?;
            let variants = chooses_variants(content, fact);
            let items = defs
                .into_iter()
                .flat_map(|h| {
                    let of = if variants { variants_of(content, registry, h) } else { Vec::new() };
                    if of.is_empty() { vec![Item::of(h)] } else { of.into_iter().map(|v| Item { def: h, variant: Some(v) }).collect() }
                })
                .collect();
            // (Kept per record by the outer list's records' field `by`, which names definitions.)
            let by = match c.field("by") {
                Data::Str(field) => Some(by_field(content, fact, field).ok_or_else(|| format!("{module}: {fact}: `by` {field:?} is no field of its list's records that names definitions"))?),
                Data::Nil => None,
                _ => return Err(format!("{module}: {fact}: its `by` names a field")),
            };
            let within = match c.field("within") {
                Data::Str(w) if categories.iter().any(|o: &Category| o.fact == *w) => Some(w.clone()),
                Data::Str(w) => return Err(format!("{module}: {fact}: `within` {w:?} is no category before it")),
                Data::Nil => None,
                _ => return Err(format!("{module}: {fact}: its `within` names a category")),
            };
            categories.push(Category { fact: fact.clone(), registry, of, items, by, within });
        }
        let groups = groups(content, game, &builds);
        let legality = crate::legality::Legality::of(content, game);
        let mut out = Rulesets { game: game.to_string(), categories, groups, presets: Vec::new(), legality };
        for p in items(data.field("presets")) {
            let Data::Str(id) = p.field("id") else { return Err(format!("{module}: a preset has its `id`")) };
            let mut ruleset = Ruleset::open(Name::Preset(id.clone()));
            ruleset.one_per_build = match p.field("versions") {
                Data::Str(v) if v == "one_per_build" => true,
                Data::Str(v) if v == "mixed" => false,
                _ => return Err(format!("{module}: preset {id}: its `versions` is \"one_per_build\" or \"mixed\"")),
            };
            if p.field("ds") == &Data::Bool(true) {
                ruleset.allow_ds = true;
            }
            if p.field("foldrbak_once") == &Data::Bool(true) {
                ruleset.foldrbak_once = true;
            }
            match p.field("pa_limit") {
                Data::Nil => {}
                Data::Str(s) if s == "once_each" => ruleset.pa_limit = saito_battle::setup::PaLimit::OnceEach,
                Data::Str(s) if s == "once_total" => ruleset.pa_limit = saito_battle::setup::PaLimit::OnceTotal,
                other => return Err(format!("{module}: preset {id}: invalid `pa_limit` {other:?}")),
            }
            if let Data::Map(_) = p.field("limits") {
                let lim = p.field("limits");
                let opt_u32 = |field: &str| -> Result<Option<u32>, String> {
                    match lim.field(field) {
                        Data::Nil => Ok(None),
                        Data::Int(n) => u32::try_from(*n).map(Some).map_err(|_| format!("{module}: preset {id}: limits.{field} out of range")),
                        other => Err(format!("{module}: preset {id}: limits.{field} must be an integer, got {other:?}")),
                    }
                };
                for (key, names) in [("single_copy", &mut ruleset.limits.single_copy), ("require_default", &mut ruleset.limits.require_default)] {
                    for entry in items(lim.field(key)) {
                        let name = entry.str().ok_or_else(|| format!("{module}: preset {id}: limits.{key} requires names"))?;
                        names.insert(name.to_string());
                    }
                }
                ruleset.limits.validate_names(content, game)?;
                ruleset.limits.standard_copies = opt_u32("standard_copies")?;
                ruleset.limits.mega_copies = opt_u32("mega_copies")?;
                ruleset.limits.mega_total = opt_u32("mega_total")?;
                ruleset.limits.giga_copies = opt_u32("giga_copies")?;
                ruleset.limits.giga_total = opt_u32("giga_total")?;
                ruleset.limits.patch_card_mb = opt_u32("patch_card_mb")?;
                ruleset.limits.star_total = opt_u32("star_total")?;
                ruleset.limits.regular_mb = opt_u32("regular_mb")?;
                ruleset.limits.tag_mb = opt_u32("tag_mb")?;
                ruleset.limits.dark_copies = opt_u32("dark_copies")?;
                ruleset.limits.dark_total = opt_u32("dark_total")?;
                if let Data::List(tiers) = lim.field("mb_tier_copies") {
                    if tiers.len() != 5 {
                        return Err(format!("{module}: preset {id}: limits.mb_tier_copies must have 5 entries"));
                    }
                    for (slot, val) in ruleset.limits.mb_tier_copies.iter_mut().zip(tiers) {
                        *slot = match val {
                            Data::Nil | Data::Bool(false) => None,
                            Data::Int(n) if *n < 0 => None,
                            Data::Int(n) => Some(u32::try_from(*n).map_err(|_| format!("{module}: preset {id}: limits.mb_tier_copies out of range"))?),
                            other => return Err(format!("{module}: preset {id}: limits.mb_tier_copies entry {other:?}")),
                        };
                    }
                }
            }
            if let Data::Map(only) = p.field("only") {
                for (fact, allowed) in only {
                    let DataKey::Str(fact) = fact else { continue };
                    let category = out.category(fact).ok_or_else(|| format!("{module}: preset {id}: no category {fact:?}"))?.clone();
                    let allowed: Vec<u16> = self::items(allowed)
                        .iter()
                        .map(|n| n.str().and_then(|n| ids::handle_of(content, game, category.registry, category.of.as_deref(), n)).ok_or_else(|| format!("{module}: preset {id}: {fact}: {n:?} is none of its items")))
                        .collect::<Result<_, _>>()?;
                    let only: Vec<Item> = category.items.iter().filter(|i| allowed.contains(&i.def)).cloned().collect();
                    ruleset.allow_only(&category, &only);
                }
            }
            if let Data::Map(ban) = p.field("ban") {
                for (fact, denied) in ban {
                    let DataKey::Str(fact) = fact else { continue };
                    let category = out.category(fact).ok_or_else(|| format!("{module}: preset {id}: no category {fact:?}"))?.clone();
                    let denied: Vec<u16> = self::items(denied)
                        .iter()
                        .map(|n| n.str().and_then(|n| ids::handle_of(content, game, category.registry, category.of.as_deref(), n)).ok_or_else(|| format!("{module}: preset {id}: {fact}: {n:?} is none of its items")))
                        .collect::<Result<_, _>>()?;
                    for item in category.items.iter().filter(|i| denied.contains(&i.def)) {
                        ruleset.set_allowed(fact, item, false);
                    }
                }
            }
            if let Data::Map(excl) = p.field("exclusive") {
                for (fact, raw_groups) in excl {
                    let DataKey::Str(fact) = fact else { continue };
                    let category = out.category(fact).ok_or_else(|| format!("{module}: preset {id}: no category {fact:?}"))?.clone();
                    let mut groups = Vec::new();
                    for raw_group in self::items(raw_groups) {
                        let mut set = BTreeSet::new();
                        for n in self::items(raw_group) {
                            let h = n
                                .str()
                                .and_then(|s| ids::handle_of(content, game, category.registry, category.of.as_deref(), s))
                                .ok_or_else(|| format!("{module}: preset {id}: exclusive.{fact}: {n:?} is none of its items"))?;
                            for item in category.items.iter().filter(|i| i.def == h) {
                                set.insert(item.clone());
                            }
                        }
                        if set.len() > 1 {
                            groups.push(set);
                        }
                    }
                    ruleset.set_exclusive(fact, groups);
                }
            }
            out.presets.push(ruleset);
        }
        if out.presets.is_empty() {
            return Err(format!("{module}: no `presets`"));
        }
        Ok(out)
    }

    /// The game these are the rulesets of.
    pub fn game(&self) -> &str {
        &self.game
    }

    /// The category of fact `fact`.
    pub fn category(&self, fact: &str) -> Option<&Category> {
        self.categories.iter().find(|c| c.fact == fact)
    }

    /// The group named `id`.
    pub fn group(&self, id: &str) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }

    /// `category`'s items that are `group`'s, in the category's order.
    pub fn group_items(&self, category: &Category, group: &Group) -> Vec<Item> {
        category.items.iter().filter(|h| group.has(category.registry, h)).cloned().collect()
    }

    /// The group item `item` of `registry` is, if it is one's.
    pub fn group_of(&self, registry: Registry, item: &Item) -> Option<&Group> {
        self.groups.iter().find(|g| g.has(registry, item))
    }

    /// The groups with items in `category`, in order.
    pub fn groups_in(&self, category: &Category) -> Vec<&Group> {
        self.groups.iter().filter(|g| !self.group_items(category, g).is_empty()).collect()
    }

    /// Whether `ruleset` allows definition `h` of category `fact` in some
    /// way: itself, or one of its variants (a card a build can hold under
    /// it, of the variant it allows).
    pub fn allows_def(&self, ruleset: &Ruleset, fact: &str, h: u16) -> bool {
        match self.category(fact) {
            Some(c) => c.items.iter().filter(|i| i.def == h).any(|i| ruleset.allows_item(fact, i)) || !c.items.iter().any(|i| i.def == h),
            None => true,
        }
    }

    /// The variants of definition `h` of category `fact` that `ruleset`
    /// allows, in order (none: it has none).
    pub fn allowed_variants(&self, ruleset: &Ruleset, fact: &str, h: u16) -> Vec<String> {
        self.category(fact)
            .into_iter()
            .flat_map(|c| c.items.iter())
            .filter(|i| i.def == h && ruleset.allows_item(fact, i))
            .filter_map(|i| i.variant.clone())
            .collect()
    }

    /// The preset named `id`.
    pub fn preset(&self, id: &str) -> Option<&Ruleset> {
        self.presets.iter().find(|p| p.name == Name::Preset(id.to_string()))
    }

    /// `ruleset` named as this side names its rules: the preset whose rules
    /// they are, else the other player's ([`Name::Theirs`]). (A lobby's
    /// ruleset comes over the wire without its name.)
    pub fn named_here(&self, mut ruleset: Ruleset) -> Ruleset {
        ruleset.name = self.presets.iter().find(|p| p.same_rules(&ruleset)).map_or(Name::Theirs, |p| p.name.clone());
        ruleset
    }

    /// The first preset: a player's until they pick another.
    pub fn first(&self) -> &Ruleset {
        &self.presets[0]
    }
}

/// The game's groups (docs/design/versions.md §2.2): each group of its
/// builds data, with the chips, forms and navis whose own `version` names
/// it (a variant of its name is its too: [`Group::has`]). (EXE5's team
/// navis are each a team's, which a party holds to one team's.)
fn groups(content: &Content, game: &str, builds: &Builds) -> Vec<Group> {
    let mut groups: Vec<Group> = builds.groups.iter().map(|g| Group { id: g.id.clone(), color: g.color, members: BTreeSet::new(), variants: BTreeSet::new() }).collect();
    for (fact, variant, version) in builds.version_variants() {
        if let Some(g) = groups.iter_mut().find(|g| g.id == version) {
            g.variants.insert((fact, variant));
        }
    }
    let own = |registry: Registry, key: &str| content.defs.extension(registry, key, "version").and_then(Data::str).map(str::to_string);
    for h in 0..content.defs.chips.len() as u16 {
        let key = &content.defs.chip(ChipHandle(h)).key;
        if let Some(v) = own(Registry::Chip, key).filter(|_| ids::in_game(content, game, key))
            && let Some(g) = groups.iter_mut().find(|g| g.id == v)
        {
            g.members.insert((Registry::Chip, h));
        }
    }
    for h in 0..content.defs.navis.len() as u16 {
        let key = &content.defs.navi(NaviHandle(h)).key;
        if let Some(v) = own(Registry::Navi, key).filter(|_| ids::in_game(content, game, key))
            && let Some(g) = groups.iter_mut().find(|g| g.id == v)
        {
            g.members.insert((Registry::Navi, h));
        }
    }
    for h in 0..content.defs.forms.len() as u16 {
        let form = content.defs.form(FormHandle(h));
        if let Some(v) = form.record.version.clone().filter(|_| ids::in_game(content, game, &form.key))
            && let Some(g) = groups.iter_mut().find(|g| g.id == v)
        {
            g.members.insert((Registry::Form, h));
        }
    }
    for h in 0..content.defs.entries.len() as u16 {
        let key = &content.defs.entry(EntryHandle(h)).key;
        if let Some(v) = own(Registry::Entry, key).filter(|_| ids::in_game(content, game, key))
            && let Some(g) = groups.iter_mut().find(|g| g.id == v)
        {
            g.members.insert((Registry::Entry, h));
        }
    }
    groups
}

/// A category's definitions: those of `registry` a build of `game` can
/// hold in fact `fact` (of chips, the game's of `classes` too).
fn category_items(
    content: &Arc<Content>,
    game: &str,
    builds: &Builds,
    fact: &str,
    registry: Registry,
    of: Option<&str>,
    classes: &[ChipClass],
    having: Option<&str>,
) -> Result<Vec<u16>, String> {
    // (Those whose data states the field `having` names, where the category names one.)
    let has = |h: u16| having.is_none_or(|field| ids::key_of(content, registry, h).is_some_and(|key| content.defs.extension(registry, key, field).is_some()));
    Ok(match registry {
        Registry::Navi => crate::navis(content, game).into_iter().map(|n| n.0).filter(|&h| has(h)).collect(),
        // (The chips a folder lists: every chip of the game but those no
        // folder holds, as the folder rules' view of a new build says; and
        // the game's chips of the classes the category names besides.)
        Registry::Chip => {
            let group = builds.groups.first().map_or("", |g| g.id.as_str());
            let side = builds.new_build(content, group)?;
            let mut checked = crate::build::Checked::of(content, game, &side);
            let view = checked.folder_view(content, &crate::Folder::EMPTY).ok_or_else(|| format!("{game}'s rules have no folder view"))?;
            (0..content.defs.chips.len() as u16)
                .map(ChipHandle)
                .filter(|&h| ids::in_game(content, game, &content.defs.chip(h).key) && (view.lists(h) || classes.contains(&content.chip(h).class)))
                .map(|h| h.0)
                .collect()
        }
        // (The forms a fact of forms offers, in the battle's order: the
        // build's choices of them.)
        Registry::Form if content.defs.fact_name(PlayerFact::FormList) == Some(fact) => crate::listed_forms(content, game)?.into_iter().map(|f| f.0).collect(),
        Registry::Form if facts::field(content, fact).is_some_and(|f| facts::offered_forms(content, &f).is_some_and(|o| !o.is_empty())) => {
            let group = builds.groups.first().map_or("", |g| g.id.as_str());
            let side = builds.new_build(content, group)?;
            builds.form_choices(content, &side).into_iter().find(|c| c.fact == fact).map(|c| c.forms.into_iter().map(|f| f.0).collect()).unwrap_or_default()
        }
        _ => {
            let defaults = crate::Facts::defaults(content).get(content, fact).map(|v| v.defs()).unwrap_or_default();
            if !defaults.is_empty() {
                defaults
            } else {
                ids::all_of(content, registry, of).into_iter().filter(|&h| ids::key_of(content, registry, h).is_some_and(|key| ids::in_game(content, game, key))).collect()
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::Checked;
    use crate::testing::{exe4_content, exe5_content, exe6_content, patch_cards};
    use saito_battle::rules::Fact;
    use saito_content_api::Value;

    /// Each game's categories, its groups and what they hold, and its
    /// presets, as its data says them.
    #[test]
    fn each_game_has_its_categories_groups_and_presets() {
        for (content, game, facts, forms, groups) in [
            (exe6_content(), "exe6", vec!["navi", "folder", "navicust_programs", "patch_cards", "cybeast", "crosses"], "crosses", ["gregar", "falzar"]),
            (exe5_content(), "exe5", vec!["navi", "party", "party.programs", "folder", "navicust_programs", "patch_cards", "souls", "auto_battle_places"], "souls", ["protoman", "colonel"]),
            (exe4_content(), "exe4", vec!["folder", "navicust_programs", "patch_cards", "souls", "auto_battle_places"], "souls", ["redsun", "bluemoon"]),
        ] {
            let r = Rulesets::of(&content, game).unwrap();
            assert_eq!(r.categories.iter().map(|c| c.fact.as_str()).collect::<Vec<_>>(), facts, "{game}");
            for c in &r.categories {
                assert!(!c.items.is_empty(), "{game} {}", c.fact);
            }
            assert_eq!(r.groups.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), groups, "{game}");
            // Each group's souls or Crosses (each version's own), and its own Giga chips.
            let category = r.category(forms).unwrap();
            let chips = r.category("folder").unwrap();
            for g in &r.groups {
                let own = r.group_items(category, g).len();
                assert_eq!(own, if game == "exe6" { 5 } else { 6 }, "{game} {}", g.id);
                assert!(r.group_items(chips, g).len() >= 5, "{game} {}", g.id);
            }
            // EXE5's party: each team's six navis are its group's.
            if game == "exe5" {
                let party = r.category("party").unwrap();
                for g in &r.groups {
                    assert_eq!(r.group_items(party, g).len(), 6, "{game} {}", g.id);
                }
            }
            // (A chip both versions hold is none's: EXE5's ChaosLrd, EXE4's Duo.)
            let both = match game {
                "exe5" => Some("chaoslrd"),
                "exe4" => Some("duo"),
                _ => None,
            };
            if let Some(both) = both {
                let h = crate::ids::chip(&content, game, both).unwrap().0;
                assert!(r.group_of(Registry::Chip, &Item::of(h)).is_none(), "{game} {both}");
            }
            // Bass-Cross MegaMan is two items, a variant of each group (EXE4 has no variant card,
            // only its twelve version-exclusive soul patch cards: six Red Sun and six Blue Moon).
            let cards = r.category("patch_cards").unwrap();
            let variants: Vec<&Item> = cards.items.iter().filter(|i| i.variant.is_some()).collect();
            if game == "exe4" {
                assert!(variants.is_empty());
                for g in &r.groups {
                    assert_eq!(r.group_items(cards, g).len(), 6, "{game} {}", g.id);
                }
            } else {
                assert_eq!(variants.iter().map(|i| i.variant.as_deref().unwrap()).collect::<Vec<_>>(), groups, "{game}");
                for (g, v) in r.groups.iter().zip(&variants) {
                    assert_eq!(r.group_items(cards, g), [(*v).clone()], "{game}");
                }
            }
            // The presets: tiered by class (Masters / Senior / Gate), EXE5 5DS or Gate Party, and Single / Mixed versions.
            let names: Vec<Name> = r.presets.iter().map(|p| p.name.clone()).collect();
            let expected_ids: &[&str] = match game {
                "exe4" => &["masters", "masters_mixed", "senior", "senior_mixed"],
                "exe5" => &[
                    "masters", "masters_mixed", "masters_5ds", "masters_5ds_mixed",
                    "senior", "senior_mixed", "senior_5ds", "senior_5ds_mixed",
                    "gate", "gate_mixed", "gate_party", "gate_party_mixed",
                ],
                "exe6" => &["masters", "masters_mixed", "senior", "senior_mixed", "gate", "gate_mixed"],
                _ => unreachable!(),
            };
            let expected: Vec<Name> = expected_ids.iter().map(|n| Name::Preset(n.to_string())).collect();
            assert_eq!(names, expected, "{game}");
            if game == "exe5" {
                let party = r.category("party").unwrap();
                let navi = r.category("navi").unwrap();
                assert!(r.first().one_per_build);
                assert_eq!(r.first().allowed_count(party), 0);
                assert_eq!(r.first().allowed_count(navi), 1);
                let m5 = r.preset("masters_5ds").unwrap();
                assert!(m5.one_per_build && m5.allowed_count(navi) == 1 && m5.allowed_count(party) == party.items.len());
                let m5m = r.preset("masters_5ds_mixed").unwrap();
                assert!(!m5m.one_per_build && m5m.allowed_count(navi) == 1 && m5m.allowed_count(party) == party.items.len());
                let s5 = r.preset("senior_5ds").unwrap();
                assert!(s5.one_per_build && s5.allowed_count(navi) == 1 && s5.allowed_count(cards) == 3);
                let s5m = r.preset("senior_5ds_mixed").unwrap();
                assert!(!s5m.one_per_build && s5m.allowed_count(navi) == 1 && s5m.allowed_count(cards) == 3);
                let gate = r.preset("gate").unwrap();
                assert_eq!(gate.allowed_count(party), 0);
                assert_eq!(gate.allowed_count(navi), navi.items.len() - 1);
                let gate_party = r.preset("gate_party").unwrap();
                assert_eq!(gate_party.allowed_count(party), party.items.len());
                assert_eq!(gate_party.allowed_count(navi), navi.items.len() - 1);
            } else if game == "exe6" {
                let navi = r.category("navi").unwrap();
                assert!(r.first().one_per_build && r.first().allowed_count(navi) == 1);
                assert!(!r.preset("masters_mixed").unwrap().one_per_build && r.preset("masters_mixed").unwrap().allowed_count(navi) == 1);
                assert!(r.preset("senior").unwrap().one_per_build && r.preset("senior").unwrap().allowed_count(navi) == 1);
                assert!(!r.preset("senior_mixed").unwrap().one_per_build && r.preset("senior_mixed").unwrap().allowed_count(navi) == 1);
                assert_eq!(r.preset("gate").unwrap().allowed_count(navi), navi.items.len() - 1);
                assert!(!r.preset("gate_mixed").unwrap().one_per_build);
            } else {
                assert!(!r.first().bans_anything() && r.first().one_per_build);
                assert!(!r.preset("masters_mixed").unwrap().bans_anything() && !r.preset("masters_mixed").unwrap().one_per_build);
            }
            assert!(!r.preset("masters_mixed").unwrap().one_per_build);
            assert_eq!(r.first().groups_chosen(&r, category), Some(groups.to_vec()));
            assert_eq!(r.first().groups_chosen(&r, chips), Some(groups.to_vec()));
            let senior = r.preset("senior").unwrap();
            let senior_cards = if game == "exe4" { 8 } else { 0 };
            assert!(senior.one_per_build && senior.allowed_count(cards) == senior_cards, "{game}");
            // A new build of each group plays under Masters class; one version's alone (the page's quick choice)
            // refuses the other's.
            let builds = Builds::of(&content, game).unwrap();
            for (v, other) in [(groups[0], groups[1]), (groups[1], groups[0])] {
                let side = builds.new_build(&content, v).unwrap();
                assert!(Checked::under(&content, game, &side, &r, r.first()).ready(), "{game} {v}");
                let mut alone = Ruleset::open(Name::Own(other.to_string()));
                alone.one_per_build = true;
                for c in r.categories.clone() {
                    alone.allow_groups(&r, &c, &[other]);
                }
                let problems = Checked::under(&content, game, &side, &r, &alone).problems;
                assert!(!problems.is_empty() && problems.iter().all(|p| [forms, "cybeast"].contains(&p.field.as_deref().unwrap_or_default())), "{game} {v}");
            }
        }
    }

    /// A build under a ruleset: each item it holds that the ruleset doesn't
    /// allow is a problem at its first entry, of its fact; as names a
    /// ruleset reads back the same.
    #[test]
    fn a_build_holding_what_a_ruleset_bans_has_a_problem_for_each() {
        let content = exe6_content();
        let r = Rulesets::of(&content, "exe6").unwrap();
        let builds = Builds::of(&content, "exe6").unwrap();
        let gregar = builds.new_build(&content, "gregar").unwrap();
        // Falzar's alone: Gregar's Cybeast and five Crosses aren't allowed.
        let mut falzar = Ruleset::open(Name::Own("Falzar".into()));
        falzar.one_per_build = true;
        for c in r.categories.clone() {
            falzar.allow_groups(&r, &c, &["falzar"]);
        }
        let problems = Checked::under(&content, "exe6", &gregar, &r, &falzar).problems;
        assert_eq!(problems.len(), 6);
        assert!(problems.iter().all(|p| ["crosses", "cybeast"].contains(&p.field.as_deref().unwrap()) && matches!(p.what, Wrong::NotAllowed { registry: Registry::Form, .. })));
        assert_eq!(problems.iter().map(|p| p.entry).collect::<Vec<_>>(), [None].into_iter().chain((0..5).map(Some)).collect::<Vec<_>>());
        // A chip held back: one problem however many copies, about every one of them (each is marked, not only the
        // first), at the first.
        let cannon = crate::ids::chip(&content, "exe6", "cannon").unwrap();
        let folder = gregar.folder(&content);
        let entries_of = |chip: ChipHandle| -> Vec<usize> { folder.chips.iter().enumerate().filter(|(_, c)| c.is_some_and(|c| c.id == chip)).map(|(i, _)| i).collect() };
        let cannons = entries_of(cannon);
        assert!(cannons.len() > 1);
        let mut no_cannon = Ruleset::open(Name::Own("No Cannon".into()));
        no_cannon.set_allowed("folder", &Item::of(cannon.0), false);
        let problems = no_cannon.problems(&r, &content, &gregar);
        assert_eq!(problems.len(), 1);
        assert_eq!((problems[0].entry, &problems[0].what), (Some(cannons[0]), &Wrong::NotAllowed { registry: Registry::Chip, item: Item::of(cannon.0), entries: cannons.clone() }));
        assert!((0..folder.chips.len()).all(|i| problems[0].at(i) == cannons.contains(&i)));
        assert!(cannons.iter().all(|&i| crate::folders::about_entry(&content, &folder, i, &problems[0])));
        // Two chips held back: each copy of either is marked, by its own chip's problem.
        let other = folder.chips.iter().flatten().map(|c| c.id).find(|&c| c != cannon).unwrap();
        let mut two = no_cannon.clone();
        two.set_allowed("folder", &Item::of(other.0), false);
        let problems = two.problems(&r, &content, &gregar);
        assert_eq!(problems.len(), 2);
        for (chip, p) in [(cannon, &problems[0]), (other, &problems[1])] {
            let at = entries_of(chip);
            assert!(at.iter().all(|&i| p.at(i)) && (0..folder.chips.len()).filter(|&i| p.at(i)).count() == at.len(), "{:?}", p.what);
        }
        // The folder's view under it is the game's rules' alone: Cannon goes in (and is the build's problem).
        let mut checked = Checked::under(&content, "exe6", &gregar, &r, &no_cannon);
        let view = checked.folder_view(&content, &folder).unwrap();
        assert!(!matches!(view.refusal(cannon), Some(Wrong::NotAllowed { .. })));
        assert_eq!(view, Checked::of(&content, "exe6", &gregar).folder_view(&content, &folder).unwrap());
        // As names, and back.
        let names = no_cannon.banned_names(&content);
        assert_eq!(names, vec![("folder".to_string(), vec!["cannon".to_string()])]);
        assert_eq!(Ruleset::of_names(&r, &content, no_cannon.name.clone(), false, &names, &[]).unwrap(), no_cannon);
        assert!(Ruleset::of_names(&r, &content, no_cannon.name.clone(), false, &[("hp".into(), vec![])], &[]).is_err());
        assert!(Ruleset::of_names(&r, &content, no_cannon.name.clone(), false, &[("folder".into(), vec!["nothing".into()])], &[]).is_err());
        // Allowed again, it holds nothing back, and equals an open one.
        no_cannon.set_allowed("folder", &Item::of(cannon.0), true);
        assert_eq!(no_cannon, Ruleset::open(Name::Own("No Cannon".into())));
        // Patch cards none: a build holding one has its problem, at its entry.
        let mut carded = gregar.clone();
        carded.set_fact(&content, crate::facts::PATCH_CARDS, &patch_cards(&content, "exe6", "starman")).unwrap();
        let problems = r.preset("senior").unwrap().problems(&r, &content, &carded);
        assert_eq!(problems.len(), 1);
        assert_eq!((problems[0].field.as_deref(), problems[0].entry), (Some("patch_cards"), Some(0)));
    }

    /// A card's variant is an item of its own (docs/design/versions.md
    /// §2.1): a ruleset bans Gregar's Bass-Cross MegaMan and not Falzar's, by
    /// name too, and the card is still one a build can hold under it, of
    /// the variant it allows.
    #[test]
    fn a_ruleset_bans_a_cards_variant() {
        let content = exe6_content();
        let r = Rulesets::of(&content, "exe6").unwrap();
        let builds = Builds::of(&content, "exe6").unwrap();
        let card = crate::ids::entry(&content, "exe6", crate::facts::PATCH_CARDS, "bass-cross-megaman").unwrap().0;
        let gregars = Item { def: card, variant: Some("gregar".into()) };
        let mut ruleset = Ruleset::open(Name::Own("No Gregar card".into()));
        ruleset.set_allowed("patch_cards", &gregars, false);
        assert!(r.allows_def(&ruleset, "patch_cards", card) && r.allowed_variants(&ruleset, "patch_cards", card) == ["falzar"]);
        let names = ruleset.banned_names(&content);
        assert_eq!(names, vec![("patch_cards".to_string(), vec!["bass-cross-megaman/gregar".to_string()])]);
        assert_eq!(Ruleset::of_names(&r, &content, ruleset.name.clone(), false, &names, &[]).unwrap(), ruleset);
        let mut side = builds.new_build(&content, "gregar").unwrap();
        side.set_fact(&content, crate::facts::PATCH_CARDS, &patch_cards(&content, "exe6", "bass-cross-megaman/gregar")).unwrap();
        let problems = ruleset.problems(&r, &content, &side);
        assert_eq!(problems.iter().map(|p| &p.what).collect::<Vec<_>>(), [&Wrong::NotAllowed { registry: Registry::Entry, item: gregars.clone(), entries: vec![0] }]);
        side.set_fact(&content, crate::facts::PATCH_CARDS, &patch_cards(&content, "exe6", "bass-cross-megaman/falzar")).unwrap();
        assert!(ruleset.problems(&r, &content, &side).is_empty());
    }

    /// With one version per build, a build holding two groups' things is a
    /// problem about everything it holds of either, read from what it holds:
    /// its Crosses, its Cybeast, its Bass-Cross MegaMan card's variant (none
    /// is taken for the build's own version); mixed lets it be.
    #[test]
    fn one_version_per_build_refuses_a_build_of_two_groups() {
        let content = exe6_content();
        let r = Rulesets::of(&content, "exe6").unwrap();
        let builds = Builds::of(&content, "exe6").unwrap();
        let groups = vec!["gregar".to_string(), "falzar".to_string()];
        let crosses = r.category("crosses").unwrap();
        let falzar = r.group_items(crosses, r.group("falzar").unwrap());
        let gregar = r.group_items(crosses, r.group("gregar").unwrap());
        let form = |key: &str| (Registry::Form, Item::of(crate::ids::form(&content, "exe6", key).unwrap().0));
        let forms = |items: &[Item]| items.iter().map(|h| (Registry::Form, h.clone())).collect::<BTreeSet<_>>();
        let of_falzar = |(registry, item): &(Registry, Item)| r.group("falzar").unwrap().has(*registry, item);
        // What the one problem is about, as a set: its list is in the groups' order, Gregar's then Falzar's.
        let mix = |side: &Side| -> BTreeSet<(Registry, Item)> {
            match &r.first().problems(&r, &content, side)[..] {
                [p] => match &p.what {
                    Wrong::Mixed { groups: g, items } if *g == groups => {
                        let first = items.iter().position(of_falzar).unwrap();
                        assert!(first > 0 && items[first..].iter().all(of_falzar), "{items:?}");
                        items.iter().cloned().collect()
                    }
                    other => panic!("{other:?}"),
                },
                other => panic!("{other:?}"),
            }
        };
        // Two of Falzar's Crosses in place of Gregar's last two: those, Gregar's three and the Gregar Beast.
        let mut side = builds.new_build(&content, "gregar").unwrap();
        let mixed: Vec<Fact> = gregar[..3].iter().chain(&falzar[..2]).map(|h| Fact::Value(Value::Def(Registry::Form, h.def))).collect();
        side.set_fact(&content, "crosses", &mixed).unwrap();
        let mut all = forms(&gregar[..3]);
        all.extend(forms(&falzar[..2]));
        all.insert(form("gregar-beast"));
        assert_eq!(mix(&side), all);
        assert!(r.preset("masters_mixed").unwrap().problems(&r, &content, &side).is_empty());
        // Gregar's Crosses alone with Falzar's Cybeast: every one of them.
        let mut beast = builds.new_build(&content, "gregar").unwrap();
        beast.set_fact(&content, "cybeast", &[crate::facts::version_fact(&content, "falzar").unwrap()]).unwrap();
        let mut all: BTreeSet<_> = builds.chosen_forms(&content, &beast, "crosses").iter().map(|f| (Registry::Form, Item::of(f.0))).collect();
        assert!(!all.is_empty());
        all.insert(form("falzar-beast"));
        assert_eq!(mix(&beast), all);
        // And Falzar's card with a Gregar build: the card, and the build's Gregar Beast and Crosses.
        let mut card = builds.new_build(&content, "gregar").unwrap();
        card.set_fact(&content, crate::facts::PATCH_CARDS, &patch_cards(&content, "exe6", "bass-cross-megaman/falzar")).unwrap();
        let h = crate::ids::entry(&content, "exe6", crate::facts::PATCH_CARDS, "bass-cross-megaman").unwrap().0;
        let mut all: BTreeSet<_> = builds.chosen_forms(&content, &card, "crosses").iter().map(|f| (Registry::Form, Item::of(f.0))).collect();
        all.insert(form("gregar-beast"));
        all.insert((Registry::Entry, Item { def: h, variant: Some("falzar".into()) }));
        assert_eq!(mix(&card), all);
        card.set_fact(&content, crate::facts::PATCH_CARDS, &patch_cards(&content, "exe6", "bass-cross-megaman/gregar")).unwrap();
        assert!(r.first().problems(&r, &content, &card).is_empty());
    }

    /// The navi a build is is held to the navis' category.
    /// A category over a field of a list's records, by its path (EXE5's `party.programs`, each partner's PartyCust
    /// programs): its items are the collection's, and a build holding a banned one on a partner has it as a problem of
    /// the party at that partner's entry, which a lobby's check (`Checked::under`) has too; by name it goes into a file
    /// and back.
    #[test]
    fn a_ruleset_bans_a_partners_programs() {
        let content = exe5_content();
        let r = Rulesets::of(&content, "exe5").unwrap();
        let category = r.category("party.programs").unwrap().clone();
        assert_eq!((category.registry, category.of.as_deref(), category.items.len()), (Registry::Entry, Some("partycust_programs"), 13));
        let builds = Builds::of(&content, "exe5").unwrap();
        let mut side = builds.new_build(&content, "protoman").unwrap();
        let navi = |n: &str| Fact::Value(Value::Def(Registry::Navi, ids::navi(&content, "exe5", n).unwrap().0));
        let program = |n: &str| ids::entry(&content, "exe5", "partycust_programs", n).unwrap();
        let partner = |n: &str, p: &[&str]| Fact::Record(vec![("navi", navi(n)), ("programs", Fact::List(p.iter().map(|x| Fact::Value(Value::Def(Registry::Entry, program(x).0))).collect()))]);
        side.set_fact(&content, "party", &[partner("protoman", &["p-hp-50"]), partner("toadman", &["p-spport", "p-hp-50"])]).unwrap();
        // (Versions mixed: ToadMan is Team Colonel's.)
        let mut ruleset = r.preset("masters_5ds_mixed").unwrap().clone();
        let spport = Item::of(program("p-spport").0);
        ruleset.set_allowed("party.programs", &spport, false);
        assert!(!ruleset.allows("party.programs", spport.def));
        let problems = ruleset.problems(&r, &content, &side);
        let got: Vec<(Option<&str>, Option<usize>, &Wrong)> = problems.iter().map(|p| (p.field.as_deref(), p.entry, &p.what)).collect();
        assert_eq!(got, [(Some("party"), Some(1), &Wrong::NotAllowed { registry: Registry::Entry, item: spport.clone(), entries: vec![1] })]);
        let checked = Checked::under(&content, "exe5", &side, &r, &ruleset);
        assert!(!checked.ready() && checked.problems.iter().any(|p| p.field.as_deref() == Some("party") && p.at(1)), "{:?}", checked.problems);
        let names = ruleset.banned_names(&content);
        assert!(names.contains(&("party.programs".to_string(), vec!["p-spport".to_string()])), "{names:?}");
        let mut back = Ruleset::of_names(&r, &content, ruleset.name.clone(), ruleset.one_per_build, &names, &[]).unwrap();
        back.allow_ds = ruleset.allow_ds;
        assert!(back.same_rules(&ruleset));
    }

    /// EXE5's partners' programs are kept per partner's navi too (`by`), on the party's page (`within`), and the party
    /// lists the twelve team navis, not MegaMan: a program is refused where it is held back for every partner or for
    /// the partner's navi (a union), allowing it for every partner leaves a navi's own ban standing, the count is both's,
    /// and by name the bans go into a file and back; a name the category can't hold is refused.
    #[test]
    fn a_ruleset_bans_a_partners_programs_by_navi() {
        let content = exe5_content();
        let r = Rulesets::of(&content, "exe5").unwrap();
        let navi = |n: &str| ids::navi(&content, "exe5", n).unwrap().0;
        let party = r.category("party").unwrap().clone();
        assert_eq!(party.items.len(), 12);
        assert!(!party.items.contains(&Item::of(navi("megaman"))));
        let category = r.category("party.programs").unwrap().clone();
        assert_eq!(category.by.as_ref().map(|b| (b.field.as_str(), b.registry)), Some(("navi", Registry::Navi)));
        assert_eq!(category.within.as_deref(), Some("party"));
        let program = |n: &str| Item::of(ids::entry(&content, "exe5", "partycust_programs", n).unwrap().0);
        let (hp_300, btlpk_2, spport) = (program("p-hp-300"), program("p-btlpk2"), program("p-spport"));
        let mut ruleset = r.preset("masters_5ds_mixed").unwrap().clone();
        ruleset.set_allowed("party.programs", &hp_300, false);
        ruleset.set_allowed_for(&category, navi("protoman"), &btlpk_2, false);
        ruleset.set_allowed_for(&category, navi("meddy"), &spport, false);
        // The union: every partner's ban, and each navi's own.
        assert!(!ruleset.allows_for("party.programs", navi("gyroman"), &hp_300));
        assert!(!ruleset.allows_for("party.programs", navi("protoman"), &btlpk_2) && ruleset.allows_for("party.programs", navi("colonel"), &btlpk_2));
        assert!(ruleset.allows_item("party.programs", &btlpk_2), "a navi's own ban isn't every partner's");
        assert_eq!(ruleset.ban_count("party.programs"), 3);
        // A build: ProtoMan with P.Btlpk2, Meddy with P.Spport and P.HP+300.
        let mut side = Builds::of(&content, "exe5").unwrap().new_build(&content, "protoman").unwrap();
        let def = |n: &str| Fact::Value(Value::Def(Registry::Navi, navi(n)));
        let partner = |n: &str, p: &[&Item]| Fact::Record(vec![("navi", def(n)), ("programs", Fact::List(p.iter().map(|i| Fact::Value(Value::Def(Registry::Entry, i.def))).collect()))]);
        side.set_fact(&content, "party", &[partner("protoman", &[&btlpk_2]), partner("meddy", &[&spport, &hp_300])]).unwrap();
        let problems = ruleset.problems(&r, &content, &side);
        let got: Vec<(Option<usize>, &Wrong)> = problems.iter().map(|p| (p.entry, &p.what)).collect();
        assert_eq!(
            got,
            [
                (Some(0), &Wrong::NotAllowed { registry: Registry::Entry, item: btlpk_2.clone(), entries: vec![0] }),
                (Some(1), &Wrong::NotAllowed { registry: Registry::Entry, item: spport.clone(), entries: vec![1] }),
                (Some(1), &Wrong::NotAllowed { registry: Registry::Entry, item: hp_300.clone(), entries: vec![1] }),
            ]
        );
        assert!(problems[0].text.contains("for ブルース") && !problems[2].text.contains(" for "), "{problems:?}");
        assert!(problems.iter().all(|p| p.field.as_deref() == Some("party")));
        let checked = crate::build::Checked::under(&content, "exe5", &side, &r, &ruleset);
        assert!(!checked.ready());
        // Allowed for every partner again, ProtoMan's own ban stands.
        let mut every = ruleset.clone();
        every.set_allowed("party.programs", &btlpk_2, false);
        every.set_allowed("party.programs", &btlpk_2, true);
        assert!(!every.allows_for("party.programs", navi("protoman"), &btlpk_2));
        assert_eq!(every, ruleset);
        // By name, and back.
        let (names, by) = (ruleset.banned_names(&content), ruleset.banned_by_names(&content));
        assert_eq!(by, [("party.programs".to_string(), vec![("meddy".to_string(), vec!["p-spport".to_string()]), ("protoman".to_string(), vec!["p-btlpk2".to_string()])])]);
        let mut back_by = Ruleset::of_names(&r, &content, ruleset.name.clone(), false, &names, &by).unwrap();
        back_by.allow_ds = ruleset.allow_ds;
        assert_eq!(back_by, ruleset);
        // What the categories can't hold: MegaMan in the party, as a key, a program's ban by a field it isn't kept by.
        assert!(Ruleset::of_names(&r, &content, ruleset.name.clone(), false, &[("party".into(), vec!["megaman".into()])], &[]).is_err());
        let megaman = [("party.programs".to_string(), vec![("megaman".to_string(), vec!["p-spport".to_string()])])];
        assert!(Ruleset::of_names(&r, &content, ruleset.name.clone(), false, &[], &megaman).is_err());
        assert!(Ruleset::of_names(&r, &content, ruleset.name.clone(), false, &[], &[("party".into(), vec![("protoman".into(), vec![])])]).is_err());
        // Allowed again for its navi, it holds nothing back of it.
        let mut back = ruleset.clone();
        back.set_allowed_for(&category, navi("protoman"), &btlpk_2, true);
        back.set_allowed_for(&category, navi("meddy"), &spport, true);
        back.set_allowed("party.programs", &hp_300, true);
        assert_eq!(back, r.preset("masters_5ds_mixed").unwrap().clone());
    }

    /// A partner of the other team in a build of one version is in the mix with every other thing of the versions the
    /// build holds (its other partner, its souls), and which fact holds each is the build's: Colonel the party's, not the
    /// navi's, whose category has the team navis too.
    #[test]
    fn a_partner_of_the_other_team_is_in_the_mix() {
        let content = exe5_content();
        let r = Rulesets::of(&content, "exe5").unwrap();
        let navi = |n: &str| ids::navi(&content, "exe5", n).unwrap().0;
        let mut side = Builds::of(&content, "exe5").unwrap().new_build(&content, "protoman").unwrap();
        let partner = |n: &str| Fact::Record(vec![("navi", Fact::Value(Value::Def(Registry::Navi, navi(n)))), ("programs", Fact::List(vec![]))]);
        side.set_fact(&content, "party", &[partner("magnetman"), partner("colonel")]).unwrap();
        let problems = r.preset("masters_5ds").unwrap().problems(&r, &content, &side);
        let [Problem { what: Wrong::Mixed { groups, items }, .. }] = &problems[..] else { panic!("{problems:?}") };
        assert_eq!(groups, &["protoman", "colonel"]);
        for n in ["magnetman", "colonel"] {
            assert!(items.contains(&(Registry::Navi, Item::of(navi(n)))), "{n}: {items:?}");
        }
        assert_eq!(items.iter().filter(|(r, _)| *r == Registry::Form).count(), 6, "the build's Team ProtoMan souls");
        let colonel = Item::of(navi("colonel"));
        assert!(r.category("navi").unwrap().items.contains(&colonel));
        assert!(held(&content, &side, "party").contains(&colonel) && !held(&content, &side, "navi").contains(&colonel));
        assert!(r.preset("masters_5ds_mixed").unwrap().problems(&r, &content, &side).is_empty());
    }

    #[test]
    fn a_navi_held_back_is_a_problem_of_the_navi() {
        let content = exe5_content();
        let r = Rulesets::of(&content, "exe5").unwrap();
        let navis = r.category("navi").unwrap();
        let builds = Builds::of(&content, "exe5").unwrap();
        let side = builds.new_build(&content, "protoman").unwrap();
        let navi = side.navi(&content);
        let mut ruleset = r.first().clone();
        ruleset.allow_only(navis, &navis.items.iter().filter(|n| n.def != navi.0).cloned().collect::<Vec<_>>());
        let problems = ruleset.problems(&r, &content, &side);
        assert_eq!(problems.len(), 1);
        assert_eq!((problems[0].field.as_deref(), problems[0].entry, &problems[0].what), (Some("navi"), None, &Wrong::NotAllowed { registry: Registry::Navi, item: Item::of(navi.0), entries: Vec::new() }));
    }

    /// The auto battle data's places are a category of their own (EXE4's and EXE5's): the chips a folder lists and the
    /// Program Advances, which no folder holds. A chip it holds back is a problem about each place that holds it; the
    /// folder's category holding the same chip back says nothing of the places, nor the places' of the folder.
    #[test]
    fn the_auto_battle_places_are_a_category_of_their_own() {
        for (content, game, version) in [(exe5_content(), "exe5", "protoman"), (exe4_content(), "exe4", "redsun")] {
            let r = Rulesets::of(&content, game).unwrap();
            let places = r.category("auto_battle_places").unwrap();
            let folder = r.category("folder").unwrap();
            assert_eq!(places.registry, Registry::Chip, "{game}");
            let advance = |i: &Item| content.chip(ChipHandle(i.def)).class == ChipClass::ProgramAdvance;
            assert!(places.items.iter().any(advance) && !folder.items.iter().any(advance), "{game}");
            assert!(folder.items.iter().all(|i| places.items.contains(i)), "{game}");
            // Cannon in two places.
            let cannon = crate::ids::chip(&content, game, "cannon").unwrap();
            let place = |chip: Option<ChipHandle>| {
                let mut fields = vec![("pattern", Fact::Value(Value::Int(0))), ("zero", Fact::Value(Value::Bool(false)))];
                if let Some(c) = chip {
                    fields.insert(0, ("chip", Fact::Value(Value::Def(Registry::Chip, c.0))));
                }
                Fact::Record(fields)
            };
            let mut side = Builds::of(&content, game).unwrap().new_build(&content, version).unwrap();
            let stated = vec![place(Some(cannon)), place(None), place(None), place(Some(cannon))];
            side.set_fact(&content, "auto_battle_places", &stated).unwrap();
            let mut ruleset = Ruleset::open(Name::Own("No Cannon in auto battle".into()));
            ruleset.set_allowed("auto_battle_places", &Item::of(cannon.0), false);
            let problems = ruleset.problems(&r, &content, &side);
            assert_eq!(problems.len(), 1, "{game}");
            assert_eq!((problems[0].field.as_deref(), problems[0].entry), (Some("auto_battle_places"), Some(0)), "{game}");
            assert!(problems[0].at(0) && problems[0].at(3) && !problems[0].at(1), "{game}");
            let names = ruleset.banned_names(&content);
            assert_eq!(Ruleset::of_names(&r, &content, ruleset.name.clone(), false, &names, &[]).unwrap(), ruleset, "{game}");
            // Held back in the folder alone: the places' Cannon is let be.
            let mut in_folder = Ruleset::open(Name::Own("No Cannon".into()));
            in_folder.set_allowed("folder", &Item::of(cannon.0), false);
            assert!(in_folder.problems(&r, &content, &side).iter().all(|p| p.field.as_deref() == Some("folder")), "{game}");
        }
    }

    #[test]
    fn custom_limits_override_copies_totals_and_patch_card_mb() {
        use crate::build::Checked;
        use saito_battle::custom::FolderChip;

        // EXE5: raise standard copies to 6 and Mega total to 6; lower patch card MB to 10.
        let content5 = exe5_content();
        let r5 = Rulesets::of(&content5, "exe5").unwrap();
        let mut side5 = Builds::of(&content5, "exe5").unwrap().new_build(&content5, "protoman").unwrap();
        let cannon5 = crate::ids::chip(&content5, "exe5", "cannon").unwrap();
        let cannon_code = content5.defs.chip(cannon5).record.codes[0];
        let mut folder5 = side5.folder(&content5);
        for slot in &mut folder5.chips[..6] {
            *slot = Some(FolderChip::new(cannon5, cannon_code));
        }
        side5.set_folder(&content5, &folder5).unwrap();

        let default5 = Ruleset::open(Name::Own("Default".into()));
        let checked_default = Checked::under(&content5, "exe5", &side5, &r5, &default5);
        assert!(checked_default.problems.iter().any(|p| matches!(p.what, Wrong::Copies { chip, .. } if chip == cannon5)));

        let mut custom5 = Ruleset::open(Name::Own("Custom".into()));
        custom5.limits.standard_copies = Some(6);
        custom5.limits.mega_total = Some(8);
        custom5.limits.patch_card_mb = Some(100);
        let mut checked_custom = Checked::under(&content5, "exe5", &side5, &r5, &custom5);
        assert!(!checked_custom.problems.iter().any(|p| matches!(p.what, Wrong::Copies { chip, .. } if chip == cannon5)));
        let view5 = checked_custom.folder_view(&content5, &folder5).unwrap();
        assert_eq!(view5.mega.limit, 8);
        let overview5 = checked_custom.overview(&content5, &side5).unwrap();
        assert_eq!(overview5.lists.iter().find(|l| l.field == crate::facts::PATCH_CARDS).unwrap().count.limit, 100);

        // EXE6: MB-tier copy limit override (<=19 MB from 5 down to 2).
        let content6 = exe6_content();
        let r6 = Rulesets::of(&content6, "exe6").unwrap();
        let mut side6 = Builds::of(&content6, "exe6").unwrap().new_build(&content6, "gregar").unwrap();
        let cannon6 = crate::ids::chip(&content6, "exe6", "cannon").unwrap();
        let cannon6_code = content6.defs.chip(cannon6).record.codes[0];
        let mut folder6 = side6.folder(&content6);
        for slot in &mut folder6.chips[..3] {
            *slot = Some(FolderChip::new(cannon6, cannon6_code));
        }
        side6.set_folder(&content6, &folder6).unwrap();
        let mut custom6 = Ruleset::open(Name::Own("Tight".into()));
        custom6.limits.mb_tier_copies[0] = Some(2);
        let checked6 = Checked::under(&content6, "exe6", &side6, &r6, &custom6);
        assert!(checked6.problems.iter().any(|p| matches!(p.what, Wrong::Copies { chip, count } if chip == cannon6 && count.limit == 2)));
    }

    /// S-213 & S-222: custom Regular chip MB cap (EXE2–EXE6), EXE6 Tag pair combined MB cap,
    /// and EXE5-only Dark chip per-chip copies + total count caps.
    #[test]
    fn custom_limits_regular_tag_mb_and_exe5_dark_chips() {
        use crate::build::Checked;
        use saito_battle::custom::FolderChip;

        // Capability gating: Dark chip limits are EXE5-only; Tag MB limit is EXE6-only; Regular MB is EXE2–EXE6.
        assert!(!crate::capabilities::for_game("exe4").dark_chip_limits);
        assert!(crate::capabilities::for_game("exe5").dark_chip_limits);
        assert!(!crate::capabilities::for_game("exe6").dark_chip_limits);
        assert!(!crate::capabilities::for_game("exe5").tag_mb_limit);
        assert!(crate::capabilities::for_game("exe6").tag_mb_limit);
        assert!(crate::capabilities::for_game("exe3").regular_mb_limit);
        assert!(crate::capabilities::for_game("exe6").regular_mb_limit);

        // --- S-213: EXE6 Regular chip MB & Tag pair combined MB ---
        let content6 = exe6_content();
        let r6 = Rulesets::of(&content6, "exe6").unwrap();
        let mut side6 = Builds::of(&content6, "exe6").unwrap().new_build(&content6, "gregar").unwrap();
        // Find one 31..=50 MB standard chip (legal under base 50 MB, illegal under 30 MB) and one >50 MB standard/mega chip.
        let mut mid_chip = None;
        let mut big_chip = None;
        for id in (0..content6.defs.chips.len() as u16).map(ChipHandle) {
            if !crate::ids::in_game(&content6, "exe6", &content6.defs.chip(id).key) {
                continue;
            }
            let rec = content6.chip(id);
            if !rec.flags.has(ChipFlags::LIBRARY) || rec.codes.is_empty() {
                continue;
            }
            if rec.class == ChipClass::Standard && (31..=50).contains(&rec.mb) && mid_chip.is_none() {
                mid_chip = Some(id);
            }
            if matches!(rec.class, ChipClass::Standard | ChipClass::Mega) && rec.mb > 50 && rec.mb <= 90 && big_chip.is_none() {
                big_chip = Some(id);
            }
        }
        let mid = mid_chip.expect("EXE6 31..=50 MB standard chip");
        let big = big_chip.expect("EXE6 51..=90 MB chip");
        let mid_mb = content6.chip(mid).mb as u32;
        let big_mb = content6.chip(big).mb as u32;

        let mut folder6 = side6.folder(&content6);
        folder6.chips[0] = Some(FolderChip::new(mid, content6.chip(mid).codes[0]));
        folder6.chips[1] = Some(FolderChip::new(big, content6.chip(big).codes[0]));
        folder6.regular = Some(0);
        side6.set_folder(&content6, &folder6).unwrap();

        // Lowering Regular MB to 30 rejects mid_chip (31..=50 MB) in Checked::under, folder_view, and mark_problems.
        let mut tight_reg = Ruleset::open(Name::Own("TightReg".into()));
        tight_reg.limits.regular_mb = Some(30);
        let mut checked_tight = Checked::under(&content6, "exe6", &side6, &r6, &tight_reg);
        assert!(
            checked_tight.problems.iter().any(|p| matches!(p.what, Wrong::RegularMemory { chip, count } if chip == mid && count.limit == 30)),
            "30 MB cap must reject {mid_mb} MB Regular chip: {:?}",
            checked_tight.problems
        );
        assert_eq!(checked_tight.folder_view(&content6, &folder6).unwrap().regular_memory, 30);
        assert!(checked_tight.mark_problems(&folder6).iter().any(|p| matches!(p.what, Wrong::RegularMemory { count, .. } if count.limit == 30)));

        // Raising Regular MB to 90 accepts big_chip (>50 MB) where base rules reject it.
        folder6.regular = Some(1);
        side6.set_folder(&content6, &folder6).unwrap();
        let base6 = Ruleset::open(Name::Own("Base".into()));
        assert!(Checked::under(&content6, "exe6", &side6, &r6, &base6).problems.iter().any(|p| matches!(p.what, Wrong::RegularMemory { chip, .. } if chip == big)));
        let mut wide_reg = Ruleset::open(Name::Own("WideReg".into()));
        wide_reg.limits.regular_mb = Some(90);
        let mut checked_wide = Checked::under(&content6, "exe6", &side6, &r6, &wide_reg);
        assert!(!checked_wide.problems.iter().any(|p| matches!(p.what, Wrong::RegularMemory { .. })), "{:?}", checked_wide.problems);
        assert_eq!(checked_wide.folder_view(&content6, &folder6).unwrap().regular_memory, 90);
        assert!(checked_wide.mark_problems(&folder6).is_empty());

        // Tag pair combined MB: mid + big > 60 MB -> rejected under base 60 MB, accepted under tag_mb = 150, rejected under tag_mb = 20.
        folder6.regular = None;
        folder6.tags = Some((0, 1));
        side6.set_folder(&content6, &folder6).unwrap();
        let tag_sum = mid_mb + big_mb;
        assert!(tag_sum > 60, "expected tag_sum > 60, got {tag_sum}");
        assert!(Checked::under(&content6, "exe6", &side6, &r6, &base6).problems.iter().any(|p| matches!(p.what, Wrong::TagMemory(_))));
        let mut wide_tag = Ruleset::open(Name::Own("WideTag".into()));
        wide_tag.limits.tag_mb = Some(150);
        let mut checked_wide_tag = Checked::under(&content6, "exe6", &side6, &r6, &wide_tag);
        assert!(!checked_wide_tag.problems.iter().any(|p| matches!(p.what, Wrong::TagMemory(_))), "{:?}", checked_wide_tag.problems);
        assert_eq!(checked_wide_tag.folder_view(&content6, &folder6).unwrap().tag_memory, Some(150));
        assert!(checked_wide_tag.mark_problems(&folder6).is_empty());

        let mut tight_tag = Ruleset::open(Name::Own("TightTag".into()));
        tight_tag.limits.tag_mb = Some(20);
        let mut checked_tight_tag = Checked::under(&content6, "exe6", &side6, &r6, &tight_tag);
        assert!(checked_tight_tag.problems.iter().any(|p| matches!(p.what, Wrong::TagMemory(c) if c.used == tag_sum && c.limit == 20)));
        assert!(checked_tight_tag.mark_problems(&folder6).iter().any(|p| matches!(p.what, Wrong::TagMemory(c) if c.limit == 20)));

        // --- S-222: EXE5 Dark chip copies & total limit ---
        let content5 = exe5_content();
        let r5 = Rulesets::of(&content5, "exe5").unwrap();
        let mut side5 = Builds::of(&content5, "exe5").unwrap().new_build(&content5, "protoman").unwrap();
        let dark_chips: Vec<ChipHandle> = (0..content5.defs.chips.len() as u16)
            .map(ChipHandle)
            .filter(|&id| {
                crate::ids::in_game(&content5, "exe5", &content5.defs.chip(id).key)
                    && content5.chip(id).flags.has(ChipFlags::DARK)
                    && !content5.chip(id).codes.is_empty()
            })
            .take(2)
            .collect();
        assert_eq!(dark_chips.len(), 2, "EXE5 must have at least 2 dark chips");
        let (d0, d1) = (dark_chips[0], dark_chips[1]);
        let mut folder5 = side5.folder(&content5);
        // 2 copies of d0 + 2 copies of d1 = 4 dark chips total (breaks both base dark_copies=1 and dark_total=3).
        folder5.chips[0] = Some(FolderChip::new(d0, content5.chip(d0).codes[0]));
        folder5.chips[1] = Some(FolderChip::new(d0, content5.chip(d0).codes[0]));
        folder5.chips[2] = Some(FolderChip::new(d1, content5.chip(d1).codes[0]));
        folder5.chips[3] = Some(FolderChip::new(d1, content5.chip(d1).codes[0]));
        side5.set_folder(&content5, &folder5).unwrap();

        let base5 = Ruleset::open(Name::Own("Base5".into()));
        let checked_base5 = Checked::under(&content5, "exe5", &side5, &r5, &base5);
        assert!(checked_base5.problems.iter().any(|p| matches!(p.what, Wrong::Copies { chip, .. } if chip == d0)));
        assert!(checked_base5.problems.iter().any(|p| matches!(p.what, Wrong::Dark(c) if c.used == 4 && c.limit == 3)));

        // Raising dark_copies=2 and dark_total=5 accepts all 4 dark chips and allows adding another in folder_view.
        let mut wide_dark = Ruleset::open(Name::Own("WideDark".into()));
        wide_dark.limits.dark_copies = Some(2);
        wide_dark.limits.dark_total = Some(5);
        let mut checked_wide_dark = Checked::under(&content5, "exe5", &side5, &r5, &wide_dark);
        assert!(!checked_wide_dark.problems.iter().any(|p| matches!(p.what, Wrong::Copies { .. } | Wrong::Dark(_))), "{:?}", checked_wide_dark.problems);
        // Drop one chip so folder isn't full, verify view shows dark limit 5 and d0 (at 2 copies) refused by Copies(2/2) while d1 (at 1) is allowed.
        let mut partial5 = folder5.clone();
        partial5.chips[3] = None;
        let view5 = checked_wide_dark.folder_view(&content5, &partial5).unwrap();
        assert_eq!(view5.dark, Some(crate::Count { used: 3, limit: 5 }));
        assert!(matches!(view5.refusal(d0), Some(Wrong::Copies { count, .. }) if count.limit == 2));
        assert!(view5.refusal(d1).is_none(), "d1 has 1/2 copies and 3/5 dark total so editor must allow adding a 2nd copy");

        // Setting dark_total = 0 bans all dark chips in Checked::under and folder_view.
        let mut no_dark = Ruleset::open(Name::Own("NoDark".into()));
        no_dark.limits.dark_total = Some(0);
        let mut checked_no_dark = Checked::under(&content5, "exe5", &side5, &r5, &no_dark);
        assert!(checked_no_dark.problems.iter().any(|p| matches!(p.what, Wrong::Dark(c) if c.used == 4 && c.limit == 0)));
        let empty5 = side5.folder(&content5);
        let mut clear5 = empty5.clone();
        clear5.chips[0] = None;
        clear5.chips[1] = None;
        clear5.chips[2] = None;
        clear5.chips[3] = None;
        let view_no_dark = checked_no_dark.folder_view(&content5, &clear5).unwrap();
        assert!(matches!(view_no_dark.refusal(d0), Some(Wrong::Dark(c)) if c.limit == 0));
    }

    /// S-109: EXE5 Masters/Senior (including 5DS) restrict main navi to MegaMan, and switching a ProtoMan-default
    /// build to a Team Colonel navi under Gate (one_per_build) does not falsely flag Mixed versions from MegaMan's
    /// leftover souls.
    #[test]
    fn exe5_gate_colonel_navi_has_no_false_mixed_version_and_masters_forbids_team_navis() {
        use crate::build::Checked;
        let content = exe5_content();
        let r = Rulesets::of(&content, "exe5").unwrap();
        let builds = Builds::of(&content, "exe5").unwrap();
        let knightman = ids::navi(&content, "exe5", "knightman").unwrap();
        let colonel = ids::navi(&content, "exe5", "colonel").unwrap();

        // Start from a ProtoMan build (so `souls` holds ProtoMan souls), then switch main navi to KnightMan.
        let mut side = builds.new_build(&content, "protoman").unwrap();
        builds.set_navi(&content, &mut side, knightman).unwrap();

        // Under Gate (one_per_build), KnightMan must have zero problems (no Mixed versions from unused souls).
        let gate = r.preset("gate").unwrap();
        let checked_gate = Checked::under(&content, "exe5", &side, &r, gate);
        assert!(checked_gate.ready(), "expected KnightMan under Gate to be ready, got: {:?}", checked_gate.problems);

        // Under Masters/Senior (including 5DS variants), Colonel/KnightMan must be disallowed as main navi.
        for preset_id in ["masters", "masters_mixed", "masters_5ds", "masters_5ds_mixed", "senior", "senior_mixed", "senior_5ds", "senior_5ds_mixed"] {
            let preset = r.preset(preset_id).unwrap();
            assert!(!preset.allows("navi", colonel.0), "{preset_id} must disallow Colonel as main navi");
            assert!(!preset.allows("navi", knightman.0), "{preset_id} must disallow KnightMan as main navi");
        }
    }

    /// S-107: EXE5 Gate-Party allows a non-MegaMan lead team navi to bring partners and configure PartyCust
    /// (`party_programs` for the lead + `party[].programs` for partners), whereas GBA Gate / Gate-Mixed reject both.
    #[test]
    fn exe5_gate_party_supports_team_navi_lead_party_and_party_programs() {
        use crate::build::Checked;
        let content = exe5_content();
        let r = Rulesets::of(&content, "exe5").unwrap();
        let builds = Builds::of(&content, "exe5").unwrap();
        let protoman = ids::navi(&content, "exe5", "protoman").unwrap();
        let gyroman = ids::navi(&content, "exe5", "gyroman").unwrap();
        let hp_300 = ids::entry(&content, "exe5", "partycust_programs", "p-hp-300").unwrap();
        let atk_1 = ids::entry(&content, "exe5", "partycust_programs", "p-atk-1").unwrap();

        let mut side = builds.new_build(&content, "protoman").unwrap();
        builds.set_navi(&content, &mut side, protoman).unwrap();
        side.set_fact(&content, "party_programs", &[Fact::Value(Value::Def(Registry::Entry, hp_300.0))]).unwrap();
        side.set_fact(
            &content,
            "party",
            &[Fact::Record(vec![
                ("navi", Fact::Value(Value::Def(Registry::Navi, gyroman.0))),
                ("programs", Fact::List(vec![Fact::Value(Value::Def(Registry::Entry, atk_1.0))])),
            ])],
        )
        .unwrap();

        // Valid under Gate-Party (one_per_build, ds = true), applying DS base HP (700) + P.HP+300 = 1000 to lead.
        let gate_party = r.preset("gate_party").unwrap();
        let mut checked = Checked::under(&content, "exe5", &side, &r, gate_party);
        assert!(checked.ready(), "expected Gate-Party build to be valid, got: {:?}", checked.problems);
        assert_eq!(checked.stats().unwrap().max_hp, 1000);
        assert_eq!(checked.members().len(), 2);
        let overview = checked.overview(&content, &side).unwrap();
        let lead_budget = overview.budget("party_programs").expect("lead PartyCust budget");
        assert_eq!((lead_budget.count.used, lead_budget.count.limit), (5, 6));
        assert_eq!(overview.switches, Some(3));

        // Disallowed under Gate and Gate-Mixed (ds = false).
        for preset_id in ["gate", "gate_mixed"] {
            let preset = r.preset(preset_id).unwrap();
            let bad = Checked::under(&content, "exe5", &side, &r, preset);
            assert!(
                bad.problems.iter().any(|p| p.field.as_deref() == Some("party_programs") && matches!(p.what, Wrong::DsOnly)),
                "{preset_id} must reject lead party_programs as DS-only, got: {:?}",
                bad.problems
            );
        }

        // Per-navi `party.programs` ban also applies to the lead team navi's `party_programs`.
        let mut banned = gate_party.clone();
        let cat = r.category("party.programs").unwrap();
        banned.set_allowed_for(cat, protoman.0, &Item::of(hp_300.0), false);
        let bad = Checked::under(&content, "exe5", &side, &r, &banned);
        assert!(
            bad.problems.iter().any(|p| p.field.as_deref() == Some("party_programs") && matches!(p.what, Wrong::NotAllowed { .. })),
            "expected per-navi ban on lead party_programs, got: {:?}",
            bad.problems
        );
    }

    /// S-111: EXE4 soul patch cards (121..=126 Red Sun, 127..=132 Blue Moon) belong to their version group
    /// without being treated as multi-variant cards, so Masters (`one_per_build`) rejects mixing a Blue Moon
    /// soul patch card with Red Sun souls, Red Sun folder Giga chips, or Red Sun ABD chips, while Masters Mixed
    /// allows it.
    #[test]
    fn exe4_soul_patch_cards_enforce_one_version_per_build() {
        use crate::build::Checked;
        use saito_battle::custom::FolderChip;

        let content = exe4_content();
        let r = Rulesets::of(&content, "exe4").unwrap();
        let builds = Builds::of(&content, "exe4").unwrap();
        let slots = builds.slots.as_ref().unwrap();
        let number_soul = ids::entry(&content, "exe4", "patch_cards", "128-number-soul").unwrap();
        let roll_soul = ids::entry(&content, "exe4", "patch_cards", "121-roll-soul").unwrap();

        // Top-level `version` assigns group membership without turning the card into a variant card.
        assert!(variants_of(&content, Registry::Entry, number_soul.0).is_empty());
        assert!(variants_of(&content, Registry::Entry, roll_soul.0).is_empty());
        assert_eq!(r.group_of(Registry::Entry, &Item::of(roll_soul.0)).map(|g| g.id.as_str()), Some("redsun"));
        assert_eq!(r.group_of(Registry::Entry, &Item::of(number_soul.0)).map(|g| g.id.as_str()), Some("bluemoon"));

        // 1. Red Sun souls + Blue Moon Number Soul patch card -> Mixed under Masters, legal under Masters Mixed.
        let mut with_rs_souls = builds.new_build(&content, "redsun").unwrap();
        slots.put(&content, &mut with_rs_souls, number_soul).unwrap();
        let problems = r.first().problems(&r, &content, &with_rs_souls);
        assert!(
            matches!(&problems[..], [Problem { what: Wrong::Mixed { groups, items }, .. }]
                if groups == &["redsun", "bluemoon"] && items.contains(&(Registry::Entry, Item::of(number_soul.0)))),
            "expected Mixed versions for Red Sun souls + Number Soul card, got: {problems:?}"
        );
        assert!(Checked::under(&content, "exe4", &with_rs_souls, &r, r.preset("masters_mixed").unwrap()).ready());

        // 2. Empty souls + Red Sun Giga chip in folder + Blue Moon Number Soul card -> Mixed under Masters.
        let mut with_rs_giga = builds.new_build(&content, "redsun").unwrap();
        with_rs_giga.set_fact(&content, "souls", &[]).unwrap();
        let blakbarr = ids::chip(&content, "exe4", "blakbarr").unwrap();
        let blakbarr_code = content.defs.chip(blakbarr).record.codes[0];
        let mut folder = with_rs_giga.folder(&content);
        folder.chips[0] = Some(FolderChip::new(blakbarr, blakbarr_code));
        with_rs_giga.set_folder(&content, &folder).unwrap();
        slots.put(&content, &mut with_rs_giga, number_soul).unwrap();
        let problems = r.first().problems(&r, &content, &with_rs_giga);
        assert!(
            matches!(&problems[..], [Problem { what: Wrong::Mixed { groups, items }, .. }]
                if groups == &["redsun", "bluemoon"]
                && items.contains(&(Registry::Chip, Item::of(blakbarr.0)))
                && items.contains(&(Registry::Entry, Item::of(number_soul.0)))),
            "expected Mixed versions for Red Sun Giga + Number Soul card, got: {problems:?}"
        );

        // 3. Empty souls + Red Sun Giga chip in ABD + Blue Moon Number Soul card -> Mixed under Masters.
        let mut with_rs_abd = builds.new_build(&content, "redsun").unwrap();
        with_rs_abd.set_fact(&content, "souls", &[]).unwrap();
        let redsun = ids::chip(&content, "exe4", "redsun").unwrap();
        let place = Fact::Record(vec![
            ("chip", Fact::Value(Value::Def(Registry::Chip, redsun.0))),
            ("pattern", Fact::Value(Value::Int(0))),
            ("zero", Fact::Value(Value::Bool(false))),
        ]);
        with_rs_abd.set_fact(&content, "auto_battle_places", &[place]).unwrap();
        slots.put(&content, &mut with_rs_abd, number_soul).unwrap();
        let problems = r.first().problems(&r, &content, &with_rs_abd);
        assert!(
            matches!(&problems[..], [Problem { what: Wrong::Mixed { groups, items }, .. }]
                if groups == &["redsun", "bluemoon"]
                && items.contains(&(Registry::Chip, Item::of(redsun.0)))
                && items.contains(&(Registry::Entry, Item::of(number_soul.0)))),
            "expected Mixed versions for Red Sun ABD + Number Soul card, got: {problems:?}"
        );

        // 4. Matching Blue Moon build + Blue Moon Number Soul card -> Ready under Masters.
        let mut bm = builds.new_build(&content, "bluemoon").unwrap();
        slots.put(&content, &mut bm, number_soul).unwrap();
        assert!(Checked::under(&content, "exe4", &bm, &r, r.first()).ready());
    }

    /// S-112: EXE6 Masters and Senior (both single-version and mixed) restrict the main navi to MegaMan only,
    /// while Gate / Gate Mixed disallow MegaMan and allow Link Navis.
    #[test]
    fn exe6_masters_and_senior_restrict_main_navi_to_megaman() {
        use crate::build::Checked;

        let content = exe6_content();
        let r = Rulesets::of(&content, "exe6").unwrap();
        let builds = Builds::of(&content, "exe6").unwrap();
        let megaman = ids::navi(&content, "exe6", "megaman").unwrap();
        let chargeman = ids::navi(&content, "exe6", "chargeman").unwrap();
        let spoutman = ids::navi(&content, "exe6", "spoutman").unwrap();
        let protoman = ids::navi(&content, "exe6", "protoman").unwrap();

        let mut charge_side = builds.new_build(&content, "gregar").unwrap();
        builds.set_navi(&content, &mut charge_side, chargeman).unwrap();

        for preset_id in ["masters", "masters_mixed", "senior", "senior_mixed"] {
            let preset = r.preset(preset_id).unwrap();
            assert!(preset.allows("navi", megaman.0), "{preset_id} must allow MegaMan");
            for link in [chargeman, spoutman, protoman] {
                assert!(!preset.allows("navi", link.0), "{preset_id} must disallow non-MegaMan navis");
            }
            let checked = Checked::under(&content, "exe6", &charge_side, &r, preset);
            assert!(
                checked.problems.iter().any(|p| p.field.as_deref() == Some("navi") && matches!(p.what, Wrong::NotAllowed { .. })),
                "{preset_id} must flag ChargeMan build as NotAllowed, got: {:?}",
                checked.problems
            );
        }

        for preset_id in ["gate", "gate_mixed"] {
            let preset = r.preset(preset_id).unwrap();
            assert!(!preset.allows("navi", megaman.0), "{preset_id} must disallow MegaMan");
            assert!(preset.allows("navi", chargeman.0), "{preset_id} must allow ChargeMan");
            assert!(Checked::under(&content, "exe6", &charge_side, &r, preset).ready());
        }
    }

    #[test]
    fn exe3_presets_legality_version_styles_exclusives_mb_tiers_and_foldrbak_once() {
        use crate::build::Checked;
        use saito_battle::content::ChipCode;
        use saito_battle::custom::FolderChip;
        use saito_battle::setup::PaLimit;

        let content = crate::testing::exe3_content();
        let r = Rulesets::of(&content, "exe3").unwrap();
        let builds = Builds::of(&content, "exe3").unwrap();

        // 1. All 4 presets exist in order, all single-version.
        let ids_in_order: Vec<&str> = r.presets.iter().filter_map(|p| match &p.name { Name::Preset(id) => Some(id.as_str()), _ => None }).collect();
        assert_eq!(ids_in_order, ["unrestricted", "foldrbak_once", "official", "jp"]);
        let unrestricted = r.preset("unrestricted").unwrap();
        let foldrbak_once = r.preset("foldrbak_once").unwrap();
        let official = r.preset("official").unwrap();
        let jp = r.preset("jp").unwrap();
        assert!(unrestricted.one_per_build && !unrestricted.foldrbak_once && unrestricted.pa_limit == PaLimit::Default);
        assert!(foldrbak_once.one_per_build && foldrbak_once.foldrbak_once && foldrbak_once.pa_limit == PaLimit::Default);
        assert!(official.one_per_build && official.foldrbak_once && official.pa_limit == PaLimit::OnceTotal);
        assert!(jp.one_per_build && jp.foldrbak_once && jp.pa_limit == PaLimit::OnceEach);
        assert_eq!(jp.limits.mb_tier_copies, [None, None, Some(3), Some(2), Some(1)]);

        // 2. Unobtainable legality: chip codes & NaviCust colors rejected, while Punk/BassGS/V5/Panic normal codes pass.
        let chip = |name: &str| ids::chip(&content, "exe3", name).unwrap();
        let code = |ch: char| ChipCode::from_letter(ch).unwrap();
        for (name, bad_code) in [
            ("bub-v", '*'), ("bublside", '*'), ("heat-v", '*'), ("heatside", '*'),
            ("zapring1", '*'), ("yo-yo1", '*'), ("metagel1", '*'), ("panic", '*'),
            ("mettaur", 'E'), ("mettaur", 'M'), ("mettaur", 'O'),
            ("bunny", 'A'), ("bunny", 'I'), ("bunny", 'L'),
            ("spikey", 'A'), ("spikey", 'R'), ("spikey", 'U'),
            ("swordy", 'D'), ("swordy", 'I'), ("swordy", 'O'),
            ("jelly", 'J'), ("jelly", 'L'), ("jelly", 'R'),
            ("mushy", 'M'), ("mushy", 'S'), ("mushy", 'Y'),
            ("momogra", 'M'), ("momogra", 'O'), ("momogra", 'U'),
            ("killreye", 'I'), ("killreye", 'L'), ("killreye", 'R'),
            ("scuttlst", 'D'), ("scuttlst", 'E'), ("scuttlst", 'R'),
            ("sandstge", '*'), ("metlstge", '*'),
        ] {
            assert!(!r.legality.chip_code_allowed(chip(name), code(bad_code), false), "{name} {bad_code} must be unobtainable");
        }
        assert!(r.legality.chip_code_allowed(chip("panic"), code('A'), false));
        assert!(r.legality.chip_code_allowed(chip("punk"), code('P'), false));
        assert!(r.legality.chip_code_allowed(chip("bassgs"), code('X'), false));
        assert!(r.legality.chip_code_allowed(chip("plantmnv5"), code('P'), false));

        let hp500 = ids::entry(&content, "exe3", "navicust_programs", "hp-500").unwrap();
        let reg5 = ids::entry(&content, "exe3", "navicust_programs", "reg-5").unwrap();
        assert!(!r.legality.navicust_color_allowed(hp500, "white", false));
        assert!(!r.legality.navicust_color_allowed(hp500, "pink", false));
        assert!(r.legality.navicust_color_allowed(hp500, "yellow", false));
        assert!(!r.legality.navicust_color_allowed(reg5, "pink", false));
        assert!(r.legality.navicust_color_allowed(reg5, "white", false));

        let mut unobt = builds.new_build(&content, "white").unwrap();
        let mut f = unobt.folder(&content);
        f.chips[0] = Some(FolderChip::new(chip("bub-v"), code('*')));
        unobt.set_folder(&content, &f).unwrap();
        assert!(Checked::under(&content, "exe3", &unobt, &r, unrestricted).problems.iter().any(|p| p.what == Wrong::Unobtainable));

        // Legal build with Punk + BassGS + Panic A + EX code passes Unrestricted & Official.
        let mut legal = builds.new_build(&content, "white").unwrap();
        let mut f = legal.folder(&content);
        f.chips[0] = Some(FolderChip::new(chip("punk"), code('P')));
        f.chips[1] = Some(FolderChip::new(chip("bassgs"), code('X')));
        f.chips[2] = Some(FolderChip::new(chip("panic"), code('A')));
        legal.set_folder(&content, &f).unwrap();
        assert!(Checked::under(&content, "exe3", &legal, &r, unrestricted).ready());
        assert!(Checked::under(&content, "exe3", &legal, &r, official).ready());
        assert!(Checked::under(&content, "exe3", &legal, &r, jp).ready(), "Panic A is allowed in JP rules");

        // 3. Single-version enforces Ground (White) vs Blue Gigas and Shadow (Blue) vs White Gigas.
        let mut mixed_style = builds.new_build(&content, "white").unwrap();
        builds.take_preset(&content, &mut mixed_style, "style_type", "ground").unwrap();
        let mut f = mixed_style.folder(&content);
        f.chips[0] = Some(FolderChip::new(chip("foldrbak"), code('*')));
        mixed_style.set_folder(&content, &f).unwrap();
        let probs = Checked::under(&content, "exe3", &mixed_style, &r, unrestricted).problems;
        assert!(probs.iter().any(|p| matches!(&p.what, Wrong::Mixed { groups, .. } if groups == &["white", "blue"])), "{probs:?}");

        builds.take_preset(&content, &mut mixed_style, "style_type", "shadow").unwrap();
        assert!(Checked::under(&content, "exe3", &mixed_style, &r, unrestricted).ready());

        // 4. JP rules: Rook banned, HubBatc + BugStop mutually exclusive, Navi V1-V5 mutually exclusive, Bass Gigas unrestricted.
        let mut with_rook = builds.new_build(&content, "white").unwrap();
        let mut f = with_rook.folder(&content);
        f.chips[0] = Some(FolderChip::new(chip("rook"), code('*')));
        with_rook.set_folder(&content, &f).unwrap();
        assert!(Checked::under(&content, "exe3", &with_rook, &r, jp).problems.iter().any(|p| matches!(p.what, Wrong::NotAllowed { .. })));

        let mut nav_dup = builds.new_build(&content, "white").unwrap();
        let mut f = nav_dup.folder(&content);
        f.chips[0] = Some(FolderChip::new(chip("plantman"), code('P')));
        f.chips[1] = Some(FolderChip::new(chip("plantmnv4"), code('P')));
        nav_dup.set_folder(&content, &f).unwrap();
        let checked_nav = Checked::under(&content, "exe3", &nav_dup, &r, jp);
        assert!(checked_nav.problems.iter().any(|p| p.field.as_deref() == Some("folder") && matches!(p.what, Wrong::Exclusive { .. })), "{:?}", checked_nav.problems);
        // Folder editor view refuses adding PlantMnV2 when PlantMan is already in folder.
        let mut one_plant = builds.new_build(&content, "white").unwrap();
        let mut f = one_plant.folder(&content);
        f.chips[0] = Some(FolderChip::new(chip("plantman"), code('P')));
        one_plant.set_folder(&content, &f).unwrap();
        let mut checked_one = Checked::under(&content, "exe3", &one_plant, &r, jp);
        assert!(checked_one.ready());
        // Folder editor checks an open slot (29 chips) when offering replacements.
        let mut offered_folder = one_plant.folder(&content);
        offered_folder.chips[29] = None;
        let view = checked_one.folder_view(&content, &offered_folder).unwrap();
        assert!(matches!(view.refusal(chip("plantmnv2")), Some(Wrong::Exclusive { .. })), "{:?}", view.refusal(chip("plantmnv2")));
        assert_eq!(view.refusal(chip("flashman")), None);

        // HubBatc + BugStop mutually exclusive in JP NaviCust (using compressed shapes so placement is valid on 5x5).
        let hubbatc = ids::entry(&content, "exe3", "navicust_programs", "hubbatc").unwrap();
        let bugstop = ids::entry(&content, "exe3", "navicust_programs", "bugstop").unwrap();
        let place_nc = |prog: EntryHandle, color: &'static str, x: i64, y: i64, rot: i64, comp: bool| {
            Fact::Record(vec![
                ("program", Fact::Value(Value::Def(Registry::Entry, prog.0))),
                ("color", Fact::Name(color)),
                ("x", Fact::Value(Value::Int(x))),
                ("y", Fact::Value(Value::Int(y))),
                ("rotation", Fact::Value(Value::Int(rot))),
                ("compressed", Fact::Value(Value::Bool(comp))),
            ])
        };
        let mut hub_bug = builds.new_build(&content, "white").unwrap();
        hub_bug.set_fact(&content, "navicust_programs", &[
            place_nc(hubbatc, "orange", 3, 3, 0, true),
            place_nc(bugstop, "white", 1, 3, 0, true),
        ]).unwrap();
        assert!(
            Checked::under(&content, "exe3", &hub_bug, &r, jp)
                .problems
                .iter()
                .any(|p| p.field.as_deref() == Some("navicust_programs") && matches!(p.what, Wrong::Exclusive { .. })),
            "JP must reject HubBatc + BugStop together"
        );

        // Bass + BassGS with GigFldr1 EX code: NOT restricted by JP Navi family rule!
        let mut bass_duo = builds.new_build(&content, "white").unwrap();
        let gigfldr1_ex = ids::entry(&content, "exe3", "navicust_ex_codes", "gigfldr1").unwrap();
        bass_duo.set_fact(&content, "navicust_ex_code", &[Fact::Value(Value::Def(Registry::Entry, gigfldr1_ex.0))]).unwrap();
        let mut f = bass_duo.folder(&content);
        f.chips[0] = Some(FolderChip::new(chip("bass"), code('X')));
        f.chips[1] = Some(FolderChip::new(chip("bassgs"), code('X')));
        bass_duo.set_folder(&content, &f).unwrap();
        assert!(Checked::under(&content, "exe3", &bass_duo, &r, jp).ready(), "Bass Gigas must remain unrestricted in JP rules");

        // 5. JP Standard chip MB-tier copy limits: 0-29MB: 4, 30-39MB: 3, 40-49MB: 2, 50MB+: 1; Mega stays 1 even at 10MB.
        let mut mb_side = builds.new_build(&content, "white").unwrap();
        let mut f = mb_side.folder(&content);
        // cannon is 8MB (<=29MB -> 4 ok), bublside is 30MB (3 ok, 4 bad), antidmg is 45MB (2 ok, 3 bad), varswrd is 68MB (1 ok, 2 bad).
        for i in 0..4 { f.chips[i] = Some(FolderChip::new(chip("bublside"), code('B'))); }
        mb_side.set_folder(&content, &f).unwrap();
        assert!(Checked::under(&content, "exe3", &mb_side, &r, unrestricted).ready());
        assert!(Checked::under(&content, "exe3", &mb_side, &r, jp).problems.iter().any(|p| matches!(p.what, Wrong::Copies { chip: c, count } if c == chip("bublside") && count.limit == 3)));

        let mut f = builds.new_build(&content, "white").unwrap().folder(&content);
        for i in 0..3 { f.chips[i] = Some(FolderChip::new(chip("antidmg"), code('C'))); }
        mb_side.set_folder(&content, &f).unwrap();
        assert!(Checked::under(&content, "exe3", &mb_side, &r, jp).problems.iter().any(|p| matches!(p.what, Wrong::Copies { chip: c, count } if c == chip("antidmg") && count.limit == 2)));

        let mut f = builds.new_build(&content, "white").unwrap().folder(&content);
        for i in 0..2 { f.chips[i] = Some(FolderChip::new(chip("varswrd"), code('B'))); }
        mb_side.set_folder(&content, &f).unwrap();
        assert!(Checked::under(&content, "exe3", &mb_side, &r, jp).problems.iter().any(|p| matches!(p.what, Wrong::Copies { chip: c, count } if c == chip("varswrd") && count.limit == 1)));

        let mut f = builds.new_build(&content, "white").unwrap().folder(&content);
        for i in 0..2 { f.chips[i] = Some(FolderChip::new(chip("fullcust"), code('*'))); }
        mb_side.set_folder(&content, &f).unwrap();
        assert!(Checked::under(&content, "exe3", &mb_side, &r, jp).problems.iter().any(|p| matches!(p.what, Wrong::Copies { chip: c, count } if c == chip("fullcust") && count.limit == 1)));
    }
}
