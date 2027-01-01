//! saito: the app (docs/app.md). A main menu, Play (with the builds and Practice), Replays and Settings around a battle
//! played through saito-frontend, in a Slint window whose UI is the saito-ui crate.
//!
//! The window's rendering is the clock: before each frame is drawn the app runs (`App::frame`: the battle's
//! ticks due, its picture presented for that frame, the sound), and after it asks for the next frame, so it
//! runs at the display's rate. The keys come from the window's events before Slint sees them: the battle's by
//! where they are on the keyboard, timestamped; the menus' as the same few actions a gamepad's buttons are.
//!
//! `SAITO_PLAY_STATS` prints what the battle's picture costs and how late it is, every two seconds;
//! `SAITO_KEY_PROBE` presses the right arrow now and then to measure it; `SAITO_WINDOW_PROBE` minimizes or
//! hides the window for a while; `SAITO_TOUR=<folder>` walks every
//! screen and writes each to a PNG (`tour`: a build with the `tour` feature's alone).

#[cfg(target_os = "android")]
mod activity;
mod ime;
mod abd_stats;
mod backdrop;
mod backgrounds;
mod battle;
mod builds;
mod canary;
mod canary_sync;
mod contents;
mod errors;
mod games;
#[cfg(gp_editor)]
mod gp;
#[cfg(gp_editor)]
mod gp_net;
#[cfg(pon)]
mod pon_net;
#[cfg(pon)]
mod doja_controls;
mod gp_replay;
mod gp_runtime;
mod geo;
mod guard;
mod haptics;
mod http;
mod input;
mod kernels;
mod lang;
mod lifecycle;
mod look;
mod mic_permission;
pub mod modern;
mod moderation;
mod music;
mod nav;
mod nearby;
// (Only a browser opens, places and closes the input over a field (shell.rs): elsewhere those no-ops go unused.)
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod page;
mod paths;
mod quit;
mod replays;
mod rulesets;
mod screens;
mod settings;
mod shell;
mod sound;
mod spectate;
mod stage;
mod storage;
mod themes;
// (The screenshot pass is the `tour` feature's: a player's build has none of it. The tests compile it all the
// same, so that it keeps compiling.)
#[cfg(any(test, feature = "tour"))]
#[cfg_attr(not(feature = "tour"), allow(dead_code, unused_imports))]
mod tour;

use nav::{Rect, Registry};
use saito_ui::AppWindow;
use shell::{App, NavInput};
use i_slint_backend_winit::{EventResult, WinitWindowAccessor, winit};
use slint::{ComponentHandle, Model, RenderingState};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;
use web_time::Instant;

thread_local! {
    /// The window owns the app through its callbacks. A strong reference here would defer dropping
    /// audio and backdrop workers until TLS teardown, when Windows has already stopped other threads.
    static APP: std::cell::OnceCell<std::rc::Weak<RefCell<App>>> = const { std::cell::OnceCell::new() };
    /// What the UI said while the app was busy (a callback that came in the middle of one of the app's own
    /// calls): taken up at the next frame.
    static WAITING: RefCell<Vec<NavInput>> = const { RefCell::new(Vec::new()) };
}

/// Run `f` on the app's state, on the window's thread (from a closure given to
/// `slint::invoke_from_event_loop`).
pub(crate) fn with_app(f: impl FnOnce(&mut App)) {
    if let Some(app) = APP.with(|a| a.get().and_then(std::rc::Weak::upgrade)) {
        f(&mut app.borrow_mut());
    }
}

