//! Desktop GP tool. It has no playable game entry, battle or active build.
use crate::games::EXEGP;
use crate::screens::ScreenId;
use crate::shell::{Dialog, Shell, button};
use i_slint_backend_winit::WinitWindowAccessor;
use saito_gp_editor::{DeckWindow, Source};
use saito_ui::{ButtonKind, Errors};
use slint::ComponentHandle;
use std::path::PathBuf;

pub const CHOOSE: &str = "gp.choose-image";

#[derive(Default)]
pub struct Host {
    window: Option<DeckWindow>,
    generation: u64,
}

fn at_entry(shell: &Shell) -> bool {
    shell.screen() == ScreenId::Menu
        && shell.gp_section()
        && shell.dialog.is_none()
        && shell.battle.is_none()
        && !shell.loading_battle()
        && !shell.manual_update
        && !shell.ui().global::<saito_ui::SettingsView>().get_migration_busy()
        && !shell.ui().global::<saito_ui::Shell>().get_loading()
}

fn prompt(shell: &mut Shell, invalid: bool) {
    let ui = shell.ui();
    let words = ui.global::<Errors>();
    let message = if invalid { words.invoke_gp_invalid() } else { words.invoke_gp_image() };
    shell.open_dialog(
        Dialog {
            tag: CHOOSE,
            title: ui.global::<saito_ui::Shell>().get_gp_label().into(),
            message: message.into(),
            buttons: vec![button(&words.invoke_gp_choose(), ButtonKind::Main), button(&words.invoke_gp_cancel(), ButtonKind::Normal)],
            focus: 0,
            cancel: 1,
        },
        None,
        invalid,
    );
}

fn fit_to_monitor(editor: &DeckWindow) {
    let window = editor.window();
    let size = window.with_winit_window(|w| w.current_monitor().map(|m| m.size().to_logical::<u32>(w.scale_factor())));
    if let Some(Some(size)) = size
        && (size.width < 1360 || size.height < 880)
    {
        window.set_size(slint::LogicalSize::new((size.width as f32 - 40.).clamp(940., 1320.), (size.height as f32 - 80.).clamp(530., 800.)));
    }
}

fn raise(editor: &DeckWindow) {
    editor.window().set_minimized(false);
    editor.window().with_winit_window(|w| w.focus_window());
}

impl Shell {
    /// Restarting the process bypasses Slint's close handlers. Refuse the
    /// action before it starts and keep the update prompt available for retry.
    pub fn gp_blocks_restart(&mut self) -> bool {
        if self.gp.window.is_none() {
            self.gp_cancel_open();
            return false;
        }
        if self.dialog.is_none() {
            let ui = self.ui();
            let words = ui.global::<Errors>();
            self.open_dialog(
                Dialog {
                    tag: "",
                    title: ui.global::<saito_ui::Shell>().get_gp_label().into(),
                    message: words.invoke_gp_close_first().into(),
                    buttons: vec![button(&words.invoke_ok(), ButtonKind::Main)],
                    focus: 0,
                    cancel: 0,
                },
                None,
                true,
            );
        }
        true
    }

    pub fn gp_focused(&self) -> bool {
        self.gp.window.as_ref().is_some_and(|editor| editor.window().with_winit_window(|w| w.has_focus()).unwrap_or(false))
    }

    pub fn gp_intercept_quit(&self) -> bool {
        let Some(editor) = &self.gp.window else { return false };
        raise(editor);
        editor.request_quit();
        true
    }

    pub fn gp_cancel_open(&mut self) {
        self.gp.generation += 1;
        self.ui().global::<saito_ui::Shell>().set_gp_opening(false);
    }

    pub fn gp_activate(&mut self) {
        if !at_entry(self) {
            return;
        }
        if let Some(editor) = &self.gp.window {
            raise(editor);
        } else if let Some(path) = self.games.extra_gba_file(EXEGP) {
            self.gp_load(path.to_owned(), false);
        } else {
            prompt(self, self.settings.extra_gba_roms.contains_key(EXEGP.code) || std::env::var_os(EXEGP.env).is_some());
        }
    }

