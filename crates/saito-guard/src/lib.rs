//! Shared launch guard that refuses startup when prohibited software (`nettai` or `Notepad++`) is
//! detected on the device.
//!
//! Platform coverage:
//! - Desktop (Windows, Linux, macOS): checks known installation folders, user config/app data
//!   folders (including leftover configs), desktop entries/shortcuts/registry keys, `$PATH`
//!   executables, Wine/Snap wrappers on Linux, and active processes while strictly excluding the
//!   current executable and PID.
//! - Android: handled on the Activity side (`SaitoActivity.kt`) via `PackageManager` (`net.n1gp.nettai`).
//! - iOS & Web: OS sandboxes forbid enumerating other installed applications; returns no findings
//!   without attempting any sandbox bypass.

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos", test))]
use std::path::{Path, PathBuf};

/// Display name for `nettai`.
pub const NETTAI: &str = "nettai";
/// Display name for `Notepad++`.
pub const NOTEPAD_PP: &str = "Notepad++";

/// Which executable is displaying the refusal prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppKind {
    /// Main `saito` application.
    App,
    /// `saito-installer` setup wrapper.
    Installer,
}

/// A single detected artifact belonging to a prohibited software package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Human-readable software name (e.g. [`NETTAI`] or [`NOTEPAD_PP`]).
    pub software: &'static str,
    /// Specific path, registry key, bundle, package, or running process that matched.
    pub detail: String,
}

impl Finding {
    pub fn new(software: &'static str, detail: impl Into<String>) -> Self {
        Self { software, detail: detail.into() }
    }
}

/// Candidate filesystem path tagged with the software it belongs to.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos", test))]
#[derive(Debug, Clone)]
struct Candidate {
    software: &'static str,
    path: PathBuf,
}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos", test))]
impl Candidate {
    fn new(software: &'static str, path: impl Into<PathBuf>) -> Self {
        Self { software, path: path.into() }
    }
}

/// Detect prohibited software (`nettai`, `Notepad++`) on the current device.
#[cfg(any(target_os = "ios", target_arch = "wasm32", target_os = "android"))]
pub fn detect() -> Vec<Finding> {
    // iOS and browser sandboxes forbid enumerating other installed apps; Android checks packages
    // via `SaitoActivity` + `PackageManager`.
    Vec::new()
}

/// Detect prohibited software (`nettai`, `Notepad++`) on the current desktop device.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
pub fn detect() -> Vec<Finding> {
    let own_exe = std::env::current_exe().ok().and_then(|p| std::fs::canonicalize(p).ok());
    let own_pid = std::process::id();
    let mut findings = detect_paths(&platform_candidates(), own_exe.as_deref());
    detect_platform_extras(&mut findings, own_exe.as_deref(), own_pid);
    findings
}

/// Return deduplicated software names in order of first appearance.
pub fn software_names(findings: &[Finding]) -> Vec<&'static str> {
    let mut names = Vec::new();
    for finding in findings {
        if !names.contains(&finding.software) {
            names.push(finding.software);
        }
    }
    names
}

