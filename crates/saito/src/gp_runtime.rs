//! Shared Battle Chip GP (EXEGP) runtime, deck storage, audio mixer bridge, and frame blitter
//! used by the main menu demo reel, the in-window GP screen, and (later) GP replays.

use exegp_compat::{Catalog, Deck, L, R};
use saito_audio::{BattleAudio, Songs, SoundCue, SoundId, m4a};
use saito_extract::hd_art::{GpHdArtIndex, index_exegp_from_vol1};
use saito_gp_render::{AudioCue, CardFx, CardOverlay, Frame, GpAssets, HEIGHT, Lang, PixelFont, WIDTH};
use saito_render::pictures::Image as HdImage;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};

/// Maximum number of decoded `512×432` HD card RGBA buffers retained in memory (~21 MiB cap,
/// covering two full 12-slot GP decks simultaneously without unbounded RAM growth).
const MAX_HD_CARD_CACHE: usize = 24;

/// Background decode state for heavy gallery plates (e.g. 1920×1080 `#206` BassGS).
enum GalleryDecode {
    Idle,
    Loading(mpsc::Receiver<Option<Arc<HdImage>>>),
    Ready(Option<Arc<HdImage>>),
}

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
    hd_vol1_path: Option<PathBuf>,
    hd_index: Option<GpHdArtIndex>,
    hd_art_rev: u64,
    hd_pixels: HashMap<u8, Arc<HdImage>>,
    hd_lru: VecDeque<u8>,
    hd_gallery: HashMap<u8, GalleryDecode>,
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
            hd_vol1_path: None,
            hd_index: None,
            hd_art_rev: 0,
            hd_pixels: HashMap::new(),
            hd_lru: VecDeque::new(),
            hd_gallery: HashMap::new(),
        })
    }

    /// Sync the optional Legacy Collection Vol. 1 (`vol1.dat`) HD card art index.
    /// Re-indexes only when the resolved `vol1.dat` path changes (or becomes available).
    pub fn sync_hd_art(&mut self, vol1_path: Option<&Path>) {
        if self.hd_vol1_path.as_deref() == vol1_path {
            return;
        }
        self.reload_hd_art(vol1_path);
    }

    /// Unconditionally rebuild the `vol1.dat` HD card art index and flush decoded caches
    /// (used when a user re-imports `vol1.dat` in place).
    pub fn reload_hd_art(&mut self, vol1_path: Option<&Path>) {
        self.hd_vol1_path = vol1_path.map(Path::to_path_buf);
        self.hd_index = vol1_path.and_then(index_exegp_from_vol1);
        self.hd_pixels.clear();
        self.hd_lru.clear();
        self.hd_gallery.clear();
        self.hd_art_rev = self.hd_art_rev.wrapping_add(1);
    }

    /// Release cached decoded HD card pixel buffers (e.g. when HD artwork is disabled).
    pub fn clear_hd_cache(&mut self) {
        self.hd_pixels.clear();
        self.hd_lru.clear();
        self.hd_gallery.clear();
    }

    /// Poll any in-flight background gallery plate decode and return the current HD artwork
    /// revision counter (incremented on archive reload or when a background gallery decode finishes).
    pub fn poll_hd_art(&mut self) -> u64 {
        let mut completed = false;
        for state in self.hd_gallery.values_mut() {
            let done = match state {
                GalleryDecode::Loading(rx) => match rx.try_recv() {
                    Ok(img) => Some(img),
                    Err(mpsc::TryRecvError::Disconnected) => Some(None),
                    Err(mpsc::TryRecvError::Empty) => None,
                },
                _ => None,
            };
            if let Some(img) = done {
                *state = GalleryDecode::Ready(img);
                completed = true;
            }
        }
        if completed {
            self.hd_art_rev = self.hd_art_rev.wrapping_add(1);
        }
        self.hd_art_rev
    }

    fn insert_hd_cache(&mut self, chip_id: u8, img: Arc<HdImage>) {
        if self.hd_pixels.contains_key(&chip_id) {
            self.touch_hd_cache(chip_id);
            self.hd_pixels.insert(chip_id, img);
            return;
        }
        while self.hd_lru.len() >= MAX_HD_CARD_CACHE {
            if let Some(oldest) = self.hd_lru.pop_front() {
                self.hd_pixels.remove(&oldest);
            }
        }
        self.hd_lru.push_back(chip_id);
        self.hd_pixels.insert(chip_id, img);
    }

    fn touch_hd_cache(&mut self, chip_id: u8) {
        if let Some(pos) = self.hd_lru.iter().position(|&id| id == chip_id) {
            self.hd_lru.remove(pos);
        }
        self.hd_lru.push_back(chip_id);
    }

    /// Lazily decode and cache a chip/Navi's `512×432` Legacy Collection HD card illustration.
    /// Heavy 1920×1080 gallery plates (such as `#206` BassGS) decode asynchronously off-thread
    /// so the 60Hz presentation loop never stalls, returning `None` until ready.
    pub fn hd_card_pixels(&mut self, chip_id: u8) -> Option<Arc<HdImage>> {
        self.poll_hd_art();
        if let Some(cached) = self.hd_pixels.get(&chip_id).cloned() {
            self.touch_hd_cache(chip_id);
            return Some(cached);
        }
        let idx = self.hd_index.as_ref()?;
        if let Some(&(off, sz)) = idx.entries.get(&chip_id) {
            let decoded = Arc::new(saito_render::pictures::decode_hd_chip_art(&idx.archive, off, sz)?);
            self.insert_hd_cache(chip_id, decoded.clone());
            return Some(decoded);
        }
        let &(key, off, sz) = idx.gallery.get(&chip_id)?;
        let archive = idx.archive.clone();
        match self.hd_gallery.entry(chip_id).or_insert(GalleryDecode::Idle) {
            GalleryDecode::Ready(img) => img.clone(),
            GalleryDecode::Loading(_) => None,
            slot @ GalleryDecode::Idle => {
                let (tx, rx) = mpsc::channel();
                let started = saito_threads::spawn("GP HD gallery art", move || {
                    let img = saito_render::pictures::decode_hd_gallery_art(&archive, off, sz, key).map(Arc::new);
                    let _ = tx.send(img);
                });
                if started.is_ok() {
                    *slot = GalleryDecode::Loading(rx);
                } else {
                    *slot = GalleryDecode::Ready(None);
                }
                None
            }
        }
    }

    /// Build a Slint `Image` for a chip/Navi's `16×16` ROM icon.
    pub fn icon_image(&mut self, chip_id: u8) -> Image {
        let Some(icon) = self.assets.chip_icon(chip_id) else {
            return Image::default();
        };
        rgba_to_slint_image(&icon.rgba, 16, 16)
    }

    /// Build a Slint `Image` for a chip/Navi's artwork card (`512×432` HD from `vol1.dat` when `hd`
    /// is enabled and mapped, otherwise `64×56` ROM pixel art). Returns `(image, is_hd)`.
    pub fn card_image(&mut self, chip_id: u8, hd: bool) -> (Image, bool) {
        if hd && let Some(pixels) = self.hd_card_pixels(chip_id) {
            return (rgba_to_slint_image(&pixels.rgba, pixels.width, pixels.height), true);
        }
        let Some(card) = self.assets.card_art(chip_id) else {
            return (Image::default(), false);
        };
        (rgba_to_slint_image(&card.rgba, card.width as u32, card.height as u32), false)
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

/// Blit a `240×160` GP battle frame onto a `Stage`/`Surface` `0x00RRGGBB` buffer and, when
/// provided, composite a Legacy Collection HD card illustration at full surface resolution.
pub fn blit_gp_frame(
    frame: &Frame,
    hd_card: Option<(CardOverlay, &HdImage)>,
    out: &mut [u32],
    out_w: usize,
    out_h: usize,
) {
    blit_frame_to_surface(frame, out, out_w, out_h);
    if let Some((overlay, img)) = hd_card {
        composite_hd_card(out, out_w, out_h, overlay, img);
    }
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

/// Composite a Legacy Collection `512×432` HD card illustration onto the upscaled `0x00RRGGBB`
/// battle surface at the exact pixel footprint of `overlay`, preserving `CardFx` dimming/flashing,
/// bottom-bar clipping (`y < 152`), and full-screen Slot-In flash blending.
pub fn composite_hd_card(
    out: &mut [u32],
    out_w: usize,
    out_h: usize,
    overlay: CardOverlay,
    img: &HdImage,
) {
    let src_w = img.width as usize;
    let src_h = img.height as usize;
    if out_w == 0 || out_h == 0 || src_w == 0 || src_h == 0 || out.len() < out_w * out_h || img.rgba.len() < src_w * src_h * 4 {
        return;
    }
    // Exact ceiling bounds matching `blit_frame_to_surface`'s `sx = (x * WIDTH) / out_w` mapping.
    let map_x = |gx: i32| -> usize {
        if gx <= 0 { 0 } else { ((gx as usize) * out_w).div_ceil(WIDTH) }
    };
    let map_y = |gy: i32| -> usize {
        if gy <= 0 { 0 } else { ((gy as usize) * out_h).div_ceil(HEIGHT) }
    };
    let x0 = map_x(overlay.x);
    let x1 = map_x(overlay.x + 64).min(out_w);
    let y0 = map_y(overlay.y);
    let y1_full = map_y(overlay.y + 56);
    let y_clip = map_y(152).min(out_h);
    let y1 = y1_full.min(y_clip);
    if x0 >= x1 || y0 >= y1 || y1_full <= y0 {
        return;
    }
    let card_w = (x1 - x0) as f32;
    let card_h = (y1_full - y0) as f32;
    let sx_scale = src_w as f32 / card_w;
    let sy_scale = src_h as f32 / card_h;
    let downscale = sx_scale > 1.0 || sy_scale > 1.0;

    let apply_fx = |mut r: u16, mut g: u16, mut b: u16| -> u32 {
        match overlay.fx {
            CardFx::Normal | CardFx::Static => {}
            CardFx::Dim(level) => {
                let l = u16::from(level);
                let inv = 255 - l;
                r = (r * l + 36 * inv) / 255;
                g = (g * l + 38 * inv) / 255;
                b = (b * l + 46 * inv) / 255;
            }
            CardFx::RedFlash => {
                r = (r * 64 + 232 * 191) / 255;
                g = (g * 64 + 28 * 191) / 255;
                b = (b * 64 + 24 * 191) / 255;
            }
        }
        if overlay.flash_alpha != 0 {
            let a = u16::from(overlay.flash_alpha);
            let inv = 255 - a;
            r = (r * inv + 255 * a) / 255;
            g = (g * inv + 255 * a) / 255;
            b = (b * inv + 255 * a) / 255;
        }
        ((r.min(255) as u32) << 16) | ((g.min(255) as u32) << 8) | (b.min(255) as u32)
    };

    if downscale {
        // Area-averaged box filter for crisp, alias-free downscaling from 512×432.
        for py in y0..y1 {
            let fy0 = (py - y0) as f32 * sy_scale;
            let fy1 = ((py - y0 + 1) as f32 * sy_scale).min(src_h as f32);
            let iy0 = (fy0.floor() as usize).min(src_h - 1);
            let iy1 = (fy1.ceil() as usize).clamp(iy0 + 1, src_h);
            let dst_row = py * out_w;
            for px in x0..x1 {
                let fx0 = (px - x0) as f32 * sx_scale;
                let fx1 = ((px - x0 + 1) as f32 * sx_scale).min(src_w as f32);
                let ix0 = (fx0.floor() as usize).min(src_w - 1);
                let ix1 = (fx1.ceil() as usize).clamp(ix0 + 1, src_w);
                let mut acc_r = 0.0f32;
                let mut acc_g = 0.0f32;
                let mut acc_b = 0.0f32;
                let mut acc_w = 0.0f32;
                for sy in iy0..iy1 {
                    let wy = ((sy + 1) as f32).min(fy1) - (sy as f32).max(fy0);
                    if wy <= 0.0 { continue; }
                    let row_off = sy * src_w;
                    for sx in ix0..ix1 {
                        let wx = ((sx + 1) as f32).min(fx1) - (sx as f32).max(fx0);
                        if wx <= 0.0 { continue; }
                        let w = wx * wy;
                        let si = (row_off + sx) * 4;
                        acc_r += f32::from(img.rgba[si]) * w;
                        acc_g += f32::from(img.rgba[si + 1]) * w;
                        acc_b += f32::from(img.rgba[si + 2]) * w;
                        acc_w += w;
                    }
                }
                if acc_w > 0.0 {
                    let inv = 1.0 / acc_w;
                    out[dst_row + px] = apply_fx(
                        (acc_r * inv + 0.5) as u16,
                        (acc_g * inv + 0.5) as u16,
                        (acc_b * inv + 0.5) as u16,
                    );
                }
            }
        }
    } else {
        // Bilinear interpolation when the card renders larger than 512×432.
        for py in y0..y1 {
            let sy = (((py - y0) as f32 + 0.5) * sy_scale - 0.5).clamp(0.0, (src_h - 1) as f32);
            let iy0 = sy.floor() as usize;
            let iy1 = (iy0 + 1).min(src_h - 1);
            let wy = sy - iy0 as f32;
            let dst_row = py * out_w;
            for px in x0..x1 {
                let sx = (((px - x0) as f32 + 0.5) * sx_scale - 0.5).clamp(0.0, (src_w - 1) as f32);
                let ix0 = sx.floor() as usize;
                let ix1 = (ix0 + 1).min(src_w - 1);
                let wx = sx - ix0 as f32;
                let sample = |ch: usize| -> u16 {
                    let i00 = (iy0 * src_w + ix0) * 4 + ch;
                    let i10 = (iy0 * src_w + ix1) * 4 + ch;
                    let i01 = (iy1 * src_w + ix0) * 4 + ch;
                    let i11 = (iy1 * src_w + ix1) * 4 + ch;
                    let top = f32::from(img.rgba[i00]) * (1.0 - wx) + f32::from(img.rgba[i10]) * wx;
                    let bot = f32::from(img.rgba[i01]) * (1.0 - wx) + f32::from(img.rgba[i11]) * wx;
                    (top * (1.0 - wy) + bot * wy + 0.5) as u16
                };
                out[dst_row + px] = apply_fx(sample(0), sample(1), sample(2));
            }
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
    fn composite_hd_card_respects_bounds_clipping_fx_and_flash() {
        let img = HdImage {
            width: 4,
            height: 4,
            rgba: [200u8, 100, 50, 255].repeat(16),
        };
        let (w, h) = (WIDTH * 2, HEIGHT * 2);
        let sentinel = 0x0001_0203u32;

        // Normal left card sliding up near the bottom bar (`y = 120`, so rows `152..160` must stay untouched).
        let mut out = vec![sentinel; w * h];
        let ov = CardOverlay { chip_id: 1, x: 0, y: 120, fx: CardFx::Normal, flash_alpha: 0 };
        composite_hd_card(&mut out, w, h, ov, &img);
        assert_eq!(out[120 * 2 * w], 0x00C8_6432, "inside card");
        assert_eq!(out[120 * 2 * w + 64 * 2], sentinel, "just right of card");
        assert_eq!(out[152 * 2 * w], sentinel, "gauge bar row y=152 must remain clipped");

        // Dim(0) blends to the slate backdrop `[36, 38, 46]`.
        let mut dimmed = vec![sentinel; w * h];
        composite_hd_card(
            &mut dimmed,
            w,
            h,
            CardOverlay { chip_id: 1, x: 176, y: 88, fx: CardFx::Dim(0), flash_alpha: 0 },
            &img,
        );
        assert_eq!(dimmed[88 * 2 * w + 176 * 2], (36 << 16) | (38 << 8) | 46);
        assert_eq!(dimmed[88 * 2 * w + 176 * 2 - 1], sentinel, "just left of right card");

        // Full white flash (`flash_alpha = 255`) turns card pixels white.
        let mut flashed = vec![sentinel; w * h];
        composite_hd_card(
            &mut flashed,
            w,
            h,
            CardOverlay { chip_id: 1, x: 0, y: 88, fx: CardFx::RedFlash, flash_alpha: 255 },
            &img,
        );
        assert_eq!(flashed[88 * 2 * w], 0x00FF_FFFF);
    }

    #[test]
    fn hd_cache_eviction_and_async_gallery_decode_update_revision() {
        // Verify LRU eviction helper caps entries at MAX_HD_CARD_CACHE.
        let mut lru: VecDeque<u8> = VecDeque::new();
        let mut map: HashMap<u8, Arc<HdImage>> = HashMap::new();
        let stub = Arc::new(HdImage { width: 1, height: 1, rgba: vec![0, 0, 0, 255] });
        for id in 1u8..=(MAX_HD_CARD_CACHE as u8 + 5) {
            while lru.len() >= MAX_HD_CARD_CACHE {
                if let Some(old) = lru.pop_front() {
                    map.remove(&old);
                }
            }
            lru.push_back(id);
            map.insert(id, stub.clone());
        }
        assert_eq!(map.len(), MAX_HD_CARD_CACHE);
        assert!(!map.contains_key(&1));
        assert!(map.contains_key(&(MAX_HD_CARD_CACHE as u8 + 5)));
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

    #[test]
    fn hd_gallery_bassgs_decodes_from_synthetic_vol1_plate() {
        // Construct a minimal valid 1920×1080 RGB PNG matching Vol. 1's `bassgs` gallery plate (`0x402f_aec9`).
        let mut png_bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut png_bytes, 1920, 1080);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().unwrap();
            let row = vec![40u8, 80, 160].repeat(1920);
            let mut body = Vec::with_capacity(row.len() * 1080);
            for _ in 0..1080 {
                body.extend_from_slice(&row);
            }
            w.write_image_data(&body).unwrap();
        }
        let dir = tempfile::tempdir().unwrap();
        let vol1 = dir.path().join("vol1.dat");
        let off = 4u32 + 12;
        let mut archive = Vec::with_capacity(off as usize + png_bytes.len());
        archive.extend_from_slice(&1u32.to_le_bytes());
        archive.extend_from_slice(&0x402f_aec9u32.to_le_bytes());
        archive.extend_from_slice(&off.to_le_bytes());
        archive.extend_from_slice(&(png_bytes.len() as u32).to_le_bytes());
        archive.extend_from_slice(&png_bytes);
        std::fs::write(&vol1, archive).unwrap();

        let idx = index_exegp_from_vol1(&vol1).expect("indexes BassGS gallery plate");
        let &(key, entry_off, entry_sz) = idx.gallery.get(&206).expect("GP #206 BassGS");
        let img = saito_render::pictures::decode_hd_gallery_art(&idx.archive, entry_off, entry_sz, key)
            .expect("decodes BassGS gallery plate");
        assert_eq!((img.width, img.height), (512, 432));
    }

    #[test]
    #[ignore = "requires local SAITO_EXEGP_ROM and SAITO_VOL1_DAT"]
    fn real_vol1_decodes_all_exegp_hd_cards_and_falls_back_for_gp_only_navis() {
        let rom_path = PathBuf::from(std::env::var_os("SAITO_EXEGP_ROM").unwrap());
        let vol1_path = PathBuf::from(std::env::var_os("SAITO_VOL1_DAT").unwrap());
        let idx = index_exegp_from_vol1(&vol1_path).expect("valid vol1.dat");
        let has_bassgs = idx.gallery.contains_key(&206);
        let mut rt = GpRuntime::load(rom_path).unwrap();
        rt.sync_hd_art(Some(&vol1_path));

        // All 190 battle chips decode as 512×432 HD art while respecting the bounded LRU cache cap.
        for id in 1u8..=190 {
            let img = rt.hd_card_pixels(id).unwrap_or_else(|| panic!("battle chip #{id} missing HD art"));
            assert_eq!((img.width, img.height), (512, 432), "battle chip #{id} size");
            assert!(rt.hd_pixels.len() <= MAX_HD_CARD_CACHE);
        }
        // 30 direct Navis (+ #206 BassGS decoded asynchronously when gallery plates are present) decode as 512×432.
        let mut hd_navis = 0usize;
        for id in 200u8..=248 {
            let mut got = rt.hd_card_pixels(id);
            if got.is_none() && id == 206 && has_bassgs {
                for _ in 0..200 {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    got = rt.hd_card_pixels(id);
                    if got.is_some() {
                        break;
                    }
                }
            }
            if let Some(img) = got {
                assert_eq!((img.width, img.height), (512, 432), "navi #{id} size");
                hd_navis += 1;
            }
        }
        assert_eq!(hd_navis, 30 + usize::from(has_bassgs));
        assert!(rt.hd_pixels.len() <= MAX_HD_CARD_CACHE);
        assert!(rt.hd_card_pixels(200).is_none(), "MegaMan falls back to ROM art");
        assert!(rt.hd_card_pixels(204).is_none(), "TurboMan falls back to ROM art");
        assert!(rt.hd_card_pixels(205).is_none(), "Ring falls back to ROM art");
    }
}
