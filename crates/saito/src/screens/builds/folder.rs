//! The Folder tab of a build's editor (docs/design/app-ui.md §6, "Folder"; §2 items 11 to 14).
//!
//! Everything it says of the folder is the game's rules' (saito-match): the limits and what the folder holds
//! against them and why each chip can't go in (`folders::View`, asked once for a folder as it stands and read
//! for every row), what is wrong with an entry (`folders::about_entry`), whether an entry can be the Regular
//! chip or a tag chip (`Checked::mark_problems`), the library's chips and their sorts (`build::library`,
//! `build::sorted`). The build's ruleset keeps out a chip it holds back (docs/design/app-ui.md §2.68): its
//! library row is greyed and says "Not allowed" at its end, and putting it in is refused as the rules' refusals are.
//! A build that holds one all the same (made under another ruleset) has each entry of it as its problem
//! (`Wrong::NotAllowed`, about every copy).
//!
//! **Enter on an entry goes to the library; Enter on a row puts that chip in the entry and goes on to the next
//! entry.** A chip put in takes the place of the entry's own, so a row's reason is asked of the folder without
//! the entry being filled: with the folder whole, a row still says only what would keep its chip out.
//!
//! **R** makes the entry under the cursor the Regular chip (or no longer), **T** tags it: the first T marks
//! one entry and the second its pair, and the two are the build's tag chips once the rules take them. **Del**
//! takes the entry's chip out. A mark the rules refuse isn't made, and the strip says why. **CLEAR** at the right end of
//! the folder's header (or **X**; docs/design/app-ui.md §2.71) empties every entry, the Regular and tag marks with
//! them, as one change, asked first (`editor::ask_clear`).
//!
//! **The mouse:** a click on an entry marks it (the focus stays on it); a right click takes its chip out, as Del does.
//! An entry dragged to another place moves there, those between shifting toward where it was, its Regular and tag
//! marks with it (`FolderEdit::Move`); dragged onto the library, its chip is taken out. A library's row dragged onto an
//! entry puts its chip in that entry, in place of what it held, as a click would put it in the marked one (refused as
//! a click's is); the entry is then the one marked.

use crate::builds::chip_align;
use crate::builds::edit::{self, FolderEdit};
use crate::builds::overview::chip_cell;
use crate::builds::search::{MAX_QUERY_LEN, Query, Tier};
use crate::builds::words::{Words, kind};
use crate::input::{Action, KeyPress};
use crate::screens::builds::editor::{self, Draft, Tab};
use crate::screens::builds::pa_recipes::{
    self, EffectivePaLimit, ImportBlock, ImportWarn, PaEntry, PaFillMode, VariantKind,
};
use crate::shell::Shell;
use crate::sound::Cue;
use saito_battle::Content;
use saito_battle::content::{ChipClass, ChipCode, ChipFlags, PlayerFact, Recipe};
use saito_battle::custom::FolderChip;
use saito_battle::setup::PaLimit;
use saito_content_api::{ChipHandle, Registry};
use saito_match::build::{self, ChipInfo, Sort};
use saito_match::check::Problem;
use saito_match::folders::{self, View};
use saito_match::ruleset::Item;
use saito_match::{Folder as Chips, Wrong};
use saito_ui::{
    AlignFilterOption, ChipAlign, ChipCell, ChipDetail, ChipMark, CodePill, EditorTab, FolderCounts, FolderView, LibraryRow, PaIngredient, PaRow,
};
use i_slint_backend_winit::winit::keyboard::KeyCode;
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::collections::{HashMap, HashSet};

/// The sorts, in the order the library's select lists them (the UI's `FolderView.sorts`).
const SORTS: [Sort; 6] = [Sort::Library, Sort::Name, Sort::Code, Sort::Mb, Sort::Element, Sort::Attack];

/// The folder's sorts, in the order the picker lists them (the UI's `FolderView.folder-sorts`).
#[derive(Clone, Copy)]
enum FolderSort {
    Id,
    Code,
    Name,
    Attack,
    Element,
    Mb,
    Count,
}

const FOLDER_SORTS: [FolderSort; 7] = [
    FolderSort::Id,
    FolderSort::Code,
    FolderSort::Name,
    FolderSort::Attack,
    FolderSort::Element,
    FolderSort::Mb,
    FolderSort::Count,
];

// Keep the original translation index alongside each visible sort. Picker positions and
// keyboard steps use the filtered order, including the two directions after the folder sorts.
fn library_sorts(has_codes: bool) -> impl Iterator<Item = (usize, Sort)> {
    SORTS.into_iter().enumerate().filter(move |&(_, sort)| has_codes || sort != Sort::Code)
}

fn folder_sorts(has_codes: bool) -> impl Iterator<Item = (usize, FolderSort)> {
    FOLDER_SORTS.into_iter().enumerate().filter(move |&(_, sort)| has_codes || !matches!(sort, FolderSort::Code))
}

/// The most letters a search has.
const SEARCH_LENGTH: usize = MAX_QUERY_LEN;

/// Filter dimension used to combine multi-selected pills: OR within the same group, AND across groups.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FilterGroup {
    Class,
    Align,
}

/// Quick multi-select class / alignment / dark chip filter pill in the Folder library (`S-178`, `S-198`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AlignFilter {
    Standard,
    Mega,
    Giga,
    Navi,
    Neutral,
    Light,
    Dark,
    Exe3Dark,
    DarkChip,
}

impl AlignFilter {
    fn for_game(game: &str) -> &'static [Self] {
        match game {
            "exe1" | "exe2" | oss_compat::ROOT => &[Self::Standard, Self::Navi],
            "exe3" => &[Self::Standard, Self::Mega, Self::Giga, Self::Exe3Dark],
            "exe4" => &[Self::Standard, Self::Mega, Self::Giga, Self::Neutral, Self::Light, Self::Dark],
            "exe5" => &[Self::Standard, Self::Mega, Self::Giga, Self::Neutral, Self::Light, Self::Dark, Self::DarkChip],
            _ => &[Self::Standard, Self::Mega, Self::Giga],
        }
    }

    fn has_align_hints(game: &str) -> bool {
        matches!(game, "exe3" | "exe4" | "exe5")
    }

    fn group(self) -> FilterGroup {
        match self {
            Self::Standard | Self::Mega | Self::Giga | Self::Navi | Self::DarkChip => FilterGroup::Class,
            Self::Neutral | Self::Light | Self::Dark | Self::Exe3Dark => FilterGroup::Align,
        }
    }

    fn matches(self, content: &Content, game: &str, chip: ChipHandle) -> bool {
        let record = content.chip(chip);
        let is_dark_flag = record.flags.has(ChipFlags::DARK);
        match self {
            Self::Standard => match game {
                "exe1" | "exe2" | oss_compat::ROOT => record.class == ChipClass::Standard && !record.flags.has(ChipFlags::NAVI),
                _ => record.class == ChipClass::Standard && !is_dark_flag,
            },
            Self::Mega => record.class == ChipClass::Mega && !is_dark_flag,
            Self::Giga => record.class == ChipClass::Giga && !is_dark_flag,
            Self::Navi => record.flags.has(ChipFlags::NAVI) || record.class == ChipClass::Mega,
            Self::Neutral => chip_align(content, game, chip) == ChipAlign::None,
            Self::Light => chip_align(content, game, chip) == ChipAlign::Light,
            Self::Dark => chip_align(content, game, chip) == ChipAlign::Dark,
            Self::Exe3Dark => chip_align(content, game, chip) == ChipAlign::Exe3Dark,
            Self::DarkChip => chip_align(content, game, chip) == ChipAlign::DarkChip,
        }
    }

    /// Evaluate a multi-select set of active filters against `chip`:
    /// - Empty selection matches all chips.
    /// - Same-group pills combine with OR (e.g. `S + M`, or `Neutral + Dark`).
    /// - Different groups combine with AND (e.g. `S + Neutral + Dark` = all Standard chips usable by Dark MegaMan).
    /// - In EXE5, Dark Chips (`ChipAlign::DarkChip`) carry no Light/Dark karma tag, so they match whenever
    ///   `DarkChip` is selected (even alongside `Neutral`/`Light`/`Dark`), and are excluded otherwise.
    fn matches_all(active: &[Self], content: &Content, game: &str, chip: ChipHandle) -> bool {
        if active.is_empty() {
            return true;
        }
        if chip_align(content, game, chip) == ChipAlign::DarkChip {
            return active.contains(&Self::DarkChip);
        }
        let has_class = active.iter().any(|f| f.group() == FilterGroup::Class);
        let has_align = active.iter().any(|f| f.group() == FilterGroup::Align);
        let class_ok = !has_class || active.iter().any(|f| f.group() == FilterGroup::Class && f.matches(content, game, chip));
        let align_ok = !has_align || active.iter().any(|f| f.group() == FilterGroup::Align && f.matches(content, game, chip));
        class_ok && align_ok
    }

    fn icon_align(self) -> ChipAlign {
        match self {
            Self::Standard | Self::Mega | Self::Giga | Self::Navi | Self::Neutral => ChipAlign::None,
            Self::Light => ChipAlign::Light,
            Self::Dark => ChipAlign::Dark,
            Self::Exe3Dark => ChipAlign::Exe3Dark,
            Self::DarkChip => ChipAlign::DarkChip,
        }
    }

    fn tone(self) -> i32 {
        match self {
            Self::Mega | Self::Navi => 1,
            Self::Giga => 2,
            _ => 0,
        }
    }

    fn label(self, view: &FolderView<'_>) -> slint::SharedString {
        match self {
            Self::Standard => view.invoke_filter_standard(),
            Self::Mega => view.invoke_filter_mega(),
            Self::Giga => view.invoke_filter_giga(),
            Self::Navi => view.invoke_filter_navi(),
            Self::Neutral => view.invoke_filter_neutral(),
            Self::Light => view.invoke_filter_light(),
            Self::Dark => view.invoke_filter_dark(),
            Self::Exe3Dark | Self::DarkChip => view.invoke_filter_dark_chip(),
        }
    }
}

/// One merged chip row in the Folder library: all of the chip's legally pickable codes ordered
/// with `*` first, then `A..Z`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LibraryChip {
    id: ChipHandle,
    codes: Vec<ChipCode>,
    /// True when this chip is referenced by a consecutive-code (`code_run`) Program Advance,
    /// where at most one `*` can substitute so letter codes stay functionally essential.
    code_run_pa: bool,
}

/// Code ordering within a merged library row and for `Sort::Code`: `*` always comes first, then `A..Z`.
fn code_rank(code: ChipCode) -> u8 {
    if code == ChipCode::ASTERISK { 0 } else { code.0.saturating_add(1) }
}

/// Chips that participate in a consecutive-code (`code_run`) Program Advance in `content`.
fn code_run_pa_chips(content: &Content) -> HashSet<ChipHandle> {
    content
        .program_advances()
        .iter()
        .filter_map(|pa| match pa.recipe {
            Recipe::CodeRun { chip, .. } => Some(chip),
            _ => None,
        })
        .collect()
}

/// Classic unmerged Folder library rows: one row per allowed `(chip, code)` pair, preserving
/// the exact order returned by `build::sorted` (e.g. `Sort::Code` lists every chip in A, B, ..., *).
fn flat_library_rows(sorted: &[FolderChip], allow: impl Fn(ChipHandle, ChipCode) -> bool) -> Vec<LibraryChip> {
    sorted
        .iter()
        .copied()
        .filter(|fc| allow(fc.id, fc.code))
        .map(|fc| LibraryChip { id: fc.id, codes: vec![fc.code], code_run_pa: false })
        .collect()
}

/// Merge per-code library entries into one `LibraryChip` row per chip while preserving chip order.
/// Each chip's allowed codes are sorted with `*` first, then `A..Z`. For `Sort::Code`, rows are
/// ordered by their primary code (`*` first, then `A..Z`, reversed if `descending`), keeping ties
/// in their incoming library order.
fn merge_library_rows(
    sorted: &[FolderChip],
    sort: Sort,
    descending: bool,
    code_run: &HashSet<ChipHandle>,
    allow: impl Fn(ChipHandle, ChipCode) -> bool,
) -> Vec<LibraryChip> {
    let mut order: Vec<ChipHandle> = Vec::new();
    let mut by_chip: HashMap<ChipHandle, Vec<ChipCode>> = HashMap::new();
    for &fc in sorted {
        if !allow(fc.id, fc.code) {
            continue;
        }
        let codes = by_chip.entry(fc.id).or_insert_with(|| {
            order.push(fc.id);
            Vec::new()
        });
        if !codes.contains(&fc.code) {
            codes.push(fc.code);
        }
    }
    let mut merged: Vec<LibraryChip> = order
        .into_iter()
        .filter_map(|id| {
            let mut codes = by_chip.remove(&id)?;
            codes.sort_by_key(|&c| code_rank(c));
            Some(LibraryChip { id, codes, code_run_pa: code_run.contains(&id) })
        })
        .collect();
    if sort == Sort::Code {
        merged.sort_by(|a, b| {
            let ord = code_rank(a.codes[0]).cmp(&code_rank(b.codes[0]));
            if descending { ord.reverse() } else { ord }
        });
    }
    merged
}