/// Format a localized launch-refusal title and message listing the detected software and artifacts.
pub fn refusal_message(app: AppKind, lang: &str, findings: &[Finding]) -> (&'static str, String) {
    let names = software_names(findings);
    let sep = match lang {
        "ja" | "zh-Hans" => "、",
        "ko" => ", ",
        _ => match app {
            AppKind::App => "、",
            AppKind::Installer => ", ",
        },
    };
    let targets = if names.is_empty() { NETTAI.to_string() } else { names.join(sep) };
    let list = findings.iter().map(|f| format!("• {}", f.detail)).collect::<Vec<_>>().join("\n");

    match app {
        AppKind::App => match lang {
            "ja" => (
                "saito を起動できません",
                format!(
                    "この端末で {targets} が検出されたため、saito の起動を拒否しました：\n{list}\n\n{targets} を完全にアンインストール・削除してからもう一度お試しください。"
                ),
            ),
            "ko" => (
                "saito를 실행할 수 없습니다",
                format!(
                    "이 기기에서 {targets} 소프트웨어가 감지되어 saito 실행이 거부되었습니다:\n{list}\n\n{targets}를 완전히 제거한 후 다시 시도하세요."
                ),
            ),
            _ => (
                "saito 拒绝启动",
                format!(
                    "检测到本设备存在 {targets} 软件，saito 已拒绝启动：\n{list}\n\n请先彻底卸载或移除 {targets}（含残留配置）后再试。"
                ),
            ),
        },
        AppKind::Installer => match lang {
            "zh-Hans" => (
                "无法启动 Saito 安装程序",
                format!(
                    "检测到当前设备已安装、残留或正在运行 {targets}：\n\n{list}\n\n请彻底卸载并移除 {targets}（含残留配置）后重试。"
                ),
            ),
            "ja" => (
                "Saito インストーラーを起動できません",
                format!(
                    "このデバイスに {targets} がインストールまたは実行されているのを検出しました：\n\n{list}\n\n{targets} を完全にアンインストール・削除してから再試行してください。"
                ),
            ),
            "ko" => (
                "Saito 설치 프로그램을 시작할 수 없습니다",
                format!(
                    "이 기기에 {targets}가 설치되어 있거나 실행 중인 것이 감지되었습니다:\n\n{list}\n\n{targets}를 완전히 제거한 후 다시 시도해 주세요."
                ),
            ),
            _ => (
                "Unable to Start Saito Setup",
                format!(
                    "Detected {targets} installed, leftover, or running on this device:\n\n{list}\n\nPlease completely uninstall and remove {targets} (including leftover configuration), then try again."
                ),
            ),
        },
    }
}

/// Check candidate file-system paths for existing prohibited artifacts while excluding `own_exe`.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos", test))]
fn detect_paths(candidates: &[Candidate], own_exe: Option<&Path>) -> Vec<Finding> {
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for candidate in candidates {
        if candidate.path.as_os_str().is_empty() || !candidate.path.exists() {
            continue;
        }
        let canonical = std::fs::canonicalize(&candidate.path).unwrap_or_else(|_| candidate.path.clone());
        if let Some(own) = own_exe
            && canonical == own
        {
            continue;
        }
        if seen.contains(&canonical) {
            continue;
        }
        seen.push(canonical);
        out.push(Finding::new(candidate.software, candidate.path.display().to_string()));
    }
    out
}

/// Match a Linux `/proc/<pid>/comm` value against prohibited process names.
#[cfg(any(target_os = "linux", test))]
fn match_linux_process_comm(comm: &str) -> Option<&'static str> {
    let trimmed = comm.trim();
    if trimmed == "nettai" {
        Some(NETTAI)
    } else if trimmed.eq_ignore_ascii_case("notepad++.exe") || trimmed == "notepad-plus-plus" {
        Some(NOTEPAD_PP)
    } else {
        None
    }
}

/// Parse `tasklist /FO CSV /NH` output and return matching prohibited processes excluding `own_pid`.
#[cfg(any(target_os = "windows", test))]
fn parse_windows_tasklist_csv(text: &str, own_pid: u32) -> Vec<Finding> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut cols = line.split("\",\"").map(|c| c.trim().trim_matches('"'));
        let Some(image) = cols.next() else { continue };
        let Some(pid_str) = cols.next() else { continue };
        let software = if image.eq_ignore_ascii_case("nettai.exe") {
            NETTAI
        } else if image.eq_ignore_ascii_case("notepad++.exe") {
            NOTEPAD_PP
        } else {
            continue;
        };
        if let Ok(pid) = pid_str.parse::<u32>()
            && pid != own_pid
        {
            out.push(Finding::new(software, format!("process: {image} (pid {pid})")));
        }
    }
    out
}

