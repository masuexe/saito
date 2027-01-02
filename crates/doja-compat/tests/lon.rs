mod common;

use doja_compat::{
    Game, ScratchPad,
    animation::AnimationBank,
    lon::{BattleData, Catalog, Chip, Class},
};

// Made-up rows with real table sizes. Keep the data archives independent of the media.
fn fixture(edit: impl FnOnce(&mut [Vec<u8>])) -> Vec<u8> {
    let mut entries = vec![vec![]; 42];
    entries[20] = [0, 2, 2, 2, 0, 3, 2, 1, 0, 0, 1, 6].repeat(41);
    entries[21] = vec![0, 100, 1, 100];
    for id in 2..=227 {
        for code in 1..=if id <= 132 { 3 } else { 2 } {
            entries[21].extend([id, code]);
        }
    }
    entries[21].extend([0, 0]);
    entries[22] = vec![0; 270 * 16];
    for name in entries[22].as_chunks_mut::<16>().0 {
        name[..4].copy_from_slice(b"test");
    }
    entries[23] = vec![0; 271 * 12];
    for id in 2..=230 {
        entries[23][id * 12 + 7] = if id < 166 {
            1
        } else if id < 222 {
            2
        } else {
            3
        };
    }
    entries[23][32..36].copy_from_slice(&(366u32 << 18).to_be_bytes());
    entries[24] = vec![0; 367 * 8];
    entries[24][366 * 8 + 4..].copy_from_slice(&((324u32 << 12) | (0x3ff << 21)).to_be_bytes());
    entries[25] = vec![0; 325 * 12];
    entries[25][324 * 12 + 8..].copy_from_slice(&((467u32 << 22) | 184).to_be_bytes());
    entries[39] = vec![0; 185 * 8];
    entries[39][184 * 8..184 * 8 + 4]
        .copy_from_slice(&((361u32 << 21) | (300 << 12) | 19).to_be_bytes());
    edit(&mut entries);
    let mut sp = common::fixture(Game::Lon);
    let mut offset = 3664
        + sp[..16]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&n| u32::from_be_bytes(n) as usize)
            .sum::<usize>();
    for i in [20, 21, 22, 23, 24, 25, 39] {
        let data = if i < 22 {
            std::mem::take(&mut entries[i])
        } else {
            common::archive(&entries[i], i % 2 == 0)
        };
        sp[i * 4..i * 4 + 4].copy_from_slice(&(data.len() as u32).to_be_bytes());
        sp[offset..offset + data.len()].copy_from_slice(&data);
        offset += data.len();
    }
    sp
}

#[test]
fn wide_ids_and_folder_boundaries() {
    let bytes = fixture(|_| {});
    let data = BattleData::read(&ScratchPad::open(&bytes).unwrap()).unwrap();
    let catalog = &data.catalog;
    assert_eq!(
        catalog.lookup(Chip { id: 2, code: 1 }).unwrap().attack_id,
        366
    );
    assert!(catalog.lookup(Chip { id: 2, code: 100 }).is_none());
    assert_eq!(catalog.tip(227).unwrap().folder_class(), Some(Class::Giga));
    assert_eq!(catalog.tip(228).unwrap().folder_class(), None);
    assert_eq!(catalog.tip(270).unwrap().name, None);
    assert!(catalog.tip(271).is_none());
    assert_eq!(catalog.recipes()[0].result, 262);
    let attack = data.attack_for(2).unwrap();
    assert_eq!((attack.stop_time, attack.pattern_id), (0x2ff, 324));
    let params = data.patterns()[324].params;
    assert_eq!((params[8], params[11]), (184, 467));
    let path = data.trajectories()[184];
    assert_eq!(path.follow_up, [300, 361]);
    assert_eq!(path.speed, [19, 0]);
}

#[test]
fn reject_bad_references_and_keep_media_separate() {
    assert!(Catalog::read(&ScratchPad::open(&common::fixture(Game::Pon)).unwrap()).is_err());
    let reject = |edit: fn(&mut [Vec<u8>])| {
        let bytes = fixture(edit);
        assert!(BattleData::read(&ScratchPad::open(&bytes).unwrap()).is_err());
    };
    reject(|e| e[20][3] = 255);
    reject(|e| e[20][11] = 7);
    reject(|e| e[21][7] = 1);
    reject(|e| e[21][4] = 228);
    reject(|e| e[22][0] = 0);
    reject(|e| e[23][32] = 7);
    reject(|e| e[24][2..4].copy_from_slice(&331u16.to_be_bytes()));
    reject(|e| e[24][366 * 8 + 6] |= 0x10);
    reject(|e| e[25][324 * 12 + 11] = 185);
    reject(|e| e[39][184 * 8] = 0x3f);
    let bytes = fixture(|e| e[24].clear());
    let sp = ScratchPad::open(&bytes).unwrap();
    assert!(Catalog::read(&sp).is_ok());
    assert!(BattleData::read(&sp).is_err());
    assert!(doja_compat::ImageBank::read(&sp).is_ok());
}

