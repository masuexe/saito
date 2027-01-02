use doja_compat::{
    ScratchPad,
    animation::AnimationBank,
    pon::{Arena, Direction, Input, Player, Shot, State},
};

#[test]
#[ignore = "requires SAITO_PON_SP and SAITO_LON_SP sample paths"]
fn local_player_trace() {
    let load = |var| std::fs::read(std::env::var_os(var).unwrap()).unwrap();
    let bytes = load("SAITO_PON_SP");
    let lon = load("SAITO_LON_SP");
    let other = ScratchPad::open(&lon).unwrap();
    let other_bank = AnimationBank::read(&other).unwrap();
    let original = ScratchPad::open(&bytes).unwrap();
    let raw = &bytes[bytes.len() - original.game().payload_len()..];
    for data in [&bytes[..], raw] {
        let sp = ScratchPad::open(data).unwrap();
        let bank = AnimationBank::read(&sp).unwrap();
        assert!(Player::read(&sp, &other_bank).is_err());
        assert!(Player::read(&other, &bank).is_err());
        let mut player = Player::read(&sp, &bank).unwrap();
        let mut arena = Arena::default();
        // Same action order as the isolated JVM trace with one-step poses.
        for t in 0..=34 {
            let input = Input {
                direction: (t == 0).then_some(Direction::Right),
                buster_held: t == 0,
                hit: matches!(t, 4 | 33 | 34),
            };
            let frame = player.step(&mut arena, input);
            assert_eq!(frame.cell.coordinates(), [if t == 0 { 1 } else { 2 }, 1]);
            assert_eq!(frame.fired, (t == 2).then_some(Shot::Normal));
            assert_eq!(frame.hit, matches!(t, 4 | 34));
            let (state, motion) = match t {
                0 => (State::Moving(Direction::Right), 0),
                2 => (State::Firing(Shot::Normal), 2),
                4..=20 | 34 => (State::Hurt, 1),
                _ => (State::Idle, 0),
            };
            assert_eq!(
                (frame.state, frame.motion, frame.tick),
                (state, motion, 0),
                "update {t}"
            );
            assert!(
                bank.pose(frame.motion, frame.tick, frame.cell, true)
                    .unwrap()
                    .next()
                    .is_some()
            );
        }
    }

    // Corrupt only the attack archives, leaving offsets and motion data intact.
    for entry in [23, 24] {
        let mut broken = raw.to_vec();
        let offset = 3544
            + raw[..entry * 4]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|v| u32::from_be_bytes(*v) as usize)
                .sum::<usize>();
        broken[offset] ^= 0xff;
        let sp = ScratchPad::open(&broken).unwrap();
        let bank = AnimationBank::read(&sp).unwrap();
        assert!(Player::read(&sp, &bank).is_err());
    }
}

