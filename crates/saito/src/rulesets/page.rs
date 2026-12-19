//! A ruleset's page (docs/design/app-ui.md §2.59): what a ruleset allows, one category at a time, changed and
//! saved at once where it is the player's own; a preset's, or the host's ruleset a joiner views, read alone (its
//! DUPLICATE makes the player's own copy). The lobby and the build editor open it over themselves ([`Page::open`])
//! and hand it the controls whose names begin [`PREFIX`] and the answer to its question ([`DELETE`]); what it did
//! that the screen must hear of it says ([`Outcome`]): the ruleset it shows is another, or changed, or gone.
//!
//! A category another is kept within (`saito_match::ruleset::Category::within`: EXE5's party, its partners' programs
//! kept per navi) is one page, paired: its items (the navis) at the left, All first, each with its allow box and what
//! the inner category holds back for it alone; the one chosen's inner items beside them (the programs, every navi's ban
//! dashed). The inner category has no row of its own in the list.
//!
//! The UI is ui/ruleset.slint (`RulesetPage`, `RulesetView`).

use crate::builds::Kit;
use crate::builds::search::{MAX_QUERY_LEN, Query, Tier};
use crate::games::Names;
use crate::nav::Key;
use crate::rulesets::{NAME_LENGTH, Pickable, shown_name, store};
use crate::shell::{Dialog, Shell};
use crate::sound::Cue;
use saito_content_api::{ChipHandle, EntryHandle, FormHandle, NaviHandle, Registry};
use saito_match::ruleset::{Category, Item, Limits, Name, Rulesets};
use saito_ui::{ButtonKind, DialogButton, RulesetCategory, RulesetChoice, RulesetItem, RulesetKey, RulesetLimitRow, RulesetProgram, RulesetSection, RulesetView};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::rc::Rc;
use std::sync::Arc;

/// What the page's controls' names begin with: the focus's scope while it is open.
pub const PREFIX: &str = "rules.";

/// A ruleset file's extensions, as the system's file dialogs ask for them.
const EXTENSIONS: [&str; 1] = [store::EXTENSION];

/// What ruleset files chosen in the system's dialog are for, as the screen that shows the page hears them
/// (`Screen::chosen`).
pub const RULESET_FILES: &str = "rulesets";

/// The tag of the question DELETE asks (`Screen::answered`: 1 deletes).
pub const DELETE: &str = "rules.delete";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LimitKind {
    StandardCopies,
    MbTier(usize),
    MegaCopies,
    MegaTotal,
    GigaCopies,
    GigaTotal,
    DarkCopies,
    DarkTotal,
    RegularMb,
    TagMb,
    PatchCardMb,
    FoldrBakOnce,
    PaLimit,
    StarTotal,
}

const MAX_LIMIT_DIGITS: usize = 3;

/// Filter inline numeric limit input to ASCII digits (up to [`MAX_LIMIT_DIGITS`]) (`S-211`).
fn sanitize_limit_digits(text: &str) -> String {
    text.chars().filter(|c| c.is_ascii_digit()).take(MAX_LIMIT_DIGITS).collect()
}

impl LimitKind {
    const fn is_numeric(self) -> bool {
        !matches!(self, LimitKind::FoldrBakOnce | LimitKind::PaLimit)
    }

    /// Initial digits placed into the inline numeric input when editing begins (`""` for unset optional defaults).
    fn edit_text(self, limits: &Limits, caps: saito_match::capabilities::GameCapabilities) -> String {
        let mb_tiered = caps.mb_tier_copy_limits;
        match self {
            LimitKind::StandardCopies => limits.standard_copies.unwrap_or(caps.default_standard_copies).to_string(),
            LimitKind::MbTier(t) => {
                let default = if mb_tiered { Limits::EXE6_MB_DEFAULTS[t] } else { Limits::DEFAULT_STANDARD_COPIES };
                limits.mb_tier_copies[t].unwrap_or(default).to_string()
            }
            LimitKind::MegaCopies => match limits.mega_copies {
                Some(v) => v.to_string(),
                None if mb_tiered => String::new(),
                None => caps.default_mega_copies.to_string(),
            },
            LimitKind::MegaTotal => limits.mega_total.map_or_else(String::new, |v| v.to_string()),
            LimitKind::GigaCopies => match limits.giga_copies {
                Some(v) => v.to_string(),
                None if mb_tiered => String::new(),
                None => caps.default_giga_copies.to_string(),
            },
            LimitKind::GigaTotal => limits.giga_total.map_or_else(String::new, |v| v.to_string()),
            LimitKind::DarkCopies => limits.dark_copies.unwrap_or(Limits::DEFAULT_DARK_COPIES).to_string(),
            LimitKind::DarkTotal => limits.dark_total.unwrap_or(Limits::DEFAULT_DARK_TOTAL).to_string(),
            LimitKind::RegularMb => limits.regular_mb.map_or_else(String::new, |v| v.to_string()),
            LimitKind::TagMb => limits.tag_mb.unwrap_or(Limits::DEFAULT_TAG_MB).to_string(),
            LimitKind::PatchCardMb => limits.patch_card_mb.unwrap_or(Limits::DEFAULT_PATCH_CARD_MB).to_string(),
            LimitKind::StarTotal => limits.star_total.map_or_else(String::new, |v| v.to_string()),
            LimitKind::FoldrBakOnce | LimitKind::PaLimit => String::new(),
        }
    }

    /// Apply keyboard-typed numeric input to `limits`, clamping to valid bounds (`""` resets to default).
    /// Returns the slide direction (`+1` or `-1`) if the stored limit changed.
    fn apply_numeric_input(self, limits: &mut Limits, caps: saito_match::capabilities::GameCapabilities, raw: &str) -> Option<i32> {
        if !self.is_numeric() {
            return None;
        }
        let digits = sanitize_limit_digits(raw);
        let parsed = if digits.is_empty() { None } else { digits.parse::<u32>().ok() };
        let mb_tiered = caps.mb_tier_copy_limits;
        let set_fixed = |slot: &mut Option<u32>, default: u32, max: u32| -> Option<i32> {
            let before = slot.unwrap_or(default);
            let next = parsed.map_or(default, |v| v.min(max));
            *slot = (next != default).then_some(next);
            (next != before).then_some(if next > before { 1 } else { -1 })
        };
        let set_opt = |slot: &mut Option<u32>, max: u32| -> Option<i32> {
            let before = *slot;
            let next = parsed.map(|v| v.min(max));
            *slot = next;
            (next != before).then_some(match (before, next) {
                (Some(a), Some(b)) if b < a => -1,
                (Some(_), None) => -1,
                _ => 1,
            })
        };
        match self {
            LimitKind::StandardCopies => set_fixed(&mut limits.standard_copies, caps.default_standard_copies, 30),
            LimitKind::MbTier(t) => {
                let default = if mb_tiered { Limits::EXE6_MB_DEFAULTS[t] } else { Limits::DEFAULT_STANDARD_COPIES };
                set_fixed(&mut limits.mb_tier_copies[t], default, 30)
            }
            LimitKind::MegaCopies if mb_tiered => set_opt(&mut limits.mega_copies, 30),
            LimitKind::MegaCopies => set_fixed(&mut limits.mega_copies, caps.default_mega_copies, 30),
            LimitKind::MegaTotal => set_opt(&mut limits.mega_total, 30),
            LimitKind::GigaCopies if mb_tiered => set_opt(&mut limits.giga_copies, 30),
            LimitKind::GigaCopies => set_fixed(&mut limits.giga_copies, caps.default_giga_copies, 30),
            LimitKind::GigaTotal => set_opt(&mut limits.giga_total, 30),
            LimitKind::DarkCopies => set_fixed(&mut limits.dark_copies, Limits::DEFAULT_DARK_COPIES, 30),
            LimitKind::DarkTotal => set_fixed(&mut limits.dark_total, Limits::DEFAULT_DARK_TOTAL, 30),
            LimitKind::RegularMb => set_opt(&mut limits.regular_mb, 99),
            LimitKind::TagMb => set_fixed(&mut limits.tag_mb, Limits::DEFAULT_TAG_MB, 198),
            LimitKind::PatchCardMb => set_fixed(&mut limits.patch_card_mb, Limits::DEFAULT_PATCH_CARD_MB, 500),
            LimitKind::StarTotal => set_opt(&mut limits.star_total, 30),
            LimitKind::FoldrBakOnce | LimitKind::PaLimit => None,
        }
    }
}