/// Slint on winit, everywhere: the app hears winit's events before Slint does (`wire`), the same on every system.
/// The renderer is the build's femtovg (on OpenGL; on iOS on wgpu, with `unstable-wgpu-30`: saito-ui's
/// Cargo.toml), which tells the app when it draws, its clock; Slint's software renderer doesn't, and the window says
/// so. On iOS femtovg is named: Slint's winit backend builds Skia there too and picks it first, and Skia panics when
/// the UI drops a component in its rendering notifier, where the app's frame runs. (`tour`: the screenshot pass's
/// window doesn't take the keyboard.)
#[cfg(not(target_os = "android"))]
fn select_backend(tour: bool) -> Result<(), slint::PlatformError> {
    let mut backend = slint::BackendSelector::new().backend_name("winit".into());
    #[cfg(target_os = "ios")]
    {
        backend = backend.renderer_name("femtovg-wgpu".into());
    }
    if tour {
        backend = backend.with_winit_window_attributes_hook(|a| a.with_active(false));
    }
    backend.select()
}

/// The app: its window opened and its loop run (on the desktop till it ends; in the browser the page's loop runs
/// it, and this returns once it is started).
pub fn run() -> Result<(), slint::PlatformError> {
    // (Run by the installer or the updater, Velopack's hook does its part and the process ends here.)
    saito_updater::startup();
    // Refuse to launch if legacy `saito` software is detected on the device.
    if !guard::enforce() {
        return Ok(());
    }
    // If launched after moving a Windows installation, clean up the old install folder once it exits.
    storage::handle_startup_cleanup_args();
    // On desktop Canary builds, automatically import stowed ROMs, builds, and Legacy Collection paths from Stable.
    canary_sync::sync_from_stable_if_canary();
    // (An engine stop is the session's to report, as a value: kept off stderr;
    // unexpected app panics are logged to saito.log so Windows GUI crashes leave a trace.)
    errors::catch_library_logs();
    errors::install_panic_hook();
    mic_permission::init();
    let tour = std::env::var_os("SAITO_TOUR").map(std::path::PathBuf::from);
    if cfg!(not(feature = "tour")) && tour.is_some() {
        eprintln!("saito: this build has no screenshot pass (SAITO_TOUR): build it with `--features tour`");
        std::process::exit(2);
    }
    #[cfg(not(target_os = "android"))]
    select_backend(tour.is_some())?;
    #[cfg(target_os = "android")]
    activity::select_backend()?;
    lang::register_fonts();
    let ui = AppWindow::new()?;
    #[cfg(target_arch = "wasm32")]
    ui.global::<saito_ui::Theme>().set_web(true);
    ui.global::<saito_ui::Theme>().set_phone_app(cfg!(any(target_os = "ios", target_os = "android")));
    let app = Rc::new(RefCell::new(App::new(&ui, tour.is_some())));
    APP.with(|a| a.set(Rc::downgrade(&app))).unwrap_or_else(|_| unreachable!("the app starts once"));
    wire(&ui, &app);
    #[cfg(gp_editor)]
    ui.window().on_close_requested({
        let state = app.clone();
        move || {
            let Ok(app) = state.try_borrow() else { return slint::CloseRequestResponse::KeepWindowShown };
            if app.shell.gp_intercept_quit() {
                slint::CloseRequestResponse::KeepWindowShown
            } else {
                slint::CloseRequestResponse::HideWindow
            }
        }
    });
    // (In a browser the window is the page's whole, and follows it: the desktop's player sizes theirs.)
    let window = ui.as_weak();
    page::follow(move |width, height| {
        if let Some(ui) = window.upgrade() {
            ui.window().set_size(slint::LogicalSize::new(width, height));
        }
    });
    // (The browser's page hears files and folders dropped on it, the Legacy Collection's archives read out of a
    // folder; the desktop's window has its own events for them.)
    saito_dialogs::take_drops(&saito_extract::source::ARCHIVES, |paths| {
        for path in paths {
            with_app(|app| app.dropped(&path));
        }
    });
    app.borrow_mut().start();
    // (After the app's own start: the gamepads' library has taken the terminate requests by now.)
    quit::watch();

    // The clock: before each frame is drawn, the app's frame; after it, the next frame asked for.
    let (weak, state) = (ui.as_weak(), app.clone());
    ui.window()
        .set_rendering_notifier(move |s, _| match s {
            // (The app is busy only while one of the system's dialogs is up, which a screen opened and which
            // runs the window's loop itself: those frames are drawn as the last was.)
            RenderingState::BeforeRendering => {
                if let Ok(mut app) = state.try_borrow_mut() {
                    for input in WAITING.with(|w| std::mem::take(&mut *w.borrow_mut())) {
                        app.input(input);
                    }
                    app.frame(Instant::now());
                }
            }
            RenderingState::AfterRendering => {
                if let Ok(mut app) = state.try_borrow_mut() {
                    app.drawn();
                }
                if let Some(ui) = weak.upgrade() {
                    ui.window().request_redraw();
                }
            }
            _ => {}
        })
        .map_err(|e| slint::PlatformError::Other(format!("the window can't tell the app when it draws: {e:?}")))?;

    // The keys, before Slint's focus; what says the pointer was used.
    let state = app.clone();
    ui.window().on_winit_window_event(move |_, event| {
        use winit::event::WindowEvent;
        // (The browser starts the page's sound on a click or a key, and on nothing else.)
        #[cfg(target_arch = "wasm32")]
        if matches!(event, WindowEvent::KeyboardInput { .. } | WindowEvent::MouseInput { .. } | WindowEvent::Touch(_))
            && let Ok(app) = state.try_borrow()
        {
            app.shell.sound.resume();
        }
        match event {
            WindowEvent::KeyboardInput { event, .. } => {
                // (The app is busy only inside a call of its own that reached the window: the key is Slint's.)
                let Ok(mut app) = state.try_borrow_mut() else { return EventResult::Propagate };
                if app.key(event) { EventResult::PreventDefault } else { EventResult::Propagate }
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                let held = modifiers.state();
                if let Ok(mut app) = state.try_borrow_mut() {
                    let primary = (held.control_key() || held.super_key()) && !held.alt_key();
                    let chord = held.control_key() || held.alt_key() || held.super_key();
                    app.modifiers(held.shift_key(), primary, chord);
                }
                EventResult::Propagate
            }
            WindowEvent::Ime(ime) => {
                let composing = match ime {
                    winit::event::Ime::Preedit(text, _) => Some(!text.is_empty()),
                    winit::event::Ime::Commit(_) | winit::event::Ime::Disabled => Some(false),
                    winit::event::Ime::Enabled => None,
                };
                if let (Some(composing), Ok(mut app)) = (composing, state.try_borrow_mut()) {
                    app.composing(composing);
                }
                EventResult::Propagate
            }
            // A finger: the on-screen pad's if it is on one of its buttons (each finger by itself, where Slint
            // follows one pointer), else Slint's, as a pointer.
            WindowEvent::Touch(touch) => {
                let Ok(mut app) = state.try_borrow_mut() else { return EventResult::Propagate };
                if app.touched(touch.id, touch.phase, touch.location.x, touch.location.y) {
                    EventResult::PreventDefault
                } else if app.pointer() {
                    EventResult::Propagate
                } else {
                    EventResult::PreventDefault
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let taken = state.try_borrow_mut().map_or(true, |mut app| {
                    let scale = app.shell.ui().window().scale_factor() as f64;
                    let scale = if scale > 0.0 { scale } else { 1.0 };
                    app.cursor_moved(Some(((position.x / scale) as f32, (position.y / scale) as f32)));
                    app.pointer()
                });
                if taken { EventResult::Propagate } else { EventResult::PreventDefault }
            }
            WindowEvent::CursorLeft { .. } => {
                if let Ok(mut app) = state.try_borrow_mut() {
                    app.cursor_moved(None);
                }
                EventResult::Propagate
            }
            WindowEvent::MouseInput { state: btn_state, button, .. } => {
                let prevent = state.try_borrow_mut().is_ok_and(|mut app| app.mouse_input(*button, *btn_state));
                if prevent { EventResult::PreventDefault } else { EventResult::Propagate }
            }
            WindowEvent::MouseWheel { .. } => {
                let taken = state.try_borrow_mut().map_or(true, |mut app| app.pointer());
                if taken { EventResult::Propagate } else { EventResult::PreventDefault }
            }
            // (After Slint has taken the new size: the layout's scale is set from it.)
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                // A pending timer can outlive the window.
                let state = Rc::downgrade(&state);
                slint::Timer::single_shot(Duration::ZERO, move || {
                    if let Some(state) = state.upgrade()
                        && let Ok(mut app) = state.try_borrow_mut()
                    {
                        app.resized();
                    }
                });
                EventResult::Propagate
            }
            WindowEvent::Focused(false) => {
                if let Ok(mut app) = state.try_borrow_mut() {
                    app.unfocused();
                    // (An Android app's sound plays on in the background: it stops till the app is back.)
                    #[cfg(target_os = "android")]
                    app.shell.sound.pause();
                }
                EventResult::Propagate
            }
            // (Android's app back in front: its sound starts again, as the sound hears from `lifecycle`, and the
            // layout re-checks the native window size in case a resize arrived while paused, e.g. returning from a
            // portrait file picker to a landscape activity.)
            #[cfg(target_os = "android")]
            WindowEvent::Focused(true) => {
                lifecycle::came_back();
                let state = Rc::downgrade(&state);
                slint::Timer::single_shot(Duration::ZERO, move || {
                    if let Some(state) = state.upgrade()
                        && let Ok(mut app) = state.try_borrow_mut()
                    {
                        app.resized();
                    }
                });
                EventResult::Propagate
            }
            // (`SAITO_PLAY_STATS`: whether the system says the window is covered, for the clock's figures.)
            WindowEvent::Occluded(covered) => {
                if std::env::var_os("SAITO_PLAY_STATS").is_some() {
                    eprintln!("window: the system says it is {}", if *covered { "covered" } else { "in view" });
                }
                EventResult::Propagate
            }
            // (A file dropped on the window is the screen's: a save, for a build of it.)
            WindowEvent::DroppedFile(path) => {
                let path = path.clone();
                // (After this event: the screen may open one of the system's windows.)
                slint::Timer::single_shot(Duration::ZERO, move || with_app(|app| app.dropped(&path)));
                EventResult::Propagate
            }
            _ => EventResult::Propagate,
        }
    });

    // The clock when the window isn't drawn (minimized, hidden, covered): a timer runs the app's frame while a
    // battle or a link must go on, and asks for a redraw so the window's frames take over again when it shows.
    // (`SAITO_NO_TIMER_CLOCK` leaves it out, to see what the window does alone.)
    let idle = slint::Timer::default();
    if std::env::var_os("SAITO_NO_TIMER_CLOCK").is_none() {
        let (weak, state) = (ui.as_weak(), app.clone());
        idle.start(slint::TimerMode::Repeated, Duration::from_millis(16), move || {
            let ran = state.try_borrow_mut().is_ok_and(|mut app| app.idle(Instant::now()));
            if ran && let Some(ui) = weak.upgrade() {
                ui.window().request_redraw();
            }
        });
    }
    if std::env::var_os("SAITO_KEY_PROBE").is_some() {
        key_probe();
    }
    if let Ok(probe) = std::env::var("SAITO_WINDOW_PROBE") {
        window_probe(&ui, &probe);
    }
    #[cfg(feature = "tour")]
    if let Some(dir) = tour {
        tour::start(&ui, &app, dir);
    }
    #[cfg(not(target_os = "android"))]
    ui.run()?;
    #[cfg(target_os = "android")]
    activity::run(&ui)?;
    // Close GP rooms and their relay while the window is still available.
    #[cfg(gp_editor)]
    if app.borrow().shell.screen() == screens::ScreenId::Gp {
        app.borrow_mut().with_screen(screens::ScreenId::Gp, |gp, shell| gp.hide(shell));
    }
    // (The screenshot pass found something cut or moved, or was ended before its walk was done.)
    #[cfg(feature = "tour")]
    tour::ended(quit::asked());
    #[cfg(feature = "tour")]
    if tour::failed() {
        std::process::exit(1);
    }
    Ok(())
}

