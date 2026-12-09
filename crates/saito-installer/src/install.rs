//! Core installer logic (cross-platform testable): path validation, data-dir pointer setup,
//! embedded Velopack `Setup.exe` extraction, CLI passthrough, internal UAC helper CLI parsing,
//! Windows command-line quoting, and localization.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Pointer file name shared with `saito`'s `paths.rs`.
pub const POINTER_FILE: &str = "data-dir.txt";

/// Internal CLI flags used when re-launching ourselves elevated via UAC (`ShellExecuteExW("runas")`).
pub const INTERNAL_PREPARE_DIR_ARG: &str = "--saito-prepare-dir";
pub const INTERNAL_ELEVATED_INSTALL_ARG: &str = "--saito-elevated-install";
pub const INTERNAL_GRANT_SID_ARG: &str = "--saito-grant-sid";
pub const INTERNAL_ERROR_FILE_ARG: &str = "--saito-error-file";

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
    pub requesting_admin: &'static str,
    pub installing: &'static str,
    pub err_title: &'static str,
    pub err_invalid_path: &'static str,
    pub err_root_path: &'static str,
    pub err_not_writable: &'static str,
    pub err_admin_cancelled: &'static str,
    pub err_admin_failed: &'static str,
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
            requesting_admin: "正在请求管理员权限...",
            installing: "正在安装 Saito，请稍候...",
            err_title: "安装失败",
            err_invalid_path: "请选择一个有效的绝对安装路径。",
            err_root_path: "不能直接安装到磁盘根目录，请选择或创建一个子文件夹（例如 D:\\saito）。",
            err_not_writable: "目标目录无法写入，请更换其他路径：",
            err_admin_cancelled: "需要管理员权限才能写入所选目录，请允许管理员授权或更换其他路径。",
            err_admin_failed: "使用管理员权限准备安装目录失败：",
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
            requesting_admin: "管理者権限を要求しています...",
            installing: "Saito をインストールしています...",
            err_title: "インストールエラー",
            err_invalid_path: "有効な絶対パスを指定してください。",
            err_root_path: "ドライブのルート直下にはインストールできません。サブフォルダ（例：D:\\saito）を指定してください。",
            err_not_writable: "指定されたフォルダに書き込めません：",
            err_admin_cancelled: "選択したフォルダに書き込むには管理者権限が必要です。許可するか別のパスを選択してください。",
            err_admin_failed: "管理者権限でのフォルダ準備に失敗しました：",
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
            requesting_admin: "관리자 권한을 요청하는 중...",
            installing: "Saito를 설치하는 중...",
            err_title: "설치 오류",
            err_invalid_path: "유효한 절대 경로를 선택해 주세요.",
            err_root_path: "드라이브 루트 폴더에는 직접 설치할 수 없습니다. 하위 폴더(예: D:\\saito)를 선택해 주세요.",
            err_not_writable: "선택한 폴더에 쓸 수 없습니다:",
            err_admin_cancelled: "선택한 폴더에 쓰려면 관리자 권한이 필요합니다. 권한을 허용하거나 다른 경로를 선택해 주세요.",
            err_admin_failed: "관리자 권한으로 설치 폴더를 준비하지 못했습니다:",
            err_setup_failed: "설치 프로그램이 오류로 종료되었습니다:",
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
            requesting_admin: "Requesting administrator privileges...",
            installing: "Installing Saito, please wait...",
            err_title: "Installation Failed",
            err_invalid_path: "Please choose a valid absolute folder path.",
            err_root_path: "Cannot install directly into a drive root. Please choose a subfolder (e.g. D:\\saito).",
            err_not_writable: "Cannot write to the selected folder:",
            err_admin_cancelled: "Administrator privileges are required to write to the selected folder. Please approve the prompt or choose another folder.",
            err_admin_failed: "Failed to prepare the install folder with administrator privileges:",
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