/// What the page did that the screen that opened it hears of.
#[derive(Debug)]
pub enum Outcome {
    Nothing,
    /// The ruleset shown changed and was saved, or is another (a duplicate, now the player's own): it is the one
    /// the player picked, as it now stands.
    Changed(Pickable),
    /// The ruleset shown (the player's own) was renamed `to` from `from`, and saved: the builds made for it are made
    /// for it by its new name already (`rulesets::rename`), on disk; it is the one the player picked.
    Renamed { from: Name, to: Pickable },
    /// The ruleset shown was deleted, and the page closed.
    Deleted,
}

/// Result of [`Page::frame`]: any completed ruleset change plus whether a deferred Back close should run now.
#[derive(Debug)]
pub struct FrameOutcome {
    pub outcome: Outcome,
    pub close: bool,
}

/// A ruleset's page, open.
pub struct Page {
    kit: Rc<Kit>,
    rulesets: Arc<Rulesets>,
    shown: Pickable,
    /// The host's ruleset, viewed by a joiner: read alone, whatever it is.
    viewed: bool,
    /// The category shown, by its place in the list (the categories but those within another), and what its items
    /// are filtered by.
    category: usize,
    search: String,
    /// The items listed of the category shown, by handle, in its list's order.
    rows: Vec<Item>,
    /// In a category in sections, each shown row's section (by its place in `RulesetView.sections`).
    row_sections: Vec<usize>,
    /// The quick choices' rows, changed in place where their count stays (their controls made again would drop the
    /// focus a press on one left there).
    choices: Rc<VecModel<RulesetChoice>>,
    /// The limit-adjustment rows, updated in place so stepping one row only animates that row's Stepper.
    limits: Rc<VecModel<RulesetLimitRow>>,
    /// Paired: the keys' rows shown (None the row of every key, first), the key chosen (None: every key's), the inner
    /// category's items shown, in order.
    keys: Vec<Option<u16>>,
    key: Option<u16>,
    programs: Vec<Item>,
    /// In-flight online moderation check for a custom ruleset rename, with any deferred Back close.
    pending_rename: Option<crate::moderation::PendingRename<()>>,
}

/// Update limit rows in place when row count is unchanged so stepping one row only updates that row
/// and does not remount sibling `Stepper` controls (preventing spurious slide-in animations, S-211).
/// Returns the updated row indices when updated in place, or `None` when the model was replaced wholesale.
fn sync_limits_model(model: &VecModel<RulesetLimitRow>, rows: Vec<RulesetLimitRow>) -> Option<Vec<usize>> {
    if model.row_count() == rows.len() {
        let mut updated = Vec::new();
        for (i, row) in rows.into_iter().enumerate() {
            if model.row_data(i).as_ref() != Some(&row) {
                model.set_row_data(i, row);
                updated.push(i);
            }
        }
        Some(updated)
    } else {
        model.set_vec(rows);
        None
    }
}

/// A name as it is typed: one line, no room at its start, [`NAME_LENGTH`] letters at most.
fn clean_name(text: &str) -> String {
    let line: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    line.trim_start().chars().take(NAME_LENGTH).collect()
}

impl Page {
    /// Open `shown`'s page over the screen shown, its Back saying where it goes (`back`: the view's LOBBY or
    /// EDITOR), read alone where it is `viewed` (the host's ruleset, in a joiner's lobby). None where the game
    /// says nothing of its rulesets.
    pub fn open(shell: &mut Shell, kit: Rc<Kit>, shown: Pickable, viewed: bool, back: &str) -> Option<Page> {
        let rulesets = kit.rulesets()?;
        let choices = Rc::new(VecModel::default());
        let limits = Rc::new(VecModel::default());
        let mut page = Page {
            kit,
            rulesets,
            shown,
            viewed,
            category: 0,
            search: String::new(),
            rows: Vec::new(),
            row_sections: Vec::new(),
            choices: choices.clone(),
            limits: limits.clone(),
            keys: Vec::new(),
            key: None,
            programs: Vec::new(),
            pending_rename: None,
        };
        let ui = shell.ui();
        let view = ui.global::<RulesetView>();
        view.set_choices(ModelRc::from(choices));
        view.set_limits(ModelRc::from(limits));
        view.set_back(back.into());
        view.set_search(Default::default());
        page.show(shell);
        shell.swap_page(true);
        shell.nav.open(PREFIX, Key::new("rules.categories", 0));
        if shell.scale.phone {
            shell.nav.focus("rules.category", 0);
        } else if shell.scale.sideways {
            shell.nav.focus("rules.tab", page.category as i32);
        }
        Some(page)
    }

    /// Close the page: the focus goes back where it was under it.
    pub fn close(self, shell: &mut Shell) {
        shell.ui().global::<RulesetView>().set_renaming(false);
        shell.swap_page(false);
        shell.nav.close(PREFIX);
    }

    /// Defer closing the page if an online ruleset-rename check is still in flight.
    /// Returns `true` if the close was deferred until [`Page::frame`] settles the check.
    pub fn defer_close(&mut self) -> bool {
        let Some(pending) = self.pending_rename.as_mut() else {
            return false;
        };
        pending.defer_exit(());
        true
    }

    /// Whether the controls `id` names are the page's.
    pub fn owns(id: &str) -> bool {
        id.starts_with(PREFIX)
    }

    /// The lobby's ruleset as it stands now, where this page views it (a joiner's view of the host's): shown as
    /// the host changes it, as they change it (the user: "show live edits of host's ruleset"). The category, the
    /// search and the cursor stay where the player has them.
    pub fn follow(&mut self, shell: &Shell, ruleset: &saito_match::ruleset::Ruleset) {
        if self.viewed && self.shown.ruleset != *ruleset {
            self.shown.ruleset = ruleset.clone();
            self.show(shell);
        }
    }

    /// The ruleset can be changed here: the player's own, not one viewed.
    fn editable(&self) -> bool {
        !self.viewed && self.shown.path.is_some()
    }

    /// The categories the list shows (those within another are shown on its page), by their places among the
    /// game's.
    fn listed(&self) -> Vec<usize> {
        (0..self.rulesets.categories.len()).filter(|&i| self.rulesets.categories[i].within.is_none()).collect()
    }

    fn is_limits(&self) -> bool {
        self.category >= self.listed().len()
    }

    fn limit_kinds(&self) -> Vec<LimitKind> {
        let caps = saito_match::capabilities::for_game(self.rulesets.game());
        let has_mb_tiers = self.shown.ruleset.limits.mb_tier_copies.iter().any(Option::is_some);
        let mut kinds = Vec::new();
        if caps.mb_tier_copy_limits || has_mb_tiers {
            kinds.extend([
                LimitKind::MbTier(0),
                LimitKind::MbTier(1),
                LimitKind::MbTier(2),
                LimitKind::MbTier(3),
                LimitKind::MbTier(4),
            ]);
        } else if caps.flat_standard_copy_limit {
            kinds.push(LimitKind::StandardCopies);
        }
        kinds.extend([
            LimitKind::MegaCopies,
            LimitKind::MegaTotal,
            LimitKind::GigaCopies,
            LimitKind::GigaTotal,
        ]);
        if caps.dark_chip_limits {
            kinds.push(LimitKind::DarkCopies);
            kinds.push(LimitKind::DarkTotal);
        }
        if caps.regular_mb_limit {
            kinds.push(LimitKind::RegularMb);
        }
        if caps.tag_mb_limit {
            kinds.push(LimitKind::TagMb);
        }
        if caps.patch_card_mb_limit {
            kinds.push(LimitKind::PatchCardMb);
        }
        if caps.foldrbak_once_toggle {
            kinds.push(LimitKind::FoldrBakOnce);
        }
        if caps.pa_limit_toggle {
            kinds.push(LimitKind::PaLimit);
        }
        if caps.star_code_limit {
            kinds.push(LimitKind::StarTotal);
        }
        kinds
    }

