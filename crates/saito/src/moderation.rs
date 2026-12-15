//! Player-name moderation (strict online check + local custom-word pre-filter).
//!
//! - Default player name is [`DEFAULT_PLAYER_NAME`] (`"Player"`), avoiding OS username leaks.
//! - Local custom blocklist catches community-specific blocked words and obfuscated variants
//!   offline and on incoming P2P names with zero latency.
//! - Online check (`POST <signaling-http-base>/api/check-name`) enforces server-side rules
//!   (hot-reloaded custom blocklist + LRU cache + Tencent Cloud TMS).

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// Default player name for fresh installs and fallback when a name is rejected.
pub const DEFAULT_PLAYER_NAME: &str = "Player";

const XOR_MASK: u8 = 0x5A;
const MAX_CHECK_RESPONSE_BYTES: u64 = 4096;

/// Obfuscated built-in custom words (decoded once into memory; no plaintext literals in binary).
const OBFUSCATED_CUSTOM_WORDS: &[&[u8]] = &[
    &[0x2d, 0x3f, 0x3f, 0x34, 0x33, 0x3f],             // "weenie"
    &[0x34, 0x3f, 0x2e, 0x2e, 0x3b, 0x33],             // "nettai"
    &[0x38, 0x33, 0x3d, 0x3c, 0x3b, 0x28, 0x2e, 0x29], // "bigfarts"
];

fn custom_words() -> &'static [String] {
    static WORDS: OnceLock<Vec<String>> = OnceLock::new();
    WORDS.get_or_init(|| {
        OBFUSCATED_CUSTOM_WORDS
            .iter()
            .filter_map(|bytes| {
                let decoded: Vec<u8> = bytes.iter().map(|b| b ^ XOR_MASK).collect();
                String::from_utf8(decoded).ok()
            })
            .collect()
    })
}

/// True for invisible formatting characters (zero-width spaces, BiDi overrides, BOM) or control chars.
pub fn is_invisible_or_control(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{206F}'
                | '\u{FEFF}'
        )
}

/// Fold fullwidth ASCII characters (`！`..`～`, ideographic space) to standard ASCII.
fn fold_fullwidth(c: char) -> char {
    match c {
        '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
        '\u{3000}' => ' ',
        _ => c,
    }
}

/// Normalize text into a compact lowercase form for obfuscation-resistant substring checks.
pub fn normalize_compact(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if is_invisible_or_control(ch) {
            continue;
        }
        let folded = fold_fullwidth(ch);
        for lower in folded.to_lowercase() {
            match lower {
                '@' => out.push('a'),
                '$' => out.push('s'),
                '0' => out.push('o'),
                '1' => out.push('i'),
                '3' => out.push('e'),
                '4' => out.push('a'),
                '5' => out.push('s'),
                '7' => out.push('t'),
                c if c.is_alphanumeric() => out.push(c),
                _ => {}
            }
        }
    }
    out
}

/// True if `name` is empty or the always-safe default `"Player"` (case-insensitive).
pub fn is_safe_default(name: &str) -> bool {
    let trimmed = name.trim();
    trimmed.is_empty() || trimmed.eq_ignore_ascii_case(DEFAULT_PLAYER_NAME)
}

/// True if `name` hits the local custom blocklist (including fullwidth/symbol/leet variants).
pub fn is_locally_blocked(name: &str) -> bool {
    let compact = normalize_compact(name);
    if compact.is_empty() || compact == "player" {
        return false;
    }
    custom_words().iter().any(|w| compact.contains(w.as_str()))
}

/// Sanitize a name loaded from disk (`settings.toml`): strip invisible chars, fall back to `"Player"`
/// if empty or locally blocked.
pub fn sanitize_loaded_name(raw: &str) -> String {
    let cleaned = crate::settings::clean_name(raw);
    let trimmed = cleaned.trim();
    if trimmed.is_empty() || is_locally_blocked(trimmed) {
        DEFAULT_PLAYER_NAME.to_string()
    } else {
        trimmed.to_string()
    }
}

