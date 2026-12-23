//! A build's editor (docs/design/app-ui.md §6, "The editor"; docs/app.md §8): the build being edited
//! ([`Draft`]), the tabs ([`Tab`]), and the frame that hosts them ([`Editor`]: the header's name, the tab bar, the
//! ruleset's select, the tab shown).
//!
//! **A build's problems are said where they are, in one system** (docs/design/app-ui.md §2.66): each marks the tabs its
//! facts are (`Editor::tabs_of`: the tab bar's marks). Each is said at the top right of the strip (a tab's info box) of
//! every item it is about, the ruleset's (`Wrong::of_ruleset`: a banned item, a mix of versions) with the game's rules'
//! ([`Draft::line`]): an item's own, and one of a whole part of the build in each item it counts (the folder's size in
//! an empty entry, a class's limit in each chip of the class), whose count is in the error red too; one of a part that
//! is about no item and has no count, in every item of its pane ([`Draft::pane_problems`]). An item a problem is about
//! has its name in the error red on its row, and nothing more there; a strip says first why what was asked of its item
//! wasn't done (a refusal). A phone has no strip: its panes' headers say the game's rules' problems with their part
//! ([`Draft::pane_line`]). Several in one place are the first and "· +n more" (`Words::summary`).
//!
//! **A tab is one Slint file and one module here** (`ui/screens/builds/<tab>.slint`, `<tab>.rs`), as a screen
//! is one of each for the shell. Its Slint has its view (a global its module sets: its key hints and its
//! status among it) and its component, which the frame places under the tab bar. Its module has a struct that
//! implements [`Tab`]: the same few calls a `Screen` gets (`show`, `activate`, `step`, `choose`, `edit`,
//! `focused`, `key`, `button`, `action`, `back`, `answered`), each with the shell and the [`Draft`].
//!
//! **A tab changes the build through the draft** ([`Draft::edit`]: the side; [`Draft::choose_navi`]: its
//! navi). The draft is checked again at once, so the tab reads what is wrong and what the round starts with
//! straight after (`draft.checked`); and when the tab's call returns the frame saves the build's file and
//! shows the header and the tabs' marks anew. A tab neither saves nor checks.
//!
//! **The ruleset the build is made for** (docs/design/app-ui.md §2.59, §2.73; `Build::ruleset`) is the frame's too: a
//! select at the tab bar's right end (on a phone, at the top of the Navi tab) with EDIT, which opens its page over the
//! editor (`crate::rulesets::page`). The select changes the build's ruleset (and the one a new build is made for: the
//! last chosen, `rulesets::remember`); one it names that is no longer there (the player's own, deleted) is named with
//! "(missing)", and the build is checked under the game's first preset. The build is checked under it
//! (`Checked::under`), so what it doesn't allow is among
//! the build's problems, and each tab marks it where it shows it. Every tab refuses to add it (docs/design/app-ui.md
//! §2.68; the user: "okay actually rulesets should prevent adding unallowed ncps/chips/patch cards/etc"): a library's
//! row, a navi's card or a form's row says "Not allowed" in the error red, dimmed ([`Draft::allows`]), and taking it is
//! refused as the game's rules' refusals are. A build that holds it all the same (made under another ruleset, or the
//! ruleset changed since) has it as a problem about every entry that holds it, red; it can be taken out.
//!
//! **A tab says which of the build's facts are its own** ([`Tab::fields`]): a problem with one of them marks
//! its word in the bar; a tab none of whose facts the game's setup takes isn't in the bar (auto battle data:
//! some games'); and the facts of a tab that is the game's own navi's alone ([`Tab::own_navi_only`]) are kept
//! aside in the build's file while its navi is another (`crate::builds::store`), the tab staying in its place,
//! greyed.

use crate::builds::store::{self, Build};
use crate::builds::words::Words;
use crate::builds::Kit;
use crate::errors::UserError;
use crate::games::Names;
use crate::input::{Action, KeyPress};
use crate::rulesets::page::{self as rules_page, Outcome, Page as RulesPage};
use crate::rulesets::{self, MadeFor, Pickable};
use crate::shell::Shell;
use saito_battle::Content;
use saito_content_api::NaviHandle;
use saito_match::Side;
use saito_match::Wrong;
use saito_match::build::Checked;
use saito_match::check::Problem;
use crate::screens::builds::naming::{self, BuildFacts, HelperMode, NameHelperState, NameSep, PresetKind, TokenKind};
use saito_ui::{BuildsView, CopyBuildRow, EditorTab, NameTemplateItem, NameTokenItem};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

/// The build being edited: what a tab is handed, with the shell.
pub struct Draft {
    /// The game's builds data, pictures and library order.
    pub kit: Rc<Kit>,
    pub build: Build,
    /// Active ABD profile being viewed/edited (`Original` = GBA, `LegacyCollection` = LC, `DoubleTeamDs` = 5DS).
    pub abd_mode: saito_match::AbdMode,
    /// Resolved side for `abd_mode` (`build.side_for(content, abd_mode)`).
    active_side: Side,
    /// The build checked: what is wrong with it, and its round set up (the stats it starts with, the
    /// folder's view, the navi's first face). Made again at each change.
    pub checked: Checked,
    /// The ruleset the build is made for (`rulesets::made_for`), which it is checked under; none where the game
    /// says nothing of its rulesets.
    pub ruleset: Option<MadeFor>,
    /// Where the build is kept.
    path: PathBuf,
    /// The facts that are the game's own navi's alone (the tabs say which).
    navi_only: Vec<String>,
    /// It changed since it was last saved.
    changed: bool,
}

impl Draft {
    pub fn content(&self) -> &Arc<Content> {
        self.kit.content()
    }

    /// The side for the active ABD profile (`abd_mode`).
    pub fn side(&self) -> &Side {
        &self.active_side
    }

    /// Switch the active ABD profile being edited (`Original` / `LegacyCollection` / `DoubleTeamDs`).
    pub fn set_abd_mode(&mut self, mode: saito_match::AbdMode) -> bool {
        if mode == self.abd_mode || !mode.allowed_for(&self.kit.game) {
            return false;
        }
        self.abd_mode = mode;
        self.active_side = self.build.side_for(self.kit.content(), mode);
        self.check();
        true
    }

    /// Change the build's side: `change` says whether it did. The build is checked again at once; the frame
    /// saves it when the tab's call returns.
    pub fn edit(&mut self, change: impl FnOnce(&Content, &mut Side) -> bool) -> bool {
        let kit = self.kit.clone();
        if !change(kit.content(), &mut self.active_side) {
            return false;
        }
        self.build.apply_edited_side(kit.content(), self.abd_mode, &self.active_side);
        self.active_side = self.build.side_for(kit.content(), self.abd_mode);
        self.recheck();
        true
    }

    /// Choose the build's navi, as a build is (`Build::set_navi`: what is the game's own navi's alone kept
    /// aside, or put back). Whether it changed.
    pub fn choose_navi(&mut self, navi: NaviHandle) -> bool {
        let kit = self.kit.clone();
        let content = kit.content();
        let before = self.build.clone();
        if let Err(why) = self.build.set_navi(content, &kit.builds, navi, &self.navi_only) {
            crate::errors::log("choosing a build's navi", &why);
            return false;
        }
        if self.build.side.stated_navi(content) != before.side.stated_navi(content) {
            // Changing lead navi clears its own PartyCust programs (another navi's gauge isn't its, and MegaMan takes
            // none) and removes the newly chosen lead navi from the partner list if it was a partner.
            if saito_match::facts::takes(content, crate::builds::party::OWN_PROGRAMS_FIELD) {
                let _ = crate::builds::party::write_own_programs(content, &mut self.build.side, &[]);
            }
            if let Some(shape) = crate::builds::party::Shape::of(content) {
                let mut ps = crate::builds::party::partners(content, &self.build.side, &shape);
                let len = ps.len();
                ps.retain(|p| p.navi != Some(navi));
                if ps.len() != len {
                    let _ = crate::builds::party::write(content, &mut self.build.side, &shape, &ps);
                }
            }
        }
        if self.build == before {
            return false;
        }
        self.active_side = self.build.side_for(content, self.abd_mode);
        self.recheck();
        true
    }

    /// Choose form `form` for the build's fact `fact` of forms (the Navi tab's selector: `Builds::choose_form`, its
    /// Cybeast, a soul or a Cross in or out). Whether it changed.
    pub fn choose_form(&mut self, fact: &str, form: saito_content_api::FormHandle) -> bool {
        let kit = self.kit.clone();
        self.edit(|content, side| kit.builds.choose_form(content, side, fact, form))
    }

    /// Put forms `forms` of the build's list `fact` of forms all in (`on`: ALL), or take them all out (NONE), as one
    /// change (`Builds::choose_forms`). Whether it changed, and how many were left out for want of room.
    pub fn choose_forms(&mut self, fact: &str, forms: &[saito_content_api::FormHandle], on: bool) -> (bool, usize) {
        let kit = self.kit.clone();
        let mut left = 0;
        let changed = self.edit(|content, side| {
            let (changed, l) = kit.builds.choose_forms(content, side, fact, forms, on);
            left = l;
            changed
        });
        (changed, left)
    }

    fn recheck(&mut self) {
        self.check();
        self.changed = true;
    }

    /// Check the build as it stands, under the ruleset it is made for.
    fn check(&mut self) {
        self.checked = checked(&self.kit, &self.active_side, self.under());
    }

    /// The ruleset the build is checked under: the one it is made for, else (that one missing) the game's first
    /// preset.
    pub fn under(&self) -> Option<&Pickable> {
        self.ruleset.as_ref().map(|made| &made.pick)
    }

    /// The build's ruleset as the select names it, in the language shown, and whether it is missing.
    pub fn ruleset_shown(&self, shell: &Shell) -> (String, bool) {
        self.with_words(shell, |words| self.ruleset.as_ref().map(|made| made.shown(words.names))).unwrap_or_default()
    }

    /// Whether the build's ruleset allows 5DS-only content (defaults to `false`, GBA).
    pub fn allow_ds(&self) -> bool {
        self.under().is_some_and(|p| p.ruleset.allow_ds)
    }

    /// Whether `(chip, code)` is legally pickable under the build's ruleset (hiding unobtainable and disallowed DS-only codes).
    pub fn chip_code_allowed(&self, chip: saito_content_api::ChipHandle, code: saito_battle::content::ChipCode) -> bool {
        self.kit.rulesets().is_none_or(|r| r.legality.chip_code_allowed(chip, code, self.allow_ds()))
    }

    /// Whether NaviCust `program` in `color` is legally pickable under the build's ruleset.
    pub fn navicust_color_allowed(&self, program: saito_content_api::EntryHandle, color: &str) -> bool {
        self.kit.rulesets().is_none_or(|r| r.legality.navicust_color_allowed(program, color, self.allow_ds()))
    }

    /// Whether patch card `card` is legally pickable under the build's ruleset (hiding disallowed DS-only cards).
    pub fn patch_card_allowed(&self, card: saito_content_api::EntryHandle) -> bool {
        self.kit.rulesets().is_none_or(|r| r.legality.patch_card_allowed(card, self.allow_ds()))
    }

    /// Whether the build's ruleset allows definition `h` of the build's fact `fact` (a navi, a chip, a program, a
    /// soul, a Cross, a Cybeast, an auto battle place's chip): where it holds nothing of that fact back, or there is
    /// none, yes. What it doesn't allow is marked where it is offered, and refused where it would be added.
    pub fn allows(&self, fact: &str, h: u16) -> bool {
        self.under().is_none_or(|p| p.ruleset.allows(fact, h))
    }

    /// Whether it allows item `item` of the build's fact `fact` (a card's variant too: docs/design/versions.md
    /// §2.1).
    pub fn allows_item(&self, fact: &str, item: &saito_match::ruleset::Item) -> bool {
        self.under().is_none_or(|p| p.ruleset.allows_item(fact, item))
    }

    /// Whether it allows definition `h` of the build's fact `fact` in a record of key `key` (a category kept by a
    /// field of its records: EXE5's partners' programs, by the partner's navi): neither held back for every record nor
    /// for that key's. With no key (a partner without its navi yet), what it holds back for every record alone.
    pub fn allows_for(&self, fact: &str, key: Option<u16>, h: u16) -> bool {
        let item = saito_match::ruleset::Item::of(h);
        self.under().is_none_or(|p| match key {
            Some(key) => p.ruleset.allows_for(fact, key, &item),
            None => p.ruleset.allows_item(fact, &item),
        })
    }

    /// The build's ruleset found again among those the player can pick (one may have gone: it is missing).
    fn find_ruleset(&mut self) {
        self.ruleset = rulesets::made_for(&rulesets::pickable(&self.kit), self.build.ruleset.as_ref());
    }

