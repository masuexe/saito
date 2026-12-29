use doja_compat::{Game, ImageBank, ScratchPad};
mod common;
use common::fixture;

#[test]
fn raw_and_compressed_groups_keep_palette_and_alpha() {
    for game in [Game::Pon, Game::Lon] {
        let raw = fixture(game);
        let mut padded = vec![0; 64];
        padded.extend(&raw);
        for bytes in [&raw, &padded] {
            let sp = ScratchPad::open(bytes).unwrap();
            assert_eq!(sp.game(), game);
            assert!(sp.audio_bundle().is_err());
            let bank = ImageBank::read(&sp).unwrap();
            assert!(bank.group(0).is_none() && bank.group(4).is_none());
            for entry in 1..=3 {
                let group = bank.group(entry).unwrap();
                assert_eq!(group.len(), game.image_counts()[entry - 1]);
                for img in group {
                    assert_eq!(img.dimensions(), (2, 1));
                    assert_eq!(img.indices(), [1, 0]);
                    assert_eq!(img.transparent(), Some(1));
                    assert_eq!(
                        img.pixels().collect::<Vec<_>>(),
                        [[4, 5, 6, 0], [1, 2, 3, 255]]
                    );
                }
            }
        }
    }
}

#[test]
fn bad_directories_archives_and_images_are_rejected() {
    let data = fixture(Game::Pon);
    assert!(ScratchPad::open(&data[..data.len() - 1]).is_err());
    let raw = 3544 + 4;
    let zipped = raw + u32::from_be_bytes(data[4..8].try_into().unwrap()) as usize;
    let descriptor = zipped + u32::from_be_bytes(data[8..12].try_into().unwrap()) as usize;
    let last = descriptor + u32::from_be_bytes(data[12..16].try_into().unwrap()) as usize;
    for offset in [0, 4, raw, raw + 42 * 4, zipped + 14, last - 12] {
        let mut broken = data.clone();
        broken[offset] ^= 0xff;
        assert!(
            ImageBank::read(&ScratchPad::open(&broken).unwrap()).is_err(),
            "offset {offset}"
        );
    }
}

#[test]
#[ignore = "requires SAITO_PON_SP and SAITO_LON_SP sample paths"]
fn local_sheets() {
    for (game, var, total) in [
        (Game::Pon, "SAITO_PON_SP", 80),
        (Game::Lon, "SAITO_LON_SP", 94),
    ] {
        let bytes = std::fs::read(std::env::var_os(var).unwrap()).unwrap();
        let pad = ScratchPad::open(&bytes).unwrap();
        let bank = ImageBank::read(&pad).unwrap();
        assert_eq!(game, bank.game());
        assert_eq!(
            (1..=3).map(|n| bank.group(n).unwrap().len()).sum::<usize>(),
            total
        );
    }
}