/// Result of an online player-name moderation / uniqueness request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameCheckOutcome {
    /// Approved and confirmed registered in the server's unique player ID registry.
    Allowed(String),
    /// Approved by content moderation only (server does not run a name registry, or different/insecure origin).
    AllowedUnregistered(String),
    Blocked,
    Taken,
    RateLimited,
    Unavailable(String),
}

/// Result of a recovery-code operation (`restore` or `rotate`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecoveryActionOutcome {
    /// Operation succeeded; carries the server-side display name bound to the code.
    Ok(String),
    /// Code did not match the expected `SAITO-XXXX-XXXX-XXXX-XXXX` format.
    InvalidCode,
    /// No active player ID is bound to this recovery code (unknown or expired after 90 days).
    NotFound,
    /// Newly generated code collided on rotation (retry with a fresh code).
    Conflict,
    /// Server rate-limited the request.
    RateLimited,
    /// Network or server error.
    Unavailable(String),
}

/// Unambiguous 32-char Base32 alphabet (excludes `0`, `1`, `I`, `O`).
const RECOVERY_ALPHABET: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
const RECOVERY_BODY_LEN: usize = 16;

fn fill_random_bytes(buf: &mut [u8]) -> Result<(), String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        getrandom::fill(buf).map_err(|e| format!("randomness unavailable: {e}"))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let window = web_sys::window().ok_or_else(|| "window unavailable".to_string())?;
        let crypto = window.crypto().map_err(|_| "Web Crypto unavailable".to_string())?;
        crypto.get_random_values_with_u8_array(buf).map_err(|_| "getRandomValues failed".to_string())?;
        Ok(())
    }
}

/// Generate a fresh 2FA-style recovery code (`SAITO-XXXX-XXXX-XXXX-XXXX`, 80 bits of entropy).
/// Fails closed if OS/browser cryptographic randomness is unavailable.
pub fn generate_recovery_code() -> Result<String, String> {
    let mut raw = [0u8; RECOVERY_BODY_LEN];
    fill_random_bytes(&mut raw)?;
    let mut body = String::with_capacity(RECOVERY_BODY_LEN);
    for b in raw {
        body.push(RECOVERY_ALPHABET[(b & 0x1F) as usize] as char);
    }
    Ok(format!("SAITO-{}-{}-{}-{}", &body[0..4], &body[4..8], &body[8..12], &body[12..16]))
}

/// Normalize a signaling server HTTP base into a trusted registry origin (`https://host[:port]`,
/// or `http://` only for loopback hosts `127.0.0.1` / `localhost` / `[::1]`).
/// Returns `None` for plaintext HTTP to remote hosts so recovery credentials are never sent unencrypted.
pub fn registry_origin(server_base: &str) -> Option<String> {
    let trimmed = server_base.trim().trim_end_matches('/');
    let (scheme, rest) = trimmed.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let authority = rest.split('/').next()?.trim();
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let host = if let Some(bracketed) = authority.strip_prefix('[') {
        bracketed.split(']').next()?
    } else {
        authority.split(':').next()?
    };
    let host_lower = host.to_ascii_lowercase();
    let allowed = match scheme.as_str() {
        "https" => !host_lower.is_empty(),
        "http" => host_lower == "127.0.0.1" || host_lower == "localhost" || host_lower == "::1",
        _ => false,
    };
    if !allowed {
        return None;
    }
    Some(format!("{scheme}://{}", authority.to_ascii_lowercase()))
}

/// Validate and canonicalize a recovery code into `SAITO-XXXX-XXXX-XXXX-XXXX`.
/// Accepts optional `SAITO-` prefix, case-insensitive ASCII letters, and arbitrary whitespace/hyphens.
pub fn canonicalize_recovery_code(raw: &str) -> Option<String> {
    let compact: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let body = if compact.len() == RECOVERY_BODY_LEN + 5 && compact.starts_with("SAITO") {
        &compact[5..]
    } else {
        compact.as_str()
    };
    if body.len() != RECOVERY_BODY_LEN || !body.bytes().all(|b| RECOVERY_ALPHABET.contains(&b)) {
        return None;
    }
    Some(format!("SAITO-{}-{}-{}-{}", &body[0..4], &body[4..8], &body[8..12], &body[12..16]))
}

