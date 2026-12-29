//! The battle's music (docs/app.md §1, "The battle's music"): its rounds' backgrounds', or a battle theme the
//! player picked, of any game whose pack is there. The user: "you should also allow for selectable battle themes
//! (bn4 virus battle, bn4 boss battle, bn4 tournament battle, bn4 vs duo, bn5 virus battle, bn5 boss battle, bn5 vs
//! nebula gray, bn6 virus battle, bn6 boss battle, bn6 vs cybeast, bn6 crossover battle)", picked "beside the arena,
//! each their own"; then "can you make backgrounds paired with music?", each background with the theme its game's
//! battles on it start, everywhere a pick doesn't say otherwise.
//!
//! What the themes are is each game's content: its rules' `battle_themes`, songs of its game's sound, and their names in
//! its locales (`battle_themes`, by the song's asset name); a background's is its definition's `music`
//! (`Content::music_of_background`), one of its game's themes. Alternate versions are listed in `arrangements`. A theme is offered
//! once its game's parts are read (its content and its sound, `Games::read`: no runtime is needed), whichever
//! game is selected. The pick is one, the player's own, Practice's for one visit (`practice::Visit`: the user,
//! "going into practice should reset all the arena settings"): the practice menu shows and changes that one,
//! and its own sessions play it; a match, a replay and its video play the backgrounds'. It is presentation: the
//! battle, its cues, a replay and its rollback are the same whatever plays (`saito_audio::with_theme`,
//! `saito_audio::RoundMusic`).

mod arrangements;
mod titles;

pub(crate) use arrangements::Arrangements;

use crate::games::{Games, Ready};
use crate::settings::FavoriteBgmMode;
use crate::shell::Shell;
use saito_audio::RoundMusic;
use saito_battle::content::BackgroundId;
use saito_frontend::player::{RoundContext, RoundLook};
use saito_frontend::preload::SoundParts;
use slint::ComponentHandle;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Whether EXE5 default / background / escalating battle music should prefer
/// the arranged EXE5DS `SDAT` counterparts when an EXE5DS ROM is loaded.
static PREFER_DS_MUSIC: AtomicBool = AtomicBool::new(true);

pub fn prefer_ds_music() -> bool {
    PREFER_DS_MUSIC.load(Ordering::Relaxed)
}

pub fn set_prefer_ds_music(enabled: bool) {
    PREFER_DS_MUSIC.store(enabled, Ordering::Relaxed);
}

/// A battle's music.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Music {
    /// Follow the background and draw one of its available arrangements each round.
    #[default]
    Arranged,
    /// Follow the original pairing, including the EXE5DS preference.
    Background,
    /// Auto-rotate through the player's favorited tracks each round (`S-145`, `S-146`).
    Favorites,
    /// A battle theme or looping catalog track: game `game`'s song `song` (its asset name).
    Theme { game: String, song: String },
}

/// Follow background first, then each available game's battle themes in library order.
pub fn offered(games: &Games) -> Vec<Music> {
    let mut out = vec![Music::Background];
    for game in saito_extract::extra_audio_games() {
        if games.read(game).is_some() {
            continue;
        }
        let Some(bank) = games.extra_sound(game) else { continue };
        for entry in saito_extract::gba_bgm_tracks(game) {
            if saito_extract::gba_bgm_is_battle_theme(game, entry.key) && bank.has_song(entry.song_id) {
                out.push(Music::Theme { game: game.to_string(), song: entry.key.to_string() });
            }
        }
    }
    for g in &games.list {
        let Some(ready) = games.read(&g.id) else { continue };
        for song in ready.loaded.battle_themes() {
            out.push(Music::Theme { game: g.id.clone(), song: song.to_string() });
        }
    }
    out.sort_by_key(|m| match m {
        Music::Theme { game, .. } => Some(crate::games::media_order(game)),
        Music::Arranged | Music::Background | Music::Favorites => None,
    });
    out
}

/// Where `music` is in `offered`: a pick not offered (its game not read yet) shows as the backgrounds', the
/// first.
pub fn place(offered: &[Music], music: &Music) -> usize {
    offered.iter().position(|m| m == music).unwrap_or(0)
}

thread_local! {
    /// The themes' names in the language shown, by game and song: [`name_themes`]'.
    static NAMES: RefCell<HashMap<(String, String), String>> = RefCell::new(HashMap::new());
    /// Active UI language code last loaded by [`name_themes`].
    static NAMES_LANG: RefCell<String> = RefCell::new(String::from("en"));
}

/// Read the battle themes' names of `games` in `lang`, for [`name`]: from the content's locales alone, at
/// start-up and when the language changes (`Shell::read_game_names`).
pub fn name_themes<'a>(games: impl IntoIterator<Item = &'a str>, lang: &str) {
    let mut names = HashMap::new();
    for game in games {
        let Some(dir) = crate::contents::dir(game) else { continue };
        for (song, name) in saito_content::locale::text_table(&dir, game, lang, saito_content::locale::BATTLE_THEMES) {
            names.insert((game.to_string(), song), name);
        }
    }
    NAMES.with(|n| *n.borrow_mut() = names);
    NAMES_LANG.with(|l| *l.borrow_mut() = lang.to_string());
}

/// Localized display label for optional EXE5DS `SDAT` battle themes.
fn ds_theme_name(song: &str, lang: &str) -> Option<&'static str> {
    match lang {
        "zh-Hans" => match song {
            "ds-virus-battle" => Some("EXE5DS 病毒战"),
            "ds-boss-battle" => Some("EXE5DS 头目战"),
            "ds-final-battle" => Some("EXE5DS VS 星云灰暗"),
            "ds-you-are-not-alone" => Some("EXE5DS 你并不孤单"),
            "ds-liberate" => Some("EXE5DS 解放任务"),
            "ds-exe1-battle" => Some("EXE5DS EXE1 战斗重编"),
            "ds-exe2-battle" => Some("EXE5DS EXE2 战斗重编"),
            "ds-exe3-battle" => Some("EXE5DS EXE3 战斗重编"),
            "ds-exe4-battle" => Some("EXE5DS EXE4 战斗重编"),
            "ds-exe45-battle" => Some("EXE5DS EXE4.5 战斗重编"),
            _ => None,
        },
        "ja" => match song {
            "ds-virus-battle" => Some("EXE5DS ウイルスバトル"),
            "ds-boss-battle" => Some("EXE5DS ボスバトル"),
            "ds-final-battle" => Some("EXE5DS VS ネビュラグレイ"),
            "ds-you-are-not-alone" => Some("EXE5DS キミはひとりじゃない"),
            "ds-liberate" => Some("EXE5DS リベレートミッション"),
            "ds-exe1-battle" => Some("EXE5DS EXE1 バトルアレンジ"),
            "ds-exe2-battle" => Some("EXE5DS EXE2 バトルアレンジ"),
            "ds-exe3-battle" => Some("EXE5DS EXE3 バトルアレンジ"),
            "ds-exe4-battle" => Some("EXE5DS EXE4 バトルアレンジ"),
            "ds-exe45-battle" => Some("EXE5DS EXE4.5 バトルアレンジ"),
            _ => None,
        },
        "ko" => match song {
            "ds-virus-battle" => Some("EXE5DS 바이러스 배틀"),
            "ds-boss-battle" => Some("EXE5DS 보스 배틀"),
            "ds-final-battle" => Some("EXE5DS VS 네뷸라 그레이"),
            "ds-you-are-not-alone" => Some("EXE5DS 너는 혼자가 아니야"),
            "ds-liberate" => Some("EXE5DS 리버레이트 미션"),
            "ds-exe1-battle" => Some("EXE5DS EXE1 배틀 어레인지"),
            "ds-exe2-battle" => Some("EXE5DS EXE2 배틀 어레인지"),
            "ds-exe3-battle" => Some("EXE5DS EXE3 배틀 어레인지"),
            "ds-exe4-battle" => Some("EXE5DS EXE4 배틀 어레인지"),
            "ds-exe45-battle" => Some("EXE5DS EXE4.5 배틀 어레인지"),
            _ => None,
        },
        _ => match song {
            "ds-virus-battle" => Some("BN5DS Virus Battle"),
            "ds-boss-battle" => Some("BN5DS Boss Battle"),
            "ds-final-battle" => Some("BN5DS VS Nebula Gray"),
            "ds-you-are-not-alone" => Some("BN5DS You're Not Alone"),
            "ds-liberate" => Some("BN5DS Liberation Mission"),
            "ds-exe1-battle" => Some("BN5DS BN1 Battle Remix"),
            "ds-exe2-battle" => Some("BN5DS BN2 Battle Remix"),
            "ds-exe3-battle" => Some("BN5DS BN3 Battle Remix"),
            "ds-exe4-battle" => Some("BN5DS BN4 Battle Remix"),
            "ds-exe45-battle" => Some("BN5DS BN4.5 Battle Remix"),
            _ => None,
        },
    }
}

/// Canonical track key `"<game>/<song>"` used for persisted favorites and menu BGM (`S-135`).
pub fn track_key(game: &str, song: &str) -> String {
    format!("{game}/{song}")
}

/// Canonical track key of `game`'s built-in default main-menu BGM (`"<game>/title-screen"`, `S-189`).
pub fn default_menu_bgm_key(game: &str) -> String {
    track_key(game, "title-screen")
}

/// Effective main-menu BGM key for `game`: the user's configured override when set,
/// otherwise `game`'s default title-screen track (`S-189`).
pub fn effective_menu_bgm_key(game: &str, custom: Option<&str>) -> String {
    match custom {
        Some(k) => k.to_string(),
        None => default_menu_bgm_key(game),
    }
}

/// Canonical track key of `game`'s built-in default submenu (Internet) BGM.
pub fn default_submenu_bgm_key(game: &str) -> String {
    let song = match game {
        "exe1" | oss_compat::ROOT => "boundless-network",
        "exe2" => "internet-world",
        "exe3" | "exe4" | "exe5" | "exe6" => "network",
        "exe45" => "internet",
        _ => "title-screen",
    };
    track_key(game, song)
}

/// Effective submenu BGM key for `game`: the user's configured override when set,
/// otherwise `game`'s default Internet track.
pub fn effective_submenu_bgm_key(game: &str, custom: Option<&str>) -> String {
    match custom {
        Some(k) => k.to_string(),
        None => default_submenu_bgm_key(game),
    }
}

/// Canonical track key of EXE4.5's theme music for `navi_key` (e.g. `"megaman"` -> `"exe45/megaman-theme"`),
/// returning `None` if no looping theme track exists for that Navi.
pub fn exe45_navi_bgm_key(navi_key: &str) -> Option<String> {
    let song = format!("{navi_key}-theme");
    let track = saito_extract::gba_bgm_track(exe45_compat::ROOT, &song)?;
    track.looping.then(|| track_key(exe45_compat::ROOT, track.key))
}

/// Default themes when one player, then both players, reach match point.
pub(crate) fn escalating_match_point_themes(game: &str) -> (&'static str, &'static str) {
    // EXE4.5 tournaments switch to the boss theme for the final.
    if game == exe45_compat::ROOT {
        ("tournament-battle", "boss-battle")
    } else {
        ("boss-battle", "final-battle")
    }
}

/// Canonical track key for the normal, single match point or double match point tier.
pub fn default_escalating_bgm_key(game: &str, tier: usize) -> String {
    let (match_point, final_round) = escalating_match_point_themes(game);
    let song = match tier {
        0 if matches!(game, exe1_compat::ROOT | oss_compat::ROOT) => "operation",
        1 if matches!(game, exe1_compat::ROOT | oss_compat::ROOT) => "net-battle",
        0 => "virus-battle",
        1 => match_point,
        _ => final_round,
    };
    track_key(game, song)
}

/// Split a canonical track key `"<game>/<song>"` into `(game, song)`.
pub fn parse_track_key(key: &str) -> Option<(&str, &str)> {
    let (game, song) = key.split_once('/')?;
    (!game.is_empty() && !song.is_empty() && !game.contains('/') && !song.contains('/')).then_some((game, song))
}

/// Whether `(game, song)` is a known non-looping short jingle (preview-only; never eligible for
/// battle rotation or menu BGM).
pub fn is_known_non_looping(game: &str, song: &str) -> bool {
    if game == "exepon" && song == "mld-05" {
        return true;
    }
    if game == oss_compat::ROOT {
        // Keep the removed machine sound ineligible in older settings.
        return matches!(song, "transmission" | "game-over" | "jingle-22");
    }
    if let Some(ds) = saito_extract::EXE5DS_BGM_TRACKS.iter().find(|t| t.key == song) {
        return !ds.looping;
    }
    if let Some(gba) = saito_extract::gba_bgm_track(game, song) {
        return !gba.looping;
    }
    false
}

/// Whether canonical key `"<game>/<song>"` is syntactically valid and not a known non-looping jingle.
pub fn is_eligible_loop_key(key: &str) -> bool {
    let Some((game, song)) = parse_track_key(key) else {
        return false;
    };
    !is_known_non_looping(game, song)
}

/// One track entry shown in the Settings → Audio music library (`S-135`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogEntry {
    pub key: String,
    pub game: String,
    pub song: String,
    pub is_ds: bool,
    pub looping: bool,
    pub is_battle_theme: bool,
}

