//! The build overview's model (docs/design/app-ui.md §6; the UI's `BuildOverview`, build.slint): what a build
//! comes to, as a round starts it, and the whole of what it holds. Every number is the compiled one
//! (`saito_match::build::Checked::overview`: the stats as the NaviCust and the patch cards leave them, with what they
//! added; after the eight, those the game's rules give, by their names in the game's strings), the abilities and the
//! bugs are named by the game's own strings, and the folder's chips have the game's own icons. Each part of the build
//! is read as its editor's tab reads it (the choices' presets as the Navi tab's, the NaviCust's programs as placed,
//! the patch cards' list or slots, the auto battle data's lists, the partners' programs), every item of each: the
//! sheet shows them whole (the user: "when i hold tab to see the builds entire sections are missing like auto battle,
//! partycust specifics, etc.").
//!
//! Any screen shows a build with it: [`sheet`] makes the model of a side, and the screen sets it as the
//! `build` of a `BuildOverview` (docs/app.md §8).

use crate::builds::auto::{self, AutoBattle, Entry};
use crate::builds::words::{Words, kind};
use crate::builds::{Kit, cards, grid};
use crate::games::Names;
use crate::shell::Shell;
use saito_content_api::{Data, EntryHandle, Registry};
use saito_match::build::{self, Bug, Checked, NamedStat, Overview, Source, Stat};
use saito_match::facts;
use saito_match::ruleset::Item;
use saito_match::{Folder, Side};
use saito_ui::{BuildSheet, ChipCell, ChipMark, SheetForm, SheetList, SheetProgram, StatLine};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

/// Format a chip's MB capacity for display (`""` for 0-MB non-folder entries such as Program Advances).
pub(crate) fn chip_mb_text(mb: u8, format_mb: impl FnOnce(i32) -> SharedString) -> SharedString {
    if mb > 0 { format_mb(mb as i32) } else { Default::default() }
}

/// A folder's entry `entry` as a row shows it; `flagged`: the folder's rules have something against it.
pub fn chip_cell(kit: &Kit, names: &Names, say: &saito_ui::BuildWords<'_>, folder: &Folder, entry: usize, flagged: bool, hd: bool) -> ChipCell {
    let Some(chip) = folder.chips.get(entry).copied().flatten() else { return ChipCell { flagged, ..Default::default() } };
    let record = kit.content().chip(chip.id);
    ChipCell {
        there: true,
        icon: kit.pictures.icon(chip.id),
        name: names.chip(chip.id).into(),
        kind: kind(record.class),
        mark: match build::mark(folder, entry) {
            Some(build::Mark::Regular) => ChipMark::Regular,
            Some(build::Mark::Tag1) => ChipMark::Tag1,
            Some(build::Mark::Tag2) => ChipMark::Tag2,
            None => ChipMark::None,
        },
        element: kit.pictures.chip_element(chip.id, hd),
        code: kit.chip_code_text(chip.code),
        megabytes: chip_mb_text(record.mb, |n| say.invoke_megabytes(n)),
        flagged,
        // (The editor marks a version's own chips: the overview doesn't.)
        version: Default::default(),
        ..Default::default()
    }
}

/// The line of effect `index` of entry `entry` (a patch card's, as its game's card screen lists it); none: the
/// screen shows no line for it. An effect that holds effects of its own (a two-part card's half: what it does with
/// its other half in) is what they do, their lines listed by the language's own separator.
fn effect_line(words: &Words, entry: EntryHandle, index: usize) -> Option<String> {
    let (kit, names) = (words.kit, words.names);
    let c = names.content;
    let d = c.defs.definitions.get(Registry::Entry, &c.defs.entry(entry).key)?;
    let Data::List(effects) = d.spec.field(cards::FIELD) else { return None };
    let effect = effects.get(index)?;
    let named = cards::named_by(kit);
    let text = |key: &str| names.text(cards::TABLE, key);
    let inner: Vec<String> = match effect {
        Data::Map(fields) => fields.iter().filter_map(|(_, v)| if let Data::List(e) = v.field(cards::FIELD) { Some(e) } else { None }).flatten().filter_map(|e| cards::line(e, text, &named)).map(|l| cards::display_text(&l, &kit.game, words.i18n.code)).collect(),
        _ => Vec::new(),
    };
    if !inner.is_empty() {
        return Some(words.i18n.list(&inner));
    }
    cards::line(effect, text, &named).map(|l| cards::display_text(&l, &kit.game, words.i18n.code))
}

