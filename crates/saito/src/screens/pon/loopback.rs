//! Two real RTC links, a late spectator and a file replay in one process.
use super::{
    replay::{Playback, Tape},
    resources::Resources,
};
use crate::pon_net::{
    Room, TICK,
    spectate::{Broadcast, Watch},
};
use doja_compat::pon::{
    Command, Outcome,
    session::{Control, Phase, Session},
};
use saito_rtc::{Config, Link};
use saito_signaling::{spectate::Visibility, testing::Server};
use web_time::{Duration, Instant};

#[test]
#[ignore = "requires SAITO_PON_SP and local loopback networking"]
fn pon_invite_watch_and_record() {
    run("SAITO_PON_SP", "SAITO_PON_ALT_SP");
}
#[test]
#[ignore = "requires SAITO_LON_SP and local loopback networking"]
fn lon_invite_watch_and_record() {
    run("SAITO_LON_SP", "SAITO_LON_SP");
}
fn run(first: &str, second: &str) {
    let load = |var| {
        let bytes = std::fs::read(
            std::env::var_os(var)
                .or_else(|| std::env::var_os(first))
                .unwrap(),
        )
        .unwrap();
        Resources::read(&bytes, &[]).unwrap().0
    };
    let mut a = load(first);
    let mut b = load(second);
    let lon = first == "SAITO_LON_SP";
    if lon {
        use doja_compat::pon::folder::{Folder, Limits};
        assert_eq!(a.rules.game(), doja_compat::Game::Lon);
        for resources in [&mut a, &mut b] {
            let slots = *resources.build.folder.slots();
            let regular = slots.iter().position(|c| c.id == 15).unwrap();
            resources.build.folder = Folder::new(
                resources.rules.catalog(),
                slots,
                Some(regular),
                Limits {
                    memory: 99,
                    ..Default::default()
                },
            )
            .unwrap();
        }
    }
    // Only the host has Custom +1. The late spectator and the replay must
    // recover both players' hand sizes from the transmitted builds.
    a.build.navicust = a.rules.navicust.equip(a.build.navicust, 0).unwrap();
    a.build.hp = 6;
    b.build.hp = 6;
    let server = Server::start();
    let url = server.url();
    let config = Config {
        loopback: true,
        ..Default::default()
    };
    let mut host = Room::new(
        Link::create_room(&url, config.clone()),
        a.rules.clone(),
        a.build,
        false,
    )
    .unwrap();
    let start = Instant::now();
    let code = loop {
        host.poll(Instant::now()).unwrap();
        if let Some(code) = host.code() {
            break code.to_string();
        }
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(5));
    };
    host.broadcast = Some(Broadcast::new(
        &url,
        &code,
        "Lan",
        Visibility::Public,
        0,
        a.rules.game(),
    ));
    use crate::screens::play::{
        spectate::DirectoryClient,
        watch::{resolve_room_game, room_is_joinable, visible_rooms},
    };
    let mut directory = DirectoryClient::default();
    directory.open(&url);
    let game = a.rules.game().id();
    loop {
        let now = Instant::now();
        host.poll(now).unwrap();
        directory.poll(now);
        if let Some(room) = visible_rooms(directory.rooms(), Some(game), true).first() {
            assert_eq!(room.code, code);
            assert_eq!(room.meta.names[0], "Lan");
            assert!(room_is_joinable(room));
            assert_eq!(
                resolve_room_game(None, &code, directory.rooms()),
                Some(game)
            );
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "missing public room {:?}",
            directory.rooms()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut saw_card = false;
    let guest = Room::new(
        Link::join_room(&url, &code, config).unwrap(),
        b.rules.clone(),
        b.build,
        true,
    )
    .unwrap();
    let mut peers = [host, guest];
    let mut frames = [0usize; 2];
    let mut due = Instant::now();
    let mut seen: [Vec<[Control; 2]>; 2] = Default::default();
    let mut watch: Option<Watch> = None;
    let mut watched = Vec::new();
    let mut interrupted = false;
    let mut game: Option<Session> = None;
    loop {
        let now = Instant::now();
        assert!(
            now - start < Duration::from_secs(20),
            "peers {frames:?}, spectator {:?}",
            game.as_ref().map(Session::phase)
        );
        for i in 0..2 {
            let room = &mut peers[i];
            room.poll(now).unwrap();
            if now >= due && room.game().is_some() && !room.done() {
                // One input pair every 62 ms. Both busters must delete on
                // the same tick regardless of peer startup skew.
                let key = match (lon, frames[i]) {
                    (true, 0) => Control::Trance,
                    (true, 1) => Control::Pick(0),
                    (true, 2) | (false, 0) => Control::Confirm,
                    (true, 60 | 75) | (false, 3 | 18) => Control::Play(Command {
                        buster_held: true,
                        ..Default::default()
                    }),
                    _ => Control::Wait,
                };
                if room.tick(key, now).unwrap() {
                    frames[i] += 1;
                }
            }
            seen[i].extend(room.drain_confirmed());
        }
        if !saw_card {
            directory.poll(now);
            if let Some(card) = directory.rooms().first().and_then(|r| r.card) {
                assert_eq!(card.hp, [6, 6]);
                assert!(card.score.is_none() && card.round.is_none());
                saw_card = true;
                directory.close();
                peers[0]
                    .broadcast
                    .as_mut()
                    .unwrap()
                    .configure(Visibility::CodeOnly, 0);
            }
        }
        if seen[0].len() >= 8 && watch.is_none() {
            watch = Some(Watch::connect(&url, &code).unwrap());
        }
        if let Some(w) = &mut watch {
            if let Some(setup) = w.poll(&b.rules, now).unwrap() {
                game = Some(b.rules.start(setup.builds, setup.seeds).unwrap());
            }
            if now >= due
                && let Some(g) = &mut game
            {
                w.tick(g, |pair| watched.push(pair));
                // Resume with buffered input still present. The relay cursor must
                // neither duplicate these ticks on the tape nor skip later ones.
                if !interrupted && !watched.is_empty() {
                    assert!(!w.stream.frames.is_empty());
                    w.force_reconnect(now);
                    assert_eq!(w.live_state(now), 3);
                    interrupted = true;
                }
            }
            if w.finished() && !w.is_reconnecting() && peers.iter().all(Room::done) {
                break;
            }
        }
        if now >= due {
            due += TICK;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    let settled = game.unwrap();
    assert!(saw_card);
    assert!(interrupted);
    assert_eq!(settled.phase(), Phase::Finished(Outcome::Right));
    assert_eq!(settled.duel().hp(), [0, 0]);
    assert_eq!(
        settled
            .selections()
            .each_ref()
            .map(|s| s.hand.slots().len()),
        [6, 5]
    );
    if lon {
        assert_eq!(settled.duel().forms().map(|f| f.element), [2, 2]);
    }
    assert_eq!(seen[0], seen[1]);
    assert_eq!(watched, seen[0]);
    for room in &peers {
        assert_eq!(room.settled_game(), Some(&settled));
    }
    let setup = peers[0].setup().unwrap();
    let mut tape = Tape::new(&a.rules, &setup.builds, setup.seeds);
    for pair in &watched {
        tape.push(*pair);
    }
    let dir = tempfile::tempdir().unwrap();
    tape.save(dir.path()).unwrap();
    let mut replay = Playback::read(
        &b.rules,
        &super::replay::list(dir.path(), b.rules.game())[0],
    )
    .unwrap();
    replay.seek(seen[0].len());
    assert_eq!(replay.game, settled);

    // Both players must explicitly request the next round. The spectator
    // stays connected and receives the same new setup as both peers.
    let old_seeds = setup.seeds;
    let mut next = [None, None, None];
    peers[1].rematch();
    let deadline = Instant::now() + Duration::from_secs(6);
    while next.iter().any(Option::is_none) {
        let now = Instant::now();
        assert!(now < deadline, "rematch not received by all participants");
        for i in 0..2 {
            if let Some(setup) = peers[i].poll(now).unwrap() {
                next[i] = Some(setup);
            }
        }
        if peers[0].rematch_status() == (false, true) {
            peers[0].rematch();
        }
        if let Some(setup) = watch.as_mut().unwrap().poll(&b.rules, now).unwrap() {
            next[2] = Some(setup);
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    assert_eq!(next[0], next[1]);
    assert_eq!(next[0], next[2]);
    assert_ne!(next[0].as_ref().unwrap().seeds, old_seeds);
    assert!(
        peers
            .iter()
            .all(|r| r.game().unwrap().phase() == Phase::Custom)
    );
}
