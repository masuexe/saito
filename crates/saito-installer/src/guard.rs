//! Launch guard that refuses to start `saito-installer` when prohibited software (`nettai`,
//! `Notepad++`) is detected on the device.

use saito_guard::AppKind;

/// Verify whether prohibited software (`nettai`, `Notepad++`) is absent from this device.
/// Exits the process with status 1 (after logging to stderr and showing a native alert on Windows)
/// if any installation, leftover config, shortcut, registry entry, or running process is detected.
pub fn enforce() {
    let findings = saito_guard::detect();
    if findings.is_empty() {
        return;
    }
    let (title, message) = saito_guard::refusal_message(AppKind::Installer, crate::install::system_lang(), &findings);
    eprintln!("{title}\n{message}");
    show_error_alert(title, &message);
    std::process::exit(1);
}

#[cfg(windows)]
fn show_error_alert(title: &str, message: &str) {
    crate::ui_win32::message_box_error(title, message);
}

#[cfg(not(windows))]
fn show_error_alert(_title: &str, _message: &str) {}
