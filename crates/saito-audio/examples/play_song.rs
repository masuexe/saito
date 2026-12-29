//! Play songs or sound effects of a game's sound, extracted from its ROMs
//! (`$SAITO_ROMS`, else the Legacy Collection Steam installed) by its
//! recipe in the repository's content (`$SAITO_CONTENT`).
//!
//!     play_song <game> <id>[,<id>...] [--every FRAMES] [--seconds S] [--mixer hq|original] [--wav OUT.wav]
//!
//! Starts each song-table entry (ids in hex or decimal; several are started
//! `--every` frames apart, 60 by default) on its music player and plays
//! for `--seconds` (5 by default), in real time or into a WAV file, its
//! Direct Sound mixed by the HQ mixer (the default) or the game's own.

use saito_audio::{AudioOut, BattleAudio, FPS, SAMPLE_RATE, SoundCue, SoundId, wav};
use std::time::{Duration, Instant};

fn usage() -> ! {
    eprintln!("usage: play_song <game> <id>[,<id>...] [--every FRAMES] [--seconds S] [--mixer hq|original] [--wav OUT.wav]");
    std::process::exit(2);
}

fn parse_id(s: &str) -> u16 {
    let r = match s.strip_prefix("0x") {
        Some(h) => u16::from_str_radix(h, 16),
        None => s.parse(),
    };
    r.unwrap_or_else(|_| usage())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        usage();
    }
    let (_, extracted) = saito_extract::RomSource::from_env()
        .map_err(|e| e.to_string())
        .and_then(|roms| saito_content::load::extract(&saito_content::index::content(), &args[0], &roms))
        .unwrap_or_else(|e| {
            eprintln!("{}: {e}", args[0]);
            std::process::exit(1);
        });
    let (bank, count): (saito_audio::AudioBank, usize) = match extracted.sound {
        saito_extract::SoundBank::M4a(b) => { let count = b.songs.len(); (std::sync::Arc::new(b).into(), count) }
        saito_extract::SoundBank::Sdat(b) => { let count = b.songs.len(); (std::sync::Arc::new(b).into(), count) }
    };
    let ids: Vec<u16> = args[1].split(',').map(parse_id).collect();
    let (mut every, mut seconds, mut out_path, mut mixer) = (60usize, 5.0f64, None, m4a::Mixer::Hq);
    let mut i = 2;
    while i < args.len() {
        let v = args.get(i + 1).unwrap_or_else(|| usage());
        match args[i].as_str() {
            "--every" => every = v.parse().unwrap_or_else(|_| usage()),
            "--seconds" => seconds = v.parse().unwrap_or_else(|_| usage()),
            "--wav" => out_path = Some(v.clone()),
            "--mixer" => {
                mixer = match v.as_str() {
                    "hq" => m4a::Mixer::Hq,
                    "original" => m4a::Mixer::Original,
                    _ => usage(),
                }
            }
            _ => usage(),
        }
        i += 2;
    }
    for &id in &ids {
        match &bank {
            saito_audio::AudioBank::M4a(b) => match b.song(m4a::SongId(id)) {
                Some(s) => eprintln!("{id:#05x}: player {}, priority {}, {} tracks", s.player.0, s.priority, s.tracks.len()),
                None => eprintln!("{id:#05x}: no such song"),
            },
            saito_audio::AudioBank::Sdat(b) => match b.song(sdat::SongId(id)) {
                Some(s) => eprintln!("{id:#05x}: player {}, priority {}, bank {}", s.player, s.player_priority, s.bank),
                None => eprintln!("{id:#05x}: no such song"),
            },
            saito_audio::AudioBank::Wsc(b) => match b.song_info(wsc::SongId(id)) {
                Some(s) => eprintln!("{id:#05x}: {} tracks, looping {}", s.track_count, s.looping),
                None => eprintln!("{id:#05x}: no such song"),
            },
            saito_audio::AudioBank::Mfi(b) => eprintln!("{id:#05x}: MFi BGM available: {}", b.has_song(id)),
            saito_audio::AudioBank::Gcn(b) => match b.track_info(gcn::SongId(id)) {
                Some(t) => eprintln!("{id:#05x}: {:?}, vol {}, looping {}", t.kind, t.volume, t.looping),
                None => eprintln!("{id:#05x}: no such song"),
            },
        }
    }
    let frames = (seconds * FPS) as usize;
    let cues = |f: usize| -> Vec<SoundCue> {
        if f.is_multiple_of(every.max(1)) {
            ids.get(f / every.max(1)).map(|&id| SoundCue::Effect(SoundId(id))).into_iter().collect()
        } else {
            Vec::new()
        }
    };
    match out_path {
        Some(path) => {
            let mut audio = BattleAudio::new(bank.clone(), saito_audio::Songs::numbers(count));
            audio.set_mixer(mixer);
            let mut samples = Vec::new();
            for f in 0..frames {
                audio.handle(&cues(f));
                audio.tick(&mut samples);
            }
            wav::write(&path, &samples, SAMPLE_RATE).unwrap_or_else(|e| panic!("writing {path}: {e}"));
            eprintln!("wrote {path}");
        }
        None => {
            let songs = saito_audio::Songs::numbers(count);
            let mut out = AudioOut::new(bank, songs).unwrap_or_else(|e| {
                eprintln!("{e}");
                std::process::exit(1);
            });
            out.audio_mut().set_mixer(mixer);
            let mut next = Instant::now();
            for f in 0..frames {
                out.handle(&cues(f));
                out.tick();
                next += Duration::from_secs_f64(1.0 / FPS);
                if let Some(d) = next.checked_duration_since(Instant::now()) {
                    std::thread::sleep(d);
                }
            }
        }
    }
}
