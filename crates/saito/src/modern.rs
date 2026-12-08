//! App-level localization and UI formatting helpers for Modern Mode presets.

use crate::games::Names;
use crate::shell::Shell;
use saito_frontend::modern::{Preset, format_steps_arrows};

fn lang_slot(code: &str) -> usize {
    match code {
        "zh-Hans" => 1,
        "ja" => 2,
        "ko" => 3,
        _ => 0,
    }
}

fn fallback_chip_name(key: &str, code: &str) -> &'static str {
    let table: Option<[&'static str; 4]> = match key {
        "varswrd" => Some(["VarSwrd", "变化剑", "バリアブルソード", "배리어블소드"]),
        "neovari" => Some(["NeoVari", "NEO变化", "ネオバリアブル", "네오배리어블"]),
        "brnzfist" => Some(["BrnzFist", "青铜铁拳", "ブロンズフィスト", "브론즈피스트"]),
        "silvfist" => Some(["SilvFist", "白银铁拳", "シルバーフィスト", "실버피스트"]),
        "goldfist" => Some(["GoldFist", "黄金铁拳", "ゴールドフィスト", "골드피스트"]),
        "gutpunch" => Some(["GutPunch", "气力拳", "ガッツパンチ", "거츠펀치"]),
        "gutstrgt" => Some(["GutStrgt", "气力直拳", "ガッツストレート", "거츠스트레이트"]),
        "gutimpct" => Some(["GutImpct", "气力冲击", "ガッツインパクト", "거츠임팩트"]),
        _ => None,
    };
    table.map_or("", |row| row[lang_slot(code)])
}

fn localized_move_name(key: &str, code: &str) -> &'static str {
    let table: Option<[&'static str; 4]> = match key {
        "longswrd" => Some(["LongSwrd", "长剑", "ロングソード", "롱소드"]),
        "ftrsword" => Some(["FtrSword", "斗士剑", "ファイターソード", "파이터소드"]),
        "wideswrd" => Some(["WideSwrd", "宽剑", "ワイドソード", "와이드소드"]),
        "lifeswrd" => Some(["LifeSwrd", "梦之剑", "ドリームソード", "드림소드"]),
        "sonicbom" => Some(["SonicBom", "音速爆击", "ソニックブーム", "소닉붐"]),
        "elemsonic" => Some(["ElemSonic", "元素音速波", "エレメンタルソニック", "엘리멘탈 소닉"]),
        "crosswrd" => Some(["CrossSwrd", "十字剑", "クロスソード", "크로스소드"]),
        "sprsonic" => Some(["SprSonic", "超级音速", "スーパーソニック", "슈퍼소닉"]),
        "dbldream" => Some(["DblDream", "双重梦幻", "ダブルドリーム", "더블드림"]),
        _ => None,
    };
    table.map_or("", |row| row[lang_slot(code)])
}

fn chip_name(shell: &Shell, preset: &Preset) -> String {
    if let Some(ready) = shell.games.ready(preset.game)
        && let Some(handle) = ready.content().defs.chip_by_key(preset.chip_key)
    {
        let graphics = ready.graphics(shell.i18n.code);
        let names = Names::of(ready.content(), &graphics);
        return names.chip(handle);
    }
    let fallback = fallback_chip_name(preset.chip_key, shell.i18n.code);
    if fallback.is_empty() { preset.chip_key.to_string() } else { fallback.to_string() }
}

/// Compact localized preset title without step arrows (e.g. `"VarSwrd · LifeSwrd"` or `"GoldFist"`).
pub fn preset_short_label(shell: &Shell, preset: &Preset) -> String {
    let chip = chip_name(shell, preset);
    if preset.move_key == preset.chip_key {
        chip
    } else {
        let mv = localized_move_name(preset.move_key, shell.i18n.code);
        let mv = if mv.is_empty() { preset.move_key } else { mv };
        format!("{chip} · {mv}")
    }
}

/// Full localized preset label including step arrows (e.g. `"VarSwrd · LifeSwrd (↓ ↙ ← ↙ ↓)"`).
pub fn preset_label(shell: &Shell, preset: &Preset) -> String {
    let base = preset_short_label(shell, preset);
    let arrows = format_steps_arrows(preset.steps);
    format!("{base} ({arrows})")
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_frontend::modern::{preset_by_id, presets_for_game};

    #[test]
    fn move_and_fallback_chip_names_resolve_across_all_languages() {
        for p in saito_frontend::modern::PRESETS {
            for code in ["en", "zh-Hans", "ja", "ko"] {
                assert!(!fallback_chip_name(p.chip_key, code).is_empty(), "{} missing chip fallback for {code}", p.id);
                if p.move_key != p.chip_key {
                    assert!(!localized_move_name(p.move_key, code).is_empty(), "{} missing move name for {code}", p.id);
                }
            }
        }
        assert_eq!(localized_move_name("elemsonic", "zh-Hans"), "元素音速波");
        assert!(preset_by_id("exe3/varswrd-elemsonic").is_some());
        assert_eq!(presets_for_game("exe3").len(), 9);
    }
}
