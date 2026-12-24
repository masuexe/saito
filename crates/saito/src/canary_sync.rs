//! Automatic read-only data import from the Stable installation into Canary on desktop.
//!
//! Canary uses its own isolated data folder (`%APPDATA%\saito-canary` on Windows) so settings,
//! logs, and replays never collide with Stable. On startup, Canary automatically discovers the
//! Stable data folder and:
//! 1. Imports missing or size-mismatched stowed ROMs/archives (`.stowed/roms/`) using hard links
//!    when on the same filesystem (instant, zero extra disk space), falling back to atomic copy.
//! 2. Performs a one-time deep copy of `builds/` (guarded by `.stable-builds-seeded`) so Canary
//!    starts with the player's folders while subsequent edits or deletions in Canary never affect
//!    Stable.
//! 3. If Canary's `settings.toml` does not exist yet, copies only `legacy_collection` and
//!    `legacy_collections` from Stable's `settings.toml` so Steam/custom Legacy Collection folders
//!    work immediately without inheriting other preferences.

use std::fs;
use std::path::{Path, PathBuf};

const BUILDS_SEEDED_MARKER: &str = ".stable-builds-seeded";

/// Run Canary's desktop Stable-to-Canary seed if this build is Canary.
pub fn sync_from_stable_if_canary() {
    if !crate::canary::IS_CANARY {
        return;
    }
    if cfg!(any(target_arch = "wasm32", target_os = "android", target_os = "ios")) {
        return;
    }
    let Some(stable_dir) = crate::paths::stable_data() else {
        return;
    };
    let canary_dir = crate::paths::data();
    if let Err(why) = sync_from_stable_dirs(&stable_dir, &canary_dir) {
        log::warn!("canary sync from stable ({}) failed: {why}", stable_dir.display());
    }
}

pub(crate) fn sync_from_stable_dirs(stable_dir: &Path, canary_dir: &Path) -> std::io::Result<()> {
    if crate::paths::same_path(stable_dir, canary_dir) || !stable_dir.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(canary_dir)?;

    // 1. Stowed ROMs & Legacy Collection archives (`.stowed/roms/`): hardlink or copy missing/changed files.
    let stable_roms = stable_dir.join(saito_files::STOWED).join("roms");
    let canary_roms = canary_dir.join(saito_files::STOWED).join("roms");
    if stable_roms.is_dir() {
        sync_tree(&stable_roms, &canary_roms, true)?;
    }

    // 2. Player builds (`builds/`): one-time deep copy so Canary edits never mutate Stable.
    let marker = canary_dir.join(BUILDS_SEEDED_MARKER);
    let stable_builds = stable_dir.join("builds");
    let canary_builds = canary_dir.join("builds");
    if !marker.exists() && stable_builds.is_dir() {
        sync_tree(&stable_builds, &canary_builds, false)?;
        let _ = fs::write(&marker, b"1\n");
    }

    // 3. Legacy Collection ROM paths from Stable's `settings.toml` (only if Canary has no settings yet).
    let stable_settings = stable_dir.join("settings.toml");
    let canary_settings = canary_dir.join("settings.toml");
    if !canary_settings.exists() && stable_settings.is_file() {
        let _ = seed_legacy_collection_paths(&stable_settings, &canary_settings);
    }

    Ok(())
}

/// Recursively sync files from `src_root` into `dst_root`.
/// When `allow_hardlink` is true, tries `fs::hard_link` first (for read-only ROMs) and falls back to atomic copy.
fn sync_tree(src_root: &Path, dst_root: &Path, allow_hardlink: bool) -> std::io::Result<()> {
    let mut stack: Vec<(PathBuf, PathBuf)> = vec![(src_root.to_path_buf(), dst_root.to_path_buf())];
    while let Some((src_dir, dst_dir)) = stack.pop() {
        let Ok(entries) = fs::read_dir(&src_dir) else { continue };
        for entry in entries.flatten() {
            let src_path = entry.path();
            let file_name = entry.file_name();
            let lossy = file_name.to_string_lossy();
            if lossy.ends_with(".part") || lossy.ends_with(".gcnbgm") {
                continue;
            }
            let dst_path = dst_dir.join(&file_name);
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                stack.push((src_path, dst_path));
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            if let Ok(existing) = fs::metadata(&dst_path)
                && existing.is_file()
                && (!allow_hardlink || existing.len() == meta.len())
            {
                continue;
            }
            if let Some(parent) = dst_path.parent() {
                fs::create_dir_all(parent)?;
            }
            if allow_hardlink {
                if dst_path.exists() {
                    let _ = fs::remove_file(&dst_path);
                }
                if fs::hard_link(&src_path, &dst_path).is_ok() {
                    continue;
                }
            }
            let part = dst_path.with_file_name(format!("{}.part", file_name.to_string_lossy()));
            if fs::copy(&src_path, &part).is_ok() {
                if fs::rename(&part, &dst_path).is_err() {
                    let _ = fs::remove_file(&dst_path);
                    if fs::rename(&part, &dst_path).is_err() {
                        let _ = fs::remove_file(&part);
                    }
                }
            } else {
                let _ = fs::remove_file(&part);
            }
        }
    }
    Ok(())
}