#[test]
#[ignore = "requires a Japanese SAITO_LON_SP"]
fn imported_lon_battle_tables() {
    let bytes = std::fs::read(std::env::var_os("SAITO_LON_SP").unwrap()).unwrap();
    let raw = &bytes[bytes.len() - Game::Lon.payload_len()..];
    let mut padded = vec![0; 64];
    padded.extend(raw);
    for input in [raw, padded.as_slice()] {
        let sp = ScratchPad::open(input).unwrap();
        let data = BattleData::read(&sp).unwrap();
        let bank = AnimationBank::read(&sp).unwrap();
        let c = &data.catalog;
        assert_eq!(c.entries().len(), 226);
        assert_eq!(
            [Class::Standard, Class::Mega, Class::Giga].map(|class| c
                .entries()
                .iter()
                .filter(|t| t.folder_class() == Some(class))
                .count()),
            [164, 56, 6]
        );
        assert_eq!(
            c.entries().iter().map(|t| t.codes.len()).sum::<usize>(),
            583
        );
        assert_eq!(c.recipes().len(), 41);
        assert_eq!(
            c.recipes()
                .iter()
                .filter(|r| r.ingredients.len() == 4)
                .count(),
            2
        );
        assert_eq!(
            c.recipes()
                .iter()
                .map(|r| r.result)
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            35
        );
        for (id, codes, power, memory) in [
            (2, [1, 2, 3, 100], 40, 8),
            (3, [12, 13, 14, 100], 80, 24),
            (4, [18, 19, 20, 100], 120, 40),
        ] {
            let tip = c.tip(id).unwrap();
            assert_eq!(tip.codes, codes);
            assert_eq!((tip.power, tip.memory), (power, memory));
            let pa = &c.recipes()[usize::from(id - 2)];
            assert_eq!(pa.result, id + 226);
            assert_eq!(c.tip(pa.result).unwrap().attack_id, 98);
            assert_eq!(
                pa.ingredients,
                codes[..3]
                    .iter()
                    .map(|&code| Chip { id: id as u8, code })
                    .collect::<Vec<_>>()
            );
        }
        assert_eq!(data.attacks().len(), 367);
        assert_eq!(data.patterns().len(), 325);
        assert_eq!(data.trajectories().len(), 185);
        assert_eq!(bank.motions().len(), 331);
        for (id, motion, delay, ticks, params) in [
            (2, 7, 4, 8, [4, 1, 0, 0]),
            (3, 7, 4, 8, [4, 1, 0, 0]),
            (4, 7, 4, 8, [4, 1, 0, 0]),
            (5, 10, 1, 5, [2, 3, 1, 10]),
            (6, 11, 1, 6, [2, 4, 1, 10]),
            (7, 12, 1, 7, [2, 5, 1, 10]),
            (11, 8, 2, 3, [2, 1, 5, 0]),
            (21, 20, 4, 9, [4, 1, 32, 0]),
            (166, 13, 1, 14, [2, 12, 1, 10]),
        ] {
            let attack = data.attack_for(id).unwrap();
            assert_eq!(
                (attack.motion, attack.delay, attack.motion_ticks(&bank)),
                (motion, delay, Some(ticks))
            );
            assert_eq!(
                data.patterns()[usize::from(attack.pattern_id)].params[5..9],
                params
            );
        }
    }
}

#[test]
fn saved_folders_have_independent_indices_and_regular_flags() {
    use doja_compat::lon::SavedFolder;
    let mut data = fixture(|_| {});
    let start = data.len() - Game::Lon.payload_len() + 400;
    let set = |data: &mut [u8], i: usize, n: u32| {
        data[start + 4 * i..start + 4 * i + 4].copy_from_slice(&n.to_be_bytes())
    };
    for i in 0..60 {
        set(
            &mut data,
            i + 30,
            2 + 2 * i as u32 + ((3 + 2 * i as u32) << 16),
        );
    }
    set(&mut data, 512, 29);
    set(&mut data, 514, 2);
    let read = |data: &[u8], i| SavedFolder::read(&ScratchPad::open(data).unwrap(), i);
    for i in 0..4 {
        let folder = read(&data, i).unwrap();
        assert_eq!(folder.regular, (i == 1).then_some(29));
        assert_eq!(
            folder.slots[0],
            Chip {
                id: 2 + 10 * i as u8,
                code: 1
            }
        );
        assert_eq!(
            folder.slots[29],
            Chip {
                id: 11 + 10 * i as u8,
                code: 3
            }
        );
    }
    assert!(read(&data, 4).is_none());
    set(&mut data, 512, 30);
    assert!(read(&data, 1).is_none());
    set(&mut data, 30, 65535);
    assert!(read(&data, 0).is_none());
    assert!(read(&data, 2).is_some());
}