#[test]
#[ignore = "requires SAITO_PON_SP"]
fn imported_attacks_match_jvm() {
    use doja_compat::animation::Panel;
    use doja_compat::pon::{Command, Duel, Fighter, Outcome};
    let data = std::fs::read(std::env::var_os("SAITO_PON_SP").unwrap()).unwrap();
    let pad = ScratchPad::open(&data).unwrap();
    let bank = AnimationBank::read(&pad).unwrap();
    let default = Command::default();
    let fighter = Fighter {
        hp: 100,
        attack_level: 1,
        chips: vec![],
    };
    for (hold, level, terrain, hp, after) in [
        (1, 1, 1, 100, 99),
        (38, 1, 1, 100, 90),
        (38, 5, 7, 100, 75),
        (38, 1, 1, 3, 0),
    ] {
        let mut duel = Duel::read(
            &pad,
            &bank,
            [
                Fighter {
                    attack_level: level,
                    ..fighter.clone()
                },
                Fighter {
                    hp,
                    ..fighter.clone()
                },
            ],
        )
        .unwrap();
        duel.arena.field.0[1][4] = Panel::new(true, terrain).unwrap();
        for _ in 0..hold {
            duel.step([
                Command {
                    buster_held: true,
                    ..default
                },
                default,
            ])
            .unwrap();
        }
        let start = duel.step([default; 2]).unwrap();
        assert_eq!(start.hp, [100, hp]);
        let impact = duel.step([default; 2]).unwrap();
        assert_eq!(impact.hp, [100, after]);
        assert!(!impact.frames[1].hit);
        assert_eq!(impact.outcome, (after == 0).then_some(Outcome::Left));
    }

    for (id, damage) in [(2, 40), (3, 80), (4, 120)] {
        let mut duel = Duel::read(
            &pad,
            &bank,
            [
                Fighter {
                    chips: vec![id],
                    ..fighter.clone()
                },
                Fighter {
                    hp: 200,
                    ..fighter.clone()
                },
            ],
        )
        .unwrap();
        for tick in 0..=8 {
            let f = duel
                .step([
                    Command {
                        use_chip: tick == 0,
                        ..default
                    },
                    default,
                ])
                .unwrap();
            assert_eq!(f.frames[0].fired, (tick == 4).then_some(Shot::Chip(id)));
            assert_eq!(f.hp[1], if tick < 7 { 200 } else { 200 - damage });
            assert_eq!(f.frames[1].hit, tick == 7);
            if tick == 7 {
                assert_eq!(f.frames[1].invulnerable, 30);
            }
            if tick == 8 {
                assert_eq!(f.frames[0].state, State::Idle);
            }
        }
    }
}

#[test]
#[ignore = "requires SAITO_PON_SP"]
fn imported_catalog_and_regular() {
    use doja_compat::pon::folder::*;
    let data = std::fs::read(std::env::var_os("SAITO_PON_SP").unwrap()).unwrap();
    let sp = ScratchPad::open(&data).unwrap();
    let catalog = Catalog::read(&sp).unwrap();
    let programs = doja_compat::pon::programs::Programs::read(&sp).unwrap();
    assert_eq!(
        programs.resolve(&[1, 2, 3].map(|code| Chip { id: 2, code })),
        [181]
    );
    assert_eq!(catalog.entries().len(), 179);
    assert_eq!(
        catalog
            .entries()
            .iter()
            .map(|info| info.codes.len())
            .sum::<usize>(),
        507
    );
    assert_eq!(catalog.info(2).unwrap().power, 40);
    let slots = std::array::from_fn(|i| {
        let id = if i == 3 { 81 } else { i as u8 + 2 };
        Chip {
            id,
            code: catalog.info(id).unwrap().codes[0],
        }
    });
    let folder = Folder::new(&catalog, slots, Some(3), Limits::default()).unwrap();
    assert_eq!(folder.hand(721).slots()[0], Some(slots[3]));
}

#[test]
#[ignore = "requires SAITO_PON_SP"]
fn custom_screen_through_battle_and_refill() {
    use doja_compat::pon::{Command, folder::*, session::*};
    let data = std::fs::read(std::env::var_os("SAITO_PON_SP").unwrap()).unwrap();
    let sp = ScratchPad::open(&data).unwrap();
    let bank = AnimationBank::read(&sp).unwrap();
    let catalog = Catalog::read(&sp).unwrap();
    let folder = catalog.starter().unwrap();
    let build = Build {
        navicust: Default::default(),
        folder,
        hp: 500,
        attack_level: 1,
    };
    let mut s = Session::read(&sp, &bank, [build.clone(), build], [721, 722]).unwrap();
    assert_eq!(s.phase(), Phase::Custom);
    s.step([Control::Pick(0), Control::Pick(1)]);
    let left = s.selections()[0].preview(s.programs())[0];
    s.step([Control::Confirm, Control::Wait]);
    assert!(s.selections()[0].ready());
    s.step([Control::Undo, Control::Add]);
    assert_eq!(s.phase(), Phase::Battle);
    assert_eq!(s.duel().next_chips(), [Some(left), None]);
    let mut restored = s.clone();
    for tick in 0..GAUGE_MAX {
        let mut input = [Control::Wait; 2];
        if tick == 0 {
            input[0] = Control::Play(Command {
                use_chip: true,
                ..Command::default()
            });
        }
        if tick == 127 {
            input[1] = Control::Custom;
        }
        assert_eq!(s.step(input), restored.step(input));
    }
    assert_eq!(s, restored);
    assert_eq!(s.duel().next_chips(), [None, None]);
    assert_eq!(s.gauge(), 128);
    s.step([Control::Custom, Control::Wait]);
    assert_eq!(s.phase(), Phase::Custom);
    assert_eq!(s.selections()[0].hand.remaining(), 24);
    assert_eq!(s.selections()[1].hand.remaining(), 23);
    assert_eq!(s.selections()[1].hand.slots().len(), 6);
}

