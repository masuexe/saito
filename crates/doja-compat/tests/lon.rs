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
