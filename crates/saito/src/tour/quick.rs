//! A short tour for games with a single version. Exercise the controls
//! offered by the loaded game without assuming there are multiple Navis,
//! a NaviCust, a Regular chip or version-specific folders.

use super::{Pair, SETTLE, Step, build_tabs, builds};
use crate::input::Action;
use crate::screens::{ScreenId, practice};
use crate::settings::InputDisplayPref;
use i_slint_backend_winit::winit::event::TouchPhase;
use saito_battle::input::keys;
use saito_ui::{EditorTab, NaviView, PracticeOption, PracticeView, Shell, Theme};
use slint::{ComponentHandle, Model};

pub(super) fn steps(add: &mut dyn FnMut(u64, Step), shot: &dyn Fn(&mut dyn FnMut(u64, Step), &'static str, Pair), size: &'static str) {
    add(SETTLE, builds::fresh());
    // Use the suggested name so this offline pass does not send a name
    // for moderation. Confirming should open the editor directly.
    add(
        SETTLE,
        Box::new(move |ui, app, _| {
            if size == "sideways" {
                assert!(ui.global::<Theme>().get_sideways());
            }
            app.borrow_mut()
                .with_screen(ScreenId::Play, |screen, shell| screen.activate(shell, "new", 0));
        }),
    );
    shot(add, "starter", Pair::None);
    add(
        SETTLE,
        Box::new(|_, app, _| {
            app.borrow_mut()
                .with_screen(ScreenId::Play, |screen, shell| screen.activate(shell, "name.confirm", 0));
        }),
    );
    add(SETTLE, build_tabs::to_tab(EditorTab::Navi));
    shot(add, "starter-navi", Pair::None);
    add(
        SETTLE,
        Box::new(|ui, app, _| {
            if ui
                .global::<NaviView>()
                .get_choices()
                .row_data(0)
                .is_some_and(|c| c.presets.row_count() > 1)
            {
                app.borrow_mut()
                    .with_screen(ScreenId::Builds, |screen, shell| screen.choose(shell, "choice", 0, 1));
            }
        }),
    );
    shot(add, "starter-choice", Pair::None);
    if size == "phone" {
        // Exercise the ten-segment limit and bonus text in the phone's two-column
        // overview. Only change the displayed rows, never the build being edited.
        add(SETTLE, Box::new(|ui, _, _| {
            let view = ui.global::<NaviView>();
            let mut rows = view.get_overview_stats().iter().collect::<Vec<_>>();
            for (row, (points, bonus)) in rows.iter_mut().skip(1).zip([("10", "+9"), ("2", ""), ("5", "+4")]) {
                row.value = points.into();
                row.added = bonus.into();
            }
            view.set_overview_stats(slint::ModelRc::new(slint::VecModel::from(rows)));
        }));
        shot(add, "starter-buster", Pair::None);
    }
    add(SETTLE, build_tabs::to_tab(EditorTab::Folder));
    shot(add, "starter-folder", Pair::None);
    add(
        SETTLE,
        Box::new(|_, app, tour| {
            tour.passing.set(false);
            let mut app = app.borrow_mut();
            builds::leave(&mut app);
            app.go_now(ScreenId::Settings);
        }),
    );
    add(
        SETTLE,
        Box::new(|_, app, _| {
            app.borrow_mut()
                .with_screen(ScreenId::Settings, |screen, shell| screen.activate(shell, "set.music-library", 0));
        }),
    );
    shot(add, "soundtrack", Pair::None);
    add(
        SETTLE,
        Box::new(|ui, app, _| {
            let mut app = app.borrow_mut();
            ui.global::<Theme>().set_phone_app(true);
            app.shell.set_landscape_touch_pad(true);
            app.shell.settings.input_display = InputDisplayPref::On;
            app.go_now(ScreenId::Practice);
            practice::start_development_battle(&mut app.shell, 7, Default::default());
        }),
    );
    add(
        SETTLE,
        Box::new(|_, _, tour| {
            // The previous pass's touch rectangles can outlive the battle.
            // Wait for the new battle to own the pad and its layout.
            tour.wait_until(|app| {
                app.shell.battle_has_keys()
                    && app.shell.battle.as_ref().is_some_and(|battle| {
                        let extra = battle.stage.player.battle().game_rules().extra_buttons();
                        let bits = if extra { [14, 15] } else { [5, 0] };
                        bits.into_iter().all(|bit| app.shell.touch.rect(bit).is_some())
                    })
            });
        }),
    );
    add(
        SETTLE,
        Box::new(move |ui, app, tour| {
            let mut app = app.borrow_mut();
            ui.global::<Shell>().set_battle_inputs_expanded(true);
            let extra = ui.global::<Shell>().get_extra_buttons();
            let bits = if extra { [14, 15] } else { [5, 0] };
            let expected = if extra { keys::EXTRA } else { keys::LEFT | keys::A };
            let unit = (app.shell.scale.os * app.shell.scale.unit) as f64;
            for bit in bits {
                let Some(rect) = app.shell.touch.rect(bit) else {
                    tour.pad.borrow_mut().push(format!("{size}: missing touch button {bit}"));
                    continue;
                };
                if extra {
                    for other in (0..=9).chain([14, 15]).filter(|&i| i != bit) {
                        if let Some(r) = app.shell.touch.rect(other)
                            && rect.x < r.right()
                            && rect.right() > r.x
                            && rect.y < r.bottom()
                            && rect.bottom() > r.y
                        {
                            tour.pad
                                .borrow_mut()
                                .push(format!("{size}: button {bit} {rect:?} overlaps {other} {r:?}"));
                        }
                    }
                }
                let x = (rect.x + rect.w / 2.0) as f64 * unit;
                let y = (rect.y + rect.h / 2.0) as f64 * unit;
                if !app.touched(bit as u64, TouchPhase::Started, x, y) {
                    tour.pad.borrow_mut().push(format!("{size}: missed touch button {bit}"));
                }
            }
            if app.shell.touch.held() != expected {
                tour.pad
                    .borrow_mut()
                    .push(format!("{size}: wrong held buttons {:#x}", app.shell.touch.held()));
            }
        }),
    );
    shot(add, "touch-pair", Pair::None);
    add(
        SETTLE,
        Box::new(move |ui, app, tour| {
            let mut app = app.borrow_mut();
            let extra = ui.global::<Shell>().get_extra_buttons();
            for bit in if extra { [14, 15] } else { [5, 0] } {
                app.touched(bit, TouchPhase::Ended, 0.0, 0.0);
            }
            if app.shell.touch.held() != 0 {
                tour.pad.borrow_mut().push(format!("{size}: button stayed held"));
            }
            app.shell.open_menu();
        }),
    );
    add(
        SETTLE,
        Box::new(move |_, app, tour| {
            let mut app = app.borrow_mut();
            if let Some(at) = practice::row_of(&app.shell, PracticeOption::PanelStyle) {
                app.shell.nav.focus("menu.rows.option", at);
            } else {
                tour.pad.borrow_mut().push(format!("{size}: missing panel style picker"));
            }
        }),
    );
    shot(add, "panels-follow", Pair::None);
    add(SETTLE, Box::new(|_, app, _| app.borrow_mut().act(Action::Confirm)));
    add(
        SETTLE,
        Box::new(move |ui, app, tour| {
            let shell = ui.global::<Shell>();
            if !shell.get_picker_grid() {
                tour.pad.borrow_mut().push(format!("{size}: panel style grid did not open"));
            }
            let count = shell.get_picker_options().row_count();
            if count != 11 {
                tour.pad
                    .borrow_mut()
                    .push(format!("{size}: expected Follow Background and 10 panel styles, found {count} choices"));
            }
            app.borrow_mut().act(Action::Right);
        }),
    );
    shot(add, "panels-grid", Pair::None);
    add(SETTLE, Box::new(|_, app, _| app.borrow_mut().act(Action::Confirm)));
    add(
        SETTLE,
        Box::new(move |ui, app, tour| {
            let mut app = app.borrow_mut();
            let Some(at) = practice::row_of(&app.shell, PracticeOption::PanelStyle) else {
                return;
            };
            let before = app.shell.battle.as_ref().map(|b| b.stage.player.battle().digest());
            let rows = ui.global::<PracticeView>().get_rows();
            let mut picked = Vec::new();
            for style in (0..=10).chain([0, 2]) {
                app.with_screen(ScreenId::Practice, |screen, shell| screen.choose(shell, "menu.rows.option", at, style));
                let after = app.shell.battle.as_ref().map(|b| b.stage.player.battle().digest());
                if before.is_none() || before != after {
                    tour.pad
                        .borrow_mut()
                        .push(format!("{size}: changing panel style {style} changed the battle"));
                }
                if let Some(row) = rows.row_data(at as usize) {
                    if row.value != style || row.text.is_empty() || (style > 0 && row.picture.size().width == 0) {
                        tour.pad
                            .borrow_mut()
                            .push(format!("{size}: missing preview or label for panel style {style}"));
                    }
                    if !picked.contains(&row.value) {
                        picked.push(row.value);
                    }
                }
            }
            if picked.len() != 11 {
                tour.pad
                    .borrow_mut()
                    .push(format!("{size}: could select only {} panel settings", picked.len()));
            }
            // Unlike a panel style, the background belongs to the recorded
            // setup. Allow only those background IDs to change in the hash.
            if let Some(bg) = practice::row_of(&app.shell, PracticeOption::Background)
                && let Some(mut expected) = app.shell.battle.as_ref().map(|b| b.stage.player.battle().clone())
            {
                let next = if rows.row_data(bg as usize).is_some_and(|r| r.value == 3) {
                    4
                } else {
                    3
                };
                app.with_screen(ScreenId::Practice, |screen, shell| screen.choose(shell, "menu.rows.option", bg, next));
                let Some(battle) = app.shell.battle.as_ref() else {
                    tour.pad.borrow_mut().push(format!("{size}: changing the background stopped the fight"));
                    return;
                };
                let actual = battle.stage.player.battle();
                expected.setup.settings.background = actual.setup.settings.background;
                for (stage, now) in expected.setup.later_stages.iter_mut().zip(&actual.setup.later_stages) {
                    stage.background = now.background;
                }
                if rows.row_data(at as usize).is_none_or(|row| row.value != 2)
                    || rows.row_data(bg as usize).is_none_or(|row| row.value != next)
                    || expected.digest() != actual.digest()
                {
                    tour.pad
                        .borrow_mut()
                        .push(format!("{size}: changing the background reset the panels or the fight"));
                }
            }
            eprintln!("tour: {size} tested {} panel settings in the same round, digest {before:?}", picked.len());
        }),
    );
    shot(add, "panels-school", Pair::None);
    add(SETTLE, Box::new(|_, app, _| app.borrow_mut().shell.close_menu()));
    shot(add, "panels-battle", Pair::None);
    if size == "sideways" {
        // Preview Android's portrait shortcut with and without the landscape pad.
        add(SETTLE, Box::new(|ui, _, _| ui.global::<Shell>().set_can_rotate(true)));
        shot(add, "landscape-rotate", Pair::None);
        add(SETTLE, Box::new(|_, app, _| app.borrow_mut().shell.set_landscape_touch_pad(false)));
        shot(add, "landscape-rotate-no-pad", Pair::None);
        add(SETTLE, Box::new(|ui, app, _| {
            ui.global::<Shell>().set_can_rotate(cfg!(target_os = "android"));
            app.borrow_mut().shell.set_landscape_touch_pad(true);
        }));
        // Exercise an oversized request and a smaller explicit cap in the same battle.
        let saved = std::rc::Rc::new(std::cell::Cell::new((0, false)));
        let before = saved.clone();
        add(SETTLE, Box::new(move |_, app, _| {
            let settings = &mut app.borrow_mut().shell.settings;
            before.set((settings.picture_size, settings.fill_window));
            settings.fill_window = false;
        }));
        for (limit, name) in [(8, "landscape-8x"), (2, "landscape-2x")] {
            add(SETTLE, Box::new(move |_, app, _| app.borrow_mut().shell.settings.picture_size = limit));
            shot(add, name, Pair::None);
            add(SETTLE, Box::new(move |ui, _, _| {
                let shell = ui.global::<Shell>();
                let pixels = ui.window().scale_factor();
                let scale = (shell.get_picture_room_height() * pixels / 160.0)
                    .min(shell.get_picture_room_width() * pixels / 240.0)
                    .min(limit as f32);
                assert!((shell.get_picture_height() * pixels - 160.0 * scale).abs() < 1.0);
                assert!((shell.get_picture_width() * pixels - 240.0 * scale).abs() < 1.0);
            }));
        }
        add(SETTLE, Box::new(move |_, app, _| {
            let settings = &mut app.borrow_mut().shell.settings;
            (settings.picture_size, settings.fill_window) = saved.get();
        }));
    }
    add(
        SETTLE,
        Box::new(move |ui, app, _| {
            let mut app = app.borrow_mut();
            app.shell.end_battle();
            ui.global::<Theme>().set_phone_app(super::phone_app(size));
            app.go_now(ScreenId::Menu);
        }),
    );
}
