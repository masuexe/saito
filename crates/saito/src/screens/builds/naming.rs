//! Quick build naming & template assistant (C + D hybrid).
//!
//! Extracts live facts from the open build (HP, lead navi, ruleset, top folder codes, regular chip,
//! and local date) and renders curated templates, toggleable field blocks, and custom placeholder
//! formats using a shared separator.

use crate::builds::store;
use crate::screens::builds::editor::Draft;
use crate::shell::Shell;
use saito_match::build;
use std::collections::BTreeMap;

/// Separator between tokens/blocks in generated build names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum NameSep {
    #[default]
    Space,
    Dot,
    Dash,
    Underscore,
}

impl NameSep {
    pub const ALL: [NameSep; 4] = [NameSep::Space, NameSep::Dot, NameSep::Dash, NameSep::Underscore];

    pub fn as_str(self) -> &'static str {
        match self {
            NameSep::Space => " ",
            NameSep::Dot => "·",
            NameSep::Dash => "-",
            NameSep::Underscore => "_",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "·" => NameSep::Dot,
            "-" => NameSep::Dash,
            "_" => NameSep::Underscore,
            _ => NameSep::Space,
        }
    }

    pub fn index(self) -> usize {
        match self {
            NameSep::Space => 0,
            NameSep::Dot => 1,
            NameSep::Dash => 2,
            NameSep::Underscore => 3,
        }
    }

    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).copied().unwrap_or_default()
    }
}

/// Default custom placeholder format persisted in settings.
pub const DEFAULT_CUSTOM_FORMAT: &str = "{navi} {hp}HP {date}";

/// Live facts extracted from the open build for naming templates.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BuildFacts {
    pub hp: i32,
    pub navi: String,
    pub ruleset: String,
    pub codes: String,
    pub reg: String,
    /// Compact `MMdd` local date (e.g. `1208`).
    pub date: String,
    /// Full `YYYY-MM-DD` local date (e.g. `2026-12-08`).
    pub date_full: String,
}

impl BuildFacts {
    /// Extract live naming facts from the current editor `draft` in the active UI language.
    pub fn from_draft(shell: &Shell, draft: &mut Draft) -> Self {
        let now = chrono::Local::now();
        let date = now.format("%m%d").to_string();
        let date_full = now.format("%Y-%m-%d").to_string();
        let content = draft.content().clone();
        let side = draft.side().clone();
        let hp = draft.checked.overview(&content, &side).map_or(0, |o| o.hp.value);
        let (ruleset, _) = draft.ruleset_shown(shell);
        let navi_handle = side.navi(&content);
        let folder = side.folder(&content);

        let (navi, reg) = draft.with_words(shell, |words| {
            let navi = words.names.navi(navi_handle);
            let reg = folder
                .chips
                .iter()
                .enumerate()
                .find_map(|(i, slot)| {
                    let chip = (*slot)?;
                    (build::mark(&folder, i) == Some(build::Mark::Regular)).then(|| words.names.chip(chip.id))
                })
                .unwrap_or_default();
            (navi, reg)
        });

        let codes = if draft.kit.has_chip_codes() { top_folder_codes(&folder) } else { String::new() };
        Self { hp, navi, ruleset, codes, reg, date, date_full }
    }
}

/// Summarize the folder's dominant chip codes (up to 2 non-`*` codes, plus `*` if only 1 letter code
/// exists alongside wildcard chips), e.g. `A/B`, `S/*`, or `*`.
fn top_folder_codes(folder: &saito_match::Folder) -> String {
    let mut counts: BTreeMap<char, usize> = BTreeMap::new();
    let mut stars = 0usize;
    for chip in folder.chips.iter().flatten() {
        let ch = chip.code.letter();
        if ch == '*' {
            stars += 1;
        } else {
            *counts.entry(ch).or_insert(0) += 1;
        }
    }
    if counts.is_empty() {
        return if stars > 0 { "*".to_string() } else { String::new() };
    }
    let mut sorted: Vec<(char, usize)> = counts.into_iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut picked: Vec<char> = sorted.into_iter().take(2).map(|(c, _)| c).collect();
    if picked.len() == 1 && stars > 0 {
        picked.push('*');
    }
    picked.into_iter().map(|c| c.to_string()).collect::<Vec<_>>().join("/")
}

/// A single dynamic naming token/block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Hp,
    Date,
    Navi,
    Ruleset,
    Codes,
    Reg,
}

impl TokenKind {
    /// Order shown in the quick-append bar (D) and block toggles (C).
    pub const ALL: [TokenKind; 6] = [
        TokenKind::Hp,
        TokenKind::Date,
        TokenKind::Navi,
        TokenKind::Ruleset,
        TokenKind::Codes,
        TokenKind::Reg,
    ];