/// `SAITO_WINDOW_PROBE=<minimize|hide>:<after>:<for>`: the window minimized or hidden `after` seconds from the
/// start, and brought back `for` seconds later, each said on the terminal: with `SAITO_PLAY_STATS`, what the
/// battle's clock does meanwhile.
fn window_probe(ui: &AppWindow, probe: &str) {
    let mut parts = probe.split(':');
    let what = parts.next().unwrap_or_default().to_string();
    let mut seconds = || parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(5);
    let (after, long) = (seconds(), seconds());
    let set = move |ui: &AppWindow, away: bool| {
        eprintln!("window probe: {}", if away { format!("{what} now") } else { "back".to_string() });
        i_slint_backend_winit::WinitWindowAccessor::with_winit_window(ui.window(), |w| match what.as_str() {
            "minimize" => w.set_minimized(away),
            _ => w.set_visible(!away),
        });
    };
    let (weak, away) = (ui.as_weak(), set.clone());
    slint::Timer::single_shot(Duration::from_secs(after), move || {
        if let Some(ui) = weak.upgrade() {
            away(&ui, true);
        }
    });
    let weak = ui.as_weak();
    slint::Timer::single_shot(Duration::from_secs(after + long), move || {
        if let Some(ui) = weak.upgrade() {
            set(&ui, false);
        }
    });
}

