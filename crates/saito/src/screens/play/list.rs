//! Play's builds (docs/design/app-ui.md §6, "Play"): what is done with the selected game's builds over the tiles
//! that practice with one or make a link. + NEW BUILD makes one of the game's own
//! (`saito_match::build::Builds::new_build`: its own navi, the forms of the version chosen, the folder a new save starts
//! with; there are no random builds) and opens it in Builds' editor, or, by its dialog's FROM A SAVE FILE…, one of each save file chosen in the
//! system's dialog, one or more (as a save dropped on the window makes one: `crate::builds::import`); EDIT opens
//! the chosen build in Builds' editor (`crate::screens::builds::open`), whose Back comes back here with it still chosen
//! (its header's PRACTICE goes into a practice battle with it); the
//! build's menu (⋯, or a right click on its row: `Shell::pick_menu`) has DUPLICATE (whose copy opens in the editor)
//! and, apart, DELETE (which asks once, Cancel focused). A build is renamed in the editor, its header's name a field (docs/design/app-ui.md §2.74).

use super::{Play, remembered_build};
use crate::builds::external::{self, Source};
use crate::builds::store::{self, Build};
use crate::builds::{self, Kit, import};
use crate::errors::UserError;
use crate::games::Names;
use crate::nav::Key;
use crate::screens::{Screen, ScreenId};
use crate::shell::{Dialog, Shell};
use crate::sound::Cue;
use saito_ui::{BuildDialog, ButtonKind, DialogButton, PlayView};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::path::{Path, PathBuf};

/// What saves chosen in the system's dialog are for, as Play hears them (`Screen::chosen`).
pub(super) const SAVE_FILES: &str = "saves";

/// What an external saves folder chosen in the system's dialog is for (`Screen::chosen`).
pub(super) const SAVE_FOLDER: &str = "saves-folder";

/// The tag of the question DELETE asks (`Screen::answered`: 1 is DELETE).
pub(super) const DELETE: &str = "play.delete";

/// The tag of the confirmation dialog before detaching the external saves folder (`Screen::answered`: 1 is REMOVE).
pub(super) const CLEAR_FOLDER: &str = "play.clear-folder";

/// The tag of the informational dialog shown when `.sav` export is refused (`S-173`).
const EXPORT_REFUSED: &str = "play.export-refused";

/// Keep `build` as a new file.
fn keep(kit: &Kit, build: &Build) -> Result<(), UserError> {
    let path = store::new_path(&kit.game, &build.name);
    store::write(&path, kit.content(), &kit.game, build).map_err(|why| {
        crate::errors::log("keeping a new build", &why);
        UserError::Other
    })
}

/// What the build's menu does, in its order: PRACTICE first, DELETE last, set apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MenuAction {
    Practice,
    Duplicate,
    ExportTactic,
    ExportSav,
    ShowFile,
    Delete,
}

/// Build the ordered action list for a build's popup menu.
///
/// When `overflow` is true (opened from the upright phone's `⋯` button alongside inline EDIT, PRACTICE and
/// DUPLICATE), only the overflow actions (EXPORT and DELETE / SHOW FILE) are included. When `overflow` is false
/// (desktop row context menu), PRACTICE and DUPLICATE are included too.
fn build_menu_actions(exists: bool, usable: bool, external: bool, supports_sav: bool, overflow: bool) -> Vec<MenuAction> {
    if !exists {
        return Vec::new();
    }
    if !usable {
        return if external { Vec::new() } else { vec![MenuAction::Delete] };
    }
    let mut actions = Vec::new();
    if !overflow {
        actions.push(MenuAction::Practice);
        actions.push(MenuAction::Duplicate);
    }
    actions.push(MenuAction::ExportTactic);
    if supports_sav {
        actions.push(MenuAction::ExportSav);
    }
    actions.push(if external { MenuAction::ShowFile } else { MenuAction::Delete });
    actions
}

/// The dialog open: a new build's name and version.
#[derive(Clone)]
pub(super) struct Naming {
    name: String,
    version: usize,
}

/// Sanitize a build-search query string (strip control characters and cap length).
pub(super) fn clean_search_query(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(crate::builds::search::MAX_QUERY_LEN)
        .collect()
}