    pub fn from_index(i: usize) -> Option<Self> {
        Self::ALL.get(i).copied()
    }

    /// Rendered token value for `facts` (None when the build has no value for this token).
    pub fn value(self, facts: &BuildFacts) -> Option<String> {
        match self {
            TokenKind::Hp => (facts.hp > 0).then(|| format!("{}HP", facts.hp)),
            TokenKind::Date => (!facts.date.is_empty()).then(|| facts.date.clone()),
            TokenKind::Navi => (!facts.navi.is_empty()).then(|| facts.navi.clone()),
            TokenKind::Ruleset => (!facts.ruleset.is_empty()).then(|| facts.ruleset.clone()),
            TokenKind::Codes => (!facts.codes.is_empty()).then(|| facts.codes.clone()),
            TokenKind::Reg => (!facts.reg.is_empty()).then(|| facts.reg.clone()),
        }
    }

    /// Rendered value when assembled as a template/block (brackets ruleset for readability).
    pub fn block_value(self, facts: &BuildFacts) -> Option<String> {
        match self {
            TokenKind::Ruleset => (!facts.ruleset.is_empty()).then(|| format!("[{}]", facts.ruleset)),
            other => other.value(facts),
        }
    }
}

/// Built-in curated naming templates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresetKind {
    Standard,
    Tournament,
    Folder,
    Snapshot,
}

impl PresetKind {
    pub const ALL: [PresetKind; 4] = [
        PresetKind::Standard,
        PresetKind::Tournament,
        PresetKind::Folder,
        PresetKind::Snapshot,
    ];

    // Without codes the Folder template is identical to Snapshot.
    pub fn available(has_codes: bool) -> impl Iterator<Item = (usize, Self)> {
        Self::ALL.into_iter().enumerate().filter(move |&(_, preset)| has_codes || preset != Self::Folder)
    }

    pub fn blocks(self) -> &'static [TokenKind] {
        match self {
            PresetKind::Standard => &[TokenKind::Navi, TokenKind::Hp, TokenKind::Date],
            PresetKind::Tournament => &[TokenKind::Ruleset, TokenKind::Navi, TokenKind::Hp],
            PresetKind::Folder => &[TokenKind::Codes, TokenKind::Hp, TokenKind::Date],
            PresetKind::Snapshot => &[TokenKind::Hp, TokenKind::Date],
        }
    }

    pub fn render(self, facts: &BuildFacts, sep: NameSep) -> String {
        join_blocks(self.blocks(), facts, sep)
    }
}

/// Join `blocks` into a cleaned build name using `sep`.
pub fn join_blocks(blocks: &[TokenKind], facts: &BuildFacts, sep: NameSep) -> String {
    let parts: Vec<String> = blocks.iter().filter_map(|b| b.block_value(facts)).collect();
    store::clean_name(&parts.join(sep.as_str()))
}

/// Append `token` to `current` using `sep`, avoiding duplicate separators and honoring `NAME_LENGTH`.
pub fn append_token(current: &str, token: &str, sep: NameSep) -> String {
    let token = token.trim();
    if token.is_empty() {
        return store::clean_name(current);
    }
    let trimmed = current.trim_end();
    if trimmed.is_empty() {
        return store::clean_name(token);
    }
    let s = sep.as_str();
    let joined = if trimmed.ends_with(s) {
        format!("{trimmed}{token}")
    } else {
        format!("{trimmed}{s}{token}")
    };
    store::clean_name(&joined)
}

/// Expand a custom placeholder format string (`{navi}`, `{hp}`, `{date}`, `{date_full}`, `{ruleset}`,
/// `{codes}`, `{reg}`) against `facts`.
pub fn format_custom(template: &str, facts: &BuildFacts) -> String {
    let out = template
        .replace("{navi}", &facts.navi)
        .replace("{hp}", &facts.hp.to_string())
        .replace("{date_full}", &facts.date_full)
        .replace("{date}", &facts.date)
        .replace("{ruleset}", &facts.ruleset)
        .replace("{codes}", &facts.codes)
        .replace("{reg}", &facts.reg);
    // Collapse any accidental double spaces when an optional token (e.g. `{codes}`) is empty.
    let collapsed = out.split_whitespace().collect::<Vec<_>>().join(" ");
    store::clean_name(&collapsed)
}

/// Active presentation layer for the C + D hybrid helper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelperMode {
    /// Layer D: compact dropdown anchored under the header build name field.
    Popup,
    /// Layer C: full `DialogFrame` with block toggles, custom placeholder, and gamepad navigation.
    Dialog,
}

