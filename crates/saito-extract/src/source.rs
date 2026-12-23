//! Where a game's ROMs are read from ([`RomSource`]): Battle Network Legacy Collection Vol. 2, Steam's release of
//! BN4, BN5 and BN6 (both versions of each, in English and Japanese), installed ([`Install`]); or ROM files, a
//! folder of them or each one named.
//!
//! The install is ported from reference `bnlc-library/src/bnlc.rs` (its `locate_app_dir`, `rom_archives` and
//! `scan_rom_archive`), Vol. 2 alone, with the crates it uses (`steamlocate`, `zip`). It is found through Steam by
//! the volume's app id; a folder chosen is looked in too, for an install Steam doesn't list. Its ROMs are the `.srl`
//! entries of the per-game `exeN.dat` zip archives under `<install>/exe/data/` (the shared `exe.dat` beside them
//! holds the collection's own art, and no ROM).
//!
//! Where `steamlocate` looks for Steam: on Windows the registry's `InstallPath` (`HKLM\SOFTWARE\Wow6432Node\Valve\
//! Steam`, else `SOFTWARE\Valve\Steam`); on macOS `~/Library/Application Support/Steam`; on Linux Flatpak's
//! (`~/.var/app/com.valvesoftware.Steam/.local/share/Steam`, `.steam/steam`, `.steam/root`), the usual
//! (`$XDG_DATA_HOME/Steam` or `~/.local/share/Steam`, `~/.steam/steam`, `~/.steam/root`,
//! `~/.steam/debian-installation`) and Snap's (`$SNAP_USER_DATA` or `~/snap`, then `steam/common/.local/share/
//! Steam`, `.steam/steam`, `.steam/root`), each that has a `steamapps` folder. Then Steam's libraries
//! (`steamapps/libraryfolders.vdf`) for the app's manifest (`appmanifest_1798020.acf`), whose install folder is
//! `<library>/steamapps/common/<installdir>`. (reference lock has steamlocate 2.0.1, which on Linux takes the first
//! of those folders that exists, with `~/.local/share/Steam` and `~/.steam` in the two's place; this is 2.1.1,
//! and every Steam found is looked in: `locate_all`.) The collection is a Windows game: Steam on Linux installs
//! it with Proton in its own libraries, where it is found; Steam on macOS doesn't install it, and a Windows Steam
//! in a compatibility layer (CrossOver, Whisky) keeps it in a folder the player chooses.
//!
//! The ROMs are read into memory and extracted there; none is written to disk, but for the copies a browser keeps of
//! the collection chosen ([`RomSource::Copies`]: it can't read the player's folder again without asking). Which game a ROM is of is its
//! content's to say: each game's recipe declares the game codes of its ROMs ([`crate::Recipe::roms`]), and a ROM is
//! found by the code in its header ([`crate::header_code`]). Nothing here names a game.
//!
//! The tools and development name the ROMs one way ([`RomSource::from_env`]): `$SAITO_ROMS`, a folder that is
//! the collection's install or holds the ROM files; unset, the collection where Steam installed it.

use crate::{Error, Recipe, RomSet};
use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The environment variable that names the ROMs for the tools and development ([`RomSource::from_env`]).
pub const ROMS: &str = "SAITO_ROMS";

/// The per-game archives, optional HD chip art archives (`vol1.dat` / `vol2.dat`), and (on native/mobile)
/// optional launcher video archives (`v1.dat` / `v2.dat` / `backdrop.mp4`) of a folder chosen as the install:
/// the phone and browser pickers read only these from the folder chosen (`saito_dialogs::open_folder`).
/// Supports a single volume root, its `exe` / `data` folder, a flat folder containing both volumes' `.dat` files,
/// or a parent folder holding arbitrarily named Vol. 1 / Vol. 2 subfolders.
/// (`exe?*`: not the shared `exe.dat`, which holds no ROM and is large; on `wasm32`, `v1.dat`/`v2.dat` are
/// omitted because the web picker buffers files into 32-bit WASM memory and animated backdrops are native-only.)
#[cfg(not(target_arch = "wasm32"))]
pub const ARCHIVES: [&str; 44] = [
    "exe/data/exe?*.dat",
    "data/exe?*.dat",
    "exe?*.dat",
    "launcher/data/vol1.dat",
    "exe/data/vol1.dat",
    "data/vol1.dat",
    "vol1.dat",
    "launcher/data/vol2.dat",
    "exe/data/vol2.dat",
    "data/vol2.dat",
    "vol2.dat",
    "launcher/data/v1.dat",
    "exe/data/v1.dat",
    "exe/v1.dat",
    "data/v1.dat",
    "v1.dat",
    "launcher/data/v2.dat",
    "exe/data/v2.dat",
    "exe/v2.dat",
    "data/v2.dat",
    "v2.dat",
    "backdrop.mp4",
    "*/exe/data/exe?*.dat",
    "*/data/exe?*.dat",
    "*/exe?*.dat",
    "*/launcher/data/vol1.dat",
    "*/exe/data/vol1.dat",
    "*/data/vol1.dat",
    "*/vol1.dat",
    "*/launcher/data/vol2.dat",
    "*/exe/data/vol2.dat",
    "*/data/vol2.dat",
    "*/vol2.dat",
    "*/launcher/data/v1.dat",
    "*/exe/data/v1.dat",
    "*/exe/v1.dat",
    "*/data/v1.dat",
    "*/v1.dat",
    "*/launcher/data/v2.dat",
    "*/exe/data/v2.dat",
    "*/exe/v2.dat",
    "*/data/v2.dat",
    "*/v2.dat",
    "*/backdrop.mp4",
];

/// Browser (`wasm32`) subset of [`ARCHIVES`] excluding large `v1.dat` / `v2.dat` launcher video archives.
#[cfg(target_arch = "wasm32")]
pub const ARCHIVES: [&str; 22] = [
    "exe/data/exe?*.dat",
    "data/exe?*.dat",
    "exe?*.dat",
    "launcher/data/vol1.dat",
    "exe/data/vol1.dat",
    "data/vol1.dat",
    "vol1.dat",
    "launcher/data/vol2.dat",
    "exe/data/vol2.dat",
    "data/vol2.dat",
    "vol2.dat",
    "*/exe/data/exe?*.dat",
    "*/data/exe?*.dat",
    "*/exe?*.dat",
    "*/launcher/data/vol1.dat",
    "*/exe/data/vol1.dat",
    "*/data/vol1.dat",
    "*/vol1.dat",
    "*/launcher/data/vol2.dat",
    "*/exe/data/vol2.dat",
    "*/data/vol2.dat",
    "*/vol2.dat",
];

/// Vol. 1 and Vol. 2 Steam app IDs (`1798010` = BN1–3, `1798020` = BN4–6).
#[cfg(not(target_arch = "wasm32"))]
const STEAM_APP_IDS: [u32; 2] = [1798020, 1798010];

/// Canonical Steam install folder names for Legacy Collection Vol. 2 and Vol. 1.
const VOL2_DIR_NAME: &str = "MegaMan_BattleNetwork_LegacyCollection_Vol2";
const VOL1_DIR_NAME: &str = "MegaMan_BattleNetwork_LegacyCollection_Vol1";

/// An install of the collection: the primary folder its archives are in, and all per-game archives
/// discovered across Vol. 2 and/or Vol. 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Install {
    /// Primary `<install>/exe/data`.
    pub data: PathBuf,
    pub archives: Vec<PathBuf>,
}

impl Install {
    /// Merge multiple installs into one, preserving primary `data` and deduplicating archives.
    pub fn merge(installs: impl IntoIterator<Item = Install>) -> Option<Install> {
        let mut iter = installs.into_iter();
        let mut merged = iter.next()?;
        for other in iter {
            for archive in other.archives {
                if !merged.archives.contains(&archive) {
                    merged.archives.push(archive);
                }
            }
        }
        Some(merged)
    }

    /// The install: in `chosen` (a folder the player chose) if it holds one, else where Steam has
    /// Legacy Collection Vol. 2 and/or Vol. 1 installed. When multiple Steam volumes are installed,
    /// their archives are merged into one [`Install`] so games from both volumes are available together.
    pub fn find(chosen: Option<&Path>) -> Option<Install> {
        let slice: Vec<PathBuf> = chosen.map(Path::to_path_buf).into_iter().collect();
        Install::find_all(&slice)
    }

    /// Like [`Install::find`], merging any number of user-chosen folders together with Steam's installs.
    pub fn find_all(chosen: &[PathBuf]) -> Option<Install> {
        let mut installs: Vec<Install> = Vec::new();
        for dir in chosen {
            if let Some(inst) = Install::at(dir) {
                installs.push(inst);
            }
        }
        for dir in steam_all() {
            if let Some(inst) = Install::at_single(&dir) {
                installs.push(inst);
            }
        }
        Install::merge(installs)
    }

