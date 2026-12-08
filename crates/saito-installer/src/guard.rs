//! Launch guard that refuses to start `saito-installer` when `nettai` software is detected.

use std::path::{Path, PathBuf};

/// Verify whether `nettai` is absent from this device.
/// Exits the process with status 1 (after logging to stderr and showing a native alert on Windows)
/// if any `nettai` installation, shortcut, registry entry, or process is detected.
pub fn enforce() {
    let findings = detect();
    if findings.is_empty() {
        return;
    }
    let (title, message) = refusal_message(crate::install::system_lang(), &findings);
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

fn detect() -> Vec<String> {
    let own_exe = std::env::current_exe().ok().and_then(|p| std::fs::canonicalize(p).ok());
    let own_pid = std::process::id();
    let mut findings = detect_paths(&platform_candidates(), own_exe.as_deref());
    detect_platform_extras(&mut findings, own_exe.as_deref(), own_pid);
    findings
}

/// Check candidate file-system paths for existing `nettai` artifacts while excluding `own_exe`.
fn detect_paths(candidates: &[PathBuf], own_exe: Option<&Path>) -> Vec<String> {
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for path in candidates {
        if path.as_os_str().is_empty() || !path.exists() {
            continue;
        }
        let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.clone());
        if let Some(own) = own_exe
            && canonical == own
        {
            continue;
        }
        if seen.contains(&canonical) {
            continue;
        }
        seen.push(canonical);
        out.push(path.display().to_string());
    }
    out
}

#[cfg(target_os = "windows")]
fn platform_candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()).map(PathBuf::from) {
        paths.push(local.join("nettai"));
    }
    if let Some(roaming) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()).map(PathBuf::from) {
        paths.push(roaming.join("nettai"));
        paths.push(roaming.join(r"Microsoft\Windows\Start Menu\Programs\nettai.lnk"));
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()).map(PathBuf::from) {
        paths.push(profile.join(r"Desktop\nettai.lnk"));
    }
    for env_key in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(pf) = std::env::var_os(env_key).filter(|v| !v.is_empty()).map(PathBuf::from) {
            paths.push(pf.join("nettai"));
        }
    }
    paths
}

#[cfg(target_os = "windows")]
fn detect_platform_extras(findings: &mut Vec<String>, _own_exe: Option<&Path>, own_pid: u32) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let reg_key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\nettai";
    if std::process::Command::new("reg")
        .args(["query", reg_key])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .is_ok_and(|out| out.status.success())
    {
        findings.push(format!("Registry: {reg_key}"));
    }

    if let Ok(output) = std::process::Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq nettai.exe", "/FO", "CSV", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        && output.status.success()
    {
        let text = String::from_utf8_lossy(&output.stdout);
        for line in text.lines() {
            let mut cols = line.split("\",\"").map(|s| s.trim_matches('"'));
            let image = cols.next().unwrap_or("");
            let pid_str = cols.next().unwrap_or("");
            if image.eq_ignore_ascii_case("nettai.exe")
                && let Ok(pid) = pid_str.parse::<u32>()
                && pid != own_pid
            {
                findings.push(format!("Process: nettai.exe (PID {pid})"));
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn platform_candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()).map(PathBuf::from) {
        paths.push(xdg.join("nettai"));
        paths.push(xdg.join("applications/nettai.desktop"));
        paths.push(xdg.join("applications/net.n1gp.nettai.desktop"));
    }
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()).map(PathBuf::from) {
        paths.push(home.join(".local/share/nettai"));
        paths.push(home.join(".local/share/applications/nettai.desktop"));
        paths.push(home.join(".local/share/applications/net.n1gp.nettai.desktop"));
        paths.push(home.join(".local/bin/nettai"));
    }
    for sys_app in ["/usr/share/applications", "/usr/local/share/applications"] {
        let dir = Path::new(sys_app);
        paths.push(dir.join("nettai.desktop"));
        paths.push(dir.join("net.n1gp.nettai.desktop"));
    }
    paths.push(PathBuf::from("/opt/nettai"));
    paths.push(PathBuf::from("/usr/bin/nettai"));
    paths.push(PathBuf::from("/usr/local/bin/nettai"));
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            paths.push(dir.join("nettai"));
        }
    }
    paths
}

