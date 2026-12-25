use super::*;
use m4a::bank::*;

/// Two of the game's songs, as a battle's cues name them: its netbattle
/// music and its victory music.
const VIRUS_BATTLE: SoundId = SoundId(0x15);
const WINNER: SoundId = SoundId(0x1F);

/// EXE6's player layout with two songs: the battle music (0x15) on the
/// music player and an effect (0x94) on player 16.
fn bank() -> Arc<SoundBank> {
    let square = Voice {
        kind: VoiceKind::Square1 { duty: 2, sweep: m4a::bank::NO_SWEEP, fixed: false },
        key: 60,
        pan: None,
        length: 0,
        envelope: Envelope { sustain: 15, ..Envelope::default() },
    };
    let track = |key| Track {
        commands: vec![
            Command::Tempo(75),
            Command::Volume(100),
            Command::Voice(0),
            Command::Note { gate: 0, key: Some(key), velocity: Some(100) },
            Command::Wait(96),
            Command::Goto(4),
        ],
    };
    let song = |player: u8, priority, key| {
        Some(Song {
            player: PlayerId(player),
            priority,
            reverb: None,
            voicegroup: VoicegroupId(0),
            tracks: vec![track(key)],
        })
    };
    let mut songs = vec![None; 0x95];
    songs[0x15] = song(31, 20, 48);
    songs[0x1F] = song(31, 20, 50);
    songs[0x94] = song(16, 128, 72);
    let players = (0..32)
        .map(|p| PlayerConfig { max_tracks: if p == 31 { 8 } else { 2 }, uses_priority: p != 31, track_order: p as u8 })
        .collect();
    Arc::new(SoundBank {
        mixer: m4a::bank::MixerConfig { mix_rate: 10512, ds_channels: 4, master_volume: 15, reverb: 0, dac_resolution: 1 },
        players,
        songs,
        voicegroups: vec![Voicegroup { voices: vec![square] }],
        key_maps: vec![],
        samples: vec![],
        waves: vec![],
    })
}

fn requests(calls: &mut SoundCalls, cue: SoundCue) -> Vec<Request> {
    let mut out = Vec::new();
    calls.requests(cue, &mut out);
    out
}

#[test]
fn play_music_skips_the_music_already_playing() {
    let mut c = SoundCalls::new();
    let start = |id| vec![Request::Start(SongId(id))];
    assert_eq!(requests(&mut c, SoundCue::Music(SoundId(0x15))), start(0x15));
    assert_eq!(requests(&mut c, SoundCue::Music(SoundId(0x15))), []);
    assert_eq!(requests(&mut c, SoundCue::Music(WINNER)), start(0x1F));
    assert_eq!(requests(&mut c, SoundCue::StopMusic), [Request::StopAll]);
    assert_eq!(requests(&mut c, SoundCue::Music(WINNER)), start(0x1F), "stopping forgets the music");
    assert_eq!(requests(&mut c, SoundCue::Music(NO_MUSIC)), [Request::StopAll]);
    assert_eq!(requests(&mut c, SoundCue::Music(NO_MUSIC)), []);
    assert_eq!(requests(&mut c, SoundCue::Effect(SoundId(0x94))), start(0x94));
    assert_eq!(requests(&mut c, SoundCue::Effect(SoundId(0x94))), start(0x94), "effects always go");
}

#[test]
fn pinch_and_volume_cues_are_player_controls() {
    let mut c = SoundCalls::new();
    let m = MUSIC_PLAYER;
    assert_eq!(
        requests(&mut c, SoundCue::Pinch(true)),
        [Request::Pitch { player: m, tracks: 0xFFFF, pitch: 0x100 }, Request::Tempo { player: m, tempo: 0x11A }]
    );
    assert_eq!(
        requests(&mut c, SoundCue::Pinch(false)),
        [Request::Pitch { player: m, tracks: 0xFFFF, pitch: 0 }, Request::Tempo { player: m, tempo: 0x100 }]
    );
    assert_eq!(
        requests(&mut c, SoundCue::Volume { player: 22, volume: 0x80 }),
        [Request::Volume { player: PlayerId(22), tracks: 0xFFFF, volume: 0x80 }]
    );
}

#[test]
fn canceling_a_cue_takes_it_back() {
    let mut c = SoundCalls::new();
    let music = |id| SoundCue::Music(SoundId(id));
    requests(&mut c, music(0x15));
    requests(&mut c, SoundCue::Music(WINNER));
    let mut out = Vec::new();
    c.cancel(SoundCue::Music(WINNER), &mut out);
    assert_eq!(out, [Request::Start(SongId(0x15))], "back to the battle music");
    assert_eq!(requests(&mut c, music(0x15)), [], "which is the music again");
    requests(&mut c, SoundCue::StopMusic);
    let mut out = Vec::new();
    c.cancel(SoundCue::StopMusic, &mut out);
    assert_eq!(out, [Request::Start(SongId(0x15))]);
    let mut out = Vec::new();
    c.cancel(SoundCue::Effect(SoundId(0x94)), &mut out);
    c.cancel(SoundCue::Pinch(true), &mut out);
    let m = MUSIC_PLAYER;
    assert_eq!(
        out,
        [
            Request::Stop(SongId(0x94)),
            Request::Pitch { player: m, tracks: 0xFFFF, pitch: 0 },
            Request::Tempo { player: m, tempo: 0x100 }
        ]
    );
}

