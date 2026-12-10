//! Windows UAC elevation, token inspection, non-mutating write-access hints, and NTFS ACL helpers.

#![cfg(windows)]

use crate::install::{self, InternalCommand};
use std::ffi::OsString;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_CANCELLED, GetLastError, HANDLE, HWND, INVALID_HANDLE_VALUE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TOKEN_USER, TokenElevation, TokenUser};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ADD_FILE, FILE_ADD_SUBDIRECTORY, FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetExitCodeProcess, INFINITE, OpenProcessToken, WaitForSingleObject,
};
use windows_sys::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Whether the current process token is already elevated (Administrator).
pub fn is_process_elevated() -> bool {
    unsafe {
        let mut token: HANDLE = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut out_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut TOKEN_ELEVATION as *mut _,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut out_len,
        );
        CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
}

/// Return the current process token's user SID string (e.g. `S-1-5-21-...`).
pub fn current_user_sid() -> Option<String> {
    unsafe {
        let mut token: HANDLE = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let mut needed = 0u32;
        GetTokenInformation(token, TokenUser, null_mut(), 0, &mut needed);
        if needed == 0 {
            CloseHandle(token);
            return None;
        }
        let mut buf = vec![0u8; needed as usize];
        let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr() as *mut _, needed, &mut needed);
        CloseHandle(token);
        if ok == 0 {
            return None;
        }
        let token_user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut sid_w: *mut u16 = null_mut();
        if ConvertSidToStringSidW(token_user.User.Sid, &mut sid_w) == 0 || sid_w.is_null() {
            return None;
        }
        let mut len = 0usize;
        while *sid_w.add(len) != 0 {
            len += 1;
        }
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(sid_w, len));
        LocalFree(sid_w as _);
        install::is_valid_sid(&sid).then_some(sid)
    }
}

/// Check if an existing directory denies file/subdirectory creation without creating any file on disk.
fn existing_dir_denies_write(dir: &Path) -> bool {
    let dir_w = wide(&dir.to_string_lossy());
    unsafe {
        let handle = CreateFileW(
            dir_w.as_ptr(),
            FILE_ADD_FILE | FILE_ADD_SUBDIRECTORY,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            null_mut(),
        );
        if handle == INVALID_HANDLE_VALUE {
            GetLastError() == ERROR_ACCESS_DENIED
        } else {
            CloseHandle(handle);
            false
        }
    }
}

/// Non-mutating hint for whether installing into `target` will require UAC elevation (for showing
/// the UAC shield icon on the Install button). Never creates files or probes UNC network paths.
pub fn dir_needs_elevation_hint(target: &Path) -> bool {
    if is_process_elevated()
        || !target.is_absolute()
        || install::is_root_path(target)
        || install::is_protected_windows_dir(target)
    {
        return false;
    }
    let raw = target.to_string_lossy();
    if raw.starts_with(r"\\") {
        return false;
    }
    // Walk up to the nearest existing ancestor directory and check write access via NTFS DACL.
    let mut cur = target.to_path_buf();
    while !cur.exists() {
        if !cur.pop() {
            return false;
        }
    }
    if cur.is_dir() && existing_dir_denies_write(&cur) {
        return true;
    }
    // If the destination already exists and is non-empty, Velopack renames it inside its parent.
    if target.is_dir()
        && install::is_dir_non_empty(target)
        && let Some(parent) = target.parent()
        && parent.is_dir()
        && existing_dir_denies_write(parent)
    {
        return true;
    }
    false
}

