//! Official *Mega Man Battle Network Legacy Collection* (ROCKMAN EXE 合集)
//! Music Player localized BGM titles for EXE1, EXE2, EXE3, EXE4, EXE5, EXE5DS, and EXE6 (`S-135`).
//!
//! Simplified Chinese (`zh-Hans`) titles and track ordering match the official
//! Legacy Collection Music Player screenshots verbatim (including untranslated
//! English titles such as `Theme of ROCKMAN EXE`, `Hometown`, `Fire Field`,
//! `Smoky Field`, `Blind Mode`, `Invisible Wing`, `Heel's Parade`,
//! `Castle of Ninja!`, `Battle Field`, etc.).

/// Localized display title for a single track (without the game prefix), or `None` for custom/unknown keys.
pub fn track_title(game: &str, song: &str, lang: &str) -> Option<&'static str> {
    if let Some(ds_base) = song.strip_prefix("ds-") {
        return ds_title(ds_base, lang);
    }
    match game {
        "exe1" => exe1_title(song, lang),
        oss_compat::ROOT => oss_title(song, lang),
        "exe2" => exe2_title(song, lang),
        "exe3" => exe3_title(song, lang),
        "exe4" => exe4_title(song, lang),
        "exe5" => exe5_title(song, lang),
        "exe45" => exe45_title(song, lang),
        "exegp" => exegp_title(song, lang),
        saito_extract::EXEN1B_GAME => exen1b_title(song, lang),
        saito_extract::EXETM_GAME => exetm_title(song, lang),
        saito_extract::EXEWS_GAME => exews_title(song, lang),
        "exe6" => exe6_title(song, lang),
        _ => None,
    }
}

fn pick<'a>(lang: &str, en: &'a str, ja: &'a str, zh: &'a str, ko: &'a str) -> &'a str {
    match lang {
        "ja" => ja,
        "zh-Hans" => zh,
        "ko" => ko,
        _ => en,
    }
}

fn exe1_title(song: &str, lang: &str) -> Option<&'static str> {
    Some(match song {
        // Legacy Collection Vol. 1 — Rockman EXE 1 track order:
        "title-screen" => pick(
            lang,
            "Theme of MEGA MAN BATTLE NETWORK",
            "Theme of ROCKMAN EXE",
            "Theme of ROCKMAN EXE",
            "Theme of ROCKMAN EXE",
        ),
        "acdc-town" => pick(lang, "Hometown", "ホームタウン", "Hometown", "홈타운"),
        "school" => pick(lang, "School", "学校", "学校", "학교"),
        "indoors" => pick(lang, "In the Room", "室内", "室内", "실내"),
        "suspicious-mood" => pick(lang, "Suspicious Mood?", "あやしいムード？", "诡异的气氛？", "수상한 분위기?"),
        "event-occurance" => pick(lang, "Incident Occurrence!", "事件発生！", "事件发生！", "사건 발생!"),
        "transmission" => pick(lang, "Transmission!", "トランスミッション！", "程序传输！", "트랜스미션!"),
        "fire-field" => "Fire Field",
        "running-through-cyber-world" => "Running Through the Cyber World",
        "boundless-network" => "Boundless Network",
        "hour-of-fate" => pick(lang, "Hour of Fate", "運命の時", "命运的时刻", "운명의 시간"),
        "cold-and-silent" => "Cold & Silent",
        "red-or-blue" => "Red or Blue",
        "electrical-crisis" => "Electrical Crisis",
        "void" => "Void",
        "operation" => "Operation!",
        "net-battle" => pick(lang, "Net Battle", "ネットバトル", "网络对战", "넷 배틀"),
        "final-battle" => pick(lang, "VS. Life Virus", "VS.ドリームウイルス", "决战梦幻病毒", "VS. 드림 바이러스"),
        "winner" => "Winner!",
        "game-over" => "Game Over",
        "loser" => "Loser",
        "credits" => "End Roll",
        _ => return None,
    })
}

// Star Force Legacy Collection music player (RR1/2/3 original albums).
// Keep the existing keys for saved music selections. "opening" is the
// Star Force title theme, distinct from the OSS title screen.
fn oss_title(song: &str, lang: &str) -> Option<&'static str> {
    Some(match song {
        "title-screen" => pick(
            lang,
            "Theme of MEGA MAN BATTLE NETWORK -OSS Ver.-",
            "Theme of ROCKMAN EXE -OSS Ver.-",
            "Theme of ROCKMAN EXE -OSS Ver.-",
            "Theme of ROCKMAN EXE -OSS Ver.-",
        ),
        "opening" => pick(lang, "Shooting Star (SF1 Version)", "Shooting Star (Ver. RR1)", "Shooting Star (Ver. RR1)", "Shooting Star (Ver. RR1)"),
        "ss-waxa" => pick(lang, "Protectors of Peace", "平和を守る者たち", "和平的守护者们", "평화를 지키는 자들"),
        "ss-kando" => "Moving Scene",
        "ss-boss-intro" => pick(lang, "Battle Prelude (SF3 Version)", "戦いの序曲 (Ver. RR3)", "战斗的序曲 (Ver. RR3)", "전투의 서곡 (Ver. RR3)"),
        "ss-secret" => pick(lang, "Space!?", "宇宙!?", "宇宙？！", "우주!?"),
        "ss-battle" => pick(lang, "Ride On (SF1 Version)", "Ride On (Ver. RR1)", "Ride On (Ver. RR1)", "Ride On (Ver. RR1)"),
        "ss-boss" => pick(lang, "Wave Battle (SF2 Version)", "Wave Battle (Ver. RR2)", "Wave Battle (Ver. RR2)", "Wave Battle (Ver. RR2)"),
        "ss-network" => pick(lang, "Network", "ネットワーク", "网络", "네트워크"),
        "ss-sky-high" => pick(lang, "Sky-Hi Coliseum", "スカイハイコロシアム", "天空竞技场", "스카이하이 콜로세움"),
        "ss-sky-wave" => pick(lang, "Sky Wave", "スカイウェーブ", "天空电波", "스카이 웨이브"),
        "ss-sky-high-winner" => pick(lang, "Winner of Sky-Hi", "Winner Of Skyhigh", "Winner Of Skyhigh", "Winner Of Skyhigh"),
        "ss-fm-ian" => pick(lang, "FM-ian Theme", "FM星人のテーマ", "FM星人主题曲", "FM 성인의 테마"),
        "ss-last-boss" => pick(lang, "Battle Against the Divine", "神との対峙", "直面神明", "신과의 대치"),
        _ => return exe1_title(song, lang),
    })
}