    /// Check a single volume folder (its root, `exe/`, or `exe/data/`) without sibling expansion.
    fn at_single(folder: &Path) -> Option<Install> {
        [folder.join("exe").join("data"), folder.join("data"), folder.to_path_buf()].into_iter().find_map(|data| {
            let archives = archives(&data);
            (!archives.is_empty()).then_some(Install { data, archives })
        })
    }

    /// Given a found `<root>/exe/data`, locate the sibling Steam volume directory (`Vol1` ↔ `Vol2`) if present.
    fn sibling_root(data: &Path) -> Option<PathBuf> {
        // Walk up from `data` to find a directory named `..._Vol1` or `..._Vol2` (handles `<root>`, `<root>/exe`, `<root>/exe/data`).
        let mut cur = Some(data);
        for _ in 0..3 {
            let path = cur?;
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                let sibling_name = if name.eq_ignore_ascii_case(VOL2_DIR_NAME) {
                    Some(VOL1_DIR_NAME)
                } else if name.eq_ignore_ascii_case(VOL1_DIR_NAME) {
                    Some(VOL2_DIR_NAME)
                } else {
                    None
                };
                if let Some(sib) = sibling_name
                    && let Some(parent) = path.parent()
                {
                    return Some(parent.join(sib));
                }
            }
            cur = path.parent();
        }
        None
    }

    /// The install in `folder`: the collection's own folder (the one with `exe/` in it), its `exe` or
    /// `exe/data` folder, a flat folder containing both volumes' `.dat` files, or a parent folder
    /// (such as `.../steamapps/common` or a custom folder holding arbitrarily named Vol. 1 / Vol. 2
    /// subfolders). When a Steam `Vol1` or `Vol2` folder is given and its sibling volume sits beside it,
    /// both are merged automatically.
    pub fn at(folder: &Path) -> Option<Install> {
        if let Some(primary) = Install::at_single(folder) {
            let sibling = Install::sibling_root(&primary.data).and_then(|s| Install::at_single(&s));
            return Install::merge(std::iter::once(primary).chain(sibling));
        }
        // Parent folder holding canonical Steam Vol. 2 / Vol. 1 directories and/or arbitrarily named volume subfolders.
        let mut installs: Vec<Install> = [VOL2_DIR_NAME, VOL1_DIR_NAME]
            .into_iter()
            .filter_map(|name| Install::at_single(&folder.join(name)))
            .collect();
        if let Ok(read) = saito_files::read_dir(folder) {
            let mut subdirs: Vec<PathBuf> = read
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    let is_canonical = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.eq_ignore_ascii_case(VOL2_DIR_NAME) || n.eq_ignore_ascii_case(VOL1_DIR_NAME));
                    !is_canonical && saito_files::is_dir(p)
                })
                .collect();
            subdirs.sort();
            for sub in subdirs {
                if let Some(inst) = Install::at_single(&sub) {
                    installs.push(inst);
                }
            }
        }
        Install::merge(installs)
    }

    /// All distinct `exe/data` (or flat archive) directories represented in this install: `self.data`
    /// plus the parent directory of every merged archive.
    pub(crate) fn data_dirs(&self) -> Vec<&Path> {
        let mut dirs: Vec<&Path> = vec![self.data.as_path()];
        for archive in &self.archives {
            if let Some(parent) = archive.parent()
                && !dirs.contains(&parent)
            {
                dirs.push(parent);
            }
        }
        dirs
    }

    /// Locate a launcher art/video archive (`vol1.dat`, `vol2.dat`, `v1.dat`, `v2.dat`, or `backdrop.mp4`)
    /// beside any volume directory represented in this install (`self.data` plus any merged volume's archive
    /// parent directories).
    fn vol_dat_file(&self, file_name: &str) -> Option<PathBuf> {
        for data in self.data_dirs() {
            let mut candidates = Vec::with_capacity(6);
            if let Some(root) = data.parent().and_then(Path::parent) {
                candidates.push(root.join("launcher").join("data").join(file_name));
            }
            candidates.push(data.join("launcher").join("data").join(file_name));
            candidates.push(data.join(file_name));
            if let Some(parent) = data.parent() {
                candidates.push(parent.join(file_name));
            }
            if let Some(root) = data.parent().and_then(Path::parent) {
                candidates.push(root.join(file_name));
                if let Some(grandparent) = root.parent() {
                    candidates.push(grandparent.join(file_name));
                }
            }
            if let Some(found) = candidates.into_iter().find(|p| saito_files::is_file(p)) {
                return Some(found);
            }
        }
        None
    }

    /// Path to Legacy Collection Vol. 1's `vol1.dat` if present.
    pub fn vol1_dat(&self) -> Option<PathBuf> {
        self.vol_dat_file(crate::hd_art::VOL1_FILE)
    }

    /// Path to Legacy Collection Vol. 2's `vol2.dat` if present: checks `<install>/launcher/data/vol2.dat`
    /// beside `<install>/exe/data`, as well as `vol2.dat` placed directly in `exe/data/` or `exe/`.
    pub fn vol2_dat(&self) -> Option<PathBuf> {
        self.vol_dat_file(crate::hd_art::VOL2_FILE)
    }

    /// Path to Legacy Collection's `v1.dat` or `v2.dat` (launcher video archive) if present.
    pub fn v_dat(&self) -> Option<PathBuf> {
        self.vol_dat_file(crate::backdrop::V1_FILE).or_else(|| self.vol_dat_file(crate::backdrop::V2_FILE))
    }

    /// Path to a standalone `backdrop.mp4` placed inside the collection folder, if present.
    pub fn backdrop_mp4(&self) -> Option<PathBuf> {
        self.vol_dat_file(crate::backdrop::BACKDROP_COPY_FILE)
    }
}

/// Where a game's ROMs are read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RomSource {
    /// The Legacy Collection installed: the ROMs in its archives.
    Collection(Install),
    /// ROM files (a folder's, or each one named): each one's header says which ROM it is, and a file that is none
    /// asked for is passed over.
    Files(Vec<PathBuf>),
    /// Copies of the collection's ROMs, as a browser keeps them (saito's `games`): in the folder given, each its
    /// archive entry as it was, compressed, in a zip of its own named by its game code (`BR6E.zip`: [`copy_of`]),
    /// stowed (`saito_files::stow`) and read into memory as a game wants them ([`Rom::read`]).
    Copies(PathBuf),
    /// Loose images alongside an install or stowed copies. The base keeps
    /// providing the collection's art, music and video.
    WithFiles { base: Box<RomSource>, files: Vec<PathBuf> },
}

/// A ROM of a [`RomSource`]: where it is, and the game code its header says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rom {
    pub code: String,
    pub at: RomAt,
}

/// Where a [`Rom`] is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RomAt {
    /// An entry of one of the collection's archives: its place in the archive, and its name there.
    Entry { archive: PathBuf, entry: usize, name: String },
    /// A file of its own.
    File(PathBuf),
}

impl fmt::Display for RomAt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RomAt::Entry { archive, name, .. } => write!(f, "{name} in {}", archive.display()),
            RomAt::File(path) => write!(f, "{}", path.display()),
        }
    }
}

impl fmt::Display for RomSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RomSource::Collection(install) => write!(f, "the Legacy Collection in {}", install.data.display()),
            RomSource::Files(files) => match common_folder(files) {
                Some(dir) => write!(f, "the ROM files in {}", dir.display()),
                None => write!(f, "the ROM files given"),
            },
            RomSource::Copies(dir) => write!(f, "the Legacy Collection's ROMs kept in {}", dir.display()),
            RomSource::WithFiles { base, files } => write!(f, "{base} and {} additional ROM file(s)", files.len()),
        }
    }
}

/// The folder every one of `files` is in, if they share one.
fn common_folder(files: &[PathBuf]) -> Option<&Path> {
    let first = files.first()?.parent()?;
    files.iter().all(|f| f.parent() == Some(first)).then_some(first)
}

impl RomSource {
    pub fn install(&self) -> Option<&Install> {
        match self {
            Self::Collection(install) => Some(install),
            Self::WithFiles { base, .. } => base.install(),
            _ => None,
        }
    }

    /// Merge additional folders, preserving volumes already in use. Copies
    /// are a complete set, refreshed in place by the sandboxed picker.
    pub fn merged(self, incoming: Self) -> Self {
        match (self, incoming) {
            (source, Self::Files(files)) | (Self::Files(files), source) => source.with_files(files),
            (source, Self::WithFiles { base, files }) => source.merged(*base).with_files(files),
            (Self::WithFiles { base, files }, other) => base.merged(other).with_files(files),
            (Self::Collection(a), Self::Collection(b)) => Self::Collection(Install::merge([a, b]).expect("two installs")),
            (_, incoming) => incoming,
        }
    }

