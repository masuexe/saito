//! Shared Battle Chip GP (EXEGP) runtime, deck storage, audio mixer bridge, and frame blitter
//! used by the main menu demo reel, the in-window GP screen, and (later) GP replays.

use exegp_compat::{Catalog, Deck, L, R};
use saito_audio::{BattleAudio, Songs, SoundCue, SoundId, m4a};
use saito_gp_render::{AudioCue, Frame, GpAssets, HEIGHT, Lang, PixelFont, WIDTH};
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// File extension for saved EXEGP decks (compatible with `saito-gp-editor`).
pub const DECK_EXT: &str = ".gp.toml";

/// Maximum length (in Unicode scalar values) of a GP deck display name.
pub const DECK_NAME_MAX: usize = 32;

/// Loaded EXEGP ROM runtime cached inside `Shell`.
pub struct GpRuntime {
    pub path: PathBuf,
    pub rom: Vec<u8>,
    pub catalog: Catalog,
    pub assets: GpAssets,
    pub font: PixelFont,
    pub sound_bank: Option<(Arc<m4a::SoundBank>, usize)>,
}

impl GpRuntime {
    /// Load and validate an 8 MiB `A89J` or `A89E` GP ROM into a ready-to-render runtime.
    pub fn load(path: PathBuf) -> Result<Self, String> {
        let rom = crate::games::EXEGP.read_checked(&path)?;
        Self::from_rom(path, rom)
    }

    /// Construct a runtime from already-validated ROM bytes.
    pub fn from_rom(path: PathBuf, rom: Vec<u8>) -> Result<Self, String> {
        let catalog = Catalog::read(&rom).map_err(|_| "invalid EXEGP chip catalog".to_string())?;
        let assets = GpAssets::read(&rom).ok_or_else(|| "invalid EXEGP graphics bank".to_string())?;
        let sound_bank = prepare_sound_bank(&rom);
        Ok(Self {
            path,
            rom,
            catalog,
            assets,
            font: PixelFont::new(),
            sound_bank,
        })
    }

    /// Build a Slint `Image` for a chip/Navi's `16×16` ROM icon.
    pub fn icon_image(&mut self, chip_id: u8) -> Image {
        let Some(icon) = self.assets.chip_icon(chip_id) else {
            return Image::default();
        };
        rgba_to_slint_image(&icon.rgba, 16, 16)
    }

    /// Build a Slint `Image` for a chip/Navi's `64×56` ROM artwork card.
    pub fn card_image(&mut self, chip_id: u8) -> Image {
        let Some(card) = self.assets.card_art(chip_id) else {
            return Image::default();
        };
        rgba_to_slint_image(&card.rgba, card.width as u32, card.height as u32)
    }

    /// Map Saito's UI language code to `saito-gp-render`'s dialogue language.
    pub fn render_lang(ui_lang: &str) -> Lang {
        if ui_lang.starts_with("zh") {
            Lang::ZhHans
        } else {
            Lang::Native
        }
    }
}

/// Convert raw RGBA8 bytes into a Slint `Image`.
pub fn rgba_to_slint_image(rgba: &[u8], w: u32, h: u32) -> Image {
    if rgba.len() < (w as usize) * (h as usize) * 4 {
        return Image::default();
    }
    let buf = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(rgba, w, h);
    Image::from_rgba8(buf)
}

/// Blit a `240×160` `saito_gp_render::Frame` (RGBA8) into a `Stage`/`Surface` `0x00RRGGBB` buffer,
/// using nearest-neighbor upscaling when the target surface density > 1.
pub fn blit_frame_to_surface(frame: &Frame, out: &mut [u32], out_w: usize, out_h: usize) {
    if out_w == 0 || out_h == 0 || out.len() < out_w * out_h {
        return;
    }
    if out_w == WIDTH && out_h == HEIGHT {
        for (dst, px) in out[..WIDTH * HEIGHT].iter_mut().zip(frame.rgba.as_chunks::<4>().0) {
            *dst = (u32::from(px[0]) << 16) | (u32::from(px[1]) << 8) | u32::from(px[2]);
        }
        return;
    }
    for y in 0..out_h {
        let sy = (y * HEIGHT) / out_h;
        let src_row = sy * WIDTH;
        let dst_row = y * out_w;
        for x in 0..out_w {
            let sx = (x * WIDTH) / out_w;
            let si = (src_row + sx) * 4;
            out[dst_row + x] = (u32::from(frame.rgba[si]) << 16)
                | (u32::from(frame.rgba[si + 1]) << 8)
                | u32::from(frame.rgba[si + 2]);
        }
    }
}