fn exe2_title(song: &str, lang: &str) -> Option<&'static str> {
    Some(match song {
        // Legacy Collection Vol. 1 — Rockman EXE 2 track order:
        "title-screen" => pick(
            lang,
            "Theme of MEGA MAN BATTLE NETWORK 2",
            "Theme of ROCKMAN EXE 2",
            "Theme of ROCKMAN EXE 2",
            "Theme of ROCKMAN EXE 2",
        ),
        "secret-maneuver" => pick(lang, "Secret Maneuver", "密かな動き", "秘密行动", "은밀한 움직임"),
        "acdc-town" => pick(lang, "Hometown", "ホームタウン", "Hometown", "홈타운"),
        "okuden-valley" => pick(lang, "Okuden Valley", "オクデン谷", "奥电谷", "오쿠덴 계곡"),
        "marine-harbor" => pick(lang, "Marine Harbor", "マリンハーバー", "海军港", "마린 하버"),
        "official-center" => pick(lang, "Official Center", "オフィシャルセンター", "公职中心", "오피셜 센터"),
        "going-on-a-journey" => pick(lang, "Going on a Journey", "旅立ち", "启程", "여행의 시작"),
        "foreign-town" => pick(lang, "Foreign Town", "異国の街並み", "异国街景", "이국의 거리"),
        "netopia-castle" => pick(lang, "Netopia Castle", "アメロッパ城", "亚美罗帕城", "아메로파 성"),
        "alley" => pick(lang, "Back Alley", "裏通り", "后巷", "뒷골목"),
        "dungeon" => pick(lang, "Dungeon", "地下牢", "地牢", "지하 감옥"),
        "sky-travel" => pick(lang, "Sky Travel", "空の旅", "天空之旅", "하늘 여행"),
        "determination" => pick(lang, "Determination", "決意", "心意已决", "결의"),
        "suspicious-mood" => pick(lang, "Suspicious Mood?", "あやしいムード？", "诡异的气氛？", "수상한 분위기?"),
        "event-occurance" => pick(lang, "Incident Occurrence!", "事件発生！", "事件发生！", "사건 발생!"),
        "facing-sadness" => pick(lang, "Facing Sadness", "悲しみに向かって", "迎向悲伤", "슬픔을 향해"),
        "proof-of-courage" => pick(lang, "Proof of Courage", "勇気の証", "勇气之证", "용기의 증표"),
        "transmission" => pick(lang, "Transmission!", "トランスミッション！", "程序传输！", "트랜스미션!"),
        "smoky-field" => "Smoky Field",
        "time-limit" => "Time Limit",
        "serious-mission" => "A Serious Mission",
        "fear-in-the-castle" => "Fear in the Castle",
        "magnetic-airplane" => "Magnetic Airplane",
        "you-cant-go-back" => "You Can't Go Back",
        "internet-world" => "Internet World",
        "fearful" => "Fearful",
        "know-the-truth" => "And You Will Know the Truth",
        "virus-battle" => pick(lang, "Virus Busting", "ウイルスバスティング", "病毒激战", "바이러스 버스팅"),
        "boss-battle" => pick(lang, "Battle Spirit", "バトルスピリット", "战役之魂", "배틀 스피릿"),
        "final-battle" => pick(lang, "VS. Gospel", "VS.ゴスペル", "对决戈斯巴鲁", "VS. 고스펠"),
        "style-change" => pick(lang, "Style Change", "スタイルチェンジ", "形态转换", "스타일 체인지"),
        "pressure" => "Pressure",
        "credits" => "Peace Again",
        _ => return None,
    })
}

