//! Where the app keeps what the player makes: their builds, the replays it
//! records, their settings and its log, each in the app's data folder
//! unless an environment variable or user-configured pointer names another.
//!
//! Resolution order for the data folder on desktop:
//! 1. `$SAITO_DATA` environment variable (highest priority).
//! 2. Runtime override / cached resolution (updated after in-app migration).
//! 3. Pointer file `<default_data>/data-dir.txt` (single-line absolute path).
//! 4. Portable marker (`portable` file next to the executable or Velopack root) -> `<that_dir>/data`.
//! 5. System default (`saito_files::folders::app_data`):
//!    `~/Library/Application Support/saito` on macOS,
//!    `$XDG_DATA_HOME/saito` (`~/.local/share/saito`) on Linux and the other Unixes,
//!    `%APPDATA%\saito` on Windows; on iOS the app's own `Library/Application Support/saito`,
//!    on Android its files folder's `saito`; the working folder where none of those can be found.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Name of the pointer file stored in [`default_data`] when the player moves their data folder.
pub const POINTER_FILE: &str = "data-dir.txt";

/// Name of the optional marker file enabling portable mode (`<app_dir>/data`).
pub const PORTABLE_MARKER: &str = "portable";

/// Cached data-folder resolution (populated once on desktop and refreshed by [`set_data_dir`]).
static DATA_RESOLVED: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Read `primary` env var first, falling back to legacy `secondary`.
fn env_var(primary: &str, secondary: &str) -> Option<PathBuf> {
    std::env::var_os(primary).or_else(|| std::env::var_os(secondary)).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The platform's default data folder (ignoring `$SAITO_DATA` and custom pointers).
/// On desktop Canary builds this resolves to `<app_data>/saito-canary` so settings, logs, and replays stay
/// completely isolated from Stable (`<app_data>/saito`). Android/iOS already isolate per application ID.
pub fn default_data() -> PathBuf {
    if cfg!(target_arch = "wasm32") {
        return PathBuf::from("/data");
    }
    let dir_name = if cfg!(any(target_os = "android", target_os = "ios")) {
        crate::canary::STABLE_DATA_DIR_NAME
    } else {
        crate::canary::DESKTOP_DATA_DIR_NAME
    };
    saito_files::folders::app_data().map(|d| d.join(dir_name)).unwrap_or_default()
}

/// Resolved data folder of the Stable desktop installation (honoring Stable's `data-dir.txt` pointer if present).
/// Used by Canary builds to discover and import ROMs/builds without modifying Stable's data.
#[cfg_attr(any(target_arch = "wasm32", target_os = "android", target_os = "ios"), allow(dead_code))]
pub fn stable_data() -> Option<PathBuf> {
    if cfg!(any(target_arch = "wasm32", target_os = "android", target_os = "ios")) {
        return None;
    }
    let default_stable = saito_files::folders::app_data()?.join(crate::canary::STABLE_DATA_DIR_NAME);
    let resolved = resolve_data_from(&default_stable, None);
    resolved.exists().then_some(resolved)
}

/// Whether `$SAITO_DATA` currently overrides the data folder via environment variable.
pub fn data_overridden_by_env() -> bool {
    !cfg!(target_arch = "wasm32") && env_var("SAITO_DATA", "SAITO_DATA").is_some()
}

/// Parse a pointer file's contents into a usable absolute path.
fn parse_pointer_contents(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim().trim_start_matches('\u{feff}');
    if trimmed.is_empty() {
        return None;
    }
    let path = PathBuf::from(trimmed);
    path.is_absolute().then_some(path)
}

/// Check for a `portable` marker file next to `exe` (or its Velopack parent root if inside `current/`).
fn portable_data_dir_from(exe: &Path) -> Option<PathBuf> {
    let exe_dir = exe.parent()?;
    if exe_dir.join(PORTABLE_MARKER).is_file() {
        return Some(exe_dir.join("data"));
    }
    let is_current = exe_dir.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case("current"));
    if is_current
        && let Some(root) = exe_dir.parent()
        && root.join(PORTABLE_MARKER).is_file()
    {
        return Some(root.join("data"));
    }
    None
}

