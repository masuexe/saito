//! The Auto battle tab of a build's editor (docs/design/app-ui.md §6, "Auto battle"), in a game whose setup takes
//! auto battle data (EXE4's and EXE5's).
//!
//! The places and their lists are the game's data (`crate::builds::auto`: its rules/auto_battle/block's `LISTS`, each
//! named in its strings' `auto_battle_lists`; a game whose block states none has its places as one). A build states
//! the places alone (its pattern records are the rules' default, nothing learned), so a place holds a chip or nothing.
//! What a place may hold is the rules' (`validate`: a chip its navi can play, and in a list they hold to one class of
//! chip, one of that class): a chip they refuse isn't put, its row shakes and the strip says why. So is a chip the
//! build's ruleset holds back in its auto battle category (the places' own, apart from the folder's;
//! docs/design/app-ui.md §2.68), its row greyed and saying "Not allowed"; a build that holds one all the same has each
//! place of it as its problem. The library offers
//! what the place being filled can hold, a row a chip: in a list held to one class (the list's `class`: EXE4's and
//! EXE5's mega, giga and program advance lists), the game's chips of that class, the Program Advances among them,
//! which no folder holds; in another, the chips a folder of the build can hold.
//!
//! **Enter on a place goes to the library** (on a phone, its sheet); **Enter on a chip puts it in the place and goes
//! on to the next;** Enter (or Del, or a click) on the chip the place holds already takes it out again. Del empties
//! the place. **CLEAR** at the right end of the places' header (or **X**; docs/design/app-ui.md §2.71) empties every
//! place, as one change, asked first (`editor::ask_clear`). **The mouse:** a click on a place marks it (the focus stays on it); a right click empties it, as Del does
//! (a right click on the library's chip the place holds, too). A place's chip dragged to another place of its list
//! moves there, the places between shifting toward where it was (`Edit::Move`); to a place of another list, the two
//! trade what they hold (`Edit::Swap`), unless the rules refuse either there: then nothing changes, the place dragged
//! shakes, and the strip says why, as a chip put from the library is refused; dragged onto the library, the place is
//! emptied. A library's chip dragged onto a place goes in it, in place of what it held, refused as a click's is; the
//! place is then the one marked. A pattern's places aren't shown: a build states no pattern records, so none of its
//! places can point at one (the game's own writer puts none there but a learned pattern's), and a match is sent them
//! empty, a valid block.

use crate::builds::auto::{self, AutoBattle as Data, Edit, Entry, Holds};
use crate::builds::search::{MAX_QUERY_LEN, Query, Tier};
use crate::builds::words::kind;
use crate::input::{Action, KeyPress};
use crate::screens::builds::editor::{self, Draft, Tab};
use crate::shell::Shell;
use crate::sound::Cue;
use saito_battle::Content;
use saito_battle::content::ChipCode;
use saito_content_api::{ChipHandle, Registry};
use saito_match::build::{self, ChipInfo, Sort};
use saito_match::ruleset::Item;
use saito_ui::{AutoBattleView, BuildWords, ChipCell, ChipDetail, EditorTab, LibraryRow, PlaceLine};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::collections::HashMap;

/// The sorts, in the order the library's select lists them (`AutoBattleView.sorts`).
const SORTS: [Sort; 5] = [Sort::Library, Sort::Name, Sort::Mb, Sort::Element, Sort::Attack];

/// The most letters a search has.
const SEARCH_LENGTH: usize = MAX_QUERY_LEN;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Described {
    Place(usize),
    Row(usize),
}

pub struct AutoBattle {
    /// The place being filled (from 0), or `None` once every editable place is filled (`S-169`).
    place: Option<usize>,
    /// Ignore the next automatic `"places.place"` focus restoration caused by closing a mobile sheet when full.
    suppress_place_focus: bool,
    at: Vec<(i32, i32)>,
    /// The places shown, in their order (a pattern's aren't).
    editable: Vec<usize>,
    in_library: bool,
    row: usize,
    search: String,
    sort: usize,
    descending: bool,
    /// The library's chips, what the places they are offered for hold, and its rows as sorted and searched (a row a
    /// chip).
    chips: Vec<ChipInfo>,
    chips_for: Option<Holds>,
    rows: Vec<ChipHandle>,
    /// The chip the strip describes, a place's or a row's; and the place or row the pointer is on, which it describes
    /// in its place (`editor::hover`).
    described: Option<Described>,
    hovered: Option<Described>,
    landed: i32,
    refused: i32,
    /// Why the last chip wasn't put in, until the cursor moves.
    notice: Option<String>,
    /// The library's chip being dragged into a place, as the lifted row shows it.
    ghost: Option<ChipHandle>,
    /// Non-destructive effective battle preview mode (LC / 5DS).
    preview: bool,
    /// Previewed chip at each visible physical `place` (used for detail strip inspection in preview mode).
    preview_chips: std::collections::HashMap<usize, ChipHandle>,
}

impl Default for AutoBattle {
    fn default() -> Self {
        Self {
            place: Some(0),
            suppress_place_focus: false,
            at: Vec::new(),
            editable: Vec::new(),
            in_library: false,
            row: 0,
            search: String::new(),
            sort: 0,
            descending: false,
            chips: Vec::new(),
            chips_for: None,
            rows: Vec::new(),
            described: None,
            hovered: None,
            landed: 0,
            refused: 0,
            notice: None,
            ghost: None,
            preview: false,
            preview_chips: HashMap::new(),
        }
    }
}

/// After filling `current` in `editable`, pick the next empty place: scan forward (`at + 1..`), then
/// backward (`..at`), or `None` when every editable place is filled (`S-169`).
fn next_empty_place(editable: &[usize], current: usize, is_empty: impl Fn(usize) -> bool) -> Option<usize> {
    let at = editable.iter().position(|&p| p == current)?;
    editable[at + 1..]
        .iter()
        .copied()
        .find(|&p| is_empty(p))
        .or_else(|| editable[..at].iter().rev().copied().find(|&p| is_empty(p)))
}

impl AutoBattle {
    /// What the place being filled holds: its list's (any chip where the game lays out no lists).
    fn holds(&self, draft: &Draft) -> Holds {
        match self.place {
            Some(place) => draft.kit.auto_layout().and_then(|l| l.list_of(place)).map_or(Holds::Any, |l| l.holds),
            None => self.chips_for.unwrap_or(Holds::Any),
        }
    }

    /// A chip as a row of the folder shows it, without a code (a place holds a chip in none); `flagged`: the rules
    /// have something against the place.
    fn cell(draft: &Draft, words: &crate::builds::words::Words, entry: Entry, flagged: bool, hd: bool) -> ChipCell {
        let Entry::Chip(chip) = entry else { return ChipCell { flagged, ..Default::default() } };
        let record = draft.content().chip(chip);
        ChipCell {
            there: true,
            icon: draft.kit.pictures.icon(chip),
            name: words.names.chip(chip).into(),
            kind: kind(record.class),
            element: draft.kit.pictures.chip_element(chip, hd),
            flagged,
            warn: draft.kit.auto_layout().is_some_and(|l| l.is_unrecordable(chip)),
            version: draft.kit.version_tag_of(words.names, Registry::Chip, &Item::of(chip.0)),
            ..Default::default()
        }
    }