    fn show_limits(&mut self, shell: &Shell) {
        let ui = shell.ui();
        let view = ui.global::<RulesetView>();
        let say = ui.global::<saito_ui::BuildWords>();
        let game = self.rulesets.game();
        let caps = saito_match::capabilities::for_game(game);
        let mb_tiered = caps.mb_tier_copy_limits;
        let ruleset = &self.shown.ruleset;
        let limits = &ruleset.limits;
        let rows: Vec<RulesetLimitRow> = self
            .limit_kinds()
            .into_iter()
            .map(|kind| {
                let (label, value, custom) = match kind {
                    LimitKind::StandardCopies => {
                        let v = limits.standard_copies.unwrap_or(caps.default_standard_copies);
                        (view.get_limit_standard_copies(), v.to_string().into(), limits.standard_copies.is_some())
                    }
                    LimitKind::MbTier(t) => {
                        let label = match t {
                            0 => view.get_limit_mb_0(),
                            1 => view.get_limit_mb_1(),
                            2 => view.get_limit_mb_2(),
                            3 => view.get_limit_mb_3(),
                            _ => view.get_limit_mb_4(),
                        };
                        let default = if mb_tiered { Limits::EXE6_MB_DEFAULTS[t] } else { Limits::DEFAULT_STANDARD_COPIES };
                        let v = limits.mb_tier_copies[t].unwrap_or(default);
                        (label, v.to_string().into(), limits.mb_tier_copies[t].is_some())
                    }
                    LimitKind::MegaCopies => {
                        let (value, custom) = match limits.mega_copies {
                            Some(v) => (v.to_string().into(), true),
                            None if mb_tiered => (view.get_default_word(), false),
                            None => (caps.default_mega_copies.to_string().into(), false),
                        };
                        (view.get_limit_mega_copies(), value, custom)
                    }
                    LimitKind::MegaTotal => {
                        let (value, custom) = match limits.mega_total {
                            Some(v) => (v.to_string().into(), true),
                            None => (view.get_default_word(), false),
                        };
                        (view.get_limit_mega_total(), value, custom)
                    }
                    LimitKind::GigaCopies => {
                        let (value, custom) = match limits.giga_copies {
                            Some(v) => (v.to_string().into(), true),
                            None if mb_tiered => (view.get_default_word(), false),
                            None => (caps.default_giga_copies.to_string().into(), false),
                        };
                        (view.get_limit_giga_copies(), value, custom)
                    }
                    LimitKind::GigaTotal => {
                        let (value, custom) = match limits.giga_total {
                            Some(v) => (v.to_string().into(), true),
                            None => (view.get_default_word(), false),
                        };
                        (view.get_limit_giga_total(), value, custom)
                    }
                    LimitKind::DarkCopies => {
                        let v = limits.dark_copies.unwrap_or(Limits::DEFAULT_DARK_COPIES);
                        (view.get_limit_dark_copies(), v.to_string().into(), limits.dark_copies.is_some())
                    }
                    LimitKind::DarkTotal => {
                        let v = limits.dark_total.unwrap_or(Limits::DEFAULT_DARK_TOTAL);
                        (view.get_limit_dark_total(), v.to_string().into(), limits.dark_total.is_some())
                    }
                    LimitKind::RegularMb => {
                        let (value, custom) = match limits.regular_mb {
                            Some(v) => (say.invoke_megabytes(v as i32), true),
                            None => (view.get_default_word(), false),
                        };
                        (view.get_limit_regular_mb(), value, custom)
                    }
                    LimitKind::TagMb => {
                        let v = limits.tag_mb.unwrap_or(Limits::DEFAULT_TAG_MB);
                        (view.get_limit_tag_mb(), say.invoke_megabytes(v as i32), limits.tag_mb.is_some())
                    }
                    LimitKind::PatchCardMb => {
                        let v = limits.patch_card_mb.unwrap_or(Limits::DEFAULT_PATCH_CARD_MB);
                        (view.get_limit_patch_mb(), say.invoke_megabytes(v as i32), limits.patch_card_mb.is_some())
                    }
                    LimitKind::FoldrBakOnce => (
                        view.get_limit_foldrbak_once(),
                        if ruleset.foldrbak_once { view.get_limit_once() } else { view.get_limit_unlimited() },
                        ruleset.foldrbak_once,
                    ),
                    LimitKind::PaLimit => {
                        let value = match ruleset.pa_limit {
                            saito_battle::setup::PaLimit::Default => view.get_limit_unlimited(),
                            saito_battle::setup::PaLimit::OnceEach => view.get_limit_pa_once_each(),
                            saito_battle::setup::PaLimit::OnceTotal => view.get_limit_pa_once_total(),
                        };
                        (view.get_limit_pa(), value, ruleset.pa_limit != saito_battle::setup::PaLimit::Default)
                    }
                    LimitKind::StarTotal => {
                        let (value, custom) = match limits.star_total {
                            Some(v) => (v.to_string().into(), true),
                            None => (view.get_default_word(), false),
                        };
                        (view.get_limit_star_total(), value, custom)
                    }
                };
                RulesetLimitRow {
                    label,
                    value,
                    edit_text: kind.edit_text(limits, caps).into(),
                    editable: kind.is_numeric(),
                    custom,
                }
            })
            .collect();
        view.set_limits_shown(true);
        view.set_paired(false);
        view.set_limits_custom(ruleset.limits_badge_count(game) > 0);
        sync_limits_model(&self.limits, rows);
        self.rows.clear();
        self.keys.clear();
        self.programs.clear();
        self.choices.set_vec(Vec::new());
    }

    fn step_limit(&mut self, shell: &mut Shell, index: i32, by: i32) -> Outcome {
        let Some(&kind) = self.limit_kinds().get(index.max(0) as usize) else { return Outcome::Nothing };
        let caps = saito_match::capabilities::for_game(self.rulesets.game());
        let mb_tiered = caps.mb_tier_copy_limits;
        let step_fixed = |slot: &mut Option<u32>, default: u32, step: i32, max: i32| {
            let cur = slot.unwrap_or(default) as i32;
            let next = (cur + by * step).clamp(0, max) as u32;
            *slot = (next != default).then_some(next);
        };
        let step_opt = |slot: &mut Option<u32>, base: i32, max: i32| {
            *slot = match *slot {
                None if by > 0 => Some((base + 1).clamp(0, max) as u32),
                None => Some((base - 1).clamp(0, max) as u32),
                Some(0) if by < 0 => None,
                Some(v) => Some((v as i32 + by).clamp(0, max) as u32),
            };
        };
        self.change(shell, |r, _| match kind {
            LimitKind::StandardCopies => step_fixed(&mut r.limits.standard_copies, caps.default_standard_copies, 1, 30),
            LimitKind::MbTier(t) => {
                let default = if mb_tiered { Limits::EXE6_MB_DEFAULTS[t] } else { Limits::DEFAULT_STANDARD_COPIES };
                step_fixed(&mut r.limits.mb_tier_copies[t], default, 1, 30);
            }
            LimitKind::MegaCopies if mb_tiered => step_opt(&mut r.limits.mega_copies, 1, 30),
            LimitKind::MegaCopies => step_fixed(&mut r.limits.mega_copies, caps.default_mega_copies, 1, 30),
            LimitKind::MegaTotal => step_opt(&mut r.limits.mega_total, 5, 30),
            LimitKind::GigaCopies if mb_tiered => step_opt(&mut r.limits.giga_copies, 1, 30),
            LimitKind::GigaCopies => step_fixed(&mut r.limits.giga_copies, caps.default_giga_copies, 1, 30),
            LimitKind::GigaTotal => step_opt(&mut r.limits.giga_total, 1, 30),
            LimitKind::DarkCopies => step_fixed(&mut r.limits.dark_copies, Limits::DEFAULT_DARK_COPIES, 1, 30),
            LimitKind::DarkTotal => step_fixed(&mut r.limits.dark_total, Limits::DEFAULT_DARK_TOTAL, 1, 30),
            LimitKind::RegularMb => step_opt(&mut r.limits.regular_mb, Limits::DEFAULT_REGULAR_MB as i32, 99),
            LimitKind::TagMb => step_fixed(&mut r.limits.tag_mb, Limits::DEFAULT_TAG_MB, 1, 198),
            LimitKind::PatchCardMb => step_fixed(&mut r.limits.patch_card_mb, Limits::DEFAULT_PATCH_CARD_MB, 5, 500),
            LimitKind::FoldrBakOnce => r.foldrbak_once = !r.foldrbak_once,
            LimitKind::PaLimit => {
                let next = (r.pa_limit.as_u8() as i32 + by).rem_euclid(3) as u8;
                r.pa_limit = saito_battle::setup::PaLimit::from_u8(next).unwrap_or_default();
            }
            LimitKind::StarTotal => step_opt(&mut r.limits.star_total, 5, 30),
        })
    }

    fn category(&self) -> &Category {
        let listed = self.listed();
        &self.rulesets.categories[listed[self.category.min(listed.len().saturating_sub(1))]]
    }

    /// The category kept within category `outer` (its page's inner one), if there is one.
    fn inner_of(&self, outer: &Category) -> Option<&Category> {
        self.rulesets.categories.iter().find(|c| c.within.as_deref() == Some(outer.fact.as_str()) && c.by.is_some())
    }

