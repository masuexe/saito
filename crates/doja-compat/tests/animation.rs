use doja_compat::{
    Game, ImageBank, ScratchPad,
    animation::{AnimationBank, Cell, Surface},
};

#[test]
#[ignore = "requires SAITO_PON_SP and SAITO_LON_SP sample paths"]
fn local_timelines() {
    let cell = Cell::new(1, 1).unwrap();
    for (game, var) in [(Game::Pon, "SAITO_PON_SP"), (Game::Lon, "SAITO_LON_SP")] {
        let bytes = std::fs::read(std::env::var_os(var).unwrap()).unwrap();
        for data in [&bytes[..], &bytes[bytes.len() - game.payload_len()..]] {
            let sp = ScratchPad::open(data).unwrap();
            let bank = AnimationBank::read(&sp).unwrap();
            assert_eq!(bank.game(), game);
            let images = ImageBank::read(&sp).unwrap();
            assert!(Surface::new(&bank, &images).is_some());
            let moves = bank.motions();
            let counts = (
                bank.table_count(),
                bank.sequence_count(),
                bank.step_count(),
                moves.len(),
            );
            let cases: &[(usize, usize)] = match game {
                Game::Pon => {
                    assert_eq!(counts, (56, 254, 1657, 22));
                    assert_eq!(bank.cut_count(), 903);
                    assert_eq!(moves[20].frame_at(24), Some(4));
                    assert_eq!(moves[20].frame_at(25), Some(5));
                    &[
                        (5, 8),
                        (12, 3),
                        (16, 4),
                        (17, 6),
                        (18, 8),
                        (19, 14),
                        (20, 27),
                    ]
                }
                Game::Lon => {
                    assert_eq!(counts, (70, 712, 10025, 331));
                    assert!(matches!(bank.cut_count(), 1155 | 1156));
                    assert_eq!(moves[15].frame_at(usize::MAX), Some(0));
                    &[
                        (7, 8),
                        (8, 3),
                        (10, 5),
                        (11, 6),
                        (12, 7),
                        (13, 14),
                        (20, 9),
                        (21, 10),
                    ]
                }
            };
            for &(id, ticks) in cases {
                assert_eq!(moves[id].ticks(), ticks, "{game:?} move {id}");
            }
            for (id, motion) in moves.iter().enumerate() {
                for tick in 0..motion.ticks() {
                    let normal = bank.pose(id, tick, cell, false).unwrap();
                    let mirrored = bank.pose(id, tick, cell, true).unwrap();
                    for (a, b) in normal.zip(mirrored) {
                        assert_eq!(a.source, b.source);
                        assert_eq!(a.position[0] + b.position[0] + i32::from(a.source[2]), 120);
                        assert_eq!(a.position[1], b.position[1]);
                        assert_ne!(a.flip_x, b.flip_x);
                        assert_eq!(a.flip_y, b.flip_y);
                    }
                }
                assert_eq!(
                    motion.frame_at(motion.ticks()),
                    motion.looping().then_some(0)
                );
            }
        }
    }
}

mod common;
use common::{archive, fixture};
use doja_compat::animation::{Field, Panel};