fn exe3_title(song: &str, lang: &str) -> Option<&'static str> {
    Some(match song {
        // Legacy Collection Vol. 1 — Rockman EXE 3 track order:
        "title-screen" => pick(
            lang,
            "Theme of MEGA MAN BATTLE NETWORK 3",
            "Theme of ROCKMAN EXE 3",
            "Theme of ROCKMAN EXE 3",
            "Theme of ROCKMAN EXE 3",
        ),
        "www-theme" => pick(lang, "WWW's Theme", "WWWのテーマ", "WWW", "WWW의 테마"),
        "acdc-town" => pick(lang, "Hometown", "ホームタウン", "Hometown", "홈타운"),
        "netbattle-4" => pick(lang, "Tree of Life", "命の木", "生命之树", "생명의 나무"),
        "yoka" => pick(lang, "Yoka", "よかよか村", "余余村", "요카요카 마을"),
        "beach-street" => pick(lang, "Sea Breeze Town", "潮風の街", "海风街区", "바닷바람 거리"),
        "scilab" => pick(lang, "Scientific Forefront", "科学最前線", "科学最前线", "과학 최전선"),
        "tv-station" => pick(lang, "TV Station", "テレビ局", "电视台", "방송국"),
        "n1-grand-prix" => pick(lang, "N1 Grand Prix!", "N1グランプリ！", "N1大赛！", "N1 그랑프리!"),
        "hades-isle" => pick(lang, "Hell Island", "地獄島", "地狱岛", "지옥섬"),
        "wily-lab" => pick(lang, "Wily Lab", "ワイリー研究所", "威利研究所", "와일리 연구소"),
        "suspicious-mood" => pick(lang, "Suspicious Mood?", "あやしいムード？", "诡异的气氛？", "수상한 분위기?"),
        "event-occurance" => pick(lang, "Incident Occurrence!", "事件発生！", "事件发生！", "사건 발생!"),
        "wipe-your-tears" => pick(lang, "Wipe Your Tears", "涙をふいて", "抹去泪水", "눈물을 닦고"),
        "proof-of-courage" => pick(lang, "Proof of Courage", "勇気の証", "勇气之证", "용기의 증표"),
        "transmission" => pick(lang, "Transmission!", "トランスミッション！", "程序传输！", "트랜스미션!"),
        "blind-mode" => "Blind Mode",
        "maze-of-wildness" => "Maze of Wildness",
        "save-a-life" => "Save a Life",
        "final-transmission" => "Final Transmission",
        "network" => "Network is Spreading",
        "undernet" => "Dangerous Black",
        "secret-area" => "Shine in the Dark",
        "virus-battle" => pick(lang, "Shooting Enemy", "シューティングエネミー", "迎击敌人", "슈팅 에너미"),
        "boss-battle" => pick(lang, "Boss Battle!", "ボスバトル！", "头目对决！", "보스 배틀!"),
        "final-battle" => pick(lang, "VS. Alpha", "VS.プロト", "原型之役", "VS. 프로토"),
        "tournament-battle" => pick(lang, "Great Battlers", "グレイトバトラーズ", "大显身手", "그레이트 배틀러즈"),
        "boss-prelude" => pick(lang, "Showdown!", "対決！", "对决！", "대결!"),
        "navi-customizer" => pick(lang, "Navi Customizer", "ナビカスタマイザー", "领航员个人化装置", "내비 커스터마이저"),
        "credits" => "Farewell",
        _ => return None,
    })
}

fn exe4_title(song: &str, lang: &str) -> Option<&'static str> {
    Some(match song {
        // Legacy Collection Vol. 2 — Rockman EXE 4 track order:
        "title-screen" => pick(
            lang,
            "Theme of MEGA MAN BATTLE NETWORK 4",
            "Theme of ROCKMAN EXE 4",
            "Theme of ROCKMAN EXE 4",
            "Theme of ROCKMAN EXE 4",
        ),
        "naxa" => "ANSA",
        "acdc-town" => pick(lang, "Hometown", "ホームタウン", "Hometown", "홈타운"),
        "indoors" => pick(lang, "In the Room", "室内", "室内", "실내"),
        "elec-town" => pick(lang, "Electric Town", "電気街", "电器街", "전자상가"),
        "crises" => pick(lang, "Incident Occurrence!", "事件発生！", "事件发生！", "사건 발생!"),
        "transmission" => pick(lang, "Transmission!", "トランスミッション！", "程序传输！", "트랜스미션!"),
        "elec-tower-comp" => "Invisible Wing",
        "virus-battle" => pick(lang, "Cyber Battle", "サイバーバトル", "赛博对战", "사이버 배틀"),
        "winner-special" => "Enemy Deleted!",
        "silent-darkness" => pick(lang, "Silent Darkness", "静かなる闇", "静默之暗", "고요한 어둠"),
        "den-dome" => pick(lang, "Densan Stadium", "デンサンスタジアム", "电算体育馆", "덴산 스타디움"),
        "player-admission" => pick(lang, "Player Admission", "選手入場", "选手入场", "선수 입장"),
        "tournament-battle" => pick(lang, "Battle Pressure", "バトルプレッシャー", "战斗的压迫感", "배틀 프레셔"),
        "event-occurance" => pick(lang, "Great Victory!", "優勝おめでとう！", "大获全胜！", "우승 축하해!"),
        "network" => "Global Network",
        "castillo" => pick(lang, "Cielo Castillo", "シェロ・カスティロ", "天空之城", "시엘로 카스티요"),
        "vampire-mansion" => pick(lang, "Dracula's Mansion", "ドラッキーの館", "多朗基馆", "드라키의 저택"),
        "toyrobo-comp" => "Story of Wonder",
        "vampire" => "Vampire",
        "boss-prelude" => pick(lang, "Versus", "バーサス", "对抗", "버서스"),
        "boss-battle" => pick(lang, "Fighting Oneself", "自分との戦い", "与自身的战斗", "자신과의 싸움"),
        "navi-customizer" => pick(lang, "Navi Customizer", "ナビカスタマイザー", "领航员个人化装置", "내비 커스터마이저"),
        "foreign-town" => pick(lang, "Determined Journey", "決意の旅", "坚定的旅程", "결의의 여정"),
        "undernet" => "Heel's Parade",
        "sad" => pick(lang, "Sad Rain", "悲しい雨", "悲伤的雨", "슬픈 비"),
        "heroism" => pick(lang, "Under Justice", "正義のもとに", "以正义之名", "정의 아래"),
        "asteroid-comp" => "Save Our Planet",
        "game-over" => "Game Over",
        "loser" => "Loser",
        "final-battle" => pick(lang, "VS. Duo", "VS.デューオ", "对决迪欧", "VS. 듀오"),
        "credits" => "Your Answer",
        // ROM-only extras:
        "winner" => pick(
            lang,
            "Enemy Deleted! (Short)",
            "Enemy Deleted!（ショート）",
            "Enemy Deleted!（短版）",
            "Enemy Deleted! (단축)",
        ),
        "virus-battle-alt" => pick(lang, "Cyber Battle (Alt)", "サイバーバトル（別版）", "赛博对战（备用版）", "사이버 배틀 (별도 버전)"),
        _ => return None,
    })
}