/// `SAITO_KEY_PROBE`: the right arrow pressed every 300 to 400 ms (at no particular point between two frames,
/// through the event loop as a key's event comes) and let go 100 ms later.
fn key_probe() {
    std::thread::spawn(|| {
        for i in 0u64.. {
            std::thread::sleep(Duration::from_micros(300_000 + i * 7_919 % 100_000));
            if slint::invoke_from_event_loop(|| with_app(|app| app.probe(true))).is_err() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
            if slint::invoke_from_event_loop(|| with_app(|app| app.probe(false))).is_err() {
                return;
            }
        }
    });
}

/// What the UI tells the app: where its controls are (the focus's registry), and what was clicked, stepped and
/// typed.
fn wire(ui: &AppWindow, app: &Rc<RefCell<App>>) {
    let nav = ui.global::<saito_ui::Nav>();
    let registry = app.borrow().shell.nav.registry();
    let r = registry.clone();
    nav.on_register(move |id, index, kind| Registry::register(&r, &id, index, kind));
    let r = registry.clone();
    nav.on_place(move |id, index, x, y, w, h, enabled| r.borrow_mut().place(&id, index, Rect { x, y, w, h }, enabled));
    let r = registry.clone();
    nav.on_page(move |id, x, y, w, h, content, scroll| r.borrow_mut().page(&id, Rect { x, y, w, h }, content, scroll));
    let r = registry.clone();
    nav.on_list(move |id, rows, pitch, row_height, scroll, row_width| r.borrow_mut().list(&id, rows, pitch, row_height, scroll, row_width));
    nav.on_scrolled(|| {});
    let r = registry.clone();
    nav.on_saved_scroll(move |id| r.borrow().saved_scroll(&id));
    let weak = ui.as_weak();
    ui.global::<saito_ui::SettingsView>().on_scrolled(move |scroll, view_height, content_height, tops| {
        if let Some(ui) = weak.upgrade() {
            let tops: Vec<f32> = tops.iter().collect();
            screens::settings::scrolled(&ui, scroll, view_height, content_height, &tops);
        }
    });

    // What happened, to the app now, or at the next frame if it is in the middle of something.
    fn tell(app: &Rc<RefCell<App>>, input: NavInput) {
        match app.try_borrow_mut() {
            Ok(mut app) => app.input(input),
            Err(_) => WAITING.with(|w| w.borrow_mut().push(input)),
        }
    }
    let a = app.clone();
    nav.on_activate(move |id, index| tell(&a, NavInput::Activate(id.into(), index)));
    let a = app.clone();
    nav.on_step(move |id, index, by| tell(&a, NavInput::Step(id.into(), index, by)));
    let a = app.clone();
    nav.on_choose(move |id, index, choice| tell(&a, NavInput::Choose(id.into(), index, choice)));
    let a = app.clone();
    nav.on_point(move |id, index| tell(&a, NavInput::Point(id.into(), index)));
    let a = app.clone();
    nav.on_hover(move |id, index, on| tell(&a, NavInput::Hover(id.into(), index, on)));
    let a = app.clone();
    nav.on_edit_began(move |_, _, text| tell(&a, NavInput::EditBegan(text.into())));
    nav.on_edit_kept(|text| page::text_entry::keep(&text));
    let a = app.clone();
    nav.on_edited(move |_, _, text| tell(&a, NavInput::Edited(text.into())));
    let a = app.clone();
    nav.on_edit_done(move |_, _, text| tell(&a, NavInput::EditDone(text.into())));
    nav.on_edit_selection(|text, anchor, cursor| ime::sync_selection(&text, anchor, cursor));
    let a = app.clone();
    ui.global::<saito_ui::Shell>().on_touch(move |bit, down| tell(&a, NavInput::Touch(bit, down)));
    let a = app.clone();
    ui.global::<saito_ui::Shell>().on_pad_key(move |bit, x, y, w, h| tell(&a, NavInput::PadKey(bit, Rect { x, y, w, h })));
    let a = app.clone();
    ui.global::<saito_ui::Shell>().on_picture_pointer(move |kind, button, x, y| tell(&a, NavInput::Picture { kind, button, x, y }));
    let a = app.clone();
    ui.global::<saito_ui::Shell>().on_picture_scroll(move |x, y, delta_y| tell(&a, NavInput::PictureScroll { x, y, delta_y }));
    let a = app.clone();
    ui.global::<saito_ui::Shell>().on_quick_shout(move || tell(&a, NavInput::QuickShout));
    let a = app.clone();
    ui.global::<saito_ui::Shell>().on_touch_modern(move |down| tell(&a, NavInput::TouchModern(down)));
    let a = app.clone();
    ui.global::<saito_ui::Shell>().on_touch_back_special(move |down| tell(&a, NavInput::TouchBackSpecial(down)));
    let a = app.clone();
    ui.global::<saito_ui::Shell>().on_apply_update_prompt(move || {
        if let Ok(mut app) = a.try_borrow_mut() {
            app.shell.apply_update_prompt();
        }
    });
    let a = app.clone();
    ui.global::<saito_ui::Shell>().on_dismiss_update_prompt(move || {
        if let Ok(mut app) = a.try_borrow_mut() {
            app.shell.dismiss_update_prompt();
        }
    });
    let sv = ui.global::<saito_ui::SettingsView>();
    let a = app.clone();
    sv.on_touch_select(move |idx| tell(&a, NavInput::TouchLayout(shell::TouchLayoutEdit::Select(idx))));
    let a = app.clone();
    sv.on_touch_toggle_action(move |idx| tell(&a, NavInput::TouchLayout(shell::TouchLayoutEdit::ToggleAction(idx))));
    let a = app.clone();
    sv.on_touch_move(move |landscape, index, dx, dy| tell(&a, NavInput::TouchLayout(shell::TouchLayoutEdit::Move { landscape, index, dx, dy })));
    let a = app.clone();
    sv.on_touch_scale(move |landscape, index, delta| tell(&a, NavInput::TouchLayout(shell::TouchLayoutEdit::Scale { landscape, index, delta })));
    let a = app.clone();
    sv.on_touch_reset(move |landscape| tell(&a, NavInput::TouchLayout(shell::TouchLayoutEdit::Reset { landscape })));
    let a = app.clone();
    sv.on_touch_rotate(move || tell(&a, NavInput::TouchLayout(shell::TouchLayoutEdit::Rotate)));
    let a = app.clone();
    sv.on_touch_commit(move || tell(&a, NavInput::TouchLayout(shell::TouchLayoutEdit::Commit)));
    let a = app.clone();
    sv.on_touch_close(move || tell(&a, NavInput::TouchLayout(shell::TouchLayoutEdit::Close)));
}