    /// The build's facts problem `problem` is about: the one it names; a mix of versions (which names none), each
    /// fact that holds something of its list (the ruleset categories' that the build holds it in: the folder's Giga
    /// chips, the forms' facts, the patch cards, EXE5's partners' navis, not the build's navi, whose category has them
    /// too). None: it is about no fact (the first tab's, then).
    pub fn facts_of(&self, problem: &Problem) -> Vec<String> {
        if let Some(field) = &problem.field {
            return vec![field.clone()];
        }
        let (Wrong::Mixed { groups, items }, Some(rulesets)) = (&problem.what, self.kit.rulesets()) else { return Vec::new() };
        let content = self.content();
        let mut out: Vec<String> = rulesets
            .categories
            .iter()
            .filter(|c| {
                let of = |(registry, item): &&(saito_content_api::Registry, saito_match::ruleset::Item)| c.registry == *registry && c.items.contains(item);
                let mut mine = items.iter().filter(of).peekable();
                mine.peek().is_some() && {
                    let held = saito_match::ruleset::held(content, self.side(), &c.fact);
                    mine.any(|(_, item)| held.contains(item))
                }
            })
            .map(|c| c.fact.clone())
            .collect();
        for g in &rulesets.groups {
            if !groups.contains(&g.id) {
                continue;
            }
            for (fact, variant) in g.variants() {
                if matches!(self.side().facts.get(content, fact), Some(saito_match::facts::Stated::Variant(Some(v))) if v == variant)
                    && !out.iter().any(|f| f == fact)
                {
                    out.push(fact.to_string());
                }
            }
        }
        out
    }

    /// The build's mix of versions (a ruleset of one version per build's problem) where item `item` of `registry`
    /// is among what it holds of the versions mixed, every one of which is (a Giga chip in the folder, a form, a
    /// card's variant: none is taken for the build's own version): where a tab shows the item, it is marked, and
    /// says so.
    pub fn mixing(&self, registry: saito_content_api::Registry, item: &saito_match::ruleset::Item) -> Option<&Problem> {
        self.checked.problems.iter().find(|p| matches!(&p.what, Wrong::Mixed { items, .. } if items.iter().any(|(r, i)| *r == registry && i == item)))
    }

    /// The problems with the build's facts `fields` (a tab's: `Tab::fields`), the ruleset's among them; the first tab's
    /// (`first`) also those of no fact a tab has.
    pub fn pane_problems(&self, fields: &[String], first: bool) -> Vec<&Problem> {
        let content = self.content();
        self.checked
            .problems
            .iter()
            .filter(|p| {
                let facts = self.facts_of(p);
                facts.iter().any(|f| fields.contains(f)) || (first && facts.iter().all(|f| tab_of(content, f).is_none()))
            })
            .collect()
    }

    /// What a phone's pane says in its header, where it has no strip (docs/design/app-ui.md §2.66), as `Words::summary`
    /// says them: the game's rules' problems among [`Draft::pane_problems`], those about an item of it (its name red on
    /// its row) with the rest; the ruleset's are said by its items' red names alone (the user: "panel header doesn't
    /// need to show ruleset violation"). Empty: none.
    pub fn pane_line(&self, shell: &Shell, fields: &[String], first: bool) -> String {
        let said: Vec<&Problem> = self.pane_problems(fields, first).into_iter().filter(|p| !p.what.of_ruleset()).collect();
        self.with_words(shell, |words| words.summary(said)).unwrap_or_default()
    }

    /// What a strip says at its top right against the item it describes, where nothing was refused (docs/design/app-ui.md
    /// §2.66): `problems`, the ruleset's among them, each once, as `Words::summary` says them. Empty: none.
    pub fn line<'p>(&self, shell: &Shell, problems: impl IntoIterator<Item = &'p Problem>) -> String {
        let mut said: Vec<&Problem> = Vec::new();
        for p in problems {
            if !said.iter().any(|s| std::ptr::eq(*s, p)) {
                said.push(p);
            }
        }
        self.with_words(shell, |words| words.summary(said)).unwrap_or_default()
    }

    /// The catalogs' and the game's words, in the language shown.
    pub fn with_words<R>(&self, shell: &Shell, f: impl FnOnce(&Words) -> R) -> R {
        let ui = shell.ui();
        let graphics = self.kit.ready.graphics(shell.i18n.code);
        let names = Names::of(self.kit.content(), &graphics);
        f(&Words { ui: &ui, kit: &self.kit, names: &names, i18n: &shell.i18n })
    }
}

/// `side` checked as a build of `kit`'s game, under `ruleset` where there is one.
fn checked(kit: &Kit, side: &Side, ruleset: Option<&Pickable>) -> Checked {
    let base = kit.checked(side);
    match (ruleset, kit.rulesets()) {
        (Some(picked), Some(rulesets)) => base.with_ruleset(kit.content(), side, &rulesets, &picked.ruleset),
        _ => base,
    }
}

/// One of the editor's tabs. Every method but [`Tab::show`] has a default that does nothing, as a
/// `Screen`'s; `id` and `index` are a control's name and index as the tab's Slint gives them.
pub trait Tab {
    /// Which tab it is: its place in the bar, and its component in the UI.
    fn id(&self) -> EditorTab;

    /// The build's facts that are the tab's own, by their setup fields' names.
    fn fields(&self, content: &Content) -> Vec<String>;

    /// Whether the tab is the game's own navi's alone (the navi that changes form: a NaviCust, patch cards
    /// and auto battle data are its).
    fn own_navi_only(&self) -> bool {
        false
    }

    /// Whether the tab can currently be entered for `draft` (defaults to `own_navi_only` gating).
    fn enabled_for(&self, draft: &Draft) -> bool {
        !self.own_navi_only() || draft.build.own_navi(draft.content())
    }

    /// The control the focus starts on, the first time the tab is shown.
    fn main(&self) -> &'static str;

    /// The tab is shown, or something it shows changed under it (the build, the language, the window turned
    /// upright): set the view from the draft.
    fn show(&mut self, shell: &mut Shell, draft: &mut Draft);

    /// Another tab is shown in its place, or the editor is left.
    fn hide(&mut self, _shell: &mut Shell, _draft: &mut Draft) {}

    fn activate(&mut self, _shell: &mut Shell, _draft: &mut Draft, _id: &str, _index: i32) {}

    fn step(&mut self, _shell: &mut Shell, _draft: &mut Draft, _id: &str, _index: i32, _by: i32) {}

    fn choose(&mut self, _shell: &mut Shell, _draft: &mut Draft, _id: &str, _index: i32, _choice: i32) {}

    fn edit(&mut self, _shell: &mut Shell, _draft: &mut Draft, _id: &str, _index: i32, _text: &str, _done: bool) {}

    fn focused(&mut self, _shell: &mut Shell, _draft: &mut Draft, _id: &str, _index: i32) {}

    /// The pointer came onto one of the tab's rows (`on`) or left it: the strip describes that row while the pointer
    /// is on it, and the focused one's again after (`hover`).
    fn hovered(&mut self, _shell: &mut Shell, _draft: &mut Draft, _id: &str, _index: i32, _on: bool) {}

    /// An arrow, before the focus moves by it: true if the tab took it (the NaviCust's Left and Right on a row choose
    /// its color).
    fn route(&mut self, _shell: &mut Shell, _draft: &mut Draft, _action: Action) -> bool {
        false
    }

    /// A key the tab may want for itself (a letter that acts on the focused row). True if it was the tab's.
    fn key(&mut self, _shell: &mut Shell, _draft: &mut Draft, _key: &KeyPress) -> bool {
        false
    }

    fn button(&mut self, _shell: &mut Shell, _draft: &mut Draft, _button: saito_gamepad::Button) -> bool {
        false
    }

    /// Delete, and the pad's north button. (Previous and next are the frame's: they change the tab.)
    fn action(&mut self, _shell: &mut Shell, _draft: &mut Draft, _action: Action) -> bool {
        false
    }

    /// Esc or Back. True if the tab went back within itself (it shut something of its own).
    fn back(&mut self, _shell: &mut Shell, _draft: &mut Draft) -> bool {
        false
    }

    /// A dialog the tab asked (`Shell::ask`, by its `tag`) was answered.
    fn answered(&mut self, _shell: &mut Shell, _draft: &mut Draft, _tag: &str, _choice: usize) {}

    /// Current highlighted slot/place on this tab, recorded alongside undo/redo steps.
    fn cursor(&self) -> Option<usize> {
        None
    }

    /// Move the tab's highlighted slot/place to follow the restored edit during undo/redo.
    /// Called after `draft` has been updated and before `Tab::show`.
    fn restore_cursor(&mut self, _draft: &Draft, _other_side: &Side, _cursor: Option<usize>, _is_undo: bool) {}
}

// ---- CLEAR ------------------------------------------------------------------------------------------------------

/// The question a tab's CLEAR asks (docs/design/app-ui.md §2.71; the user: "you should add clear for navicust/folder/
/// patch cards/abd"): whether its part of the build is emptied. Its answer is the tab's (`Tab::answered`), CLEAR the
/// second button.
pub const CLEAR: &str = "builds.clear";

/// CLEAR, at the right end of a pane's header (`clear`), or its key: asked first whether the part of the build is
/// emptied, `question` its words, Cancel focused (the editor has no undo, as a build's DELETE asks); where the part
/// holds nothing (`empty`), refused.
pub fn ask_clear(shell: &mut Shell, question: slint::SharedString, empty: bool) {
    if empty {
        return shell.sound.play(crate::sound::Cue::Refused);
    }
    let ui = shell.ui();
    let play = ui.global::<saito_ui::PlayView>();
    let button = |text: slint::SharedString, danger: bool| saito_ui::DialogButton { text, kind: saito_ui::ButtonKind::Ghost, danger };
    let clear = ui.global::<BuildsView>().get_clear_word();
    shell.ask(crate::shell::Dialog { tag: CLEAR, title: question.into(), message: String::new(), buttons: vec![button(play.get_cancel_word(), false), button(clear, true)], focus: 0, cancel: 0 });
}

/// Whether `key` is CLEAR's (X, as the tabs' hints say; not a letter typed on a text field, nor a key the menus
/// take: the one bound to L or R, which change the tab).
pub fn clear_key(shell: &Shell, key: &KeyPress) -> bool {
    key.code == i_slint_backend_winit::winit::keyboard::KeyCode::KeyX && !key.repeat && !shell.nav.on_field() && crate::input::menu_action(key.code, key.shift, &shell.bindings).is_none()
}

/// Whether the dialog answered (`tag`, `choice`) said CLEAR.
pub fn cleared(tag: &str, choice: usize) -> bool {
    tag == CLEAR && choice == 1
}

/// The row the strip describes in place of the focused one while the pointer is on it (docs/design/app-ui.md §2.64):
/// `what`, the pointer come onto it (`on`) or gone off it, becomes `hovered` (none: the focused row again). Whether
/// it changed: the strip is shown anew. (Going from one row to the next, the next's coming may be told before the
/// last's going: a row left that isn't the one hovered changes nothing.)
pub fn hover<D: PartialEq>(hovered: &mut Option<D>, what: D, on: bool) -> bool {
    let now = match on {
        true => Some(what),
        false if hovered.as_ref() == Some(&what) => None,
        false => return false,
    };
    if *hovered == now {
        return false;
    }
    *hovered = now;
    true
}

// ---- A row dragged to another place ---------------------------------------------------------------------------

/// How near a list the pointer may be horizontally, past its edge, and still be over it.
const NEAR: f32 = 16.0;

/// How far above or below a scrollable list the pointer may be released and still land
/// (matches `Scroller`'s `3 * edge = 96px` auto-scroll margin so top/bottom drags drop cleanly).
const EDGE_DROP_Y: f32 = 96.0;

fn in_drop_zone(bounds: crate::nav::Rect, x: f32, y: f32) -> bool {
    x >= bounds.x - NEAR && x <= bounds.right() + NEAR && y >= bounds.y - EDGE_DROP_Y && y <= bounds.bottom() + EDGE_DROP_Y
}

fn drop_row(view: crate::nav::Rect, (x, y): (f32, f32), clamped_row: i32, rows: usize) -> Option<usize> {
    (rows > 0 && in_drop_zone(view, x, y)).then(|| clamped_row.clamp(0, rows as i32 - 1) as usize)
}

/// Where in the window a drag's pointer is: `at` as the UI's `Drag` says it (x * 65536 + y).
pub fn pointer_at(at: i32) -> (f32, f32) {
    ((at.max(0) / 65536) as f32, (at.max(0) % 65536) as f32)
}