    /// Everything the page shows, from the ruleset as it stands.
    fn show(&mut self, shell: &Shell) {
        let ui = shell.ui();
        let view = ui.global::<RulesetView>();
        let graphics = self.kit.ready.graphics(shell.i18n.code);
        let kit = self.kit.clone();
        let names = Names::of(kit.content(), &graphics);
        let ruleset = &self.shown.ruleset;
        let display_name = self.pending_rename.as_ref().map_or_else(|| shown_name(&names, &ruleset.name), |p| p.candidate().to_string());
        view.set_name(display_name.into());
        view.set_renaming(self.pending_rename.is_some());
        view.set_preset(matches!(ruleset.name, Name::Preset(_)));
        view.set_editable(self.editable());
        view.set_deletable(self.editable());
        view.set_versions(if ruleset.one_per_build { 0 } else { 1 });
        view.set_has_ds(self.rulesets.legality.has_ds_only());
        view.set_ds_mode(if ruleset.allow_ds { 1 } else { 0 });
        let mut categories: Vec<RulesetCategory> = self
            .listed()
            .into_iter()
            .map(|i| {
                let c = &self.rulesets.categories[i];
                let name = names.text(saito_match::ruleset::TEXT_TABLE, &c.text_key()).unwrap_or_else(|| c.fact.clone());
                let (n, of) = (ruleset.allowed_count(c) as i32, c.items.len() as i32);
                let note = match self.inner_of(c) {
                    Some(inner) => view.invoke_paired_note(n, of, ruleset.ban_count(&inner.fact) as i32),
                    None => view.invoke_allowed(n, of),
                };
                RulesetCategory { name: name.into(), note }
            })
            .collect();
        categories.push(RulesetCategory {
            name: view.get_limits_word(),
            note: view.invoke_limits_note(ruleset.limits_badge_count(self.rulesets.game()) as i32),
        });
        // (On a phone held sideways they are the header's tabs.)
        let tabs: Vec<saito_ui::Tab> = categories.iter().map(|c| saito_ui::Tab { text: c.name.clone(), enabled: true, flagged: false }).collect();
        view.set_categories(ModelRc::new(VecModel::from(categories)));
        view.set_tabs(ModelRc::new(VecModel::from(tabs)));
        view.set_category(self.category as i32);
        let message = match (&ruleset.name, self.editable()) {
            (_, true) => Default::default(),
            _ if self.viewed => view.get_fixed_viewed(),
            _ => view.get_fixed_preset(),
        };
        view.set_message(message);
        view.set_message_quiet(true);
        self.show_items(shell, &names);
    }

    /// The category shown's quick choices and its items, filtered by the search.
    fn show_items(&mut self, shell: &Shell, names: &Names) {
        if self.is_limits() {
            return self.show_limits(shell);
        }
        let ui = shell.ui();
        let view = ui.global::<RulesetView>();
        view.set_limits_shown(false);
        let kit = self.kit.clone();
        let rulesets = self.rulesets.clone();
        let category = self.category().clone();
        let ruleset = &self.shown.ruleset;
        let tone = |color: u32| {
            let [_, r, g, b] = color.to_be_bytes();
            slint::Color::from_rgb_u8(r, g, b)
        };
        // A category of forms whose every one is a version's own (Crosses, Souls, Beast Out) is shown in a section a
        // version, as the Navi tab has them (the user: "for crosses and souls can you separate them into sections
        // instead like on the navi screen?"), in place of the quick choices.
        let groups = rulesets.groups_in(&category);
        let sectioned = category.registry == Registry::Form && !groups.is_empty() && category.items.iter().all(|i| rulesets.group_of(category.registry, i).is_some());
        // A version's own items as one choice each, then All: lit where they are exactly what is allowed of them.
        let chosen = ruleset.groups_chosen(&rulesets, &category);
        let mut choices: Vec<RulesetChoice> = groups
            .iter()
            .filter(|_| !sectioned)
            .map(|g| RulesetChoice { text: kit.version_name(names, &g.id).into(), version: true, tone: tone(g.color), chosen: chosen.as_deref() == Some(&[g.id.as_str()][..]) })
            .collect();
        if !groups.is_empty() && !sectioned {
            let all = chosen.as_ref().is_some_and(|c| c.len() == groups.len());
            choices.push(RulesetChoice { text: view.get_both_word(), version: false, tone: Default::default(), chosen: all });
        }
        if self.choices.row_count() == choices.len() {
            for (i, choice) in choices.into_iter().enumerate() {
                self.choices.set_row_data(i, choice);
            }
        } else {
            self.choices.set_vec(choices);
        }
        if let Some(inner) = self.inner_of(&category).cloned() {
            self.show_paired(shell, names, &category, &inner);
            return;
        }
        view.set_paired(false);
        view.set_keys(Default::default());
        view.set_programs(Default::default());
        self.keys.clear();
        self.programs.clear();
        // The items in their lists' order: the chips the library's, the entries their collection's (a card's variants
        // together, in their order).
        let content = kit.content();
        let mut items: Vec<Item> = category.items.clone();
        let place = |sorted: Vec<u16>| move |i: &Item| sorted.iter().position(|&h| h == i.def).unwrap_or(usize::MAX);
        match category.registry {
            Registry::Chip => {
                let mut sorted: Vec<((), ChipHandle)> = items.iter().map(|i| ((), ChipHandle(i.def))).collect();
                kit.order.chips(content, &mut sorted);
                items.sort_by_key(place(sorted.into_iter().map(|(_, h)| h.0).collect()));
            }
            Registry::Entry => {
                if let Some(of) = &category.of {
                    let mut sorted: Vec<((), EntryHandle)> = items.iter().map(|i| ((), EntryHandle(i.def))).collect();
                    sorted.dedup();
                    kit.order.entries(content, of, &mut sorted);
                    items.sort_by_key(place(sorted.into_iter().map(|(_, h)| h.0).collect()));
                }
            }
            Registry::Navi => items.sort_by_key(|i| kit.order.navi_rank(content, NaviHandle(i.def))),
            _ => {}
        }
        let query = Query::with_options(&self.search, shell.settings.search_options());
        let extra = if query.is_empty() { &[] } else { kit.extra_locales() };
        // (A card's variant by its card's name and its version's: "Bass-Cross MegaMan (Gregar)".)
        let shown = |i: &Item| {
            let name = names.def(category.registry, i.def);
            match &i.variant {
                Some(v) => shell.ui().global::<saito_ui::BuildWords>().invoke_card_variant(name.into(), kit.version_name(names, v).into()).to_string(),
                None => name,
            }
        };
        let mut ranked: Vec<(Tier, Item, String)> = items
            .into_iter()
            .filter_map(|i| {
                let name = shown(&i);
                query.match_def(names, extra, category.registry, i.def, Some(&name), None).map(|tier| (tier, i, name))
            })
            .collect();
        // (In sections: the rows by their versions' order, each version's in its own order; a version none of whose
        // items the search leaves has no section.)
        let section_of = |item: &Item| rulesets.group_of(category.registry, item).and_then(|g| groups.iter().position(|o| o.id == g.id)).unwrap_or(0);
        if sectioned {
            if query.is_empty() {
                ranked.sort_by_key(|(_, item, _)| section_of(item));
            } else {
                ranked.sort_by_key(|(tier, item, _)| (section_of(item), *tier));
            }
        } else if !query.is_empty() {
            ranked.sort_by_key(|(tier, _, _)| *tier);
        }
        let rows: Vec<(Item, String)> = ranked.into_iter().map(|(_, i, name)| (i, name)).collect();
        let shown_groups: Vec<usize> = if sectioned {
            let mut seen: Vec<usize> = rows.iter().map(|(item, _)| section_of(item)).collect();
            seen.dedup();
            seen
        } else {
            Vec::new()
        };
        self.row_sections = rows.iter().map(|(item, _)| shown_groups.iter().position(|&g| g == section_of(item)).unwrap_or(0)).collect();
        let sections: Vec<RulesetSection> = shown_groups
            .iter()
            .enumerate()
            .map(|(k, &g)| {
                let group = groups[g];
                let of: Vec<&Item> = rows.iter().zip(&self.row_sections).filter(|(_, s)| **s == k).map(|((item, _), _)| item).collect();
                let start = self.row_sections.iter().filter(|s| **s < k).count();
                let allowed = of.iter().filter(|item| ruleset.allows_item(&category.fact, item)).count();
                RulesetSection {
                    name: kit.version_name(names, &group.id).into(),
                    tone: tone(group.color),
                    start: start as i32,
                    count: of.len() as i32,
                    all: allowed < of.len(),
                    none: allowed > 0,
                }
            })
            .collect();
        let section_rows = sections.iter().map(|s| s.count).max().unwrap_or(0);
        let mut slots = vec![0; sections.len()];
        let lines: Vec<RulesetItem> = rows
            .iter()
            .zip(&self.row_sections)
            .map(|((item, name), &section)| {
                let slot = slots.get_mut(section).map_or(0, |n| {
                    *n += 1;
                    *n - 1
                });
                let h = item.def;
                let picture = match category.registry {
                    Registry::Chip => kit.pictures.icon(ChipHandle(h)),
                    Registry::Navi => kit.pictures.navi_with_sharp(NaviHandle(h), shell.settings.sharp_hud),
                    Registry::Form => kit.pictures.face(FormHandle(h)),
                    _ => Default::default(),
                };
                let group = rulesets.group_of(category.registry, item);
                RulesetItem {
                    picture,
                    name: name.as_str().into(),
                    // (None in a version's section, whose head says it.)
                    note: group.filter(|_| !sectioned).map(|g| kit.version_name(names, &g.id)).unwrap_or_default().into(),
                    tone: group.map(|g| tone(g.color)).unwrap_or_default(),
                    allowed: ruleset.allows_item(&category.fact, item),
                    section: if sectioned { section as i32 } else { -1 },
                    slot,
                }
            })
            .collect();
        self.rows = rows.into_iter().map(|(h, _)| h).collect();
        view.set_items(ModelRc::new(VecModel::from(lines)));
        view.set_sections(ModelRc::new(VecModel::from(sections)));
        let allowed = ruleset.allowed_count(&category);
        view.set_category_all(allowed < category.items.len());
        view.set_category_none(allowed > 0);
        view.set_section_rows(section_rows);
    }

