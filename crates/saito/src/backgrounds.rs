//! The battle's background (docs/app.md §1, "The battle's background"): one pool of every game's backgrounds,
//! any of which a battle of any game may be drawn on. The user: "is it possible to use e.g. exe4 backgrounds in
//! exe5? as in if they all came from the same pool of backgrounds?", then "sure do that"; and, asked whether
//! both players of an online match see the round's one or each their own, "Shared, as now".
//!
//! What the pool is is the content's (`Content::background_pool`, from each game's locales, the same whatever
//! packs are installed), and a round's background is picked and carried by the library (`saito_match`'s
//! `BackgroundPick::Pool`, the lobby's settings, a replay's match); this names each for a list: its game's name
//! in the language shown, then its own ("BN4 ACDC Area", "EXE4 秋原エリア"), from the content's locales alone, so
//! a game whose pack isn't there has its names too.

use crate::shell::Shell;
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    /// The backgrounds' names in the language shown, by game and name in its game: [`name_backgrounds`]'.
    static NAMES: RefCell<HashMap<(String, String), String>> = RefCell::new(HashMap::new());
    /// Each background's internal ROM ID for display ordering (`compat/assets.toml` or `EXTRA_BG_GAMES`).
    static ORDER: RefCell<HashMap<String, HashMap<String, u32>>> = RefCell::new(HashMap::new());
}

fn load_game_rom_order(game: &str) -> HashMap<String, u32> {
    let mut map = HashMap::new();
    if let Some(dir) = crate::contents::dir(game) {
        for (bg, id) in saito_content::locale::background_rom_ids(&dir, game) {
            map.insert(bg, id);
        }
    }
    if let Some(&(_, specs)) = saito_extract::EXTRA_BG_GAMES.iter().find(|&&(g, _)| g == game) {
        for spec in specs {
            map.entry(spec.key.to_string()).or_insert(u32::from(spec.id));
        }
    }
    map
}

/// Internal ROM background ID for `(game, background)`, or `u32::MAX` for custom/unknown backgrounds.
pub fn rom_order(game: &str, background: &str) -> u32 {
    ORDER.with(|o| {
        let mut o = o.borrow_mut();
        let entry = o.entry(game.to_string()).or_insert_with(|| load_game_rom_order(game));
        entry.get(background).copied().unwrap_or(u32::MAX)
    })
}

/// Read the backgrounds' names of `games` in `lang`, for [`name`]: from the content's locales alone, at start-up
/// and when the language changes (`Shell::read_game_names`).
///
/// Optional titles (`saito_extract::EXTRA_BG_GAMES`, e.g. `exe1`, `exe2`) receive
/// built-in localized titles whenever no playable `content/<game>` pack already supplied names for that game.
pub fn name_backgrounds<'a>(games: impl IntoIterator<Item = &'a str>, lang: &str) {
    let mut names = HashMap::new();
    let mut order: HashMap<String, HashMap<String, u32>> = HashMap::new();
    for game in games {
        let Some(dir) = crate::contents::dir(game) else { continue };
        for (background, name) in saito_content::locale::background_names(&dir, game, lang) {
            names.insert((game.to_string(), background), name);
        }
        let ids = saito_content::locale::background_rom_ids(&dir, game);
        if !ids.is_empty() {
            order.insert(game.to_string(), ids.into_iter().collect());
        }
    }
    for &(extra_game, specs) in saito_extract::EXTRA_BG_GAMES {
        let game_order = order
            .entry(extra_game.to_string())
            .or_insert_with(|| load_game_rom_order(extra_game));
        for (pos, spec) in specs.iter().enumerate() {
            names
                .entry((extra_game.to_string(), spec.key.to_string()))
                .or_insert_with(|| extra_background_name(extra_game, spec.key, lang).unwrap_or(spec.key).to_string());
            game_order.entry(spec.key.to_string()).or_insert(pos as u32);
        }
    }
    NAMES.with(|n| *n.borrow_mut() = names);
    ORDER.with(|o| *o.borrow_mut() = order);
}

fn pick<'a>(lang: &str, en: &'a str, ja: &'a str, zh: &'a str, ko: &'a str) -> &'a str {
    match lang {
        "ja" => ja,
        "zh-Hans" => zh,
        "ko" => ko,
        _ => en,
    }
}

