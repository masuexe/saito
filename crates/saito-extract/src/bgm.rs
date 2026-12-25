//! GBA music catalogs for EXE1–6 and optional EXE4.5 and Battle Chip GP images.
//!
//! Every track in each ROM's M4A music player (`PlayerId(31)`) is extracted into
//! `m4a::SoundBank` when the game loads (or on-demand from `RomSource` for
//! audio-only games EXE1 and EXE2). Entries are ordered to match the official
//! *Mega Man Battle Network Legacy Collection* (ROCKMAN EXE 合集) Music Player
//! tracklist, with ROM-only extras (reused earlier-game tracks, short fanfare
//! variants, and BN4's unused alternate battle track) appended at the end of
//! each game's list.

/// One GBA BGM entry. The song index addresses the extracted bank.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GbaBgmTrack {
    pub key: &'static str,
    pub song_id: u16,
    pub looping: bool,
}

/// Optional audio-only games extracted directly from `RomSource` (e.g. Legacy
/// Collection Vol. 1 `exe1.dat` / `exe2.dat` or ROM files) without requiring a
/// playable battle content pack. Candidate ROM codes are listed in preference
/// order. GP keeps the original Japanese default when both are present.
pub const EXTRA_BGM_GAMES: &[(&str, &[&str])] = &[
    ("exe45", &["BR4J"]),
    ("exegp", &["A89J", "A89E"]),
    ("exe1", &["AREE", "AREJ", "AREP"]),
    ("exe2", &["AE2E", "AE2J", "AE2P"]),
    ("exe3", &["A6BE", "A3XE", "A6BJ", "A3XJ", "A6BP", "A3XP"]),
];

/// Game ID for *Rockman EXE N1 Battle* (WonderSwan Color, audio-only optional ROM).
pub const EXEN1B_GAME: &str = "exen1b";

/// Game ID for *Rockman EXE WS* (WonderSwan Color, audio-only optional ROM).
pub const EXEWS_GAME: &str = "exews";

/// Game ID for *Rockman EXE Transmission* / *Mega Man Network Transmission*
/// (Nintendo GameCube, audio-only optional disc image).
pub const EXETM_GAME: &str = "exetm";

/// All optional audio-only titles (GBA M4A + WSC PSG + GameCube DSP/THP) that may populate `extra_sound`.
pub fn extra_audio_games() -> impl Iterator<Item = &'static str> {
    EXTRA_BGM_GAMES
        .iter()
        .map(|&(g, _)| g)
        .chain([EXEN1B_GAME, EXETM_GAME, EXEWS_GAME])
}

/// Complete EXE1 (BN1) GBA BGM catalog (`0x000..=0x015`), ordered per Legacy Collection Vol. 1.
pub const EXE1_BGM_TRACKS: &[GbaBgmTrack] = &[
    GbaBgmTrack { key: "title-screen", song_id: 0x000, looping: true },
    GbaBgmTrack { key: "acdc-town", song_id: 0x001, looping: true },
    GbaBgmTrack { key: "school", song_id: 0x014, looping: true },
    GbaBgmTrack { key: "indoors", song_id: 0x002, looping: true },
    GbaBgmTrack { key: "suspicious-mood", song_id: 0x003, looping: true },
    GbaBgmTrack { key: "event-occurance", song_id: 0x004, looping: true },
    GbaBgmTrack { key: "transmission", song_id: 0x005, looping: false },
    GbaBgmTrack { key: "fire-field", song_id: 0x006, looping: true },
    GbaBgmTrack { key: "running-through-cyber-world", song_id: 0x007, looping: true },
    GbaBgmTrack { key: "boundless-network", song_id: 0x008, looping: true },
    GbaBgmTrack { key: "hour-of-fate", song_id: 0x009, looping: true },
    GbaBgmTrack { key: "cold-and-silent", song_id: 0x00A, looping: true },
    GbaBgmTrack { key: "red-or-blue", song_id: 0x00B, looping: true },
    GbaBgmTrack { key: "electrical-crisis", song_id: 0x00C, looping: true },
    GbaBgmTrack { key: "void", song_id: 0x00D, looping: true },
    GbaBgmTrack { key: "operation", song_id: 0x00E, looping: true },
    GbaBgmTrack { key: "net-battle", song_id: 0x00F, looping: true },
    GbaBgmTrack { key: "final-battle", song_id: 0x010, looping: true },
    GbaBgmTrack { key: "winner", song_id: 0x011, looping: true },
    GbaBgmTrack { key: "game-over", song_id: 0x012, looping: false },
    GbaBgmTrack { key: "loser", song_id: 0x015, looping: true },
    GbaBgmTrack { key: "credits", song_id: 0x013, looping: true },
];