    /// Preserve a collection or a set of stored copies when adding loose
    /// images. File order is stable across a restart.
    pub fn with_files(self, more: Vec<PathBuf>) -> Self {
        if more.is_empty() {
            return self;
        }
        let (base, mut files) = match self {
            Self::Files(files) => (None, files),
            Self::WithFiles { base, files } => (Some(base), files),
            other => (Some(Box::new(other)), Vec::new()),
        };
        for path in more {
            if !files.contains(&path) {
                files.push(path);
            }
        }
        match base {
            Some(base) => Self::WithFiles { base, files },
            None => Self::Files(files),
        }
    }

    /// An explicit file selection supersedes earlier images of the same game.
    /// Leave all files on disk alone, including the previous choice.
    pub fn select_file(self, code: &str, path: &Path) -> Self {
        self.select_for_codes(&[code], path)
    }

    /// Remove alternate regional images from the loose files as well.
    pub fn select_for_codes(mut self, codes: &[&str], path: &Path) -> Self {
        if let Self::Files(files) | Self::WithFiles { files, .. } = &mut self {
            files.retain(|p| p != path && file_code(p).ok().flatten().is_none_or(|code| !codes.contains(&code.as_str())));
        }
        self.with_files(vec![path.to_owned()])
    }

    /// A single source for clients that mount one game at a time, such
    /// as a replay running under an older simulation kernel.
    pub fn for_codes(&self, codes: &[String]) -> Self {
        if let Self::WithFiles { base, files } = self {
            let loose = Self::Files(files.clone());
            if loose.find(codes).is_ok() {
                return loose;
            }
            if base.find(codes).is_ok() {
                return base.for_codes(codes);
            }
        }
        self.clone()
    }