#[cfg(target_os = "linux")]
fn platform_candidates() -> Vec<Candidate> {
    let mut candidates = Vec::new();
    let xdg_data = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
    let home = std::env::var_os("HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
    let wine_prefix = std::env::var_os("WINEPREFIX")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|h| h.join(".wine")));
    let user = std::env::var_os("USER").filter(|v| !v.is_empty()).map(PathBuf::from);

    if let Some(ref xdg) = xdg_data {
        candidates.push(Candidate::new(NETTAI, xdg.join("nettai")));
        candidates.push(Candidate::new(NETTAI, xdg.join("applications/nettai.desktop")));
        candidates.push(Candidate::new(NETTAI, xdg.join("applications/net.n1gp.nettai.desktop")));
        candidates.push(Candidate::new(NOTEPAD_PP, xdg.join("applications/notepad-plus-plus.desktop")));
        candidates.push(Candidate::new(NOTEPAD_PP, xdg.join("applications/notepad-plus-plus_notepad-plus-plus.desktop")));
    }
    if let Some(ref h) = home {
        candidates.push(Candidate::new(NETTAI, h.join(".local/share/nettai")));
        candidates.push(Candidate::new(NETTAI, h.join(".local/share/applications/nettai.desktop")));
        candidates.push(Candidate::new(NETTAI, h.join(".local/share/applications/net.n1gp.nettai.desktop")));
        candidates.push(Candidate::new(NETTAI, h.join(".local/bin/nettai")));

        candidates.push(Candidate::new(NOTEPAD_PP, h.join("snap/notepad-plus-plus")));
        candidates.push(Candidate::new(NOTEPAD_PP, h.join(".local/share/applications/notepad-plus-plus.desktop")));
        candidates.push(Candidate::new(
            NOTEPAD_PP,
            h.join(".local/share/applications/notepad-plus-plus_notepad-plus-plus.desktop"),
        ));
    }
    if let Some(ref prefix) = wine_prefix {
        candidates.push(Candidate::new(NOTEPAD_PP, prefix.join("drive_c/Program Files/Notepad++")));
        candidates.push(Candidate::new(NOTEPAD_PP, prefix.join("drive_c/Program Files (x86)/Notepad++")));
        if let Some(ref u) = user {
            candidates.push(Candidate::new(
                NOTEPAD_PP,
                prefix.join("drive_c/users").join(u).join("AppData/Roaming/Notepad++"),
            ));
        }
    }

    for sys_app in ["/usr/share/applications", "/usr/local/share/applications"] {
        let dir = Path::new(sys_app);
        candidates.push(Candidate::new(NETTAI, dir.join("nettai.desktop")));
        candidates.push(Candidate::new(NETTAI, dir.join("net.n1gp.nettai.desktop")));
        candidates.push(Candidate::new(NOTEPAD_PP, dir.join("notepad-plus-plus.desktop")));
    }
    candidates.push(Candidate::new(
        NOTEPAD_PP,
        "/var/lib/snapd/desktop/applications/notepad-plus-plus_notepad-plus-plus.desktop",
    ));

    candidates.push(Candidate::new(NETTAI, "/opt/nettai"));
    candidates.push(Candidate::new(NETTAI, "/usr/bin/nettai"));
    candidates.push(Candidate::new(NETTAI, "/usr/local/bin/nettai"));

    candidates.push(Candidate::new(NOTEPAD_PP, "/snap/bin/notepad-plus-plus"));
    candidates.push(Candidate::new(NOTEPAD_PP, "/snap/notepad-plus-plus"));

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            candidates.push(Candidate::new(NETTAI, dir.join("nettai")));
            candidates.push(Candidate::new(NOTEPAD_PP, dir.join("notepad-plus-plus")));
            candidates.push(Candidate::new(NOTEPAD_PP, dir.join("notepad++.exe")));
        }
    }
    candidates
}

