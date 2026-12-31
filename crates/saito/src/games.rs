//! The games the app plays: those there is content of (`crate::contents`: each game's content directory), each
//! loaded and kept (docs/frontend.md §9).
//!
//! A game is ready in two stretches, and the loading screen's bar covers both. Everything read from disk (the
//! content, its assets extracted from its ROMs, the text's font, and the strings and lettering of the language
//! shown) is read on a thread of the game's own, a part at a time (the library's `game::Loading`), so the
//! window stays live. Then the content's runtime is loaded on the window's thread, the one that runs the
//! battles and checks the builds: that takes about a second with the window still, and can't be done
//! elsewhere (`preload::runtime`). It is done the moment the selected game's parts are in; a game loaded behind
//! the menu takes it when the player steps to it, behind the bar again.
//!
//! Another language's graphics are loaded on a thread too ([`Games::load_language`]), never where they are
//! first asked for. Why a game can't be listed or loaded goes to the log.
//!
//! A game's assets are extracted from the player's Legacy Collection as it loads (docs/app.md §17): its ROMs are
//! read out of the collection's archives into memory, and its content's recipe (`saito_extract::Recipe`) extracts
//! them there, on the game's loading thread, with the background pool's other games' for their backgrounds. Nothing
//! is kept on disk. A game whose ROMs the collection hasn't every one of (or with no collection found) can't be
//! played, and the player is told.
//!
//! The recipe loads with the game's content (its root gives it), so which ROMs a game needs is known once its content
//! is read: as the app starts (and as a game's newer content arrives), each game's content is read on a thread of its
//! own ([`State::Reading`]), and the Legacy Collection is looked in once every game's is ([`State::AwaitingRoms`]
//! until then: it may yet be played). What was read is kept for the game's first load, which goes on from it.

use saito_extract::{Install, Recipe, RomSource};
use saito_battle::Content;
use saito_battle::content::strings::Strings;
use saito_content::locale;
use saito_frontend::game::{self, ContentLoaded, Graphics, Loaded};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

/// Where a game is.
pub enum State {
    /// Its content is being downloaded (the store has none of it yet: `crate::contents`): how far, 0 to 1.
    Downloading(f32),
    /// There is no content of it: its download failed (why is in the log), or none is published for the app's line
    /// yet (`unpublished`).
    NoContent { unpublished: bool },
    /// Its content is being read (defined, on a thread of its own), with the recipe that states its ROMs.
    Reading,
    /// Its content is read, and its ROMs are looked for once every game's content is (each recipe states them): it may
    /// yet be played, as one being read may.
    AwaitingRoms,
    /// Its ROMs aren't found: no Legacy Collection is, or the one found hasn't every ROM its recipe declares (or its
    /// content has no recipe that reads: why is in the log).
    NoRoms,
    NotLoaded,
    /// Its parts are being read: how far the whole of its loading is, 0 to 1.
    Loading(f32),
    Ready(Rc<Ready>),
    /// It couldn't be loaded (why is in the log).
    Failed,
}

/// The game the app opens on the first time, when it can be played.
const FIRST_GAME: &str = "exe6";

/// How much of the bar the parts read on the game's thread are; the rest is the runtime's.
const READ: f32 = 0.8;

/// What a loading game tells the window's thread: how far it is, then the game with its graphics in the
/// language asked for where that isn't the content's own (or why there is no game).
pub enum Step {
    Progress(f32),
    Done(Result<Box<(Loaded, Option<(String, Graphics)>)>, String>),
}

/// A game, loaded: its content, sound and font, and its graphics by language.
pub struct Ready {
    pub loaded: Loaded,
    // Derived from the immutable banks in this load, independent of language.
    tracks: std::cell::OnceCell<Vec<saito_frontend::game::CatalogTrack>>,
    graphics: std::cell::RefCell<HashMap<String, Graphics>>,
    /// The window's thread has the content's runtime: battles are made and builds checked without a wait.
    runtime: std::cell::Cell<bool>,
}

impl Ready {
    pub fn catalog_tracks(&self) -> &[saito_frontend::game::CatalogTrack] {
        self.tracks.get_or_init(|| self.loaded.catalog_tracks())
    }

    pub fn content(&self) -> &Arc<Content> {
        &self.loaded.game.content
    }

    /// The game's graphics in `lang` (their lettering and the content's strings in it), if they are
    /// loaded; else the content's own. Nothing is read here: [`Games::load_language`] loads a language.
    pub fn graphics(&self, lang: &str) -> Graphics {
        self.graphics.borrow().get(lang).cloned().unwrap_or_else(|| self.loaded.graphics.clone())
    }

    /// Whether `lang`'s graphics need no loading: they are loaded, or the content has none in it.
    pub fn has_language(&self, lang: &str) -> bool {
        lang == locale::OWN || self.graphics.borrow().contains_key(lang) || !locale::languages(&self.loaded.game.dir).iter().any(|l| l == lang)
    }
}

pub struct Entry {
    /// The game's id (`exe6`).
    pub id: String,
    pub state: State,
    /// The content directory it is played from (`crate::contents::dir`).
    pub content: PathBuf,
    /// Its content's recipe, which states its ROMs and extracts them; none where its content has none that reads (or
    /// isn't read yet).
    recipe: Option<Arc<Recipe>>,
    /// Its content as it was read to learn its recipe ([`State::Reading`]), kept for its first load to go on from.
    read: Option<Box<ContentLoaded>>,
    /// Set when a reload was requested while this entry was in `State::Loading(_)`:
    /// its in-flight completion is discarded and replaced with a fresh `State::NotLoaded`.
    reload_pending: bool,
}

/// What the player is to be told of the games, once (each is given by [`Games::take_notice`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// The game couldn't be loaded: its content, or its assets extracted from its ROMs.
    LoadFailed(String),
    /// No Legacy Collection is found to read the games' ROMs from.
    NoSource,
    /// The Legacy Collection found lacks some of a game's ROMs (its files are incomplete): the game's id.
    Incomplete(String),
    /// The game's content couldn't be downloaded (the store has none of it).
    DownloadFailed(String),
}

/// The games' content being downloaded (`crate::contents`), shared with the future that downloads it on the
/// window's loop: the catalog of games, read first (once a run), then the games to fetch, in turn, the one shown
/// first; how far the one being fetched is; and what came of each since [`Games::poll_downloads`] last looked.
#[derive(Default)]
struct Downloads {
    /// The catalog is being read; what came of it, once it has been.
    reading_catalog: bool,
    catalog: Option<Result<Vec<String>, String>>,
    /// Each game that has content is checked for a newer revision too (Settings' "Check for updates").
    newer: bool,
    queue: std::collections::VecDeque<String>,
    progress: Option<(String, f32)>,
    done: Vec<(String, Result<crate::contents::Newest, String>)>,
    /// The future is running.
    running: bool,
}

impl Downloads {
    fn enqueue(&mut self, game: &str) {
        if !self.queue.iter().any(|g| g == game) {
            self.queue.push_back(game.to_string());
        }
    }
}

/// Top-level switcher category for games and upcoming modes (1A / 2A / 3A).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GameCategory {
    /// Mainline numbered series (EXE1–EXE6).
    Mainline = 0,
    /// Spin-off titles (EXE4.5, EXEGP, OSS, PoN, LoN, etc.).
    Spinoff = 1,
    /// Minigames & arcade modes (official Star Catcher, SSR2, implanted minigames).
    Minigame = 2,
}

impl GameCategory {
    pub const ALL: [Self; 3] = [Self::Mainline, Self::Spinoff, Self::Minigame];

    pub const fn as_index(self) -> usize {
        self as usize
    }

    pub const fn from_index(index: i32) -> Self {
        match index.rem_euclid(3) {
            1 => Self::Spinoff,
            2 => Self::Minigame,
            _ => Self::Mainline,
        }
    }
}

/// Classify a game or section id into its switcher category without hardcoding literal game IDs.
pub fn category_of(game: &str) -> GameCategory {
    if game == exe1_compat::ROOT
        || game == exe2_compat::ROOT
        || game == exe3_compat::ROOT
        || game == exe4_compat::ROOT
        || game == exe5_compat::ROOT
        || game == exe6_compat::ROOT
    {
        GameCategory::Mainline
    } else if game.starts_with("mg-") || game.starts_with("minigame:") {
        GameCategory::Minigame
    } else {
        GameCategory::Spinoff
    }
}

/// Display order shared by the practice pickers and the music library.
/// Full target series order: EXE1, EXE2, EXE3, EXE4, EXE4.5, EXE5, EXE6, OSS, GP, N1B, EXETM, WS
/// (followed by future titles: PoN, LoN, SF1, SF2, SF3).
pub(crate) fn media_order(game: &str) -> usize {
    const GAMES: &[&str] = &[
        exe1_compat::ROOT,
        exe2_compat::ROOT,
        exe3_compat::ROOT,
        exe4_compat::ROOT,
        EXE45.game,
        exe5_compat::ROOT,
        exe6_compat::ROOT,
        oss_compat::ROOT,
        EXEGP.game,
        EXEN1B.game,
        EXETM.game,
        EXEWS.game,
        "exepon",
        "exelon",
    ];
    GAMES.iter().position(|&id| id == game).unwrap_or(GAMES.len())
}

/// Background preloading order by competitive PvP popularity:
/// EXE6, EXE5, EXE4, EXE3, EXE2, EXE1, OSS, EXE4.5, EXEGP (followed by any other titles in `media_order`).
pub(crate) fn preload_order(game: &str) -> usize {
    const GAMES: &[&str] = &[
        exe6_compat::ROOT,
        exe5_compat::ROOT,
        exe4_compat::ROOT,
        exe3_compat::ROOT,
        exe2_compat::ROOT,
        exe1_compat::ROOT,
        oss_compat::ROOT,
        EXE45.game,
        EXEGP.game,
    ];
    GAMES.iter().position(|&id| id == game).unwrap_or(GAMES.len())
}

/// Sort candidate playable game IDs for background preloading:
/// recently played games first (in recency order), then by PvP popularity ([`preload_order`]),
/// falling back to [`media_order`] for unlisted titles.
pub(crate) fn sort_for_preload(ids: &mut [String], recent: &[String]) {
    ids.sort_by_key(|id| {
        let recent_rank = recent.iter().position(|r| r == id).unwrap_or(recent.len());
        (recent_rank, preload_order(id), media_order(id))
    });
}

/// Optional WonderSwan Color ROM descriptor (audio-only: EXEN1B or EXEWS).
#[derive(Clone, Copy)]
pub(crate) struct ExtraWsc {
    pub game: &'static str,
    pub env: &'static str,
    pub label: &'static str,
    pub rom_size: usize,
    pub expected_err: &'static str,
    pub extract: fn(&[u8]) -> Result<saito_audio::wsc::SoundBank, saito_audio::wsc::rom::ExtractError>,
}

pub(crate) const EXEN1B: ExtraWsc = ExtraWsc {
    game: saito_extract::EXEN1B_GAME,
    env: "SAITO_EXEN1B_ROM",
    label: "EXEN1B (.wsc)",
    rom_size: saito_audio::wsc::rom::N1_ROM_SIZE,
    expected_err: "expected an original Rockman EXE N1 Battle (.wsc) image",
    extract: saito_extract::extract_wsc_bgm_bank,
};

pub(crate) const EXEWS: ExtraWsc = ExtraWsc {
    game: saito_extract::EXEWS_GAME,
    env: "SAITO_EXEWS_ROM",
    label: "EXEWS (.wsc)",
    rom_size: saito_audio::wsc::rom::WS_ROM_SIZE,
    expected_err: "expected an original Rockman EXE WS (.wsc) image",
    extract: saito_extract::extract_exews_bgm_bank,
};

impl ExtraWsc {
    pub(crate) fn read_and_extract(self, path: &Path) -> Result<saito_audio::wsc::SoundBank, String> {
        let len = saito_files::metadata(path).map_err(|e| e.to_string())?.len();
        if len != self.rom_size as u64 {
            return Err(self.expected_err.into());
        }
        let bytes = saito_files::read(path).map_err(|e| e.to_string())?;
        (self.extract)(&bytes).map_err(|e| e.to_string())
    }

    fn configured(self, saved: Option<&Path>) -> Option<PathBuf> {
        let path = saved.map(Path::to_owned).or_else(|| std::env::var_os(self.env).map(PathBuf::from))?;
        self.read_and_extract(&path).ok().map(|_| path)
    }

    fn keep(self, path: &Path, dir: &Path) -> Result<PathBuf, String> {
        let bytes = saito_files::read(path).map_err(|e| e.to_string())?;
        saito_files::create_dir_all(dir).map_err(|e| e.to_string())?;
        let stowed = saito_files::stowed(dir);
        let mut n = 0;
        loop {
            let name = if n == 0 { self.game.to_owned() } else { format!("{}-{n}", self.game) };
            let dest = dir.join(format!("{name}.wsc"));
            if stowed.contains(&dest) || saito_files::exists(&dest) {
                if saito_files::read(&dest).ok().as_deref() == Some(bytes.as_slice()) {
                    return Ok(dest);
                }
                n += 1;
                continue;
            }
            #[cfg(target_arch = "wasm32")]
            saito_files::stow(&dest, bytes).map_err(|e| e.to_string())?;
            #[cfg(not(target_arch = "wasm32"))]
            {
                use std::io::Write;
                let mut file = saito_files::OpenOptions::new().write(true).create_new(true).open(&dest).map_err(|e| e.to_string())?;
                if let Err(why) = file.write_all(&bytes).and_then(|()| file.sync_all()) {
                    drop(file);
                    let _ = saito_files::remove_file(&dest);
                    return Err(why.to_string());
                }
            }
            return Ok(dest);
        }
    }
}

/// Optional GameCube *Rockman EXE Transmission* image descriptor (audio-only, on-demand reads).
#[derive(Clone, Copy)]
pub(crate) struct ExtraGcn {
    pub game: &'static str,
    pub env: &'static str,
    pub label: &'static str,
}

pub(crate) const EXETM: ExtraGcn = ExtraGcn {
    game: saito_extract::EXETM_GAME,
    env: "SAITO_EXETM_ROM",
    label: "EXETM (.rvz / .iso)",
};

/// Directory inside the active data folder storing Saito-extracted `.gcnbgm` audio packs
/// (kept separate from `.stowed/roms/` so Canary's Stable ROM sync never overwrites it).
pub(crate) fn exetm_packs_dir() -> PathBuf {
    crate::paths::data().join(saito_files::STOWED).join("exetm")
}

/// Resolve a saved `exetm_rom` path (relative managed pack paths are anchored at `crate::paths::data()`
/// so moving the data folder preserves managed packs automatically).
pub(crate) fn resolve_exetm_path(path: &Path) -> PathBuf {
    if path.is_relative() {
        crate::paths::data().join(path)
    } else {
        path.to_owned()
    }
}

/// Whether `(path, managed)` is a Saito-owned `.gcnbgm` pack safe to delete on clear/replace.
/// Never deletes a user-selected file unless Saito explicitly recorded `managed = true` on import.
pub(crate) fn is_owned_exetm_pack(path: &Path, managed: bool) -> bool {
    if !managed {
        return false;
    }
    let resolved = resolve_exetm_path(path);
    resolved.parent() == Some(exetm_packs_dir().as_path())
        && resolved.extension().is_some_and(|e| e.eq_ignore_ascii_case("gcnbgm"))
}

/// Result of importing an EXETM disc image or audio pack.
pub(crate) struct ExetmImport {
    /// Path to persist in `settings.exetm_rom` (relative `.stowed/exetm/<file>` when managed;
    /// original absolute path when linked in place on desktop).
    pub stored_path: PathBuf,
    /// True only when Saito created a new managed `.gcnbgm` pack inside [`exetm_packs_dir()`].
    pub managed: bool,
    pub bank: saito_audio::gcn::SoundBank,
}

impl ExtraGcn {
    pub(crate) fn open_bank(self, path: &Path) -> Result<saito_audio::gcn::SoundBank, String> {
        let resolved = resolve_exetm_path(path);
        saito_extract::open_gcn_bgm_bank(&resolved).map_err(|e| e.to_string())
    }

    fn configured(self, saved: Option<&Path>) -> Option<PathBuf> {
        let path = saved
            .map(resolve_exetm_path)
            .or_else(|| std::env::var_os(self.env).map(PathBuf::from))?;
        saito_files::is_file(&path).then_some(path)
    }

    /// Open `path` directly on desktop when random-accessible (`.rvz`/`.iso`/`.gcm`/`.gcnbgm`/Stored `.zip`),
    /// copying zero bytes. For Deflate-compressed `.zip` archives or sandboxed mobile/WASM pickers
    /// (`!FOLDERS_READ_AGAIN`), extract only the audio tracks into a compact `.gcnbgm` pack inside `dir`.
    pub(crate) fn open_or_pack(self, path: &Path, dir: &Path) -> Result<ExetmImport, String> {
        use saito_audio::gcn::{OpenError, disc::Disc, pack};
        use std::io::Read;

        let make_stored = |dest: &Path| -> PathBuf {
            if let Ok(rel) = dest.strip_prefix(crate::paths::data()) {
                rel.to_path_buf()
            } else {
                dest.to_path_buf()
            }
        };

        match saito_extract::open_gcn_bgm_bank(path) {
            Ok(bank) => {
                if saito_dialogs::FOLDERS_READ_AGAIN {
                    return Ok(ExetmImport {
                        stored_path: path.to_owned(),
                        managed: false,
                        bank,
                    });
                }
                // Mobile / web sandbox: if already a compact pack, stow it; otherwise extract audio-only pack.
                let mut magic = [0u8; 8];
                let is_pack = saito_files::File::open(path)
                    .and_then(|mut f| f.read_exact(&mut magic))
                    .is_ok()
                    && &magic == pack::PACK_MAGIC;
                if is_pack {
                    let bytes = saito_files::read(path).map_err(|e| e.to_string())?;
                    let dest = self.write_pack_bytes(dir, &bytes)?;
                    let bank = saito_extract::open_gcn_bgm_bank(&dest).map_err(|e| e.to_string())?;
                    return Ok(ExetmImport {
                        stored_path: make_stored(&dest),
                        managed: true,
                        bank,
                    });
                }
                let file = saito_files::File::open(path).map_err(|e| e.to_string())?;
                let mut disc = Disc::open(Box::new(file)).map_err(|e| e.to_string())?;
                let dest = self.write_pack_from_disc(dir, &mut disc)?;
                let bank = saito_extract::open_gcn_bgm_bank(&dest).map_err(|e| e.to_string())?;
                Ok(ExetmImport {
                    stored_path: make_stored(&dest),
                    managed: true,
                    bank,
                })
            }
            Err(OpenError::UnsupportedCompression(_)) if Self::is_zip(path) => {
                let dest = self.extract_deflate_zip_to_pack(path, dir)?;
                let bank = saito_extract::open_gcn_bgm_bank(&dest).map_err(|e| e.to_string())?;
                Ok(ExetmImport {
                    stored_path: make_stored(&dest),
                    managed: true,
                    bank,
                })
            }
            Err(e) => Err(e.to_string()),
        }
    }

    fn is_zip(path: &Path) -> bool {
        use std::io::Read;
        let mut magic = [0u8; 4];
        saito_files::File::open(path)
            .and_then(|mut f| f.read_exact(&mut magic))
            .is_ok()
            && &magic == b"PK\x03\x04"
    }

    fn next_pack_path(self, dir: &Path) -> PathBuf {
        let stowed = saito_files::stowed(dir);
        let mut n = 0usize;
        loop {
            let name = if n == 0 { self.game.to_owned() } else { format!("{}-{n}", self.game) };
            let dest = dir.join(format!("{name}.gcnbgm"));
            if !stowed.contains(&dest) && !saito_files::exists(&dest) {
                return dest;
            }
            n += 1;
        }
    }

    fn write_pack_bytes(self, dir: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
        saito_files::create_dir_all(dir).map_err(|e| e.to_string())?;
        let dest = self.next_pack_path(dir);
        #[cfg(target_arch = "wasm32")]
        saito_files::stow_sync(&dest, bytes.to_vec()).map_err(|e| e.to_string())?;
        #[cfg(not(target_arch = "wasm32"))]
        {
            use std::io::Write;
            let mut file = saito_files::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&dest)
                .map_err(|e| e.to_string())?;
            if let Err(why) = file.write_all(bytes).and_then(|()| file.sync_all()) {
                drop(file);
                let _ = saito_files::remove_file(&dest);
                return Err(why.to_string());
            }
        }
        Ok(dest)
    }

    fn write_pack_from_disc(self, dir: &Path, disc: &mut saito_audio::gcn::disc::Disc) -> Result<PathBuf, String> {
        saito_files::create_dir_all(dir).map_err(|e| e.to_string())?;
        let dest = self.next_pack_path(dir);
        #[cfg(target_arch = "wasm32")]
        {
            let mut buf = std::io::Cursor::new(Vec::new());
            saito_audio::gcn::pack::write_pack(disc, &mut buf).map_err(|e| e.to_string())?;
            saito_files::stow_sync(&dest, buf.into_inner()).map_err(|e| e.to_string())?;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut file = saito_files::OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(&dest)
                .map_err(|e| e.to_string())?;
            if let Err(why) = saito_audio::gcn::pack::write_pack(disc, &mut file)
                .map_err(|e| e.to_string())
                .and_then(|()| file.sync_all().map_err(|e| e.to_string()))
            {
                drop(file);
                let _ = saito_files::remove_file(&dest);
                return Err(why);
            }
        }
        Ok(dest)
    }

    fn extract_deflate_zip_to_pack(self, path: &Path, dir: &Path) -> Result<PathBuf, String> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (path, dir);
            return Err("compressed .zip GameCube images are too large to unpack in the browser; please extract the .rvz or .gcnbgm file first".into());
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            saito_files::create_dir_all(dir).map_err(|e| e.to_string())?;
            let zip_file = saito_files::File::open(path).map_err(|e| e.to_string())?;
            struct RemoveOnDrop(PathBuf);
            impl Drop for RemoveOnDrop {
                fn drop(&mut self) {
                    let _ = saito_files::remove_file(&self.0);
                }
            }
            let pid = std::process::id();
            let mut n = 0u64;
            let (tmp_path, scratch) = loop {
                let candidate = dir.join(format!(".{}-{pid}-{n}.tmp", self.game));
                match saito_files::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .create_new(true)
                    .open(&candidate)
                {
                    Ok(file) => break (candidate, file),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                        n = n.wrapping_add(1);
                    }
                    Err(e) => return Err(e.to_string()),
                }
            };
            // Only register cleanup after exclusive creation succeeds so we never remove an unrelated file.
            let _cleanup = RemoveOnDrop(tmp_path);
            let mut disc = saito_audio::gcn::disc::Disc::open_zip_via_scratch(Box::new(zip_file), scratch)
                .map_err(|e| e.to_string())?;
            self.write_pack_from_disc(dir, &mut disc)
        }
    }
}

/// The two optional JP images have distinct file pickers and fallback paths.
#[derive(Clone, Copy)]
pub(crate) struct ExtraGba {
    pub game: &'static str,
    // Stable settings key, including when the selected cartridge is A89E.
    pub code: &'static str,
    pub env: &'static str,
    pub label: &'static str,
    images: &'static [(&'static str, &'static str)],
}