fn exe5_title(song: &str, lang: &str) -> Option<&'static str> {
    Some(match song {
        // Legacy Collection Vol. 2 — Rockman EXE 5 track order:
        "title-screen" => pick(
            lang,
            "Theme of MEGA MAN BATTLE NETWORK 5",
            "Theme of ROCKMAN EXE 5",
            "Theme of ROCKMAN EXE 5",
            "Theme of ROCKMAN EXE 5",
        ),
        "nebula-theme" => pick(lang, "Theme of Nebula", "ネビュラのテーマ", "星云", "네뷸라의 테마"),
        "acdc-town" => pick(lang, "Hometown", "ホームタウン", "Hometown", "홈타운"),
        "indoors" => pick(lang, "In the Room", "室内", "室内", "실내"),
        "scilab" => pick(lang, "Scientific Forefront", "科学最前線", "科学最前线", "과학 최전선"),
        "crises" => pick(lang, "Incident Occurrence!", "事件発生！", "事件发生！", "사건 발생!"),
        "transmission" => pick(lang, "Transmission!", "トランスミッション！", "程序传输！", "트랜스미션!"),
        "main-comp" => "Seek a Cord",
        "virus-battle" => pick(lang, "Battle Start!", "バトルスタート！", "来对战吧！", "배틀 스타트!"),
        "winner-0" => "Enemy Deleted!",
        "oran-island" => pick(lang, "Oran Island", "オラン島", "欧兰岛", "오란 섬"),
        "event-occurance" => pick(lang, "Abandoned Mine", "廃坑", "废矿坑", "폐광"),
        "drill-comp" => "Drill Crush!",
        "network" => "Network Space",
        "boss-prelude" => "Black Power",
        "liberate" => pick(lang, "Liberate Mission", "リベレートミッション", "解放任务", "리버레이트 미션"),
        "boss-battle" => pick(lang, "Powerful Enemy", "パワフルエネミー", "遭遇强敌", "파워풀 에너미"),
        "liberate-boss-fanfare" => pick(lang, "Liberation Complete!", "リベレート完了！", "解放终了！", "리버레이트 완료!"),
        "navi-customizer" => pick(lang, "Navi Customizer", "ナビカスタマイザー", "领航员个人化装置", "내비 커스터마이저"),
        "queen-bohemia" => pick(lang, "Luxury Liner", "豪華客船", "豪华客船", "호화 여객선"),
        "ship-comp" => "Quest in the Water",
        "end-city" => pick(lang, "End City", "エンドシティ", "安多市", "엔드 시티"),
        "castle-comp" => "Castle of Ninja!",
        "undernet" => "Depth",
        "sad" => pick(lang, "A Heart's Shadow", "心の影", "心之影", "마음의 그림자"),
        "you-are-not-alone" => pick(lang, "You're Not Alone!", "一人じゃないんだ！", "你不孤单！", "혼자가 아니야!"),
        "dark-chip-factory" => pick(lang, "Dark Chip Factory", "ダークチップファクトリー", "黑暗芯片工厂", "다크 칩 팩토리"),
        "factory-comp" => "A Total War",
        "trial" => "Trial",
        "1turn-delete" => pick(lang, "1 Turn Liberate!", "1ターンリベレート！", "一回合的解放！", "1턴 리버레이트!"),
        "game-over" => "Game Over",
        "loser" => "Loser",
        "final-battle" => pick(lang, "VS. Nebula Gray", "VS.ネビュラグレイ", "对决星云灰暗", "VS. 네뷸라 그레이"),
        "credits" => "Chain of Wish",
        // ROM-only short fanfare variant:
        "winner-1" => pick(
            lang,
            "Enemy Deleted! (Short)",
            "Enemy Deleted!（ショート）",
            "Enemy Deleted!（短版）",
            "Enemy Deleted! (단축)",
        ),
        _ => return None,
    })
}

fn ds_title(base: &str, lang: &str) -> Option<&'static str> {
    match base {
        "exe1-battle" => Some(pick(
            lang,
            "Battle Theme - EXE 1 STYLE -",
            "バトルテーマ - EXE 1 STYLE -",
            "战斗主题 - EXE 1 STYLE -",
            "배틀 테마 - EXE 1 STYLE -",
        )),
        "exe2-battle" => Some(pick(
            lang,
            "Battle Theme - EXE 2 STYLE -",
            "バトルテーマ - EXE 2 STYLE -",
            "战斗主题 - EXE 2 STYLE -",
            "배틀 테마 - EXE 2 STYLE -",
        )),
        "exe3-battle" => Some(pick(
            lang,
            "Battle Theme - EXE 3 STYLE -",
            "バトルテーマ - EXE 3 STYLE -",
            "战斗主题 - EXE 3 STYLE -",
            "배틀 테마 - EXE 3 STYLE -",
        )),
        "exe4-battle" => Some(pick(
            lang,
            "Battle Theme - EXE 4 STYLE -",
            "バトルテーマ - EXE 4 STYLE -",
            "战斗主题 - EXE 4 STYLE -",
            "배틀 테마 - EXE 4 STYLE -",
        )),
        "exe45-battle" => Some(pick(
            lang,
            "Battle Theme - EXE 4.5 STYLE -",
            "バトルテーマ - EXE 4.5 STYLE -",
            "战斗主题 - EXE 4.5 STYLE -",
            "배틀 테마 - EXE 4.5 STYLE -",
        )),
        "be-somewhere" => Some("Be Somewhere"),
        "opening" => Some(pick(
            lang,
            "Opening Theme (US/EU)",
            "オープニングテーマ（海外版）",
            "开场主题曲（欧美版）",
            "오프닝 테마 (해외판)",
        )),
        other => exe5_title(other, lang),
    }
}