#[cfg(target_os = "linux")]
fn detect_platform_extras(findings: &mut Vec<Finding>, own_exe: Option<&Path>, own_pid: u32) {
    let Ok(entries) = std::fs::read_dir("/proc") else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid_str) = name.to_str() else { continue };
        let Ok(pid) = pid_str.parse::<u32>() else { continue };
        if pid == own_pid {
            continue;
        }
        let comm_path = entry.path().join("comm");
        let Ok(comm) = std::fs::read_to_string(comm_path) else { continue };
        let Some(software) = match_linux_process_comm(&comm) else { continue };
        if let Some(own) = own_exe
            && std::fs::canonicalize(entry.path().join("exe")).is_ok_and(|exe| exe == own)
        {
            continue;
        }
        findings.push(Finding::new(software, format!("process: {} (pid {pid})", comm.trim())));
    }
}

#[cfg(target_os = "windows")]
fn platform_candidates() -> Vec<Candidate> {
    let mut candidates = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()).map(PathBuf::from) {
        candidates.push(Candidate::new(NETTAI, local.join("nettai")));
        candidates.push(Candidate::new(NOTEPAD_PP, local.join("Notepad++")));
        candidates.push(Candidate::new(NOTEPAD_PP, local.join(r"Programs\Notepad++")));
    }
    if let Some(roaming) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()).map(PathBuf::from) {
        candidates.push(Candidate::new(NETTAI, roaming.join("nettai")));
        candidates.push(Candidate::new(NETTAI, roaming.join(r"Microsoft\Windows\Start Menu\Programs\nettai.lnk")));
        candidates.push(Candidate::new(NOTEPAD_PP, roaming.join("Notepad++")));
        candidates.push(Candidate::new(
            NOTEPAD_PP,
            roaming.join(r"Microsoft\Windows\Start Menu\Programs\Notepad++.lnk"),
        ));
        candidates.push(Candidate::new(
            NOTEPAD_PP,
            roaming.join(r"Microsoft\Windows\Start Menu\Programs\Notepad++"),
        ));
    }
    if let Some(program_data) = std::env::var_os("ProgramData").filter(|v| !v.is_empty()).map(PathBuf::from) {
        candidates.push(Candidate::new(
            NOTEPAD_PP,
            program_data.join(r"Microsoft\Windows\Start Menu\Programs\Notepad++.lnk"),
        ));
        candidates.push(Candidate::new(
            NOTEPAD_PP,
            program_data.join(r"Microsoft\Windows\Start Menu\Programs\Notepad++"),
        ));
    }
    for env_key in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(pf) = std::env::var_os(env_key).filter(|v| !v.is_empty()).map(PathBuf::from) {
            candidates.push(Candidate::new(NETTAI, pf.join("nettai")));
            candidates.push(Candidate::new(NOTEPAD_PP, pf.join("Notepad++")));
        }
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()).map(PathBuf::from) {
        candidates.push(Candidate::new(NETTAI, profile.join(r"Desktop\nettai.lnk")));
        candidates.push(Candidate::new(NOTEPAD_PP, profile.join(r"Desktop\Notepad++.lnk")));
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            candidates.push(Candidate::new(NETTAI, dir.join("nettai.exe")));
            candidates.push(Candidate::new(NOTEPAD_PP, dir.join("notepad++.exe")));
        }
    }
    candidates
}

