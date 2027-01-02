//! In-window Battle Chip GP (EXEGP) host: manages the cached ROM runtime (`GpRuntime`)
//! and ROM picker dialog without popping out a separate window.
//!
//! Note: the standalone preview crate (`crates/saito-gp-editor`) is intentionally preserved
//! untouched in the workspace as a standalone reference/tool.

use crate::games::EXEGP;
use crate::gp_runtime::GpRuntime;
use crate::screens::ScreenId;
use crate::shell::{Dialog, Shell, button};
use saito_ui::{ButtonKind, Errors};
use slint::ComponentHandle;
use std::path::PathBuf;

pub const CHOOSE: &str = "gp.choose-image";

#[derive(Default)]
pub struct Host {
    runtime: Option<GpRuntime>,
    generation: u64,
    loading: bool,
    enter_after_load: Option<ScreenId>,
    pending_prompt_target: Option<ScreenId>,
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
            buttons: vec![
                button(&words.invoke_gp_choose(), ButtonKind::Main),
                button(&words.invoke_gp_cancel(), ButtonKind::Normal),
            ],
            focus: 0,
            cancel: 1,
        },
        None,
        invalid,
    );
}

impl Shell {
    /// No separate pop-out window blocks restarts anymore.
    pub fn gp_blocks_restart(&mut self) -> bool {
        self.gp_cancel_open();
        false
    }

    pub fn gp_focused(&self) -> bool {
        false
    }

    pub fn gp_intercept_quit(&self) -> bool {
        false
    }

    pub fn gp_cancel_open(&mut self) {
        self.gp.enter_after_load = None;
        self.gp.pending_prompt_target = None;
        self.ui().global::<saito_ui::Shell>().set_gp_opening(false);
    }

    /// Borrow the loaded in-window GP runtime (invalidated automatically if the configured ROM changes).
    pub fn gp_runtime_mut(&mut self) -> Option<&mut GpRuntime> {
        let configured = self.games.extra_gba_file(EXEGP);
        if let Some(rt) = &self.gp.runtime
            && configured.is_none_or(|p| p != rt.path.as_path())
        {
            self.gp.runtime = None;
        }
        self.gp.runtime.as_mut()
    }

    /// Sync the cached GP runtime's optional `vol1.dat` HD card art index when the archive path changes.
    pub fn gp_sync_hd_art(&mut self) {
        let vol1 = self.games.vol1_dat();
        if let Some(rt) = self.gp_runtime_mut() {
            rt.sync_hd_art(vol1.as_deref());
        }
    }

    /// Force-reload the cached GP runtime's `vol1.dat` HD card art index (e.g. after in-place re-import).
    pub fn gp_reload_hd_art(&mut self) {
        let vol1 = self.games.vol1_dat();
        if let Some(rt) = self.gp_runtime_mut() {
            rt.reload_hd_art(vol1.as_deref());
        }
    }

    pub fn gp_loading(&self) -> bool {
        self.gp.loading
    }

    /// Kick off an asynchronous silent load of `GpRuntime` for the main menu live demo reel
    /// whenever an EXEGP ROM is configured.
    pub fn gp_ensure_runtime(&mut self) {
        if self.gp_runtime_mut().is_some() || self.gp.loading {
            return;
        }
        let Some(path) = self.games.extra_gba_file(EXEGP).map(PathBuf::from) else {
            return;
        };
        self.gp_load(path, false, None);
    }

    /// Activate "Play" (`对战`) on the main menu while `EXEGP` is selected.
    pub fn gp_activate(&mut self) {
        self.gp_activate_screen(ScreenId::Gp);
    }