/// Tell the UI where the row being dragged would land (`None`: nowhere, it goes back), and whether it trades places
/// with what is there.
pub fn show_drop(shell: &Shell, to: Option<usize>, swap: bool) {
    let ui = shell.ui();
    let drag = ui.global::<saito_ui::Drag>();
    drag.set_to(to.map_or(-1, |t| t as i32));
    drag.set_swap(swap && to.is_some());
    drag.set_removing(false);
}

/// The library's rows, the list a library's row is dragged from (`Drag.list`) into the build's list beside it.
pub const LIBRARY: &str = "lib.rows";

/// Whether the drag under way is a library's row's, into the build's list: the tab is told it as `drag-in-over` and
/// `drag-in-drop` (the editor's `choose`).
fn from_library(shell: &Shell) -> bool {
    shell.ui().global::<saito_ui::Drag>().get_list() == LIBRARY
}

/// Tell the UI where the library's row being dragged into list `into` (its name: the list that scrolls near its edges)
/// would land (`None`: nowhere, let go nothing happens), and whether it takes the place of what is there (else those
/// from there on shift to leave it a gap).
pub fn show_landing(shell: &Shell, into: &str, to: Option<usize>, swap: bool) {
    show_drop(shell, to, swap);
    shell.ui().global::<saito_ui::Drag>().set_into(into.into());
}

/// Tell the UI the row being dragged is over the library: let go, what it holds is taken out (the remove look).
pub fn show_remove(shell: &Shell) {
    show_drop(shell, None, false);
    shell.ui().global::<saito_ui::Drag>().set_removing(true);
}

/// Whether window point `(x, y)` is over the area the controls `ids` (each a control's first, or a list's view) take
/// together, or within `NEAR` of it.
pub fn over(shell: &Shell, ids: &[&str], (x, y): (f32, f32)) -> bool {
    let registry = shell.nav.registry();
    let registry = registry.borrow();
    let rects: Vec<crate::nav::Rect> = ids.iter().filter_map(|id| registry.view(id).or_else(|| registry.rect(&crate::nav::Key::new(id, 0)))).filter(|r| r.w > 0.0 && r.h > 0.0).collect();
    let (left, top) = rects.iter().fold((f32::MAX, f32::MAX), |(l, t), r| (l.min(r.x), t.min(r.y)));
    let (right, bottom) = rects.iter().fold((f32::MIN, f32::MIN), |(l, t), r| (l.max(r.right()), t.max(r.bottom())));
    !rects.is_empty() && x >= left - NEAR && x <= right + NEAR && y >= top - NEAR && y <= bottom + NEAR
}

/// Whether a row of the build's dragged to `at` (as the UI's `Drag` says it) is over the library beside the list, its
/// search, its sort and its rows: let go there, what it holds is taken out, as Del does ("drag it back to where it
/// came from"). Never on a phone, whose library is a sheet, shut while a row is dragged.
pub fn over_library(shell: &Shell, at: i32) -> bool {
    !shell.scale.phone
        && over(
            shell,
            &[
                "lib.search",
                "lib.search-fuzzy",
                "lib.search-desc",
                "lib.filter",
                "lib.filter-clear",
                "lib.mode-chips",
                "lib.mode-pa",
                "lib.pa-fill-missing",
                "lib.pa-fill-full",
                "lib.sort",
                "lib.direction",
                "lib.rows",
                "lib.pa",
            ],
            pointer_at(at),
        )
}

/// The row of list `id` (a `ListView`) under `(x, y)`, of the first `rows` of its rows: past the last, the last;
/// none where the pointer is off the list.
pub fn list_row(shell: &Shell, id: &str, (x, y): (f32, f32), rows: usize) -> Option<usize> {
    let registry = shell.nav.registry();
    let registry = registry.borrow();
    let view = registry.view(id)?;
    let clamped_y = y.clamp(view.y, (view.bottom() - 1.0).max(view.y));
    let row = registry.row_at(id, clamped_y)?;
    drop_row(view, (x, y), row, rows)
}

/// The control of `id` among `indices` nearest `(x, y)`, where the pointer is among them (within their bounds, and
/// within page `page`'s view if they are on one); none where it is off them.
pub fn nearest(shell: &Shell, id: &str, indices: impl Iterator<Item = usize>, (x, y): (f32, f32), page: Option<&str>) -> Option<usize> {
    let registry = shell.nav.registry();
    let registry = registry.borrow();
    let view = page.and_then(|p| registry.view(p));
    if let Some(view) = view
        && !in_drop_zone(view, x, y)
    {
        return None;
    }
    // (On a page, those scrolled out of its view aren't among them.)
    let shown = |r: &crate::nav::Rect| r.w > 0.0 && view.is_none_or(|v| r.bottom() > v.y && r.y < v.bottom());
    let rects: Vec<(usize, crate::nav::Rect)> = indices.filter_map(|i| registry.rect(&crate::nav::Key::new(id, i as i32)).filter(shown).map(|r| (i, r))).collect();
    let (left, top) = rects.iter().fold((f32::MAX, f32::MAX), |(l, t), (_, r)| (l.min(r.x), t.min(r.y)));
    let (right, bottom) = rects.iter().fold((f32::MIN, f32::MIN), |(l, t), (_, r)| (l.max(r.right()), t.max(r.bottom())));
    if left > right || top > bottom {
        return None;
    }
    let bounds = crate::nav::Rect { x: left, y: top, w: right - left, h: bottom - top };
    if !in_drop_zone(bounds, x, y) {
        return None;
    }
    // (How far the pointer is from a row: across counted twice, so a row beside it in another column is farther
    // than one above it in its own.)
    let off = |r: &crate::nav::Rect| 2.0 * (r.x - x).max(x - r.right()).max(0.0) + (r.y - y).max(y - r.bottom()).max(0.0);
    rects.iter().min_by(|a, b| off(&a.1).total_cmp(&off(&b.1))).map(|(i, _)| *i)
}

/// Every tab's module, in the bar's order.
fn all() -> Vec<Box<dyn Tab>> {
    vec![
        Box::new(super::navi::Navi::default()),
        Box::new(super::party::Party::default()),
        Box::new(super::folder::Folder::default()),
        Box::new(super::navicust::Navicust::default()),
        Box::new(super::patch_cards::PatchCards::default()),
        Box::new(super::auto_battle::AutoBattle::default()),
        Box::new(super::viruses::Viruses::default()),
    ]
}

/// The facts of `tab` that the game's setup takes (a tab names every fact its view can edit; a game may take
/// only some: EXE4's NaviCust has its programs and no board to expand).
fn taken(content: &Content, tab: &dyn Tab) -> Vec<String> {
    tab.fields(content).into_iter().filter(|f| saito_match::facts::takes(content, f)).collect()
}

/// Whether the game has tab `tab`: it names no facts of its own (the navi's, the folder's are every game's), or
/// the game's setup takes at least one of those it names.
fn has(content: &Content, tab: &dyn Tab) -> bool {
    tab.fields(content).is_empty() || !taken(content, tab).is_empty()
}

/// The build's facts that are the game's own navi's alone: those of the tabs that are (the NaviCust's, the
/// patch cards', the auto battle data's, where the game has them). What a build's file keeps aside while its
/// navi is another.
pub fn navi_only_fields(content: &Content) -> Vec<String> {
    all().iter().filter(|t| t.own_navi_only()).flat_map(|t| taken(content, t.as_ref())).collect()
}

/// The tab whose facts include fact `field`, if one's do (what a problem with it is about, for its sentence).
pub fn tab_of(content: &Content, field: &str) -> Option<EditorTab> {
    all().iter().find(|t| t.fields(content).iter().any(|f| f == field)).map(|t| t.id())
}

/// A tab's name: the focus's memory's.
fn name(tab: EditorTab) -> &'static str {
    match tab {
        EditorTab::Navi => "builds.navi",
        EditorTab::Folder => "builds.folder",
        EditorTab::Navicust => "builds.navicust",
        EditorTab::PatchCards => "builds.patch-cards",
        EditorTab::AutoBattle => "builds.auto-battle",
        EditorTab::Party => "builds.party",
        EditorTab::Viruses => "builds.viruses",
    }
}

/// Maximum undo steps kept for one editing session.
const HISTORY_LIMIT: usize = 100;

/// One recorded edit transition in the build editor's undo/redo history.
#[derive(Clone, Debug, PartialEq)]
struct HistoryStep {
    before: Build,
    after: Build,
    /// Tab where the edit took place (`None` for frame-level edits such as Ruleset changes).
    tab: Option<EditorTab>,
    /// Active ABD profile when the edit took place.
    abd_mode: saito_match::AbdMode,
    /// Highlighted slot/place on the origin tab before and after the edit.
    before_cursor: Option<usize>,
    after_cursor: Option<usize>,
}

/// Result of popping an undo or redo step from [`History`].
struct Restored {
    build: Build,
    other_build: Build,
    tab: Option<EditorTab>,
    abd_mode: saito_match::AbdMode,
    cursor: Option<usize>,
    is_undo: bool,
}

/// Undo/redo history for the build currently open in [`Editor`].
///
/// Tracks transitions (`before -> after`) so undoing jumps back to the tab/ABD profile where the edit occurred,
/// and redoing re-applies that same edit in place without jumping back to a tab the user merely visited.
#[derive(Clone, Debug)]
struct History {
    current: Build,
    past: Vec<HistoryStep>,
    future: Vec<HistoryStep>,
}

impl History {
    fn new(initial: Build) -> Self {
        Self { current: initial, past: Vec::new(), future: Vec::new() }
    }

    fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    /// Record a new build state if it actually differs from the latest recorded state.
    fn record(
        &mut self,
        next: Build,
        tab: Option<EditorTab>,
        abd_mode: saito_match::AbdMode,
        before_cursor: Option<usize>,
        after_cursor: Option<usize>,
    ) -> bool {
        if next == self.current {
            return false;
        }
        let before = std::mem::replace(&mut self.current, next.clone());
        self.past.push(HistoryStep { before, after: next, tab, abd_mode, before_cursor, after_cursor });
        if self.past.len() > HISTORY_LIMIT {
            self.past.remove(0);
        }
        self.future.clear();
        true
    }

    /// Pop the latest edit and return the restored snapshot and origin metadata.
    fn undo(&mut self) -> Option<Restored> {
        let step = self.past.pop()?;
        let restored = step.before.clone();
        let other = step.after.clone();
        let tab = step.tab;
        let abd_mode = step.abd_mode;
        let cursor = step.before_cursor;
        self.current = restored.clone();
        self.future.push(step);
        Some(Restored { build: restored, other_build: other, tab, abd_mode, cursor, is_undo: true })
    }

    /// Re-apply the most recently undone edit and return the restored snapshot and origin metadata.
    fn redo(&mut self) -> Option<Restored> {
        let step = self.future.pop()?;
        let restored = step.after.clone();
        let other = step.before.clone();
        let tab = step.tab;
        let abd_mode = step.abd_mode;
        let cursor = step.after_cursor;
        self.current = restored.clone();
        self.past.push(step);
        Some(Restored { build: restored, other_build: other, tab, abd_mode, cursor, is_undo: false })
    }

    /// Keep build renames outside undo/redo by updating the name across all recorded snapshots.
    fn rename(&mut self, name: &str) {
        self.current.name = name.to_string();
        for step in &mut self.past {
            step.before.name = name.to_string();
            step.after.name = name.to_string();
        }
        for step in &mut self.future {
            step.before.name = name.to_string();
            step.after.name = name.to_string();
        }
    }
}

/// Dialog tag for the cross-build copy completion notice (`S-196`).
const COPY_DONE: &str = "builds.copy-done";

/// An action in the Folder / AutoBattle copy & profile sync menu (`S-124`, `S-196`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AbdSyncAction {
    CopyFrom(saito_match::AbdMode),
    CopyTo(saito_match::AbdMode),
    ResetToGba,
    CopyToOtherBuilds,
    CopyFromOtherBuild,
}

/// Another saved build eligible as a target or source in the cross-build copy dialog (`S-196`).
struct CopyBuildItem {
    path: PathBuf,
    build: Build,
    navi_meta: String,
}

/// Modal state for copying the active Folder / AutoBattle slot to or from other saved builds (`S-196`).
struct CopyDialogState {
    scope: store::ProfileScope,
    push: bool,
    slot: saito_match::AbdMode,
    search: String,
    items: Vec<CopyBuildItem>,
    visible: Vec<usize>,
    selected: HashSet<PathBuf>,
}

/// Exit action deferred while an online build-rename moderation check is in flight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PendingExit {
    /// Return to the screen that opened the build editor (Play or Practice).
    Back,
    /// Launch a practice battle with the open build.
    Practice,
}