/// Filter `(name, status, ruleset, subpath)` build rows by `raw` query.
/// Preserves original list order within each match-quality tier.
fn filter_build_rows<'a>(
    rows: impl ExactSizeIterator<Item = (&'a str, &'a str, &'a str, &'a str)>,
    raw: &str,
    fuzzy_multilang: bool,
) -> Vec<usize> {
    let query = crate::builds::search::Query::with_options(
        raw,
        crate::builds::search::SearchOptions { match_description: false, fuzzy_multilang },
    );
    if query.is_empty() {
        return (0..rows.len()).collect();
    }
    let mut ranked: Vec<(crate::builds::search::Tier, usize)> = rows
        .enumerate()
        .filter_map(|(idx, (name, status, ruleset, subpath))| {
            let secondary = [status, ruleset, subpath];
            let tier = query.match_item(name, &secondary, None, &[]).or_else(|| {
                (!fuzzy_multilang
                    && secondary
                        .iter()
                        .any(|&s| !s.is_empty() && query.match_item(s, &[], None, &[]).is_some()))
                .then_some(crate::builds::search::Tier::OtherLanguage)
            })?;
            Some((tier, idx))
        })
        .collect();
    ranked.sort_by_key(|&(tier, _)| tier);
    ranked.into_iter().map(|(_, idx)| idx).collect()
}

/// Filter `builds` by `raw` query across build name, status (navi), ruleset, and external subpath.
/// Preserves original list order within each match-quality tier.
pub(super) fn filter_build_indices(builds: &[crate::builds::shelf::Shelved], raw: &str, fuzzy_multilang: bool) -> Vec<usize> {
    filter_build_rows(
        builds
            .iter()
            .map(|b| (b.name(), b.row.status.as_str(), b.row.ruleset.as_str(), b.row.source_subpath.as_str())),
        raw,
        fuzzy_multilang,
    )
}

/// The ruleset a new build of `kit`'s game is made for (NEW BUILD's, an import's): the game's first preset
/// (Masters class), so creating a new build never inherits an arbitrary ruleset used for a previous fun/custom build.
fn made_for_new(kit: &Kit) -> Option<saito_match::ruleset::Name> {
    kit.rulesets().map(|r| r.first().name.clone())
}

impl Play {
    /// The chosen build, if it reads as one.
    fn chosen_build(&self) -> Option<(&Path, &Build)> {
        let entry = self.build()?;
        Some((entry.listed.path.as_path(), entry.build.as_ref()?))
    }

    /// Whether the active game supports exporting builds as GBA `.sav` files.
    fn supports_sav_export(&self) -> bool {
        self.builds_of.as_deref().is_some_and(builds::export::supports_sav)
    }

    /// What the build's menu offers: for a local build that reads, EXPORT (.saitotactic / .sav) and DELETE (plus
    /// PRACTICE and DUPLICATE when opened from a desktop row context menu); for a local one whose file doesn't read,
    /// DELETE alone; for an external read-only build, SHOW FILE instead of DELETE; with none, nothing.
    fn menu_actions(&self, overflow: bool) -> Vec<MenuAction> {
        let Some(entry) = self.build() else {
            return Vec::new();
        };
        build_menu_actions(true, self.chosen_build().is_some(), entry.is_external(), self.supports_sav_export(), overflow)
    }

    /// The build's menu, by the control `at` (⋯ on upright phone, or the row a right click was on): its choice is
    /// heard as `more`'s (`menu_chosen`).
    pub(super) fn open_menu(&mut self, shell: &mut Shell, at: &Key) {
        let actions = self.menu_actions(at.id == "more");
        if actions.is_empty() {
            return shell.sound.play(Cue::Refused);
        }
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        let words = actions
            .iter()
            .map(|a| match a {
                MenuAction::Practice => view.get_practice_word(),
                MenuAction::Duplicate => view.get_duplicate_word(),
                MenuAction::ExportTactic => view.get_export_tactic_word(),
                MenuAction::ExportSav => view.get_export_sav_word(),
                MenuAction::ShowFile => view.get_locate_word(),
                MenuAction::Delete => view.get_delete_word(),
            })
            .map(|w| w.to_string())
            .collect();
        let apart = actions.iter().position(|a| *a == MenuAction::Delete);
        self.menu_actions = actions;
        shell.pick_menu("more", 0, at, words, apart);
    }

    /// A choice of the build's menu, by its place in it.
    pub(super) fn menu_chosen(&mut self, shell: &mut Shell, choice: i32) {
        let action = usize::try_from(choice).ok().and_then(|at| self.menu_actions.get(at).copied());
        match action {
            Some(MenuAction::Practice) => self.practice(shell),
            Some(MenuAction::Duplicate) => self.duplicate(shell),
            Some(MenuAction::ExportTactic) => self.export_tactic(shell),
            Some(MenuAction::ExportSav) => self.export_sav(shell),
            Some(MenuAction::ShowFile) => self.locate_chosen(shell),
            Some(MenuAction::Delete) => self.ask_delete(shell),
            None => {}
        }
    }

