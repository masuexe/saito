//! Launch guard that refuses to start `saito` when prohibited software (`nettai`, `Notepad++`) is
//! detected on the device.
//!
//! Platform detection logic lives in [`saito_guard`]; this module connects it to `saito`'s native
//! dialogs, Android JNI check, and system language.

use saito_guard::AppKind;

/// Verify whether prohibited software (`nettai`, `Notepad++`) is absent from this device.
/// Returns `true` to continue startup, or `false` if Android should stay on the native refusal dialog.
/// On desktop platforms, prints a localized refusal message, shows an error dialog if a display is
/// available, and exits with status 1.
#[cfg(target_os = "android")]
pub fn enforce() -> bool {
    let detected = crate::activity::java(|env, activity| {
        env.call_method(activity, jni::jni_str!("isNettaiInstalled"), jni::jni_sig!("()Z"), &[])?.z()
    });
    if matches!(detected, Ok(true)) {
        let findings = [saito_guard::Finding::new(saito_guard::NETTAI, "Android package: net.n1gp.nettai")];
        let (title, message) = saito_guard::refusal_message(AppKind::App, crate::lang::system(), &findings);
        eprintln!("{title}\n{message}");
        return false;
    }
    true
}

/// Verify whether prohibited software (`nettai`, `Notepad++`) is absent from this device.
/// Returns `true` to continue startup; exits the process with code 1 if any target is detected.
#[cfg(not(target_os = "android"))]
pub fn enforce() -> bool {
    let findings = saito_guard::detect();
    if findings.is_empty() {
        return true;
    }
    let (title, message) = saito_guard::refusal_message(AppKind::App, crate::lang::system(), &findings);
    eprintln!("{title}\n{message}");
    saito_dialogs::alert(title, &message);
    std::process::exit(1);
}
