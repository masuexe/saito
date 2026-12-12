//! Recursive discovery and cached reading of external save folders (`S-161`):
//! scans a user-chosen directory recursively (bounded depth, file count, and file size) for both
//! GBA and DS saves and `.saitotactic` builds matching the active game.
//!
//! External builds are read-only sources: they can be previewed, practiced, and used in online play
//! directly without modifying the original file on disk, and are copied into local `.saitotactic`
//! storage when the player chooses to edit or duplicate them.

use crate::builds::import::{self, Compat};
use crate::builds::store::{self, Build};
use crate::builds::Kit;
use saito_battle::Content;
use saito_match::build::Builds;
use saito_match::ruleset::Name;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Cartridge and emulator saves recognized by both import paths.
pub const SAVE_EXTENSIONS: [&str; 5] = ["sav", "sa1", "srm", "raw", "dsv"];

/// Recursive wanted patterns for sandboxed folder pickers (Android / iOS / Web).
pub const FOLDER_WANTED: [&str; 6] = ["**/*.sav", "**/*.sa1", "**/*.srm", "**/*.raw", "**/*.dsv", "**/*.saitotactic"];

/// Maximum directory recursion depth (root = 0, up to 8 nested levels).
const MAX_DEPTH: usize = 8;

/// Safety cap on total candidate files inspected in a single scan.
const MAX_SCAN_FILES: usize = 2000;

/// Skip files larger than 2 MiB (GBA saves are 32 KiB–128 KiB; tactics are a few KiB).
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;

/// Where a shelved build comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// Local editable `.saitotactic` in `crate::paths::builds()/<game>/`.
    #[default]
    Local,
    /// Read-only emulator save from the mounted external folder.
    ExternalSave,
    /// Read-only `.saitotactic` from the mounted external folder.
    ExternalTactic,
}

impl Source {
    pub fn is_external(self) -> bool {
        self != Source::Local
    }

    /// Numeric code passed to Slint `BuildEntry.source-kind`.
    pub fn kind_code(self) -> i32 {
        match self {
            Source::Local => 0,
            Source::ExternalSave => 1,
            Source::ExternalTactic => 2,
        }
    }
}

/// A valid build discovered in the mounted external folder.
#[derive(Clone, Debug)]
pub struct ExternalBuild {
    pub path: PathBuf,
    /// Normalized relative parent path within the mounted root (`""` if directly in root).
    pub subpath: String,
    pub source: Source,
    pub build: Build,
}

/// A candidate file discovered during recursive directory walking.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub path: PathBuf,
    pub subpath: String,
    pub source: Source,
}

/// Classify a file path by extension (case-insensitive) for external scanning / dropping.
pub fn classify_path(path: &Path) -> Option<Source> {
    let ext = path.extension()?.to_str()?;
    if ext.eq_ignore_ascii_case(store::EXTENSION) {
        Some(Source::ExternalTactic)
    } else if SAVE_EXTENSIONS.iter().any(|s| ext.eq_ignore_ascii_case(s)) {
        Some(Source::ExternalSave)
    } else {
        None
    }
}

/// Human-friendly display name for a folder path (leaf directory name, falling back to full path for roots like `D:\`).
pub fn folder_display_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.display().to_string())
}