/// Complete EXE2 (BN2) GBA BGM catalog (`0x000..=0x025`), ordered per Legacy Collection Vol. 1.
pub const EXE2_BGM_TRACKS: &[GbaBgmTrack] = &[
    GbaBgmTrack { key: "title-screen", song_id: 0x000, looping: true },
    GbaBgmTrack { key: "secret-maneuver", song_id: 0x001, looping: true },
    GbaBgmTrack { key: "acdc-town", song_id: 0x002, looping: true },
    GbaBgmTrack { key: "okuden-valley", song_id: 0x005, looping: true },
    GbaBgmTrack { key: "marine-harbor", song_id: 0x006, looping: true },
    GbaBgmTrack { key: "official-center", song_id: 0x007, looping: true },
    GbaBgmTrack { key: "going-on-a-journey", song_id: 0x008, looping: true },
    GbaBgmTrack { key: "foreign-town", song_id: 0x009, looping: true },
    GbaBgmTrack { key: "netopia-castle", song_id: 0x00A, looping: true },
    GbaBgmTrack { key: "alley", song_id: 0x023, looping: true },
    GbaBgmTrack { key: "dungeon", song_id: 0x024, looping: true },
    GbaBgmTrack { key: "sky-travel", song_id: 0x00B, looping: true },
    GbaBgmTrack { key: "determination", song_id: 0x00C, looping: true },
    GbaBgmTrack { key: "suspicious-mood", song_id: 0x00D, looping: true },
    GbaBgmTrack { key: "event-occurance", song_id: 0x00E, looping: true },
    GbaBgmTrack { key: "facing-sadness", song_id: 0x00F, looping: true },
    GbaBgmTrack { key: "proof-of-courage", song_id: 0x010, looping: true },
    GbaBgmTrack { key: "transmission", song_id: 0x011, looping: false },
    GbaBgmTrack { key: "smoky-field", song_id: 0x012, looping: true },
    GbaBgmTrack { key: "time-limit", song_id: 0x013, looping: true },
    GbaBgmTrack { key: "serious-mission", song_id: 0x014, looping: true },
    GbaBgmTrack { key: "fear-in-the-castle", song_id: 0x015, looping: true },
    GbaBgmTrack { key: "magnetic-airplane", song_id: 0x016, looping: true },
    GbaBgmTrack { key: "you-cant-go-back", song_id: 0x017, looping: true },
    GbaBgmTrack { key: "internet-world", song_id: 0x018, looping: true },
    GbaBgmTrack { key: "fearful", song_id: 0x019, looping: true },
    GbaBgmTrack { key: "know-the-truth", song_id: 0x01A, looping: true },
    GbaBgmTrack { key: "virus-battle", song_id: 0x01B, looping: true },
    GbaBgmTrack { key: "boss-battle", song_id: 0x01C, looping: true },
    GbaBgmTrack { key: "final-battle", song_id: 0x01D, looping: true },
    GbaBgmTrack { key: "style-change", song_id: 0x01F, looping: true },
    GbaBgmTrack { key: "pressure", song_id: 0x022, looping: true },
    GbaBgmTrack { key: "credits", song_id: 0x025, looping: true },
];

/// Complete EXE3 (BN3) GBA BGM catalog (30 tracks), ordered per Legacy Collection Vol. 1.
/// Shared EXE1/EXE2 tracks (`school`, `indoors`, `winner`, `style-change`, `loser`, `game-over`)
/// are kept once under their originating game (EXE1 / EXE2) to avoid duplicates.
pub const EXE3_BGM_TRACKS: &[GbaBgmTrack] = &[
    GbaBgmTrack { key: "title-screen", song_id: 0x000, looping: true },
    GbaBgmTrack { key: "www-theme", song_id: 0x001, looping: true },
    GbaBgmTrack { key: "acdc-town", song_id: 0x002, looping: true },
    GbaBgmTrack { key: "netbattle-4", song_id: 0x005, looping: true },
    GbaBgmTrack { key: "yoka", song_id: 0x006, looping: true },
    GbaBgmTrack { key: "beach-street", song_id: 0x007, looping: true },
    GbaBgmTrack { key: "scilab", song_id: 0x008, looping: true },
    GbaBgmTrack { key: "tv-station", song_id: 0x009, looping: true },
    GbaBgmTrack { key: "n1-grand-prix", song_id: 0x00A, looping: true },
    GbaBgmTrack { key: "hades-isle", song_id: 0x00B, looping: true },
    GbaBgmTrack { key: "wily-lab", song_id: 0x024, looping: true },
    GbaBgmTrack { key: "suspicious-mood", song_id: 0x00C, looping: true },
    GbaBgmTrack { key: "event-occurance", song_id: 0x00D, looping: true },
    GbaBgmTrack { key: "wipe-your-tears", song_id: 0x00E, looping: true },
    GbaBgmTrack { key: "proof-of-courage", song_id: 0x00F, looping: true },
    GbaBgmTrack { key: "transmission", song_id: 0x010, looping: false },
    GbaBgmTrack { key: "blind-mode", song_id: 0x011, looping: true },
    GbaBgmTrack { key: "maze-of-wildness", song_id: 0x012, looping: true },
    GbaBgmTrack { key: "save-a-life", song_id: 0x013, looping: true },
    GbaBgmTrack { key: "final-transmission", song_id: 0x015, looping: true },
    GbaBgmTrack { key: "network", song_id: 0x016, looping: true },
    GbaBgmTrack { key: "undernet", song_id: 0x017, looping: true },
    GbaBgmTrack { key: "secret-area", song_id: 0x018, looping: true },
    GbaBgmTrack { key: "virus-battle", song_id: 0x019, looping: true },
    GbaBgmTrack { key: "boss-battle", song_id: 0x01A, looping: true },
    GbaBgmTrack { key: "final-battle", song_id: 0x01B, looping: true },
    GbaBgmTrack { key: "tournament-battle", song_id: 0x01C, looping: true },
    GbaBgmTrack { key: "boss-prelude", song_id: 0x022, looping: true },
    GbaBgmTrack { key: "navi-customizer", song_id: 0x025, looping: true },
    GbaBgmTrack { key: "credits", song_id: 0x023, looping: true },
];

