//! Core installer logic (cross-platform testable): path validation, data-dir pointer setup,
//! embedded Velopack `Setup.exe` extraction, CLI passthrough, and localization.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Pointer file name shared with `saito`'s `paths.rs`.
pub const POINTER_FILE: &str = "data-dir.txt";

/// Localized strings for the lightweight Windows installer UI.
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Strings {
    pub title: &'static str,
    pub heading: &'static str,
    pub path_label: &'static str,
    pub browse: &'static str,
    pub store_data_local: &'static str,
    pub existing_data_hint: &'static str,
    pub install_btn: &'static str,
    pub cancel_btn: &'static str,
    pub installing: &'static str,
    pub err_title: &'static str,
    pub err_invalid_path: &'static str,
    pub err_not_writable: &'static str,
    pub err_setup_missing: &'static str,
    pub err_setup_failed: &'static str,
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn strings(lang: &'static str) -> Strings {
    match lang {
        "zh-Hans" => Strings {
            title: "Saito 安装程序",
            heading: "选择 Saito 的安装位置",
            path_label: "安装目录：",
            browse: "浏览...",
            store_data_local: "同时将用户数据（游戏包、录像、构筑等）保存到安装目录下的 data 文件夹",
            existing_data_hint: "提示：检测到默认目录已有历史数据，安装后可在「设置 → 数据目录」中一键迁移。",
            install_btn: "安装",
            cancel_btn: "取消",
            installing: "正在安装 Saito，请稍候...",
            err_title: "安装失败",
            err_invalid_path: "请选择一个有效的绝对安装路径。",
            err_not_writable: "目标目录无法写入，请更换其他路径：",
            err_setup_missing: "未找到内嵌或同级的 Velopack 安装包。",
            err_setup_failed: "安装程序返回错误：",
        },
        "ja" => Strings {
            title: "Saito セットアップ",
            heading: "Saito のインストール先を選択",
            path_label: "インストール先：",
            browse: "参照...",
            store_data_local: "ユーザーデータ（パック・リプレイ・フォルダ等）もインストール先の data フォルダに保存する",
            existing_data_hint: "既存のデフォルトデータが見つかりました。インストール後に「設定」から移行できます。",
            install_btn: "インストール",
            cancel_btn: "キャンセル",
            installing: "Saito をインストールしています...",
            err_title: "インストールエラー",
            err_invalid_path: "有効な絶対パスを指定してください。",
            err_not_writable: "指定されたフォルダに書き込めません：",
            err_setup_missing: "埋め込みまたは同階層の Velopack セットアップが見つかりません。",
            err_setup_failed: "セットアップがエラーで終了しました：",
        },
        "ko" => Strings {
            title: "Saito 설치",
            heading: "Saito 설치 위치 선택",
            path_label: "설치 폴더:",
            browse: "찾아보기...",
            store_data_local: "사용자 데이터(팩, 리플레이, 빌드 등)도 설치 폴더의 data에 저장",
            existing_data_hint: "기존 기본 데이터가 감지되었습니다. 설치 후 설정에서 마이그레이션할 수 있습니다.",
            install_btn: "설치",
            cancel_btn: "취소",
            installing: "Saito를 설치하는 중...",
            err_title: "설치 오류",
            err_invalid_path: "유효한 절대 경로를 선택해 주세요.",
            err_not_writable: "선택한 폴더에 쓸 수 없습니다:",
            err_setup_failed: "설치 프로그램이 오류로 종료되었습니다:",
            err_setup_missing: "내장 또는 동일 폴더의 Velopack 설치 파일을 찾을 수 없습니다.",
        },
        _ => Strings {
            title: "Saito Setup",
            heading: "Choose where to install Saito",
            path_label: "Install folder:",
            browse: "Browse...",
            store_data_local: "Also store user data (packs, replays, builds) in the install folder (data)",
            existing_data_hint: "Existing data was found in AppData. You can migrate it in Settings after installing.",
            install_btn: "Install",
            cancel_btn: "Cancel",
            installing: "Installing Saito, please wait...",
            err_title: "Installation Failed",
            err_invalid_path: "Please choose a valid absolute folder path.",
            err_not_writable: "Cannot write to the selected folder:",
            err_setup_missing: "Embedded or sibling Velopack Setup.exe was not found.",
            err_setup_failed: "Setup exited with an error:",
        },
    }
}

/// Detect UI language code (`"zh-Hans"`, `"ja"`, `"ko"`, or `"en"`).
pub fn system_lang() -> &'static str {
    #[cfg(windows)]
    {
        // Primary language ID is the low 10 bits of LANGID.
        let lang_id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
        match lang_id & 0x03ff {
            0x04 => "zh-Hans",
            0x11 => "ja",
            0x12 => "ko",
            _ => "en",
        }
    }
    #[cfg(not(windows))]
    {
        let raw = std::env::var("LC_ALL").or_else(|_| std::env::var("LANG")).unwrap_or_default().to_ascii_lowercase();
        if raw.starts_with("zh") {
            "zh-Hans"
        } else if raw.starts_with("ja") {
            "ja"
        } else if raw.starts_with("ko") {
            "ko"
        } else {
            "en"
        }
    }
}