/// Prepare the ROM's M4A sound bank for `saito_audio::BattleAudio`, remapping music player 0
/// to player 31 so `SoundCue::Music` / `SoundCue::Effect` use Saito's standard slot convention.
fn prepare_sound_bank(rom: &[u8]) -> Option<(Arc<m4a::SoundBank>, usize)> {
    const REQUIRED: &[u16] = &[
        saito_gp_render::BGM_NAVI_BATTLE,
        saito_gp_render::BGM_RIVAL_BATTLE,
        saito_gp_render::BGM_FINAL_BATTLE,
        saito_gp_render::BGM_VICTORY,
        saito_gp_render::SFX_SLOT_MISS,
        saito_gp_render::SFX_SLOT_CUTIN,
        saito_gp_render::SFX_DECK_TICK,
        saito_gp_render::SFX_HP_TICK,
        saito_gp_render::SFX_BARRIER,
        saito_gp_render::SFX_IMPACT,
        saito_gp_render::SFX_HEAVY_HIT,
        saito_gp_render::SFX_HEAL_BUFF,
        saito_gp_render::SFX_DECK_CONFIRM,
        saito_gp_render::SFX_CARD_STATIC,
        saito_gp_render::SFX_KO,
    ];
    let (mut bank, _) = m4a::rom::extract(rom).ok()?;
    if bank.players.len() != 7 || REQUIRED.iter().any(|&id| bank.song(m4a::SongId(id)).is_none()) {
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
    let count = bank.songs.len();
    Some((Arc::new(bank), count))
}

/// Lightweight per-battle audio driver feeding `saito_gp_render::AudioCue`s into `BattleAudio`
/// so samples mix cleanly through Saito's own `Shell::play_samples`.
pub struct GpBattleAudio {
    audio: BattleAudio,
    song_count: usize,
    pending: Vec<SoundCue>,
}

impl GpBattleAudio {
    pub fn new(bank: Arc<m4a::SoundBank>, song_count: usize, (music, effects): (f32, f32)) -> Self {
        let songs = Songs::numbers(song_count);
        let mut audio = BattleAudio::new(bank, songs);
        audio.set_levels(music, effects);
        Self {
            audio,
            song_count,
            pending: Vec::new(),
        }
    }

    pub fn set_levels(&mut self, music: f32, effects: f32) {
        self.audio.set_levels(music, effects);
    }

    pub fn push_cues(&mut self, cues: &[AudioCue]) {
        for &cue in cues {
            match cue {
                AudioCue::Bgm(id) if usize::from(id) < self.song_count => {
                    self.pending.push(SoundCue::Music(SoundId(id)));
                }
                AudioCue::Sfx(id) if usize::from(id) < self.song_count => {
                    self.pending.push(SoundCue::Effect(SoundId(id)));
                }
                AudioCue::Stop => {
                    self.pending.push(SoundCue::StopMusic);
                }
                _ => {}
            }
        }
    }

    pub fn tick(&mut self, out: &mut Vec<[f32; 2]>) {
        if !self.pending.is_empty() {
            self.audio.handle(&self.pending);
            self.pending.clear();
        }
        self.audio.tick(out);
    }
}

/// A saved EXEGP Program Deck stored in `<data>/builds/exegp/<name>.gp.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedDeck {
    pub name: String,
    pub path: PathBuf,
    pub deck: Deck,
    /// Exact serialized contents last read/written by Saito, used to detect external edits.
    pub source_text: String,
}

/// Directory storing player-created GP decks (`<data>/builds/exegp`).
pub fn decks_dir() -> PathBuf {
    crate::paths::builds().join("exegp")
}

/// Sanitize a deck name into a safe cross-platform filename stem capped at `max_chars`.
fn clean_deck_name_capped(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    let mut out = String::new();
    for ch in trimmed.chars() {
        if out.chars().count() >= max_chars {
            break;
        }
        if matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || ch.is_control() {
            continue;
        }
        out.push(ch);
    }
    let trimmed = out.trim().trim_matches('.');
    if trimmed.is_empty() {
        "MegaMan".chars().take(max_chars).collect()
    } else {
        trimmed.to_string()
    }
}