/// Extract only `legacy_collection` and `legacy_collections` from Stable's `settings.toml` into Canary's initial `settings.toml`.
fn seed_legacy_collection_paths(stable_settings: &Path, canary_settings: &Path) -> Result<(), String> {
    let raw = fs::read_to_string(stable_settings).map_err(|e| e.to_string())?;
    let parsed: toml::Table = toml::from_str(&raw).map_err(|e| e.to_string())?;
    let mut seeded = toml::Table::new();
    for key in ["legacy_collection", "legacy_collections"] {
        if let Some(val) = parsed.get(key) {
            seeded.insert(key.to_owned(), val.clone());
        }
    }
    if seeded.is_empty() {
        return Ok(());
    }
    let text = toml::to_string_pretty(&seeded).map_err(|e| e.to_string())?;
    fs::write(canary_settings, text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn syncs_roms_one_time_builds_and_legacy_collection_paths_without_mutating_stable() {
        let tmp = tempfile::tempdir().unwrap();
        let stable = tmp.path().join("saito");
        let canary = tmp.path().join("saito-canary");

        // Populate Stable data.
        fs::create_dir_all(stable.join(".stowed/roms")).unwrap();
        fs::write(stable.join(".stowed/roms/exe6.zip"), b"rom-bytes-v1").unwrap();
        fs::create_dir_all(stable.join("builds/exe6")).unwrap();
        fs::write(stable.join("builds/exe6/main.toml"), b"name = 'Main'\n").unwrap();
        fs::write(
            stable.join("settings.toml"),
            "player = 'Lan'\nlegacy_collection = 'D:\\\\Games\\\\MMBNLC'\nlegacy_collections = ['E:\\\\Vol2']\n",
        )
        .unwrap();

        sync_from_stable_dirs(&stable, &canary).unwrap();

        // 1. ROM synced.
        assert_eq!(fs::read(canary.join(".stowed/roms/exe6.zip")).unwrap(), b"rom-bytes-v1");
        // 2. Build copied (and mutating Canary build must not affect Stable!).
        assert_eq!(fs::read_to_string(canary.join("builds/exe6/main.toml")).unwrap(), "name = 'Main'\n");
        fs::write(canary.join("builds/exe6/main.toml"), b"name = 'Edited'\n").unwrap();
        assert_eq!(fs::read_to_string(stable.join("builds/exe6/main.toml")).unwrap(), "name = 'Main'\n");
        // Deleting a build in Canary must NOT be resurrected on the next sync.
        fs::remove_file(canary.join("builds/exe6/main.toml")).unwrap();
        // Adding a new ROM in Stable SHOULD sync on the next startup.
        fs::write(stable.join(".stowed/roms/exe3.zip"), b"exe3-rom").unwrap();
        // Managed `.gcnbgm` audio packs must never be overwritten across channels.
        fs::write(stable.join(".stowed/roms/exetm.gcnbgm"), b"stable-pack").unwrap();
        fs::write(canary.join(".stowed/roms/exetm.gcnbgm"), b"canary-jp-pack-different-len").unwrap();
        sync_from_stable_dirs(&stable, &canary).unwrap();
        assert!(!canary.join("builds/exe6/main.toml").exists());
        assert_eq!(fs::read(canary.join(".stowed/roms/exe3.zip")).unwrap(), b"exe3-rom");
        assert_eq!(fs::read(canary.join(".stowed/roms/exetm.gcnbgm")).unwrap(), b"canary-jp-pack-different-len");

        // 3. Only legacy_collection paths were seeded into Canary settings (not player name or other settings).
        let seeded: toml::Table = toml::from_str(&fs::read_to_string(canary.join("settings.toml")).unwrap()).unwrap();
        assert!(seeded.contains_key("legacy_collection"));
        assert!(seeded.contains_key("legacy_collections"));
        assert!(!seeded.contains_key("player"));
    }
}