fn words(values: &[i32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

// All sheets have one transparent pixel followed by one opaque pixel.
// Deliberately overhang the source on both axes.
fn synthetic(game: Game, cut: i32, layer: i32) -> Vec<u8> {
    synthetic_with_shot(game, cut, layer, 2, 0)
}

fn synthetic_with_shot(game: Game, cut: i32, layer: i32, motion: u8, delay: u8) -> Vec<u8> {
    let mut sp = fixture(game);
    let base = if game == Game::Pon { 3544 } else { 3664 };
    let animated = game.image_counts()[0];
    let mut sprite = words(&[1, 0, 0, 3, 2, -1, -2, 2]);
    sprite.extend(words(&[2, cut, 0, 1, -1, 0, 0]).repeat(2));
    let mut panels = words(&[16]);
    for i in 0..16 {
        panels.extend(words(&[1, 0, 1, 1, i, if i % 10 == 1 { 24 } else { 0 }]));
    }
    let fixed = words(&[1, 0, 0, 0, 0, 0, 0]);
    let mut tables = words(&[sprite.len() as i32]).repeat(animated);
    tables.extend(words(&[panels.len() as i32]));
    tables.extend(words(&[fixed.len() as i32]).repeat(13));
    tables.extend(sprite.repeat(animated));
    tables.extend(panels);
    tables.extend(fixed.repeat(13));
    let zipped = archive(&tables, true);
    sp[..4].copy_from_slice(&(zipped.len() as u32).to_be_bytes());
    sp.splice(base..base + 4, zipped);
    let mut pos = base
        + sp[..16]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|v| u32::from_be_bytes(*v) as usize)
            .sum::<usize>();
    let mut append = |entry: usize, bytes: Vec<u8>| {
        sp[entry * 4..entry * 4 + 4].copy_from_slice(&(bytes.len() as u32).to_be_bytes());
        sp[pos..pos + bytes.len()].copy_from_slice(&bytes);
        pos += bytes.len();
    };
    match game {
        Game::Pon => {
            let mut tips = vec![0; 213 * 8];
            tips[7] = 9;
            tips[15] = 10;
            let mut attacks = vec![0; 265 * 8];
            attacks[9 * 8] = delay | 0xc0;
            attacks[9 * 8 + 3] = motion;
            attacks[10 * 8 + 3] = 3;
            append(23, archive(&tips, false));
            append(24, archive(&attacks, true));
            let mut actions = [0, 1, layer as u8, 1, 0, 0, 0, 0].repeat(22);
            actions[1] = 0; // Only the idle action loops.
            append(26, actions);
            append(36, archive(&[1, 2, 1, 0, 1, 0, 0, 0].repeat(45), false));
        }
        Game::Lon => append(
            41,
            archive(
                &words(&[
                    4,
                    1,
                    layer,
                    0,
                    1,
                    1 << 13,
                    0,
                    1,
                    2 << 13,
                    0,
                    4,
                    1 << 15,
                    2 | (3 << 15) | (1 << 28),
                ]),
                false,
            ),
        ),
    }
    sp.truncate(game.payload_len());
    sp
}

#[test]
fn clipped_transparent_flipped_and_blank_layers() {
    let data = synthetic(Game::Lon, 0, 0);
    let pad = ScratchPad::open(&data).unwrap();
    let bank = AnimationBank::read(&pad).unwrap();
    let sheets = ImageBank::read(&pad).unwrap();
    let mut surface = Surface::new(&bank, &sheets).unwrap();
    let back = [9; 4];
    let ink = [1, 2, 3, 255];
    for (id, col, mirror, x, y) in [
        (0, 0, false, 0, 104),
        (0, 5, true, 239, 104),
        (1, 0, false, 3, 104),
        (1, 0, true, 36, 104),
        (2, 0, false, 0, 107),
    ] {
        let cell = Cell::new(col, 0).unwrap();
        surface.clear(back);
        assert!(surface.draw_motion(id, 0, cell, mirror));
        assert_eq!(surface.pixels()[y * 240 + x], ink);
        assert_eq!(surface.pixels().iter().filter(|&&p| p != back).count(), 1);
        surface.clear(back);
        assert!(surface.draw_motion(id, 1, cell, mirror));
        assert!(surface.pixels().iter().all(|&p| p == back));
        assert!(!surface.draw_motion(id, 2, cell, mirror));
    }
}

#[test]
fn panel_sides_bottom_edge_and_terrain() {
    let data = synthetic(Game::Pon, 0, 0);
    let pad = ScratchPad::open(&data).unwrap();
    let bank = AnimationBank::read(&pad).unwrap();
    let sheets = ImageBank::read(&pad).unwrap();
    let mut surface = Surface::new(&bank, &sheets).unwrap();
    assert!(Panel::new(true, 8).is_none());
    assert!(Cell::new(6, 0).is_none() && Cell::new(0, 3).is_none());
    let mut field = Field::default();
    field.0[0][0] = Panel::new(false, -1).unwrap();
    field.0[2][5] = Panel::new(true, 7).unwrap();
    surface.draw_field(&field, [8; 4]);
    let ink = [1, 2, 3, 255];
    for (x, y) in [
        (0, 105),
        (43, 105),
        (130, 105),
        (133, 105),
        (209, 153),
        (1, 177),
        (211, 177),
    ] {
        assert_eq!(surface.pixels()[240 * y + x], ink);
    }
    assert_eq!(surface.pixels()[240 * 105 + 2], [8; 4]);
    assert_eq!(surface.pixels()[240 * 129 + 1], [8; 4]);
    assert_eq!(surface.pixels()[240 * 104], [0; 4]);
    let other = fixture(Game::Lon);
    let other = ImageBank::read(&ScratchPad::open(&other).unwrap()).unwrap();
    assert!(Surface::new(&bank, &other).is_none());
}

#[test]
fn waits_and_repeats_wrap_at_the_loop_boundary() {
    let data = synthetic(Game::Pon, 0, 0);
    let bank = AnimationBank::read(&ScratchPad::open(&data).unwrap()).unwrap();
    let motion = &bank.motions()[0];
    assert_eq!(motion.ticks(), 7);
    assert_eq!(
        (0..9)
            .map(|i| motion.frame_at(i).unwrap())
            .collect::<Vec<_>>(),
        [0, 0, 1, 0, 1, 1, 1, 0, 0]
    );
}

#[test]
fn reject_corrupt_tables_without_disabling_images() {
    for game in [Game::Pon, Game::Lon] {
        let mut truncated = synthetic(game, 0, 0);
        truncated[..4].copy_from_slice(&38u32.to_be_bytes());
        assert!(AnimationBank::read(&ScratchPad::open(&truncated).unwrap()).is_err());
        for (cut, layer) in [(-2, 0), (1, 0), (0, game.image_counts()[0] as i32)] {
            let data = synthetic(game, cut, layer);
            let pad = ScratchPad::open(&data).unwrap();
            assert!(AnimationBank::read(&pad).is_err());
            assert!(ImageBank::read(&pad).is_ok());
        }
    }
}

#[test]
fn four_layers_keep_packed_order_and_share_the_tick() {
    let data = synthetic(Game::Lon, 0, 0);
    let pad = ScratchPad::open(&data).unwrap();
    let bank = AnimationBank::read(&pad).unwrap();
    let cell = Cell::new(0, 0).unwrap();
    assert_eq!(bank.motions()[3].layers(), 4);
    let pose = bank
        .pose(3, 0, cell, false)
        .unwrap()
        .map(|b| (b.table, b.flip_x))
        .collect::<Vec<_>>();
    assert_eq!(pose, [(0, false), (1, false), (2, false), (3, true)]);
    let images = ImageBank::read(&pad).unwrap();
    let mut surface = Surface::new(&bank, &images).unwrap();
    assert!(surface.draw_motion(3, 0, cell, false));
    assert_eq!(surface.pixels()[104 * 240], [1, 2, 3, 255]);
    assert_eq!(surface.pixels()[104 * 240 + 3], [1, 2, 3, 255]);
}

#[test]
fn player_uses_imported_shot_wait_and_rejects_bad_motion_references() {
    use doja_compat::pon::{Arena, Input, Player, Shot};
    let load = |motion, delay| {
        let data = synthetic_with_shot(Game::Pon, 0, 0, motion, delay);
        let sp = ScratchPad::open(&data).unwrap();
        let bank = AnimationBank::read(&sp).unwrap();
        Player::read(&sp, &bank)
    };
    assert!(load(22, 0).is_err());
    assert!(load(0, 0).is_err());
    assert!(load(3, 7).is_err());
    let mut player = load(4, 2).unwrap();
    let mut arena = Arena::default();
    let hold = Input {
        buster_held: true,
        ..Input::default()
    };
    player.step(&mut arena, hold);
    for t in 0..7 {
        let frame = player.step(&mut arena, Input::default());
        assert_eq!((frame.motion, frame.tick), (4, t));
        assert_eq!(frame.fired, (t == 2).then_some(Shot::Normal));
    }
    assert_eq!(player.step(&mut arena, Input::default()).motion, 0);
    for _ in 0..38 {
        player.step(&mut arena, hold);
    }
    let charged = player.step(&mut arena, Input::default());
    assert_eq!((charged.motion, charged.fired), (3, Some(Shot::Charged)));
}