/// The editor's frame: the build, the game's tabs, and the one shown.
pub struct Editor {
    pub draft: Draft,
    tabs: Vec<Box<dyn Tab>>,
    at: usize,
    /// Undo/redo history for the open build.
    history: History,
    /// The ruleset's page, open over the editor.
    rules: Option<RulesPage>,
    /// The cross-build Folder / ABD copy dialog, open over the editor (`S-196`).
    copy_dialog: Option<CopyDialogState>,
    /// The build quick-naming & template assistant (C + D hybrid), open over the editor.
    name_helper: Option<NameHelperState>,
    /// The row a drag was let go over, which the pointer rests on (`hovered`).
    rest: Option<crate::nav::Key>,
    /// In-flight strict moderation check for a build rename, with any deferred exit action.
    pending_rename: Option<crate::moderation::PendingRename<PendingExit>>,
}

fn remembered_editor_abd_mode(game: &str) -> String {
    format!("builds.abd-mode.{game}")
}

/// Initial ABD profile tab for the build editor: uses the player's last chosen environment for `game`,
/// defaulting to Legacy Collection (`合集`) for EXE4/EXE5 when not yet remembered (`S-314`).
fn initial_abd_mode(remembered: &std::collections::BTreeMap<String, String>, game: &str) -> saito_match::AbdMode {
    if !saito_match::abd_mode::supported(game) {
        return saito_match::AbdMode::Original;
    }
    remembered
        .get(&remembered_editor_abd_mode(game))
        .and_then(|v| v.parse::<u8>().ok())
        .and_then(saito_match::AbdMode::from_u8)
        .filter(|m| m.allowed_for(game))
        .unwrap_or_else(|| saito_match::AbdMode::default_for(game))
}

impl Editor {
    /// Open `build` (kept at `path`) in the editor: settled as every build is, on its first tab, the Navi's,
    /// every time (the user: "don't remember the tab").
    pub fn open(shell: &mut Shell, kit: Rc<Kit>, path: PathBuf, mut build: Build) -> Editor {
        let _timing = crate::builds::Timing::start("open editor");
        let content = kit.content().clone();
        let navi_only = navi_only_fields(&content);
        let settled = build.settle(&content, &kit.builds, &navi_only);
        let ruleset = rulesets::made_for(&rulesets::pickable(&kit), build.ruleset.as_ref());
        let abd_mode = initial_abd_mode(&shell.settings.remembered, &kit.game);
        let active_side = build.side_for(&content, abd_mode);
        let checked = checked(&kit, &active_side, ruleset.as_ref().map(|made| &made.pick));
        let tabs: Vec<Box<dyn Tab>> = all().into_iter().filter(|t| has(&content, t.as_ref())).collect();
        let history = History::new(build.clone());
        let draft = Draft { kit, build, abd_mode, active_side, checked, ruleset, path, navi_only, changed: settled };
        let mut editor = Editor { draft, tabs, at: 0, history, rules: None, copy_dialog: None, name_helper: None, rest: None, pending_rename: None };
        editor.save(shell);
        editor
    }

    /// The tab shown, by its place in the bar.
    pub fn tab_at(&self) -> usize {
        self.at
    }

    /// Start on tab `at` in place of the first, where it can be gone to (back from Practice, on the tab its
    /// PRACTICE was pressed on). Before the editor is first shown.
    pub fn start_on(&mut self, at: usize) {
        if at < self.tabs.len() && self.enabled(at) {
            self.at = at;
        }
    }

    /// Whether tab `i` can be gone to for the current build and ruleset.
    fn enabled(&self, i: usize) -> bool {
        self.tabs[i].enabled_for(&self.draft)
    }

    fn tab(&mut self) -> (&mut dyn Tab, &mut Draft) {
        (self.tabs[self.at].as_mut(), &mut self.draft)
    }

    /// The tabs problem `problem` marks in the bar, in its order: its facts' tabs (a mix of versions', each tab that
    /// shows something of it: the Navi tab for a form, the Folder for a Giga chip); one of facts no tab says are its
    /// own, or of none, the first, whose strip says it of the navi (`Draft::pane_problems`; docs/design/app-ui.md §2.66).
    fn tabs_of(&self, problem: &Problem) -> Vec<usize> {
        let content = self.draft.content();
        let fields: Vec<Vec<String>> = self.tabs.iter().map(|t| t.fields(content)).collect();
        let facts: Vec<String> = self.draft.facts_of(problem).into_iter().filter(|f| fields.iter().any(|t| t.contains(f))).collect();
        match facts.is_empty() {
            true => vec![0],
            false => (0..self.tabs.len()).filter(|&i| facts.iter().any(|f| fields[i].contains(f))).collect(),
        }
    }

