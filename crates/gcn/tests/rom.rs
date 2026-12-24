use std::fs::File;
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

use gcn::disc::Disc;
use gcn::pack::write_pack;
use gcn::{Driver, SONG_ENDING, SONG_OPENING, SONG_OPENING_VOCAL, SongId, SoundBank};

fn verify_disc_bank(path: &Path, expected_id: &[u8; 6], expect_jp_vocal: bool) {
    let file = File::open(path).expect("open real RVZ");
    let bank = Arc::new(SoundBank::open_reader(Box::new(file)).expect("parse Transmission RVZ"));
    assert_eq!(bank.game_id(), expected_id);
    assert_eq!(bank.has_song(SongId(SONG_OPENING_VOCAL)), expect_jp_vocal);
    assert!(bank.has_song(SongId(SONG_OPENING)));
    assert!(bank.has_song(SongId(SONG_ENDING)));

    // Verify every BGM track (0..30) plus available OP/ED THP tracks decode cleanly.
    let mut all_ids: Vec<u16> = (0..30).collect();
    if expect_jp_vocal {
        all_ids.push(SONG_OPENING_VOCAL);
    }
    all_ids.push(SONG_OPENING);
    all_ids.push(SONG_ENDING);

    for id in all_ids {
        assert!(bank.has_song(SongId(id)), "missing song {id}");
        let mut driver = Driver::new(bank.clone());
        driver.start(SongId(id));
        assert!(driver.is_playing(), "song {id} failed to start");
        let mut samples = Vec::new();
        let frames = if id == SONG_ENDING { 180 } else { 30 };
        for _ in 0..frames {
            driver.step_frame();
            driver.take_output(&mut samples);
        }
        assert!(samples.len() > 15_000, "song {id} produced too few samples");
        assert!(
            samples.iter().all(|s| s[0].is_finite() && s[1].is_finite() && s[0].abs() <= 1.0 && s[1].abs() <= 1.0),
            "song {id} produced non-finite or clipped samples"
        );
        // Most tracks have non-zero audio within the first 0.5s (Ending swells in over ~2s).
        if matches!(id, 0 | 16 | 17 | 18 | 19 | SONG_ENDING) {
            let peak = samples.iter().fold(0.0f32, |m, s| m.max(s[0].abs()).max(s[1].abs()));
            assert!(peak > 0.01, "song {id} was silent (peak={peak})");
        }
    }
}

#[test]
fn reads_real_jp_rvz_when_configured() {
    let Ok(path) = std::env::var("SAITO_EXETM_JP_TEST_ROM") else { return };
    verify_disc_bank(Path::new(&path), b"GREJ08", true);
}

#[test]
fn reads_real_us_rvz_and_roundtrips_audio_pack_when_configured() {
    let Ok(path) = std::env::var("SAITO_EXETM_US_TEST_ROM") else { return };
    let path = Path::new(&path);
    verify_disc_bank(path, b"GREE08", false);

    // Round-trip write_pack -> SoundBank::open_reader and verify identical audio for Navi Battle (16) and Ending (32).
    let file = File::open(path).expect("open US RVZ");
    let mut disc = Disc::open(Box::new(file)).expect("open disc");
    let mut pack_bytes = Cursor::new(Vec::new());
    write_pack(&mut disc, &mut pack_bytes).expect("write audio pack");
    let raw_pack = pack_bytes.into_inner();
    assert!(raw_pack.len() < 120 * 1024 * 1024, "pack unexpectedly large: {}", raw_pack.len());

    let pack_bank = Arc::new(SoundBank::open_reader(Box::new(Cursor::new(raw_pack))).expect("open pack"));
    let rvz_bank = Arc::new(SoundBank::open_reader(Box::new(File::open(path).unwrap())).expect("open rvz"));
    assert_eq!(pack_bank.game_id(), b"GREE08");
    assert_eq!(pack_bank.track_count(), rvz_bank.track_count());

    for id in [0u16, 16, 20, SONG_OPENING, SONG_ENDING] {
        let mut d_rvz = Driver::new(rvz_bank.clone());
        let mut d_pack = Driver::new(pack_bank.clone());
        d_rvz.start(SongId(id));
        d_pack.start(SongId(id));
        let (mut a, mut b) = (Vec::new(), Vec::new());
        d_rvz.render_samples(4096, &mut a);
        d_pack.render_samples(4096, &mut b);
        assert_eq!(a, b, "pack audio mismatch for song {id}");
    }
}

#[test]
fn reads_real_us_deflate_zip_via_scratch_when_configured() {
    let Ok(path) = std::env::var("SAITO_EXETM_US_ZIP_TEST_ROM") else { return };
    let zip_file = File::open(&path).expect("open US zip");
    let scratch_path = std::env::temp_dir().join(format!("gcn-zip-test-{}.rvz", std::process::id()));
    let scratch = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&scratch_path)
        .expect("create scratch");
    let res = Disc::open_zip_via_scratch(Box::new(zip_file), scratch);
    let _ = std::fs::remove_file(&scratch_path);
    let disc = res.expect("open US RVZ from deflate zip");
    assert_eq!(&disc.game_id, b"GREE08");
    assert_eq!(disc.dsp_entries.len(), 30);
    assert_eq!(disc.thp_entries.len(), 2);
}