/// Sanitize a recovery code loaded from `settings.toml` (canonicalize if valid, else empty).
pub fn sanitize_loaded_recovery_code(raw: &str) -> String {
    canonicalize_recovery_code(raw).unwrap_or_default()
}

/// Return a stream-safe masked placeholder for a recovery code so live streams/screenshots don't leak it.
pub fn mask_recovery_code(code: &str) -> String {
    if canonicalize_recovery_code(code).is_some() {
        "SAITO-••••-••••-••••-••••".to_string()
    } else {
        String::new()
    }
}

/// Result of polling an in-flight [`PendingRename`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenamePoll<E> {
    /// Still waiting for the server response, or no rename check is active.
    Waiting,
    /// Server approved the rename; apply `final_name` and then perform `exit` if one was deferred.
    Approved { final_name: String, exit: Option<E> },
    /// Server rejected the candidate as disallowed; stay on the screen and report `NameNotAllowed`.
    Blocked,
    /// Server was rate-limited or unreachable; stay on the screen and report `ServerUnreachable`.
    Unavailable,
}

/// Tracks an in-flight online moderation check for a build or ruleset rename together with any
/// exit/close action the user triggered before the check completed.
pub struct PendingRename<E> {
    candidate: String,
    slot: std::rc::Rc<std::cell::RefCell<Option<NameCheckOutcome>>>,
    deferred_exit: Option<E>,
}

impl<E> PendingRename<E> {
    /// Create a new pending rename check for `candidate`, returning `(state, background_slot)`.
    pub fn start(candidate: String) -> (Self, std::rc::Rc<std::cell::RefCell<Option<NameCheckOutcome>>>) {
        let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
        let slot_bg = slot.clone();
        (Self { candidate, slot, deferred_exit: None }, slot_bg)
    }

    /// Candidate name currently being checked, kept visible in the header while waiting.
    pub fn candidate(&self) -> &str {
        &self.candidate
    }

    /// Record an exit/close intent to execute once this rename check succeeds.
    pub fn defer_exit(&mut self, exit: E) {
        self.deferred_exit = Some(exit);
    }

    /// Poll the slot; consumes `pending` as soon as a server outcome has arrived.
    pub fn poll(pending: &mut Option<Self>) -> RenamePoll<E> {
        let arrived = pending.as_ref().and_then(|p| p.slot.borrow_mut().take());
        let Some(outcome) = arrived else {
            return RenamePoll::Waiting;
        };
        let state = pending.take().expect("checked above");
        match outcome {
            NameCheckOutcome::Allowed(clean) | NameCheckOutcome::AllowedUnregistered(clean) => {
                let final_name = if clean.is_empty() { state.candidate } else { clean };
                RenamePoll::Approved { final_name, exit: state.deferred_exit }
            }
            NameCheckOutcome::Blocked | NameCheckOutcome::Taken => RenamePoll::Blocked,
            NameCheckOutcome::RateLimited | NameCheckOutcome::Unavailable(_) => RenamePoll::Unavailable,
        }
    }
}

#[derive(Serialize)]
struct CheckNameRequest<'a> {
    name: &'a str,
    kind: &'a str,
}

#[derive(Deserialize)]
struct CheckNameResponse {
    allowed: bool,
    #[serde(default)]
    name: String,
    #[serde(default)]
    reason: String,
}

#[derive(Serialize)]
struct NameRegistryRequest<'a> {
    name: &'a str,
    token: &'a str,
}

#[derive(Serialize)]
struct TokenOnlyRequest<'a> {
    token: &'a str,
}

#[derive(Serialize)]
struct ReleaseNameRequest<'a> {
    token: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    name: &'a str,
}