/// Complete EXE4 (BN4) GBA BGM catalog (`0x000..=0x021`), ordered per Legacy Collection.
pub const EXE4_BGM_TRACKS: &[GbaBgmTrack] = &[
    GbaBgmTrack { key: "title-screen", song_id: 0x000, looping: true },
    GbaBgmTrack { key: "naxa", song_id: 0x008, looping: true },
    GbaBgmTrack { key: "acdc-town", song_id: 0x002, looping: true },
    GbaBgmTrack { key: "indoors", song_id: 0x003, looping: true },
    GbaBgmTrack { key: "elec-town", song_id: 0x004, looping: true },
    GbaBgmTrack { key: "crises", song_id: 0x00B, looping: true },
    GbaBgmTrack { key: "transmission", song_id: 0x00E, looping: false },
    GbaBgmTrack { key: "elec-tower-comp", song_id: 0x00F, looping: true },
    GbaBgmTrack { key: "virus-battle", song_id: 0x014, looping: true },
    GbaBgmTrack { key: "winner-special", song_id: 0x018, looping: true },
    GbaBgmTrack { key: "silent-darkness", song_id: 0x001, looping: true },
    GbaBgmTrack { key: "den-dome", song_id: 0x005, looping: true },
    GbaBgmTrack { key: "player-admission", song_id: 0x009, looping: true },
    GbaBgmTrack { key: "tournament-battle", song_id: 0x017, looping: true },
    GbaBgmTrack { key: "event-occurance", song_id: 0x01F, looping: true },
    GbaBgmTrack { key: "network", song_id: 0x012, looping: true },
    GbaBgmTrack { key: "castillo", song_id: 0x006, looping: true },
    GbaBgmTrack { key: "vampire-mansion", song_id: 0x00A, looping: true },
    GbaBgmTrack { key: "toyrobo-comp", song_id: 0x010, looping: true },
    GbaBgmTrack { key: "vampire", song_id: 0x020, looping: true },
    GbaBgmTrack { key: "boss-prelude", song_id: 0x01B, looping: true },
    GbaBgmTrack { key: "boss-battle", song_id: 0x015, looping: true },
    GbaBgmTrack { key: "navi-customizer", song_id: 0x01D, looping: true },
    GbaBgmTrack { key: "foreign-town", song_id: 0x007, looping: true },
    GbaBgmTrack { key: "undernet", song_id: 0x013, looping: true },
    GbaBgmTrack { key: "sad", song_id: 0x00C, looping: true },
    GbaBgmTrack { key: "heroism", song_id: 0x00D, looping: true },
    GbaBgmTrack { key: "asteroid-comp", song_id: 0x011, looping: true },
    GbaBgmTrack { key: "game-over", song_id: 0x01A, looping: false },
    GbaBgmTrack { key: "loser", song_id: 0x019, looping: true },
    GbaBgmTrack { key: "final-battle", song_id: 0x016, looping: true },
    GbaBgmTrack { key: "credits", song_id: 0x01C, looping: true },
    // ROM-only extras not listed separately in Legacy Collection Music Player:
    GbaBgmTrack { key: "winner", song_id: 0x01E, looping: false },
    GbaBgmTrack { key: "virus-battle-alt", song_id: 0x021, looping: true },
];