    /// EXPORT button: for games supporting `.sav` export, open a compact format picker
    /// (`.saitotactic` or `.sav`); for other games, export `.saitotactic` directly.
    pub(super) fn open_export_menu(&mut self, shell: &mut Shell) {
        if self.chosen_build().is_none() {
            return shell.sound.play(Cue::Refused);
        }
        if !self.supports_sav_export() {
            return self.export_tactic(shell);
        }
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        let words = vec![view.get_export_tactic_word().to_string(), view.get_export_sav_word().to_string()];
        shell.pick_menu("export-menu", 0, &Key::new("export", 0), words, None);
    }

    /// Handle a choice from `open_export_menu`.
    pub(super) fn export_menu_chosen(&mut self, shell: &mut Shell, choice: i32) {
        match choice {
            0 => self.export_tactic(shell),
            1 => self.export_sav(shell),
            _ => {}
        }
    }

    /// Export the chosen build as a `.saitotactic` file (`S-173`).
    pub(super) fn export_tactic(&mut self, shell: &mut Shell) {
        let (Some(kit), Some((_, build))) = (builds::kit(shell), self.chosen_build()) else {
            return shell.sound.play(Cue::Refused);
        };
        let build = build.clone();
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        let kind = view.get_tactic_files().to_string();
        let file_name = format!("{}.{}", builds::export::file_stem(&build.name), store::EXTENSION);
        let Some(path) = shell.choose_save(&kind, &[store::EXTENSION], &file_name) else { return };
        let text = builds::export::export_tactic(&kit, &build);
        match saito_files::write(&path, text) {
            Ok(()) => {
                shell.saved(&path);
                shell.sound.play(Cue::Pick);
                self.problem = None;
                self.notice = view.invoke_exported_notice(file_name.into()).into();
                self.show(shell);
            }
            Err(why) => {
                crate::errors::log(&format!("exporting tactic {}", path.display()), &why);
                shell.fail(UserError::Other);
            }
        }
    }

    /// Export the chosen build as a Japanese GBA `.sav` file after S-173 ruleset legality checks.
    pub(super) fn export_sav(&mut self, shell: &mut Shell) {
        let (Some(kit), Some((_, build))) = (builds::kit(shell), self.chosen_build()) else {
            return shell.sound.play(Cue::Refused);
        };
        let build = build.clone();
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        match builds::export::export_sav(&kit, &build) {
            Ok(bytes) => {
                let kind = view.get_sav_files().to_string();
                let file_name = format!("{}.sav", builds::export::file_stem(&build.name));
                let Some(path) = shell.choose_save(&kind, &["sav"], &file_name) else { return };
                match saito_files::write(&path, bytes) {
                    Ok(()) => {
                        shell.saved(&path);
                        shell.sound.play(Cue::Pick);
                        self.problem = None;
                        self.notice = view.invoke_exported_notice(file_name.into()).into();
                        self.show(shell);
                    }
                    Err(why) => {
                        crate::errors::log(&format!("exporting save {}", path.display()), &why);
                        shell.fail(UserError::Other);
                    }
                }
            }
            Err(builds::export::SavExportError::UnsupportedGame) => {
                shell.sound.play(Cue::Refused);
            }
            Err(builds::export::SavExportError::InvalidBuild(problems)) => {
                shell.sound.play(Cue::Refused);
                let reason = builds::words::summary(shell, &kit, &problems).unwrap_or_default();
                let message: String = view.invoke_sav_export_refused_invalid(reason.into()).into();
                shell.ask(Dialog {
                    tag: EXPORT_REFUSED,
                    title: view.get_sav_export_refused_title().into(),
                    message,
                    buttons: vec![DialogButton { text: view.get_ok_word(), kind: ButtonKind::Main, danger: false }],
                    focus: 0,
                    cancel: 0,
                });
            }
            Err(builds::export::SavExportError::RulesetRejected { allowed, reasons }) => {
                shell.sound.play(Cue::Refused);
                let graphics = kit.ready.graphics(shell.i18n.code);
                let names = Names::of(kit.content(), &graphics);
                let allowed_names: Vec<String> = allowed
                    .iter()
                    .map(|id| crate::rulesets::shown_name(&names, &saito_match::ruleset::Name::Preset(id.clone())))
                    .collect();
                let allowed_list = shell.i18n.list(&allowed_names);
                let reason = builds::words::summary(shell, &kit, &reasons).unwrap_or_default();
                let message: String = view.invoke_sav_export_refused_rulesets(allowed_list.into(), reason.into()).into();
                shell.ask(Dialog {
                    tag: EXPORT_REFUSED,
                    title: view.get_sav_export_refused_title().into(),
                    message,
                    buttons: vec![DialogButton { text: view.get_ok_word(), kind: ButtonKind::Main, danger: false }],
                    focus: 0,
                    cancel: 0,
                });
            }
            Err(builds::export::SavExportError::Failed(why)) => {
                crate::errors::log(&format!("exporting {} build as .sav", kit.game), &why);
                shell.fail(UserError::Other);
            }
        }
    }