    /// Enter `target` (`ScreenId::Gp` or `ScreenId::Replays`) on the main menu while `EXEGP` is selected,
    /// loading the GP ROM runtime first or prompting the player to pick a GP ROM if not configured.
    pub fn gp_activate_screen(&mut self, target: ScreenId) {
        if !at_entry(self) {
            return;
        }
        if self.gp_runtime_mut().is_some() {
            self.go(target);
        } else if let Some(path) = self.games.extra_gba_file(EXEGP) {
            self.gp_load(path.to_owned(), false, Some(target));
        } else {
            self.gp.pending_prompt_target = Some(target);
            prompt(
                self,
                self.settings.extra_gba_roms.contains_key(EXEGP.code)
                    || std::env::var_os(EXEGP.env).is_some(),
            );
        }
    }

    pub fn gp_chosen(&mut self, paths: &[PathBuf]) {
        if !at_entry(self) {
            discard_picked(paths);
            return;
        }
        let target = self.gp.pending_prompt_target.take().unwrap_or(ScreenId::Gp);
        match paths {
            [] => {}
            [path] => self.gp_load(path.clone(), true, Some(target)),
            _ => {
                discard_picked(paths);
                self.gp.pending_prompt_target = Some(target);
                prompt(self, true);
            }
        }
    }

    fn gp_load(&mut self, path: PathBuf, picked: bool, enter: Option<ScreenId>) {
        if self.gp.loading {
            if picked {
                discard_picked(std::slice::from_ref(&path));
            }
            if let Some(target) = enter {
                self.gp.enter_after_load = Some(target);
                self.ui().global::<saito_ui::Shell>().set_gp_opening(true);
            }
            return;
        }
        self.gp.generation += 1;
        let generation = self.gp.generation;
        self.gp.loading = true;
        self.gp.enter_after_load = enter;
        if enter.is_some() {
            self.ui().global::<saito_ui::Shell>().set_gp_opening(true);
        }
        let copies_dir = (picked && !saito_dialogs::FOLDERS_READ_AGAIN).then(crate::games::copies);
        let cleanup_path = picked.then(|| path.clone());
        let started = saito_threads::spawn("GP runtime loader", move || {
            let loaded = load_into(&path, picked, copies_dir.as_deref());
            if picked {
                discard_picked(std::slice::from_ref(&path));
            }
            let _ = slint::invoke_from_event_loop(move || {
                crate::with_app(move |app| {
                    if app.shell.gp.generation != generation {
                        return;
                    }
                    let shell = &mut app.shell;
                    shell.gp.loading = false;
                    let target = shell.gp.enter_after_load.take();
                    shell.ui().global::<saito_ui::Shell>().set_gp_opening(false);
                    let (runtime, bank) = match loaded {
                        Ok(loaded) => loaded,
                        Err(why) => {
                            crate::errors::log("reading GP image", &why);
                            if let Some(t) = target
                                && at_entry(shell)
                            {
                                shell.gp.pending_prompt_target = Some(t);
                                prompt(shell, true);
                            }
                            return;
                        }
                    };
                    if let Some(bank) = bank {
                        let rom_path = runtime.path.clone();
                        shell.games.install_extra_gba(EXEGP, rom_path.clone(), bank);
                        crate::screens::settings::remember_extra_gba(shell, EXEGP, rom_path);
                    }
                    shell.gp.runtime = Some(runtime);
                    shell.gp_sync_hd_art();
                    shell.sync_menu_bgm();
                    if let Some(t) = target
                        && at_entry(shell)
                    {
                        shell.go(t);
                        app.settle();
                    }
                });
            });
        });
        if let Err(why) = started {
            if let Some(p) = cleanup_path {
                discard_picked(&[p]);
            }
            self.gp.loading = false;
            self.gp.enter_after_load = None;
            self.ui().global::<saito_ui::Shell>().set_gp_opening(false);
            crate::errors::log("starting GP image reader", &why);
            if enter.is_some() {
                self.fail(crate::errors::UserError::Other);
            }
        }
    }
}

fn discard_picked(paths: &[PathBuf]) {
    if !saito_dialogs::FOLDERS_READ_AGAIN && !paths.is_empty() {
        let root = saito_files::folders::temporary().unwrap_or_else(|| "/".into()).join("picked");
        crate::shell::discard_extra_gba_picks(&root, paths);
    }
}