/// Things a line lists, for the UI to put one after the other by the language's own separator (`I18n.join`: the user,
/// "you should also join items by locale-aware separator in the ui").
pub fn items<S: Into<SharedString>>(list: impl IntoIterator<Item = S>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(list.into_iter().map(Into::into).collect::<Vec<_>>()))
}

/// Whether a NaviCust program effect record represents a distinct non-stat battle ability (`S-322`).
fn is_ability_effect(effect: &Data) -> bool {
    let Data::Str(kind) = effect.field("kind") else {
        return false;
    };
    !matches!(
        kind.as_str(),
        "hp" | "attack"
            | "rapid"
            | "charge"
            | "attack_max"
            | "rapid_max"
            | "charge_max"
            | "custom"
            | "mega_folder"
            | "giga_folder"
            | "reg_up"
            | "weapon_level"
            | "soul_time"
            | "outside"
    )
}

/// Expand a multi-ability NaviCust program (such as `bodypack` in EXE4/5/6 or `hubbatc` in EXE3/4/5)
/// into the localized names of its constituent abilities (`S-322`), returning `None` for single-ability entries.
fn expand_entry_abilities(names: &Names, entry: EntryHandle) -> Option<Vec<String>> {
    let c = names.content;
    let entry_def = c.defs.entry(entry);
    let def = c.defs.definitions.get(Registry::Entry, &entry_def.key)?;
    let Data::List(effects) = def.spec.field(cards::FIELD) else {
        return None;
    };
    let ability_effects: Vec<&Data> = effects.iter().filter(|e| is_ability_effect(e)).collect();
    if ability_effects.len() < 2 {
        return None;
    }
    let siblings = saito_match::ids::all_of(c, Registry::Entry, Some(&entry_def.collection));
    let mut out = Vec::with_capacity(ability_effects.len());
    for effect in ability_effects {
        let matched = siblings.iter().copied().find(|&h| {
            let sibling_def = c.defs.entry(EntryHandle(h));
            c.defs
                .definitions
                .get(Registry::Entry, &sibling_def.key)
                .and_then(|d| match d.spec.field(cards::FIELD) {
                    Data::List(list) if list.len() == 1 => Some(&list[0]),
                    _ => None,
                })
                .is_some_and(|sole| sole == effect)
        });
        let label = matched
            .map(|h| names.entry(EntryHandle(h)))
            .or_else(|| cards::key(effect).and_then(|k| names.text(cards::TABLE, &k)));
        if let Some(label) = label
            && !out.contains(&label)
        {
            out.push(label);
        }
    }
    (out.len() >= 2).then_some(out)
}

/// Format an overview's ability sources into human-readable localized labels, expanding multi-ability
/// NaviCust bundles (like `bodypack` / `hubbatc`) into their concrete effects without duplicates (`S-322`).
pub fn ability_list(words: &Words, sources: &[Source]) -> Vec<String> {
    let mut out = Vec::new();
    for s in sources {
        let expanded = match s {
            Source::Entry(entry) => expand_entry_abilities(words.names, *entry),
            _ => None,
        };
        match expanded {
            Some(list) => {
                for item in list {
                    if !out.contains(&item) {
                        out.push(item);
                    }
                }
            }
            None => {
                let item = source(words, s);
                if !out.contains(&item) {
                    out.push(item);
                }
            }
        }
    }
    out
}

/// What gives an ability or a bug, by name: a program's name, a card's line, or a named passive ability.
pub fn source(words: &Words, source: &Source) -> String {
    match source {
        Source::Entry(entry) => words.names.entry(*entry),
        Source::Effect(entry, index) => effect_line(words, *entry, *index).unwrap_or_else(|| words.names.entry(*entry)),
        Source::Named(key) => words.names.multiline_text(build::ABILITIES_TABLE, key).unwrap_or_else(|| key.clone()),
    }
}

/// A stat of the game's rules' own, by its name in the game's strings ("Soul time").
pub fn stat_name(words: &Words, stat: &NamedStat) -> String {
    words.names.text(build::STATS_TABLE, &stat.key).unwrap_or_else(|| stat.key.clone())
}