fn exe45_title(song: &str, lang: &str) -> Option<&'static str> {
    Some(match song {
        // Sound BOX (Disc 3–4) + Star Force Legacy Collection DLC02 official zh-Hans titles:
        "title-screen" => pick(lang, "Title Screen", "タイトル", "Theme of ROCKMAN EXE 4.5", "타이틀"),
        "navi-select" => pick(lang, "Navi Select", "ナビセレクト", "PET画面", "내비 선택"),
        "internet" => pick(lang, "Internet", "インターネット", "Life in the Network", "인터넷"),
        "undernet" => pick(lang, "Undernet", "ウラインターネット", "Deep Inside", "언더넷"),
        "chaos-area" => pick(lang, "Chaos Area", "カオスエリア", "Chaos Area", "카오스 에어리어"),
        "virus-battle" => pick(lang, "Virus Battle", "ウイルスバトル", "战场", "바이러스 배틀"),
        "boss-battle" => pick(lang, "Boss Battle", "ボスバトル", "斗士之魂", "보스 배틀"),
        "tournament-battle" => pick(lang, "Tournament Battle", "トーナメントバトル", "淘汰赛对战", "토너먼트 배틀"),
        "advancement" => pick(lang, "Next Round", "勝ち進め！", "比赛进行中", "다음 라운드"),
        "champion" => pick(lang, "Official Tournament Champion", "オフィシャルトーナメント優勝", "冠军！", "공식 토너먼트 우승"),
        "instructions" => pick(lang, "How to Play", "遊び方", "操作教学", "게임 설명"),
        "metalman-game" => pick(lang, "MetalMan Challenge", "メタルマンのミニゲーム", "金属射击！", "메탈맨 미니게임"),
        "windman-game" => pick(lang, "WindMan Challenge", "ウインドマンのミニゲーム", "唤起疾风！", "윈드맨 미니게임"),
        "napalmman-game" => pick(lang, "NapalmMan Challenge", "ナパームマンのミニゲーム", "烧夷炸弹！", "네이팜맨 미니게임"),
        "iceman-game" => pick(lang, "IceMan Challenge", "アイスマンのミニゲーム", "寒冰谜题", "아이스맨 미니게임"),
        "math-drill" => pick(lang, "Math Drill", "計算ドリル", "计算练习", "계산 연습"),
        "searchman-game" => pick(lang, "SearchMan Challenge", "サーチマンのミニゲーム", "侦察任务", "서치맨 미니게임"),
        "credits" => pick(lang, "Staff Roll", "スタッフロール", "All Cast", "스태프 롤"),
        "megaman-theme" => pick(lang, "MegaMan Theme", "ロックマンのテーマ", "洛克人的主题曲", "록맨의 테마"),
        "roll-theme" => pick(lang, "Roll Theme", "ロールのテーマ", "萝露的主题曲", "롤의 테마"),
        "gutsman-theme" => pick(lang, "GutsMan Theme", "ガッツマンのテーマ", "气力人的主题曲", "거츠맨의 테마"),
        "numberman-theme" => pick(lang, "NumberMan Theme", "ナンバーマンのテーマ", "数字人的主题曲", "넘버맨의 테마"),
        "fireman-theme" => pick(lang, "FireMan Theme", "ファイアマンのテーマ", "火焰人的主题曲", "파이어맨의 테마"),
        "woodman-theme" => pick(lang, "WoodMan Theme", "ウッドマンのテーマ", "木头人的主题曲", "우드맨의 테마"),
        "elecman-theme" => pick(lang, "ElecMan Theme", "エレキマンのテーマ", "电力人的主题曲", "일렉맨의 테마"),
        "aquaman-theme" => pick(lang, "AquaMan Theme", "アクアマンのテーマ", "水人的主题曲", "아쿠아맨의 테마"),
        "thunderman-theme" => pick(lang, "ThunderMan Theme", "サンダーマンのテーマ", "闪电人的主题曲", "썬더맨의 테마"),
        "windman-theme" => pick(lang, "WindMan Theme", "ウインドマンのテーマ", "风人的主题曲", "윈드맨의 테마"),
        "searchman-theme" => pick(lang, "SearchMan Theme", "サーチマンのテーマ", "侦察人的主题曲", "서치맨의 테마"),
        "metalman-theme" => pick(lang, "MetalMan Theme", "メタルマンのテーマ", "金属人的主题曲", "메탈맨의 테마"),
        "junkman-theme" => pick(lang, "JunkMan Theme", "ジャンクマンのテーマ", "废铁人的主题曲", "정크맨의 테마"),
        "protoman-theme" => pick(lang, "ProtoMan Theme", "ブルースのテーマ", "布鲁斯的主题曲", "블루스의 테마"),
        "starman-theme" => pick(lang, "StarMan Theme", "スターマンのテーマ", "星星人的主题曲", "스타맨의 테마"),
        "napalmman-theme" => pick(lang, "NapalmMan Theme", "ナパームマンのテーマ", "烧夷弹人的主题曲", "네이팜맨의 테마"),
        "iceman-theme" => pick(lang, "IceMan Theme", "アイスマンのテーマ", "冰冻人的主题曲", "아이스맨의 테마"),
        "knightman-theme" => pick(lang, "KnightMan Theme", "ナイトマンのテーマ", "骑士人的主题曲", "나이트맨의 테마"),
        "shadowman-theme" => pick(lang, "ShadowMan Theme", "シャドーマンのテーマ", "阴影人的主题曲", "섀도맨의 테마"),
        "plantman-theme" => pick(lang, "PlantMan Theme", "プラントマンのテーマ", "植物人的主题曲", "플랜트맨의 테마"),
        "bass-theme" => pick(lang, "Bass Theme", "フォルテのテーマ", "佛鲁迪的主题曲", "포르테의 테마"),
        _ => return None,
    })
}

