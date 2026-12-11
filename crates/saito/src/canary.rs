//! Compile-time Canary channel identity (`SAITO_CANARY=1`, `SAITO_VERSION`, `SAITO_GIT_SHA`).
//!
//! Stable builds leave these environment variables unset and behave identically to standard releases.
//! Canary builds are isolated from Stable in installation identity, data folder, update feed prefix,
//! and netplay lobby compatibility line while automatically importing read-only ROMs and builds.

/// Whether this binary was built for the Canary channel (`SAITO_CANARY=1` or `true`).
pub const IS_CANARY: bool = match option_env!("SAITO_CANARY") {
    Some(v) => matches!(v.as_bytes(), b"1" | b"true" | b"TRUE" | b"True"),
    None => false,
};

/// Effective semantic version of this build (`SAITO_VERSION` when non-empty, else `CARGO_PKG_VERSION`).
pub const VERSION: &str = match option_env!("SAITO_VERSION") {
    Some(v) if !v.is_empty() => v,
    _ => env!("CARGO_PKG_VERSION"),
};

/// Short Git commit SHA embedded at build time for Canary builds, if provided.
pub const GIT_SHA: Option<&str> = match option_env!("SAITO_GIT_SHA") {
    Some(v) if !v.is_empty() => Some(v),
    _ => None,
};

/// Desktop data folder name under `%APPDATA%` / `$XDG_DATA_HOME` / `Application Support`.
pub const DESKTOP_DATA_DIR_NAME: &str = if IS_CANARY { "saito-canary" } else { "saito" };

/// Stable desktop data folder name (used by Canary to locate and import ROMs/builds on first run).
pub const STABLE_DATA_DIR_NAME: &str = "saito";

/// R2 mirror prefix (`latest` for Stable, `canary` for Canary).
pub const MIRROR_CHANNEL: &str = if IS_CANARY { "canary" } else { "latest" };

/// Rolling GitHub release tag used by Canary fallback (Stable uses GitHub's `/releases/latest`).
pub const RELEASE_TAG: Option<&str> = if IS_CANARY { Some("canary") } else { None };

/// Human-readable version label shown in the UI (Settings / About / Canary badge).
pub fn display_version() -> String {
    format_display_version(IS_CANARY, VERSION, GIT_SHA)
}

pub(crate) fn format_display_version(is_canary: bool, version: &str, git_sha: Option<&str>) -> String {
    if !is_canary {
        return format!("v{version}");
    }
    match git_sha.filter(|s| !s.trim().is_empty()) {
        Some(sha) => format!("Canary v{version} ({})", sha.trim()),
        None => format!("Canary v{version}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_stable_and_canary_versions() {
        assert_eq!(format_display_version(false, "0.19.0", None), "v0.19.0");
        assert_eq!(format_display_version(false, "0.19.0", Some("902886e")), "v0.19.0");
        assert_eq!(format_display_version(true, "0.19.0-canary.42", Some("902886e")), "Canary v0.19.0-canary.42 (902886e)");
        assert_eq!(format_display_version(true, "0.19.0-canary.42", None), "Canary v0.19.0-canary.42");
    }
}