    /// The names the game's local builds have (external builds live in their own read-only folder).
    fn local_taken(&self) -> Vec<String> {
        self.builds.iter().filter(|b| !b.is_external()).map(|b| b.listed.name.clone()).collect()
    }

    /// The names the game's builds have.
    fn taken(&self) -> Vec<String> {
        self.builds.iter().map(|b| b.listed.name.clone()).collect()
    }

    /// The game's versions, for a new build: each by its tag, and what a version sets in the game's words.
    pub(super) fn show_versions(&self, shell: &Shell, kit: &Kit) {
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        let graphics = kit.ready.graphics(shell.i18n.code);
        let names = Names::of(kit.content(), &graphics);
        view.set_versions(ModelRc::new(VecModel::from(kit.version_tags(&names))));
        view.set_version_sets(names.text(saito_match::build::TEXT_TABLE, "versions").unwrap_or_default().into());
    }

    pub(super) fn show_dialog(&self, shell: &Shell) {
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        match &self.naming {
            Some(Naming { name, version }) => {
                view.set_dialog_name(name.as_str().into());
                view.set_dialog_version(*version as i32);
                view.set_dialog(BuildDialog::NewBuild);
            }
            None => view.set_dialog(BuildDialog::None),
        }
    }

    pub(super) fn close_dialog(&mut self, shell: &mut Shell) {
        if self.naming.take().is_some() {
            shell.nav.close("name.");
        }
        self.show_dialog(shell);
    }

    /// Open the dialog for a name, `naming`. On desktop its field starts ready to type in; on mobile / handheld
    /// the dialog opens without entering edit mode so the soft keyboard doesn't pop up over the version picker
    /// and import buttons.
    fn open_dialog(&mut self, shell: &mut Shell, naming: Naming) {
        self.naming = Some(naming);
        self.show_dialog(shell);
        let key = Key::new("name.name", 0);
        if shell.scale.handheld() || shell.ui().global::<saito_ui::Theme>().get_phone_app() {
            shell.nav.open("name.", key);
        } else {
            shell.nav.open_editing("name.", key);
        }
    }

    /// NEW BUILD: a name not taken, and the game's first version.
    pub(super) fn ask_new(&mut self, shell: &mut Shell) {
        let name = store::new_name(&shell.ui().global::<PlayView>().get_new_name(), &self.taken());
        self.open_dialog(shell, Naming { name, version: 0 });
    }

    /// The new build's version stepped by `by`, around.
    pub(super) fn step_version(&mut self, shell: &Shell, by: i32) {
        let count = builds::kit(shell).map_or(1, |kit| kit.builds.groups.len().max(1)) as i32;
        if let Some(Naming { version, .. }) = &mut self.naming {
            *version = (*version as i32 + by).rem_euclid(count) as usize;
            self.show_dialog(shell);
        }
    }

    /// The new build's version chosen outright (a click on one).
    pub(super) fn choose_version(&mut self, shell: &Shell, choice: usize) {
        if let Some(Naming { version, .. }) = &mut self.naming {
            *version = choice;
            self.show_dialog(shell);
        }
    }

    /// The name typed: as a build's file can be named, its end trimmed once it is left.
    pub(super) fn edit_name(&mut self, shell: &Shell, text: &str, done: bool) {
        if let Some(Naming { name, .. }) = &mut self.naming {
            *name = store::clean_name(text);
            if done {
                *name = name.trim_end().to_string();
            }
            self.show_dialog(shell);
        }
    }

    /// The name dialog's main button: the build made. (With no name the dialog stays.)
    pub(super) fn confirm(&mut self, shell: &mut Shell) {
        let Some(kit) = builds::kit(shell) else { return };
        let Some(Naming { name, version }) = self.naming.clone() else { return };
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        if crate::moderation::is_locally_blocked(trimmed) {
            shell.fail(UserError::NameNotAllowed);
            return;
        }
        let default_name = store::new_name(&shell.ui().global::<PlayView>().get_new_name(), &self.taken());
        if trimmed == default_name {
            self.naming = None;
            shell.nav.close("name.");
            self.show_dialog(shell);
            self.create(shell, &kit, trimmed, version);
            return;
        }
        let Some(base) = crate::replays::feed::server_http_base(&shell.settings.signaling_server) else {
            shell.fail(UserError::ServerUnreachable);
            return;
        };
        let candidate = trimmed.to_string();
        let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
        let slot_bg = slot.clone();
        let candidate_bg = candidate.clone();
        self.pending_create = Some((candidate, version, slot));
        let _ = slint::spawn_local(async move {
            let outcome = crate::moderation::check_text_online(&base, &candidate_bg, "build").await;
            *slot_bg.borrow_mut() = Some(outcome);
        });
    }