/// A stat as the overview says it: its value, and what the build's installed parts added (nothing: none said). An
/// empty `label`: the one the view gives it by its place (HP, Attack, ...).
pub fn stat_line(label: String, stat: Stat) -> StatLine {
    StatLine {
        label: label.into(),
        value: stat.value.to_string().into(),
        added: if stat.added() == 0 { Default::default() } else { format!("{:+}", stat.added()).into() },
        meter: false,
    }
}

fn meter_line(stat: Stat) -> StatLine {
    StatLine { meter: true, ..stat_line(String::new(), stat) }
}

/// A bug, by its full name in the game's strings and its level or amount (a card's drawback that is no bug of its
/// own kind: its line, and no level).
pub fn bug(words: &Words, bug: &Bug) -> (String, String) {
    match bug {
        Bug::Named { key, extent } => (words.names.text(build::BUGS_TABLE, key).unwrap_or_else(|| key.clone()), words.extent(*extent)),
        Bug::From(from) => (source(words, from), String::new()),
    }
}

/// Optional concrete behavior note for a bug by `(game, lang, overview, bug)`: EXE3/EXE4 bug descriptions (`S-154`)
/// and EXE5/EXE6 buster blank charged-shot ("crit") odds (`S-395`).
pub(crate) fn bug_note_for(game: &str, lang: &str, overview: &Overview, bug: &Bug) -> Option<String> {
    match bug {
        Bug::Named { key, .. } if key == "buster_blanks" => {
            Some(crate::lang::buster_crit_note(overview.buster_charged as u32, lang))
        }
        Bug::Named { key, extent: saito_match::build::Extent::Level(level) } => {
            crate::lang::bug_description(game, key, *level as u32, lang).map(str::to_string)
        }
        _ => None,
    }
}

/// Optional concrete behavior note for a bug: EXE3/EXE4 bug descriptions (`S-154`) and
/// EXE5/EXE6 buster blank charged-shot ("crit") odds (`S-395`).
pub fn bug_note(words: &Words, overview: &Overview, bug: &Bug) -> Option<String> {
    bug_note_for(&words.kit.game, words.i18n.code, overview, bug)
}

/// A bug formatted as one readable line, appending concrete behavior or crit-rate notes in parentheses (`S-154`, `S-395`).
pub fn bug_line(words: &Words, overview: &Overview, b: &Bug) -> String {
    let (name, extent) = bug(words, b);
    let base = if extent.is_empty() { name } else { format!("{name} {extent}") };
    let note = bug_note(words, overview, b);
    crate::lang::format_bug_with_note(&base, note.as_deref(), words.i18n.code)
}

/// The overview of `side`, a build named `name` (a player's name, in a match, under `label`: YOU, OPPONENT),
/// in the language shown.
pub fn sheet(shell: &Shell, kit: &Kit, label: &str, name: &str, side: &Side) -> BuildSheet {
    sheet_for(shell, kit, label, name, side, None)
}

/// [`sheet`], optionally reflecting an official EXE6 Random Battle rank's fixed stats and abilities.
pub fn sheet_for(shell: &Shell, kit: &Kit, label: &str, name: &str, side: &Side, random_rank: Option<saito_match::RandomRank>) -> BuildSheet {
    let ui = shell.ui();
    let graphics = kit.ready.graphics(shell.i18n.code);
    let names = Names::of(kit.content(), &graphics);
    let words = Words { ui: &ui, kit, names: &names, i18n: &shell.i18n };
    let hd = shell.settings.hd_chip_art;
    if let Some(rank) = random_rank {
        return sheet_random(&words, label, name, side, rank, hd);
    }
    let _timing = super::Timing::start("overview");
    kit.with_checked(side, |checked| sheet_of(&words, label, name, side, checked, hd))
}