/// Complete EXE5 (BN5) GBA BGM catalog (`0x001..=0x009`, `0x00B..=0x024`), ordered per Legacy Collection.
pub const EXE5_BGM_TRACKS: &[GbaBgmTrack] = &[
    GbaBgmTrack { key: "title-screen", song_id: 0x001, looping: true },
    GbaBgmTrack { key: "nebula-theme", song_id: 0x002, looping: true },
    GbaBgmTrack { key: "acdc-town", song_id: 0x003, looping: true },
    GbaBgmTrack { key: "indoors", song_id: 0x004, looping: true },
    GbaBgmTrack { key: "scilab", song_id: 0x005, looping: true },
    GbaBgmTrack { key: "crises", song_id: 0x00C, looping: true },
    GbaBgmTrack { key: "transmission", song_id: 0x00F, looping: false },
    GbaBgmTrack { key: "main-comp", song_id: 0x010, looping: true },
    GbaBgmTrack { key: "virus-battle", song_id: 0x015, looping: true },
    GbaBgmTrack { key: "winner-0", song_id: 0x019, looping: true },
    GbaBgmTrack { key: "oran-island", song_id: 0x006, looping: true },
    GbaBgmTrack { key: "event-occurance", song_id: 0x00B, looping: true },
    GbaBgmTrack { key: "drill-comp", song_id: 0x011, looping: true },
    GbaBgmTrack { key: "network", song_id: 0x013, looping: true },
    GbaBgmTrack { key: "boss-prelude", song_id: 0x01C, looping: true },
    GbaBgmTrack { key: "liberate", song_id: 0x022, looping: true },
    GbaBgmTrack { key: "boss-battle", song_id: 0x016, looping: true },
    GbaBgmTrack { key: "liberate-boss-fanfare", song_id: 0x018, looping: false },
    GbaBgmTrack { key: "navi-customizer", song_id: 0x01E, looping: true },
    GbaBgmTrack { key: "queen-bohemia", song_id: 0x007, looping: true },
    GbaBgmTrack { key: "ship-comp", song_id: 0x020, looping: true },
    GbaBgmTrack { key: "end-city", song_id: 0x008, looping: true },
    GbaBgmTrack { key: "castle-comp", song_id: 0x021, looping: true },
    GbaBgmTrack { key: "undernet", song_id: 0x014, looping: true },
    GbaBgmTrack { key: "sad", song_id: 0x00D, looping: true },
    GbaBgmTrack { key: "you-are-not-alone", song_id: 0x00E, looping: true },
    GbaBgmTrack { key: "dark-chip-factory", song_id: 0x009, looping: true },
    GbaBgmTrack { key: "factory-comp", song_id: 0x012, looping: true },
    GbaBgmTrack { key: "trial", song_id: 0x023, looping: true },
    GbaBgmTrack { key: "1turn-delete", song_id: 0x024, looping: false },
    GbaBgmTrack { key: "game-over", song_id: 0x01B, looping: false },
    GbaBgmTrack { key: "loser", song_id: 0x01A, looping: true },
    GbaBgmTrack { key: "final-battle", song_id: 0x017, looping: true },
    GbaBgmTrack { key: "credits", song_id: 0x01D, looping: true },
    // ROM-only short fanfare variant:
    GbaBgmTrack { key: "winner-1", song_id: 0x01F, looping: false },
];

/// Complete EXE6 (BN6) GBA BGM catalog (`0x001..=0x025`), ordered per Legacy Collection.
pub const EXE6_BGM_TRACKS: &[GbaBgmTrack] = &[
    GbaBgmTrack { key: "title-screen", song_id: 0x001, looping: true },
    GbaBgmTrack { key: "www-theme", song_id: 0x002, looping: true },
    GbaBgmTrack { key: "cyber-city", song_id: 0x003, looping: true },
    GbaBgmTrack { key: "indoors", song_id: 0x004, looping: true },
    GbaBgmTrack { key: "school", song_id: 0x005, looping: true },
    GbaBgmTrack { key: "crises", song_id: 0x00C, looping: true },
    GbaBgmTrack { key: "transmission", song_id: 0x00F, looping: false },
    GbaBgmTrack { key: "robo-control-comp", song_id: 0x010, looping: true },
    GbaBgmTrack { key: "seaside-town", song_id: 0x006, looping: true },
    GbaBgmTrack { key: "aquarium-comp", song_id: 0x011, looping: true },
    GbaBgmTrack { key: "shark-chase", song_id: 0x023, looping: true },
    GbaBgmTrack { key: "virus-battle", song_id: 0x015, looping: true },
    GbaBgmTrack { key: "winner-0", song_id: 0x019, looping: true },
    GbaBgmTrack { key: "green-town", song_id: 0x008, looping: true },
    GbaBgmTrack { key: "event-occurance", song_id: 0x00B, looping: true },
    GbaBgmTrack { key: "judge-tree-comp", song_id: 0x012, looping: true },
    GbaBgmTrack { key: "boss-prelude", song_id: 0x01C, looping: true },
    GbaBgmTrack { key: "boss-battle", song_id: 0x016, looping: true },
    GbaBgmTrack { key: "network", song_id: 0x013, looping: true },
    GbaBgmTrack { key: "sky-town", song_id: 0x007, looping: true },
    GbaBgmTrack { key: "sad", song_id: 0x00D, looping: true },
    GbaBgmTrack { key: "mr-weather-comp", song_id: 0x00A, looping: true },
    GbaBgmTrack { key: "cyberbeasts", song_id: 0x021, looping: true },
    GbaBgmTrack { key: "acdc-town", song_id: 0x024, looping: true },
    GbaBgmTrack { key: "happy", song_id: 0x00E, looping: true },
    GbaBgmTrack { key: "undernet", song_id: 0x014, looping: true },
    GbaBgmTrack { key: "navi-customizer", song_id: 0x01E, looping: true },
    GbaBgmTrack { key: "expo", song_id: 0x025, looping: true },
    GbaBgmTrack { key: "graveyard-area", song_id: 0x009, looping: true },
    GbaBgmTrack { key: "crossover-battle", song_id: 0x022, looping: true },
    GbaBgmTrack { key: "game-over", song_id: 0x01B, looping: false },
    GbaBgmTrack { key: "loser", song_id: 0x01A, looping: true },
    GbaBgmTrack { key: "pavilion", song_id: 0x018, looping: true },
    GbaBgmTrack { key: "pavilion-comp", song_id: 0x020, looping: true },
    GbaBgmTrack { key: "final-battle", song_id: 0x017, looping: true },
    GbaBgmTrack { key: "credits", song_id: 0x01D, looping: true },
    // ROM-only short fanfare variant:
    GbaBgmTrack { key: "winner-1", song_id: 0x01F, looping: false },
];