/// Built-in localized display title for an optional non-playable game's background.
fn extra_background_name(game: &str, key: &str, lang: &str) -> Option<&'static str> {
    match game {
        "exe45" => Some(match key {
            "internet-1" => pick(lang, "Internet 1", "インターネット1", "互联网1", "인터넷 1"),
            "internet-2" => pick(lang, "Internet 2", "インターネット2", "互联网2", "인터넷 2"),
            "internet-3" => pick(lang, "Internet 3", "インターネット3", "互联网3", "인터넷 3"),
            "undernet" => pick(lang, "Undernet (4.5)", "ウラインターネット(4.5)", "里网络（4.5）", "언더넷 (4.5)"),
            "tournament-green" => pick(lang, "Tournament (Green)", "トーナメント・グリーン", "淘汰赛（绿）", "토너먼트 (녹색)"),
            "tournament-blue" => pick(lang, "Tournament (Blue)", "トーナメント・ブルー", "淘汰赛（蓝）", "토너먼트 (파랑)"),
            "tournament-gold" => pick(lang, "Tournament (Gold)", "トーナメント・ゴールド", "淘汰赛（金）", "토너먼트 (금색)"),
            _ => return None,
        }),
        "exegp" => Some(match key {
            "bears" => pick(lang, "Bears", "クマ", "小熊", "곰"),
            "waves" => pick(lang, "Blue Waves", "青い波", "蓝色波纹", "푸른 물결"),
            "battle-grid" => pick(lang, "Battle Grid", "バトルグリッド", "对战网格", "배틀 그리드"),
            _ => return None,
        }),
        "exe1" => Some(match key {
            "school-comp" => pick(lang, "School Comp", "学校の電脳", "学校的电脑", "학교의 전뇌"),
            "oven-comp" => pick(lang, "Oven Comp", "レンジの電脳", "烤箱的电脑", "오븐의 전뇌"),
            "waterworks-comp" => pick(lang, "Waterworks Comp", "水道局の電脳", "水道局的电脑", "수도국의 전뇌"),
            "traffic-comp" => pick(lang, "Traffic Light Comp", "しんごうきの電脳", "信号灯的电脑", "신호등의 전뇌"),
            "power-plant-comp" => pick(lang, "Power Plant Comp", "はつでんしょの電脳", "发电厂的电脑", "발전소의 전뇌"),
            "www-comp" => pick(lang, "WWW Comp", "WWWの電脳", "WWW的电脑", "WWW의 전뇌"),
            "internet" => pick(lang, "Internet", "インターネット", "互联网", "인터넷"),
            "small-comp" => pick(lang, "Small Comp", "小型電脳", "小型电脑", "소형 전뇌"),
            "lans-pc" => pick(lang, "Lan's PC", "熱斗のPC", "热斗的电脑", "넷토의 PC"),
            "mayls-pc" => pick(lang, "Mayl's PC", "メイルのPC", "美露的电脑", "메이루의 PC"),
            "yais-pc" => pick(lang, "Yai's PC", "やいとのPC", "雅伊朵的电脑", "야이토의 PC"),
            "sals-comp" => pick(lang, "Sal's Comp", "サロマの電脳", "萨洛玛的电脑", "사로마의 전뇌"),
            "gov-comp" => pick(lang, "Govt Complex Comp", "官庁街の電脳", "科学省的电脑", "관청가의 전뇌"),
            "restaurant-comp" => pick(lang, "Restaurant Comp", "レストランの電脳", "餐厅的电脑", "레스토랑의 전뇌"),
            "antique-comp" => pick(lang, "Antique Comp", "こっとうひんてんの電脳", "古董店的电脑", "골동품점의 전뇌"),
            "fish-stand-comp" => pick(lang, "Fish Stand Comp", "さかなやの電脳", "鱼店的电脑", "생선가게의 전뇌"),
            "rocket-comp" => pick(lang, "Rocket Comp", "ロケットの電脳", "火箭的电脑", "로켓의 전뇌"),
            _ => return None,
        }),
        "exe2" => Some(match key {
            "den-area" => pick(lang, "Den Area", "デンサンエリア", "电算区域", "덴산 에리어"),
            "gas-comp" => pick(lang, "Gas Comp", "ガスゆわかしきの電脳", "瓦斯热水器的电脑", "가스온수기의 전뇌"),
            "bomb-comp" => pick(lang, "Bomb Comp", "ばくだんの電脳", "引爆装置的电脑", "폭탄의 전뇌"),
            "mother-comp" => pick(lang, "Mother Comp", "マザーコンピューターの電脳", "母体电脑", "마더 컴퓨터의 전뇌"),
            "mother-comp-dark" => pick(lang, "Mother Comp (Dark)", "マザーコンピューターの電脳（暗）", "母体电脑（暗）", "마더 컴퓨터의 전뇌 (암)"),
            "castle-comp" => pick(lang, "Castle Comp", "おしろの電脳", "城堡的电脑", "성의 전뇌"),
            "castle-comp-2" => pick(lang, "Castle Comp 2", "おしろの電脳2", "城堡的电脑2", "성의 전뇌 2"),
            "castle-comp-3" => pick(lang, "Castle Comp 3", "おしろの電脳3", "城堡的电脑3", "성의 전뇌 3"),
            "airplane-comp" => pick(lang, "Airplane Comp", "ひこうきの電脳", "飞机的电脑", "비행기의 전뇌"),
            "lans-hp" => pick(lang, "Lan's HP", "熱斗のHP", "热斗的个人电脑", "넷토의 HP"),
            "mayls-hp" => pick(lang, "Mayl's HP", "メイルのHP", "美露的个人电脑", "메이루의 HP"),
            "dexs-hp" => pick(lang, "Dex's HP", "デカオのHP", "迪卡欧的个人电脑", "데카오의 HP"),
            "yais-hp" => pick(lang, "Yai's HP", "やいとのHP", "雅伊朵的个人电脑", "야이토의 HP"),
            "ribittas-comp" => pick(lang, "News Van Comp", "中継車の電脳", "华露的转播车", "중계차의 전뇌"),
            "stereo-comp" => pick(lang, "Raoul's Radio Comp", "ラジカセの電脳", "劳尔的录音机", "라디오의 전뇌"),
            "millions-bag" => pick(lang, "Millionaire's Bag", "ミリオンズのカバン", "蜜莉欧妮雅的皮包", "밀리언즈의 가방"),
            "comp" => pick(lang, "Comp", "電脳", "电脑", "전뇌"),
            "den-square" => pick(lang, "Den Square", "デンサンスクエア", "公职广场", "덴산 스퀘어"),
            "koto-area" => pick(lang, "Koto Area", "コトブキエリア", "长寿区域", "코토부키 에리어"),
            "koto-square" => pick(lang, "Koto Square", "コトブキスクエア", "长寿广场", "코토부키 스퀘어"),
            "koto-square-2" => pick(lang, "Koto Square 2", "コトブキスクエア2", "长寿广场2", "코토부키 스퀘어 2"),
            "yumland-area" => pick(lang, "Yumland Area", "アジーナエリア", "雅吉纳区域", "아지나 에리어"),
            "yumland-square" => pick(lang, "Yumland Square", "アジーナスクエア", "雅吉纳广场", "아지나 스퀘어"),
            "treasure-room" => pick(lang, "Treasure Room", "ほうもつこ", "国宝房间", "보물고"),
            "netopia-area" => pick(lang, "Netopia Area", "アメロッパエリア", "亚美罗帕区域", "아메로파 에리어"),
            "netopia-square" => pick(lang, "Netopia Square", "アメロッパスクエア", "亚美罗帕广场", "아메로파 스퀘어"),
            "undernet" => pick(lang, "Undernet", "ウラインターネット", "里网络", "우라 인터넷"),
            "apart-comp" => pick(lang, "Apartment Comp", "アパートの電脳", "大楼的电脑", "아파트의 전뇌"),
            "gospel-server" => pick(lang, "Gospel Server", "ゴスペルサーバー", "戈斯巴鲁会服务器电脑", "고스펠 서버"),
            "gospel-hq" => pick(lang, "Gospel HQ", "ゴスペル本部", "戈斯巴鲁会总部", "고스펠 본부"),
            "under-square" => pick(lang, "Under Square", "ウラスクエア", "里广场", "우라 스퀘어"),
            "www-area" => pick(lang, "WWW Area", "WWWエリア", "WWW区域", "WWW 에리어"),
            "gospel-core" => pick(lang, "Gospel Core", "ゴスペル最深部", "戈斯巴鲁最深部", "고스펠 최심부"),
            _ => return None,
        }),
        "exe3" => Some(match key {
            "acdc-net" => pick(lang, "ACDC Area", "秋原エリア", "秋原区域", "아키하라 에어리어"),
            "acdc-square" => pick(lang, "ACDC Square", "秋原スクエア", "秋原广场", "아키하라 스퀘어"),
            "lan-hp" => pick(lang, "Lan's HP", "熱斗のHP", "热斗的首页", "열투의 HP"),
            "yais-hp" => pick(lang, "Yai's HP", "やいとのHP", "雅伊朵的首页", "야이토의 HP"),
            "principals-pc" => pick(lang, "Principal's PC", "こうちょうのPC", "校长的笔记本电脑", "교장의 PC"),
            "zoo-comp" => pick(lang, "Zoo Comp 1", "どうぶつえんの電脳1", "动物园的电脑1", "동물원의 전뇌 1"),
            "hospital-comp" => pick(lang, "Hospital Comp", "びょういんの電脳", "医院的电脑", "병원의 전뇌"),
            "tamakos-hp" => pick(lang, "Tamako's HP", "たまこのHP", "玉子的首页", "타마코의 HP"),
            "dexs-hp" => pick(lang, "Dex's HP", "デカオのHP", "迪卡欧的首页", "데카오의 HP"),
            "hospital-comp-2" => pick(lang, "Hospital Comp 2", "びょういんの電脳2", "医院的电脑2", "병원의 전뇌 2"),
            "comp" => pick(lang, "Comp", "電脳", "电脑", "전뇌"),
            "breeder-comp-1" => pick(lang, "Virus Breeder 1", "ウイルス育成機1の電脳", "饲育机的电脑1", "바이러스 육성기 1의 전뇌"),
            "breeder-comp-2" => pick(lang, "Virus Breeder 2", "ウイルス育成機2の電脳", "饲育机的电脑2", "바이러스 육성기 2의 전뇌"),
            "sci-lab-net" => pick(lang, "SciLab Area", "科学省エリア", "科学省区域", "과학성 에어리어"),
            "mayls-hp" => pick(lang, "Mayl's HP", "メイルのHP", "美露的首页", "메이루의 HP"),
            "undernet" => pick(lang, "Undernet", "ウラインターネット", "里网络", "우라 인터넷"),
            "www-comp-1" => pick(lang, "WWW Comp 1", "WWWの電脳1", "WWW的电脑1", "WWW의 전뇌 1"),
            "www-comp-2" => pick(lang, "WWW Comp 2", "WWWの電脳2", "WWW的电脑2", "WWW의 전뇌 2"),
            "www-comp-3" => pick(lang, "WWW Comp 3", "WWWの電脳3", "WWW的电脑3", "WWW의 전뇌 3"),
            "www-comp-4" => pick(lang, "WWW Comp 4", "WWWの電脳4", "WWW的电脑4", "WWW의 전뇌 4"),
            "alpha-core" => pick(lang, "Alpha's Comp", "プロトの電脳", "原型", "프로토의 전뇌"),
            "secret-area" => pick(lang, "Secret Area", "シークレットエリア", "秘密区域", "시크릿 에어리어"),
            "hadess-isle" => pick(lang, "Hades Isle", "じごくじま", "地狱岛区域", "지옥섬"),
            "yoka-net" => pick(lang, "Yoka Area", "よかよかエリア", "余余区域", "요카요카 에어리어"),
            "beach-net" => pick(lang, "Beach Area", "ビーチエリア", "海滨区域", "비치 에어리어"),
            "zoo-comp-2" => pick(lang, "Zoo Comp 2", "どうぶつえんの電脳2", "动物园的电脑2", "동물원의 전뇌 2"),
            "zoo-comp-3" => pick(lang, "Zoo Comp 3", "どうぶつえんの電脳3", "动物园的电脑3", "동물원의 전뇌 3"),
            "zoo-comp-4" => pick(lang, "Zoo Comp 4", "どうぶつえんの電脳4", "动物园的电脑4", "동물원의 전뇌 4"),
            "alpha-core-fast" => pick(lang, "Alpha's Comp (Fast)", "プロトの電脳（高速）", "原型（高速）", "프로토의 전뇌 (고속)"),
            _ => return None,
        }),
        _ => None,
    }
}