fn sheet_random(words: &Words, label: &str, name: &str, side: &Side, rank: saito_match::RandomRank, hd: bool) -> BuildSheet {
    let (kit, names) = (words.kit, words.names);
    let content = kit.content();
    let navi = side.navi(content);
    let folder = side.folder(content);
    let say = words.ui.global::<saito_ui::BuildWords>();
    let line = |val: i32, megabytes: bool, meter: bool| StatLine {
        label: Default::default(),
        value: if megabytes { say.invoke_megabytes(val) } else { val.to_string().into() },
        added: Default::default(),
        meter,
    };
    let buster = rank.buster_level() as i32;
    let stats = vec![
        line(rank.hp() as i32, false, false),
        line(buster, false, true),
        line(buster, false, true),
        line(buster, false, true),
        line(rank.custom_level() as i32, false, false),
        line(5, false, false),
        line(1, false, false),
        line(saito_match::random_battle::RANDOM_REGULAR_MEMORY as i32, true, false),
    ];
    let ability_keys: &[&str] = match rank {
        saito_match::RandomRank::Rank1 => &["suprarmr", "undersht"],
        saito_match::RandomRank::Rank2 => &["suprarmr", "airshoes"],
        saito_match::RandomRank::Rank3 => &["chpshufl", "shield"],
    };
    let abilities: Vec<String> = ability_keys
        .iter()
        .filter_map(|key| saito_match::ids::entry(content, content.game(), "navicust", key))
        .map(|entry| names.entry(entry))
        .collect();
    let chips: Vec<ChipCell> = (0..folder.chips.len()).map(|i| chip_cell(kit, names, &say, &folder, i, false, hd)).collect();
    let face = kit.pictures.navi(navi);
    BuildSheet {
        label: label.into(),
        name: name.into(),
        navi: names.navi(navi).into(),
        presets: Default::default(),
        face_offset: mugshot_offset(&face),
        face,
        forms: ModelRc::new(VecModel::default()),
        party: ModelRc::new(VecModel::default()),
        stats: ModelRc::new(VecModel::from(stats)),
        abilities: items(abilities),
        bugs: items(Vec::<String>::new()),
        navicust: false,
        programs: ModelRc::new(VecModel::default()),
        patch_cards: false,
        cards: items(Vec::<String>::new()),
        auto_battle: ModelRc::new(VecModel::default()),
        count: folder.chips().count() as i32,
        chips: ModelRc::new(VecModel::from(chips)),
    }
}

/// Some 32×16 emotion tiles have transparent columns on just one side. Center
/// their visible pixels without cropping the shared image or shifting sprites.
pub(crate) fn mugshot_offset(face: &slint::Image) -> f32 {
    let size = face.size();
    if (size.width, size.height) != (32, 16) {
        return 0.0;
    }
    let Some(pixels) = face.to_rgba8() else {
        return 0.0;
    };
    let mut columns =
        (0usize..32).filter(|&x| pixels.as_slice().chunks_exact(32).any(|row| row[x].a != 0));
    let Some(left) = columns.next() else {
        return 0.0;
    };
    let right = columns.next_back().unwrap_or(left);
    ((31 - right) as f32 - left as f32) / 2.0
}

/// The early games (EXE1, OSS, EXE2) use a single Navi chip limit rather than
/// separate Mega and Giga chip classes.
pub fn navi_chip_limit(game: &str) -> bool {
    let caps = saito_match::capabilities::for_game(game);
    caps.flat_standard_copy_limit && caps.default_giga_copies != 1
}

/// Real Operation (EXE4.5) has no Rapid/Charge upgrades, no Custom screen,
/// and no Regular chip memory budget.
pub fn real_operation_stats(game: &str) -> bool {
    let caps = saito_match::capabilities::for_game(game);
    caps.no_chip_codes && !caps.regular_mb_limit
}

/// The same stats in the build sheet and on the editor's Navi tab.
pub fn overview_stats(words: &Words, overview: Option<&Overview>) -> Vec<StatLine> {
    let early = navi_chip_limit(&words.kit.game);
    let real_op = real_operation_stats(&words.kit.game);
    let has_regular = saito_match::capabilities::for_game(&words.kit.game).regular_mb_limit;
    let Some(o) = overview else {
        let len = if real_op {
            4
        } else if early {
            6 + usize::from(has_regular)
        } else {
            8
        };
        return vec![StatLine::default(); len];
    };
    let line = |s: Stat| stat_line(String::new(), s);
    let mut stats = if real_op {
        let say = words.ui.global::<saito_ui::BuildWords>();
        vec![
            line(o.hp),
            meter_line(o.attack),
            stat_line(say.invoke_mega_chips().into(), o.mega),
            stat_line(say.invoke_giga_chips().into(), o.giga),
        ]
    } else {
        let say = words.ui.global::<saito_ui::BuildWords>();
        let mut stats = vec![line(o.hp), meter_line(o.attack), meter_line(o.rapid), meter_line(o.charge), line(o.custom)];
        if early {
            stats.push(stat_line(words.names.text(build::STATS_TABLE, "navi_chips").unwrap_or_default(), o.mega));
            if has_regular {
                stats.push(StatLine {
                    label: say.invoke_regular_memory_label(),
                    value: say.invoke_megabytes(o.regular_memory.value),
                    ..line(o.regular_memory)
                });
            }
        } else {
            let memory = StatLine { value: say.invoke_megabytes(o.regular_memory.value), ..line(o.regular_memory) };
            stats.extend([line(o.mega), line(o.giga), memory]);
        }
        stats
    };
    stats.extend(o.stats.iter().map(|s| stat_line(stat_name(words, s), s.stat)));
    stats
}