pub(crate) const EXE45: ExtraGba = ExtraGba {
    game: "exe45", code: "BR4J", env: "SAITO_EXE45_ROM", label: "EXE4.5 (BR4J)",
    images: &[("BR4J", "588a77da006fb0dca0c8addbcc316d7bd4b1c3a42db24750bcfe17b170ac5ef8")],
};
pub(crate) const EXEGP: ExtraGba = ExtraGba {
    game: "exegp", code: "A89J", env: "SAITO_EXEGP_ROM", label: "EXEGP / BCC (A89J, A89E)",
    images: &[
        ("A89J", "6c3ac853d06b0fa70d9ac5a0705841ddb4f0e06cd246894e60bcb1cf824ef025"),
        ("A89E", "e38da6e5dcdaf565ec1969ef6cbd95c4a307d87d3c853e23926ff2ce4497feb4"),
    ],
};

impl ExtraGba {
    fn codes(self) -> Vec<&'static str> {
        self.images.iter().map(|&(code, _)| code).collect()
    }

    fn validate(self, path: &Path) -> Result<(), String> {
        self.read_checked(path).map(drop)
    }

    pub(crate) fn read_checked(self, path: &Path) -> Result<Vec<u8>, String> {
        use sha2::{Digest, Sha256};
        if saito_files::metadata(path).map_err(|e| e.to_string())?.len() != 8 * 1024 * 1024 {
            return Err(format!("expected an original {} image", self.label));
        }
        let bytes = saito_files::read(path).map_err(|e| e.to_string())?;
        let digest = format!("{:x}", Sha256::digest(&bytes));
        if !self.images.iter().any(|&(code, hash)| bytes.get(0xac..0xb0) == Some(code.as_bytes()) && digest == hash) {
            return Err(format!("expected an original {} image", self.label));
        }
        Ok(bytes)
    }

    fn configured(self, saved: Option<&Path>) -> Option<PathBuf> {
        let path = saved.map(Path::to_owned).or_else(|| std::env::var_os(self.env).map(PathBuf::from))?;
        self.validate(&path).ok().map(|()| path)
    }

    // A sandboxed picker's temporary path won't be readable at next launch.
    // Reuse only an identical private copy. Clearing a selection never deletes a file.
    pub(crate) fn keep(self, path: &Path, dir: &Path) -> Result<PathBuf, String> {
        let bytes = self.read_checked(path)?;
        saito_files::create_dir_all(dir).map_err(|e| e.to_string())?;
        let stowed = saito_files::stowed(dir);
        // Only publish a complete copy to settings. Skip occupied names, including interrupted
        // writes and files that the web page has listed but hasn't read into memory.
        let mut n = 0;
        loop {
            let name = if n == 0 { self.game.to_owned() } else { format!("{}-{n}", self.game) };
            let dest = dir.join(format!("{name}.gba"));
            if stowed.contains(&dest) || saito_files::exists(&dest) {
                if self.read_checked(&dest).is_ok_and(|stored| stored == bytes) {
                    return Ok(dest);
                }
                n += 1;
                continue;
            }
            #[cfg(target_arch = "wasm32")]
            saito_files::stow(&dest, bytes).map_err(|e| e.to_string())?;
            #[cfg(not(target_arch = "wasm32"))]
            {
                use std::io::Write;
                let mut file = saito_files::OpenOptions::new().write(true).create_new(true).open(&dest).map_err(|e| e.to_string())?;
                if let Err(why) = file.write_all(&bytes).and_then(|()| file.sync_all()) {
                    drop(file);
                    let _ = saito_files::remove_file(&dest);
                    return Err(why.to_string());
                }
            }
            return Ok(dest);
        }
    }
}

// Desktop development can run without a file picker. Only look for the
// known ScratchPad locations, never walk a ROM directory or load saves.
fn doja_env(game: doja_compat::Game, var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<(PathBuf, &'static str)> {
    let (key, relative) = match game {
        doja_compat::Game::Pon => ("SAITO_PON_SP", "PoN/sp/PoN.sp"),
        doja_compat::Game::Lon => ("SAITO_LON_SP", "LoN/sp/LoN.sp"),
    };
    if let Some(path) = var(key).filter(|p| !p.is_empty()) {
        return Some((path.into(), key));
    }
    for root in ["SAITO_JAR_ROMS", "SAITO_ROMS"] {
        if let Some(paths) = var(root) {
            for dir in std::env::split_paths(&paths).filter(|p| !p.as_os_str().is_empty()) {
                let path = dir.join(relative);
                if path.is_file() {
                    return Some((path, root));
                }
            }
        }
    }
    None
}

/// The games there are, and how far each is loaded.
pub struct Games {
    pub list: Vec<Entry>,
    /// What the player hasn't been told yet.
    notices: Vec<Notice>,
    /// Where the games' ROMs are read from, once found or chosen: the Legacy Collection (or `$SAITO_ROMS`'s, in
    /// development).
    source: Option<RomSource>,
    /// The games whose ROMs the source last found or chosen lacks some of.
    incomplete: Vec<String>,
    /// The folders the settings name the Legacy Collection in, looked in again when a game's first content arrives
    /// with no ROMs found for it yet.
    chosen: Vec<PathBuf>,
    extra_gba: BTreeMap<&'static str, PathBuf>,
    exen1b: Option<PathBuf>,
    exews: Option<PathBuf>,
    exetm: Option<PathBuf>,
    /// The games whose newer content arrived while they were loaded or loading: each is played from it once
    /// [`Games::apply_arrived`] says (at the main menu).
    arrived: Vec<String>,
    /// The games' content being downloaded, and whether the catalog was asked for this run, and couldn't be read.
    downloads: Rc<std::cell::RefCell<Downloads>>,
    catalog_asked: bool,
    catalog_failed: bool,
    /// Content of a game other than the one it plays (a replay's, made on another revision), loaded to play: each
    /// by its content directory, the last few asked for ([`Games::want_other`]).
    others: Vec<Entry>,
    /// Environment defaults are never written to the player's settings.
    doja_defaults: HashMap<&'static str, (PathBuf, &'static str)>,
    /// Local ScratchPads shared by the menu preview and DoJa battles.
    #[cfg(pon)]
    pub(crate) doja: HashMap<String, Arc<[u8]>>,
    /// Optional audio-only sound banks extracted for non-playable titles
    /// (GBA `exe1`/`exe2`/`exe45`/`exegp`, WSC `exen1b`/`exews`, or GameCube `exetm`), used by the Music Library (`S-135`).
    extra_sound: HashMap<String, saito_audio::AudioBank>,
    /// The `(RomSource, exen1b, exews, exetm)` tuple for which optional extra sound loading was already kicked off.
    extra_sound_source: Option<(Option<RomSource>, Option<PathBuf>, Option<PathBuf>, Option<PathBuf>)>,
    extra_sound_pending: usize,
    /// In-flight off-thread Luau runtime preparations, keyed by game id to the target `Arc<Content>` pointer.
    runtime_loading: HashMap<String, usize>,
    /// Total in-flight runtime preparation workers (including superseded ones still exiting).
    runtime_loading_count: usize,
    /// Changes when another game's music becomes available, even during a practice battle.
    pub music_revision: u64,
}

/// Where a browser or a phone keeps its copies of the Legacy Collection's ROMs ([`Games::keep_copies`]), and any device
/// those another sent it (`crate::nearby`): stowed in the data folder, not read as the page starts.
pub(crate) fn copies() -> PathBuf {
    crate::paths::data().join(saito_files::STOWED).join("roms")
}

/// How many other contents are kept loaded: a replay's and the next one's.
const OTHERS: usize = 2;

impl Games {
    /// The content's games, each played if its ROMs are found: in the Legacy Collection, in the folders `chosen`
    /// (the settings') or where Steam has it; in development, `$SAITO_ROMS`'s. With `own_data` (not the screenshot
    /// pass's, which leaves the player's data folder as it is), the packs folder of the app before it read its ROMs
    /// at each start is deleted, once.
    pub fn find(
        chosen: &[PathBuf],
        images: &BTreeMap<String, PathBuf>,
        exen1b: Option<&Path>,
        exews: Option<&Path>,
        exetm: Option<&Path>,
        own_data: bool,
    ) -> Games {
        if own_data {
            remove_packs();
        }
        let mut games = Games { chosen: chosen.to_vec(), ..Games::read_of(Vec::new()) };
        games.configure_extra_gba(images);
        games.configure_exen1b(exen1b);
        games.configure_exews(exews);
        games.configure_exetm(exetm);
        let ids = match crate::contents::games() {
            Ok(ids) => ids,
            Err(why) => {
                crate::errors::log("listing the games", &why);
                return games;
            }
        };
        for id in ids {
            // (A game the store has no content of yet: it is downloaded, `Games::download`.)
            let Some(content) = crate::contents::dir(&id) else {
                games.list.push(Entry { id, state: State::Downloading(0.0), content: PathBuf::new(), recipe: None, read: None, reload_pending: false });
                continue;
            };
            spawn_read(&id, &content, false);
            games.list.push(Entry { id, state: State::Reading, content, recipe: None, read: None, reload_pending: false });
        }
        games.seek_source();
        games
    }

    /// Game `id`'s content in directory `dir` was read ([`spawn_read`]): its recipe states its ROMs, which are looked
    /// for once every game's content is read; what was read is kept for its first load. One that doesn't read can't
    /// be played. (A read of content the game no longer plays from is let go.)
    fn content_read(&mut self, id: &str, dir: &Path, read: Result<Box<ContentLoaded>, String>) {
        let Some(at) = self.list.iter().position(|e| e.id == id && e.content == dir && matches!(e.state, State::Reading)) else { return };
        match read {
            Ok(read) => {
                self.list[at].recipe = self.recipe_of(id, &read);
                self.list[at].read = Some(read);
                self.list[at].state = State::AwaitingRoms;
            }
            Err(why) => {
                crate::errors::log(&format!("loading {id}"), &why);
                self.list[at].state = State::Failed;
                self.notices.push(Notice::LoadFailed(id.to_string()));
            }
        }
        self.seek_source();
    }

    /// Look for the games' ROMs where a game's aren't found yet: `$SAITO_ROMS`'s (development), else the Legacy
    /// Collection in the folder chosen, else through Steam. Each game it has every ROM of can be played; none found is
    /// told the player.
    fn seek_source(&mut self) {
        // (Once every game's content is read: each states its ROMs.)
        if self.wanted().is_empty() || self.list.iter().any(|e| matches!(e.state, State::Reading)) {
            return;
        }
        if self.source.is_none() {
            match self.look() {
                Some(source) => {
                    self.found(source);
                }
                None if !saito_dialogs::FOLDERS_READ_AGAIN => crate::errors::log("finding the Legacy Collection", &"no folder chosen, and no ROMs kept of one"),
                None => crate::errors::log("finding the Legacy Collection", &"not found through Steam, nor in the folder chosen"),
            }
            if self.source.is_none() {
                self.load_extra_sound();
            }
        } else {
            self.check_roms();
        }
        // (Those whose ROMs weren't found can't be played until they are.)
        for entry in &mut self.list {
            if matches!(entry.state, State::AwaitingRoms) {
                entry.state = State::NoRoms;
            }
        }
        // (A collection found that lacks a game's ROMs was said as it was found: `Games::found`.)
        if !self.wanted().is_empty() && self.source.is_none() && self.incomplete.is_empty() && !self.notices.contains(&Notice::NoSource) {
            self.notices.push(Notice::NoSource);
        }
    }

    /// Where the ROMs are: `$SAITO_ROMS`'s (development); in a browser and on a phone, the copies kept of the
    /// collection chosen before ([`Games::keep_copies`]) or sent by another device (`crate::nearby`); else the Legacy
    /// Collection in the folder chosen, else through Steam, else the copies another device sent.
    fn look(&self) -> Option<RomSource> {
        self.with_extra_gba(self.base_source())
    }

    fn base_source(&self) -> Option<RomSource> {
        if std::env::var_os(saito_extract::source::ROMS).is_some() {
            return RomSource::from_env().map_err(|why| crate::errors::log("finding the ROMs", &why)).ok();
        }
        let kept = || {
            saito_files::stowed(&copies())
                .iter()
                .any(|p| p.extension().is_some_and(|e| e == "zip"))
                .then(|| RomSource::Copies(copies()))
        };
        if !saito_dialogs::FOLDERS_READ_AGAIN {
            return kept();
        }
        let base = Install::find_all(&self.chosen).map(RomSource::Collection).or_else(kept);
        Self::with_images(base, self.chosen_images())
    }

    fn chosen_images(&self) -> Vec<PathBuf> {
        // The last explicitly selected game takes precedence over a
        // second copy found by scanning a collection folder.
        for path in self.chosen.iter().rev().filter(|p| saito_files::is_file(p)) {
            let images = Self::ds_images(path);
            if !images.is_empty() {
                return images;
            }
        }
        self.chosen.iter().flat_map(|p| Self::ds_images(p)).collect()
    }

    fn ds_images(path: &Path) -> Vec<PathBuf> {
        if !crate::contents::oss_enabled() && !crate::contents::exe1_enabled() {
            return Vec::new();
        }
        RomSource::ds_files(path, |code| code == oss_compat::GAME_CODE)
    }

    fn with_images(source: Option<RomSource>, files: Vec<PathBuf>) -> Option<RomSource> {
        match source {
            Some(base) => Some(base.with_files(files)),
            None if files.is_empty() => None,
            None => Some(RomSource::Files(Vec::new()).with_files(files)),
        }
    }

    /// Only a folder selected by the player is searched for standalone DS
    /// games. A sandboxed picker supplies an explicit file separately.
    pub fn source_folder(folder: &Path) -> Option<RomSource> {
        Self::with_images(Install::at(folder).map(RomSource::Collection), Self::ds_images(folder))
    }

    fn configure_extra_gba(&mut self, images: &BTreeMap<String, PathBuf>) {
        self.extra_gba = [EXE45, EXEGP].into_iter().filter_map(|title| {
            #[cfg(target_arch = "wasm32")]
            if let Some(path) = images.get(title.code)
                && path.parent() == Some(copies().as_path())
                && !saito_files::is_file(path)
            {
                // OPFS reads must never wait on the browser's main thread.
                let path = path.clone();
                if let Err(why) = saito_threads::spawn("restoring extra GBA", move || {
                    if saito_files::fetch(std::slice::from_ref(&path)).is_err() || title.validate(&path).is_err() {
                        return;
                    }
                    let _ = slint::invoke_from_event_loop(move || crate::with_app(|app| {
                        if app.shell.settings.extra_gba_roms.get(title.code) == Some(&path) {
                            app.shell.games.replace_extra_gba(title, Some(path));
                            app.shell.games.load_extra_sound();
                        }
                    }));
                }) {
                    crate::errors::log("restoring extra GBA", &why);
                }
                return None;
            }
            let path = title.configured(images.get(title.code).map(PathBuf::as_path))?;
            Some((title.code, path))
        }).collect();
    }

    #[cfg(test)]
    pub(crate) fn test_extra_gba_source() -> Option<RomSource> {
        let mut games = Games::read_of(Vec::new());
        games.configure_extra_gba(&BTreeMap::new());
        games.look().or_else(|| games.media_source())
    }

    // Keep the general ROM source intact under the per-title choices. In
    // particular, SAITO_ROMS can supply a collection alongside either image.
    // When EXE4.5 is enabled as a playable game, a standalone BR4J image can
    // also serve as the ROM source on its own.
    fn with_extra_gba(&self, source: Option<RomSource>) -> Option<RomSource> {
        let mut source = match source {
            Some(source) => source,
            None => {
                if crate::contents::exe45_enabled()
                    && let Some(path) = self.extra_gba.get(EXE45.code)
                {
                    RomSource::Files(vec![path.clone()])
                } else {
                    return None;
                }
            }
        };
        for title in [EXE45, EXEGP] {
            if let Some(path) = self.extra_gba_file(title) {
                source = source.select_for_codes(&title.codes(), path);
            }
        }
        Some(source)
    }

    pub(crate) fn extra_gba_file(&self, title: ExtraGba) -> Option<&Path> {
        self.extra_gba.get(title.code).map(PathBuf::as_path)
    }

    fn configure_exen1b(&mut self, saved: Option<&Path>) {
        #[cfg(target_arch = "wasm32")]
        if let Some(path) = saved
            && path.parent() == Some(copies().as_path())
            && !saito_files::is_file(path)
        {
            let path = path.to_owned();
            if let Err(why) = saito_threads::spawn("restoring EXEN1B WSC", move || {
                if saito_files::fetch(std::slice::from_ref(&path)).is_err() || EXEN1B.read_and_extract(&path).is_err() {
                    return;
                }
                let _ = slint::invoke_from_event_loop(move || crate::with_app(|app| {
                    if app.shell.settings.exen1b_rom.as_deref() == Some(path.as_path()) {
                        app.shell.games.exen1b = Some(path);
                        app.shell.games.load_extra_sound();
                    }
                }));
            }) {
                crate::errors::log("restoring EXEN1B WSC", &why);
            }
            return;
        }
        self.exen1b = EXEN1B.configured(saved);
    }

    pub(crate) fn exen1b_file(&self) -> Option<&Path> {
        self.exen1b.as_deref()
    }

    pub(crate) fn choose_exen1b(&mut self, path: &Path) -> Result<PathBuf, String> {
        let bank = EXEN1B.read_and_extract(path)?;
        let saved = if saito_dialogs::FOLDERS_READ_AGAIN {
            path.to_owned()
        } else {
            EXEN1B.keep(path, &copies())?
        };
        self.exen1b = Some(saved.clone());
        self.set_extra_sound(vec![(EXEN1B.game.to_owned(), Arc::new(bank).into())]);
        Ok(saved)
    }

    pub(crate) fn clear_exen1b(&mut self) {
        self.exen1b = EXEN1B.configured(None);
        self.extra_sound.remove(EXEN1B.game);
        self.music_revision += 1;
        if let Some(path) = self.exen1b.clone()
            && let Ok(bank) = EXEN1B.read_and_extract(&path)
        {
            self.set_extra_sound(vec![(EXEN1B.game.to_owned(), Arc::new(bank).into())]);
        }
    }

    fn configure_exews(&mut self, saved: Option<&Path>) {
        #[cfg(target_arch = "wasm32")]
        if let Some(path) = saved
            && path.parent() == Some(copies().as_path())
            && !saito_files::is_file(path)
        {
            let path = path.to_owned();
            if let Err(why) = saito_threads::spawn("restoring EXEWS WSC", move || {
                if saito_files::fetch(std::slice::from_ref(&path)).is_err() || EXEWS.read_and_extract(&path).is_err() {
                    return;
                }
                let _ = slint::invoke_from_event_loop(move || crate::with_app(|app| {
                    if app.shell.settings.exews_rom.as_deref() == Some(path.as_path()) {
                        app.shell.games.exews = Some(path);
                        app.shell.games.load_extra_sound();
                    }
                }));
            }) {
                crate::errors::log("restoring EXEWS WSC", &why);
            }
            return;
        }
        self.exews = EXEWS.configured(saved);
    }

    pub(crate) fn exews_file(&self) -> Option<&Path> {
        self.exews.as_deref()
    }

    pub(crate) fn choose_exews(&mut self, path: &Path) -> Result<PathBuf, String> {
        let bank = EXEWS.read_and_extract(path)?;
        let saved = if saito_dialogs::FOLDERS_READ_AGAIN {
            path.to_owned()
        } else {
            EXEWS.keep(path, &copies())?
        };
        self.exews = Some(saved.clone());
        self.set_extra_sound(vec![(EXEWS.game.to_owned(), Arc::new(bank).into())]);
        Ok(saved)
    }

    pub(crate) fn clear_exews(&mut self) {
        self.exews = EXEWS.configured(None);
        self.extra_sound.remove(EXEWS.game);
        self.music_revision += 1;
        if let Some(path) = self.exews.clone()
            && let Ok(bank) = EXEWS.read_and_extract(&path)
        {
            self.set_extra_sound(vec![(EXEWS.game.to_owned(), Arc::new(bank).into())]);
        }
    }

    fn configure_exetm(&mut self, saved: Option<&Path>) {
        #[cfg(target_arch = "wasm32")]
        if let Some(raw) = saved {
            let path = resolve_exetm_path(raw);
            if path.parent() == Some(exetm_packs_dir().as_path()) && !saito_files::is_file(&path) {
                let raw_saved = raw.to_owned();
                if let Err(why) = saito_threads::spawn("restoring EXETM audio", move || {
                    if saito_files::fetch(std::slice::from_ref(&path)).is_err() || EXETM.open_bank(&path).is_err() {
                        return;
                    }
                    let _ = slint::invoke_from_event_loop(move || crate::with_app(|app| {
                        if app.shell.settings.exetm_rom.as_deref() == Some(raw_saved.as_path()) {
                            app.shell.games.exetm = Some(path);
                            app.shell.games.load_extra_sound();
                        }
                    }));
                }) {
                    crate::errors::log("restoring EXETM audio", &why);
                }
                return;
            }
        }
        self.exetm = EXETM.configured(saved);
    }

    pub(crate) fn exetm_file(&self) -> Option<&Path> {
        self.exetm.as_deref()
    }

    pub(crate) fn install_exetm(&mut self, stored_path: &Path, bank: saito_audio::gcn::SoundBank) {
        self.exetm = Some(resolve_exetm_path(stored_path));
        self.set_extra_sound(vec![(EXETM.game.to_owned(), Arc::new(bank).into())]);
    }

    #[cfg(test)]
    pub(crate) fn choose_exetm(&mut self, path: &Path) -> Result<PathBuf, String> {
        let imported = EXETM.open_or_pack(path, &exetm_packs_dir())?;
        self.install_exetm(&imported.stored_path, imported.bank);
        Ok(imported.stored_path)
    }

    pub(crate) fn clear_exetm(&mut self) {
        self.exetm = EXETM.configured(None);
        self.extra_sound.remove(EXETM.game);
        self.music_revision += 1;
        if let Some(path) = self.exetm.clone()
            && let Ok(bank) = EXETM.open_bank(&path)
        {
            self.set_extra_sound(vec![(EXETM.game.to_owned(), Arc::new(bank).into())]);
        }
    }

    pub(crate) fn choose_extra_gba(&mut self, title: ExtraGba, path: &Path) -> Result<PathBuf, String> {
        title.validate(path)?;
        let input = RomSource::Files(vec![path.to_owned()]);
        let bank = saito_extract::extract_extra_bgm_bank(&input, title.game).ok_or("invalid GBA sound bank")?;
        let saved = if saito_dialogs::FOLDERS_READ_AGAIN {
            path.to_owned()
        } else {
            title.keep(path, &copies())?
        };
        self.install_extra_gba(title, saved.clone(), bank);
        Ok(saved)
    }

    pub(crate) fn install_extra_gba(&mut self, title: ExtraGba, path: PathBuf, bank: saito_audio::m4a::SoundBank) {
        self.replace_extra_gba(title, Some(path));
        self.set_extra_sound(vec![(title.game.to_owned(), Arc::new(bank).into())]);
    }

