//! A game's assets, extracted from its ROMs in memory: its graphics, its sound and the index of their names, for a
//! frontend to draw and play them (docs/design/extraction-recipes.md).
//!
//! A game's content says how its assets are extracted: its recipe in Luau (`extract/`, which the game's root gives as
//! its `extract`, so it loads with the content) states required and optional ROMs, reads them through the
//! primitives here and returns the assets in typed form; the host here
//! finishes them ([`Recipe`]). ROMs are told by the game code in their headers ([`header_code`]), in any order, and
//! read from where they are ([`RomSource`]: the Legacy Collection installed, or ROM files); none is written anywhere.
//!
//! A recipe is made from what the content's load read ([`Recipe::new`]; `saito_content::load::recipe` makes it of a
//! defined content, and `saito_content::load::extract` is the whole of it in one call: the content loaded, its
//! recipe run on the ROMs). Then [`RomSource::read`] reads the recipe's ROMs into a [`RomSet`] and
//! [`Recipe::extract`] extracts them. A frontend loads a game with it (saito-frontend's `game::Game::load`), and
//! checks the assets against the content (`saito_content::load::asset_numbers`: `saito-tool --audit-content`).
//! A sprite sheet carries its frames' timing, the ROMs' (the battle counts a sprite's steps; drawing finds the
//! frame). The crate is a library alone.

#![forbid(unsafe_code)]

pub mod backdrop;
pub mod bgm;
mod elements;
pub mod extra_bg;
mod gfx;
pub mod hd_art;
pub mod letters;
mod names;
pub mod nds;
mod recipe;
mod rom;
pub mod shapes;
mod sound;
pub mod source;
mod sprite;

pub use backdrop::{BACKDROP_COPY_FILE, BACKDROP_HASH, BackdropSource, V1_FILE, V2_FILE};
pub use bgm::{
    EXEN1B_BGM_TRACKS, EXEN1B_GAME, EXETM_BGM_TRACKS, EXETM_GAME, EXEWS_BGM_TRACKS, EXEWS_GAME, EXTRA_BGM_GAMES, GbaBgmTrack, extra_audio_games, extract_exews_bgm_bank, extract_extra_bgm_bank, extract_wsc_bgm_bank, gba_bgm_is_battle_theme, gba_bgm_track, gba_bgm_tracks, open_gcn_bgm_bank,
};
pub use extra_bg::{
    EXE1_BACKGROUNDS, EXE2_BACKGROUNDS, EXE3_BACKGROUNDS, EXTRA_BG_GAMES, ExtraBackgroundSpec, extract_extra_backgrounds, extra_background_music, extra_backgrounds, has_extra_bg_rom,
};
pub use nds::{DsBgmTrack, EXE5DS_BATTLE_THEMES, EXE5DS_BGM_TRACKS, exe5ds_rom_path, is_exe5ds_rom, set_exe5ds_rom_path};
pub use recipe::Recipe;
pub use sound::SongVersions;
pub use source::{Install, RomSource};

use crate::names::AssetNames;
use saito_content_api::AssetIndex;
use rom::Rom;
use std::{collections::BTreeMap, fmt, sync::Arc};

/// Enough header for either the GBA game code or the DS game code and file tables.
pub const HEADER_LEN: usize = 0xB0;

/// A recipe's game code: four letters and digits at 0xAC (GBA) or 0x0C (DS). `header` may be the ROM's first
/// [`HEADER_LEN`] bytes alone, so that a host reading ROMs out of archives can match them against the recipes'
/// declarations ([`Recipe::roms`]) before it reads one whole. None: no game code there.
pub fn header_code(header: &[u8]) -> Option<&str> {
    let header = header.get(..HEADER_LEN)?;
    let nitro = nds::has_nitro_header(header);
    let offset = if nitro { 0x0C } else { 0xAC };
    let code = std::str::from_utf8(&header[offset..offset + 4]).ok()?;
    // Cartridge codes are unique only within a platform. In particular,
    // A6BJ is both a GBA EXE3 game and a DS Star Force game. Only DS
    // codes declared by DS recipes enter the common lookup table.
    if nitro != matches!(code, "B6XJ") {
        return None;
    }
    code.bytes().all(|b| b.is_ascii_alphanumeric()).then_some(code)
}

#[derive(Debug)]
pub struct Error(pub(crate) String);
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self(e.to_string())
    }
}