/// Open state of the build naming helper in `Editor`.
pub struct NameHelperState {
    pub mode: HelperMode,
    pub facts: BuildFacts,
    pub sep: NameSep,
    /// Live editable draft text in Layer C's dialog.
    pub draft_name: String,
    /// Active block toggles in Layer C's dialog.
    pub blocks: Vec<TokenKind>,
    /// Custom placeholder template in Layer C's dialog.
    pub custom_fmt: String,
}

impl NameHelperState {
    pub fn open(mode: HelperMode, facts: BuildFacts, current_name: &str, sep: NameSep, custom_fmt: String) -> Self {
        let blocks = PresetKind::Standard.blocks().to_vec();
        let draft_name = if current_name.trim().is_empty() {
            join_blocks(&blocks, &facts, sep)
        } else {
            store::clean_name(current_name)
        };
        Self { mode, facts, sep, draft_name, blocks, custom_fmt }
    }

    pub fn toggle_block(&mut self, token: TokenKind) {
        if let Some(pos) = self.blocks.iter().position(|&t| t == token) {
            self.blocks.remove(pos);
        } else {
            self.blocks.push(token);
        }
        self.draft_name = join_blocks(&self.blocks, &self.facts, self.sep);
    }

    pub fn apply_preset_to_draft(&mut self, preset: PresetKind) {
        self.blocks = preset.blocks().to_vec();
        self.draft_name = preset.render(&self.facts, self.sep);
    }

    pub fn set_sep(&mut self, sep: NameSep) {
        self.sep = sep;
        if self.mode == HelperMode::Dialog && !self.blocks.is_empty() {
            self.draft_name = join_blocks(&self.blocks, &self.facts, self.sep);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_facts() -> BuildFacts {
        BuildFacts {
            hp: 2400,
            navi: "格雷加".into(),
            ruleset: "大师组".into(),
            codes: "A/B".into(),
            reg: "隐身".into(),
            date: "1208".into(),
            date_full: "2026-12-08".into(),
        }
    }

    #[test]
    fn games_without_codes_offer_snapshot_instead_of_a_duplicate_folder_preset() {
        assert_eq!(PresetKind::available(false).nth(2), Some((3, PresetKind::Snapshot)));
        assert_eq!(PresetKind::available(true).nth(2), Some((2, PresetKind::Folder)));
    }

    #[test]
    fn presets_render_with_all_separators() {
        let f = sample_facts();
        assert_eq!(PresetKind::Standard.render(&f, NameSep::Space), "格雷加 2400HP 1208");
        assert_eq!(PresetKind::Standard.render(&f, NameSep::Dot), "格雷加·2400HP·1208");
        assert_eq!(PresetKind::Tournament.render(&f, NameSep::Dash), "[大师组]-格雷加-2400HP");
        assert_eq!(PresetKind::Snapshot.render(&f, NameSep::Underscore), "2400HP_1208");
    }

    #[test]
    fn append_token_avoids_duplicate_separator_and_respects_limit() {
        assert_eq!(append_token("", "2400HP", NameSep::Space), "2400HP");
        assert_eq!(append_token("测试用", "2400HP", NameSep::Space), "测试用 2400HP");
        assert_eq!(append_token("测试用·", "1208", NameSep::Dot), "测试用·1208");
        assert_eq!(append_token("测试用", "1208", NameSep::Dash), "测试用-1208");
        let long = "a".repeat(store::NAME_LENGTH);
        assert_eq!(append_token(&long, "2400HP", NameSep::Space).chars().count(), store::NAME_LENGTH);
    }

    #[test]
    fn custom_format_expands_placeholders_and_collapses_empty() {
        let mut f = sample_facts();
        assert_eq!(format_custom("{navi} {hp}HP {date}", &f), "格雷加 2400HP 1208");
        assert_eq!(format_custom("[{ruleset}]_{codes}_{date_full}", &f), "[大师组]_A/B_2026-12-08");
        f.codes.clear();
        assert_eq!(format_custom("{navi} {codes} {hp}HP", &f), "格雷加 2400HP");
    }

    #[test]
    fn block_toggle_rebuilds_draft_and_switches_separator() {
        let mut state = NameHelperState::open(HelperMode::Dialog, sample_facts(), "测试用", NameSep::Space, DEFAULT_CUSTOM_FORMAT.into());
        assert_eq!(state.draft_name, "测试用");
        state.toggle_block(TokenKind::Ruleset);
        assert_eq!(state.draft_name, "格雷加 2400HP 1208 [大师组]");
        state.set_sep(NameSep::Dot);
        assert_eq!(state.draft_name, "格雷加·2400HP·1208·[大师组]");
        state.toggle_block(TokenKind::Date);
        assert_eq!(state.draft_name, "格雷加·2400HP·[大师组]");
    }
}