pub struct Folder {
    /// The entry being filled: the one the cursor was last on, or `None` once the folder is completely full (`S-169`).
    slot: Option<usize>,
    /// Ignore the next automatic `"slot"` focus restoration caused by closing a mobile sheet on a full folder.
    suppress_slot_focus: bool,
    /// The cursor is in the library, and the row it was last on there.
    in_library: bool,
    row: usize,
    search: String,
    sort: usize,
    folder_sort: usize,
    folder_descending: bool,
    descending: bool,
    /// Active multi-selected filters (empty = show all chips).
    active_filters: Vec<AlignFilter>,
    /// The library's chips, its `code_run` PA materials, and its merged rows as sorted and searched.
    chips: Vec<ChipInfo>,
    code_run_chips: HashSet<ChipHandle>,
    rows: Vec<LibraryChip>,
    /// The code currently chosen per chip in the library (defaults to `*` when legal, else the first legal code).
    chosen_codes: HashMap<ChipHandle, ChipCode>,
    /// The folder's rules' view of the folder as it stands, and of it without the entry being filled (what a
    /// row's reason is read from).
    held: Option<View>,
    offered: Option<View>,
    /// The entry tagged first, waiting for its pair.
    tagging: Option<usize>,
    /// Why the last mark wasn't made, until the cursor moves.
    notice: Option<String>,
    /// The chip the strip describes: an entry's, or a row's; and the entry or row the pointer is on, which it
    /// describes in its place (`editor::hover`), plus any code pill hovered on that library row.
    described: Option<Described>,
    hovered: Option<Described>,
    hovered_code: Option<(usize, usize)>,
    landed: i32,
    refused: i32,
    /// The library's chip being dragged into the folder, as its ghost shows it.
    ghost: Option<FolderChip>,
    /// Program Advance (P.A.) recipe importer state.
    pa_mode: bool,
    pa_fill_mode: PaFillMode,
    pa_catalog: Vec<PaEntry>,
    pa_catalog_allow_ds: Option<bool>,
    pa_filtered: Vec<usize>,
    pa_row: usize,
    pa_variants: HashMap<ChipHandle, usize>,
    pa_refused: i32,
    /// Handheld inline single-chip detail expansion (exclusive per list, no expand-all).
    lib_expanded: Option<usize>,
    slot_expanded: Option<usize>,
}

impl Default for Folder {
    fn default() -> Self {
        Self {
            slot: Some(0),
            suppress_slot_focus: false,
            in_library: false,
            row: 0,
            search: String::new(),
            sort: 0,
            folder_sort: 0,
            folder_descending: false,
            descending: false,
            active_filters: Vec::new(),
            chips: Vec::new(),
            code_run_chips: HashSet::new(),
            rows: Vec::new(),
            chosen_codes: HashMap::new(),
            held: None,
            offered: None,
            tagging: None,
            notice: None,
            described: None,
            hovered: None,
            hovered_code: None,
            landed: 0,
            refused: 0,
            ghost: None,
            pa_mode: false,
            pa_fill_mode: PaFillMode::Missing,
            pa_catalog: Vec::new(),
            pa_catalog_allow_ds: None,
            pa_filtered: Vec::new(),
            pa_row: 0,
            pa_variants: HashMap::new(),
            pa_refused: 0,
            lib_expanded: None,
            slot_expanded: None,
        }
    }
}

/// After filling `current`, pick the next empty slot: scan forward (`current + 1..`), then backward (`..current`),
/// or `None` when every slot is filled (`S-169`).
fn next_empty_slot<T>(slots: &[Option<T>], current: usize) -> Option<usize> {
    (current.saturating_add(1)..slots.len())
        .find(|&i| slots[i].is_none())
        .or_else(|| (0..current.min(slots.len())).rev().find(|&i| slots[i].is_none()))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Described {
    Slot(usize),
    Row(usize),
    Pa(usize),
}

/// A chip's description in the language shown, on one line; none where the strings have none.
fn description(words: &Words, chip: ChipHandle) -> String {
    words.names.chip_description(chip)
}

/// The build's problems that entry `i` of `folder` is part of (`folders::about_entry`: its own, its copies', its class's
/// limit; an empty one's, the folder's size), the ruleset's among them (a chip it doesn't allow, a version's Giga chip
/// in a build that mixes versions under one version per build): what the strip says of it, its name in the error
/// red (docs/design/app-ui.md §2.66). `fields` are the tab's.
fn entry_problems<'d>(draft: &'d Draft, fields: &[String], folder: &Chips, i: usize) -> Vec<&'d Problem> {
    let content = draft.content();
    let chip = folder.chips.get(i).copied().flatten();
    draft
        .pane_problems(fields, false)
        .into_iter()
        .filter(|p| match &p.what {
            Wrong::Mixed { items, .. } => chip.is_some_and(|c| items.contains(&(Registry::Chip, Item::of(c.id.0)))),
            _ => folders::about_entry(content, folder, i, p),
        })
        .collect()
}

/// The folder's problems no entry is part of and no count of its header says (a fact of it a build made by hand
/// states wrong): every entry's strip says them after its own (docs/design/app-ui.md §2.66).
fn unplaced<'d>(draft: &'d Draft, fields: &[String], folder: &Chips) -> Vec<&'d Problem> {
    let counted = |w: &Wrong| matches!(w, Wrong::FolderSize(_) | Wrong::Class { .. } | Wrong::RegularMemory { .. } | Wrong::TagMemory(_));
    let placed: Vec<&Problem> = (0..folder.chips.len()).flat_map(|i| entry_problems(draft, fields, folder, i)).collect();
    draft.pane_problems(fields, false).into_iter().filter(|p| !counted(&p.what) && !placed.iter().any(|q| std::ptr::eq(*q, *p))).collect()
}

impl Folder {
    /// The folder as the tab shows it: the build's, with the entry tagged first marked while it waits.
    fn shown(&self, draft: &Draft) -> Chips {
        let mut folder = draft.side().folder(draft.content());
        if let Some(first) = self.tagging.filter(|&i| folder.has(i as u8)) {
            folder.tags = Some((first as u8, first as u8));
        }
        folder
    }

    /// Ask the rules of the folder again: as it stands, and without the entry being filled.
    fn ask(&mut self, draft: &mut Draft) {
        let content = draft.content().clone();
        let folder = draft.side().folder(&content);
        self.held = draft.checked.folder_view(&content, &folder);
        let mut without = folder;
        if let Some(slot) = self.slot
            && let Some(entry) = without.chips.get_mut(slot)
        {
            *entry = None;
        }
        self.offered = draft.checked.folder_view(&content, &without);
    }

    /// The library's merged rows, as sorted and searched.
    fn list(&mut self, shell: &Shell, draft: &Draft) {
        self.lib_expanded = None;
        let content = draft.content();
        let kit = &draft.kit;
        if self.chips.is_empty()
            && let Some(view) = &self.held
        {
            self.chips = build::library(content, &kit.game, view, draft.checked.given(), &|key| kit.order.chip_rank(key));
            if kit.has_chip_codes() {
                self.code_run_chips = code_run_pa_chips(content);
            }
        }
        let allow_ds = draft.allow_ds();
        if self.pa_catalog_allow_ds != Some(allow_ds) {
            self.pa_catalog = pa_recipes::catalog(content, &|key| kit.order.chip_rank(key), &|id, code| draft.chip_code_allowed(id, code));
            self.pa_catalog_allow_ds = Some(allow_ds);
        }
        let filters = AlignFilter::for_game(&kit.game);
        self.active_filters.retain(|f| filters.contains(f));
        draft.with_words(shell, |words| {
            let query = Query::with_options(&self.search, shell.settings.search_options());
            let extra = if query.is_empty() { &[] } else { words.kit.extra_locales() };
            let mut tiers: HashMap<ChipHandle, Tier> = HashMap::new();
            let found: Vec<ChipInfo> = self
                .chips
                .iter()
                .filter(|c| {
                    if !AlignFilter::matches_all(&self.active_filters, content, &kit.game, c.chip) {
                        return false;
                    }
                    if let Some(tier) = query.match_chip(words.names, extra, c.chip) {
                        tiers.insert(c.chip, tier);
                        true
                    } else {
                        false
                    }
                })
                .cloned()
                .collect();
            let (_, sort) = library_sorts(kit.has_chip_codes()).nth(self.sort).unwrap_or((0, Sort::Library));
            let mut rows = if kit.has_chip_codes() && shell.settings.folder_merge_codes {
                // For `Sort::Code`, gather chips in library order first so ties keep library order after
                // sorting by each merged row's primary code (`*` first, then `A..Z`).
                let (base_sort, base_desc) = if sort == Sort::Code { (Sort::Library, false) } else { (sort, self.descending) };
                let flat = build::sorted(content, &found, base_sort, base_desc, &|chip| words.names.chip(chip));
                merge_library_rows(&flat, sort, self.descending, &self.code_run_chips, |id, code| draft.chip_code_allowed(id, code))
            } else {
                let flat = build::sorted(content, &found, sort, self.descending, &|chip| words.names.chip(chip));
                flat_library_rows(&flat, |id, code| draft.chip_code_allowed(id, code))
            };
            if !query.is_empty() {
                rows.sort_by_key(|r| tiers.get(&r.id).copied().unwrap_or(Tier::OtherDescription));
            }
            self.rows = rows;
            // Filter P.A. recipes by either the P.A. name or any ingredient chip name.
            self.pa_filtered = if query.is_empty() {
                (0..self.pa_catalog.len()).collect()
            } else {
                let mut matches: Vec<(Tier, usize)> = self
                    .pa_catalog
                    .iter()
                    .enumerate()
                    .filter_map(|(i, entry)| {
                        let best = query.match_chip(words.names, extra, entry.result).or_else(|| {
                            entry
                                .variants
                                .iter()
                                .flat_map(|v| v.items.iter())
                                .filter_map(|c| query.match_chip(words.names, extra, c.id))
                                .min()
                        });
                        best.map(|tier| (tier, i))
                    })
                    .collect();
                matches.sort_by_key(|&(tier, _)| tier);
                matches.into_iter().map(|(_, i)| i).collect()
            };
        });
    }

    fn effective_pa_limit(&self, draft: &Draft) -> EffectivePaLimit {
        let pa_limit = draft.under().map_or(PaLimit::Default, |p| p.ruleset.pa_limit);
        pa_recipes::effective_pa_limit(draft.content(), &draft.kit.game, pa_limit)
    }

    fn pa_entry(&self, pa_row: usize) -> Option<&PaEntry> {
        self.pa_filtered.get(pa_row).and_then(|&i| self.pa_catalog.get(i))
    }

    fn pa_variant_index(&self, entry: &PaEntry) -> usize {
        self.pa_variants.get(&entry.result).copied().unwrap_or(0) % entry.variants.len().max(1)
    }

    fn pa_block_text(&self, view: &FolderView<'_>, words: &Words, block: &ImportBlock) -> String {
        match block {
            ImportBlock::AlreadyCompleteOnce => view.invoke_pa_hint_already_once().to_string(),
            ImportBlock::AlreadyInFolder => view.invoke_pa_action_in_folder().to_string(),
            ImportBlock::NotAllowed(chip) => view.invoke_pa_err_not_allowed(words.names.chip(*chip).into()).to_string(),
            ImportBlock::NoEmptySlots { need, free } => view.invoke_pa_err_slots(*need as i32, *free as i32).to_string(),
            ImportBlock::MegaLimit { need, used, limit } => view.invoke_pa_err_mega(*need as i32, *used as i32, *limit as i32).to_string(),
            ImportBlock::GigaLimit { need, used, limit } => view.invoke_pa_err_giga(*need as i32, *used as i32, *limit as i32).to_string(),
            ImportBlock::DarkLimit { need, used, limit } => view.invoke_pa_err_dark(*need as i32, *used as i32, *limit as i32).to_string(),
            ImportBlock::CopyLimit { chip, after, limit } => {
                view.invoke_pa_err_copies(words.names.chip(*chip).into(), *after as i32, *limit as i32).to_string()
            }
            ImportBlock::RuleRefusal(chip, wrong) => {
                crate::lang::format_colon(&words.names.chip(*chip), &words.refusal(*chip, wrong), words.i18n.code)
            }
        }
    }

    fn step_pa_variant(&mut self, shell: &mut Shell, draft: &Draft, pa_row: usize, by: i32) {
        let Some(entry) = self.pa_entry(pa_row) else { return };
        if entry.variants.len() <= 1 {
            return;
        }
        let len = entry.variants.len() as i32;
        let cur = self.pa_variant_index(entry) as i32;
        let next = (cur + by).rem_euclid(len) as usize;
        self.pa_variants.insert(entry.result, next);
        shell.sound.play(Cue::Pick);
        self.notice = None;
        self.show_pa_library(shell, draft);
        self.show_detail(shell, draft);
    }