/// Resolve any track (including non-looping short jingles) from an optional audio-only bank (`exe1`/`exe2`/`exegp`/`exen1b`).
fn resolve_extra_preview(games: &Games, game: &str, song: &str) -> Option<(saito_audio::Theme, bool)> {
    let bank = games.extra_sound(game)?;
    if let saito_audio::AudioBank::Mfi(mfi) = bank {
        let id = song.strip_prefix("mld-")?.parse::<u16>().ok()?;
        return Some((saito_audio::Theme { bank: bank.clone(), song: id }, mfi.is_looping(id)?));
    }
    let entry = saito_extract::gba_bgm_track(game, song)?;
    let native_looping = bank.is_looping(entry.song_id)?;
    let is_battle = saito_extract::gba_bgm_is_battle_theme(game, entry.key);
    let looping = entry.looping && (is_battle || native_looping);
    Some((saito_audio::Theme { bank: bank.clone(), song: entry.song_id }, looping))
}

/// Resolve a looping track from an optional audio-only bank for battle or menu BGM.
fn resolve_extra_theme(games: &Games, game: &str, song: &str) -> Option<saito_audio::Theme> {
    let (theme, looping) = resolve_extra_preview(games, game, song)?;
    looping.then_some(theme)
}

/// Resolve a looping track for battle playback, preloading lazy GCN track data off the audio thread.
fn resolve_extra_battle_theme(games: &Games, game: &str, song: &str) -> Option<saito_audio::Theme> {
    let theme = resolve_extra_theme(games, game, song)?;
    if let saito_audio::AudioBank::Gcn(ref bank) = theme.bank {
        bank.preload(saito_audio::gcn::SongId(theme.song));
    }
    Some(theme)
}

/// Complete BGM catalog in tab order, preserving each game's own track order.
pub fn catalog(games: &Games) -> Vec<CatalogEntry> {
    let mut out = Vec::new();
    for game in saito_extract::extra_audio_games() {
        if games.read(game).is_some() {
            continue;
        }
        let Some(bank) = games.extra_sound(game) else { continue };
        for entry in saito_extract::gba_bgm_tracks(game) {
            if let Some(native_looping) = bank.is_looping(entry.song_id) {
                let is_battle_theme = saito_extract::gba_bgm_is_battle_theme(game, entry.key);
                let looping = entry.looping && (is_battle_theme || native_looping);
                out.push(CatalogEntry {
                    key: track_key(game, entry.key),
                    game: game.to_string(),
                    song: entry.key.to_string(),
                    is_ds: false,
                    looping,
                    is_battle_theme,
                });
            }
        }
    }
    for g in &games.list {
        let Some(ready) = games.read(&g.id) else { continue };
        for track in ready.catalog_tracks() {
            out.push(CatalogEntry {
                key: track_key(&g.id, &track.song),
                game: g.id.clone(),
                song: track.song.clone(),
                is_ds: track.is_ds,
                looping: track.looping,
                is_battle_theme: track.is_battle_theme,
            });
        }
    }
    for game in [saito_audio::mfi::Game::Pon, saito_audio::mfi::Game::Lon] {
        let Some(saito_audio::AudioBank::Mfi(bank)) = games.extra_sound(game.id()) else { continue };
        for id in bank.song_ids() {
            let song = format!("mld-{id:02}");
            out.push(CatalogEntry {
                key: track_key(game.id(), &song),
                game: game.id().into(),
                song,
                is_ds: false,
                looping: bank.is_looping(id) == Some(true),
                is_battle_theme: false,
            });
        }
    }
    out.sort_by_key(|entry| crate::games::media_order(&entry.game));
    out
}

/// Display badge for a track's game (`"EXE5DS"` / `"BN5DS"` for DS tracks, `"EXE1"`/`"BN1"` and
/// `"EXE2"`/`"BN2"` for audio-only Vol. 1 games, else `Shell::game_name`).
pub fn game_badge(game: &str, is_ds: bool) -> String {
    let lang = NAMES_LANG.with(|l| l.borrow().clone());
    let cjk = matches!(lang.as_str(), "zh-Hans" | "ja" | "ko");
    if is_ds {
        return if cjk { "EXE5DS" } else { "BN5DS" }.to_string();
    }
    match game {
        "exe1" => return if cjk { "EXE1" } else { "BN1" }.to_string(),
        "exe2" => return if cjk { "EXE2" } else { "BN2" }.to_string(),
        "exe3" => return if cjk { "EXE3" } else { "BN3" }.to_string(),
        saito_extract::EXEN1B_GAME => return "EXEN1B".to_string(),
        saito_extract::EXETM_GAME => return "EXETM".to_string(),
        saito_extract::EXEWS_GAME => return "EXEWS".to_string(),
        "exepon" => return "EXEPoN".into(),
        "exelon" => return "EXELoN".into(),
        _ => {}
    }
    Shell::game_name(game)
}

/// Localized track title alone (without the game prefix), for the music library list.
pub fn track_title(game: &str, song: &str) -> String {
    if matches!(game, "exepon" | "exelon") && let Some(slot) = song.strip_prefix("mld-") {
        return format!("BGM {slot}");
    }
    let lang = NAMES_LANG.with(|l| l.borrow().clone());
    if let Some(title) = titles::track_title(game, song, &lang) {
        return title.to_string();
    }
    NAMES
        .with(|n| n.borrow().get(&(game.to_string(), song.to_string())).cloned())
        .unwrap_or_else(|| song.to_string())
}

/// Localized full track display name with game prefix (`"EXE6 秋原镇"`, `"EXE5DS 解放任务"`).
pub fn track_full_name(game: &str, song: &str) -> String {
    let is_ds = song.starts_with("ds-");
    format!("{} {}", game_badge(game, is_ds), track_title(game, song))
}

/// Resolve any catalog track (including non-looping short jingles) for preview playback.
pub fn resolve_preview(games: &Games, key: &str) -> Option<(saito_audio::Theme, bool)> {
    let (game, song) = parse_track_key(key)?;
    games
        .read(game)
        .and_then(|r| r.loaded.preview_track(song))
        .or_else(|| resolve_extra_preview(games, game, song))
}

/// Resolve a looping catalog track for custom main-menu BGM playback.
pub fn resolve_menu_bgm(games: &Games, key: &str) -> Option<saito_audio::Theme> {
    let (game, song) = parse_track_key(key)?;
    games
        .read(game)
        .and_then(|r| r.loaded.theme(song))
        .or_else(|| resolve_extra_theme(games, game, song))
}

/// Available looping favorite tracks as `(game, song)` ordered to match the Music Library
/// Favorites tab (`catalog(games)` order), with any valid favorites outside the catalog
/// appended in saved order (`S-406`).
pub fn available_favorites(games: &Games, favorites: &[String]) -> Vec<(String, String)> {
    if favorites.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for key in favorites {
        if !seen.insert(key.as_str()) {
            continue;
        }
        let Some((game, song)) = parse_track_key(key) else { continue };
        let available = games
            .read(game)
            .and_then(|of| of.loaded.theme(song))
            .or_else(|| resolve_extra_theme(games, game, song))
            .is_some();
        if available {
            out.push((game.to_string(), song.to_string()));
        }
    }
    if out.len() > 1 {
        let catalog_order: HashMap<String, usize> = catalog(games)
            .into_iter()
            .enumerate()
            .map(|(i, e)| (e.key, i))
            .collect();
        out.sort_by_key(|(game, song)| {
            catalog_order.get(&track_key(game, song)).copied().unwrap_or(usize::MAX)
        });
    }
    out
}

/// Available looping tracks in the active draw pool as `(game, song)` in Music Library order.
///
/// When `pool` contains at least one currently available favorited track, only those tracks are returned;
/// otherwise all currently available tracks from `favorites` are returned.
pub fn available_draw_favorites(games: &Games, favorites: &[String], pool: &[String]) -> Vec<(String, String)> {
    if !pool.is_empty() {
        let fav_set: HashSet<&str> = favorites.iter().map(String::as_str).collect();
        let filtered: Vec<String> = pool.iter().filter(|k| fav_set.contains(k.as_str())).cloned().collect();
        let avail = available_favorites(games, &filtered);
        if !avail.is_empty() {
            return avail;
        }
    }
    available_favorites(games, favorites)
}

/// Music options offered in Practice mode: `Arranged`, `Background`, optional `Favorites` (when favorites are
/// available), each read game's battle themes, plus any additional favorited looping tracks.
pub fn offered_for_practice(games: &Games, favorites: &[String]) -> Vec<Music> {
    let avail_favs = available_favorites(games, favorites);
    let mut out = vec![Music::Arranged, Music::Background];
    if !avail_favs.is_empty() {
        out.push(Music::Favorites);
    }
    for m in offered(games).into_iter().skip(1) {
        if !out.contains(&m) {
            out.push(m);
        }
    }
    for (game, song) in avail_favs {
        let m = Music::Theme { game, song };
        if !out.contains(&m) {
            out.push(m);
        }
    }
    out
}

/// A theme's name as a list shows it, in the language shown: its game's name, then the theme's ("BN4 Tournament
/// Battle", "EXE4 トーナメントバトル"); a theme its locales don't name is its song's asset name. The backgrounds'
/// is `own`, the UI's words for it.
pub fn name(music: &Music, own: &str) -> String {
    name_with_favorites(music, own, "By background (random arrangement)", "Favorites")
}

/// Like [`name`], supplying the localized label for [`Music::Favorites`].
fn name_with_favorites(music: &Music, own: &str, arranged: &str, fav: &str) -> String {
    match music {
        Music::Arranged => arranged.to_string(),
        Music::Background => own.to_string(),
        Music::Favorites => fav.to_string(),
        Music::Theme { game, song } if matches!(game.as_str(), "exepon" | "exelon") => track_full_name(game, song),
        Music::Theme { game, song } => {
            if let Some(ds_label) = NAMES_LANG.with(|l| ds_theme_name(song, &l.borrow())) {
                return ds_label.to_string();
            }
            if let Some(theme) = NAMES.with(|n| n.borrow().get(&(game.clone(), song.clone())).cloned()) {
                return format!("{} {theme}", Shell::game_name(game));
            }
            let lang = NAMES_LANG.with(|l| l.borrow().clone());
            if let Some(title) = titles::track_title(game, song, &lang) {
                return format!("{} {title}", game_badge(game, song.starts_with("ds-")));
            }
            format!("{} {song}", Shell::game_name(game))
        }
    }
}

// ---- The practice menu's Music row ---------------------------------------------------------------------------

/// What the select's list offers, and the place of the pick in it.
fn list(shell: &Shell) -> (Vec<Music>, usize) {
    let mut offered = offered_for_practice(&shell.games, &shell.settings.favorite_music);
    let current = shell.battle_music();
    if let Music::Theme { game, song } = &current
        && !offered.contains(&current)
        && shell
            .games
            .read(game)
            .and_then(|r| r.loaded.theme(song))
            .or_else(|| resolve_extra_theme(&shell.games, game, song))
            .is_some()
    {
        offered.push(current.clone());
    }
    let at = place(&offered, &current);
    (offered, at)
}

/// The two localized choices that follow the background.
fn background_words(shell: &Shell) -> (String, String) {
    let ui = shell.ui();
    let labels = ui.global::<saito_ui::Shell>();
    (labels.get_background_music().to_string(), labels.get_arranged_music().to_string())
}

/// The UI's words for the favorites rotation option in Practice.
fn fav_words(shell: &Shell) -> String {
    shell.ui().global::<saito_ui::PracticeView>().get_favorites_music().to_string()
}

/// The pick as a select shows it (one not offered now shows as the backgrounds', which it plays as).
pub fn shown(shell: &Shell) -> String {
    let (offered, at) = list(shell);
    let (own, arranged) = background_words(shell);
    name_with_favorites(&offered[at], &own, &arranged, &fav_words(shell))
}

/// Return the exact choices shown, since other ROMs can finish loading while the picker is open.
pub fn open(shell: &mut Shell, id: &str, index: i32) -> Vec<Music> {
    let (offered, at) = list(shell);
    let (own, arranged) = background_words(shell);
    let fav = fav_words(shell);
    let names = offered.iter().map(|m| name_with_favorites(m, &own, &arranged, &fav)).collect();
    shell.pick(id, index, names, at);
    offered
}

/// The random row precedes these exact favorites in both Practice and the stage editor.
pub fn open_favorites(shell: &mut Shell, id: &str, index: i32, random: String) -> Vec<(String, String)> {
    let favorites = available_favorites(&shell.games, &shell.settings.favorite_music);
    if favorites.is_empty() {
        shell.sound.play(crate::sound::Cue::Refused);
        return favorites;
    }
    let mut labels = vec![random];
    for (game, song) in &favorites {
        let track = track_full_name(game, song);
        let key = track_key(game, song);
        labels.push(match shell.settings.bound_background(&key).and_then(|c| c.split_once(':')) {
            Some((g, n)) => format!("{track} · {}", crate::backgrounds::name(g, n)),
            None => track,
        });
    }
    shell.pick(id, index, labels, 0);
    favorites
}

/// Step the pick through the list by `by`, around from its end.
pub fn step(shell: &mut Shell, by: i32) {
    let (offered, at) = list(shell);
    let next = (at as i32 + by).rem_euclid(offered.len() as i32) as usize;
    shell.set_battle_music(&offered[next]);
}