/// Paired `(primary, derivative)` titles that share battle backgrounds:
/// - `(exe1, oss)`: OSS shares EXE1's 17 battle backgrounds and adds its exclusive `clock-comp`.
/// - `(exe4, exe45)`: EXE4.5 shares EXE4's 27 battle backgrounds (`0x00..=0x1A`) and adds 7
///   exclusive backgrounds (`internet-1..3`, `undernet-45`, `tournament-green/blue/gold`).
const SHARED_PAIRS: [(&str, &str); 2] = [
    (exe1_compat::ROOT, oss_compat::ROOT),
    (exe4_compat::ROOT, exe45_compat::ROOT),
];

/// The canonical game whose title prefix and series sort slot represent `(game, background)` in
/// cross-game lists: shared scenes from a derivative title (`oss` -> `exe1`, `exe45` -> `exe4`)
/// always display and sort under their primary title, while derivative-exclusive scenes keep their
/// own title.
pub fn display_game<'a>(game: &'a str, background: &str) -> &'a str {
    for (primary, derivative) in SHARED_PAIRS {
        if game == derivative && rom_order(primary, background) != u32::MAX {
            return primary;
        }
    }
    game
}

/// Game `game`'s background `background` (its name in the game) as a list shows it, in the language
/// shown: its canonical game's name, then the background's ("BN4 ACDC Area"); one its locales don't
/// name, by its name in the game's graphics.
pub fn name(game: &str, background: &str) -> String {
    let canonical = display_game(game, background);
    let label = NAMES
        .with(|n| {
            let n = n.borrow();
            n.get(&(canonical.to_string(), background.to_string()))
                .or_else(|| n.get(&(game.to_string(), background.to_string())))
                .cloned()
        })
        .unwrap_or_else(|| background.to_string());
    format!("{} {label}", Shell::game_name(canonical))
}

