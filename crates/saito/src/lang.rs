//! The languages (docs/app.md §3): the app's own strings come from the catalogs bundled into the UI (`saito-ui`'s
//! `build.rs`: Slint's `@tr`), and the content's names from its strings tables (its locales), in the same
//! language (with Korean battle strings falling back to Japanese `ja`). Only CJK languages (`zh-Hans`, `ja`,
//! `ko`) are bundled; the default fallback is `zh-Hans`.

pub use saito_ui::LANGUAGES;

/// The fallback language when a system locale or setting doesn't match any bundled CJK language.
pub const DEFAULT: &str = "zh-Hans";

/// The languages Settings offers while `shown` is the one shown.
pub fn offered(_shown: &str) -> Vec<(&'static str, &'static str)> {
    LANGUAGES.to_vec()
}

/// The language the system asks for, if it is bundled (`zh*` -> `zh-Hans`, `ja*` -> `ja`, `ko*` -> `ko`), else
/// [`DEFAULT`] (`zh-Hans`).
pub fn system() -> &'static str {
    of_locale(&sys_locale::get_locale().unwrap_or_default())
}

fn of_locale(wanted: &str) -> &'static str {
    let primary = wanted.split(['-', '_', '.', '@']).next().unwrap_or("").to_ascii_lowercase();
    let code = match primary.as_str() {
        "zh" => "zh-Hans",
        "ja" => "ja",
        "ko" => "ko",
        _ => DEFAULT,
    };
    bundled(code).unwrap_or(DEFAULT)
}

/// The bundled language of code `code`, if there is one.
pub fn bundled(code: &str) -> Option<&'static str> {
    LANGUAGES.iter().map(|(c, _)| *c).find(|c| *c == code)
}

/// The first language shown: `SAITO_LANG`/`SAITO_LANG`'s, else the settings', else the system's.
pub fn initial(kept: Option<&str>) -> &'static str {
    let asked = std::env::var("SAITO_LANG").ok().or_else(|| std::env::var("SAITO_LANG").ok());
    first(asked.as_deref(), kept)
}

fn first(asked: Option<&str>, kept: Option<&str>) -> &'static str {
    asked.and_then(bundled).or_else(|| kept.and_then(bundled)).unwrap_or_else(system)
}

/// A language's writing rules, made once when it is chosen: its code, its capitals and its lists.
pub struct I18n {
    /// The language's code.
    pub code: &'static str,
    language: icu_locale_core::LanguageIdentifier,
    caps: icu_casemap::CaseMapperBorrowed<'static>,
    lists: icu_list::ListFormatter,
}

impl I18n {
    /// The rules of the language `code`.
    pub fn new(code: &'static str) -> I18n {
        use icu_list::options::{ListFormatterOptions, ListLength};
        let language = code.parse::<icu_locale_core::LanguageIdentifier>().unwrap_or(icu_locale_core::LanguageIdentifier::UNKNOWN);
        // CLDR's "and" list at its narrow length: it has no "and" before the last ("A, B, C", "A、B、C").
        let narrow = ListFormatterOptions::default().with_length(ListLength::Narrow);
        // (The data built in has every language's lists, and the one every language shares under them.)
        let lists = icu_list::ListFormatter::try_new_and((&language).into(), narrow).expect("the lists' data is built in");
        I18n { code, language, caps: icu_casemap::CaseMapper::new(), lists }
    }

    /// `text` in capitals by the language's rules (Unicode's).
    pub fn upper(&self, text: &str) -> String {
        self.caps.uppercase_to_string(text, &self.language).into_owned()
    }

    /// `items` one after the other by the language's own separator.
    pub fn list<S: AsRef<str>>(&self, items: &[S]) -> String {
        self.lists.format(items.iter().map(AsRef::as_ref)).to_string()
    }
}