    /// Show the game's builds read anew, the one named `name` chosen (and remembered); the cursor on it, or with
    /// none on NEW BUILD.
    fn reload(&mut self, shell: &mut Shell, name: Option<String>) {
        if let (Some(game), Some(name)) = (self.builds_of.clone(), name) {
            shell.settings.remembered.insert(remembered_build(&game), name);
            shell.save_settings();
            // Ensure a newly created, duplicated, or imported build isn't hidden by an old search filter.
            self.build_search.clear();
            self.build_search_open = false;
        }
        // (No build is chosen until they are read: then the one remembered is.)
        self.chosen = usize::MAX;
        self.show(shell);
        match (self.builds.is_empty(), shell.scale.phone) {
            (true, _) => shell.nav.focus("new", 0),
            (false, true) => shell.nav.focus("build", 0),
            (false, false) => {
                if let Some(row) = self.visible_chosen() {
                    shell.nav.focus("builds", row as i32);
                } else if !self.visible_builds.is_empty() {
                    shell.nav.focus("builds", 0);
                } else if self.build_search_open {
                    shell.nav.focus("search", 0);
                } else {
                    shell.nav.focus("new", 0);
                }
            }
        }
    }

    /// Keep `build` as a new file, and choose it. Whether it was kept.
    fn add(&mut self, shell: &mut Shell, kit: &Kit, build: &Build) -> bool {
        match keep(kit, build) {
            Ok(()) => {
                self.reload(shell, Some(build.name.clone()));
                true
            }
            Err(error) => {
                shell.fail(error);
                false
            }
        }
    }

    /// A new build from the game's `version`th group (its version's forms), named `name`, made for the game's default
    /// preset ([`made_for_new`]), opened in Builds' editor (the user: "after creating a new build, it
    /// should go directly into the editor"), whose Back comes back here with it chosen.
    pub(super) fn create(&mut self, shell: &mut Shell, kit: &Kit, name: &str, version: usize) {
        let group = if kit.builds.groups.is_empty() {
            ""
        } else {
            let Some(version) = kit.builds.groups.get(version) else { return };
            version.id.as_str()
        };
        self.notice.clear();
        match kit.builds.new_build(kit.content(), group) {
            Ok(side) => {
                if self.add(shell, kit, &Build::new(kit.content(), name, side).made_for(made_for_new(kit))) {
                    self.edit_chosen(shell);
                }
            }
            Err(why) => {
                crate::errors::log("making a new build", &why);
                shell.fail(UserError::Other);
            }
        }
    }

    /// The NEW BUILD dialog's FROM A SAVE FILE…: save or tactic files chosen in the system's dialog, one or more,
    /// a build of each.
    pub(super) fn import_chosen_files(&mut self, shell: &mut Shell) {
        let kind = shell.ui().global::<PlayView>().get_save_files().to_string();
        // (Heard as `Screen::chosen`.)
        let mut extensions = external::SAVE_EXTENSIONS.to_vec();
        extensions.push(store::EXTENSION);
        shell.choose_files(&kind, &extensions, SAVE_FILES);
    }

    /// Open the system folder picker to mount (desktop) or recursively import (phone/web) an external saves folder.
    pub(super) fn pick_saves_folder(&mut self, shell: &mut Shell) {
        shell.choose_folder(&external::FOLDER_WANTED, SAVE_FOLDER);
    }

    /// Handle a folder chosen via the system folder picker or dropped onto Play (`S-161`).
    /// On desktop, remembers the path and live-scans it recursively; on sandboxed phone/web platforms,
    /// recursively imports all matching saves and `.saitotactic` builds for the active game into local storage.
    pub(super) fn saves_folder_chosen(&mut self, shell: &mut Shell, folder: PathBuf) {
        if saito_dialogs::FOLDERS_READ_AGAIN {
            shell.settings.saves_folder = Some(folder);
            shell.save_settings();
            external::clear_cache();
            self.notice.clear();
            self.problem = None;
            self.sheet_of = None;
            self.reload(shell, None);
            return;
        }
        let Some(kit) = builds::kit(shell) else { return };
        let candidates = external::collect_candidates(&folder);
        let mut taken = self.local_taken();
        let mut made = None;
        for candidate in &candidates {
            if let Ok((build, notice)) = self.build_of_file(shell, &kit, &candidate.path, &taken, true)
                && keep(&kit, &build).is_ok()
            {
                taken.push(build.name.clone());
                self.notice = notice;
                made = Some(build.name);
            }
        }
        if made.is_some() {
            self.reload(shell, made);
        } else {
            shell.fail(UserError::WrongGameSave { game: Shell::game_name(&kit.game) });
        }
    }