#[test]
fn a_canceled_effect_stops() {
    let mut a = BattleAudio::new(bank(), Songs::numbers(0x200));
    let mut out = Vec::new();
    a.handle_actions([CueAction::Play(SoundCue::Effect(SoundId(0x94)))]);
    a.tick(&mut out);
    assert_eq!(a.effects_driver().player(PlayerId(16)).unwrap().song(), Some(SongId(0x94)));
    assert!(a.effects_driver().player(PlayerId(16)).unwrap().is_playing());
    a.handle_actions([CueAction::Cancel(SoundCue::Effect(SoundId(0x94)))]);
    a.tick(&mut out);
    assert!(!a.effects_driver().player(PlayerId(16)).unwrap().is_playing());
}

#[test]
fn a_cue_sounds_two_frames_later_as_in_the_game() {
    let mut a = BattleAudio::new(bank(), Songs::numbers(0x200));
    let mut out = Vec::new();
    a.handle(&[SoundCue::Music(VIRUS_BATTLE)]);
    // The frame's VBlank comes first; the queued call runs after it.
    a.tick(&mut out);
    assert_eq!(a.driver().player(MUSIC_PLAYER).unwrap().song(), Some(SongId(0x15)));
    assert!(a.driver().channels().is_empty());
    a.tick(&mut out);
    assert_eq!(a.driver().channels().len(), 1);
    // (A few samples wait for the next frame's Direct Sound mix.)
    assert!((out.len() as i64 - 2 * 549).abs() <= 8, "{} samples for two frames", out.len());
}

#[test]
fn effects_do_not_steal_music_channels() {
    let mut a = BattleAudio::new(bank(), Songs::numbers(0x200));
    let mut out = Vec::new();
    a.handle(&[SoundCue::Music(VIRUS_BATTLE)]);
    for _ in 0..3 {
        a.tick(&mut out);
    }
    a.handle(&[SoundCue::Effect(SoundId(0x94))]);
    a.tick(&mut out);
    a.tick(&mut out);
    let music_owners: Vec<_> = a.driver().channels().iter().map(|c| c.owner.map(|o| o.0)).collect();
    let effect_owners: Vec<_> = a.effects_driver().channels().iter().map(|c| c.owner.map(|o| o.0)).collect();
    assert_eq!(music_owners, [Some(MUSIC_PLAYER)], "music keeps its square channel");
    assert_eq!(effect_owners, [Some(PlayerId(16))], "effect plays on its own square channel");

    // Independent host levels mute one driver without touching the other.
    a.set_levels(0.0, 1.0);
    out.clear();
    a.tick(&mut out);
    assert!(out.iter().flatten().any(|s| s.abs() > 0.01), "effect still audible with music muted");
    a.set_levels(1.0, 0.0);
    out.clear();
    a.tick(&mut out);
    assert!(out.iter().flatten().any(|s| s.abs() > 0.01), "music still audible with effects muted");

    // StopMusic (StopAll) stops both drivers.
    a.handle(&[SoundCue::StopMusic]);
    a.tick(&mut out);
    assert!(!a.driver().player(MUSIC_PLAYER).unwrap().is_playing());
    assert!(!a.effects_driver().player(PlayerId(16)).unwrap().is_playing());
}

#[test]
fn direct_sound_effects_do_not_steal_music_channels() {
    let sample = Sample { rate: 13379 * 1024, loop_start: Some(0), data: vec![64, 64, -64, -64], tail: 64 };
    let ds_voice = Voice {
        kind: VoiceKind::DirectSound { sample: SampleId(0), fixed: false },
        key: 60,
        pan: None,
        length: 0,
        envelope: Envelope { attack: 255, decay: 0, sustain: 255, release: 0 },
    };
    let track = |key| Track {
        commands: vec![
            Command::Tempo(75),
            Command::Volume(100),
            Command::Voice(0),
            Command::Note { gate: 0, key: Some(key), velocity: Some(100) },
            Command::Wait(96),
            Command::Goto(4),
        ],
    };
    let mut songs = vec![None; 0x95];
    // 4-track music fills all 4 Direct Sound channels.
    songs[0x15] = Some(Song {
        player: MUSIC_PLAYER,
        priority: 20,
        reverb: None,
        voicegroup: VoicegroupId(0),
        tracks: vec![track(48), track(52), track(55), track(60)],
    });
    // Higher-priority Direct Sound effect.
    songs[0x94] = Some(Song {
        player: PlayerId(16),
        priority: 128,
        reverb: None,
        voicegroup: VoicegroupId(0),
        tracks: vec![track(72)],
    });
    let players = (0..32)
        .map(|p| PlayerConfig { max_tracks: if p == 31 { 8 } else { 2 }, uses_priority: p != 31, track_order: p as u8 })
        .collect();
    let ds_bank = Arc::new(SoundBank {
        mixer: m4a::bank::MixerConfig { mix_rate: 10512, ds_channels: 4, master_volume: 15, reverb: 0, dac_resolution: 1 },
        players,
        songs,
        voicegroups: vec![Voicegroup { voices: vec![ds_voice] }],
        key_maps: vec![],
        samples: vec![sample],
        waves: vec![],
    });

    let mut a = BattleAudio::new(ds_bank, Songs::numbers(0x200));
    let mut out = Vec::new();
    a.handle(&[SoundCue::Music(VIRUS_BATTLE)]);
    for _ in 0..3 {
        a.tick(&mut out);
    }
    assert_eq!(a.driver().channels().len(), 4, "all 4 DS channels held by music");

    a.handle(&[SoundCue::Effect(SoundId(0x94))]);
    a.tick(&mut out);
    a.tick(&mut out);
    assert_eq!(a.driver().channels().len(), 4, "music keeps all 4 DS channels");
    assert_eq!(a.effects_driver().channels().len(), 1, "effect sounds on its own DS channel");

    // Volume control routes per-player to music vs effects driver independently.
    a.handle(&[SoundCue::Volume { player: 31, volume: 0x40 }, SoundCue::Volume { player: 16, volume: 0x80 }]);
    let mut snap = a.clone();
    let (mut sa, mut sb) = (Vec::new(), Vec::new());
    for _ in 0..4 {
        a.tick(&mut sa);
        snap.tick(&mut sb);
    }
    assert_eq!(sa, sb, "cloned split-M4A BattleAudio renders identically");
}

