//! Velopack Setup replaces the entire installation root, including user files (S-336).
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

use crate::install::{APP_SLUG, POINTER_FILE};

// Resolve the same destination as Setup, stopping at the application's arguments.
pub fn destination(args: &[OsString]) -> Result<PathBuf, String> {
    let mut args = args.iter();
    let mut target = None;
    while let Some(arg) = args.next() {
        let arg = arg.to_str().ok_or("Invalid Setup option")?;
        let value = match arg {
            "--" => break,
            "-s" | "--silent" | "-v" | "--verbose" | "-h" | "--help" => continue,
            "-l" | "--log" => {
                args.next().ok_or("Missing log file")?;
                continue;
            }
            _ if arg.starts_with("--log=") => continue,
            "-t" | "--installto" => PathBuf::from(args.next().ok_or("Missing install path")?),
            _ if arg.starts_with("--installto=") => PathBuf::from(&arg[12..]),
            _ if arg.starts_with("-t") => PathBuf::from(arg[2..].trim_start_matches('=')),
            _ => return Err(format!("Unsupported Setup option: {arg}")),
        };
        if !value.is_absolute() || target.replace(value).is_some() {
            return Err("Expected one absolute install path".into());
        }
    }
    target
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join(APP_SLUG)))
        .ok_or_else(|| "Missing LOCALAPPDATA".into())
}

// Refuse to replace a tree containing a nonstandard data location. Only the standard
// local data folder can be detached and restored as one unit.
pub fn check_paths(root: &Path, default: &Path) -> Result<(), String> {
    if !root.try_exists().map_err(|e| e.to_string())? {
        return Ok(());
    }
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    for marker in ["portable", "current/portable"] {
        if root.join(marker).try_exists().map_err(|e| e.to_string())? {
            return Err(format!(
                "Choose a folder outside the portable installation: {}",
                root.display()
            ));
        }
    }
    let pointer = match fs::read_to_string(default.join(POINTER_FILE)) {
        Ok(s) => Some(PathBuf::from(s.trim().trim_start_matches('\u{feff}'))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    let env = std::env::var_os("SAITO_DATA").map(PathBuf::from);
    for path in [Some(default.to_owned()), pointer, env]
        .into_iter()
        .flatten()
    {
        if !path.is_absolute() || !path.try_exists().map_err(|e| e.to_string())? {
            continue;
        }
        let path = path.canonicalize().map_err(|e| e.to_string())?;
        if path.starts_with(&root) && !path.starts_with(root.join("data")) {
            return Err(format!(
                "Move user data outside the installation folder in Settings first: {}",
                path.display()
            ));
        }
    }
    Ok(())
}

fn backup_path(root: &Path) -> Result<PathBuf, String> {
    let mut name = root
        .file_name()
        .ok_or("Invalid installation folder")?
        .to_owned();
    name.push(".saito-data-backup");
    Ok(root.with_file_name(name))
}

pub fn run(
    root: &Path,
    silent: bool,
    setup: impl FnOnce(bool) -> Result<(), String>,
) -> Result<(), String> {
    let data = root.join("data");
    let backup = backup_path(root)?;
    if backup.try_exists().map_err(|e| e.to_string())? {
        return Err(format!(
            "Previous backup found. Restore it before installing: {}",
            backup.display()
        ));
    }
    if !data.try_exists().map_err(|e| e.to_string())? {
        return setup(false);
    }
    if !data.is_dir()
        || !root.join("current/saito.exe").is_file()
        || !root.join("Update.exe").is_file()
    {
        return Err(format!(
            "Cannot safely replace this folder: {}",
            root.display()
        ));
    }
    if !silent && !confirm(root) {
        return Err("Installation cancelled".into());
    }
    // Same-volume rename. Never start Setup if the data cannot be moved out first.
    fs::rename(&data, &backup).map_err(|e| format!("{}: {e}", data.display()))?;
    // Silent mode prevents auto-launch from creating a new profile before restoration.
    let result = setup(true);
    let restore = || -> std::io::Result<()> {
        fs::create_dir_all(root)?;
        if data.try_exists()? {
            return Err(std::io::ErrorKind::AlreadyExists.into());
        }
        fs::rename(&backup, &data)
    };
    restore().map_err(|e| format!("Restore {} to {}: {e}", backup.display(), data.display()))?;
    result
}

#[cfg(windows)]
fn confirm(root: &Path) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_YESNO, MessageBoxW,
    };
    let prompt = match crate::install::system_lang() {
        "zh-Hans" => "请先关闭 Saito。覆盖以下安装目录并保留 data 文件夹？完成后请手动启动。",
        "ja" => {
            "Saito を終了してください。data を保持して上書きしますか？完了後に手動で起動してください。"
        }
        "ko" => "Saito를 종료하세요. data 폴더를 보존하고 덮어쓸까요? 완료 후 직접 실행하세요.",
        _ => {
            "Close Saito first. Replace this installation and keep the data folder? Start Saito manually afterwards."
        }
    };
    let msg: Vec<u16> = format!("{prompt}\n\n{}\0", root.display())
        .encode_utf16()
        .collect();
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            msg.as_ptr(),
            windows_sys::w!("Saito"),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
        ) == IDYES
    }
}