/// Play the pick in the battle the shell runs from now on, in place of the music it had (the user: "also you
/// should be able to change the bgm in the practice menu"): its music, if the battle's own is playing, starts
/// again at once as the new song (`Player::set_sound_parts`); the result's music, or a round's end, stays, and
/// the next round starts with it. Presentation alone, as the pick is.
pub fn retheme(shell: &mut Shell, seed: u32) {
    let Some(game) = shell.battle.as_ref().map(|b| b.game.clone()) else { return };
    let Some(ready) = shell.games.read(&game) else { return };
    let music = shell.battle_music();
    if let Some(pres) = practice_presentation(shell, &ready, seed) {
        if let Some(b) = &mut shell.battle {
            b.stage.player.set_round_presentation(Some(pres.resolver));
        }
        return;
    }
    let effective = if music == Music::Favorites { Music::Background } else { music };
    let Some(parts) = sound(&shell.games, &ready, &effective) else { return };
    let rounds = round_music(&shell.games, &ready, &effective);
    if let Some(b) = &mut shell.battle {
        b.stage.player.set_round_presentation(None);
        match rounds {
            Some(rounds) => b.stage.player.set_round_music(rounds),
            None => b.stage.player.set_sound_parts(parts),
        }
    }
}

/// Global round-advancing cursor for [`FavoriteBgmMode::Sequential`].
static FAVORITE_SEQ_CURSOR: AtomicUsize = AtomicUsize::new(0);

/// Session-wide shuffle bag for random favorite picks so every eligible track plays once per cycle.
#[derive(Clone, Default)]
struct FavoriteShuffleBag {
    drawn: HashSet<String>,
    last: Option<String>,
}

impl FavoriteShuffleBag {
    fn draw(&mut self, pool_keys: &[String], seed: u32, round: u32, last_pick: Option<usize>) -> usize {
        let pool_len = pool_keys.len();
        debug_assert!(pool_len > 0);
        if pool_len <= 1 {
            if let Some(only) = pool_keys.first() {
                self.drawn.insert(only.clone());
                self.last = Some(only.clone());
            }
            return 0;
        }

        let mut candidates: Vec<usize> = (0..pool_len)
            .filter(|&i| !self.drawn.contains(&pool_keys[i]))
            .collect();
        if candidates.is_empty() {
            // Every track in the current pool has been drawn once; reset this pool's cycle.
            for key in pool_keys {
                self.drawn.remove(key);
            }
            if self.drawn.len() > 512 {
                self.drawn.clear();
            }
            candidates = (0..pool_len).collect();
        }

        let avoid_key = last_pick.and_then(|i| pool_keys.get(i)).or(self.last.as_ref());
        if candidates.len() > 1
            && let Some(avoid) = avoid_key
        {
            let filtered: Vec<usize> = candidates
                .iter()
                .copied()
                .filter(|&i| &pool_keys[i] != avoid)
                .collect();
            if !filtered.is_empty() {
                candidates = filtered;
            }
        }

        let mut picks = saito_match::pick::Picks::new(seed ^ 0x4641_5652 ^ round.wrapping_mul(0x9E37_79B1));
        let idx = candidates[picks.below(candidates.len())];
        let picked_key = pool_keys[idx].clone();
        self.drawn.insert(picked_key.clone());
        self.last = Some(picked_key);
        idx
    }

    fn record_played(&mut self, key: &str, pool_keys: &[String]) {
        if pool_keys.len() > 1 && pool_keys.iter().all(|k| self.drawn.contains(k)) {
            for k in pool_keys {
                self.drawn.remove(k);
            }
            if self.drawn.len() > 512 {
                self.drawn.clear();
            }
        }
        self.drawn.insert(key.to_string());
        self.last = Some(key.to_string());
    }
}

static FAVORITE_SHUFFLE_BAG: OnceLock<Mutex<FavoriteShuffleBag>> = OnceLock::new();

fn shuffle_bag() -> &'static Mutex<FavoriteShuffleBag> {
    FAVORITE_SHUFFLE_BAG.get_or_init(|| Mutex::new(FavoriteShuffleBag::default()))
}

/// Counter used to vary random favorite picks across practice sessions.
static PRACTICE_FAV_NONCE: AtomicUsize = AtomicUsize::new(1);

pub fn next_practice_fav_seed() -> u32 {
    let n = PRACTICE_FAV_NONCE.fetch_add(1, Ordering::Relaxed) as u32;
    n.wrapping_mul(0x9E37_79B9) ^ 0x517C_C1B7
}

/// Reset the sequential favorite rotation cursor (used by deterministic unit tests).
#[cfg(test)]
pub fn reset_favorite_cursor() {
    FAVORITE_SEQ_CURSOR.store(0, Ordering::Relaxed);
}

/// Resolve an explicit `(game, song)` theme into [`SoundParts`] for a battle of `ready`,
/// checking loaded playable games (`games.read`), `ready` itself, and audio-only Vol. 1
/// extra sound banks (`games.extra_sound`, e.g. `exe1`/`exe2`). Returns `None` if neither
/// a playable game nor an extra bank provides `(game, song)`.
pub fn resolve_theme(games: &Games, ready: &Ready, game: &str, song: &str) -> Option<SoundParts> {
    let sound = ready.loaded.sound.as_ref()?;
    let content = ready.content();
    let theme = games
        .read(game)
        .and_then(|of| of.loaded.theme(song))
        .or_else(|| (game == content.game()).then(|| ready.loaded.theme(song)).flatten())
        .or_else(|| resolve_extra_theme(games, game, song))?;
    Some(sound.parts(content, Some(&theme)))
}

/// Resolve all currently available, looping favorite tracks as `(game, song, SoundParts)` in
/// the player's saved favorite order. Unavailable games, duplicates, or non-looping entries are silently skipped.
pub fn resolve_favorites(games: &Games, ready: &Ready, favorites: &[String]) -> Vec<(String, String, SoundParts)> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for key in favorites {
        if !seen.insert(key.as_str()) {
            continue;
        }
        let Some((game, song)) = parse_track_key(key) else { continue };
        if let Some(parts) = resolve_theme(games, ready, game, song) {
            out.push((game.to_string(), song.to_string(), parts));
        }
    }
    out
}

/// Resolve the active draw pool of looping favorites as `(game, song, SoundParts)`.
///
/// When `pool` contains at least one currently available favorited track, only those tracks are returned;
/// otherwise all currently available tracks from `favorites` are returned.
pub fn resolve_draw_favorites(
    games: &Games,
    ready: &Ready,
    favorites: &[String],
    pool: &[String],
) -> Vec<(String, String, SoundParts)> {
    if !pool.is_empty() {
        let fav_set: HashSet<&str> = favorites.iter().map(String::as_str).collect();
        let filtered: Vec<String> = pool.iter().filter(|k| fav_set.contains(k.as_str())).cloned().collect();
        let resolved = resolve_favorites(games, ready, &filtered);
        if !resolved.is_empty() {
            return resolved;
        }
    }
    resolve_favorites(games, ready, favorites)
}

/// Snapshot-plan `count` round indices for preloading/replay recording without advancing the
/// session-wide random shuffle bag until each round is actually played (see [`record_favorite_drawn`]).
///
/// In `Sequential` mode this advances the sequential cursor as usual so precomputed sequences stay
/// deterministic across rounds.
pub fn plan_favorite_indices(
    mode: FavoriteBgmMode,
    pool_keys: &[String],
    seed: u32,
    count: usize,
) -> Vec<usize> {
    let pool_len = pool_keys.len();
    debug_assert!(pool_len > 0);
    if count == 0 {
        return Vec::new();
    }
    match mode {
        FavoriteBgmMode::Sequential => (0..count)
            .map(|_| {
                if pool_len <= 1 {
                    0
                } else {
                    FAVORITE_SEQ_CURSOR.fetch_add(1, Ordering::Relaxed) % pool_len
                }
            })
            .collect(),
        FavoriteBgmMode::Random | FavoriteBgmMode::Off => {
            let mut sandbox = shuffle_bag().lock().unwrap_or_else(|e| e.into_inner()).clone();
            let mut out = Vec::with_capacity(count);
            let mut last_pick = None;
            for r in 0..count {
                let idx = sandbox.draw(pool_keys, seed, r as u32, last_pick);
                last_pick = Some(idx);
                out.push(idx);
            }
            out
        }
    }
}

/// Commit a planned favorite track into the session-wide shuffle bag once its round is actually reached.
pub fn record_favorite_drawn(key: &str, pool_keys: &[String]) {
    let mut bag = shuffle_bag().lock().unwrap_or_else(|e| e.into_inner());
    bag.record_played(key, pool_keys);
}

/// Choose the index into a non-empty favorite pool (keyed by canonical `"<game>/<song>"`) for one draw.
///
/// - `Sequential`: advances a global cursor by 1 every round, wrapping around.
/// - `Random` / `Off`: draws without replacement from a session-wide shuffle bag so every track in
///   the active pool plays once per cycle before reshuffling, avoiding back-to-back repeats across
///   cycles and consecutive rounds whenever `pool_keys.len() > 1`.
pub fn draw_favorite_index(
    mode: FavoriteBgmMode,
    pool_keys: &[String],
    seed: u32,
    round: u32,
    last_pick: Option<usize>,
) -> usize {
    let pool_len = pool_keys.len();
    debug_assert!(pool_len > 0);
    match mode {
        FavoriteBgmMode::Sequential => {
            if pool_len <= 1 {
                0
            } else {
                FAVORITE_SEQ_CURSOR.fetch_add(1, Ordering::Relaxed) % pool_len
            }
        }
        FavoriteBgmMode::Random | FavoriteBgmMode::Off => {
            let mut bag = shuffle_bag().lock().unwrap_or_else(|e| e.into_inner());
            bag.draw(pool_keys, seed, round, last_pick)
        }
    }
}

/// Practice can change backgrounds while paused, or restart on the same background.
pub fn practice_presentation(shell: &Shell, ready: &Ready, seed: u32) -> Option<crate::battle::BattlePresentation> {
    match shell.battle_music() {
        Music::Arranged => practice_arrangements(&shell.games, ready, seed),
        Music::Favorites => {
            let mode = match shell.settings.favorite_battle_bgm {
                FavoriteBgmMode::Sequential => FavoriteBgmMode::Sequential,
                _ => FavoriteBgmMode::Random,
            };
            practice_favorites_presentation(
                &shell.games,
                ready,
                mode,
                &shell.settings.favorite_music,
                &shell.settings.favorite_pool,
                seed ^ next_practice_fav_seed(),
            )
        }
        _ => None,
    }
}

fn practice_arrangements(games: &Games, ready: &Ready, seed: u32) -> Option<crate::battle::BattlePresentation> {
    let paired = round_music(games, ready, &Music::Background)?;
    let variants = Arrangements::for_practice(games, ready);
    let mut draws = saito_match::pick::Picks::new(seed);
    let resolver = Box::new(move |ctx: RoundContext| {
        let bg = ctx.default_background;
        let parts = match variants.get(&bg) {
            Some(pool) => &pool.pick(draws.next() as u32, ctx.round as usize).parts,
            None => paired.parts(bg),
        };
        RoundLook { background: None, sound: Some(parts.clone()) }
    });
    Some(crate::battle::BattlePresentation { extra_backgrounds: Vec::new(), first_background: None, resolver })
}

/// Build a per-round presentation resolver for Practice mode when Favorite Battle BGM is active:
/// keeps the battle's chosen background intact (`background: None`) while switching to a favorite
/// track every round, honoring an optional draw pool subset (`favorite_pool`).
pub fn practice_favorites_presentation(
    games: &Games,
    ready: &Ready,
    mode: FavoriteBgmMode,
    favorites: &[String],
    favorite_pool: &[String],
    seed: u32,
) -> Option<crate::battle::BattlePresentation> {
    if mode == FavoriteBgmMode::Off {
        return None;
    }
    let pool = resolve_draw_favorites(games, ready, favorites, favorite_pool);
    if pool.is_empty() {
        return None;
    }
    let pool_keys: Vec<String> = pool.iter().map(|(g, s, _)| track_key(g, s)).collect();
    let mut last_pick: Option<usize> = None;
    let resolver = Box::new(move |ctx: RoundContext| {
        let idx = draw_favorite_index(mode, &pool_keys, seed, ctx.round as u32, last_pick);
        last_pick = Some(idx);
        RoundLook { background: None, sound: Some(pool[idx].2.clone()) }
    });
    Some(crate::battle::BattlePresentation {
        extra_backgrounds: Vec::new(),
        first_background: None,
        resolver,
    })
}

/// The sound of a battle of game `ready` with `music` (as the battle's preload takes it): a theme's song, with
/// its own game's bank, in place of the game's own music where the theme's game is read and has it; else the
/// game's own (which the backgrounds' music, [`round_music`], plays in place of round by round). None: the game
/// has no sound loaded.
pub fn sound(games: &Games, ready: &Ready, music: &Music) -> Option<SoundParts> {
    let sound = ready.loaded.sound.as_ref()?;
    let theme = match music {
        Music::Arranged | Music::Background | Music::Favorites => prefer_ds_music()
            .then(|| ready.loaded.ds_counterpart("virus-battle"))
            .flatten()
            .and_then(|ds| ready.loaded.theme(ds)),
        Music::Theme { game, song } => games
            .read(game)
            .and_then(|of| of.loaded.theme(song))
            .or_else(|| resolve_extra_battle_theme(games, game, song)),
    };
    Some(sound.parts(ready.content(), theme.as_ref()))
}

// Before the playable pack finishes loading, the extra sound bank still uses the
// seven-scene catalog. Its "undernet" is BR4J's exclusive scene (30), not EXE4's (8).
fn extra_background_song(ready: &Ready, game: &str, name: &str) -> Option<&'static str> {
    if game == exe45_compat::ROOT && ready.content().background_handle(game, "undernet-45").is_some() {
        match name {
            "undernet-45" => return saito_extract::extra_background_music(game, "undernet"),
            "undernet" => return Some("virus-battle"),
            _ => {}
        }
    }
    saito_extract::extra_background_music(game, name)
}

