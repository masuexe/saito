//! Data-folder and Windows installation-folder migration (`S-283`).
//!
//! - **Data folder migration** (all desktop platforms): copies the contents of the active data folder
//!   to a user-chosen directory, verifies every file's size, updates `<default_data>/data-dir.txt`,
//!   and lets the user delete the old data folder (preserving `data-dir.txt` if migrating out of the
//!   default folder) before restarting.
//! - **App installation migration** (Windows Velopack installs): copies the Velopack root directory
//!   (`Update.exe`, `current/`, `packages/`) to a user-chosen folder, updates Desktop/Start Menu
//!   shortcuts and the per-user Uninstall registry entry, relaunches from the new location, and
//!   optionally cleans up the old installation folder after the old process exits.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Internal CLI flags used by the newly launched executable to remove a previous Windows install
/// directory after the old process exits.
pub const CLEANUP_OLD_INSTALL_ARG: &str = "--cleanup-old-install";
pub const WAIT_PID_ARG: &str = "--wait-pid";

/// What went wrong while validating or running a folder migration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MigrationError {
    NotAbsolute,
    SameFolder,
    InsideCurrent,
    ContainsCurrent,
    ProtectedFolder,
    NotWritable(String),
    CopyFailed(String),
    PointerFailed(String),
    InstallNotDetected,
}

impl std::fmt::Display for MigrationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAbsolute => write!(f, "target folder must be an absolute path"),
            Self::SameFolder => write!(f, "target folder is the same as the current folder"),
            Self::InsideCurrent => write!(f, "target folder cannot be inside the current folder"),
            Self::ContainsCurrent => write!(f, "target folder cannot contain the current folder"),
            Self::ProtectedFolder => write!(f, "target folder is inside a protected system directory (e.g. Program Files)"),
            Self::NotWritable(e) => write!(f, "target folder is not writable: {e}"),
            Self::CopyFailed(e) => write!(f, "failed to copy files: {e}"),
            Self::PointerFailed(e) => write!(f, "failed to save new data folder pointer: {e}"),
            Self::InstallNotDetected => write!(f, "Windows installation directory not detected"),
        }
    }
}

/// Progress update emitted while copying files in the background.
#[derive(Clone, Debug)]
pub struct CopyProgress {
    pub copied_bytes: u64,
    pub total_bytes: u64,
    pub copied_files: usize,
    pub total_files: usize,
}

impl CopyProgress {
    pub fn fraction(&self) -> f32 {
        if self.total_bytes > 0 {
            (self.copied_bytes as f64 / self.total_bytes as f64).clamp(0.0, 1.0) as f32
        } else if self.total_files > 0 {
            (self.copied_files as f64 / self.total_files as f64).clamp(0.0, 1.0) as f32
        } else {
            1.0
        }
    }
}

/// Summary of a completed recursive copy.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CopySummary {
    pub files: usize,
    pub bytes: u64,
}

/// Normalize a path for containment checks: canonicalize existing ancestors and append remaining components.
fn normalize_for_compare(path: &Path) -> PathBuf {
    if let Ok(canon) = std::fs::canonicalize(path) {
        return canon;
    }
    let mut existing = path.to_path_buf();
    let mut suffix = Vec::new();
    while !existing.exists() {
        let Some(name) = existing.file_name() else { break };
        suffix.push(name.to_os_string());
        if !existing.pop() {
            break;
        }
    }
    let mut base = std::fs::canonicalize(&existing).unwrap_or(existing);
    for part in suffix.into_iter().rev() {
        base.push(part);
    }
    base
}

fn path_starts_with(child: &Path, parent: &Path) -> bool {
    if cfg!(windows) {
        let c: Vec<String> = child.components().map(|x| x.as_os_str().to_string_lossy().to_ascii_lowercase()).collect();
        let p: Vec<String> = parent.components().map(|x| x.as_os_str().to_string_lossy().to_ascii_lowercase()).collect();
        c.len() >= p.len() && c[..p.len()] == p[..]
    } else {
        child.starts_with(parent)
    }
}