/// [`sheet`], of a build already checked.
pub fn sheet_of(words: &Words, label: &str, name: &str, side: &Side, checked: &mut Checked, hd: bool) -> BuildSheet {
    let (kit, names) = (words.kit, words.names);
    let content = kit.content();
    let navi = side.navi(content);
    let folder = side.folder(content);
    let overview = checked.overview(content, side);
    let say = words.ui.global::<saito_ui::BuildWords>();
    let stats = overview_stats(words, overview.as_ref());
    let abilities: Vec<String> = overview.as_ref().map_or_else(Vec::new, |o| ability_list(words, &o.abilities));
    let bugs: Vec<String> = overview.iter().flat_map(|o| o.bugs.iter().map(move |b| bug_line(words, o, b))).collect();
    // The build's forms (the user: "is there a way to fit selected crosses and souls and beast form into the stats
    // view for a build?"): each fact of forms it chooses, in the setup's order (the side's version's form first), in
    // its own order (the battle's: the Cross window's, the soul button's), each with its version's mark; none for a
    // navi that doesn't change form.
    let forms: Vec<SheetForm> = match content.navi(navi).forms.is_some() {
        true => kit
            .builds
            .form_choices(content, side)
            .iter()
            .flat_map(|c| kit.builds.chosen_forms(content, side, &c.fact))
            .map(|f| SheetForm { face: kit.pictures.face(f), version: kit.version_tag_of(names, Registry::Form, &Item::of(f.0)) })
            .collect(),
        false => Vec::new(),
    };
    // Its partners (a party battle's: EXE5's), a row each under the forms.
    let party = crate::builds::party::sheet_rows(kit, names, side);
    // The presets of its choices, after the navi (EXE4's and EXE5's MegaMan's Light or Dark).
    let presets: Vec<String> = kit.builds.choices_of(content, side).iter().filter_map(|c| kit.builds.preset_of(content, side, &c.id).map(|p| crate::builds::preset_name(names, &content.defs.navi(navi).key, c, p))).collect();
    // What is the game's own navi's alone (its NaviCust, patch cards and auto battle data: the editor's tabs that are)
    // a build of another navi has none of.
    let own = content.navi(navi).changes_form();
    let navicust = own && facts::takes(content, grid::PIECES_FIELD);
    let programs: Vec<SheetProgram> = match navicust {
        true => grid::programs(content, side)
            .into_iter()
            .map(|(piece, color, copies)| SheetProgram { name: names.entry(EntryHandle(piece)).into(), tone: grid::tone(color.as_deref()), copies: copies as i32 })
            .collect(),
        false => Vec::new(),
    };
    let patch_cards = own && facts::takes(content, facts::PATCH_CARDS);
    let held = if patch_cards { cards::held(&kit.builds, content, side, facts::PATCH_CARDS) } else { Vec::new() };
    let card_names: Vec<String> = held.into_iter().flatten().map(|(h, _)| names.entry(h)).collect();
    // (Pattern and `first` places aren't shown: neither can be written by a player in normal gameplay.)
    let auto_battle: Vec<SheetList> = match kit.auto_layout().filter(|_| own) {
        Some(layout) => {
            let data = AutoBattle::of_side(content, side);
            layout
                .lists
                .iter()
                .filter(|l| !l.is_hidden())
                .map(|l| {
                    let chips: Vec<String> = if l.is_weighted() {
                        l.slots()
                            .into_iter()
                            .zip(l.logical_entries(&data))
                            .filter_map(|(slot, entry)| match entry {
                                Entry::Chip(c) if slot.weight > 1 => Some(format!("{} ×{}", names.chip(c), slot.weight)),
                                Entry::Chip(c) => Some(names.chip(c)),
                                _ => None,
                            })
                            .collect()
                    } else {
                        l.places()
                            .filter_map(|place| match data.places[place] {
                                Entry::Chip(c) => Some(names.chip(c)),
                                _ => None,
                            })
                            .collect()
                    };
                    SheetList { name: auto::list_name(names, l).into(), chips: items(chips) }
                })
                .collect()
        }
        None => Vec::new(),
    };
    let face = kit.pictures.shown(&kit.pictures.build_face(navi, checked));
    let chips: Vec<ChipCell> = (0..folder.chips.len()).map(|i| chip_cell(kit, names, &say, &folder, i, false, hd)).collect();
    BuildSheet {
        label: label.into(),
        name: name.into(),
        navi: names.navi(navi).into(),
        presets: presets.join(" · ").into(),
        face_offset: mugshot_offset(&face),
        face,
        forms: ModelRc::new(VecModel::from(forms)),
        party: ModelRc::new(VecModel::from(party)),
        stats: ModelRc::new(VecModel::from(stats)),
        abilities: items(abilities),
        bugs: items(bugs),
        navicust,
        programs: ModelRc::new(VecModel::from(programs)),
        patch_cards,
        cards: items(card_names),
        auto_battle: ModelRc::new(VecModel::from(auto_battle)),
        count: folder.chips().count() as i32,
        chips: ModelRc::new(VecModel::from(chips)),
    }
}