fn exegp_title(song: &str, lang: &str) -> Option<&'static str> {
    Some(match song {
        // ROCKMAN.EXE SOUND BOX Disc 6 (CPCA-10415, tracks 6-1..6-16):
        "title-screen" => pick(lang, "Main Theme (Title)", "メインテーマ（タイトル）", "主题曲（标题）", "메인 테마 (타이틀)"),
        "announcement" => pick(lang, "Battle Chip GP Opening", "バトルチップGP開催", "战斗芯片GP开幕", "배틀 칩 GP 개막"),
        "tender-moments" => pick(lang, "Character BGM 3 (Mayl)", "キャラクターBGM3（メイル）", "角色BGM3（美露）", "캐릭터 BGM 3 (메이루)"),
        "player-select" => pick(lang, "Character Select / Main Menu", "キャラクターセレクト/メインメニュー", "角色选择 / 主菜单", "캐릭터 선택 / 메인 메뉴"),
        "story" => pick(lang, "Character BGM 2 (Dex, Mary) / PET Menu", "キャラクターBGM2（デカオ、マリィ）/PETメニュー", "角色BGM2（迪卡欧、玛莉） / PET菜单", "캐릭터 BGM 2 (데카오, 마리) / PET 메뉴"),
        "chip-shop" => pick(lang, "Battle Chip Shop", "バトルチップショップ", "战斗芯片商店", "배틀 칩 상점"),
        "program-deck" => pick(lang, "Program Deck", "プログラムデッキ", "程序卡组", "프로그램 덱"),
        "tournament-select" => pick(lang, "Battle Chip GP Venue", "バトルチップGP会場", "战斗芯片GP会场", "배틀 칩 GP 회장"),
        "suspense" => pick(lang, "Character BGM 1 (Lan, Kai)", "キャラクターBGM1（熱斗、快太）", "角色BGM1（热斗、快太）", "캐릭터 BGM 1 (넷토, 카이타)"),
        "pet" => pick(lang, "Character BGM 4 (Chaud)", "キャラクターBGM4（炎山）", "角色BGM4（炎山）", "캐릭터 BGM 4 (엔잔)"),
        "navi-battle" => pick(lang, "Battle BGM 1", "バトルBGM1", "战斗BGM1", "배틀 BGM 1"),
        "rival-battle" => pick(lang, "Battle BGM 2 (Finals)", "バトルBGM2（決勝戦）", "战斗BGM2（决赛）", "배틀 BGM 2 (결승전)"),
        "final-battle" => pick(lang, "Battle BGM 3 (Final Battle, NetBattle)", "バトルBGM3（ファイナルバトル、通信対戦）", "战斗BGM3（最终战、联机对战）", "배틀 BGM 3 (파이널 배틀, 통신 대전)"),
        "victory" => pick(lang, "Matchups / Battle Victory!", "対戦カード/バトル勝利!", "对战表 / 战斗胜利！", "대진표 / 배틀 승리!"),
        "celebration" => pick(lang, "Battle Chip GP Champion", "バトルチップGP優勝", "战斗芯片GP夺冠", "배틀 칩 GP 우승"),
        "credits" => pick(lang, "Staff Roll", "スタッフロール", "制作人员名单", "스태프 롤"),
        _ => return None,
    })
}

fn exen1b_title(song: &str, lang: &str) -> Option<&'static str> {
    Some(match song {
        // ROCKMAN.EXE SOUND BOX Disc 6 (CPCA-10415, tracks 6-17..6-32):
        "title-screen" => pick(lang, "Main Theme (Title)", "メインテーマ（タイトル）", "主题曲（标题）", "메인 테마 (타이틀)"),
        "announcement" => pick(lang, "Battle Chip GP Opening / Free Battle", "バトルチップGP開催/フリーバトル", "战斗芯片GP开幕 / 自由对战", "배틀 칩 GP 개막 / 프리 배틀"),
        "player-select" => pick(lang, "Main Menu", "メインメニュー", "主菜单", "메인 메뉴"),
        "tender-moments" => pick(lang, "Internet Area", "インターネットエリア", "因特网区域", "인터넷 에어리어"),
        "story" => pick(lang, "PET Menu", "PETメニュー", "PET菜单", "PET 메뉴"),
        "suspense" => pick(lang, "Friend Battle Tournament", "フレンドバトル大会", "好友对战大会", "프렌드 배틀 대회"),
        "chip-shop" => pick(lang, "Battle Chip Shop", "バトルチップショップ", "战斗芯片商店", "배틀 칩 상점"),
        "tournament-select" => pick(lang, "Battle Chip GP Venue", "バトルチップGP会場", "战斗芯片GP会场", "배틀 칩 GP 회장"),
        "program-deck" => pick(lang, "Program Deck", "プログラムデッキ", "程序卡组", "프로그램 덱"),
        "navi-battle" => pick(lang, "Battle BGM 1", "バトルBGM1", "战斗BGM1", "배틀 BGM 1"),
        "rival-battle" => pick(lang, "Battle BGM 2 (Semifinals)", "バトルBGM2（準決勝）", "战斗BGM2（半决赛）", "배틀 BGM 2 (준결승)"),
        "pet" => pick(lang, "Bass Appears!", "フォルテ登場!", "佛鲁迪登场！", "포르테 등장!"),
        "final-battle" => pick(lang, "Battle BGM 3 (Finals)", "バトルBGM3（決勝戦）", "战斗BGM3（决赛）", "배틀 BGM 3 (결승전)"),
        "victory" => pick(lang, "Battle Victory!", "バトル勝利!", "战斗胜利！", "배틀 승리!"),
        "celebration" => pick(lang, "Battle Chip GP Champion", "バトルチップGP優勝", "战斗芯片GP夺冠", "배틀 칩 GP 우승"),
        "credits" => pick(lang, "Staff Roll", "スタッフロール", "制作人员名单", "스태프 롤"),
        _ => return None,
    })
}