    /// The logical entry held by the slot containing physical `place`.
    fn slot_entry(draft: &Draft, data: &Data, place: usize) -> Entry {
        draft
            .kit
            .auto_layout()
            .and_then(|l| l.slot_of(place).map(|(list, idx, _)| list.logical_entries(data)[idx]))
            .unwrap_or_else(|| data.places.get(place).copied().unwrap_or(Entry::Empty))
    }

    /// Physical place range covered by the logical slot containing `place`.
    fn slot_range(draft: &Draft, place: usize) -> std::ops::Range<usize> {
        draft.kit.auto_layout().and_then(|l| l.slot_of(place)).map_or(place..place + 1, |(_, _, s)| s.places())
    }

    /// The build's problems with the logical slot containing `place` (from 0), the ruleset's among them.
    fn problems(draft: &Draft, place: usize) -> impl Iterator<Item = &saito_match::check::Problem> {
        let range = AutoBattle::slot_range(draft, place);
        draft.checked.problems.iter().filter(move |p| {
            p.field.as_deref() == Some(auto::PLACES_FIELD) && p.entry.is_some_and(|e| range.contains(&e))
        })
    }

    /// The data's problems about no visible place of it (e.g., hidden `first` slots or whole-data facts):
    /// every place's strip says them after its own (docs/design/app-ui.md §2.66).
    fn unplaced<'d>(draft: &'d Draft, places: usize) -> Vec<&'d saito_match::check::Problem> {
        let layout = draft.kit.auto_layout();
        draft
            .pane_problems(&[auto::PLACES_FIELD.to_string()], false)
            .into_iter()
            .filter(|p| {
                p.field.as_deref() != Some(auto::PLACES_FIELD)
                    || p.entry.is_none_or(|e| {
                        e >= places || layout.is_some_and(|l| l.list_of(e).is_some_and(|list| list.is_hidden()))
                    })
            })
            .collect()
    }

    /// The places under their lists' titles, two columns of them (on a phone one, upright or sideways), each place where it is, marked
    /// where the build's problems are about it; in a phone's header, what the game's rules have against the data, a
    /// place of it or the whole (docs/design/app-ui.md §2.66).
    fn show_places(&mut self, shell: &Shell, draft: &Draft) {
        let columns = if shell.scale.handheld() { 1 } else { 2 };
        let kit = draft.kit.clone();
        let Some(layout) = kit.auto_layout() else { return };
        let data = Data::of_side(draft.content(), draft.side());
        let can_preview = draft.abd_mode != saito_match::AbdMode::Original && saito_match::abd_mode::supported(&draft.kit.game);
        if !can_preview {
            self.preview = false;
        }
        let eff_preview = can_preview.then(|| saito_match::abd_mode::preview_side(draft.content(), &draft.kit.game, draft.abd_mode, draft.side()));
        let ui = shell.ui();
        let view = ui.global::<AutoBattleView>();

        self.at = vec![(0, 0); auto::PLACES];
        self.editable.clear();
        self.preview_chips.clear();
        let mut row = 0;
        let mut filled = 0i32;
        let in_preview = self.preview;
        let is_lc = draft.abd_mode == saito_match::AbdMode::LegacyCollection && can_preview;
        let lines: Vec<PlaceLine> = draft.with_words(shell, |words| {
            let mut lines = Vec::new();
            // (`patterns` and `first` aren't shown: neither can be written by a player in normal gameplay.)
            for list in layout.lists.iter().filter(|l| !l.is_hidden()) {
                // (A list with no name in a game of one list has no title.)
                if !list.name.is_empty() {
                    let title = auto::list_name(words.names, list);
                    let (meta, meta_tone) = if is_lc
                        && let Some(eff) = &eff_preview
                    {
                        match list.name.as_str() {
                            "standard" => (
                                view.invoke_lc_std_count(eff.unique_std_count as i32, list.slot_count() as i32),
                                if eff.unique_std_count >= saito_match::abd_mode::LC_GIGA_PA_THRESHOLD { 1 } else { 2 },
                            ),
                            "mega" => (
                                view.invoke_lc_mega_unlocked(eff.allowed_mega as i32, list.slot_count() as i32),
                                if eff.allowed_mega >= list.slot_count() { 1 } else { 2 },
                            ),
                            "giga" | "program_advance" => {
                                if eff.giga_pa_unlocked {
                                    (view.invoke_lc_unlocked(), 1)
                                } else {
                                    (
                                        view.invoke_lc_need_types(
                                            saito_match::abd_mode::LC_GIGA_PA_THRESHOLD as i32,
                                            eff.unique_std_count as i32,
                                        ),
                                        2,
                                    )
                                }
                            }
                            _ => (Default::default(), 0),
                        }
                    } else {
                        (Default::default(), 0)
                    };
                    lines.push(PlaceLine { title: true, text: title.into(), meta, meta_tone, row, ..Default::default() });
                    row += 1;
                }
                let entries = list.logical_entries(&data);
                for (k, (slot, orig_entry)) in list.slots().into_iter().zip(entries).enumerate() {
                    let place = slot.start;
                    let (column, r) = ((k % columns) as i32, row + (k / columns) as i32);
                    self.at[place] = (column, r);
                    self.editable.push(place);
                    if orig_entry != Entry::Empty {
                        filled += 1;
                    }
                    let (entry, tag, tag_tone, locked, padded) = if in_preview
                        && let Some(eff) = &eff_preview
                    {
                        match list.name.as_str() {
                            "standard" => {
                                let s = eff.standard[k];
                                let e = s.chip.map_or(Entry::Empty, Entry::Chip);
                                if let Some(c) = s.chip {
                                    self.preview_chips.insert(place, c);
                                }
                                let (tag, tone) = if s.padded {
                                    (view.invoke_preview_padded(), 3)
                                } else if let Some(ow) = s.orig_weight
                                    && ow != s.weight
                                {
                                    if s.weight > ow {
                                        (format!("↑{}→{}×", ow, s.weight).into(), 1)
                                    } else {
                                        (format!("↓{}→{}×", ow, s.weight).into(), 2)
                                    }
                                } else if let Some(id) = s.internal_id {
                                    (format!("#{:03}", id).into(), 4)
                                } else {
                                    (Default::default(), 0)
                                };
                                (e, tag, tone, false, s.padded)
                            }
                            "mega" => {
                                let s = eff.mega[k];
                                let e = s.chip.map_or(Entry::Empty, Entry::Chip);
                                if let Some(c) = s.chip {
                                    self.preview_chips.insert(place, c);
                                }
                                let (tag, tone) = if s.locked {
                                    (view.invoke_preview_locked(s.need_std as i32), 2)
                                } else if let Some(id) = s.internal_id {
                                    (format!("#{:03}", id).into(), 4)
                                } else {
                                    (Default::default(), 0)
                                };
                                (e, tag, tone, s.locked, false)
                            }
                            "giga" => {
                                let s = eff.giga;
                                let e = s.chip.map_or(Entry::Empty, Entry::Chip);
                                if let Some(c) = s.chip {
                                    self.preview_chips.insert(place, c);
                                }
                                let (tag, tone) = if s.locked {
                                    (view.invoke_preview_locked(s.need_std as i32), 2)
                                } else {
                                    (Default::default(), 0)
                                };
                                (e, tag, tone, s.locked, false)
                            }
                            "program_advance" => {
                                let s = eff.pa;
                                let e = s.chip.map_or(Entry::Empty, Entry::Chip);
                                if let Some(c) = s.chip {
                                    self.preview_chips.insert(place, c);
                                }
                                let (tag, tone) = if s.locked {
                                    (view.invoke_preview_locked(s.need_std as i32), 2)
                                } else {
                                    (Default::default(), 0)
                                };
                                (e, tag, tone, s.locked, false)
                            }
                            _ => (orig_entry, Default::default(), 0, false, false),
                        }
                    } else {
                        (orig_entry, Default::default(), 0, false, false)
                    };
                    let flagged = !in_preview && AutoBattle::problems(draft, place).next().is_some();
                    let chip = AutoBattle::cell(draft, words, entry, flagged, shell.settings.hd_chip_art);
                    let badge = if list.is_weighted() { format!("{}×", slot.weight) } else { String::new() };
                    lines.push(PlaceLine {
                        chip,
                        number: k as i32 + 1,
                        badge: badge.into(),
                        place: place as i32,
                        column,
                        row: r,
                        tag,
                        tag_tone,
                        locked,
                        padded,
                        ..Default::default()
                    });
                }
                row += list.slot_count().div_ceil(columns) as i32;
            }
            lines
        });
        if self.place.is_some_and(|p| !self.editable.contains(&p))
            && let Some(&first) = self.editable.first()
        {
            self.place = Some(first);
            if matches!(self.described, Some(Described::Place(_)) | None) {
                self.described = Some(Described::Place(first));
            }
        }
        view.set_lines(ModelRc::new(VecModel::from(lines)));
        view.set_rows(row);
        view.set_place(self.place.map_or(-1, |p| p as i32));
        view.set_filled(filled);
        view.set_places(self.editable.len() as i32);
        view.set_problems(draft.pane_line(shell, &[auto::PLACES_FIELD.to_string()], false).into());
        view.set_warning(AutoBattle::data_warning(shell, draft, &data));
        view.set_needs_fix(layout.needs_normalize(&data));
        let modes = saito_match::abd_mode::available(&draft.kit.game);
        let custom: Vec<bool> = modes.iter().map(|&m| draft.build.has_custom_auto_battle(m)).collect();
        view.set_abd_mode(draft.abd_mode.as_u8() as i32);
        view.set_abd_count(modes.len() as i32);
        view.set_abd_custom(ModelRc::new(VecModel::from(custom)));
        view.set_preview(self.preview);
        view.set_can_preview(can_preview);
        let can_sort_ds = self.preview
            && draft.abd_mode == saito_match::AbdMode::DoubleTeamDs
            && draft.kit.game == "exe5"
            && saito_match::abd_mode::transform_side(draft.content(), &draft.kit.game, saito_match::AbdMode::DoubleTeamDs, draft.side()) != *draft.side();
        view.set_can_sort_ds(can_sort_ds);
        let preview_banner = if self.preview {
            match draft.abd_mode {
                saito_match::AbdMode::LegacyCollection => view.invoke_preview_banner_lc(),
                saito_match::AbdMode::DoubleTeamDs => view.invoke_preview_banner_ds(),
                saito_match::AbdMode::Original => Default::default(),
            }
        } else {
            Default::default()
        };
        view.set_preview_banner(preview_banner);
    }

    /// Non-blocking ABD-wide warning (e.g., EXE4 missing DarkSword when Standard slots are not full).
    fn data_warning(shell: &Shell, draft: &Draft, data: &Data) -> slint::SharedString {
        let Some(chip) = draft.kit.auto_layout().and_then(|l| l.missing_required_standard(data)) else {
            return Default::default();
        };
        let ui = shell.ui();
        let view = ui.global::<AutoBattleView>();
        draft.with_words(shell, |words| view.invoke_missing_required_standard(words.names.chip(chip).into()))
    }

    /// The library's rows, as sorted and searched: of the chips the place being filled can hold.
    fn list(&mut self, shell: &Shell, draft: &mut Draft) {
        let content = draft.content().clone();
        let holds = self.holds(draft);
        if self.chips_for != Some(holds) {
            let kit = draft.kit.clone();
            let rank = |key: &str| kit.order.chip_rank(key);
            let chips = match holds {
                // (A list the rules hold to one class: the game's chips of it, whether a folder holds them or not.)
                Holds::Chips(class) => Some(auto::of_class(&content, &kit.game, class).into_iter().map(|c| build::chip_info(&content, draft.checked.given(), c, &rank)).collect()),
                _ => {
                    let folder = draft.side().folder(&content);
                    draft.checked.folder_view(&content, &folder).map(|view| build::library(&content, &kit.game, &view, draft.checked.given(), &rank))
                }
            };
            // (A row a chip: in its first code alone, and a chip of no code, some Program Advances, in one. No
            // folder's view, the round not starting: no chips, asked again next time.)
            self.chips = chips
                .unwrap_or_default()
                .into_iter()
                .map(|mut c: ChipInfo| {
                    c.codes.truncate(1);
                    if c.codes.is_empty() {
                        c.codes.push(ChipCode::ASTERISK);
                    }
                    c
                })
                .collect();
            self.chips_for = (!self.chips.is_empty()).then_some(holds);
            self.row = 0;
        }
        let query = Query::with_options(&self.search, shell.settings.search_options());
        self.rows = draft.with_words(shell, |words| {
            let extra = if query.is_empty() { &[] } else { words.kit.extra_locales() };
            let mut tiers: HashMap<ChipHandle, Tier> = HashMap::new();
            let found: Vec<ChipInfo> = self
                .chips
                .iter()
                .filter(|c| {
                    if let Some(tier) = query.match_chip(words.names, extra, c.chip) {
                        tiers.insert(c.chip, tier);
                        true
                    } else {
                        false
                    }
                })
                .cloned()
                .collect();
            let mut rows: Vec<ChipHandle> =
                build::sorted(&content, &found, SORTS[self.sort.min(SORTS.len() - 1)], self.descending, &|chip| words.names.chip(chip)).into_iter().map(|c| c.id).collect();
            if !query.is_empty() {
                rows.sort_by_key(|id| tiers.get(id).copied().unwrap_or(Tier::OtherDescription));
            }
            rows
        });
    }

    /// The library's row under the cursor is the chip the place being filled holds (Confirm takes it out again).
    fn on_placed(&self, shell: &Shell, draft: &Draft) -> bool {
        let Some(place) = self.place else { return false };
        let Some(row) = shell.nav.focused().filter(|k| k.id == "lib.rows").map(|k| k.index.max(0) as usize) else { return false };
        let data = Data::of_side(draft.content(), draft.side());
        let entry = AutoBattle::slot_entry(draft, &data, place);
        self.rows.get(row).is_some_and(|&chip| entry == Entry::Chip(chip))
    }

    fn show_library(&self, shell: &Shell, draft: &Draft) {
        let content = draft.content();
        let data = Data::of_side(content, draft.side());
        let layout = draft.kit.auto_layout();
        let active_slot = self.place.and_then(|p| layout.and_then(|l| l.slot_of(p)));
        let active_entries: Vec<Entry> = active_slot.map(|(list, _, _)| list.logical_entries(&data)).unwrap_or_default();
        let visible_entries: Vec<Entry> = layout
            .map(|l| {
                l.lists
                    .iter()
                    .filter(|list| !list.is_hidden())
                    .flat_map(|list| list.logical_entries(&data))
                    .collect()
            })
            .unwrap_or_else(|| data.places.to_vec());
        let ui = shell.ui();
        let view = ui.global::<AutoBattleView>();
        let say = ui.global::<BuildWords>();
        let rows: Vec<LibraryRow> = draft.with_words(shell, |words| {
            self.rows
                .iter()
                .map(|&chip| {
                    let record = content.chip(chip);
                    let copies = visible_entries.iter().filter(|e| **e == Entry::Chip(chip)).count() as i32;
                    // (One the build's ruleset holds back here is greyed and says so: it can't be put in,
                    // docs/design/app-ui.md §2.68. Unrecordable ABD chips stay pickable but carry a warning;
                    // a chip already placed elsewhere in a `unique` list cannot be added a second time.)
                    let banned = !draft.allows(auto::PLACES_FIELD, chip.0);
                    let duplicate_in_unique = active_slot.is_some_and(|(list, active_idx, _)| {
                        list.unique
                            && active_entries
                                .iter()
                                .enumerate()
                                .any(|(idx, e)| idx != active_idx && *e == Entry::Chip(chip))
                    });
                    let illegal = layout.is_some_and(|l| l.is_unrecordable(chip));
                    let (note, refused, warn) = if banned {
                        (say.invoke_not_allowed_here(), true, false)
                    } else if duplicate_in_unique {
                        (view.invoke_already_placed(), true, false)
                    } else if illegal && copies > 0 {
                        (view.invoke_illegal_in_places(copies), false, true)
                    } else if illegal {
                        (view.invoke_illegal_data(), false, true)
                    } else if copies > 0 {
                        (view.invoke_in_places(copies), false, false)
                    } else {
                        (Default::default(), false, false)
                    };
                    LibraryRow {
                        icon: draft.kit.pictures.icon(chip),
                        name: words.names.chip(chip).into(),
                        kind: kind(record.class),
                        note,
                        refused,
                        warn,
                        megabytes: if record.mb > 0 { say.invoke_megabytes(record.mb as i32) } else { Default::default() },
                        attack: build::chip_attack(&content, draft.checked.given(), chip).display().unwrap_or_default().into(),
                        element: draft.kit.pictures.chip_element(chip, shell.settings.hd_chip_art),
                        code: Default::default(),
                        codes: Default::default(),
                        active_code: 0,
                        code_run_pa: false,
                        version: draft.kit.version_tag_of(words.names, Registry::Chip, &Item::of(chip.0)),
                        // ABD ignores MegaMan's Light/Dark alignment restriction.
                        align: saito_ui::ChipAlign::None,
                    }
                })
                .collect()
        });
        view.set_chips(ModelRc::new(VecModel::from(rows)));
        view.set_search(self.search.as_str().into());
        view.set_sort(self.sort as i32);
        view.set_descending(self.descending);
        view.set_in_library(self.in_library);
        view.set_on_placed(self.on_placed(shell, draft));
    }

    /// The strip: the chip under the cursor, a place's or a row's, and what the rules have against a place; while the
    /// pointer is on one, that one.
    fn show_detail(&self, shell: &Shell, draft: &Draft) {
        let content = draft.content();
        let data = Data::of_side(content, draft.side());
        let hovered = self.hovered.filter(|h| match *h {
            Described::Place(i) => i < data.places.len(),
            Described::Row(r) => r < self.rows.len(),
        });
        // (Why the last chip wasn't put in is the focused place's.)
        let notice = if hovered.is_some_and(|h| Some(h) != self.described) { None } else { self.notice.clone() };
        let chip = match hovered.or(self.described) {
            Some(Described::Place(i)) if self.preview => self.preview_chips.get(&i).copied(),
            Some(Described::Place(i)) => match AutoBattle::slot_entry(draft, &data, i) {
                Entry::Chip(c) => Some(c),
                _ => None,
            },
            Some(Described::Row(r)) => self.rows.get(r).copied(),
            None => None,
        };
        // (What the build's problems have against the place described, then what is against the data and about no place:
        // said where nothing was refused, docs/design/app-ui.md §2.66.)
        let fault = match hovered.or(self.described) {
            Some(Described::Place(i)) => draft.line(shell, AutoBattle::problems(draft, i).chain(AutoBattle::unplaced(draft, data.places.len()))),
            _ => String::new(),
        };
        let ui = shell.ui();
        let say = ui.global::<BuildWords>();
        let data_warn = AutoBattle::data_warning(shell, draft, &data);
        let detail = draft.with_words(shell, |words| {
            // (Why what was asked of the place wasn't done: the strip's refusal, said before what is against it.)
            let problem = notice.unwrap_or_default();
            let Some(chip) = chip else {
                return ChipDetail { problem: problem.into(), fault: fault.into(), warning: data_warn.clone(), ..Default::default() };
            };
            let record = content.chip(chip);
            let dark = record.flags.has(saito_battle::content::ChipFlags::DARK);
            let mut facts = vec![say.invoke_class(kind(record.class), dark), say.invoke_megabytes(record.mb as i32)];
            if let Some(attack) = build::chip_attack(content, draft.checked.given(), chip).display() {
                facts.push(say.invoke_attack(attack.into()));
            }
            let key = &content.defs.chip(chip).key;
            let get = |s: &saito_battle::content::strings::Strings| s.chip(key).and_then(|c| c.description.clone());
            let description = words.names.strings.and_then(get).or_else(|| get(&content.strings)).map(|d| crate::games::one_line(&d)).unwrap_or_default();
            let warning = if draft.kit.auto_layout().is_some_and(|l| l.is_unrecordable(chip)) {
                ui.global::<AutoBattleView>().invoke_illegal_detail()
            } else {
                data_warn.clone()
            };
            ChipDetail {
                there: true,
                art: draft.kit.pictures.art(chip, shell.settings.hd_chip_art),
                name: words.names.chip(chip).into(),
                kind: kind(record.class),
                description: description.into(),
                element: draft.kit.pictures.chip_element(chip, shell.settings.hd_chip_art),
                facts: ModelRc::new(VecModel::from(facts)),
                problem: problem.into(),
                fault: fault.into(),
                warning,
                ..Default::default()
            }
        });
        ui.global::<AutoBattleView>().set_detail(detail);
    }

    fn changed(&mut self, shell: &Shell, draft: &mut Draft) {
        self.list(shell, draft);
        self.show_places(shell, draft);
        self.show_library(shell, draft);
        self.show_detail(shell, draft);
    }

    /// The cursor is on place `i`: it is the one being filled. A place of a list that holds other chips than the last
    /// one's has its library of them, from its first row.
    fn on_place(&mut self, shell: &mut Shell, draft: &mut Draft, i: usize) {
        let clamped = i.min(auto::PLACES - 1);
        self.place = Some(clamped);
        self.suppress_place_focus = false;
        self.in_library = false;
        self.described = Some(Described::Place(clamped));
        self.notice = None;
        let ui = shell.ui();
        let view = ui.global::<AutoBattleView>();
        view.set_place(clamped as i32);
        view.set_in_library(false);
        // (Confirm on a place goes to the library, whatever it holds.)
        view.set_on_placed(false);
        let switched_list = self.chips_for != Some(self.holds(draft));
        if switched_list {
            self.row = 0;
            self.list(shell, draft);
        }
        self.show_library(shell, draft);
        if switched_list {
            shell.nav.list_to_top(&ui, "lib.rows");
        }
        self.show_detail(shell, draft);
    }

    /// Put row `row`'s chip in the place being filled, and jump to the next empty place:
    /// forward first, then backward; if every place is filled, clear the selection (`S-169`).
    /// A chip the rules refuse there isn't put: its row shakes, and the strip says why.
    fn put(&mut self, shell: &mut Shell, draft: &mut Draft, row: usize) {
        let Some(&chip) = self.rows.get(row) else { return };
        let Some(place) = self.place else {
            let ui = shell.ui();
            let view = ui.global::<AutoBattleView>();
            self.refused += 1;
            view.set_refused(row as i32);
            view.set_refused_place(-1);
            view.set_refused_seq(self.refused);
            shell.sound.play(Cue::Refused);
            return;
        };
        // (The chip the place holds already: taken out again, from where the cursor is; it flies back to its row.)
        let data = Data::of_side(draft.content(), draft.side());
        if AutoBattle::slot_entry(draft, &data, place) == Entry::Chip(chip) {
            let (icon, name) = draft.with_words(shell, |w| (draft.kit.pictures.icon(chip), w.names.chip(chip)));
            shell.fly(("places.place", place as i32), ("lib.rows", row as i32), icon, &name);
            self.remove(shell, draft, place);
            return self.leave_library(shell);
        }
        if self.put_in(shell, draft, row, place) {
            self.next(shell, draft, place);
        }
    }

    /// Row `row`'s chip dragged onto place `to`: put in it, in place of what it held, as a click puts one in the place
    /// being filled, and the place is then the one marked. A chip the rules refuse there isn't put (its row shakes, the
    /// strip says why), and the place being filled stays as it was.
    fn fill(&mut self, shell: &mut Shell, draft: &mut Draft, row: usize, to: usize) {
        let Some(&chip) = self.rows.get(row) else { return };
        let data = Data::of_side(draft.content(), draft.side());
        if AutoBattle::slot_entry(draft, &data, to) == Entry::Chip(chip) || !self.put_in(shell, draft, row, to) {
            return;
        }
        self.place = Some(to);
        self.notice = None;
        self.changed(shell, draft);
        self.leave_library(shell);
    }

    /// Put row `row`'s chip in place `place`: whether it went in. A chip the rules refuse there, or the build's
    /// ruleset, isn't put: its row shakes, and the strip says why.
    fn put_in(&mut self, shell: &mut Shell, draft: &mut Draft, row: usize, place: usize) -> bool {
        let Some(&chip) = self.rows.get(row) else { return false };
        let ui = shell.ui();
        let view = ui.global::<AutoBattleView>();
        let refuse = |tab: &mut AutoBattle, shell: &mut Shell, draft: &mut Draft, why: String| {
            tab.refused += 1;
            view.set_refused(row as i32);
            view.set_refused_place(-1);
            view.set_refused_seq(tab.refused);
            shell.sound.play(Cue::Refused);
            tab.notice = Some(why);
            tab.show_detail(shell, draft);
        };
        // (One the build's ruleset holds back here isn't put: docs/design/app-ui.md §2.68.)
        if !draft.allows(auto::PLACES_FIELD, chip.0) {
            refuse(self, shell, draft, ui.global::<BuildWords>().invoke_not_allowed_here().to_string());
            return false;
        }
        let Some(layout) = draft.kit.auto_layout().cloned() else { return false };
        let range = AutoBattle::slot_range(draft, place);
        let before = draft.side().clone();
        let field = Some(auto::PLACES_FIELD);
        let had: Vec<String> = draft
            .checked
            .problems
            .iter()
            .filter(|p| p.field.as_deref() == field && p.entry.is_some_and(|e| range.contains(&e)))
            .map(|p| p.text.clone())
            .collect();
        if !draft.edit(|content, side| auto::put_slot(content, side, &layout, place, chip)) {
            shell.sound.play(Cue::Refused);
            return false;
        }
        // (What the game's rules have against it there: a ruleset's problem is another place's chip's, which this one
        // didn't bring.)
        let against = draft
            .checked
            .problems
            .iter()
            .find(|p| p.field.as_deref() == field && p.entry.is_some_and(|e| range.contains(&e)) && !p.what.of_ruleset() && !had.contains(&p.text))
            .cloned();
        if let Some(problem) = against {
            draft.edit(|_, side| {
                *side = before;
                true
            });
            let why = draft.with_words(shell, |w| w.problem(&problem));
            refuse(self, shell, draft, why);
            return false;
        }
        let (icon, name) = draft.with_words(shell, |w| (draft.kit.pictures.icon(chip), w.names.chip(chip)));
        shell.fly(("lib.rows", row as i32), ("places.place", place as i32), icon, &name);
        self.landed += 1;
        let (column, r) = self.at.get(place).copied().unwrap_or_default();
        view.set_landed_column(column);
        view.set_landed_row(r);
        view.set_landed_seq(self.landed);
        shell.sound.play(Cue::Pick);
        true
    }

    /// Library row `row`'s chip dragged to `at` (the window's point): its ghost under the pointer, and the place it
    /// would go in outlined (none shift); none off the places.
    fn drag_in(&mut self, shell: &Shell, draft: &Draft, row: usize, at: i32) {
        if let Some(&chip) = self.rows.get(row)
            && self.ghost != Some(chip)
        {
            self.ghost = Some(chip);
            let cell = draft.with_words(shell, |words| AutoBattle::cell(draft, words, Entry::Chip(chip), false, shell.settings.hd_chip_art));
            shell.ui().global::<AutoBattleView>().set_lifted(PlaceLine { chip: cell, place: -1, ..Default::default() });
        }
        let to = editor::nearest(shell, "places.place", self.editable.iter().copied(), editor::pointer_at(at), Some("places."));
        editor::show_landing(shell, "places.", to, true);
    }

    /// On to the next empty place (forward first, then backward; none if every editable place is filled),
    /// back from the library (`S-169`).
    fn next(&mut self, shell: &mut Shell, draft: &mut Draft, filled: usize) {
        let data = Data::of_side(draft.content(), draft.side());
        let next = next_empty_place(&self.editable, filled, |p| AutoBattle::slot_entry(draft, &data, p) == Entry::Empty);
        self.place = next;
        self.notice = None;
        match next {
            Some(_) => {
                self.changed(shell, draft);
                self.leave_library(shell);
            }
            None => {
                self.in_library = false;
                self.described = Some(Described::Place(filled));
                self.changed(shell, draft);
                self.leave_library_full(shell);
            }
        }
    }

    /// Back from the library to the place being filled.
    fn leave_library(&mut self, shell: &mut Shell) {
        let Some(place) = self.place else {
            return self.leave_library_full(shell);
        };
        let ui = shell.ui();
        let view = ui.global::<AutoBattleView>();
        if view.get_sheet() {
            view.set_sheet(false);
            shell.nav.close("lib.");
        }
        self.in_library = false;
        self.described = Some(Described::Place(place));
        view.set_in_library(false);
        view.set_on_placed(false);
        shell.nav.focus("places.place", place as i32);
    }

    /// Leave the library after filling the final empty place: close the phone sheet if open and leave
    /// no place marked (`S-169`).
    fn leave_library_full(&mut self, shell: &mut Shell) {
        let ui = shell.ui();
        let view = ui.global::<AutoBattleView>();
        if view.get_sheet() {
            view.set_sheet(false);
            self.suppress_place_focus = true;
            shell.nav.close("lib.");
        }
        self.in_library = false;
        view.set_in_library(false);
        view.set_on_placed(false);
        view.set_place(-1);
    }

    /// Empty place `i`.
    fn remove(&mut self, shell: &mut Shell, draft: &mut Draft, i: usize) {
        let Some(layout) = draft.kit.auto_layout().cloned() else { return };
        if draft.edit(|content, side| auto::empty_slot(content, side, &layout, i)) {
            if self.place.is_none() {
                self.place = Some(i);
            }
            shell.sound.play(Cue::Back);
            self.changed(shell, draft);
        } else {
            shell.sound.play(Cue::Refused);
        }
    }

    /// FIX: normalize legacy/illegal ABD data (clear `first` and align `standard` to 4x-2x-1x).
    fn fix(&mut self, shell: &mut Shell, draft: &mut Draft) {
        let Some(layout) = draft.kit.auto_layout().cloned() else { return };
        self.notice = None;
        if draft.edit(|content, side| auto::normalize(content, side, &layout)) {
            shell.sound.play(Cue::Pick);
        }
        self.changed(shell, draft);
        if let Some(place) = self.place {
            shell.nav.focus("places.place", place as i32);
        }
    }

    /// CLEAR, answered: every place emptied, as one change (`Edit::Clear`). The cursor goes to the place being filled.
    fn clear(&mut self, shell: &mut Shell, draft: &mut Draft) {
        self.notice = None;
        let target = self.place.or_else(|| self.editable.first().copied()).unwrap_or(0);
        self.place = Some(target);
        if draft.edit(|content, side| auto::update(content, side, Edit::Clear)) {
            shell.sound.play(Cue::Back);
        }
        self.changed(shell, draft);
        shell.nav.focus("places.place", target as i32);
    }

    /// The list place `place` is in (where the game lays out none, all are one).
    fn list_of(draft: &Draft, place: usize) -> Option<usize> {
        draft.kit.auto_layout().and_then(|l| l.lists.iter().position(|list| list.places().contains(&place)))
    }

    /// Where place `from`'s chip dragged to `at` (the window's point) would land: the place under the pointer, and
    /// whether it is another list's (the two trade what they hold); none off the places.
    fn drop_at(&self, shell: &Shell, draft: &Draft, from: usize, at: i32) -> Option<(usize, bool)> {
        let to = editor::nearest(shell, "places.place", self.editable.iter().copied(), editor::pointer_at(at), Some("places."))?;
        Some((to, AutoBattle::list_of(draft, to) != AutoBattle::list_of(draft, from)))
    }

    /// A drag of place `from` begun or moved on: the place, as the row under the pointer shows it (with the number of
    /// the place it would land in), and where it would land.
    fn drag_over(&mut self, shell: &Shell, draft: &Draft, from: usize, at: i32) {
        self.ghost = None;
        let ui = shell.ui();
        let view = ui.global::<AutoBattleView>();
        let drop = self.drop_at(shell, draft, from, at);
        let lines = view.get_lines();
        let line = |place: usize| lines.iter().find(|l| !l.title && l.place == place as i32);
        if let Some(mut lifted) = line(from) {
            if let Some(dest) = drop.and_then(|d| line(d.0)) {
                lifted.number = dest.number;
                lifted.badge = dest.badge;
            }
            view.set_lifted(lifted);
        }
        if editor::over_library(shell, at) {
            return editor::show_remove(shell);
        }
        editor::show_drop(shell, drop.map(|d| d.0), drop.is_some_and(|d| d.1));
    }

    /// Place `from`'s chip let go over place `to`: moved there within its list, or traded with another list's, unless
    /// the rules refuse a chip where it would go (then it shakes, and the strip says why).
    fn reorder(&mut self, shell: &mut Shell, draft: &mut Draft, from: usize, to: usize, swap: bool) {
        let Some(layout) = draft.kit.auto_layout().cloned() else { return };
        let before = draft.side().clone();
        let field = Some(auto::PLACES_FIELD);
        let had: Vec<String> = draft.checked.problems.iter().filter(|p| p.field.as_deref() == field).map(|p| p.text.clone()).collect();
        let changed = draft.edit(|content, side| {
            if swap {
                auto::swap_slot(content, side, &layout, from, to)
            } else {
                auto::move_slot(content, side, &layout, from, to)
            }
        });
        if !changed {
            return;
        }
        let ui = shell.ui();
        let view = ui.global::<AutoBattleView>();
        // (Within a list nothing is refused: its places hold the same chips. Across, each place the trade fills is
        // held to what the rules let it hold.)
        let from_range = AutoBattle::slot_range(draft, from);
        let to_range = AutoBattle::slot_range(draft, to);
        let against = draft
            .checked
            .problems
            .iter()
            .find(|p| {
                p.field.as_deref() == field
                    && p.entry.is_some_and(|e| from_range.contains(&e) || to_range.contains(&e))
                    && !p.what.of_ruleset()
                    && !had.contains(&p.text)
            })
            .cloned();
        if let Some(problem) = against.filter(|_| swap) {
            draft.edit(|_, side| {
                *side = before;
                true
            });
            self.refused += 1;
            view.set_refused(-1);
            view.set_refused_place(from as i32);
            view.set_refused_seq(self.refused);
            shell.sound.play(Cue::Refused);
            self.notice = Some(draft.with_words(shell, |w| w.problem(&problem)));
            return self.show_detail(shell, draft);
        }
        shell.sound.play(Cue::Pick);
        self.place = Some(to);
        self.described = Some(Described::Place(to));
        self.notice = None;
        self.changed(shell, draft);
        self.landed += 1;
        let (column, r) = self.at.get(to).copied().unwrap_or_default();
        view.set_landed_column(column);
        view.set_landed_row(r);
        view.set_landed_seq(self.landed);
        shell.nav.focus("places.place", to as i32);
    }

    fn focused_place(shell: &Shell) -> Option<usize> {
        shell.nav.focused().filter(|k| k.id == "places.place").map(|k| k.index.max(0) as usize)
    }
}