    /// A paired category's page: its items (the navis) at the left, the row of every key first, each a version's
    /// under its head, filtered by the search; the chosen key's inner items (its programs) beside them.
    fn show_paired(&mut self, shell: &Shell, names: &Names, outer: &Category, inner: &Category) {
        let ui = shell.ui();
        let view = ui.global::<RulesetView>();
        let kit = self.kit.clone();
        let rulesets = self.rulesets.clone();
        let ruleset = &self.shown.ruleset;
        let tone = |color: u32| {
            let [_, r, g, b] = color.to_be_bytes();
            slint::Color::from_rgb_u8(r, g, b)
        };
        let key_name = |h: u16| match outer.registry {
            Registry::Navi => names.navi_long(NaviHandle(h)),
            r => names.def(r, h),
        };
        // (The keys a version's, by the versions' order; those of none last; navis each in the game's order, by their
        // actor records' numbers.)
        let query = Query::with_options(&self.search, shell.settings.search_options());
        let extra = if query.is_empty() { &[] } else { kit.extra_locales() };
        let groups = &rulesets.groups;
        let content = kit.content();
        let group_of = |i: &Item| rulesets.group_of(outer.registry, i).and_then(|g| groups.iter().position(|o| o.id == g.id)).unwrap_or(groups.len());
        let number = |i: &Item| match outer.registry {
            Registry::Navi => content.identity(content.navi(NaviHandle(i.def)).identity).record.ai_index,
            _ => 0,
        };
        let mut matched: Vec<(Tier, &Item)> = outer
            .items
            .iter()
            .filter_map(|i| {
                let name = key_name(i.def);
                query.match_def(names, extra, outer.registry, i.def, Some(&name), None).map(|tier| (tier, i))
            })
            .collect();
        if query.is_empty() {
            matched.sort_by_key(|(_, i)| (group_of(i), number(i)));
        } else {
            matched.sort_by_key(|(tier, i)| (group_of(i), *tier, number(i)));
        }
        let items: Vec<&Item> = matched.into_iter().map(|(_, i)| i).collect();
        let own_bans = |k: u16| ruleset.banned_for(&inner.fact, k).count() as i32;
        let mut rows = vec![RulesetKey {
            all: true,
            name: view.get_all_keys_word(),
            allowed: true,
            note: view.invoke_banned_count(ruleset.banned(&inner.fact).count() as i32),
            ..Default::default()
        }];
        self.keys = vec![None];
        let (mut heads, mut last) = (0, None);
        for item in items {
            let g = group_of(item);
            let head = (last != Some(g)).then(|| groups.get(g)).flatten();
            if last != Some(g) {
                last = Some(g);
                heads += i32::from(head.is_some());
            }
            let allowed = ruleset.allows_item(&outer.fact, item);
            rows.push(RulesetKey {
                all: false,
                picture: if outer.registry == Registry::Navi {
                    kit.pictures.navi_with_sharp(NaviHandle(item.def), shell.settings.sharp_hud)
                } else {
                    Default::default()
                },
                name: key_name(item.def).into(),
                allowed,
                note: if allowed { view.invoke_banned_count(own_bans(item.def)) } else { view.get_not_allowed_word() },
                head: head.map(|g| kit.version_name(names, &g.id)).unwrap_or_default().into(),
                tone: head.map(|g| tone(g.color)).unwrap_or_default(),
                heads,
            });
            self.keys.push(Some(item.def));
        }
        // (The key chosen stays where the search leaves it; else every key's.)
        if self.key.is_some_and(|k| !self.keys.contains(&Some(k))) {
            self.key = None;
        }
        let chosen = self.keys.iter().position(|k| *k == self.key).unwrap_or(0);
        // The chosen key's items, in their collection's order.
        let mut programs: Vec<Item> = inner.items.clone();
        if let (Registry::Entry, Some(of)) = (inner.registry, &inner.of) {
            let mut sorted: Vec<((), EntryHandle)> = programs.iter().map(|i| ((), EntryHandle(i.def))).collect();
            sorted.dedup();
            kit.order.entries(content, of, &mut sorted);
            let sorted: Vec<u16> = sorted.into_iter().map(|(_, h)| h.0).collect();
            programs.sort_by_key(|i| sorted.iter().position(|&h| h == i.def).unwrap_or(usize::MAX));
        }
        let lines: Vec<RulesetProgram> = programs
            .iter()
            .map(|item| {
                let all = ruleset.allows_item(&inner.fact, item);
                match self.key {
                    None => RulesetProgram { name: names.def(inner.registry, item.def).into(), allowed: all, inherited: false, note: Default::default() },
                    Some(k) => RulesetProgram {
                        name: names.def(inner.registry, item.def).into(),
                        allowed: all && ruleset.allows_for(&inner.fact, k, item),
                        inherited: !all,
                        note: if all { Default::default() } else { view.get_inherited_note() },
                    },
                }
            })
            .collect();
        let allowed = lines.iter().filter(|l| l.allowed).count() as i32;
        view.set_programs_title(match self.key {
            None => view.get_all_keys_title(),
            Some(k) => view.invoke_key_title(key_name(k).into()),
        });
        view.set_programs_note(view.invoke_allowed(allowed, lines.len() as i32));
        self.programs = programs;
        view.set_keys(ModelRc::new(VecModel::from(rows)));
        view.set_key(chosen as i32);
        view.set_programs(ModelRc::new(VecModel::from(lines)));
        view.set_paired(true);
        view.set_items(Default::default());
        view.set_sections(Default::default());
        view.set_section_rows(0);
        self.rows.clear();
        self.row_sections.clear();
        let n = ruleset.allowed_count(outer);
        view.set_category_all(n < outer.items.len());
        view.set_category_none(n > 0);
        // (The head's note: the navis allowed, and the inner category's bans.)
        view.set_head_note(view.invoke_paired_head(n as i32, outer.items.len() as i32, ruleset.ban_count(&inner.fact) as i32));
    }

    /// Paired: show key row `index`'s items (the row of every key's, or a navi's).
    fn choose_key(&mut self, shell: &mut Shell, index: i32) {
        let Some(&key) = self.keys.get(index.max(0) as usize) else { return };
        if key == self.key {
            return;
        }
        self.key = key;
        let graphics = self.kit.ready.graphics(shell.i18n.code);
        let kit = self.kit.clone();
        let names = Names::of(kit.content(), &graphics);
        self.show_items(shell, &names);
        let ui = shell.ui();
        shell.nav.page_to_top(&ui, "rules.pair");
    }

    /// Refused: the ruleset can't be changed here, which the reserved line says, in the error red.
    fn refuse(&self, shell: &mut Shell) -> Outcome {
        shell.sound.play(Cue::Refused);
        shell.ui().global::<RulesetView>().set_message_quiet(false);
        Outcome::Nothing
    }

    /// Change the ruleset by `f`, where it can be changed: saved at once, and shown.
    fn change(&mut self, shell: &mut Shell, f: impl FnOnce(&mut saito_match::ruleset::Ruleset, &Rulesets)) -> Outcome {
        if !self.editable() {
            return self.refuse(shell);
        }
        let before = self.shown.ruleset.clone();
        f(&mut self.shown.ruleset, &self.rulesets);
        if self.shown.ruleset == before {
            return Outcome::Nothing;
        }
        self.save(shell);
        self.show(shell);
        Outcome::Changed(self.shown.clone())
    }