/// Parse a rooted Windows drive path (`C:\...`, `D:/...`, or `\\?\C:\...`) into its lowercase
/// drive letter and lexically normalized lowercase path segments.
fn parse_windows_drive_segments(path: &Path) -> Option<(u8, Vec<String>)> {
    let raw = path.to_string_lossy();
    let trimmed = raw.trim();
    let s = trimmed
        .strip_prefix(r"\\?\")
        .or_else(|| trimmed.strip_prefix("//?/"))
        .unwrap_or(trimmed);
    let bytes = s.as_bytes();
    if bytes.len() < 2 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' {
        return None;
    }
    let rest = &s[2..];
    if !rest.starts_with('\\') && !rest.starts_with('/') {
        return None;
    }
    let drive = bytes[0].to_ascii_lowercase();
    let mut segments = Vec::new();
    for part in rest.split(['\\', '/']) {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            segments.pop();
            continue;
        }
        let clean = part.trim_end_matches([' ', '.']);
        if !clean.is_empty() {
            segments.push(clean.to_ascii_lowercase());
        }
    }
    Some((drive, segments))
}

fn is_protected_windows_path_lexical(path: &Path, env_roots: &[PathBuf]) -> bool {
    let Some((drive, segs)) = parse_windows_drive_segments(path) else {
        return false;
    };
    if let Some(first) = segs.first().map(String::as_str)
        && matches!(first, "program files" | "program files (x86)" | "windows")
    {
        return true;
    }
    for root in env_roots {
        if let Some((r_drive, r_segs)) = parse_windows_drive_segments(root)
            && !r_segs.is_empty()
            && drive == r_drive
            && segs.len() >= r_segs.len()
            && segs[..r_segs.len()] == r_segs[..]
        {
            return true;
        }
    }
    false
}

fn windows_protected_env_roots() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "SystemRoot", "WINDIR"]
            .into_iter()
            .filter_map(|key| std::env::var_os(key).filter(|v| !v.is_empty()).map(PathBuf::from))
            .collect()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Whether `path` is inside a Windows protected system directory (`Program Files`,
/// `Program Files (x86)`, `Windows`, or any of `env_roots`), including via symlinks/junctions.
pub fn is_protected_windows_dir_with_roots(path: &Path, env_roots: &[PathBuf]) -> bool {
    if is_protected_windows_path_lexical(path, env_roots) {
        return true;
    }
    let normalized = normalize_for_compare(path);
    is_protected_windows_path_lexical(&normalized, env_roots)
}

/// Whether `path` is inside `Program Files`, `Program Files (x86)`, `Windows`, or another
/// administrator-protected Windows system directory.
pub fn is_protected_windows_dir(path: &Path) -> bool {
    let roots = windows_protected_env_roots();
    is_protected_windows_dir_with_roots(path, &roots)
}

/// Validate that `target` is a safe destination to migrate `source` into.
pub fn validate_target_dir(source: &Path, target: &Path) -> Result<(), MigrationError> {
    if is_protected_windows_dir(target) {
        return Err(MigrationError::ProtectedFolder);
    }
    if !target.is_absolute() {
        return Err(MigrationError::NotAbsolute);
    }
    let src = normalize_for_compare(source);
    let dst = normalize_for_compare(target);
    if is_protected_windows_dir(&dst) {
        return Err(MigrationError::ProtectedFolder);
    }
    if crate::paths::same_path(&src, &dst) {
        return Err(MigrationError::SameFolder);
    }
    if path_starts_with(&dst, &src) {
        return Err(MigrationError::InsideCurrent);
    }
    if path_starts_with(&src, &dst) {
        return Err(MigrationError::ContainsCurrent);
    }
    Ok(())
}

/// Ensure `dir` exists and can be written to by creating and deleting a temporary probe file.
pub fn ensure_writable(dir: &Path) -> Result<(), MigrationError> {
    std::fs::create_dir_all(dir).map_err(|e| MigrationError::NotWritable(e.to_string()))?;
    let probe = dir.join(format!(".saito-write-test-{}", std::process::id()));
    std::fs::write(&probe, b"ok").map_err(|e| MigrationError::NotWritable(e.to_string()))?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

struct PlannedEntry {
    rel: PathBuf,
    is_dir: bool,
    size: u64,
}

fn collect_entries(
    root: &Path,
    dir: &Path,
    skip_top_level: &[&str],
    out: &mut Vec<PlannedEntry>,
    total_bytes: &mut u64,
    total_files: &mut usize,
) -> std::io::Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
        if dir == root
            && let Some(name) = entry.file_name().to_str()
            && skip_top_level.iter().any(|skip| name.eq_ignore_ascii_case(skip))
        {
            continue;
        }
        let meta = entry.metadata()?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            out.push(PlannedEntry { rel, is_dir: true, size: 0 });
            collect_entries(root, &path, skip_top_level, out, total_bytes, total_files)?;
        } else if meta.is_file() {
            let size = meta.len();
            *total_bytes = total_bytes.saturating_add(size);
            *total_files += 1;
            out.push(PlannedEntry { rel, is_dir: false, size });
        }
    }
    Ok(())
}