/// Show the app in the language `code`: its rules made (`I18n`) and given to the UI's `I18n`, then its
/// strings from its catalog.
pub fn select(ui: &saito_ui::AppWindow, code: &'static str) -> std::rc::Rc<I18n> {
    use slint::ComponentHandle;
    let i18n = std::rc::Rc::new(I18n::new(code));
    let rules = i18n.clone();
    let ui_i18n = ui.global::<saito_ui::I18n>();
    ui_i18n.on_uppercased(move |text| rules.upper(&text).into());
    let rules = i18n.clone();
    ui_i18n.on_joined(move |items| rules.list(&slint::Model::iter(&items).collect::<Vec<_>>()).into());
    let _ = slint::select_bundled_translation(code);
    let theme = ui.global::<saito_ui::Theme>();
    theme.set_cjk(cjk(code));
    theme.set_body_face(saito_render::vfont::Cut::of(code).family().into());
    theme.set_cjk_display(display_face(code).into());
    ui_i18n.set_language(ui_i18n.get_language().wrapping_add(1));
    i18n
}

/// Whether `code`'s script is CJK (every bundled language is CJK: `zh-Hans`, `ja`, `ko`).
pub fn cjk(code: &str) -> bool {
    matches!(code, "ja" | "zh-Hans" | "ko")
}

/// The display face of a CJK language: Corporate Logo for Japanese; for Chinese and Korean, the body's family
/// at its heaviest (Noto Sans SC, Noto Sans KR).
pub fn display_face(code: &str) -> &'static str {
    match code {
        "zh-Hans" | "ko" => saito_render::vfont::Cut::of(code).family(),
        _ => "Corporate Logo ver3",
    }
}

/// Give the UI the bundled Noto Sans CJK (JP, SC, KR) as `body-face` and fallbacks for hanzi, kana, and
/// hangul, plus M PLUS 1 Code (`mono`).
pub fn register_fonts() {
    use saito_render::vfont::Cut;
    use slint::fontique_011::fontique;
    let mut collection = slint::fontique_011::shared_collection();
    let mut families = Vec::new();
    for cut in [Cut::Japanese, Cut::Simplified, Cut::Korean] {
        let blob = fontique::Blob::new(std::sync::Arc::new(cut.data()));
        families.extend(collection.register_fonts(blob, None).into_iter().map(|(family, _)| family));
    }
    for script in ["Hani", "Hira", "Kana", "Hang"] {
        collection.append_fallbacks(fontique::FallbackKey::new(fontique::Script::from_str_unchecked(script), None), families.iter().copied());
    }
    collection.register_fonts(fontique::Blob::new(std::sync::Arc::new(saito_render::bundled::m_plus_1_code())), None);
}

/// The language's own name.
pub fn name(code: &str) -> &'static str {
    LANGUAGES.iter().find(|(c, _)| *c == code).map_or("简体中文", |(_, n)| n)
}

/// The language after (or before) `code` in the list Settings offers, around from its end.
pub fn step(code: &str, by: i32) -> &'static str {
    let list = offered(code);
    let at = list.iter().position(|(c, _)| *c == code).unwrap_or(0) as i32;
    list[(at + by).rem_euclid(list.len() as i32) as usize].0
}

