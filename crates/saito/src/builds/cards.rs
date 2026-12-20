//! An entry's effects as its game's card screen lists them (a patch card's
//! `effects`): each effect record's line from the strings' text table
//! `patch_card_effects`, keyed by the record's `kind` and the name of its
//! one choice where it has one (a string field's value, or a definition's
//! id: `body.fire`, `charged_shot.patch-cards/airman/charge`), its numbers
//! put in by their field names (`HP+{amount}`, `{pair.slot}` a field of a
//! table it holds); whether the card shows it as a bug is the record's
//! `bug`, and the group the screen lists it in its `group` (the groups'
//! names are the text table `patch_card_groups`). An effect that holds
//! effects of its own (a table with an `effects` list: EXE4's two-part
//! card's half) has its line and then theirs. An effect without a line is
//! one the screen doesn't show, and isn't shown here either. An effect that
//! says its `version` (a card each version's ROM gives effects of its own:
//! the Bass-Cross MegaMan cards) is that variant's alone, shown for the card
//! of that variant and not the other (docs/design/versions.md §2.1). Read by
//! the data's names alone, as a tool reads any collection's entries.

use crate::games::Names;
use saito_battle::Content;
use saito_content_api::{Data, DataKey, EntryHandle, Registry};
use saito_match::Side;
use saito_match::build::Builds;
use saito_match::facts::Stated;

/// The strings' text table of the lines.
pub const TABLE: &str = "patch_card_effects";
/// The strings' text table of the groups' names, by the effects' `group`.
pub const GROUPS: &str = "patch_card_groups";
/// The entries' data field that lists their effects.
pub const FIELD: &str = "effects";
/// The effects' field that names the one variant (a version) whose card has the effect.
pub const VERSION: &str = "version";

/// A card as a build holds it: the card, and its variant where it has them (a version's id).
pub type Card = (EntryHandle, Option<String>);

/// The cards `side`'s list `field` holds, in its order, each with its variant; in a game whose cards go in slots
/// (EXE4's: `Builds::slots`), what each slot holds, by the slot's number. The Patch cards tab's list and the build
/// overview's line.
pub fn held(builds: &Builds, content: &Content, side: &Side, field: &str) -> Vec<Option<Card>> {
    if let Some(slots) = builds.slots.as_ref().filter(|s| s.field == field) {
        return slots.held(content, side).into_iter().map(|h| h.map(|h| (h, None))).collect();
    }
    let variant = |i: &Stated| match i {
        Stated::Record(fields) => fields.iter().find(|(n, _)| n == saito_match::ruleset::VARIANT).and_then(|(_, v)| if let Stated::Variant(v) = v { v.clone() } else { None }),
        _ => None,
    };
    match side.facts.get(content, field) {
        Some(Stated::List(items)) => items.iter().filter_map(|i| i.defs().first().map(|&h| Some((EntryHandle(h), variant(i))))).collect(),
        _ => Vec::new(),
    }
}

/// Group name for stat/parameter card effects (matches EXE5/EXE6 `patch_card_groups` key).
pub const GROUP_PARAMETER: &str = "parameter";
/// Group name for ability & bug card effects (matches EXE5/EXE6 `patch_card_groups` key).
pub const GROUP_ABILITY: &str = "ability";

/// Whether a patch card effect `kind` belongs to the Parameter column (`参数`), matching the original
/// GBA Mod Card screen split (`0x08141384` in EXE6, `0x081374A8` in EXE5) and extending cleanly to EXE4 (`S-153`).
pub fn is_parameter_kind(kind: &str) -> bool {
    matches!(
        kind,
        "hp" | "hp_add"
            | "hp_sub"
            | "hp_percent_add"
            | "hp_percent_sub"
            | "body"
            | "buster_attack"
            | "attack_add"
            | "attack_sub"
            | "attack_times"
            | "rapid_add"
            | "rapid_sub"
            | "charge_add"
            | "charge_sub"
            | "custom"
            | "custom_add"
            | "custom_sub"
            | "custom_down"
            | "mega_folder"
            | "mega_add"
            | "mega_sub"
            | "giga_folder"
            | "giga_add"
            | "giga_sub"
            | "soul_time_add"
            | "soul_time_sub"
    )
}

/// One effect as a line: its text, whether the card shows it as a bug,
/// the group the card screen lists it in, optional `(bug_key, level)` for EXE3/EXE4 bug annotations,
/// optional `chip_recovery` amount for EXE5/EXE6 chip recovery annotations (`S-318`),
/// and optional `(blanks, charged)` counts (out of 16) for EXE5/EXE6 buster blank annotations (`S-395`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub bug: bool,
    pub group: Option<String>,
    pub bug_info: Option<(String, u32)>,
    pub chip_recovery: Option<u32>,
    pub buster_blanks: Option<(u32, u32)>,
}

/// Split a card's lines into two columns matching original Mod Cards:
/// `(parameters, abilities_and_bugs)` (`S-153`).
pub fn split_groups(lines: &[Line]) -> (Vec<&Line>, Vec<&Line>) {
    let mut params = Vec::new();
    let mut abilities = Vec::new();
    for l in lines {
        if l.group.as_deref() == Some(GROUP_PARAMETER) {
            params.push(l);
        } else {
            abilities.push(l);
        }
    }
    (params, abilities)
}