/// Recursively copy `source` into `target`, skipping any top-level names in `skip_top_level`
/// and verifying every copied file's byte length.
pub fn copy_dir_recursive(
    source: &Path,
    target: &Path,
    skip_top_level: &[&str],
    tolerant_files: &[&str],
    mut on_progress: impl FnMut(CopyProgress),
) -> Result<CopySummary, MigrationError> {
    validate_target_dir(source, target)?;
    ensure_writable(target)?;

    let mut entries = Vec::new();
    let mut total_bytes = 0u64;
    let mut total_files = 0usize;
    collect_entries(source, source, skip_top_level, &mut entries, &mut total_bytes, &mut total_files)
        .map_err(|e| MigrationError::CopyFailed(e.to_string()))?;

    on_progress(CopyProgress { copied_bytes: 0, total_bytes, copied_files: 0, total_files });

    let mut copied_bytes = 0u64;
    let mut copied_files = 0usize;
    for item in entries {
        let src = source.join(&item.rel);
        let dst = target.join(&item.rel);
        if item.is_dir {
            std::fs::create_dir_all(&dst).map_err(|e| MigrationError::CopyFailed(format!("{}: {e}", dst.display())))?;
            continue;
        }
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent).map_err(|e| MigrationError::CopyFailed(format!("{}: {e}", parent.display())))?;
        }
        let is_tolerant = item
            .rel
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| tolerant_files.iter().any(|t| n.eq_ignore_ascii_case(t)));
        match std::fs::copy(&src, &dst) {
            Ok(written) => {
                if !is_tolerant && written != item.size {
                    return Err(MigrationError::CopyFailed(format!(
                        "{}: copied {written} bytes, expected {}",
                        item.rel.display(),
                        item.size
                    )));
                }
                copied_bytes = copied_bytes.saturating_add(written);
                copied_files += 1;
            }
            Err(e) if is_tolerant => {
                log::warn!("skipping locked non-critical file {}: {e}", item.rel.display());
                copied_bytes = copied_bytes.saturating_add(item.size);
                copied_files += 1;
            }
            Err(e) => {
                return Err(MigrationError::CopyFailed(format!("{}: {e}", item.rel.display())));
            }
        }
        on_progress(CopyProgress { copied_bytes, total_bytes, copied_files, total_files });
    }

    Ok(CopySummary { files: copied_files, bytes: copied_bytes })
}

/// Migrate user data from `source` to `target` and persist the pointer file.
pub fn migrate_data_folder(
    source: &Path,
    target: &Path,
    default_dir: &Path,
    on_progress: impl FnMut(CopyProgress),
) -> Result<CopySummary, MigrationError> {
    crate::errors::close_log();
    let skip_top_level: &[&str] = if crate::paths::same_path(source, default_dir) {
        &[crate::paths::POINTER_FILE]
    } else {
        &[]
    };
    let summary = copy_dir_recursive(source, target, skip_top_level, &["saito.log"], on_progress)?;
    crate::paths::set_data_dir_in(default_dir, target).map_err(|e| MigrationError::PointerFailed(e.to_string()))?;
    if crate::paths::same_path(default_dir, &crate::paths::default_data()) {
        let _ = crate::paths::set_data_dir(target);
    }
    Ok(summary)
}

/// Delete the old data directory after a successful migration, always preserving `data-dir.txt`
/// when `old_dir` is the platform default data directory.
pub fn remove_old_data_dir(old_dir: &Path, default_dir: &Path) -> std::io::Result<()> {
    crate::errors::close_log();
    if !old_dir.exists() {
        return Ok(());
    }
    if crate::paths::same_path(old_dir, default_dir) {
        for entry in std::fs::read_dir(old_dir)? {
            let entry = entry?;
            if entry.file_name().to_str().is_some_and(|n| n.eq_ignore_ascii_case(crate::paths::POINTER_FILE)) {
                continue;
            }
            let path = entry.path();
            if path.is_dir() {
                std::fs::remove_dir_all(&path)?;
            } else {
                std::fs::remove_file(&path)?;
            }
        }
        Ok(())
    } else {
        std::fs::remove_dir_all(old_dir)
    }
}