    fn show_pa_library(&self, shell: &Shell, draft: &Draft) {
        let content = draft.content();
        let kit = &draft.kit;
        let folder = draft.side().folder(content);
        let fact = content.defs.fact_name(PlayerFact::Folder).unwrap_or_default();
        let limits = draft.under().map(|p| &p.ruleset.limits);
        let pa_limit = self.effective_pa_limit(draft);
        let (completed_map, completed_distinct) = pa_recipes::completed_pas(&folder, &self.pa_catalog);
        let ui = shell.ui();
        let view = ui.global::<FolderView>();
        let has_pa = !self.pa_catalog.is_empty();
        view.set_has_pa(has_pa);
        view.set_pa_mode(self.pa_mode && has_pa);
        view.set_pa_fill_full(self.pa_fill_mode == PaFillMode::Full);
        let (rule_text, rule_tone) = match pa_limit {
            EffectivePaLimit::Unlimited => (view.invoke_pa_rule_unlimited(), 0),
            EffectivePaLimit::OnceEach => (view.invoke_pa_rule_once_each(), 1),
            EffectivePaLimit::OnceTotal => (view.invoke_pa_rule_once_total(), 2),
        };
        view.set_pa_rule_text(rule_text);
        view.set_pa_rule_tone(rule_tone);
        let (summary, summary_warn) = if completed_distinct == 0 {
            (Default::default(), false)
        } else if pa_limit == EffectivePaLimit::OnceTotal && completed_distinct > 1 {
            (view.invoke_pa_summary_over(completed_distinct as i32), true)
        } else {
            (view.invoke_pa_summary_ready(completed_distinct as i32), false)
        };
        view.set_pa_folder_summary(summary);
        view.set_pa_folder_warn(summary_warn);

        let pa_rows: Vec<PaRow> = draft.with_words(shell, |words| {
            self.pa_filtered
                .iter()
                .filter_map(|&cat_idx| {
                    let entry = self.pa_catalog.get(cat_idx)?;
                    let v_idx = self.pa_variant_index(entry);
                    let variant = &entry.variants[v_idx];
                    let plan = pa_recipes::plan_import(
                        content,
                        &kit.game,
                        &folder,
                        self.held.as_ref(),
                        limits,
                        entry,
                        variant,
                        self.pa_fill_mode,
                        pa_limit,
                        &completed_map,
                        completed_distinct,
                        &|id| draft.allows(fact, id.0),
                    );
                    let version = variant
                        .items
                        .iter()
                        .map(|item| kit.version_tag_of(words.names, Registry::Chip, &Item::of(item.id.0)))
                        .find(|tag| !tag.text.is_empty())
                        .unwrap_or_default();
                    let ingredients: Vec<PaIngredient> = plan
                        .items
                        .iter()
                        .map(|&(fc, owned)| PaIngredient {
                            icon: kit.pictures.icon(fc.id),
                            name: words.names.chip(fc.id).into(),
                            code: kit.chip_code_text(fc.code),
                            kind: kind(content.chip(fc.id).class),
                            owned,
                        })
                        .collect();
                    let (status, status_tone) = if plan.self_sets > 0 {
                        let s = match pa_limit {
                            EffectivePaLimit::Unlimited => view.invoke_pa_status_ready(plan.self_sets as i32),
                            EffectivePaLimit::OnceEach | EffectivePaLimit::OnceTotal => view.invoke_pa_status_ready_once(plan.self_sets as i32),
                        };
                        (s, 2)
                    } else if plan.warn == ImportWarn::OnceTotalOtherExists {
                        (view.invoke_pa_status_other_exists(), 3)
                    } else if plan.owned_count > 0 {
                        (view.invoke_pa_status_partial(plan.owned_count as i32, plan.items.len() as i32), 1)
                    } else {
                        (Default::default(), 0)
                    };
                    let (action_text, action_tone) = match &plan.block {
                        Some(ImportBlock::AlreadyCompleteOnce) => (view.invoke_pa_action_ready_once(), 2),
                        Some(ImportBlock::AlreadyInFolder) => (view.invoke_pa_action_in_folder(), 2),
                        Some(_) => (view.invoke_pa_action_blocked(), 2),
                        None => {
                            let label = if self.pa_fill_mode == PaFillMode::Missing && plan.owned_count > 0 {
                                view.invoke_pa_action_fill(plan.to_add.len() as i32)
                            } else {
                                view.invoke_pa_action_import(plan.to_add.len() as i32)
                            };
                            let tone = if plan.warn != ImportWarn::None { 1 } else { 0 };
                            (label, tone)
                        }
                    };
                    let (hint, hint_bad) = match &plan.block {
                        Some(ImportBlock::AlreadyCompleteOnce) => (view.invoke_pa_hint_already_once(), false),
                        Some(ImportBlock::AlreadyInFolder) => (Default::default(), false),
                        Some(block) => (self.pa_block_text(&view, words, block).into(), true),
                        None => match plan.warn {
                            ImportWarn::None => (Default::default(), false),
                            ImportWarn::OnceTotalOtherExists => (view.invoke_pa_hint_warn_total(), false),
                            ImportWarn::ExtraSetUnderOnceLimit => (view.invoke_pa_hint_warn_extra(), false),
                        },
                    };
                    Some(PaRow {
                        order: format!("#{:02}", cat_idx + 1).into(),
                        icon: kit.pictures.icon(entry.result),
                        name: words.names.chip(entry.result).into(),
                        attack: build::chip_attack(content, draft.checked.given(), entry.result).display().unwrap_or_default().into(),
                        version,
                        variant_text: format!("{}/{}", v_idx + 1, entry.variants.len()).into(),
                        has_variants: entry.variants.len() > 1,
                        ingredients: ModelRc::new(VecModel::from(ingredients)),
                        status,
                        status_tone,
                        action_text,
                        action_tone,
                        hint,
                        hint_bad,
                    })
                })
                .collect()
        });
        view.set_pa_rows(ModelRc::new(VecModel::from(pa_rows)));
    }

    /// Import the selected variant of P.A. row `pa_row` into the folder as one atomic edit.
    fn import_pa(&mut self, shell: &mut Shell, draft: &mut Draft, pa_row: usize) {
        self.pa_row = pa_row;
        let Some(entry) = self.pa_entry(pa_row).cloned() else { return };
        let v_idx = self.pa_variant_index(&entry);
        let variant = entry.variants[v_idx].clone();
        let content = draft.content().clone();
        let before = draft.side().folder(&content);
        let fact = content.defs.fact_name(PlayerFact::Folder).unwrap_or_default();
        let limits = draft.under().map(|p| p.ruleset.limits.clone());
        let pa_limit = self.effective_pa_limit(draft);
        let (completed_map, completed_distinct) = pa_recipes::completed_pas(&before, &self.pa_catalog);
        let plan = pa_recipes::plan_import(
            &content,
            &draft.kit.game,
            &before,
            self.held.as_ref(),
            limits.as_ref(),
            &entry,
            &variant,
            self.pa_fill_mode,
            pa_limit,
            &completed_map,
            completed_distinct,
            &|id| draft.allows(fact, id.0),
        );
        let ui = shell.ui();
        let view = ui.global::<FolderView>();
        if let Some(block) = &plan.block {
            shell.sound.play(Cue::Refused);
            self.pa_refused += 1;
            view.set_pa_refused(pa_row as i32);
            view.set_pa_refused_seq(self.pa_refused);
            self.notice = Some(draft.with_words(shell, |words| self.pa_block_text(&view, words, block)));
            self.show_detail(shell, draft);
            return;
        }
        let Some((after, placed)) = pa_recipes::apply_import(&before, &plan.to_add) else {
            shell.sound.play(Cue::Refused);
            return;
        };
        // Authoritative check against the game's folder rules before committing.
        if let Some(after_view) = draft.checked.folder_view(&content, &after) {
            let new_problem = after_view.problems.iter().find(|p| {
                p.entry.is_some_and(|e| placed.contains(&e))
                    && matches!(p.what, Wrong::Copies { .. } | Wrong::Class { .. } | Wrong::Dark(_) | Wrong::ChipNotAllowed { .. })
            });
            if let Some(problem) = new_problem {
                shell.sound.play(Cue::Refused);
                self.pa_refused += 1;
                view.set_pa_refused(pa_row as i32);
                view.set_pa_refused_seq(self.pa_refused);
                self.notice = Some(draft.with_words(shell, |words| words.problem(problem)));
                self.show_detail(shell, draft);
                return;
            }
        }
        if !draft.edit(|content, side| side.set_folder(content, &after).is_ok()) {
            shell.sound.play(Cue::Refused);
            return;
        }
        shell.sound.play(Cue::Pick);
        if let Some(&last_slot) = placed.last() {
            self.landed += 1;
            view.set_landed(last_slot as i32);
            view.set_landed_seq(self.landed);
            self.slot = next_empty_slot(&after.chips, last_slot);
        }
        self.notice = None;
        self.changed(shell, draft);
    }

    /// The code currently chosen for `entry` in the library (`*` by default when legal, else its first legal code).
    fn active_code(&self, entry: &LibraryChip) -> ChipCode {
        self.chosen_codes.get(&entry.id).copied().filter(|c| entry.codes.contains(c)).unwrap_or(entry.codes[0])
    }

    /// Index of the active code pill within `entry.codes`.
    fn active_code_index(&self, entry: &LibraryChip) -> usize {
        let code = self.active_code(entry);
        entry.codes.iter().position(|&c| c == code).unwrap_or(0)
    }

    /// The chip and active code represented by library row `row`.
    fn row_chip(&self, row: usize) -> Option<FolderChip> {
        self.rows.get(row).map(|entry| FolderChip::new(entry.id, self.active_code(entry)))
    }

    /// Select code pill `code_idx` on library row `row`, updating that row in-place and refreshing the detail strip.
    fn select_code(&mut self, shell: &Shell, draft: &Draft, row: usize, code_idx: usize) {
        let Some(entry) = self.rows.get(row) else { return };
        let Some(&code) = entry.codes.get(code_idx) else { return };
        if self.active_code(entry) == code {
            return;
        }
        self.chosen_codes.insert(entry.id, code);
        let ui = shell.ui();
        let rows = ui.global::<FolderView>().get_rows();
        if let Some(mut line) = rows.row_data(row) {
            line.active_code = code_idx as i32;
            line.code = draft.kit.chip_code_text(code);
            rows.set_row_data(row, line);
        }
        self.show_detail(shell, draft);
    }

    /// The folder's pane: its entries, each marked where the build's problems are about it, its counts (one past its
    /// limit in the error red), and in a phone's header what the game's rules have against the folder or an entry of
    /// it (docs/design/app-ui.md §2.66).
    fn show_folder(&self, shell: &Shell, draft: &Draft) {
        let content = draft.content();
        let folder = self.shown(draft);
        let stood = draft.side().folder(content);
        let ui = shell.ui();
        let view = ui.global::<FolderView>();
        let say = ui.global::<saito_ui::BuildWords>();
        let megabytes = |entry: u8| folder.chips.get(entry as usize).copied().flatten().map_or(0, |c| content.chip(c.id).mb as i32);
        let fields = self.fields(content);
        let cells: Vec<ChipCell> = draft.with_words(shell, |words| {
            (0..folder.chips.len())
                .map(|i| {
                    let flagged = stood.chips[i].is_some() && !entry_problems(draft, &fields, &stood, i).is_empty();
                    let mut cell = chip_cell(words.kit, words.names, &say, &folder, i, flagged, shell.settings.hd_chip_art);
                    // (A chip of one version's own is marked so: a Giga chip's version; alignment/dark chips in EXE3–EXE5.)
                    if let Some(chip) = folder.chips.get(i).copied().flatten() {
                        cell.version = words.kit.version_tag_of(words.names, Registry::Chip, &Item::of(chip.id.0));
                        cell.align = chip_align(content, &words.kit.game, chip.id);
                    }
                    // (The entry tagged first, waiting for its pair.)
                    if self.tagging == Some(i) {
                        cell.mark = ChipMark::Tag1;
                    }
                    cell
                })
                .collect()
        });
        view.set_slots(ModelRc::new(VecModel::from(cells)));
        view.set_problems(draft.pane_line(shell, &fields, false).into());
        view.set_slot(self.slot.map_or(-1, |s| s as i32));
        let modes = saito_match::abd_mode::available(&draft.kit.game);
        let custom: Vec<bool> = modes.iter().map(|&m| draft.build.has_custom_folder(m)).collect();
        view.set_abd_mode(draft.abd_mode.as_u8() as i32);
        view.set_abd_count(modes.len() as i32);
        view.set_abd_custom(ModelRc::new(VecModel::from(custom)));
        if let Some(held) = &self.held {
            let tags = stood.tags.map_or(0, |(a, b)| megabytes(a) + megabytes(b));
            view.set_counts(FolderCounts {
                navi_limit: crate::builds::overview::navi_chip_limit(&draft.kit.game),
                chips: held.chips as i32,
                size: held.size as i32,
                mega: held.mega.used as i32,
                mega_limit: held.mega.limit as i32,
                giga: held.giga.used as i32,
                giga_limit: held.giga.limit as i32,
                regular: stood.regular.map_or(0, megabytes),
                regular_limit: held.regular_memory as i32,
                regulars: saito_match::capabilities::for_game(&draft.kit.game).regular_mb_limit,
                tag: tags,
                tag_limit: held.tag_memory.unwrap_or(0) as i32,
                tags: held.tag_memory.is_some(),
            });
        }
    }