/// Normalize a user-provided installation path by trimming whitespace and stripping redundant
/// trailing separators (while preserving root paths like `C:\` or `/`).
pub fn normalize_install_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return PathBuf::new();
    }
    let stripped = trimmed.trim_end_matches(['\\', '/']);
    if stripped.is_empty() {
        return PathBuf::from(if trimmed.starts_with('\\') { "\\" } else { "/" });
    }
    // Preserve drive root `X:\` when stripping `X:\` down to `X:`.
    if stripped.len() == 2 && stripped.as_bytes()[0].is_ascii_alphabetic() && stripped.as_bytes()[1] == b':' {
        return PathBuf::from(format!("{stripped}\\"));
    }
    PathBuf::from(stripped)
}

/// Whether `dir` is a filesystem/drive root (e.g. `C:\`, `D:\`, or `/`).
pub fn is_root_path(dir: &Path) -> bool {
    if dir.parent().is_none() {
        return true;
    }
    // Cross-platform guard for Windows drive roots like `D:\` when tested on Unix.
    let s = dir.to_string_lossy();
    let trimmed = s.trim_end_matches(['\\', '/']);
    trimmed.len() == 2 && trimmed.as_bytes()[0].is_ascii_alphabetic() && trimmed.as_bytes()[1] == b':'
}

/// Resolve a picked folder: always append `saito` for drive roots, and append `saito` if the
/// folder is non-empty and not already named `saito`.
pub fn resolve_install_target(picked: &Path) -> PathBuf {
    if is_root_path(picked) {
        return picked.join("saito");
    }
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

/// Outcome of validating whether an installation directory is usable and writable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValidateError {
    NotAbsolute,
    RootDirectory,
    PermissionDenied(String),
    Io(String),
}

impl std::fmt::Display for ValidateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAbsolute => write!(f, "path is not absolute"),
            Self::RootDirectory => write!(f, "path is a root directory"),
            Self::PermissionDenied(e) | Self::Io(e) => write!(f, "{e}"),
        }
    }
}

fn classify_io_error(err: std::io::Error) -> ValidateError {
    // Windows ERROR_ACCESS_DENIED is raw OS error 5.
    if err.kind() == std::io::ErrorKind::PermissionDenied || err.raw_os_error() == Some(5) {
        ValidateError::PermissionDenied(err.to_string())
    } else {
        ValidateError::Io(err.to_string())
    }
}

/// Validate that `dir` is an absolute non-root path and writable by the current process.
pub fn validate_install_dir(dir: &Path) -> Result<(), ValidateError> {
    if !dir.is_absolute() {
        return Err(ValidateError::NotAbsolute);
    }
    if is_root_path(dir) {
        return Err(ValidateError::RootDirectory);
    }
    std::fs::create_dir_all(dir).map_err(classify_io_error)?;
    let probe = dir.join(format!(".saito-install-probe-{}", std::process::id()));
    std::fs::write(&probe, b"ok").map_err(classify_io_error)?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

/// Whether `dir` currently exists and contains at least one entry.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn is_dir_non_empty(dir: &Path) -> bool {
    std::fs::read_dir(dir).ok().and_then(|mut entries| entries.next()).is_some()
}

/// Check whether `dir`'s parent directory allows creating and removing entries.
/// Velopack renames an existing non-empty install directory inside its parent before overwriting,
/// so reinstalling over a non-empty folder inside a protected parent (e.g. `Program Files`) needs elevation.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn is_parent_writable(dir: &Path) -> bool {
    let Some(parent) = dir.parent() else { return false };
    let probe = parent.join(format!(".saito-parent-probe-{}", std::process::id()));
    match std::fs::write(&probe, b"ok") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// Write `<default_data>/data-dir.txt` pointing to `data_dir`, returning the previous contents (if any)