    /// Write the ruleset shown to its file.
    fn save(&self, shell: &mut Shell) {
        let Some(path) = &self.shown.path else { return };
        if let Err(why) = store::write(path, self.kit.content(), &self.kit.game, &self.shown.ruleset) {
            crate::errors::log("saving a ruleset", &why);
            shell.fail(crate::errors::UserError::Other);
        }
    }

    /// The player's own rulesets' names, but the one shown.
    fn taken(&self) -> Vec<String> {
        store::list(&self.kit.game).into_iter().filter(|l| Some(&l.path) != self.shown.path.as_ref()).map(|l| l.name).collect()
    }

    /// DUPLICATE: the player's own copy of the ruleset shown, named after it (numbered past the presets' names and
    /// the player's own), saved and shown in its place.
    fn duplicate(&mut self, shell: &mut Shell) -> Outcome {
        let graphics = self.kit.ready.graphics(shell.i18n.code);
        let kit = self.kit.clone();
        let names = Names::of(kit.content(), &graphics);
        let mut taken = self.taken();
        taken.extend(self.rulesets.presets.iter().map(|p| shown_name(&names, &p.name)));
        if let Name::Own(own) = &self.shown.ruleset.name {
            taken.push(own.clone());
        }
        let name = crate::builds::store::new_name(&shown_name(&names, &self.shown.ruleset.name), &taken);
        let mut copy = self.shown.ruleset.clone();
        copy.name = Name::Own(name.clone());
        self.shown = Pickable { ruleset: copy, path: Some(store::new_path(&self.kit.game, &name)) };
        self.viewed = false;
        self.pending_rename = None;
        self.save(shell);
        self.show(shell);
        shell.sound.play(Cue::Pick);
        Outcome::Changed(self.shown.clone())
    }

    /// The ruleset files' kind and extensions, as the system's file dialogs ask for them.
    fn files_kind(shell: &Shell) -> String {
        shell.ui().global::<RulesetView>().get_ruleset_files().to_string()
    }

    /// EXPORT: the ruleset shown written to a file where the player says (a ruleset's file, as the player's own are
    /// kept: `store`), named as it is shown (a preset's in the language shown), to be imported elsewhere.
    fn export(&self, shell: &mut Shell) -> Outcome {
        let graphics = self.kit.ready.graphics(shell.i18n.code);
        let names = Names::of(self.kit.content(), &graphics);
        let name = shown_name(&names, &self.shown.ruleset.name);
        let Some(path) = shell.choose_save(&Self::files_kind(shell), &EXTENSIONS, &format!("{}.{}", store::stem(&name), store::EXTENSION)) else { return Outcome::Nothing };
        let mut ruleset = self.shown.ruleset.clone();
        ruleset.name = Name::Own(name);
        match store::write(&path, self.kit.content(), &self.kit.game, &ruleset) {
            Ok(()) => shell.saved(&path),
            Err(why) => {
                crate::errors::log("exporting a ruleset", &why);
                shell.fail(crate::errors::UserError::Other);
            }
        }
        Outcome::Nothing
    }

    /// IMPORT: ruleset files chosen in the system's dialog, one or more, each the player's own (named as its file
    /// says, or for the file where it names none; numbered past the presets' names and the player's own), saved; the last shown in this one's place, as a
    /// duplicate is. A file that isn't a ruleset of the game (another game's, or naming what it hasn't) doesn't stop
    /// the others: the first such is said once they are in.
    fn import(&mut self, shell: &mut Shell) -> Outcome {
        // (The files are heard as `Screen::chosen`, by the screen that shows this page: `import_paths`.)
        shell.choose_files(&Self::files_kind(shell), &EXTENSIONS, RULESET_FILES);
        Outcome::Nothing
    }

    /// IMPORT's files, as [`Page::import`] says.
    pub fn import_paths(&mut self, shell: &mut Shell, paths: &[std::path::PathBuf]) -> Outcome {
        let graphics = self.kit.ready.graphics(shell.i18n.code);
        let kit = self.kit.clone();
        let names = Names::of(kit.content(), &graphics);
        let mut taken: Vec<String> = store::list(&kit.game).into_iter().map(|l| l.name).collect();
        taken.extend(self.rulesets.presets.iter().map(|p| shown_name(&names, &p.name)));
        let (mut made, mut refused) = (None, None);
        for path in paths {
            let read = saito_files::read_to_string(path).map_err(|e| e.to_string()).and_then(|text| store::read(&self.rulesets, kit.content(), &text));
            let mut ruleset = match read {
                Ok(ruleset) => ruleset,
                Err(why) => {
                    crate::errors::log(&format!("importing the ruleset {}", path.display()), &why);
                    refused.get_or_insert(crate::errors::UserError::NotARuleset { game: Shell::game_name(&kit.game) });
                    continue;
                }
            };
            let own = match &ruleset.name {
                Name::Own(own) => clean_name(own),
                _ => String::new(),
            };
            // (A file that names none is named for itself.)
            let stem = path.file_stem().map(|s| clean_name(&s.to_string_lossy())).unwrap_or_default();
            let raw_name = Some(own.trim_end()).filter(|n| !n.is_empty()).unwrap_or(stem.trim_end());
            let safe_base = if crate::moderation::is_locally_blocked(raw_name) { "Custom" } else { raw_name };
            let name = crate::builds::store::new_name(safe_base, &taken);
            ruleset.name = Name::Own(name.clone());
            let path = store::new_path(&kit.game, &name);
            if let Err(why) = store::write(&path, kit.content(), &kit.game, &ruleset) {
                crate::errors::log("importing a ruleset", &why);
                refused.get_or_insert(crate::errors::UserError::Other);
                continue;
            }
            taken.push(name);
            made = Some(Pickable { ruleset, path: Some(path) });
        }
        let outcome = match made {
            Some(made) => {
                self.shown = made;
                self.viewed = false;
                self.pending_rename = None;
                self.show(shell);
                shell.sound.play(Cue::Pick);
                Outcome::Changed(self.shown.clone())
            }
            None => Outcome::Nothing,
        };
        if let Some(error) = refused {
            shell.fail(error);
        }
        outcome
    }

