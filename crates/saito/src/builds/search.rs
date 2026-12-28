//! Shared cross-language fuzzy library search for the build editor and
//! rulesets: regardless of the active UI language, players can search by
//! Chinese (including pinyin full/initials/mixed/polyphonic/`v`↔`ü`), Japanese
//! (hiragana/katakana & Hepburn/Kunrei romaji), English & internal keys
//! (including GBA 8-character abbreviation folding like `AntiSword` ↔
//! `AntiSwrd` and `PanelGrab` ↔ `PanlGrab` ↔ `PnlGrab`), Korean, non-contiguous
//! CJK/kana subsequences, or descriptions / card effects in any language.
//!
//! Results are ranked by [`Tier`] while preserving the user's chosen sort order
//! within each tier via stable sorting.

use crate::games::{Names, one_line};
use pinyin::ToPinyinMulti;
use saito_battle::content::strings::Strings;
use saito_content_api::{ChipHandle, EntryHandle, FormHandle, NaviHandle, Registry};
use std::sync::Arc;

/// Maximum characters accepted by a library search box (wide enough for full
/// Chinese pinyin and English names).
pub const MAX_QUERY_LEN: usize = 48;

/// Sanitize a build-search query string (strip control characters and cap length).
pub(crate) fn clean_search_query(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(MAX_QUERY_LEN)
        .collect()
}

/// Filter `(name, status, ruleset, subpath)` build rows by `raw` query.
/// Preserves original list order within each match-quality tier.
pub(crate) fn filter_build_rows<'a>(
    rows: impl ExactSizeIterator<Item = (&'a str, &'a str, &'a str, &'a str)>,
    raw: &str,
    fuzzy_multilang: bool,
) -> Vec<usize> {
    let query = Query::with_options(
        raw,
        SearchOptions { match_description: false, fuzzy_multilang },
    );
    if query.is_empty() {
        return (0..rows.len()).collect();
    }
    let mut ranked: Vec<(Tier, usize)> = rows
        .enumerate()
        .filter_map(|(idx, (name, status, ruleset, subpath))| {
            let secondary = [status, ruleset, subpath];
            let tier = query.match_item(name, &secondary, None, &[]).or_else(|| {
                (!fuzzy_multilang
                    && secondary
                        .iter()
                        .any(|&s| !s.is_empty() && query.match_item(s, &[], None, &[]).is_some()))
                .then_some(Tier::OtherLanguage)
            })?;
            Some((tier, idx))
        })
        .collect();
    ranked.sort_by_key(|&(tier, _)| tier);
    ranked.into_iter().map(|(_, idx)| idx).collect()
}

/// User-configurable search matching options (`S-197`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchOptions {
    /// Whether to match against descriptions and card effect lines (Tiers 3 & 4).
    /// Defaults to `false` so name searches do not mix in unrelated items whose
    /// descriptions happen to contain the keyword.
    pub match_description: bool,
    /// Whether to enable fuzzy & cross-language matching (pinyin, romaji, English
    /// GBA abbreviations, CJK/kana subsequences, and other locales' names/keys).
    /// When `false`, only direct normalized substrings of the active UI language
    /// are matched.
    pub fuzzy_multilang: bool,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self { match_description: false, fuzzy_multilang: true }
    }
}

/// Match quality tier: lower values sort earlier while preserving the chosen
/// library sort order inside each tier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    /// Direct normalized substring match on the active UI language's displayed
    /// name (case-, fullwidth-, kana-, and separator-insensitive).
    DisplayName = 0,
    /// Phonetic (pinyin / romaji), English GBA-abbreviation, or CJK/kana
    /// subsequence match on the active UI language's displayed name.
    DisplayFuzzy = 1,
    /// Name match in any other locale (`ja`, `zh-Hans`, `en`, `ko`, etc.) or
    /// internal definition key, using full direct + phonetic + GBA-abbreviation
    /// matching.
    OtherLanguage = 2,
    /// Match against the active UI language's description or card effect lines
    /// (direct substring, plus pinyin/romaji when `fuzzy_multilang` is enabled).
    Description = 3,
    /// Match against another locale's description or card effect lines (direct
    /// substring, pinyin, or romaji; requires both `match_description` and
    /// `fuzzy_multilang`).
    OtherDescription = 4,
}

/// A parsed search query, reused across every row of a library listing.
#[derive(Clone, Debug)]
pub struct Query {
    /// Matching options controlling fuzzy/cross-language & description matching.
    opts: SearchOptions,
    /// Normalized query (fullwidth→halfwidth, katakana→hiragana, circled
    /// button glyphs→ASCII, lowercased, trimmed).
    norm: String,
    /// `norm` with whitespace and separator punctuation stripped (keeps `+` so
    /// queries like `+10` stay specific).
    compact: String,
    /// Pure ASCII alphanumeric slice of `compact` (none if `compact` contains
    /// non-ASCII characters or `+`).
    ascii_alnum: Option<String>,
    /// `ascii_alnum` with `v` → `u` for Chinese pinyin matching (`lv` ↔ `lü`).
    pinyin_q: Option<String>,
    /// Canonicalized Japanese romaji query (from `ascii_alnum`).
    romaji_q: Option<String>,
    /// Stem-folded English query (from `ascii_alnum`).
    english_folded: Option<String>,
    /// Consonant skeleton of `english_folded` (only when length ≥ 4).
    english_skeleton: Option<String>,
    /// Whether `compact` contains at least one non-ASCII character.
    has_non_ascii: bool,
    /// Character count of `compact`.
    compact_chars: usize,
}

impl Query {
    /// Parse `raw` into a reusable query using default [`SearchOptions`].
    #[cfg(test)]
    pub fn new(raw: &str) -> Self {
        Self::with_options(raw, SearchOptions::default())
    }

    /// Parse `raw` into a reusable query with explicit [`SearchOptions`].
    pub fn with_options(raw: &str, opts: SearchOptions) -> Self {
        let norm = normalize_text(raw.trim());
        let compact = strip_separators(&norm);
        let compact_chars = compact.chars().count();
        let has_non_ascii = compact.chars().any(|c| !c.is_ascii());

        // Treat queries made purely of ASCII letters/digits (plus stripped
        // spaces/punctuation, without `+`) as candidates for pinyin, romaji,
        // and English GBA-abbreviation matching.
        let ascii_alnum = (!compact.is_empty() && compact.chars().all(|c| c.is_ascii_alphanumeric())).then(|| compact.clone());
        let pinyin_q = ascii_alnum.as_deref().filter(|s| s.len() >= 2).map(|s| s.replace('v', "u"));
        let romaji_q = ascii_alnum.as_deref().filter(|s| s.len() >= 2).map(canonicalize_romaji);
        let english_folded = ascii_alnum.as_deref().map(fold_english_stems);
        let english_skeleton = english_folded.as_deref().map(consonant_skeleton).filter(|s| s.len() >= 4);

        Self { opts, norm, compact, ascii_alnum, pinyin_q, romaji_q, english_folded, english_skeleton, has_non_ascii, compact_chars }
    }

    /// Whether the query is empty (matches everything without re-ordering).
    pub fn is_empty(&self) -> bool {
        self.compact.is_empty()
    }

    /// Whether this query is allowed and long enough to check other locales'
    /// descriptions (requires both `match_description` and `fuzzy_multilang`,
    /// and ≥ 2 non-ASCII chars or ≥ 3 ASCII chars to avoid 2-letter noise).
    pub fn can_match_other_description(&self) -> bool {
        if !self.opts.match_description || !self.opts.fuzzy_multilang {
            return false;
        }
        if self.has_non_ascii { self.compact_chars >= 2 } else { self.compact_chars >= 3 }
    }