/// Sanitize a deck name into a safe cross-platform filename stem (`<= DECK_NAME_MAX` chars).
pub fn clean_deck_name(raw: &str) -> String {
    clean_deck_name_capped(raw, DECK_NAME_MAX)
}

/// Build the default starter MegaMan deck for new players and fallback demos.
pub fn starter_deck(catalog: &Catalog) -> Deck {
    build_deck(catalog, 200, &[(1, 1), (3, 4), (6, 23), (7, 31), (R, 4), (L, 9)])
}

/// Construct a validated deck from a Navi ID and `(slot, chip_id)` placements.
pub fn build_deck(catalog: &Catalog, navi_id: u8, chips: &[(usize, u8)]) -> Deck {
    let mut deck = Deck::default();
    if let Ok(next) = deck.replacing(catalog, 0, navi_id) {
        deck = next;
    }
    for &(slot, id) in chips {
        if let Ok(next) = deck.replacing(catalog, slot, id) {
            deck = next;
        }
    }
    deck
}

/// Whether `dir` already contains any `.gp.toml` file (even malformed or temporarily unreadable),
/// so initialization never clobbers or shadows existing player files.
fn has_any_deck_file(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|e| {
        e.path()
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(DECK_EXT))
    })
}

/// List all valid `.gp.toml` decks in `dir`, sorted by name.
pub fn list_decks_in(dir: &Path, catalog: &Catalog) -> Vec<SavedDeck> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(stem) = fname.strip_suffix(DECK_EXT) else {
            continue;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(deck) = toml::from_str::<Deck>(&text) else {
            continue;
        };
        if deck.validate(catalog).is_ok() {
            out.push(SavedDeck {
                name: stem.to_string(),
                path,
                deck,
                source_text: text,
            });
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

/// Ensure at least one starter deck exists when `dir` has no `.gp.toml` files yet,
/// never overwriting any existing file on disk.
pub fn load_or_init_decks_in(dir: &Path, catalog: &Catalog) -> Vec<SavedDeck> {
    let mut list = list_decks_in(dir, catalog);
    if list.is_empty() && !has_any_deck_file(dir) {
        let starter = starter_deck(catalog);
        let name = unique_deck_name(dir, "MegaMan");
        if let Ok(saved) = create_new_deck_in(dir, &name, starter) {
            list.push(saved);
        }
    }
    list
}

/// Pick a unique deck name in `dir` based on `base`, guaranteed to stay `<= DECK_NAME_MAX`
/// characters even when appending a numeric suffix so `clean_deck_name` never truncates it.
pub fn unique_deck_name(dir: &Path, base: &str) -> String {
    let base_clean = clean_deck_name(base);
    if !dir.join(format!("{base_clean}{DECK_EXT}")).exists() {
        return base_clean;
    }
    for n in 2..=9999u32 {
        let suffix = format!(" {n}");
        let max_prefix = DECK_NAME_MAX.saturating_sub(suffix.chars().count()).max(1);
        let prefix = clean_deck_name_capped(&base_clean, max_prefix);
        let candidate = format!("{prefix}{suffix}");
        if !dir.join(format!("{candidate}{DECK_EXT}")).exists() {
            return candidate;
        }
    }
    let suffix = "-new";
    let prefix = clean_deck_name_capped(&base_clean, DECK_NAME_MAX.saturating_sub(suffix.len()).max(1));
    format!("{prefix}{suffix}")
}

/// Create a brand-new deck file at `dir/<name>.gp.toml`, failing if a file already exists
/// (`create_new`, never clobbering an existing deck).
pub fn create_new_deck_in(dir: &Path, name: &str, deck: Deck) -> Result<SavedDeck, String> {
    let clean = clean_deck_name(name);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{clean}{DECK_EXT}"));
    let text = toml::to_string_pretty(&deck).map_err(|e| e.to_string())?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| e.to_string())?;
    file.write_all(text.as_bytes()).map_err(|e| {
        let _ = std::fs::remove_file(&path);
        e.to_string()
    })?;
    file.sync_all().map_err(|e| {
        let _ = std::fs::remove_file(&path);
        e.to_string()
    })?;
    Ok(SavedDeck {
        name: clean,
        path,
        deck,
        source_text: text,
    })
}

/// Update an existing saved deck file atomically, refusing to overwrite if another process
/// modified the file on disk since it was last read/written by Saito.
pub fn save_existing_deck(saved: &mut SavedDeck, deck: Deck) -> Result<(), String> {
    let text = toml::to_string_pretty(&deck).map_err(|e| e.to_string())?;
    let parent = saved.path.parent().ok_or_else(|| "invalid deck path".to_string())?;
    let tmp = parent.join(format!(".{}.{}.tmp", saved.name, std::process::id()));
    {
        let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        f.write_all(text.as_bytes()).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            e.to_string()
        })?;
        f.sync_all().map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            e.to_string()
        })?;
    }
    // Re-verify immediately before replacing the destination so external edits aren't clobbered.
    let on_disk = std::fs::read_to_string(&saved.path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })?;
    if on_disk != saved.source_text {
        let _ = std::fs::remove_file(&tmp);
        return Err("文件已被外部修改，请返回列表刷新后重试".into());
    }
    std::fs::rename(&tmp, &saved.path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })?;
    saved.deck = deck;
    saved.source_text = text;
    Ok(())
}