    pub fn gp_chosen(&mut self, paths: &[PathBuf]) {
        if !at_entry(self) || self.gp.window.is_some() {
            return;
        }
        match paths {
            [] => {}
            [path] => self.gp_load(path.clone(), true),
            _ => prompt(self, true),
        }
    }

    fn gp_load(&mut self, path: PathBuf, picked: bool) {
        let ui = self.ui();
        let view = ui.global::<saito_ui::Shell>();
        if view.get_gp_opening() {
            return;
        }
        self.gp.generation += 1;
        let generation = self.gp.generation;
        view.set_gp_opening(true);
        let started = saito_threads::spawn("GP deck image", move || {
            let loaded = load(&path, picked);
            let _ = slint::invoke_from_event_loop(move || {
                crate::with_app(move |app| {
                    if app.shell.gp.generation != generation {
                        return;
                    }
                    let shell = &mut app.shell;
                    shell.ui().global::<saito_ui::Shell>().set_gp_opening(false);
                    if !at_entry(shell) || (!picked && shell.games.extra_gba_file(EXEGP) != Some(path.as_path())) {
                        return;
                    }
                    let (source, bank) = match loaded {
                        Ok(loaded) => loaded,
                        Err(why) => {
                            crate::errors::log("reading GP image", &why);
                            return prompt(shell, true);
                        }
                    };
                    match source.open(closed) {
                        Ok(window) => {
                            fit_to_monitor(&window);
                            shell.gp.window = Some(window);
                            if let Some(bank) = bank {
                                shell.games.install_extra_gba(EXEGP, path.clone(), bank);
                                crate::screens::settings::remember_extra_gba(shell, EXEGP, path);
                            }
                        }
                        Err(why) => {
                            crate::errors::log("opening GP editor", &why);
                            shell.fail(crate::errors::UserError::Other);
                        }
                    }
                });
            });
        });
        if let Err(why) = started {
            view.set_gp_opening(false);
            crate::errors::log("starting GP image reader", &why);
            self.fail(crate::errors::UserError::Other);
        }
    }
}

fn load(path: &std::path::Path, picked: bool) -> Result<(Source, Option<saito_audio::m4a::SoundBank>), String> {
    let source = Source::read(EXEGP.read_checked(path)?)?;
    // Already configured images have their own music load in Games.
    let bank = if picked {
        let input = saito_extract::RomSource::Files(vec![path.to_owned()]);
        Some(saito_extract::extract_extra_bgm_bank(&input, EXEGP.game).ok_or("invalid GBA sound bank")?)
    } else {
        None
    };
    Ok((source, bank))
}

// Release the editor after Slint returns from its close handler, outside
// the host's mutable borrow in Ask::Quit and the window manager callback.
fn closed(quit_host: bool) {
    let _ = slint::invoke_from_event_loop(move || {
        crate::with_app(|app| {
            app.shell.gp.window = None;
            if quit_host {
                let _ = slint::quit_event_loop();
            } else {
                if at_entry(&app.shell) {
                    app.shell.nav.focus("play", 0);
                }
                app.shell.ui().window().with_winit_window(|w| w.focus_window());
            }
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_alone_cannot_replace_the_configured_image() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("incomplete.gba");
        let mut data = vec![0; 8 * 1024 * 1024];
        for code in [b"A89J", b"A89E"] {
            data[0xac..0xb0].copy_from_slice(code);
            std::fs::write(&path, &data).unwrap();
            assert!(load(&path, true).is_err());
            assert!(load(&path, false).is_err());
        }
    }

    #[test]
    #[ignore = "requires SAITO_EXEGP_ROM"]
    fn picked_and_configured_images_load_without_a_playable_game() {
        let path = PathBuf::from(std::env::var_os(EXEGP.env).unwrap());
        assert!(load(&path, true).unwrap().1.is_some());
        assert!(load(&path, false).unwrap().1.is_none());
    }
}