    /// Match an arbitrary item given its displayed name, other-language names
    /// (plus internal key), displayed description, and other-language
    /// descriptions.
    pub fn match_item(&self, display_name: &str, other_names: &[&str], description: Option<&str>, other_descriptions: &[&str]) -> Option<Tier> {
        if self.is_empty() {
            return Some(Tier::DisplayName);
        }

        // Tier 0: Direct normalized substring on active display name.
        if self.matches_direct(display_name) {
            return Some(Tier::DisplayName);
        }

        if self.opts.fuzzy_multilang {
            // Tier 1: Phonetic (pinyin / romaji), English GBA abbreviations, or
            // CJK/kana subsequence on active display name.
            if self.matches_fuzzy_name(display_name) {
                return Some(Tier::DisplayFuzzy);
            }

            // Tier 2: Any other locale's name (or internal key), using full direct
            // + phonetic (pinyin / romaji) + GBA-abbreviation + subsequence match.
            for &candidate in other_names {
                if candidate.is_empty() || candidate == display_name {
                    continue;
                }
                if self.matches_direct(candidate) || self.matches_fuzzy_name(candidate) {
                    return Some(Tier::OtherLanguage);
                }
            }
        }

        // Tier 3: Active UI language description / effect text (opt-in via
        // `match_description`; require ≥ 2 chars so single-character queries stay
        // focused on names).
        if self.opts.match_description
            && self.compact_chars >= 2
            && let Some(desc) = description
            && !desc.is_empty()
            && self.matches_description_text(desc)
        {
            return Some(Tier::Description);
        }

        // Tier 4: Any other locale's description / effect text.
        if self.can_match_other_description() {
            for &desc in other_descriptions {
                if desc.is_empty() || Some(desc) == description {
                    continue;
                }
                if self.matches_description_text(desc) {
                    return Some(Tier::OtherDescription);
                }
            }
        }

        None
    }

    /// Check whether a description/effect string from another locale matches
    /// this query (used by patch cards to lazily evaluate other locales' effect
    /// lines only when name and active-language effects did not match).
    pub fn matches_other_description(&self, desc: &str) -> bool {
        !desc.is_empty() && self.can_match_other_description() && self.matches_description_text(desc)
    }

    /// Match a chip across the active language, all other available locales,
    /// and its internal key.
    pub fn match_chip(&self, names: &Names, extra: &[Arc<Strings>], chip: ChipHandle) -> Option<Tier> {
        if self.is_empty() {
            return Some(Tier::DisplayName);
        }
        let key_full = &names.content.defs.chip(chip).key;
        let key_local = saito_match::ids::local(key_full);
        let display = names.chip(chip);
        let desc = names.chip_description(chip);

        let mut other_names_owned: Vec<String> = Vec::new();
        let mut other_descs_owned: Vec<String> = Vec::new();
        for table in all_tables(names, extra) {
            if let Some(c) = table.chip(key_full) {
                push_unique(&mut other_names_owned, c.name.as_deref().map(clean_line));
                push_unique(&mut other_names_owned, c.long_name.as_deref().map(clean_line));
                push_unique(&mut other_descs_owned, c.description.as_deref().map(one_line));
            }
        }
        let mut other_names: Vec<&str> = other_names_owned.iter().map(String::as_str).collect();
        other_names.push(key_local);
        let other_descs: Vec<&str> = other_descs_owned.iter().map(String::as_str).collect();

        self.match_item(&display, &other_names, (!desc.is_empty()).then_some(desc.as_str()), &other_descs)
    }

    /// Match a collection entry (NaviCust program, patch card, partner program)
    /// across all available locales, with optional display override (e.g.
    /// variant label) and extra active-language description (e.g. patch card
    /// effect lines).
    pub fn match_entry(&self, names: &Names, extra: &[Arc<Strings>], entry: EntryHandle, display_override: Option<&str>, extra_desc: Option<&str>) -> Option<Tier> {
        if self.is_empty() {
            return Some(Tier::DisplayName);
        }
        let def = names.content.defs.entry(entry);
        let own_display;
        let display = match display_override {
            Some(s) => s,
            None => {
                own_display = names.entry(entry);
                &own_display
            }
        };
        let own_desc;
        let desc = match extra_desc {
            Some(s) if !s.is_empty() => Some(s),
            _ => {
                own_desc = names.description(entry).map(|d| one_line(&d)).unwrap_or_default();
                (!own_desc.is_empty()).then_some(own_desc.as_str())
            }
        };

        let mut other_names_owned: Vec<String> = Vec::new();
        let mut other_descs_owned: Vec<String> = Vec::new();
        for table in all_tables(names, extra) {
            if let Some(e) = table.entry(&def.collection, def.id()) {
                push_unique(&mut other_names_owned, e.name.as_deref().map(clean_line));
                push_unique(&mut other_names_owned, e.long_name.as_deref().map(clean_line));
                push_unique(&mut other_descs_owned, e.description.as_deref().map(one_line));
            }
        }
        let mut other_names: Vec<&str> = other_names_owned.iter().map(String::as_str).collect();
        other_names.push(def.id());
        let other_descs: Vec<&str> = other_descs_owned.iter().map(String::as_str).collect();

        self.match_item(display, &other_names, desc, &other_descs)
    }

    /// Match a navi across all available locales and its internal key.
    pub fn match_navi(&self, names: &Names, extra: &[Arc<Strings>], navi: NaviHandle) -> Option<Tier> {
        if self.is_empty() {
            return Some(Tier::DisplayName);
        }
        let key_full = &names.content.defs.navi(navi).key;
        let key_local = saito_match::ids::local(key_full);
        let display = names.navi_long(navi);

        let mut other_names_owned: Vec<String> = Vec::new();
        for table in all_tables(names, extra) {
            if let Some(n) = table.navi(key_full) {
                push_unique(&mut other_names_owned, n.name.as_deref().map(clean_line));
                push_unique(&mut other_names_owned, n.long_name.as_deref().map(clean_line));
                push_unique(&mut other_names_owned, n.variant_name.as_deref().map(clean_line));
                push_unique(&mut other_names_owned, n.variant_long_name.as_deref().map(clean_line));
            }
        }
        let mut other_names: Vec<&str> = other_names_owned.iter().map(String::as_str).collect();
        other_names.push(key_local);

        self.match_item(&display, &other_names, None, &[])
    }

    /// Match a form across all available locales and its internal key.
    pub fn match_form(&self, names: &Names, extra: &[Arc<Strings>], form: FormHandle) -> Option<Tier> {
        if self.is_empty() {
            return Some(Tier::DisplayName);
        }
        let key_full = &names.content.defs.form(form).key;
        let key_local = saito_match::ids::local(key_full);
        let display = names.form(form);
        let desc = names.form_description(form);

        let mut other_names_owned: Vec<String> = Vec::new();
        let mut other_descs_owned: Vec<String> = Vec::new();
        for table in all_tables(names, extra) {
            if let Some(f) = table.form(key_full) {
                push_unique(&mut other_names_owned, f.name.as_deref().map(clean_line));
                push_unique(&mut other_names_owned, f.long_name.as_deref().map(clean_line));
                push_unique(&mut other_descs_owned, f.description.as_deref().map(one_line));
            }
        }
        let mut other_names: Vec<&str> = other_names_owned.iter().map(String::as_str).collect();
        other_names.push(key_local);
        let other_descs: Vec<&str> = other_descs_owned.iter().map(String::as_str).collect();

        self.match_item(&display, &other_names, (!desc.is_empty()).then_some(desc.as_str()), &other_descs)
    }

    /// Match any registry definition by handle across all locales (used by
    /// ruleset lists).
    pub fn match_def(&self, names: &Names, extra: &[Arc<Strings>], registry: Registry, h: u16, display_override: Option<&str>, extra_desc: Option<&str>) -> Option<Tier> {
        if self.is_empty() {
            return Some(Tier::DisplayName);
        }
        match registry {
            Registry::Chip => self.match_chip(names, extra, ChipHandle(h)),
            Registry::Entry => self.match_entry(names, extra, EntryHandle(h), display_override, extra_desc),
            Registry::Navi => self.match_navi(names, extra, NaviHandle(h)),
            Registry::Form => self.match_form(names, extra, FormHandle(h)),
            _ => {
                let own;
                let display = match display_override {
                    Some(s) => s,
                    None => {
                        own = names.def(registry, h);
                        &own
                    }
                };
                let key = saito_match::ids::key_of(names.content, registry, h).map(saito_match::ids::local);
                let other_names: Vec<&str> = key.into_iter().collect();
                self.match_item(display, &other_names, extra_desc, &[])
            }
        }
    }