#[derive(Serialize)]
struct RotateTokenRequest<'a> {
    #[serde(rename = "oldToken")]
    old_token: &'a str,
    #[serde(rename = "newToken")]
    new_token: &'a str,
}

#[derive(Deserialize)]
struct NameRegistryResponse {
    #[serde(default)]
    ok: bool,
    #[serde(default)]
    name: String,
    #[serde(default)]
    reason: String,
    #[serde(default)]
    released: bool,
}

fn parse_name_check_bytes(bytes: &[u8], fallback_trimmed: &str, kind: &str, max_len: usize) -> NameCheckOutcome {
    match serde_json::from_slice::<CheckNameResponse>(bytes) {
        Ok(resp) if resp.allowed => {
            let raw_kept = if resp.name.trim().is_empty() { fallback_trimmed } else { resp.name.trim() };
            let kept: String = raw_kept.chars().filter(|c| !is_invisible_or_control(*c)).take(max_len).collect();
            let kept = kept.trim();
            NameCheckOutcome::Allowed(if kept.is_empty() && kind == "name" {
                DEFAULT_PLAYER_NAME.to_string()
            } else {
                kept.to_string()
            })
        }
        Ok(resp) if resp.reason == "taken" => NameCheckOutcome::Taken,
        Ok(resp) if resp.reason == "rate-limited" => NameCheckOutcome::RateLimited,
        Ok(resp) if resp.reason == "unavailable" => NameCheckOutcome::Unavailable("moderation service unavailable".into()),
        Ok(_) => NameCheckOutcome::Blocked,
        Err(e) => NameCheckOutcome::Unavailable(format!("invalid moderation response: {e}")),
    }
}

/// Verify a candidate player name against the signaling server's `/api/check-name` endpoint.
pub async fn check_name_online(server_base: &str, candidate: &str) -> NameCheckOutcome {
    check_text_online(server_base, candidate, "name").await
}

/// Claim or rename the local player's globally unique ID via `/api/name/claim`.
/// Falls back to `/api/check-name` only if an older/custom server returns HTTP 404.
pub async fn claim_name_online(server_base: &str, candidate: &str, token: &str) -> NameCheckOutcome {
    claim_or_verify_name_online(server_base, candidate, token, "claim").await
}

/// Verify ownership (or auto-claim for upgrading players) of the local player's ID before online play via `/api/name/verify`.
/// Falls back to `/api/check-name` only if an older/custom server returns HTTP 404.
pub async fn verify_name_online(server_base: &str, candidate: &str, token: &str) -> NameCheckOutcome {
    claim_or_verify_name_online(server_base, candidate, token, "verify").await
}

async fn claim_or_verify_name_online(server_base: &str, candidate: &str, token: &str, endpoint: &str) -> NameCheckOutcome {
    let max_len = crate::settings::NAME_LENGTH;
    let cleaned: String = candidate.chars().filter(|c| !is_invisible_or_control(*c)).take(max_len).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(DEFAULT_PLAYER_NAME) {
        return NameCheckOutcome::AllowedUnregistered(DEFAULT_PLAYER_NAME.to_string());
    }
    if is_locally_blocked(trimmed) {
        return NameCheckOutcome::Blocked;
    }
    let Some(canonical_token) = canonicalize_recovery_code(token) else {
        return NameCheckOutcome::Unavailable("invalid local recovery code".into());
    };
    if registry_origin(server_base).is_none() {
        return match check_name_online(server_base, trimmed).await {
            NameCheckOutcome::Allowed(name) => NameCheckOutcome::AllowedUnregistered(name),
            other => other,
        };
    }

    let url = format!("{}/api/name/{endpoint}", server_base.trim_end_matches('/'));
    let body = match serde_json::to_vec(&NameRegistryRequest { name: trimmed, token: &canonical_token }) {
        Ok(b) => b,
        Err(e) => return NameCheckOutcome::Unavailable(e.to_string()),
    };

    match crate::http::post_json_status(&url, body, MAX_CHECK_RESPONSE_BYTES).await {
        Ok((200, bytes)) => parse_name_check_bytes(&bytes, trimmed, "name", max_len),
        Ok((404 | 501, _)) => match check_name_online(server_base, trimmed).await {
            NameCheckOutcome::Allowed(name) => NameCheckOutcome::AllowedUnregistered(name),
            other => other,
        },
        Ok((429, _)) => NameCheckOutcome::RateLimited,
        Ok((status, _)) => NameCheckOutcome::Unavailable(format!("name registry returned HTTP {status}")),
        Err(e) => NameCheckOutcome::Unavailable(e),
    }
}