/// Resolve the actual destination folder when a user picks a folder in the file dialog:
/// if the picked folder is already named `saito` (case-insensitive) or is empty / does not exist,
/// use it directly; otherwise place files inside `<picked>/saito` so unrelated files aren't mixed.
pub fn resolve_subfolder_target(picked: &Path) -> PathBuf {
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

/// Detect the Velopack installation root from `exe_path` (`<root>/current/saito.exe` with `<root>/Update.exe`).
pub fn detect_install_root_from(exe_path: &Path) -> Option<PathBuf> {
    let current_dir = exe_path.parent()?;
    let is_current = current_dir.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case("current"));
    if !is_current {
        return None;
    }
    let root = current_dir.parent()?;
    if root.join("Update.exe").is_file() && current_dir.join("sq.version").is_file() {
        Some(root.to_path_buf())
    } else {
        None
    }
}

/// Detect the active Windows Velopack installation root, if running from an installed/portable package.
pub fn detect_windows_install_root() -> Option<PathBuf> {
    if !cfg!(target_os = "windows") {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    detect_install_root_from(&exe)
}

/// Copy a Windows Velopack installation root to `target` and update Windows shortcuts + Uninstall registry.
pub fn migrate_windows_install(
    old_root: &Path,
    new_root: &Path,
    on_progress: impl FnMut(CopyProgress),
) -> Result<CopySummary, MigrationError> {
    let summary = copy_dir_recursive(old_root, new_root, &[], &[], on_progress)?;
    let new_exe = new_root.join("current").join("saito.exe");
    if !new_exe.is_file() {
        return Err(MigrationError::CopyFailed(format!("missing executable after copy: {}", new_exe.display())));
    }
    #[cfg(target_os = "windows")]
    if let Err(why) = update_windows_shortcuts_and_registry(old_root, new_root) {
        log::warn!("updating Windows shortcuts/registry after install move: {why}");
    }
    Ok(summary)
}

/// Update Desktop / Start Menu shortcuts and the per-user Uninstall registry entry on Windows
/// after moving a Velopack installation from `old_root` to `new_root`.
#[cfg(target_os = "windows")]
fn update_windows_shortcuts_and_registry(old_root: &Path, new_root: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let ps_escape = |p: &Path| p.to_string_lossy().replace('\'', "''");
    let old_s = ps_escape(old_root);
    let new_s = ps_escape(new_root);

    let script = format!(
        r#"
$ErrorActionPreference = 'SilentlyContinue'
$oldRoot = '{old_s}'.TrimEnd('\')
$newRoot = '{new_s}'.TrimEnd('\')
$newExe = Join-Path $newRoot 'current\saito.exe'
$newWork = Join-Path $newRoot 'current'

$wsh = New-Object -ComObject WScript.Shell
$roots = @(
    [Environment]::GetFolderPath('Desktop'),
    (Join-Path ([Environment]::GetFolderPath('StartMenu')) 'Programs')
)
foreach ($r in $roots) {{
    if (-not (Test-Path $r)) {{ continue }}
    Get-ChildItem -Path $r -Filter '*.lnk' -Recurse | ForEach-Object {{
        $lnk = $wsh.CreateShortcut($_.FullName)
        if ($lnk.TargetPath -and $lnk.TargetPath.StartsWith($oldRoot, [StringComparison]::OrdinalIgnoreCase)) {{
            $lnk.TargetPath = $newExe
            $lnk.WorkingDirectory = $newWork
            $lnk.IconLocation = "$newExe,0"
            $lnk.Save()
        }}
    }}
}}

$regPath = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\saito'
if (Test-Path $regPath) {{
    Set-ItemProperty -Path $regPath -Name 'InstallLocation' -Value $newRoot
    Set-ItemProperty -Path $regPath -Name 'DisplayIcon' -Value $newExe
    foreach ($name in @('UninstallString', 'QuietUninstallString')) {{
        $val = (Get-ItemProperty -Path $regPath -Name $name).$name
        if ($val) {{
            $updated = [Regex]::Replace($val, [Regex]::Escape($oldRoot), $newRoot.Replace('$', '$$'), [Text.RegularExpressions.RegexOptions]::IgnoreCase)
            Set-ItemProperty -Path $regPath -Name $name -Value $updated
        }}
    }}
}}
"#
    );

    let status = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("launching powershell: {e}"))?;
    if !status.success() {
        return Err(format!("powershell exited with {status}"));
    }
    Ok(())
}

/// Relaunch `exe` with optional `extra_args`.
pub fn relaunch_exe(exe: &Path, extra_args: &[OsString]) -> std::io::Result<()> {
    let mut cmd = std::process::Command::new(exe);
    cmd.args(extra_args);
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    cmd.spawn()?;
    Ok(())
}

/// Relaunch the current executable after a data-folder migration.
pub fn relaunch_current() -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    relaunch_exe(&exe, &[])
}

/// Relaunch from `new_root/current/saito.exe`, optionally scheduling deletion of `delete_old_root`.
pub fn relaunch_moved_install(new_root: &Path, delete_old_root: Option<&Path>) -> std::io::Result<()> {
    let new_exe = new_root.join("current").join("saito.exe");
    let mut args = Vec::new();
    if let Some(old_root) = delete_old_root {
        args.push(OsString::from(CLEANUP_OLD_INSTALL_ARG));
        args.push(old_root.as_os_str().to_os_string());
        args.push(OsString::from(WAIT_PID_ARG));
        args.push(OsString::from(std::process::id().to_string()));
    }
    relaunch_exe(&new_exe, &args)
}

/// Check CLI arguments at startup for `--cleanup-old-install <path>` and remove the old
/// Velopack installation directory in the background once the old process has exited.
pub fn handle_startup_cleanup_args() {
    let args: Vec<OsString> = std::env::args_os().collect();
    let Some(old_root) = parse_cleanup_arg(&args) else { return };
    let current_root = detect_windows_install_root();
    if let Some(cur) = current_root.as_deref()
        && crate::paths::same_path(cur, &old_root)
    {
        return;
    }
    let _ = std::thread::Builder::new().name("saito-cleanup-old-install".into()).spawn(move || {
        cleanup_old_install_dir_with_retries(&old_root, 40, std::time::Duration::from_millis(250));
    });
}

fn parse_cleanup_arg(args: &[OsString]) -> Option<PathBuf> {
    let idx = args.iter().position(|a| a == CLEANUP_OLD_INSTALL_ARG)?;
    let path = PathBuf::from(args.get(idx + 1)?);
    path.is_absolute().then_some(path)
}

/// Safety-checked removal of a previous Velopack installation root (requires `Update.exe` inside).
pub(crate) fn cleanup_old_install_dir_with_retries(old_root: &Path, attempts: usize, delay: std::time::Duration) -> bool {
    if !old_root.join("Update.exe").is_file() {
        return false;
    }
    for _ in 0..attempts {
        match std::fs::remove_dir_all(old_root) {
            Ok(()) => return true,
            Err(_) => std::thread::sleep(delay),
        }
    }
    !old_root.exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_same_child_and_parent_targets() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("saito");
        std::fs::create_dir_all(&src).unwrap();

        assert_eq!(validate_target_dir(&src, Path::new("relative/dir")), Err(MigrationError::NotAbsolute));
        assert_eq!(validate_target_dir(&src, &src), Err(MigrationError::SameFolder));
        assert_eq!(validate_target_dir(&src, &src.join("sub")), Err(MigrationError::InsideCurrent));
        assert_eq!(validate_target_dir(&src, tmp.path()), Err(MigrationError::ContainsCurrent));
        assert_eq!(validate_target_dir(&src, &tmp.path().join("other")), Ok(()));
    }

    #[test]
    fn migrates_data_folder_preserves_pointer_and_cleans_old() {
        let tmp = tempfile::tempdir().unwrap();
        let default_dir = tmp.path().join("appdata/saito");
        let new_dir = tmp.path().join("d_drive/saito-data");
        std::fs::create_dir_all(default_dir.join("packs")).unwrap();
        std::fs::write(default_dir.join("settings.toml"), b"language = \"zh-Hans\"\n").unwrap();
        std::fs::write(default_dir.join("packs/exe6.pack"), b"pack-bytes").unwrap();

        let mut last_frac = 0.0f32;
        let summary = migrate_data_folder(&default_dir, &new_dir, &default_dir, |p| {
            last_frac = p.fraction();
        })
        .unwrap();

        assert_eq!(summary.files, 2);
        assert_eq!(last_frac, 1.0);
        assert_eq!(std::fs::read(new_dir.join("settings.toml")).unwrap(), b"language = \"zh-Hans\"\n");
        assert_eq!(std::fs::read(new_dir.join("packs/exe6.pack")).unwrap(), b"pack-bytes");
        assert!(!new_dir.join(crate::paths::POINTER_FILE).exists());
        assert_eq!(
            std::fs::read_to_string(default_dir.join(crate::paths::POINTER_FILE)).unwrap().trim(),
            new_dir.to_string_lossy()
        );

        // Removing the old default dir deletes user files but keeps `data-dir.txt`.
        remove_old_data_dir(&default_dir, &default_dir).unwrap();
        assert!(!default_dir.join("settings.toml").exists());
        assert!(!default_dir.join("packs").exists());
        assert!(default_dir.join(crate::paths::POINTER_FILE).is_file());
    }

    #[test]
    fn resolves_subfolder_target_smartly() {
        let tmp = tempfile::tempdir().unwrap();
        let empty = tmp.path().join("EmptyDir");
        std::fs::create_dir_all(&empty).unwrap();
        assert_eq!(resolve_subfolder_target(&empty), empty);

        let non_empty = tmp.path().join("Games");
        std::fs::create_dir_all(&non_empty).unwrap();
        std::fs::write(non_empty.join("other.txt"), b"x").unwrap();
        assert_eq!(resolve_subfolder_target(&non_empty), non_empty.join("saito"));

        let named_saito = tmp.path().join("Saito");
        std::fs::create_dir_all(&named_saito).unwrap();
        std::fs::write(named_saito.join("old.txt"), b"x").unwrap();
        assert_eq!(resolve_subfolder_target(&named_saito), named_saito);
    }

    #[test]
    fn detects_velopack_install_root_and_cleans_up_safely() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("saito");
        let current = root.join("current");
        std::fs::create_dir_all(&current).unwrap();
        std::fs::write(root.join("Update.exe"), b"stub").unwrap();
        std::fs::write(current.join("sq.version"), b"stub").unwrap();
        let exe = current.join("saito.exe");
        std::fs::write(&exe, b"stub").unwrap();

        assert_eq!(detect_install_root_from(&exe), Some(root.clone()));

        // Refuses to clean up a directory without Update.exe.
        let random_dir = tmp.path().join("not-saito");
        std::fs::create_dir_all(&random_dir).unwrap();
        assert!(!cleanup_old_install_dir_with_retries(&random_dir, 1, std::time::Duration::from_millis(1)));
        assert!(random_dir.exists());

        // Cleans up a real Velopack root.
        assert!(cleanup_old_install_dir_with_retries(&root, 1, std::time::Duration::from_millis(1)));
        assert!(!root.exists());
    }

    #[test]
    fn rejects_program_files_and_protected_windows_targets() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("saito");
        std::fs::create_dir_all(&src).unwrap();

        for blocked in [
            r"C:\Program Files",
            r"C:\Program Files\",
            r"C:\Program Files\saito",
            r"C:\Program Files (x86)\saito",
            r"D:\Program Files",
            r"D:\Program Files\saito",
            r"d:/program files/saito",
            r"\\?\C:\Program Files\saito",
            r"C:\Temp\..\Program Files\saito",
            r"C:\Windows\saito",
        ] {
            assert!(is_protected_windows_dir(Path::new(blocked)), "expected blocked: {blocked}");
            assert_eq!(validate_target_dir(&src, Path::new(blocked)), Err(MigrationError::ProtectedFolder));
        }

        for allowed in [
            r"D:\programs\saito",
            r"C:\Program Files Backup\saito",
            r"D:\Games\Program Files\saito",
            r"C:\Program Files\..\saito",
            "/tmp/saito",
        ] {
            assert!(!is_protected_windows_dir(Path::new(allowed)), "expected allowed: {allowed}");
        }

        let custom_roots = vec![PathBuf::from(r"E:\Custom Program Files")];
        assert!(is_protected_windows_dir_with_roots(Path::new(r"E:\Custom Program Files\saito"), &custom_roots));
        assert!(!is_protected_windows_dir_with_roots(Path::new(r"E:\Custom Program Files 2\saito"), &custom_roots));
    }
}