#[cfg(test)]
fn load(path: &std::path::Path, picked: bool) -> Result<(GpRuntime, Option<saito_audio::m4a::SoundBank>), String> {
    load_into(path, picked, None)
}

fn load_into(
    path: &std::path::Path,
    picked: bool,
    stow_dir: Option<&std::path::Path>,
) -> Result<(GpRuntime, Option<saito_audio::m4a::SoundBank>), String> {
    let rom = EXEGP.read_checked(path)?;
    // Already configured images have their own music load in Games.
    let bank = if picked {
        let input = saito_extract::RomSource::Files(vec![path.to_owned()]);
        Some(saito_extract::extract_extra_bgm_bank(&input, EXEGP.game).ok_or("invalid GBA sound bank")?)
    } else {
        None
    };
    let stored_path = match stow_dir {
        Some(dir) if picked => EXEGP.keep(path, dir)?,
        _ => path.to_owned(),
    };
    let runtime = GpRuntime::from_rom(stored_path, rom)?;
    Ok((runtime, bank))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_alone_cannot_replace_the_configured_image() {
        let dir = tempfile::tempdir().unwrap();
        let stow = tempfile::tempdir().unwrap();
        let path = dir.path().join("incomplete.gba");
        let mut data = vec![0; 8 * 1024 * 1024];
        for code in [b"A89J", b"A89E"] {
            data[0xac..0xb0].copy_from_slice(code);
            std::fs::write(&path, &data).unwrap();
            assert!(load(&path, true).is_err());
            assert!(load(&path, false).is_err());
            assert!(load_into(&path, true, Some(stow.path())).is_err());
            assert!(std::fs::read_dir(stow.path()).unwrap().next().is_none());
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "requires display, SAITO_EXEGP_ROM and empty disposable SAITO_DATA"]
    fn live_control_bindings_in_window() {
        use crate::input::button_index;
        use i_slint_backend_winit::winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};
        use saito_battle::input::keys;
        use saito_gamepad::Button;
        use saito_ui::{GpPart, GpView};

        let dir = PathBuf::from(std::env::var_os("SAITO_DATA").unwrap());
        assert!(dir.read_dir().unwrap().next().is_none());
        crate::select_backend(true).unwrap();
        crate::lang::register_fonts();
        let ui = saito_ui::AppWindow::new().unwrap();
        let mut app = crate::shell::App::new(&ui, true);
        app.shell.select_game(EXEGP.game);
        let path = app.shell.games.extra_gba_file(EXEGP).unwrap();
        app.shell.gp.runtime = Some(load(path, false).unwrap().0);
        app.shell.bindings.bind_key(button_index(keys::B), KeyCode::KeyT);
        app.shell.bindings.bind_key(button_index(keys::START), KeyCode::Space);
        app.shell.bindings.bind_key(button_index(keys::R), MouseButton::Right);
        app.shell.bindings.bind_key(button_index(keys::L), MouseButton::Left);
        app.shell.bindings.bind_pad(button_index(keys::START), Button::RightTrigger);
        app.go_now(ScreenId::Gp);
        let activate = |app: &mut crate::shell::App, id| {
            app.with_screen(ScreenId::Gp, |screen, s| screen.activate(s, id, 0));
        };
        activate(&mut app, "gp.hub.practice");
        let view = ui.global::<GpView>();
        assert_eq!(view.get_part(), GpPart::Battle);
        assert!(view.get_p1_r_label().starts_with("[M2]"));
        assert!(view.get_p1_l_label().starts_with("[M1]"));
        let picture = ui.global::<saito_ui::Shell>();
        picture.set_loading(false);
        ui.window().set_size(slint::LogicalSize::new(1120., 720.));
        ui.show().unwrap();
        // Finish the screen transition, then let Slint create and lay out the battle Picture.
        app.resized();
        let now = web_time::Instant::now() + std::time::Duration::from_secs(1);
        app.frame(now);
        slint::Timer::single_shot(std::time::Duration::from_millis(100), || slint::quit_event_loop().unwrap());
        slint::run_event_loop_until_quit().unwrap();
        assert_eq!(picture.get_screen(), saito_ui::Screen::Gp);
        assert!(picture.get_picture_room_width() > 0. && picture.get_picture_room_height() > 0.);
        assert!(!app.shell.leaving());
        assert_eq!(view.get_part(), GpPart::Battle);
        app.frame(now + std::time::Duration::from_millis(17));
        assert!(picture.get_picture_width() > 0. && picture.get_picture_height() > 0.);

        let auto = view.get_auto_confirm();
        assert!(app.key_of(KeyCode::KeyT, true, None, false));
        app.key_of(KeyCode::KeyT, true, None, true);
        app.key_of(KeyCode::KeyT, false, None, false);
        assert_eq!(view.get_auto_confirm(), !auto);
        assert!(app.key_of(KeyCode::Space, true, None, false));
        app.key_of(KeyCode::Space, false, None, false);
        assert!(view.get_battle_menu());
        activate(&mut app, "gp.menu.resume");
        app.with_screen(ScreenId::Gp, |screen, s| assert!(screen.button(s, Button::RightTrigger)));
        assert!(view.get_battle_menu());
        activate(&mut app, "gp.menu.resume");

        app.shell.still = false;
        app.cursor_moved(None);
        assert!(!app.mouse_input(MouseButton::Left, ElementState::Pressed));
        app.cursor_moved(Some((
            picture.get_safe_left() + picture.get_picture_room_x() + picture.get_picture_x() + 10.,
            picture.get_safe_top() + picture.get_picture_room_y() + picture.get_picture_y() + 10.,
        )));
        assert!(app.mouse_input(MouseButton::Left, ElementState::Pressed));
        assert!(app.mouse_input(MouseButton::Right, ElementState::Pressed));
        assert_eq!(app.shell.keys.mouse_held, keys::L | keys::R);
        assert!(app.mouse_input(MouseButton::Left, ElementState::Released));
        assert!(app.mouse_input(MouseButton::Right, ElementState::Released));
        assert_eq!(app.shell.keys.mouse_held, 0);

        // Set local 2P, then enter practice through the editor. Neither
        // the remembered opponent mode nor a rematch should lose the draft.
        activate(&mut app, "gp.act.menu");
        activate(&mut app, "gp.menu.hub");
        activate(&mut app, "gp.hub.local");
        app.with_screen(ScreenId::Gp, |screen, s| screen.step(s, "gp.setup.mode", 0, 1));
        activate(&mut app, "gp.setup.start");
        assert!(view.get_pvp());
        activate(&mut app, "gp.act.speed");
        assert!(!view.get_speed_fast());
        activate(&mut app, "gp.act.menu");
        app.with_screen(ScreenId::Gp, |screen, s| screen.step(s, "gp.menu.speed", 0, 1));
        assert!(!view.get_speed_fast());
        activate(&mut app, "gp.menu.edit");

        use slint::Model;
        activate(&mut app, "gp.operator");
        assert_eq!(view.get_active_slot(), 0);
        assert!(view.get_catalog().row_count() > 1);
        assert!(view.get_catalog().iter().all(|r| exegp_compat::NAVIS.contains(&(r.id as u8))));
        let slot = 1;
        let pick_slot = |app: &mut crate::shell::App| {
            app.with_screen(ScreenId::Gp, |screen, s| screen.activate(s, "gp.slot", slot));
        };
        pick_slot(&mut app);
        assert_eq!(view.get_editor_tab(), 1);
        app.with_screen(ScreenId::Gp, |screen, s| assert!(screen.back(s)));
        assert_eq!(view.get_part(), GpPart::Editor);
        assert_eq!(view.get_active_slot(), slot);
        assert_eq!(view.get_editor_tab(), 0);
        pick_slot(&mut app);
        let all = view.get_catalog().row_count();
        assert_eq!(view.get_filters().row_count(), 6);
        assert_eq!(view.get_sorts().row_count(), 7);
        let filter = |app: &mut crate::shell::App, i| {
            app.with_screen(ScreenId::Gp, |screen, s| screen.activate(s, "lib.filter", i));
        };
        filter(&mut app, 1);
        let fire = view.get_catalog().row_count();
        assert!(fire > 0 && fire < all);
        filter(&mut app, 2);
        assert!(view.get_catalog().row_count() > fire);
        filter(&mut app, 5);
        assert!(view.get_catalog().iter().all(|c| c.fits));
        assert!(view.get_has_filters());
        activate(&mut app, "lib.filter-clear");
        assert_eq!(view.get_catalog().row_count(), all);
        assert!(!view.get_has_filters());
        app.with_screen(ScreenId::Gp, |screen, s| screen.choose(s, "lib.sort", 0, 2));
        activate(&mut app, "lib.direction");
        let sizes: Vec<u16> = view.get_catalog().iter().map(|c| c.mb_text.trim_end_matches("MB").parse().unwrap()).collect();
        assert!(sizes.windows(2).all(|pair| pair[0] >= pair[1]));
        app.with_screen(ScreenId::Gp, |screen, s| screen.step(s, "lib.sort", 0, -2));
        activate(&mut app, "lib.direction");
        assert_eq!(view.get_sort(), 0);
        assert!(!view.get_descending());
        let previous = view.get_active_slot_summary();
        let row = view.get_catalog().iter().position(|c| c.fits && !c.equipped).unwrap();
        app.with_screen(ScreenId::Gp, |screen, s| screen.activate(s, "gp.catalog", row as i32));
        assert_ne!(view.get_active_slot_summary(), previous);
        assert!(view.get_can_undo());
        assert_eq!(view.get_editor_tab(), 0);
        activate(&mut app, "gp.battle");
        assert_eq!(view.get_part(), GpPart::Battle);
        assert!(!view.get_pvp());

        // Let Slint lay out the wider battle after the scale factor changes.
        ui.window().set_size(slint::LogicalSize::new(1440., 720.));
        for ms in [50, 100, 150] {
            slint::Timer::single_shot(std::time::Duration::from_millis(50), || slint::quit_event_loop().unwrap());
            slint::run_event_loop_until_quit().unwrap();
            app.resized();
            app.frame(now + std::time::Duration::from_millis(ms));
        }
        let width = picture.get_picture_room_width();
        assert!(width > 1.5 * picture.get_picture_room_height() + 300.);
        assert!((2. * picture.get_picture_x() + picture.get_picture_width() - width).abs() < 2.);

        activate(&mut app, "gp.act.menu");
        app.with_screen(ScreenId::Gp, |screen, s| screen.step(s, "gp.menu.speed", 0, 1));
        assert!(view.get_speed_fast());
        activate(&mut app, "gp.menu.rematch");
        activate(&mut app, "gp.act.menu");
        activate(&mut app, "gp.menu.edit");
        assert_eq!(view.get_active_slot(), slot);
        assert!(view.get_can_undo());
        activate(&mut app, "gp.undo");
        assert_eq!(view.get_active_slot_summary(), previous);
        assert!(view.get_can_redo());
        ui.hide().unwrap();
    }

    #[test]
    #[ignore = "requires SAITO_EXEGP_ROM"]
    fn picked_and_configured_images_load_without_a_playable_game() {
        let path = PathBuf::from(std::env::var_os(EXEGP.env).unwrap());
        assert!(load(&path, true).unwrap().1.is_some());
        assert!(load(&path, false).unwrap().1.is_none());
        let stow = tempfile::tempdir().unwrap();
        let (rt, bank) = load_into(&path, true, Some(stow.path())).unwrap();
        assert!(bank.is_some());
        assert_eq!(rt.path.parent(), Some(stow.path()));
        assert!(rt.path.is_file());
    }
}