#[cfg(not(windows))]
fn confirm(_: &Path) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("游戏 saito");
        fs::create_dir_all(root.join("current")).unwrap();
        fs::write(root.join("current/saito.exe"), "old").unwrap();
        fs::write(root.join("Update.exe"), "update").unwrap();
        fs::create_dir_all(root.join("data/builds/exe3")).unwrap();
        fs::write(root.join("data/builds/exe3/save"), [0, 255, 12]).unwrap();
        fs::write(root.join("data/settings.toml"), "favorites = [7]").unwrap();
        fs::create_dir(root.join("data/replays")).unwrap();
        fs::write(root.join("data/replays/test"), [4, 2]).unwrap();
        (tmp, root)
    }

    #[test]
    fn replace_tree_and_failed_setup_both_preserve_profile() {
        for fail in [false, true] {
            let (tmp, root) = fixture();
            let default = tmp.path().join("roaming");
            crate::install::write_data_dir_pointer(&default, &root.join("data")).unwrap();
            assert!(crate::install::has_existing_default_data(&default));
            let pointer = fs::read(default.join(POINTER_FILE)).unwrap();
            check_paths(&root, &default).unwrap();
            let result = run(&root, true, |protected| {
                assert!(protected);
                assert!(!root.join("data").exists());
                fs::remove_dir_all(&root).unwrap();
                if fail {
                    return Err("setup failed".into());
                }
                fs::create_dir_all(root.join("current")).unwrap();
                fs::write(root.join("current/saito.exe"), "new").unwrap();
                Ok(())
            });
            assert_eq!(result.is_err(), fail);
            assert_eq!(
                fs::read(root.join("data/builds/exe3/save")).unwrap(),
                [0, 255, 12]
            );
            assert_eq!(
                fs::read(root.join("data/settings.toml")).unwrap(),
                b"favorites = [7]"
            );
            assert_eq!(fs::read(root.join("data/replays/test")).unwrap(), [4, 2]);
            assert_eq!(fs::read(default.join(POINTER_FILE)).unwrap(), pointer);
            assert!(!backup_path(&root).unwrap().exists());
        }
    }

    #[test]
    fn consecutive_reinstalls_keep_the_latest_changes() {
        let (_tmp, root) = fixture();
        for version in ["first", "second"] {
            fs::write(root.join("data/settings.toml"), version).unwrap();
            run(&root, true, |protected| {
                assert!(protected);
                fs::remove_dir_all(&root).unwrap();
                fs::create_dir_all(root.join("current")).unwrap();
                fs::write(root.join("current/saito.exe"), version).unwrap();
                fs::write(root.join("Update.exe"), version).unwrap();
                Ok(())
            })
            .unwrap();
            assert_eq!(
                fs::read_to_string(root.join("data/settings.toml")).unwrap(),
                version
            );
            assert_eq!(
                fs::read(root.join("data/builds/exe3/save")).unwrap(),
                [0, 255, 12]
            );
        }
    }

    #[test]
    fn portable_and_unrecognized_trees_are_never_replaced() {
        let (tmp, root) = fixture();
        fs::write(root.join("current/portable"), "").unwrap();
        assert!(check_paths(&root, &tmp.path().join("appdata")).is_err());
        fs::remove_file(root.join("Update.exe")).unwrap();
        assert!(run(&root, true, |_| panic!()).is_err());
        assert!(root.join("data/settings.toml").exists());
    }

    #[test]
    fn collision_keeps_both_copies_and_blocks_retry() {
        let (_tmp, root) = fixture();
        let result = run(&root, true, |_| {
            fs::create_dir(root.join("data")).unwrap();
            fs::write(root.join("data/settings.toml"), "other").unwrap();
            Ok(())
        });
        let backup = backup_path(&root).unwrap();
        assert!(result.unwrap_err().contains(backup.to_str().unwrap()));
        assert!(run(&root, true, |_| panic!()).is_err());
        assert_eq!(
            fs::read(backup.join("settings.toml")).unwrap(),
            b"favorites = [7]"
        );
        assert_eq!(fs::read(root.join("data/settings.toml")).unwrap(), b"other");
    }

    #[test]
    fn custom_profile_outside_root_is_retained_and_inside_is_blocked() {
        let (tmp, root) = fixture();
        let default = tmp.path().join("roaming");
        let custom = tmp.path().join("custom");
        fs::create_dir(&custom).unwrap();
        crate::install::write_data_dir_pointer(&default, &custom).unwrap();
        check_paths(&root, &default).unwrap();
        crate::install::write_data_dir_pointer(&default, &root.join("current")).unwrap();
        assert!(check_paths(&root, &default).is_err());
        assert!(check_paths(&root, &root).is_err());
    }

    #[test]
    fn fresh_install_and_cli_targets() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("new folder");
        run(&root, false, |protected| {
            assert!(!protected);
            Ok(())
        })
        .unwrap();
        for flag in ["--installto", "-t"] {
            assert_eq!(
                destination(&[
                    "--silent".into(),
                    flag.into(),
                    root.clone().into_os_string(),
                    "--".into(),
                    "-t".into(),
                    "ignored".into()
                ])
                .unwrap(),
                root
            );
        }
        assert_eq!(
            destination(&[format!("--installto={}", root.display()).into()]).unwrap(),
            root
        );
        assert!(destination(&["-t".into()]).is_err());
    }
}