/// Recursively collect candidate save and tactic files under `root` (up to [`MAX_DEPTH`] and [`MAX_SCAN_FILES`]).
/// Uses `DirEntry::file_type()` so symlinks are not followed into loops.
pub fn collect_candidates(root: &Path) -> Vec<Candidate> {
    fn walk(dir: &Path, subpath: &str, depth: usize, out: &mut Vec<Candidate>) {
        if depth > MAX_DEPTH || out.len() >= MAX_SCAN_FILES {
            return;
        }
        let Ok(entries) = saito_files::read_dir(dir) else { return };
        let mut dirs = Vec::new();
        for entry in entries.flatten() {
            if out.len() >= MAX_SCAN_FILES {
                break;
            }
            let path = entry.path();
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_dir() {
                if depth < MAX_DEPTH {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let next_sub = if subpath.is_empty() { name } else { format!("{subpath}/{name}") };
                    dirs.push((path, next_sub));
                }
            } else if ft.is_file()
                && let Some(source) = classify_path(&path)
            {
                out.push(Candidate { path, subpath: subpath.to_string(), source });
            }
        }
        dirs.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()).then_with(|| a.0.cmp(&b.0)));
        for (sub_dir, next_sub) in dirs {
            walk(&sub_dir, &next_sub, depth + 1, out);
            if out.len() >= MAX_SCAN_FILES {
                break;
            }
        }
    }

    if !saito_files::is_dir(root) {
        return Vec::new();
    }
    let mut out = Vec::new();
    walk(root, "", 0, &mut out);
    out.sort_by(|a, b| {
        a.subpath
            .to_lowercase()
            .cmp(&b.subpath.to_lowercase())
            .then_with(|| {
                let na = a.path.file_name().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
                let nb = b.path.file_name().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
                na.cmp(&nb)
            })
            .then_with(|| a.path.cmp(&b.path))
    });
    out
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct CacheKey {
    path: PathBuf,
    game: String,
    content_ptr: usize,
}

#[derive(Clone, Debug)]
struct CacheEntry {
    len: u64,
    modified_nanos: Option<u128>,
    build: Option<Build>,
}

thread_local! {
    static CACHE: RefCell<HashMap<CacheKey, CacheEntry>> = RefCell::new(HashMap::new());
}

/// Clear all cached external folder parse results (called on explicit Refresh or folder change).
pub fn clear_cache() {
    CACHE.with(|c| c.borrow_mut().clear());
}

fn file_stamp(path: &Path) -> Option<(u64, Option<u128>)> {
    let meta = saito_files::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return None;
    }
    let modified_nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(web_time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos());
    Some((meta.len(), modified_nanos))
}

fn canonical_key(path: &Path) -> PathBuf {
    #[cfg(not(target_arch = "wasm32"))]
    if let Ok(c) = std::fs::canonicalize(path) {
        return c;
    }
    path.to_path_buf()
}

/// Parse one candidate file against `game`'s content and compat tables; returns `None` if it belongs to
/// another game or cannot be read as a valid save/tactic for `game`.
fn parse_candidate(
    candidate: &Candidate,
    game: &str,
    content: &Content,
    builds: &Builds,
    compat: Option<&Compat>,
    default_ruleset: Option<&Name>,
    navi_only: &[String],
) -> Option<Build> {
    match candidate.source {
        Source::Local => None,
        Source::ExternalSave => {
            let compat = compat?;
            let bytes = saito_files::read(&candidate.path).ok()?;
            let imported = import::side_of_save_quiet(compat, content, builds, &bytes).ok()?;
            let stem = candidate.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let cleaned = store::clean_name(&stem).trim_end().to_string();
            let name = if cleaned.is_empty() { "save".to_string() } else { cleaned };
            let mut build = Build::new(content, &name, imported.side).made_for(default_ruleset.cloned());
            build.settle(content, builds, navi_only);
            Some(build)
        }
        Source::ExternalTactic => {
            let text = saito_files::read_to_string(&candidate.path).ok()?;
            let mut build = store::read(content, game, &text).ok()?;
            build.settle(content, builds, navi_only);
            Some(build)
        }
    }
}

/// Load all matching external builds for `kit`'s game recursively from `root`, skipping any file already
/// present in `local_paths` (preventing duplicates if `root` encloses saito's own builds folder).
pub fn load_from_folder(root: &Path, kit: &Kit, local_paths: &[PathBuf]) -> Vec<ExternalBuild> {
    let default_ruleset = kit.rulesets().map(|r| r.first().name.clone());
    scan_in(root, &kit.game, kit.content(), &kit.builds, kit.compat(), default_ruleset, local_paths, true)
}