    /// Enter, a click or a tap on one of the page's controls.
    pub fn activate(&mut self, shell: &mut Shell, id: &str, index: i32) -> Outcome {
        match id {
            "rules.categories" => {
                self.choose_category(shell, index);
                if self.is_limits() {
                    shell.nav.focus("rules.limits.row", 0);
                } else if !self.keys.is_empty() {
                    shell.nav.focus("rules.pair.keys", 0);
                } else if !self.rows.is_empty() {
                    shell.nav.focus("rules.items", 0);
                }
                Outcome::Nothing
            }
            "rules.limits.reset" => self.change(shell, |r, _| {
                r.limits = Limits::default();
                r.foldrbak_once = false;
                r.pa_limit = saito_battle::setup::PaLimit::Default;
            }),
            "rules.limits.row" => {
                if !self.editable() {
                    return self.refuse(shell);
                }
                if self.limit_kinds().get(index.max(0) as usize).is_some_and(|k| k.is_numeric()) {
                    let ui = shell.ui();
                    shell.nav.focus("rules.limits.row", index);
                    shell.nav.begin_edit(&ui, "");
                }
                Outcome::Nothing
            }
            "rules.category" => {
                let ui = shell.ui();
                let names: Vec<String> = ui.global::<RulesetView>().get_categories().iter().map(|c| c.name.to_string()).collect();
                shell.pick("rules.category", 0, names, self.category);
                Outcome::Nothing
            }
            // (A phone held sideways: the categories are the header's tabs, which stay where they are.)
            "rules.tab" => {
                self.choose_category(shell, index);
                Outcome::Nothing
            }
            // Paired: a key's allow box (the row of every key has none: it is chosen), and an item of the key chosen,
            // held back for it alone or for every key (one every key's ban holds back can't be changed for one).
            "rules.pair.keys" => {
                self.choose_key(shell, index);
                let Some(Some(key)) = self.keys.get(index.max(0) as usize).copied() else { return Outcome::Nothing };
                let fact = self.category().fact.clone();
                let item = Item::of(key);
                self.change(shell, |r, _| {
                    let allowed = r.allows_item(&fact, &item);
                    r.set_allowed(&fact, &item, !allowed);
                })
            }
            "rules.pair.programs" => {
                let Some(item) = self.programs.get(index.max(0) as usize).cloned() else { return Outcome::Nothing };
                let Some(inner) = self.inner_of(self.category()).cloned() else { return Outcome::Nothing };
                match self.key {
                    None => self.change(shell, |r, _| {
                        let allowed = r.allows_item(&inner.fact, &item);
                        r.set_allowed(&inner.fact, &item, !allowed);
                    }),
                    Some(_) if !self.shown.ruleset.allows_item(&inner.fact, &item) && self.editable() => {
                        shell.sound.play(Cue::Refused);
                        Outcome::Nothing
                    }
                    Some(key) => self.change(shell, |r, _| {
                        let allowed = r.allows_for(&inner.fact, key, &item);
                        r.set_allowed_for(&inner, key, &item, !allowed);
                    }),
                }
            }
            "rules.items" => {
                let Some(item) = self.rows.get(index.max(0) as usize).cloned() else { return Outcome::Nothing };
                let fact = self.category().fact.clone();
                self.change(shell, |r, _| {
                    let allowed = r.allows_item(&fact, &item);
                    r.set_allowed(&fact, &item, !allowed);
                })
            }
            // A section's ALL or NONE: its rows shown, all allowed or none.
            "rules.items.all" | "rules.items.none" => {
                let fact = self.category().fact.clone();
                let allow = id == "rules.items.all";
                let of: Vec<Item> = self.rows.iter().zip(&self.row_sections).filter(|(_, s)| **s == index.max(0) as usize).map(|(item, _)| item.clone()).collect();
                self.change(shell, |r, _| {
                    for item in &of {
                        r.set_allowed(&fact, item, allow);
                    }
                })
            }
            "rules.all" | "rules.none" => {
                let category = self.category().clone();
                let all = id == "rules.all";
                self.change(shell, |r, _| r.allow_only(&category, if all { &category.items } else { &[] }))
            }
            "rules.search-fuzzy" | "rules.search-desc" => {
                if id == "rules.search-fuzzy" {
                    shell.set_search_fuzzy_multilang(!shell.settings.search_fuzzy_multilang);
                } else {
                    shell.set_search_match_description(!shell.settings.search_match_description);
                }
                shell.sound.play(Cue::Pick);
                let ui = shell.ui();
                let graphics = self.kit.ready.graphics(shell.i18n.code);
                let kit = self.kit.clone();
                let names = Names::of(kit.content(), &graphics);
                self.show_items(shell, &names);
                shell.nav.page_to_top(&ui, "rules.items");
                shell.nav.page_to_top(&ui, "rules.pair");
                Outcome::Nothing
            }
            "rules.set" => {
                let category = self.category().clone();
                let groups: Vec<String> = self.rulesets.groups_in(&category).iter().map(|g| g.id.clone()).collect();
                let chosen: Vec<String> = match groups.get(index.max(0) as usize) {
                    Some(one) => vec![one.clone()],
                    None => groups.clone(),
                };
                self.change(shell, |r, rulesets| r.allow_groups(rulesets, &category, &chosen.iter().map(String::as_str).collect::<Vec<_>>()))
            }
            "rules.versions" => {
                let one = !self.shown.ruleset.one_per_build;
                self.change(shell, |r, _| r.one_per_build = one)
            }
            "rules.ds" => {
                let ds = !self.shown.ruleset.allow_ds;
                self.change(shell, |r, _| r.allow_ds = ds)
            }
            "rules.duplicate" => self.duplicate(shell),
            "rules.export" => self.export(shell),
            "rules.import" => self.import(shell),
            "rules.delete" if self.editable() => {
                let ui = shell.ui();
                let view = ui.global::<RulesetView>();
                let play = ui.global::<saito_ui::PlayView>();
                let button = |text: slint::SharedString, danger: bool| DialogButton { text, kind: ButtonKind::Ghost, danger };
                shell.ask(Dialog {
                    tag: DELETE,
                    title: view.invoke_delete_title(view.get_name()).into(),
                    message: String::new(),
                    buttons: vec![button(play.get_cancel_word(), false), button(play.get_delete_word(), true)],
                    focus: 0,
                    cancel: 0,
                });
                Outcome::Nothing
            }
            _ => Outcome::Nothing,
        }
    }

    /// Left or Right on one of the page's steppers.
    pub fn step(&mut self, shell: &mut Shell, id: &str, index: i32, by: i32) -> Outcome {
        match id {
            "rules.versions" => self.change(shell, |r, _| r.one_per_build = by < 0),
            "rules.ds" => self.change(shell, |r, _| r.allow_ds = by > 0),
            "rules.category" => {
                let count = (self.listed().len() + 1) as i32;
                if count > 0 {
                    self.choose_category(shell, (self.category as i32 + by).rem_euclid(count));
                }
                Outcome::Nothing
            }
            "rules.limits.row" => self.step_limit(shell, index, by),
            _ => Outcome::Nothing,
        }
    }

    /// A choice made outright: a side of Versions, a category from its select's list.
    pub fn choose(&mut self, shell: &mut Shell, id: &str, _index: i32, choice: i32) -> Outcome {
        match id {
            "rules.versions" => self.change(shell, |r, _| r.one_per_build = choice == 0),
            "rules.ds" => self.change(shell, |r, _| r.allow_ds = choice == 1),
            "rules.category" => {
                self.choose_category(shell, choice);
                Outcome::Nothing
            }
            _ => Outcome::Nothing,
        }
    }