    pub(crate) fn clear_extra_gba(&mut self, title: ExtraGba) {
        self.replace_extra_gba(title, title.configured(None));
        self.extra_sound.remove(title.game);
        self.music_revision += 1;
        if let Some(bank) = self.media_source().and_then(|src| saito_extract::extract_extra_bgm_bank(&src, title.game)) {
            self.set_extra_sound(vec![(title.game.to_owned(), Arc::new(bank).into())]);
        }
    }

    fn replace_extra_gba(&mut self, title: ExtraGba, path: Option<PathBuf>) {
        let fallback = if path.is_none() && self.source.is_some() && std::env::var_os(saito_extract::source::ROMS).is_some() {
            RomSource::from_env().ok()
        } else {
            None
        };
        self.replace_extra_gba_with_fallback(title, path, fallback.as_ref());
    }

    fn replace_extra_gba_with_fallback(&mut self, title: ExtraGba, path: Option<PathBuf>, fallback: Option<&RomSource>) {
        if let Some(old) = self.extra_gba.remove(title.code)
            && let Some(RomSource::Files(files) | RomSource::WithFiles { files, .. }) = &mut self.source
        {
            files.retain(|p| p != &old);
        }
        if let Some(path) = path {
            self.extra_gba.insert(title.code, path);
        } else if let Some(base) = fallback {
            let codes = title.codes().into_iter().map(str::to_owned).collect::<Vec<_>>();
            let roms = base.find(&codes).unwrap_or_else(|(_, found)| found);
            for rom in roms {
                if let saito_extract::source::RomAt::File(file) = rom.at {
                    self.source = Self::with_images(self.source.take(), vec![file]);
                }
            }
        }
        self.refresh_extra_gba_source();
        self.reload_all();
        // Reevaluate EXE4.5 availability when its BR4J image is added, replaced, or cleared,
        // without disturbing unrelated games that are still waiting for a collection.
        if title.code == EXE45.code
            && let Some(entry) = self.list.iter_mut().find(|e| e.id == exe45_compat::ROOT)
        {
            let has_exe45 = self.source.as_ref().is_some_and(|source| source.find(&[EXE45.code.into()]).is_ok());
            // Keep reload_pending until the previous worker finishes, even across a re-selection.
            if has_exe45 && matches!(entry.state, State::NoRoms | State::Failed) {
                entry.state = State::NotLoaded;
            } else if !has_exe45 && matches!(entry.state, State::NotLoaded | State::Loading(_) | State::Failed) {
                entry.state = State::NoRoms;
            }
        }
    }

    pub(crate) fn oss_file(&self) -> Option<&Path> {
        let (RomSource::Files(files) | RomSource::WithFiles { files, .. }) = self.source.as_ref()? else { return None };
        files.iter().find(|p| saito_files::is_file(p) && !Self::ds_images(p).is_empty()).map(PathBuf::as_path)
    }

    fn copy_dir(&self) -> Option<&Path> {
        let mut source = self.source.as_ref()?;
        while let RomSource::WithFiles { base, .. } = source {
            source = base;
        }
        let RomSource::Copies(dir) = source else { return None };
        Some(dir)
    }

    /// Extra GBA files and the optional OSS voice donor aren't collection games.
    pub(crate) fn copied_volumes(&self) -> Option<&'static str> {
        use saito_extract::hd_art::{collection_vol_for_game, VOL1_FILE, VOL2_FILE};
        self.copy_dir()?;
        let present = |volume| self.list.iter().any(|entry| {
            matches!(entry.state, State::NotLoaded | State::Loading(_) | State::Ready(_))
                && collection_vol_for_game(&entry.id) == Some(volume)
        });
        match (present(VOL1_FILE), present(VOL2_FILE)) {
            (true, true) => Some("Vol. 1 / Vol. 2"),
            (true, false) => Some("Vol. 1"),
            (false, true) => Some("Vol. 2"),
            _ => None,
        }
    }

    pub(crate) fn mobile_oss_name(&self) -> Option<String> {
        if !cfg!(any(target_os = "android", target_os = "ios")) {
            return None;
        }
        self.oss_copy(&copies()).map(|(_, name)| name)
    }

    fn oss_copy(&self, dir: &Path) -> Option<(PathBuf, String)> {
        if self.copy_dir()? != dir || self.oss_file().is_some() {
            return None;
        }
        let path = dir.join(format!("{}.zip", oss_compat::GAME_CODE));
        let name = saito_extract::source::local_copy_name(&path)?;
        Some((path, name))
    }

    pub(crate) fn remove_mobile_oss(&mut self) -> std::io::Result<()> {
        if !cfg!(any(target_os = "android", target_os = "ios")) {
            return Err(std::io::ErrorKind::Unsupported.into());
        }
        self.remove_oss_copy(&copies())
    }

    fn remove_oss_copy(&mut self, dir: &Path) -> std::io::Result<()> {
        let (path, _) = self.oss_copy(dir).ok_or(std::io::ErrorKind::InvalidData)?;
        saito_files::remove_file(path)?;
        // Cross-selection artwork is also stored as ZIPs. Only a known ROM
        // can keep the source active and stop Nearby from seeking a sender.
        let remaining = RomSource::Copies(dir.to_owned()).find(&self.rom_codes()).unwrap_or_else(|(_, found)| found);
        if remaining.is_empty() {
            self.source = self.with_extra_gba(None);
        }
        self.oss_removed();
        Ok(())
    }

    pub(crate) fn clear_oss(&mut self, path: &Path) {
        self.chosen.retain(|p| p != path);
        let Some(RomSource::Files(files) | RomSource::WithFiles { files, .. }) = &mut self.source else { return };
        if !files.iter().any(|p| p == path) {
            return;
        }
        files.retain(|p| p != path);
        self.refresh_extra_gba_source();
        self.oss_removed();
    }

    // After clearing a game, reapply per-title files to the remaining base.
    // Standalone EXE4.5 can supply a game, while GP media alone must allow Nearby discovery.
    fn refresh_extra_gba_source(&mut self) {
        let base = match self.source.take() {
            Some(RomSource::Files(files)) if files.iter().all(|p| self.extra_gba.values().any(|extra| extra == p)) => None,
            Some(RomSource::WithFiles { base, files }) if files.is_empty() => Some(*base),
            other => other,
        };
        self.source = self.with_extra_gba(base);
    }

    fn oss_removed(&mut self) {
        self.reload_where(|id| id == exe1_compat::ROOT || id == oss_compat::ROOT);
        let has_alternate = self.source.as_ref().is_some_and(|source| source.find(&[oss_compat::GAME_CODE.into()]).is_ok());
        if let Some(entry) = self.list.iter_mut().find(|e| e.id == oss_compat::ROOT)
            && matches!(entry.state, State::NotLoaded | State::Loading(_) | State::Failed)
        {
            entry.state = if has_alternate { State::NotLoaded } else { State::NoRoms };
        }
        self.music_revision += 1;
    }

    /// Keep desktop images in place. For a temporary mobile/web selection
    /// use the existing per-game copy store. The selected file is read only.
    pub fn import_oss(&mut self, path: &Path) -> Result<(), String> {
        let files = Self::ds_images(path);
        if files.len() != 1 || files[0] != path {
            return Err("expected an Operate Shooting Star DS image (B6XJ)".into());
        }
        let bytes = saito_files::read(path).map_err(|e| e.to_string())?;
        let fs = saito_extract::nds::NitroFs::for_recipe(&bytes).ok_or("invalid OSS filesystem")?;
        if [0, 9, 210].iter().any(|&id| fs.overlay(id).is_none()) {
            return Err("incomplete OSS image".into());
        }
        drop(bytes);
        let source = if saito_dialogs::FOLDERS_READ_AGAIN {
            // Keep discovery in sync when replacing a previously saved standalone image.
            self.chosen.retain(|p| !saito_files::is_file(p) || Self::ds_images(p).is_empty());
            self.chosen.push(path.to_owned());
            match self.source.take() {
                Some(previous) => previous.select_file(oss_compat::GAME_CODE, path),
                None => RomSource::Files(files),
            }
        } else {
            let input = RomSource::Files(files);
            let codes = [oss_compat::GAME_CODE.to_string()];
            if input.keep_copies(&codes, &copies()).map_err(|e| e.to_string())? != 1 {
                return Err("could not keep the selected OSS image".into());
            }
            RomSource::Copies(copies())
        };
        self.source = self.with_extra_gba(Some(source));
        if let Some(entry) = self.list.iter_mut().find(|e| e.id == oss_compat::ROOT)
            && entry.recipe.is_some() && matches!(entry.state, State::Failed | State::Ready(_))
        {
            entry.state = State::NoRoms;
        }
        self.reload_where(|id| id == exe1_compat::ROOT);
        self.check_roms();
        Ok(())
    }

    /// Older replay kernels mount either a collection or individual files.
    pub fn roms_for(&self, id: &str) -> Option<RomSource> {
        let source = self.source.as_ref()?;
        let recipe = self.get(id).and_then(|e| e.recipe.as_ref());
        Some(match recipe {
            Some(recipe) => source.for_codes(recipe.roms()),
            None => source.clone(),
        })
    }

    /// Whether every game's content is read and no ROMs were found for any: where a computer nearby is looked for
    /// (`crate::nearby`). (While some game's content is still read, the ROMs aren't looked for yet.)
    pub fn without_roms(&self) -> bool {
        self.source.is_none() && !self.wanted().is_empty() && !self.list.iter().any(|e| matches!(e.state, State::Reading))
    }

    /// Where the games' ROMs are read from, once found: what a desktop offers to another device (`crate::nearby`).
    pub fn rom_source(&self) -> Option<&RomSource> {
        self.source.as_ref()
    }

    /// Locate Legacy Collection Vol. 1's `vol1.dat` (full install or compacted stowed copy), if present.
    pub fn vol1_dat(&self) -> Option<PathBuf> {
        if let Some(path) = self.source.as_ref().and_then(RomSource::vol1_dat) {
            return Some(path);
        }
        let dir = copies();
        let candidate = dir.join(saito_extract::hd_art::VOL1_FILE);
        (saito_files::is_file(&candidate) || saito_files::stowed(&dir).contains(&candidate)).then_some(candidate)
    }

    /// Whether Legacy Collection Vol. 1's `vol1.dat` (full or compacted) is available for HD chip art.
    pub fn has_vol1_dat(&self) -> bool {
        self.vol1_dat().is_some()
    }

    /// Whether Legacy Collection Vol. 2's `vol2.dat` (full or compacted) is available for HD chip art.
    pub fn has_vol2_dat(&self) -> bool {
        let dir = copies();
        let candidate = dir.join(saito_extract::hd_art::VOL2_FILE);
        self.source.as_ref().and_then(RomSource::vol2_dat).is_some()
            || saito_files::is_file(&candidate)
            || saito_files::stowed(&dir).contains(&candidate)
    }

    /// Locate the Legacy Collection animated menu backdrop video (`v1.dat`, `v2.dat`, or `backdrop.mp4`).
    pub fn backdrop_source(&self) -> Option<saito_extract::BackdropSource> {
        if let Some(found) = self.source.as_ref().and_then(RomSource::backdrop_source) {
            return Some(found);
        }
        let dir = copies();
        let stowed = saito_files::stowed(&dir);
        let mp4 = dir.join(saito_extract::BACKDROP_COPY_FILE);
        if saito_files::is_file(&mp4) || stowed.contains(&mp4) {
            return Some(saito_extract::BackdropSource::Mp4(mp4));
        }
        for name in [saito_extract::V1_FILE, saito_extract::V2_FILE] {
            let candidate = dir.join(name);
            if saito_files::is_file(&candidate) || stowed.contains(&candidate) {
                return Some(saito_extract::BackdropSource::VDat(candidate));
            }
        }
        None
    }

    /// Whether EXE6 HD Cross-selection sheets (both Gregar and Falzar) are available.
    pub fn has_hd_cross_art(&self) -> bool {
        saito_extract::hd_art::has_cross_sheets(self.source.as_ref(), &copies())
    }

    /// Whether the Legacy Collection HD archives for the available volume(s) are present
    /// (`vol1.dat` when a Vol. 1 game is playable; `vol2.dat` + EXE6 Gregar/Falzar cross sheets for Vol. 2).
    pub fn has_hd_archives(&self) -> bool {
        let needs_vol1 = self.list.iter().any(|e| {
            !matches!(e.state, State::NoRoms | State::Failed | State::NoContent { .. })
                && saito_extract::hd_art::vol_file_for_game(&e.id) == Some(saito_extract::hd_art::VOL1_FILE)
        }) || (cfg!(gp_editor) && self.extra_gba_file(EXEGP).is_some());
        let needs_vol2 = self.list.iter().any(|e| {
            !matches!(e.state, State::NoRoms | State::Failed | State::NoContent { .. })
                && saito_extract::hd_art::vol_file_for_game(&e.id) == Some(saito_extract::hd_art::VOL2_FILE)
        });
        let vol1_ok = !needs_vol1 || self.has_vol1_dat();
        let vol2_ok = (!needs_vol2 && needs_vol1) || (self.has_vol2_dat() && self.has_hd_cross_art());
        vol1_ok && vol2_ok
    }

    /// Only the settings file picker recompacts an already present volume
    /// and reloads the game. Dropping a collection merges missing archives.
    pub fn has_all_hd_art(&self) -> bool {
        let gp_gallery_ok = !(cfg!(gp_editor) && self.extra_gba_file(EXEGP).is_some())
            || self.vol1_dat().is_some_and(|p| saito_extract::hd_art::vol1_has_gp_gallery(&p));
        self.has_hd_archives()
            && gp_gallery_ok
            && !self.list.iter().any(|e| match &e.state {
                State::Ready(ready) => saito_extract::hd_art::missing_gallery_art(&e.id, ready.loaded.graphics.bundle.custom.hd_chip_art.as_ref()),
                _ => false,
            })
    }

    /// Mark every currently loaded game for reload (e.g. after importing `vol2.dat` for HD chip art).
    pub fn reload_all(&mut self) {
        self.reload_where(|_| true);
    }

    /// Mark every currently loaded (or loading) game whose id satisfies `predicate` for reload.
    pub fn reload_where(&mut self, mut predicate: impl FnMut(&str) -> bool) {
        for entry in &mut self.list {
            if !predicate(&entry.id) {
                continue;
            }
            match entry.state {
                State::Ready(_) => {
                    entry.state = State::NotLoaded;
                    entry.reload_pending = false;
                }
                State::Loading(_) => {
                    entry.reload_pending = true;
                }
                _ => {}
            }
        }
    }

    /// The game codes of every ROM the games' recipes declare (including optional cross-game
    /// donors and optional audio-only titles such as EXE1/EXE2), sorted: what is kept of a
    /// collection, and sent of one.
    pub fn rom_codes(&self) -> Vec<String> {
        let mut codes: Vec<String> = self
            .list
            .iter()
            .chain(&self.others)
            .filter_map(|e| e.recipe.as_ref())
            .flat_map(|r| r.roms().iter().chain(r.optional_roms()).cloned())
            .chain(saito_extract::EXTRA_BGM_GAMES.iter().flat_map(|&(_, roms)| roms.iter().map(|c| (*c).to_string())))
            .collect();
        codes.sort();
        codes.dedup();
        codes
    }

    /// Optional audio-only sound bank (e.g. `"exe1"`, `"exe2"`, `"exegp"`, `"exen1b"`), if present.
    pub fn extra_sound(&self, id: &str) -> Option<&saito_audio::AudioBank> {
        self.extra_sound.get(id)
    }

    pub(crate) fn doja_default(&self, game: doja_compat::Game) -> Option<(&Path, &'static str)> {
        self.doja_defaults.get(game.id()).map(|(path, key)| (path.as_path(), *key))
    }

    pub(crate) fn configure_doja(&mut self, game: doja_compat::Game, saved: Option<&Path>) {
        self.clear_doja(game);
        if saito_dialogs::FOLDERS_READ_AGAIN && let Some(source) = doja_env(game, |key| std::env::var_os(key)) {
            self.doja_defaults.insert(game.id(), source);
        }
        let path = saved.map(Path::to_owned).or_else(|| self.doja_default(game).map(|(path, _)| path.to_owned()));
        if let Some(path) = path && let Err(why) = self.load_doja(game, &path) {
            crate::errors::log("reading DoJa ScratchPad", &why);
        }
    }

    pub(crate) fn load_doja(&mut self, game: saito_audio::mfi::Game, path: &Path) -> Result<(), String> {
        let meta = saito_files::metadata(path).map_err(|e| e.to_string())?;
        if !meta.is_file() || meta.len() > 512_064 {
            return Err("unexpected ScratchPad file".into());
        }
        let bytes = saito_files::read(path).map_err(|e| e.to_string())?;
        let bank = saito_audio::mfi::SoundBank::read(game, &bytes)?;
        #[cfg(pon)]
        self.doja.insert(game.id().into(), bytes.into());
        self.set_extra_sound(vec![(game.id().into(), saito_audio::AudioBank::Mfi(Arc::new(bank)))]);
        Ok(())
    }

    pub(crate) fn clear_doja(&mut self, game: saito_audio::mfi::Game) {
        self.doja_defaults.remove(game.id());
        #[cfg(pon)]
        self.doja.remove(game.id());
        if self.extra_sound.remove(game.id()).is_some() {
            self.music_revision += 1;
        }
    }

    /// Record audio-only sound banks extracted on a background thread.
    pub fn set_extra_sound(&mut self, banks: Vec<(String, saito_audio::AudioBank)>) {
        self.extra_sound.extend(banks);
        self.music_revision += 1;
    }

    #[cfg(test)]
    pub(crate) fn insert_extra_sound(&mut self, id: &str, bank: impl Into<saito_audio::AudioBank>) {
        self.extra_sound.insert(id.to_string(), bank.into());
    }

    pub(crate) fn extra_sound_loading(&self) -> bool {
        self.extra_sound_source.is_none() || self.extra_sound_pending > 0
    }

    fn media_source(&self) -> Option<RomSource> {
        self.source.clone().or_else(|| {
            (!self.extra_gba.is_empty()).then(|| RomSource::Files(self.extra_gba.values().cloned().collect()))
        })
    }

    /// Spawn a background pass to extract optional audio-only sound banks
    /// whenever a new source is discovered. Missing ROMs are silently ignored.
    fn load_extra_sound(&mut self) {
        let source = self.media_source();
        let exen1b = self.exen1b.clone();
        let exews = self.exews.clone();
        let exetm = self.exetm.clone();
        if source.is_none() && exen1b.is_none() && exews.is_none() && exetm.is_none() {
            return;
        }
        let key = (source.clone(), exen1b.clone(), exews.clone(), exetm.clone());
        if self.extra_sound_source.as_ref() == Some(&key) {
            return;
        }
        self.extra_sound_source = Some(key);
        let selected = self.extra_gba.clone();
        let selected_exen1b = exen1b.clone();
        let selected_exews = exews.clone();
        let selected_exetm = exetm.clone();
        self.extra_sound_pending += 1;
        let started = saito_threads::spawn("loading extra bgm", move || {
            let mut banks: Vec<(String, saito_audio::AudioBank)> = Vec::new();
            if let Some(source) = &source {
                for &(game, _) in saito_extract::EXTRA_BGM_GAMES {
                    if let Some(bank) = saito_extract::extract_extra_bgm_bank(source, game) {
                        banks.push((game.to_string(), Arc::new(bank).into()));
                    }
                }
            }
            if let Some(path) = &exen1b
                && let Ok(bank) = EXEN1B.read_and_extract(path)
            {
                banks.push((EXEN1B.game.to_string(), Arc::new(bank).into()));
            }
            if let Some(path) = &exews
                && let Ok(bank) = EXEWS.read_and_extract(path)
            {
                banks.push((EXEWS.game.to_string(), Arc::new(bank).into()));
            }
            if let Some(path) = &exetm
                && let Ok(bank) = EXETM.open_bank(path)
            {
                banks.push((EXETM.game.to_string(), Arc::new(bank).into()));
            }
            let _ = slint::invoke_from_event_loop(move || {
                crate::with_app(|app| {
                    app.shell.games.extra_sound_pending -= 1;
                    if banks.is_empty() {
                        crate::screens::settings::show_extra_gba(&app.shell);
                        return;
                    }
                    // An image can be cleared while the startup task is reading it.
                    banks.retain(|(game, _)| {
                        let gba_ok = [EXE45, EXEGP].iter().all(|title| {
                            game != title.game || selected.get(title.code) == app.shell.games.extra_gba.get(title.code)
                        });
                        let n1_ok = game != EXEN1B.game || selected_exen1b == app.shell.games.exen1b;
                        let ws_ok = game != EXEWS.game || selected_exews == app.shell.games.exews;
                        let gcn_ok = game != EXETM.game || selected_exetm == app.shell.games.exetm;
                        gba_ok && n1_ok && ws_ok && gcn_ok
                    });
                    app.shell.games.set_extra_sound(banks);
                    crate::screens::settings::show_extra_gba(&app.shell);
                    app.shell.sync_menu_bgm();
                });
            });
        });
        if let Err(why) = started {
            self.extra_sound_pending -= 1;
            crate::errors::log("starting extra bgm loading", &why);
        }
    }

    /// Import a game folder chosen by the player, incrementally merging with any volume(s)
    /// already configured.
    ///
    /// - When `keep_copies` is true (phones and browsers where chosen folders can't be read again), ROMs,
    ///   EXE6 HD cross sheets, and compacted `vol1.dat` / `vol2.dat` are stowed incrementally into
    ///   [`copies()`] alongside any previously imported volume, the temporary picked `folder` is removed,
    ///   and games play from [`RomSource::Copies`].
    /// - When `keep_copies` is false (desktops), this source is merged into the existing one so
    ///   Vol. 1 and Vol. 2 from separate folders stay available together.
    ///
    /// Returns `true` if the folder unlocked at least one game or added new archives / HD art.
    pub fn import_source(&mut self, incoming: RomSource, folder: &Path, keep_copies: bool) -> bool {
        let had_art = (self.has_vol1_dat(), self.has_vol2_dat(), self.has_hd_cross_art());
        let had_backdrop = self.backdrop_source().is_some();
        let has_oss = |src: Option<&RomSource>| {
            src.is_some_and(|s| s.find(&[oss_compat::GAME_CODE.to_string()]).is_ok())
        };
        let wants_oss = self.list.iter().any(|e| {
            e.recipe
                .as_ref()
                .is_some_and(|r| r.roms().iter().chain(r.optional_roms()).any(|c| c == oss_compat::GAME_CODE))
        });
        let had_oss = has_oss(self.source.as_ref());
        if keep_copies {
            let codes = self.rom_codes();
            let has_roms = incoming.find(&codes).map_or_else(|(_, found)| !found.is_empty(), |found| !found.is_empty());
            let has_art = incoming.vol1_dat().is_some()
                || incoming.vol2_dat().is_some()
                || saito_extract::hd_art::has_cross_sheets(Some(&incoming), &copies());
            let fallback_backdrop = if incoming.backdrop_source().is_none() {
                saito_extract::backdrop::find_backdrop_in_folder(folder)
            } else {
                None
            };
            let has_backdrop = incoming.backdrop_source().is_some() || fallback_backdrop.is_some();
            if !has_roms && !has_art && !has_backdrop {
                let _ = saito_files::remove_dir_all(folder);
                return false;
            }
            match incoming.keep_copies(&codes, &copies()) {
                Ok(kept) => {
                    crate::errors::log("keeping the Legacy Collection's ROMs", &format_args!("{kept} kept"));
                }
                Err(why) => {
                    crate::errors::log("keeping the Legacy Collection's ROMs", &why);
                    let _ = saito_files::remove_dir_all(folder);
                    return false;
                }
            }
            if let Some(backdrop) = fallback_backdrop {
                if let Err(why) = saito_extract::backdrop::stow_backdrop(&backdrop, &copies()) {
                    crate::errors::log("keeping the Legacy Collection's animated backdrop", &why);
                }
            }
            if let Err(why) = saito_files::remove_dir_all(folder) {
                crate::errors::log("letting the Legacy Collection's archives go", &why);
            }
            let prev = self.source.clone();
            self.source = self.with_extra_gba(Some(RomSource::Copies(copies())));
            self.extra_sound_source = None;
            let unlocked = self.check_roms();
            let now_art = (self.has_vol1_dat(), self.has_vol2_dat(), self.has_hd_cross_art());
            let gained_art = now_art != had_art;
            let gained_backdrop = !had_backdrop && self.backdrop_source().is_some();
            let gained_oss = wants_oss && !had_oss && has_oss(self.source.as_ref());
            // A loaded game's background pool records which other ROMs were available at extraction.
            if gained_art || has_roms {
                self.reload_all();
            }
            let any_playable = unlocked > 0 || !self.playable().is_empty();
            if any_playable || gained_art || gained_backdrop || gained_oss {
                self.load_extra_sound();
                return unlocked > 0 || gained_art || gained_backdrop || gained_oss || prev.is_some();
            }
            self.source = prev;
            return false;
        }
        let archive_count = |source: &RomSource| source.install().map_or(0, |i| i.archives.len());
        let prev_archives = self.source.as_ref().map_or(0, archive_count);
        let before = self.source.take();
        let merged = match &before {
            Some(existing) => existing.clone().merged(incoming),
            None => incoming,
        };
        let grew_archives = archive_count(&merged) > prev_archives;
        self.source = self.with_extra_gba(Some(merged));
        let unlocked = self.check_roms();
        let now_art = (self.has_vol1_dat(), self.has_vol2_dat(), self.has_hd_cross_art());
        let gained_art = now_art != had_art;
        let gained_backdrop = !had_backdrop && self.backdrop_source().is_some();
        let gained_oss = wants_oss && !had_oss && has_oss(self.source.as_ref());
        let useful = unlocked > 0 || (before.is_some() && (grew_archives || gained_art || gained_backdrop || gained_oss));
        if !useful {
            self.source = before;
            return false;
        }
        if !self.chosen.contains(&folder.to_path_buf()) {
            self.chosen.push(folder.to_path_buf());
        }
        self.extra_sound_source = None;
        self.load_extra_sound();
        if gained_art || grew_archives || unlocked > 0 {
            self.reload_all();
        } else if gained_oss {
            self.reload_where(|id| id == exe1_compat::ROOT);
        }
        true
    }

    /// Game `id`'s recipe, from its content as it was read (none where its content has none, it doesn't read, or it
    /// declares a ROM another game listed before it declares: why is in the log).
    fn recipe_of(&self, id: &str, read: &ContentLoaded) -> Option<Arc<Recipe>> {
        match read.recipe() {
            Ok(recipe) => {
                let shared = self.list.iter().filter(|e| e.id != id).find_map(|e| {
                    let theirs = e.recipe.as_ref()?;
                    theirs.roms().iter().find(|code| recipe.roms().contains(code)).map(|code| (e.id.clone(), code.clone()))
                });
                if let Some((other, code)) = shared {
                    crate::errors::log(&format!("reading {id}'s recipe"), &format_args!("it declares {code}, which {other}'s declares: two games can't have one ROM"));
                    return None;
                }
                Some(recipe.clone())
            }
            Err(why) => {
                crate::errors::log(&format!("reading {id}'s recipe"), &why);
                None
            }
        }
    }

    /// The games whose ROMs aren't found yet (or not looked for yet), with their recipes.
    fn wanted(&self) -> Vec<(String, Arc<Recipe>)> {
        let wants = |e: &&Entry| matches!(e.state, State::NoRoms | State::AwaitingRoms);
        self.list.iter().filter(wants).filter_map(|e| Some((e.id.clone(), e.recipe.clone()?))).collect()
    }

    /// Whether a game's ROMs aren't found: the Legacy Collection's folder would be taken.
    pub fn wants_source(&self) -> bool {
        !self.wanted().is_empty()
    }

    /// The ROMs of `source` are where the games' are read from, if it has every ROM of a game whose ROMs aren't found
    /// yet (every one its recipe declares): each such game can be played. How many there are. When both the existing
    /// source and `source` are [`RomSource::Collection`], their archives are merged instead of replacing the previous
    /// volume. A game it lacks ROMs of is said in the log, and told the player once ([`Notice::Incomplete`]): its files
    /// are incomplete.
    pub fn found(&mut self, source: RomSource) -> usize {
        let combined = match &self.source {
            Some(previous) => previous.clone().merged(source),
            None => source,
        };
        let combined = self.with_extra_gba(Some(combined));
        let before = std::mem::replace(&mut self.source, combined);
        let count = self.check_roms();
        if count == 0 {
            self.source = before;
        } else {
            self.extra_sound_source = None;
            self.load_extra_sound();
        }
        count
    }

    /// Each game whose ROMs weren't found that the source has every ROM of can be played; one it lacks ROMs of is
    /// said in the log, and told the player once. How many can be played now.
    fn check_roms(&mut self) -> usize {
        let Some(source) = self.source.clone() else { return 0 };
        let mut count = 0;
        let mut missing_entries: Vec<(String, bool)> = Vec::new();
        for (id, recipe) in self.wanted() {
            match source.find(recipe.roms()) {
                Err((missing, found)) => {
                    crate::errors::log(&format!("reading {id}'s ROMs"), &format_args!("{source} is incomplete: it has no {} ROM", missing.join(", no ")));
                    missing_entries.push((id, !found.is_empty()));
                    continue;
                }
                Ok(_) => {
                    if let Some(entry) = self.list.iter_mut().find(|e| e.id == id) {
                        entry.state = State::NotLoaded;
                        count += 1;
                    }
                }
            }
        }
        // Only warn about incomplete files when a game is partially present, belongs to a volume that is already
        // present, or when no game at all can be played from this source. A completely absent second volume
        // (e.g. Vol. 2 installed without Vol. 1) is normal and shouldn't trigger a "verify Steam files" warning.
        let present_vols: Vec<&str> = self
            .list
            .iter()
            .filter(|e| matches!(e.state, State::NotLoaded | State::Loading(_) | State::Ready(_)))
            .filter_map(|e| saito_extract::hd_art::collection_vol_for_game(&e.id))
            .collect();
        let any_playable = count > 0 || !present_vols.is_empty();
        self.incomplete = missing_entries
            .into_iter()
            .filter(|(id, has_any_rom)| {
                *has_any_rom
                    || !any_playable
                    || saito_extract::hd_art::collection_vol_for_game(id).is_some_and(|v| present_vols.contains(&v))
            })
            .map(|(id, _)| id)
            .collect();
        if let Some(id) = self.incomplete.first()
            && !self.notices.iter().any(|n| matches!(n, Notice::Incomplete(_)))
        {
            self.notices.push(Notice::Incomplete(id.clone()));
        }
        count
    }

    /// The game to open on: `remembered` (the settings') if it can be played, else BN6 (the user: "you should
    /// default to bn6 as the first game though"), else the first that can.
    pub fn first_choice(&self, remembered: Option<&str>) -> Option<String> {
        let games = self.playable();
        remembered
            .filter(|g| games.iter().any(|p| p == g))
            .or_else(|| games.iter().map(String::as_str).find(|g| *g == FIRST_GAME))
            .or_else(|| games.first().map(String::as_str))
            .map(str::to_string)
    }

    /// Standalone battle modes have their own screen outside the pack runtime.
    pub fn sections(&self, main_menu: bool) -> Vec<String> {
        let mut sections = self.playable();
        if cfg!(gp_editor) && main_menu {
            sections.push(EXEGP.game.to_owned());
        }
        if cfg!(pon) && main_menu {
            sections.extend(["exepon", "exelon"].into_iter().filter(|id| self.extra_sound(id).is_some()).map(String::from));
        }
        sections
    }

    /// Sections available on the current screen that belong to `category`, in display order.
    pub fn sections_in_category(&self, main_menu: bool, category: GameCategory) -> Vec<String> {
        self.sections(main_menu)
            .into_iter()
            .filter(|id| category_of(id) == category)
            .collect()
    }

    /// Cycle within `current`'s category (`1A`: L/R and `< >` stay inside the active category).
    /// Returns `None` if fewer than two sections exist in that category.
    pub fn cycle_in_category(&self, main_menu: bool, current: &str, by: i32) -> Option<String> {
        let in_cat = self.sections_in_category(main_menu, category_of(current));
        if in_cat.len() < 2 {
            return None;
        }
        let at = in_cat.iter().position(|id| id == current).unwrap_or(0) as i32;
        Some(in_cat[(at + by).rem_euclid(in_cat.len() as i32) as usize].clone())
    }

    pub fn first_section(&self, remembered: Option<&str>) -> Option<String> {
        let playable = self.first_choice(remembered);
        if cfg!(pon) {
            let available = || ["exepon", "exelon"].into_iter().filter(|id| self.extra_sound(id).is_some());
            if let Some(id) = available().find(|&id| remembered == Some(id)) {
                return Some(id.into());
            }
            if playable.is_none() && !self.reading_catalog() && (!cfg!(gp_editor) || self.extra_gba_file(EXEGP).is_none())
                && let Some(id) = available().next()
            {
                return Some(id.into());
            }
        }
        // An empty list is provisional while the initial catalog is in flight.
        if cfg!(gp_editor)
            && (remembered == Some(EXEGP.game) || (playable.is_none() && !self.reading_catalog() && self.extra_gba_file(EXEGP).is_some()))
        {
            return Some(EXEGP.game.to_owned());
        }
        playable
    }

    /// Game `id` is the one shown: if its content waits to be downloaded, it is downloaded first.
    pub fn prefer(&self, id: &str) {
        let mut downloads = self.downloads.borrow_mut();
        if let Some(at) = downloads.queue.iter().position(|g| g == id) {
            let game = downloads.queue.remove(at).expect("it is there");
            downloads.queue.push_front(game);
        }
    }

    /// The first game the Legacy Collection found lacks ROMs of, if one is.
    pub fn incomplete(&self) -> Option<&str> {
        self.incomplete.first().map(String::as_str)
    }

    pub fn get(&self, id: &str) -> Option<&Entry> {
        self.list.iter().find(|e| e.id == id)
    }

    /// Game `id`, if it is ready to play: its parts read, and its runtime on the window's thread.
    pub fn ready(&self, id: &str) -> Option<Rc<Ready>> {
        self.read(id).filter(|r| r.runtime.get())
    }

    /// Games of `loaded`, each by its id, its parts read (a test's: no ROMs; with none, the empty list games start
    /// from).
    pub(crate) fn read_of(loaded: Vec<(&str, Loaded)>) -> Games {
        let list = loaded
            .into_iter()
            .map(|(id, loaded)| Entry {
                id: id.to_string(),
                content: loaded.game.dir.clone(),
                state: State::Ready(Rc::new(Ready { loaded, tracks: Default::default(), graphics: Default::default(), runtime: false.into() })),
                recipe: None,
                read: None,
                reload_pending: false,
            })
            .collect();
        Games {
            list,
            notices: Vec::new(),
            source: None,
            incomplete: Vec::new(),
            chosen: Vec::new(),
            extra_gba: BTreeMap::new(),
            exen1b: None,
            exews: None,
            exetm: None,
            arrived: Vec::new(),
            downloads: Default::default(),
            catalog_asked: false,
            catalog_failed: false,
            others: Vec::new(),
            #[cfg(pon)]
            doja: HashMap::new(),
            doja_defaults: HashMap::new(),
            extra_sound: HashMap::new(),
            extra_sound_source: None,
            extra_sound_pending: 0,
            runtime_loading: HashMap::new(),
            runtime_loading_count: 0,
            music_revision: 0,
        }
    }

    /// Game `id`, if its parts are read (its runtime may yet be to load: [`Games::load_runtime`]).
    pub fn read(&self, id: &str) -> Option<Rc<Ready>> {
        match self.get(id).map(|e| &e.state) {
            Some(State::Ready(r)) => Some(r.clone()),
            _ => None,
        }
    }

    /// The games that can be played or may yet be: those whose ROMs are found that haven't failed to load.
    pub fn playable(&self) -> Vec<String> {
        let mut ids: Vec<_> = self.list.iter()
            .filter(|e| !matches!(e.state, State::NoRoms | State::Failed | State::NoContent { .. }))
            .map(|e| e.id.clone())
            .collect();
        ids.sort_by_key(|id| media_order(id));
        ids
    }

    /// Playable games ordered for background preloading: recently played first, then by PvP popularity.
    pub fn preload_candidates(&self, recent: &[String]) -> Vec<String> {
        let mut ids = self.playable();
        sort_for_preload(&mut ids, recent);
        ids
    }

    /// How far `id`'s loading is, 0 to 1 (1: it is ready); while its content is downloaded, how far that is.
    pub fn progress(&self, id: &str) -> f32 {
        match self.get(id).map(|e| &e.state) {
            Some(State::Loading(p)) | Some(State::Downloading(p)) => *p,
            Some(State::Ready(r)) if r.runtime.get() => 1.0,
            Some(State::Ready(_)) => READ,
            _ => 0.0,
        }
    }

    /// Start reading `id`'s parts on a thread, if it isn't loaded or loading, to be shown in `lang`. `told`
    /// gets each part's end and then the game, in order, on the window's thread.
    pub fn load(&mut self, id: &str, lang: &str, told: impl Fn(String, Step) + Send + Sync + 'static) {
        self.load_with(id, lang, false, told);
    }

    /// Like [`Games::load`], running the worker at background scheduling priority for speculative preloading.
    pub fn load_background(&mut self, id: &str, lang: &str, told: impl Fn(String, Step) + Send + Sync + 'static) {
        self.load_with(id, lang, true, told);
    }

    fn load_with(&mut self, id: &str, lang: &str, background: bool, told: impl Fn(String, Step) + Send + Sync + 'static) {
        let options = self.options(id, None);
        let Some(entry) = self.list.iter_mut().find(|e| e.id == id) else { return };
        if !matches!(entry.state, State::NotLoaded) || entry.reload_pending {
            return;
        }
        entry.state = State::Loading(0.0);
        entry.reload_pending = false;
        let read = entry.read.take();
        let told = Arc::new(told);
        let named = id.to_string();
        spawn_load(id, lang, options, read, background, move |step| {
            let (id, told) = (named.clone(), told.clone());
            let _ = slint::invoke_from_event_loop(move || told(id, step));
        });
    }

    /// Game `id`'s content in content directory `dir` (a stored bundle of another revision than it plays: a
    /// replay's), to be played: its entry made where it hasn't one, and its next stretch started as the one before
    /// ends: its parts read on a thread, in `lang` (its assets extracted from the ROMs found); then its runtime, on
    /// this thread (a second, the window still). Asked each frame while it is wanted.
    pub fn want_other(&mut self, id: &str, dir: &Path, lang: &str) {
        if !self.others.iter().any(|e| e.content == dir) {
            // (The oldest that isn't on its way goes, past the few kept.)
            while self.others.len() >= OTHERS {
                match self.others.iter().position(|e| !matches!(e.state, State::Loading(_) | State::Reading)) {
                    Some(at) => drop(self.others.remove(at)),
                    None => break,
                }
            }
            // (Its content read first, for the ROMs its recipe states: `Games::other_read`.)
            spawn_read(id, dir, true);
            self.others.push(Entry { id: id.to_string(), state: State::Reading, content: dir.to_path_buf(), recipe: None, read: None, reload_pending: false });
        }
        let at = self.others.iter().position(|e| e.content == dir).expect("made above");
        match &self.others[at].state {
            State::NoRoms => {
                crate::errors::log(&format!("loading {id} from {}", dir.display()), &"its ROMs aren't found");
                self.others[at].state = State::Failed;
            }
            State::NotLoaded => {
                self.others[at].state = State::Loading(0.0);
                let read = self.others[at].read.take();
                let options = self.options(id, Some(dir));
                let dir = dir.to_path_buf();
                spawn_load(id, lang, options, read, false, move |step| {
                    let dir = dir.clone();
                    let _ = slint::invoke_from_event_loop(move || crate::with_app(|app| app.shell.games.step_other(&dir, step)));
                });
            }
            State::Ready(ready) if !ready.runtime.get() => {
                let ready = ready.clone();
                if let Err(why) = saito_frontend::preload::runtime(ready.content()) {
                    crate::errors::log(&format!("loading {id}'s runtime from {}", dir.display()), &why);
                    self.others[at].state = State::Failed;
                } else {
                    ready.runtime.set(true);
                }
            }
            _ => {}
        }
    }

    /// Other content `dir` was read ([`Games::want_other`]): its ROMs are looked for (and the Legacy Collection, if
    /// none is found yet); what was read is kept for its load.
    fn other_read(&mut self, dir: &Path, read: Result<Box<ContentLoaded>, String>) {
        let Some(at) = self.others.iter().position(|e| e.content == dir && matches!(e.state, State::Reading)) else { return };
        let id = self.others[at].id.clone();
        let read = match read {
            Ok(read) => read,
            Err(why) => {
                crate::errors::log(&format!("loading {id} from {}", dir.display()), &why);
                self.others[at].state = State::Failed;
                return;
            }
        };
        let recipe = match read.recipe() {
            Ok(r) => Some(r.clone()),
            Err(why) => {
                crate::errors::log(&format!("reading {id}'s recipe from {}", dir.display()), &why);
                None
            }
        };
        // (Its ROMs looked for if they weren't found.)
        if self.source.is_none()
            && let Some(source) = self.look()
        {
            self.found(source);
        }
        let there = recipe.as_ref().zip(self.source.as_ref()).is_some_and(|(r, source)| source.find(r.roms()).is_ok());
        let entry = &mut self.others[at];
        entry.state = if there { State::NotLoaded } else { State::NoRoms };
        entry.recipe = recipe;
        entry.read = Some(read);
    }

    /// Game content `dir`'s ([`Games::want_other`]), once it is ready to play.
    pub fn other_ready(&self, dir: &Path) -> Option<Rc<Ready>> {
        match &self.others.iter().find(|e| e.content == dir)?.state {
            State::Ready(ready) if ready.runtime.get() => Some(ready.clone()),
            _ => None,
        }
    }

    /// Whether game content `dir` couldn't be made ready (why is in the log).
    pub fn other_failed(&self, dir: &Path) -> bool {
        self.others.iter().any(|e| e.content == dir && matches!(e.state, State::Failed))
    }

    /// A part of other content `dir`'s loading ended.
    pub fn step_other(&mut self, dir: &Path, step: Step) {
        let Some(entry) = self.others.iter_mut().find(|e| e.content == dir) else { return };
        entry.state = match step {
            Step::Progress(p) => State::Loading(p),
            Step::Done(Ok(done)) => {
                let (loaded, other) = *done;
                State::Ready(Rc::new(Ready { loaded, tracks: Default::default(), graphics: std::cell::RefCell::new(other.into_iter().collect()), runtime: false.into() }))
            }
            Step::Done(Err(why)) => {
                crate::errors::log(&format!("loading {} from {}", entry.id, dir.display()), &why);
                State::Failed
            }
        };
    }
}