    /// The library's pane: one merged row per chip with inline code pills (`*` first), with "Not allowed"
    /// where the build's ruleset holds its chip back, else why its chip can't go in (the game's rules'),
    /// greyed either way; else how many copies the folder holds.
    fn show_library(&self, shell: &Shell, draft: &Draft) {
        let content = draft.content();
        let kit = &draft.kit;
        let folder = draft.side().folder(content);
        let fact = content.defs.fact_name(PlayerFact::Folder).unwrap_or_default();
        let mut copies: HashMap<ChipHandle, i32> = HashMap::new();
        for chip in folder.chips() {
            *copies.entry(chip.id).or_default() += 1;
        }
        let ui = shell.ui();
        let view = ui.global::<FolderView>();
        let say = ui.global::<saito_ui::BuildWords>();
        let merged = kit.has_chip_codes() && shell.settings.folder_merge_codes;
        let rows: Vec<LibraryRow> = draft.with_words(shell, |words| {
            self.rows
                .iter()
                .map(|entry| {
                    let record = content.chip(entry.id);
                    let refusal = self.offered.as_ref().and_then(|v| v.refusal(entry.id));
                    let banned = !draft.allows(fact, entry.id.0);
                    let refused = banned || refusal.is_some();
                    let note = match refusal {
                        _ if banned => say.invoke_not_allowed_here(),
                        Some(wrong) => words.refusal(entry.id, wrong).into(),
                        None => copies.get(&entry.id).map_or_else(Default::default, |&n| say.invoke_in_folder(n)),
                    };
                    let has_star = entry.codes.contains(&ChipCode::ASTERISK);
                    let active_idx = self.active_code_index(entry);
                    let active_code = entry.codes[active_idx];
                    let pills: Vec<CodePill> = if merged {
                        entry
                            .codes
                            .iter()
                            .map(|&code| {
                                let star = code == ChipCode::ASTERISK;
                                CodePill {
                                    text: code.letter().to_string().into(),
                                    star,
                                    subordinate: has_star && !star && !entry.code_run_pa,
                                }
                            })
                            .collect()
                    } else {
                        Vec::new()
                    };
                    LibraryRow {
                        icon: kit.pictures.icon(entry.id),
                        name: words.names.chip(entry.id).into(),
                        kind: kind(record.class),
                        note,
                        refused,
                        warn: false,
                        megabytes: if record.mb > 0 { say.invoke_megabytes(record.mb as i32) } else { Default::default() },
                        attack: build::chip_attack(content, draft.checked.given(), entry.id).display().unwrap_or_default().into(),
                        element: kit.pictures.chip_element(entry.id, shell.settings.hd_chip_art),
                        code: kit.chip_code_text(active_code),
                        codes: ModelRc::new(VecModel::from(pills)),
                        active_code: active_idx as i32,
                        code_run_pa: merged && entry.code_run_pa && has_star,
                        version: kit.version_tag_of(words.names, Registry::Chip, &Item::of(entry.id.0)),
                        align: chip_align(content, &kit.game, entry.id),
                    }
                })
                .collect()
        });
        let most_codes = if merged {
            self.chips
                .iter()
                .map(|c| c.codes.iter().filter(|&&code| draft.chip_code_allowed(c.chip, code)).count())
                .max()
                .unwrap_or(1)
                .max(1) as i32
        } else {
            1
        };
        let filters = AlignFilter::for_game(&kit.game);
        let filter_options: Vec<AlignFilterOption> = filters
            .iter()
            .map(|&f| AlignFilterOption { label: f.label(&view), align: f.icon_align(), tone: f.tone(), active: self.active_filters.contains(&f) })
            .collect();
        view.set_align_filters(ModelRc::new(VecModel::from(filter_options)));
        view.set_has_active_filters(!self.active_filters.is_empty());
        view.set_has_align_hints(AlignFilter::has_align_hints(&kit.game));
        view.set_most_codes(most_codes);
        view.set_rows(ModelRc::new(VecModel::from(rows)));
        view.set_search(self.search.as_str().into());
        view.set_sort(library_sorts(kit.has_chip_codes()).nth(self.sort).map_or(0, |(label, _)| label as i32));
        view.set_descending(self.descending);
        view.set_in_library(self.in_library);
        self.show_pa_library(shell, draft);
    }

    /// Build a `ChipDetail` for `chip`, shared between the desktop top strip and handheld inline drawers.
    fn chip_detail_for(&self, shell: &Shell, draft: &Draft, folder: &Chips, chip: Option<FolderChip>, problem: String, fault: String) -> ChipDetail {
        let content = draft.content();
        let kit = &draft.kit;
        let ui = shell.ui();
        let say = ui.global::<saito_ui::BuildWords>();
        draft.with_words(shell, |words| {
            let Some(chip) = chip else {
                return ChipDetail { problem: problem.into(), fault: fault.into(), ..Default::default() };
            };
            let record = content.chip(chip.id);
            let held = folder.chips().filter(|c| c.id == chip.id).count() as i32;
            let dark = record.flags.has(saito_battle::content::ChipFlags::DARK);
            let mut facts = vec![say.invoke_class(kind(record.class), dark), say.invoke_megabytes(record.mb as i32)];
            if let Some(attack) = build::chip_attack(content, draft.checked.given(), chip.id).display() {
                facts.push(say.invoke_attack(attack.into()));
            }
            if held > 0 {
                facts.push(say.invoke_in_folder(held));
            }
            ChipDetail {
                there: true,
                art: kit.pictures.art(chip.id, shell.settings.hd_chip_art),
                name: words.names.chip(chip.id).into(),
                kind: kind(record.class),
                code: words.kit.chip_code_text(chip.code),
                description: description(words, chip.id).into(),
                element: kit.pictures.chip_element(chip.id, shell.settings.hd_chip_art),
                facts: ModelRc::new(VecModel::from(facts)),
                problem: problem.into(),
                fault: fault.into(),
                align: chip_align(content, &kit.game, chip.id),
                ..Default::default()
            }
        })
    }

    /// Push handheld inline single-chip details for the expanded library row and folder slot.
    fn show_inline_details(&self, shell: &Shell, draft: &Draft) {
        let content = draft.content();
        let folder = draft.side().folder(content);
        let ui = shell.ui();
        let view = ui.global::<FolderView>();

        if let Some(row) = self.lib_expanded.filter(|&r| !self.pa_mode && r < self.rows.len()) {
            let entry = &self.rows[row];
            let code = self.active_code(entry);
            let chip = FolderChip::new(entry.id, code);
            let refusal = self.row_refusal(shell, draft, chip);
            view.set_lib_expanded(row as i32);
            view.set_lib_detail(self.chip_detail_for(shell, draft, &folder, Some(chip), refusal, String::new()));
        } else {
            view.set_lib_expanded(-1);
            view.set_lib_detail(ChipDetail::default());
        }

        if let Some(slot) = self.slot_expanded.filter(|&i| folder.chips.get(i).copied().flatten().is_some()) {
            let chip = folder.chips[slot];
            let fields = self.fields(content);
            let fault = draft.line(shell, entry_problems(draft, &fields, &folder, slot).into_iter().chain(unplaced(draft, &fields, &folder)));
            view.set_slot_expanded(slot as i32);
            view.set_slot_detail(self.chip_detail_for(shell, draft, &folder, chip, String::new(), fault));
        } else {
            view.set_slot_expanded(-1);
            view.set_slot_detail(ChipDetail::default());
        }
    }

    /// Why `chip` can't go into the folder right now, or empty if allowed.
    fn row_refusal(&self, shell: &Shell, draft: &Draft, chip: FolderChip) -> String {
        let fact = draft.content().defs.fact_name(PlayerFact::Folder).unwrap_or_default();
        if !draft.allows(fact, chip.id.0) {
            return shell.ui().global::<saito_ui::BuildWords>().invoke_not_allowed_here().to_string();
        }
        self.offered
            .as_ref()
            .and_then(|v| v.refusal(chip.id))
            .map(|wrong| draft.with_words(shell, |words| words.refusal(chip.id, wrong)))
            .unwrap_or_default()
    }

    /// The strip: the chip under the cursor, an entry's or a row's; while the pointer is on one, that one.
    fn show_detail(&self, shell: &Shell, draft: &Draft) {
        let content = draft.content();
        let kit = &draft.kit;
        let folder = draft.side().folder(content);
        let ui = shell.ui();
        let view = ui.global::<FolderView>();
        let say = ui.global::<saito_ui::BuildWords>();
        let hovered = self.hovered.filter(|h| match *h {
            Described::Slot(i) => i < folder.chips.len(),
            Described::Row(r) => r < self.rows.len(),
            Described::Pa(p) => p < self.pa_filtered.len(),
        });
        // (Why the last mark wasn't made is the focused entry's.)
        let notice = if hovered.is_some_and(|h| Some(h) != self.described) { None } else { self.notice.clone() };
        if let Some(Described::Pa(pa_row)) = hovered.or(self.described)
            && let Some(entry) = self.pa_entry(pa_row)
        {
            let v_idx = self.pa_variant_index(entry);
            let variant = &entry.variants[v_idx];
            let record = content.chip(entry.result);
            let detail = draft.with_words(shell, |words| {
                let recipe_text: String = variant
                    .items
                    .iter()
                    .map(|c| {
                        let name = words.names.chip(c.id);
                        if kit.has_chip_codes() { format!("{name} {}", c.code.letter()) } else { name }
                    })
                    .collect::<Vec<_>>()
                    .join(" + ");
                let mut facts = vec![view.invoke_pa_detail_recipe(recipe_text.into())];
                if entry.variants.len() > 1 {
                    facts.push(view.invoke_pa_detail_variant((v_idx + 1) as i32, entry.variants.len() as i32));
                }
                if let Some(attack) = build::chip_attack(content, draft.checked.given(), entry.result).display() {
                    facts.push(say.invoke_attack(attack.into()));
                }
                let kind_label = match variant.kind {
                    _ if !kit.has_chip_codes() => Default::default(),
                    VariantKind::CodeRun => view.invoke_pa_detail_kind_run(),
                    VariantKind::Sequence => view.invoke_pa_detail_kind_seq(),
                };
                ChipDetail {
                    there: true,
                    art: kit.pictures.art(entry.result, shell.settings.hd_chip_art),
                    name: words.names.chip(entry.result).into(),
                    kind: kind(record.class),
                    code: kind_label,
                    description: description(words, entry.result).into(),
                    element: kit.pictures.chip_element(entry.result, shell.settings.hd_chip_art),
                    facts: ModelRc::new(VecModel::from(facts)),
                    problem: notice.unwrap_or_default().into(),
                    ..Default::default()
                }
            });
            view.set_detail(detail);
            self.show_inline_details(shell, draft);
            return;
        }
        let chip = match hovered.or(self.described) {
            Some(Described::Slot(i)) => folder.chips.get(i).copied().flatten(),
            Some(Described::Row(r)) => self.rows.get(r).map(|entry| {
                let code = if hovered == Some(Described::Row(r)) {
                    self.hovered_code
                        .filter(|&(hr, _)| hr == r)
                        .and_then(|(_, idx)| entry.codes.get(idx).copied())
                        .unwrap_or_else(|| self.active_code(entry))
                } else {
                    self.active_code(entry)
                };
                FolderChip::new(entry.id, code)
            }),
            Some(Described::Pa(_)) | None => None,
        };
        // (What the build's problems have against the entry described, the ruleset's among them, and after them what is
        // against the folder and said by none of its entries or counts: said where nothing was refused,
        // docs/design/app-ui.md §2.66.)
        let fault = match hovered.or(self.described) {
            Some(Described::Slot(i)) => {
                let fields = self.fields(content);
                draft.line(shell, entry_problems(draft, &fields, &folder, i).into_iter().chain(unplaced(draft, &fields, &folder)))
            }
            _ => String::new(),
        };
        let detail = self.chip_detail_for(shell, draft, &folder, chip, notice.unwrap_or_default(), fault);
        view.set_detail(detail);
        self.show_inline_details(shell, draft);
    }

    /// The build's folder changed: the rules are asked again, and everything is shown anew.
    fn changed(&mut self, shell: &mut Shell, draft: &mut Draft) {
        self.ask(draft);
        self.show_folder(shell, draft);
        self.show_library(shell, draft);
        self.show_detail(shell, draft);
    }

    /// The cursor is on entry `i`: it is the one being filled.
    fn on_slot(&mut self, shell: &mut Shell, draft: &mut Draft, i: usize) {
        let moved = self.slot != Some(i);
        self.slot = Some(i);
        self.suppress_slot_focus = false;
        self.in_library = false;
        self.described = Some(Described::Slot(i));
        self.notice = None;
        if moved {
            // (A row's reason is asked of the folder without this entry.)
            let before = self.offered.take();
            self.ask(draft);
            if before != self.offered {
                self.show_library(shell, draft);
            }
        }
        let ui = shell.ui();
        let view = ui.global::<FolderView>();
        view.set_slot(i as i32);
        view.set_in_library(false);
        self.show_detail(shell, draft);
    }

    /// Put row `row`'s chip in the entry being filled, and jump to the next empty entry:
    /// forward first, then backward; if every entry is filled, clear the selection (`S-169`).
    /// A chip the rules keep out isn't put: its row shakes.
    fn put(&mut self, shell: &mut Shell, draft: &mut Draft, row: usize) {
        let Some(filled) = self.slot else {
            let ui = shell.ui();
            let view = ui.global::<FolderView>();
            shell.sound.play(Cue::Refused);
            self.refused += 1;
            view.set_refused(row as i32);
            view.set_refused_seq(self.refused);
            return;
        };
        if !self.put_in(shell, draft, row) {
            return;
        }
        self.row = row;
        let folder = draft.side().folder(draft.content());
        let next = next_empty_slot(&folder.chips, filled);
        self.slot = next;
        match next {
            Some(to) => {
                self.changed(shell, draft);
                self.leave_library(shell, to);
            }
            None => {
                self.in_library = false;
                self.described = Some(Described::Slot(filled));
                self.changed(shell, draft);
                self.leave_library_full(shell);
            }
        }
    }

    /// Row `row`'s chip dragged onto entry `to`: put in it, in place of what it held, as a click puts one in the
    /// marked entry, and the entry is then the one marked. A chip the rules keep out there isn't put (its row shakes,
    /// the strip says why), and the marked entry stays as it was.
    fn fill(&mut self, shell: &mut Shell, draft: &mut Draft, row: usize, to: usize) {
        let was = self.slot;
        // (A row's reason is asked of the folder without the entry it would go in.)
        self.slot = Some(to);
        self.ask(draft);
        if !self.put_in(shell, draft, row) {
            self.slot = was;
            self.ask(draft);
            return;
        }
        self.row = row;
        self.changed(shell, draft);
        self.leave_library(shell, to);
    }