/// A game's ROMs, owned, for its recipe ([`Recipe::rom_set`]): each of the codes the recipe states at most once,
/// each recognized by its header's code. A ROM missing is one not inserted; the recipe requires every code in `Recipe::roms`.
pub struct RomSet {
    game: String,
    codes: Vec<String>,
    roms: BTreeMap<String, Arc<Rom>>,
}
impl RomSet {
    /// An empty set of game `game`'s ROMs, whose codes are `codes`.
    fn new(game: &str, codes: &[String]) -> RomSet {
        RomSet { game: game.to_string(), codes: codes.to_vec(), roms: BTreeMap::new() }
    }

    /// Add a ROM, by its bytes: refused if its header's code isn't one of the game's, or if the set has one of its
    /// code already.
    pub fn insert(&mut self, bytes: Vec<u8>) -> Result<(), Error> {
        let Some(code) = header_code(&bytes).filter(|c| self.codes.iter().any(|d| d == c)) else {
            return Err(Error(format!(
                "not a ROM of {} ({}): expected an unmodified ROM of {}",
                self.game,
                header_code(&bytes).map_or_else(|| "no game code".to_string(), |c| format!("game code {c}")),
                self.codes.join(", ")
            )));
        };
        let code = code.to_string();
        if self.roms.contains_key(&code) {
            return Err(Error(format!("duplicate ROM for {code}")));
        }
        self.roms.insert(code, Arc::new(Rom(bytes)));
        Ok(())
    }

    /// Whether the set has the ROM whose code is `code`.
    pub fn contains(&self, code: &str) -> bool {
        self.roms.contains_key(code)
    }

    /// The ROM whose code is `code`, shared.
    fn rom(&self, code: &str) -> Option<Arc<Rom>> {
        self.roms.get(code).cloned()
    }
}

/// The cartridge's primary sound bank. Supplemental audio stays separate.
pub enum SoundBank {
    M4a(m4a::SoundBank),
    Sdat(sdat::SoundBank),
}

impl SoundBank {
    fn song_ids(&self) -> std::collections::BTreeSet<u16> {
        fn present<T>(songs: &[Option<T>]) -> std::collections::BTreeSet<u16> {
            songs.iter().enumerate().filter_map(|(i, s)| s.as_ref().map(|_| i as u16)).collect()
        }
        match self {
            Self::M4a(b) => present(&b.songs),
            Self::Sdat(b) => {
                let mut ids = present(&b.songs);
                ids.extend(b.streams.keys().copied());
                ids
            }
        }
    }
}

/// A game's assets, extracted from its ROMs ([`Recipe::extract`]), in memory: nothing is written anywhere.
pub struct Extraction {
    /// The game's id (`exe6`).
    pub game: String,
    pub graphics: saito_assets::Bundle,
    pub sound: SoundBank,
    /// Optional EXE5DS NitroComposer (`SDAT`) battle music bank extracted when
    /// an EXE5DS `.nds` ROM is configured alongside GBA EXE5.
    pub ds_sound: Option<sdat::SoundBank>,
    /// Optional Nintendo DS `SSAR` battle voice bank (EXE5DS for EXE5, or
    /// Operate Shooting Star for OSS and EXE1).
    pub ds_voices: Option<sdat::VoiceBank>,
    /// The songs each version of the game has its own of (EXE5's Team Colonel's).
    pub sound_versions: SongVersions,
    /// Every asset by its name, with its number in `graphics` and `sound`: what content names its assets by
    /// (`saito_content::load::asset_numbers`).
    pub index: AssetIndex,
    /// What extraction noticed that isn't wrong enough to fail it.
    pub warnings: Vec<String>,
    names: AssetNames,
}

impl Extraction {
    /// Index official Legacy Collection Vol. 2 HD chip artwork from `roms`'s `vol2.dat` (or an
    /// optional fallback `vol2.dat` path such as a stowed compacted copy) if available.
    pub fn attach_hd_chip_art(&mut self, roms: &RomSource) {
        self.attach_hd_chip_art_with_fallback(roms, None);
    }