/// The folder the app kept its games' asset packs in before it extracted their ROMs at each start (`packs/` in the data
/// folder: a pack a game and recipe, `exe6-<fingerprint>`, beside `.new` and `.old`): nothing reads it now, so each
/// pack in it goes (a folder with a pack's manifest or stamp in it), and the folder with them once it is empty, to
/// give the disk space back. In the browser that frees the page's storage of them too. What fails is logged.
fn remove_packs() {
    let dir = crate::paths::data().join("packs");
    let Ok(read) = saito_files::read_dir(&dir) else { return };
    let mut removed = 0;
    for entry in read.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let pack = ["content.toml", "stamp.toml"].iter().any(|f| saito_files::is_file(path.join(f)));
        if !(saito_files::is_dir(&path) && (pack || name == ".new" || name == ".old")) {
            continue;
        }
        match saito_files::remove_dir_all(&path) {
            Ok(()) => removed += 1,
            Err(why) => crate::errors::log(&format!("removing the old pack {}", path.display()), &why),
        }
    }
    if saito_files::read_dir(&dir).is_ok_and(|mut r| r.next().is_none()) {
        let _ = saito_files::remove_dir(&dir);
    }
    if removed > 0 {
        crate::errors::log("removing the old packs", &format_args!("{removed} removed from {} (the games' ROMs are extracted as they load)", dir.display()));
    }
}

/// The state of game `id` in `list`, if its content is being downloaded.
fn waiting<'a>(list: &'a mut [Entry], id: &str) -> Option<&'a mut State> {
    list.iter_mut().find(|e| e.id == id && matches!(e.state, State::Downloading(_))).map(|e| &mut e.state)
}

/// Read game `id`'s content in directory `dir` on a thread of its own, with its recipe and the background pool as
/// the store has it now (`game::read_content`), for the window's thread to hear: as one of the games
/// ([`Games::content_read`]), or as `other` content of it ([`Games::other_read`]).
fn spawn_read(id: &str, dir: &Path, other: bool) {
    let (id, dir) = (id.to_string(), dir.to_path_buf());
    let pool = crate::contents::pool();
    let name = format!("reading {id}");
    let started = saito_threads::spawn(&name, move || {
        let read = game::read_content(Some(&dir), &id, &pool).map(Box::new).map_err(|e| format!("{e}\n{}", e.report));
        let _ = slint::invoke_from_event_loop(move || {
            crate::with_app(|app| match other {
                false => app.shell.games.content_read(&id, &dir, read),
                true => app.shell.games.other_read(&dir, read),
            })
        });
    });
    if let Err(why) = started {
        crate::errors::log(&format!("starting {name}"), &why);
    }
}

/// Read game `id`'s parts on a thread of their own, as `options` say, to be shown in `lang`, telling `tell` each
/// part's end and then the game: what it plays checked against what it is published as. Its content as it was read
/// before (`read`, with the background pool `options` have) is gone on from; else it is read first.
fn spawn_load(
    id: &str,
    lang: &str,
    options: game::Options,
    read: Option<Box<ContentLoaded>>,
    background: bool,
    tell: impl Fn(Step) + Send + Sync + 'static,
) {
    let (id, lang) = (id.to_string(), lang.to_string());
    let name = format!("loading {id}");
    let work = move || {
        let loaded = (|| {
            let said = |e: game::LoadError| format!("{e}\n{}", e.report);
            let read = read.filter(|r| r.pool() == options.pool);
            let mut loading = match read {
                Some(read) => game::Loading::with_content(*read, options),
                None => game::Loading::new(&id, options),
            };
            while loading.step().map_err(said)? {
                tell(Step::Progress(loading.fraction() * READ * 0.9));
            }
            let loaded = loading.finish().expect("every part is loaded");
            // What it plays is what it is published as (a stored bundle's, the first time it is loaded).
            crate::contents::verify(&loaded.game.dir, loaded.game.content.hash())?;
            // The language shown, where the content has it and it isn't its own.
            let other = (lang != locale::OWN && locale::languages(&loaded.game.dir).iter().any(|l| *l == lang)).then(|| loaded.game.graphics(&lang));
            let other = match other {
                Some(Ok(graphics)) => Some((lang.clone(), graphics)),
                Some(Err(e)) => {
                    crate::errors::log(&format!("loading {id} in {lang}"), &format_args!("{e}\n{}", e.report));
                    None
                }
                None => None,
            };
            Ok((loaded, other))
        })();
        tell(Step::Done(loaded.map(Box::new)));
    };
    let started = if background {
        saito_threads::spawn_background(&name, work)
    } else {
        saito_threads::spawn(&name, work)
    };
    if let Err(why) = started {
        crate::errors::log(&format!("starting {name}"), &why);
    }
}