    fn matches_direct(&self, target: &str) -> bool {
        let norm = normalize_text(target);
        let compact = strip_separators(&norm);
        if norm.contains(&self.norm) || compact.contains(&self.compact) {
            return true;
        }
        if let Some(q_alnum) = &self.ascii_alnum {
            let alnum = ascii_alnum_only(&norm);
            if !alnum.is_empty() && alnum.contains(q_alnum.as_str()) {
                return true;
            }
        }
        false
    }

    fn matches_fuzzy_name(&self, target: &str) -> bool {
        if self.matches_fuzzy_name_raw(target) {
            return true;
        }
        if let Some(aliased) = zh_target_alias(target) {
            return self.matches_direct(&aliased) || self.matches_fuzzy_name_raw(&aliased);
        }
        false
    }

    fn matches_fuzzy_name_raw(&self, target: &str) -> bool {
        let norm = normalize_text(target);
        if self.matches_pinyin(target) || self.matches_romaji(&norm) || self.matches_english_fuzzy(&norm) {
            return true;
        }
        if self.has_non_ascii && self.compact_chars >= 2 {
            let compact = strip_separators(&norm);
            if is_subsequence(&self.compact, &compact) {
                return true;
            }
        }
        false
    }

    fn matches_description_text(&self, desc: &str) -> bool {
        if self.matches_description_raw(desc) {
            return true;
        }
        if self.opts.fuzzy_multilang
            && let Some(aliased) = zh_target_alias(desc)
        {
            return self.matches_description_raw(&aliased);
        }
        false
    }

    fn matches_description_raw(&self, desc: &str) -> bool {
        let desc_norm = normalize_text(desc);
        let desc_compact = strip_separators(&desc_norm);
        if desc_norm.contains(&self.norm) || desc_compact.contains(&self.compact) {
            return true;
        }
        if self.opts.fuzzy_multilang && (self.matches_pinyin(desc) || self.matches_romaji(&desc_norm)) {
            return true;
        }
        if let Some(q_alnum) = &self.ascii_alnum {
            let desc_alnum = ascii_alnum_only(&desc_norm);
            if !desc_alnum.is_empty() && desc_alnum.contains(q_alnum.as_str()) {
                return true;
            }
        }
        false
    }

    fn matches_pinyin(&self, target: &str) -> bool {
        let Some(q) = &self.pinyin_q else { return false };
        match_pinyin_slots(target, q.as_bytes())
    }

    fn matches_romaji(&self, target_norm: &str) -> bool {
        let Some(q) = &self.romaji_q else { return false };
        if !target_norm.chars().any(is_hiragana) {
            return false;
        }
        let romaji = kana_to_canonical_romaji(target_norm);
        romaji.contains(q.as_str())
    }

    fn matches_english_fuzzy(&self, target_norm: &str) -> bool {
        let Some(q_folded) = &self.english_folded else { return false };
        let target_alnum = ascii_alnum_only(target_norm);
        if target_alnum.is_empty() {
            return false;
        }
        let target_folded = fold_english_stems(&target_alnum);
        if target_folded.contains(q_folded.as_str()) {
            return true;
        }
        if let Some(q_skel) = &self.english_skeleton {
            let target_skel = consonant_skeleton(&target_folded);
            if target_skel.contains(q_skel.as_str()) {
                return true;
            }
        }
        false
    }
}

/// Every locale table available for a game: the content's own (`locale::OWN`,
/// e.g. `ja`) plus every extra locale table (`zh-Hans`, `en`, `ko`, …), and the
/// active `names.strings` if not already among them.
fn all_tables<'a>(names: &'a Names<'a>, extra: &'a [Arc<Strings>]) -> Vec<&'a Strings> {
    let mut out = Vec::with_capacity(extra.len() + 2);
    out.push(&names.content.strings);
    if let Some(active) = names.strings
        && !std::ptr::eq(active, &names.content.strings)
    {
        out.push(active);
    }
    for s in extra {
        let p: &Strings = s.as_ref();
        if !out.iter().any(|&existing| existing.language == p.language) {
            out.push(p);
        }
    }
    out
}

/// Expand stacked letters (`EX`, `DS`, …) and flatten line breaks to spaces,
/// matching `Names::line`.
fn clean_line(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match (c, saito_render::vfont::stacked_letters(c)) {
            ('\n', _) => out.push(' '),
            (_, Some(letters)) => out.extend(letters),
            (c, None) => out.push(c),
        }
    }
    out
}

fn push_unique(out: &mut Vec<String>, item: Option<String>) {
    if let Some(s) = item
        && !s.is_empty()
        && !out.contains(&s)
    {
        out.push(s);
    }
}

/// Normalize display/query text: fullwidth ASCII → halfwidth, katakana →
/// hiragana, circled button glyphs (`Ⓑ`) → ASCII, lowercased.
fn normalize_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let mapped = match c {
            '\u{3000}' => ' ',
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '\u{30A1}'..='\u{30F6}' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
            'Ⓐ' => 'a',
            'Ⓑ' => 'b',
            'Ⓛ' => 'l',
            'Ⓡ' => 'r',
            _ => c,
        };
        for lc in mapped.to_lowercase() {
            out.push(lc);
        }
    }
    out
}

/// Strip whitespace and punctuation separators (retaining `+` so `+10` stays
/// distinct from `10`).
fn strip_separators(s: &str) -> String {
    s.chars()
        .filter(|&c| {
            !c.is_whitespace()
                && !matches!(
                    c,
                    '-' | '_'
                        | '.'
                        | ','
                        | '/'
                        | '\''
                        | '"'
                        | '!'
                        | '?'
                        | ':'
                        | ';'
                        | '('
                        | ')'
                        | '['
                        | ']'
                        | '・'
                        | '·'
                        | '、'
                        | '。'
                        | '！'
                        | '？'
                        | '：'
                        | '（'
                        | '）'
                        | '「'
                        | '」'
                        | '『'
                        | '』'
                        | '【'
                        | '】'
                )
        })
        .collect()
}

/// Keep only ASCII alphanumeric characters (for English / GBA abbreviation
/// matching).
fn ascii_alnum_only(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

fn is_hiragana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{3096}')
}

/// Whether every character of `needle` appears in `haystack` in order.
fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut chars = needle.chars();
    let Some(mut wanted) = chars.next() else { return true };
    for c in haystack.chars() {
        if c == wanted {
            match chars.next() {
                Some(next) => wanted = next,
                None => return true,
            }
        }
    }
    false
}

/// Legacy Collection / typo / regional zh-Hans aliases mapped from canonical
/// wording in Saito's zh-Hans locales back to historical forms players still
/// search for (`流星指节`→`流星铁拳`, `滚动记录`→`滚动圆木`, `型态`→`形态`,
/// `钻椎`→`钻锥`, `反安装`→`卸载`).
const ZH_TARGET_ALIASES: &[(&str, &str)] = &[("铁拳", "指节"), ("圆木", "记录"), ("形态", "型态"), ("钻锥", "钻椎"), ("卸载", "反安装")];

/// Rewrite canonical zh-Hans terms in `target` to their historical Legacy
/// Collection / typo aliases so searches using Hanzi, subsequences, or pinyin
/// of the old term still match. Returns `None` without allocating when `target`
/// contains none of the canonical terms.
fn zh_target_alias(target: &str) -> Option<String> {
    if !ZH_TARGET_ALIASES.iter().any(|&(canon, _)| target.contains(canon)) {
        return None;
    }
    let mut out = target.to_string();
    for &(canon, alias) in ZH_TARGET_ALIASES {
        if out.contains(canon) {
            out = out.replace(canon, alias);
        }
    }
    Some(out)
}