// Native song 99 is the engine's stop-music sentinel. Slot zero is
// empty in BR4J and holds the boss theme in our in-memory bank.
const EXE45_BOSS_SLOT: u16 = 0;

/// EXE4.5 omits the eight EXE4 reprises and the intro sound (68).
pub const EXE45_BGM_TRACKS: &[GbaBgmTrack] = &[
    GbaBgmTrack { key: "title-screen", song_id: 55, looping: true },
    GbaBgmTrack { key: "navi-select", song_id: 56, looping: true },
    GbaBgmTrack { key: "internet", song_id: 64, looping: true },
    GbaBgmTrack { key: "undernet", song_id: 65, looping: true },
    GbaBgmTrack { key: "chaos-area", song_id: 66, looping: true },
    GbaBgmTrack { key: "virus-battle", song_id: 98, looping: true },
    GbaBgmTrack { key: "boss-battle", song_id: EXE45_BOSS_SLOT, looping: true },
    GbaBgmTrack { key: "tournament-battle", song_id: 89, looping: true },
    GbaBgmTrack { key: "advancement", song_id: 60, looping: true },
    GbaBgmTrack { key: "champion", song_id: 63, looping: true },
    GbaBgmTrack { key: "instructions", song_id: 58, looping: true },
    GbaBgmTrack { key: "metalman-game", song_id: 57, looping: true },
    GbaBgmTrack { key: "windman-game", song_id: 59, looping: true },
    GbaBgmTrack { key: "napalmman-game", song_id: 61, looping: true },
    GbaBgmTrack { key: "iceman-game", song_id: 62, looping: true },
    GbaBgmTrack { key: "math-drill", song_id: 96, looping: true },
    GbaBgmTrack { key: "searchman-game", song_id: 97, looping: true },
    GbaBgmTrack { key: "credits", song_id: 67, looping: true },
    GbaBgmTrack { key: "megaman-theme", song_id: 90, looping: true },
    GbaBgmTrack { key: "roll-theme", song_id: 93, looping: true },
    GbaBgmTrack { key: "gutsman-theme", song_id: 41, looping: true },
    GbaBgmTrack { key: "numberman-theme", song_id: 94, looping: true },
    GbaBgmTrack { key: "fireman-theme", song_id: 42, looping: true },
    GbaBgmTrack { key: "woodman-theme", song_id: 45, looping: true },
    GbaBgmTrack { key: "elecman-theme", song_id: 43, looping: true },
    GbaBgmTrack { key: "aquaman-theme", song_id: 91, looping: true },
    GbaBgmTrack { key: "thunderman-theme", song_id: 95, looping: true },
    GbaBgmTrack { key: "windman-theme", song_id: 40, looping: true },
    GbaBgmTrack { key: "searchman-theme", song_id: 92, looping: true },
    GbaBgmTrack { key: "metalman-theme", song_id: 44, looping: true },
    GbaBgmTrack { key: "junkman-theme", song_id: 52, looping: true },
    GbaBgmTrack { key: "protoman-theme", song_id: 54, looping: true },
    GbaBgmTrack { key: "starman-theme", song_id: 48, looping: true },
    GbaBgmTrack { key: "napalmman-theme", song_id: 49, looping: true },
    GbaBgmTrack { key: "iceman-theme", song_id: 46, looping: true },
    GbaBgmTrack { key: "knightman-theme", song_id: 50, looping: true },
    GbaBgmTrack { key: "shadowman-theme", song_id: 47, looping: true },
    GbaBgmTrack { key: "plantman-theme", song_id: 51, looping: true },
    GbaBgmTrack { key: "bass-theme", song_id: 53, looping: true },
];

/// Battle Chip GP. Only the title ends without looping.
pub const EXEGP_BGM_TRACKS: &[GbaBgmTrack] = &[
    GbaBgmTrack { key: "title-screen", song_id: 1, looping: false },
    GbaBgmTrack { key: "announcement", song_id: 3, looping: true },
    GbaBgmTrack { key: "tender-moments", song_id: 4, looping: true },
    GbaBgmTrack { key: "player-select", song_id: 5, looping: true },
    GbaBgmTrack { key: "story", song_id: 6, looping: true },
    GbaBgmTrack { key: "chip-shop", song_id: 7, looping: true },
    GbaBgmTrack { key: "program-deck", song_id: 8, looping: true },
    GbaBgmTrack { key: "tournament-select", song_id: 9, looping: true },
    GbaBgmTrack { key: "suspense", song_id: 10, looping: true },
    GbaBgmTrack { key: "pet", song_id: 11, looping: true },
    GbaBgmTrack { key: "navi-battle", song_id: 12, looping: true },
    GbaBgmTrack { key: "rival-battle", song_id: 13, looping: true },
    GbaBgmTrack { key: "final-battle", song_id: 14, looping: true },
    GbaBgmTrack { key: "victory", song_id: 15, looping: true },
    GbaBgmTrack { key: "celebration", song_id: 16, looping: true },
    GbaBgmTrack { key: "credits", song_id: 17, looping: true },
];

