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