#[cfg(test)]
mod tests {
    use super::{bug_note_for, chip_mb_text, expand_entry_abilities, mugshot_offset};

    #[test]
    fn only_mugshots_shift_to_balance_transparent_columns() {
        let mut tile = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(32, 16);
        assert_eq!(mugshot_offset(&slint::Image::from_rgba8(tile.clone())), 0.0);
        tile.make_mut_slice()[2].a = 255;
        tile.make_mut_slice()[32 * 16 - 1].a = 255;
        assert_eq!(
            mugshot_offset(&slint::Image::from_rgba8(tile.clone())),
            -1.0
        );
        tile.make_mut_slice()[0].a = 255;
        assert_eq!(mugshot_offset(&slint::Image::from_rgba8(tile)), 0.0);

        let mut sprite = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(34, 42);
        sprite.make_mut_slice()[2].a = 255;
        assert_eq!(mugshot_offset(&slint::Image::from_rgba8(sprite)), 0.0);
    }

    #[test]
    fn chip_mb_text_formats_positive_mb_and_hides_zero() {
        let fmt = |n: i32| slint::SharedString::from(format!("{n} MB"));
        assert_eq!(chip_mb_text(0, fmt).as_str(), "");
        let exe3 = saito_match::testing::exe3_content();
        let navircyl = saito_match::ids::chip(&exe3, "exe3", "navrcycl").expect("EXE3 NaviRcycl exists");
        assert_eq!(chip_mb_text(exe3.chip(navircyl).mb, fmt).as_str(), "50 MB");
        let exe6 = saito_match::testing::exe6_content();
        let cannon = saito_match::ids::chip(&exe6, "exe6", "cannon").expect("EXE6 Cannon exists");
        assert!(exe6.chip(cannon).mb > 0);
        assert_eq!(chip_mb_text(exe6.chip(cannon).mb, fmt).as_str(), format!("{} MB", exe6.chip(cannon).mb));
    }

    /// EXE4/EXE5/EXE6 BodyPack expands into its four constituent abilities (SuperArmor, FloatShoes, AirShoes,
    /// Undershirt), while single-ability programs stay untouched (`S-322`).
    #[test]
    fn bodypack_expands_to_four_constituent_abilities_across_exe4_exe5_exe6() {
        let cases = [
            ("exe4", saito_match::testing::exe4_content(), "sprarmr"),
            ("exe5", saito_match::testing::exe5_content(), "sprarmr"),
            ("exe6", saito_match::testing::exe6_content(), "suprarmr"),
        ];
        for (game, content, super_armor_id) in cases {
            let names = crate::games::Names { content: &content, strings: None };
            let prog = |id: &str| saito_match::ids::entry(&content, game, "navicust_programs", id).unwrap_or_else(|| panic!("{game}: missing {id}"));
            let bodypack = prog("bodypack");
            let expected = vec![
                names.entry(prog(super_armor_id)),
                names.entry(prog("flotshoe")),
                names.entry(prog("airshoes")),
                names.entry(prog("undersht")),
            ];
            assert_eq!(expand_entry_abilities(&names, bodypack), Some(expected), "{game}: bodypack should expand");
            // Single-ability program does not expand.
            assert_eq!(expand_entry_abilities(&names, prog("undersht")), None, "{game}: undersht stays single");
        }
    }