    /// The header and the tab bar: the build's name, the tabs, each marked where it has problems, and the ruleset.
    fn show_frame(&self, shell: &Shell) {
        let ui = shell.ui();
        let view = ui.global::<BuildsView>();
        ui.global::<saito_ui::FolderView>().set_has_chip_codes(self.draft.kit.has_chip_codes());
        let names = view.get_tab_names();
        let problems = &self.draft.checked.problems;
        let shown_on: Vec<Vec<usize>> = problems.iter().map(|p| self.tabs_of(p)).collect();
        let tabs: Vec<saito_ui::Tab> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(i, tab)| {
                let flagged = shown_on.iter().any(|on| on.contains(&i));
                let word = slint::Model::row_data(&names, tab.id() as usize).unwrap_or_default();
                saito_ui::Tab { text: word, enabled: self.enabled(i), flagged }
            })
            .collect();
        let (ruleset, missing) = self.draft.ruleset_shown(shell);
        let shown_name = self.pending_rename.as_ref().map_or(self.draft.build.name.as_str(), |p| p.candidate());
        view.set_ruleset(ruleset.into());
        view.set_ruleset_missing(missing);
        view.set_name(shown_name.into());
        view.set_renaming(self.pending_rename.is_some());
        view.set_tabs(ModelRc::new(VecModel::from(tabs)));
        view.set_tab(self.at as i32);
        view.set_shown(self.tabs[self.at].id());
        view.set_can_undo(self.history.can_undo());
        view.set_can_redo(self.history.can_redo());
    }

    /// Sync the EXE4.5 build editor's Navi theme BGM override with the active Navi and setting.
    fn sync_navi_bgm(&self, shell: &mut Shell) {
        let key = if self.draft.kit.game == exe45_compat::ROOT && shell.settings.exe45_navi_bgm {
            let content = self.draft.content();
            let navi = self.draft.side().navi(content);
            crate::music::exe45_navi_bgm_key(&content.defs.navi(navi).key)
        } else {
            None
        };
        shell.set_screen_bgm_override(key);
    }

    /// The editor is shown, or something changed under it: the frame, and the tab.
    pub fn show(&mut self, shell: &mut Shell) {
        shell.lock_game(true);
        self.sync_navi_bgm(shell);
        let at = self.at as i32;
        let tab_id = self.tabs[self.at].id();
        let tab_main = self.tabs[self.at].main();
        shell.nav.enter(name(tab_id), tab_main);
        // (A tab with nothing of its own to focus has the focus on its word in the bar.)
        if tab_main == "tab" {
            shell.nav.focus("tab", at);
        }
        self.show_frame(shell);
        let _timing = crate::builds::Timing::start("show tab");
        let (tab, draft) = self.tab();
        tab.show(shell, draft);
    }

    /// The editor is left.
    pub fn close(&mut self, shell: &mut Shell) {
        if self.name_helper.is_some() {
            self.close_name_helper(shell, false);
        }
        if self.copy_dialog.is_some() {
            self.close_copy_dialog(shell, false);
        }
        if let Some(page) = self.rules.take() {
            page.close(shell);
        }
        self.pending_rename = None;
        shell.ui().global::<BuildsView>().set_renaming(false);
        shell.ui().global::<saito_ui::Drag>().invoke_end();
        let (tab, draft) = self.tab();
        tab.hide(shell, draft);
        shell.nav.clear_saved_scrolls("builds.");
        self.save(shell);
        shell.set_screen_bgm_override(None);
        shell.lock_game(false);
    }

    /// Defer leaving the editor when an online build-rename check is still in flight.
    /// Returns `true` if exit was deferred (caller must stay in the editor until [`Editor::frame`] returns it).
    pub fn defer_exit(&mut self, target: PendingExit) -> bool {
        let Some(pending) = self.pending_rename.as_mut() else {
            return false;
        };
        pending.defer_exit(target);
        true
    }

    /// Keep the build if it changed, and show what follows from it: the header, the tabs' marks.
    fn save(&mut self, shell: &mut Shell) {
        if !std::mem::take(&mut self.draft.changed) {
            return;
        }
        let draft = &self.draft;
        if let Err(why) = store::write(&draft.path, draft.content(), &draft.kit.game, &draft.build) {
            crate::errors::log("keeping a build", &why);
            shell.fail(UserError::Other);
        }
    }

    /// The header's name, a field (the user: "you should just be able to edit the build name/ruleset name from the
    /// edit screen in the header"): as it is typed, as a build's file can be named; confirmed, the build is named it
    /// (numbered where another build has it) and its file named for it, the old one going once the new one is kept,
    /// Play and Practice following it; left empty, or as it was (Esc), it stays as it was.
    fn rename(&mut self, shell: &mut Shell, text: &str, done: bool) {
        let name = store::clean_name(text);
        if !done {
            self.pending_rename = None;
            let ui = shell.ui();
            let view = ui.global::<BuildsView>();
            view.set_name(name.as_str().into());
            view.set_renaming(false);
            return;
        }
        let name = name.trim_end();
        let from = self.draft.build.name.clone();
        if name.is_empty() || name == from {
            self.pending_rename = None;
            self.show_frame(shell);
            return;
        }
        if crate::moderation::is_locally_blocked(name) {
            self.pending_rename = None;
            shell.fail(UserError::NameNotAllowed);
            self.show_frame(shell);
            return;
        }
        let Some(base) = crate::replays::feed::server_http_base(&shell.settings.signaling_server) else {
            self.pending_rename = None;
            shell.fail(UserError::ServerUnreachable);
            self.show_frame(shell);
            return;
        };
        let candidate = name.to_string();
        let (pending, slot_bg) = crate::moderation::PendingRename::start(candidate.clone());
        let candidate_bg = candidate.clone();
        self.pending_rename = Some(pending);
        {
            let ui = shell.ui();
            let view = ui.global::<BuildsView>();
            view.set_name(candidate.as_str().into());
            view.set_renaming(true);
        }
        let _ = slint::spawn_local(async move {
            let outcome = crate::moderation::check_text_online(&base, &candidate_bg, "build").await;
            *slot_bg.borrow_mut() = Some(outcome);
        });
    }

    fn apply_rename(&mut self, shell: &mut Shell, name: &str) -> bool {
        let game = self.draft.kit.game.clone();
        let from = self.draft.build.name.clone();
        let mut ok = true;
        if !name.is_empty() && name != from {
            let taken: Vec<String> = store::list(&game).into_iter().filter(|l| l.path != self.draft.path).map(|l| l.name).collect();
            let renamed = self.draft.build.named(&store::new_name(name, &taken));
            let to = store::renamed_path(&game, &renamed.name, &self.draft.path);
            match store::write(&to, self.draft.content(), &game, &renamed) {
                Ok(()) => {
                    if to != self.draft.path {
                        let _ = saito_files::remove_file(&self.draft.path);
                    }
                    crate::screens::play::follow_rename(shell, &game, &from, &renamed.name);
                    self.history.rename(&renamed.name);
                    self.draft.path = to;
                    self.draft.build = renamed;
                    self.draft.changed = false;
                }
                Err(why) => {
                    crate::errors::log("renaming a build", &why);
                    shell.fail(UserError::Other);
                    ok = false;
                }
            }
        }
        self.show_frame(shell);
        ok
    }

    pub fn frame(&mut self, shell: &mut Shell) -> Option<PendingExit> {
        match crate::moderation::PendingRename::poll(&mut self.pending_rename) {
            crate::moderation::RenamePoll::Waiting => {}
            crate::moderation::RenamePoll::Approved { final_name, exit } => {
                if self.apply_rename(shell, &final_name) && exit.is_some() {
                    return exit;
                }
            }
            crate::moderation::RenamePoll::Blocked => {
                shell.fail(UserError::NameNotAllowed);
                self.show_frame(shell);
            }
            crate::moderation::RenamePoll::Unavailable => {
                shell.fail(UserError::ServerUnreachable);
                self.show_frame(shell);
            }
        }
        if let Some(frame) = self.rules.as_mut().map(|p| p.frame(shell)) {
            if !matches!(frame.outcome, Outcome::Nothing) {
                self.ruleset_outcome(shell, frame.outcome);
            }
            if frame.close
                && let Some(page) = self.rules.take()
            {
                page.close(shell);
                let (tab, draft) = self.tab();
                tab.show(shell, draft);
            }
        }
        None
    }

    /// After a tab's call: record an undo step, save the build if it changed, and refresh the frame.
    fn after(&mut self, shell: &mut Shell, before_cursor: Option<usize>) {
        if self.draft.changed {
            let tab = self.tabs[self.at].id();
            let after_cursor = self.tabs[self.at].cursor();
            self.history.record(self.draft.build.clone(), Some(tab), self.draft.abd_mode, before_cursor, after_cursor);
            self.save(shell);
            self.sync_navi_bgm(shell);
            self.show_frame(shell);
        }
    }

    /// Restore a build snapshot from history, jumping back to the origin tab/ABD profile and cursor when applicable.
    fn apply_history(&mut self, shell: &mut Shell, restored: Restored) {
        shell.ui().global::<saito_ui::Drag>().invoke_end();
        {
            let (cur, draft) = self.tab();
            cur.hide(shell, draft);
        }
        self.rest = None;
        self.draft.build = restored.build;
        if restored.abd_mode.allowed_for(&self.draft.kit.game) {
            self.draft.abd_mode = restored.abd_mode;
        }
        let other_side = restored.other_build.side_for(self.draft.kit.content(), self.draft.abd_mode);
        self.draft.active_side = self.draft.build.side_for(self.draft.kit.content(), self.draft.abd_mode);
        self.draft.find_ruleset();
        self.draft.recheck();
        self.save(shell);
        self.sync_navi_bgm(shell);

        let target = restored
            .tab
            .and_then(|id| self.tabs.iter().position(|t| t.id() == id))
            .filter(|&i| self.enabled(i))
            .or_else(|| (!self.enabled(self.at)).then_some(0));
        if let Some(to) = target
            && to != self.at
        {
            shell.nav.save_scrolls(name(self.tabs[self.at].id()));
            let way = if to > self.at { 1 } else { -1 };
            self.at = to;
            shell.ui().global::<BuildsView>().set_tab_way(way);
            let (cur, draft) = self.tab();
            cur.restore_cursor(draft, &other_side, restored.cursor, restored.is_undo);
            self.show(shell);
        } else {
            self.show_frame(shell);
            let (cur, draft) = self.tab();
            if restored.tab.is_none_or(|id| cur.id() == id) {
                cur.restore_cursor(draft, &other_side, restored.cursor, restored.is_undo);
            }
            cur.show(shell, draft);
        }
    }

    /// Undo the latest edit to the open build.
    pub fn undo(&mut self, shell: &mut Shell) {
        let Some(restored) = self.history.undo() else {
            shell.sound.play(crate::sound::Cue::Refused);
            return;
        };
        shell.sound.play(crate::sound::Cue::Pick);
        self.apply_history(shell, restored);
    }

    /// Redo the most recently undone edit to the open build.
    pub fn redo(&mut self, shell: &mut Shell) {
        let Some(restored) = self.history.redo() else {
            shell.sound.play(crate::sound::Cue::Refused);
            return;
        };
        shell.sound.play(crate::sound::Cue::Pick);
        self.apply_history(shell, restored);
    }

    /// Go to tab `to`, if it can be gone to; `way` is the side it is reached from (-1: from the right).
    fn go(&mut self, shell: &mut Shell, to: usize, way: i32) {
        if to == self.at || to >= self.tabs.len() || !self.enabled(to) {
            return;
        }
        shell.nav.save_scrolls(name(self.tabs[self.at].id()));
        shell.ui().global::<saito_ui::Drag>().invoke_end();
        let (tab, draft) = self.tab();
        tab.hide(shell, draft);
        self.rest = None;
        self.at = to;
        shell.ui().global::<BuildsView>().set_tab_way(way);
        self.show(shell);
    }

    /// The tab before or after the one shown that can be gone to, around from the last to the first.
    fn step_tab(&mut self, shell: &mut Shell, by: i32) {
        let n = self.tabs.len() as i32;
        let mut to = self.at as i32;
        for _ in 0..n {
            to = (to + by).rem_euclid(n);
            if self.enabled(to as usize) {
                break;
            }
        }
        self.go(shell, to as usize, by.signum());
    }

    /// The build made for `picked` (remembered for the game, the ruleset a new build is made for): it is checked under
    /// it and kept, and the frame and the tab shown show its marks.
    fn make_for(&mut self, shell: &mut Shell, picked: Pickable) {
        let game = self.draft.kit.game.clone();
        rulesets::remember(shell, &game, &picked.ruleset.name);
        self.draft.build.ruleset = Some(picked.ruleset.name.clone());
        self.draft.ruleset = Some(MadeFor { pick: picked, missing: None });
        self.draft.recheck();
        self.history.record(self.draft.build.clone(), None, self.draft.abd_mode, None, None);
        self.save(shell);
        self.show_marks(shell);
    }

    /// The frame and the tab shown, after the build's ruleset changed or was found again.
    fn show_marks(&mut self, shell: &mut Shell) {
        if !self.enabled(self.at) {
            if self.rules.is_none() {
                shell.nav.save_scrolls(name(self.tabs[self.at].id()));
                let (tab, draft) = self.tab();
                tab.hide(shell, draft);
                self.at = 0;
                self.show(shell);
                return;
            }
            self.at = 0;
        }
        self.show_frame(shell);
        // (Under the ruleset's page the tab is shown again as the page closes: its focus is the page's meanwhile.)
        if self.rules.is_none() {
            let (tab, draft) = self.tab();
            tab.show(shell, draft);
        }
    }

    /// The rulesets the player can pick, and which of them the build is checked under.
    fn ruleset_choices(&self) -> (Vec<Pickable>, usize) {
        let picks = rulesets::pickable(&self.draft.kit);
        let at = self.draft.under().and_then(|now| picks.iter().position(|p| p.ruleset.name == now.ruleset.name)).unwrap_or(0);
        (picks, at)
    }

    /// What the ruleset's page did: the ruleset it shows is changed, renamed or another (a copy), and is the one the
    /// build is made for; or it was deleted, and the build still names it, missing (checked under the game's first
    /// preset).
    fn ruleset_outcome(&mut self, shell: &mut Shell, outcome: Outcome) {
        match outcome {
            Outcome::Nothing => {}
            Outcome::Changed(picked) | Outcome::Renamed { to: picked, .. } => self.make_for(shell, picked),
            Outcome::Deleted => {
                self.rules = None;
                self.draft.find_ruleset();
                self.draft.check();
                self.show_marks(shell);
            }
        }
    }

    /// Which per-ABD-mode profile scope the active tab edits, if any.
    fn abd_profile_scope(&self) -> Option<store::ProfileScope> {
        match self.tabs[self.at].id() {
            EditorTab::Folder => Some(store::ProfileScope::Folder),
            EditorTab::AutoBattle => Some(store::ProfileScope::AutoBattle),
            _ => None,
        }
    }

    /// Actions shown in the Folder / AutoBattle copy & profile sync menu (`S-124`, `S-196`).
    /// Each entry is `(action, separator_line_before, dim)`.
    fn abd_sync_actions(&self) -> Vec<(AbdSyncAction, bool, bool)> {
        let Some(scope) = self.abd_profile_scope() else {
            return Vec::new();
        };
        let modes = saito_match::abd_mode::available(&self.draft.kit.game);
        let mut out = Vec::new();
        if modes.len() > 1 {
            let cur = self.draft.abd_mode;
            let content = self.draft.content();
            let others: Vec<saito_match::AbdMode> = modes.iter().copied().filter(|&m| m != cur).collect();
            for other in &others {
                let dim = self.draft.build.profile_fields_equal(content, scope, *other, cur);
                out.push((AbdSyncAction::CopyFrom(*other), false, dim));
            }
            for (i, other) in others.iter().enumerate() {
                let dim = self.draft.build.profile_fields_equal(content, scope, cur, *other);
                out.push((AbdSyncAction::CopyTo(*other), i == 0, dim));
            }
            if cur != saito_match::AbdMode::Original {
                let custom = match scope {
                    store::ProfileScope::Folder => self.draft.build.has_custom_folder(cur),
                    store::ProfileScope::AutoBattle => self.draft.build.has_custom_auto_battle(cur),
                };
                out.push((AbdSyncAction::ResetToGba, true, !custom));
            }
        }
        let sep = !out.is_empty();
        out.push((AbdSyncAction::CopyToOtherBuilds, sep, false));
        out.push((AbdSyncAction::CopyFromOtherBuild, false, false));
        out
    }

    fn open_abd_sync(&self, shell: &mut Shell) {
        let actions = self.abd_sync_actions();
        if actions.is_empty() {
            return;
        }
        let ui = shell.ui();
        let view = ui.global::<BuildsView>();
        let mode_names = view.get_abd_mode_names();
        let mode_name = |m: saito_match::AbdMode| -> slint::SharedString {
            slint::Model::row_data(&mode_names, m.as_u8() as usize).unwrap_or_default()
        };
        let rows: Vec<(String, saito_ui::PickMark)> = actions
            .into_iter()
            .map(|(action, line, dim)| {
                let text = match action {
                    AbdSyncAction::CopyFrom(from) => view.invoke_abd_copy_from_word(mode_name(from)).to_string(),
                    AbdSyncAction::CopyTo(to) => view.invoke_abd_copy_to_word(mode_name(to)).to_string(),
                    AbdSyncAction::ResetToGba => view.get_abd_follow_gba_word().to_string(),
                    AbdSyncAction::CopyToOtherBuilds => view.get_abd_copy_to_builds_word().to_string(),
                    AbdSyncAction::CopyFromOtherBuild => view.get_abd_copy_from_build_word().to_string(),
                };
                (text, saito_ui::PickMark { check: false, dim, line, value: Default::default() })
            })
            .collect();
        shell.pick_marked("abd.sync", 0, &crate::nav::Key::new("abd.sync", 0), rows);
    }

    fn apply_abd_sync(&mut self, shell: &mut Shell, choice: usize) {
        let Some(scope) = self.abd_profile_scope() else {
            return;
        };
        let actions = self.abd_sync_actions();
        let Some((action, _, _)) = actions.get(choice).copied() else {
            return;
        };
        match action {
            AbdSyncAction::CopyToOtherBuilds => {
                self.open_copy_dialog(shell, scope, true);
                return;
            }
            AbdSyncAction::CopyFromOtherBuild => {
                self.open_copy_dialog(shell, scope, false);
                return;
            }
            _ => {}
        }
        let cur = self.draft.abd_mode;
        let content = self.draft.kit.content().clone();
        let changed = match action {
            AbdSyncAction::CopyFrom(from) => self.draft.build.copy_profile(&content, scope, from, cur),
            AbdSyncAction::CopyTo(to) => self.draft.build.copy_profile(&content, scope, cur, to),
            AbdSyncAction::ResetToGba => self.draft.build.reset_profile(scope, cur),
            AbdSyncAction::CopyToOtherBuilds | AbdSyncAction::CopyFromOtherBuild => unreachable!(),
        };
        if !changed {
            shell.sound.play(crate::sound::Cue::Refused);
            return;
        }
        let before_cursor = self.tabs[self.at].cursor();
        self.draft.active_side = self.draft.build.side_for(&content, cur);
        self.draft.recheck();
        self.after(shell, before_cursor);
        let (tab, draft) = self.tab();
        tab.show(shell, draft);
        shell.sound.play(crate::sound::Cue::Pick);
    }

    /// Open the cross-build Folder / AutoBattle copy dialog (`S-196`).
    fn open_copy_dialog(&mut self, shell: &mut Shell, scope: store::ProfileScope, push: bool) {
        let game = self.draft.kit.game.clone();
        let content = self.draft.kit.content().clone();
        let listed = store::list(&game);
        let items: Vec<CopyBuildItem> = self.draft.with_words(shell, |words| {
            listed
                .into_iter()
                .filter(|entry| entry.path != self.draft.path)
                .filter_map(|entry| {
                    let build = store::read(&content, &game, &entry.text).ok()?;
                    if scope == store::ProfileScope::AutoBattle && !build.own_navi(&content) {
                        return None;
                    }
                    let navi = build.side.navi(&content);
                    let navi_name = words.names.navi(navi);
                    let presets: Vec<String> = words
                        .kit
                        .builds
                        .choices_of(&content, &build.side)
                        .iter()
                        .filter_map(|c| {
                            words
                                .kit
                                .builds
                                .preset_of(&content, &build.side, &c.id)
                                .map(|p| crate::builds::preset_name(words.names, &content.defs.navi(navi).key, c, p))
                        })
                        .collect();
                    let navi_meta = if presets.is_empty() {
                        navi_name
                    } else {
                        format!("{navi_name} · {}", presets.join(" · "))
                    };
                    Some(CopyBuildItem { path: entry.path, build, navi_meta })
                })
                .collect()
        });
        let has_items = !items.is_empty();
        self.copy_dialog = Some(CopyDialogState {
            scope,
            push,
            slot: self.draft.abd_mode,
            search: String::new(),
            items,
            visible: Vec::new(),
            selected: HashSet::new(),
        });
        self.sync_copy_dialog(shell);
        shell.ui().global::<BuildsView>().set_copy_open(true);
        let initial_focus = if has_items {
            crate::nav::Key::new("copy-builds.row", 0)
        } else {
            crate::nav::Key::new("copy-builds.cancel", 0)
        };
        shell.nav.open("copy-builds.", initial_focus);
        shell.sound.play(crate::sound::Cue::Pick);
    }

    fn close_copy_dialog(&mut self, shell: &mut Shell, play_back: bool) {
        if self.copy_dialog.take().is_none() {
            return;
        }
        shell.nav.close("copy-builds.");
        shell.ui().global::<BuildsView>().set_copy_open(false);
        if play_back {
            shell.sound.play(crate::sound::Cue::Back);
        }
    }

    fn sync_copy_dialog(&mut self, shell: &Shell) {
        let Some(state) = &mut self.copy_dialog else {
            return;
        };
        let ui = shell.ui();
        let view = ui.global::<BuildsView>();
        let content = self.draft.kit.content();
        let modes = saito_match::abd_mode::available(&self.draft.kit.game);
        let has_slots = modes.len() > 1;
        let mode_names = view.get_abd_mode_names();
        let mode_name = |m: saito_match::AbdMode| -> slint::SharedString {
            slint::Model::row_data(&mode_names, m.as_u8() as usize).unwrap_or_default()
        };
        let scope_word = match state.scope {
            store::ProfileScope::Folder => view.get_copy_scope_folder(),
            store::ProfileScope::AutoBattle => view.get_copy_scope_auto(),
        };
        let title = if state.push {
            view.invoke_copy_push_title(scope_word)
        } else {
            view.invoke_copy_pull_title(scope_word)
        };
        let subtitle = match (state.push, has_slots) {
            (true, true) => view.invoke_copy_from_current_mode(mode_name(self.draft.abd_mode)),
            (true, false) => view.invoke_copy_from_current(),
            (false, true) => view.invoke_copy_overwrite_current_mode(mode_name(self.draft.abd_mode)),
            (false, false) => view.invoke_copy_overwrite_current(),
        };
        let needle = state.search.trim().to_lowercase();
        state.visible = state
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                needle.is_empty()
                    || item.build.name.to_lowercase().contains(&needle)
                    || item.navi_meta.to_lowercase().contains(&needle)
            })
            .map(|(idx, _)| idx)
            .collect();

        let same_word = view.get_copy_same_note();
        let follow_word = view.get_copy_follow_gba_note();
        let custom_word = view.get_copy_custom_note();

        let rows: Vec<CopyBuildRow> = state
            .visible
            .iter()
            .map(|&idx| {
                let item = &state.items[idx];
                let selected = state.selected.contains(&item.path);
                let same = if state.push {
                    item.build.scope_matches(content, state.scope, &self.draft.build, self.draft.abd_mode, state.slot)
                } else {
                    self.draft.build.scope_matches(content, state.scope, &item.build, state.slot, self.draft.abd_mode)
                };
                let note = if same {
                    same_word.clone()
                } else if has_slots && state.slot != saito_match::AbdMode::Original {
                    let custom = match state.scope {
                        store::ProfileScope::Folder => item.build.has_custom_folder(state.slot),
                        store::ProfileScope::AutoBattle => item.build.has_custom_auto_battle(state.slot),
                    };
                    if custom { custom_word.clone() } else { follow_word.clone() }
                } else {
                    Default::default()
                };
                CopyBuildRow {
                    name: item.build.name.as_str().into(),
                    meta: item.navi_meta.as_str().into(),
                    note,
                    selected,
                    same,
                }
            })
            .collect();

        let all_selected = !state.visible.is_empty() && state.visible.iter().all(|&i| state.selected.contains(&state.items[i].path));

        view.set_copy_push(state.push);
        view.set_copy_title(title);
        view.set_copy_subtitle(subtitle);
        view.set_copy_search(state.search.as_str().into());
        view.set_copy_slot(state.slot.as_u8() as i32);
        view.set_copy_slot_count(if has_slots { modes.len() as i32 } else { 0 });
        view.set_copy_rows(ModelRc::new(VecModel::from(rows)));
        view.set_copy_selected_count(state.selected.len() as i32);
        view.set_copy_all_selected(all_selected);
    }

    fn activate_copy_dialog(&mut self, shell: &mut Shell, id: &str, index: i32) {
        match id {
            "copy-builds.cancel" => {
                self.close_copy_dialog(shell, true);
            }
            "copy-builds.slot" => {
                let modes = saito_match::abd_mode::available(&self.draft.kit.game);
                if let Some(mode) = saito_match::AbdMode::from_u8(index.max(0) as u8)
                    && modes.contains(&mode)
                    && let Some(state) = &mut self.copy_dialog
                    && state.slot != mode
                {
                    state.slot = mode;
                    self.sync_copy_dialog(shell);
                    shell.sound.play(crate::sound::Cue::Pick);
                }
            }
            "copy-builds.toggle-all" => {
                if let Some(state) = &mut self.copy_dialog
                    && state.push
                    && !state.visible.is_empty()
                {
                    let all_selected = state.visible.iter().all(|&i| state.selected.contains(&state.items[i].path));
                    if all_selected {
                        for &i in &state.visible {
                            state.selected.remove(&state.items[i].path);
                        }
                    } else {
                        for &i in &state.visible {
                            state.selected.insert(state.items[i].path.clone());
                        }
                    }
                    self.sync_copy_dialog(shell);
                    shell.sound.play(crate::sound::Cue::Pick);
                }
            }
            "copy-builds.row" => {
                if let Some(state) = &mut self.copy_dialog
                    && let Some(&item_idx) = state.visible.get(index.max(0) as usize)
                {
                    let path = state.items[item_idx].path.clone();
                    if state.push {
                        if !state.selected.remove(&path) {
                            state.selected.insert(path);
                        }
                    } else {
                        state.selected.clear();
                        state.selected.insert(path);
                    }
                    self.sync_copy_dialog(shell);
                    shell.sound.play(crate::sound::Cue::Pick);
                }
            }
            "copy-builds.apply" => {
                self.apply_copy_dialog(shell);
            }
            _ => {}
        }
    }

    fn apply_copy_dialog(&mut self, shell: &mut Shell) {
        let Some(state) = self.copy_dialog.as_ref() else {
            return;
        };
        if state.selected.is_empty() {
            shell.sound.play(crate::sound::Cue::Refused);
            return;
        }
        let state = self.copy_dialog.take().unwrap();
        shell.nav.close("copy-builds.");
        shell.ui().global::<BuildsView>().set_copy_open(false);

        let content = self.draft.kit.content().clone();
        let game = self.draft.kit.game.clone();
        let cur_mode = self.draft.abd_mode;

        if state.push {
            // Ensure current build edits are persisted before copying to peers.
            self.save(shell);
            let (mut updated, mut unchanged, mut failed) = (0i32, 0i32, 0i32);
            for item in state.items.into_iter().filter(|i| state.selected.contains(&i.path)) {
                let loaded = saito_files::read_to_string(&item.path)
                    .map_err(|e| e.to_string())
                    .and_then(|text| store::read(&content, &game, &text));
                let mut target = match loaded {
                    Ok(build) => build,
                    Err(why) => {
                        crate::errors::log(&format!("reading target build {}", item.path.display()), &why);
                        failed += 1;
                        continue;
                    }
                };
                if target.copy_scope_from(&content, state.scope, &self.draft.build, cur_mode, state.slot) {
                    match store::write(&item.path, &content, &game, &target) {
                        Ok(()) => updated += 1,
                        Err(why) => {
                            crate::errors::log(&format!("writing target build {}", item.path.display()), &why);
                            failed += 1;
                        }
                    }
                } else {
                    unchanged += 1;
                }
            }
            shell.sound.play(if failed > 0 && updated == 0 { crate::sound::Cue::Refused } else { crate::sound::Cue::Pick });
            let ui = shell.ui();
            let view = ui.global::<BuildsView>();
            let mut parts: Vec<String> = Vec::new();
            if updated > 0 || (unchanged == 0 && failed == 0) {
                parts.push(view.invoke_copy_updated_note(updated).to_string());
            }
            if unchanged > 0 {
                parts.push(view.invoke_copy_unchanged_note(unchanged).to_string());
            }
            if failed > 0 {
                parts.push(view.invoke_copy_failed_note(failed).to_string());
            }
            shell.ask(crate::shell::Dialog {
                tag: COPY_DONE,
                title: view.get_copy_done_title().into(),
                message: parts.join(" · "),
                buttons: vec![saito_ui::DialogButton {
                    text: view.get_ok_word(),
                    kind: saito_ui::ButtonKind::Main,
                    danger: false,
                }],
                focus: 0,
                cancel: 0,
            });
            return;
        }

        // Pull mode: copy from the single chosen source build into the currently open build (undoable).
        let Some(item) = state.items.into_iter().find(|i| state.selected.contains(&i.path)) else {
            shell.sound.play(crate::sound::Cue::Refused);
            return;
        };
        let src = saito_files::read_to_string(&item.path)
            .ok()
            .and_then(|text| store::read(&content, &game, &text).ok())
            .unwrap_or(item.build);
        let changed = self.draft.build.copy_scope_from(&content, state.scope, &src, state.slot, cur_mode);
        if !changed {
            shell.sound.play(crate::sound::Cue::Refused);
            return;
        }
        let before_cursor = self.tabs[self.at].cursor();
        self.draft.active_side = self.draft.build.side_for(&content, cur_mode);
        self.draft.recheck();
        self.after(shell, before_cursor);
        let (tab, draft) = self.tab();
        tab.show(shell, draft);
        shell.sound.play(crate::sound::Cue::Pick);
    }

    /// The ruleset's controls: the select (its list, or a step through the rulesets), and EDIT (its page).
    fn ruleset_control(&mut self, shell: &mut Shell, id: &str, index: i32, by: Option<i32>) {
        let (picks, at) = self.ruleset_choices();
        if picks.is_empty() {
            return;
        }
        match (id, by) {
            ("ruleset", Some(by)) => {
                let next = picks[(at as i32 + by).rem_euclid(picks.len() as i32) as usize].clone();
                self.make_for(shell, next);
            }
            ("ruleset", None) => {
                let names = self.draft.with_words(shell, |words| picks.iter().map(|p| rulesets::shown_name(words.names, &p.ruleset.name)).collect());
                shell.pick(id, index, names, at);
            }
            _ => {
                let Some(shown) = self.draft.under().cloned() else { return };
                shell.nav.save_scrolls(name(self.tabs[self.at].id()));
                let back = shell.ui().global::<saito_ui::RulesetView>().get_editor_word().to_string();
                shell.sound.play(crate::sound::Cue::Pick);
                self.rules = RulesPage::open(shell, self.draft.kit.clone(), shown, false, &back);
            }
        }
    }

    pub fn activate(&mut self, shell: &mut Shell, id: &str, index: i32) {
        if self.name_helper.is_some() {
            return self.activate_name_helper(shell, id, index);
        }
        if self.copy_dialog.is_some() {
            return self.activate_copy_dialog(shell, id, index);
        }
        if RulesPage::owns(id) {
            let outcome = self.rules.as_mut().map_or(Outcome::Nothing, |page| page.activate(shell, id, index));
            return self.ruleset_outcome(shell, outcome);
        }
        if id == "name.helper" {
            if self.pending_rename.is_none() {
                self.open_name_helper(shell, false);
            }
            return;
        }
        if id == "ruleset" || id == "ruleset-edit" {
            return self.ruleset_control(shell, id, index, None);
        }
        if id == "undo" {
            return self.undo(shell);
        }
        if id == "redo" {
            return self.redo(shell);
        }
        if id == "tab" {
            let way = if index as usize >= self.at { 1 } else { -1 };
            return self.go(shell, index.max(0) as usize, way);
        }
        if id == "abd.profile" {
            if let Some(mode) = saito_match::AbdMode::from_u8(index.max(0) as u8)
                && self.draft.set_abd_mode(mode)
            {
                if saito_match::abd_mode::supported(&self.draft.kit.game) {
                    shell.settings.remembered.insert(
                        remembered_editor_abd_mode(&self.draft.kit.game),
                        mode.as_u8().to_string(),
                    );
                    shell.save_settings();
                }
                shell.sound.play(crate::sound::Cue::Pick);
                self.show_frame(shell);
                let (tab, draft) = self.tab();
                tab.show(shell, draft);
            }
            return;
        }
        if id == "abd.sync" {
            self.open_abd_sync(shell);
            return;
        }
        let before_cursor = self.tabs[self.at].cursor();
        let (tab, draft) = self.tab();
        tab.activate(shell, draft, id, index);
        // (A click on one of the build's own rows, an entry, a card, a slot or a place, chooses it as Enter does,
        // which takes the cursor on to the library for a chip or a card to put in it; but where the library is
        // beside it (not a phone's sheet), the focus stays on what was clicked, so the next key acts on it (R, T,
        // Del, the arrows) and a click on the library's row puts what it holds in there. The pointer down took the
        // focus there already: this keeps it from going on.)
        let moved_on = shell.nav.focused().is_some_and(|k| k.id.starts_with("lib.") && !id.starts_with("lib."));
        if shell.nav.pointing() && !shell.scale.phone && moved_on {
            shell.nav.focus(id, index);
            tab.focused(shell, draft, id, index);
        }
        self.after(shell, before_cursor);
    }

    pub fn step(&mut self, shell: &mut Shell, id: &str, index: i32, by: i32) {
        if self.name_helper.is_some() || self.copy_dialog.is_some() {
            return;
        }
        if RulesPage::owns(id) {
            let outcome = self.rules.as_mut().map_or(Outcome::Nothing, |page| page.step(shell, id, index, by));
            return self.ruleset_outcome(shell, outcome);
        }
        if id == "ruleset" {
            return self.ruleset_control(shell, id, index, Some(by));
        }
        let before_cursor = self.tabs[self.at].cursor();
        let (tab, draft) = self.tab();
        tab.step(shell, draft, id, index, by);
        self.after(shell, before_cursor);
    }

    /// A right click (`remove`: on a row of the build's, a library's row that is in, the NaviCust's) removes what it
    /// is on, as Del there does ("sure right click should remove everywhere"); a click removes nothing ("remove that
    /// too"). A row dragged (`drag-over`, `drag-drop`: let go over the
    /// library, it is removed) is the tab's, as its other choices are; a library's row dragged into the build's list
    /// is told it as `drag-in-over` and `drag-in-drop` ("you should allow drag and dropping from the library into a
    /// slot"), `index` the library's row.
    pub fn choose(&mut self, shell: &mut Shell, id: &str, index: i32, choice: i32) {
        if self.name_helper.is_some() || self.copy_dialog.is_some() {
            return;
        }
        let id = match id {
            "drag-over" if from_library(shell) => "drag-in-over",
            "drag-drop" if from_library(shell) => "drag-in-drop",
            id => id,
        };
        if matches!(id, "drag-drop" | "drag-in-drop") {
            self.rest = shell.nav.registry().borrow().at(pointer_at(choice));
        }
        if RulesPage::owns(id) {
            let outcome = self.rules.as_mut().map_or(Outcome::Nothing, |page| page.choose(shell, id, index, choice));
            return self.ruleset_outcome(shell, outcome);
        }
        // (A ruleset chosen from the select's list.)
        if id == "ruleset" {
            let (picks, _) = self.ruleset_choices();
            if let Some(picked) = picks.into_iter().nth(choice.max(0) as usize) {
                self.make_for(shell, picked);
            }
            return;
        }
        if id == "abd.sync" {
            self.apply_abd_sync(shell, choice.max(0) as usize);
            return;
        }
        let before_cursor = self.tabs[self.at].cursor();
        if id == "remove" {
            let (tab, draft) = self.tab();
            tab.action(shell, draft, Action::Delete);
        } else {
            let (tab, draft) = self.tab();
            tab.choose(shell, draft, id, index, choice);
        }
        self.after(shell, before_cursor);
    }

    pub fn edit(&mut self, shell: &mut Shell, id: &str, index: i32, text: &str, done: bool) {
        if self.name_helper.is_some() {
            return self.edit_name_helper(shell, id, text, done);
        }
        if self.copy_dialog.is_some() {
            if id == "copy-builds.search"
                && let Some(state) = &mut self.copy_dialog
            {
                let next: String = text.chars().filter(|c| !c.is_control()).take(crate::builds::search::MAX_QUERY_LEN).collect();
                if state.search != next {
                    state.search = next;
                    self.sync_copy_dialog(shell);
                    let ui = shell.ui();
                    shell.nav.list_to_top(&ui, "copy-builds.row");
                }
            }
            return;
        }
        if RulesPage::owns(id) {
            let outcome = self.rules.as_mut().map_or(Outcome::Nothing, |page| page.edit(shell, id, index, text, done));
            return self.ruleset_outcome(shell, outcome);
        }
        if id == "name" {
            return self.rename(shell, text, done);
        }
        let before_cursor = self.tabs[self.at].cursor();
        let (tab, draft) = self.tab();
        tab.edit(shell, draft, id, index, text, done);
        self.after(shell, before_cursor);
    }

    /// The pointer on one of the tab's rows, or gone off it (a ruleset's page has no strip).
    /// (The row a drag was let go over isn't one the pointer went to: the strip keeps the focused row, and why the
    /// drop was refused, until the pointer goes on to another.)
    pub fn hovered(&mut self, shell: &mut Shell, id: &str, index: i32, on: bool) {
        if self.rules.is_some() || self.copy_dialog.is_some() || self.name_helper.is_some() {
            return;
        }
        let key = crate::nav::Key::new(id, index);
        if self.rest.as_ref() == Some(&key) {
            if on {
                return;
            }
            self.rest = None;
        } else if on {
            self.rest = None;
        }
        let (tab, draft) = self.tab();
        tab.hovered(shell, draft, id, index, on);
    }

    pub fn focused(&mut self, shell: &mut Shell, id: &str, index: i32) {
        if self.name_helper.is_some() || self.copy_dialog.is_some() {
            return;
        }
        if let Some(page) = self.rules.as_mut().filter(|_| RulesPage::owns(id)) {
            return page.focused(shell, id, index);
        }
        let before_cursor = self.tabs[self.at].cursor();
        let (tab, draft) = self.tab();
        tab.focused(shell, draft, id, index);
        self.after(shell, before_cursor);
    }

    pub fn route(&mut self, shell: &mut Shell, action: Action) -> bool {
        if self.rules.is_some() || self.copy_dialog.is_some() || self.name_helper.is_some() {
            return false;
        }
        let (tab, draft) = self.tab();
        tab.route(shell, draft, action)
    }

    pub fn key(&mut self, shell: &mut Shell, key: &KeyPress) -> bool {
        if let Some(page) = self.rules.as_mut() {
            return page.key(shell, key);
        }
        if self.copy_dialog.is_some() || self.name_helper.is_some() {
            return false;
        }
        let before_cursor = self.tabs[self.at].cursor();
        let (tab, draft) = self.tab();
        let taken = tab.key(shell, draft, key);
        self.after(shell, before_cursor);
        taken
    }

    /// Ctrl/Cmd+Z (undo), Ctrl/Cmd+Shift+Z or Ctrl/Cmd+Y (redo).
    pub fn shortcut(&mut self, shell: &mut Shell, key: &KeyPress) -> bool {
        use i_slint_backend_winit::winit::keyboard::KeyCode;
        if self.rules.is_some() || self.copy_dialog.is_some() || self.name_helper.is_some() || !key.primary {
            return false;
        }
        match (key.code, key.shift) {
            (KeyCode::KeyZ, false) => {
                self.undo(shell);
                true
            }
            (KeyCode::KeyZ, true) | (KeyCode::KeyY, false) => {
                self.redo(shell);
                true
            }
            _ => false,
        }
    }

    pub fn button(&mut self, shell: &mut Shell, button: saito_gamepad::Button) -> bool {
        if self.rules.is_some() || self.copy_dialog.is_some() {
            return false;
        }
        let before_cursor = self.tabs[self.at].cursor();
        let (tab, draft) = self.tab();
        let taken = tab.button(shell, draft, button);
        self.after(shell, before_cursor);
        taken
    }

    /// Previous and next change the tab; the rest is the tab's.
    pub fn action(&mut self, shell: &mut Shell, action: Action) -> bool {
        // (Over the ruleset's page or cross-build copy dialog, the shoulders change nothing under it.)
        if self.rules.is_some() || self.copy_dialog.is_some() {
            return true;
        }
        match action {
            Action::Previous => self.step_tab(shell, -1),
            Action::Next => self.step_tab(shell, 1),
            _ => {
                let before_cursor = self.tabs[self.at].cursor();
                let (tab, draft) = self.tab();
                let taken = tab.action(shell, draft, action);
                self.after(shell, before_cursor);
                return taken;
            }
        }
        true
    }

    /// Esc or Back: true if the name helper, copy dialog, or ruleset's page closed, or the tab went back within itself.
    pub fn back(&mut self, shell: &mut Shell) -> bool {
        if self.name_helper.is_some() {
            self.close_name_helper(shell, true);
            return true;
        }
        if self.copy_dialog.is_some() {
            self.close_copy_dialog(shell, true);
            return true;
        }
        if let Some(page) = self.rules.as_mut() {
            if page.defer_close() {
                return true;
            }
            let page = self.rules.take().unwrap();
            page.close(shell);
            let (tab, draft) = self.tab();
            tab.show(shell, draft);
            return true;
        }
        let before_cursor = self.tabs[self.at].cursor();
        let (tab, draft) = self.tab();
        let within = tab.back(shell, draft);
        self.after(shell, before_cursor);
        within
    }

    pub fn answered(&mut self, shell: &mut Shell, tag: &str, choice: usize) {
        if tag == COPY_DONE {
            return;
        }
        if tag == rules_page::DELETE {
            if let Some(page) = self.rules.take() {
                match page.answered(shell, choice) {
                    Ok(outcome) => self.ruleset_outcome(shell, outcome),
                    Err(page) => self.rules = Some(page),
                }
            }
            return;
        }
        let before_cursor = self.tabs[self.at].cursor();
        let (tab, draft) = self.tab();
        tab.answered(shell, draft, tag, choice);
        self.after(shell, before_cursor);
    }

    // ---- Build quick-naming & template assistant (C + D hybrid) ----

    fn open_name_helper(&mut self, shell: &mut Shell, force_dialog: bool) {
        let mode = if force_dialog || shell.scale.sideways || !shell.nav.pointing() {
            HelperMode::Dialog
        } else {
            HelperMode::Popup
        };
        let facts = BuildFacts::from_draft(shell, &mut self.draft);
        let sep = NameSep::from_str(&shell.settings.build_name_sep);
        let custom_fmt = if shell.settings.build_name_format.trim().is_empty() {
            naming::DEFAULT_CUSTOM_FORMAT.to_string()
        } else {
            shell.settings.build_name_format.clone()
        };
        let current = shell.ui().global::<BuildsView>().get_name().to_string();
        self.name_helper = Some(NameHelperState::open(mode, facts, &current, sep, custom_fmt));
        self.sync_name_helper(shell);
        shell.sound.play(crate::sound::Cue::Pick);
        shell.nav.open("name-helper.", crate::nav::Key::new("name-helper.preset", 0));
    }

    fn close_name_helper(&mut self, shell: &mut Shell, cue: bool) {
        self.name_helper = None;
        shell.nav.close("name-helper.");
        let ui = shell.ui();
        let view = ui.global::<BuildsView>();
        view.set_name_popup_open(false);
        view.set_name_dialog_open(false);
        if cue {
            shell.sound.play(crate::sound::Cue::Back);
        }
    }

    fn sync_name_helper(&self, shell: &Shell) {
        let Some(state) = &self.name_helper else { return };
        let ui = shell.ui();
        let view = ui.global::<BuildsView>();
        let token_labels = view.get_name_token_labels();
        let preset_labels = view.get_name_preset_labels();

        let tokens: Vec<NameTokenItem> = TokenKind::ALL
            .iter()
            .enumerate()
            .map(|(i, &tok)| {
                let label = slint::Model::row_data(&token_labels, i).unwrap_or_default();
                let value = tok.value(&state.facts).unwrap_or_default();
                let active = state.blocks.contains(&tok);
                NameTokenItem { label, value: value.into(), active }
            })
            .collect();

        let templates: Vec<NameTemplateItem> = PresetKind::available(self.draft.kit.has_chip_codes())
            .map(|(i, preset)| {
                let label = slint::Model::row_data(&preset_labels, i).unwrap_or_default();
                let preview = preset.render(&state.facts, state.sep);
                NameTemplateItem { label, preview: preview.into() }
            })
            .collect();

        let custom_preview = naming::format_custom(&state.custom_fmt, &state.facts);
        view.set_name_tokens(ModelRc::new(VecModel::from(tokens)));
        view.set_name_templates(ModelRc::new(VecModel::from(templates)));
        view.set_name_sep(state.sep.index() as i32);
        view.set_name_draft(state.draft_name.as_str().into());
        view.set_name_custom_fmt(state.custom_fmt.as_str().into());
        view.set_name_custom_preview(custom_preview.into());
        view.set_name_popup_open(state.mode == HelperMode::Popup);
        view.set_name_dialog_open(state.mode == HelperMode::Dialog);
    }

    fn activate_name_helper(&mut self, shell: &mut Shell, id: &str, index: i32) {
        match id {
            "name-helper.close" => {
                self.close_name_helper(shell, false);
            }
            "name-helper.cancel" => {
                self.close_name_helper(shell, true);
            }
            "name-helper.open-dialog" => {
                if let Some(state) = &mut self.name_helper {
                    let current = shell.ui().global::<BuildsView>().get_name().to_string();
                    if !current.trim().is_empty() {
                        state.draft_name = store::clean_name(&current);
                    }
                    state.mode = HelperMode::Dialog;
                }
                shell.sound.play(crate::sound::Cue::Pick);
                self.sync_name_helper(shell);
                shell.nav.focus("name-helper.preset", 0);
            }
            "name-helper.append" => {
                let next = self.name_helper.as_ref().and_then(|state| {
                    let tok = TokenKind::from_index(index.max(0) as usize)?;
                    let val = tok.value(&state.facts)?;
                    let current = shell.ui().global::<BuildsView>().get_name().to_string();
                    Some(naming::append_token(&current, &val, state.sep))
                });
                if let Some(next) = next {
                    shell.sound.play(crate::sound::Cue::Pick);
                    self.rename(shell, &next, true);
                }
            }
            "name-helper.preset" => {
                let Some((_, preset)) = PresetKind::available(self.draft.kit.has_chip_codes()).nth(index.max(0) as usize) else { return };
                let mode = self.name_helper.as_ref().map(|s| s.mode);
                match mode {
                    Some(HelperMode::Popup) => {
                        let rendered = self.name_helper.as_ref().map(|s| preset.render(&s.facts, s.sep)).unwrap_or_default();
                        self.close_name_helper(shell, false);
                        if !rendered.is_empty() {
                            shell.sound.play(crate::sound::Cue::Pick);
                            self.rename(shell, &rendered, true);
                            shell.nav.focus("name", 0);
                        }
                    }
                    Some(HelperMode::Dialog) => {
                        if let Some(state) = &mut self.name_helper {
                            state.apply_preset_to_draft(preset);
                        }
                        shell.sound.play(crate::sound::Cue::Pick);
                        self.sync_name_helper(shell);
                    }
                    None => {}
                }
            }
            "name-helper.block" => {
                if let (Some(tok), Some(state)) = (TokenKind::from_index(index.max(0) as usize), &mut self.name_helper) {
                    state.toggle_block(tok);
                    shell.sound.play(crate::sound::Cue::Pick);
                    self.sync_name_helper(shell);
                }
            }
            "name-helper.sep" => {
                let sep = NameSep::from_index(index.max(0) as usize);
                if let Some(state) = &mut self.name_helper {
                    state.set_sep(sep);
                }
                shell.settings.build_name_sep = sep.as_str().to_string();
                shell.save_settings();
                shell.sound.play(crate::sound::Cue::Pick);
                self.sync_name_helper(shell);
            }
            "name-helper.clear" => {
                if let Some(state) = &mut self.name_helper {
                    state.blocks.clear();
                    state.draft_name.clear();
                }
                shell.sound.play(crate::sound::Cue::Pick);
                self.sync_name_helper(shell);
            }
            "name-helper.apply-custom" => {
                let mut fmt_to_save = None;
                if let Some(state) = &mut self.name_helper {
                    let expanded = naming::format_custom(&state.custom_fmt, &state.facts);
                    if !expanded.is_empty() {
                        state.draft_name = expanded;
                        fmt_to_save = Some(state.custom_fmt.clone());
                    }
                }
                if let Some(fmt) = fmt_to_save {
                    shell.settings.build_name_format = fmt;
                    shell.save_settings();
                    shell.sound.play(crate::sound::Cue::Pick);
                    self.sync_name_helper(shell);
                }
            }
            "name-helper.apply" => {
                let candidate = self.name_helper.as_ref().map(|s| s.draft_name.clone()).unwrap_or_default();
                self.close_name_helper(shell, false);
                if !candidate.trim().is_empty() {
                    shell.sound.play(crate::sound::Cue::Pick);
                    self.rename(shell, &candidate, true);
                }
            }
            _ => {}
        }
    }

    fn edit_name_helper(&mut self, shell: &mut Shell, id: &str, text: &str, done: bool) {
        let Some(state) = &mut self.name_helper else { return };
        match id {
            "name-helper.input" => {
                state.draft_name = store::clean_name(text);
                self.sync_name_helper(shell);
            }
            "name-helper.custom" => {
                state.custom_fmt = text.chars().filter(|c| !c.is_control()).take(64).collect();
                if done {
                    shell.settings.build_name_format = state.custom_fmt.clone();
                    shell.save_settings();
                }
                self.sync_name_helper(shell);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_match::testing::{exe4_content, exe5_content, exe6_content};

    /// Each game has the tabs its setup has something for: a NaviCust and patch cards in all three (EXE4's
    /// NaviCust has its programs and no board to expand: a tab is there for any of the facts it names), auto
    /// battle data in EXE4 and EXE5, a party in EXE5 (EXE5 DS's party battle). What is the game's own navi's alone,
    /// and kept aside for another, is those tabs' facts that the game takes.
    #[test]
    fn each_game_has_its_tabs() {
        let tabs = |content: &Content| -> Vec<EditorTab> { all().iter().filter(|t| has(content, t.as_ref())).map(|t| t.id()).collect() };
        let four = [EditorTab::Navi, EditorTab::Folder, EditorTab::Navicust, EditorTab::PatchCards];
        let five = [EditorTab::Navi, EditorTab::Folder, EditorTab::Navicust, EditorTab::PatchCards, EditorTab::AutoBattle];
        let six = [EditorTab::Navi, EditorTab::Party, EditorTab::Folder, EditorTab::Navicust, EditorTab::PatchCards, EditorTab::AutoBattle];
        assert_eq!(tabs(&saito_match::testing::exe3_content()), [EditorTab::Navi, EditorTab::Folder, EditorTab::Navicust, EditorTab::Viruses]);
        assert_eq!(tabs(&exe6_content()), four);
        assert_eq!(tabs(&exe5_content()), six);
        assert_eq!(tabs(&exe4_content()), five);
        assert_eq!(navi_only_fields(&exe6_content()), ["navicust_programs", "navicust_expansions", "patch_cards"]);
        assert_eq!(navi_only_fields(&exe5_content()), ["navicust_programs", "navicust_expansions", "patch_cards", "auto_battle_places"]);
        assert_eq!(navi_only_fields(&exe4_content()), ["navicust_programs", "patch_cards", "auto_battle_places"]);
    }

    #[test]
    fn edge_zone_drops_land_within_auto_scroll_margin() {
        let view = crate::nav::Rect { x: 20.0, y: 120.0, w: 300.0, h: 480.0 };
        // Inside horizontal NEAR tolerance and within 96px vertical Scroller.edging margin above top / below bottom.
        assert_eq!(drop_row(view, (100.0, view.y - 80.0), 0, 30), Some(0));
        assert_eq!(drop_row(view, (100.0, view.bottom() + 80.0), 29, 30), Some(29));
        // Just beyond EDGE_DROP_Y vertically or beyond NEAR horizontally cancels the drop.
        assert_eq!(drop_row(view, (100.0, view.y - EDGE_DROP_Y - 1.0), 0, 30), None);
        assert_eq!(drop_row(view, (100.0, view.bottom() + EDGE_DROP_Y + 1.0), 29, 30), None);
        assert_eq!(drop_row(view, (view.x - NEAR - 1.0, view.y + 40.0), 1, 30), None);
        assert_eq!(drop_row(view, (view.right() + NEAR + 1.0, view.y + 40.0), 1, 30), None);
        assert_eq!(drop_row(view, (100.0, view.y + 40.0), 0, 0), None);
    }

    #[test]
    fn history_undo_redo_origin_tab_rename_and_cap() {
        use crate::builds::edit::{self, FolderEdit};
        use saito_match::{AbdMode, build::Builds};

        let content = exe6_content();
        let builds = Builds::of(&content, "exe6").unwrap();
        let b0 = Build::new(&content, "Original", builds.new_build(&content, "falzar").unwrap());

        let mut b1 = b0.clone();
        assert!(edit::folder(&content, &mut b1.side, FolderEdit::Clear(0)));
        let mut b2 = b1.clone();
        assert!(edit::folder(&content, &mut b2.side, FolderEdit::Clear(1)));

        let mut history = History::new(b0.clone());
        assert!(!history.can_undo() && !history.can_redo());
        // Recording an identical build is a no-op.
        assert!(!history.record(b0.clone(), Some(EditorTab::Folder), AbdMode::Original, Some(0), Some(0)));

        assert!(history.record(b1.clone(), Some(EditorTab::Folder), AbdMode::Original, Some(5), Some(6)));
        assert!(history.record(b2.clone(), Some(EditorTab::Navicust), AbdMode::LegacyCollection, Some(2), Some(2)));
        assert!(history.can_undo() && !history.can_redo());

        // Rename propagates to all snapshots without creating an undo step.
        history.rename("Renamed");
        let r1 = history.undo().unwrap();
        assert_eq!(r1.build.name, "Renamed");
        assert_eq!(r1.build.side, b1.side);
        assert_eq!((r1.tab, r1.abd_mode, r1.cursor, r1.is_undo), (Some(EditorTab::Navicust), AbdMode::LegacyCollection, Some(2), true));

        let r0 = history.undo().unwrap();
        assert_eq!(r0.build.name, "Renamed");
        assert_eq!(r0.build.side, b0.side);
        assert_eq!((r0.tab, r0.abd_mode, r0.cursor, r0.is_undo), (Some(EditorTab::Folder), AbdMode::Original, Some(5), true));
        assert!(!history.can_undo() && history.can_redo());

        // Redoing the folder edit stays attributed to Folder (not Navicust).
        let re1 = history.redo().unwrap();
        assert_eq!(re1.build.name, "Renamed");
        assert_eq!(re1.build.side, b1.side);
        assert_eq!((re1.tab, re1.abd_mode, re1.cursor, re1.is_undo), (Some(EditorTab::Folder), AbdMode::Original, Some(6), false));

        // Recording a new edit clears the redo stack.
        let mut b3 = b1.clone();
        b3.name = "Renamed".into();
        assert!(edit::folder(&content, &mut b3.side, FolderEdit::Clear(2)));
        assert!(history.record(b3.clone(), Some(EditorTab::Folder), AbdMode::Original, Some(2), Some(2)));
        assert!(!history.can_redo());

        // History respects HISTORY_LIMIT.
        let mut capped = History::new(b0.clone());
        let mut cur = b0.clone();
        for i in 0..(HISTORY_LIMIT + 10) {
            let mut next = cur.clone();
            next.ruleset = Some(saito_match::ruleset::Name::Preset(format!("r{i}")));
            assert!(capped.record(next.clone(), None, AbdMode::Original, None, None));
            cur = next;
        }
        assert_eq!(capped.past.len(), HISTORY_LIMIT);
    }

    /// EXE4/EXE5 build editor defaults to Legacy Collection (`合集`) and remembers the player's last choice (`S-314`).
    #[test]
    fn initial_abd_mode_defaults_to_lc_and_remembers_selection() {
        use saito_match::AbdMode;
        let mut remembered = std::collections::BTreeMap::new();
        assert_eq!(initial_abd_mode(&remembered, "exe4"), AbdMode::LegacyCollection);
        assert_eq!(initial_abd_mode(&remembered, "exe5"), AbdMode::LegacyCollection);
        assert_eq!(initial_abd_mode(&remembered, "exe6"), AbdMode::Original);

        // Remembered valid choice overrides default per game.
        remembered.insert(remembered_editor_abd_mode("exe4"), AbdMode::Original.as_u8().to_string());
        remembered.insert(remembered_editor_abd_mode("exe5"), AbdMode::DoubleTeamDs.as_u8().to_string());
        assert_eq!(initial_abd_mode(&remembered, "exe4"), AbdMode::Original);
        assert_eq!(initial_abd_mode(&remembered, "exe5"), AbdMode::DoubleTeamDs);

        // Disallowed mode for EXE4 (5DS) falls back to EXE4's default (LegacyCollection).
        remembered.insert(remembered_editor_abd_mode("exe4"), AbdMode::DoubleTeamDs.as_u8().to_string());
        assert_eq!(initial_abd_mode(&remembered, "exe4"), AbdMode::LegacyCollection);
    }
}