    /// DS images immediately inside a user-selected folder, filtered by
    /// header and version code before the application keeps a path.
    pub fn ds_files(path: &Path, accept: impl Fn(&str) -> bool) -> Vec<PathBuf> {
        let matches = |p: &Path| {
            saito_files::is_file(p)
                && file_header(p).is_ok_and(|h| {
                    crate::header_code(&h).is_some_and(&accept)
                        && saito_files::metadata(p).is_ok_and(|m| crate::nds::image_fits(&h, m.len()))
                })
        };
        if saito_files::is_file(path) {
            return if matches(path) { vec![path.to_owned()] } else { Vec::new() };
        }
        let Ok(read) = saito_files::read_dir(path) else { return Vec::new() };
        let mut files: Vec<_> = read
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("nds")) && matches(p))
            .collect();
        files.sort();
        files
    }

    /// The ROMs in `folder`: the Legacy Collection installed there (its own folder, its `exe` or its `exe/data`:
    /// [`Install::at`]), else the files in it whose headers have a game code (each read only as far as its
    /// header). An error: the folder can't be read, or it is neither and holds no ROM.
    pub fn at(folder: &Path) -> Result<RomSource, Error> {
        if let Some(install) = Install::at(folder) {
            return Ok(RomSource::Collection(install).with_files(Self::ds_files(folder, |_| true)));
        }
        let read = saito_files::read_dir(folder).map_err(|e| Error(format!("{}: {e}", folder.display())))?;
        let mut files: Vec<PathBuf> = read
            .flatten()
            .map(|e| e.path())
            .filter(|p| saito_files::is_file(p) && file_code(p).is_ok_and(|c| c.is_some()))
            .collect();
        if files.is_empty() {
            return Err(Error(format!(
                "{} has no ROM: it is neither the Legacy Collection's folder (its own, its exe or its exe/data) nor a folder of ROM files",
                folder.display()
            )));
        }
        files.sort();
        Ok(RomSource::Files(files))
    }

    /// The ROMs across one or more folders (e.g. `$SAITO_ROMS` separated by `:` on Unix / `;` on Windows).
    /// Multiple Legacy Collection installs (such as Vol. 2 and Vol. 1) are merged into one [`RomSource::Collection`];
    /// multiple ROM-file folders are merged into one [`RomSource::Files`].
    pub fn from_paths(paths: &[PathBuf]) -> Result<RomSource, Error> {
        let mut errors = Vec::new();
        let sources = paths.iter().filter(|p| !p.as_os_str().is_empty()).filter_map(|path| match Self::at(path) {
            Ok(source) => Some(source),
            Err(e) => {
                errors.push(e.0);
                None
            }
        });
        if let Some(source) = sources.reduce(Self::merged) {
            return Ok(source);
        }
        Err(Error(if errors.is_empty() {
            "empty path list".to_string()
        } else {
            errors.join("; ")
        }))
    }

    /// The ROMs the tools and development read: `$SAITO_ROMS` ([`ROMS`]), one or more folders (separated by
    /// `:` on Unix or `;` on Windows) as [`RomSource::at`] takes them; unset, the Legacy Collection
    /// (Vol. 2 and/or Vol. 1) where Steam installed it. An error says how to name them.
    pub fn from_env() -> Result<RomSource, Error> {
        match std::env::var_os(ROMS) {
            Some(raw) => {
                let paths: Vec<PathBuf> = std::env::split_paths(&raw).collect();
                RomSource::from_paths(&paths).map_err(|e| Error(format!("${ROMS}: {e}")))
            }
            None => Install::find(None).map(RomSource::Collection).ok_or_else(|| {
                Error(format!(
                    "no ROMs: ${ROMS} isn't set, and Steam has no Battle Network Legacy Collection installed; set ${ROMS} to the collection's folder, or to a folder of its ROMs"
                ))
            }),
        }
    }

    /// The ROMs of the game codes `codes` (a game's recipe's: every one required), in their order, as each one's
    /// header says: the first of each code (a copy of one is passed over). An archive or a file that doesn't read
    /// is passed over (and said in the log: the `log` crate's). Err: the codes no ROM is of, with the ROMs found.
    pub fn find(&self, codes: &[String]) -> Result<Vec<Rom>, (Vec<String>, Vec<Rom>)> {
        let mut found: Vec<Rom> = Vec::new();
        let mut keep = |rom: Rom| {
            if !found.iter().any(|r| r.code == rom.code) {
                found.push(rom);
            }
        };
        match self {
            RomSource::Collection(install) => {
                for archive in &install.archives {
                    match scan(archive, codes) {
                        Ok(roms) => roms.into_iter().for_each(&mut keep),
                        Err(why) => log::warn!("reading {}: {why}", archive.display()),
                    }
                }
            }
            RomSource::Files(files) | RomSource::WithFiles { files, .. } => {
                for file in files {
                    match file_code(file) {
                        Ok(Some(code)) if codes.contains(&code) => keep(Rom { code, at: RomAt::File(file.clone()) }),
                        Ok(_) => {}
                        Err(why) => log::warn!("reading {}: {why}", file.display()),
                    }
                }
                if let RomSource::WithFiles { base, .. } = self {
                    base.find(codes).unwrap_or_else(|(_, found)| found).into_iter().for_each(&mut keep);
                }
            }
            // (Each copy by its name: its game code, as its copy was made. None is read till a game wants it.)
            RomSource::Copies(dir) => {
                for copy in saito_files::stowed(dir) {
                    let code = copy.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    if copy.extension().is_some_and(|e| e == "zip") && codes.contains(&code) {
                        keep(Rom { at: RomAt::Entry { archive: copy, entry: 0, name: format!("{code}.srl") }, code });
                    }
                }
            }
        }
        found.sort_by_key(|r| codes.iter().position(|c| *c == r.code));
        let missing: Vec<String> = codes.iter().filter(|c| !found.iter().any(|r| r.code == **c)).cloned().collect();
        if missing.is_empty() { Ok(found) } else { Err((missing, found)) }
    }

    /// Copies of the ROMs of the game codes `codes` this source has (those it hasn't are passed over), as
    /// [`RomSource::Copies`] keeps them, stowed in folder `dir` (`saito_files::stow`): what a browser keeps
    /// of the collection chosen, so that the next start needs no folder chosen. How many there are.
    pub fn keep_copies(&self, codes: &[String], dir: &Path) -> Result<usize, Error> {
        let roms = self.find(codes).unwrap_or_else(|(_, found)| found);
        for rom in &roms {
            let copy = make_copy(rom, true)?;
            saito_files::stow(&dir.join(format!("{}.zip", rom.code)), copy).map_err(|e| Error(format!("keeping {}: {e}", rom.at)))?;
        }
        if let Some(install) = self.install() {
            crate::hd_art::stow_cross_sheets(install, dir);
        }
        if let Some(vol1) = self.vol1_dat() {
            let dst = dir.join(crate::hd_art::VOL1_FILE);
            if let Err(e) = crate::hd_art::compact_vol1(&vol1, &dst) {
                log::warn!("compacting {} for HD chip art: {e}", vol1.display());
            }
        }
        if let Some(vol2) = self.vol2_dat() {
            let dst = dir.join(crate::hd_art::VOL2_FILE);
            if let Err(e) = crate::hd_art::compact_vol2(&vol2, &dst) {
                log::warn!("compacting {} for HD chip art: {e}", vol2.display());
            }
        }
        if let Some(backdrop) = self.backdrop_source() {
            if let Err(e) = crate::backdrop::stow_backdrop(&backdrop, dir) {
                log::warn!("keeping animated backdrop video from {backdrop:?}: {e}");
            }
        }
        Ok(roms.len())
    }

    /// Copies of the ROMs of the game codes `codes` this source has (those it hasn't are passed over), as
    /// [`RomSource::Copies`] keeps them: each its file's name there (`BR6E.zip`) and its bytes ([`copy_of`]),
    /// plus EXE6 HD cross-selection sheets (`cross_*.zip`), compacted HD chip art archives
    /// (`vol1.dat` / `vol2.dat`), and the extracted animated menu backdrop (`backdrop.mp4`) when available.
    /// What a device that has the collection sends one that hasn't (saito-nearby), which checks each
    /// ([`check_copy`], [`crate::hd_art::is_valid_cross_copy`], [`crate::hd_art::is_valid_vol_copy`],
    /// [`crate::backdrop::is_valid_backdrop_copy`]).
    pub fn copies(&self, codes: &[String]) -> Result<Vec<(String, Vec<u8>)>, Error> {
        let roms = self.find(codes).unwrap_or_else(|(_, found)| found);
        let mut copies: Vec<(String, Vec<u8>)> = roms.iter().map(|rom| Ok((format!("{}.zip", rom.code), copy_of(rom)?))).collect::<Result<_, Error>>()?;
        copies.extend(crate::hd_art::cross_copies(self));
        copies.extend(crate::hd_art::vol_art_copies(self));
        if let Some(backdrop) = self.backdrop_source() {
            match crate::backdrop::read_backdrop_mp4(&backdrop) {
                Ok(mp4) => copies.push((crate::backdrop::BACKDROP_COPY_FILE.to_string(), mp4)),
                Err(e) => log::warn!("reading animated backdrop video for transfer from {backdrop:?}: {e}"),
            }
        }
        Ok(copies)
    }

    /// Path to Legacy Collection Vol. 1's `vol1.dat` if this source has one (either a full install's
    /// `launcher/data/vol1.dat` or a compacted copy stowed alongside [`RomSource::Copies`]).
    pub fn vol1_dat(&self) -> Option<PathBuf> {
        match self {
            RomSource::WithFiles { base, .. } => base.vol1_dat(),
            RomSource::Collection(install) => install.vol1_dat(),
            RomSource::Copies(dir) => {
                let candidate = dir.join(crate::hd_art::VOL1_FILE);
                (saito_files::is_file(&candidate) || saito_files::stowed(dir).contains(&candidate)).then_some(candidate)
            }
            RomSource::Files(_) => None,
        }
    }

    /// Path to Legacy Collection Vol. 2's `vol2.dat` if this source has one (either a full install's
    /// `launcher/data/vol2.dat` or a compacted copy stowed alongside [`RomSource::Copies`]).
    pub fn vol2_dat(&self) -> Option<PathBuf> {
        match self {
            RomSource::WithFiles { base, .. } => base.vol2_dat(),
            RomSource::Collection(install) => install.vol2_dat(),
            RomSource::Copies(dir) => {
                let candidate = dir.join(crate::hd_art::VOL2_FILE);
                (saito_files::is_file(&candidate) || saito_files::stowed(dir).contains(&candidate)).then_some(candidate)
            }
            RomSource::Files(_) => None,
        }
    }

    /// Path to the HD chip art archive (`vol1.dat` or `vol2.dat`) for `game`, if this source has it.
    pub fn vol_dat_for_game(&self, game: &str) -> Option<PathBuf> {
        match crate::hd_art::vol_file_for_game(game)? {
            crate::hd_art::VOL1_FILE => self.vol1_dat(),
            crate::hd_art::VOL2_FILE => self.vol2_dat(),
            _ => None,
        }
    }

    /// Locate the Legacy Collection animated menu backdrop video (`v1.dat`, `v2.dat`, or stowed `backdrop.mp4`).
    pub fn backdrop_source(&self) -> Option<crate::backdrop::BackdropSource> {
        match self {
            RomSource::WithFiles { base, .. } => base.backdrop_source(),
            RomSource::Collection(install) => install
                .v_dat()
                .map(crate::backdrop::BackdropSource::VDat)
                .or_else(|| install.backdrop_mp4().map(crate::backdrop::BackdropSource::Mp4)),
            RomSource::Copies(dir) => {
                let stowed = saito_files::stowed(dir);
                let mp4 = dir.join(crate::backdrop::BACKDROP_COPY_FILE);
                if saito_files::is_file(&mp4) || stowed.contains(&mp4) {
                    return Some(crate::backdrop::BackdropSource::Mp4(mp4));
                }
                for name in [crate::backdrop::V1_FILE, crate::backdrop::V2_FILE] {
                    let candidate = dir.join(name);
                    if saito_files::is_file(&candidate) || stowed.contains(&candidate) {
                        return Some(crate::backdrop::BackdropSource::VDat(candidate));
                    }
                }
                None
            }
            RomSource::Files(_) => None,
        }
    }

    /// Every ROM `recipe` declares, read whole into a set for it ([`Recipe::extract`]). An error names the ROMs
    /// missing (the source hasn't the whole collection's), or the one that doesn't read.
    pub fn read(&self, recipe: &Recipe) -> Result<RomSet, Error> {
        let roms = self.find(recipe.roms()).map_err(|(missing, _)| {
            Error(format!(
                "{}: {} missing from {self} (the game's ROMs are {}: every one is needed)",
                recipe.game(),
                missing.join(", "),
                recipe.roms().join(", ")
            ))
        })?;
        let mut set = recipe.rom_set();
        for rom in &roms {
            set.insert(rom.read()?).map_err(|e| Error(format!("{}: {e}", rom.at)))?;
        }
        if !recipe.optional_roms.is_empty() {
            let optional = self.find(&recipe.optional_roms).unwrap_or_else(|(_, found)| found);
            for rom in optional {
                if let Err(e) = rom.read().and_then(|bytes| set.insert(bytes)) {
                    log::warn!("skipping optional {}: {e}", rom.code);
                }
            }
        }
        Ok(set)
    }
}

impl Rom {
    /// The ROM's bytes, read into memory (out of its archive, for one of the collection's; a copy kept is read in
    /// first: `saito_files::fetch`, which waits, off a page's main thread).
    pub fn read(&self) -> Result<Vec<u8>, Error> {
        let said = |e: &dyn fmt::Display| Error(format!("{}: {e}", self.at));
        match &self.at {
            RomAt::Entry { archive, entry, .. } => {
                saito_files::fetch(std::slice::from_ref(archive)).map_err(|e| said(&e))?;
                let mut zip = open(archive).map_err(|e| said(&e))?;
                let mut file = zip.by_index(*entry).map_err(|e| said(&e))?;
                let mut bytes = Vec::with_capacity(file.size() as usize);
                file.read_to_end(&mut bytes).map_err(|e| said(&e))?;
                Ok(bytes)
            }
            RomAt::File(path) => saito_files::read(path).map_err(|e| said(&e)),
        }
    }
}

/// A copy of `rom` as [`RomSource::Copies`] keeps it: a zip of one entry, `<code>.srl`, the ROM's archive entry as
/// it is there (its compressed bytes copied, not compressed again), or a ROM file's bytes stored.
pub fn copy_of(rom: &Rom) -> Result<Vec<u8>, Error> {
    make_copy(rom, false)
}

/// Only local copies retain the picker's basename. Nearby exports omit it.
fn make_copy(rom: &Rom, local: bool) -> Result<Vec<u8>, Error> {
    let said = |e: &dyn fmt::Display| Error(format!("copying {}: {e}", rom.at));
    let name = format!("{}.srl", rom.code);
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    match &rom.at {
        RomAt::Entry { archive, entry, .. } => {
            saito_files::fetch(std::slice::from_ref(archive)).map_err(|e| said(&e))?;
            let mut zip = open(archive).map_err(|e| said(&e))?;
            let file = zip.by_index_raw(*entry).map_err(|e| said(&e))?;
            out.raw_copy_file_rename(file, name).map_err(|e| said(&e))?;
        }
        RomAt::File(path) => {
            use std::io::Write;
            let bytes = saito_files::read(path).map_err(|e| said(&e))?;
            if local && let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                out.set_comment(format!("saito:name={name}"));
            }
            out.start_file(name, zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)).map_err(|e| said(&e))?;
            out.write_all(&bytes).map_err(|e| said(&e))?;
        }
    }
    Ok(out.finish().map_err(|e| said(&e))?.into_inner())
}