    /// Typing an ASCII digit while focused on a numeric limit row starts editing it directly (`S-211`).
    pub fn key(&mut self, shell: &mut Shell, key: &crate::input::KeyPress) -> bool {
        if !self.editable() || !self.is_limits() {
            return false;
        }
        let Some(focused) = shell.nav.focused() else { return false };
        if focused.id != "rules.limits.row" {
            return false;
        }
        let Some(text) = key.text.as_deref().filter(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit())) else {
            return false;
        };
        if self.limit_kinds().get(focused.index.max(0) as usize).is_some_and(|k| k.is_numeric()) {
            let ui = shell.ui();
            shell.nav.begin_edit(&ui, text);
            return true;
        }
        false
    }

    /// A field's text: the name, the header's title (saved when it is confirmed, a name another of the player's own
    /// has taken numbered), the search (each change), or an inline numeric limit stepper (`S-211`).
    pub fn edit(&mut self, shell: &mut Shell, id: &str, index: i32, text: &str, done: bool) -> Outcome {
        let ui = shell.ui();
        let view = ui.global::<RulesetView>();
        match id {
            "rules.limits.row" if self.editable() => {
                let row_idx = index.max(0) as usize;
                let Some(&kind) = self.limit_kinds().get(row_idx) else { return Outcome::Nothing };
                if !kind.is_numeric() {
                    return Outcome::Nothing;
                }
                let digits = sanitize_limit_digits(text);
                if !done {
                    if let Some(mut row) = self.limits.row_data(row_idx)
                        && row.edit_text.as_str() != digits
                    {
                        row.edit_text = digits.into();
                        self.limits.set_row_data(row_idx, row);
                    }
                    return Outcome::Nothing;
                }
                let caps = saito_match::capabilities::for_game(self.rulesets.game());
                let mut slide_dir = None;
                let outcome = self.change(shell, |r, _| {
                    slide_dir = kind.apply_numeric_input(&mut r.limits, caps, &digits);
                    if let Some(dir) = slide_dir {
                        ui.global::<saito_ui::Nav>().set_step_dir(dir);
                    }
                });
                if matches!(outcome, Outcome::Nothing) {
                    // Resync edit_text in case Esc or unchanged input left a temporary draft in the row.
                    self.show_limits(shell);
                }
                outcome
            }
            "rules.search" => {
                self.search = text.chars().filter(|c| !c.is_control()).take(MAX_QUERY_LEN).collect();
                view.set_search(self.search.as_str().into());
                let graphics = self.kit.ready.graphics(shell.i18n.code);
                let kit = self.kit.clone();
                let names = Names::of(kit.content(), &graphics);
                self.show_items(shell, &names);
                shell.nav.page_to_top(&ui, "rules.items");
                shell.nav.page_to_top(&ui, "rules.pair");
                Outcome::Nothing
            }
            "rules.name" if self.editable() => {
                let name = clean_name(text);
                view.set_name(name.as_str().into());
                if !done {
                    self.pending_rename = None;
                    view.set_renaming(false);
                    return Outcome::Nothing;
                }
                let name = name.trim_end();
                let unchanged = matches!(&self.shown.ruleset.name, Name::Own(own) if own == name);
                if name.is_empty() || unchanged {
                    self.pending_rename = None;
                    self.show(shell);
                    return Outcome::Nothing;
                }
                if crate::moderation::is_locally_blocked(name) {
                    self.pending_rename = None;
                    shell.fail(crate::errors::UserError::NameNotAllowed);
                    self.show(shell);
                    return Outcome::Nothing;
                }
                let Some(base) = crate::replays::feed::server_http_base(&shell.settings.signaling_server) else {
                    self.pending_rename = None;
                    shell.fail(crate::errors::UserError::ServerUnreachable);
                    self.show(shell);
                    return Outcome::Nothing;
                };
                let candidate = name.to_string();
                let (pending, slot_bg) = crate::moderation::PendingRename::start(candidate.clone());
                let candidate_bg = candidate.clone();
                self.pending_rename = Some(pending);
                view.set_name(candidate.as_str().into());
                view.set_renaming(true);
                let _ = slint::spawn_local(async move {
                    let outcome = crate::moderation::check_text_online(&base, &candidate_bg, "ruleset").await;
                    *slot_bg.borrow_mut() = Some(outcome);
                });
                Outcome::Nothing
            }
            _ => Outcome::Nothing,
        }
    }

    fn apply_rename(&mut self, shell: &mut Shell, name: &str) -> Outcome {
        let name = crate::builds::store::new_name(name, &self.taken());
        let from = self.shown.ruleset.name.clone();
        match self.change(shell, |r, _| r.name = Name::Own(name)) {
            Outcome::Changed(to) => {
                crate::rulesets::rename(shell, &self.kit, &from, &to.ruleset.name);
                Outcome::Renamed { from, to }
            }
            // (The same name, or Esc: the header's field shows it as it is kept.)
            outcome => {
                self.show(shell);
                outcome
            }
        }
    }

    /// Poll any pending online moderation check for a custom ruleset rename.
    pub fn frame(&mut self, shell: &mut Shell) -> FrameOutcome {
        match crate::moderation::PendingRename::poll(&mut self.pending_rename) {
            crate::moderation::RenamePoll::Waiting => FrameOutcome { outcome: Outcome::Nothing, close: false },
            crate::moderation::RenamePoll::Approved { final_name, exit } => {
                let outcome = self.apply_rename(shell, &final_name);
                FrameOutcome { outcome, close: exit.is_some() }
            }
            crate::moderation::RenamePoll::Blocked => {
                shell.fail(crate::errors::UserError::NameNotAllowed);
                self.show(shell);
                FrameOutcome { outcome: Outcome::Nothing, close: false }
            }
            crate::moderation::RenamePoll::Unavailable => {
                shell.fail(crate::errors::UserError::ServerUnreachable);
                self.show(shell);
                FrameOutcome { outcome: Outcome::Nothing, close: false }
            }
        }
    }

    /// The focus moved: along the categories, the category under it is shown.
    pub fn focused(&mut self, shell: &mut Shell, id: &str, index: i32) {
        if id == "rules.categories" && index as usize != self.category {
            self.choose_category(shell, index);
        }
        // (Paired: along the keys, the key under the focus is chosen.)
        if id == "rules.pair.keys" {
            self.choose_key(shell, index);
        }
    }

    /// Show category `index`.
    fn choose_category(&mut self, shell: &mut Shell, index: i32) {
        let index = (index.max(0) as usize).min(self.listed().len());
        if index == self.category {
            return;
        }
        self.category = index;
        self.key = None;
        let ui = shell.ui();
        ui.global::<RulesetView>().set_category(index as i32);
        let graphics = self.kit.ready.graphics(shell.i18n.code);
        let kit = self.kit.clone();
        let names = Names::of(kit.content(), &graphics);
        self.show_items(shell, &names);
        shell.nav.page_to_top(&ui, "rules.items");
        shell.nav.page_to_top(&ui, "rules.pair");
        shell.nav.page_to_top(&ui, "rules.limits");
    }

    /// The page's question was answered: DELETE's (1 deletes the ruleset's file, and the page closes).
    pub fn answered(self, shell: &mut Shell, choice: usize) -> Result<Outcome, Page> {
        if choice != 1 {
            return Err(self);
        }
        let Some(path) = &self.shown.path else { return Err(self) };
        if let Err(why) = saito_files::remove_file(path) {
            crate::errors::log(&format!("deleting the ruleset {}", path.display()), &why);
            shell.fail(crate::errors::UserError::Other);
            return Err(self);
        }
        self.close(shell);
        Ok(Outcome::Deleted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// S-211: stepping a single limit row must update only that changed index in place without resetting the model.
    #[test]
    fn sync_limits_model_updates_only_changed_row_in_place() {
        let model = VecModel::from(vec![
            RulesetLimitRow { label: "A".into(), value: "1".into(), edit_text: "1".into(), editable: true, custom: false },
            RulesetLimitRow { label: "B".into(), value: "80 MB".into(), edit_text: "80".into(), editable: true, custom: false },
            RulesetLimitRow { label: "C".into(), value: "Default".into(), edit_text: "".into(), editable: true, custom: false },
        ]);

        let updated = sync_limits_model(
            &model,
            vec![
                RulesetLimitRow { label: "A".into(), value: "1".into(), edit_text: "1".into(), editable: true, custom: false },
                RulesetLimitRow { label: "B".into(), value: "85 MB".into(), edit_text: "85".into(), editable: true, custom: true },
                RulesetLimitRow { label: "C".into(), value: "Default".into(), edit_text: "".into(), editable: true, custom: false },
            ],
        );

        assert_eq!(updated, Some(vec![1]), "only the stepped row must be written via set_row_data");
        assert_eq!(model.row_data(1).unwrap().value.as_str(), "85 MB");
        assert!(model.row_data(1).unwrap().custom);
        assert_eq!(model.row_data(0).unwrap().value.as_str(), "1");
        assert_eq!(model.row_data(2).unwrap().value.as_str(), "Default");
    }

    /// S-211: keyboard numeric limit input sanitizes non-digits, clamps to each limit's bounds, and resets on empty.
    #[test]
    fn numeric_limit_keyboard_input_sanitizes_clamps_and_resets() {
        assert_eq!(sanitize_limit_digits("12a34"), "123");
        assert_eq!(sanitize_limit_digits(" 80 MB "), "80");
        assert_eq!(sanitize_limit_digits("abc"), "");

        let caps5 = saito_match::capabilities::for_game("exe5");
        let caps6 = saito_match::capabilities::for_game("exe6");
        let mut limits = Limits::default();

        // Fixed-default limit (PatchCardMb: default 80, max 500)
        assert_eq!(LimitKind::PatchCardMb.edit_text(&limits, caps5), "80");
        assert_eq!(LimitKind::PatchCardMb.apply_numeric_input(&mut limits, caps5, "120"), Some(1));
        assert_eq!(limits.patch_card_mb, Some(120));
        assert_eq!(LimitKind::PatchCardMb.apply_numeric_input(&mut limits, caps5, "999"), Some(1));
        assert_eq!(limits.patch_card_mb, Some(500));
        assert_eq!(LimitKind::PatchCardMb.apply_numeric_input(&mut limits, caps5, "80"), Some(-1));
        assert_eq!(limits.patch_card_mb, None, "typing the default value clears the override");
        assert_eq!(LimitKind::PatchCardMb.apply_numeric_input(&mut limits, caps5, "150"), Some(1));
        assert_eq!(LimitKind::PatchCardMb.apply_numeric_input(&mut limits, caps5, ""), Some(-1));
        assert_eq!(limits.patch_card_mb, None, "empty input resets fixed-default limit to default");

        // Optional limit (RegularMb: None = Default, max 99)
        assert_eq!(LimitKind::RegularMb.edit_text(&limits, caps5), "");
        assert_eq!(LimitKind::RegularMb.apply_numeric_input(&mut limits, caps5, "45"), Some(1));
        assert_eq!(limits.regular_mb, Some(45));
        assert_eq!(LimitKind::RegularMb.edit_text(&limits, caps5), "45");
        assert_eq!(LimitKind::RegularMb.apply_numeric_input(&mut limits, caps5, "250"), Some(1));
        assert_eq!(limits.regular_mb, Some(99));
        assert_eq!(LimitKind::RegularMb.apply_numeric_input(&mut limits, caps5, ""), Some(-1));
        assert_eq!(limits.regular_mb, None, "empty input resets optional limit to Default");

        // EXE6 TagMb (default 60, max 198) and non-numeric enum rows
        assert_eq!(LimitKind::TagMb.apply_numeric_input(&mut limits, caps6, "150"), Some(1));
        assert_eq!(limits.tag_mb, Some(150));
        assert!(!LimitKind::FoldrBakOnce.is_numeric());
        assert!(!LimitKind::PaLimit.is_numeric());
        assert_eq!(LimitKind::PaLimit.apply_numeric_input(&mut limits, caps6, "2"), None);
    }
}