/// Filterable parameter and ability categories for the patch card library (`S-172`).
/// Each tag matches both positive gains and negative reductions / bug variants of that trait.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FilterTag {
    // Parameters
    Hp,
    Attack,
    Rapid,
    Charge,
    Custom,
    Mega,
    Giga,
    Body,
    SoulTime,
    // Abilities & weapons
    BLeft,
    ChargeShot,
    BButton,
    SuperArmor,
    StatusGuard,
    FloatShoes,
    AirShoes,
    Undershirt,
    FirstBarrier,
    ChipRecovery,
    Gauge,
    Support,
    PanelTrail,
    ChipShuffle,
    Soul,
    AllGuard,
    FullSynchro,
    BugStop,
    HasBug,
}

impl FilterTag {
    /// All filter tags in canonical UI display order (Parameters first, then Abilities).
    pub const ALL: &'static [FilterTag] = &[
        Self::Hp,
        Self::Attack,
        Self::Rapid,
        Self::Charge,
        Self::Custom,
        Self::Mega,
        Self::Giga,
        Self::Body,
        Self::SoulTime,
        Self::BLeft,
        Self::ChargeShot,
        Self::BButton,
        Self::SuperArmor,
        Self::StatusGuard,
        Self::FloatShoes,
        Self::AirShoes,
        Self::Undershirt,
        Self::FirstBarrier,
        Self::ChipRecovery,
        Self::Gauge,
        Self::Support,
        Self::PanelTrail,
        Self::ChipShuffle,
        Self::Soul,
        Self::AllGuard,
        Self::FullSynchro,
        Self::BugStop,
        Self::HasBug,
    ];

    /// Whether this filter tag belongs to the Parameter group (versus Ability/Weapon group).
    pub const fn is_parameter(self) -> bool {
        matches!(
            self,
            Self::Hp
                | Self::Attack
                | Self::Rapid
                | Self::Charge
                | Self::Custom
                | Self::Mega
                | Self::Giga
                | Self::Body
                | Self::SoulTime
        )
    }

    /// Stable string key passed to `PatchCardsView.filter-label(key)` for localized display.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Hp => "hp",
            Self::Attack => "attack",
            Self::Rapid => "rapid",
            Self::Charge => "charge",
            Self::Custom => "custom",
            Self::Mega => "mega",
            Self::Giga => "giga",
            Self::Body => "body",
            Self::SoulTime => "soul_time",
            Self::BLeft => "b_left",
            Self::ChargeShot => "charge_shot",
            Self::BButton => "b_button",
            Self::SuperArmor => "super_armor",
            Self::StatusGuard => "status_guard",
            Self::FloatShoes => "float_shoes",
            Self::AirShoes => "air_shoes",
            Self::Undershirt => "undershirt",
            Self::FirstBarrier => "first_barrier",
            Self::ChipRecovery => "chip_recovery",
            Self::Gauge => "gauge",
            Self::Support => "support",
            Self::PanelTrail => "panel_trail",
            Self::ChipShuffle => "chip_shuffle",
            Self::Soul => "soul",
            Self::AllGuard => "all_guard",
            Self::FullSynchro => "full_synchro",
            Self::BugStop => "bug_stop",
            Self::HasBug => "has_bug",
        }
    }
}

/// Extract all matching [`FilterTag`]s from a single effect record `r` into `out`.
fn collect_effect_tags(r: &Data, out: &mut Vec<FilterTag>) {
    let kind = match r.field("kind") {
        Data::Str(k) => k.as_str(),
        _ => return,
    };
    let tag = match kind {
        "hp" | "hp_add" | "hp_sub" | "hp_percent_add" | "hp_percent_sub" => Some(FilterTag::Hp),
        "buster_attack" | "attack_add" | "attack_sub" | "attack_times" => Some(FilterTag::Attack),
        "rapid_add" | "rapid_sub" => Some(FilterTag::Rapid),
        "charge_add" | "charge_sub" => Some(FilterTag::Charge),
        "custom" | "custom_add" | "custom_sub" | "custom_down" => Some(FilterTag::Custom),
        "mega_folder" | "mega_add" | "mega_sub" => Some(FilterTag::Mega),
        "giga_folder" | "giga_add" | "giga_sub" => Some(FilterTag::Giga),
        "body" => Some(FilterTag::Body),
        "soul_time_add" | "soul_time_sub" => Some(FilterTag::SoulTime),
        "back_special" | "b_left" => Some(FilterTag::BLeft),
        "charged_shot" | "charge_shot_kind" => Some(FilterTag::ChargeShot),
        "b_button" | "buster_shot" => Some(FilterTag::BButton),
        "super_armor" => Some(FilterTag::SuperArmor),
        "status_guard" => Some(FilterTag::StatusGuard),
        "float_shoes" => Some(FilterTag::FloatShoes),
        "air_shoes" => Some(FilterTag::AirShoes),
        "undershirt" => Some(FilterTag::Undershirt),
        "first_barrier" | "aura" => Some(FilterTag::FirstBarrier),
        "chip_recovery" => Some(FilterTag::ChipRecovery),
        "gauge" => Some(FilterTag::Gauge),
        "rush" | "beat" | "tango" | "all_supports" => Some(FilterTag::Support),
        "panel_trail" => Some(FilterTag::PanelTrail),
        "chip_shuffle" => Some(FilterTag::ChipShuffle),
        "soul" => Some(FilterTag::Soul),
        "all_guard" => Some(FilterTag::AllGuard),
        "full_synchro" => Some(FilterTag::FullSynchro),
        "bug_stopper" | "clear_bug" => Some(FilterTag::BugStop),
        "bug"
        | "step_bug"
        | "buster_blanks"
        | "charge_blanks"
        | "hit_status"
        | "custom_damage"
        | "emotion_bug"
        | "hp_drain"
        | "custom_hp_drain"
        | "status_bug" => Some(FilterTag::HasBug),
        _ => None,
    };
    if let Some(t) = tag {
        out.push(t);
    }
    if matches!(r.field("bug"), Data::Bool(true)) && kind != "clear_bug" {
        out.push(FilterTag::HasBug);
    }
    if let Data::Map(fields) = r {
        for (_, v) in fields {
            if let Data::List(inner) = v.field(FIELD) {
                for sub in inner {
                    collect_effect_tags(sub, out);
                }
            }
        }
    }
}