/// Concrete in-battle behavior description for EXE3 and EXE4 bugs by `(game, bug_key, level, lang)` (`S-154`).
/// Every level mapping matches `content/exe3/rules/navicust/init.luau`, `content/exe4/rules/navicust/init.luau`,
/// `content/exe4/rules/navicust/programs.luau`, `content/exe3/rules/effects.luau`, `content/exe4/rules/effects.luau`,
/// and `crates/saito-battle/src/kinds/player/{idle.rs, actions/movement.rs}` verbatim.
pub fn bug_description(game: &str, key: &str, level: u32, lang: &str) -> Option<&'static str> {
    if !matches!(game, "exe3" | "exe4") {
        return None;
    }
    let lv = level.clamp(1, 3);
    let zh = match (key, lv) {
        ("move", 1) => "开局混乱",
        ("move", 2) => "战斗中强制前进",
        ("move", 3) => "战斗中强制后退",
        ("hp", 1) => "战斗中HP缓慢减少",
        ("hp", 2) => "战斗中HP中速减少",
        ("hp", 3) => "战斗中HP高速减少",
        ("custom", 1) => "改装画面HP缓慢减少",
        ("custom", 2) => "改装画面HP中速减少",
        ("custom", 3) => "改装画面HP高速减少",
        ("panel", 1) if game == "exe3" => "开局己方地面为裂缝",
        ("panel", 2 | 3) if game == "exe3" => "开局己方地面为毒沼",
        ("panel", 1) => "移动后地面变为裂缝",
        ("panel", 2) => "移动后地面变为空洞",
        ("panel", 3) => "移动后地面变为毒沼",
        ("gauge", _) if game == "exe3" => "改装计量表变慢",
        ("buster", 1) => "洛克炮25%概率空枪",
        ("buster", 2) => "洛克炮50%概率空枪",
        ("buster", 3) => "洛克炮62.5%概率空枪",
        ("support", _) => "支援程序失效",
        ("auto_chip", _) if game == "exe3" => "战斗中自动连续使用芯片",
        ("panel_trail", _) if game == "exe3" => "移动后地面变为毒沼",
        ("custom_down", _) if game == "exe3" => "选卡数-1",
        ("weapon", 1) => "集气射击变为石头方块",
        ("weapon", 2) => "集气射击变为泡沫",
        ("weapon", 3) => "集气射击变为挑衅",
        ("hub", _) => "基础最大HP减半",
        ("encounter", _) => "对战中无效果",
        ("result", _) => "对战中无效果",
        _ => return None,
    };
    let ja = match (key, lv) {
        ("move", 1) => "開始時こんらん",
        ("move", 2) => "戦闘中自動で前進",
        ("move", 3) => "戦闘中自動で後退",
        ("hp", 1) => "バトル中HP減少・小",
        ("hp", 2) => "バトル中HP減少・中",
        ("hp", 3) => "バトル中HP減少・大",
        ("custom", 1) => "カスタム中HP減少・小",
        ("custom", 2) => "カスタム中HP減少・中",
        ("custom", 3) => "カスタム中HP減少・大",
        ("panel", 1) if game == "exe3" => "開始時自エリアがヒビ",
        ("panel", 2 | 3) if game == "exe3" => "開始時自エリアが毒沼",
        ("panel", 1) => "移動後パネルがヒビに",
        ("panel", 2) => "移動後パネルが穴に",
        ("panel", 3) => "移動後パネルが毒沼に",
        ("gauge", _) if game == "exe3" => "カスタムゲージが遅くなる",
        ("buster", 1) => "バスター25%で空撃ち",
        ("buster", 2) => "バスター50%で空撃ち",
        ("buster", 3) => "バスター62.5%で空撃ち",
        ("support", _) => "サポート無効化",
        ("auto_chip", _) if game == "exe3" => "バトル中チップを自動で連続使用",
        ("panel_trail", _) if game == "exe3" => "移動後パネルが毒沼に",
        ("custom_down", _) if game == "exe3" => "カスタム画面のチップ数-1",
        ("weapon", 1) => "チャージが岩に変化",
        ("weapon", 2) => "チャージが泡に変化",
        ("weapon", 3) => "チャージが挑発に変化",
        ("hub", _) => "基本最大HPが半減",
        ("encounter", _) => "対戦中は効果なし",
        ("result", _) => "対戦中は効果なし",
        _ => return None,
    };
    let ko = match (key, lv) {
        ("move", 1) => "시작 시 혼란",
        ("move", 2) => "전투 중 자동 전진",
        ("move", 3) => "전투 중 자동 후퇴",
        ("hp", 1) => "전투 중 HP 감소(느림)",
        ("hp", 2) => "전투 중 HP 감소(보통)",
        ("hp", 3) => "전투 중 HP 감소(빠름)",
        ("custom", 1) => "커스텀 중 HP 감소(느림)",
        ("custom", 2) => "커스텀 중 HP 감소(보통)",
        ("custom", 3) => "커스텀 중 HP 감소(빠름)",
        ("panel", 1) if game == "exe3" => "시작 시 아군 패널에 금",
        ("panel", 2 | 3) if game == "exe3" => "시작 시 아군 패널이 독늪",
        ("panel", 1) => "이동 후 패널에 금",
        ("panel", 2) => "이동 후 패널 파괴",
        ("panel", 3) => "이동 후 패널이 독늪",
        ("gauge", _) if game == "exe3" => "커스텀 게이지 저하",
        ("buster", 1) => "버스터 25% 공탄",
        ("buster", 2) => "버스터 50% 공탄",
        ("buster", 3) => "버스터 62.5% 공탄",
        ("support", _) => "서포트 무효화",
        ("auto_chip", _) if game == "exe3" => "전투 중 칩 자동 연속 사용",
        ("panel_trail", _) if game == "exe3" => "이동 후 패널이 독늪",
        ("custom_down", _) if game == "exe3" => "커스텀 칩 수 -1",
        ("weapon", 1) => "차지가 바위로 변화",
        ("weapon", 2) => "차지가 거품으로 변화",
        ("weapon", 3) => "차지가 도발로 변화",
        ("hub", _) => "기본 최대 HP 절반",
        ("encounter", _) => "대전 중 효과 없음",
        ("result", _) => "대전 중 효과 없음",
        _ => return None,
    };
    let en = match (key, lv) {
        ("move", 1) => "Start confused",
        ("move", 2) => "Auto-step forward",
        ("move", 3) => "Auto-step back",
        ("hp", 1) => "Battle HP drain (slow)",
        ("hp", 2) => "Battle HP drain (med)",
        ("hp", 3) => "Battle HP drain (fast)",
        ("custom", 1) => "Custom HP drain (slow)",
        ("custom", 2) => "Custom HP drain (med)",
        ("custom", 3) => "Custom HP drain (fast)",
        ("panel", 1) if game == "exe3" => "Own panels start cracked",
        ("panel", 2 | 3) if game == "exe3" => "Own panels start poison",
        ("panel", 1) => "Panels crack on step",
        ("panel", 2) => "Panels break on step",
        ("panel", 3) => "Panels turn poison on step",
        ("gauge", _) if game == "exe3" => "Custom gauge slows down",
        ("buster", 1) => "25% buster misfire",
        ("buster", 2) => "50% buster misfire",
        ("buster", 3) => "62.5% buster misfire",
        ("support", _) => "Support programs disabled",
        ("auto_chip", _) if game == "exe3" => "Auto-uses chips continuously",
        ("panel_trail", _) if game == "exe3" => "Panels turn poison on step",
        ("custom_down", _) if game == "exe3" => "Custom hand -1",
        ("weapon", 1) => "Charge shot becomes RockCube",
        ("weapon", 2) => "Charge shot becomes Bubble",
        ("weapon", 3) => "Charge shot becomes Taunt",
        ("hub", _) => "Base max HP halved",
        ("encounter", _) => "No battle effect",
        ("result", _) => "No battle effect",
        _ => return None,
    };
    Some(match lang {
        "zh-Hans" => zh,
        "ja" => ja,
        "ko" => ko,
        _ => en,
    })
}