/// so the caller can restore it if `Setup.exe` fails.
///
/// Intentionally does NOT pre-create `data_dir`: when `data_dir` sits inside `<install_dir>\data`,
/// pre-creating it before Velopack `Setup.exe` runs makes Velopack treat a fresh install folder as
/// non-empty, triggering an overwrite dialog and directory rename.
pub fn write_data_dir_pointer(default_data: &Path, data_dir: &Path) -> std::io::Result<Option<String>> {
    let pointer = default_data.join(POINTER_FILE);
    let prev = std::fs::read_to_string(&pointer).ok();
    std::fs::create_dir_all(default_data)?;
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

/// Internal elevated helper commands dispatched before normal Velopack CLI passthrough.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InternalCommand {
    /// Create `dir` and grant `grant_sid` full control `(OI)(CI)F` so non-elevated install,
    /// runtime writes to `<dir>\data`, and future Velopack updates succeed without UAC.
    PrepareDir {
        dir: PathBuf,
        grant_sid: Option<String>,
        error_file: Option<PathBuf>,
    },
    /// Run Velopack `Setup.exe --installto <dir>` elevated (needed when overwriting a non-empty
    /// directory inside a protected parent), then grant `grant_sid` full control `(OI)(CI)F`.
    ElevatedInstall {
        dir: PathBuf,
        grant_sid: Option<String>,
        error_file: Option<PathBuf>,
    },
}

/// Parse an internal elevated helper command from process `argv` (including `argv[0]`).
pub fn parse_internal_command(args: &[OsString]) -> Option<InternalCommand> {
    let mut mode: Option<&str> = None;
    let mut dir: Option<PathBuf> = None;
    let mut grant_sid: Option<String> = None;
    let mut error_file: Option<PathBuf> = None;

    let mut i = 1;
    while i < args.len() {
        let arg = args[i].to_string_lossy();
        match arg.as_ref() {
            INTERNAL_PREPARE_DIR_ARG | INTERNAL_ELEVATED_INSTALL_ARG => {
                let val = args.get(i + 1)?;
                mode = Some(if arg == INTERNAL_PREPARE_DIR_ARG {
                    INTERNAL_PREPARE_DIR_ARG
                } else {
                    INTERNAL_ELEVATED_INSTALL_ARG
                });
                dir = Some(normalize_install_path(&val.to_string_lossy()));
                i += 2;
            }
            INTERNAL_GRANT_SID_ARG => {
                let val = args.get(i + 1)?.to_string_lossy().into_owned();
                if is_valid_sid(&val) {
                    grant_sid = Some(val);
                }
                i += 2;
            }
            INTERNAL_ERROR_FILE_ARG => {
                let val = args.get(i + 1)?;
                error_file = Some(PathBuf::from(val));
                i += 2;
            }
            _ => {
                i += 1;
            }
        }
    }

    let dir = dir?;
    match mode? {
        INTERNAL_PREPARE_DIR_ARG => Some(InternalCommand::PrepareDir { dir, grant_sid, error_file }),
        INTERNAL_ELEVATED_INSTALL_ARG => Some(InternalCommand::ElevatedInstall { dir, grant_sid, error_file }),
        _ => None,
    }
}

/// Build argv list for an internal elevated helper invocation.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn build_internal_args(mode_flag: &str, dir: &Path, grant_sid: Option<&str>, error_file: &Path) -> Vec<OsString> {
    let mut args = vec![OsString::from(mode_flag), dir.as_os_str().to_os_string()];
    if let Some(sid) = grant_sid
        && is_valid_sid(sid)
    {
        args.push(OsString::from(INTERNAL_GRANT_SID_ARG));
        args.push(OsString::from(sid));
    }
    args.push(OsString::from(INTERNAL_ERROR_FILE_ARG));
    args.push(error_file.as_os_str().to_os_string());
    args
}

/// Validate a Windows security identifier string (e.g. `S-1-5-21-12345-67890-1001`).
pub fn is_valid_sid(sid: &str) -> bool {
    let Some(rest) = sid.strip_prefix("S-1-") else { return false };
    !rest.is_empty() && rest.split('-').all(|seg| !seg.is_empty() && seg.bytes().all(|b| b.is_ascii_digit()))
}