    /// Force a fresh recursive scan of the mounted external saves folder.
    pub(super) fn refresh_saves_folder(&mut self, shell: &mut Shell) {
        external::clear_cache();
        self.sheet_of = None;
        self.show(shell);
        shell.sound.play(Cue::Pick);
    }

    /// Ask before unmounting the external saves folder (Cancel focused).
    pub(super) fn ask_clear_saves_folder(&mut self, shell: &mut Shell) {
        let Some(dir) = shell.settings.saves_folder.as_deref() else { return };
        let name = external::folder_display_name(dir);
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        let button = |text: slint::SharedString, danger: bool| DialogButton { text, kind: ButtonKind::Ghost, danger };
        shell.ask(Dialog {
            tag: CLEAR_FOLDER,
            title: view.invoke_clear_folder_title(name.into()).into(),
            message: view.get_clear_folder_body().into(),
            buttons: vec![button(view.get_cancel_word(), false), button(view.get_remove_word(), true)],
            focus: 0,
            cancel: 0,
        });
    }

    /// Unmount the external saves folder (never deletes any files on disk).
    pub(super) fn clear_saves_folder(&mut self, shell: &mut Shell) {
        if shell.settings.saves_folder.take().is_some() {
            shell.save_settings();
            external::clear_cache();
            self.notice.clear();
            self.sheet_of = None;
            self.reload(shell, None);
        }
    }

    /// Sync the mounted external folder bar and external-build selection state to `PlayView`.
    pub(super) fn show_saves_folder(&self, shell: &Shell) {
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        if saito_dialogs::FOLDERS_READ_AGAIN
            && let Some(dir) = shell.settings.saves_folder.as_deref()
        {
            view.set_saves_folder(external::folder_display_name(dir).into());
            view.set_saves_folder_path(dir.display().to_string().into());
            let ext_count = self.builds.iter().filter(|b| b.is_external()).count() as i32;
            view.set_saves_folder_count(ext_count);
        } else {
            view.set_saves_folder(Default::default());
            view.set_saves_folder_path(Default::default());
            view.set_saves_folder_count(0);
        }
        view.set_chosen_external(self.build().is_some_and(|b| b.is_external()));
    }

    /// A build of each save or tactic at `paths`, named for its file; the last one made is chosen. A file that makes
    /// none (another game's, or one that doesn't read) doesn't stop the others: the first such is said once they are
    /// made.
    pub(super) fn import(&mut self, shell: &mut Shell, paths: &[PathBuf]) {
        let Some(kit) = builds::kit(shell) else { return };
        let mut taken = self.local_taken();
        let (mut made, mut refused) = (None, None);
        for path in paths {
            match self.build_of_file(shell, &kit, path, &taken, false).and_then(|(build, notice)| keep(&kit, &build).map(|()| (build, notice))) {
                Ok((build, notice)) => {
                    taken.push(build.name.clone());
                    // (What the chosen build's save was put on: the last made's.)
                    self.notice = notice;
                    made = Some(build.name);
                }
                Err(error) => {
                    refused.get_or_insert(error);
                }
            }
        }
        if made.is_some() {
            self.reload(shell, made);
        }
        if let Some(error) = refused {
            shell.fail(error);
        }
    }