/// Read just the directory of a local copy. Old and received copies have no label.
/// The label is display text only, never a path to read or remove.
pub fn local_copy_name(path: &Path) -> Option<String> {
    let zip = open(path).ok()?;
    let code = path.file_stem()?.to_str()?;
    if zip.len() != 1 || zip.file_names().next()? != format!("{code}.srl") {
        return None;
    }
    let name = std::str::from_utf8(zip.comment()).ok().and_then(|s| s.strip_prefix("saito:name=")).unwrap_or_default();
    (!name.is_empty() && !name.contains(['/', '\\']) && !name.chars().any(char::is_control)).then_some(name)
        .or_else(|| path.file_name()?.to_str()).map(str::to_owned)
}

/// A copy another device sent ([`RomSource::copies`]), checked before it is kept as [`RomSource::Copies`] keeps one:
/// named `<code>.zip` for one of the game codes `codes`, a zip of the one entry `<code>.srl`, whose header says that
/// code, and which reads whole (its CRC-32 checked as it is). The code.
pub fn check_copy(name: &str, bytes: &[u8], codes: &[String]) -> Result<String, Error> {
    let said = |why: &dyn fmt::Display| Error(format!("the copy {name}: {why}"));
    let code = name.strip_suffix(".zip").filter(|c| codes.iter().any(|d| d == c)).ok_or_else(|| said(&"not a copy of a ROM a game wants"))?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| said(&e))?;
    if zip.len() != 1 {
        return Err(said(&format_args!("{} entries, where a copy has one", zip.len())));
    }
    let mut entry = zip.by_index(0).map_err(|e| said(&e))?;
    if entry.name() != format!("{code}.srl") {
        return Err(said(&format_args!("its entry is {}", entry.name())));
    }
    let mut header = Vec::with_capacity(crate::HEADER_LEN);
    (&mut entry).take(crate::HEADER_LEN as u64).read_to_end(&mut header).map_err(|e| said(&e))?;
    match crate::header_code(&header) {
        Some(c) if c == code => {}
        other => return Err(said(&format_args!("its ROM's header says {}", other.unwrap_or("no game code")))),
    }
    std::io::copy(&mut entry, &mut std::io::sink()).map_err(|e| said(&e))?;
    Ok(code.to_string())
}

/// All Legacy Collection folders (Vol. 2 and Vol. 1) found in Steam libraries.
fn steam_all() -> Vec<PathBuf> {
    // (The browser can't look for Steam: the player chooses the folder.)
    #[cfg(target_arch = "wasm32")]
    return Vec::new();
    #[cfg(not(target_arch = "wasm32"))]
    {
        let Ok(steams) = steamlocate::locate_all() else { return Vec::new() };
        let mut out = Vec::new();
        for app_id in STEAM_APP_IDS {
            if let Some(dir) = steams.iter().find_map(|steam| {
                let (app, library) = steam
                    .find_app(app_id)
                    .map_err(|e| log::warn!("finding Legacy Collection ({app_id}) in Steam: {e}"))
                    .ok()
                    .flatten()?;
                Some(library.resolve_app_dir(&app))
            }) && !out.contains(&dir)
            {
                out.push(dir);
            }
        }
        out
    }
}

/// The per-game archives in an install's data folder: each `exe*.dat` but the shared `exe.dat`.
fn archives(data: &Path) -> Vec<PathBuf> {
    let Ok(read) = saito_files::read_dir(data) else { return Vec::new() };
    let mut out: Vec<PathBuf> = read
        .flatten()
        .map(|entry| entry.path())
        .filter(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            name != "exe.dat" && name.starts_with("exe") && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("dat")) && saito_files::is_file(p)
        })
        .collect();
    out.sort();
    out
}

/// The ROMs of the game codes `codes` in one archive, by their headers: each `.srl` entry's first bytes read, no
/// more.
fn scan(archive: &Path, codes: &[String]) -> Result<Vec<Rom>, String> {
    let mut zip = open(archive)?;
    let mut out = Vec::new();
    for entry in 0..zip.len() {
        let mut file = zip.by_index(entry).map_err(|e| format!("entry {entry}: {e}"))?;
        let Some(name) = file.enclosed_name() else { continue };
        if !name.extension().is_some_and(|e| e.eq_ignore_ascii_case("srl")) || !file.is_file() {
            continue;
        }
        let name = name.to_string_lossy().into_owned();
        let mut header = Vec::with_capacity(crate::HEADER_LEN);
        (&mut file).take(crate::HEADER_LEN as u64).read_to_end(&mut header).map_err(|e| format!("{name}: {e}"))?;
        if let Some(code) = crate::header_code(&header).filter(|c| codes.iter().any(|d| d == c)) {
            out.push(Rom { code: code.to_string(), at: RomAt::Entry { archive: archive.to_path_buf(), entry, name } });
        }
    }
    Ok(out)
}

/// The game code a file's header says, reading no more than the header: none for a file too short to have one,
/// or with no game code there.
fn file_code(path: &Path) -> Result<Option<String>, String> {
    Ok(crate::header_code(&file_header(path)?).map(str::to_string))
}

fn file_header(path: &Path) -> Result<Vec<u8>, String> {
    let file = saito_files::File::open(path).map_err(|e| e.to_string())?;
    let mut header = Vec::with_capacity(crate::HEADER_LEN);
    file.take(crate::HEADER_LEN as u64).read_to_end(&mut header).map_err(|e| e.to_string())?;
    Ok(header)
}

fn open(archive: &Path) -> Result<zip::ZipArchive<saito_files::File>, String> {
    let file = saito_files::File::open(archive).map_err(|e| e.to_string())?;
    zip::ZipArchive::new(file).map_err(|e| e.to_string())
}

/// What tests of a source are made from: ROMs and archives of made-up bytes.
#[cfg(any(test, feature = "testing"))]
pub mod testing {
    use std::io::Write;
    use std::path::Path;

    /// A ROM's bytes as far as the code under test looks: `len` bytes, its header's game code `code`, and the
    /// rest a pattern.
    pub fn fake_rom(code: &str, len: usize) -> Vec<u8> {
        let mut rom: Vec<u8> = (0..len).map(|i| (i * 7 % 251) as u8).collect();
        rom[0xac..0xb0].copy_from_slice(code.as_bytes());
        rom
    }

    /// A zip archive at `path` of `entries` (a name and its bytes), compressed as the collection's may be.
    pub fn archive(path: &Path, entries: &[(&str, &[u8])]) {
        saito_files::create_dir_all(path.parent().unwrap()).unwrap();
        let mut zip = zip::ZipWriter::new(saito_files::File::create(path).unwrap());
        for (name, bytes) in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{archive, fake_rom};
    use super::*;

    fn codes(c: &[&str]) -> Vec<String> {
        c.iter().map(|c| c.to_string()).collect()
    }

    /// An install is found from its own folder, its `exe` folder or its `exe/data`; its per-game archives are
    /// listed and the shared one isn't; and a folder of none is no install.
    #[test]
    fn an_install_is_found_from_any_of_its_folders() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("exe").join("data");
        archive(&data.join("exe.dat"), &[("bg/a.tga", b"art")]);
        archive(&data.join("exe6.dat"), &[]);
        archive(&data.join("exe4.dat"), &[]);
        saito_files::write(data.join("notes.txt"), b"").unwrap();
        let install = Install { data: data.clone(), archives: vec![data.join("exe4.dat"), data.join("exe6.dat")] };
        assert_eq!(Install::at(dir.path()).as_ref(), Some(&install));
        assert_eq!(Install::at(&dir.path().join("exe")).as_ref(), Some(&install));
        assert_eq!(Install::at(&data).as_ref(), Some(&install));
        assert_eq!(Install::find(Some(dir.path())), Some(install.clone()));
        assert_eq!(RomSource::at(&data).unwrap(), RomSource::Collection(install));
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(Install::at(empty.path()), None);
        assert_eq!(Install::at(&empty.path().join("missing")), None);
        assert!(RomSource::at(empty.path()).unwrap_err().to_string().contains("has no ROM"));
        assert!(RomSource::at(&empty.path().join("missing")).is_err());
    }