#[test]
fn the_game_queue_holds_32_calls_a_frame() {
    let mut a = BattleAudio::new(bank(), Songs::numbers(0x200));
    a.handle(&[SoundCue::Effect(SoundId(0x94)); 40]);
    assert_eq!(a.banks[0].queue.len(), QUEUE_LIMIT);
    a.tick(&mut Vec::new());
    assert!(a.banks[0].queue.is_empty());
}

#[test]
fn a_battle_drives_the_music() {
    use saito_battle::content::testing;
    use saito_battle::{Battle, PlayerTick, TickEvents};
    let content = testing::restaged(testing::LINK_BATTLE_SIDE0_FIRST, |s| s.music = Some(saito_battle::SoundId(0)));
    let mut setup = testing::round_setup(testing::LINK_BATTLE_SIDE0_FIRST, testing::stats(500));
    testing::on(&mut setup, &content);
    let songs = Songs::of(&testing::asset_numbers(&content));
    let mut b = Battle::new(setup, std::sync::Arc::new(content));
    let mut a = BattleAudio::new(bank(), songs);
    let mut out = Vec::new();
    for _ in 0..4 {
        b.tick(&[PlayerTick::default(), PlayerTick::default()], TickEvents::default());
        a.handle(b.sound_cues());
        a.tick(&mut out);
    }
    let music = a.driver().player(MUSIC_PLAYER).unwrap();
    assert_eq!(music.song(), Some(SongId(0x15)));
    assert!(music.is_playing());
    // The first tick's pinch switch was undone on the second.
    assert_eq!(music.tempo_step(), 150);
}

#[test]
fn wav_files_are_16_bit_stereo() {
    let b = wav::to_bytes(&[[0.5, -0.5], [2.0, 0.0]], 32768);
    assert_eq!(b.len(), 44 + 8);
    assert_eq!(&b[0..4], b"RIFF");
    assert_eq!(u32::from_le_bytes(b[24..28].try_into().unwrap()), 32768);
    assert_eq!(u16::from_le_bytes(b[22..24].try_into().unwrap()), 2);
    let s = |i: usize| i16::from_le_bytes(b[44 + 2 * i..46 + 2 * i].try_into().unwrap());
    assert_eq!((s(0), s(1), s(2), s(3)), (16384, -16384, 32767, 0));
}

/// docs/design/rules-in-luau.md §7.4: each bank's songs play on its own
/// driver, with its own instruments; music of another bank stops the
/// music that played, and the drivers' outputs are added.
#[test]
fn each_bank_plays_its_own_songs() {
    let songs = Songs(vec![BankSong { bank: BankId(0), song: VIRUS_BATTLE.0 }, BankSong { bank: BankId(1), song: VIRUS_BATTLE.0 }]);
    let mut a = BattleAudio::with_banks(vec![bank(), bank()], songs);
    let mut out = Vec::new();
    let playing = |a: &BattleAudio, p: u8| a.driver_of(BankId(p)).unwrap().player(MUSIC_PLAYER).is_some_and(|m| m.is_playing());
    a.handle(&[SoundCue::Music(SoundId(0))]);
    a.tick(&mut out);
    a.tick(&mut out);
    assert!(playing(&a, 0) && !playing(&a, 1));
    a.handle(&[SoundCue::Music(SoundId(1))]);
    a.tick(&mut out);
    a.tick(&mut out);
    assert!(!playing(&a, 0) && playing(&a, 1), "the music moved to the other bank's player");
    // One frame's samples, however many banks.
    out.clear();
    a.tick(&mut out);
    assert!((out.len() as i64 - 549).abs() <= 8, "{} samples for a frame", out.len());
}

/// Another game's bank: its own boss song (0x16) on the music player, a
/// song the first bank hasn't.
fn other_bank() -> Arc<SoundBank> {
    let mut b = (*bank()).clone();
    b.songs[0x16] = b.songs[0x15].clone();
    b.songs[0x15] = None;
    Arc::new(b)
}

/// The music player of bank `p` and the song it plays, if it plays one.
fn music_of(a: &BattleAudio, p: u8) -> Option<SongId> {
    let player = a.driver_of(BankId(p))?.player(MUSIC_PLAYER)?;
    player.is_playing().then(|| player.song()).flatten()
}