/// All sorted, deduplicated [`FilterTag`]s present on patch card `h` (for variant `version`) (`S-172`).
pub fn filter_tags(content: &Content, h: EntryHandle, version: Option<&str>) -> Vec<FilterTag> {
    let Some(d) = content.defs.definitions.get(Registry::Entry, &content.defs.entry(h).key) else {
        return Vec::new();
    };
    let Data::List(effects) = d.spec.field(FIELD) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in effects.iter().filter(|e| of_version(e, version)) {
        collect_effect_tags(e, &mut out);
    }
    out.sort();
    out.dedup();
    out
}

/// Whether a card's tags satisfy all checked `active` filters (empty `active` matches everything).
pub fn matches_filters(card_tags: &[FilterTag], active: &[FilterTag]) -> bool {
    active.iter().all(|wanted| card_tags.contains(wanted))
}

/// Normalize a patch card search query for alias comparison: fullwidth ASCII -> halfwidth,
/// circled button glyphs -> ASCII, lowercased, trimmed.
fn normalize_alias_query(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.trim().chars() {
        let mapped = match c {
            '\u{3000}' => ' ',
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            'Ⓐ' => 'a',
            'Ⓑ' => 'b',
            'Ⓛ' => 'l',
            'Ⓡ' => 'r',
            _ => c,
        };
        for lc in mapped.to_lowercase() {
            out.push(lc);
        }
    }
    out
}

/// Map special patch card ability search aliases to canonical [`FilterTag`]s (`S-319`).
/// Matches case-insensitively and ignores spaces/`+` so `"b←"`, `"B←"`, `"b+←"`, `"b左"`,
/// `"B左"`, `"蓄力"`, `"空气鞋"`, `"浮游鞋"`, `"状防"`, `"超甲"`, and legacy filter names all work.
pub fn search_alias_tags(raw_query: &str) -> Vec<FilterTag> {
    let compact: String = normalize_alias_query(raw_query)
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '+')
        .collect();
    let tag = match compact.as_str() {
        "蓄力" | "b集气" | "集气射击" => Some(FilterTag::ChargeShot),
        "空气鞋" | "空中鞋" | "飞行鞋" => Some(FilterTag::AirShoes),
        "浮游鞋" | "浮空鞋" | "漂浮鞋" => Some(FilterTag::FloatShoes),
        "b←" | "b左" => Some(FilterTag::BLeft),
        "状防" | "状态防御" | "状态异常防护" => Some(FilterTag::StatusGuard),
        "超甲" | "超级装甲" | "超级盔甲" => Some(FilterTag::SuperArmor),
        "保命衣" | "紧身衣" => Some(FilterTag::Undershirt),
        "开局护盾" | "开局防护罩" | "初始防护罩" | "开场防护罩" => Some(FilterTag::FirstBarrier),
        "芯片洗牌" | "随机切换" => Some(FilterTag::ChipShuffle),
        "芯片回复" => Some(FilterTag::ChipRecovery),
        "b按键" | "b键" => Some(FilterTag::BButton),
        "bug停止" | "bug停止器" => Some(FilterTag::BugStop),
        "全防御" | "全部防御" => Some(FilterTag::AllGuard),
        "计量槽" | "量表" => Some(FilterTag::Gauge),
        _ => None,
    };
    tag.into_iter().collect()
}

/// Expand compound search queries that embed an ability alias (e.g. `"蓄力龙卷风"`, `"b←盾"`, `"b左替身"`)
/// into canonical in-game effect terms (`S-319`).
pub fn expand_search_aliases(raw_query: &str) -> Vec<String> {
    const REWRITES: &[(&str, &[&str])] = &[
        ("蓄力", &["b集气", "集气射击"]),
        ("空气鞋", &["飞行鞋"]),
        ("空中鞋", &["飞行鞋"]),
        ("浮游鞋", &["漂浮鞋"]),
        ("浮空鞋", &["漂浮鞋"]),
        ("b+左", &["b+←"]),
        ("b左", &["b+←"]),
        ("b←", &["b+←"]),
        ("状防", &["状态异常防护"]),
        ("状态防御", &["状态异常防护"]),
        ("超甲", &["超级装甲"]),
        ("超级盔甲", &["超级装甲"]),
        ("保命衣", &["紧身衣"]),
        ("开局护盾", &["初始防护罩", "开场防护罩"]),
        ("开局防护罩", &["初始防护罩", "开场防护罩"]),
        ("芯片洗牌", &["随机切换"]),
    ];
    let norm: String = normalize_alias_query(raw_query)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if norm.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for &(alias, targets) in REWRITES {
        if norm.contains(alias) {
            for &target in targets {
                let replaced = norm.replace(alias, target);
                if replaced != norm && !out.contains(&replaced) {
                    out.push(replaced);
                }
            }
        }
    }
    out
}

