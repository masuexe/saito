//! The live viewer uses the real screen, a disposable profile and a local relay.
use super::{ScreenId, load, replay};
use crate::{
    nav::{Key, Rect, Registry},
    pon_net::{Setup, TICK, spectate::Broadcast},
    screens::RoomAction,
    shell::App,
};
use doja_compat::{
    Game,
    pon::{
        Command,
        session::{Control, Phase},
    },
};
use saito_signaling::{
    spectate::{SpectateDirectory, Visibility},
    testing::Server,
};
use saito_ui::{PlayView, PonPage, PonView};
use slint::ComponentHandle;
use web_time::{Duration, Instant};

#[test]
#[ignore = "requires display, SAITO_PON_SP and disposable SAITO_DATA"]
fn pon_watch_in_window() {
    run(Game::Pon);
}

#[test]
#[ignore = "requires display, SAITO_LON_SP and disposable SAITO_DATA"]
fn lon_watch_in_window() {
    run(Game::Lon);
}

fn run(game: Game) {
    let profile = std::path::PathBuf::from(std::env::var_os("SAITO_DATA").unwrap());
    assert!(profile.read_dir().unwrap().next().is_none());
    let dir = crate::paths::replays();
    assert_eq!(dir, profile.join("replays"));
    assert!(std::env::var_os("SAITO_SIGNAL").is_none());
    crate::select_backend(true).unwrap();
    crate::lang::register_fonts();
    let ui = saito_ui::AppWindow::new().unwrap();
    let mut app = App::new(&ui, true);
    let nav = ui.global::<saito_ui::Nav>();
    let registry = app.shell.nav.registry();
    nav.on_register(move |id, index, kind| Registry::register(&registry, &id, index, kind));
    let registry = app.shell.nav.registry();
    nav.on_place(move |id, index, x, y, w, h, enabled| {
        registry
            .borrow_mut()
            .place(&id, index, Rect { x, y, w, h }, enabled);
    });
    let registry = app.shell.nav.registry();
    let rect = |id| registry.borrow().rect(&Key::new(id, 0)).unwrap();
    let check_bar = || {
        let save = rect("pon.watch.save");
        let settings = rect("pon.watch.settings");
        let leave = rect("pon.watch.leave");
        assert!(save.x >= 0. && save.right() <= settings.x && settings.right() <= leave.x);
        assert!([save, settings, leave].iter().all(|r| r.w > 0. && r.h > 0.));
        for id in [
            "pon.pause",
            "pon.rewind",
            "pon.skip",
            "pon.fire",
            "pon.rematch",
        ] {
            assert!(registry.borrow().rect(&Key::new(id, 0)).is_none());
        }
    };
    let render = |app: &mut App, width, height| {
        ui.window().set_size(slint::LogicalSize::new(width, height));
        for ms in [40, 135] {
            slint::Timer::single_shot(Duration::from_millis(ms), || {
                slint::quit_event_loop().unwrap()
            });
            slint::run_event_loop_until_quit().unwrap();
            app.resized();
        }
    };
    let server = Server::start();
    let url = server.url();
    app.shell.settings.signaling_server = url.clone();
    app.shell.select_game(game.id());
    app.go_now(ScreenId::Pon);
    ui.global::<saito_ui::Shell>().set_loading(false);
    let view = ui.global::<PonView>();
    let play = ui.global::<PlayView>();
    let mut data = load(&app.shell).unwrap().0;
    data.build.hp = 6;
    let setup = Setup {
        builds: [data.build.clone(), data.build],
        seeds: [7, 8],
    };
    let rules = data.rules;
    let mut host = Broadcast::new(&url, "ABC234", "P1", Visibility::Public, 5, game);
    let mut directory = SpectateDirectory::connect(&url);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let now = Instant::now();
        host.poll(now);
        if directory
            .poll(now)
            .unwrap()
            .is_some_and(|rooms| !rooms.is_empty())
        {
            break;
        }
        assert!(now < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    ui.show().unwrap();
    render(&mut app, 1120., 720.);
    app.with_screen(ScreenId::Pon, |s, shell| {
        s.enter_listed_room(shell, "ABC234".into(), RoomAction::Watch, String::new());
    });
    let press =
        |app: &mut App, id| app.with_screen(ScreenId::Pon, |s, shell| s.activate(shell, id, 0));
    let mut now = Instant::now();
    let mut until = |app: &mut App, host: &mut Broadcast, ready: &dyn Fn() -> bool| {
        for _ in 0..400 {
            now += TICK;
            host.poll(Instant::now());
            app.frame(now);
            if ready() {
                return;
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        panic!("stalled on {:?}, {}", view.get_page(), view.get_note());
    };
    until(&mut app, &mut host, &|| play.get_spectators() == 1);
    assert_eq!(view.get_page(), PonPage::Room);
    assert_eq!(play.get_watch_delay(), 5);
    render(&mut app, 1120., 720.);
    host.configure(Visibility::Public, 0);
    assert!(host.start(&rules, &setup));
    until(&mut app, &mut host, &|| {
        view.get_page() == PonPage::Playback
    });
    assert_eq!(play.get_watch_live_state(), 0);
    assert_eq!(play.get_watch_delay(), 0);
    until(&mut app, &mut host, &|| play.get_watch_live_state() == 2);
    for id in [
        "pon.watch.save",
        "pon.pause",
        "pon.skip",
        "pon.rematch",
        "pon.fire",
        "pon.watch.settings",
    ] {
        press(&mut app, id);
    }
    assert!(view.get_battle_menu() && !view.get_watch_has_replay());
    app.with_screen(ScreenId::Pon, |s, shell| {
        s.step(shell, "pon.menu.hp", 0, 1);
        s.step(shell, "pon.menu.chip", 0, 1);
    });
    assert!(view.get_watch_hide_hp());
    assert_eq!(view.get_watch_chip_side(), 1);
    render(&mut app, 390., 844.);

    let mut reference = rules.start(setup.builds.clone(), setup.seeds).unwrap();
    let mut inputs = Vec::new();
    for i in 0..500 {
        let input = match i {
            0 => Control::Confirm,
            40 | 55 => Control::Play(Command {
                buster_held: true,
                ..Default::default()
            }),
            _ => Control::Wait,
        };
        inputs.push([input; 2]);
        reference.step([input; 2]);
        if matches!(reference.phase(), Phase::Finished(_)) {
            break;
        }
    }
    assert!(matches!(reference.phase(), Phase::Finished(_)));
    host.flush(&mut inputs.clone(), true, true, reference.duel().hp());
    until(&mut app, &mut host, &|| play.get_watch_live_state() == 1);
    assert!(!view.get_watch_has_replay());
    until(&mut app, &mut host, &|| view.get_watch_finished());
    assert!(view.get_battle_menu() && view.get_watching());
    assert!(view.get_watch_has_replay() && replay::list(&dir, game).is_empty());
    app.with_screen(ScreenId::Pon, |s, shell| assert!(s.back(shell)));
    assert!(!view.get_battle_menu() && view.get_watching());
    render(&mut app, 390., 844.);
    check_bar();
    render(&mut app, 1120., 720.);
    check_bar();

    let mut next = setup.clone();
    next.seeds = [9, 10];
    assert!(host.start(&rules, &next));
    until(&mut app, &mut host, &|| !view.get_watch_finished());
    assert!(view.get_watch_has_replay() && view.get_watch_hide_hp());
    render(&mut app, 390., 844.);
    check_bar();
    std::fs::File::create_new(&dir).unwrap();
    press(&mut app, "pon.watch.save");
    assert!(view.get_watch_save_failed());
    std::fs::remove_file(&dir).unwrap();
    press(&mut app, "pon.watch.save");
    press(&mut app, "pon.watch.save");
    assert!(view.get_watch_saved() && !view.get_watch_save_failed());
    let files = replay::list(&dir, game);
    assert_eq!(files.len(), 1);
    let mut saved = replay::Playback::read(&rules, &files[0]).unwrap();
    assert_eq!(saved.rows, inputs);
    saved.seek(inputs.len());
    assert_eq!(saved.game, reference);
    assert!(host.start(&rules, &setup));
    until(&mut app, &mut host, &|| !view.get_watch_has_replay());
    assert!(view.get_watching() && !view.get_watch_saved());
    press(&mut app, "pon.watch.settings");
    host.configure(Visibility::Off, 0);
    until(&mut app, &mut host, &|| !view.get_watching());
    assert_eq!(view.get_page(), PonPage::Hub);
    assert_eq!(view.get_note(), play.get_watch_disabled());
    assert!(!view.get_battle_menu() && !view.get_watch_hide_hp());
    assert_eq!(play.get_spectators(), 0);
    assert_eq!(play.get_watch_live_state(), 0);
    ui.hide().unwrap();
}