/// Rockman EXE N1 Battle (WonderSwan Color, songs `0x02..=0x11`), ordered per
/// *ROCKMAN.EXE SOUND BOX* Disc 6 (`6-17..6-32`). Only the title ends without looping.
pub const EXEN1B_BGM_TRACKS: &[GbaBgmTrack] = &[
    GbaBgmTrack { key: "title-screen", song_id: 0x02, looping: false },
    GbaBgmTrack { key: "announcement", song_id: 0x03, looping: true },
    GbaBgmTrack { key: "player-select", song_id: 0x05, looping: true },
    GbaBgmTrack { key: "tender-moments", song_id: 0x04, looping: true },
    GbaBgmTrack { key: "story", song_id: 0x06, looping: true },
    GbaBgmTrack { key: "suspense", song_id: 0x0A, looping: true },
    GbaBgmTrack { key: "chip-shop", song_id: 0x07, looping: true },
    GbaBgmTrack { key: "tournament-select", song_id: 0x09, looping: true },
    GbaBgmTrack { key: "program-deck", song_id: 0x08, looping: true },
    GbaBgmTrack { key: "navi-battle", song_id: 0x0C, looping: true },
    GbaBgmTrack { key: "rival-battle", song_id: 0x0D, looping: true },
    GbaBgmTrack { key: "pet", song_id: 0x0B, looping: true },
    GbaBgmTrack { key: "final-battle", song_id: 0x0E, looping: true },
    GbaBgmTrack { key: "victory", song_id: 0x0F, looping: true },
    GbaBgmTrack { key: "celebration", song_id: 0x10, looping: true },
    GbaBgmTrack { key: "credits", song_id: 0x11, looping: true },
];

/// *Rockman EXE Transmission* / *Mega Man Network Transmission* (Nintendo GameCube),
/// ordered per *ROCKMAN EXE TRANSMISSION SOUND TRACK* (SuperSweep, `SRIN-1105`, tracks 01–28),
/// with the JP-only vocal OP movie (`i20advtz.thp`) and ROM-only unused track
/// (`BM20_32`) appended at the end.
pub const EXETM_BGM_TRACKS: &[GbaBgmTrack] = &[
    GbaBgmTrack { key: "title-screen", song_id: 0, looping: true },
    GbaBgmTrack { key: "peaceful-event", song_id: 24, looping: true },
    GbaBgmTrack { key: "densan-area", song_id: 1, looping: true },
    GbaBgmTrack { key: "net-on-fire", song_id: 2, looping: true },
    GbaBgmTrack { key: "eyecatch", song_id: 21, looping: false },
    GbaBgmTrack { key: "nettos-room", song_id: 22, looping: true },
    GbaBgmTrack { key: "garden-comp", song_id: 3, looping: true },
    GbaBgmTrack { key: "elec-town-comp", song_id: 4, looping: true },
    GbaBgmTrack { key: "waterworks-comp", song_id: 5, looping: true },
    GbaBgmTrack { key: "bank-comp", song_id: 6, looping: true },
    GbaBgmTrack { key: "navi-battle", song_id: 16, looping: true },
    GbaBgmTrack { key: "clear", song_id: 20, looping: false },
    GbaBgmTrack { key: "arcade-comp", song_id: 7, looping: true },
    GbaBgmTrack { key: "power-plant-comp", song_id: 8, looping: true },
    GbaBgmTrack { key: "suspicious-event", song_id: 25, looping: true },
    GbaBgmTrack { key: "old-generation-area", song_id: 9, looping: true },
    GbaBgmTrack { key: "gravity-anomaly-area", song_id: 10, looping: true },
    GbaBgmTrack { key: "zero-gravity-area", song_id: 11, looping: true },
    GbaBgmTrack { key: "zero-account", song_id: 12, looping: true },
    GbaBgmTrack { key: "vs-zero", song_id: 17, looping: true },
    GbaBgmTrack { key: "threat-event", song_id: 26, looping: true },
    GbaBgmTrack { key: "new-determination", song_id: 27, looping: true },
    GbaBgmTrack { key: "legendary-www-area", song_id: 14, looping: true },
    GbaBgmTrack { key: "www-ruins-comp", song_id: 13, looping: true },
    GbaBgmTrack { key: "undernet", song_id: 15, looping: true },
    GbaBgmTrack { key: "firewall", song_id: 18, looping: true },
    GbaBgmTrack { key: "dream-virus-r", song_id: 19, looping: true },
    GbaBgmTrack { key: "revival-of-zero", song_id: 28, looping: true },
    GbaBgmTrack { key: "credits", song_id: gcn::SONG_ENDING, looping: false },
    GbaBgmTrack { key: "game-over", song_id: 29, looping: false },
    // JP-only vocal OP movie & ROM-only extra:
    GbaBgmTrack { key: "opening-vocal", song_id: gcn::SONG_OPENING_VOCAL, looping: false },
    GbaBgmTrack { key: "unused-event", song_id: 23, looping: false },
];