/// Grant `sid` full control with inheritance `(OI)(CI)F` on `dir` via locale-independent `icacls`.
pub fn grant_dir_full_control(dir: &Path, sid: &str) -> Result<(), String> {
    let args = install::icacls_grant_args(dir, sid)?;
    let output = std::process::Command::new("icacls")
        .args(&args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("launching icacls: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let detail = if !stderr.is_empty() { stderr } else { stdout };
        Err(format!("icacls exit {}: {detail}", output.status.code().unwrap_or(-1)))
    }
}

/// Outcome of launching ourselves elevated via UAC (`ShellExecuteExW("runas")`).
pub enum ElevationResult {
    Ok,
    Cancelled,
    Failed(String),
}

/// RAII guard that initializes COM (STA) for `ShellExecuteExW` on worker threads.
struct ComGuard {
    uninit: bool,
}

impl ComGuard {
    fn init_sta() -> Self {
        let hr = unsafe { CoInitializeEx(null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32) };
        Self { uninit: hr >= 0 }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.uninit {
            unsafe { CoUninitialize() };
        }
    }
}

/// Launch the current executable elevated via UAC with `args`, wait for it to finish, and return its result.
pub fn run_elevated_self(hwnd: HWND, args: &[OsString], error_file: &Path, show_window: bool) -> ElevationResult {
    let _com = ComGuard::init_sta();
    let Ok(exe) = std::env::current_exe() else {
        return ElevationResult::Failed("cannot resolve installer executable path".to_string());
    };
    let _ = std::fs::remove_file(error_file);

    let verb_w = wide("runas");
    let exe_w = wide(&exe.to_string_lossy());
    let params_str = install::build_windows_command_line(args);
    let params_w = wide(&params_str);

    let mut sei: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    sei.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    sei.fMask = SEE_MASK_NOCLOSEPROCESS;
    sei.hwnd = hwnd;
    sei.lpVerb = verb_w.as_ptr();
    sei.lpFile = exe_w.as_ptr();
    sei.lpParameters = params_w.as_ptr();
    sei.nShow = if show_window { SW_SHOWNORMAL } else { SW_HIDE };

    let launched = unsafe { ShellExecuteExW(&mut sei) };
    if launched == 0 {
        let err = unsafe { GetLastError() };
        if err == ERROR_CANCELLED {
            return ElevationResult::Cancelled;
        }
        return ElevationResult::Failed(format!("ShellExecuteExW failed (os error {err})"));
    }

    let mut exit_code = 1u32;
    if !sei.hProcess.is_null() {
        unsafe {
            WaitForSingleObject(sei.hProcess, INFINITE);
            GetExitCodeProcess(sei.hProcess, &mut exit_code);
            CloseHandle(sei.hProcess);
        }
    } else {
        exit_code = 0;
    }

    let err_detail = std::fs::read_to_string(error_file).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let _ = std::fs::remove_file(error_file);

    if exit_code == 0 {
        ElevationResult::Ok
    } else {
        ElevationResult::Failed(err_detail.unwrap_or_else(|| format!("exit code {exit_code}")))
    }
}

fn write_error_file(error_file: Option<&Path>, msg: &str) {
    if let Some(path) = error_file {
        let _ = std::fs::write(path, msg);
    }
}

/// Execute an internal elevated helper command and return the process exit code.
pub fn run_internal_command(cmd: InternalCommand) -> i32 {
    match cmd {
        InternalCommand::PrepareDir { dir, grant_sid, error_file } => {
            if let Err(err) = prepare_dir_elevated(&dir, grant_sid.as_deref()) {
                write_error_file(error_file.as_deref(), &err);
                return 1;
            }
            0
        }
        InternalCommand::ElevatedInstall { dir, grant_sid, error_file } => {
            if let Err(err) = install_elevated(&dir, grant_sid.as_deref()) {
                write_error_file(error_file.as_deref(), &err);
                return 1;
            }
            0
        }
    }
}

fn prepare_dir_elevated(dir: &Path, grant_sid: Option<&str>) -> Result<(), String> {
    if !dir.is_absolute() || install::is_root_path(dir) || install::is_protected_windows_dir(dir) {
        return Err(format!("invalid target directory: {}", dir.display()));
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("create_dir_all {}: {e}", dir.display()))?;
    if let Some(sid) = grant_sid {
        grant_dir_full_control(dir, sid)?;
    }
    Ok(())
}

fn install_elevated(dir: &Path, grant_sid: Option<&str>) -> Result<(), String> {
    if !dir.is_absolute() || install::is_root_path(dir) || install::is_protected_windows_dir(dir) {
        return Err(format!("invalid target directory: {}", dir.display()));
    }
    install::run_velopack_setup(Some(dir), &[])?;
    if let Some(sid) = grant_sid {
        // Ensure future non-elevated app runs (writing `<dir>\data`) and Velopack auto-updates succeed.
        let _ = grant_dir_full_control(dir, sid);
    }
    Ok(())
}

/// Whether `dir` is outside `%LOCALAPPDATA%` (so an already-elevated install should ensure the
/// current user SID retains full write access to `dir`).
pub fn should_grant_user_acl_after_elevated_install(dir: &Path) -> bool {
    let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) else {
        return true;
    };
    let local_lower = Path::new(&local).to_string_lossy().to_ascii_lowercase();
    let dir_lower = dir.to_string_lossy().to_ascii_lowercase();
    !dir_lower.starts_with(&local_lower)
}
