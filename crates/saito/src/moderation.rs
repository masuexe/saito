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

/// Result of an online player-name moderation request (`POST /api/check-name`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameCheckOutcome {
    Allowed(String),
    Blocked,
    RateLimited,
    Unavailable(String),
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

/// Verify a candidate player name against the signaling server's `/api/check-name` endpoint.
pub async fn check_name_online(server_base: &str, candidate: &str) -> NameCheckOutcome {
    check_text_online(server_base, candidate, "name").await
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
        Ok((200, bytes)) => match serde_json::from_slice::<CheckNameResponse>(&bytes) {
            Ok(resp) if resp.allowed => {
                let raw_kept = if resp.name.trim().is_empty() { trimmed } else { resp.name.trim() };
                let kept: String = raw_kept.chars().filter(|c| !is_invisible_or_control(*c)).take(max_len).collect();
                let kept = kept.trim();
                NameCheckOutcome::Allowed(if kept.is_empty() && kind == "name" {
                    DEFAULT_PLAYER_NAME.to_string()
                } else {
                    kept.to_string()
                })
            }
            Ok(resp) if resp.reason == "rate-limited" => NameCheckOutcome::RateLimited,
            Ok(resp) if resp.reason == "unavailable" => NameCheckOutcome::Unavailable("moderation service unavailable".into()),
            Ok(_) => NameCheckOutcome::Blocked,
            Err(e) => NameCheckOutcome::Unavailable(format!("invalid moderation response: {e}")),
        },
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
}