/// High-frequency GBA Mega Man Battle Network 8-character English abbreviations
/// folded to canonical stems (longest matches first).
const ENGLISH_STEMS: &[(&str, &str)] = &[
    ("recovery", "recv"),
    ("recover", "recv"),
    ("recov", "recv"),
    ("electric", "elc"),
    ("elec", "elc"),
    ("element", "elm"),
    ("elmnt", "elm"),
    ("elem", "elm"),
    ("tomahawk", "tmhk"),
    ("tmhwk", "tmhk"),
    ("barrier", "barr"),
    ("bamboo", "bamb"),
    ("bmbo", "bamb"),
    ("bubble", "bbl"),
    ("bubbl", "bbl"),
    ("bubl", "bbl"),
    ("thunder", "thd"),
    ("thdr", "thd"),
    ("thnd", "thd"),
    ("thun", "thd"),
    ("damage", "dmg"),
    ("attack", "atk"),
    ("attck", "atk"),
    ("dragon", "drgn"),
    ("poison", "pois"),
    ("shadow", "shdw"),
    ("shado", "shdw"),
    ("search", "srch"),
    ("serch", "srch"),
    ("number", "num"),
    ("numbr", "num"),
    ("numb", "num"),
    ("charge", "chrg"),
    ("chrge", "chrg"),
    ("charg", "chrg"),
    ("shield", "shld"),
    ("folder", "fldr"),
    ("foldr", "fldr"),
    ("buster", "bstr"),
    ("bustr", "bstr"),
    ("custom", "cust"),
    ("cstm", "cust"),
    ("vulcan", "vulc"),
    ("valcan", "vulc"),
    ("vulcn", "vulc"),
    ("cannon", "can"),
    ("canon", "can"),
    ("double", "dbl"),
    ("dubl", "dbl"),
    ("triple", "trp"),
    ("trpl", "trp"),
    ("spread", "sprd"),
    ("spred", "sprd"),
    ("sword", "swrd"),
    ("swd", "swrd"),
    ("srd", "swrd"),
    ("blade", "bld"),
    ("blde", "bld"),
    ("blad", "bld"),
    ("panel", "pnl"),
    ("panl", "pnl"),
    ("armor", "armr"),
    ("stage", "stg"),
    ("stge", "stg"),
    ("delay", "dly"),
    ("dlay", "dly"),
    ("super", "supr"),
    ("first", "fst"),
    ("fast", "fst"),
    ("slow", "slo"),
    ("dark", "drk"),
    ("mega", "meg"),
    ("giga", "gig"),
    ("bomb", "bom"),
    ("shot", "sht"),
];

/// Fold known GBA English abbreviations and their full spellings to a shared
/// canonical form (`AntiSword` / `AntiSwrd` → `antiswrd`, `PanelGrab` /
/// `PanlGrab` / `PnlGrab` → `pnlgrab`).
fn fold_english_stems(s: &str) -> String {
    let mut out = s.to_string();
    for &(from, to) in ENGLISH_STEMS {
        if out.contains(from) {
            out = out.replace(from, to);
        }
    }
    out
}

/// Drop English vowels (`a/e/i/o/u`) and collapse consecutive duplicate letters
/// so GBA vowel-stripped 8-char names (`BlzrdBal`, `RlngLog`, `RskyHny`,
/// `AquaDrgn`, `FlshMnV2`) match their full spellings (`BlizzardBall`,
/// `RollingLog`, `RiskyHoney`, `AquaDragon`, `FlashManV2`).
fn consonant_skeleton(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev: Option<u8> = None;
    for &b in s.as_bytes() {
        if matches!(b, b'a' | b'e' | b'i' | b'o' | b'u') {
            continue;
        }
        if prev != Some(b) {
            out.push(b as char);
            prev = Some(b);
        }
    }
    out
}

enum PinyinSlot {
    /// Normalized plain ASCII readings for a Han character (`ü` → `u`).
    Han(Vec<String>),
    /// Literal ASCII alphanumeric byte (`v` → `u` to stay aligned with query).
    Ascii(u8),
}

/// Match `q` (ASCII alphanumeric, `v`→`u`) against Han + ASCII slots of
/// `target`, supporting full pinyin, first-letter initials, `zh`/`ch`/`sh`
/// two-letter initials, mixed forms (e.g. `jiayg` for `加油歌`), polyphonic
/// characters (e.g. `空气弹` `dan`/`tan`), and partial final syllables.
fn match_pinyin_slots(target: &str, q: &[u8]) -> bool {
    if q.is_empty() {
        return false;
    }
    let mut slots = Vec::new();
    let mut has_han = false;
    for c in target.chars() {
        if let Some(multi) = c.to_pinyin_multi() {
            let mut readings: Vec<String> = Vec::new();
            for p in multi {
                let norm = p.plain().replace('ü', "u");
                if !norm.is_empty() && !readings.contains(&norm) {
                    readings.push(norm);
                }
            }
            if !readings.is_empty() {
                has_han = true;
                slots.push(PinyinSlot::Han(readings));
            }
        } else {
            let mapped = match c {
                '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
                'Ⓐ' => 'a',
                'Ⓑ' => 'b',
                'Ⓛ' => 'l',
                'Ⓡ' => 'r',
                _ => c,
            };
            if mapped.is_ascii_alphanumeric() {
                let b = mapped.to_ascii_lowercase() as u8;
                slots.push(PinyinSlot::Ascii(if b == b'v' { b'u' } else { b }));
            }
        }
    }
    if !has_han || slots.is_empty() {
        return false;
    }

    let n = slots.len();
    let m = q.len();
    let mut failed = vec![false; n * m];

    fn dfs(slots: &[PinyinSlot], q: &[u8], s_idx: usize, q_idx: usize, failed: &mut [bool]) -> bool {
        if q_idx == q.len() {
            return true;
        }
        if s_idx == slots.len() {
            return false;
        }
        let cell = s_idx * q.len() + q_idx;
        if failed[cell] {
            return false;
        }
        let rem = &q[q_idx..];
        let matched = match &slots[s_idx] {
            PinyinSlot::Ascii(b) => rem[0] == *b && dfs(slots, q, s_idx + 1, q_idx + 1, failed),
            PinyinSlot::Han(readings) => readings.iter().any(|r| {
                let rb = r.as_bytes();
                // Remaining query is a prefix of this syllable (user still typing).
                if rb.starts_with(rem) {
                    return true;
                }
                // Full syllable match.
                if rem.starts_with(rb) && dfs(slots, q, s_idx + 1, q_idx + rb.len(), failed) {
                    return true;
                }
                // Two-letter initial (`zh`/`ch`/`sh`) followed by next slot.
                if rb.len() >= 2
                    && matches!(&rb[..2], b"zh" | b"ch" | b"sh")
                    && rem.starts_with(&rb[..2])
                    && dfs(slots, q, s_idx + 1, q_idx + 2, failed)
                {
                    return true;
                }
                // Single-letter initial followed by next slot.
                rem[0] == rb[0] && dfs(slots, q, s_idx + 1, q_idx + 1, failed)
            }),
        };
        if !matched {
            failed[cell] = true;
        }
        matched
    }

    (0..n).any(|start| dfs(&slots, q, start, 0, &mut failed))
}

/// Convert normalized text (hiragana + ASCII) to canonicalized romaji.
fn kana_to_canonical_romaji(norm: &str) -> String {
    let chars: Vec<char> = norm.chars().collect();
    let mut raw = String::with_capacity(chars.len() * 2);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if let Some(digraph) = next.and_then(|n| kana_digraph(c, n)) {
            raw.push_str(digraph);
            i += 2;
            continue;
        }
        if let Some(single) = kana_single(c) {
            raw.push_str(single);
        } else if c.is_ascii_alphanumeric() {
            raw.push(c);
        }
        i += 1;
    }
    canonicalize_romaji(&raw)
}