/// Build locale-independent `icacls` arguments to grant `sid` full control with inheritance on `dir`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn icacls_grant_args(dir: &Path, sid: &str) -> Result<Vec<OsString>, String> {
    if !is_valid_sid(sid) {
        return Err(format!("invalid SID: {sid}"));
    }
    let clean_dir = normalize_install_path(&dir.to_string_lossy());
    Ok(vec![
        clean_dir.into_os_string(),
        OsString::from("/grant"),
        OsString::from(format!("*{sid}:(OI)(CI)F")),
        OsString::from("/T"),
        OsString::from("/C"),
        OsString::from("/Q"),
    ])
}

/// Quote a single argument according to Microsoft `CommandLineToArgvW` rules.
pub fn quote_windows_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.bytes().any(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r' | b'"')) {
        return arg.to_string();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        match ch {
            '\\' => backslashes += 1,
            '"' => {
                for _ in 0..(backslashes * 2 + 1) {
                    out.push('\\');
                }
                out.push('"');
                backslashes = 0;
            }
            _ => {
                for _ in 0..backslashes {
                    out.push('\\');
                }
                backslashes = 0;
                out.push(ch);
            }
        }
    }
    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out.push('"');
    out
}

/// Join multiple arguments into a single properly escaped Windows command-line parameter string.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn build_windows_command_line(args: &[OsString]) -> String {
    args.iter().map(|a| quote_windows_arg(&a.to_string_lossy())).collect::<Vec<_>>().join(" ")
}