    /// A build of the save or `.saitotactic` at `path`, named for the file/title (none of `taken`), and what the save
    /// was put on where that changed what it held ("Imported as Dark MegaMan"; empty where nothing did).
    fn build_of_file(&self, shell: &Shell, kit: &Kit, path: &Path, taken: &[String], quiet: bool) -> Result<(Build, String), UserError> {
        if external::classify_path(path) == Some(Source::ExternalTactic) {
            let text = saito_files::read_to_string(path).map_err(|why| {
                if !quiet {
                    crate::errors::log(&format!("reading the tactic {}", path.display()), &why);
                }
                UserError::Other
            })?;
            let mut build = store::read(kit.content(), &kit.game, &text).map_err(|why| {
                if !quiet {
                    crate::errors::log(&format!("importing the tactic {}", path.display()), &why);
                }
                UserError::WrongGameSave { game: Shell::game_name(&kit.game) }
            })?;
            let name = store::new_name(store::clean_name(&build.name).trim_end(), taken);
            build.name = name;
            build.settle(kit.content(), &kit.builds, &crate::screens::builds::editor::navi_only_fields(kit.content()));
            return Ok((build, String::new()));
        }
        let file = saito_files::read(path).map_err(|why| {
            if !quiet {
                crate::errors::log(&format!("reading the save {}", path.display()), &why);
            }
            UserError::Other
        })?;
        let Some(compat) = kit.compat() else { return Err(UserError::Other) };
        let imported = match if quiet {
            import::side_of_save_quiet(compat, kit.content(), &kit.builds, &file)
        } else {
            import::side_of_save(compat, kit.content(), &kit.builds, &file)
        } {
            Ok(imported) => imported,
            Err(import::Refused::NotThisGames) => return Err(UserError::WrongGameSave { game: Shell::game_name(&kit.game) }),
            Err(import::Refused::Failed) => return Err(UserError::Other),
        };
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let name = store::new_name(store::clean_name(&stem).trim_end(), taken);
        let mut build = Build::new(kit.content(), &name, imported.side).made_for(made_for_new(kit));
        build.settle(kit.content(), &kit.builds, &crate::screens::builds::editor::navi_only_fields(kit.content()));
        let ui = shell.ui();
        let words = ui.global::<saito_ui::BuildWords>();
        let notice = if let Some(taken) = imported.taken.first() {
            let graphics = kit.ready.graphics(shell.i18n.code);
            let names = Names::of(kit.content(), &graphics);
            let preset = kit.builds.choice(&taken.choice).and_then(|c| c.preset(&taken.preset).map(|p| c.text_key(p)));
            let preset = preset.and_then(|key| names.text(saito_match::build::TEXT_TABLE, &key)).unwrap_or_else(|| taken.preset.clone());
            words.invoke_imported_as(preset.into(), names.navi(build.side.navi(kit.content())).into()).into()
        } else {
            let missing = build.side.folder(kit.content()).chips.iter().filter(|slot| slot.is_none()).count();
            if missing > 0 { words.invoke_imported_partial(missing as i32).into() } else { String::new() }
        };
        Ok((build, notice))
    }

    /// EDIT: open a local build in Builds' editor; for a read-only external build, copy it into local `.saitotactic`
    /// storage first (Copy-on-Edit) so the original external save is never modified.
    pub(super) fn edit_chosen(&mut self, shell: &mut Shell) {
        let Some((entry, build)) = self.build().and_then(|entry| Some((entry, entry.build.as_ref()?))) else {
            return shell.sound.play(Cue::Refused);
        };
        if entry.is_external() {
            return self.duplicate(shell);
        }
        // The list already owns the selected path. Re-sorting by name here can
        // open a different file if the directory changes during the transition.
        shell.edit_selection = Some(Box::new((entry.listed.clone(), build.clone())));
        self.notice.clear();
        crate::screens::builds::open(shell, ScreenId::Play, self.chosen);
    }

    /// Reveal the chosen external file in the OS file manager.
    pub(super) fn locate_chosen(&mut self, shell: &mut Shell) {
        let Some(entry) = self.build().filter(|b| b.is_external()) else {
            return shell.sound.play(Cue::Refused);
        };
        saito_dialogs::show_file(&entry.listed.path);
    }

    /// Action for the 4th overview button: DELETE for local builds, SHOW FILE for external read-only builds.
    pub(super) fn delete_or_locate(&mut self, shell: &mut Shell) {
        if self.build().is_some_and(|b| b.is_external()) {
            self.locate_chosen(shell);
        } else {
            self.ask_delete(shell);
        }
    }

    /// The menu's PRACTICE (the user: "also put practice in the dropdown menu"; the editor has it too): straight into
    /// a practice battle, the player's build the chosen one (`practice::open`), whose EXIT comes back here with it
    /// still chosen. One that can't be played: the reserved line says why, as HOST's does.
    pub(super) fn practice(&mut self, shell: &mut Shell) {
        match (self.side(shell, false), self.builds_of.clone(), self.build().map(|b| b.name().to_string())) {
            (Ok(_), Some(game), Some(name)) => {
                self.notice.clear();
                crate::screens::practice::open(shell, &game, &name, None);
            }
            (Err(problem), _, _) => {
                self.problem = Some(problem);
                self.refuse_or_show(shell);
            }
            _ => {}
        }
    }

    /// DUPLICATE: a copy of the chosen build, named for it, made for its ruleset, opened in Builds' editor (the
    /// user: "when duplicating a save it should enter the save editor for that save"), whose Back comes back here
    /// with the copy chosen.
    pub(super) fn duplicate(&mut self, shell: &mut Shell) {
        let (Some(kit), Some((_, build))) = (builds::kit(shell), self.chosen_build()) else { return };
        let copy = build.named(&store::new_name(&build.name, &self.local_taken()));
        self.notice.clear();
        if self.add(shell, &kit, &copy) {
            self.edit_chosen(shell);
        }
    }