impl Games {
    /// What game `id` loads with: its content directory (`other`'s, other content of it, else its own); its ROMs,
    /// and the other games' whose backgrounds the background pool may draw from, from the source found; the
    /// background pool, every game's, each from its own content.
    fn options(&self, id: &str, other: Option<&Path>) -> game::Options {
        let entry = match other {
            Some(dir) => self.others.iter().find(|e| e.content == dir),
            None => self.get(id),
        };
        let content = entry.map(|e| e.content.clone());
        let pool = crate::contents::pool();
        let vol_file = saito_extract::hd_art::vol_file_for_game(id).unwrap_or(saito_extract::hd_art::VOL2_FILE);
        let hd_art_fallback = self
            .source
            .as_ref()
            .and_then(|s| s.vol_dat_for_game(id))
            .or_else(|| Some(copies().join(vol_file)));
        // Each recipe selects its own ROMs. The background pool needs the whole source,
        // including the collection alongside a standalone DS image. Only legacy replays
        // require a single mount (roms_for).
        let roms = self.source.clone();
        game::Options { roms, content, pool, hd_art_fallback, ..game::Options::default() }
    }

    /// A part of `id`'s loading ended: how far it is now, or the game (or why there is none: to the log).
    pub fn step(&mut self, id: &str, step: Step) {
        let Some(entry) = self.list.iter_mut().find(|e| e.id == id) else { return };
        // A removed image can still have a worker finishing its last read.
        // Keep the new availability even if another image was selected in the meantime.
        if entry.reload_pending && !matches!(entry.state, State::Loading(_)) {
            if matches!(step, Step::Done(_)) {
                entry.reload_pending = false;
            }
            return;
        }
        entry.state = match step {
            Step::Progress(p) => State::Loading(p),
            Step::Done(_) if entry.reload_pending => {
                entry.reload_pending = false;
                State::NotLoaded
            }
            Step::Done(Ok(done)) => {
                let (loaded, other) = *done;
                self.music_revision += 1;
                State::Ready(Rc::new(Ready { loaded, tracks: Default::default(), graphics: std::cell::RefCell::new(other.into_iter().collect()), runtime: false.into() }))
            }
            Step::Done(Err(why)) => {
                crate::errors::log(&format!("loading {id}"), &why);
                // (A bundle that wasn't what it is published as is out of the store: the game's newest is
                // another, which it loads instead. Else it can't be played.)
                if crate::contents::dir(id).is_some_and(|dir| dir != entry.content) {
                    self.retarget(id);
                    return;
                }
                self.notices.push(Notice::LoadFailed(id.to_string()));
                State::Failed
            }
        };
    }

    /// Game `id` plays from its content as it is now (`crate::contents::dir`: the newest bundle of its line): its
    /// entry is pointed at it and its recipe, to be loaded again. True if its content changed. A game the list
    /// hadn't yet (its first content arrived) is added.
    pub fn retarget(&mut self, id: &str) -> bool {
        // Detaching an image changes availability before its worker exits. Replacing
        // the entry now would lose the flag that discards that worker's callbacks.
        if self.get(id).is_some_and(|e| e.reload_pending) {
            if !self.arrived.iter().any(|queued| queued == id) {
                self.arrived.push(id.to_owned());
            }
            return false;
        }
        let Some(content) = crate::contents::dir(id) else { return false };
        if self.get(id).is_some_and(|e| e.content == content) {
            return false;
        }
        spawn_read(id, &content, false);
        let entry = Entry { id: id.to_string(), state: State::Reading, content, recipe: None, read: None, reload_pending: false };
        match self.list.iter_mut().find(|e| e.id == id) {
            Some(old) => *old = entry,
            None => {
                self.list.push(entry);
                self.list.sort_by(|a, b| a.id.cmp(&b.id));
            }
        }
        // (Its ROMs looked for in the source found, else looked for now.)
        self.seek_source();
        true
    }

    /// Game `id` loaded again, on its content as it is now and the background pool as it is now (every game's
    /// newest, which the pool is read from as the game loads): pointed at its newest content where that changed
    /// ([`Games::retarget`]), else its parts read again.
    pub fn reload(&mut self, id: &str) {
        if self.retarget(id) {
            return;
        }
        self.reload_where(|entry_id| entry_id == id);
    }

    /// Newer content of game `id` arrived in the store: a game that isn't loaded or loading plays from it at once
    /// ([`Games::retarget`]); one that is, from when [`Games::apply_arrived`] says.
    pub fn arrived(&mut self, id: &str) {
        match self.get(id).map(|e| &e.state) {
            Some(State::Ready(_) | State::Loading(_)) => {
                if !self.arrived.iter().any(|a| a == id) {
                    self.arrived.push(id.to_string());
                }
            }
            _ => {
                self.retarget(id);
            }
        }
    }

    /// The games whose content arrived while they were loaded play from it now (the main menu shows, nothing over
    /// it: no match is being played, made or watched): each is loaded again when it is next shown. Those whose
    /// content changed. (One still loading waits for its end.)
    pub fn apply_arrived(&mut self) -> Vec<String> {
        let mut changed = Vec::new();
        for id in std::mem::take(&mut self.arrived) {
            if matches!(self.get(&id).map(|e| &e.state), Some(State::Loading(_))) {
                self.arrived.push(id);
            } else if self.retarget(&id) {
                changed.push(id);
            }
        }
        changed
    }

    /// Download the games' content, on the window's loop: the catalog of games read first, once a run
    /// (`crate::contents::fetch_catalog`), then each game's newest bundle where the store hasn't it
    /// (`crate::contents::fetch_newest`), one after the other, the one shown first: every game the store has no
    /// content of, whatever the settings say, and, with `newer` (Settings' "Check for updates"), each game that has
    /// some, where its index has a newer revision. Once one of them has failed, those left fail with it, asked of
    /// no site: a network that reaches none of them is said at once, not after every one has waited its turn (each
    /// up to `http::CONNECT_WAIT`). Development's content downloads nothing.
    pub fn download(&mut self, newer: bool) {
        if crate::contents::development() || !crate::contents::has_catalog() {
            return;
        }
        let read_catalog = !std::mem::replace(&mut self.catalog_asked, true);
        let mut downloads = self.downloads.borrow_mut();
        downloads.newer |= newer;
        for e in &self.list {
            if matches!(e.state, State::Downloading(_)) || (newer && !e.content.as_os_str().is_empty()) {
                downloads.enqueue(&e.id);
            }
        }
        if downloads.running || (downloads.queue.is_empty() && !read_catalog) {
            return;
        }
        downloads.running = true;
        downloads.reading_catalog = read_catalog;
        drop(downloads);
        let shared = self.downloads.clone();
        let started = slint::spawn_local(async move {
            // (What failed first: the others are given up with it.)
            let mut failed = None;
            if read_catalog {
                let read = crate::contents::fetch_catalog().await;
                let mut downloads = shared.borrow_mut();
                match &read {
                    Ok(games) => {
                        for game in games {
                            if crate::contents::dir(game).is_none() || downloads.newer {
                                downloads.enqueue(game);
                            }
                        }
                    }
                    Err(why) => failed = Some(format!("the catalog of games couldn't be read ({why})")),
                }
                downloads.catalog = Some(read);
                downloads.reading_catalog = false;
            }
            loop {
                let Some(game) = shared.borrow_mut().queue.pop_front() else { break };
                let done = match &failed {
                    Some(why) => Err(format!("not asked: {why}")),
                    None => {
                        let (told, id) = (shared.clone(), game.clone());
                        let done = crate::contents::fetch_newest(&game, move |p| told.borrow_mut().progress = Some((id.clone(), p))).await;
                        if let Err(why) = &done {
                            failed = Some(format!("{game}'s couldn't be downloaded ({why})"));
                        }
                        done
                    }
                };
                shared.borrow_mut().done.push((game, done));
            }
            shared.borrow_mut().running = false;
        });
        if let Err(why) = started {
            crate::errors::log("downloading the games' content", &why);
            let mut downloads = self.downloads.borrow_mut();
            downloads.running = false;
            downloads.reading_catalog = false;
            let why = format!("the download couldn't start: {why}");
            if read_catalog {
                downloads.catalog = Some(Err(why.clone()));
            }
            let failed: Vec<String> = downloads.queue.drain(..).collect();
            downloads.done.extend(failed.into_iter().map(|game| (game, Err(why.clone()))));
        }
    }

    /// The catalog of games is being read, and no game is known yet: there is nothing to show but that.
    pub fn reading_catalog(&self) -> bool {
        self.list.is_empty() && self.downloads.borrow().reading_catalog
    }

    /// No game has content, and none can have, and why: none is published for this line yet (true), or the
    /// catalog couldn't be read and none was kept, or every game's download failed (false).
    pub fn no_content(&self) -> Option<bool> {
        if self.reading_catalog() {
            return None;
        }
        if self.list.is_empty() {
            return self.catalog_failed.then_some(false);
        }
        let mut unpublished = true;
        for e in &self.list {
            match e.state {
                State::NoContent { unpublished: not_yet } => unpublished &= not_yet,
                _ => return None,
            }
        }
        Some(unpublished)
    }

    /// What the downloads did since the last frame: how far the game being downloaded is; a game whose content
    /// arrived plays from it ([`Games::arrived`]); one with no content whose download failed has none (the player
    /// is told), and one that has some keeps it (the log says why); one with none published for the line yet has
    /// none (the loading screen says so where no game has any).
    pub fn poll_downloads(&mut self) {
        let (catalog, progress, done) = {
            let mut downloads = self.downloads.borrow_mut();
            (downloads.catalog.take(), downloads.progress.take(), std::mem::take(&mut downloads.done))
        };
        // The catalog's games this app plays: each one the list hasn't yet is to be downloaded (the future has it
        // waiting), or has content already (the store kept it from a catalog of before).
        match catalog {
            Some(Ok(games)) => {
                for id in games {
                    if self.get(&id).is_some() {
                        continue;
                    }
                    if !self.retarget(&id) {
                        self.list.push(Entry { id, state: State::Downloading(0.0), content: PathBuf::new(), recipe: None, read: None, reload_pending: false });
                        self.list.sort_by(|a, b| a.id.cmp(&b.id));
                    }
                }
            }
            Some(Err(why)) => {
                crate::errors::log("reading the catalog of games", &why);
                self.catalog_failed = true;
            }
            None => {}
        }
        if let Some((id, p)) = progress
            && let Some(entry) = self.list.iter_mut().find(|e| e.id == id && matches!(e.state, State::Downloading(_)))
        {
            entry.state = State::Downloading(p);
        }
        for (id, done) in done {
            match done {
                Ok(crate::contents::Newest::Downloaded) => self.arrived(&id),
                Ok(crate::contents::Newest::Had) => {}
                Ok(crate::contents::Newest::Unpublished) => {
                    crate::errors::log(&format!("downloading {id}'s content"), &format_args!("none is published for saito {} yet", crate::contents::line()));
                    if let Some(state) = waiting(&mut self.list, &id) {
                        *state = State::NoContent { unpublished: true };
                    }
                }
                Err(why) => {
                    crate::errors::log(&format!("downloading {id}'s content"), &why);
                    if let Some(state) = waiting(&mut self.list, &id) {
                        *state = State::NoContent { unpublished: false };
                        self.notices.push(Notice::DownloadFailed(id));
                    }
                }
            }
        }
    }


    /// Whether `id`'s current loaded content has a runtime build in flight on a worker thread.
    pub fn is_loading_runtime(&self, id: &str) -> bool {
        let Some(ready) = self.read(id) else { return false };
        let ptr = Arc::as_ptr(ready.content()) as usize;
        self.runtime_loading.get(id).is_some_and(|&p| p == ptr)
    }

    /// Whether any off-thread runtime build worker is currently running.
    pub fn any_loading_runtime(&self) -> bool {
        self.runtime_loading_count > 0
    }

    /// Start building `id`'s Luau runtime on a worker thread so the UI thread never blocks (`S-405`).
    /// Reuses an already-cached runtime on this thread immediately (e.g. after asset-only reloads).
    /// Returns `true` if `id` is now ready or a worker was spawned; returns `false` if not yet read,
    /// already in flight, or threading is unavailable (callers may fall back to [`Games::load_runtime`]).
    ///
    /// `told` receives `Some(result)` on normal completion, or `None` if the worker aborted before
    /// finishing so callers can clear in-flight tracking and recover.
    pub fn prewarm_runtime(
        &mut self,
        id: &str,
        background: bool,
        told: impl Fn(String, Arc<Content>, Option<Result<saito_frontend::preload::PreparedRuntime, String>>) + Send + Sync + 'static,
    ) -> bool {
        let Some(ready) = self.read(id) else { return false };
        if ready.runtime.get() {
            return true;
        }
        // Asset-only reloads (e.g. attaching EXE5DS ROM or HD chip art) create a new `Ready`
        // for the same `ContentHash`; reuse the thread-local VM immediately without rebuilding.
        if saito_frontend::preload::is_runtime_loaded(ready.content()) {
            ready.runtime.set(true);
            return true;
        }
        if self.is_loading_runtime(id) {
            return false;
        }
        let content = Arc::clone(ready.content());
        let ptr = Arc::as_ptr(&content) as usize;
        let named = id.to_string();
        let thread_name = format!("runtime {id}");
        let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        struct FinishGuard<F: Fn(String, Arc<Content>, Option<Result<saito_frontend::preload::PreparedRuntime, String>>) + Send + Sync + 'static> {
            state: Option<(String, Arc<Content>, F)>,
            cancelled: Arc<std::sync::atomic::AtomicBool>,
        }
        impl<F: Fn(String, Arc<Content>, Option<Result<saito_frontend::preload::PreparedRuntime, String>>) + Send + Sync + 'static> Drop for FinishGuard<F> {
            fn drop(&mut self) {
                if let Some((id, content, told)) = self.state.take() {
                    let cancelled = Arc::clone(&self.cancelled);
                    let _ = slint::invoke_from_event_loop(move || {
                        if !cancelled.load(std::sync::atomic::Ordering::Acquire) {
                            told(id, content, None);
                        }
                    });
                }
            }
        }
        let mut guard = FinishGuard { state: Some((named, content, told)), cancelled: Arc::clone(&cancelled) };
        let work = move || {
            let result = {
                let (_, content, _) = guard.state.as_ref().expect("guard alive");
                saito_frontend::preload::prepare_runtime(content)
            };
            if let Some((id, content, told)) = guard.state.take() {
                let _ = slint::invoke_from_event_loop(move || told(id, content, Some(result)));
            }
        };
        let started = if background {
            saito_threads::spawn_background(&thread_name, work)
        } else {
            saito_threads::spawn(&thread_name, work)
        };
        match started {
            Ok(()) => {
                self.runtime_loading.insert(id.to_string(), ptr);
                self.runtime_loading_count += 1;
                true
            }
            Err(why) => {
                cancelled.store(true, std::sync::atomic::Ordering::Release);
                crate::errors::log(&format!("starting {thread_name}"), &why);
                false
            }
        }
    }

    /// Install an off-thread runtime built by [`Games::prewarm_runtime`] onto this (window) thread.
    /// Silently discards stale completions if `id` was reloaded or already initialized in the meantime,
    /// and clears in-flight state if the worker aborted (`result == None`) without failing the game.
    pub fn finish_runtime(
        &mut self,
        id: &str,
        content: &Arc<Content>,
        result: Option<Result<saito_frontend::preload::PreparedRuntime, String>>,
    ) -> bool {
        self.runtime_loading_count = self.runtime_loading_count.saturating_sub(1);
        let ptr = Arc::as_ptr(content) as usize;
        if self.runtime_loading.get(id).is_some_and(|&p| p == ptr) {
            self.runtime_loading.remove(id);
        }
        let Some(result) = result else {
            return false;
        };
        let Some(ready) = self.read(id) else { return false };
        if !Arc::ptr_eq(ready.content(), content) {
            return false;
        }
        if ready.runtime.get() {
            return true;
        }
        match result {
            Ok(prepared) => {
                saito_frontend::preload::install_runtime(prepared);
                ready.runtime.set(true);
            }
            Err(why) => {
                crate::errors::log(&format!("loading {id}'s runtime"), &why);
                if let Some(entry) = self.list.iter_mut().find(|e| e.id == id) {
                    entry.state = State::Failed;
                }
                self.notices.push(Notice::LoadFailed(id.to_string()));
            }
        }
        ready.runtime.get()
    }

    /// Load `id`'s runtime on this thread, the window's, if its parts are read and it hasn't it: about a
    /// second, the window still. True if the game is ready after it.
    pub fn load_runtime(&mut self, id: &str) -> bool {
        let Some(ready) = self.read(id) else { return false };
        if ready.runtime.get() {
            return true;
        }
        match saito_frontend::preload::runtime(ready.content()) {
            Ok(_) => ready.runtime.set(true),
            Err(why) => {
                crate::errors::log(&format!("loading {id}'s runtime"), &why);
                if let Some(entry) = self.list.iter_mut().find(|e| e.id == id) {
                    entry.state = State::Failed;
                }
                self.notices.push(Notice::LoadFailed(id.to_string()));
            }
        }
        ready.runtime.get()
    }

    /// Something the player hasn't been told of yet (a game that couldn't be loaded, no Legacy Collection to read
    /// the games' ROMs from, one that lacks some): each is given once. (Why is in the log.)
    pub fn take_notice(&mut self) -> Option<Notice> {
        (!self.notices.is_empty()).then(|| self.notices.remove(0))
    }

    /// Load every read game's graphics in `lang`, each on a thread, where they aren't loaded: `told` gets
    /// each game's on the window's thread ([`Games::language`] keeps them).
    pub fn load_language(&self, lang: &str, told: impl Fn(String, String, Graphics) + Send + Sync + 'static) {
        let told = Arc::new(told);
        for entry in &self.list {
            let State::Ready(ready) = &entry.state else { continue };
            if ready.has_language(lang) {
                continue;
            }
            let (id, lang, game, told) = (entry.id.clone(), lang.to_string(), ready.loaded.game.clone(), told.clone());
            let name = format!("loading {id} in {lang}");
            let started = saito_threads::spawn(&name.clone(), move || match game.graphics(&lang) {
                Ok(graphics) => {
                    let _ = slint::invoke_from_event_loop(move || told(id, lang, graphics));
                }
                Err(e) => crate::errors::log(&name, &format_args!("{e}\n{}", e.report)),
            });
            if let Err(why) = started {
                crate::errors::log("starting a language's loading", &why);
            }
        }
    }

    /// `id`'s graphics in `lang`, loaded.
    pub fn language(&mut self, id: &str, lang: &str, graphics: Graphics) {
        if let Some(ready) = self.read(id) {
            ready.graphics.borrow_mut().insert(lang.to_string(), graphics);
        }
    }
}

/// Names in a language: its strings table's where it has them, else the
/// content's own, else the definition's key; one line (a two-line name
/// joined; the games' stacked marks, EX and DS, as their letters).
pub struct Names<'a> {
    pub content: &'a Content,
    pub strings: Option<&'a saito_battle::content::strings::Strings>,
}

// (The screens that show chips, forms and cards aren't built yet: what they will call isn't called.)
#[allow(dead_code)]
impl<'a> Names<'a> {
    /// The names of `content` in `graphics`'s language.
    pub fn of(content: &'a Content, graphics: &'a Graphics) -> Names<'a> {
        Names { content, strings: graphics.strings.as_deref() }
    }

    fn line(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        for c in s.chars() {
            match (c, saito_render::vfont::stacked_letters(c)) {
                ('\n', _) => out.push(' '),
                (_, Some(letters)) => out.extend(letters),
                (c, None) => out.push(c),
            }
        }
        out
    }

    /// A name by `key` from the language's table, else the content's, else
    /// the key, on one line.
    fn pick(&self, key: &str, get: impl Fn(&Strings, &str) -> Option<String>) -> String {
        self.found(key, get).unwrap_or_else(|| saito_match::ids::local(key).to_string())
    }

    /// A name by `key` from the language's table, else the content's, on one line; none if neither has one.
    fn found(&self, key: &str, get: impl Fn(&Strings, &str) -> Option<String>) -> Option<String> {
        self.strings.and_then(|s| get(s, key)).or_else(|| get(&self.content.strings, key)).map(|s| Names::line(&s))
    }

    pub fn navi(&self, navi: saito_content_api::NaviHandle) -> String {
        self.pick(&self.content.defs.navi(navi).key, |s, k| s.navi(k).and_then(|n| n.name.clone()))
    }

    /// A navi's whole name, where the game's is cut short to its 8 letters ("MagnetMan" for "MagnetMn"): the
    /// language's table's (its whole name, else its name), else the content's.
    pub fn navi_long(&self, navi: saito_content_api::NaviHandle) -> String {
        self.pick(&self.content.defs.navi(navi).key, |s, k| s.navi(k).and_then(|n| n.long_name.clone().or_else(|| n.name.clone())))
    }

    pub fn chip(&self, chip: saito_content_api::ChipHandle) -> String {
        self.pick(&self.content.defs.chip(chip).key, |s, k| s.chip(k).and_then(|n| n.name.clone()))
    }

    /// A chip's description in the language shown, on one line; empty where the strings have none.
    pub fn chip_description(&self, chip: saito_content_api::ChipHandle) -> String {
        let key = &self.content.defs.chip(chip).key;
        let get = |s: &Strings| s.chip(key).and_then(|c| c.description.clone());
        self.strings.and_then(get).or_else(|| get(&self.content.strings)).map(|d| one_line(&d)).unwrap_or_default()
    }

    pub fn form(&self, form: saito_content_api::FormHandle) -> String {
        self.pick(&self.content.defs.form(form).key, |s, k| s.form(k).and_then(|n| n.name.clone()))
    }

    /// A form's description in the language shown, on one line; empty where the strings have none.
    pub fn form_description(&self, form: saito_content_api::FormHandle) -> String {
        let key = &self.content.defs.form(form).key;
        let get = |s: &Strings| s.form(key).and_then(|f| f.description.clone());
        self.strings.and_then(get).or_else(|| get(&self.content.strings)).map(|d| one_line(&d)).unwrap_or_default()
    }

    /// A background's name as a list shows it, any game's (the background pool's): its game's name and its own,
    /// its area's as that game's menus name it ("BN4 ACDC Area": `crate::backgrounds::name`).
    pub fn background(&self, background: saito_battle::content::BackgroundId) -> String {
        self.content.background_of(background).map(|(game, name)| crate::backgrounds::name(game, name)).unwrap_or_default()
    }

    /// An entry of one of the game's collections (a card, a program).
    pub fn entry(&self, entry: saito_content_api::EntryHandle) -> String {
        let d = self.content.defs.entry(entry);
        self.pick(d.id(), |s, k| s.entry(&d.collection, k).and_then(|c| c.name.clone()))
    }

    /// An entry's description, its lines as the game's box breaks them;
    /// none where the strings have none.
    pub fn description(&self, entry: saito_content_api::EntryHandle) -> Option<String> {
        let d = self.content.defs.entry(entry);
        let get = |s: &Strings| s.entry(&d.collection, d.id()).and_then(|x| x.description.clone());
        self.strings.and_then(get).or_else(|| get(&self.content.strings))
    }

    /// Key `key` of the game's text table `table`, on one line; none where
    /// neither the language's strings nor the content's have it.
    pub fn text(&self, table: &str, key: &str) -> Option<String> {
        self.strings.and_then(|s| s.text(table, key)).or_else(|| self.content.strings.text(table, key)).map(Names::line)
    }

    /// Key `key` of the game's text table `table`, preserving explicit `\n` line breaks.
    pub fn multiline_text(&self, table: &str, key: &str) -> Option<String> {
        self.strings.and_then(|s| s.text(table, key)).or_else(|| self.content.strings.text(table, key)).map(str::to_string)
    }

    /// A definition of a registry, by its handle.
    pub fn def(&self, registry: saito_content_api::Registry, h: u16) -> String {
        use saito_content_api::Registry;
        match registry {
            Registry::Chip => self.chip(saito_content_api::ChipHandle(h)),
            Registry::Form => self.form(saito_content_api::FormHandle(h)),
            Registry::Navi => self.navi(saito_content_api::NaviHandle(h)),
            Registry::Entry => self.entry(saito_content_api::EntryHandle(h)),
            _ => saito_match::ids::key_of(self.content, registry, h).map_or_else(|| h.to_string(), |k| saito_match::ids::local(k).to_string()),
        }
    }
}