/// Release the local player's currently claimed unique ID (only if it still matches `expected_name`).
pub async fn release_name_online(server_base: &str, token: &str, expected_name: &str) -> Result<bool, String> {
    let Some(canonical_token) = canonicalize_recovery_code(token) else {
        return Ok(false);
    };
    if registry_origin(server_base).is_none() {
        return Err("insecure registry transport".into());
    }
    let url = format!("{}/api/name/release", server_base.trim_end_matches('/'));
    let body = serde_json::to_vec(&ReleaseNameRequest { token: &canonical_token, name: expected_name.trim() })
        .map_err(|e| e.to_string())?;
    match crate::http::post_json_status(&url, body, MAX_CHECK_RESPONSE_BYTES).await {
        Ok((200, bytes)) => {
            let resp = serde_json::from_slice::<NameRegistryResponse>(&bytes).map_err(|e| e.to_string())?;
            Ok(resp.released)
        }
        Ok((404 | 501, _)) => Ok(false),
        Ok((status, _)) => Err(format!("name release returned HTTP {status}")),
        Err(e) => Err(e),
    }
}

/// Look up and restore the player ID bound to a 2FA-style recovery code via `/api/name/restore`.
pub async fn restore_name_online(server_base: &str, raw_code: &str) -> RecoveryActionOutcome {
    let Some(canonical_token) = canonicalize_recovery_code(raw_code) else {
        return RecoveryActionOutcome::InvalidCode;
    };
    if registry_origin(server_base).is_none() {
        return RecoveryActionOutcome::Unavailable("recovery code requires HTTPS".into());
    }
    let url = format!("{}/api/name/restore", server_base.trim_end_matches('/'));
    let body = match serde_json::to_vec(&TokenOnlyRequest { token: &canonical_token }) {
        Ok(b) => b,
        Err(e) => return RecoveryActionOutcome::Unavailable(e.to_string()),
    };
    match crate::http::post_json_status(&url, body, MAX_CHECK_RESPONSE_BYTES).await {
        Ok((200, bytes)) => match serde_json::from_slice::<NameRegistryResponse>(&bytes) {
            Ok(resp) if resp.ok && !resp.name.trim().is_empty() => {
                let kept = crate::settings::clean_name(&resp.name);
                if kept.trim().is_empty() {
                    RecoveryActionOutcome::NotFound
                } else {
                    RecoveryActionOutcome::Ok(kept.trim().to_string())
                }
            }
            Ok(resp) if resp.reason == "not-found" => RecoveryActionOutcome::NotFound,
            Ok(resp) if resp.reason == "invalid-token" => RecoveryActionOutcome::InvalidCode,
            Ok(resp) if resp.reason == "rate-limited" => RecoveryActionOutcome::RateLimited,
            Ok(resp) => RecoveryActionOutcome::Unavailable(if resp.reason.is_empty() { "restore failed".into() } else { resp.reason }),
            Err(e) => RecoveryActionOutcome::Unavailable(format!("invalid restore response: {e}")),
        },
        Ok((400, _)) => RecoveryActionOutcome::InvalidCode,
        Ok((429, _)) => RecoveryActionOutcome::RateLimited,
        Ok((status, _)) => RecoveryActionOutcome::Unavailable(format!("name restore returned HTTP {status}")),
        Err(e) => RecoveryActionOutcome::Unavailable(e),
    }
}