/// The music by the round's background of a battle of game `ready` with `music` (the backgrounds'; none for a
/// theme, which plays every round): each background a round of the game may be drawn on (the game's own and the
/// pool's) with its music in place of the game's own, its definition's (`Content::music_of_background`, its
/// game's content, the battle's for one of its own), with its game's bank. A background whose game isn't read,
/// or whose definition names no music, plays the game's own. None: the game has no sound loaded.
pub fn round_music(games: &Games, ready: &Ready, music: &Music) -> Option<Arc<RoundMusic>> {
    if *music != Music::Background {
        return None;
    }
    let sound = ready.loaded.sound.as_ref()?;
    let content = ready.content();
    let use_ds = prefer_ds_music();
    let own_theme = use_ds
        .then(|| ready.loaded.ds_counterpart("virus-battle"))
        .flatten()
        .and_then(|ds| ready.loaded.theme(ds));
    let own = sound.parts(content, own_theme.as_ref());
    // (Each theme's parts once, by its game and song.)
    let mut made: HashMap<(String, String), SoundParts> = HashMap::new();
    let mut by_background = HashMap::new();
    for id in (0..=u16::MAX).map(BackgroundId).map_while(|id| content.background_of(id).map(|_| id)) {
        let Some((game, name)) = content.background_of(id) else { continue };
        // (One of the battle's own game is read from its content, which may be a replay's revision.)
        let other = (game != content.game()).then(|| games.read(game)).flatten();
        match &other {
            Some(other) => {
                let of = &other.loaded;
                let Some(raw_song) = of.game.content.music_of_background(name) else { continue };
                let song = if use_ds { of.ds_counterpart(raw_song).unwrap_or(raw_song) } else { raw_song };
                let key = (game.to_string(), song.to_string());
                if !made.contains_key(&key) {
                    let Some(theme) = of.theme(song) else { continue };
                    made.insert(key.clone(), sound.parts(content, Some(&theme)));
                }
                by_background.insert(id, made[&key].clone());
            }
            None if game == content.game() => {
                let of = &ready.loaded;
                let Some(raw_song) = of.game.content.music_of_background(name) else { continue };
                let song = if use_ds { of.ds_counterpart(raw_song).unwrap_or(raw_song) } else { raw_song };
                let key = (game.to_string(), song.to_string());
                if !made.contains_key(&key) {
                    let Some(theme) = of.theme(song) else { continue };
                    made.insert(key.clone(), sound.parts(content, Some(&theme)));
                }
                by_background.insert(id, made[&key].clone());
            }
            None => {
                let Some(song) = extra_background_song(ready, game, name) else { continue };
                let key = (game.to_string(), song.to_string());
                if !made.contains_key(&key) {
                    let Some(theme) = resolve_extra_battle_theme(games, game, song) else { continue };
                    made.insert(key.clone(), sound.parts(content, Some(&theme)));
                }
                by_background.insert(id, made[&key].clone());
            }
        }
    }
    Some(Arc::new(RoundMusic { own, by_background }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pick no longer offered shows as the backgrounds'.
    #[test]
    fn a_pick_not_offered_is_the_games_own() {
        let offered = [Music::Background, Music::Theme { game: "exe6".into(), song: "boss-battle".into() }];
        assert_eq!(place(&offered, &offered[1]), 1);
        assert_eq!(place(&offered, &Music::Theme { game: "exe4".into(), song: "virus-battle".into() }), 0);
    }

    use saito_battle::Content;
    use saito_frontend::game::{Game, Loaded, Sound, Enhancements};
    use std::sync::Arc;

    /// Game `content` as it is read (content/'s, its assets made up: each numbered by its handle): its sound a
    /// bank with a song at each of its sounds' numbers (the library's testing bank's songs), its battle's music and
    /// its themes held notes on the music player, every other a short note on another.
    fn loaded(content: Arc<Content>) -> Loaded {
        let mut bank = (*saito_frontend::testing::bank(&content)).clone();
        // (Sound 0's song is a held note on the music player, sound 1's a short one on player 1.)
        let (held, short) = (bank.songs[0].clone(), bank.songs[1].clone());
        let assets = saito_frontend::testing::numbered_by_handle(&content);
        let songs = saito_audio::Songs::of(&assets);
        // (The sounds by name: those the content names at their handles' numbers, the themes it doesn't name past
        // them, as the game's assets number them all.)
        let mut index = saito_content_api::AssetIndex::default();
        for (h, name) in content.assets.sounds.iter().enumerate() {
            index.sounds.insert(name.clone(), h as u16);
        }
        for theme in content.battle_themes() {
            let n = index.sounds.len() as u16;
            index.sounds.entry(theme.clone()).or_insert(n);
        }
        let music: Vec<u16> =
            content.battle_music().into_iter().map(|m| m.0).chain(content.battle_themes().iter().filter_map(|t| index.sounds.get(t).copied())).collect();
        let numbers = songs.0.iter().map(|s| s.song as usize + 1).max().unwrap_or(0).max(index.sounds.len());
        bank.songs = vec![short; numbers];
        for n in &music {
            bank.songs[*n as usize] = held.clone();
        }
        let bank = Arc::new(bank);
        Loaded {
            game: Game {
                name: content.game().to_string(),
                content: content.clone(),
                dir: saito_content::index::content(),
                graphics: Default::default(),
                derived_art: Default::default(),
                sound: bank.clone().into(),
                ds_sound: None,
                ds_voices: None,
                numbers: Arc::new(assets),
                index: Arc::new(index),
                others: Default::default(),
                report: Default::default(),
            },
            graphics: saito_frontend::testing::graphics(&content, 0x7FFF),
            enhancements: Enhancements::NONE,
            font: None,
            sound: Some(Sound { bank: bank.into(), ds_bank: None, ds_voices: None, songs, report: Default::default() }),
        }
    }

    fn games(ids: &[&str]) -> Games {
        let content = |id: &str| match id {
            "exe4" => saito_match::testing::exe4_content(),
            "exe5" => saito_match::testing::exe5_content(),
            _ => saito_match::testing::exe6_content(),
        };
        Games::read_of(ids.iter().map(|&id| (id, loaded(content(id)))).collect())
    }

    #[test]
    fn extra_gba_music_is_distinct_and_usable_in_battles() {
        use saito_audio::{BankId, BattleAudio, MUSIC_PLAYER, SoundCue};
        let mut all = games(&["exe6"]);
        let ready = all.read("exe6").unwrap();
        let battle = ready.content().defs.roles().link_battle_music(true);
        for (game, count) in [("exe45", 39), ("exegp", 16)] {
            assert!(!catalog(&all).iter().any(|e| e.game == game));
            let tracks = saito_extract::gba_bgm_tracks(game);
            assert_eq!(tracks.len(), count);
            assert!(tracks.iter().all(|t| t.song_id != saito_audio::NO_MUSIC.0));
            if game == "exe45" {
                assert!(tracks.iter().all(|t| !matches!(t.song_id, 9 | 14 | 24..=27 | 30 | 31 | 68)));
            }
            let Some(source) = crate::games::Games::test_extra_gba_source() else { continue };
            let Some(bank) = saito_extract::extract_extra_bgm_bank(&source, game) else { continue };
            all.insert_extra_sound(game, Arc::new(bank));
            let entries: Vec<_> = catalog(&all).into_iter().filter(|e| e.game == game).collect();
            assert_eq!(entries.len(), count);
            assert_eq!(entries.iter().filter(|e| e.is_battle_theme).count(), 3);
            let rounds = round_music(&all, &ready, &Music::Background).unwrap();
            if game == "exe45" && ready.content().background_handle(game, "undernet-45").is_some() {
                assert_eq!(extra_background_song(&ready, game, "undernet"), Some("virus-battle"));
                assert_eq!(extra_background_song(&ready, game, "undernet-45"), Some("boss-battle"));
            }
            for spec in saito_extract::extra_backgrounds(game) {
                let name = if game == "exe45" && spec.key == "undernet" && ready.content().background_handle(game, "undernet-45").is_some() {
                    "undernet-45"
                } else {
                    spec.key
                };
                let id = ready.content().background_handle(game, name).unwrap();
                let (banks, songs) = rounds.parts(id).clone();
                let expected = saito_extract::gba_bgm_track(game, spec.music).unwrap().song_id;
                let mut audio = BattleAudio::with_banks(banks, songs);
                audio.set_levels(1.0, 0.0);
                audio.handle(&[SoundCue::Music(battle)]);
                let mut out = Vec::new();
                for _ in 0..90 {
                    audio.tick(&mut out);
                }
                assert_eq!(audio.playing_music_of(BankId(1)), Some(expected), "{game}:{}", spec.key);
                assert!(out.iter().flatten().any(|v| v.abs() > 0.001));
                audio.set_levels(0.0, 1.0);
                assert_eq!(audio.driver_of(BankId(1)).unwrap().level(MUSIC_PLAYER), 0);
            }
            for entry in entries {
                assert!(resolve_preview(&all, &entry.key).is_some());
                assert_eq!(resolve_menu_bgm(&all, &entry.key).is_some(), entry.looping);
            }
        }
    }

    #[test]
    fn music_catalog_is_reused_until_the_game_is_reloaded() {
        let all = games(&["exe6"]);
        let first = all.read("exe6").unwrap();
        let tracks = first.catalog_tracks();
        assert!(!tracks.is_empty());
        assert_eq!(tracks, first.loaded.catalog_tracks());
        assert!(std::ptr::eq(tracks, all.read("exe6").unwrap().catalog_tracks()));
        let replacement = games(&["exe6"]).read("exe6").unwrap();
        assert!(!std::ptr::eq(tracks, replacement.catalog_tracks()));
    }

    /// The list is the backgrounds', then each read game's themes as its content states them, by the user's names:
    /// the game's name as shown in the language, then the theme's. A game not read offers none.
    #[test]
    fn the_themes_are_the_games_in_their_order() {
        let all = games(&["exe4", "exe5", "exe6"]);
        crate::shell::Shell::read_game_names(&["exe4", "exe5", "exe6"], "ja");
        let names: Vec<String> = offered(&all).iter().map(|m| name(m, "By background")).collect();
        assert_eq!(
            names,
            [
                "By background",
                "EXE4 ウイルスバトル",
                "EXE4 ボスバトル",
                "EXE4 トーナメントバトル",
                "EXE4 VS デューオ",
                "EXE5 ウイルスバトル",
                "EXE5 ボスバトル",
                "EXE5 VS ネビュラグレイ",
                "EXE6 ウイルスバトル",
                "EXE6 ボスバトル",
                "EXE6 VS 電脳獣",
                "EXE6 クロスオーバーバトル"
            ]
        );
        crate::shell::Shell::read_game_names(&["exe4", "exe5", "exe6"], "zh-Hans");
        let zh: Vec<String> = offered(&all).iter().skip(1).map(|m| name(m, "")).collect();
        assert!(zh[0].starts_with("EXE4 "));
        assert!(zh[10].starts_with("EXE6 "));
        let some = games(&["exe6"]);
        assert_eq!(offered(&some).len(), 1 + 4, "EXE4's and EXE5's aren't read");
        crate::shell::Shell::read_game_names(&["exe4", "exe5", "exe6"], "ja");
    }

    /// What a theme plays in place of: the songs each game's round starts, a link battle's (EXE4's a single
    /// battle's and a set's) and its stages' own.
    #[test]
    fn the_battles_own_music() {
        let names = |content: Arc<Content>| {
            let sounds = content.assets.names(saito_content_api::AssetKind::Sound).into_iter().map(String::from).collect::<Vec<_>>();
            content.battle_music().iter().map(|m| sounds[m.0 as usize].clone()).collect::<Vec<_>>()
        };
        assert_eq!(names(saito_match::testing::exe4_content()), ["boss-battle", "virus-battle"]);
        assert_eq!(names(saito_match::testing::exe5_content()), ["virus-battle"]);
        assert_eq!(names(saito_match::testing::exe6_content()), ["virus-battle"]);
    }

    /// A battle plays the picked theme in place of its game's own music: a BN4 theme in a BN6 battle on a
    /// driver of BN4's bank (its song, as BN4's pack numbers it), BN6's own theme on BN6's; a pick whose game
    /// isn't read, the game's own. The battle is the same tick for tick whatever plays.
    #[test]
    fn a_battle_plays_the_picked_theme() {
        use saito_audio::{MUSIC_PLAYER, m4a::SongId};
        use saito_audio::BankId;
        let all = games(&["exe4", "exe5", "exe6"]);
        let six = all.read("exe6").unwrap();
        let content = six.content().clone();
        let m = saito_match::pick::live(&content, "exe6", 11, None).unwrap();
        // The music each driver plays once the round has started, and the battle's digest.
        let play = |music: &Music| {
            let (banks, songs) = sound(&all, &six, music).unwrap();
            let packs = banks.len();
            let folders = [0, 1].map(|side| m.sides[side].folder(&content).saved().unwrap());
            let set = saito_match::Set::new(content.clone(), m.round(&content, 11), folders);
            let driver = saito_frontend::driver::LivePlayer::against(set, Default::default(), 11);
            let renderer = saito_frontend::testing::graphics(&content, 0x7FFF).renderer(Enhancements::NONE, None);
            let mut player = saito_frontend::Player::with(renderer, None, Some(saito_audio::BattleAudio::with_banks(banks, songs)), Box::new(driver));
            for _ in 0..30 {
                player.tick(0);
            }
            let audio = player.audio().unwrap();
            let playing: Vec<Option<SongId>> = (0..packs)
                .map(|p| audio.driver_of(BankId(p as u8)).unwrap().player(MUSIC_PLAYER).filter(|m| m.is_playing()).and_then(|m| m.song()))
                .collect();
            (playing, player.battle().digest())
        };
        // (A song by its game's number, in the made-up assets.)
        let number = |game: &str, song: &str| SongId(all.read(game).unwrap().loaded.game.index.number(saito_content_api::AssetKind::Sound, song).unwrap());
        let own = SongId(content.defs.roles().link_battle_music(true).0);
        let (playing, digest) = play(&Music::Background);
        assert_eq!(playing, [Some(own)], "BN6's own");
        let theme = |game: &str, song: &str| Music::Theme { game: game.into(), song: song.into() };
        let (playing, with_theme) = play(&theme("exe4", "tournament-battle"));
        assert_eq!(playing, [None, Some(number("exe4", "tournament-battle"))], "BN4's, on its own bank's driver");
        assert_eq!(with_theme, digest, "the battle is the same");
        let (playing, _) = play(&theme("exe6", "final-battle"));
        assert_eq!(playing, [Some(number("exe6", "final-battle"))], "BN6's own theme, on BN6's driver");
        let (playing, _) = play(&theme("exe6", "winner-1"));
        assert_eq!(playing, [Some(own)], "no theme of that song: the game's own");
        let some = games(&["exe6"]);
        let six = some.read("exe6").unwrap();
        let (banks, songs) = sound(&some, &six, &theme("exe4", "tournament-battle")).unwrap();
        assert_eq!((banks.len(), songs), (1, six.loaded.sound.as_ref().unwrap().songs.clone()), "BN4 not read: the game's own");
    }

    /// The practice menu's Music changes the battle's music as it runs (`retheme`'s `Player::set_sound_parts`):
    /// the new song at once, on its own game's driver; the game's own again on the battle's; the battle the same.
    #[test]
    fn a_battle_changes_its_music_as_it_runs() {
        use saito_audio::{MUSIC_PLAYER, m4a::SongId};
        use saito_audio::BankId;
        let all = games(&["exe4", "exe5", "exe6"]);
        let six = all.read("exe6").unwrap();
        let content = six.content().clone();
        let m = saito_match::pick::live(&content, "exe6", 11, None).unwrap();
        let player = |music: &Music| {
            let (banks, songs) = sound(&all, &six, music).unwrap();
            let folders = [0, 1].map(|side| m.sides[side].folder(&content).saved().unwrap());
            let set = saito_match::Set::new(content.clone(), m.round(&content, 11), folders);
            let driver = saito_frontend::driver::LivePlayer::against(set, Default::default(), 11);
            let renderer = saito_frontend::testing::graphics(&content, 0x7FFF).renderer(Enhancements::NONE, None);
            saito_frontend::Player::with(renderer, None, Some(saito_audio::BattleAudio::with_banks(banks, songs)), Box::new(driver))
        };
        let playing = |p: &saito_frontend::Player| -> Vec<Option<SongId>> {
            let audio = p.audio().unwrap();
            (0..3).map_while(|n| audio.driver_of(BankId(n))).map(|d| d.player(MUSIC_PLAYER).filter(|m| m.is_playing()).and_then(|m| m.song())).collect()
        };
        let number = |game: &str, song: &str| SongId(all.read(game).unwrap().loaded.game.index.number(saito_content_api::AssetKind::Sound, song).unwrap());
        let own = number("exe6", "virus-battle");
        let theme = Music::Theme { game: "exe5".into(), song: "final-battle".into() };
        let (mut changed, mut straight) = (player(&Music::Background), player(&Music::Background));
        for _ in 0..30 {
            changed.tick(0);
            straight.tick(0);
        }
        assert_eq!(playing(&changed), [Some(own)]);
        changed.set_sound_parts(sound(&all, &six, &theme).unwrap());
        for _ in 0..2 {
            changed.tick(0);
            straight.tick(0);
        }
        assert_eq!(playing(&changed), [None, Some(number("exe5", "final-battle"))], "BN5's, at once");
        changed.set_sound_parts(sound(&all, &six, &Music::Background).unwrap());
        for _ in 0..2 {
            changed.tick(0);
            straight.tick(0);
        }
        assert_eq!(playing(&changed), [Some(own), None], "the game's own again, from its start");
        assert_eq!(changed.battle().digest(), straight.battle().digest(), "the battle the same");
    }

    /// Without a pick, each round plays its background's music (`round_music`): the theme its definition names,
    /// on its own game's driver (BN6's Graveyard its Crossover Battle on BN6's, BN4's Duo its vs Duo on BN4's). The
    /// battle is the same whatever plays.
    #[test]
    fn a_round_plays_its_backgrounds_music() {
        use saito_audio::{MUSIC_PLAYER, m4a::SongId};
        use saito_audio::BankId;
        let all = games(&["exe4", "exe5", "exe6"]);
        let six = all.read("exe6").unwrap();
        let content = six.content().clone();
        let number = |game: &str, song: &str| SongId(all.read(game).unwrap().loaded.game.index.number(saito_content_api::AssetKind::Sound, song).unwrap());
        // The music each driver plays once the round on `background` has started, and the battle's digest.
        let play = |background: &str, music: &Music| {
            let mut m = saito_match::pick::live(&content, "exe6", 11, None).unwrap();
            m.rounds.iter_mut().for_each(|r| r.background = Some(background.into()));
            let (banks, songs) = sound(&all, &six, music).unwrap();
            let folders = [0, 1].map(|side| m.sides[side].folder(&content).saved().unwrap());
            let set = saito_match::Set::new(content.clone(), m.round(&content, 11), folders);
            let driver = saito_frontend::driver::LivePlayer::against(set, Default::default(), 11);
            let renderer = saito_frontend::testing::graphics(&content, 0x7FFF).renderer(Enhancements::NONE, None);
            let mut player = saito_frontend::Player::with(renderer, None, Some(saito_audio::BattleAudio::with_banks(banks, songs)), Box::new(driver));
            if let Some(rounds) = round_music(&all, &six, music) {
                player.set_round_music(rounds);
            }
            for _ in 0..30 {
                player.tick(0);
            }
            let audio = player.audio().unwrap();
            let playing: Vec<Option<SongId>> = (0..3)
                .map_while(|p| audio.driver_of(BankId(p)))
                .map(|d| d.player(MUSIC_PLAYER).filter(|m| m.is_playing()).and_then(|m| m.song()))
                .collect();
            (playing, player.battle().digest())
        };
        let (playing, digest) = play("graveyard", &Music::Background);
        assert_eq!(playing, [Some(number("exe6", "crossover-battle"))], "BN6's Graveyard: its Crossover Battle");
        let (playing, _) = play("exe4:duo", &Music::Background);
        assert_eq!(playing, [None, Some(number("exe4", "final-battle"))], "BN4's Duo: its vs Duo, on BN4's driver");
        let (playing, _) = play("comp", &Music::Background);
        assert_eq!(playing, [Some(number("exe6", "virus-battle"))], "BN6's Comp: its Virus Battle");
        let (playing, picked) = play("graveyard", &Music::Theme { game: "exe5".into(), song: "boss-battle".into() });
        assert_eq!(playing, [None, Some(number("exe5", "boss-battle"))], "a theme picked plays whatever the background");
        assert_eq!(picked, digest, "the battle is the same");
        assert_eq!(round_music(&all, &six, &Music::Theme { game: "exe5".into(), song: "boss-battle".into() }).map(|_| ()), None);
    }

    /// Every background of every game names its music, one of its game's battle themes.
    #[test]
    fn every_background_has_its_music() {
        for content in [saito_match::testing::exe4_content(), saito_match::testing::exe5_content(), saito_match::testing::exe6_content()] {
            let game = content.game().to_string();
            for (of, name) in content.background_pool.iter().filter(|(g, _)| *g == game) {
                let music = content.music_of_background(name).unwrap_or_else(|| panic!("{of}:{name} names no music"));
                assert!(content.battle_themes().iter().any(|t| t == music), "{of}:{name}: {music} is a battle theme");
            }
        }
    }

    /// Practice's Background changed while the battle is held under its menu (`Player::set_backgrounds`): the
    /// music by background switches at once, the new background's song from its start, as the next round's
    /// start would; the battle doesn't step.
    #[test]
    fn a_background_changed_mid_round_changes_the_music_at_once() {
        use saito_audio::{MUSIC_PLAYER, m4a::SongId};
        use saito_audio::BankId;
        let all = games(&["exe4", "exe5", "exe6"]);
        let six = all.read("exe6").unwrap();
        let content = six.content().clone();
        let number = |song: &str| SongId(six.loaded.game.index.number(saito_content_api::AssetKind::Sound, song).unwrap());
        let mut m = saito_match::pick::live(&content, "exe6", 11, None).unwrap();
        let folders = [0, 1].map(|side| m.sides[side].folder(&content).saved().unwrap());
        let mut set_on = |background: &str| {
            m.rounds.iter_mut().for_each(|r| r.background = Some(background.into()));
            saito_match::Set::new(content.clone(), m.round(&content, 11), folders.clone())
        };
        let (comp, graveyard) = (set_on("comp"), set_on("graveyard"));
        let (banks, songs) = sound(&all, &six, &Music::Background).unwrap();
        let renderer = saito_frontend::testing::graphics(&content, 0x7FFF).renderer(Enhancements::NONE, None);
        let driver = saito_frontend::driver::LivePlayer::against(comp, Default::default(), 11);
        let mut player = saito_frontend::Player::with(renderer, None, Some(saito_audio::BattleAudio::with_banks(banks, songs)), Box::new(driver));
        player.set_round_music(round_music(&all, &six, &Music::Background).unwrap());
        for _ in 0..30 {
            player.tick(0);
        }
        let playing = |p: &saito_frontend::Player| p.audio().unwrap().driver_of(BankId(0)).unwrap().player(MUSIC_PLAYER).filter(|m| m.is_playing()).and_then(|m| m.song());
        assert_eq!(playing(&player), Some(number("virus-battle")), "BN6's Comp: its Virus Battle");
        let ticks = player.ticks();
        assert!(player.set_held(true));
        assert!(player.set_backgrounds(graveyard));
        for _ in 0..2 {
            player.tick(0);
        }
        assert_eq!(playing(&player), Some(number("crossover-battle")), "the Graveyard's Crossover Battle, held");
        assert_eq!(player.ticks(), ticks, "held: the battle didn't step");
    }

    fn loaded_with_remixes() -> Loaded {
        use saito_audio::sdat;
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
        let mut ds_songs = vec![None; 42];
        for &(_, seq_id, _) in saito_extract::EXE5DS_BATTLE_THEMES {
            ds_songs[seq_id as usize] = Some(sdat::Song {
                data: sseq.clone().into(),
                archive_entry: None,
                bank: 0,
                volume: 100,
                channel_priority: 64,
                player_priority: 64,
                player: 31,
            });
        }
        let ds_bank = Arc::new(sdat::SoundBank {
            streams: Default::default(),
            songs: ds_songs,
            banks: vec![Some(sdat::InstrumentBank {
                wave_arcs: [Some(0), None, None, None],
                instruments: vec![inst],
            })],
            wave_arcs: vec![Some(sdat::WaveArchive { waves: vec![wave] })],
        });

        let mut exe5 = loaded(saito_match::testing::exe5_content());
        exe5.game.ds_sound = Some(ds_bank.clone());
        exe5.sound.as_mut().unwrap().ds_bank = Some(ds_bank);

        exe5
    }

    #[test]
    fn background_arrangements_group_versions_and_skip_missing_banks() {
        let all = Games::read_of(vec![
            ("exe1", loaded(saito_match::testing::exe1_content())),
            ("exe2", loaded(saito_match::testing::exe2_content())),
            ("exe3", loaded(saito_match::testing::exe3_content())),
            ("oss", loaded(saito_match::testing::oss_content())),
            ("exe4", loaded(saito_match::testing::exe4_content())),
            ("exe45", loaded(saito_match::testing::exe45_content())),
            ("exe5", loaded_with_remixes()),
        ]);
        let draws = |g: &str, name: &str| {
            let ready = all.read(g).unwrap();
            let bg = ready.content().background_handle(g, name).unwrap();
            let pool = Arrangements::for_background(&all, &ready, bg).unwrap();
            let mut counts = std::collections::BTreeMap::new();
            for seed in 0..4096 {
                let track = pool.pick(seed, 0);
                *counts.entry((track.game, track.song)).or_insert(0) += 1;
            }
            counts
        };
        let first = draws("exe1", "school-comp");
        assert_eq!(first, draws("oss", "school-comp"));
        assert_eq!(first.len(), 3);
        assert!((1900..2200).contains(&first[&("exe5", "ds-exe1-battle")]));
        for game in ["exe1", "oss"] {
            assert!((900..1150).contains(&first[&(game, "operation")]));
        }
        for (game, bg, ds) in [("exe2", "den-area", "ds-exe2-battle"), ("exe3", "acdc-net", "ds-exe3-battle")] {
            let pair = draws(game, bg);
            assert_eq!(pair.len(), 2);
            assert!(pair.contains_key(&(game, "virus-battle")));
            assert!(pair.contains_key(&("exe5", ds)));
        }
        for (bg, song) in [("comp", "virus-battle"), ("drill-comp", "boss-battle"), ("nebulagray", "final-battle")] {
            let pair = draws("exe5", bg);
            assert_eq!(pair.len(), 2);
            assert!(pair.contains_key(&("exe5", song)));
            assert!(pair.contains_key(&("exe5", all.read("exe5").unwrap().loaded.ds_counterpart(song).unwrap())));
        }
        let fourth = draws("exe4", "acdc-area");
        assert_eq!(fourth, draws("exe45", "acdc-area"));
        assert_eq!(fourth.len(), 4);
        assert!(fourth.values().all(|n| (900..1150).contains(n)));
        for (bg, song) in [("stadium", "tournament-battle"), ("darksoul", "boss-battle"), ("duo", "final-battle")] {
            let pair = draws("exe4", bg);
            assert_eq!(pair, draws("exe45", bg));
            assert_eq!(pair.len(), 2);
            assert!(pair.contains_key(&("exe4", song)));
            assert!(pair.contains_key(&("exe45", if bg == "duo" { "boss-battle" } else { song })));
        }
        let exclusive = draws("exe45", "internet-1");
        assert_eq!(exclusive.len(), 2);
        assert!(exclusive.contains_key(&("exe45", "virus-battle")));
        assert!(exclusive.contains_key(&("exe5", "ds-exe45-battle")));
        for (g, bg) in [("oss", "clock-comp"), ("exe45", "undernet-45"), ("exe45", "tournament-gold")] {
            let ready = all.read(g).unwrap();
            assert!(Arrangements::for_background(&all, &ready, ready.content().background_handle(g, bg).unwrap()).is_none());
        }
        // Practice redraws on restart even when the same background stays selected.
        let four = all.read("exe4").unwrap();
        let mut practice = practice_arrangements(&all, &four, 42).unwrap();
        let ctx = RoundContext {
            round: 0, wins: 0, losses: 0, max_rounds: 1, first_to: 1,
            default_background: four.content().background_handle("exe4", "comp").unwrap(),
        };
        let cue = four.content().defs.roles().link_battle_music(true);
        let mut versions = std::collections::BTreeSet::new();
        for _ in 0..64 {
            let look = (practice.resolver)(ctx);
            assert_eq!(look.background, None);
            let target = look.sound.unwrap().1.0[cue.0 as usize];
            versions.insert((target.bank.index(), target.song));
        }
        assert_eq!(versions.len(), 4);

        let only = games(&["exe4"]);
        let four = only.read("exe4").unwrap();
        let pool = Arrangements::for_background(&only, &four, four.content().stage_background().unwrap()).unwrap();
        for round in 0..16 {
            let chosen = pool.pick(7, round);
            assert_eq!((chosen.game, chosen.song), ("exe4", "virus-battle"));
        }
    }

    /// When an EXE5DS SDAT bank is attached to EXE5, all 10 DS battle themes
    /// appear in `offered()`, localize cleanly, play via SDAT alongside GBA SFX,
    /// and `set_prefer_ds_music` controls whether `By background` defaults to DS
    /// or GBA tracks.
    #[test]
    fn exe5ds_themes_offer_localize_and_play_via_sdat() {
        use saito_audio::BankId;

        let exe5 = loaded_with_remixes();
        let all = Games::read_of(vec![("exe5", exe5)]);
        let five = all.read("exe5").unwrap();

        let list = offered(&all);
        assert_eq!(list.len(), 1 + 3 + saito_extract::EXE5DS_BATTLE_THEMES.len());

        crate::shell::Shell::read_game_names(&["exe5"], "zh-Hans");
        assert_eq!(name(&Music::Theme { game: "exe5".into(), song: "ds-virus-battle".into() }, ""), "EXE5DS 病毒战");
        assert_eq!(name(&Music::Theme { game: "exe5".into(), song: "ds-you-are-not-alone".into() }, ""), "EXE5DS 你并不孤单");
        assert_eq!(name(&Music::Theme { game: "exe5".into(), song: "ds-exe45-battle".into() }, ""), "EXE5DS EXE4.5 战斗重编");
        crate::shell::Shell::read_game_names(&["exe5"], "ja");
        assert_eq!(name(&Music::Theme { game: "exe5".into(), song: "ds-virus-battle".into() }, ""), "EXE5DS ウイルスバトル");
        assert_eq!(name(&Music::Theme { game: "exe5".into(), song: "ds-you-are-not-alone".into() }, ""), "EXE5DS キミはひとりじゃない");

        let content = five.content().clone();
        let m = saito_match::pick::live(&content, "exe5", 11, None).unwrap();
        let play_once = |music: &Music| {
            let (banks, songs) = sound(&all, &five, music).unwrap();
            let folders = [0, 1].map(|side| m.sides[side].folder(&content).saved().unwrap());
            let set = saito_match::Set::new(content.clone(), m.round(&content, 11), folders);
            let driver = saito_frontend::driver::LivePlayer::against(set, Default::default(), 11);
            let renderer = saito_frontend::testing::graphics(&content, 0x7FFF).renderer(Enhancements::NONE, None);
            let mut player = saito_frontend::Player::with(renderer, None, Some(saito_audio::BattleAudio::with_banks(banks, songs)), Box::new(driver));
            for _ in 0..30 {
                player.tick(0);
            }
            let audio = player.audio().unwrap();
            (audio.playing_music_of(BankId(0)), audio.playing_music_of(BankId(1)))
        };

        assert_eq!(play_once(&Music::Theme { game: "exe5".into(), song: "ds-you-are-not-alone".into() }), (None, Some(14)));

        let prev = prefer_ds_music();
        set_prefer_ds_music(true);
        assert_eq!(play_once(&Music::Background), (None, Some(21)), "DS Virus Battle (SEQ 21) when prefer_ds_music=true");
        set_prefer_ds_music(false);
        let own_gba = five.loaded.game.index.number(saito_content_api::AssetKind::Sound, "virus-battle").unwrap();
        assert_eq!(play_once(&Music::Background), (Some(own_gba), None), "GBA Virus Battle when prefer_ds_music=false");
        set_prefer_ds_music(prev);
    }

    #[test]
    fn oss_star_force_tracks_use_collection_titles_in_both_menus() {
        for (lang, battle, boss, last) in [
            ("zh-Hans", "Ride On (Ver. RR1)", "Wave Battle (Ver. RR2)", "直面神明"),
            ("ja", "Ride On (Ver. RR1)", "Wave Battle (Ver. RR2)", "神との対峙"),
            ("en", "Ride On (SF1 Version)", "Wave Battle (SF2 Version)", "Battle Against the Divine"),
        ] {
            crate::shell::Shell::read_game_names(&["oss"], lang);
            for (song, expected) in [("ss-battle", battle), ("ss-boss", boss), ("ss-last-boss", last)] {
                assert_eq!(track_title("oss", song), expected);
                assert_eq!(name(&Music::Theme { game: "oss".into(), song: song.into() }, ""), format!("EXEOSS {expected}"));
            }
        }
        assert!(!is_eligible_loop_key("oss/jingle-22"));
    }

    /// Full BGM catalog, loop filtering (short jingles preview-only), localization, and per-round
    /// favorite rotation (`S-135`).
    #[test]
    fn full_catalog_loop_filtering_and_favorite_rotation() {
        let all = games(&["exe4", "exe5", "exe6"]);
        // Verify non-looping jingle classification across all games.
        assert!(is_known_non_looping("exe1", "transmission"));
        assert!(is_known_non_looping("exe1", "game-over"));
        assert!(!is_known_non_looping("exe1", "net-battle"));
        assert!(is_known_non_looping("exe2", "transmission"));
        assert!(!is_known_non_looping("exe2", "virus-battle"));
        assert!(is_known_non_looping("exe3", "transmission"));
        assert!(!is_known_non_looping("exe3", "blind-mode"));
        assert!(is_known_non_looping("exe4", "transmission"));
        assert!(is_known_non_looping("exe4", "game-over"));
        assert!(is_known_non_looping("exe4", "winner"));
        assert!(is_known_non_looping("exe5", "liberate-boss-fanfare"));
        assert!(is_known_non_looping("exe5", "1turn-delete"));
        assert!(is_known_non_looping("exe5", "ds-1turn-delete"));
        assert!(is_known_non_looping("exe6", "winner-1"));
        assert!(!is_known_non_looping("exe6", "acdc-town"));
        assert!(!is_known_non_looping("exe5", "ds-liberate"));

        // Deduplicated Vol. 1 track counts and accurate EXE3 battle theme classification.
        assert_eq!(saito_extract::gba_bgm_tracks("exe1").len(), 22);
        assert_eq!(saito_extract::gba_bgm_tracks("exe2").len(), 33);
        assert_eq!(saito_extract::gba_bgm_tracks("exe3").len(), 30);
        let exe3_battles: Vec<&str> = saito_extract::gba_bgm_tracks("exe3")
            .iter()
            .filter(|t| saito_extract::gba_bgm_is_battle_theme("exe3", t.key))
            .map(|t| t.key)
            .collect();
        assert_eq!(exe3_battles, ["virus-battle", "boss-battle", "final-battle", "tournament-battle"]);
        assert!(!saito_extract::gba_bgm_is_battle_theme("exe3", "netbattle-4"));
        assert!(saito_extract::gba_bgm_track("exe2", "school").is_none());
        assert!(saito_extract::gba_bgm_track("exe2", "winner").is_none());
        assert!(saito_extract::gba_bgm_track("exe3", "battle-net").is_none());
        assert!(saito_extract::gba_bgm_track("exe3", "battle-win").is_none());
        assert!(saito_extract::gba_bgm_track("exe3", "battle-boss").is_none());

        // Non-looping jingles are allowed in preview_track but rejected by theme() / resolve_menu_bgm().
        assert!(resolve_preview(&all, "exe6/winner-1").is_some());
        assert!(resolve_menu_bgm(&all, "exe6/winner-1").is_none());

        // Optional audio-only banks (EXE1 / EXE2) appear in catalog, preview, menu BGM, and battle favorites.
        let mut with_extra = games(&["exe6"]);
        let exe6_ready = with_extra.read("exe6").unwrap();
        let saito_audio::AudioBank::M4a(template_bank) = exe6_ready.loaded.sound.as_ref().unwrap().bank.clone() else {
            panic!("the fixture loads a GBA bank");
        };
        let held = template_bank.songs[0].clone();
        let mut looping_song = held.clone().unwrap();
        looping_song.tracks = vec![saito_audio::m4a::bank::Track {
            commands: vec![saito_audio::m4a::bank::Command::Goto(0)],
        }];
        let mut extra_bank = (*template_bank).clone();
        extra_bank.songs = vec![Some(looping_song); 0x26];
        let extra_bank = Arc::new(extra_bank);
        with_extra.insert_extra_sound("exe1", extra_bank.clone());
        with_extra.insert_extra_sound("exe2", extra_bank);

        let cat = catalog(&with_extra);
        let exe1_cat: Vec<&CatalogEntry> = cat.iter().filter(|e| e.game == "exe1").collect();
        let exe2_cat: Vec<&CatalogEntry> = cat.iter().filter(|e| e.game == "exe2").collect();
        assert_eq!(exe1_cat.len(), saito_extract::gba_bgm_tracks("exe1").len());
        assert_eq!(exe2_cat.len(), saito_extract::gba_bgm_tracks("exe2").len());
        assert!(exe1_cat.iter().any(|e| e.song == "net-battle" && e.is_battle_theme && e.looping));
        assert!(exe1_cat.iter().any(|e| e.song == "transmission" && !e.looping));
        assert!(exe2_cat.iter().any(|e| e.song == "virus-battle" && e.is_battle_theme && e.looping));
        assert!(exe2_cat.iter().any(|e| e.song == "transmission" && !e.looping));
        assert!(resolve_preview(&with_extra, "exe1/transmission").is_some_and(|(_, l)| !l));
        assert!(resolve_menu_bgm(&with_extra, "exe1/transmission").is_none());
        assert!(resolve_menu_bgm(&with_extra, "exe1/net-battle").is_some());
        assert!(resolve_menu_bgm(&with_extra, "exe2/virus-battle").is_some());
        let favs = resolve_favorites(
            &with_extra,
            &exe6_ready,
            &["exe1/net-battle".into(), "exe1/transmission".into(), "exe2/final-battle".into()],
        );
        assert_eq!(favs.len(), 2);
        assert_eq!(favs[0].0, "exe1");
        assert_eq!(favs[0].1, "net-battle");
        assert_eq!(favs[1].0, "exe2");
        assert_eq!(favs[1].1, "final-battle");

        // Extra backgrounds (EXE1/EXE2) pair with their own EXE1/EXE2 battle themes under Music::Background.
        let rounds = round_music(&with_extra, &exe6_ready, &Music::Background).expect("round music");
        let exe1_rocket = exe6_ready.content().background_handle("exe1", "rocket-comp").expect("exe1:rocket-comp in pool");
        let exe2_gospel = exe6_ready.content().background_handle("exe2", "gospel-core").expect("exe2:gospel-core in pool");
        let (banks_e1, songs_e1) = rounds.parts(exe1_rocket);
        let (banks_e2, songs_e2) = rounds.parts(exe2_gospel);
        let battle_handle = exe6_ready.content().defs.roles().link_battle_music(true);
        assert_eq!(banks_e1.len(), 2, "exe1 paired theme adds exe1 bank");
        assert_eq!(songs_e1.0[battle_handle.0 as usize].song, saito_extract::gba_bgm_track("exe1", "final-battle").unwrap().song_id);
        assert_eq!(banks_e2.len(), 2, "exe2 paired theme adds exe2 bank");
        assert_eq!(songs_e2.0[battle_handle.0 as usize].song, saito_extract::gba_bgm_track("exe2", "final-battle").unwrap().song_id);

        // Practice Music selector (`offered` / `name` / `sound`) also offers EXE1/EXE2 battle themes
        // and displays official Legacy Collection names for EXE1/EXE2/EXE3.
        let offered_with_extra = offered(&with_extra);
        assert!(offered_with_extra.contains(&Music::Theme { game: "exe1".into(), song: "net-battle".into() }));
        assert!(offered_with_extra.contains(&Music::Theme { game: "exe2".into(), song: "virus-battle".into() }));
        assert!(sound(&with_extra, &exe6_ready, &Music::Theme { game: "exe1".into(), song: "net-battle".into() }).is_some());
        crate::shell::Shell::read_game_names(&["exe3", "exe4", "exe5", "exe6"], "zh-Hans");
        assert_eq!(name(&Music::Theme { game: "exe1".into(), song: "net-battle".into() }, ""), "EXE1 网络对战");
        assert_eq!(name(&Music::Theme { game: "exe2".into(), song: "final-battle".into() }, ""), "EXE2 对决戈斯巴鲁");
        assert_eq!(name(&Music::Theme { game: "exe3".into(), song: "virus-battle".into() }, ""), "EXE3 迎击敌人");
        assert_eq!(name(&Music::Theme { game: "exe3".into(), song: "boss-battle".into() }, ""), "EXE3 头目对决！");
        assert_eq!(name(&Music::Theme { game: "exe3".into(), song: "final-battle".into() }, ""), "EXE3 原型之役");
        assert_eq!(name(&Music::Theme { game: "exe3".into(), song: "tournament-battle".into() }, ""), "EXE3 大显身手");

        // Localized Legacy Collection track titles exist for every catalog track in all four languages,
        // preserving untranslated English titles.
        for lang in ["en", "ja", "zh-Hans", "ko"] {
            crate::shell::Shell::read_game_names(&["exe3", "exe4", "exe5", "exe6"], lang);
            assert_eq!(game_badge("exe1", false), if lang == "en" { "BN1" } else { "EXE1" });
            assert_eq!(game_badge("exe2", false), if lang == "en" { "BN2" } else { "EXE2" });
            for game in ["exe1", "exe2", "exe3", "exe4", "exe5", "exe6", "exe45", "exegp", saito_extract::EXEN1B_GAME] {
                for track in saito_extract::gba_bgm_tracks(game) {
                    let title = track_title(game, track.key);
                    assert!(!title.is_empty(), "{lang} {game}/{} empty", track.key);
                    assert_ne!(title, track.key, "{lang} {game}/{} fell back to raw key", track.key);
                }
            }
            for track in saito_extract::EXE5DS_BGM_TRACKS {
                let title = track_title("exe5", track.key);
                assert!(!title.is_empty(), "{lang} exe5/{} empty", track.key);
                assert_ne!(title, track.key, "{lang} exe5/{} fell back to raw key", track.key);
            }
        }
        crate::shell::Shell::read_game_names(&["exe3", "exe4", "exe5", "exe6"], "zh-Hans");
        assert_eq!(track_title("exe1", "title-screen"), "Theme of ROCKMAN EXE");
        assert_eq!(track_title("exe1", "acdc-town"), "Hometown");
        assert_eq!(track_title("exe1", "school"), "学校");
        assert_eq!(track_title("exe1", "fire-field"), "Fire Field");
        assert_eq!(track_title("exe1", "operation"), "Operation!");
        assert_eq!(track_title("exe1", "net-battle"), "网络对战");
        assert_eq!(track_title("exe1", "final-battle"), "决战梦幻病毒");
        assert_eq!(track_title("exe1", "credits"), "End Roll");
        assert_eq!(track_title("exe2", "title-screen"), "Theme of ROCKMAN EXE 2");
        assert_eq!(track_title("exe2", "secret-maneuver"), "秘密行动");
        assert_eq!(track_title("exe2", "okuden-valley"), "奥电谷");
        assert_eq!(track_title("exe2", "alley"), "后巷");
        assert_eq!(saito_extract::gba_bgm_track("exe2", "alley").unwrap().song_id, 0x023);
        assert_eq!(track_title("exe2", "dungeon"), "地牢");
        assert_eq!(saito_extract::gba_bgm_track("exe2", "dungeon").unwrap().song_id, 0x024);
        assert_eq!(track_title("exe2", "virus-battle"), "病毒激战");
        assert_eq!(track_title("exe2", "boss-battle"), "战役之魂");
        assert_eq!(track_title("exe2", "final-battle"), "对决戈斯巴鲁");
        assert_eq!(track_title("exe2", "style-change"), "形态转换");
        assert_eq!(saito_extract::gba_bgm_track("exe2", "style-change").unwrap().song_id, 0x01F);
        assert_eq!(track_title("exe2", "pressure"), "Pressure");
        assert_eq!(track_title("exe2", "credits"), "Peace Again");
        assert_eq!(track_title("exe3", "title-screen"), "Theme of ROCKMAN EXE 3");
        assert_eq!(track_title("exe3", "www-theme"), "WWW");
        assert_eq!(track_title("exe3", "acdc-town"), "Hometown");
        assert_eq!(track_title("exe3", "blind-mode"), "Blind Mode");
        assert_eq!(track_title("exe3", "virus-battle"), "迎击敌人");
        assert_eq!(track_title("exe3", "final-battle"), "原型之役");
        assert_eq!(track_title("exe3", "credits"), "Farewell");
        assert_eq!(track_title("exe4", "title-screen"), "Theme of ROCKMAN EXE 4");
        assert_eq!(track_title("exe4", "acdc-town"), "Hometown");
        assert_eq!(track_title("exe4", "elec-tower-comp"), "Invisible Wing");
        assert_eq!(track_title("exe4", "undernet"), "Heel's Parade");
        assert_eq!(track_title("exe4", "final-battle"), "对决迪欧");
        assert_eq!(track_title("exe5", "title-screen"), "Theme of ROCKMAN EXE 5");
        assert_eq!(track_title("exe5", "main-comp"), "Seek a Cord");
        assert_eq!(track_title("exe5", "castle-comp"), "Castle of Ninja!");
        assert_eq!(track_title("exe5", "virus-battle"), "来对战吧！");
        assert_eq!(track_title("exe5", "final-battle"), "对决星云灰暗");
        assert_eq!(track_title("exe6", "title-screen"), "Theme of ROCKMAN EXE 6");
        assert_eq!(track_title("exe6", "virus-battle"), "Battle Field");
        assert_eq!(track_title("exe6", "pavilion"), "秘密总部");
        assert_eq!(track_title("exe6", "pavilion-comp"), "Two of Braves");
        assert_eq!(track_title("exe5", "ds-exe1-battle"), "战斗主题 - EXE 1 STYLE -");
        assert_eq!(track_title("exe5", "ds-exe45-battle"), "战斗主题 - EXE 4.5 STYLE -");
        assert_eq!(track_title("exe6", "final-battle"), "决战，电脑兽！");
        let exe6_keys: Vec<&str> = saito_extract::gba_bgm_tracks("exe6").iter().map(|t| t.key).collect();
        let gy = exe6_keys.iter().position(|&k| k == "graveyard-area").unwrap();
        assert_eq!(exe6_keys[gy + 1], "crossover-battle");
        assert_eq!(exe6_keys[gy + 2], "game-over");
        assert_eq!(track_title("exe4", "event-occurance"), "大获全胜！");
        assert_eq!(saito_extract::gba_bgm_track("exe4", "event-occurance").unwrap().song_id, 0x01F);
        assert_eq!(track_title("exe4", "vampire-mansion"), "多朗基馆");
        assert_eq!(saito_extract::gba_bgm_track("exe4", "vampire-mansion").unwrap().song_id, 0x00A);
        assert_eq!(track_title("exe6", "crises"), "事件发生！");
        assert_eq!(saito_extract::gba_bgm_track("exe6", "crises").unwrap().song_id, 0x00C);
        assert_eq!(track_title("exe6", "event-occurance"), "疑惑");
        assert_eq!(saito_extract::gba_bgm_track("exe6", "event-occurance").unwrap().song_id, 0x00B);
        assert_eq!(track_title("exe6", "school"), "才叶学园");
        assert_eq!(track_title("exe45", "title-screen"), "Theme of ROCKMAN EXE 4.5");
        assert_eq!(track_title("exe45", "internet"), "Life in the Network");
        assert_eq!(track_title("exe45", "virus-battle"), "战场");
        assert_eq!(track_title("exe45", "boss-battle"), "斗士之魂");
        assert_eq!(track_title("exe45", "tournament-battle"), "淘汰赛对战");
        assert_eq!(track_title("exe45", "thunderman-theme"), "闪电人的主题曲");
        assert_eq!(track_title("exe45", "windman-theme"), "风人的主题曲");
        assert_eq!(track_title("exegp", "title-screen"), "主题曲（标题）");
        assert_eq!(track_title("exegp", "credits"), "制作人员名单");
        assert_eq!(track_title("exegp", "rival-battle"), "战斗BGM2（决赛）");
        assert_eq!(track_title("exegp", "pet"), "角色BGM4（炎山）");
        assert_eq!(track_title("exen1b", "tender-moments"), "因特网区域");
        assert_eq!(track_title("exen1b", "suspense"), "好友对战大会");
        assert_eq!(track_title("exen1b", "rival-battle"), "战斗BGM2（半决赛）");
        assert_eq!(track_title("exen1b", "pet"), "佛鲁迪登场！");
        assert_eq!(track_title("exen1b", "final-battle"), "战斗BGM3（决赛）");

        // Sequential rotation advances round-by-round wrapping cleanly.
        let rot_keys = vec![
            "rot/track-0".to_string(),
            "rot/track-1".to_string(),
            "rot/track-2".to_string(),
        ];
        reset_favorite_cursor();
        let seq: Vec<usize> = (0..5)
            .map(|r| draw_favorite_index(FavoriteBgmMode::Sequential, &rot_keys, 42, r, None))
            .collect();
        assert_eq!(seq, vec![0, 1, 2, 0, 1]);

        // Random rotation never repeats consecutive rounds when pool has 2+ tracks.
        let mut last = None;
        for r in 0..20 {
            let next = draw_favorite_index(FavoriteBgmMode::Random, &rot_keys, 12345, r, last);
            assert!(next < 3);
            assert_ne!(Some(next), last, "round {r} must not repeat previous favorite");
            last = Some(next);
        }
    }

    /// `S-145` & `S-146`: Practice music list distinguishes `Music::Background` ("Follow background")
    /// from explicit `Music::Favorites`, and `Music::Background` keeps per-background round music.
    #[test]
    fn practice_music_distinguishes_follow_background_from_favorites() {
        let all = games(&["exe5", "exe6"]);
        let six = all.read("exe6").unwrap();

        // Without favorites, Practice does not offer Music::Favorites.
        let without_favs = offered_for_practice(&all, &[]);
        assert_eq!(without_favs[..2], [Music::Arranged, Music::Background]);
        assert!(!without_favs.contains(&Music::Favorites));

        // With looping favorites, Music::Favorites is offered right after Music::Background.
        let favs = vec!["exe6/boss-battle".to_string(), "exe5/virus-battle".to_string()];
        let with_favs = offered_for_practice(&all, &favs);
        assert_eq!(with_favs[..3], [Music::Arranged, Music::Background, Music::Favorites]);
        assert!(with_favs.contains(&Music::Theme { game: "exe6".into(), song: "boss-battle".into() }));
        assert!(with_favs.contains(&Music::Theme { game: "exe5".into(), song: "virus-battle".into() }));

        // Music::Background still returns per-background round_music (S-145), whereas
        // Music::Favorites delegates to practice_favorites_presentation (round_music == None).
        assert!(round_music(&all, &six, &Music::Background).is_some());
        assert!(round_music(&all, &six, &Music::Favorites).is_none());
        assert!(practice_favorites_presentation(&all, &six, FavoriteBgmMode::Random, &favs, &[], 7).is_some());
    }

    /// `S-406`: `available_favorites` orders favorited tracks identically to the Music Library's
    /// Favorites tab (`catalog` order) rather than the order tracks were starred, deduplicating
    /// repeated keys and excluding non-looping jingles.
    #[test]
    fn available_favorites_matches_music_library_catalog_order() {
        let all = games(&["exe4", "exe5", "exe6"]);
        let jumbled: Vec<String> = vec![
            "exe6/final-battle".into(),
            "exe4/boss-battle".into(),
            "exe6/winner-1".into(), // non-looping jingle -> excluded
            "exe6/virus-battle".into(),
            "exe5/final-battle".into(),
            "exe4/virus-battle".into(),
            "exe6/virus-battle".into(), // duplicate -> deduplicated
            "exe5/virus-battle".into(),
        ];

        let expected: Vec<(String, String)> = catalog(&all)
            .into_iter()
            .filter(|e| e.looping && jumbled.iter().any(|k| k == &e.key))
            .map(|e| (e.game, e.song))
            .collect();
        let actual = available_favorites(&all, &jumbled);
        assert_eq!(actual, expected);
        assert_eq!(
            actual,
            vec![
                ("exe4".to_string(), "virus-battle".to_string()),
                ("exe4".to_string(), "boss-battle".to_string()),
                ("exe5".to_string(), "virus-battle".to_string()),
                ("exe5".to_string(), "final-battle".to_string()),
                ("exe6".to_string(), "virus-battle".to_string()),
                ("exe6".to_string(), "final-battle".to_string()),
            ]
        );
    }

    /// `S-189`: When no custom main-menu BGM override is configured for a game, the effective
    /// menu BGM key resolves to that game's built-in `title-screen` ("Theme of ROCKMAN EXE X").
    #[test]
    fn default_and_effective_menu_bgm_keys_match_title_screen() {
        for game in ["exe3", "exe4", "exe5", "exe6"] {
            let def = default_menu_bgm_key(game);
            assert_eq!(def, format!("{game}/title-screen"));
            assert_eq!(effective_menu_bgm_key(game, None), def);
            assert_eq!(effective_menu_bgm_key(game, Some("exe6/acdc-town")), "exe6/acdc-town");
        }
    }

    #[test]
    fn exe45_navi_bgm_key_covers_all_21_navis() {
        let navis = [
            "megaman", "roll", "gutsman", "windman", "searchman", "fireman", "thunderman",
            "protoman", "numberman", "metalman", "junkman", "aquaman", "woodman", "starman",
            "shadowman", "knightman", "napalmman", "iceman", "elecman", "plantman", "bass",
        ];
        for navi in navis {
            let expected = format!("exe45/{navi}-theme");
            assert_eq!(exe45_navi_bgm_key(navi).as_deref(), Some(expected.as_str()), "missing theme for {navi}");
        }
        assert_eq!(exe45_navi_bgm_key("unknown-navi"), None);
    }

    #[test]
    fn exen1b_catalog_preview_battle_themes_and_gp_arrangements() {
        let mut pitch_table = [0u16; 96];
        pitch_table[45] = 0x0729;
        // Song 0x02 non-looping, 0x03..=0x11 looping
        let non_loop_track = vec![0xF6, 0, 0xF7, 0, 0xF5, 0, 0xFD, 12, 45, 10, 0xFF];
        let loop_track_off = non_loop_track.len();
        let mut song_blob = non_loop_track;
        song_blob.extend_from_slice(&[0xF6, 0, 0xF7, 0, 0xF5, 0, 0xFD, 12, 45, 10, 0xF0, 0xFB, 0xFF]);
        let mut songs = vec![None; 0x12];
        songs[0x02] = Some(saito_audio::wsc::bank::Song { tracks: vec![(5, 0)], looping: false });
        for id in 0x03..=0x11 {
            songs[id] = Some(saito_audio::wsc::bank::Song { tracks: vec![(5, loop_track_off)], looping: true });
        }
        let wsc_bank = Arc::new(saito_audio::wsc::SoundBank::N1Battle(saito_audio::wsc::bank::N1BattleBank {
            pitch_table,
            drum_map: [0; 48],
            waveforms: vec![[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0]],
            pitch_envelopes: vec![saito_audio::wsc::bank::PitchEnvelope { steps: vec![(1, 0)], loop_to: None }],
            volume_envelopes: vec![saito_audio::wsc::bank::VolumeEnvelope { steps: vec![(1, 0)] }],
            pan_table: [0; 32],
            drum_blob: Vec::new(),
            drums: Vec::new(),
            song_blob,
            songs,
        }));

        let mut all = games(&["exe6"]);
        let exe6_ready = all.read("exe6").unwrap();
        let saito_audio::AudioBank::M4a(gp_template) = exe6_ready.loaded.sound.as_ref().unwrap().bank.clone() else {
            panic!("expected M4A bank");
        };
        let mut gp_bank = (*gp_template).clone();
        while gp_bank.songs.len() <= 17 {
            gp_bank.songs.push(gp_bank.songs[0].clone());
        }
        all.insert_extra_sound("exegp", Arc::new(gp_bank));
        all.insert_extra_sound(saito_extract::EXEN1B_GAME, wsc_bank);

        // Catalog lists all 16 EXEN1B tracks: only title-screen is non-looping; 3 are battle themes.
        let n1_entries: Vec<_> = catalog(&all)
            .into_iter()
            .filter(|e| e.game == saito_extract::EXEN1B_GAME)
            .collect();
        assert_eq!(n1_entries.len(), 16);
        assert!(!n1_entries[0].looping);
        assert_eq!(n1_entries[0].song, "title-screen");
        assert!(n1_entries[1..].iter().all(|e| e.looping));
        let n1_battles: Vec<&str> = n1_entries.iter().filter(|e| e.is_battle_theme).map(|e| e.song.as_str()).collect();
        assert_eq!(n1_battles, vec!["navi-battle", "rival-battle", "final-battle"]);

        // Preview resolves non-looping title; menu BGM rejects non-looping title and accepts looping tracks.
        assert!(matches!(resolve_preview(&all, "exen1b/title-screen"), Some((_, false))));
        assert!(resolve_menu_bgm(&all, "exen1b/title-screen").is_none());
        assert!(resolve_menu_bgm(&all, "exen1b/navi-battle").is_some());

        // Offered battle themes include all 3 EXEN1B battle themes.
        let themes = offered(&all);
        for song in ["navi-battle", "rival-battle", "final-battle"] {
            assert!(themes.contains(&Music::Theme { game: "exen1b".into(), song: song.into() }));
        }

        // Arrangements pair GP battle backgrounds (`bears` -> navi-battle, `waves` -> rival-battle) with EXEN1B.
        for (bg_name, expected_song) in [("bears", "navi-battle"), ("waves", "rival-battle")] {
            let Some(bg_id) = exe6_ready.content().background_handle("exegp", bg_name) else { continue };
            let arr = Arrangements::for_background(&all, &exe6_ready, bg_id)
                .unwrap_or_else(|| panic!("expected arrangement for exegp:{bg_name}"));
            let mut seen_games = std::collections::HashSet::new();
            for seed in 0..64 {
                let picked = arr.pick(seed, 0);
                assert_eq!(picked.song, expected_song);
                seen_games.insert(picked.game);
            }
            assert!(seen_games.contains("exegp") && seen_games.contains("exen1b"), "expected both exegp and exen1b in {bg_name}, got {seen_games:?}");
        }
    }

    #[test]
    fn doja_practice_uses_music_library_names() {
        for (game, label) in [("exepon", "EXEPoN"), ("exelon", "EXELoN")] {
            let theme = Music::Theme { game: game.into(), song: "mld-00".into() };
            assert_eq!(name(&theme, ""), format!("{label} BGM 00"));
        }
    }

    #[test]
    #[ignore = "requires local SAITO_PON_SP and SAITO_LON_SP files"]
    fn doja_music_library() {
        use saito_audio::mfi::Game::{Pon, Lon};
        let mut games = Games::read_of(vec![]);
        let path = |key| std::path::PathBuf::from(std::env::var_os(key).unwrap());
        let pon = path("SAITO_PON_SP");
        let lon = path("SAITO_LON_SP");
        let original = std::fs::read(&pon).unwrap();
        games.load_doja(Pon, &pon).unwrap();
        games.load_doja(Lon, &lon).unwrap();
        let revision = games.music_revision;
        assert!(games.load_doja(Pon, &lon).is_err());
        assert_eq!(revision, games.music_revision);
        let entries = catalog(&games);
        assert_eq!(entries.len(), 21);
        for entry in &entries {
            let looping = entry.key != "exepon/mld-05";
            assert_eq!(entry.looping, looping);
            assert_eq!(resolve_preview(&games, &entry.key).unwrap().1, looping);
            assert_eq!(is_eligible_loop_key(&entry.key), looping);
            assert_eq!(resolve_menu_bgm(&games, &entry.key).is_some(), looping);
        }
        let keys = vec!["exepon/mld-05".into(), "exelon/mld-05".into(), "exepon/mld-10".into()];
        assert_eq!(available_favorites(&games, &keys).len(), 2);
        games.clear_doja(Pon);
        assert_eq!(available_favorites(&games, &keys), vec![("exelon".into(), "mld-05".into())]);
        assert_eq!(std::fs::read(pon).unwrap(), original);
    }

    #[test]
    fn exews_catalog_preview_and_battle_themes() {
        let mut pitch_table = [0u16; 143];
        pitch_table[0x39] = 0x076F;
        // Song 0x01 non-looping, 0x02..=0x10 looping
        let mut song_blob = vec![0x08, 0x00, 0x0C, 0x00, 0x39, 8, 0xFF, 0xFF];
        let loop_off = song_blob.len();
        song_blob.extend_from_slice(&[0x08, 0x00, 0x0C, 0x00, 0xFD, 0xF0, 0x39, 8, 0xB0, 0xF0]);
        let mut songs = vec![None; 0x11];
        songs[0x01] = Some(saito_audio::wsc::bank::WsSong {
            tracks: vec![saito_audio::wsc::bank::WsTrack { slot: 4, hw_ch: 0, offset: 0 }],
            looping: false,
        });
        for id in 0x02..=0x10 {
            songs[id] = Some(saito_audio::wsc::bank::WsSong {
                tracks: vec![saito_audio::wsc::bank::WsTrack { slot: 4, hw_ch: 0, offset: loop_off }],
                looping: true,
            });
        }
        let ws_bank = Arc::new(saito_audio::wsc::SoundBank::ExeWs(saito_audio::wsc::bank::ExeWsBank {
            pitch_table,
            waveforms: vec![[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0]],
            volume_envelopes: [0xF0; 160],
            vol_scale_table: [0xF0; 256],
            vibrato_table: [0; 256],
            sweep_table: [0; 15],
            song_blob,
            songs,
        }));

        let mut all = games(&["exe6"]);
        all.insert_extra_sound(saito_extract::EXEWS_GAME, ws_bank);

        let ws_entries: Vec<_> = catalog(&all)
            .into_iter()
            .filter(|e| e.game == saito_extract::EXEWS_GAME)
            .collect();
        assert_eq!(ws_entries.len(), 16);
        assert!(!ws_entries[0].looping);
        assert_eq!(ws_entries[0].song, "title-screen");
        assert!(ws_entries[1..].iter().all(|e| e.looping));
        let ws_battles: Vec<&str> = ws_entries.iter().filter(|e| e.is_battle_theme).map(|e| e.song.as_str()).collect();
        assert_eq!(ws_battles, vec!["boss-battle", "final-battle"]);

        assert!(matches!(resolve_preview(&all, "exews/title-screen"), Some((_, false))));
        assert!(resolve_menu_bgm(&all, "exews/title-screen").is_none());
        assert!(resolve_menu_bgm(&all, "exews/boss-battle").is_some());

        let themes = offered(&all);
        for song in ["boss-battle", "final-battle"] {
            assert!(themes.contains(&Music::Theme { game: "exews".into(), song: song.into() }));
        }
    }

    #[test]
    fn shuffle_bag_covers_every_track_per_cycle_without_back_to_back_repeats() {
        let keys: Vec<String> = ["a", "b", "c", "d", "e"]
            .iter()
            .map(|s| format!("test/{s}"))
            .collect();
        let mut bag = FavoriteShuffleBag::default();
        let mut prev: Option<usize> = None;
        for cycle in 0..4u32 {
            let mut seen = HashSet::new();
            for step in 0..keys.len() {
                let idx = bag.draw(&keys, 42 + cycle * 97, step as u32, None);
                assert!(seen.insert(idx), "cycle {cycle} step {step} repeated index {idx}");
                assert_ne!(Some(idx), prev, "cycle {cycle} step {step} repeated previous track across boundary");
                prev = Some(idx);
            }
            assert_eq!(seen.len(), keys.len());
        }

        // Switching to a smaller draw pool subset restricts draws to the subset; returning to the full
        // pool continues drawing unplayed tracks first and never repeats the immediately previous track.
        let sub = vec!["test/a".to_string(), "test/b".to_string()];
        let first_sub = bag.draw(&sub, 777, 0, None);
        let second_sub = bag.draw(&sub, 777, 1, None);
        assert_ne!(first_sub, second_sub);
        let after_return = bag.draw(&keys, 888, 0, None);
        assert_ne!(keys[after_return], sub[second_sub]);

        // Single-track pool boundary stays safe.
        let one = vec!["test/only".to_string()];
        assert_eq!(bag.draw(&one, 99, 0, None), 0);
        assert_eq!(bag.draw(&one, 99, 1, Some(0)), 0);
    }

    #[test]
    fn draw_favorites_uses_pool_subset_and_falls_back_when_empty_or_unavailable() {
        let all = games(&["exe4", "exe5", "exe6"]);
        let six = all.read("exe6").unwrap();
        let favs = vec![
            "exe4/virus-battle".to_string(),
            "exe5/boss-battle".to_string(),
            "exe6/final-battle".to_string(),
        ];

        // Empty draw pool -> all available favorites.
        assert_eq!(available_draw_favorites(&all, &favs, &[]).len(), 3);
        assert_eq!(resolve_draw_favorites(&all, &six, &favs, &[]).len(), 3);

        // Non-empty draw pool -> only favorited subset.
        let pool = vec![
            "exe6/final-battle".to_string(),
            "exe4/boss-battle".to_string(), // not favorited -> ignored
        ];
        let avail = available_draw_favorites(&all, &favs, &pool);
        assert_eq!(avail, vec![("exe6".to_string(), "final-battle".to_string())]);
        let resolved = resolve_draw_favorites(&all, &six, &favs, &pool);
        assert_eq!(resolved.len(), 1);
        assert_eq!((resolved[0].0.as_str(), resolved[0].1.as_str()), ("exe6", "final-battle"));

        // Draw pool with only unavailable/non-favorited entries -> graceful fallback to full favorites.
        let unavailable_pool = vec!["exe1/virus-battle".to_string(), "exe4/boss-battle".to_string()];
        assert_eq!(available_draw_favorites(&all, &favs, &unavailable_pool).len(), 3);
        assert_eq!(resolve_draw_favorites(&all, &six, &favs, &unavailable_pool).len(), 3);
    }
}