    /// DELETE: asked once whether the chosen local build goes, Cancel focused. External files are never deleted.
    pub(super) fn ask_delete(&mut self, shell: &mut Shell) {
        let Some(entry) = self.build() else { return };
        if entry.is_external() {
            return shell.sound.play(Cue::Refused);
        }
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        let button = |text: slint::SharedString, danger: bool| DialogButton { text, kind: ButtonKind::Ghost, danger };
        shell.ask(Dialog {
            tag: DELETE,
            title: view.invoke_delete_title(entry.listed.name.as_str().into()).into(),
            message: view.get_delete_body().into(),
            buttons: vec![button(view.get_cancel_word(), false), button(view.get_delete_word(), true)],
            focus: 0,
            cancel: 0,
        });
    }

    /// The chosen build's file goes; the one after it is chosen, or the one before where it was the last.
    pub(super) fn delete(&mut self, shell: &mut Shell) {
        let Some(entry) = self.build() else { return };
        if let Err(why) = saito_files::remove_file(&entry.listed.path) {
            crate::errors::log(&format!("deleting the build {}", entry.listed.path.display()), &why);
            return shell.fail(UserError::Other);
        }
        let at = self.chosen;
        let next = self.builds.get(at + 1).or_else(|| at.checked_sub(1).and_then(|i| self.builds.get(i))).map(|b| b.name().to_string());
        self.notice.clear();
        self.reload(shell, next);
    }
}

#[cfg(test)]
mod tests {
    use super::{MenuAction, build_menu_actions, clean_search_query, filter_build_rows};

    /// S-113: New builds in EXE4, EXE5, and EXE6 always default to Masters (`preset:masters`), never inheriting
    /// whatever custom/fun ruleset was last selected on another build.
    #[test]
    fn default_ruleset_for_new_builds_is_masters_across_all_games() {
        for game in ["exe4", "exe5", "exe6"] {
            let r = saito_match::testing::rulesets(game);
            assert_eq!(r.first().name, saito_match::ruleset::Name::Preset("masters".into()), "{game}");
        }
    }

    #[test]
    fn phone_overflow_menu_omits_inline_actions_while_row_menu_keeps_all() {
        assert_eq!(
            build_menu_actions(true, true, false, crate::builds::export::supports_sav("exe1"), true),
            vec![MenuAction::ExportTactic, MenuAction::ExportSav, MenuAction::Delete]
        );
        assert_eq!(
            build_menu_actions(true, true, false, false, true),
            vec![MenuAction::ExportTactic, MenuAction::Delete]
        );
        assert_eq!(
            build_menu_actions(true, true, true, true, true),
            vec![MenuAction::ExportTactic, MenuAction::ExportSav, MenuAction::ShowFile]
        );
        assert_eq!(build_menu_actions(true, false, false, true, true), vec![MenuAction::Delete]);
        assert_eq!(
            build_menu_actions(true, true, false, true, false),
            vec![MenuAction::Practice, MenuAction::Duplicate, MenuAction::ExportTactic, MenuAction::ExportSav, MenuAction::Delete]
        );
    }

    #[test]
    fn build_search_filters_and_ranks_by_name_then_secondary() {
        let rows = [
            ("格雷加 · 溜冰斩", "洛克人 · 就绪", "EXE6 锦标赛", ""),
            ("Alpha Folder", "布鲁斯 · 就绪", "EXE6 无限制", "tournament/"),
            ("Tournament Gregar", "洛克人 · 就绪", "EXE6 锦标赛", ""),
        ];
        // Empty query returns all rows in original order.
        assert_eq!(filter_build_rows(rows.iter().copied(), "   ", true), vec![0, 1, 2]);
        // Direct name match ("Tournament Gregar") ranks ahead of subpath match ("tournament/").
        assert_eq!(filter_build_rows(rows.iter().copied(), "tournament", true), vec![2, 1]);
        // Pinyin fuzzy match works when fuzzy_multilang is enabled.
        assert_eq!(filter_build_rows(rows.iter().copied(), "glj", true), vec![0]);
        // When fuzzy_multilang is disabled, pinyin does not match, but direct secondary match still works.
        assert_eq!(filter_build_rows(rows.iter().copied(), "glj", false), Vec::<usize>::new());
        assert_eq!(filter_build_rows(rows.iter().copied(), "布鲁斯", false), vec![1]);
    }

    #[test]
    fn clean_search_query_strips_controls_and_caps_length() {
        assert_eq!(clean_search_query("abc\n\t123"), "abc123");
        let long = "a".repeat(crate::builds::search::MAX_QUERY_LEN + 20);
        assert_eq!(clean_search_query(&long).chars().count(), crate::builds::search::MAX_QUERY_LEN);
    }

    #[test]
    fn destructive_dialog_tags_are_distinct() {
        assert_ne!(super::DELETE, super::CLEAR_FOLDER);
        assert_ne!(super::DELETE, super::EXPORT_REFUSED);
        assert_ne!(super::CLEAR_FOLDER, super::EXPORT_REFUSED);
    }
}