/// *Rockman EXE WS* (WonderSwan Color, songs `0x01..=0x10`), ordered by game progression.
/// Only the title/opening theme (`0x01`) ends without looping.
pub const EXEWS_BGM_TRACKS: &[GbaBgmTrack] = &[
    GbaBgmTrack { key: "title-screen", song_id: 0x01, looping: false },
    GbaBgmTrack { key: "peaceful", song_id: 0x09, looping: true },
    GbaBgmTrack { key: "suspense", song_id: 0x0A, looping: true },
    GbaBgmTrack { key: "customize", song_id: 0x0B, looping: true },
    GbaBgmTrack { key: "fireman-stage", song_id: 0x04, looping: true },
    GbaBgmTrack { key: "internet-area", song_id: 0x02, looping: true },
    GbaBgmTrack { key: "elecman-stage", song_id: 0x05, looping: true },
    GbaBgmTrack { key: "magicman-stage", song_id: 0x03, looping: true },
    GbaBgmTrack { key: "pharaohman-stage", song_id: 0x0D, looping: true },
    GbaBgmTrack { key: "snakeman-stage", song_id: 0x0E, looping: true },
    GbaBgmTrack { key: "www-area", song_id: 0x06, looping: true },
    GbaBgmTrack { key: "boss-battle", song_id: 0x08, looping: true },
    GbaBgmTrack { key: "undernet", song_id: 0x07, looping: true },
    GbaBgmTrack { key: "final-battle", song_id: 0x0F, looping: true },
    GbaBgmTrack { key: "credits", song_id: 0x0C, looping: true },
    GbaBgmTrack { key: "ex-mode", song_id: 0x10, looping: true },
];

/// Built-in GBA / WSC / GameCube BGM catalog for `game`.
pub fn gba_bgm_tracks(game: &str) -> &'static [GbaBgmTrack] {
    match game {
        "exe1" => EXE1_BGM_TRACKS,
        "exe2" => EXE2_BGM_TRACKS,
        "exe3" => EXE3_BGM_TRACKS,
        "exe4" => EXE4_BGM_TRACKS,
        "exe5" => EXE5_BGM_TRACKS,
        "exe45" => EXE45_BGM_TRACKS,
        "exegp" => EXEGP_BGM_TRACKS,
        EXEN1B_GAME => EXEN1B_BGM_TRACKS,
        EXETM_GAME => EXETM_BGM_TRACKS,
        EXEWS_GAME => EXEWS_BGM_TRACKS,
        "exe6" => EXE6_BGM_TRACKS,
        _ => &[],
    }
}

/// Look up one GBA BGM entry by `game` and `key`.
pub fn gba_bgm_track(game: &str, key: &str) -> Option<GbaBgmTrack> {
    gba_bgm_tracks(game).iter().copied().find(|t| t.key == key)
}

/// Whether `(game, key)` is an official battle theme (used by the Music Library's
/// "Favorite all battle themes" action).
pub fn gba_bgm_is_battle_theme(game: &str, key: &str) -> bool {
    match game {
        "exe45" => matches!(key, "virus-battle" | "boss-battle" | "tournament-battle"),
        "exegp" | EXEN1B_GAME => matches!(key, "navi-battle" | "rival-battle" | "final-battle"),
        EXETM_GAME => matches!(key, "navi-battle" | "vs-zero" | "firewall" | "dream-virus-r"),
        EXEWS_GAME => matches!(key, "boss-battle" | "final-battle"),
        "exe1" => matches!(key, "operation" | "net-battle" | "final-battle"),
        "exe2" => matches!(key, "virus-battle" | "boss-battle" | "final-battle"),
        "exe3" => matches!(key, "virus-battle" | "boss-battle" | "final-battle" | "tournament-battle"),
        "exe4" => matches!(key, "virus-battle" | "tournament-battle" | "boss-battle" | "final-battle"),
        "exe5" => matches!(key, "virus-battle" | "boss-battle" | "final-battle"),
        "exe6" => matches!(key, "virus-battle" | "boss-battle" | "crossover-battle" | "final-battle"),
        _ => false,
    }
}

/// Extract a WonderSwan Color [`wsc::SoundBank`] from a *Rockman EXE N1 Battle* `.wsc` image.
pub fn extract_wsc_bgm_bank(bytes: &[u8]) -> Result<wsc::SoundBank, wsc::rom::ExtractError> {
    wsc::rom::extract(bytes)
}

/// Extract a WonderSwan Color [`wsc::SoundBank`] from a *Rockman EXE WS* `.wsc` image.
pub fn extract_exews_bgm_bank(bytes: &[u8]) -> Result<wsc::SoundBank, wsc::rom::ExtractError> {
    wsc::rom::extract_exe_ws(bytes)
}

/// Open a *Rockman EXE Transmission* GameCube disc image (`.rvz`, `.iso`, `.gcm`,
/// Stored `.zip`) or compact `.gcnbgm` audio pack for lazy on-demand playback.
pub fn open_gcn_bgm_bank(path: &std::path::Path) -> Result<gcn::SoundBank, gcn::OpenError> {
    let file = saito_files::File::open(path)?;
    gcn::SoundBank::open_reader(Box::new(file))
}