fn exetm_title(song: &str, lang: &str) -> Option<&'static str> {
    Some(match song {
        // ROCKMAN EXE TRANSMISSION SOUND TRACK (SuperSweep, SRIN-1105, tracks 01–28):
        "title-screen" => pick(lang, "Title", "タイトル", "标题", "타이틀"),
        "peaceful-event" => pick(lang, "Peaceful Event", "平和イベント", "和平事件", "평화 이벤트"),
        "densan-area" => pick(lang, "Densan Area", "デンサンエリア", "电算区域", "덴산 에어리어"),
        "net-on-fire" => pick(lang, "Net on Fire", "火事のインターネット", "着火的因特网", "화재가 난 인터넷"),
        "eyecatch" => pick(lang, "Eye-Catch", "アイキャッチ", "过场插画", "아이캐치"),
        "nettos-room" => pick(lang, "Lan's Room", "熱斗の部屋", "热斗的房间", "넷토의 방"),
        "garden-comp" => pick(lang, "Garden Cyberworld", "庭園の電脳世界", "庭园的电脑世界", "정원의 전뇌세계"),
        "elec-town-comp" => pick(lang, "Electric Town Cyberworld", "電気街の電脳世界", "电器街的电脑世界", "전자상가의 전뇌세계"),
        "waterworks-comp" => pick(lang, "Waterworks Cyberworld", "水道局の電脳世界", "自来水局的电脑世界", "수도국의 전뇌세계"),
        "bank-comp" => pick(lang, "Bank Cyberworld", "銀行の電脳世界", "银行的电脑世界", "은행의 전뇌세계"),
        "navi-battle" => pick(lang, "Navi Battle", "ナビバトル", "领航员对战", "내비 배틀"),
        "clear" => pick(lang, "Clear", "クリア", "过关", "클리어"),
        "arcade-comp" => pick(lang, "Arcade Cyberworld", "ゲームセンターの電脳世界", "游戏厅的电脑世界", "오락실의 전뇌세계"),
        "power-plant-comp" => pick(lang, "Power Plant Cyberworld", "発電所の電脳世界", "发电厂的电脑世界", "발전소의 전뇌세계"),
        "suspicious-event" => pick(lang, "Suspicious Event", "怪しいイベント", "诡异事件", "수상한 이벤트"),
        "old-generation-area" => pick(lang, "Old Generation Area", "旧世代エリア", "旧世代区域", "구세대 에어리어"),
        "gravity-anomaly-area" => pick(lang, "Gravity Anomaly Area", "重力異常エリア", "重力异常区域", "중력 이상 에어리어"),
        "zero-gravity-area" => pick(lang, "Zero-Gravity Area", "無重力エリア", "无重力区域", "무중력 에어리어"),
        "zero-account" => pick(lang, "Zero Account", "ゼロアカウント", "零号账号", "제로 어카운트"),
        "vs-zero" => pick(lang, "VS. Zero", "vs.ゼロ", "VS. 杰洛", "VS. 제로"),
        "threat-event" => pick(lang, "Threat Appearance Event", "脅威の出現イベント", "威胁现身事件", "위협 출현 이벤트"),
        "new-determination" => pick(lang, "New Determination", "新たな決意", "新的决心", "새로운 결의"),
        "legendary-www-area" => pick(lang, "Legendary WWW Area", "伝説のWWWエリア", "传说中的WWW区域", "전설의 WWW 에어리어"),
        "www-ruins-comp" => pick(lang, "WWW Ruins Cyberworld", "WWW跡地の電脳世界", "WWW遗址的电脑世界", "WWW 옛터의 전뇌세계"),
        "undernet" => pick(lang, "Undernet", "ウラインターネット", "里因特网", "언더넷"),
        "firewall" => pick(lang, "Firewall", "ファイアウォール", "防火墙", "방화벽"),
        "dream-virus-r" => pick(lang, "Dream Virus R", "ドリームウイルスR", "梦幻病毒R", "드림 바이러스 R"),
        "revival-of-zero" => pick(lang, "Revival of Zero", "ゼロの復活", "杰洛复活", "제로의 부활"),
        "credits" => pick(lang, "Ending", "エンディング", "结局", "엔딩"),
        "game-over" => pick(lang, "Game Over", "ゲームオーバー", "Game Over", "게임 오버"),
        // JP-only vocal OP movie & ROM-only extra:
        "opening-vocal" => pick(
            lang,
            "Opening Movie (Kaze wo Tsukinukete)",
            "オープニングムービー（風を突き抜けて）",
            "开场动画（風を突き抜けて）",
            "오프닝 무비 (바람을 뚫고)",
        ),
        "unused-event" => pick(
            lang,
            "Unused Track (BM20_32)",
            "未使用曲（BM20_32）",
            "未使用曲目（BM20_32）",
            "미사용 곡 (BM20_32)",
        ),
        _ => return None,
    })
}