/// Format a card line for display, appending parenthetical concrete bug behavior for EXE3/EXE4 bug effects
/// (`S-154`), recovery amount for EXE5/EXE6 chip recovery effects (`S-318`), and blank/crit odds for EXE5/EXE6
/// buster blank effects (`S-395`).
pub fn display_text(line: &Line, game: &str, lang: &str) -> String {
    if let Some((key, level)) = &line.bug_info {
        let note = crate::lang::bug_description(game, key, *level, lang);
        return crate::lang::format_bug_with_note(&line.text, note, lang);
    }
    if let Some((blanks, charged)) = line.buster_blanks {
        let base = format!("{} {blanks}/16", line.text);
        let note = crate::lang::buster_crit_note(charged, lang);
        return crate::lang::format_bug_with_note(&base, Some(&note), lang);
    }
    if let Some(amount) = line.chip_recovery {
        return crate::lang::format_parens(&line.text, &amount.to_string(), lang);
    }
    line.text.clone()
}

/// What puts a value a line names into it as the screen shows it, by the
/// name's path (`{pair.card}`, a definition's id: its number; `{pair.slot}`:
/// the slot's name); none, and a number is put as it is, anything else
/// keeps the name.
pub type Named<'a> = &'a dyn Fn(&str, &Data) -> Option<String>;

/// The lines of entry `h`'s effects as its variant `version` has them (those
/// of no variant's and of its: [`of_version`]), in its order, or none when
/// its data list no effects (an entry of another kind of collection).
pub fn lines(names: &Names, h: EntryHandle, version: Option<&str>, named: Named) -> Option<Vec<Line>> {
    let c = names.content;
    let d = c.defs.definitions.get(Registry::Entry, &c.defs.entry(h).key)?;
    let Data::List(effects) = d.spec.field(FIELD) else { return None };
    let effects: Vec<Data> = effects.iter().filter(|e| of_version(e, version)).cloned().collect();
    let mut out = Vec::new();
    of_effects(&effects, &|key| names.text(TABLE, key), named, &mut out);
    Some(out)
}

/// Whether effect record `r` is one the card's variant `version` has: it
/// names no version, or that one (none: a card of no variant, which has only
/// the effects of none).
pub fn of_version(r: &Data, version: Option<&str>) -> bool {
    match r.field(VERSION) {
        Data::Str(v) => Some(v.as_str()) == version,
        _ => true,
    }
}

/// The lines of `effects` into `out`: each one's, then those of the effects
/// a table of it holds.
fn of_effects(effects: &[Data], text: &dyn Fn(&str) -> Option<String>, named: Named, out: &mut Vec<Line>) {
    for r in effects {
        out.extend(line(r, text, named));
        if let Data::Map(fields) = r {
            for (_, v) in fields {
                if let Data::List(inner) = v.field(FIELD) {
                    of_effects(inner, text, named, out);
                }
            }
        }
    }
}

/// What the names of a card's line are as its screen shows them: a slot by
/// its name (the game's builds data's slots, by the field of an entry's
/// data that names one), a card by its own number (the game's compat
/// tables': `Kit::card_number`).
pub fn named_by<'a>(kit: &'a crate::builds::Kit) -> impl Fn(&str, &Data) -> Option<String> + 'a {
    move |path, value| {
        let last = path.rsplit('.').next().unwrap_or(path);
        match value {
            Data::Int(n) => kit.builds.slots.as_ref().filter(|s| s.slot_field() == last).and_then(|s| s.name(usize::try_from(*n).ok()?)).map(str::to_string),
            Data::Str(id) => kit.card_number(id).map(|n| format!("{n:03}")),
            _ => None,
        }
    }
}

/// A number field of an entry's data (a card's `mb`), if it has one.
pub fn number(names: &Names, h: EntryHandle, field: &str) -> Option<i64> {
    let c = names.content;
    c.defs.definitions.get(Registry::Entry, &c.defs.entry(h).key).and_then(|d| d.spec.field(field).int())
}

/// The lines of entry `h`'s effects (its data's `effects`) as text table `table` words them, each effect's line and
/// those of the effects it holds (a PartyCust program's, by its collection's own table); none where it has no effects.
pub fn lines_in(names: &Names, h: EntryHandle, table: &str, named: Named) -> Option<Vec<Line>> {
    let c = names.content;
    let d = c.defs.definitions.get(Registry::Entry, &c.defs.entry(h).key)?;
    let Data::List(effects) = d.spec.field(FIELD) else { return None };
    let mut out = Vec::new();
    of_effects(effects, &|key| names.text(table, key), named, &mut out);
    Some(out)
}