    /// EXE5/EXE6 build overviews annotate `buster_blanks` bugs with their exact compiled crit odds (`S-395`).
    #[test]
    fn overview_bug_note_annotates_exe5_and_exe6_buster_blanks_crit_rate() {
        use saito_match::build::{Bug, Builds, Checked};
        use saito_match::testing::{PlacedProgram, exe5_content, exe6_content, patch_cards, set_navicust};

        // EXE6 patch cards (KnigtMan 1/16, ScarCrow 2/16) and NaviCust Lv 3 (3/16).
        let exe6 = exe6_content();
        let builds6 = Builds::of(&exe6, "exe6").unwrap();
        let mut base6 = builds6.new_build(&exe6, "gregar").unwrap();
        set_navicust(&exe6, &mut base6, &[], 2);

        for (cards, expected_zh, expected_ja) in [
            ("knigtman", "暴击率1/16", "チャージショット1/16"),
            ("scarcrow", "暴击率2/16", "チャージショット2/16"),
        ] {
            let mut side = base6.clone();
            side.set_fact(&exe6, "patch_cards", &patch_cards(&exe6, "exe6", cards)).unwrap();
            let o = Checked::of(&exe6, "exe6", &side).overview(&exe6, &side).unwrap();
            let b = o.bugs.iter().find(|b| matches!(b, Bug::Named { key, .. } if key == "buster_blanks")).unwrap();
            assert_eq!(bug_note_for("exe6", "zh-Hans", &o, b).as_deref(), Some(expected_zh));
            assert_eq!(bug_note_for("exe6", "ja", &o, b).as_deref(), Some(expected_ja));
        }

        let atk = saito_match::ids::entry(&exe6, "exe6", "navicust_programs", "attack-1").unwrap();
        let mut nc_lv3 = base6.clone();
        set_navicust(
            &exe6,
            &mut nc_lv3,
            &[
                PlacedProgram { program: atk, color: 0, x: 1, y: 3, rotation: 0, compressed: false },
                PlacedProgram { program: atk, color: 0, x: 3, y: 3, rotation: 0, compressed: false },
                PlacedProgram { program: atk, color: 0, x: 5, y: 3, rotation: 0, compressed: false },
            ],
            2,
        );
        let o_lv3 = Checked::of(&exe6, "exe6", &nc_lv3).overview(&exe6, &nc_lv3).unwrap();
        let b_lv3 = o_lv3.bugs.iter().find(|b| matches!(b, Bug::Named { key, .. } if key == "buster_blanks")).unwrap();
        assert_eq!(bug_note_for("exe6", "zh-Hans", &o_lv3, b_lv3).as_deref(), Some("暴击率3/16"));

        // EXE5 patch cards: Zomon (2/16), Appley (2/16), JunkMan (4/16).
        let exe5 = exe5_content();
        let builds5 = Builds::of(&exe5, "exe5").unwrap();
        let mut base5 = builds5.new_build(&exe5, "protoman").unwrap();
        set_navicust(&exe5, &mut base5, &[], 2);
        for (cards, expected_zh) in [
            ("zomon", "暴击率2/16"),
            ("appley", "暴击率2/16"),
            ("junkman", "暴击率4/16"),
        ] {
            let mut side = base5.clone();
            side.set_fact(&exe5, "patch_cards", &patch_cards(&exe5, "exe5", cards)).unwrap();
            let o = Checked::of(&exe5, "exe5", &side).overview(&exe5, &side).unwrap();
            let b = o.bugs.iter().find(|b| matches!(b, Bug::Named { key, .. } if key == "buster_blanks")).unwrap();
            assert_eq!(bug_note_for("exe5", "zh-Hans", &o, b).as_deref(), Some(expected_zh));
        }
    }

    #[test]
    fn navi_chip_limit_applies_to_exe1_oss_and_exe2_only() {
        for game in ["exe1", oss_compat::ROOT, "exe2"] {
            assert!(super::navi_chip_limit(game), "{game} should use Navi chip limit");
        }
        for game in ["exe3", "exe4", "exe45", "exe5", "exe6"] {
            assert!(!super::navi_chip_limit(game), "{game} should use Mega/Giga chip limits");
        }
    }
}