impl Tab for AutoBattle {
    fn id(&self) -> EditorTab {
        EditorTab::AutoBattle
    }

    /// The data's places (its records are none of a build's: the rules' default, nothing learned).
    fn fields(&self, _content: &Content) -> Vec<String> {
        vec![auto::PLACES_FIELD.into()]
    }

    fn own_navi_only(&self) -> bool {
        true
    }

    fn main(&self) -> &'static str {
        "places.place"
    }

    fn cursor(&self) -> Option<usize> {
        self.place
    }

    fn restore_cursor(&mut self, _draft: &Draft, _other_side: &saito_match::Side, cursor: Option<usize>, _is_undo: bool) {
        if let Some(place) = cursor {
            let clamped = place.min(auto::PLACES - 1);
            self.place = Some(clamped);
            self.described = Some(Described::Place(clamped));
            self.in_library = false;
        }
    }

    fn show(&mut self, shell: &mut Shell, draft: &mut Draft) {
        if self.described.is_none()
            && let Some(place) = self.place
        {
            self.described = Some(Described::Place(place));
        }
        // (A phone turned sideways has the library beside the places: its sheet shuts.)
        if !shell.scale.phone && shell.ui().global::<AutoBattleView>().get_sheet() {
            self.leave_library(shell);
        }
        self.changed(shell, draft);
    }

    fn hide(&mut self, shell: &mut Shell, _draft: &mut Draft) {
        self.notice = None;
        self.hovered = None;
        self.preview = false;
        let ui = shell.ui();
        let view = ui.global::<AutoBattleView>();
        view.set_preview(false);
        if view.get_sheet() {
            view.set_sheet(false);
            shell.nav.close("lib.");
        }
        if view.get_guide() {
            view.set_guide(false);
            shell.nav.close("abd-guide.");
        }
    }

    fn activate(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, index: i32) {
        let ui = shell.ui();
        let view = ui.global::<AutoBattleView>();
        match id {
            "places.place" => {
                self.on_place(shell, draft, index.max(0) as usize);
                if self.preview {
                    return;
                }
                self.in_library = true;
                view.set_in_library(true);
                let row = self.row.min(self.rows.len().saturating_sub(1)) as i32;
                let to = if self.rows.is_empty() { crate::nav::Key::new("lib.search", 0) } else { crate::nav::Key::new("lib.rows", row) };
                if shell.scale.phone {
                    view.set_sheet(true);
                    shell.nav.open("lib.", to);
                } else {
                    shell.nav.focus(&to.id, to.index);
                }
            }
            "lib.rows" if !self.preview => self.put(shell, draft, index.max(0) as usize),
            "lib.sort" if !self.preview => {
                let options = view.get_sorts().iter().map(|s| s.to_string()).collect();
                shell.pick(id, 0, options, self.sort);
            }
            "lib.direction" if !self.preview => {
                self.descending = !self.descending;
                self.row = 0;
                self.changed(shell, draft);
                shell.nav.list_to_top(&ui, "lib.rows");
            }
            "lib.search-fuzzy" | "lib.search-desc" if !self.preview => {
                if id == "lib.search-fuzzy" {
                    shell.set_search_fuzzy_multilang(!shell.settings.search_fuzzy_multilang);
                } else {
                    shell.set_search_match_description(!shell.settings.search_match_description);
                }
                self.row = 0;
                shell.sound.play(Cue::Pick);
                self.changed(shell, draft);
                shell.nav.list_to_top(&ui, "lib.rows");
            }
            "lib.remove" if !self.preview => {
                if let Some(place) = self.place {
                    self.remove(shell, draft, place);
                }
                self.leave_library(shell);
            }
            "lib.close" => self.leave_library(shell),
            "abd.preview" => {
                let can_preview = draft.abd_mode != saito_match::AbdMode::Original && saito_match::abd_mode::supported(&draft.kit.game);
                if !can_preview {
                    return;
                }
                if !self.preview && (self.in_library || view.get_sheet()) {
                    self.leave_library(shell);
                }
                self.preview = !self.preview;
                self.notice = None;
                shell.sound.play(if self.preview { Cue::Pick } else { Cue::Back });
                self.changed(shell, draft);
                if let Some(place) = self.place {
                    shell.nav.focus("places.place", place as i32);
                }
            }
            "abd.apply-ds" => {
                if draft.abd_mode != saito_match::AbdMode::DoubleTeamDs || draft.kit.game != "exe5" {
                    return;
                }
                let changed = draft.edit(|content, side| {
                    let sorted = saito_match::abd_mode::transform_side(content, "exe5", saito_match::AbdMode::DoubleTeamDs, side);
                    if sorted == *side {
                        false
                    } else {
                        *side = sorted;
                        true
                    }
                });
                self.preview = false;
                self.notice = None;
                shell.sound.play(if changed { Cue::Pick } else { Cue::Back });
                self.changed(shell, draft);
                if let Some(place) = self.place {
                    shell.nav.focus("places.place", place as i32);
                }
            }
            "abd.guide" => {
                view.set_guide(true);
                shell.nav.open("abd-guide.", crate::nav::Key::new("abd-guide.close", 0));
                shell.sound.play(Cue::Pick);
            }
            "abd-guide.close" => {
                if view.get_guide() {
                    view.set_guide(false);
                    shell.nav.close("abd-guide.");
                    shell.sound.play(Cue::Back);
                }
            }
            "fix" if !self.preview => self.fix(shell, draft),
            "clear" if !self.preview => {
                let empty = Data::of_side(draft.content(), draft.side()).entries() == 0;
                editor::ask_clear(shell, view.get_clear_question(), empty);
            }
            _ => {}
        }
    }

    fn step(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, _index: i32, by: i32) {
        if id == "lib.sort" {
            self.sort = (self.sort as i32 + by).rem_euclid(SORTS.len() as i32) as usize;
            self.row = 0;
            self.changed(shell, draft);
            let ui = shell.ui();
            shell.nav.list_to_top(&ui, "lib.rows");
        }
    }

    fn choose(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, index: i32, choice: i32) {
        if self.preview {
            return;
        }
        match id {
            "lib.sort" => {
                self.sort = (choice.max(0) as usize).min(SORTS.len() - 1);
                self.row = 0;
                self.changed(shell, draft);
                let ui = shell.ui();
                shell.nav.list_to_top(&ui, "lib.rows");
            }
            // A place's chip dragged: where it would land; let go there, it moves (over the library, the place is
            // emptied; elsewhere off the places, it goes back).
            "drag-over" if index >= 0 => self.drag_over(shell, draft, index as usize, choice),
            "drag-drop" if index >= 0 => {
                editor::show_drop(shell, None, false);
                if editor::over_library(shell, choice) {
                    self.remove(shell, draft, index as usize);
                } else if let Some((to, swap)) = self.drop_at(shell, draft, index as usize, choice).filter(|d| d.0 != index as usize) {
                    self.reorder(shell, draft, index as usize, to, swap);
                }
            }
            // A library's chip dragged: the place it would go in, in place of what it holds; let go there, it goes in,
            // as a click puts it in the place being filled; anywhere else, nothing.
            "drag-in-over" if index >= 0 => self.drag_in(shell, draft, index as usize, choice),
            "drag-in-drop" if index >= 0 => {
                editor::show_drop(shell, None, false);
                self.ghost = None;
                let to = editor::nearest(shell, "places.place", self.editable.iter().copied(), editor::pointer_at(choice), Some("places."));
                if let Some(to) = to {
                    self.fill(shell, draft, index as usize, to);
                }
            }
            _ => {}
        }
    }

    fn edit(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, _index: i32, text: &str, _done: bool) {
        if id == "lib.search" {
            self.search = text.chars().filter(|c| !c.is_control()).take(SEARCH_LENGTH).collect();
            self.changed(shell, draft);
            // (What the search finds is shown from its top.)
            let ui = shell.ui();
            shell.nav.list_to_top(&ui, "lib.rows");
        }
    }

    /// The pointer on a place or a row of the library: the strip describes its chip.
    fn hovered(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, index: i32, on: bool) {
        let what = match id {
            "places.place" => Described::Place(index.max(0) as usize),
            "lib.rows" => Described::Row(index.max(0) as usize),
            _ => return,
        };
        if editor::hover(&mut self.hovered, what, on) {
            self.show_detail(shell, draft);
        }
    }

    /// (The strip follows the focus, the last thing moved, until the pointer goes onto another row.)
    fn focused(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, index: i32) {
        if self.hovered.take().is_some() && !matches!(id, "places.place" | "lib.rows") {
            self.show_detail(shell, draft);
        }
        let ui = shell.ui();
        let view = ui.global::<AutoBattleView>();
        match id {
            "places.place" => {
                if self.suppress_place_focus {
                    self.suppress_place_focus = false;
                } else {
                    self.on_place(shell, draft, index.max(0) as usize);
                }
            }
            "lib.rows" => {
                self.in_library = true;
                self.row = index.max(0) as usize;
                self.described = Some(Described::Row(self.row));
                self.notice = None;
                view.set_in_library(true);
                view.set_on_placed(self.on_placed(shell, draft));
                self.show_detail(shell, draft);
            }
            id if id.starts_with("lib.") => {
                view.set_on_placed(false);
                self.in_library = true;
                view.set_in_library(true);
            }
            _ => {}
        }
    }

    /// X, CLEAR.
    fn key(&mut self, shell: &mut Shell, draft: &mut Draft, key: &KeyPress) -> bool {
        if !self.preview && editor::clear_key(shell, key) {
            self.activate(shell, draft, "clear", 0);
            return true;
        }
        false
    }

    /// Delete empties the place.
    fn action(&mut self, shell: &mut Shell, draft: &mut Draft, action: Action) -> bool {
        if self.preview {
            return false;
        }
        match (action, AutoBattle::focused_place(shell)) {
            (Action::Delete, Some(i)) => self.remove(shell, draft, i),
            // (In the library, Del on the chip the place holds takes it out, as Confirm does.)
            (Action::Delete, None) if self.on_placed(shell, draft) => self.put(shell, draft, self.row),
            _ => return false,
        }
        true
    }

    /// Esc closes the ABD guide dialog, exits Battle Preview, or leaves the library back to the place being filled.
    fn back(&mut self, shell: &mut Shell, draft: &mut Draft) -> bool {
        let ui = shell.ui();
        let view = ui.global::<AutoBattleView>();
        if view.get_guide() {
            view.set_guide(false);
            shell.nav.close("abd-guide.");
            shell.sound.play(Cue::Back);
            return true;
        }
        if self.preview {
            self.preview = false;
            self.notice = None;
            shell.sound.play(Cue::Back);
            self.changed(shell, draft);
            if let Some(place) = self.place {
                shell.nav.focus("places.place", place as i32);
            }
            return true;
        }
        if shell.nav.focused().is_some_and(|k| k.id.starts_with("lib.")) || view.get_sheet() {
            if self.place.is_none()
                && let Some(&first) = self.editable.first()
            {
                self.place = Some(first);
            }
            self.leave_library(shell);
            return true;
        }
        false
    }

    fn answered(&mut self, shell: &mut Shell, draft: &mut Draft, tag: &str, choice: usize) {
        if editor::cleared(tag, choice) {
            self.clear(shell, draft);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::next_empty_place;

    #[test]
    fn next_empty_place_prefers_forward_then_backward_then_none() {
        let editable = [0, 4, 8, 12, 16, 20];
        let mut filled = [true; 21];
        filled[4] = false;
        filled[8] = false;
        // Filling 12: no empty places after 12, scans backward to 8, then 4, then None.
        assert_eq!(next_empty_place(&editable, 12, |p| !filled[p]), Some(8));
        filled[8] = true;
        assert_eq!(next_empty_place(&editable, 8, |p| !filled[p]), Some(4));
        filled[4] = true;
        assert_eq!(next_empty_place(&editable, 4, |p| !filled[p]), None);

        // Forward empty place takes precedence over backward empty place.
        filled[0] = false;
        filled[20] = false;
        assert_eq!(next_empty_place(&editable, 8, |p| !filled[p]), Some(20));
        filled[20] = true;
        assert_eq!(next_empty_place(&editable, 20, |p| !filled[p]), Some(0));
    }
}