/// A battle theme of another game's plays in place of the battle's music,
/// on a driver of its own bank: the battle's effects and its result's music
/// stay the battle's bank's, and the result's music stops the theme.
#[test]
fn a_theme_plays_in_place_of_the_battles_music() {
    let theme = Theme::m4a(other_bank(), 0x16);
    let (banks, songs) = with_theme(vec![bank()], &Songs::numbers(0x200), &[VIRUS_BATTLE], &theme);
    assert_eq!(banks.len(), 2, "the theme's bank is one more");
    let mut a = BattleAudio::with_banks(banks, songs);
    let mut out = Vec::new();
    a.handle(&[SoundCue::Music(VIRUS_BATTLE), SoundCue::Effect(SoundId(0x94))]);
    a.tick(&mut out);
    a.tick(&mut out);
    assert_eq!((music_of(&a, 0), music_of(&a, 1)), (None, Some(SongId(0x16))), "the theme, on its own bank's driver");
    assert!(a.effects_driver().player(PlayerId(16)).unwrap().is_playing(), "the effect on the battle's");
    // The low-HP music's pitch and tempo are the music's: the theme's.
    a.handle(&[SoundCue::Pinch(true)]);
    a.tick(&mut out);
    assert_eq!(a.driver_of(BankId(1)).unwrap().player(MUSIC_PLAYER).unwrap().tempo_step(), 150 * 0x11A / 0x100);
    a.handle(&[SoundCue::Pinch(false), SoundCue::Music(WINNER)]);
    a.tick(&mut out);
    a.tick(&mut out);
    assert_eq!((music_of(&a, 0), music_of(&a, 1)), (Some(SongId(0x1F)), None), "the winner's music is the battle's game's");
}

/// A theme of the battle's own game plays on its game's driver, as the
/// game's own music does: no bank more.
#[test]
fn a_theme_of_the_games_own_is_no_bank_more() {
    let own = bank();
    let mut b = (*own).clone();
    b.songs[0x16] = b.songs[0x15].clone();
    let own = Arc::new(b);
    let theme = Theme::m4a(own.clone(), 0x16);
    let (banks, songs) = with_theme(vec![own], &Songs::numbers(0x200), &[VIRUS_BATTLE], &theme);
    assert_eq!(banks.len(), 1);
    assert_eq!(songs.song(VIRUS_BATTLE), SoundId(0x16));
    assert_eq!(songs.song(WINNER), WINNER, "the result's music is the game's");
}

/// Under rollback, a result's music played on a wrong prediction is taken
/// back: the theme, which it had moved the music from, starts again on its
/// own driver, and the battle's driver stops only that song (an effect
/// sounding there goes on).
#[test]
fn a_canceled_change_moves_the_music_back_to_the_theme() {
    let theme = Theme::m4a(other_bank(), 0x16);
    let (banks, songs) = with_theme(vec![bank()], &Songs::numbers(0x200), &[VIRUS_BATTLE], &theme);
    let mut a = BattleAudio::with_banks(banks, songs);
    let mut out = Vec::new();
    a.handle_actions([CueAction::Play(SoundCue::Music(VIRUS_BATTLE))]);
    a.tick(&mut out);
    a.handle_actions([CueAction::Play(SoundCue::Music(WINNER)), CueAction::Play(SoundCue::Effect(SoundId(0x94)))]);
    a.tick(&mut out);
    a.tick(&mut out);
    assert_eq!((music_of(&a, 0), music_of(&a, 1)), (Some(SongId(0x1F)), None));
    a.handle_actions([CueAction::Cancel(SoundCue::Music(WINNER))]);
    a.tick(&mut out);
    a.tick(&mut out);
    assert_eq!((music_of(&a, 0), music_of(&a, 1)), (None, Some(SongId(0x16))), "the theme is the music again");
    assert!(a.effects_driver().player(PlayerId(16)).unwrap().is_playing(), "the effect sounds on");
    // And the theme is the music: playing it again changes nothing, and a
    // stop taken back starts it again.
    a.handle_actions([CueAction::Play(SoundCue::Music(VIRUS_BATTLE))]);
    assert!(a.banks.iter().all(|p| p.queue.is_empty()));
    a.handle_actions([CueAction::Play(SoundCue::StopMusic), CueAction::Cancel(SoundCue::StopMusic)]);
    a.tick(&mut out);
    a.tick(&mut out);
    assert_eq!(music_of(&a, 1), Some(SongId(0x16)));
}

/// A player's volume (the custom screen's hover over a dark chip) is set in
/// every bank's driver: the music's on the theme's, the screen's sound's on
/// the battle's.
#[test]
fn a_volume_is_every_banks() {
    let theme = Theme::m4a(other_bank(), 0x16);
    let (banks, songs) = with_theme(vec![bank()], &Songs::numbers(0x200), &[VIRUS_BATTLE], &theme);
    let mut a = BattleAudio::with_banks(banks, songs);
    a.handle(&[SoundCue::Music(VIRUS_BATTLE), SoundCue::Volume { player: 31, volume: 0x80 }, SoundCue::Volume { player: 22, volume: 0xA0 }]);
    assert_eq!(a.banks[0].queue, a.banks[1].queue[1..], "the same volumes on both, after the theme's start");
    assert_eq!(a.banks[0].queue.len(), 2);
}