#[allow(dead_code)]
/// A description's lines as one: a space where a break falls between two
/// non-whitespace ASCII characters (`MegaBstr\nAttck +1`), none between
/// others (Japanese/Chinese lines run on: `ロックバスターの\n攻撃力が1アップ!`).
/// A locale entry that wants a clause-break space in single-line UI can place
/// a trailing ASCII space before `\n` (`对敌人展开陷阱 \n将剑攻击挡下反击！`);
/// in-battle multiline boxes strip trailing line spaces while `one_line` keeps
/// the single space without doubling it.
pub fn one_line(d: &str) -> String {
    let chars: Vec<char> = d.chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if c != '\n' {
            out.push(c);
        } else if i > 0
            && chars[i - 1].is_ascii()
            && !chars[i - 1].is_ascii_whitespace()
            && chars.get(i + 1).is_some_and(|n| n.is_ascii() && !n.is_ascii_whitespace())
        {
            out.push(' ');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doja_environment_prefers_explicit_files_then_the_jar_folder() {
        use doja_compat::Game::{Pon, Lon};
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("PoN/sp/PoN.sp");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, []).unwrap();
        let roots = std::env::join_paths([tmp.path().join("other"), tmp.path().to_owned()]).unwrap();
        let env = |key: &str| (key == "SAITO_ROMS").then(|| roots.clone());
        assert_eq!(doja_env(Pon, env), Some((path.clone(), "SAITO_ROMS")));
        assert_eq!(doja_env(Lon, env), None);
        let specific = |key: &str| match key {
            "SAITO_JAR_ROMS" => Some(tmp.path().as_os_str().to_owned()),
            "SAITO_PON_SP" => Some("".into()),
            _ => env(key),
        };
        assert_eq!(doja_env(Pon, specific), Some((path, "SAITO_JAR_ROMS")));
        let explicit = |key: &str| if key == "SAITO_PON_SP" { Some("manual.sp".into()) } else { specific(key) };
        assert_eq!(doja_env(Pon, explicit), Some(("manual.sp".into(), "SAITO_PON_SP")));
    }

    /// `one_line` joins ASCII word breaks with a space, runs CJK lines together by default,
    /// and preserves explicit trailing-space clause breaks without doubling spaces.
    #[test]
    fn one_line_joins_and_preserves_clause_spaces() {
        assert_eq!(one_line("MegaBstr\nAttck +1"), "MegaBstr Attck +1");
        assert_eq!(one_line("ロックバスターの\n攻撃力が1アップ!"), "ロックバスターの攻撃力が1アップ!");
        assert_eq!(one_line("攻击前方\n1个敌人的\n加农炮"), "攻击前方1个敌人的加农炮");
        assert_eq!(one_line("对敌人展开陷阱 \n将剑攻击挡下反击！"), "对敌人展开陷阱 将剑攻击挡下反击！");
        assert_eq!(one_line("一定时间内 \nHP+100"), "一定时间内 HP+100");
        assert_eq!(one_line("Hits enemy \nand stuns"), "Hits enemy and stuns");
    }

    /// A game whose load fails is no longer one to play, and is given once for the player to be told of; the
    /// others stay.
    #[test]
    fn a_game_that_fails_to_load_is_told_once() {
        let entry = |id: &str| Entry::of(id, State::Loading(0.5));
        let mut games = Games::of(vec![entry("first"), entry("second")]);
        assert_eq!(games.take_notice(), None);
        games.step("second", Step::Done(Err("its assets name no such sprite".into())));
        assert_eq!(games.playable(), ["first"]);
        assert_eq!(games.take_notice(), Some(Notice::LoadFailed("second".into())));
        assert_eq!(games.take_notice(), None);
        games.step("first", Step::Progress(0.7));
        assert_eq!((games.playable(), games.take_notice()), (vec!["first".to_string()], None));
    }

    impl Entry {
        /// Game `id` in `state`, with no content or recipe of its own.
        fn of(id: &str, state: State) -> Entry {
            Entry { id: id.to_string(), state, content: PathBuf::new(), recipe: None, read: None, reload_pending: false }
        }
    }

    impl Games {
        fn with(mut self, list: Vec<Entry>) -> Games {
            self.list = list;
            self
        }

        /// Games of `list`, with no ROMs found yet.
        fn of(list: Vec<Entry>) -> Games {
            Games::read_of(Vec::new()).with(list)
        }
    }

    #[test]
    fn extra_gba_private_copy_preserves_unrelated_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("exe45.gba");
        std::fs::write(&path, b"user data").unwrap();
        assert!(EXE45.keep(&dir.path().join("picked.gba"), dir.path()).is_err());
        if let Some(rom) = EXE45.configured(None) {
            let saved = EXE45.keep(&rom, dir.path()).unwrap();
            assert_ne!(saved, path);
            EXE45.validate(&saved).unwrap();
            assert_eq!(EXE45.keep(&rom, dir.path()).unwrap(), saved);
        }
        assert_eq!(std::fs::read(path).unwrap(), b"user data");
    }

    #[test]
    fn extra_gba_without_a_collection_keeps_nearby_discovery_available() {
        let mut games = Games::of(Vec::new());
        let recipe = games.recipe_of("exe6", &read("exe6").unwrap());
        games.list.push(Entry { recipe, ..Entry::of("exe6", State::NoRoms) });
        // Audio-only extra GBA (EXEGP) must not become a standalone ROM source or block Nearby.
        games.replace_extra_gba(EXEGP, Some(format!("{}.gba", EXEGP.game).into()));
        assert!(games.with_extra_gba(None).is_none());
        assert!(games.rom_source().is_none());
        assert!(games.without_roms());
        assert!(games.media_source().is_some());

        // EXE4.5 acts as a standalone playable ROM source only when EXE4.5 is enabled.
        games.replace_extra_gba(EXE45, Some(format!("{}.gba", EXE45.game).into()));
        let exe45_playable = crate::contents::exe45_enabled();
        assert_eq!(games.with_extra_gba(None).is_some(), exe45_playable);
        assert_eq!(games.rom_source().is_some(), exe45_playable);
        assert_eq!(games.without_roms(), !exe45_playable);
        assert!(games.media_source().is_some());

        let oss = PathBuf::from("oss.nds");
        games.source = games.with_extra_gba(Some(RomSource::Files(vec![oss.clone()])));
        games.clear_oss(&oss);
        assert_eq!(games.without_roms(), !exe45_playable);
        assert_eq!(games.rom_source().is_some(), exe45_playable);
        assert!(games.media_source().is_some());
        games.replace_extra_gba_with_fallback(EXE45, None, None);
        assert!(games.without_roms(), "GP media alone must still allow Nearby discovery after clearing EXE4.5");
        assert!(games.media_source().is_some());
        games.replace_extra_gba_with_fallback(EXEGP, None, None);
        assert!(games.without_roms());
        assert!(games.media_source().is_none());
    }

    #[test]
    fn exe45_replace_extra_gba_handles_clear_and_failed_recovery() {
        let mut games = Games::of(vec![Entry::of(exe45_compat::ROOT, State::Failed)]);
        games.replace_extra_gba(EXE45, None);
        assert!(matches!(games.list[0].state, State::NoRoms));

        let temp = tempfile::tempdir().unwrap();
        let fake_rom = temp.path().join("br4j.gba");
        let mut header = vec![0u8; 0xC0];
        header[0xAC..0xB0].copy_from_slice(b"BR4J");
        std::fs::write(&fake_rom, &header).unwrap();
        games.list[0].state = State::Failed;
        // Keep an independent base so this fixture also works in builds with standalone EXE4.5 disabled.
        let base = RomSource::Collection(Install { data: temp.path().into(), archives: vec![] });
        games.source = Some(base.clone());
        games.replace_extra_gba(EXE45, Some(fake_rom.clone()));
        assert!(matches!(games.list[0].state, State::NotLoaded));

        games.list[0].state = State::Loading(0.4);
        games.replace_extra_gba_with_fallback(EXE45, None, None);
        games.step(EXE45.game, Step::Progress(0.9));
        assert!(matches!(games.list[0].state, State::NoRoms));
        assert!(games.list[0].reload_pending);
        assert_eq!(games.source, Some(base));
        games.replace_extra_gba(EXE45, Some(fake_rom));
        games.step(EXE45.game, Step::Done(Err("stale read".into())));
        assert!(matches!(games.list[0].state, State::NotLoaded));
        assert!(!games.list[0].reload_pending);
        assert_eq!(games.take_notice(), None);
    }

    #[test]
    #[ignore = "requires both SAITO_EXEGP_ROM (A89J) and SAITO_EXEGP_US_ROM (A89E)"]
    fn gp_region_switch_preserves_copies_and_restores_the_original_source() {
        let dir = tempfile::tempdir().unwrap();
        let jp = PathBuf::from(std::env::var_os(EXEGP.env).unwrap());
        let us = PathBuf::from(std::env::var_os("SAITO_EXEGP_US_ROM").unwrap());
        let saved_jp = EXEGP.keep(&jp, dir.path()).unwrap();
        let saved_us = EXEGP.keep(&us, dir.path()).unwrap();
        assert_ne!(saved_jp, saved_us);
        assert_eq!(EXEGP.keep(&us, dir.path()).unwrap(), saved_us);
        assert_eq!(EXEGP.read_checked(&saved_jp).unwrap(), std::fs::read(&jp).unwrap());
        assert_eq!(EXEGP.read_checked(&saved_us).unwrap(), std::fs::read(&us).unwrap());

        for (base, pick, active, inactive) in [(&jp, &saved_us, "A89E", "A89J"), (&us, &saved_jp, "A89J", "A89E")] {
            let mut games = Games::of(vec![]);
            let source = RomSource::Files(vec![base.clone()]);
            games.source = Some(source.clone());
            games.choose_extra_gba(EXEGP, pick).unwrap();
            let selected = games.rom_source().unwrap();
            assert!(selected.find(&[active.into()]).is_ok());
            assert!(selected.find(&[inactive.into()]).is_err());
            assert_eq!(saito_extract::extract_extra_backgrounds(selected, EXEGP.game).unwrap().len(), 3);
            games.replace_extra_gba_with_fallback(EXEGP, None, Some(&source));
            assert_eq!(games.rom_source(), Some(&source));
        }
    }

    #[test]
    fn extra_gba_selection_is_independent_and_rejects_wrong_games() {
        let mut games = Games::of(vec![Entry::of("exe6", State::Loading(0.0))]);
        let temporary = tempfile::tempdir().unwrap();
        let bad = temporary.path().join("invalid.gba");
        std::fs::write(&bad, b"BR4J").unwrap();
        assert!(games.choose_extra_gba(EXE45, &bad).is_err());
        assert!(games.rom_source().is_none());
        games.configure_extra_gba(&BTreeMap::new());
        let Some(source) = games.look() else { return };
        for title in [EXE45, EXEGP] {
            if let Some(path) = title.configured(None) {
                assert_eq!(games.extra_gba_file(title), Some(path.as_path()));
                let bytes = title.read_checked(&path).unwrap();
                let code = std::str::from_utf8(&bytes[0xac..0xb0]).unwrap();
                let roms = source.find(&[code.into()]).unwrap();
                assert_eq!(roms[0].at, saito_extract::source::RomAt::File(path));
            }
        }
        let Ok(roms) = source.find(&["BR4J".into(), "A89J".into()]) else { return };
        let mut settings = BTreeMap::new();
        games.source = Some(source);
        for (title, rom) in [EXE45, EXEGP].into_iter().zip(roms) {
            let saito_extract::source::RomAt::File(path) = rom.at else { return };
            let picked = title.keep(&path, temporary.path()).unwrap();
            let saved = games.choose_extra_gba(title, &picked).unwrap();
            assert_eq!(saved, picked);
            settings.insert(title.code.to_string(), saved);
        }
        assert_eq!(games.extra_sound.len(), 2);
        assert!(games.list[0].reload_pending);
        assert_eq!(games.list.len(), 1);
        let before = games.rom_source().cloned();
        assert!(games.choose_extra_gba(EXEGP, &settings[EXE45.code]).is_err());
        assert_eq!(games.rom_source(), before.as_ref());
        let stored = crate::settings::Settings { extra_gba_roms: settings.clone(), ..Default::default() };
        let restored: crate::settings::Settings = toml::from_str(&toml::to_string(&stored).unwrap()).unwrap();
        let mut restarted = Games::of(vec![]);
        restarted.configure_extra_gba(&restored.extra_gba_roms);
        let source = restarted.look().unwrap();
        for title in [EXE45, EXEGP] {
            assert_eq!(restarted.extra_gba_file(title), Some(settings[title.code].as_path()));
            assert!(saito_extract::has_extra_bg_rom(&source, title.game));
            assert!(saito_extract::extract_extra_bgm_bank(&source, title.game).is_some());
        }
        games.clear_extra_gba(EXE45);
        assert_eq!(games.extra_gba_file(EXE45), EXE45.configured(None).as_deref());
        if let Some(path) = EXE45.configured(None) {
            assert_eq!(games.rom_source().unwrap().find(&["BR4J".into()]).unwrap()[0].at, saito_extract::source::RomAt::File(path));
            assert!(games.extra_sound(EXE45.game).is_some());
        }
        assert_eq!(games.extra_gba_file(EXEGP), Some(settings[EXEGP.code].as_path()));
        assert!(games.extra_sound(EXEGP.game).is_some());
        assert!(settings[EXE45.code].exists());
        games.clear_extra_gba(EXEGP);
        assert_eq!(games.extra_gba_file(EXEGP), EXEGP.configured(None).as_deref());
    }

    /// As the downloads go: the catalog's games the list hasn't are added, each to be downloaded (one whose
    /// content is there already plays it); the one being downloaded says how far it is; one whose download failed
    /// has no content, and is told the player once; and when no game has content, that is what the loading screen
    /// says. Until the catalog is read, with no game known, there is nothing to show but that.
    #[test]
    fn games_come_as_their_content_is_downloaded() {
        let mut games = Games::read_of(Vec::new());
        games.downloads.borrow_mut().reading_catalog = true;
        assert!(games.reading_catalog() && games.no_content().is_none());
        {
            let mut downloads = games.downloads.borrow_mut();
            downloads.reading_catalog = false;
            // (exe6 has content here, the repository's; "exe9" has none anywhere.)
            downloads.catalog = Some(Ok(vec!["exe6".into(), "exe9".into()]));
            downloads.progress = Some(("exe9".into(), 0.25));
        }
        games.poll_downloads();
        assert_eq!(games.list.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["exe6", "exe9"]);
        assert!(!matches!(games.get("exe6").unwrap().state, State::Downloading(_)), "its content is there");
        assert_eq!(games.progress("exe9"), 0.25);
        assert!(games.playable().contains(&"exe9".to_string()), "a game being downloaded can be stepped to");
        games.downloads.borrow_mut().done.push(("exe9".into(), Err("no connection".into())));
        games.poll_downloads();
        assert!(matches!(games.get("exe9").unwrap().state, State::NoContent { unpublished: false }));
        assert!(!games.playable().contains(&"exe9".to_string()));
        // (exe6's ROMs may or may not be found where this runs: a notice of that may come too.)
        let notices: Vec<Notice> = std::iter::from_fn(|| games.take_notice()).collect();
        let failed: Vec<&Notice> = notices.iter().filter(|n| matches!(n, Notice::DownloadFailed(_))).collect();
        assert_eq!(failed, [&Notice::DownloadFailed("exe9".into())], "{notices:?}");
        assert_eq!(games.no_content(), None, "exe6 has content");
        games.list.retain(|e| e.id == "exe9");
        assert_eq!(games.no_content(), Some(false), "it couldn't be downloaded");
        // (A game none of whose content is published for the line yet: none, and no notice; nothing but such games,
        // and the loading screen says it isn't out yet.)
        games.list.push(Entry::of("exe8", State::Downloading(0.0)));
        games.downloads.borrow_mut().done.push(("exe8".into(), Ok(crate::contents::Newest::Unpublished)));
        games.poll_downloads();
        assert!(matches!(games.get("exe8").unwrap().state, State::NoContent { unpublished: true }));
        assert!(!std::iter::from_fn(|| games.take_notice()).any(|n| matches!(n, Notice::DownloadFailed(_))));
        assert_eq!(games.no_content(), Some(false), "one couldn't be downloaded");
        games.list.retain(|e| e.id == "exe8");
        assert_eq!(games.no_content(), Some(true));
        // (The catalog that couldn't be read, and none kept: nothing to play.)
        let mut games = Games::read_of(Vec::new());
        games.downloads.borrow_mut().catalog = Some(Err("no connection".into()));
        games.poll_downloads();
        assert_eq!(games.no_content(), Some(false));
        assert!(games.list.is_empty());
    }

    #[test]
    fn gp_section_waits_for_the_initial_catalog_unless_explicitly_selected() {
        let mut games = Games::of(Vec::new());
        games.replace_extra_gba(EXEGP, Some("gp.gba".into()));
        games.downloads.borrow_mut().reading_catalog = true;
        assert_eq!(games.first_section(None), None);
        assert_eq!(games.first_section(Some("exe45")), None);
        assert_eq!(games.first_section(Some("exegp")).as_deref(), cfg!(gp_editor).then_some("exegp"));
        games.downloads.borrow_mut().reading_catalog = false;
        assert_eq!(games.first_section(None).as_deref(), cfg!(gp_editor).then_some("exegp"));
        games.list.push(Entry::of("exe45", State::NotLoaded));
        assert_eq!(games.first_section(Some("exe45")).as_deref(), Some("exe45"));
    }

    #[test]
    fn gp_section_is_independent_of_playable_games() {
        let mut games = Games::of(Vec::new());
        assert_eq!(games.first_section(None), None);
        games.replace_extra_gba(EXEGP, Some("gp.gba".into()));
        assert_eq!(games.first_section(None).as_deref(), cfg!(gp_editor).then_some("exegp"));
        assert!(games.playable().is_empty());
        games.list.push(Entry::of("exe45", State::NotLoaded));
        assert_eq!(games.first_section(None).as_deref(), Some("exe45"));
        assert_eq!(games.first_section(Some("exe45")).as_deref(), Some("exe45"));
        assert_eq!(games.sections(false), ["exe45"]);
        assert_eq!(games.first_choice(Some("exegp")).as_deref(), Some("exe45"));
        if cfg!(gp_editor) {
            assert_eq!(games.sections(true), ["exe45", "exegp"]);
            assert_eq!(games.first_section(Some("exegp")).as_deref(), Some("exegp"));
        } else {
            assert_eq!(games.sections(true), ["exe45"]);
            assert_eq!(games.first_section(Some("exegp")).as_deref(), Some("exe45"));
        }
    }

    #[test]
    fn game_cycle_ends_with_oss_even_when_loaded_first() {
        let ids = ["oss", "exe6", "exe3", "exe2", "exe5", "exe4", "exe1"];
        let games = Games::of(ids.iter().map(|id| Entry::of(id, State::Loading(0.5))).collect());
        assert_eq!(games.playable(), ["exe1", "exe2", "exe3", "exe4", "exe5", "exe6", "oss"]);
    }

    #[test]
    fn media_order_follows_series_order() {
        let order = ["exe1", "exe2", "exe3", "exe4", "exe45", "exe5", "exe6", "oss", "exegp", "exen1b", "exetm", "exews", "exepon", "exelon", "unknown"];
        for (index, id) in order.into_iter().enumerate() {
            assert_eq!(media_order(id), index, "{id}");
        }
    }

    #[test]
    fn preload_order_follows_pvp_popularity() {
        let order = ["exe6", "exe5", "exe4", "exe3", "exe2", "exe1", "oss", "exe45", "exegp", "unknown"];
        for (index, id) in order.into_iter().enumerate() {
            assert_eq!(preload_order(id), index, "{id}");
        }
    }

    #[test]
    fn sort_for_preload_prioritizes_recent_then_popularity() {
        let mut ids: Vec<String> = ["exe1", "exe2", "exe3", "exe4", "exe45", "exe5", "exe6", "oss", "exegp"]
            .into_iter()
            .map(String::from)
            .collect();
        sort_for_preload(&mut ids, &[]);
        assert_eq!(ids, ["exe6", "exe5", "exe4", "exe3", "exe2", "exe1", "oss", "exe45", "exegp"]);

        let recent = vec!["exe3".into(), "exe45".into(), "nonexistent".into(), "oss".into()];
        sort_for_preload(&mut ids, &recent);
        assert_eq!(ids, ["exe3", "exe45", "oss", "exe6", "exe5", "exe4", "exe2", "exe1", "exegp"]);
    }

    #[test]
    fn choose_and_clear_exen1b_validates_and_loads_audio_bank() {
        let mut games = Games::read_of(Vec::new());
        let bad_dir = tempfile::tempdir().unwrap();
        let bad_path = bad_dir.path().join("bad.wsc");
        std::fs::write(&bad_path, b"not a wsc rom").unwrap();
        assert!(games.choose_exen1b(&bad_path).is_err());
        assert!(games.extra_sound(EXEN1B.game).is_none());

        let Some(real_path) = std::env::var_os(EXEN1B.env).map(PathBuf::from) else { return };
        let saved = games.choose_exen1b(&real_path).expect("valid N1 Battle ROM");
        assert_eq!(saved, real_path);
        assert_eq!(games.exen1b_file(), Some(real_path.as_path()));
        let bank = games.extra_sound(EXEN1B.game).expect("loaded EXEN1B bank");
        for track in saito_extract::EXEN1B_BGM_TRACKS {
            assert!(bank.has_song(track.song_id), "missing {}", track.key);
            assert_eq!(bank.is_looping(track.song_id), Some(track.looping), "looping {}", track.key);
        }

        // ExtraWsc::keep must not reuse a different file occupying `exen1b.wsc`, and reuses an identical copy.
        let copy_dir = tempfile::tempdir().unwrap();
        let stale = copy_dir.path().join("exen1b.wsc");
        std::fs::write(&stale, b"stale-different-bytes").unwrap();
        let kept = EXEN1B.keep(&real_path, copy_dir.path()).unwrap();
        assert_ne!(kept, stale, "must not reuse a non-identical existing file");
        let kept_again = EXEN1B.keep(&real_path, copy_dir.path()).unwrap();
        assert_eq!(kept_again, kept, "must reuse an identical stowed copy");
    }

    #[test]
    fn choose_and_clear_exews_validates_and_loads_audio_bank() {
        let mut games = Games::read_of(Vec::new());
        let bad_dir = tempfile::tempdir().unwrap();
        let bad_path = bad_dir.path().join("bad.wsc");
        std::fs::write(&bad_path, b"not an exews rom").unwrap();
        assert!(games.choose_exews(&bad_path).is_err());
        assert!(games.extra_sound(EXEWS.game).is_none());

        let Some(real_path) = std::env::var_os(EXEWS.env).map(PathBuf::from) else { return };
        let saved = games.choose_exews(&real_path).expect("valid Rockman EXE WS ROM");
        assert_eq!(saved, real_path);
        assert_eq!(games.exews_file(), Some(real_path.as_path()));
        let bank = games.extra_sound(EXEWS.game).expect("loaded EXEWS bank");
        for track in saito_extract::EXEWS_BGM_TRACKS {
            assert!(bank.has_song(track.song_id), "missing {}", track.key);
            assert_eq!(bank.is_looping(track.song_id), Some(track.looping), "looping {}", track.key);
        }
        let catalog = crate::music::catalog(&games);
        assert!(catalog.iter().any(|e| e.game == EXEWS.game && e.song == "boss-battle" && e.is_battle_theme));
        assert!(catalog.iter().any(|e| e.game == EXEWS.game && e.song == "title-screen" && !e.looping));
    }

    #[test]
    fn choose_and_clear_exetm_validates_and_loads_audio_bank() {
        let mut games = Games::read_of(Vec::new());
        let bad_dir = tempfile::tempdir().unwrap();
        let bad_path = bad_dir.path().join("bad.rvz");
        std::fs::write(&bad_path, b"not a gamecube disc").unwrap();
        assert!(games.choose_exetm(&bad_path).is_err());
        assert!(games.extra_sound(EXETM.game).is_none());

        let Some(real_path) = std::env::var_os(EXETM.env).map(PathBuf::from) else { return };
        let saved = games.choose_exetm(&real_path).expect("valid Transmission image");
        assert_eq!(saved, real_path, "desktop RVZ/ISO must be linked in place without copying");
        assert_eq!(games.exetm_file(), Some(real_path.as_path()));
        let bank = games.extra_sound(EXETM.game).expect("loaded EXETM bank");
        for track in saito_extract::EXETM_BGM_TRACKS {
            if track.song_id == saito_audio::gcn::SONG_OPENING_VOCAL && !bank.has_song(track.song_id) {
                continue; // US/EU discs omit JP vocal attract movie
            }
            assert!(bank.has_song(track.song_id), "missing {}", track.key);
            assert_eq!(bank.is_looping(track.song_id), Some(track.looping), "looping {}", track.key);
        }
        let catalog = crate::music::catalog(&games);
        assert!(catalog.iter().any(|e| e.game == EXETM.game && e.song == "navi-battle" && e.is_battle_theme));
        assert!(catalog.iter().any(|e| e.game == EXETM.game && e.song == "credits" && !e.looping));

        // Verify next_pack_path skips an existing occupied file instead of overwriting it.
        let copy_dir = tempfile::tempdir().unwrap();
        let occupied = copy_dir.path().join("exetm.gcnbgm");
        std::fs::write(&occupied, b"existing").unwrap();
        assert_ne!(EXETM.next_pack_path(copy_dir.path()), occupied);

        games.clear_exetm();
        // Clearing with SAITO_EXETM_ROM set falls back to env; with env cleared it removes the bank.
        assert!(games.extra_sound(EXETM.game).is_some());
    }

    /// The game opened on is the one remembered if it can be played, else BN6, else the first that can; one whose
    /// ROMs aren't found can't.
    #[test]
    fn the_first_game_is_the_remembered_one_else_bn6() {
        let entry = |id: &str, state: State| Entry::of(id, state);
        let mut games = Games::of(vec![entry("exe4", State::NotLoaded), entry("exe5", State::NotLoaded), entry("exe6", State::NotLoaded)]);
        assert_eq!(games.first_choice(None).as_deref(), Some("exe6"));
        assert_eq!(games.first_choice(Some("exe5")).as_deref(), Some("exe5"));
        assert_eq!(games.first_choice(Some("exe3")).as_deref(), Some("exe6"));
        games.list[2].state = State::NoRoms;
        assert_eq!(games.first_choice(None).as_deref(), Some("exe4"));
    }

    /// Game `id` of the repository's content, read as the app reads it before it looks for the game's ROMs.
    fn read(id: &str) -> Result<Box<ContentLoaded>, String> {
        game::read_content(None, id, &[]).map(Box::new).map_err(|e| format!("{e}\n{}", e.report))
    }

    /// A game's recipe is its content's; a game whose recipe states a ROM a game listed before it states has none
    /// (two games can't have one ROM).
    #[test]
    fn two_games_cant_declare_one_rom() {
        let (five, six) = (read("exe5").unwrap(), read("exe6").unwrap());
        let mut games = Games::of(Vec::new());
        let recipe = games.recipe_of("exe6", &six).expect("exe6's recipe");
        assert_eq!(recipe.roms(), ["BR6E", "BR5E", "BR6J", "BR5J"]);
        games.list = vec![Entry { recipe: Some(recipe), ..Entry::of("other", State::NoRoms) }];
        assert!(games.recipe_of("exe6", &six).is_none(), "BR6E is other's");
        assert!(games.recipe_of("exe5", &five).is_some());
    }

    /// Each game's content is read before its ROMs are looked for (its recipe states them), and they are looked for
    /// once every game's content is read: what was read is kept for the game's load; content that doesn't read can't
    /// be played; a read of content the game no longer plays from is let go. A game read before the others is still
    /// one that may be played, and the one remembered is opened on (it was BN5, the last read, every time).
    #[test]
    fn the_roms_are_looked_for_once_every_games_content_is_read() {
        use saito_extract::source::testing::{archive, fake_rom};
        let install = tempfile::tempdir().unwrap();
        let roms: Vec<(String, Vec<u8>)> = ["BR6E", "BR5E", "BR6J", "BR5J"].iter().map(|c| (format!("{c}.srl"), fake_rom(c, 0x100))).collect();
        archive(&install.path().join("exe/data/exe6.dat"), &roms.iter().map(|(n, r)| (n.as_str(), r.as_slice())).collect::<Vec<_>>());
        let content = saito_content::index::content();
        let mut games = Games::of(Vec::new());
        games.source = Some(RomSource::at(install.path()).unwrap());
        for id in ["exe5", "exe6"] {
            games.list.push(Entry { content: content.clone(), ..Entry::of(id, State::Reading) });
        }
        assert_eq!(games.playable(), ["exe5", "exe6"], "content being read may yet play");
        games.content_read("exe6", Path::new("elsewhere"), read("exe6"));
        assert!(matches!(games.get("exe6").unwrap().state, State::Reading), "not the content it plays from");
        games.content_read("exe6", &content, read("exe6"));
        assert!(matches!(games.get("exe6").unwrap().state, State::AwaitingRoms), "its ROMs wait for exe5's content");
        assert_eq!(games.playable(), ["exe5", "exe6"], "it may yet play");
        assert_eq!(games.first_choice(Some("exe6")).as_deref(), Some("exe6"), "the game remembered");
        games.content_read("exe5", &content, Err("exe5's content doesn't load".into()));
        assert!(matches!(games.get("exe6").unwrap().state, State::NotLoaded));
        assert!(games.get("exe6").unwrap().read.is_some(), "kept for its load");
        assert!(matches!(games.get("exe5").unwrap().state, State::Failed));
        assert_eq!(games.take_notice(), Some(Notice::LoadFailed("exe5".into())));
        assert_eq!(games.playable(), ["exe6"]);
    }

    /// The Legacy Collection found makes each game it has every ROM of playable; one it lacks ROMs of is told once
    /// as incomplete, and stays unplayable; a folder that has no game's whole is not taken, and the games stay as
    /// they were.
    #[test]
    fn a_game_plays_once_its_roms_are_found() {
        use saito_extract::source::testing::{archive, fake_rom};
        let content = saito_content::index::content();
        let mut games = Games::of(Vec::new());
        for id in ["exe5", "exe6"] {
            let recipe = games.recipe_of(id, &read(id).unwrap());
            games.list.push(Entry { recipe, content: content.clone(), ..Entry::of(id, State::NoRoms) });
        }
        assert!(games.wants_source());
        assert_eq!(games.playable(), Vec::<String>::new());
        // (A folder of one of EXE6's ROMs alone: no game whole.)
        let some = tempfile::tempdir().unwrap();
        archive(&some.path().join("exe/data/exe6.dat"), &[("a.srl", &fake_rom("BR6E", 0x100))]);
        assert_eq!(games.found(RomSource::at(some.path()).unwrap()), 0);
        assert_eq!((games.playable(), games.incomplete()), (Vec::<String>::new(), Some("exe5")));
        assert_eq!(games.take_notice(), Some(Notice::Incomplete("exe5".into())));
        // (A folder of EXE5's ROMs and half of EXE6's.)
        let install = tempfile::tempdir().unwrap();
        let roms: Vec<(String, Vec<u8>)> =
            ["BRBE", "BRKE", "BRBJ", "BRKJ", "BR6E", "BR5E"].iter().map(|c| (format!("{c}.srl"), fake_rom(c, 0x100))).collect();
        archive(&install.path().join("exe/data/exe6.dat"), &roms.iter().map(|(n, r)| (n.as_str(), r.as_slice())).collect::<Vec<_>>());
        assert_eq!(games.found(RomSource::at(install.path()).unwrap()), 1);
        assert_eq!((games.playable(), games.incomplete()), (vec!["exe5".to_string()], Some("exe6")));
        assert!(matches!(games.get("exe5").unwrap().state, State::NotLoaded));
        assert!(matches!(games.get("exe6").unwrap().state, State::NoRoms));
        assert_eq!(games.options("exe5", None).roms, Some(RomSource::at(install.path()).unwrap()), "exe5 loads from the folder found");
        assert!(games.wants_source(), "exe6's ROMs are still wanted");
    }

    /// A Vol. 1 install needs both the US battle graphics and the JP lettering.
    #[test]
    fn exe1_becomes_playable_with_both_regional_roms() {
        use saito_extract::source::testing::{archive, fake_rom};

        let Some(content) = crate::contents::dir("exe1") else {
            // A packaged Stable build doesn't ship EXE1.
            assert!(!crate::contents::development() && saito_content::bundle::bundled_id("exe1").is_none());
            return;
        };
        let loaded = game::read_content(Some(&content), "exe1", &crate::contents::pool())
            .unwrap_or_else(|e| panic!("{e}\n{}", e.report));
        let mut games = Games::of(Vec::new());
        let recipe = games.recipe_of("exe1", &loaded).unwrap();
        assert_eq!(recipe.roms(), ["AREE", "AREJ"]);
        games.list.push(Entry { recipe: Some(recipe), content, ..Entry::of("exe1", State::NoRoms) });
        let partial = tempfile::tempdir().unwrap();
        archive(&partial.path().join("exe/data/exe1.dat"), &[("exe1_rom_e.srl", &fake_rom("AREE", 0x100))]);
        assert_eq!(games.found(RomSource::at(partial.path()).unwrap()), 0);
        assert!(games.playable().is_empty());

        let vol1 = tempfile::tempdir().unwrap();
        archive(
            &vol1.path().join("exe/data/exe1.dat"),
            &[("exe1_rom_e.srl", &fake_rom("AREE", 0x100)), ("exe1_rom_j.srl", &fake_rom("AREJ", 0x100))],
        );
        assert_eq!(games.found(RomSource::at(vol1.path()).unwrap()), 1);
        assert_eq!(games.playable(), ["exe1"]);
        assert!(matches!(games.get("exe1").unwrap().state, State::NotLoaded));
    }

    #[test]
    #[ignore = "requires SAITO_ENABLE_OSS, EXE1 content and SAITO_OSS_TEST_ROM"]
    fn user_ds_image_and_collection_are_independent_for_play_and_replay() {
        use saito_extract::source::testing::{archive, fake_rom};
        let path = PathBuf::from(std::env::var_os("SAITO_OSS_TEST_ROM").unwrap());
        let lc = tempfile::tempdir().unwrap();
        archive(
            &lc.path().join("exe/data/exe1.dat"),
            &[("one.srl", &fake_rom("AREE", 0x100)), ("jp.srl", &fake_rom("AREJ", 0x100))],
        );
        let mut games = Games::of(Vec::new());
        for id in ["exe1", "oss"] {
            let content = crate::contents::dir(id).unwrap();
            let loaded = game::read_content(Some(&content), id, &crate::contents::pool()).unwrap_or_else(|e| panic!("{e}"));
            let recipe = games.recipe_of(id, &loaded).unwrap();
            games.list.push(Entry { recipe: Some(recipe), content, ..Entry::of(id, State::NoRoms) });
        }
        let source = Games::source_folder(lc.path()).unwrap();
        assert!(games.import_source(source.clone(), lc.path(), false));
        assert_eq!(games.playable(), ["exe1"]);
        assert!(games.incomplete().is_none());
        let bad = lc.path().join("bad.nds");
        std::fs::write(&bad, b"not a DS game").unwrap();
        assert!(games.import_oss(&bad).is_err());
        assert_eq!(games.playable(), ["exe1"]);
        games.import_oss(&path).unwrap();
        assert_eq!(games.playable(), ["exe1", "oss"]);
        let files = RomSource::Files(vec![path.clone()]);
        assert_eq!(games.roms_for("exe1"), Some(source.clone()));
        assert_eq!(games.roms_for("oss"), Some(files.clone()));
        let newer = lc.path().join("second.nds");
        std::fs::copy(&path, &newer).unwrap();
        games.list[1].state = State::Failed;
        games.import_oss(&newer).unwrap();
        assert!(matches!(games.get("oss").unwrap().state, State::NotLoaded));
        assert_eq!(games.roms_for("oss"), Some(RomSource::Files(vec![newer.clone()])));
        games.import_oss(&path).unwrap();
        games.import_oss(&path).unwrap();
        assert!(newer.exists());
        games.chosen.push(path.clone());
        assert_eq!(games.chosen_images(), [path.clone()]);
        let combined = source.with_files(vec![path.clone()]);
        assert_eq!(games.options("exe1", None).roms, Some(combined.clone()));
        assert_eq!(games.options("oss", None).roms, Some(combined));
        let loaded = game::load("oss", &games.options("oss", None)).unwrap_or_else(|e| panic!("{e}"));
        check_oss_music(&loaded, &path);
        drop(loaded);
        // The sandboxed picker keeps a copy. Re-open it through the same
        // source as an app restart, without touching a real data directory.
        let kept = tempfile::tempdir().unwrap();
        assert_eq!(files.keep_copies(&["B6XJ".to_owned()], kept.path()).unwrap(), 1);
        games.source = Some(RomSource::Copies(kept.path().to_owned()));
        game::load("oss", &games.options("oss", None)).unwrap_or_else(|e| panic!("{e}"));
    }

    fn check_oss_music(loaded: &Loaded, path: &Path) {
        use saito_audio::sdat::{self, Driver, SongId};

        let tracks = loaded.catalog_tracks();
        assert_eq!(tracks.len(), 35);
        assert_eq!(tracks[0].song, "title-screen");
        assert_eq!(tracks.iter().filter(|t| t.is_battle_theme).count(), 8);
        assert_eq!(tracks.iter().filter(|t| t.looping).count(), 33);
        assert_eq!(loaded.theme("title-screen").unwrap().song, 50);
        assert_eq!(loaded.theme("opening").unwrap().song, 51);
        assert!(loaded.preview_track("chip-pick").is_none());
        assert!(loaded.preview_track("jingle-22").is_none());
        let saito_audio::AudioBank::Sdat(bank) = &loaded.sound.as_ref().unwrap().bank else { panic!("expected OSS SDAT") };
        assert!(bank.song(SongId(23)).is_none(), "machine sound");
        assert!(bank.song(SongId(64)).is_none(), "duplicate of Sky-Hi Coliseum");
        assert!(bank.song(SongId(106)).unwrap().archive_entry.is_some());
        // Compare the merged music with the same sequences rendered in isolation.
        let rom = std::fs::read(path).unwrap();
        let fs = saito_extract::nds::NitroFs::for_recipe(&rom).unwrap();
        let data = fs.read_file("com/sound_data_dl.sdat").unwrap();
        let standalone = Arc::new(sdat::parse::extract_sdat(data, &[]).unwrap());
        let render = |bank, id| {
            let mut driver = Driver::new(bank);
            driver.start(SongId(id));
            let mut samples = Vec::new();
            driver.render_samples(sdat::OUT_RATE as usize, &mut samples);
            samples
        };
        for track in tracks {
            assert!(!track.is_ds, "primary sound bank tagged as optional EXE5DS");
            let (theme, looping) = loaded.preview_track(&track.song).unwrap();
            assert_eq!(looping, track.looping);
            let samples = render(bank.clone(), theme.song);
            if let Some(id) = theme.song.checked_sub(60) {
                assert!(samples == render(standalone.clone(), id), "changed audio: {}", track.song);
            }
            assert!(samples.iter().flatten().any(|s| s.abs() > 0.001), "silent track: {}", track.song);
            assert_eq!(loaded.theme(&track.song).is_some(), track.looping);
            assert_ne!(crate::music::is_known_non_looping("oss", &track.song), track.looping);
            assert_ne!(crate::music::track_title("oss", &track.song), track.song);
        }
    }

    /// Installing Vol. 2 alone does not raise a false `Incomplete` warning for an absent Vol. 1 (`exe3`),
    /// and adding a second folder for Vol. 1 merges with Vol. 2 instead of replacing it.
    #[test]
    fn incremental_vol2_then_vol1_merge_preserves_both_volumes() {
        use saito_extract::source::testing::{archive, fake_rom};
        let content = saito_content::index::content();
        let mut games = Games::of(Vec::new());
        for id in ["exe3", "exe5"] {
            let recipe = games.recipe_of(id, &read(id).unwrap());
            games.list.push(Entry { recipe, content: content.clone(), ..Entry::of(id, State::NoRoms) });
        }

        // Vol. 2 only: exe5 becomes playable; absent Vol. 1 (exe3) does not emit Notice::Incomplete.
        let vol2 = tempfile::tempdir().unwrap();
        let v2_roms: Vec<(String, Vec<u8>)> = ["BRBE", "BRKE", "BRBJ", "BRKJ"].iter().map(|c| (format!("{c}.srl"), fake_rom(c, 0x100))).collect();
        archive(&vol2.path().join("exe/data/exe5.dat"), &v2_roms.iter().map(|(n, r)| (n.as_str(), r.as_slice())).collect::<Vec<_>>());
        let v2_inst = Install::at(vol2.path()).unwrap();
        assert!(games.import_source(RomSource::Collection(v2_inst), vol2.path(), false));
        assert_eq!(games.playable(), vec!["exe5".to_string()]);
        assert_eq!(games.incomplete(), None, "absent Vol. 1 must not trigger incomplete warning");
        assert_eq!(games.take_notice(), None);

        // Adding Vol. 1 from a separate folder merges both archives so exe3 and exe5 are both available.
        let vol1 = tempfile::tempdir().unwrap();
        let v1_roms: Vec<(String, Vec<u8>)> = ["A6BE", "A3XE", "A6BJ", "A3XJ"].iter().map(|c| (format!("{c}.srl"), fake_rom(c, 0x100))).collect();
        archive(&vol1.path().join("exe/data/exe3.dat"), &v1_roms.iter().map(|(n, r)| (n.as_str(), r.as_slice())).collect::<Vec<_>>());
        let v1_inst = Install::at(vol1.path()).unwrap();
        assert!(games.import_source(RomSource::Collection(v1_inst), vol1.path(), false));
        assert_eq!(games.playable(), vec!["exe3".to_string(), "exe5".to_string()]);
        let Some(RomSource::Collection(merged)) = games.rom_source() else { panic!("expected merged Collection") };
        assert_eq!(merged.archives.len(), 2, "both Vol. 2 and Vol. 1 archives must remain merged");
    }

    /// Vol. 1 present without an OSS `.nds` image does not trigger `Notice::Incomplete`,
    /// and `options("oss", None)` inherits the collection's `vol1.dat` as `hd_art_fallback`
    /// even though `roms_for("oss")` isolates the standalone DS ROM.
    #[test]
    fn oss_uses_collection_vol1_hd_art_without_triggering_incomplete() {
        use saito_extract::source::testing::{archive, fake_rom};
        let content = saito_content::index::content();
        let mut games = Games::of(Vec::new());
        for id in ["exe1", "oss"] {
            let recipe = games.recipe_of(id, &read(id).unwrap());
            games.list.push(Entry { recipe, content: content.clone(), ..Entry::of(id, State::NoRoms) });
        }

        let vol1 = tempfile::tempdir().unwrap();
        archive(
            &vol1.path().join("exe/data/exe1.dat"),
            &[("us.srl", &fake_rom("AREE", 0x100)), ("jp.srl", &fake_rom("AREJ", 0x100))],
        );
        let vol1_dat = vol1.path().join("launcher/data/vol1.dat");
        std::fs::create_dir_all(vol1_dat.parent().unwrap()).unwrap();
        std::fs::write(&vol1_dat, b"placeholder-vol1").unwrap();

        let inst = Install::at(vol1.path()).unwrap();
        assert!(games.import_source(RomSource::Collection(inst), vol1.path(), false));
        assert_eq!(games.playable(), vec!["exe1".to_string()]);
        assert_eq!(games.incomplete(), None, "absent OSS DS ROM must not mark Vol. 1 incomplete");
        assert_eq!(games.options("oss", None).hd_art_fallback, Some(vol1_dat));
    }

    fn write_oss_header(path: &Path) {
        let mut fake_ds = vec![0u8; 0x400];
        fake_ds[0x0C..0x10].copy_from_slice(b"B6XJ");
        fake_ds[0x20..0x24].copy_from_slice(&0x200u32.to_le_bytes());
        fake_ds[0x2C..0x30].copy_from_slice(&0x10u32.to_le_bytes());
        fake_ds[0x40..0x44].copy_from_slice(&0x220u32.to_le_bytes());
        fake_ds[0x44..0x48].copy_from_slice(&0x10u32.to_le_bytes());
        fake_ds[0x48..0x4C].copy_from_slice(&0x240u32.to_le_bytes());
        fake_ds[0x4C..0x50].copy_from_slice(&0x08u32.to_le_bytes());
        std::fs::write(path, fake_ds).unwrap();
    }

    #[test]
    fn mobile_oss_removal_keeps_the_collection_and_rejects_late_reads() {
        use saito_extract::source::testing::archive;
        let kept = tempfile::tempdir().unwrap();
        let dir = kept.path();
        archive(&dir.join("B6XJ.zip"), &[("B6XJ.srl", b"old copy")]);
        std::fs::write(dir.join("AREJ.zip"), b"collection").unwrap();
        std::fs::write(dir.join("notes"), b"player data").unwrap();
        let mut games = Games::of(vec![
            Entry::of("oss", State::Loading(0.3)), Entry::of("exe1", State::Loading(0.2)),
            Entry::of("exe6", State::NoRoms), Entry::of("exe45", State::NotLoaded),
        ]);
        games.list[1].recipe = games.recipe_of("exe1", &read("exe1").unwrap());
        let base = RomSource::Copies(dir.into()).with_files(vec![dir.join("extra.gba")]);
        games.source = Some(base.clone());
        assert_eq!(games.copied_volumes(), Some("Vol. 1"));
        games.list[2].state = State::NotLoaded;
        assert_eq!(games.copied_volumes(), Some("Vol. 1 / Vol. 2"));
        assert_eq!(games.oss_copy(dir).unwrap().1, "B6XJ.zip");
        games.remove_oss_copy(dir).unwrap();
        assert!(games.oss_copy(dir).is_none());
        assert!(games.remove_oss_copy(dir).is_err());
        assert_eq!(games.source, Some(base));
        assert!(games.list[1].reload_pending);
        games.step("oss", Step::Done(Err("stale".into())));
        assert!(matches!(games.list[0].state, State::NoRoms));
        let restarted = RomSource::Copies(dir.into());
        assert!(restarted.find(&["B6XJ".into()]).is_err());
        assert_eq!(std::fs::read(dir.join("AREJ.zip")).unwrap(), b"collection");
        assert_eq!(std::fs::read(dir.join("notes")).unwrap(), b"player data");
    }

    #[test]
    fn mobile_oss_only_is_not_a_collection_and_unknown_files_are_preserved() {
        use saito_extract::source::testing::archive;
        let kept = tempfile::tempdir().unwrap();
        let dir = kept.path();
        let path = dir.join("B6XJ.zip");
        let mut games = Games::of(vec![Entry::of("oss", State::NotLoaded)]);
        games.source = Some(RomSource::Copies(dir.into()));
        assert_eq!(games.copied_volumes(), None);
        archive(&path, &[("unrelated.txt", b"unknown")]);
        let before = std::fs::read(&path).unwrap();
        assert!(games.remove_oss_copy(dir).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(games.playable(), ["oss"]);
        let art = dir.join("cross_gregar_ja.zip");
        archive(&art, &[("sheet.png", b"art")]);
        games.list[0].recipe = games.recipe_of("oss", &read("oss").unwrap());
        archive(&path, &[("B6XJ.srl", b"old copy")]);
        games.remove_oss_copy(dir).unwrap();
        assert!(art.exists());
        assert!(games.without_roms(), "art alone must not block Nearby discovery");
        assert!(games.source.is_none());
        assert!(games.playable().is_empty());
    }

    #[test]
    fn removing_oss_preserves_the_file_and_collection_and_discards_late_results() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("oss.nds");
        write_oss_header(&path);
        let base = RomSource::Collection(Install { data: dir.path().into(), archives: vec![] });
        let mut games = Games::of(vec![Entry::of("oss", State::Loading(0.4)), Entry::of("exe1", State::Loading(0.5))]);
        games.chosen.push(path.clone());
        games.source = Some(base.clone().with_files(vec![path.clone()]));
        games.clear_oss(&path);
        games.arrived("oss");
        assert!(games.apply_arrived().is_empty());
        assert_eq!(games.arrived, ["oss"]);
        games.step("oss", Step::Progress(0.8));
        games.step("oss", Step::Done(Err("old read".into())));
        assert!(matches!(games.list[0].state, State::NoRoms));
        assert!(!games.list[0].reload_pending);
        assert!(games.list[1].reload_pending);
        assert_eq!(games.source, Some(base));
        assert!(games.chosen.is_empty());
        assert!(path.exists());
    }

    #[test]
    fn removing_oss_falls_back_to_a_stowed_image() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("oss.nds");
        std::fs::write(dir.path().join("B6XJ.zip"), []).unwrap();
        let mut games = Games::of(vec![Entry::of("oss", State::NotLoaded)]);
        let base = RomSource::Copies(dir.path().into());
        games.source = Some(base.clone().with_files(vec![path.clone()]));
        games.clear_oss(&path);
        assert_eq!(games.source, Some(base));
        assert_eq!(games.playable(), ["oss"]);
    }

    #[test]
    fn removing_the_only_oss_image_allows_a_new_selection_before_the_old_read_finishes() {
        let mut games = Games::of(vec![Entry::of("oss", State::Loading(0.4))]);
        let path = PathBuf::from("oss.nds");
        games.source = Some(RomSource::Files(vec![path.clone()]));
        games.clear_oss(&path);
        assert!(games.source.is_none());
        assert!(games.playable().is_empty());
        games.list[0].state = State::NotLoaded;
        games.step("oss", Step::Progress(0.9));
        games.step("oss", Step::Done(Err("old read".into())));
        assert!(matches!(games.list[0].state, State::NotLoaded));
        assert!(!games.list[0].reload_pending);
        assert_eq!(games.take_notice(), None);
    }

    #[test]
    fn oss_practice_keeps_collection_roms_when_a_volume_is_added() {
        use saito_extract::source::testing::{archive, fake_rom};

        let mut games = Games::of(Vec::new());
        for id in ["oss", "exe6"] {
            let recipe = games.recipe_of(id, &read(id).unwrap()).unwrap();
            games.list.push(Entry { recipe: Some(recipe), ..Entry::of(id, State::NoRoms) });
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("oss.nds");
        write_oss_header(&path);
        let files = RomSource::Files(vec![path.clone()]);
        assert_eq!(games.found(files.clone()), 1);
        assert_eq!(games.options("oss", None).roms, Some(files.clone()));
        games.list[0].state = State::Loading(0.4);

        let lc = tempfile::tempdir().unwrap();
        let roms = ["BR6E", "BR5E", "BR6J", "BR5J"].map(|c| (format!("{c}.srl"), fake_rom(c, 0x100)));
        archive(&lc.path().join("exe/data/exe6.dat"), &roms.iter().map(|(n, r)| (n.as_str(), r.as_slice())).collect::<Vec<_>>());
        let collection = RomSource::at(lc.path()).unwrap();
        assert!(games.import_source(collection.clone(), lc.path(), false));
        assert_eq!(games.roms_for("oss"), Some(files), "legacy replay mounts only the DS image");
        assert_eq!(games.options("oss", None).roms, Some(collection.with_files(vec![path])));
        games.step("oss", Step::Done(Err("stale load".into())));
        assert!(matches!(games.list[0].state, State::NotLoaded));
        assert!(matches!(games.list[1].state, State::NotLoaded));
    }

    fn load_for_practice(games: &mut Games, id: &str) {
        let content = crate::contents::dir(id).unwrap();
        let recipe = games.recipe_of(id, &read(id).unwrap()).unwrap();
        games.list.push(Entry { recipe: Some(recipe), content, ..Entry::of(id, State::NotLoaded) });
        let loaded = game::load(id, &games.options(id, None)).unwrap_or_else(|e| panic!("{e}"));
        games.step(id, Step::Done(Ok(Box::new((loaded, None)))));
    }

    #[test]
    #[ignore = "requires EXE6 in SAITO_ROMS, SAITO_EXE45_ROM and SAITO_EXEGP_ROM"]
    fn extra_gba_practice_uses_both_imports_with_exe6() {
        use crate::music::{self, Music};
        use saito_audio::{BankId, BattleAudio, SoundCue};

        let mut games = Games::of(Vec::new());
        games.configure_extra_gba(&BTreeMap::new());
        games.source = games.look();
        load_for_practice(&mut games, "exe6");
        let ready = games.read("exe6").unwrap();
        let backgrounds = crate::screens::practice::background_list(&ready, "exe6");
        let graphics = ready.loaded.graphics.game_graphics();
        let full_exe45 = ready.content().background_handle("exe45", "undernet-45").is_some();
        let shared = full_exe45 && ready.loaded.game.others.game("exe4").is_none();
        for (game, count) in [("exe45", if shared { 34 } else { 7 }), ("exegp", 3)] {
            let prefix = format!("{game}:");
            assert_eq!(backgrounds.iter().filter(|b| b.starts_with(&prefix)).count(), count);
            for spec in saito_extract::extra_backgrounds(game) {
                // The playable pack distinguishes BR4J's own Undernet from EXE4's shared scene.
                let name = if full_exe45 && game == "exe45" && spec.key == "undernet" { "undernet-45" } else { spec.key };
                let key = format!("{game}:{name}");
                assert!(backgrounds.contains(&key), "{key}");
                let id = ready.content().background_handle(game, name).unwrap();
                graphics.wait_backgrounds(ready.content(), [id]);
                assert!(saito_render::still::background(&graphics, ready.content(), id, 120, 80).is_some(), "{key}");
            }

            // The library and practice menu may already be open when the bank arrives.
            let bank = saito_extract::extract_extra_bgm_bank(games.source.as_ref().unwrap(), game).unwrap();
            games.set_extra_sound(vec![(game.into(), Arc::new(bank).into())]);
        }
        let catalog = music::catalog(&games);
        let defaults = music::offered_for_practice(&games, &[]);
        assert!(catalog.iter().map(|t| media_order(&t.game)).is_sorted());
        let favorites: Vec<_> = catalog.iter().filter(|t| matches!(t.game.as_str(), "exe45" | "exegp")).map(|t| t.key.clone()).collect();
        let offered = music::offered_for_practice(&games, &favorites);
        assert_eq!(music::available_favorites(&games, &favorites).len(), 54);
        for (game, count) in [("exe45", 39), ("exegp", 16)] {
            let entries: Vec<_> = catalog.iter().filter(|t| t.game == game).collect();
            assert_eq!(entries.len(), count);
            assert_eq!(entries.iter().filter(|t| t.is_battle_theme).count(), 3);
            for entry in entries {
                let picked = Music::Theme { game: game.into(), song: entry.song.clone() };
                assert_eq!(defaults.contains(&picked), entry.is_battle_theme);
                assert_eq!(offered.contains(&picked), entry.looping);
                if entry.is_battle_theme {
                    let (banks, songs) = music::sound(&games, &ready, &picked).unwrap();
                    let mut audio = BattleAudio::with_banks(banks, songs);
                    audio.handle(&[SoundCue::Music(ready.content().defs.roles().link_battle_music(true))]);
                    let mut samples = Vec::new();
                    for _ in 0..90 {
                        audio.tick(&mut samples);
                    }
                    let expected = saito_extract::gba_bgm_track(game, &entry.song).unwrap().song_id;
                    assert_eq!(audio.playing_music_of(BankId(1)), Some(expected), "{}", entry.key);
                    assert!(samples.iter().flatten().any(|s| s.abs() > 0.001), "{}", entry.key);
                }
            }
        }
    }

    #[test]
    #[ignore = "requires EXE1, OSS, EXE4, EXE4.5 and EXE5 in SAITO_ROMS plus SAITO_EXE5DS_ROM"]
    fn shared_background_arrangements_play_from_their_own_banks() {
        use saito_audio::{BattleAudio, SoundCue};

        let mut games = Games::of(Vec::new());
        games.source = Some(RomSource::from_env().unwrap());
        for game in ["exe1", "oss", "exe4", "exe45", "exe5"] {
            load_for_practice(&mut games, game);
        }
        for (game, name, count) in [
            ("exe1", "school-comp", 3), ("oss", "school-comp", 3),
            ("exe4", "comp", 4), ("exe45", "comp", 4),
            ("exe45", "internet-1", 2), ("exe4", "duo", 2),
        ] {
            let ready = games.read(game).unwrap();
            let bg = ready.content().background_handle(game, name).unwrap();
            let pool = crate::music::Arrangements::for_background(&games, &ready, bg).unwrap();
            let cue = ready.content().defs.roles().link_battle_music(true);
            let mut seen = std::collections::BTreeSet::new();
            for seed in 0..64 {
                let track = pool.pick(seed, 0);
                if !seen.insert((track.game, track.song)) {
                    continue;
                }
                let (banks, songs) = track.parts.clone();
                let expected = games.read(track.game).unwrap().loaded.theme(track.song).unwrap();
                let target = songs.0[cue.0 as usize];
                assert!(banks[target.bank.index()].ptr_eq(&expected.bank));
                let mut audio = BattleAudio::with_banks(banks, songs);
                audio.handle(&[SoundCue::Music(cue)]);
                let mut samples = Vec::new();
                for _ in 0..90 {
                    audio.tick(&mut samples);
                }
                assert_eq!(audio.playing_music_of(target.bank), Some(expected.song), "{game}:{name} {seen:?}");
                assert!(samples.iter().flatten().any(|v| v.abs() > 0.001), "{game}:{name} {seen:?}");
            }
            assert_eq!(seen.len(), count, "{game}:{name} {seen:?}");
        }
    }

    #[test]
    #[ignore = "requires SAITO_ROMS with OSS and EXE6, and SAITO_ENABLE_OSS"]
    fn oss_practice_draws_exe6_backgrounds_and_plays_their_music() {
        use crate::music::{self, Music};
        use saito_audio::{BankId, BattleAudio, SoundCue};

        let mut games = Games::of(Vec::new());
        games.source = Some(RomSource::from_env().unwrap());
        load_for_practice(&mut games, "oss");
        let oss = games.read("oss").unwrap();
        let backgrounds = crate::screens::practice::background_list(&oss, "oss");
        assert!(backgrounds.iter().any(|key| key == "exe6:graveyard"));
        let id = oss.content().background_handle("exe6", "graveyard").unwrap();
        let graphics = oss.loaded.graphics.game_graphics();
        graphics.wait_backgrounds(oss.content(), [id]);
        assert!(saito_render::still::background(&graphics, oss.content(), id, 120, 80).is_some());
        // Start before EXE6 finishes loading. Its background is already selectable.
        let revision = games.music_revision;
        let (banks, songs) = music::sound(&games, &oss, &Music::Background).unwrap();
        let mut audio = BattleAudio::with_banks(banks, songs);
        audio.set_round_music(music::round_music(&games, &oss, &Music::Background));
        audio.round(id);
        audio.handle(&[SoundCue::Music(oss.content().defs.roles().link_battle_music(true))]);
        audio.tick(&mut Vec::new());
        assert!(audio.playing_music_of(BankId(0)).is_some());

        load_for_practice(&mut games, "exe6");
        assert_ne!(games.music_revision, revision);
        let exe6 = games.read("exe6").unwrap();
        let check_song = |audio: &mut BattleAudio, song: &str| {
            let mut samples = Vec::new();
            for _ in 0..30 {
                audio.tick(&mut samples);
            }
            assert_eq!(audio.playing_music_of(BankId(0)), None);
            assert_eq!(audio.playing_music_of(BankId(1)), Some(exe6.loaded.theme(song).unwrap().song));
            assert!(samples.iter().flatten().any(|v| v.abs() > 0.001));
        };
        audio.set_round_music(music::round_music(&games, &oss, &Music::Background));
        audio.round(id);
        check_song(&mut audio, "crossover-battle");

        let picked = Music::Theme { game: "exe6".into(), song: "boss-battle".into() };
        assert!(music::offered_for_practice(&games, &[]).contains(&picked));
        let (banks, songs) = music::sound(&games, &oss, &picked).unwrap();
        audio.set_songs(banks, songs);
        check_song(&mut audio, "boss-battle");
    }

    #[test]
    fn exe1_only_accepts_oss_voice_donor_and_invalidates_in_flight_load() {
        use saito_extract::source::testing::{archive, fake_rom};
        let content = saito_content::index::content();
        let mut games = Games::of(Vec::new());
        let recipe = games.recipe_of("exe1", &read("exe1").unwrap());
        games.list.push(Entry { recipe, content, ..Entry::of("exe1", State::NoRoms) });

        // Sandboxed copy list must include optional cross-game donors (e.g. B6XJ for EXE1 voices).
        assert!(
            games.rom_codes().iter().any(|c| c == oss_compat::GAME_CODE),
            "rom_codes() must retain declared optional voice donor B6XJ when EXE1 is present"
        );

        let vol1 = tempfile::tempdir().unwrap();
        archive(
            &vol1.path().join("exe/data/exe1.dat"),
            &[("us.srl", &fake_rom("AREE", 0x100)), ("jp.srl", &fake_rom("AREJ", 0x100))],
        );
        let inst = Install::at(vol1.path()).unwrap();
        assert!(games.import_source(RomSource::Collection(inst), vol1.path(), false));
        assert_eq!(games.playable(), vec!["exe1".to_string()]);

        // Simulate EXE1 currently loading in the background when a B6XJ-only folder is imported.
        games.list[0].state = State::Loading(0.4);
        let ds_dir = tempfile::tempdir().unwrap();
        let ds_path = ds_dir.path().join("oss.nds");
        write_oss_header(&ds_path);

        assert!(
            games.import_source(RomSource::Files(vec![ds_path]), ds_dir.path(), false),
            "importing a B6XJ-only voice donor for EXE1 must be accepted as useful"
        );
        // Progress ticks keep the entry loading, but stale completion is discarded back to NotLoaded.
        games.step("exe1", Step::Progress(0.7));
        assert!(matches!(games.list[0].state, State::Loading(_)));
        games.step("exe1", Step::Done(Err("stale load".into())));
        assert!(
            matches!(games.list[0].state, State::NotLoaded),
            "stale in-flight EXE1 load must transition to NotLoaded for a fresh voiced reload"
        );
        assert_eq!(games.take_notice(), None, "discarded stale load must not emit LoadFailed notice");
    }

    #[test]
    fn game_categories_and_in_category_cycling_isolate_mainline_spinoff_and_minigame() {
        assert_eq!(category_of("exe1"), GameCategory::Mainline);
        assert_eq!(category_of("exe6"), GameCategory::Mainline);
        assert_eq!(category_of("exe45"), GameCategory::Spinoff);
        assert_eq!(category_of("oss"), GameCategory::Spinoff);
        assert_eq!(category_of("exegp"), GameCategory::Spinoff);
        assert_eq!(category_of("pon"), GameCategory::Spinoff);
        assert_eq!(category_of("lon"), GameCategory::Spinoff);
        assert_eq!(category_of("mg-star"), GameCategory::Minigame);
        assert_eq!(category_of("minigame:ssr2"), GameCategory::Minigame);

        let ids = ["exe1", "exe2", "exe6", "exe45", "oss", "mg-star"];
        let games = Games::of(ids.iter().map(|id| Entry::of(id, State::NotLoaded)).collect());

        assert_eq!(games.sections_in_category(false, GameCategory::Mainline), ["exe1", "exe2", "exe6"]);
        assert_eq!(games.sections_in_category(false, GameCategory::Spinoff), ["exe45", "oss"]);
        assert_eq!(games.sections_in_category(false, GameCategory::Minigame), ["mg-star"]);

        // 1A: cycling wraps strictly inside the active category.
        assert_eq!(games.cycle_in_category(false, "exe6", 1).as_deref(), Some("exe1"));
        assert_eq!(games.cycle_in_category(false, "exe1", -1).as_deref(), Some("exe6"));
        assert_eq!(games.cycle_in_category(false, "exe45", 1).as_deref(), Some("oss"));
        assert_eq!(games.cycle_in_category(false, "oss", 1).as_deref(), Some("exe45"));
        // Single-item category has nothing to cycle to.
        assert_eq!(games.cycle_in_category(false, "mg-star", 1), None);
    }

    #[test]
    fn finish_runtime_installs_off_thread_runtime_and_discards_stale_completions() {
        let mut games = Games::of(Vec::new());
        let dir = saito_content::index::content();
        let loaded = game::load("exe6", &game::Options { content: Some(dir.clone()), roms: None, ..Default::default() })
            .unwrap_or_else(|e| panic!("{e}\n{}", e.report));
        let content = Arc::clone(&loaded.game.content);
        let ready = Rc::new(Ready {
            loaded,
            tracks: Default::default(),
            graphics: Default::default(),
            runtime: false.into(),
        });
        games.list.push(Entry { content: dir, state: State::Ready(ready), ..Entry::of("exe6", State::NotLoaded) });

        // Simulate an in-flight worker for a stale (different) Arc<Content>.
        let stale_content = Arc::new((*content).clone());
        let stale_ptr = Arc::as_ptr(&stale_content) as usize;
        games.runtime_loading.insert("exe6".into(), stale_ptr);
        games.runtime_loading_count = 1;
        assert!(!games.is_loading_runtime("exe6"), "stale worker must not block fresh runtime load");
        assert!(games.any_loading_runtime());

        let worker_content = Arc::clone(&stale_content);
        let stale_prepared = std::thread::spawn(move || saito_frontend::preload::prepare_runtime(&worker_content)).join().unwrap();
        assert!(!games.finish_runtime("exe6", &stale_content, Some(stale_prepared)));
        assert!(!games.any_loading_runtime());
        assert!(games.ready("exe6").is_none(), "stale completion must not mark current entry ready");

        // An aborted worker (`None`) clears in-flight state without failing the entry.
        let live_ptr = Arc::as_ptr(&content) as usize;
        games.runtime_loading.insert("exe6".into(), live_ptr);
        games.runtime_loading_count = 1;
        assert!(!games.finish_runtime("exe6", &content, None));
        assert!(!games.is_loading_runtime("exe6"));
        assert!(!games.any_loading_runtime());
        assert!(matches!(games.get("exe6").map(|e| &e.state), Some(State::Ready(_))));
        assert_eq!(games.take_notice(), None);

        // Now complete a matching off-thread runtime build for the live Arc<Content>.
        games.runtime_loading.insert("exe6".into(), live_ptr);
        games.runtime_loading_count = 1;
        assert!(games.is_loading_runtime("exe6"));
        let worker_content = Arc::clone(&content);
        let prepared = std::thread::spawn(move || saito_frontend::preload::prepare_runtime(&worker_content)).join().unwrap();
        assert!(games.finish_runtime("exe6", &content, Some(prepared)));
        assert!(!games.is_loading_runtime("exe6"));
        assert!(!games.any_loading_runtime());
        assert!(games.ready("exe6").is_some());

        // Asset-only reload with the same ContentHash reuses the thread-local cached runtime immediately.
        let reloaded_ready = games.read("exe6").unwrap();
        reloaded_ready.runtime.set(false);
        assert!(games.ready("exe6").is_none());
        assert!(games.prewarm_runtime("exe6", true, |_, _, _| {}));
        assert!(!games.any_loading_runtime(), "cached runtime must be reused without spawning a worker");
        assert!(games.ready("exe6").is_some());
    }
}