/// The table's key of effect record `r` (`kind`, or `kind.choice`; its `group` and its `version` are no choice).
pub fn key(r: &Data) -> Option<String> {
    let Data::Map(fields) = r else { return None };
    let Data::Str(kind) = r.field("kind") else { return None };
    let choice = fields.iter().filter(|(k, _)| !matches!(k, DataKey::Str(s) if s == "kind" || s == "group" || s == VERSION)).find_map(|(_, v)| match v {
        Data::Str(s) => Some(s.clone()),
        Data::Ref(_, k) => Some(saito_match::ids::local(k).to_string()),
        _ => None,
    });
    Some(match choice {
        Some(choice) => format!("{kind}.{choice}"),
        None => kind.clone(),
    })
}

/// Effect record `r` as a line, its text from `text` by its key; none
/// without one (an effect the card screen doesn't show).
pub fn line(r: &Data, text: impl Fn(&str) -> Option<String>, named: Named) -> Option<Line> {
    // Some amounts encode a named choice such as a color or a panel type.
    let key = key(r)?;
    let template = r.field("amount").int().and_then(|n| text(&format!("{key}.{n}"))).or_else(|| text(&key))?;
    let kind = match r.field("kind") {
        Data::Str(k) => Some(k.as_str()),
        _ => None,
    };
    let group = match r.field("group") {
        Data::Str(g) => Some(g.clone()),
        _ => kind.map(|k| if is_parameter_kind(k) { GROUP_PARAMETER } else { GROUP_ABILITY }.to_string()),
    };
    let bug_info = if kind == Some("bug") {
        match (r.field("what"), r.field("amount")) {
            (Data::Str(what), Data::Int(amount)) if *amount > 0 => Some((what.clone(), (*amount).min(3) as u32)),
            _ => None,
        }
    } else {
        None
    };
    let chip_recovery = if kind == Some("chip_recovery") {
        match r.field("amount") {
            Data::Int(amount) if *amount >= 0 => Some(*amount as u32),
            _ => None,
        }
    } else {
        None
    };
    let buster_blanks = if kind == Some("buster_blanks") {
        match (r.field("blanks"), r.field("charged")) {
            (Data::Int(blanks), Data::Int(charged)) if *blanks > 0 || *charged > 0 => Some((*blanks as u32, *charged as u32)),
            _ => None,
        }
    } else {
        None
    };
    Some(Line { text: fill(&template, r, named), bug: matches!(r.field("bug"), Data::Bool(true)), group, bug_info, chip_recovery, buster_blanks })
}