use doja_compat::pon::{
    Command, Direction, Duel, Fighter, Shot, State,
    session::{Build, Control, Phase, Rules},
};
const WAIT: Command = Command {
    direction: None,
    buster_held: false,
    use_chip: false,
};
const USE: Command = Command {
    use_chip: true,
    ..WAIT
};

#[test]
#[ignore = "requires Japanese SAITO_LON_SP"]
fn lon_duel_movement_weapons_and_obstacles() {
    let data = std::fs::read(std::env::var_os("SAITO_LON_SP").unwrap()).unwrap();
    let sp = ScratchPad::open(&data).unwrap();
    let bank = AnimationBank::read(&sp).unwrap();
    let duel = |a: Vec<u16>, b: Vec<u16>| {
        Duel::read(
            &sp,
            &bank,
            [a, b].map(|chips| Fighter {
                hp: 500,
                attack_level: 3,
                chips,
            }),
        )
        .unwrap()
    };
    let mut game = duel(vec![2], vec![]);
    let up = Command {
        direction: Some(Direction::Up),
        ..WAIT
    };
    let f = game.step([USE, WAIT]).unwrap();
    assert_eq!(f.frames[0].motion, 7);
    for tick in 1..=7 {
        let f = game.step([WAIT; 2]).unwrap();
        assert_eq!(f.frames[0].fired, (tick == 4).then_some(Shot::Chip(2)));
        assert_eq!(f.hp[1], if tick == 7 { 460 } else { 500 });
        if tick == 7 {
            assert_eq!((f.frames[1].motion, f.frames[1].invulnerable), (2, 30));
        }
    }
    for t in 1..=19 {
        let f = game.step([WAIT, up]).unwrap().frames[1];
        assert_eq!(f.state == State::Hurt, t < 17);
        assert_eq!(f.destination.is_some(), t == 18);
        assert_eq!(f.cell.coordinates()[1], if t == 19 { 0 } else { 1 });
    }
    for n in [37, 38] {
        let mut g = duel(vec![], vec![]);
        for _ in 0..n {
            g.step([
                Command {
                    buster_held: true,
                    ..WAIT
                },
                WAIT,
            ]);
        }
        let f = g.step([WAIT; 2]).unwrap().frames[0];
        assert_eq!(f.motion, 1);
        assert_eq!(
            f.fired,
            Some(if n == 38 { Shot::Charged } else { Shot::Normal })
        );
        assert_eq!(
            g.step([WAIT; 2]).unwrap().hp[1],
            if n == 38 { 470 } else { 497 }
        );
    }
    let mut g = duel(vec![120], vec![2, 167]);
    g.step([USE; 2]);
    assert_eq!(g.cubes()[0].cell.coordinates(), [2, 1]);
    let f = g
        .step([
            Command {
                direction: Some(Direction::Right),
                ..WAIT
            },
            WAIT,
        ])
        .unwrap();
    assert_eq!(f.frames[0].destination, None);
    for _ in 2..=7 {
        g.step([WAIT; 2]);
    }
    assert_eq!(g.cubes()[0].hp, 160);
    for _ in 0..10 {
        g.step([WAIT, USE]);
    }
    assert!(g.cubes().is_empty());
    assert!(!g.arena.occupied[1][2]);
    assert_eq!(g.hp(), [500; 2]);
    let mut g = duel(vec![5], vec![]);
    g.step([USE, WAIT]);
    for _ in 0..6 {
        g.step([WAIT; 2]);
    }
    assert_eq!(g.hp(), [500, 470]);
}