/// Whether CLI arguments should bypass the GUI and be forwarded directly to Velopack's `Setup.exe`.
pub fn should_passthrough_cli(args: &[OsString]) -> bool {
    args.len() > 1 && parse_internal_command(args).is_none()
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
    fn normalizes_paths_and_detects_roots() {
        assert_eq!(normalize_install_path(r"  D:\Program Files\saito\  "), PathBuf::from(r"D:\Program Files\saito"));
        assert_eq!(normalize_install_path(r"D:\"), PathBuf::from(r"D:\"));
        assert!(is_root_path(Path::new(r"D:\")));
        assert!(is_root_path(Path::new("/")));
        assert!(!is_root_path(Path::new(r"D:\saito")));
        assert_eq!(resolve_install_target(Path::new(r"D:\")), PathBuf::from(r"D:\").join("saito"));
    }

    #[test]
    fn resolves_install_target_and_validates_writability() {
        let tmp = tempfile::tempdir().unwrap();
        let non_empty = tmp.path().join("Apps");
        std::fs::create_dir_all(&non_empty).unwrap();
        std::fs::write(non_empty.join("foo.txt"), b"1").unwrap();
        assert_eq!(resolve_install_target(&non_empty), non_empty.join("saito"));

        let target = non_empty.join("saito");
        assert_eq!(validate_install_dir(&target), Ok(()));
        assert_eq!(validate_install_dir(Path::new("relative/path")), Err(ValidateError::NotAbsolute));
        assert_eq!(validate_install_dir(Path::new("/")), Err(ValidateError::RootDirectory));
        assert!(!is_dir_non_empty(&target));
        assert!(is_parent_writable(&target));
    }

    #[test]
    fn writes_and_restores_data_dir_pointer_without_polluting_install_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let default_data = tmp.path().join("appdata/saito");
        let custom_data = tmp.path().join("d/saito/data");

        let prev = write_data_dir_pointer(&default_data, &custom_data).unwrap();
        assert_eq!(prev, None);
        assert_eq!(
            std::fs::read_to_string(default_data.join(POINTER_FILE)).unwrap().trim(),
            custom_data.to_string_lossy()
        );
        // Must not pre-create `<install_dir>\data` before Velopack Setup.exe runs.
        assert!(!custom_data.exists());

        restore_data_dir_pointer(&default_data, prev);
        assert!(!default_data.join(POINTER_FILE).exists());
    }

    #[test]
    fn parses_internal_elevation_commands_and_skips_velopack_passthrough() {
        let err_file = PathBuf::from(r"C:\Temp\saito-err.txt");
        let sid = "S-1-5-21-3623811015-3361044348-30300820-1013";
        let mut argv = vec![OsString::from("Setup.exe")];
        argv.extend(build_internal_args(INTERNAL_PREPARE_DIR_ARG, Path::new(r"D:\Program Files\saito"), Some(sid), &err_file));

        assert!(!should_passthrough_cli(&argv));
        assert_eq!(
            parse_internal_command(&argv),
            Some(InternalCommand::PrepareDir {
                dir: PathBuf::from(r"D:\Program Files\saito"),
                grant_sid: Some(sid.to_string()),
                error_file: Some(err_file.clone()),
            })
        );

        let mut argv_inst = vec![OsString::from("Setup.exe")];
        argv_inst.extend(build_internal_args(INTERNAL_ELEVATED_INSTALL_ARG, Path::new(r"C:\Program Files\saito\"), Some(sid), &err_file));
        assert!(!should_passthrough_cli(&argv_inst));
        assert_eq!(
            parse_internal_command(&argv_inst),
            Some(InternalCommand::ElevatedInstall {
                dir: PathBuf::from(r"C:\Program Files\saito"),
                grant_sid: Some(sid.to_string()),
                error_file: Some(err_file),
            })
        );
    }

    #[test]
    fn validates_sids_and_builds_icacls_and_windows_cmdline() {
        assert!(is_valid_sid("S-1-5-21-100-200-300-1001"));
        assert!(!is_valid_sid(""));
        assert!(!is_valid_sid("Administrators"));
        assert!(!is_valid_sid("S-1-5-21-100;calc"));

        let args = icacls_grant_args(Path::new(r"D:\Program Files\saito\"), "S-1-5-21-100-1001").unwrap();
        assert_eq!(args[0], OsString::from(r"D:\Program Files\saito"));
        assert_eq!(args[1], OsString::from("/grant"));
        assert_eq!(args[2], OsString::from("*S-1-5-21-100-1001:(OI)(CI)F"));

        assert_eq!(quote_windows_arg("--saito-prepare-dir"), "--saito-prepare-dir");
        assert_eq!(quote_windows_arg(r"D:\Program Files\saito"), r#""D:\Program Files\saito""#);
        assert_eq!(quote_windows_arg(r"D:\Program Files\saito\"), r#""D:\Program Files\saito\\""#);
        assert_eq!(quote_windows_arg(r#"a "b" c"#), r#""a \"b\" c""#);

        let cmdline = build_windows_command_line(&[
            OsString::from(INTERNAL_PREPARE_DIR_ARG),
            OsString::from(r"D:\Program Files\saito"),
            OsString::from(INTERNAL_GRANT_SID_ARG),
            OsString::from("S-1-5-21-100-1001"),
        ]);
        assert_eq!(
            cmdline,
            r#"--saito-prepare-dir "D:\Program Files\saito" --saito-grant-sid S-1-5-21-100-1001"#
        );
    }

    #[cfg(unix)]
    #[test]
    fn classifies_permission_denied_on_unwritable_parent() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().unwrap();
        let locked = tmp.path().join("ProgramFiles");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();

        let target = locked.join("saito");
        let res = validate_install_dir(&target);
        // Restore permissions before asserting so tempdir cleanup always succeeds.
        let _ = std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755));

        if unsafe { libc_geteuid() } != 0 {
            assert!(matches!(res, Err(ValidateError::PermissionDenied(_))), "expected PermissionDenied, got {res:?}");
        }
    }

    #[cfg(unix)]
    unsafe fn libc_geteuid() -> u32 {
        unsafe extern "C" {
            fn geteuid() -> u32;
        }
        unsafe { geteuid() }
    }

    #[test]
    fn detects_cli_passthrough() {
        assert!(!should_passthrough_cli(&[OsString::from("Setup.exe")]));
        assert!(should_passthrough_cli(&[OsString::from("Setup.exe"), OsString::from("--silent")]));
    }
}