/// `template` with each `{name}` what `named` makes of the record's value
/// `name` (`{a.b}`: the value `b` of its table `a`), else the number it is;
/// a name neither has stays as it is.
pub fn fill(template: &str, r: &Data, named: Named) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let Some(j) = after.find('}') else {
            out.push_str(&rest[i..]);
            return out;
        };
        let name = &after[..j];
        let value = name.split('.').fold(r, |d, part| d.field(part));
        match (named(name, value), value) {
            (Some(s), _) => out.push_str(&s),
            (None, Data::Int(n)) => out.push_str(&n.to_string()),
            (None, _) => out.push_str(&rest[i..i + j + 2]),
        }
        rest = &after[j + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exe4_chinese_effects_distinguish_weapons_and_encoded_values() {
        let content = saito_match::testing::exe4_content();
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content"));
        let zh = saito_content::locale::load_for(dir, &["exe4".into()], "zh-Hans").unwrap().unwrap();
        let names = Names { content: &content, strings: Some(&zh) };
        for (id, expected) in [
            ("014-panel-change", "地面转换：金属"),
            ("019-buster-attack-10", "子弹攻击力10"),
            ("024-charge-shot-switch", "集气射击：泡沫散弹"),
            ("040-b-left-ability-activation", "B+←：随机陷阱"),
            ("078-first-life-aura", "开场梦之灵"),
            ("090-megaman-color-change", "洛克人颜色：绿色"),
            ("108-weapon-change", "B键：水枪"),
        ] {
            let h = saito_match::ids::entry(&content, "exe4", "patch_cards", id).unwrap();
            let got = lines(&names, h, None, &|_, _| None).unwrap();
            assert!(got.iter().any(|line| line.text == expected), "{id}: {got:?}");
        }
    }

    fn record(fields: &[(&str, Data)]) -> Data {
        Data::map(fields.iter().map(|(k, v)| (*k, v.clone())))
    }

    /// A record's key is its kind and its one choice; its numbers go into
    /// the line by name, a table's by its path; one the table hasn't isn't
    /// shown.
    #[test]
    fn a_record_finds_its_line() {
        let table = |key: &str| -> Option<String> {
            match key {
                "hp_add" => Some("HP+{amount}".into()),
                "body.fire" => Some("FireBody".into()),
                "air_shoes" => Some("AirShoe".into()),
                "pair" => Some("With {pair.card} in {pair.slot}".into()),
                "all_guard" => Some("All Guard".into()),
                _ => None,
            }
        };
        let none: Named = &|_, _| None;
        let hp = record(&[("kind", Data::Str("hp_add".into())), ("amount", Data::Int(150)), ("group", Data::Str("parameter".into()))]);
        assert_eq!(line(&hp, table, none), Some(Line { text: "HP+150".into(), bug: false, group: Some("parameter".into()), bug_info: None, chip_recovery: None, buster_blanks: None }));
        let body = record(&[("kind", Data::Str("body".into())), ("element", Data::Str("fire".into()))]);
        assert_eq!(key(&body).as_deref(), Some("body.fire"));
        let off = record(&[("kind", Data::Str("air_shoes".into())), ("on", Data::Bool(false)), ("bug", Data::Bool(true))]);
        assert_eq!(line(&off, table, none), Some(Line { text: "AirShoe".into(), bug: true, group: Some("ability".into()), bug_info: None, chip_recovery: None, buster_blanks: None }));
        let hub = record(&[("kind", Data::Str("hub_style".into())), ("amount", Data::Int(1))]);
        assert_eq!(line(&hub, table, none), None);
        assert_eq!(fill("{x} and {amount}%", &hp, none), "{x} and 150%");
        // A two-part card's half: its line names its other half and the slot it must be in, then its own effects'.
        let guard = record(&[("kind", Data::Str("all_guard".into()))]);
        let half = record(&[("card", Data::Str("077-all-guard-2-2".into())), ("slot", Data::Int(3)), ("effects", Data::List(vec![guard]))]);
        let pair = record(&[("kind", Data::Str("pair".into())), ("pair", half)]);
        let named: Named = &|name, v| match (name, v) {
            ("pair.card", Data::Str(s)) => Some(s[..3].to_string()),
            _ => None,
        };
        let mut out = Vec::new();
        of_effects(&[pair], &table, named, &mut out);
        let texts: Vec<&str> = out.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, ["With 077 in 3", "All Guard"]);
    }

    /// A build's cards, as the Patch cards tab lists them and the overview names them: a list's in its order (EXE6's);
    /// in a game whose cards go in slots (EXE4's), by the slots, each card in its own.
    #[test]
    fn a_builds_cards_are_held_in_order() {
        let content = saito_match::testing::exe6_content();
        let builds = Builds::of(&content, "exe6").unwrap();
        let mut side = builds.new_build(&content, "gregar").unwrap();
        let card = |id: &str| saito_match::ids::entry(&content, "exe6", "patch_cards", id).unwrap_or_else(|| panic!("exe6: no {id}"));
        for id in ["bassbx", "airman"] {
            assert!(crate::builds::edit::list(&content, &mut side, "patch_cards", crate::builds::edit::ListEdit::Add(card(id).0)), "exe6: {id} goes in");
        }
        assert_eq!(held(&builds, &content, &side, "patch_cards"), vec![Some((card("bassbx"), None)), Some((card("airman"), None))]);

        let content = saito_match::testing::exe4_content();
        let builds = Builds::of(&content, "exe4").unwrap();
        let mut side = builds.new_build(&content, "redsun").unwrap();
        let slots = builds.slots.clone().unwrap();
        let card = |id: &str| saito_match::ids::entry(&content, "exe4", &slots.field, id).unwrap_or_else(|| panic!("exe4: no {id}"));
        let (later, earlier) = (card("078-first-life-aura"), card("001-max-hp-up"));
        for h in [later, earlier] {
            slots.put(&content, &mut side, h).unwrap();
        }
        let got = held(&builds, &content, &side, &slots.field);
        assert_eq!(got.len(), slots.names.len());
        assert_eq!(got.iter().flatten().map(|c| c.0).collect::<Vec<_>>(), [earlier, later]);
        assert_eq!(got[slots.own(&content, later).unwrap()], Some((later, None)));
    }

    /// EXE4/EXE5/EXE6 patch cards split cleanly into Parameter vs Ability columns, and EXE4 card bugs carry
    /// concrete level descriptions (`S-153`, `S-154`).
    #[test]
    fn cards_split_into_parameters_and_abilities_with_bug_notes() {
        let none: Named = &|_, _| None;
        let exe4 = saito_match::testing::exe4_content();
        let names4 = Names { content: &exe4, strings: None };
        let blind = saito_match::ids::entry(&exe4, "exe4", "patch_cards", "012-buster-patch").unwrap();
        let blind_lines = lines(&names4, blind, None, none).unwrap();
        let (params, abilities) = split_groups(&blind_lines);
        assert!(params.is_empty());
        assert_eq!(abilities.len(), 2);
        assert_eq!(abilities[1].bug, true);
        assert_eq!(abilities[1].bug_info, Some(("move".into(), 2)));
        assert!(display_text(abilities[1], "exe4", "zh-Hans").contains("战斗中强制前进"));
        assert!(display_text(abilities[1], "exe4", "en").contains("Auto-step forward"));

        let hp450 = saito_match::ids::entry(&exe4, "exe4", "patch_cards", "035-max-hp-up").unwrap();
        let hp450_lines = lines(&names4, hp450, None, none).unwrap();
        let (params, abilities) = split_groups(&hp450_lines);
        assert_eq!(params.len(), 1);
        assert!(params[0].text.contains("HP+450"));
        assert!(!abilities.is_empty());
        assert!(abilities.iter().any(|l| l.bug));

        let exe6 = saito_match::testing::exe6_content();
        let names6 = Names { content: &exe6, strings: None };
        let airman = saito_match::ids::entry(&exe6, "exe6", "patch_cards", "airman").unwrap();
        let airman_lines = lines(&names6, airman, None, none).unwrap();
        let (params, abilities) = split_groups(&airman_lines);
        assert_eq!(params.len(), 1);
        assert!(params[0].text.contains("HP+150"));
        assert!(abilities.len() >= 2);
    }

    /// Filter tag extraction covers gains & reductions, respects version variants, recurses into EXE4
    /// paired card effects, and supports multi-select AND matching (`S-172`).
    #[test]
    fn filter_tags_match_parameters_abilities_variants_and_debuffs() {
        let exe6 = saito_match::testing::exe6_content();
        let bass = saito_match::ids::entry(&exe6, "exe6", "patch_cards", "bass-cross-megaman").unwrap();
        let gregar_tags = filter_tags(&exe6, bass, Some("gregar"));
        let falzar_tags = filter_tags(&exe6, bass, Some("falzar"));
        assert!(matches_filters(&gregar_tags, &[FilterTag::Hp, FilterTag::SuperArmor, FilterTag::Mega, FilterTag::ChargeShot, FilterTag::HasBug]));
        assert!(!gregar_tags.contains(&FilterTag::FloatShoes));
        assert!(matches_filters(&falzar_tags, &[FilterTag::Hp, FilterTag::FloatShoes, FilterTag::Mega, FilterTag::ChargeShot, FilterTag::HasBug]));
        assert!(!falzar_tags.contains(&FilterTag::SuperArmor));
        assert!(matches_filters(&gregar_tags, &[]));

        let exe5 = saito_match::testing::exe5_content();
        let bass5 = saito_match::ids::entry(&exe5, "exe5", "patch_cards", "bass-cross-megaman").unwrap();
        let proto_tags = filter_tags(&exe5, bass5, Some("protoman"));
        assert!(matches_filters(&proto_tags, &[FilterTag::Hp, FilterTag::SuperArmor, FilterTag::BButton, FilterTag::ChargeShot]));

        let exe4 = saito_match::testing::exe4_content();
        let pair = saito_match::ids::entry(&exe4, "exe4", "patch_cards", "074-triple-supporter-1-2").unwrap();
        let pair_tags = filter_tags(&exe4, pair, None);
        assert!(pair_tags.contains(&FilterTag::Support));
        assert!(pair_tags.contains(&FilterTag::BugStop));
        assert!(!pair_tags.contains(&FilterTag::HasBug), "clear_bug should not flag HasBug");

        let hp_card = saito_match::ids::entry(&exe4, "exe4", "patch_cards", "035-max-hp-up").unwrap();
        let hp_tags = filter_tags(&exe4, hp_card, None);
        assert!(matches_filters(&hp_tags, &[FilterTag::Hp, FilterTag::HasBug]));
    }

    /// EXE5/EXE6 chip recovery effects annotate their exact recovery amount (`S-318`).
    #[test]
    fn chip_recovery_displays_numeric_amount_across_exe5_and_exe6() {
        let none: Named = &|_, _| None;

        let exe6 = saito_match::testing::exe6_content();
        let names6 = Names { content: &exe6, strings: None };
        let scarcrow = saito_match::ids::entry(&exe6, "exe6", "patch_cards", "scarcrow").unwrap();
        let scarcrow_lines = lines(&names6, scarcrow, None, none).unwrap();
        let recov = scarcrow_lines.iter().find(|l| l.chip_recovery.is_some()).expect("scarcrow chip_recovery");
        assert_eq!(recov.chip_recovery, Some(30));
        assert_eq!(display_text(&Line { text: "芯片回复".into(), ..recov.clone() }, "exe6", "zh-Hans"), "芯片回复（30）");
        assert_eq!(display_text(&Line { text: "チップリカバリー".into(), ..recov.clone() }, "exe6", "ja"), "チップリカバリー（30）");
        assert_eq!(display_text(&Line { text: "Chip Recovery".into(), ..recov.clone() }, "exe6", "en"), "Chip Recovery (30)");

        let mistman = saito_match::ids::entry(&exe6, "exe6", "patch_cards", "mistman").unwrap();
        let mistman_lines = lines(&names6, mistman, None, none).unwrap();
        let mist_recov = mistman_lines.iter().find(|l| l.chip_recovery.is_some()).expect("mistman chip_recovery bug");
        assert!(mist_recov.bug);
        assert_eq!(mist_recov.chip_recovery, Some(0));
        assert_eq!(display_text(&Line { text: "芯片回复".into(), ..mist_recov.clone() }, "exe6", "zh-Hans"), "芯片回复（0）");

        let exe5 = saito_match::testing::exe5_content();
        let names5 = Names { content: &exe5, strings: None };
        let serenade = saito_match::ids::entry(&exe5, "exe5", "patch_cards", "serenade").unwrap();
        let serenade_lines = lines(&names5, serenade, None, none).unwrap();
        let ser_recov = serenade_lines.iter().find(|l| l.chip_recovery.is_some()).expect("serenade chip_recovery");
        assert_eq!(ser_recov.chip_recovery, Some(100));
        assert_eq!(display_text(&Line { text: "芯片回复".into(), ..ser_recov.clone() }, "exe5", "zh-Hans"), "芯片回复（100）");
    }

    /// EXE5/EXE6 buster blank patch card effects display both blank and charged-shot ("crit") odds (`S-395`),
    /// while bug-clearing `(0, 0)` entries remain unannotated.
    #[test]
    fn buster_blanks_displays_blank_and_crit_odds_across_exe5_and_exe6() {
        let none: Named = &|_, _| None;
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content"));

        let exe6 = saito_match::testing::exe6_content();
        let zh6 = saito_content::locale::load_for(dir, &["exe6".into()], "zh-Hans").unwrap().unwrap();
        let names6 = Names { content: &exe6, strings: Some(&zh6) };
        for (id, expected_pair, expected_text, is_bug) in [
            ("knigtman", Some((4, 1)), "空包弹BUG 4/16（暴击率1/16）", true),
            ("slashman", Some((4, 1)), "空包弹BUG 4/16（暴击率1/16）", true),
            ("kendoman", Some((4, 1)), "空包弹BUG 4/16（暴击率1/16）", true),
            ("octon", Some((4, 1)), "空包弹BUG 4/16（暴击率1/16）", true),
            ("scarcrow", Some((4, 2)), "空包弹BUG 4/16（暴击率2/16）", true),
            ("topman", Some((0, 2)), "空包弹BUG 0/16（暴击率2/16）", false),
            ("airman", None, "空包弹BUG", false),
        ] {
            let h = saito_match::ids::entry(&exe6, "exe6", "patch_cards", id).unwrap();
            let got = lines(&names6, h, None, none).unwrap();
            let entry = got.iter().find(|l| l.text == "空包弹BUG").unwrap_or_else(|| panic!("exe6 {id}: missing buster_blanks line"));
            assert_eq!(entry.buster_blanks, expected_pair, "exe6 {id}");
            assert_eq!(entry.bug, is_bug, "exe6 {id}");
            assert_eq!(display_text(entry, "exe6", "zh-Hans"), expected_text, "exe6 {id}");
        }

        let exe5 = saito_match::testing::exe5_content();
        let zh5 = saito_content::locale::load_for(dir, &["exe5".into()], "zh-Hans").unwrap().unwrap();
        let names5 = Names { content: &exe5, strings: Some(&zh5) };
        for (id, expected_pair, expected_text, is_bug) in [
            ("zomon", Some((4, 2)), "空包弹BUG 4/16（暴击率2/16）", true),
            ("appley", Some((1, 2)), "空包弹BUG 1/16（暴击率2/16）", true),
            ("junkman", Some((4, 4)), "空包弹BUG 4/16（暴击率4/16）", true),
            ("volgear", None, "空包弹BUG", false),
        ] {
            let h = saito_match::ids::entry(&exe5, "exe5", "patch_cards", id).unwrap();
            let got = lines(&names5, h, None, none).unwrap();
            let entry = got.iter().find(|l| l.text == "空包弹BUG").unwrap_or_else(|| panic!("exe5 {id}: missing buster_blanks line"));
            assert_eq!(entry.buster_blanks, expected_pair, "exe5 {id}");
            assert_eq!(entry.bug, is_bug, "exe5 {id}");
            assert_eq!(display_text(entry, "exe5", "zh-Hans"), expected_text, "exe5 {id}");
        }

        // Japanese & Korean formatting for KnigtMan.
        let knigt = saito_match::ids::entry(&exe6, "exe6", "patch_cards", "knigtman").unwrap();
        let ja6 = saito_content::locale::load_for(dir, &["exe6".into()], "ja").unwrap().unwrap();
        let names6_ja = Names { content: &exe6, strings: Some(&ja6) };
        let knigt_ja = lines(&names6_ja, knigt, None, none).unwrap().into_iter().find(|l| l.buster_blanks.is_some()).unwrap();
        assert_eq!(display_text(&knigt_ja, "exe6", "ja"), "バスターからうち 4/16（チャージショット1/16）");
        assert_eq!(display_text(&knigt_ja, "exe6", "ko"), "バスターからうち 4/16 (차지 샷 1/16)");
    }

    /// Special ability search aliases map to filter tags and compound effect queries (`S-319`).
    #[test]
    fn patch_card_search_aliases_map_to_expected_abilities() {
        assert_eq!(search_alias_tags("蓄力"), vec![FilterTag::ChargeShot]);
        assert_eq!(search_alias_tags("空气鞋"), vec![FilterTag::AirShoes]);
        assert_eq!(search_alias_tags("浮游鞋"), vec![FilterTag::FloatShoes]);
        assert_eq!(search_alias_tags("b←"), vec![FilterTag::BLeft]);
        assert_eq!(search_alias_tags("B←"), vec![FilterTag::BLeft]);
        assert_eq!(search_alias_tags("b左"), vec![FilterTag::BLeft]);
        assert_eq!(search_alias_tags("B左"), vec![FilterTag::BLeft]);
        assert_eq!(search_alias_tags("B + ←"), vec![FilterTag::BLeft]);
        assert_eq!(search_alias_tags("状防"), vec![FilterTag::StatusGuard]);
        assert_eq!(search_alias_tags("超甲"), vec![FilterTag::SuperArmor]);
        // Legacy filter names still resolve via alias search.
        assert_eq!(search_alias_tags("保命衣"), vec![FilterTag::Undershirt]);
        assert_eq!(search_alias_tags("开局护盾"), vec![FilterTag::FirstBarrier]);

        assert!(expand_search_aliases("蓄力龙卷风").contains(&"b集气龙卷风".to_string()));
        assert!(expand_search_aliases("B左替身").contains(&"b+←替身".to_string()));
        assert!(expand_search_aliases("b←盾").contains(&"b+←盾".to_string()));
    }
}