/// The battle's music changed while it plays (a theme picked in a practice
/// battle's menu): the new song starts at once on its own bank's driver, from
/// its beginning, the low-HP switch kept on, and the battle's effects play
/// on; the game's own again moves it back. A result's music playing stays,
/// and the next round's start plays the new song.
#[test]
fn a_change_of_songs_restarts_the_music() {
    let own = (vec![AudioBank::from(bank())], Songs::numbers(0x200));
    let theme = Theme::m4a(other_bank(), 0x16);
    let mut a = BattleAudio::with_banks(own.0.clone(), own.1.clone());
    a.set_levels(0.5, 1.0);
    let mut out = Vec::new();
    a.handle(&[SoundCue::Music(VIRUS_BATTLE), SoundCue::Effect(SoundId(0x94)), SoundCue::Pinch(true)]);
    a.tick(&mut out);
    a.tick(&mut out);
    assert_eq!((music_of(&a, 0), music_of(&a, 1)), (Some(SongId(0x15)), None));
    let (banks, songs) = with_theme(own.0.clone(), &own.1, &[VIRUS_BATTLE], &theme);
    a.set_songs(banks, songs);
    a.tick(&mut out);
    a.tick(&mut out);
    assert_eq!((music_of(&a, 0), music_of(&a, 1)), (None, Some(SongId(0x16))), "the theme at once, on its own driver");
    let theirs = a.driver_of(BankId(1)).unwrap();
    assert_eq!(theirs.player(MUSIC_PLAYER).unwrap().tempo_step(), 150 * 0x11A / 0x100, "the low-HP switch kept on");
    assert_eq!((theirs.level(MUSIC_PLAYER), a.effects_driver_of(BankId(1)).unwrap().level(PlayerId(16))), (128, 256), "at the host's levels");
    assert!(a.effects_driver().player(PlayerId(16)).unwrap().is_playing(), "the battle's effect plays on");
    // The game's own again: back on the battle's driver, the theme's bank silent.
    a.set_songs(own.0.clone(), own.1.clone());
    a.tick(&mut out);
    a.tick(&mut out);
    assert_eq!((music_of(&a, 0), music_of(&a, 1)), (Some(SongId(0x15)), None));
    // The result's music: a change leaves it, and the next round's start plays the new song.
    a.handle(&[SoundCue::Music(WINNER)]);
    a.tick(&mut out);
    let (banks, songs) = with_theme(own.0.clone(), &own.1, &[VIRUS_BATTLE], &theme);
    a.set_songs(banks, songs);
    a.tick(&mut out);
    a.tick(&mut out);
    assert_eq!((music_of(&a, 0), music_of(&a, 1)), (Some(SongId(0x1F)), None), "the winner's music stays");
    a.handle(&[SoundCue::StopMusic, SoundCue::Music(VIRUS_BATTLE)]);
    a.tick(&mut out);
    a.tick(&mut out);
    assert_eq!((music_of(&a, 0), music_of(&a, 1)), (None, Some(SongId(0x16))), "the next round's start");
    assert_eq!(a.banks.len(), 2, "a bank playing already is that one");
}

/// The battle's music by its round's background (`RoundMusic`): each round
/// plays its background's music from its start, another game's on that
/// game's driver; a background it has none for, the battle's own. A round
/// on the background before goes on as it was; the round's end and the
/// result's music are the battle's, as ever.
#[test]
fn each_round_plays_its_backgrounds_music() {
    use saito_battle::content::BackgroundId;
    let own = (vec![AudioBank::from(bank())], Songs::numbers(0x200));
    let theirs = Theme::m4a(other_bank(), 0x16);
    let music = RoundMusic {
        own: own.clone(),
        by_background: [(BackgroundId(3), with_theme(own.0.clone(), &own.1, &[VIRUS_BATTLE], &theirs))].into_iter().collect(),
    };
    let mut a = BattleAudio::with_banks(own.0.clone(), own.1.clone());
    a.set_round_music(Some(Arc::new(music)));
    let mut out = Vec::new();
    // Round 1, on background 3: its music, another game's.
    a.round(BackgroundId(3));
    a.handle(&[SoundCue::Music(VIRUS_BATTLE)]);
    a.tick(&mut out);
    a.tick(&mut out);
    assert_eq!((music_of(&a, 0), music_of(&a, 1)), (None, Some(SongId(0x16))), "background 3's, on its game's driver");
    // Its end and its result.
    a.handle(&[SoundCue::StopMusic, SoundCue::Music(WINNER)]);
    a.tick(&mut out);
    a.tick(&mut out);
    assert_eq!((music_of(&a, 0), music_of(&a, 1)), (Some(SongId(0x1F)), None), "the result's music is the battle's");
    // Round 2, on background 5, which has none: the battle's own, from the round's start; the result's music
    // played on until then.
    a.round(BackgroundId(5));
    a.tick(&mut out);
    assert_eq!(music_of(&a, 0), Some(SongId(0x1F)), "nothing changes before the round's music starts");
    a.handle(&[SoundCue::StopMusic, SoundCue::Music(VIRUS_BATTLE)]);
    a.tick(&mut out);
    a.tick(&mut out);
    assert_eq!((music_of(&a, 0), music_of(&a, 1)), (Some(SongId(0x15)), None), "the battle's own");
    // A round on the same background goes on as it was: the music playing isn't started again.
    a.round(BackgroundId(5));
    assert!(a.banks.iter().all(|p| p.queue.is_empty()));
    // Without music by background, a round changes nothing.
    a.set_round_music(None);
    a.round(BackgroundId(3));
    assert!(a.banks.iter().all(|p| p.queue.is_empty()));
    assert_eq!(a.songs.song(VIRUS_BATTLE), VIRUS_BATTLE);
}