    /// The ROMs are the archives' `.srl` entries of the codes asked for, by their headers, wherever in an archive
    /// they are, in the codes' order; anything else is passed over, and so is a second copy of one game code, and
    /// an archive that isn't one. Codes no archive has are said, with the ROMs found. Each reads back whole.
    #[test]
    fn the_roms_are_found_by_their_headers_and_read_whole() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("exe").join("data");
        let (us, jp, other) = (fake_rom("BR6E", 0x1000), fake_rom("BR5J", 0x2000), fake_rom("AREE", 0x1000));
        archive(&data.join("exe6.dat"), &[("exe6_rom_e.srl", &us), ("readme.txt", b"BR6E"), ("roms/exe6f_rom_f.srl", &jp), ("exe1_rom_e.srl", &other)]);
        archive(&data.join("exe7.dat"), &[("again/exe6_rom_e.srl", &us)]);
        saito_files::write(data.join("exe5.dat"), b"not a zip").unwrap();
        let RomSource::Collection(install) = RomSource::at(dir.path()).unwrap() else { panic!("an install") };
        assert_eq!(install.archives.len(), 3);
        let source = RomSource::Collection(install);
        let roms = source.find(&codes(&["BR5J", "BR6E"])).unwrap();
        let found: Vec<(String, &str)> = roms.iter().map(|r| (r.at.to_string(), r.code.as_str())).collect();
        let at = |name: &str| format!("{name} in {}", data.join("exe6.dat").display());
        assert_eq!(found, [(at("roms/exe6f_rom_f.srl"), "BR5J"), (at("exe6_rom_e.srl"), "BR6E")]);
        let (missing, some) = source.find(&codes(&["BR6E", "BR5E", "BR6J", "BR5J"])).unwrap_err();
        assert_eq!((missing, some.len()), (codes(&["BR5E", "BR6J"]), 2));
        assert_eq!(roms[1].read().unwrap(), us);
        assert_eq!(roms[0].read().unwrap(), jp);
        // An archive gone since: a failure to read, said in words for the log.
        saito_files::remove_file(data.join("exe6.dat")).unwrap();
        assert!(roms[1].read().unwrap_err().to_string().contains("exe6_rom_e.srl"));
    }

    /// Copies kept of a collection's ROMs (a browser's): each a zip of its one entry, compressed as the archive
    /// had it, named by its game code; found by their names and read back whole, the ROM's own bytes. A ROM file's
    /// copy is stored. Codes the source hasn't are passed over.
    #[test]
    fn copies_of_the_roms_kept_read_back_whole() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("exe").join("data");
        let (us, jp) = (fake_rom("BR6E", 0x4000), fake_rom("BR5J", 0x2000));
        archive(&data.join("exe6.dat"), &[("exe6_rom_e.srl", &us), ("roms/exe6f_rom_f.srl", &jp)]);
        let kept = dir.path().join("kept");
        let source = RomSource::at(dir.path()).unwrap();
        assert_eq!(source.keep_copies(&codes(&["BR6E", "BR5J", "BR6J"]), &kept).unwrap(), 2);
        let copy = zip::ZipArchive::new(std::fs::File::open(kept.join("BR6E.zip")).unwrap()).unwrap();
        assert_eq!((copy.len(), copy.name_for_index(0)), (1, Some("BR6E.srl")));
        let copies = RomSource::Copies(kept.clone());
        let roms = copies.find(&codes(&["BR6E", "BR5J"])).unwrap();
        assert_eq!((roms[0].read().unwrap(), roms[1].read().unwrap()), (us.clone(), jp));
        assert_eq!(copies.find(&codes(&["BR6E", "BR6J"])).unwrap_err().0, codes(&["BR6J"]));
        // (Compressed as the archive had it: no bigger than the entry there.)
        let size = |path: &Path, name: &str| zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap().by_name(name).unwrap().compressed_size();
        assert_eq!(size(&kept.join("BR6E.zip"), "BR6E.srl"), size(&data.join("exe6.dat"), "exe6_rom_e.srl"));
        // A ROM file's copy, stored.
        let files = tempfile::tempdir().unwrap();
        saito_files::write(files.path().join("b.gba"), &us).unwrap();
        let from_files = files.path().join("kept");
        assert_eq!(RomSource::at(files.path()).unwrap().keep_copies(&codes(&["BR6E"]), &from_files).unwrap(), 1);
        assert_eq!(RomSource::Copies(from_files).find(&codes(&["BR6E"])).unwrap()[0].read().unwrap(), us);
    }

    /// The copies a device sends are each named and made as a kept one; the receiver's check takes them, and refuses
    /// a copy of a ROM no game wants, one named for another code than its header's, one that isn't a copy's shape, and
    /// one whose bytes were changed.
    #[test]
    fn copies_sent_are_checked() {
        let dir = tempfile::tempdir().unwrap();
        let (us, jp) = (fake_rom("BR6E", 0x4000), fake_rom("BR5J", 0x2000));
        archive(&dir.path().join("exe").join("data").join("exe6.dat"), &[("exe6_rom_e.srl", &us), ("roms/exe6f_rom_f.srl", &jp)]);
        let wanted = codes(&["BR6E", "BR5J"]);
        let sent = RomSource::at(dir.path()).unwrap().copies(&wanted).unwrap();
        assert_eq!(sent.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["BR6E.zip", "BR5J.zip"]);
        for (name, bytes) in &sent {
            assert_eq!(check_copy(name, bytes, &wanted).unwrap(), name.trim_end_matches(".zip"));
        }
        let (name, bytes) = &sent[0];
        assert!(check_copy(name, bytes, &codes(&["BR5J"])).is_err(), "no game wants it");
        assert!(check_copy("BR5J.zip", bytes, &wanted).is_err(), "named for another code");
        let two = dir.path().join("two.zip");
        archive(&two, &[("BR6E.srl", &us), ("BR5J.srl", &jp)]);
        assert!(check_copy(name, &std::fs::read(&two).unwrap(), &wanted).is_err(), "two entries");
        let misnamed = dir.path().join("misnamed.zip");
        archive(&misnamed, &[("BR6E.srl", &jp)]);
        assert!(check_copy(name, &std::fs::read(&misnamed).unwrap(), &wanted).is_err(), "another ROM's header");
        let mut changed = bytes.clone();
        let middle = changed.len() / 2;
        changed[middle] ^= 0xff;
        assert!(check_copy(name, &changed, &wanted).is_err(), "changed");
    }

    fn fake_ds() -> Vec<u8> {
        let mut ds = vec![0u8; 0x800];
        ds[12..16].copy_from_slice(b"B6XJ");
        for (p, value) in [(0x20, 0x200u32), (0x2c, 0x100), (0x40, 0x300), (0x44, 0x20), (0x48, 0x320), (0x4c, 8)] {
            ds[p..p + 4].copy_from_slice(&value.to_le_bytes());
        }
        ds
    }

    #[test]
    fn nitro_and_gba_headers_are_distinct_even_with_misleading_file_names() {
        let dir = tempfile::tempdir().unwrap();
        let mut ds = fake_ds();
        let jp = fake_rom("AREJ", 0x800);
        saito_files::write(dir.path().join("one.gba"), &ds).unwrap();
        saito_files::write(dir.path().join("other.nds"), &jp).unwrap();
        let files = RomSource::at(dir.path()).unwrap();
        let codes = ["B6XJ".to_owned(), "AREJ".to_owned()];
        let found = files.find(&codes).unwrap();
        assert_eq!(found[0].read().unwrap(), ds);
        assert_eq!(found[1].read().unwrap(), jp);
        assert_eq!(check_copy("B6XJ.zip", &copy_of(&found[0]).unwrap(), &codes).unwrap(), "B6XJ");
        assert!(check_copy("B6XJ.zip", &copy_of(&found[1]).unwrap(), &codes).is_err());
        assert_eq!(crate::header_code(&ds[..0x50]), None);
        // Four letters at 0x0C alone also occur in non-ROM files.
        ds[0x40..0x50].fill(0);
        assert_eq!(crate::header_code(&ds), None);
    }

    #[test]
    fn overlapping_cartridge_codes_do_not_cross_platforms() {
        let dir = tempfile::tempdir().unwrap();
        let mut leo = fake_ds();
        leo[12..16].copy_from_slice(b"A6BJ");
        saito_files::write(dir.path().join("01.gba"), &leo).unwrap();
        saito_files::write(dir.path().join("02.nds"), &fake_rom("B6XJ", 0x800)).unwrap();
        saito_files::write(dir.path().join("oss.nds"), &fake_ds()).unwrap();
        let source = RomSource::at(dir.path()).unwrap();
        assert!(source.find(&codes(&["A6BJ"])).is_err());
        assert_eq!(source.find(&codes(&["B6XJ"])).unwrap()[0].read().unwrap(), fake_ds());
        let gba = fake_rom("A6BJ", 0x800);
        saito_files::write(dir.path().join("03.gba"), &gba).unwrap();
        let source = RomSource::at(dir.path()).unwrap();
        assert_eq!(source.find(&codes(&["A6BJ"])).unwrap()[0].read().unwrap(), gba);
    }

    #[test]
    fn standalone_ds_and_collection_roms_survive_both_import_orders_and_stowing() {
        let lc = tempfile::tempdir().unwrap();
        let loose = tempfile::tempdir().unwrap();
        let mobile = tempfile::tempdir().unwrap();
        let gba = fake_rom("AREJ", 0x800);
        let ds = fake_ds();
        let image = loose.path().join("player.NDS");
        let one = codes(&["AREJ"]);
        let oss = codes(&["B6XJ"]);
        let both = codes(&["B6XJ", "AREJ"]);
        archive(&lc.path().join("exe1.dat"), &[("one.srl", &gba)]);
        let art = lc.path().join("vol1.dat");
        saito_files::write(&art, b"art").unwrap();
        saito_files::write(&image, &ds).unwrap();
        for paths in [
            [lc.path().to_owned(), loose.path().to_owned()],
            [loose.path().to_owned(), lc.path().to_owned()],
        ] {
            let source = RomSource::from_paths(&paths).unwrap();
            assert_eq!(source.vol1_dat().as_deref(), Some(art.as_path()));
            let found = source.find(&both).unwrap();
            assert_eq!(found[0].read().unwrap(), ds);
            assert_eq!(found[1].read().unwrap(), gba);
            assert_eq!(source.for_codes(&oss), RomSource::Files(vec![image.clone()]));
            assert_eq!(source.for_codes(&one), RomSource::at(lc.path()).unwrap());
            assert_eq!(source.clone().merged(source.clone()), source);
        }
        let kept = mobile.path();
        let collection = RomSource::at(lc.path()).unwrap();
        let files = RomSource::at(loose.path()).unwrap();
        assert_eq!(collection.keep_copies(&one, kept).unwrap(), 1);
        let copies = RomSource::Copies(kept.to_owned());
        assert_eq!(copies.clone().merged(files.clone()).find(&both).unwrap().len(), 2);
        assert_eq!(files.keep_copies(&oss, kept).unwrap(), 1);
        assert_eq!(local_copy_name(&kept.join("B6XJ.zip")).as_deref(), Some("player.NDS"));
        let export = files.copies(&oss).unwrap();
        let zip = zip::ZipArchive::new(std::io::Cursor::new(&export[0].1)).unwrap();
        assert!(zip.comment().is_empty());
        let found = copies.find(&both).unwrap();
        assert_eq!(found[0].read().unwrap(), ds);
        assert_eq!(found[1].read().unwrap(), gba);
        assert_eq!(saito_files::read(&image).unwrap(), ds);
        saito_files::write(lc.path().join("same-dir.nds"), &ds).unwrap();
        assert_eq!(RomSource::at(lc.path()).unwrap().find(&both).unwrap().len(), 2);
    }

    #[test]
    fn ds_picker_checks_the_code_tables_and_arm9_before_accepting_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("chosen.nds");
        let ds = fake_ds();
        saito_files::write(&image, &ds).unwrap();
        let accept = |code: &str| code == "B6XJ";
        assert_eq!(RomSource::ds_files(dir.path(), accept), vec![image.clone()]);
        assert_eq!(RomSource::ds_files(&image, accept), vec![image.clone()]);
        assert!(RomSource::ds_files(&image, |code| code == "A5TJ").is_empty());
        for len in [0, 32, 0x200, 0x327] {
            saito_files::write(&image, &ds[..len]).unwrap();
            assert!(RomSource::ds_files(&image, accept).is_empty());
        }
        let mut bad = ds;
        bad[0x2c..0x30].copy_from_slice(&0x800u32.to_le_bytes());
        saito_files::write(&image, &bad).unwrap();
        assert!(RomSource::ds_files(&image, accept).is_empty());
    }

    /// A folder of ROM files: each file whose header is of a code asked for, whatever its name; a file that is
    /// no ROM, or another game's, is passed over, and so is a second copy.
    #[test]
    fn a_folder_of_rom_files() {
        let dir = tempfile::tempdir().unwrap();
        let (us, jp) = (fake_rom("BR6E", 0x1000), fake_rom("BR5J", 0x1000));
        saito_files::write(dir.path().join("b.gba"), &us).unwrap();
        saito_files::write(dir.path().join("c.srl"), &us).unwrap();
        saito_files::write(dir.path().join("a.srl"), &jp).unwrap();
        saito_files::write(dir.path().join("game.sav"), [0u8; 0x40]).unwrap();
        saito_files::write(dir.path().join("other.gba"), fake_rom("AREE", 0x1000)).unwrap();
        saito_files::create_dir_all(dir.path().join("sub")).unwrap();
        let source = RomSource::at(dir.path()).unwrap();
        assert!(matches!(&source, RomSource::Files(f) if f.len() == 4), "the save isn't one: {source:?}");
        assert_eq!(source.to_string(), format!("the ROM files in {}", dir.path().display()));
        let roms = source.find(&codes(&["BR6E", "BR5J"])).unwrap();
        assert_eq!(roms.iter().map(|r| (r.code.as_str(), r.at.clone())).collect::<Vec<_>>(), [
            ("BR6E", RomAt::File(dir.path().join("b.gba"))),
            ("BR5J", RomAt::File(dir.path().join("a.srl")))
        ]);
        assert_eq!(roms[0].read().unwrap(), us);
        assert_eq!(source.find(&codes(&["BR6E", "BR5E"])).unwrap_err().0, codes(&["BR5E"]));
    }

    /// A merged Vol. 1 + Vol. 2 install resolves ROMs and launcher `vol1.dat` / `vol2.dat` archives from both roots.
    #[test]
    fn merged_vol1_and_vol2_install_resolves_both_volumes() {
        let dir = tempfile::tempdir().unwrap();
        let v1_root = dir.path().join("vol1");
        let v2_root = dir.path().join("vol2");
        let v1_data = v1_root.join("exe").join("data");
        let v2_data = v2_root.join("exe").join("data");
        let exe3_w = fake_rom("A6BE", 0x1000);
        let exe6_f = fake_rom("BR6E", 0x1000);
        archive(&v1_data.join("exe3.dat"), &[("exe3/rom_e.srl", &exe3_w)]);
        archive(&v2_data.join("exe6f.dat"), &[("exe6f/rom_e.srl", &exe6_f)]);
        let v1_art = v1_root.join("launcher").join("data").join("vol1.dat");
        let v2_art = v2_root.join("launcher").join("data").join("vol2.dat");
        saito_files::create_dir_all(v1_art.parent().unwrap()).unwrap();
        saito_files::create_dir_all(v2_art.parent().unwrap()).unwrap();
        saito_files::write(&v1_art, b"v1").unwrap();
        saito_files::write(&v2_art, b"v2").unwrap();

        let install = Install {
            data: v2_data.clone(),
            archives: vec![v2_data.join("exe6f.dat"), v1_data.join("exe3.dat")],
        };
        let source = RomSource::Collection(install);
        let found = source.find(&codes(&["A6BE", "BR6E"])).unwrap();
        assert_eq!(found[0].read().unwrap(), exe3_w);
        assert_eq!(found[1].read().unwrap(), exe6_f);
        assert_eq!(source.vol_dat_for_game("exe3"), Some(v1_art));
        assert_eq!(source.vol_dat_for_game("exe6"), Some(v2_art));
        assert_eq!(source.vol_dat_for_game("unknown"), None);
    }

    /// Pointing at Steam's Vol. 2 (or Vol. 1) folder automatically merges the sibling volume sitting beside it;
    /// `RomSource::from_paths` also merges arbitrary separate Vol. 2 + Vol. 1 folders.
    #[test]
    fn sibling_and_multi_path_discovery_merges_vol1_and_vol2() {
        let common = tempfile::tempdir().unwrap();
        let v1_root = common.path().join(VOL1_DIR_NAME);
        let v2_root = common.path().join(VOL2_DIR_NAME);
        let exe3_w = fake_rom("A6BE", 0x1000);
        let exe6_f = fake_rom("BR6E", 0x1000);
        archive(&v1_root.join("exe").join("data").join("exe3.dat"), &[("exe3/rom_e.srl", &exe3_w)]);
        archive(&v2_root.join("exe").join("data").join("exe6f.dat"), &[("exe6f/rom_e.srl", &exe6_f)]);

        // Passing ONLY Vol. 2 discovers sibling Vol. 1 too.
        let from_v2 = RomSource::at(&v2_root).unwrap();
        assert_eq!(from_v2.find(&codes(&["A6BE", "BR6E"])).unwrap().len(), 2);

        // Passing the parent `steamapps/common` discovers both.
        let from_parent = RomSource::at(common.path()).unwrap();
        assert_eq!(from_parent.find(&codes(&["A6BE", "BR6E"])).unwrap().len(), 2);

        // Passing two unrelated custom directories via `from_paths` merges both.
        let sep = tempfile::tempdir().unwrap();
        let a = sep.path().join("custom_a");
        let b = sep.path().join("custom_b");
        archive(&a.join("exe").join("data").join("exe6f.dat"), &[("exe6f/rom_e.srl", &exe6_f)]);
        archive(&b.join("exe").join("data").join("exe3.dat"), &[("exe3/rom_e.srl", &exe3_w)]);
        let merged = RomSource::from_paths(&[a, b]).unwrap();
        assert_eq!(merged.find(&codes(&["A6BE", "BR6E"])).unwrap().len(), 2);

        // Passing a custom parent folder containing arbitrarily named Vol. 1 / Vol. 2 subfolders merges both.
        let custom_parent = tempfile::tempdir().unwrap();
        let sub1 = custom_parent.path().join("bnlc_part1");
        let sub2 = custom_parent.path().join("bnlc_part2");
        archive(&sub1.join("exe").join("data").join("exe3.dat"), &[("exe3/rom_e.srl", &exe3_w)]);
        archive(&sub2.join("exe").join("data").join("exe6f.dat"), &[("exe6f/rom_e.srl", &exe6_f)]);
        let v1_art = sub1.join("launcher").join("data").join("vol1.dat");
        let v2_art = sub2.join("launcher").join("data").join("vol2.dat");
        saito_files::create_dir_all(v1_art.parent().unwrap()).unwrap();
        saito_files::create_dir_all(v2_art.parent().unwrap()).unwrap();
        saito_files::write(&v1_art, b"v1").unwrap();
        saito_files::write(&v2_art, b"v2").unwrap();
        let from_custom_parent = RomSource::at(custom_parent.path()).unwrap();
        assert_eq!(from_custom_parent.find(&codes(&["A6BE", "BR6E"])).unwrap().len(), 2);
        assert_eq!(from_custom_parent.vol1_dat(), Some(v1_art));
        assert_eq!(from_custom_parent.vol2_dat(), Some(v2_art));

        // Passing a single flat folder containing both volumes' `.dat` archives + `vol1.dat` / `vol2.dat`.
        let flat = tempfile::tempdir().unwrap();
        archive(&flat.path().join("exe3.dat"), &[("exe3/rom_e.srl", &exe3_w)]);
        archive(&flat.path().join("exe6f.dat"), &[("exe6f/rom_e.srl", &exe6_f)]);
        saito_files::write(flat.path().join("vol1.dat"), b"v1").unwrap();
        saito_files::write(flat.path().join("vol2.dat"), b"v2").unwrap();
        let from_flat = RomSource::at(flat.path()).unwrap();
        assert_eq!(from_flat.find(&codes(&["A6BE", "BR6E"])).unwrap().len(), 2);
        assert_eq!(from_flat.vol1_dat(), Some(flat.path().join("vol1.dat")));
        assert_eq!(from_flat.vol2_dat(), Some(flat.path().join("vol2.dat")));
    }

    #[test]
    fn keep_copies_and_nearby_copies_extract_backdrop_mp4_from_v2_dat() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("exe").join("data");
        archive(&data.join("exe6.dat"), &[("exe6/rom_e.srl", &fake_rom("BR6E", 0x200))]);
        let mp4 = b"\x00\x00\x00\x18ftypmp42\x00\x00\x00\x00mp42isom";
        let mut v2_bytes = Vec::new();
        v2_bytes.extend_from_slice(&1u32.to_le_bytes());
        v2_bytes.extend_from_slice(&crate::backdrop::BACKDROP_HASH.to_le_bytes());
        v2_bytes.extend_from_slice(&16u32.to_le_bytes());
        v2_bytes.extend_from_slice(&(mp4.len() as u32).to_le_bytes());
        v2_bytes.extend_from_slice(mp4);
        // Place v2.dat directly in the collection root (and also verify flat & launcher/data layouts).
        let v2_path = dir.path().join("v2.dat");
        saito_files::write(&v2_path, &v2_bytes).unwrap();

        let source = RomSource::at(dir.path()).unwrap();
        assert_eq!(source.backdrop_source(), Some(crate::backdrop::BackdropSource::VDat(v2_path)));

        let kept = tempfile::tempdir().unwrap();
        assert_eq!(source.keep_copies(&codes(&["BR6E"]), kept.path()).unwrap(), 1);
        let copies_source = RomSource::Copies(kept.path().to_path_buf());
        assert_eq!(
            copies_source.backdrop_source(),
            Some(crate::backdrop::BackdropSource::Mp4(kept.path().join(crate::backdrop::BACKDROP_COPY_FILE)))
        );
        assert_eq!(saito_files::read(kept.path().join(crate::backdrop::BACKDROP_COPY_FILE)).unwrap(), mp4);

        let transferred = source.copies(&codes(&["BR6E"])).unwrap();
        let (_, transferred_mp4) = transferred
            .iter()
            .find(|(name, _)| name == crate::backdrop::BACKDROP_COPY_FILE)
            .expect("nearby copies should include backdrop.mp4");
        assert!(crate::backdrop::is_valid_backdrop_copy(crate::backdrop::BACKDROP_COPY_FILE, transferred_mp4));
        assert_eq!(transferred_mp4, mp4);

        #[cfg(not(target_arch = "wasm32"))]
        {
            assert!(ARCHIVES.contains(&"v2.dat"));
            assert!(ARCHIVES.contains(&"launcher/data/v2.dat"));
            assert!(ARCHIVES.contains(&"exe/data/v2.dat"));
            assert!(ARCHIVES.contains(&"*/v2.dat"));
            assert!(ARCHIVES.contains(&"*/launcher/data/v2.dat"));
        }
    }

    /// Smoke test against a real Legacy Collection Vol. 1 install pointed to by `$SAITO_ROMS`:
    /// verifies all four EXE3 ROMs load, `m4a::rom::extract` parses the sound bank, `sprite::sheet`
    /// decodes Battle MegaMan, and `vol1.dat` indexes EXE3 HD chip artwork.
    #[test]
    #[ignore]
    fn vol1_exe3_smoke_from_env() {
        let source = RomSource::from_env().expect("set SAITO_ROMS to Legacy Collection Vol. 1");
        let roms = source.find(&codes(&["A6BE", "A3XE", "A6BJ", "A3XJ"])).expect("all 4 EXE3 ROMs");
        assert_eq!(roms.len(), 4);
        let a6be = roms[0].read().expect("read A6BE");
        let (bank, errors) = m4a::rom::extract(&a6be).expect("extract A6BE M4A sound bank");
        eprintln!("EXE3 A6BE M4A: songs={}, voicegroups={}, errors={}", bank.songs.len(), bank.voicegroups.len(), errors.len());
        assert!(bank.songs.len() >= 300, "expected >= 300 M4A songs, got {}", bank.songs.len());
        // Decode category 1 slot 0 (Battle MegaMan) via existing sprite.rs decoder!
        let rom = crate::rom::Rom(a6be);
        let list = rom.u32(0x0800_2704);
        let cat1 = rom.u32(list + 4);
        let mega_ptr = rom.u32(cat1);
        let arch = crate::sprite::archive(&rom, mega_ptr).expect("decode MegaMan sprite archive");
        let sheet = crate::sprite::sheet(&arch, 4, 0).expect("parse MegaMan sprite sheet");
        eprintln!("EXE3 A6BE MegaMan sprite: animations={}, tilesets={}, palette_sets={}", sheet.animations.len(), sheet.tilesets.len(), sheet.palette_sets.len());
        assert!(!sheet.animations.is_empty());
        // Verify vol1.dat HD chip art indexing for EXE3!
        let vol1 = source.vol_dat_for_game("exe3").expect("vol1.dat beside Vol. 1 install");
        let mut chips = std::collections::BTreeMap::new();
        for id in 1..=312u16 {
            chips.insert(id, format!("exe3:chip_{id}"));
        }
        let hd = crate::hd_art::index_from_vol_dat(&vol1, "exe3", &chips).expect("index EXE3 HD chip art");
        eprintln!("EXE3 vol1.dat HD chip art entries matched: {}", hd.entries.len());
        assert!(hd.entries.len() >= 280);
    }
}