/// Append a parenthetical note using locale-appropriate parentheses (`S-154`, `S-273`).
pub fn format_parens(base: &str, inner: &str, lang: &str) -> String {
    match lang {
        "zh-Hans" | "ja" => format!("{base}（{inner}）"),
        _ => format!("{base} ({inner})"),
    }
}

/// Join a label and value with a locale-appropriate colon (`S-273`).
pub fn format_colon(label: &str, value: &str, lang: &str) -> String {
    match lang {
        "zh-Hans" | "ja" => format!("{label}：{value}"),
        _ => format!("{label}: {value}"),
    }
}

/// Format the EXE5/EXE6 buster blank bug's charged-shot ("crit") odds out of 16 (`S-395`).
pub fn buster_crit_note(charged: u32, lang: &str) -> String {
    match lang {
        "zh-Hans" => format!("暴击率{charged}/16"),
        "ja" => format!("チャージショット{charged}/16"),
        "ko" => format!("차지 샷 {charged}/16"),
        _ => format!("Charge shot {charged}/16"),
    }
}

/// Append a parenthetical note to a bug label using locale-appropriate parentheses (`S-154`).
pub fn format_bug_with_note(base: &str, note: Option<&str>, lang: &str) -> String {
    match note {
        Some(n) if !n.is_empty() => format_parens(base, n, lang),
        _ => base.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only CJK languages (`zh-Hans`, `ja`, `ko`) are bundled; English, Traditional Chinese, and
    /// pseudo-locales are absent.
    #[test]
    fn only_cjk_languages_are_bundled() {
        let codes: Vec<&str> = LANGUAGES.iter().map(|(c, _)| *c).collect();
        assert_eq!(codes, ["zh-Hans", "ja", "ko"]);
        assert!(bundled("en").is_none());
        assert!(bundled("zh-Hant").is_none());
        assert!(bundled("pseudo").is_none());
        assert_eq!(name("zh-Hans"), "简体中文");
        assert_eq!(name("ja"), "日本語");
        assert_eq!(name("ko"), "한국어");
    }

    /// Capitals and lists follow ICU rules for each CJK language.
    #[test]
    fn capitals_and_lists_by_language() {
        let (zh, ja, ko) = (I18n::new("zh-Hans"), I18n::new("ja"), I18n::new("ko"));
        assert_eq!(zh.upper("ab"), "AB");
        assert_eq!(ja.upper("ファイルを表示"), "ファイルを表示");
        assert_eq!(ko.upper("saito"), "SAITO");
        assert_eq!(ja.list(&["スーパーアーマー", "エアシューズ"]), "スーパーアーマー、エアシューズ");
        assert_eq!(zh.list(&["超级盔甲", "浮空鞋"]), "超级盔甲、浮空鞋");
        assert_eq!(ko.list(&["A", "B", "C"]), "A, B 및 C");
    }

    /// The system's locale maps to `zh-Hans`, `ja`, or `ko`, defaulting to `zh-Hans` for non-CJK locales.
    #[test]
    fn the_systems_language() {
        assert_eq!(of_locale("zh-CN"), "zh-Hans");
        assert_eq!(of_locale("zh-TW"), "zh-Hans");
        assert_eq!(of_locale("zh-Hant-HK"), "zh-Hans");
        assert_eq!(of_locale("zh"), "zh-Hans");
        assert_eq!(of_locale("ja-JP"), "ja");
        assert_eq!(of_locale("ko-KR"), "ko");
        assert_eq!(of_locale("en-US"), DEFAULT);
        assert_eq!(of_locale("fr-FR"), DEFAULT);
        assert_eq!(of_locale(""), DEFAULT);
        assert!(cjk("zh-Hans") && cjk("ja") && cjk("ko") && !cjk("en"));
        assert_eq!(display_face("zh-Hans"), "Noto Sans SC");
        assert_eq!(display_face("ko"), "Noto Sans KR");
        assert_eq!(display_face("ja"), "Corporate Logo ver3");
        assert_eq!(first(None, Some("en")), of_locale(&sys_locale::get_locale().unwrap_or_default()));
        assert_eq!(first(None, Some("ko")), "ko");
        assert_eq!(step("zh-Hans", 1), "ja");
        assert_eq!(step("ja", 1), "ko");
        assert_eq!(step("ko", 1), "zh-Hans");
    }

    /// Every EXE3 and EXE4 bug key & level has concrete localized behavior descriptions (`S-154`).
    #[test]
    fn exe3_and_exe4_bug_descriptions_cover_all_levels() {
        let exe3_bugs = [
            "move", "hp", "custom", "panel", "gauge", "encounter", "buster", "support",
            "weapon", "result", "auto_chip", "panel_trail", "hub", "custom_down",
        ];
        let exe4_bugs = ["move", "hp", "custom", "panel", "buster", "support", "weapon", "hub", "encounter", "result"];
        for lang in ["zh-Hans", "ja", "ko", "en"] {
            for key in exe3_bugs {
                for lv in 1..=3 {
                    assert!(bug_description("exe3", key, lv, lang).is_some(), "missing exe3 {key} lv{lv} in {lang}");
                }
            }
            for key in exe4_bugs {
                for lv in 1..=3 {
                    assert!(bug_description("exe4", key, lv, lang).is_some(), "missing exe4 {key} lv{lv} in {lang}");
                }
            }
            assert!(bug_description("exe5", "move", 1, lang).is_none());
            assert!(bug_description("exe6", "move", 1, lang).is_none());
        }
        assert_eq!(bug_description("exe4", "move", 1, "zh-Hans"), Some("开局混乱"));
        assert_eq!(bug_description("exe4", "move", 2, "zh-Hans"), Some("战斗中强制前进"));
        assert_eq!(bug_description("exe4", "move", 3, "zh-Hans"), Some("战斗中强制后退"));
        assert_eq!(bug_description("exe4", "panel", 1, "zh-Hans"), Some("移动后地面变为裂缝"));
        assert_eq!(bug_description("exe4", "panel", 2, "zh-Hans"), Some("移动后地面变为空洞"));
        assert_eq!(bug_description("exe4", "panel", 3, "zh-Hans"), Some("移动后地面变为毒沼"));
        assert_eq!(format_bug_with_note("边界移动BUG Lv 2", bug_description("exe4", "move", 2, "zh-Hans"), "zh-Hans"), "边界移动BUG Lv 2（战斗中强制前进）");
        assert_eq!(format_bug_with_note("Movement bug Lv 2", bug_description("exe4", "move", 2, "en"), "en"), "Movement bug Lv 2 (Auto-step forward)");
    }

    #[test]
    fn locale_punctuation_helpers_match_language_conventions() {
        assert_eq!(format_parens("全部", "12", "zh-Hans"), "全部（12）");
        assert_eq!(format_parens("すべて", "12", "ja"), "すべて（12）");
        assert_eq!(format_parens("전체", "12", "ko"), "전체 (12)");
        assert_eq!(format_parens("All", "12", "en"), "All (12)");

        assert_eq!(format_colon("锦标赛入场", "自动", "zh-Hans"), "锦标赛入场：自动");
        assert_eq!(format_colon("トーナメント演出", "自動", "ja"), "トーナメント演出：自動");
        assert_eq!(format_colon("토너먼트 연출", "자동", "ko"), "토너먼트 연출: 자동");
        assert_eq!(format_colon("Tournament Intro", "Auto", "en"), "Tournament Intro: Auto");
    }

    #[test]
    fn buster_crit_note_formats_odds_for_all_languages() {
        assert_eq!(buster_crit_note(1, "zh-Hans"), "暴击率1/16");
        assert_eq!(buster_crit_note(2, "zh-Hans"), "暴击率2/16");
        assert_eq!(buster_crit_note(3, "ja"), "チャージショット3/16");
        assert_eq!(buster_crit_note(4, "ko"), "차지 샷 4/16");
        assert_eq!(buster_crit_note(1, "en"), "Charge shot 1/16");
        assert_eq!(format_bug_with_note("空包弹BUG 4/16", Some(&buster_crit_note(1, "zh-Hans")), "zh-Hans"), "空包弹BUG 4/16（暴击率1/16）");
    }
}