fn ds_bank() -> Arc<sdat::SoundBank> {
    let samples: Vec<i16> = (0..64)
        .map(|i| (((i as f64 / 64.0) * std::f64::consts::TAU).sin() * 20000.0) as i16)
        .collect();
    let wave = sdat::Wave { samples, sample_rate: 16384, looped: true, loop_start: 0, loop_end: 64 };
    let inst = sdat::Instrument::Single(sdat::NoteDef {
        kind: sdat::NoteKind::Pcm { swav_id: 0, swar_slot: 0 },
        base_note: 60,
        attack: 127,
        decay: 127,
        sustain: 127,
        release: 80,
        pan: 64,
    });
    let sseq = vec![0xE1, 144, 0, 0x81, 0, 0xD4, 0, 60, 100, 24, 0xFC];
    let mut ds_songs = vec![None; 22];
    ds_songs[21] = Some(sdat::Song {
        data: sseq.into(),
        archive_entry: None,
        bank: 0,
        volume: 100,
        channel_priority: 64,
        player_priority: 64,
        player: 31,
    });
    // Two effects sharing an archive. One starts at zero. The other's
    // jump still uses absolute positions in the shared bytecode stream.
    let data = Arc::<[u8]>::from([70, 110, 96, 0xff, 0x94, 8, 0, 0, 50, 100, 96, 0xff]);
    for (id, start) in [(10, 0), (11, 4)] {
        ds_songs[id] = Some(sdat::Song {
            data: data.clone(),
            archive_entry: Some(start),
            ..ds_songs[21].clone().unwrap()
        });
    }
    Arc::new(sdat::SoundBank {
        streams: Default::default(),
        songs: ds_songs,
        banks: vec![Some(sdat::InstrumentBank {
            wave_arcs: [Some(0), None, None, None],
            instruments: vec![inst],
        })],
        wave_arcs: vec![Some(sdat::WaveArchive { waves: vec![wave] })],
    })
}

#[test]
fn sdat_as_primary_bank_separates_music_and_effects_across_rollback() {
    let mut a = BattleAudio::new(ds_bank(), Songs::numbers(22));
    let effect = |id| SoundCue::Effect(SoundId(id));
    let frame = |audio: &mut BattleAudio| {
        let mut out = Vec::new();
        audio.tick(&mut out);
        out
    };
    let audible = |samples: &[[f32; 2]]| samples.iter().flatten().any(|s| s.abs() > 0.01);
    a.set_levels(0.0, 1.0);
    a.handle(&[SoundCue::Music(VIRUS_BATTLE), effect(10), effect(11)]);
    frame(&mut a);
    assert!(audible(&frame(&mut a)));
    assert_eq!(a.playing_music_of(BankId(0)), Some(21));
    let mut replay = a.clone();
    assert_eq!(frame(&mut a), frame(&mut replay));
    a.handle_actions([CueAction::Cancel(effect(10))]);
    frame(&mut a);
    assert!(audible(&frame(&mut a)), "second effect continues");
    a.handle_actions([CueAction::Cancel(effect(11))]);
    frame(&mut a);
    assert!(!audible(&frame(&mut a)));
    a.set_levels(1.0, 0.0);
    assert!(audible(&frame(&mut a)), "music survived both cancellations");
    a.handle(&[SoundCue::StopMusic, effect(10)]);
    frame(&mut a);
    assert!(!audible(&frame(&mut a)));
    a.set_levels(1.0, 1.0);
    assert!(audible(&frame(&mut a)), "an effect plays even with no music running");
    assert_eq!(a.playing_music_of(BankId(0)), None);
}

#[test]
fn sdat_theme_mixes_with_m4a_effects_and_handles_pinch_and_rollback() {
    let ds_bank = ds_bank();
    let theme = Theme::sdat(ds_bank, 21);
    let (banks, songs) = with_theme(vec![bank()], &Songs::numbers(0x200), &[VIRUS_BATTLE], &theme);
    let mut a = BattleAudio::with_banks(banks, songs);
    let mut out = Vec::new();
    a.handle_actions([CueAction::Play(SoundCue::Music(VIRUS_BATTLE)), CueAction::Play(SoundCue::Effect(SoundId(0x94)))]);
    for _ in 0..10 {
        a.tick(&mut out);
    }
    assert_eq!((a.playing_music_of(BankId(0)), a.playing_music_of(BankId(1))), (None, Some(21)));
    assert!(a.effects_driver().player(PlayerId(16)).unwrap().is_playing(), "M4A SFX plays alongside SDAT BGM");
    let peak = out.iter().flat_map(|s| *s).map(f32::abs).fold(0.0_f32, f32::max);
    assert!(peak > 0.05 && peak <= 1.0, "audible mixed audio, peak={peak}");

    // Pinch + rollback Winner transition
    a.handle_actions([CueAction::Play(SoundCue::Pinch(true)), CueAction::Play(SoundCue::Music(WINNER))]);
    a.tick(&mut out);
    a.tick(&mut out);
    assert_eq!((a.playing_music_of(BankId(0)), a.playing_music_of(BankId(1))), (Some(0x1F), None));
    a.handle_actions([CueAction::Cancel(SoundCue::Music(WINNER))]);
    a.tick(&mut out);
    a.tick(&mut out);
    assert_eq!((a.playing_music_of(BankId(0)), a.playing_music_of(BankId(1))), (None, Some(21)));
}