#[allow(clippy::too_many_arguments)]
fn scan_in(
    root: &Path,
    game: &str,
    content: &Arc<Content>,
    builds: &Builds,
    compat: Option<&Compat>,
    default_ruleset: Option<Name>,
    local_paths: &[PathBuf],
    use_cache: bool,
) -> Vec<ExternalBuild> {
    let candidates = collect_candidates(root);
    if candidates.is_empty() {
        return Vec::new();
    }
    let local_canon: HashSet<PathBuf> = local_paths.iter().map(|p| canonical_key(p)).collect();
    let navi_only = crate::screens::builds::editor::navi_only_fields(content);
    let content_ptr = Arc::as_ptr(content) as usize;
    let mut out = Vec::new();

    for candidate in candidates {
        if !local_canon.is_empty() && local_canon.contains(&canonical_key(&candidate.path)) {
            continue;
        }
        let Some((len, modified_nanos)) = file_stamp(&candidate.path) else { continue };
        let key = CacheKey { path: candidate.path.clone(), game: game.to_string(), content_ptr };
        let cached = if use_cache {
            CACHE.with(|c| {
                c.borrow()
                    .get(&key)
                    .filter(|e| e.len == len && e.modified_nanos == modified_nanos)
                    .map(|e| e.build.clone())
            })
        } else {
            None
        };
        let parsed = match cached {
            Some(hit) => hit,
            None => {
                let build = parse_candidate(&candidate, game, content, builds, compat, default_ruleset.as_ref(), &navi_only);
                if use_cache {
                    CACHE.with(|c| {
                        c.borrow_mut().insert(key, CacheEntry { len, modified_nanos, build: build.clone() });
                    });
                }
                build
            }
        };
        if let Some(build) = parsed {
            out.push(ExternalBuild { path: candidate.path, subpath: candidate.subpath, source: candidate.source, build });
        }
    }

    out.sort_by(|a, b| {
        a.subpath
            .to_lowercase()
            .cmp(&b.subpath.to_lowercase())
            .then_with(|| a.build.name.to_lowercase().cmp(&b.build.name.to_lowercase()))
            .then_with(|| a.path.cmp(&b.path))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builds::import::tests::compat;
    use saito_match::testing::{exe5_content, exe6_content};

    fn make_temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("saito-ext-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn oss_and_exe1_saves_stay_separate_in_a_shared_directory() {
        use saito_match::facts::Stated;
        let root = tempfile::tempdir().unwrap();
        // A synthetic volume with CRC-32 values calculated independently.
        // Star, HP 420, levels 2/4/3, one wildcard in every three slots.
        let mut ds = vec![0; 0x10000];
        ds[..12].copy_from_slice(b"exe1ds_v1001");
        for (offset, value) in [
            (20, 0x8000u32), (24, 0xe508b907), (28, 2), (32, 0x3280), (36, 0x80),
            (0x88, 1), (0x8c, 0x6a0b5fa9), (0x90, 0x6bfb138a), (0x94, 0x2860), (0x98, 0x2860),
        ] {
            ds[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        ds[0x80..0x84].copy_from_slice(b"BANK");
        ds[0x120..0x122].copy_from_slice(&420u16.to_le_bytes());
        ds[0x114..0x117].copy_from_slice(&[1, 3, 2]);
        ds[0x11d9] = 0x18;
        ds[0x21c..0x258].copy_from_slice(&[1, 0, 4, 18, 147, 27].repeat(10));
        let gba = import::tests::exe1_save(exe1_compat::save::NAME_JP);
        let dir = root.path();
        std::fs::write(dir.join("gba.sav"), &gba).unwrap();
        std::fs::write(dir.join("ds.sav"), &ds).unwrap();
        let mut dsv = ds.clone();
        dsv.extend_from_slice(b"emulator footer");
        std::fs::write(dir.join("emulator.DSV"), &dsv).unwrap();
        std::fs::write(dir.join("short.sav"), &ds[..0x1000]).unwrap();
        let oss = saito_match::testing::oss_content();
        let game = oss_compat::ROOT;
        let builds = Builds::of(&oss, game).unwrap();
        let tables = compat(game);
        let imported = import::side_of_save(&tables, &oss, &builds, &ds).unwrap();
        assert!(imported.taken.is_empty());
        assert_eq!(imported.side.facts.get(&oss, "character"), Some(Stated::Variant(Some("star".into()))));
        assert_eq!(imported.side.facts.get(&oss, "hp"), Some(Stated::Number(1000)));
        for field in ["buster_attack", "buster_rapid", "buster_charge"] {
            assert_eq!(imported.side.facts.get(&oss, field), Some(Stated::Number(5)));
        }
        let entries = scan_in(dir, game, &oss, &builds, Some(&tables), None, &[], true);
        assert_eq!(entries.len(), 2);
        for entry in entries {
            assert_eq!(entry.source, Source::ExternalSave);
            assert_eq!(entry.build.side, imported.side);
            let folder = entry.build.side.folder(&oss);
            assert_eq!(folder.chips().count(), 30);
            assert_eq!(folder.chips[2].unwrap().code.letter(), '*');
            let text = store::text(&oss, game, &entry.build);
            assert_eq!(store::read(&oss, game, &text).unwrap().side, imported.side);
        }
        let one = saito_match::testing::exe1_content();
        let builds = Builds::of(&one, "exe1").unwrap();
        let entries = scan_in(dir, "exe1", &one, &builds, Some(&compat("exe1")), None, &[], true);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].build.name, "gba");
        for (name, expected) in [("gba.sav", gba), ("ds.sav", ds), ("emulator.DSV", dsv)] {
            assert_eq!(std::fs::read(dir.join(name)).unwrap(), expected);
        }
    }

    #[test]
    fn exe1_scan_keeps_partial_folders_editable_and_leaves_the_save_untouched() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("Rockman.SAV");
        let mut file = import::tests::exe1_save(exe1_compat::save::NAME_JP);
        file[0x01C2] = 0xFF; // Unknown chip in slot 2.
        let sum = exe1_compat::save::compute_checksum(&file);
        file[0x03F0..0x03F4].copy_from_slice(&sum.to_le_bytes());
        std::fs::write(&path, &file).unwrap();
        std::fs::write(root.path().join("truncated.sav"), &file[..0x410]).unwrap();

        let one = saito_match::testing::exe1_content();
        let builds = Builds::of(&one, "exe1").unwrap();
        let found = scan_in(root.path(), "exe1", &one, &builds, Some(&compat("exe1")), None, &[], false);
        assert_eq!(found.len(), 1);
        let entry = &found[0];
        assert_eq!(entry.source, Source::ExternalSave);
        assert_eq!(entry.build.name, "Rockman");
        let folder = entry.build.side.folder(&one);
        assert_eq!(folder.chips().count(), 29);
        assert!(!folder.has(1));
        assert_eq!(folder.chips[2].unwrap().code.letter(), 'K');
        let text = store::text(&one, "exe1", &entry.build);
        assert_eq!(store::read(&one, "exe1", &text).unwrap().side, entry.build.side);
        assert_eq!(std::fs::read(&path).unwrap(), file);
    }

    #[test]
    fn recursive_scan_filters_by_game_reads_saves_and_tactics_and_deduplicates_local() {
        let root = make_temp_dir("mixed");
        let five = exe5_content();
        let six = exe6_content();
        let builds5 = Builds::of(&five, "exe5").unwrap();
        let builds6 = Builds::of(&six, "exe6").unwrap();

        // 1) An EXE5 save in a nested subfolder
        let mut exe5_save = vec![0u8; exe5_compat::save::IMAGE_SIZE];
        exe5_save[0x29E0..0x29E0 + 20].copy_from_slice(b"REXE5TOB 20041006 US");
        exe5_save[0x554C..0x554C + 0xE0].fill(0xFF);
        let save_path = root.join("cup/2026/proto_test.SAV");
        std::fs::create_dir_all(save_path.parent().unwrap()).unwrap();
        std::fs::write(&save_path, &exe5_save).unwrap();

        // 2) An EXE5 .saitotactic in another subfolder
        let side5 = builds5.new_build(&five, builds5.groups[0].id.as_str()).unwrap();
        let tactic5 = Build::new(&five, "Shared Proto", side5);
        let tactic5_path = root.join("shared/proto.saitotactic");
        std::fs::create_dir_all(tactic5_path.parent().unwrap()).unwrap();
        store::write(&tactic5_path, &five, "exe5", &tactic5).unwrap();

        // 3) An EXE6 .saitotactic in root (must be skipped when scanning for exe5, found for exe6)
        let side6 = builds6.new_build(&six, "falzar").unwrap();
        let tactic6 = Build::new(&six, "Falzar Root", side6);
        let tactic6_path = root.join("falzar.saitotactic");
        store::write(&tactic6_path, &six, "exe6", &tactic6).unwrap();

        // 4) Unrelated file (ignored)
        std::fs::write(root.join("readme.txt"), "hello").unwrap();

        let c5 = compat("exe5");
        let found5 = scan_in(&root, "exe5", &five, &builds5, Some(&c5), None, &[], false);
        assert_eq!(found5.len(), 2, "{found5:?}");
        assert_eq!(found5[0].build.name, "proto_test");
        assert_eq!(found5[0].subpath, "cup/2026");
        assert_eq!(found5[0].source, Source::ExternalSave);
        assert_eq!(found5[1].build.name, "Shared Proto");
        assert_eq!(found5[1].subpath, "shared");
        assert_eq!(found5[1].source, Source::ExternalTactic);

        // Deduplicate if tactic5_path is already in local_paths
        let dedup5 = scan_in(&root, "exe5", &five, &builds5, Some(&c5), None, std::slice::from_ref(&tactic5_path), false);
        assert_eq!(dedup5.len(), 1);
        assert_eq!(dedup5[0].source, Source::ExternalSave);

        // Scanning for exe6 skips EXE5 save & tactic cleanly and finds the EXE6 tactic
        let c6 = compat("exe6");
        let found6 = scan_in(&root, "exe6", &six, &builds6, Some(&c6), None, &[], false);
        assert_eq!(found6.len(), 1);
        assert_eq!(found6[0].build.name, "Falzar Root");
        assert_eq!(found6[0].subpath, "");
        assert_eq!(found6[0].source, Source::ExternalTactic);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn folder_display_name_uses_leaf_or_fallback() {
        assert_eq!(folder_display_name(Path::new("/home/player/EXE_Saves")), "EXE_Saves");
        assert_eq!(folder_display_name(Path::new("/")), "/");
    }

    #[test]
    fn cache_reloads_when_file_changes_or_cache_is_cleared() {
        let root = make_temp_dir("cache");
        let six = exe6_content();
        let builds6 = Builds::of(&six, "exe6").unwrap();
        let c6 = compat("exe6");
        let path = root.join("deck.saitotactic");

        let side_a = builds6.new_build(&six, "falzar").unwrap();
        store::write(&path, &six, "exe6", &Build::new(&six, "First Title", side_a)).unwrap();

        clear_cache();
        let first = scan_in(&root, "exe6", &six, &builds6, Some(&c6), None, &[], true);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].build.name, "First Title");

        // Update file contents (different byte length guarantees stamp change even within 1ms).
        let side_b = builds6.new_build(&six, "gregar").unwrap();
        store::write(&path, &six, "exe6", &Build::new(&six, "Updated Longer Title", side_b)).unwrap();

        let second = scan_in(&root, "exe6", &six, &builds6, Some(&c6), None, &[], true);
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].build.name, "Updated Longer Title");

        // Clearing cache forces fresh scan without error.
        clear_cache();
        let third = scan_in(&root, "exe6", &six, &builds6, Some(&c6), None, &[], true);
        assert_eq!(third.len(), 1);
        assert_eq!(third[0].build.name, "Updated Longer Title");

        let _ = std::fs::remove_dir_all(&root);
    }
}