    /// Put row `row`'s chip in the entry being filled: whether it went in. A chip the rules keep out, or the build's
    /// ruleset, isn't put: its row shakes, and the strip says why.
    fn put_in(&mut self, shell: &mut Shell, draft: &mut Draft, row: usize) -> bool {
        let Some(chip) = self.row_chip(row) else { return false };
        let Some(slot) = self.slot else { return false };
        let ui = shell.ui();
        let view = ui.global::<FolderView>();
        let fact = draft.content().defs.fact_name(PlayerFact::Folder).unwrap_or_default();
        let banned = !draft.allows(fact, chip.id.0);
        if banned || self.offered.as_ref().is_none_or(|v| v.refusal(chip.id).is_some()) {
            shell.sound.play(Cue::Refused);
            self.refused += 1;
            view.set_refused(row as i32);
            view.set_refused_seq(self.refused);
            let wrong = self.offered.as_ref().and_then(|v| v.refusal(chip.id));
            self.notice = match banned {
                true => Some(ui.global::<saito_ui::BuildWords>().invoke_not_allowed_here().to_string()),
                false => wrong.map(|wrong| draft.with_words(shell, |words| words.refusal(chip.id, wrong))),
            };
            self.show_detail(shell, draft);
            return false;
        }
        let content = draft.content().clone();
        let before = draft.side().folder(&content);
        // (The entry's own chip in its own code put again changes nothing, and still goes on.)
        let mut after = edit::folder_after(&content, &before, FolderEdit::Put(slot, chip.id, chip.code)).unwrap_or(before);
        // (An entry that was the Regular chip or a tag chip keeps its mark only if the rules take the new chip
        // as one.)
        let marked = after.regular == Some(slot as u8) || after.tags.is_some_and(|(a, b)| a as usize == slot || b as usize == slot);
        if marked && !draft.checked.mark_problems(&after).is_empty() {
            if after.regular == Some(slot as u8) {
                after.regular = None;
            }
            if after.tags.is_some_and(|(a, b)| a as usize == slot || b as usize == slot) {
                after.tags = None;
            }
        }
        if after != before && !draft.edit(|content, side| side.set_folder(content, &after).is_ok()) {
            return false;
        }
        // The chip flies from its row to its entry, which flashes.
        let (icon, name) = draft.with_words(shell, |words| (words.kit.pictures.icon(chip.id), words.names.chip(chip.id)));
        shell.fly(("lib.rows", row as i32), ("slot", slot as i32), icon, &name);
        self.landed += 1;
        view.set_landed(slot as i32);
        view.set_landed_seq(self.landed);
        self.notice = None;
        true
    }

    /// The ghost of row `row`'s chip, dragged into the folder: as an entry would show it.
    fn show_ghost(&mut self, shell: &Shell, draft: &Draft, row: usize) {
        let Some(chip) = self.row_chip(row) else { return };
        if self.ghost == Some(chip) {
            return;
        }
        self.ghost = Some(chip);
        let content = draft.content();
        let ui = shell.ui();
        let say = ui.global::<saito_ui::BuildWords>();
        let record = content.chip(chip.id);
        let cell = draft.with_words(shell, |words| ChipCell {
            there: true,
            icon: words.kit.pictures.icon(chip.id),
            name: words.names.chip(chip.id).into(),
            kind: kind(record.class),
            element: words.kit.pictures.chip_element(chip.id, shell.settings.hd_chip_art),
            code: words.kit.chip_code_text(chip.code),
            megabytes: if record.mb > 0 { say.invoke_megabytes(record.mb as i32) } else { Default::default() },
            version: words.kit.version_tag_of(words.names, Registry::Chip, &Item::of(chip.id.0)),
            align: chip_align(content, &words.kit.game, chip.id),
            ..Default::default()
        });
        ui.global::<FolderView>().set_ghost(cell);
    }

    /// Back from the library to entry `to` (a phone's sheet shuts).
    fn leave_library(&mut self, shell: &mut Shell, to: usize) {
        let ui = shell.ui();
        let view = ui.global::<FolderView>();
        if view.get_sheet() {
            view.set_sheet(false);
            shell.nav.close("lib.");
        }
        self.in_library = false;
        self.described = Some(Described::Slot(to));
        view.set_in_library(false);
        shell.nav.focus("slot", to as i32);
    }

    /// Leave the library after filling the final empty slot: close the phone sheet if open and leave
    /// no folder slot marked (`S-169`).
    fn leave_library_full(&mut self, shell: &mut Shell) {
        let ui = shell.ui();
        let view = ui.global::<FolderView>();
        if view.get_sheet() {
            view.set_sheet(false);
            self.suppress_slot_focus = true;
            shell.nav.close("lib.");
        }
        self.in_library = false;
        view.set_in_library(false);
        view.set_slot(-1);
    }

    /// Make entry `i` the Regular chip, or no longer. The rules may refuse it (its MB against the Regular
    /// memory): the strip says why.
    fn regular(&mut self, shell: &mut Shell, draft: &mut Draft, i: usize) {
        if !saito_match::capabilities::for_game(&draft.kit.game).regular_mb_limit {
            return;
        }
        let content = draft.content().clone();
        let folder = draft.side().folder(&content);
        let Some(after) = edit::folder_after(&content, &folder, FolderEdit::Regular(i)) else { return shell.sound.play(Cue::Refused) };
        self.mark(shell, draft, after, |w| matches!(w, Wrong::RegularMemory { .. } | Wrong::RegularEntry | Wrong::TagRegular));
    }

    /// Tag entry `i`: the first of a pair, or the second (the two are then the folder's tag chips); a tagged
    /// one is untagged.
    fn tag(&mut self, shell: &mut Shell, draft: &mut Draft, i: usize) {
        let content = draft.content().clone();
        let folder = draft.side().folder(&content);
        if content.defs.fact_field(PlayerFact::TagChips).is_none() || !folder.has(i as u8) {
            return shell.sound.play(Cue::Refused);
        }
        if self.tagging == Some(i) {
            self.tagging = None;
            return self.changed(shell, draft);
        }
        let mut after = folder;
        if folder.tags.is_some_and(|(a, b)| a as usize == i || b as usize == i) {
            after.tags = None;
        } else if let Some(first) = self.tagging.take() {
            after.tags = Some((first.min(i) as u8, first.max(i) as u8));
        } else {
            self.tagging = Some(i);
            shell.sound.play(Cue::Pick);
            return self.changed(shell, draft);
        }
        self.mark(shell, draft, after, |w| matches!(w, Wrong::TagMemory(_) | Wrong::TagEntries | Wrong::TagRegular | Wrong::NoTags));
    }

    /// Make the folder `after` (a mark made or taken off), unless the rules have something of `kinds` against
    /// its marks: then nothing changes, and the strip says why.
    fn mark(&mut self, shell: &mut Shell, draft: &mut Draft, after: Chips, kinds: impl Fn(&Wrong) -> bool) {
        let against = draft.checked.mark_problems(&after).into_iter().find(|p| kinds(&p.what));
        match against {
            Some(problem) => {
                self.notice = Some(draft.with_words(shell, |words| words.problem(&problem)));
                shell.sound.play(Cue::Refused);
                self.show_folder(shell, draft);
                self.show_detail(shell, draft);
            }
            None => {
                self.notice = None;
                if draft.edit(|content, side| side.set_folder(content, &after).is_ok()) {
                    shell.sound.play(Cue::Pick);
                }
                self.changed(shell, draft);
            }
        }
    }

    /// Take entry `i`'s chip out.
    fn remove(&mut self, shell: &mut Shell, draft: &mut Draft, i: usize) {
        if self.tagging == Some(i) {
            self.tagging = None;
        }
        if draft.edit(|content, side| edit::folder(content, side, FolderEdit::Clear(i))) {
            if self.slot.is_none() {
                self.slot = Some(i);
            }
            shell.sound.play(Cue::Back);
            self.changed(shell, draft);
        }
    }

    /// CLEAR, answered: every entry emptied and its marks with it, as one change (`Folder::EMPTY`). The cursor goes to
    /// the entry being filled.
    fn clear(&mut self, shell: &mut Shell, draft: &mut Draft) {
        self.tagging = None;
        self.notice = None;
        self.slot_expanded = None;
        let target = self.slot.unwrap_or(0);
        self.slot = Some(target);
        if draft.edit(|content, side| side.folder(content) != Chips::EMPTY && side.set_folder(content, &Chips::EMPTY).is_ok()) {
            shell.sound.play(Cue::Back);
        }
        self.changed(shell, draft);
        shell.nav.focus("slot", target as i32);
    }

    /// Where entry `from` dragged to `at` (the window's point) would land: the entry under the pointer; none off the
    /// folder.
    fn drop_at(shell: &Shell, at: i32) -> Option<usize> {
        editor::list_row(shell, "slot", editor::pointer_at(at), saito_battle::custom::folder::FOLDER_SIZE)
    }

    /// Move entry `from` to `to`, those between shifting toward where it was; its marks go with it (and the entry
    /// tagged first, waiting for its pair). It lands with a flash, and is the one marked.
    fn reorder(&mut self, shell: &mut Shell, draft: &mut Draft, from: usize, to: usize) {
        let content = draft.content().clone();
        let before = draft.side().folder(&content);
        let Some(after) = edit::folder_after(&content, &before, FolderEdit::Move(from, to)) else { return };
        if !draft.edit(|content, side| side.set_folder(content, &after).is_ok()) {
            return shell.sound.play(Cue::Refused);
        }
        self.tagging = self.tagging.map(|t| edit::moved(t, from, to));
        shell.sound.play(Cue::Pick);
        self.landed += 1;
        let ui = shell.ui();
        let view = ui.global::<FolderView>();
        view.set_landed(to as i32);
        view.set_landed_seq(self.landed);
        self.slot = Some(to);
        self.slot_expanded = None;
        self.described = Some(Described::Slot(to));
        self.notice = None;
        self.changed(shell, draft);
        shell.nav.focus("slot", to as i32);
    }

    /// The entry the cursor is on, if it is on one.
    fn focused_slot(shell: &Shell) -> Option<usize> {
        shell.nav.focused().filter(|k| k.id == "slot").map(|k| k.index.max(0) as usize)
    }

    fn sort_by(&mut self, shell: &mut Shell, draft: &mut Draft, sort: usize) {
        self.sort = sort.min(library_sorts(draft.kit.has_chip_codes()).count() - 1);
        self.row = 0;
        self.list(shell, draft);
        self.show_library(shell, draft);
        self.show_inline_details(shell, draft);
        let ui = shell.ui();
        shell.nav.list_to_top(&ui, "lib.rows");
    }

    fn sort_folder(&mut self, shell: &mut Shell, draft: &mut Draft, choice: usize) {
        self.slot_expanded = None;
        let has_codes = draft.kit.has_chip_codes();
        let count = folder_sorts(has_codes).count();
        if choice < count {
            self.folder_sort = choice;
        } else if choice == count {
            self.folder_descending = false;
        } else if choice == count + 1 {
            self.folder_descending = true;
        } else {
            return;
        }
        let Some((_, mode)) = folder_sorts(has_codes).nth(self.folder_sort) else { return };
        let descending = self.folder_descending;
        let content = draft.content().clone();
        let before = draft.side().folder(&content);
        let mut counts: HashMap<ChipHandle, usize> = HashMap::new();
        if matches!(mode, FolderSort::Count) {
            for chip in before.chips() {
                *counts.entry(chip.id).or_default() += 1;
            }
        }
        let names: HashMap<ChipHandle, String> = if matches!(mode, FolderSort::Name) {
            draft.with_words(shell, |words| before.chips().map(|c| (c.id, words.names.chip(c.id).to_lowercase())).collect())
        } else {
            HashMap::new()
        };
        let lib_key = |id: ChipHandle| {
            let key = content.defs.chip(id).key.as_str();
            let rank = draft.kit.order.chip_rank(saito_match::ids::local(key));
            (rank.is_none(), rank, key)
        };
        let cmp = |a: FolderChip, b: FolderChip| {
            let primary = match mode {
                FolderSort::Id => lib_key(a.id).cmp(&lib_key(b.id)),
                FolderSort::Code => a.code.0.cmp(&b.code.0),
                FolderSort::Name => names[&a.id].cmp(&names[&b.id]),
                FolderSort::Attack => build::chip_attack(&content, draft.checked.given(), b.id).cmp(&build::chip_attack(&content, draft.checked.given(), a.id)),
                FolderSort::Element => content.chip_icon_family(a.id).cmp(&content.chip_icon_family(b.id)),
                FolderSort::Mb => content.chip(a.id).mb.cmp(&content.chip(b.id).mb),
                FolderSort::Count => counts[&b.id].cmp(&counts[&a.id]),
            };
            let primary = if descending { primary.reverse() } else { primary };
            match mode {
                FolderSort::Id => primary.then_with(|| a.code.0.cmp(&b.code.0)),
                FolderSort::Code => primary.then_with(|| lib_key(a.id).cmp(&lib_key(b.id))),
                _ => primary.then_with(|| lib_key(a.id).cmp(&lib_key(b.id))).then_with(|| a.code.0.cmp(&b.code.0)),
            }
        };
        match edit::sort_folder(&before, cmp) {
            Some((after, new_pos)) => {
                if !draft.edit(|content, side| side.set_folder(content, &after).is_ok()) {
                    return shell.sound.play(Cue::Refused);
                }
                self.tagging = self.tagging.map(|t| new_pos[t]);
                shell.sound.play(Cue::Pick);
                self.slot = Some(0);
                self.described = Some(Described::Slot(0));
                self.notice = None;
                self.changed(shell, draft);
                let ui = shell.ui();
                shell.nav.list_to_top(&ui, "slot");
                shell.nav.focus("slot", 0);
            }
            None => {
                shell.sound.play(Cue::Pick);
                if let Some(slot) = self.slot {
                    shell.nav.focus("slot", slot as i32);
                }
            }
        }
    }
}

impl Tab for Folder {
    fn id(&self) -> EditorTab {
        EditorTab::Folder
    }

    /// The folder, its Regular chip and its tag chips.
    fn fields(&self, content: &Content) -> Vec<String> {
        [PlayerFact::Folder, PlayerFact::RegularChip, PlayerFact::TagChips].into_iter().filter_map(|role| content.defs.fact_name(role).map(str::to_string)).collect()
    }