#[test]
#[ignore = "requires SAITO_PON_SP"]
fn sword_reach_program_and_recovery() {
    use doja_compat::pon::{Command, Duel, Fighter};
    let data = std::fs::read(std::env::var_os("SAITO_PON_SP").unwrap()).unwrap();
    let sp = ScratchPad::open(&data).unwrap();
    let bank = AnimationBank::read(&sp).unwrap();
    let wait = Command::default();
    let chip = Command {
        use_chip: true,
        ..wait
    };
    let forward = [
        Command {
            direction: Some(Direction::Right),
            ..wait
        },
        Command {
            direction: Some(Direction::Left),
            ..wait
        },
    ];
    for (id, steps, damage) in [
        (39, 0, 0),
        (39, 2, 80),
        (40, 2, 80),
        (41, 1, 80),
        (41, 0, 0),
        (187, 1, 400),
        (181, 0, 300),
    ] {
        let make = |chip| Fighter {
            hp: 500,
            attack_level: 1,
            chips: vec![chip],
        };
        let mut duel = Duel::read(&sp, &bank, [make(id), make(94)]).unwrap();
        if steps > 0 {
            duel.step([forward[0], if steps == 2 { forward[1] } else { wait }]);
            duel.step([wait; 2]);
        }
        duel.step([chip, wait]);
        for _ in 0..24 {
            duel.step([wait; 2]);
        }
        assert_eq!(duel.hp(), [500, 500 - damage], "chip {id}");
        duel.step([wait, chip]);
        assert_eq!(duel.hp()[1], (550 - damage).min(500));
    }
}

#[test]
#[ignore = "requires SAITO_PON_SP, optionally SAITO_PON_ALT_SP of the other language"]
fn portable_build_and_rules() {
    use doja_compat::pon::session::{Build, Rules};
    let load = |file| {
        let bytes = std::fs::read(file).unwrap();
        let sp = ScratchPad::open(&bytes).unwrap();
        Rules::read(&sp, &AnimationBank::read(&sp).unwrap()).unwrap()
    };
    let rules = load(std::env::var_os("SAITO_PON_SP").unwrap());
    let supported: Vec<_> = (2..=208).filter(|&id| rules.supports(id)).collect();
    assert_eq!(supported.iter().filter(|&&id| id <= 180).count(), 35);
    assert_eq!(supported.iter().filter(|&&id| id > 180).count(), 9);
    let local = Build {
        navicust: Default::default(),
        folder: rules.catalog().starter().unwrap(),
        hp: 500,
        attack_level: 3,
    };
    let bytes = local.encode();
    assert_eq!(Build::decode(&rules, &bytes), Some(local.clone()));
    assert!(Build::decode(&rules, &bytes[..63]).is_none());
    for (i, v) in [(1, 0xff), (2, 6), (3, 30), (4, 0), (5, 0)] {
        let mut bad = bytes;
        bad[i] = v;
        assert_eq!(Build::decode(&rules, &bad), None);
    }
    if let Some(path) = std::env::var_os("SAITO_PON_ALT_SP") {
        let other = load(path);
        assert_ne!(
            rules.catalog().entries()[0].name,
            other.catalog().entries()[0].name
        );
        assert_eq!(rules.fingerprint(), other.fingerprint());
        let builds = [local, Build::decode(&other, &bytes).unwrap()];
        assert_eq!(
            rules.start(builds.clone(), [1, 2]),
            other.start(builds, [1, 2])
        );
    }
}