#[test]
fn voice_bank_mixes_at_effects_level_and_clones_deterministically() {
    let wave = sdat::Wave {
        samples: (0..2048).map(|i| if (i / 16) % 2 == 0 { 16000 } else { -16000 }).collect(),
        sample_rate: 11_025,
        looped: false,
        loop_start: 0,
        loop_end: 2048,
    };
    let mut clips = std::collections::BTreeMap::new();
    clips.insert(
        0x27F,
        sdat::VoiceClip {
            volume: 80,
            steps: vec![sdat::VoiceStep { wave: 0, delay_samples: 0 }],
        },
    );
    let voice_bank = Arc::new(sdat::VoiceBank { waves: vec![wave], clips });

    let mut a = BattleAudio::new(bank(), Songs::numbers(0x200));
    a.set_voice_bank(Some(voice_bank));
    a.play_voice(0x27F, 1);

    let mut snapshot = a.clone();
    let (mut out_a, mut out_b) = (Vec::new(), Vec::new());
    for _ in 0..4 {
        a.tick(&mut out_a);
        snapshot.tick(&mut out_b);
    }
    assert_eq!(out_a, out_b, "cloned BattleAudio must render identical voice samples");
    let peak = out_a.iter().flat_map(|s| *s).map(f32::abs).fold(0.0_f32, f32::max);
    assert!(peak > 0.1 && peak <= 1.0, "expected audible voice mix, peak={peak}");

    // Muting effects silences voices cleanly.
    a.set_levels(1.0, 0.0);
    a.play_voice(0x27F, 1);
    let mut muted = Vec::new();
    a.tick(&mut muted);
    assert!(muted.iter().all(|s| s[0] == 0.0 && s[1] == 0.0), "effects=0 must mute voices");
}

#[test]
fn wsc_theme_mixes_with_m4a_effects_and_handles_pinch_and_rollback() {
    let mut pitch_table = [0u16; 96];
    pitch_table[45] = 0x0729;
    let track_data = vec![0xF6, 0, 0xF7, 0, 0xF5, 0, 0xFD, 12, 45, 16, 0xF0, 0xFB, 0xFF];
    let wsc_bank = Arc::new(wsc::SoundBank::N1Battle(wsc::bank::N1BattleBank {
        pitch_table,
        drum_map: [0; 48],
        waveforms: vec![[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0]],
        pitch_envelopes: vec![wsc::bank::PitchEnvelope { steps: vec![(1, 0)], loop_to: None }],
        volume_envelopes: vec![wsc::bank::VolumeEnvelope { steps: vec![(1, 0)] }],
        pan_table: [0; 32],
        drum_blob: Vec::new(),
        drums: Vec::new(),
        song_blob: track_data,
        songs: vec![
            None,
            None,
            Some(wsc::bank::Song { tracks: vec![(5, 0)], looping: true }),
        ],
    }));

    let theme = Theme::wsc(wsc_bank, 2);
    let (banks, songs) = with_theme(vec![bank()], &Songs::numbers(0x200), &[VIRUS_BATTLE], &theme);
    let mut a = BattleAudio::with_banks(banks, songs);
    let mut out = Vec::new();
    a.handle_actions([
        CueAction::Play(SoundCue::Music(VIRUS_BATTLE)),
        CueAction::Play(SoundCue::Effect(SoundId(0x94))),
    ]);
    for _ in 0..10 {
        a.tick(&mut out);
    }
    assert_eq!((a.playing_music_of(BankId(0)), a.playing_music_of(BankId(1))), (None, Some(2)));
    assert!(a.effects_driver().player(PlayerId(16)).unwrap().is_playing(), "M4A SFX plays alongside WSC BGM");
    let peak = out.iter().flat_map(|s| *s).map(f32::abs).fold(0.0_f32, f32::max);
    assert!(peak > 0.05 && peak <= 1.0, "audible mixed audio, peak={peak}");

    // Pinch + rollback Winner transition
    a.handle_actions([CueAction::Play(SoundCue::Pinch(true)), CueAction::Play(SoundCue::Music(WINNER))]);
    a.tick(&mut out);
    a.tick(&mut out);
    assert_eq!((a.playing_music_of(BankId(0)), a.playing_music_of(BankId(1))), (Some(0x1F), None));
    a.handle_actions([CueAction::Cancel(SoundCue::Music(WINNER))]);
    a.tick(&mut out);
    a.tick(&mut out);
    assert_eq!((a.playing_music_of(BankId(0)), a.playing_music_of(BankId(1))), (None, Some(2)));
}