#[test]
#[ignore = "requires Japanese SAITO_LON_SP"]
fn lon_trance_sacrifice_commit_expiry_and_restore() {
    use doja_compat::pon::folder::{Folder, Limits};
    let data = std::fs::read(std::env::var_os("SAITO_LON_SP").unwrap()).unwrap();
    let sp = ScratchPad::open(&data).unwrap();
    let rules = Rules::read(&sp, &AnimationBank::read(&sp).unwrap()).unwrap();
    let catalog = rules.catalog();
    let bank = AnimationBank::read(&sp).unwrap();
    let images = doja_compat::ImageBank::read(&sp).unwrap();
    let mut surface = doja_compat::animation::Surface::new(&bank, &images).unwrap();
    let cell = doja_compat::animation::Cell::new(1, 1).unwrap();
    surface.draw_actor(0, 0, cell, true, Default::default());
    let normal = surface.pixels().to_vec();
    assert!(normal.iter().any(|p| p[3] != 0));
    let starter = catalog.starter().unwrap();
    let counts = [2..=227, 228..=262].map(|range| range.filter(|&id| rules.supports(id)).count());
    assert_eq!(counts, [47, 10]);
    assert!(!rules.supports(263));
    for element in 1..=6 {
        let regular = starter
            .slots()
            .iter()
            .position(|c| catalog.lookup(*c).unwrap().element == element)
            .unwrap();
        let folder = Folder::new(
            catalog,
            *starter.slots(),
            Some(regular),
            Limits {
                memory: 99,
                ..Default::default()
            },
        )
        .unwrap();
        let build = Build {
            navicust: Default::default(),
            folder,
            hp: 500,
            attack_level: 1,
        };
        assert_eq!(Build::decode(&rules, &build.encode()), Some(build.clone()));
        let mut g = rules.start([build.clone(), build], [1, 2]).unwrap();
        for c in [Control::Trance, Control::Pick(0), Control::Add] {
            g.step([c, Control::Confirm]);
        }
        let sel = &g.selections()[0];
        assert!(sel.trance());
        assert_eq!(sel.order(), [0]);
        assert!(!sel.can_pick(0));
        assert!(sel.preview(g.programs()).is_empty());
        assert!(sel.can_pick(1));
        g.step([Control::Confirm; 2]);
        assert_eq!(g.phase(), Phase::Battle);
        assert_eq!(g.duel().next_chips(), [None; 2]);
        for i in 1..=55 {
            let f = g.duel().forms()[0];
            assert_eq!(f.frame, i);
            assert_eq!(f.element, if i < 44 { 0 } else { element });
            assert_eq!(g.gauge(), 0);
            g.step([Control::Wait; 2]);
        }
        let form = g.duel().forms()[0];
        assert_eq!(form.turns, 3);
        surface.clear([0; 4]);
        surface.draw_actor(0, 0, cell, true, form);
        assert_ne!(surface.pixels(), normal);
        assert!(
            normal
                .iter()
                .zip(surface.pixels())
                .all(|(a, b)| a[3] == b[3])
        );
        for _ in 0..form.charge_ticks() {
            g.step([
                Control::Play(Command {
                    buster_held: true,
                    ..WAIT
                }),
                Control::Wait,
            ]);
        }
        let mut fired = None;
        for _ in 0..25 {
            fired = fired.or(g.step([Control::Wait; 2]).unwrap().frames[0].fired);
        }
        assert_eq!(fired, Some(Shot::Trance(element)));
        for t in (0..3).rev() {
            while g.gauge() < 128 {
                g.step([Control::Wait; 2]);
            }
            g.step([Control::Custom; 2]);
            assert_eq!(
                g.selections()[0].hand.slots().len(),
                if element == 1 { 6 } else { 5 }
            );
            if t == 2 && element == 6 {
                let first = g.selections()[0].hand.slots()[0];
                let remaining = g.selections()[0].hand.remaining();
                g.step([Control::Pick(0), Control::Wait]);
                for count in (0..3).rev() {
                    assert!(g.selections()[0].can_shuffle());
                    g.step([Control::Shuffle, Control::Wait]);
                    assert_eq!(g.duel().forms()[0].shuffles, count);
                    assert_eq!(g.selections()[0].hand.slots()[0], first);
                    assert_eq!(g.selections()[0].hand.remaining(), remaining);
                }
                let before = g.clone();
                g.step([Control::Shuffle, Control::Wait]);
                assert_eq!(g, before);
                g.step([Control::Undo, Control::Wait]);
            }
            g.step([Control::Confirm; 2]);
            assert_eq!(g.duel().forms()[0].turns, t);
        }
        for i in 100..=120 {
            let f = g.duel().forms()[0];
            assert_eq!(f.frame, i);
            assert_eq!(f.element, if i < 114 { element } else { 0 });
            g.step([Control::Wait; 2]);
        }
        assert!(!g.duel().forms()[0].available(element));
    }
}