/// Resolve the data folder from pointer file, portable marker, or default (without env override).
fn resolve_data_from(default_dir: &Path, exe: Option<&Path>) -> PathBuf {
    let pointer = default_dir.join(POINTER_FILE);
    if let Ok(raw) = std::fs::read_to_string(&pointer)
        && let Some(custom) = parse_pointer_contents(&raw)
    {
        return custom;
    }
    if let Some(exe_path) = exe
        && let Some(portable) = portable_data_dir_from(exe_path)
    {
        return portable;
    }
    default_dir.to_path_buf()
}

/// The app's data folder.
pub fn data() -> PathBuf {
    // (The browser's are the page's files, under one folder the page keeps: packaging/web.)
    if cfg!(target_arch = "wasm32") {
        return PathBuf::from("/data");
    }
    if let Some(dir) = env_var("SAITO_DATA", "SAITO_DATA") {
        return dir;
    }
    if let Ok(mut cached) = DATA_RESOLVED.lock() {
        if let Some(dir) = cached.as_ref() {
            return dir.clone();
        }
        let default_dir = default_data();
        let resolved = if cfg!(any(target_os = "ios", target_os = "android")) {
            default_dir
        } else {
            let exe = std::env::current_exe().ok();
            resolve_data_from(&default_dir, exe.as_deref())
        };
        *cached = Some(resolved.clone());
        return resolved;
    }
    default_data()
}

/// Persist a new data folder path in `<default_data>/data-dir.txt` (or clear it if `target` is the default folder)
/// and update the in-process cached data path.
pub fn set_data_dir(target: &Path) -> std::io::Result<()> {
    let default_dir = default_data();
    set_data_dir_in(&default_dir, target)?;
    if let Ok(mut cached) = DATA_RESOLVED.lock() {
        *cached = Some(target.to_path_buf());
    }
    Ok(())
}

/// Helper for [`set_data_dir`] parameterized by `default_dir` for unit testing.
pub(crate) fn set_data_dir_in(default_dir: &Path, target: &Path) -> std::io::Result<()> {
    let pointer = default_dir.join(POINTER_FILE);
    if same_path(default_dir, target) {
        if pointer.exists() {
            std::fs::remove_file(&pointer)?;
        }
        return Ok(());
    }
    std::fs::create_dir_all(default_dir)?;
    let mut text = target.to_string_lossy().into_owned();
    text.push('\n');
    std::fs::write(&pointer, text)
}

/// Compare two paths after canonicalization (falling back to lexical normalization).
pub(crate) fn same_path(a: &Path, b: &Path) -> bool {
    let ca = std::fs::canonicalize(a).unwrap_or_else(|_| a.to_path_buf());
    let cb = std::fs::canonicalize(b).unwrap_or_else(|_| b.to_path_buf());
    if cfg!(windows) {
        ca.to_string_lossy().eq_ignore_ascii_case(&cb.to_string_lossy())
    } else {
        ca == cb
    }
}

/// A folder of the data folder, unless `primary` or `secondary` names another.
fn folder(primary: &str, secondary: &str, name: &str) -> PathBuf {
    env_var(primary, secondary).unwrap_or_else(|| data().join(name))
}

/// Where the builds and the rulesets are kept instead, once [`keep_builds_in`] says.
static BUILDS: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);
static RULESETS: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// The builds, a folder per game: `$SAITO_BUILDS` (`$SAITO_BUILDS`), else `builds`.
pub fn builds() -> PathBuf {
    if let Some(dir) = BUILDS.lock().ok().and_then(|kept| kept.clone()) {
        return dir;
    }
    folder("SAITO_BUILDS", "SAITO_BUILDS", "builds")
}

/// Keep the builds in `dir` and the rulesets in `rulesets` from here on, whatever the environment says: the
/// screenshot pass makes and edits builds and rulesets of its own, and never the player's.
#[cfg_attr(not(feature = "tour"), allow(dead_code))]
pub fn keep_builds_in(dir: PathBuf, rulesets: PathBuf) {
    if let Ok(mut kept) = BUILDS.lock() {
        *kept = Some(dir);
    }
    if let Ok(mut kept) = RULESETS.lock() {
        *kept = Some(rulesets);
    }
}

