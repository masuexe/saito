//! Builds (docs/design/app-ui.md §6): a build's editor. The builds themselves (+ NEW BUILD and its FROM A SAVE
//! FILE…, the chosen one's overview, its menu of DUPLICATE, RENAME and DELETE) are Play's
//! (`crate::screens::play`); Play's EDIT and Practice's open a build here.
//!
//! **The editor** (`editor`): the header's name, the tab bar with the ruleset's select, and the tab shown, which
//! says the build's problems where they are (docs/design/app-ui.md §2.66). Each tab is a module here and a file in
//! the UI's `screens/builds/`: [`navi`], [`folder`], [`navicust`], [`patch_cards`], [`auto_battle`] and [`party`].
//!
//! **Opened by another screen** ([`open`]: Play's EDIT and Practice's): Back goes straight back to that screen,
//! the build kept, and the header says where (‹ PLAY or ‹ PRACTICE). Opened from Play, the tab bar ends in PRACTICE,
//! straight into a practice battle with the build, whose EXIT comes back here.

use crate::builds::store;
use crate::builds::{self};
use crate::input::{Action, KeyPress};
use crate::screens::{Screen, ScreenId, opened_by};
use crate::shell::Shell;
use crate::sound::Cue;
use editor::Editor;
use saito_ui::BuildsView;
use slint::ComponentHandle;

pub mod auto_battle;
pub mod editor;
pub mod folder;
pub mod naming;
pub mod navi;
pub mod navicust;
pub mod pa_recipes;
pub mod party;
pub mod viruses;
pub mod patch_cards;

#[derive(Default)]
pub struct Builds {
    editor: Option<Editor>,
    /// The screen that opened the editor ([`open`]), which Back goes back to.
    back_to: Option<ScreenId>,
    /// The tab the editor opens on next ([`open_on_tab`]), else the first.
    on_tab: Option<usize>,
}

/// Show the build at `at` of the selected game's builds (`store::list`'s order, which every list of them has) in
/// the editor for screen `from`, Back going straight back to it. The screen `from` is shown again as ever
/// (`Screen::show`): it reads the builds as they were left.
pub fn open(shell: &mut Shell, from: ScreenId, at: usize) {
    shell.go(ScreenId::Builds);
    shell.tell(ScreenId::Builds, &crate::screens::opened_tag(from), at);
}

/// The tag [`open_on_tab`] says the tab by, before the build ([`Screen::answered`]).
const ON_TAB: &str = "builds.on-tab";

/// [`open`], the editor on tab `tab` (its place in the bar) in place of the first, where the build can have it: back
/// from Practice, the tab its PRACTICE was pressed on.
pub fn open_on_tab(shell: &mut Shell, from: ScreenId, at: usize, tab: usize) {
    shell.go(ScreenId::Builds);
    shell.tell(ScreenId::Builds, ON_TAB, tab);
    shell.tell(ScreenId::Builds, &crate::screens::opened_tag(from), at);
}

impl Builds {
    /// The screen `from` opened this one ([`open`]) on the build at `at`: it is read and opened in the editor.
    /// One that isn't there or doesn't read as one (its file changed meanwhile) is refused, and the screen goes
    /// straight back.
    fn opened(&mut self, shell: &mut Shell, from: ScreenId, at: usize) {
        self.back_to = Some(from);
        let selected = shell.edit_selection.take();
        let opened = builds::kit(shell).and_then(|kit| {
            if let Some(selected) = selected {
                let (listed, cached) = *selected;
                let build = store::reopen(kit.content(), &kit.game, &listed, cached)
                    .map_err(|why| crate::errors::log("opening the selected build", &why)).ok()?;
                return Some(Editor::open(shell, kit, listed.path, build));
            }
            let listed = store::list(&kit.game).into_iter().nth(at)?;
            let build = store::read(kit.content(), &kit.game, &listed.text).map_err(|why| crate::errors::log(&format!("reading the build {}", listed.path.display()), &why)).ok()?;
            Some(Editor::open(shell, kit, listed.path, build))
        });
        let on_tab = self.on_tab.take();
        match opened {
            Some(mut editor) => {
                if let Some(tab) = on_tab {
                    editor.start_on(tab);
                }
                self.editor = Some(editor);
                self.show(shell);
            }
            None => {
                shell.sound.play(Cue::Refused);
                shell.go(from);
            }
        }
    }
}

impl Builds {
    /// PRACTICE (at the tab bar's end; a phone's on the Navi tab; none where Practice opened the editor): straight into a practice battle with the
    /// build, as it is kept once the editor is left (`practice::open`), whose EXIT comes back here on it. A build
    /// that can't be played under its ruleset is refused where it is, why in a dialog.
    fn practice(&mut self, shell: &mut Shell) {
        let Some(editor) = &mut self.editor else { return };
        if self.back_to == Some(ScreenId::Practice) {
            return;
        }
        if editor.defer_exit(editor::PendingExit::Practice) {
            return;
        }
        let draft = &editor.draft;
        if !draft.checked.problems.is_empty() {
            let reason = builds::words::summary(shell, &draft.kit, &draft.checked.problems).filter(|r| !r.is_empty());
            shell.sound.play(Cue::Refused);
            return shell.fail(crate::errors::UserError::BuildUnusable { reason });
        }
        let (game, name) = (draft.kit.game.clone(), draft.build.name.clone());
        let tab = editor.tab_at();
        shell.sound.play(Cue::Pick);
        crate::screens::practice::open(shell, &game, &name, Some(tab));
    }
}