#[cfg(target_os = "linux")]
fn detect_platform_extras(findings: &mut Vec<String>, own_exe: Option<&Path>, own_pid: u32) {
    let Ok(entries) = std::fs::read_dir("/proc") else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid_str) = name.to_str() else { continue };
        let Ok(pid) = pid_str.parse::<u32>() else { continue };
        if pid == own_pid {
            continue;
        }
        let proc_dir = entry.path();
        let Ok(comm) = std::fs::read_to_string(proc_dir.join("comm")) else { continue };
        if comm.trim() != "nettai" {
            continue;
        }
        if let Some(own) = own_exe
            && let Ok(exe) = std::fs::canonicalize(proc_dir.join("exe"))
            && exe == own
        {
            continue;
        }
        findings.push(format!("Process: nettai (PID {pid})"));
    }
}

#[cfg(target_os = "macos")]
fn platform_candidates() -> Vec<PathBuf> {
    let mut paths = vec![PathBuf::from("/Applications/nettai.app")];
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()).map(PathBuf::from) {
        paths.push(home.join("Applications/nettai.app"));
        paths.push(home.join("Library/Application Support/nettai"));
    }
    paths
}

#[cfg(target_os = "macos")]
fn detect_platform_extras(findings: &mut Vec<String>, _own_exe: Option<&Path>, own_pid: u32) {
    if let Ok(output) = std::process::Command::new("mdfind")
        .arg("kMDItemCFBundleIdentifier == 'net.n1gp.nettai'")
        .output()
        && output.status.success()
    {
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            let trimmed = line.trim();
            if !trimmed.is_empty() && !findings.iter().any(|f| f == trimmed) {
                findings.push(trimmed.to_string());
            }
        }
    }
    if let Ok(output) = std::process::Command::new("pgrep").args(["-x", "nettai"]).output()
        && output.status.success()
    {
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            if let Ok(pid) = line.trim().parse::<u32>()
                && pid != own_pid
            {
                findings.push(format!("Process: nettai (PID {pid})"));
            }
        }
    }
}

fn refusal_message(lang: &'static str, findings: &[String]) -> (&'static str, String) {
    let list = findings.iter().map(|item| format!("• {item}")).collect::<Vec<_>>().join("\n");
    match lang {
        "zh-Hans" => (
            "无法启动 Saito 安装程序",
            format!("检测到当前设备已安装或正在运行 nettai：\n\n{list}\n\n请彻底卸载并移除 nettai 后重试。"),
        ),
        "ja" => (
            "Saito インストーラーを起動できません",
            format!("このデバイスに nettai がインストールまたは実行されているのを検出しました：\n\n{list}\n\nnettai を完全にアンインストールしてから再試行してください。"),
        ),
        "ko" => (
            "Saito 설치 프로그램을 시작할 수 없습니다",
            format!("이 기기에 nettai가 설치되어 있거나 실행 중인 것이 감지되었습니다:\n\n{list}\n\nnettai를 완전히 제거한 후 다시 시도해 주세요."),
        ),
        _ => (
            "Unable to Start Saito Setup",
            format!("Detected nettai installed or running on this device:\n\n{list}\n\nPlease completely uninstall and remove nettai, then try again."),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_environment_passes() {
        let dir = tempfile::tempdir().unwrap();
        let candidates = vec![dir.path().join("nettai"), dir.path().join("nettai.exe")];
        assert!(detect_paths(&candidates, None).is_empty());
    }

    #[test]
    fn detects_and_deduplicates_hits_excluding_own_exe() {
        let dir = tempfile::tempdir().unwrap();
        let hit = dir.path().join("nettai");
        let own = dir.path().join("saito-installer");
        std::fs::create_dir_all(&hit).unwrap();
        std::fs::write(&own, b"self").unwrap();

        let own_canon = std::fs::canonicalize(&own).unwrap();
        let findings = detect_paths(&[hit.clone(), hit.join("."), own.clone()], Some(&own_canon));
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0], hit.display().to_string());
    }

    #[test]
    fn refusal_message_lists_findings() {
        let findings = vec!["C:\\Users\\Alice\\AppData\\Local\\nettai".to_string()];
        let (title, body) = refusal_message("zh-Hans", &findings);
        assert!(title.contains("Saito"));
        assert!(body.contains(&findings[0]));
        assert!(body.contains("nettai"));
    }
}