fn kana_digraph(a: char, b: char) -> Option<&'static str> {
    Some(match (a, b) {
        ('き', 'ゃ') => "kya",
        ('き', 'ゅ') => "kyu",
        ('き', 'ょ') => "kyo",
        ('ぎ', 'ゃ') => "gya",
        ('ぎ', 'ゅ') => "gyu",
        ('ぎ', 'ょ') => "gyo",
        ('し', 'ゃ') => "sya",
        ('し', 'ゅ') => "syu",
        ('し', 'ょ') => "syo",
        ('し', 'ぇ') => "sye",
        ('じ', 'ゃ') => "zya",
        ('じ', 'ゅ') => "zyu",
        ('じ', 'ょ') => "zyo",
        ('じ', 'ぇ') => "zye",
        ('ち', 'ゃ') => "tya",
        ('ち', 'ゅ') => "tyu",
        ('ち', 'ょ') => "tyo",
        ('ち', 'ぇ') => "tye",
        ('ぢ', 'ゃ') => "zya",
        ('ぢ', 'ゅ') => "zyu",
        ('ぢ', 'ょ') => "zyo",
        ('に', 'ゃ') => "nya",
        ('に', 'ゅ') => "nyu",
        ('に', 'ょ') => "nyo",
        ('ひ', 'ゃ') => "hya",
        ('ひ', 'ゅ') => "hyu",
        ('ひ', 'ょ') => "hyo",
        ('び', 'ゃ') => "bya",
        ('び', 'ゅ') => "byu",
        ('び', 'ょ') => "byo",
        ('ぴ', 'ゃ') => "pya",
        ('ぴ', 'ゅ') => "pyu",
        ('ぴ', 'ょ') => "pyo",
        ('み', 'ゃ') => "mya",
        ('み', 'ゅ') => "myu",
        ('み', 'ょ') => "myo",
        ('り', 'ゃ') => "rya",
        ('り', 'ゅ') => "ryu",
        ('り', 'ょ') => "ryo",
        // Loanword small-vowel combinations (`ファンファーレ`, `パーティー`, `ウィンドウ`, etc.).
        ('ふ', 'ぁ') => "fa",
        ('ふ', 'ぃ') => "fi",
        ('ふ', 'ぇ') => "fe",
        ('ふ', 'ぉ') => "fo",
        ('て', 'ぃ') => "ti",
        ('て', 'ゅ') => "tyu",
        ('で', 'ぃ') => "di",
        ('で', 'ゅ') => "dyu",
        ('と', 'ぅ') => "tu",
        ('ど', 'ぅ') => "du",
        ('う', 'ぃ') => "wi",
        ('う', 'ぇ') => "we",
        ('う', 'ぉ') => "wo",
        ('ゔ', 'ぁ') => "ba",
        ('ゔ', 'ぃ') => "bi",
        ('ゔ', 'ぇ') => "be",
        ('ゔ', 'ぉ') => "bo",
        ('つ', 'ぁ') => "tsa",
        ('つ', 'ぃ') => "tsi",
        ('つ', 'ぇ') => "tse",
        ('つ', 'ぉ') => "tso",
        ('く', 'ぁ') => "kwa",
        ('く', 'ぃ') => "kwi",
        ('く', 'ぇ') => "kwe",
        ('く', 'ぉ') => "kwo",
        _ => return None,
    })
}

fn kana_single(c: char) -> Option<&'static str> {
    Some(match c {
        'あ' | 'ぁ' => "a",
        'い' | 'ぃ' => "i",
        'う' | 'ぅ' => "u",
        'え' | 'ぇ' => "e",
        'お' | 'ぉ' => "o",
        'か' | 'ゕ' => "ka",
        'き' => "ki",
        'く' => "ku",
        'け' | 'ゖ' => "ke",
        'こ' => "ko",
        'が' => "ga",
        'ぎ' => "gi",
        'ぐ' => "gu",
        'げ' => "ge",
        'ご' => "go",
        'さ' => "sa",
        'し' => "si",
        'す' => "su",
        'せ' => "se",
        'そ' => "so",
        'ざ' => "za",
        'じ' => "zi",
        'ず' => "zu",
        'ぜ' => "ze",
        'ぞ' => "zo",
        'た' => "ta",
        'ち' => "ti",
        'つ' => "tu",
        'て' => "te",
        'と' => "to",
        'だ' => "da",
        'ぢ' => "zi",
        'づ' => "zu",
        'で' => "de",
        'ど' => "do",
        'な' => "na",
        'に' => "ni",
        'ぬ' => "nu",
        'ね' => "ne",
        'の' => "no",
        'は' => "ha",
        'ひ' => "hi",
        'ふ' => "hu",
        'へ' => "he",
        'ほ' => "ho",
        'ば' => "ba",
        'び' => "bi",
        'ぶ' => "bu",
        'べ' => "be",
        'ぼ' => "bo",
        'ぱ' => "pa",
        'ぴ' => "pi",
        'ぷ' => "pu",
        'ぺ' => "pe",
        'ぽ' => "po",
        'ま' => "ma",
        'み' => "mi",
        'む' => "mu",
        'め' => "me",
        'も' => "mo",
        'や' | 'ゃ' => "ya",
        'ゆ' | 'ゅ' => "yu",
        'よ' | 'ょ' => "yo",
        'ら' => "ra",
        'り' => "ri",
        'る' => "ru",
        'れ' => "re",
        'ろ' => "ro",
        'わ' | 'ゎ' => "wa",
        'ゐ' => "wi",
        'ゑ' => "we",
        'を' => "o",
        'ん' => "n",
        'ゔ' => "bu",
        // Sokuon (`っ`) and prolonged sound mark (`ー`) are absorbed by
        // canonical double-letter / long-vowel collapsing.
        'っ' | 'ー' => "",
        _ => return None,
    })
}