/// Rename an existing saved deck safely without clobbering another deck or discarding external edits.
pub fn rename_existing_deck(dir: &Path, cur: &SavedDeck, requested_name: &str) -> Result<SavedDeck, String> {
    let on_disk = std::fs::read_to_string(&cur.path).map_err(|e| e.to_string())?;
    if on_disk != cur.source_text {
        return Err("文件已被外部修改，请返回列表刷新后重试".into());
    }
    let final_name = unique_deck_name(dir, requested_name);
    let saved = create_new_deck_in(dir, &final_name, cur.deck)?;
    if cur.path != saved.path {
        let _ = delete_deck(&cur.path);
    }
    Ok(saved)
}

/// Delete a saved deck file.
pub fn delete_deck(path: &Path) -> Result<(), String> {
    std::fs::remove_file(path).map_err(|e| e.to_string())
}

/// Built-in opponent deck presets for quick single-player and demo battles.
pub struct PresetDeck {
    pub navi_id: u8,
    pub label_zh: &'static str,
    pub label_en: &'static str,
    pub chips: &'static [(usize, u8)],
}

/// Verified Navi IDs (`200=MegaMan, 201=Roll, 202=GutsMan, 203=ProtoMan, 207=Bass, 209=FireMan, 226=ColoredMan`).
pub const PRESET_OPPONENTS: &[PresetDeck] = &[
    PresetDeck {
        navi_id: 226,
        label_zh: "色彩人 (防护罩)",
        label_en: "ColoredMan (Barrier)",
        chips: &[(1, 1), (3, 145), (6, 19), (7, 188), (R, 16), (L, 1)],
    },
    PresetDeck {
        navi_id: 203,
        label_zh: "布鲁斯 (剑系)",
        label_en: "ProtoMan (Sword)",
        chips: &[(1, 41), (3, 42), (4, 43), (6, 146), (R, 41), (L, 19)],
    },
    PresetDeck {
        navi_id: 209,
        label_zh: "火焰人 (火属性)",
        label_en: "FireMan (Heat)",
        chips: &[(1, 31), (3, 32), (6, 134), (7, 31), (R, 32), (L, 145)],
    },
    PresetDeck {
        navi_id: 202,
        label_zh: "气力人 (重击)",
        label_en: "GutsMan (Power)",
        chips: &[(1, 52), (3, 19), (6, 53), (7, 138), (R, 52), (L, 4)],
    },
    PresetDeck {
        navi_id: 201,
        label_zh: "萝露 (回复)",
        label_en: "Roll (Recover)",
        chips: &[(1, 121), (3, 23), (6, 122), (7, 145), (R, 121), (L, 16)],
    },
    PresetDeck {
        navi_id: 207,
        label_zh: "佛鲁迪 (终极)",
        label_en: "Bass (Final)",
        chips: &[(1, 188), (3, 147), (4, 19), (6, 188), (R, 36), (L, 146)],
    },
];

/// Build the `index`-th preset opponent deck (wraps cleanly).
pub fn preset_opponent_deck(catalog: &Catalog, index: usize) -> Deck {
    let p = &PRESET_OPPONENTS[index % PRESET_OPPONENTS.len()];
    build_deck(catalog, p.navi_id, p.chips)
}