#[test]
fn exews_theme_mixes_with_m4a_effects_and_handles_pinch_and_rollback() {
    let mut pitch_table = [0u16; 143];
    pitch_table[0x39] = 0x076F;
    let mut vol_scale_table = [0u8; 256];
    for e in 0..16u8 {
        for v in 0..16u8 {
            let s = ((u16::from(e) * u16::from(v) + 7) / 15).min(15) as u8;
            vol_scale_table[usize::from((e << 4) | v)] = s << 4;
        }
    }
    let song_blob = vec![0x08, 0x00, 0x0C, 0x00, 0xFD, 0xF0, 0x39, 16, 0xB0, 0xF0];
    let wsc_bank = Arc::new(wsc::SoundBank::ExeWs(wsc::bank::ExeWsBank {
        pitch_table,
        waveforms: vec![[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0]],
        volume_envelopes: [0xF0; 160],
        vol_scale_table,
        vibrato_table: [0; 256],
        sweep_table: [0; 15],
        song_blob,
        songs: vec![
            None,
            Some(wsc::bank::WsSong { tracks: vec![wsc::bank::WsTrack { slot: 4, hw_ch: 0, offset: 0 }], looping: true }),
        ],
    }));

    let theme = Theme::wsc(wsc_bank, 1);
    let (banks, songs) = with_theme(vec![bank()], &Songs::numbers(0x200), &[VIRUS_BATTLE], &theme);
    let mut a = BattleAudio::with_banks(banks, songs);
    let mut out = Vec::new();
    a.handle_actions([
        CueAction::Play(SoundCue::Music(VIRUS_BATTLE)),
        CueAction::Play(SoundCue::Effect(SoundId(0x94))),
    ]);
    for _ in 0..10 {
        a.tick(&mut out);
    }
    assert_eq!((a.playing_music_of(BankId(0)), a.playing_music_of(BankId(1))), (None, Some(1)));
    assert!(a.effects_driver().player(PlayerId(16)).unwrap().is_playing(), "M4A SFX plays alongside EXEWS BGM");
    let peak = out.iter().flat_map(|s| *s).map(f32::abs).fold(0.0_f32, f32::max);
    assert!(peak > 0.05 && peak <= 1.0, "audible mixed EXEWS audio, peak={peak}");

    let mut snap = a.clone();
    let (mut sa, mut sb) = (Vec::new(), Vec::new());
    a.handle_actions([CueAction::Play(SoundCue::Pinch(true))]);
    snap.handle_actions([CueAction::Play(SoundCue::Pinch(true))]);
    a.tick(&mut sa);
    snap.tick(&mut sb);
    assert_eq!(sa, sb, "cloned EXEWS BattleAudio must render identically");
}

#[test]
fn gcn_theme_mixes_with_m4a_effects_and_handles_pinch_and_rollback() {
    let mut coefs = [0i16; 16];
    coefs[0] = 2048;
    let mut dsp = vec![0u8; gcn::dsp::HEADER_SIZE + 2 * gcn::dsp::FRAME_BYTES];
    dsp[0..4].copy_from_slice(&28u32.to_be_bytes());
    dsp[4..8].copy_from_slice(&32u32.to_be_bytes());
    dsp[8..12].copy_from_slice(&32_000u32.to_be_bytes());
    dsp[0x1C..0x1E].copy_from_slice(&coefs[0].to_be_bytes());
    dsp[gcn::dsp::HEADER_SIZE..gcn::dsp::HEADER_SIZE + 8]
        .copy_from_slice(&[0x09, 0x11, 0x11, 0x11, 0x11, 0x00, 0x00, 0x00]);
    dsp[gcn::dsp::HEADER_SIZE + 8..gcn::dsp::HEADER_SIZE + 16]
        .copy_from_slice(&[0x09, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x00]);
    let track = gcn::bank::TrackData::from_dsp_pair(&dsp, &dsp, 120, true, 0).unwrap();
    let gcn_bank = Arc::new(gcn::SoundBank::from_tracks(*b"GREJ08", [(gcn::SongId(16), track)]));

    let theme = Theme::gcn(gcn_bank, 16);
    let (banks, songs) = with_theme(vec![bank()], &Songs::numbers(0x200), &[VIRUS_BATTLE], &theme);
    let mut a = BattleAudio::with_banks(banks, songs);
    let mut out = Vec::new();
    a.handle_actions([
        CueAction::Play(SoundCue::Music(VIRUS_BATTLE)),
        CueAction::Play(SoundCue::Effect(SoundId(0x94))),
    ]);
    for _ in 0..10 {
        a.tick(&mut out);
    }
    assert_eq!((a.playing_music_of(BankId(0)), a.playing_music_of(BankId(1))), (None, Some(16)));
    assert!(a.effects_driver().player(PlayerId(16)).unwrap().is_playing(), "M4A SFX plays alongside GCN BGM");
    let peak = out.iter().flat_map(|s| *s).map(f32::abs).fold(0.0_f32, f32::max);
    assert!(peak > 0.05 && peak <= 1.0, "audible mixed audio, peak={peak}");

    // Deterministic rollback snapshot & Pinch + Winner cancel
    let mut snap = a.clone();
    let (mut sa, mut sb) = (Vec::new(), Vec::new());
    a.handle_actions([CueAction::Play(SoundCue::Pinch(true))]);
    snap.handle_actions([CueAction::Play(SoundCue::Pinch(true))]);
    a.tick(&mut sa);
    snap.tick(&mut sb);
    assert_eq!(sa, sb);

    a.handle_actions([CueAction::Play(SoundCue::Music(WINNER))]);
    a.tick(&mut out);
    a.tick(&mut out);
    assert_eq!((a.playing_music_of(BankId(0)), a.playing_music_of(BankId(1))), (Some(0x1F), None));
    a.handle_actions([CueAction::Cancel(SoundCue::Music(WINNER))]);
    a.tick(&mut out);
    a.tick(&mut out);
    assert_eq!((a.playing_music_of(BankId(0)), a.playing_music_of(BankId(1))), (None, Some(16)));
}
