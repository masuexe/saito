//! Lightweight Windows installer wrapper for saito (`S-283`).
//!
//! Shows a minimal native Win32 dialog to pick an installation directory (and optionally keep
//! user data under `<install_dir>\data`), then invokes the embedded Velopack `Setup.exe` with
//! `--installto <dir>`. Any CLI arguments (e.g. `--silent`, `--installto`) bypass the dialog
//! and are forwarded directly to Velopack `Setup.exe`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod guard;
mod install;
#[cfg(windows)]
mod ui_win32;

fn main() {
    // Launch guard: refuse to start if `nettai` software is detected on the device.
    guard::enforce();

    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if install::should_passthrough_cli(&args) {
        if let Err(err) = install::run_velopack_setup(None, &args[1..]) {
            eprintln!("saito-installer: {err}");
            std::process::exit(1);
        }
        return;
    }

    #[cfg(windows)]
    ui_win32::run_gui();

    #[cfg(not(windows))]
    {
        eprintln!("saito-installer is a Windows-only GUI wrapper. Pass Velopack flags to forward them on Windows.");
    }
}