    /// Like [`Extraction::attach_hd_chip_art`], falling back to `fallback` (or a sibling `vol1.dat`
    /// in the same directory for Vol. 1 games) if `roms` does not provide the volume's art archive.
    pub fn attach_hd_chip_art_with_fallback(&mut self, roms: &RomSource, fallback: Option<&std::path::Path>) {
        let exists_or_stowed = |p: &std::path::Path| {
            saito_files::is_file(p) || p.parent().is_some_and(|dir| saito_files::stowed(dir).contains(&p.to_path_buf()))
        };
        let vol_dat = roms.vol_dat_for_game(&self.game).or_else(|| {
            let wanted = hd_art::vol_file_for_game(&self.game)?;
            let fb = fallback?;
            if fb.file_name().and_then(|n| n.to_str()) == Some(wanted) && exists_or_stowed(fb) {
                return Some(fb.to_path_buf());
            }
            let sibling = fb.parent()?.join(wanted);
            exists_or_stowed(&sibling).then_some(sibling)
        });
        if let Some(vol_dat) = vol_dat {
            self.graphics.custom.hd_chip_art = hd_art::index_from_vol_dat(&vol_dat, &self.game, &self.names.chips);
        }
        if self.game == "exe6" {
            self.graphics.custom.hd_cross_art = hd_art::extract_cross_art_with_fallback(roms, fallback.and_then(std::path::Path::parent));
        }
    }
}

/// A range of a ROM an extraction read ([`Recipe::extract_recording_reads`]).
pub struct RomRead {
    /// The ROM's game code.
    pub rom: String,
    pub address: u32,
    pub len: u32,
    /// The ROM address the word read holds (a table's or a record's
    /// pointer: what the extraction reads at it is its target's).
    pub pointer: Option<u32>,
    /// A span read whole for a parser that takes what it needs of it (an
    /// uncompressed sprite archive): how far the parser went isn't known.
    pub open: bool,
    /// Where in the recipe it was read (`exe6:extract/hud.luau:212`).
    pub at: Option<String>,
}

/// `f` (an extraction of `roms`), and every range of `roms` it read, in the order read (reads of bytes that
/// follow one another are one read).
fn recording_reads<T>(roms: &RomSet, f: impl FnOnce() -> Result<T, Error>) -> Result<(T, Vec<RomRead>), Error> {
    let (extraction, reads) = rom::record_reads(f);
    let code = |at: usize| {
        roms.roms
            .iter()
            .find(|(_, r)| r.0.as_ptr() as usize == at)
            .map(|(code, _)| code.clone())
    };
    let reads = reads
        .into_iter()
        .filter_map(|r| {
            Some(RomRead {
                rom: code(r.rom)?,
                address: r.address,
                len: r.len,
                pointer: match r.kind {
                    rom::ReadKind::Pointer(p) => Some(p),
                    _ => None,
                },
                open: r.kind == rom::ReadKind::Open,
                at: r.at.map(|a| a.to_string()),
            })
        })
        .collect();
    Ok((extraction?, reads))
}

/// The numbers of the songs two ROM images' sound banks play otherwise (the
/// player, the priority, the reverb, the commands, or a voice a note of
/// theirs plays), or that only one has: for comparing two releases' ROMs
/// (the verification's cross-ROM sweep). The samples' and the voicegroups'
/// numbers, which are each bank's own order, don't count.
pub fn songs_played_otherwise(a: &[u8], b: &[u8]) -> Result<Vec<u16>, Error> {
    let bank = |rom: &[u8]| m4a::rom::extract(rom).map(|(bank, _)| bank).map_err(|e| Error(format!("reading sound: {e}")));
    Ok(sound::played_otherwise(&bank(a)?, &bank(b)?))
}

impl Extraction {
    /// The sprites, songs and backgrounds the assets have under a number
    /// (`sprite-cc-ii`, `sound-nnn`, `background-nn`): those
    /// compat/assets.toml names none of.
    pub fn unnamed(&self) -> Vec<String> {
        let sprites = self
            .graphics
            .sprites
            .iter()
            .filter(|s| !self.names.sprites.contains_key(&(s.category, s.index)))
            .map(|s| format!("sprite/{}", self.names.sprite(s.category, s.index)));
        let songs = self.sound.song_ids().into_iter()
            .filter(|id| !self.names.songs.contains_key(id))
            .map(|id| format!("sound/{}", self.names.song(id)));
        let backgrounds = self
            .graphics
            .backgrounds
            .iter()
            .enumerate()
            .filter(|(id, b)| b.is_some() && !self.names.backgrounds.contains_key(&(*id as u8)))
            .map(|(id, _)| format!("background/{}", self.names.background(id as u8)));
        sprites.chain(songs).chain(backgrounds).collect()
    }
}