/// Build a demo match `(left, right)` pair cycling through Navis & stages for the main menu reel.
pub fn demo_match_decks(catalog: &Catalog, round: usize) -> [Deck; 2] {
    let left_presets: &[(u8, &[(usize, u8)])] = &[
        (200, &[(1, 1), (3, 4), (6, 23), (7, 31), (R, 4), (L, 9)]),
        (203, &[(1, 41), (3, 42), (6, 146), (7, 19), (R, 41), (L, 4)]),
        (209, &[(1, 31), (3, 32), (6, 134), (7, 4), (R, 32), (L, 145)]),
    ];
    let (l_navi, l_chips) = left_presets[round % left_presets.len()];
    let left = build_deck(catalog, l_navi, l_chips);
    let right = preset_opponent_deck(catalog, round);
    [left, right]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_deck_name_strips_path_separators_and_controls() {
        assert_eq!(clean_deck_name("  My/Deck:01*  "), "MyDeck01");
        assert_eq!(clean_deck_name("..."), "MegaMan");
        assert_eq!(clean_deck_name("洛克人 强攻"), "洛克人 强攻");
    }

    #[test]
    fn unique_deck_name_never_truncates_suffix_at_max_length() {
        let tmp = tempfile::tempdir().unwrap();
        let max_name: String = "A".repeat(DECK_NAME_MAX);
        std::fs::write(tmp.path().join(format!("{max_name}{DECK_EXT}")), b"occupied").unwrap();
        let next = unique_deck_name(tmp.path(), &max_name);
        assert_ne!(next, max_name);
        assert!(next.chars().count() <= DECK_NAME_MAX);
        assert_eq!(clean_deck_name(&next), next);
    }

    #[test]
    fn blit_frame_scales_1x_and_2x_accurately() {
        let mut frame = Frame::new();
        frame.rgba[0..4].copy_from_slice(&[0x12, 0x34, 0x56, 0xFF]);
        let mut out1 = vec![0u32; WIDTH * HEIGHT];
        blit_frame_to_surface(&frame, &mut out1, WIDTH, HEIGHT);
        assert_eq!(out1[0], 0x0012_3456);

        let mut out2 = vec![0u32; WIDTH * 2 * HEIGHT * 2];
        blit_frame_to_surface(&frame, &mut out2, WIDTH * 2, HEIGHT * 2);
        assert_eq!(out2[0], 0x0012_3456);
        assert_eq!(out2[1], 0x0012_3456);
        assert_eq!(out2[WIDTH * 2], 0x0012_3456);
    }

    #[test]
    #[ignore = "requires SAITO_EXEGP_ROM"]
    fn deck_store_preserves_existing_files_detects_conflicts_and_validates_presets() {
        let path = PathBuf::from(std::env::var_os("SAITO_EXEGP_ROM").unwrap());
        let rt = GpRuntime::load(path).unwrap();
        let tmp = tempfile::tempdir().unwrap();

        // P0 #1: Never overwrite an existing malformed MegaMan.gp.toml on init.
        let malformed = tmp.path().join(format!("MegaMan{DECK_EXT}"));
        std::fs::write(&malformed, b"corrupted-user-file").unwrap();
        let list_with_bad = load_or_init_decks_in(tmp.path(), &rt.catalog);
        assert!(list_with_bad.is_empty());
        assert_eq!(std::fs::read(&malformed).unwrap(), b"corrupted-user-file");
        std::fs::remove_file(&malformed).unwrap();

        // Fresh dir creates starter MegaMan deck cleanly.
        let decks = load_or_init_decks_in(tmp.path(), &rt.catalog);
        assert_eq!(decks.len(), 1);
        assert_eq!(decks[0].name, "MegaMan");

        // P1 #5: External modification triggers conflict error on both save and rename.
        let mut saved = decks[0].clone();
        std::fs::write(&saved.path, b"# external edit\n").unwrap();
        assert!(save_existing_deck(&mut saved, starter_deck(&rt.catalog)).is_err());
        assert!(rename_existing_deck(tmp.path(), &saved, "Renamed").is_err());
        assert_eq!(std::fs::read(&saved.path).unwrap(), b"# external edit\n");

        // P1 #6: Verify every preset Navi ID matches its expected catalog entry.
        let expected_names = ["色彩人", "布鲁斯", "火焰人", "气力人", "萝露", "佛鲁迪"];
        for (i, &want) in expected_names.iter().enumerate() {
            let d = preset_opponent_deck(&rt.catalog, i);
            assert!(d.validate(&rt.catalog).is_ok(), "preset {i} invalid");
            let navi = rt.catalog.get(d.slots()[0]).unwrap();
            assert_eq!(navi.display_name(), want, "preset {i} Navi mismatch");
        }
    }
}