/// For a picker that only shows the current game's own artwork.
pub fn local_name(game: &str, background: &str) -> String {
    NAMES.with(|n| n.borrow().get(&(game.to_string(), background.to_string())).cloned()).unwrap_or_else(|| background.to_string())
}

/// The paired game whose shared battle backgrounds mirror `game` (`exe1` <-> `oss`, `exe4` <-> `exe45`), if any.
pub fn shared_counterpart_game(game: &str) -> Option<&'static str> {
    for (primary, derivative) in SHARED_PAIRS {
        if game == primary {
            return Some(derivative);
        }
        if game == derivative {
            return Some(primary);
        }
    }
    None
}

/// Whether `(bg_game, bg_name)` duplicates a shared scene from a sibling title that is already
/// offered in the locally available background pool.
///
/// When both titles' ROMs are locally available:
/// - While playing the derivative title, keep its own backgrounds (preserving its native panel
///   styles and battle music) and hide the duplicate `primary` entries.
/// - While playing any other game, keep the `primary` title's backgrounds and hide the duplicate
///   `derivative` entries so the derivative title contributes only its exclusive scenes.
/// - When only one of the two titles is available locally, keep all of its backgrounds.
pub fn is_redundant_in_pool(
    content: &saito_battle::Content,
    current_game: &str,
    others: &saito_render::graphics::OtherBackgrounds,
    bg_game: &str,
    bg_name: &str,
) -> bool {
    let available = |g: &str| current_game == g || others.game(g).is_some();
    for (primary, derivative) in SHARED_PAIRS {
        if !(available(primary) && available(derivative)) {
            continue;
        }
        let redundant = if current_game == derivative {
            bg_game == primary && content.background_handle(derivative, bg_name).is_some()
        } else {
            bg_game == derivative && content.background_handle(primary, bg_name).is_some()
        };
        if redundant {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A background is named by its game and its own name in the language shown, from the content alone; the
    /// pool is every game's, the same whichever game's content it is read beside.
    #[test]
    fn a_background_is_named_by_its_game() {
        Shell::read_game_names(&["exe4", "exe5", "exe6"], "ja");
        assert_eq!(name("exe1", "school-comp"), "EXE1 学校の電脳");
        assert_eq!(name("exe2", "gospel-core"), "EXE2 ゴスペル最深部");
        assert_eq!(name("exe4", "acdc-area"), "EXE4 秋原エリア");
        assert_eq!(name("exe5", "nebulagray"), "EXE5 ネビュラグレイ");
        assert_eq!(name("exe5", "no-such-area"), "EXE5 no-such-area");
        Shell::read_game_names(&["exe4", "exe5", "exe6"], "zh-Hans");
        assert_eq!(name("exe1", "school-comp"), "EXE1 学校的电脑");
        assert_eq!(name("exe2", "gospel-core"), "EXE2 戈斯巴鲁最深部");
        assert_eq!(name("exe4", "acdc-area"), "EXE4 秋原区域");
        assert_eq!(name("exe6", "mr-weather-comp-storm"), "EXE6 气象君的电脑（台风）");
        Shell::read_game_names(&["exe4", "exe5", "exe6"], "en");
        assert_eq!(name("exe1", "school-comp"), "BN1 School Comp");
        assert_eq!(name("exe2", "gospel-core"), "BN2 Gospel Core");
        Shell::read_game_names(&["exe4", "exe5", "exe6", "oss"], "ja");
        assert_eq!(name("oss", "clock-comp"), "EXEOSS とけいの電脳");
        assert_eq!(local_name("oss", "clock-comp"), "とけいの電脳");
        let pools = [saito_match::testing::exe4_content(), saito_match::testing::exe5_content(), saito_match::testing::exe6_content()]
            .map(|c| c.background_pool.clone());
        assert_eq!(pools[0], pools[1]);
        assert_eq!(pools[1], pools[2]);
        for key in ["exe1:school-comp", "exe2:gospel-core", "exe45:undernet-45", "oss:clock-comp"] {
            assert!(pools[0].keys().any(|k| k == key), "{key}");
        }
        assert_eq!(pools[0].iter().filter(|&(game, _)| game == "oss").count(), 18);

        // Check the locale-derived pool against backgrounds.toml, using extras only for games without a pack.
        let dir = saito_content::index::content();
        let games = saito_content::index::games(&dir).unwrap();
        let mut expected = Vec::new();
        for game in &games {
            let pack = saito_content::presentation::read(&dir.join(game), game).unwrap();
            expected.extend(pack.backgrounds.into_iter().map(|name| (game.clone(), name)));
        }
        for &(game, specs) in saito_extract::EXTRA_BG_GAMES {
            if !games.iter().any(|g| g == game) {
                expected.extend(specs.iter().map(|spec| (game.to_string(), spec.key.to_string())));
            }
        }
        assert_eq!(pools[0], saito_battle::content::BackgroundPool::new(expected));

        // Display order follows compat/assets.toml (ROM order with same-dungeon variants grouped).
        assert_eq!(rom_order("exe1", "school-comp"), 0);
        assert_eq!(rom_order("exe1", "oven-comp"), 1);
        assert_eq!(rom_order("exe2", "den-area"), 0);
        assert_eq!(rom_order("exe2", "dexs-hp"), 11);
        assert_eq!(rom_order("exe2", "yais-hp"), 12);
        assert_eq!(rom_order("exe3", "acdc-net"), 0);
        assert!(rom_order("exe3", "zoo-comp") + 1 == rom_order("exe3", "zoo-comp-2"));
        assert!(rom_order("exe3", "zoo-comp-2") + 1 == rom_order("exe3", "zoo-comp-3"));
        assert!(rom_order("exe3", "zoo-comp-3") + 1 == rom_order("exe3", "zoo-comp-4"));
        assert!(rom_order("exe3", "hospital-comp") + 1 == rom_order("exe3", "hospital-comp-2"));
        assert!(rom_order("exe3", "alpha-core") + 1 == rom_order("exe3", "alpha-core-fast"));
        assert_eq!(rom_order("exe6", "lans-hp"), 0);
        assert!(rom_order("exegp", "bears") < rom_order("exegp", "waves"));
        assert!(rom_order("exegp", "waves") < rom_order("exegp", "battle-grid"));
        assert_eq!(rom_order("exe6", "custom-unknown"), u32::MAX);
    }

    #[test]
    fn extra_gba_backgrounds_render_in_another_game_when_available() {
        use saito_render::stage::{Stage, StageClock};
        let Some(source) = crate::games::Games::test_extra_gba_source() else { return };
        let content = saito_match::testing::exe6_content();
        let mut graphics = saito_frontend::testing::graphics(&content, 0x7fff);
        let mut previews = std::collections::HashSet::new();
        for game in ["exe45", "exegp"] {
            if !saito_extract::has_extra_bg_rom(&source, game) {
                continue;
            }
            let other = saito_frontend::game::others_extra(game, &source);
            other.wait();
            assert_eq!(other.failure(), None);
            std::sync::Arc::get_mut(&mut graphics.others).unwrap().insert(game, other);
            let assets = graphics.game_graphics();
            let view = assets.view();
            for spec in saito_extract::extra_backgrounds(game) {
                let id = content.background_handle(game, spec.key).unwrap();
                let preview = saito_render::still::background(&assets, &content, id, 240, 160).unwrap();
                assert!(preview.iter().any(|&p| p != preview[0]), "{game}/{}", spec.key);
                assert!(previews.insert(preview), "duplicate preview for {game}/{}", spec.key);
                let bg = view.background(&content, id).unwrap();
                let draw = |background| {
                    let stage = Stage::new(&view, &content, Some(bg), StageClock { background, field: 0 }, false);
                    stage.draw_background_wide((-80, 0), (400, 160), 0, |p| p)
                };
                let first = draw(0);
                assert!([9, 22, 43].into_iter().any(|tick| draw(tick) != first), "{game}/{} frozen", spec.key);
            }
        }
    }

    #[test]
    fn shared_derivative_backgrounds_display_under_primary_game() {
        Shell::read_game_names(&["exe1", "exe4", "exe45", "oss"], "zh-Hans");
        // EXE4 / EXE4.5: shared scenes always show EXE4; 4.5-only scenes keep EXE4.5.
        assert_eq!(display_game("exe45", "spacectr-hp"), "exe4");
        assert_eq!(display_game("exe45", "colosseum"), "exe4");
        assert_eq!(display_game("exe45", "internet-1"), "exe45");
        assert_eq!(display_game("exe45", "undernet-45"), "exe45");
        assert_eq!(display_game("exe45", "tournament-green"), "exe45");
        assert_eq!(name("exe45", "spacectr-hp"), "EXE4 宇宙基地的首页");
        assert_eq!(name("exe45", "internet-1"), "EXE4.5 互联网1");
        assert_eq!(name("exe45", "tournament-green"), "EXE4.5 淘汰赛（绿）");

        // EXE1 / EXEOSS: shared scenes always show EXE1; OSS-only clock-comp keeps EXEOSS.
        assert_eq!(display_game("oss", "school-comp"), "exe1");
        assert_eq!(display_game("oss", "rocket-comp"), "exe1");
        assert_eq!(display_game("oss", "clock-comp"), "oss");
        assert_eq!(name("oss", "school-comp"), "EXE1 学校的电脑");
        assert_eq!(name("oss", "clock-comp"), "EXEOSS 时钟的电脑");

        // Japanese and English titles match the primary game for shared scenes.
        Shell::read_game_names(&["exe1", "exe4", "exe45", "oss"], "ja");
        assert_eq!(name("exe45", "acdc-area"), name("exe4", "acdc-area"));
        assert_eq!(name("exe45", "acdc-area"), "EXE4 秋原エリア");
        assert_eq!(name("oss", "school-comp"), "EXE1 学校の電脳");
        assert_eq!(name("oss", "clock-comp"), "EXEOSS とけいの電脳");

        Shell::read_game_names(&["exe1", "exe4", "exe45", "oss"], "en");
        assert_eq!(name("exe45", "acdc-area"), name("exe4", "acdc-area"));
        assert!(name("exe45", "internet-1").starts_with("EXE4.5 "));
        assert_eq!(name("oss", "school-comp"), "BN1 School Comp");
        assert_eq!(name("oss", "clock-comp"), "EXEOSS Clock Comp");

        // Counterpart pairing covers both (exe1 <-> oss) and (exe4 <-> exe45).
        assert_eq!(shared_counterpart_game("exe1"), Some("oss"));
        assert_eq!(shared_counterpart_game("oss"), Some("exe1"));
        assert_eq!(shared_counterpart_game("exe4"), Some("exe45"));
        assert_eq!(shared_counterpart_game("exe45"), Some("exe4"));
        assert_eq!(shared_counterpart_game("exe6"), None);
    }

    #[test]
    fn every_extra_background_has_localized_titles() {
        for lang in ["en", "ja", "zh-Hans", "ko"] {
            for &(game, specs) in saito_extract::EXTRA_BG_GAMES {
                for spec in specs {
                    assert!(
                        extra_background_name(game, spec.key, lang).is_some(),
                        "{game}/{} missing localized title for {lang}",
                        spec.key
                    );
                }
            }
        }
    }
}