#[cfg(target_os = "windows")]
fn detect_platform_extras(findings: &mut Vec<Finding>, _own_exe: Option<&Path>, own_pid: u32) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    const REGISTRY_KEYS: &[(&str, &str)] = &[
        (NETTAI, r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\nettai"),
        (NOTEPAD_PP, r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Notepad++"),
        (NOTEPAD_PP, r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Notepad++"),
        (NOTEPAD_PP, r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Notepad++"),
        (NOTEPAD_PP, r"HKLM\SOFTWARE\Notepad++"),
        (NOTEPAD_PP, r"HKLM\SOFTWARE\WOW6432Node\Notepad++"),
        (NOTEPAD_PP, r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\notepad++.exe"),
    ];

    for &(software, reg_key) in REGISTRY_KEYS {
        if std::process::Command::new("reg")
            .args(["query", reg_key])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .is_ok_and(|out| out.status.success())
        {
            findings.push(Finding::new(software, format!("registry: {reg_key}")));
        }
    }

    if let Ok(output) = std::process::Command::new("tasklist")
        .args(["/FO", "CSV", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        && output.status.success()
    {
        let text = String::from_utf8_lossy(&output.stdout);
        findings.extend(parse_windows_tasklist_csv(&text, own_pid));
    }
}

#[cfg(target_os = "macos")]
fn platform_candidates() -> Vec<Candidate> {
    let mut candidates = vec![
        Candidate::new(NETTAI, "/Applications/nettai.app"),
        Candidate::new(NOTEPAD_PP, "/Applications/Notepad++.app"),
    ];
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()).map(PathBuf::from) {
        candidates.push(Candidate::new(NETTAI, home.join("Applications/nettai.app")));
        candidates.push(Candidate::new(NETTAI, home.join("Library/Application Support/nettai")));
        candidates.push(Candidate::new(NOTEPAD_PP, home.join("Applications/Notepad++.app")));
        candidates.push(Candidate::new(NOTEPAD_PP, home.join("Library/Application Support/Notepad++")));
    }
    candidates
}

#[cfg(target_os = "macos")]
fn detect_platform_extras(findings: &mut Vec<Finding>, own_exe: Option<&Path>, own_pid: u32) {
    if let Ok(output) = std::process::Command::new("mdfind")
        .arg("kMDItemCFBundleIdentifier == 'net.n1gp.nettai'")
        .output()
        && output.status.success()
    {
        for line in String::from_utf8_lossy(&output.stdout).lines().map(str::trim).filter(|l| !l.is_empty()) {
            let bundle = std::fs::canonicalize(line).unwrap_or_else(|_| PathBuf::from(line));
            if let Some(own) = own_exe
                && own.starts_with(&bundle)
            {
                continue;
            }
            findings.push(Finding::new(NETTAI, format!("bundle: {line}")));
        }
    }

    for &(software, flags, proc_name) in &[
        (NETTAI, ["-x", "nettai"], "nettai"),
        (NOTEPAD_PP, ["-xi", "notepad++.exe"], "notepad++.exe"),
    ] {
        if let Ok(output) = std::process::Command::new("pgrep").args(flags).output()
            && output.status.success()
        {
            for line in String::from_utf8_lossy(&output.stdout).lines().map(str::trim) {
                if let Ok(pid) = line.parse::<u32>()
                    && pid != own_pid
                {
                    findings.push(Finding::new(software, format!("process: {proc_name} (pid {pid})")));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_environment_produces_no_findings() {
        let dir = tempfile::tempdir().unwrap();
        let candidates = [
            Candidate::new(NETTAI, dir.path().join("nettai")),
            Candidate::new(NOTEPAD_PP, dir.path().join("Notepad++")),
        ];
        assert!(detect_paths(&candidates, None).is_empty());
    }

    #[test]
    fn detects_and_deduplicates_both_nettai_and_notepad_pp() {
        let dir = tempfile::tempdir().unwrap();
        let nettai_dir = dir.path().join("nettai");
        let npp_dir = dir.path().join("Notepad++");
        std::fs::create_dir_all(&nettai_dir).unwrap();
        std::fs::create_dir_all(&npp_dir).unwrap();

        let found = detect_paths(
            &[
                Candidate::new(NETTAI, &nettai_dir),
                Candidate::new(NETTAI, nettai_dir.join(".")),
                Candidate::new(NOTEPAD_PP, &npp_dir),
            ],
            None,
        );
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].software, NETTAI);
        assert!(found[0].detail.ends_with("nettai"));
        assert_eq!(found[1].software, NOTEPAD_PP);
        assert!(found[1].detail.ends_with("Notepad++"));
        assert_eq!(software_names(&found), vec![NETTAI, NOTEPAD_PP]);
    }

    #[test]
    fn own_executable_is_excluded() {
        let dir = tempfile::tempdir().unwrap();
        let own = dir.path().join("saito");
        let npp = dir.path().join("Notepad++");
        std::fs::write(&own, b"self").unwrap();
        std::fs::create_dir_all(&npp).unwrap();
        let canon = std::fs::canonicalize(&own).unwrap();

        let found = detect_paths(
            &[Candidate::new(NETTAI, &own), Candidate::new(NOTEPAD_PP, &npp)],
            Some(&canon),
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].software, NOTEPAD_PP);
    }

    #[test]
    fn matches_linux_process_comm_names() {
        assert_eq!(match_linux_process_comm("nettai\n"), Some(NETTAI));
        assert_eq!(match_linux_process_comm("notepad++.exe\n"), Some(NOTEPAD_PP));
        assert_eq!(match_linux_process_comm("Notepad++.EXE"), Some(NOTEPAD_PP));
        assert_eq!(match_linux_process_comm("notepad-plus-plus"), Some(NOTEPAD_PP));
        assert_eq!(match_linux_process_comm("saito"), None);
    }

    #[test]
    fn parses_windows_tasklist_csv_and_excludes_own_pid() {
        let sample = concat!(
            "\"saito.exe\",\"100\",\"Console\",\"1\",\"10,000 K\"\r\n",
            "\"nettai.exe\",\"200\",\"Console\",\"1\",\"20,000 K\"\r\n",
            "\"Notepad++.exe\",\"300\",\"Console\",\"1\",\"30,000 K\"\r\n",
            "\"notepad++.exe\",\"400\",\"Console\",\"1\",\"30,000 K\"\r\n",
        );
        let findings = parse_windows_tasklist_csv(sample, 400);
        assert_eq!(findings.len(), 2);
        assert_eq!(findings[0], Finding::new(NETTAI, "process: nettai.exe (pid 200)"));
        assert_eq!(findings[1], Finding::new(NOTEPAD_PP, "process: Notepad++.exe (pid 300)"));
    }

    #[test]
    fn refusal_messages_adapt_to_detected_software() {
        let only_npp = vec![Finding::new(NOTEPAD_PP, r"C:\Program Files\Notepad++")];
        let (title, body) = refusal_message(AppKind::App, "zh-Hans", &only_npp);
        assert_eq!(title, "saito 拒绝启动");
        assert!(body.contains("Notepad++"));
        assert!(!body.contains("nettai"));
        assert!(body.contains(r"C:\Program Files\Notepad++"));

        let both = vec![
            Finding::new(NETTAI, "/opt/nettai"),
            Finding::new(NOTEPAD_PP, "/snap/bin/notepad-plus-plus"),
        ];
        let (_, body_zh) = refusal_message(AppKind::App, "zh-Hans", &both);
        let (title_ja, body_ja) = refusal_message(AppKind::App, "ja", &both);
        let (title_ko, body_ko) = refusal_message(AppKind::App, "ko", &both);
        let (title_inst_en, body_inst_en) = refusal_message(AppKind::Installer, "en", &both);

        assert!(body_zh.contains("nettai、Notepad++"));
        assert!(title_ja.contains("起動できません") && body_ja.contains("nettai、Notepad++"));
        assert!(title_ko.contains("실행할 수 없습니다") && body_ko.contains("nettai, Notepad++"));
        assert!(title_inst_en.contains("Saito Setup") && body_inst_en.contains("nettai, Notepad++"));
    }
}