/// Normalize Hepburn / Kunrei / long-vowel / double-consonant romaji variants
/// to one canonical ASCII form so `shirahadori`↔`sirahadori`,
/// `bambu`↔`banbu`, `soodo`↔`soudo`↔`sodo`, `hitto`↔`hito`, and
/// `eriasuchiiru`↔`eriasutiru` all match.
fn canonicalize_romaji(s: &str) -> String {
    let mut t = s.to_ascii_lowercase();
    for &(from, to) in &[
        ("sha", "sya"),
        ("shu", "syu"),
        ("sho", "syo"),
        ("she", "sye"),
        ("shi", "si"),
        ("cha", "tya"),
        ("chu", "tyu"),
        ("cho", "tyo"),
        ("che", "tye"),
        ("chi", "ti"),
        ("cya", "tya"),
        ("cyu", "tyu"),
        ("cyo", "tyo"),
        ("tsu", "tu"),
        ("jya", "zya"),
        ("jyu", "zyu"),
        ("jyo", "zyo"),
        ("ja", "zya"),
        ("ju", "zyu"),
        ("jo", "zyo"),
        ("je", "zye"),
        ("ji", "zi"),
        ("fu", "hu"),
        ("va", "ba"),
        ("vi", "bi"),
        ("vu", "bu"),
        ("ve", "be"),
        ("vo", "bo"),
        ("mb", "nb"),
        ("mp", "np"),
        ("mm", "nm"),
        ("ou", "o"),
    ] {
        if t.contains(from) {
            t = t.replace(from, to);
        }
    }
    // Collapse consecutive duplicate letters (`aa`→`a`, `oo`→`o`, `tt`→`t`, `nn`→`n`).
    let mut out = String::with_capacity(t.len());
    let mut prev: Option<u8> = None;
    for &b in t.as_bytes() {
        if prev != Some(b) {
            out.push(b as char);
            prev = Some(b);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chinese_pinyin_and_subsequence() {
        assert_eq!(Query::new("电力").match_item("电力剑", &["エレキソード", "ElecSwrd", "elecswrd"], None, &[]), Some(Tier::DisplayName));
        assert_eq!(Query::new("dianlijian").match_item("电力剑", &["エレキソード", "ElecSwrd", "elecswrd"], None, &[]), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("dlj").match_item("电力剑", &["エレキソード", "ElecSwrd", "elecswrd"], None, &[]), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("dianlj").match_item("电力剑", &["エレキソード", "ElecSwrd", "elecswrd"], None, &[]), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("zhj").match_item("竹剑", &["バンブーソード", "BambSwrd", "bambswrd"], None, &[]), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("zj").match_item("竹剑", &["バンブーソード", "BambSwrd", "bambswrd"], None, &[]), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("fhz100").match_item("防护罩100", &["バリア100", "Barr100", "barr100"], None, &[]), Some(Tier::DisplayFuzzy));
        // `v` ↔ `ü` normalization (`绿` / `区`).
        assert_eq!(Query::new("quyvqiequ").match_item("区域窃取", &["エリアスチール", "AreaGrab", "areagrab"], None, &[]), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("quyuqiequ").match_item("区域窃取", &["エリアスチール", "AreaGrab", "areagrab"], None, &[]), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("qvyvqieqv").match_item("区域窃取", &["エリアスチール", "AreaGrab", "areagrab"], None, &[]), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("lvse").match_item("绿色", &[], None, &[]), Some(Tier::DisplayFuzzy));
        // Polyphonic readings (`弹`: dan / tan).
        assert_eq!(Query::new("kqd").match_item("空气弹", &["エアシュート", "AirShot", "airshot"], None, &[]), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("kqt").match_item("空气弹", &["エアシュート", "AirShot", "airshot"], None, &[]), Some(Tier::DisplayFuzzy));
        // Non-contiguous CJK subsequence.
        assert_eq!(Query::new("电剑").match_item("电力剑", &["エレキソード", "ElecSwrd", "elecswrd"], None, &[]), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("区域取").match_item("区域窃取", &["エリアスチール", "AreaGrab", "areagrab"], None, &[]), Some(Tier::DisplayFuzzy));
    }

    #[test]
    fn japanese_kana_and_romaji() {
        assert_eq!(Query::new("かわりみ").match_item("カワリミ", &["替身", "AntiDmg", "antidmg"], None, &[]), Some(Tier::DisplayName));
        assert_eq!(Query::new("kawarimi").match_item("カワリミ", &["替身", "AntiDmg", "antidmg"], None, &[]), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("shirahadori").match_item("シラハドリ", &["空手夺白刃", "AntiSwrd", "antiswrd"], None, &[]), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("sirahadori").match_item("シラハドリ", &["空手夺白刃", "AntiSwrd", "antiswrd"], None, &[]), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("bambusodo").match_item("バンブーソード", &["竹剑", "BambSwrd", "bambswrd"], None, &[]), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("banbuusoudo").match_item("バンブーソード", &["竹剑", "BambSwrd", "bambswrd"], None, &[]), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("eriasuchiiru").match_item("エリアスチール", &["区域窃取", "AreaGrab", "areagrab"], None, &[]), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("fanfare").match_item("ファンファーレ", &["加油歌", "Fanfare", "fanfare"], None, &[]), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("eahokkee").match_item("エアホッケー", &["气垫球", "AirHocky", "airhocky"], None, &[]), Some(Tier::DisplayFuzzy));
    }

    #[test]
    fn cross_language_search_works_under_any_ui_language() {
        // Chinese UI: Japanese romaji & kana match `替身` (`カワリミ`) and `空手夺白刃` (`シラハドリ`).
        for q in ["kawarimi", "カワリミ", "かわりみ", "AntiDmg", "AntiDamage"] {
            assert_eq!(Query::new(q).match_item("替身", &["カワリミ", "AntiDmg", "antidmg"], None, &[]), Some(Tier::OtherLanguage), "zh UI query={q}");
        }
        for q in ["shirahadori", "sirahadori", "シラハドリ", "しらはどり", "AntiSwrd", "AntiSword"] {
            assert_eq!(Query::new(q).match_item("空手夺白刃", &["シラハドリ", "AntiSwrd", "antiswrd"], None, &[]), Some(Tier::OtherLanguage), "zh UI query={q}");
        }
        // Japanese UI: Chinese characters & pinyin match `カワリミ` (`替身`) and `バンブーソード` (`竹剑`).
        for q in ["替身", "tishen", "ts"] {
            assert_eq!(Query::new(q).match_item("カワリミ", &["替身", "AntiDmg", "antidmg"], None, &[]), Some(Tier::OtherLanguage), "ja UI query={q}");
        }
        for q in ["竹剑", "zhujian", "zhj", "zj", "BambooSword", "BambSwrd"] {
            assert_eq!(Query::new(q).match_item("バンブーソード", &["竹剑", "BambSwrd", "bambswrd"], None, &[]), Some(Tier::OtherLanguage), "ja UI query={q}");
        }
        // English UI: Chinese pinyin & Japanese romaji both match `AntiDmg`.
        for q in ["kawarimi", "かわりみ", "tishen", "替身"] {
            assert_eq!(Query::new(q).match_item("AntiDmg", &["カワリミ", "替身", "antidmg"], None, &[]), Some(Tier::OtherLanguage), "en UI query={q}");
        }
        // Cross-language description search (opt-in via `match_description: true`):
        // Japanese UI typing Chinese `喇喇叭叭`/`llbb` finds `ファンファーレ`,
        // and Chinese UI typing Japanese `しゅりけん`/`syuriken` finds `替身`.
        let with_desc = SearchOptions { match_description: true, fuzzy_multilang: true };
        assert_eq!(
            Query::new("喇喇叭叭").match_item("ファンファーレ", &["加油歌", "fanfare"], Some("ラッパをおき無敵になる"), &["放置喇喇叭叭 演奏中 自身转为无敌状态!"]),
            None
        );
        assert_eq!(
            Query::with_options("喇喇叭叭", with_desc).match_item("ファンファーレ", &["加油歌", "fanfare"], Some("ラッパをおき無敵になる"), &["放置喇喇叭叭 演奏中 自身转为无敌状态!"]),
            Some(Tier::OtherDescription)
        );
        assert_eq!(
            Query::with_options("llbb", with_desc).match_item("ファンファーレ", &["加油歌", "fanfare"], Some("ラッパをおき無敵になる"), &["放置喇喇叭叭 演奏中 自身转为无敌状态!"]),
            Some(Tier::OtherDescription)
        );
        assert_eq!(
            Query::with_options("syuriken", with_desc).match_item("替身", &["カワリミ", "antidmg"], Some("向敌方设置陷阱"), &["てきにワナをはる 攻撃にあたると しゅりけん攻撃!"]),
            Some(Tier::OtherDescription)
        );
    }

    #[test]
    fn english_gba_abbreviations_match_both_ways() {
        for q in ["AntiSwrd", "AntiSword", "anti sword"] {
            assert_eq!(Query::new(q).match_item("空手夺白刃", &["シラハドリ", "AntiSwrd", "antiswrd"], None, &[]), Some(Tier::OtherLanguage), "query={q}");
        }
        for q in ["PanlGrab", "PanelGrab", "PnlGrab", "panel grab"] {
            assert_eq!(Query::new(q).match_item("面板窃取", &["パネルスチール", "PanlGrab", "panlgrab"], None, &[]), Some(Tier::OtherLanguage), "query={q}");
        }
        for q in ["BambSwrd", "BambooSword"] {
            assert_eq!(Query::new(q).match_item("竹剑", &["バンブーソード", "BambSwrd", "bambswrd"], None, &[]), Some(Tier::OtherLanguage), "query={q}");
        }
        for q in ["AntiDmg", "AntiDamage"] {
            assert_eq!(Query::new(q).match_item("替身", &["カワリミ", "AntiDmg", "antidmg"], None, &[]), Some(Tier::OtherLanguage), "query={q}");
        }
        for q in ["AntiRecv", "AntiRecovery", "AntiRecover"] {
            assert_eq!(Query::new(q).match_item("劣质药品", &["バッドメディスン", "AntiRecv", "antirecv"], None, &[]), Some(Tier::OtherLanguage), "query={q}");
        }
        for q in ["BlzrdBal", "BlizzardBall"] {
            assert_eq!(Query::new(q).match_item("暴雪球", &["ブリザードボール", "BlzrdBal", "blzrdbal"], None, &[]), Some(Tier::OtherLanguage), "query={q}");
        }
        for q in ["Barr200", "Barrier200"] {
            assert_eq!(Query::new(q).match_item("防护罩200", &["バリア200", "Barr200", "barr200"], None, &[]), Some(Tier::OtherLanguage), "query={q}");
        }
        for q in ["SearchMn", "SearchMan"] {
            assert_eq!(Query::new(q).match_item("侦察人", &["サーチマン", "SearchMn", "searchmn"], None, &[]), Some(Tier::OtherLanguage), "query={q}");
        }
        for q in ["PanelReturn", "PanlRetrn", "PnlRetrn"] {
            assert_eq!(Query::new(q).match_item("地面复原", &["パネルリターン", "PnlRetrn", "pnlretrn"], None, &[]), Some(Tier::OtherLanguage), "query={q}");
        }
        // English UI searching expanded spelling hits DisplayFuzzy (Tier 1).
        assert_eq!(Query::new("AntiSword").match_item("AntiSwrd", &["antiswrd"], None, &[]), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("PanelGrab").match_item("PanlGrab", &["panlgrab"], None, &[]), Some(Tier::DisplayFuzzy));
        // `+10` stays specific and does not match `Recov10`.
        assert_eq!(Query::new("+10").match_item("Atk+10", &["atk-10"], None, &[]), Some(Tier::DisplayName));
        assert_eq!(Query::new("+10").match_item("Recov10", &["recov10"], None, &[]), None);
        assert_eq!(Query::new("atk10").match_item("Atk+10", &["atk-10"], None, &[]), Some(Tier::DisplayName));
    }

    #[test]
    fn description_matches_at_lowest_tier_and_avoids_single_char_noise() {
        let with_desc = SearchOptions { match_description: true, fuzzy_multilang: true };
        let fanfare_desc = "放置喇喇叭叭 演奏中 自身转为无敌状态!";
        // Default (`match_description: false`) does not match description text.
        assert_eq!(Query::new("喇喇叭叭").match_item("加油歌", &["ファンファーレ", "fanfare"], Some(fanfare_desc), &[]), None);
        assert_eq!(Query::new("变化").match_item("神圣地面", &["ホーリーパネル", "HolyPanl", "holypanl"], Some("把面前的地面 变化成神圣地面"), &[]), None);
        assert_eq!(Query::new("变化").match_item("变化剑", &["バリアブルソード", "VarSwrd", "varswrd"], Some("变幻自在的技术剑"), &[]), Some(Tier::DisplayName));

        // Enabling `match_description` matches active description at Tier::Description.
        assert_eq!(Query::with_options("喇喇叭叭", with_desc).match_item("加油歌", &["ファンファーレ", "fanfare"], Some(fanfare_desc), &[]), Some(Tier::Description));
        assert_eq!(Query::with_options("llbb", with_desc).match_item("加油歌", &["ファンファーレ", "fanfare"], Some(fanfare_desc), &[]), Some(Tier::Description));
        assert_eq!(Query::with_options("无敌", with_desc).match_item("加油歌", &["ファンファーレ", "fanfare"], Some(fanfare_desc), &[]), Some(Tier::Description));
        // Name match ranks ahead of description match.
        let name_tier = Query::with_options("无敌", with_desc).match_item("无敌", &["インビジブル", "invis"], Some("一段时间内无敌"), &[]).unwrap();
        let desc_tier = Query::with_options("无敌", with_desc).match_item("加油歌", &["ファンファーレ", "fanfare"], Some(fanfare_desc), &[]).unwrap();
        assert!(name_tier < desc_tier);
        // Single-character query does not pull in unrelated descriptions.
        assert_eq!(Query::with_options("剑", with_desc).match_item("空手夺白刃", &["シラハドリ", "antiswrd"], Some("受到剑攻击时架开并反击!"), &[]), None);
        assert_eq!(Query::with_options("剑", with_desc).match_item("电力剑", &["エレキソード", "elecswrd"], Some("向前方纵向3格使出斩击!"), &[]), Some(Tier::DisplayName));
        // Circled button glyphs normalize cleanly (`Ⓑ+左` ↔ `b+左`).
        assert_eq!(Query::with_options("b+左", with_desc).match_item("替身魔术", &["カワリミマジック", "antidmg"], Some("Ⓑ+左能够假装受到攻击"), &[]), Some(Tier::Description));
    }

    #[test]
    fn search_options_control_fuzzy_and_description_tiers() {
        let strict_name = SearchOptions { match_description: false, fuzzy_multilang: false };
        let strict_desc = SearchOptions { match_description: true, fuzzy_multilang: false };

        // Strict mode disables pinyin, CJK subsequence, and other-language names.
        assert_eq!(Query::with_options("电力", strict_name).match_item("电力剑", &["エレキソード", "ElecSwrd", "elecswrd"], Some("垂直方向3格 斩击攻击"), &["vertical slash"]), Some(Tier::DisplayName));
        assert_eq!(Query::with_options("dlj", strict_name).match_item("电力剑", &["エレキソード", "ElecSwrd", "elecswrd"], None, &[]), None);
        assert_eq!(Query::with_options("电剑", strict_name).match_item("电力剑", &["エレキソード", "ElecSwrd", "elecswrd"], None, &[]), None);
        assert_eq!(Query::with_options("ElecSwrd", strict_name).match_item("电力剑", &["エレキソード", "ElecSwrd", "elecswrd"], None, &[]), None);
        assert_eq!(Query::with_options("斩击", strict_name).match_item("电力剑", &["エレキソード", "ElecSwrd", "elecswrd"], Some("垂直方向3格 斩击攻击"), &["vertical slash"]), None);

        // Strict + descriptions matches active-language description directly, but not pinyin or other-language descriptions.
        assert_eq!(Query::with_options("斩击", strict_desc).match_item("电力剑", &["エレキソード", "ElecSwrd", "elecswrd"], Some("垂直方向3格 斩击攻击"), &["vertical slash"]), Some(Tier::Description));
        assert_eq!(Query::with_options("zhanji", strict_desc).match_item("电力剑", &["エレキソード", "ElecSwrd", "elecswrd"], Some("垂直方向3格 斩击攻击"), &["vertical slash"]), None);
        assert_eq!(Query::with_options("slash", strict_desc).match_item("电力剑", &["エレキソード", "ElecSwrd", "elecswrd"], Some("垂直方向3格 斩击攻击"), &["vertical slash"]), None);
    }

    #[test]
    fn exe6_real_locales_cross_language_chip_search() {
        let content = saito_match::testing::exe6_content();
        let zh_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/exe6/locales/zh-Hans.toml");
        let zh = Arc::new(saito_content::locale::parse(&std::fs::read_to_string(&zh_path).unwrap(), "zh-Hans.toml").unwrap());
        let extra = vec![zh.clone()];
        let find_chip = |id: &str| {
            content
                .defs
                .chips
                .iter()
                .enumerate()
                .find(|(_, d)| saito_match::ids::local(&d.key) == id)
                .map(|(i, _)| ChipHandle(i as u16))
                .expect(id)
        };
        let antidmg = find_chip("antidmg");
        let antiswrd = find_chip("antiswrd");
        let fanfare = find_chip("fanfare");

        // Under zh-Hans UI, `kawarimi` / `カワリミ` / `AntiDamage` match `替身`,
        // `AntiSword` / `shirahadori` match `空手夺白刃`; description matching (`喇喇叭叭` / `llbb`) requires opt-in.
        let with_desc = SearchOptions { match_description: true, fuzzy_multilang: true };
        let zh_names = Names { content: &content, strings: Some(zh.as_ref()) };
        assert_eq!(zh_names.chip(antidmg), "替身");
        assert_eq!(Query::new("kawarimi").match_chip(&zh_names, &extra, antidmg), Some(Tier::OtherLanguage));
        assert_eq!(Query::new("カワリミ").match_chip(&zh_names, &extra, antidmg), Some(Tier::OtherLanguage));
        assert_eq!(Query::new("AntiDamage").match_chip(&zh_names, &extra, antidmg), Some(Tier::OtherLanguage));
        assert_eq!(Query::new("AntiSword").match_chip(&zh_names, &extra, antiswrd), Some(Tier::OtherLanguage));
        assert_eq!(Query::new("shirahadori").match_chip(&zh_names, &extra, antiswrd), Some(Tier::OtherLanguage));
        assert_eq!(Query::new("喇喇叭叭").match_chip(&zh_names, &extra, fanfare), None);
        assert_eq!(Query::with_options("喇喇叭叭", with_desc).match_chip(&zh_names, &extra, fanfare), Some(Tier::Description));
        assert_eq!(Query::with_options("llbb", with_desc).match_chip(&zh_names, &extra, fanfare), Some(Tier::Description));

        // Under ja UI, Chinese `替身` / `tishen` / `ts` match `カワリミ`,
        // and Chinese description `喇喇叭叭` / `llbb` match `ファンファーレ` only when `match_description` is enabled.
        let ja_names = Names { content: &content, strings: None };
        assert_eq!(ja_names.chip(antidmg), "カワリミ");
        assert_eq!(Query::new("kawarimi").match_chip(&ja_names, &extra, antidmg), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("替身").match_chip(&ja_names, &extra, antidmg), Some(Tier::OtherLanguage));
        assert_eq!(Query::new("tishen").match_chip(&ja_names, &extra, antidmg), Some(Tier::OtherLanguage));
        assert_eq!(Query::new("喇喇叭叭").match_chip(&ja_names, &extra, fanfare), None);
        assert_eq!(Query::with_options("喇喇叭叭", with_desc).match_chip(&ja_names, &extra, fanfare), Some(Tier::OtherDescription));
        assert_eq!(Query::with_options("llbb", with_desc).match_chip(&ja_names, &extra, fanfare), Some(Tier::OtherDescription));
    }

    #[test]
    fn exe3_search_bianhua_excludes_stage_chips_by_default_and_includes_with_desc_toggle() {
        let content = saito_match::testing::exe3_content();
        let zh_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/exe3/locales/zh-Hans.toml");
        let zh = Arc::new(saito_content::locale::parse(&std::fs::read_to_string(&zh_path).unwrap(), "zh-Hans.toml").unwrap());
        let extra = vec![zh.clone()];
        let find_chip = |id: &str| {
            content
                .defs
                .chips
                .iter()
                .enumerate()
                .find(|(_, d)| saito_match::ids::local(&d.key) == id)
                .map(|(i, _)| ChipHandle(i as u16))
                .expect(id)
        };
        let varswrd = find_chip("varswrd");
        let holypanl = find_chip("holypanl");
        let lavastge = find_chip("lavastge");
        let zh_names = Names { content: &content, strings: Some(zh.as_ref()) };

        // S-197 default: searching "变化" matches `变化剑` but NOT `神圣地面` / `岩浆战场`.
        let q_default = Query::new("变化");
        assert_eq!(q_default.match_chip(&zh_names, &extra, varswrd), Some(Tier::DisplayName));
        assert_eq!(q_default.match_chip(&zh_names, &extra, holypanl), None);
        assert_eq!(q_default.match_chip(&zh_names, &extra, lavastge), None);

        // When user enables `match_description`, `神圣地面` / `岩浆战场` match at Tier::Description.
        let q_desc = Query::with_options("变化", SearchOptions { match_description: true, fuzzy_multilang: true });
        assert_eq!(q_desc.match_chip(&zh_names, &extra, varswrd), Some(Tier::DisplayName));
        assert_eq!(q_desc.match_chip(&zh_names, &extra, holypanl), Some(Tier::Description));
        assert_eq!(q_desc.match_chip(&zh_names, &extra, lavastge), Some(Tier::Description));
    }

    #[test]
    fn zh_legacy_translation_aliases_match_names_pinyin_and_descriptions() {
        let with_desc = SearchOptions { match_description: true, fuzzy_multilang: true };
        let strict = SearchOptions { match_description: false, fuzzy_multilang: false };

        // `指节` → `铁拳` (Hanzi, subsequence, pinyin, and cross-language under ja UI).
        for q in ["指节", "流星指节", "流指", "lxzj", "zhijie"] {
            assert_eq!(Query::new(q).match_item("流星铁拳", &["メテオナックル", "MetrKnuk", "metrknuk"], None, &[]), Some(Tier::DisplayFuzzy), "zh UI query={q}");
            assert_eq!(Query::new(q).match_item("メテオナックル", &["流星铁拳", "MetrKnuk", "metrknuk"], None, &[]), Some(Tier::OtherLanguage), "ja UI query={q}");
        }
        assert_eq!(Query::with_options("指节", strict).match_item("流星铁拳", &["メテオナックル"], None, &[]), None);

        // `记录` → `圆木`.
        for q in ["记录", "滚动记录", "滚动记录1", "滚记", "gdjl"] {
            assert_eq!(Query::new(q).match_item("滚动圆木1", &["ローリングログ1", "RlngLog1", "rlnglog1"], None, &[]), Some(Tier::DisplayFuzzy), "query={q}");
        }

        // `型态` → `形态` (names and opt-in descriptions).
        assert_eq!(Query::new("型态").match_item("大师形态", &["マスタースタイル", "mstrstyl"], None, &[]), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("大师型态").match_item("大师形态", &["マスタースタイル", "mstrstyl"], None, &[]), Some(Tier::DisplayFuzzy));
        assert_eq!(
            Query::with_options("直升机型态", with_desc).match_item("旋翼人", &["ジャイロマン", "gyroman"], Some("变成直升机形态 向同一列的前方 进行爆击！！"), &[]),
            Some(Tier::Description)
        );
        assert_eq!(
            Query::with_options("流星指节", with_desc).match_item("迪欧", &["デューオ", "duo"], Some("降下无数的正义铁拳 流星铁拳！"), &[]),
            Some(Tier::Description)
        );

        // `钻椎` → `钻锥`.
        for q in ["钻椎", "钻椎臂", "集气钻椎"] {
            assert_eq!(Query::new(q).match_item("Ⓑ集气钻锥臂", &[], None, &[]), Some(Tier::DisplayFuzzy), "query={q}");
        }

        // `反安装` → `卸载`.
        for q in ["反安装", "反装", "faz", "fananzhuang"] {
            assert_eq!(Query::new(q).match_item("卸载", &["アンインストール", "Uninstll", "uninstll"], None, &[]), Some(Tier::DisplayFuzzy), "query={q}");
            assert_eq!(Query::new(q).match_item("アンインストール", &["卸载", "Uninstll", "uninstll"], None, &[]), Some(Tier::OtherLanguage), "ja UI query={q}");
        }

        // Verify against real EXE6 zh-Hans locale entries.
        let content = saito_match::testing::exe6_content();
        let zh_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/exe6/locales/zh-Hans.toml");
        let zh = Arc::new(saito_content::locale::parse(&std::fs::read_to_string(&zh_path).unwrap(), "zh-Hans.toml").unwrap());
        let extra = vec![zh.clone()];
        let zh_names = Names { content: &content, strings: Some(zh.as_ref()) };
        let find_chip = |id: &str| {
            content
                .defs
                .chips
                .iter()
                .enumerate()
                .find(|(_, d)| saito_match::ids::local(&d.key) == id)
                .map(|(i, _)| ChipHandle(i as u16))
                .expect(id)
        };
        let metrknuk = find_chip("metrknuk");
        let rlnglog1 = find_chip("rlnglog1");
        let drilarm = find_chip("drilarm");
        let uninstll = find_chip("uninstll");

        assert_eq!(zh_names.chip(metrknuk), "流星铁拳");
        assert_eq!(Query::new("指节").match_chip(&zh_names, &extra, metrknuk), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("流星指节").match_chip(&zh_names, &extra, metrknuk), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("记录").match_chip(&zh_names, &extra, rlnglog1), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("滚动记录").match_chip(&zh_names, &extra, rlnglog1), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("钻椎").match_chip(&zh_names, &extra, drilarm), Some(Tier::DisplayFuzzy));
        assert_eq!(Query::new("反安装").match_chip(&zh_names, &extra, uninstll), Some(Tier::DisplayFuzzy));
    }
}