/// Rotate the local player's recovery code on the server so a leaked old code is invalidated immediately.
/// Reconciles ambiguous network failures or `not-found` by checking whether `new_code` was already committed.
pub async fn rotate_recovery_code_online(server_base: &str, old_code: &str, new_code: &str) -> RecoveryActionOutcome {
    let (Some(old_token), Some(new_token)) = (canonicalize_recovery_code(old_code), canonicalize_recovery_code(new_code)) else {
        return RecoveryActionOutcome::InvalidCode;
    };
    if registry_origin(server_base).is_none() {
        return RecoveryActionOutcome::Unavailable("recovery code requires HTTPS".into());
    }
    let url = format!("{}/api/name/rotate", server_base.trim_end_matches('/'));
    let body = match serde_json::to_vec(&RotateTokenRequest { old_token: &old_token, new_token: &new_token }) {
        Ok(b) => b,
        Err(e) => return RecoveryActionOutcome::Unavailable(e.to_string()),
    };
    let outcome = match crate::http::post_json_status(&url, body, MAX_CHECK_RESPONSE_BYTES).await {
        Ok((200, bytes)) => match serde_json::from_slice::<NameRegistryResponse>(&bytes) {
            Ok(resp) if resp.ok => RecoveryActionOutcome::Ok(resp.name.trim().to_string()),
            Ok(resp) if resp.reason == "not-found" => RecoveryActionOutcome::NotFound,
            Ok(resp) if resp.reason == "invalid-token" => RecoveryActionOutcome::InvalidCode,
            Ok(resp) if resp.reason == "rate-limited" => RecoveryActionOutcome::RateLimited,
            Ok(resp) => RecoveryActionOutcome::Unavailable(if resp.reason.is_empty() { "rotate failed".into() } else { resp.reason }),
            Err(e) => RecoveryActionOutcome::Unavailable(format!("invalid rotate response: {e}")),
        },
        Ok((400, _)) => RecoveryActionOutcome::InvalidCode,
        Ok((409, _)) => RecoveryActionOutcome::Conflict,
        Ok((429, _)) => RecoveryActionOutcome::RateLimited,
        Ok((status, _)) => RecoveryActionOutcome::Unavailable(format!("code rotation returned HTTP {status}")),
        Err(e) => RecoveryActionOutcome::Unavailable(e),
    };
    if matches!(outcome, RecoveryActionOutcome::NotFound | RecoveryActionOutcome::Unavailable(_))
        && let RecoveryActionOutcome::Ok(name) = restore_name_online(server_base, &new_token).await
    {
        return RecoveryActionOutcome::Ok(name);
    }
    outcome
}