pub(crate) fn extra_roms(source: &crate::RomSource, game: &str) -> Option<Vec<crate::source::Rom>> {
    let &(_, codes) = EXTRA_BGM_GAMES.iter().find(|&&(g, _)| g == game)?;
    let wanted: Vec<String> = codes.iter().map(|c| (*c).to_string()).collect();
    let mut roms = source.find(&wanted).unwrap_or_else(|(_, found)| found);
    // An explicit GP choice must also win over an alternate region in a
    // collection or a browser's archived copies. find() orders by code.
    if game == "exegp" && let crate::RomSource::WithFiles { files, .. } = source {
        roms.sort_by_key(|r| !matches!(&r.at, crate::source::RomAt::File(path) if files.contains(path)));
    }
    Some(roms)
}

/// Extract an optional audio-only GBA `m4a::SoundBank` for `game` (e.g. `"exe1"` or `"exe2"`)
/// from `source` if any matching ROM is present. Returns `None` silently if absent.
pub fn extract_extra_bgm_bank(source: &crate::RomSource, game: &str) -> Option<m4a::SoundBank> {
    for rom in extra_roms(source, game)? {
        let Ok(bytes) = rom.read() else { continue };
        match m4a::rom::extract(&bytes) {
            Ok((mut bank, _)) => {
                if game == "exe45" {
                    let boss = bank.songs.get_mut(99)?.take()?;
                    bank.songs[usize::from(EXE45_BOSS_SLOT)] = Some(boss);
                }
                // GP plays music on 0. Move that player and its songs together
                // so the music fader, pitch and tempo use the usual GBA slot.
                if game == "exegp" {
                    if bank.players.len() != 7 {
                        return None;
                    }
                    let music = bank.players[0];
                    let empty = m4a::bank::PlayerConfig { max_tracks: 0, ..music };
                    bank.players.resize(32, empty);
                    bank.players.swap(0, 31);
                    for song in bank.songs.iter_mut().flatten() {
                        if song.player == m4a::PlayerId(0) {
                            song.player = m4a::PlayerId(31);
                        }
                    }
                }
                return Some(bank);
            }
            Err(e) => log::warn!("extracting {game} BGM from {}: {e}", rom.at),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalogs_have_unique_keys_and_song_ids() {
        for game in ["exe1", "exe2", "exe3", "exe4", "exe5", "exe6", "exe45", "exegp", EXEN1B_GAME, EXETM_GAME, EXEWS_GAME] {
            let tracks = gba_bgm_tracks(game);
            assert!(!tracks.is_empty(), "{game} catalog empty");
            let mut keys = HashSet::new();
            let mut ids = HashSet::new();
            for t in tracks {
                assert!(keys.insert(t.key), "{game}: duplicate key {}", t.key);
                assert!(ids.insert(t.song_id), "{game}: duplicate song_id 0x{:03X}", t.song_id);
            }
        }
    }

    #[test]
    fn explicit_gp_region_precedes_the_other_region_in_an_archive() {
        use crate::source::{RomSource, testing::{archive, fake_rom}};
        let dir = tempfile::tempdir().unwrap();
        let us = dir.path().join("picked.gba");
        std::fs::write(&us, fake_rom("A89E", 0x200)).unwrap();
        archive(&dir.path().join("A89J.zip"), &[("A89J.srl", &fake_rom("A89J", 0x200))]);
        let base = RomSource::Copies(dir.path().to_owned());
        let source = base.select_for_codes(&["A89J", "A89E"], &us);
        let roms = extra_roms(&source, "exegp").unwrap();
        assert_eq!(roms.iter().map(|r| r.code.as_str()).collect::<Vec<_>>(), ["A89E", "A89J"]);
    }

    #[test]
    fn extra_bgm_returns_none_silently_when_absent() {
        let dir = tempfile::tempdir().unwrap();
        let src = crate::RomSource::Copies(dir.path().to_path_buf());
        assert!(extract_extra_bgm_bank(&src, "exe1").is_none());
        assert!(extract_extra_bgm_bank(&src, "exe2").is_none());
        assert!(extract_extra_bgm_bank(&src, "exe9").is_none());
    }

    #[test]
    fn extracts_real_extra_music_when_available() {
        let Ok(src) = crate::RomSource::from_env() else { return };
        for game in ["exe1", "exe2", "exe45", "exegp"] {
            let Some(bank) = extract_extra_bgm_bank(&src, game) else {
                assert!(!crate::has_extra_bg_rom(&src, game), "{game}: present but unreadable");
                continue;
            };
            bank.validate().unwrap();
            for track in gba_bgm_tracks(game) {
                let song = bank
                    .song(m4a::SongId(track.song_id))
                    .unwrap_or_else(|| panic!("{game}/{}: missing song_id 0x{:03X}", track.key, track.song_id));
                assert_eq!(song.player, m4a::PlayerId(31));
                assert_eq!(
                    song.is_looping(),
                    track.looping,
                    "{game}/{} (0x{:03X}): looping mismatch",
                    track.key,
                    track.song_id
                );
            }
        }
    }
}