/// Platform default user data directory (`%APPDATA%\saito` on Windows).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn default_data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_default().join("saito")
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .unwrap_or_default()
            .join("saito")
    }
}

/// Default installation directory: existing `InstallLocation` if already installed, else `%LOCALAPPDATA%\saito`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn default_install_dir() -> PathBuf {
    #[cfg(windows)]
    if let Some(existing) = read_existing_install_location() {
        return existing;
    }
    std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(|p| PathBuf::from(p).join("saito"))
        .unwrap_or_else(|| PathBuf::from(r"C:\saito"))
}

#[cfg(windows)]
fn read_existing_install_location() -> Option<PathBuf> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = std::process::Command::new("reg")
        .args(["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\saito", "/v", "InstallLocation"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_reg_query_value(&String::from_utf8_lossy(&output.stdout), "InstallLocation").map(PathBuf::from)
}

/// Parse the value from `reg query <key> /v <name>` output.
pub fn parse_reg_query_value(stdout: &str, value_name: &str) -> Option<String> {
    for line in stdout.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(value_name)
            && let Some(idx) = rest.find("REG_")
        {
            let after_type = &rest[idx..];
            if let Some(ws) = after_type.find(char::is_whitespace) {
                let val = after_type[ws..].trim();
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

/// Whether the default data directory already contains existing user settings/data.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn has_existing_default_data(default_data: &Path) -> bool {
    default_data.join("settings.toml").is_file() || default_data.join("builds").is_dir() || default_data.join("packs").is_dir()
}

/// Resolve a picked folder: append `saito` if the folder is non-empty and not already named `saito`.
pub fn resolve_install_target(picked: &Path) -> PathBuf {
    let already_named = picked.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case("saito"));
    if already_named || !picked.exists() {
        return picked.to_path_buf();
    }
    let is_empty = std::fs::read_dir(picked).ok().and_then(|mut d| d.next()).is_none();
    if is_empty {
        picked.to_path_buf()
    } else {
        picked.join("saito")
    }
}

/// Validate that `dir` is an absolute path and writable.
pub fn validate_install_dir(dir: &Path) -> Result<(), String> {
    if !dir.is_absolute() {
        return Err("path is not absolute".to_string());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let probe = dir.join(format!(".saito-install-probe-{}", std::process::id()));
    std::fs::write(&probe, b"ok").map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

/// Write `<default_data>/data-dir.txt` pointing to `data_dir`, returning the previous contents (if any)
/// so the caller can restore it if `Setup.exe` fails.
pub fn write_data_dir_pointer(default_data: &Path, data_dir: &Path) -> std::io::Result<Option<String>> {
    let pointer = default_data.join(POINTER_FILE);
    let prev = std::fs::read_to_string(&pointer).ok();
    std::fs::create_dir_all(default_data)?;
    std::fs::create_dir_all(data_dir)?;
    let mut text = data_dir.to_string_lossy().into_owned();
    text.push('\n');
    std::fs::write(&pointer, text)?;
    Ok(prev)
}

/// Restore `<default_data>/data-dir.txt` after a failed installation.
pub fn restore_data_dir_pointer(default_data: &Path, prev: Option<String>) {
    let pointer = default_data.join(POINTER_FILE);
    match prev {
        Some(old) => {
            let _ = std::fs::write(&pointer, old);
        }
        None => {
            let _ = std::fs::remove_file(&pointer);
        }
    }
}

/// Whether CLI arguments should bypass the GUI and be forwarded directly to Velopack's `Setup.exe`.
pub fn should_passthrough_cli(args: &[OsString]) -> bool {
    args.len() > 1
}

/// Extract embedded Velopack `Setup.exe` to a temporary file, or locate a sibling `saito-Setup.exe`
/// in dev builds without an embedded payload. Returns `(path, should_delete_after)`.
pub fn prepare_velopack_setup() -> Result<(PathBuf, bool), String> {
    #[cfg(has_embedded_setup)]
    {
        const PAYLOAD: &[u8] = include_bytes!(env!("SAITO_VELOPACK_SETUP"));
        let temp = std::env::temp_dir().join(format!("saito-velopack-setup-{}.exe", std::process::id()));
        std::fs::write(&temp, PAYLOAD).map_err(|e| format!("extracting setup: {e}"))?;
        return Ok((temp, true));
    }

    #[cfg(not(has_embedded_setup))]
    {
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent()
        {
            for name in ["saito-Setup.exe", "saito-win-x64-Setup.exe", "saito-win-arm64-Setup.exe", "Setup.exe"] {
                let candidate = dir.join(name);
                if candidate.is_file() && candidate != exe {
                    return Ok((candidate, false));
                }
            }
        }
        Err("no embedded or sibling Velopack Setup.exe found".to_string())
    }
}

/// Run Velopack's `Setup.exe`, either with `--installto <dir>` or with forwarded CLI arguments.
pub fn run_velopack_setup(install_dir: Option<&Path>, passthrough_args: &[OsString]) -> Result<(), String> {
    let (setup_exe, cleanup) = prepare_velopack_setup()?;
    let mut cmd = std::process::Command::new(&setup_exe);
    if !passthrough_args.is_empty() {
        cmd.args(passthrough_args);
    } else if let Some(dir) = install_dir {
        cmd.arg("--installto").arg(dir);
    }
    let result = cmd.status();
    if cleanup {
        let _ = std::fs::remove_file(&setup_exe);
    }
    let status = result.map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("exit code {}", status.code().unwrap_or(-1)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_reg_query_install_location() {
        let sample = "\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\saito\r\n    InstallLocation    REG_SZ    D:\\Games\\saito\r\n";
        assert_eq!(parse_reg_query_value(sample, "InstallLocation").as_deref(), Some(r"D:\Games\saito"));
        assert_eq!(parse_reg_query_value(sample, "Missing"), None);
    }

    #[test]
    fn resolves_install_target_and_validates_writability() {
        let tmp = tempfile::tempdir().unwrap();
        let non_empty = tmp.path().join("Apps");
        std::fs::create_dir_all(&non_empty).unwrap();
        std::fs::write(non_empty.join("foo.txt"), b"1").unwrap();
        assert_eq!(resolve_install_target(&non_empty), non_empty.join("saito"));

        let target = non_empty.join("saito");
        assert!(validate_install_dir(&target).is_ok());
        assert!(validate_install_dir(Path::new("relative/path")).is_err());
    }

    #[test]
    fn writes_and_restores_data_dir_pointer() {
        let tmp = tempfile::tempdir().unwrap();
        let default_data = tmp.path().join("appdata/saito");
        let custom_data = tmp.path().join("d/saito/data");

        let prev = write_data_dir_pointer(&default_data, &custom_data).unwrap();
        assert_eq!(prev, None);
        assert_eq!(
            std::fs::read_to_string(default_data.join(POINTER_FILE)).unwrap().trim(),
            custom_data.to_string_lossy()
        );
        assert!(custom_data.is_dir());

        restore_data_dir_pointer(&default_data, prev);
        assert!(!default_data.join(POINTER_FILE).exists());
    }

    #[test]
    fn detects_cli_passthrough() {
        assert!(!should_passthrough_cli(&[OsString::from("Setup.exe")]));
        assert!(should_passthrough_cli(&[OsString::from("Setup.exe"), OsString::from("--silent")]));
    }
}