impl Screen for Builds {
    fn main(&self) -> &'static str {
        "tab"
    }

    fn show(&mut self, shell: &mut Shell) {
        let to_practice = self.back_to == Some(ScreenId::Practice);
        shell.ui().global::<BuildsView>().set_to_practice(to_practice);
        shell.ui().global::<saito_ui::NaviView>().set_practice(!to_practice);
        // (The editor's build is its game's: the game can't change under it.)
        if let Some(editor) = &mut self.editor {
            editor.show(shell);
        }
    }

    fn hide(&mut self, shell: &mut Shell) {
        if let Some(mut editor) = self.editor.take() {
            editor.close(shell);
        }
        self.back_to = None;
        shell.ui().global::<BuildsView>().set_to_practice(false);
    }

    fn activate(&mut self, shell: &mut Shell, id: &str, index: i32) {
        if id == "practice" {
            return self.practice(shell);
        }
        if let Some(editor) = &mut self.editor {
            editor.activate(shell, id, index);
        }
    }

    fn step(&mut self, shell: &mut Shell, id: &str, index: i32, by: i32) {
        if let Some(editor) = &mut self.editor {
            editor.step(shell, id, index, by);
        }
    }

    fn choose(&mut self, shell: &mut Shell, id: &str, index: i32, choice: i32) {
        if let Some(editor) = &mut self.editor {
            editor.choose(shell, id, index, choice);
        }
    }

    fn edit(&mut self, shell: &mut Shell, id: &str, index: i32, text: &str, done: bool) {
        if let Some(editor) = &mut self.editor {
            editor.edit(shell, id, index, text, done);
        }
    }

    fn focused(&mut self, shell: &mut Shell, id: &str, index: i32) {
        if let Some(editor) = &mut self.editor {
            editor.focused(shell, id, index);
        }
    }

    fn hovered(&mut self, shell: &mut Shell, id: &str, index: i32, on: bool) {
        if let Some(editor) = &mut self.editor {
            editor.hovered(shell, id, index, on);
        }
    }

    /// (The tab's: the NaviCust's Left and Right on a row choose its color.)
    fn route(&mut self, shell: &mut Shell, action: Action) -> bool {
        self.editor.as_mut().is_some_and(|editor| editor.route(shell, action))
    }

    fn key(&mut self, shell: &mut Shell, key: &KeyPress) -> bool {
        self.editor.as_mut().is_some_and(|editor| editor.key(shell, key))
    }

    fn shortcut(&mut self, shell: &mut Shell, key: &KeyPress) -> bool {
        self.editor.as_mut().is_some_and(|editor| editor.shortcut(shell, key))
    }

    fn button(&mut self, shell: &mut Shell, button: saito_gamepad::Button) -> bool {
        self.editor.as_mut().is_some_and(|editor| editor.button(shell, button))
    }

    /// The shoulders change the tab.
    fn action(&mut self, shell: &mut Shell, action: Action) -> bool {
        self.editor.as_mut().is_some_and(|editor| editor.action(shell, action))
    }

    /// Back within the tab (out of its library, a piece put away), else straight back to the screen that opened
    /// the editor: leaving this one closes it, the build kept. If an online rename check is still in flight, wait
    /// for it to settle before leaving so the rename isn't dropped.
    fn back(&mut self, shell: &mut Shell) -> bool {
        if self.editor.as_mut().is_some_and(|editor| editor.back(shell)) {
            return true;
        }
        if self.editor.as_mut().is_some_and(|editor| editor.defer_exit(editor::PendingExit::Back)) {
            return true;
        }
        shell.go(self.back_to.unwrap_or(ScreenId::Play));
        true
    }

    fn answered(&mut self, shell: &mut Shell, tag: &str, choice: usize) {
        if tag == ON_TAB {
            self.on_tab = Some(choice);
            return;
        }
        if let Some(from) = opened_by(tag) {
            return self.opened(shell, from, choice);
        }
        if let Some(editor) = &mut self.editor {
            editor.answered(shell, tag, choice);
        }
    }

    fn frame(&mut self, shell: &mut Shell, _now: web_time::Instant, _shown: bool) {
        let exit = self.editor.as_mut().and_then(|editor| editor.frame(shell));
        match exit {
            Some(editor::PendingExit::Back) => shell.go(self.back_to.unwrap_or(ScreenId::Play)),
            Some(editor::PendingExit::Practice) => self.practice(shell),
            None => {}
        }
    }
}