    fn main(&self) -> &'static str {
        "slot"
    }

    fn cursor(&self) -> Option<usize> {
        self.slot
    }

    fn restore_cursor(&mut self, draft: &Draft, other_side: &saito_match::Side, cursor: Option<usize>, _is_undo: bool) {
        let content = draft.content();
        let now = draft.side().folder(content);
        let other = other_side.folder(content);
        let mut changed = (0..saito_battle::custom::folder::FOLDER_SIZE).filter(|&i| now.chips[i] != other.chips[i]);
        let target = match (changed.next(), changed.next()) {
            (Some(only), None) => Some(only),
            (None, _) => {
                if now.regular != other.regular {
                    now.regular.or(other.regular).map(|i| i as usize)
                } else if now.tags != other.tags {
                    match (now.tags, other.tags) {
                        (Some((a, _)), None) | (None, Some((a, _))) => Some(a as usize),
                        (Some((a, _)), Some((c, _))) if a != c => Some(a as usize),
                        (Some((_, b)), Some((_, _))) => Some(b as usize),
                        (None, None) => None,
                    }
                } else {
                    None
                }
            }
            _ => None,
        }
        .or(cursor);
        if let Some(slot) = target {
            let clamped = slot.min(saito_battle::custom::folder::FOLDER_SIZE - 1);
            self.slot = Some(clamped);
            self.described = Some(Described::Slot(clamped));
            self.in_library = false;
        }
    }

    fn show(&mut self, shell: &mut Shell, draft: &mut Draft) {
        self.slot = self.slot.map(|s| s.min(saito_battle::custom::folder::FOLDER_SIZE - 1));
        // (A phone turned sideways has the library beside the folder: its sheet shuts.)
        if !shell.scale.phone && shell.ui().global::<FolderView>().get_sheet() {
            match self.slot {
                Some(slot) => self.leave_library(shell, slot),
                None => self.leave_library_full(shell),
            }
        }
        if self.described.is_none()
            && let Some(slot) = self.slot
        {
            self.described = Some(Described::Slot(slot));
        }
        self.ask(draft);
        self.list(shell, draft);
        self.show_folder(shell, draft);
        self.show_library(shell, draft);
        self.show_detail(shell, draft);
    }

    fn hide(&mut self, shell: &mut Shell, _draft: &mut Draft) {
        // (A tag waiting for its pair is dropped; a phone's sheet shuts.)
        self.tagging = None;
        self.notice = None;
        self.hovered = None;
        self.hovered_code = None;
        let ui = shell.ui();
        if ui.global::<FolderView>().get_sheet() {
            ui.global::<FolderView>().set_sheet(false);
            shell.nav.close("lib.");
        }
    }

    fn activate(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, index: i32) {
        let ui = shell.ui();
        let view = ui.global::<FolderView>();
        match id {
            // An entry: on to the library, for a chip to put in it (on a phone, its sheet).
            "slot" => {
                self.on_slot(shell, draft, index.max(0) as usize);
                self.in_library = true;
                view.set_in_library(true);
                // (Its row is the one the cursor was last on there; with no rows, the search that left none.)
                let to = if self.pa_mode && !self.pa_catalog.is_empty() {
                    if self.pa_filtered.is_empty() {
                        crate::nav::Key::new("lib.search", 0)
                    } else {
                        let pa_row = self.pa_row.min(self.pa_filtered.len().saturating_sub(1)) as i32;
                        crate::nav::Key::new("lib.pa", pa_row)
                    }
                } else {
                    let row = self.row.min(self.rows.len().saturating_sub(1)) as i32;
                    if self.rows.is_empty() { crate::nav::Key::new("lib.search", 0) } else { crate::nav::Key::new("lib.rows", row) }
                };
                if shell.scale.phone {
                    view.set_sheet(true);
                    shell.nav.open("lib.", to);
                } else {
                    shell.nav.focus(&to.id, to.index);
                }
            }
            "lib.rows" => self.put(shell, draft, index.max(0) as usize),
            "lib.detail" if index >= 0 => {
                let r = index as usize;
                let opening = self.lib_expanded != Some(r);
                self.lib_expanded = if opening && r < self.rows.len() { Some(r) } else { None };
                shell.sound.play(if opening { Cue::Pick } else { Cue::Back });
                self.show_inline_details(shell, draft);
            }
            "slot.detail" if index >= 0 => {
                let i = index as usize;
                let has_chip = draft.side().folder(draft.content()).chips.get(i).copied().flatten().is_some();
                let opening = self.slot_expanded != Some(i) && has_chip;
                self.slot_expanded = if opening { Some(i) } else { None };
                shell.sound.play(if opening { Cue::Pick } else { Cue::Back });
                self.show_inline_details(shell, draft);
            }
            "lib.pa" => self.import_pa(shell, draft, index.max(0) as usize),
            "lib.mode-chips" => {
                if self.pa_mode {
                    self.pa_mode = false;
                    self.notice = None;
                    self.hovered = None;
                    self.hovered_code = None;
                    shell.sound.play(Cue::Pick);
                    self.show_library(shell, draft);
                    self.show_detail(shell, draft);
                    if !self.rows.is_empty() {
                        let row = self.row.min(self.rows.len().saturating_sub(1)) as i32;
                        shell.nav.focus("lib.rows", row);
                    }
                }
            }
            "lib.mode-pa" => {
                if !self.pa_mode && !self.pa_catalog.is_empty() {
                    self.pa_mode = true;
                    self.notice = None;
                    self.hovered = None;
                    self.hovered_code = None;
                    shell.sound.play(Cue::Pick);
                    self.show_library(shell, draft);
                    if !self.pa_filtered.is_empty() {
                        let row = self.pa_row.min(self.pa_filtered.len().saturating_sub(1));
                        self.pa_row = row;
                        self.described = Some(Described::Pa(row));
                        self.show_detail(shell, draft);
                        shell.nav.focus("lib.pa", row as i32);
                    } else {
                        self.show_detail(shell, draft);
                    }
                }
            }
            "lib.pa-fill-missing" => {
                if self.pa_fill_mode != PaFillMode::Missing {
                    self.pa_fill_mode = PaFillMode::Missing;
                    self.notice = None;
                    shell.sound.play(Cue::Pick);
                    self.show_pa_library(shell, draft);
                    self.show_detail(shell, draft);
                }
            }
            "lib.pa-fill-full" => {
                if self.pa_fill_mode != PaFillMode::Full {
                    self.pa_fill_mode = PaFillMode::Full;
                    self.notice = None;
                    shell.sound.play(Cue::Pick);
                    self.show_pa_library(shell, draft);
                    self.show_detail(shell, draft);
                }
            }
            "lib.sort" => {
                let labels = view.get_sorts();
                let options = library_sorts(draft.kit.has_chip_codes())
                    .map(|(i, _)| labels.row_data(i).unwrap_or_default().to_string())
                    .collect();
                shell.pick(id, 0, options, self.sort);
            }
            "lib.direction" => {
                self.descending = !self.descending;
                self.row = 0;
                self.list(shell, draft);
                self.show_library(shell, draft);
                self.show_inline_details(shell, draft);
                shell.nav.list_to_top(&ui, "lib.rows");
            }
            "lib.search-fuzzy" | "lib.search-desc" => {
                if id == "lib.search-fuzzy" {
                    shell.set_search_fuzzy_multilang(!shell.settings.search_fuzzy_multilang);
                } else {
                    shell.set_search_match_description(!shell.settings.search_match_description);
                }
                self.row = 0;
                shell.sound.play(Cue::Pick);
                self.list(shell, draft);
                if matches!(self.described, Some(Described::Row(r)) if r >= self.rows.len()) {
                    self.described = if self.rows.is_empty() { self.slot.map(Described::Slot) } else { Some(Described::Row(0)) };
                }
                self.show_library(shell, draft);
                self.show_detail(shell, draft);
                shell.nav.list_to_top(&ui, "lib.rows");
            }
            "lib.merge-codes" if draft.kit.has_chip_codes() => {
                shell.set_folder_merge_codes(!shell.settings.folder_merge_codes);
                self.row = 0;
                self.hovered_code = None;
                shell.sound.play(Cue::Pick);
                self.list(shell, draft);
                if matches!(self.described, Some(Described::Row(r)) if r >= self.rows.len()) {
                    self.described = if self.rows.is_empty() { self.slot.map(Described::Slot) } else { Some(Described::Row(0)) };
                }
                self.show_library(shell, draft);
                self.show_detail(shell, draft);
                shell.nav.list_to_top(&ui, "lib.rows");
            }
            "lib.filter" => {
                let filters = AlignFilter::for_game(&draft.kit.game);
                if let Some(&picked) = usize::try_from(index).ok().and_then(|i| filters.get(i)) {
                    if let Some(pos) = self.active_filters.iter().position(|&f| f == picked) {
                        self.active_filters.remove(pos);
                    } else {
                        self.active_filters.push(picked);
                    }
                    self.row = 0;
                    shell.sound.play(Cue::Pick);
                    self.list(shell, draft);
                    if matches!(self.described, Some(Described::Row(r)) if r >= self.rows.len()) {
                        self.described = if self.rows.is_empty() { self.slot.map(Described::Slot) } else { Some(Described::Row(0)) };
                    }
                    self.show_library(shell, draft);
                    self.show_detail(shell, draft);
                    shell.nav.list_to_top(&ui, "lib.rows");
                }
            }
            "lib.filter-clear" => {
                if !self.active_filters.is_empty() {
                    self.active_filters.clear();
                    self.row = 0;
                    shell.sound.play(Cue::Back);
                    self.list(shell, draft);
                    if matches!(self.described, Some(Described::Row(r)) if r >= self.rows.len()) {
                        self.described = if self.rows.is_empty() { self.slot.map(Described::Slot) } else { Some(Described::Row(0)) };
                    }
                    self.show_library(shell, draft);
                    self.show_detail(shell, draft);
                    shell.nav.list_to_top(&ui, "lib.rows");
                }
            }
            // A phone's sheet: what a slot's keys do, and shutting it.
            "lib.regular" => {
                if let Some(slot) = self.slot {
                    self.regular(shell, draft, slot);
                }
            }
            "lib.tag" => {
                if let Some(slot) = self.slot {
                    self.tag(shell, draft, slot);
                }
            }
            "lib.remove" => {
                if let Some(slot) = self.slot {
                    self.remove(shell, draft, slot);
                    self.leave_library(shell, slot);
                }
            }
            "lib.close" => match self.slot {
                Some(slot) => self.leave_library(shell, slot),
                None => self.leave_library_full(shell),
            },
            "folder.sort" => {
                if draft.side().folder(draft.content()).chips().count() <= 1 {
                    return shell.sound.play(Cue::Refused);
                }
                let labels = view.get_folder_sorts();
                let mut rows: Vec<(String, saito_ui::PickMark)> = folder_sorts(draft.kit.has_chip_codes())
                    .enumerate()
                    .map(|(i, (label, _))| {
                        (
                            labels.row_data(label).unwrap_or_default().to_string(),
                            saito_ui::PickMark { check: i == self.folder_sort, dim: false, line: false, value: Default::default() },
                        )
                    })
                    .collect();
                for (i, label) in view.get_folder_directions().iter().enumerate() {
                    let is_desc = i == 1;
                    rows.push((
                        label.to_string(),
                        saito_ui::PickMark {
                            check: self.folder_descending == is_desc,
                            dim: false,
                            line: i == 0,
                            value: Default::default(),
                        },
                    ));
                }
                shell.pick_marked(id, 0, &crate::nav::Key::new(id, 0), rows);
            }
            "clear" => {
                let empty = draft.side().folder(draft.content()).chips().next().is_none();
                editor::ask_clear(shell, view.get_clear_question(), empty);
            }
            _ => {}
        }
    }

    fn step(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, _index: i32, by: i32) {
        if id == "lib.sort" {
            let count = library_sorts(draft.kit.has_chip_codes()).count() as i32;
            self.sort_by(shell, draft, (self.sort as i32 + by).rem_euclid(count) as usize);
        }
    }

    fn choose(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, index: i32, choice: i32) {
        match id {
            "lib.sort" => self.sort_by(shell, draft, choice.max(0) as usize),
            "folder.sort" => self.sort_folder(shell, draft, choice.max(0) as usize),
            "code-select" if draft.kit.has_chip_codes() && index >= 0 && choice >= 0 => self.select_code(shell, draft, index as usize, choice as usize),
            "code-hover" if draft.kit.has_chip_codes() && index >= 0 => {
                let next = (choice >= 0).then_some((index as usize, choice as usize));
                if self.hovered_code != next {
                    self.hovered_code = next;
                    self.show_detail(shell, draft);
                }
            }
            "pa-step" if index >= 0 && choice != 0 => self.step_pa_variant(shell, draft, index as usize, choice),
            // An entry dragged: where it would land; let go there, it moves (over the library, its chip is taken
            // out; elsewhere off the folder, it goes back).
            "drag-over" if editor::over_library(shell, choice) => editor::show_remove(shell),
            "drag-over" => editor::show_drop(shell, Folder::drop_at(shell, choice), false),
            "drag-drop" => {
                editor::show_drop(shell, None, false);
                if index >= 0 && editor::over_library(shell, choice) {
                    self.remove(shell, draft, index as usize);
                } else if let Some(to) = Folder::drop_at(shell, choice).filter(|&to| to as i32 != index && index >= 0) {
                    self.reorder(shell, draft, index as usize, to);
                }
            }
            // A library's row dragged: the entry it would go in, in place of its chip (none shift); let go there, it
            // goes in, as a click puts it in the marked one; anywhere else, nothing.
            "drag-in-over" if index >= 0 => {
                self.show_ghost(shell, draft, index as usize);
                editor::show_landing(shell, "slot", Folder::drop_at(shell, choice), true);
            }
            "drag-in-drop" => {
                editor::show_drop(shell, None, false);
                self.ghost = None;
                if let Some(to) = Folder::drop_at(shell, choice).filter(|_| index >= 0) {
                    self.fill(shell, draft, index as usize, to);
                }
            }
            _ => {}
        }
    }

    fn edit(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, _index: i32, text: &str, _done: bool) {
        if id != "lib.search" {
            return;
        }
        self.search = text.chars().filter(|c| !c.is_control()).take(SEARCH_LENGTH).collect();
        self.list(shell, draft);
        self.show_library(shell, draft);
        self.show_detail(shell, draft);
        // (What the search finds is shown from its top.)
        let ui = shell.ui();
        if self.pa_mode {
            shell.nav.list_to_top(&ui, "lib.pa");
        } else {
            shell.nav.list_to_top(&ui, "lib.rows");
        }
    }

    /// The pointer on an entry or a row of the library: the strip describes its chip.
    fn hovered(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, index: i32, on: bool) {
        let what = match id {
            "slot" => Described::Slot(index.max(0) as usize),
            "lib.rows" => Described::Row(index.max(0) as usize),
            "lib.pa" => Described::Pa(index.max(0) as usize),
            _ => return,
        };
        if !on || !matches!(what, Described::Row(_)) {
            self.hovered_code = None;
        }
        if editor::hover(&mut self.hovered, what, on) {
            self.show_detail(shell, draft);
        }
    }

    /// Left and Right on a focused library row cycle through that chip's legal code pills
    /// (`*` first, then `A..Z`), or on a focused P.A. row cycle through recipe/code variants.
    /// Past the first pill/variant, Left falls through so navigation returns to the folder pane.
    fn route(&mut self, shell: &mut Shell, draft: &mut Draft, action: Action) -> bool {
        let Some(focused) = shell.nav.focused() else { return false };
        if focused.id == "lib.pa" {
            let pa_row = focused.index.max(0) as usize;
            let Some(entry) = self.pa_entry(pa_row) else { return false };
            if entry.variants.len() <= 1 {
                return false;
            }
            let pos = self.pa_variant_index(entry);
            let step = match action {
                Action::Left if pos > 0 => -1,
                Action::Right if pos + 1 < entry.variants.len() => 1,
                _ => return false,
            };
            self.step_pa_variant(shell, draft, pa_row, step);
            return true;
        }
        if focused.id != "lib.rows" || !draft.kit.has_chip_codes() {
            return false;
        }
        let row = focused.index.max(0) as usize;
        let Some(entry) = self.rows.get(row) else { return false };
        let pos = self.active_code_index(entry);
        let to = match action {
            Action::Left => pos.checked_sub(1),
            Action::Right => Some(pos + 1),
            _ => None,
        };
        let Some(to) = to.filter(|&c| c < entry.codes.len()) else { return false };
        self.select_code(shell, draft, row, to);
        true
    }

    /// (The strip follows the focus, the last thing moved, until the pointer goes onto another row.)
    fn focused(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, index: i32) {
        if self.hovered.take().is_some() && !matches!(id, "slot" | "lib.rows" | "lib.pa") {
            self.hovered_code = None;
            self.show_detail(shell, draft);
        }
        let ui = shell.ui();
        let view = ui.global::<FolderView>();
        match id {
            "slot" => {
                if self.suppress_slot_focus {
                    self.suppress_slot_focus = false;
                } else {
                    self.on_slot(shell, draft, index.max(0) as usize);
                }
            }
            "lib.rows" => {
                self.in_library = true;
                self.row = index.max(0) as usize;
                self.described = Some(Described::Row(self.row));
                self.notice = None;
                view.set_in_library(true);
                self.show_detail(shell, draft);
            }
            "lib.pa" => {
                self.in_library = true;
                self.pa_row = index.max(0) as usize;
                self.described = Some(Described::Pa(self.pa_row));
                self.notice = None;
                view.set_in_library(true);
                self.show_detail(shell, draft);
            }
            id if id.starts_with("lib.") => {
                self.in_library = true;
                view.set_in_library(true);
            }
            _ => {}
        }
    }

    /// R and T on an entry; X, CLEAR.
    fn key(&mut self, shell: &mut Shell, draft: &mut Draft, key: &KeyPress) -> bool {
        if editor::clear_key(shell, key) {
            self.activate(shell, draft, "clear", 0);
            return true;
        }
        if let Some(slot) = Folder::focused_slot(shell) {
            let allow_sort = crate::input::menu_action(key.code, key.shift, &shell.bindings).is_none();
            match key.code {
                KeyCode::KeyR if !key.repeat => self.regular(shell, draft, slot),
                KeyCode::KeyT if !key.repeat => self.tag(shell, draft, slot),
                KeyCode::KeyS if !key.repeat && allow_sort => self.activate(shell, draft, "folder.sort", 0),
                KeyCode::KeyR | KeyCode::KeyT => {}
                KeyCode::KeyS if allow_sort => {}
                _ => return false,
            }
            return true;
        }
        false
    }

    /// The pad's Select tags.
    fn button(&mut self, shell: &mut Shell, draft: &mut Draft, button: saito_gamepad::Button) -> bool {
        match (button, Folder::focused_slot(shell)) {
            (saito_gamepad::Button::Back, Some(slot)) => self.tag(shell, draft, slot),
            _ => return false,
        }
        true
    }

    /// Delete takes the entry's chip out; the pad's north button makes it the Regular chip.
    fn action(&mut self, shell: &mut Shell, draft: &mut Draft, action: Action) -> bool {
        let Some(slot) = Folder::focused_slot(shell) else { return false };
        match action {
            Action::Delete => self.remove(shell, draft, slot),
            Action::Alternate => self.regular(shell, draft, slot),
            _ => return false,
        }
        true
    }

    /// Esc in the library goes back to the entry being filled.
    fn back(&mut self, shell: &mut Shell, _draft: &mut Draft) -> bool {
        if shell.nav.focused().is_some_and(|k| k.id.starts_with("lib.")) || shell.ui().global::<FolderView>().get_sheet() {
            match self.slot {
                Some(slot) => self.leave_library(shell, slot),
                None => {
                    self.slot = Some(0);
                    self.leave_library(shell, 0);
                }
            }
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
    use super::{AlignFilter, next_empty_slot};
    use crate::builds::chip_align;
    use saito_ui::ChipAlign;

    #[test]
    fn exe45_sorts_skip_code_and_keep_each_modes_label() {
        use super::{FolderSort, Sort, folder_sorts, library_sorts};

        let codes = |game| !saito_match::capabilities::for_game(game).no_chip_codes;
        assert_eq!(
            library_sorts(codes("exe45")).collect::<Vec<_>>(),
            [(0, Sort::Library), (1, Sort::Name), (3, Sort::Mb), (4, Sort::Element), (5, Sort::Attack)]
        );
        let folder = folder_sorts(codes("exe45")).collect::<Vec<_>>();
        assert_eq!(folder.len(), 6);
        assert!(matches!(folder[1], (2, FolderSort::Name)));
        assert!(matches!(folder[5], (6, FolderSort::Count)));
        assert_eq!(library_sorts(codes("exe4")).nth(2), Some((2, Sort::Code)));
        assert!(matches!(folder_sorts(codes("exe4")).nth(1), Some((1, FolderSort::Code))));
    }

    #[test]
    fn next_empty_slot_prefers_forward_then_backward_then_none() {
        // S-169 scenario: slots 0..14 and 17..30 filled, slots 14, 15 empty after filling 16.
        let mut slots = [Some(1u8); 30];
        slots[14] = None;
        slots[15] = None;
        // Forward from 16 has no empty slots; scan backward finds 15 first.
        assert_eq!(next_empty_slot(&slots, 16), Some(15));
        slots[15] = Some(1);
        assert_eq!(next_empty_slot(&slots, 15), Some(14));
        slots[14] = Some(1);
        // Completely full: cursor disappears.
        assert_eq!(next_empty_slot(&slots, 14), None);

        // Forward empty slot takes priority over an earlier empty slot.
        slots[3] = None;
        slots[22] = None;
        assert_eq!(next_empty_slot(&slots, 10), Some(22));
        // After filling 22, forward has none so backward finds 3.
        slots[22] = Some(1);
        assert_eq!(next_empty_slot(&slots, 22), Some(3));
        // Filling the last slot at index 0 scans forward cleanly.
        slots[3] = Some(1);
        slots[29] = None;
        assert_eq!(next_empty_slot(&slots, 0), Some(29));
    }

    #[test]
    fn chip_align_matches_exe3_to_exe6_rules() {
        // EXE3: only the 4 Dark Chips (darkaura, bass, serenade, bass-137), no Light/Dark karma system.
        let exe3 = saito_match::testing::exe3_content();
        let mut exe3_dark = Vec::new();
        for (idx, c) in exe3.defs.chips.iter().enumerate() {
            let h = saito_content_api::ChipHandle(idx as u16);
            match chip_align(&exe3, "exe3", h) {
                ChipAlign::Exe3Dark => exe3_dark.push(saito_match::ids::local(&c.key).to_string()),
                ChipAlign::None => {}
                other => panic!("unexpected EXE3 alignment {other:?} on {}", c.key),
            }
        }
        exe3_dark.sort();
        assert_eq!(exe3_dark, ["bass", "bass-137", "darkaura", "serenade"]);

        // EXE4: 63 Light-only chips, 31 Dark-only chips; Poison Pharaoh PA and neutral chips have None.
        let exe4 = saito_match::testing::exe4_content();
        let (mut e4_light, mut e4_dark) = (0usize, 0usize);
        for (idx, c) in exe4.defs.chips.iter().enumerate() {
            let h = saito_content_api::ChipHandle(idx as u16);
            match chip_align(&exe4, "exe4", h) {
                ChipAlign::Light => e4_light += 1,
                ChipAlign::Dark => e4_dark += 1,
                ChipAlign::None => {}
                other => panic!("unexpected EXE4 alignment {other:?} on {}", c.key),
            }
        }
        assert_eq!((e4_light, e4_dark), (63, 31));
        assert_eq!(chip_align(&exe4, "exe4", saito_match::ids::chip(&exe4, "exe4", "bugfix").unwrap()), ChipAlign::Light);
        assert_eq!(chip_align(&exe4, "exe4", saito_match::ids::chip(&exe4, "exe4", "barr200").unwrap()), ChipAlign::Light);
        assert_eq!(chip_align(&exe4, "exe4", saito_match::ids::chip(&exe4, "exe4", "anubis").unwrap()), ChipAlign::Dark);
        assert_eq!(chip_align(&exe4, "exe4", saito_match::ids::chip(&exe4, "exe4", "blakbarr").unwrap()), ChipAlign::Dark);
        assert_eq!(chip_align(&exe4, "exe4", saito_match::ids::chip(&exe4, "exe4", "lifeaura").unwrap()), ChipAlign::None);
        assert_eq!(chip_align(&exe4, "exe4", saito_match::ids::chip(&exe4, "exe4", "poisphar").unwrap()), ChipAlign::None);

        // EXE5: 55 Light-only, 26 Dark-only, 12 Dark Chips (`flags.dark`).
        let exe5 = saito_match::testing::exe5_content();
        let (mut e5_light, mut e5_dark, mut e5_dark_chip) = (0usize, 0usize, 0usize);
        for (idx, c) in exe5.defs.chips.iter().enumerate() {
            let h = saito_content_api::ChipHandle(idx as u16);
            match chip_align(&exe5, "exe5", h) {
                ChipAlign::Light => e5_light += 1,
                ChipAlign::Dark => e5_dark += 1,
                ChipAlign::DarkChip => e5_dark_chip += 1,
                ChipAlign::None => {}
                other => panic!("unexpected EXE5 alignment {other:?} on {}", c.key),
            }
        }
        assert_eq!((e5_light, e5_dark, e5_dark_chip), (55, 26, 12));
        assert_eq!(chip_align(&exe5, "exe5", saito_match::ids::chip(&exe5, "exe5", "bugfix").unwrap()), ChipAlign::Light);
        assert_eq!(chip_align(&exe5, "exe5", saito_match::ids::chip(&exe5, "exe5", "anubis").unwrap()), ChipAlign::Dark);
        assert_eq!(chip_align(&exe5, "exe5", saito_match::ids::chip(&exe5, "exe5", "darkinvs").unwrap()), ChipAlign::DarkChip);
        assert_eq!(chip_align(&exe5, "exe5", saito_match::ids::chip(&exe5, "exe5", "poisphar").unwrap()), ChipAlign::None);

        // EXE6: no alignment hints at all.
        let exe6 = saito_match::testing::exe6_content();
        for (idx, c) in exe6.defs.chips.iter().enumerate() {
            let h = saito_content_api::ChipHandle(idx as u16);
            assert_eq!(chip_align(&exe6, "exe6", h), ChipAlign::None, "EXE6 chip {} should have no alignment hint", c.key);
        }
    }

    #[test]
    fn align_filters_match_expected_games_and_values() {
        assert_eq!(AlignFilter::for_game("exe1"), &[AlignFilter::Standard, AlignFilter::Navi]);
        assert_eq!(AlignFilter::for_game(oss_compat::ROOT), &[AlignFilter::Standard, AlignFilter::Navi]);
        assert_eq!(AlignFilter::for_game("exe2"), &[AlignFilter::Standard, AlignFilter::Navi]);
        assert_eq!(
            AlignFilter::for_game("exe3"),
            &[AlignFilter::Standard, AlignFilter::Mega, AlignFilter::Giga, AlignFilter::Exe3Dark]
        );
        assert_eq!(
            AlignFilter::for_game("exe4"),
            &[AlignFilter::Standard, AlignFilter::Mega, AlignFilter::Giga, AlignFilter::Neutral, AlignFilter::Light, AlignFilter::Dark]
        );
        assert_eq!(
            AlignFilter::for_game("exe5"),
            &[AlignFilter::Standard, AlignFilter::Mega, AlignFilter::Giga, AlignFilter::Neutral, AlignFilter::Light, AlignFilter::Dark, AlignFilter::DarkChip]
        );
        assert_eq!(AlignFilter::for_game("exe6"), &[AlignFilter::Standard, AlignFilter::Mega, AlignFilter::Giga]);

        assert!(AlignFilter::has_align_hints("exe3"));
        assert!(AlignFilter::has_align_hints("exe4"));
        assert!(AlignFilter::has_align_hints("exe5"));
        assert!(!AlignFilter::has_align_hints("exe6"));

        // EXE3: Standard / Mega / Giga (including Giga dark chips) / Dark, with OR within Class and AND across groups.
        let exe3 = saito_match::testing::exe3_content();
        let e3_cannon = saito_match::ids::chip(&exe3, "exe3", "cannon").unwrap();
        let e3_navrcycl = saito_match::ids::chip(&exe3, "exe3", "navrcycl").unwrap();
        let e3_bass = saito_match::ids::chip(&exe3, "exe3", "bass").unwrap();
        assert!(AlignFilter::matches_all(&[], &exe3, "exe3", e3_cannon));
        assert!(AlignFilter::matches_all(&[AlignFilter::Standard], &exe3, "exe3", e3_cannon));
        assert!(!AlignFilter::matches_all(&[AlignFilter::Mega], &exe3, "exe3", e3_cannon));
        assert!(AlignFilter::matches_all(&[AlignFilter::Standard, AlignFilter::Giga], &exe3, "exe3", e3_cannon));
        assert!(AlignFilter::matches_all(&[AlignFilter::Standard, AlignFilter::Giga], &exe3, "exe3", e3_navrcycl));
        assert!(!AlignFilter::matches_all(&[AlignFilter::Giga, AlignFilter::Exe3Dark], &exe3, "exe3", e3_navrcycl));
        assert!(AlignFilter::matches_all(&[AlignFilter::Giga, AlignFilter::Exe3Dark], &exe3, "exe3", e3_bass));
        assert!(!AlignFilter::matches_all(&[AlignFilter::Standard, AlignFilter::Exe3Dark], &exe3, "exe3", e3_bass));

        // EXE4: Dark MegaMan usable Standard chips = `S + Neutral + Dark` (includes Neutral S + Dark S, excludes Light S & Mega/Giga).
        use saito_battle::content::ChipClass;
        let exe4 = saito_match::testing::exe4_content();
        let e4_neutral_s = saito_match::ids::chip(&exe4, "exe4", "cannon").unwrap();
        let e4_light_s = exe4
            .defs
            .chips
            .iter()
            .enumerate()
            .map(|(i, _)| saito_content_api::ChipHandle(i as u16))
            .find(|&h| exe4.chip(h).class == ChipClass::Standard && chip_align(&exe4, "exe4", h) == ChipAlign::Light)
            .expect("EXE4 has Light Standard chips");
        let e4_dark_s = exe4
            .defs
            .chips
            .iter()
            .enumerate()
            .map(|(i, _)| saito_content_api::ChipHandle(i as u16))
            .find(|&h| exe4.chip(h).class == ChipClass::Standard && chip_align(&exe4, "exe4", h) == ChipAlign::Dark)
            .expect("EXE4 has Dark Standard chips");
        let e4_dark_mega = exe4
            .defs
            .chips
            .iter()
            .enumerate()
            .map(|(i, _)| saito_content_api::ChipHandle(i as u16))
            .find(|&h| exe4.chip(h).class == ChipClass::Mega && chip_align(&exe4, "exe4", h) == ChipAlign::Dark)
            .expect("EXE4 has Dark Mega chips");
        let dark_usable_s = [AlignFilter::Standard, AlignFilter::Neutral, AlignFilter::Dark];
        assert!(AlignFilter::matches_all(&dark_usable_s, &exe4, "exe4", e4_neutral_s));
        assert!(AlignFilter::matches_all(&dark_usable_s, &exe4, "exe4", e4_dark_s));
        assert!(!AlignFilter::matches_all(&dark_usable_s, &exe4, "exe4", e4_light_s));
        assert!(!AlignFilter::matches_all(&dark_usable_s, &exe4, "exe4", e4_dark_mega));
        // `S + Dark` alone shows only Dark Standard chips.
        assert!(!AlignFilter::matches_all(&[AlignFilter::Standard, AlignFilter::Dark], &exe4, "exe4", e4_neutral_s));
        assert!(AlignFilter::matches_all(&[AlignFilter::Standard, AlignFilter::Dark], &exe4, "exe4", e4_dark_s));

        // EXE5: Dark Chips (`flags.dark`) match when `DarkChip` is selected (even with alignment filters) and are excluded otherwise.
        let exe5 = saito_match::testing::exe5_content();
        let e5_cannon = saito_match::ids::chip(&exe5, "exe5", "cannon").unwrap();
        let e5_darkinvs = saito_match::ids::chip(&exe5, "exe5", "darkinvs").unwrap();
        let e5_bugfix = saito_match::ids::chip(&exe5, "exe5", "bugfix").unwrap();
        let e5_anubis = saito_match::ids::chip(&exe5, "exe5", "anubis").unwrap();
        assert!(AlignFilter::matches_all(&[AlignFilter::DarkChip], &exe5, "exe5", e5_darkinvs));
        assert!(!AlignFilter::matches_all(&[AlignFilter::DarkChip], &exe5, "exe5", e5_cannon));
        assert!(!AlignFilter::matches_all(&[AlignFilter::Standard], &exe5, "exe5", e5_darkinvs));
        assert!(!AlignFilter::matches_all(&[AlignFilter::Dark], &exe5, "exe5", e5_darkinvs));
        assert!(!AlignFilter::matches_all(&[AlignFilter::Standard, AlignFilter::Neutral, AlignFilter::Dark], &exe5, "exe5", e5_darkinvs));
        // Combining `S + Neutral + Dark + DarkChip` includes Neutral S + Dark S + all Dark Chips, while excluding Light/Mega.
        let e5_evil_s_and_dark = [AlignFilter::Standard, AlignFilter::Neutral, AlignFilter::Dark, AlignFilter::DarkChip];
        assert!(AlignFilter::matches_all(&e5_evil_s_and_dark, &exe5, "exe5", e5_cannon));
        assert!(AlignFilter::matches_all(&e5_evil_s_and_dark, &exe5, "exe5", e5_darkinvs));
        assert!(!AlignFilter::matches_all(&e5_evil_s_and_dark, &exe5, "exe5", e5_bugfix));
        assert!(!AlignFilter::matches_all(&e5_evil_s_and_dark, &exe5, "exe5", e5_anubis));
        // `Mega + Light` matches BugFix (Mega Light) but not Anubis (Mega Dark).
        assert!(AlignFilter::matches_all(&[AlignFilter::Mega, AlignFilter::Light], &exe5, "exe5", e5_bugfix));
        assert!(!AlignFilter::matches_all(&[AlignFilter::Mega, AlignFilter::Light], &exe5, "exe5", e5_anubis));

        // EXE6: Standard / Mega / Giga multi-select.
        let exe6 = saito_match::testing::exe6_content();
        let e6_cannon = saito_match::ids::chip(&exe6, "exe6", "cannon").unwrap();
        let e6_tenguman = saito_match::ids::chip(&exe6, "exe6", "tenguman").unwrap();
        let e6_bass = saito_match::ids::chip(&exe6, "exe6", "bass").unwrap();
        assert!(AlignFilter::matches_all(&[AlignFilter::Standard, AlignFilter::Giga], &exe6, "exe6", e6_cannon));
        assert!(!AlignFilter::matches_all(&[AlignFilter::Standard, AlignFilter::Giga], &exe6, "exe6", e6_tenguman));
        assert!(AlignFilter::matches_all(&[AlignFilter::Standard, AlignFilter::Giga], &exe6, "exe6", e6_bass));
    }

    #[test]
    fn merge_library_rows_puts_asterisk_first_and_handles_code_sort() {
        use super::{code_rank, merge_library_rows};
        use saito_battle::content::ChipCode;
        use saito_battle::custom::FolderChip;
        use saito_content_api::ChipHandle;
        use saito_match::build::Sort;
        use std::collections::HashSet;

        let a = ChipCode::from_letter('A').unwrap();
        let b = ChipCode::from_letter('B').unwrap();
        let c = ChipCode::from_letter('C').unwrap();
        let s = ChipCode::from_letter('S').unwrap();
        let star = ChipCode::ASTERISK;
        assert!(code_rank(star) < code_rank(a));
        assert!(code_rank(a) < code_rank(s));

        let chip_pa = ChipHandle(1);
        let chip_grab = ChipHandle(2);
        let chip_sword = ChipHandle(3);
        let chip_blocked = ChipHandle(4);

        let flat = vec![
            FolderChip::new(chip_pa, a),
            FolderChip::new(chip_pa, b),
            FolderChip::new(chip_pa, c),
            FolderChip::new(chip_pa, star),
            FolderChip::new(chip_sword, s),
            FolderChip::new(chip_sword, b),
            FolderChip::new(chip_grab, b),
            FolderChip::new(chip_grab, s),
            FolderChip::new(chip_grab, star),
            FolderChip::new(chip_blocked, star),
        ];
        let code_run: HashSet<ChipHandle> = [chip_pa].into_iter().collect();

        // Library order: one row per allowed chip, `*` placed first, disallowed chip omitted.
        let merged = merge_library_rows(&flat, Sort::Library, false, &code_run, |id, code| !(id == chip_blocked && code == star));
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[0].id, chip_pa);
        assert_eq!(merged[0].codes, vec![star, a, b, c]);
        assert!(merged[0].code_run_pa);
        assert_eq!(merged[1].id, chip_sword);
        assert_eq!(merged[1].codes, vec![b, s]);
        assert!(!merged[1].code_run_pa);
        assert_eq!(merged[2].id, chip_grab);
        assert_eq!(merged[2].codes, vec![star, b, s]);
        assert!(!merged[2].code_run_pa);

        // Sort::Code ascending puts `*`-first chips before letter-only chips, preserving library order on ties.
        let by_code_asc = merge_library_rows(&flat, Sort::Code, false, &code_run, |id, _| id != chip_blocked);
        let asc_ids: Vec<ChipHandle> = by_code_asc.iter().map(|r| r.id).collect();
        assert_eq!(asc_ids, vec![chip_pa, chip_grab, chip_sword]);

        // Sort::Code descending puts higher primary code first while keeping `*` ties in library order.
        let by_code_desc = merge_library_rows(&flat, Sort::Code, true, &code_run, |id, _| id != chip_blocked);
        let desc_ids: Vec<ChipHandle> = by_code_desc.iter().map(|r| r.id).collect();
        assert_eq!(desc_ids, vec![chip_sword, chip_pa, chip_grab]);

        // Disallowing `*` on a single chip leaves its legal letter codes sorted A..Z.
        let no_star_grab = merge_library_rows(&flat, Sort::Library, false, &code_run, |id, code| id != chip_blocked && !(id == chip_grab && code == star));
        assert_eq!(no_star_grab[2].codes, vec![b, s]);
    }

    #[test]
    fn flat_library_rows_keeps_one_row_per_code_in_classic_code_sort_order() {
        use super::flat_library_rows;
        use saito_battle::content::ChipCode;
        use saito_battle::custom::FolderChip;
        use saito_content_api::ChipHandle;

        let a = ChipCode::from_letter('A').unwrap();
        let b = ChipCode::from_letter('B').unwrap();
        let s = ChipCode::from_letter('S').unwrap();
        let star = ChipCode::ASTERISK;
        let chip_pa = ChipHandle(1);
        let chip_grab = ChipHandle(2);
        let chip_blocked = ChipHandle(3);

        // Input already sorted by classic `Sort::Code` (A, B, S, *):
        // chips that also have `*` still appear under their letter codes.
        let sorted = vec![
            FolderChip::new(chip_pa, a),
            FolderChip::new(chip_pa, b),
            FolderChip::new(chip_grab, b),
            FolderChip::new(chip_grab, s),
            FolderChip::new(chip_pa, star),
            FolderChip::new(chip_grab, star),
            FolderChip::new(chip_blocked, star),
        ];
        let rows = flat_library_rows(&sorted, |id, _| id != chip_blocked);
        assert_eq!(rows.len(), 6);
        let pairs: Vec<(ChipHandle, ChipCode)> = rows.iter().map(|r| {
            assert_eq!(r.codes.len(), 1);
            assert!(!r.code_run_pa);
            (r.id, r.codes[0])
        }).collect();
        assert_eq!(
            pairs,
            vec![
                (chip_pa, a),
                (chip_pa, b),
                (chip_grab, b),
                (chip_grab, s),
                (chip_pa, star),
                (chip_grab, star),
            ]
        );
    }

    #[test]
    fn code_run_pa_chips_detects_real_exe_materials() {
        use super::code_run_pa_chips;

        let exe6 = saito_match::testing::exe6_content();
        let e6_pa = code_run_pa_chips(&exe6);
        assert!(e6_pa.contains(&saito_match::ids::chip(&exe6, "exe6", "cannon").unwrap()));
        assert!(e6_pa.contains(&saito_match::ids::chip(&exe6, "exe6", "hicannon").unwrap()));
        assert!(e6_pa.contains(&saito_match::ids::chip(&exe6, "exe6", "m-cannon").unwrap()));
        assert!(!e6_pa.contains(&saito_match::ids::chip(&exe6, "exe6", "areagrab").unwrap()));

        let exe4 = saito_match::testing::exe4_content();
        let e4_pa = code_run_pa_chips(&exe4);
        assert!(e4_pa.contains(&saito_match::ids::chip(&exe4, "exe4", "airhoc1").unwrap()));
        assert!(!e4_pa.contains(&saito_match::ids::chip(&exe4, "exe4", "areagrab").unwrap()));

        let exe3 = saito_match::testing::exe3_content();
        let e3_pa = code_run_pa_chips(&exe3);
        assert!(e3_pa.contains(&saito_match::ids::chip(&exe3, "exe3", "cannon").unwrap()));
        assert!(e3_pa.contains(&saito_match::ids::chip(&exe3, "exe3", "spreader").unwrap()));
        assert!(!e3_pa.contains(&saito_match::ids::chip(&exe3, "exe3", "areagrab").unwrap()));
    }
}