/// The player's own rulesets, a folder per game: `$SAITO_RULESETS` (`$SAITO_RULESETS`), else `rulesets`.
pub fn rulesets() -> PathBuf {
    if let Some(dir) = RULESETS.lock().ok().and_then(|kept| kept.clone()) {
        return dir;
    }
    folder("SAITO_RULESETS", "SAITO_RULESETS", "rulesets")
}

/// The replays recorded and listed: `$SAITO_REPLAYS` (`$SAITO_REPLAYS`), else `replays`.
pub fn replays() -> PathBuf {
    folder("SAITO_REPLAYS", "SAITO_REPLAYS", "replays")
}

/// UI theme plugins (`.saitotheme` archives and theme folders): `$SAITO_THEMES`, else `themes`.
pub fn themes() -> PathBuf {
    folder("SAITO_THEMES", "SAITO_THEMES", "themes")
}

/// The log, which takes what goes wrong as the code says it (the player reads a plain sentence instead:
/// `crate::errors`): `$SAITO_LOG` (`$SAITO_LOG`), else `saito.log`.
pub fn log() -> PathBuf {
    env_var("SAITO_LOG", "SAITO_LOG").unwrap_or_else(|| data().join("saito.log"))
}

/// The settings' file: `$SAITO_SETTINGS` (`$SAITO_SETTINGS`), else `settings.toml`.
pub fn settings() -> PathBuf {
    env_var("SAITO_SETTINGS", "SAITO_SETTINGS").unwrap_or_else(|| data().join("settings.toml"))
}

/// Persistent ABD Mega/Giga/Dark/PA chip usage log (JSONL): `$SAITO_ABD_STATS`, else `abd-stats.jsonl`.
pub fn abd_stats() -> PathBuf {
    env_var("SAITO_ABD_STATS", "SAITO_ABD_STATS").unwrap_or_else(|| data().join("abd-stats.jsonl"))
}

/// Integrity-checked region verification cache (intentionally not env-overridable).
pub fn geo_cache() -> PathBuf {
    data().join("region.cache")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_default_when_no_pointer_or_portable() {
        let tmp = tempfile::tempdir().unwrap();
        let default_dir = tmp.path().join("appdata/saito");
        let exe = tmp.path().join("app/saito");
        assert_eq!(resolve_data_from(&default_dir, Some(&exe)), default_dir);
    }

    #[test]
    fn pointer_file_overrides_default_and_portable() {
        let tmp = tempfile::tempdir().unwrap();
        let default_dir = tmp.path().join("appdata/saito");
        let custom_dir = tmp.path().join("custom/saito-data");
        let app_dir = tmp.path().join("app");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::write(app_dir.join(PORTABLE_MARKER), b"").unwrap();
        let exe = app_dir.join("saito");

        set_data_dir_in(&default_dir, &custom_dir).unwrap();
        assert_eq!(resolve_data_from(&default_dir, Some(&exe)), custom_dir);

        // Moving back to default removes the pointer file.
        set_data_dir_in(&default_dir, &default_dir).unwrap();
        assert!(!default_dir.join(POINTER_FILE).exists());
    }

    #[test]
    fn portable_marker_beside_exe_or_velopack_root_resolves_local_data() {
        let tmp = tempfile::tempdir().unwrap();
        let default_dir = tmp.path().join("appdata/saito");
        let root = tmp.path().join("install");
        let current = root.join("current");
        std::fs::create_dir_all(&current).unwrap();
        std::fs::write(root.join(PORTABLE_MARKER), b"").unwrap();
        let exe = current.join("saito.exe");
        assert_eq!(resolve_data_from(&default_dir, Some(&exe)), root.join("data"));
    }

    #[test]
    fn pointer_file_ignores_empty_or_relative_paths() {
        assert_eq!(parse_pointer_contents("   \n"), None);
        assert_eq!(parse_pointer_contents("relative/path"), None);
        let tmp = tempfile::tempdir().unwrap();
        let abs = tmp.path().to_string_lossy().into_owned();
        assert_eq!(parse_pointer_contents(&format!("\u{feff}{abs}\r\n")), Some(tmp.path().to_path_buf()));
    }
}