/// Verify a candidate player, build, or ruleset name (`kind`: `"name"`, `"build"`, or `"ruleset"`)
/// against the signaling server's `/api/check-name` endpoint.
pub async fn check_text_online(server_base: &str, candidate: &str, kind: &str) -> NameCheckOutcome {
    let max_len = if kind == "name" { crate::settings::NAME_LENGTH } else { crate::builds::store::NAME_LENGTH };
    let cleaned: String = candidate.chars().filter(|c| !is_invisible_or_control(*c)).take(max_len).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return NameCheckOutcome::Allowed(if kind == "name" { DEFAULT_PLAYER_NAME.to_string() } else { String::new() });
    }
    if kind == "name" && trimmed.eq_ignore_ascii_case(DEFAULT_PLAYER_NAME) {
        return NameCheckOutcome::Allowed(DEFAULT_PLAYER_NAME.to_string());
    }
    if is_locally_blocked(trimmed) {
        return NameCheckOutcome::Blocked;
    }

    let url = format!("{}/api/check-name", server_base.trim_end_matches('/'));
    let body = match serde_json::to_vec(&CheckNameRequest { name: trimmed, kind }) {
        Ok(b) => b,
        Err(e) => return NameCheckOutcome::Unavailable(e.to_string()),
    };

    match crate::http::post_json_status(&url, body, MAX_CHECK_RESPONSE_BYTES).await {
        Ok((200, bytes)) => parse_name_check_bytes(&bytes, trimmed, kind, max_len),
        Ok((429, _)) => NameCheckOutcome::RateLimited,
        Ok((status, _)) => NameCheckOutcome::Unavailable(format!("moderation server returned HTTP {status}")),
        Err(e) => NameCheckOutcome::Unavailable(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_blocklist_catches_direct_and_obfuscated_variants() {
        assert!(is_locally_blocked("weenie"));
        assert!(is_locally_blocked("W.e.e.n.i.e"));
        assert!(is_locally_blocked("W33N1E"));
        assert!(is_locally_blocked("nettai"));
        assert!(is_locally_blocked("n_e_t_t_a_i"));
        assert!(is_locally_blocked("ＮＥＴＴＡＩ"));
        assert!(is_locally_blocked("n\u{200B}e\u{200B}t\u{200B}t\u{200B}a\u{200B}i"));
        assert!(is_locally_blocked("bigfarts"));
        assert!(is_locally_blocked("Big_F4rts!!"));
        assert!(is_locally_blocked("xX_nettai_Xx"));
    }

    #[test]
    fn normal_names_and_default_are_allowed_locally() {
        assert!(!is_locally_blocked("Player"));
        assert!(!is_locally_blocked("Bass"));
        assert!(!is_locally_blocked("MegaMan"));
        assert!(!is_locally_blocked("Lan"));
        assert!(!is_locally_blocked("光热斗"));
        assert!(is_safe_default(""));
        assert!(is_safe_default("  player  "));
        assert!(!is_safe_default("Lan"));
    }

    #[test]
    fn loaded_name_falls_back_to_player_when_empty_or_blocked() {
        assert_eq!(sanitize_loaded_name(""), "Player");
        assert_eq!(sanitize_loaded_name("   "), "Player");
        assert_eq!(sanitize_loaded_name("nettai"), "Player");
        assert_eq!(sanitize_loaded_name("W.e.e.n.i.e"), "Player");
        assert_eq!(sanitize_loaded_name("Lan\u{200B}"), "Lan");
    }

    #[test]
    fn recovery_code_generation_canonicalization_and_masking() {
        let a = generate_recovery_code().unwrap();
        let b = generate_recovery_code().unwrap();
        assert_ne!(a, b);
        assert!(a.starts_with("SAITO-"));
        assert_eq!(a.len(), 25);
        assert_eq!(canonicalize_recovery_code(&a), Some(a.clone()));
        assert_eq!(canonicalize_recovery_code(&a.to_lowercase().replace('-', " ")), Some(a.clone()));
        assert_eq!(canonicalize_recovery_code(&a[6..].replace('-', "")), Some(a.clone()));
        assert_eq!(canonicalize_recovery_code("SAITO-0000-1111-IIII-OOOO"), None);
        assert_eq!(canonicalize_recovery_code("too-short"), None);
        assert_eq!(mask_recovery_code(&a), "SAITO-••••-••••-••••-••••");
        assert_eq!(mask_recovery_code(""), "");
        assert_eq!(sanitize_loaded_recovery_code("bad"), "");

        assert_eq!(registry_origin("https://Signal.Example.com/"), Some("https://signal.example.com".into()));
        assert_eq!(registry_origin("http://127.0.0.1:8787"), Some("http://127.0.0.1:8787".into()));
        assert_eq!(registry_origin("http://localhost:8787"), Some("http://localhost:8787".into()));
        assert_eq!(registry_origin("http://evil.example.com"), None);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn name_registry_http_roundtrip_and_404_fallback() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            for _ in 0..6 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let (status, body) = if first_line.contains("/api/name/claim") {
                    if req.contains("\"Taken\"") {
                        ("200 OK", r#"{"ok":false,"allowed":false,"reason":"taken"}"#)
                    } else {
                        ("200 OK", r#"{"ok":true,"allowed":true,"name":"OrigamiK"}"#)
                    }
                } else if first_line.contains("/api/name/restore") {
                    ("200 OK", r#"{"ok":true,"name":"OrigamiK"}"#)
                } else if first_line.contains("/api/name/rotate") {
                    ("200 OK", r#"{"ok":true,"name":"OrigamiK"}"#)
                } else if first_line.contains("/api/name/verify") {
                    ("501 Not Implemented", r#"{"ok":false,"allowed":false,"reason":"unsupported"}"#)
                } else if first_line.contains("/api/check-name") {
                    ("200 OK", r#"{"allowed":true,"name":"LegacyOk"}"#)
                } else {
                    ("404 Not Found", "{}")
                };
                let resp = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        let base = format!("http://{addr}");
        let code_a = generate_recovery_code().unwrap();
        let code_b = generate_recovery_code().unwrap();
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        rt.block_on(async {
            assert_eq!(claim_name_online(&base, "OrigamiK", &code_a).await, NameCheckOutcome::Allowed("OrigamiK".into()));
            assert_eq!(claim_name_online(&base, "Taken", &code_b).await, NameCheckOutcome::Taken);
            assert_eq!(restore_name_online(&base, &code_a).await, RecoveryActionOutcome::Ok("OrigamiK".into()));
            assert_eq!(rotate_recovery_code_online(&base, &code_a, &code_b).await, RecoveryActionOutcome::Ok("OrigamiK".into()));
            // 501 on /api/name/verify falls back to /api/check-name and reports AllowedUnregistered.
            assert_eq!(verify_name_online(&base, "LegacyOk", &code_b).await, NameCheckOutcome::AllowedUnregistered("LegacyOk".into()));
        });
        server.join().unwrap();
    }

    #[test]
    fn pending_rename_defers_exit_until_approved_and_cancels_on_rejection() {
        // Immediate Back while rename is in flight waits, then approves with deferred exit.
        let (pending, slot) = PendingRename::<&str>::start("GrassSeed-EXE6".into());
        let mut active = Some(pending);
        assert_eq!(active.as_ref().unwrap().candidate(), "GrassSeed-EXE6");
        active.as_mut().unwrap().defer_exit("practice");
        active.as_mut().unwrap().defer_exit("back");
        assert_eq!(PendingRename::poll(&mut active), RenamePoll::Waiting);
        assert!(active.is_some());

        *slot.borrow_mut() = Some(NameCheckOutcome::Allowed(String::new()));
        assert_eq!(
            PendingRename::poll(&mut active),
            RenamePoll::Approved { final_name: "GrassSeed-EXE6".into(), exit: Some("back") }
        );
        assert!(active.is_none());

        // Server-normalized allowed name takes precedence over candidate.
        let (pending, slot) = PendingRename::<&str>::start("  GrassSeed  ".into());
        let mut active = Some(pending);
        *slot.borrow_mut() = Some(NameCheckOutcome::Allowed("GrassSeed".into()));
        assert_eq!(
            PendingRename::poll(&mut active),
            RenamePoll::Approved { final_name: "GrassSeed".into(), exit: None }
        );

        // Blocked or unavailable cancels any deferred exit so the user stays on the editor.
        let (mut pending, slot) = PendingRename::<&str>::start("bad".into());
        pending.defer_exit("back");
        let mut active = Some(pending);
        *slot.borrow_mut() = Some(NameCheckOutcome::Blocked);
        assert_eq!(PendingRename::poll(&mut active), RenamePoll::Blocked);
        assert!(active.is_none());

        let (mut pending, slot) = PendingRename::<&str>::start("offline".into());
        pending.defer_exit("back");
        let mut active = Some(pending);
        *slot.borrow_mut() = Some(NameCheckOutcome::Unavailable("timeout".into()));
        assert_eq!(PendingRename::poll(&mut active), RenamePoll::Unavailable);
        assert!(active.is_none());
    }
}