fn exews_title(song: &str, lang: &str) -> Option<&'static str> {
    Some(match song {
        // Rockman EXE WS (WonderSwan Color, 16 BGM tracks 0x01..=0x10):
        "title-screen" => pick(lang, "Title Screen", "タイトル画面", "标题画面", "타이틀 화면"),
        "peaceful" => pick(lang, "Peaceful", "平穏", "和平", "평온"),
        "suspense" => pick(lang, "Suspense", "不穏", "不安", "불안"),
        "customize" => pick(lang, "Customize Screen", "カスタマイズ画面", "自定义画面", "커스터마이즈 화면"),
        "fireman-stage" => pick(lang, "FireMan Stage", "ファイアマンステージ", "火焰人关卡", "파이어맨 스테이지"),
        "internet-area" => pick(lang, "Internet Area", "インターネットエリア", "因特网区域", "인터넷 에어리어"),
        "elecman-stage" => pick(lang, "ElecMan Stage", "エレキマンステージ", "电力人关卡", "일렉맨 스테이지"),
        "magicman-stage" => pick(lang, "MagicMan Stage", "マジックマンステージ", "魔术人关卡", "매직맨 스테이지"),
        "pharaohman-stage" => pick(lang, "PharaohMan Stage", "ファラオマンステージ", "法老王人关卡", "파라오맨 스테이지"),
        "snakeman-stage" => pick(lang, "SnakeMan Stage", "スネークマンステージ", "蛇人关卡", "스네이크맨 스테이지"),
        "www-area" => pick(lang, "WWW Area", "WWWエリア", "WWW区域", "WWW 에어리어"),
        "boss-battle" => pick(lang, "Boss Battle", "ボス戦", "头目战", "보스전"),
        "undernet" => pick(lang, "Undernet", "ウラインターネット", "里因特网", "언더넷"),
        "final-battle" => pick(lang, "VS. Gospel", "VS.ゴスペル", "VS. 戈斯巴鲁", "VS. 고스펠"),
        "credits" => pick(lang, "Staff Roll", "スタッフロール", "制作人员名单", "스태프 롤"),
        "ex-mode" => pick(lang, "EX Mode", "EXモード", "EX模式", "EX 모드"),
        _ => return None,
    })
}

fn exe6_title(song: &str, lang: &str) -> Option<&'static str> {
    Some(match song {
        // Legacy Collection Vol. 2 — Rockman EXE 6 track order:
        "title-screen" => pick(
            lang,
            "Theme of MEGA MAN BATTLE NETWORK 6",
            "Theme of ROCKMAN EXE 6",
            "Theme of ROCKMAN EXE 6",
            "Theme of ROCKMAN EXE 6",
        ),
        "www-theme" => pick(lang, "Organization", "組織", "组织", "조직"),
        "cyber-city" => pick(lang, "Central Town", "セントラルタウン", "中央镇", "센트럴 타운"),
        "indoors" => pick(lang, "In the Room", "室内", "室内", "실내"),
        "school" => pick(lang, "Cyber Academy", "才葉学園", "才叶学园", "사이바 학원"),
        "crises" => pick(lang, "Incident Occurrence!", "事件発生！", "事件发生！", "사건 발생!"),
        "transmission" => pick(lang, "Transmission!", "トランスミッション！", "程序传输！", "트랜스미션!"),
        "robo-control-comp" => "Blast Speed",
        "seaside-town" => pick(lang, "Seaside Town", "シーサイドタウン", "海边镇", "시사이드 타운"),
        "aquarium-comp" => "Aquarium Question",
        "shark-chase" => "Shark Panic!",
        "virus-battle" => "Battle Field",
        "winner-0" => "Enemy Deleted!",
        "green-town" => pick(lang, "Green Town", "グリーンタウン", "绿镇", "그린 타운"),
        "event-occurance" => pick(lang, "Doubt", "疑惑", "疑惑", "의혹"),
        "judge-tree-comp" => "Tree of Judgement",
        "boss-prelude" => "Distortion!",
        "boss-battle" => "Surge of Power!",
        "network" => "Digital Strider",
        "sky-town" => pick(lang, "Sky Town", "スカイタウン", "天空镇", "스카이 타운"),
        "sad" => pick(lang, "Promise", "約束", "约定", "약속"),
        "mr-weather-comp" => "Break the Storm",
        "cyberbeasts" => "Evil Spirit",
        "acdc-town" => pick(lang, "Hometown", "ホームタウン", "Hometown", "홈타운"),
        "happy" => pick(lang, "Hero!", "ヒーロー！", "英雄！", "히어로!"),
        "undernet" => "Danger Zone!",
        "navi-customizer" => pick(lang, "Navi Customizer", "ナビカスタマイザー", "领航员个人化装置", "내비 커스터마이저"),
        "expo" => pick(lang, "Parade!", "パレード！", "游行！", "퍼레이드!"),
        "graveyard-area" => "Graveyard",
        "game-over" => "Game Over",
        "loser" => "Loser",
        "pavilion" => pick(lang, "Secret Base", "秘密の本拠地", "秘密总部", "비밀 본거지"),
        "pavilion-comp" => "Two of Braves",
        "final-battle" => pick(lang, "Decisive Battle, Cyber Beasts!", "決戦、電脳獣！", "决战，电脑兽！", "결전, 전뇌수!"),
        "credits" => pick(lang, "Future ~ Epilogue", "未来 ~ Epilogue", "未来 ~ Epilogue", "미래 ~ Epilogue"),
        // ROM-only extras:
        "crossover-battle" => pick(
            lang,
            "Count -crossover ver.-",
            "伯爵 -crossover ver.-",
            "伯爵 -crossover ver.-",
            "백작 -crossover ver.-",
        ),
        "winner-1" => pick(
            lang,
            "Enemy Deleted! (Short)",
            "Enemy Deleted!（ショート）",
            "Enemy Deleted!（短版）",
            "Enemy Deleted! (단축)",
        ),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_exetm_catalog_track_has_localized_titles() {
        for track in saito_extract::EXETM_BGM_TRACKS {
            for lang in ["en", "ja", "zh-Hans", "ko"] {
                let title = track_title(saito_extract::EXETM_GAME, track.key, lang)
                    .unwrap_or_else(|| panic!("missing {lang} title for exetm/{}", track.key));
                assert!(!title.is_empty());
            }
        }
    }

    #[test]
    fn every_exews_catalog_track_has_localized_titles() {
        for track in saito_extract::EXEWS_BGM_TRACKS {
            for lang in ["en", "ja", "zh-Hans", "ko"] {
                let title = track_title(saito_extract::EXEWS_GAME, track.key, lang)
                    .unwrap_or_else(|| panic!("missing {lang} title for exews/{}", track.key));
                assert!(!title.is_empty());
            }
        }
    }
}
