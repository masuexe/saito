//! Settings page catalog, multi-language fuzzy search, and group jump anchors (`S-301`).

use crate::builds::search::{Query, SearchOptions};

/// Total number of top-level settings groups in `SettingsPage`.
pub const GROUP_COUNT: usize = 9;

/// Total number of searchable row slots in `SettingsPage` (`0..ROW_COUNT`).
pub const ROW_COUNT: usize = 78;

/// Runtime visibility flags matching the conditional `if ...:` blocks in `settings.slint`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Availability {
    pub can_update: bool,
    pub custom_themes_allowed: bool,
    pub has_chip_codes: bool,
    pub is_android: bool,
    pub show_exe1_oss_settings: bool,
    pub show_exe3_settings: bool,
    pub show_oss: bool,
    pub is_phone_app: bool,
    pub is_phone: bool,
    pub has_hd_art: bool,
    pub can_send_nearby: bool,
    pub can_move_install: bool,
}

#[derive(Clone, Copy)]
enum Cond {
    Always,
    CanUpdate,
    CustomThemes,
    ChipCodes,
    IsAndroid,
    ShowExe1Oss,
    ShowExe3,
    ShowOss,
    PhoneApp,
    PhoneOrPhoneApp,
    NoHdArt,
    CanSendNearby,
    CanMoveInstall,
}

impl Cond {
    fn is_available(self, a: &Availability) -> bool {
        match self {
            Self::Always => true,
            Self::CanUpdate => a.can_update,
            Self::CustomThemes => a.custom_themes_allowed,
            Self::ChipCodes => a.has_chip_codes,
            Self::IsAndroid => a.is_android,
            Self::ShowExe1Oss => a.show_exe1_oss_settings,
            Self::ShowExe3 => a.show_exe3_settings,
            Self::ShowOss => a.show_oss,
            Self::PhoneApp => a.is_phone_app,
            Self::PhoneOrPhoneApp => a.is_phone_app || a.is_phone,
            Self::NoHdArt => !a.has_hd_art,
            Self::CanSendNearby => a.can_send_nearby,
            Self::CanMoveInstall => a.can_move_install,
        }
    }
}

struct RowMeta {
    group: usize,
    /// Primary focusable nav ID (empty for non-focusable informational rows like Version).
    nav: &'static str,
    /// Extra top scroll room above this control when jumping to its group.
    top_room: f32,
    cond: Cond,
    /// English label / terms.
    en: &'static str,
    /// Multi-language keywords (Chinese, Japanese, Korean, aliases) for fuzzy search.
    keywords: &'static str,
}

const GROUP_KEYWORDS: [&str; GROUP_COUNT] = [
    "General 常规 一般 基本",
    "Builds 配卡 构筑 文件夹 フォルダ 덱",
    "Video Display 画面 显示 映像 グラフィック 화면",
    "Battle 对战 对战显示 バトル 배틀",
    "Audio Sound 音频 声音 音效 オーディオ 오디오",
    "Controls Input 操作 按键 控制 操作設定 조작",
    "Online Netplay 联机 网络 オンライン 온라인",
    "Data Assets Storage 数据 资源 文件 路径 データ 데이터",
    "About 关于 バージョン 情報 정보",
];

const ROWS: [RowMeta; ROW_COUNT] = [
    // ---- 0. General ---------------------------------------------------------------------------
    RowMeta { group: 0, nav: "set.name", top_room: 40.0, cond: Cond::Always, en: "Name player nickname", keywords: "玩家名称 名字 昵称 名前 プレイヤー名 이름" },
    RowMeta { group: 0, nav: "set.language", top_room: 40.0, cond: Cond::Always, en: "Language locale i18n", keywords: "语言 中文 日语 韩语 英语 言語 언어" },
    RowMeta { group: 0, nav: "set.updates", top_room: 40.0, cond: Cond::Always, en: "Check for updates auto update", keywords: "检查更新 自动更新 アップデート 更新 업데이트" },
    RowMeta { group: 0, nav: "set.check-now", top_room: 40.0, cond: Cond::CanUpdate, en: "Check now update", keywords: "立即检查 检查更新 今すぐ確認 업데이트 확인" },
    // ---- 1. Builds ----------------------------------------------------------------------------
    RowMeta { group: 1, nav: "set.search-fuzzy", top_room: 40.0, cond: Cond::Always, en: "Fuzzy cross-language search pinyin romaji abbreviations", keywords: "模糊 跨语言 搜索 检索 拼音 罗马音 配卡库 あいまい検索 퍼지 검색" },
    RowMeta { group: 1, nav: "set.search-desc", top_room: 40.0, cond: Cond::Always, en: "Search descriptions chip program patch card", keywords: "搜索说明 说明文本 效果 芯片 改造卡 配卡库 説明文検索 설명 검색" },
    RowMeta { group: 1, nav: "set.folder-merge-codes", top_room: 40.0, cond: Cond::ChipCodes, en: "Merge chip codes in folder classic list", keywords: "合并芯片代码 同名代码 文件夹 配卡库 チップコード統合 칩 코드 병합" },
    // ---- 2. Video -----------------------------------------------------------------------------
    RowMeta { group: 2, nav: "set.ui-theme", top_room: 72.0, cond: Cond::CustomThemes, en: "UI theme skin plugin saitotheme interface", keywords: "界面外观 UI主题 主题 皮肤 插件 テーマ 테마" },
    RowMeta { group: 2, nav: "set.ui-theme-import", top_room: 72.0, cond: Cond::CustomThemes, en: "Import theme saitotheme", keywords: "导入主题 主题 テーマ読込 테마 가져오기" },
    RowMeta { group: 2, nav: "set.ui-color", top_room: 72.0, cond: Cond::Always, en: "UI color accent palette tint interface", keywords: "界面外观 界面配色 配色 颜色 主题色 カラー 색상" },
    RowMeta { group: 2, nav: "set.animated-backdrop", top_room: 72.0, cond: Cond::Always, en: "Animated backdrop background video legacy collection", keywords: "界面外观 动态背景 背景 视频 動画背景 애니메이션 배경" },
    RowMeta { group: 2, nav: "set.motion", top_room: 72.0, cond: Cond::Always, en: "Reduce motion animation", keywords: "界面外观 减弱动态效果 动画 动效 視差効果 動作軽減 모션 줄이기" },
    RowMeta { group: 2, nav: "set.picture", top_room: 72.0, cond: Cond::Always, en: "Picture size scale resolution window", keywords: "窗口 性能 画面尺寸 大小 分辨率 缩放 画面サイズ 화면 크기" },
    RowMeta { group: 2, nav: "set.fullscreen", top_room: 72.0, cond: Cond::Always, en: "Full screen fullscreen window", keywords: "窗口 全屏 フルスクリーン 전체 화면" },
    RowMeta { group: 2, nav: "set.orientation", top_room: 72.0, cond: Cond::IsAndroid, en: "Screen orientation portrait landscape gravity rotate", keywords: "屏幕方向 竖屏 横屏 旋转 重力 画面の向き 화면 방향" },
    RowMeta { group: 2, nav: "set.status-bar", top_room: 72.0, cond: Cond::IsAndroid, en: "Hide status bar in landscape android", keywords: "横屏隐藏状态栏 状态栏 ステータスバー 상태 표시줄" },
    RowMeta { group: 2, nav: "set.performance-mode", top_room: 72.0, cond: Cond::Always, en: "Performance mode handheld low-power cpu fps", keywords: "性能模式 掌机 低功耗 流畅 省电 パフォーマンスモード 성능 모드" },
    RowMeta { group: 2, nav: "set.reduce-flashes", top_room: 72.0, cond: Cond::Always, en: "Reduce flashes white screen photosensitive", keywords: "减弱闪光 闪光 护眼 フラッシュ軽減 깜빡임 줄이기" },
    RowMeta { group: 2, nav: "set.text", top_room: 72.0, cond: Cond::Always, en: "Sharp text graphics enhancements font", keywords: "画面增强 清晰文字 字体 文字 シャープテキスト 선명한 텍스트" },
    RowMeta { group: 2, nav: "set.hud", top_room: 72.0, cond: Cond::Always, en: "Sharp HUD graphics enhancements frames banners", keywords: "画面增强 清晰HUD 界面 边框 シャープHUD 선명한 HUD" },
    RowMeta { group: 2, nav: "set.smooth", top_room: 72.0, cond: Cond::Always, en: "Smooth motion graphics enhancements scrolling", keywords: "画面增强 平滑移动 丝滑 スムーズモーション 부드러운 움직임" },
    RowMeta { group: 2, nav: "set.fill", top_room: 72.0, cond: Cond::Always, en: "Fill the window widescreen stage", keywords: "画面增强 填满窗口 宽屏 ウィンドウに合わせる 창 채우기" },
    RowMeta { group: 2, nav: "set.hd-chip-art", top_room: 72.0, cond: Cond::Always, en: "HD chip art high resolution legacy collection", keywords: "画面增强 高清芯片卡图 卡图 高清 高解像度チップ 고해상도 칩 아트" },
    // ---- 3. Battle ----------------------------------------------------------------------------
    RowMeta { group: 3, nav: "set.opponent-hp-position", top_room: 72.0, cond: Cond::Always, en: "Opponent HP position above below original", keywords: "对手HP位置 血量 血条 位置 相手HP表示位置 상대 HP 위치" },
    RowMeta { group: 3, nav: "set.opponent-name-display", top_room: 72.0, cond: Cond::Always, en: "Opponent name display navi player id hidden", keywords: "对手名称 名字 领航员 玩家ID 隐藏 相手名表示 상대 이름 표시" },
    RowMeta { group: 3, nav: "set.tournament-intro-color", top_room: 72.0, cond: Cond::Always, en: "Tournament intro color hologram scanlines exe4", keywords: "锦标赛开场颜色 入场配色 锦标赛 颜色 全息 トーナメント演出カラー 토너먼트 인트로 색상" },
    RowMeta { group: 3, nav: "set.exe3-hud-style", top_room: 72.0, cond: Cond::ShowExe3, en: "HUD Custom style EXE3 white black", keywords: "EXE3 HUD 选卡风格 白版 黑版 样式 カスタム画面" },
    RowMeta { group: 3, nav: "set.hide-aura-number", top_room: 72.0, cond: Cond::Always, en: "Hide aura number LifeAura 200 EXE4 EXE5", keywords: "隐藏光环数值 光环 ドリームオーラ 200 EXE4 EXE5 오라 숫자 숨기기" },
    RowMeta { group: 3, nav: "set.sync-dark-buster-arm", top_room: 72.0, cond: Cond::Always, en: "Dark buster arm EXE5 Sol Cross Bass Cross", keywords: "暗洛克人炮臂 炮臂配色 EXE5 ダークロックマン バスター腕 다크 버스터 암" },
    // ---- 4. Audio -----------------------------------------------------------------------------
    RowMeta { group: 4, nav: "set.music", top_room: 40.0, cond: Cond::Always, en: "Music volume mute BGM", keywords: "音乐 音量 静音 BGM 音楽 음량 음악" },
    RowMeta { group: 4, nav: "set.effects", top_room: 40.0, cond: Cond::Always, en: "Sound effects SFX volume mute", keywords: "音效 音量 静音 効果音 효과음" },
    RowMeta { group: 4, nav: "set.music-library", top_room: 72.0, cond: Cond::Always, en: "Music library browse tracks favorites BGM", keywords: "背景音乐 音乐库 收藏 曲目 サウンドテスト ミュージックライブラリ 음악 라이브러리" },
    RowMeta { group: 4, nav: "set.favorite-bgm", top_room: 72.0, cond: Cond::Always, en: "Battle favorite BGM random order", keywords: "背景音乐 对战收藏BGM 收藏 随机 顺序 轮播 お気に入りBGM 즐겨찾기 BGM" },
    RowMeta { group: 4, nav: "set.menu-bgm", top_room: 72.0, cond: Cond::Always, en: "Main menu BGM title theme", keywords: "背景音乐 主菜单BGM 菜单音乐 メニューBGM 메인 메뉴 BGM" },
    RowMeta { group: 4, nav: "set.exe4-cut-in-sfx", top_room: 72.0, cond: Cond::Always, en: "EXE4 cut-in sound dimming sparkle SFX", keywords: "各作音频 EXE4切入音效 切入 暗屏 音效 カットイン効果音 컷인 효과음" },
    RowMeta { group: 4, nav: "set.exe5ds-music", top_room: 72.0, cond: Cond::Always, en: "EXE5DS battle music arranged DS themes", keywords: "各作音频 EXE5DS对战音乐 DS音乐 编曲 DSバトルBGM" },
    RowMeta { group: 4, nav: "set.exe5ds-voices", top_room: 72.0, cond: Cond::Always, en: "EXE5DS battle voices Lan MegaMan ProtoMan Colonel", keywords: "各作音频 EXE5DS对战语音 DS语音 语音 ボイス 음성" },
    RowMeta { group: 4, nav: "set.mic-shout", top_room: 72.0, cond: Cond::Always, en: "EXE5DS Crisis Microphone Danger microphone shout", keywords: "危机麦克风 麦克风 呐喊 マイク 마이크" },
    RowMeta { group: 4, nav: "set.mic-sensitivity", top_room: 72.0, cond: Cond::Always, en: "Mic sensitivity microphone gain", keywords: "麦克风灵敏度 灵敏度 增益 マイク感度 마이크 감도" },
    RowMeta { group: 4, nav: "set.mic-test", top_room: 72.0, cond: Cond::Always, en: "Mic test thresholds low medium high", keywords: "麦克风测试 测试 マイクテスト 마이크 테스트" },
    RowMeta { group: 4, nav: "set.quick-shout-tier", top_room: 72.0, cond: Cond::Always, en: "Quick-Shout tier volume 3-tier", keywords: "快捷呐喊档位 呐喊 档位 クイックシャウト 퀵 샤우트" },
    // ---- 5. Controls --------------------------------------------------------------------------
    RowMeta { group: 5, nav: "set.key", top_room: 68.0, cond: Cond::Always, en: "Key Pad bindings controls reset buttons up down left right start select navi change quick shout modern command shortcut", keywords: "按键 键位 绑定 手柄 重置按键 切人 快捷键 キーコンフィグ パッド 버튼 키 설정" },
    RowMeta { group: 5, nav: "set.keyboard-only", top_room: 72.0, cond: Cond::Always, en: "Keyboard-only custom screen disable mouse touch", keywords: "操作选项 纯键盘选卡 禁用鼠标 触屏 选卡 キーボード専用 키보드 전용" },
    RowMeta { group: 5, nav: "set.input-display", top_room: 72.0, cond: Cond::Always, en: "Input display live button presses command history", keywords: "操作选项 输入显示 按键显示 指令历史 キーディスプレイ 입력 표시" },
    RowMeta { group: 5, nav: "set.modern-mode", top_room: 72.0, cond: Cond::Always, en: "Modern command mode classic one-button specials", keywords: "现代指令模式 现代模式 经典 一键指令 モダン操作 모던 모드" },
    RowMeta { group: 5, nav: "set.modern-preset", top_room: 72.0, cond: Cond::Always, en: "Modern preset EXE2 EXE3 EXE4 EXE5 EXE6", keywords: "现代预设 预设 指令预设 モダンプリセット 모던 프리셋" },
    RowMeta { group: 5, nav: "set.landscape-pad", top_room: 72.0, cond: Cond::PhoneApp, en: "Landscape touch pad on-screen controls mobile", keywords: "触屏操作 横屏虚拟手柄 虚拟按键 触屏 仮想パッド 터치 패드" },
    RowMeta { group: 5, nav: "set.touch-layout", top_room: 72.0, cond: Cond::PhoneOrPhoneApp, en: "Touch pad layout customize button positions sizes", keywords: "触屏操作 虚拟按键布局 触屏布局 自定义 タッチレイアウト 터치 레이아웃" },
    // ---- 6. Online ----------------------------------------------------------------------------
    RowMeta { group: 6, nav: "set.delay", top_room: 40.0, cond: Cond::Always, en: "Input delay frames auto ping rollback", keywords: "输入延迟 延迟 帧 回滚 入力遅延 입력 지연" },
    RowMeta { group: 6, nav: "set.server", top_room: 40.0, cond: Cond::Always, en: "Signaling server url ws wss", keywords: "信令服务器 服务器 地址 シグナリングサーバー 시그널링 서버" },
    RowMeta { group: 6, nav: "set.auto-upload", top_room: 40.0, cond: Cond::Always, en: "Auto-upload replays recent replays feed", keywords: "自动上传录像 录像 上传 リプレイ自動アップロード 리플레이 자동 업로드" },
    // ---- 7. Data & Assets ---------------------------------------------------------------------
    RowMeta { group: 7, nav: "set.collection", top_room: 72.0, cond: Cond::Always, en: "Collection folder Legacy Collection Vol. 1 Vol. 2 dat ROMs", keywords: "游戏资源 合集目录 合集 文件夹 资源 コレクションフォルダ 컬렉션 폴더" },
    RowMeta { group: 7, nav: "set.hd-chip-art-import", top_room: 72.0, cond: Cond::NoHdArt, en: "HD art archive vol1.dat vol2.dat exe6.dat import", keywords: "游戏资源 高清卡图资源包 卡图 导入 HDアート 고해상도 아트" },
    RowMeta { group: 7, nav: "set.exe5ds-rom", top_room: 72.0, cond: Cond::Always, en: "EXE5DS ROM nds Double Team DS Sol Cross Danger", keywords: "游戏资源 EXE5DS ROM nds 太阳交叉 DS ROM" },
    RowMeta { group: 7, nav: "set.nearby", top_room: 72.0, cond: Cond::CanSendNearby, en: "Send to phone Wi-Fi nearby transfer Legacy Collection", keywords: "游戏资源 发送至手机 传输 手机 WiFi スマホへ送信 휴대폰으로 전송" },
    RowMeta { group: 7, nav: "set.folder", top_room: 72.0, cond: Cond::Always, en: "Your files data folder show move storage", keywords: "存储 用户数据目录 数据目录 文件夹 迁移 データフォルダ 데이터 폴더" },
    RowMeta { group: 7, nav: "set.install-folder", top_room: 72.0, cond: Cond::CanMoveInstall, en: "App location install folder move app windows", keywords: "存储 应用安装位置 安装目录 迁移应用 インストール先 앱 위치" },
    RowMeta { group: 7, nav: "set.abd-format", top_room: 72.0, cond: Cond::Always, en: "ABD usage stats export LOG CSV JSONL", keywords: "存储 统计 ABD使用统计 统计 导出 ABD統計 ABD 통계" },
    // ---- 8. About -----------------------------------------------------------------------------
    RowMeta { group: 8, nav: "", top_room: 40.0, cond: Cond::Always, en: "Version build", keywords: "版本 バージョン 버전" },
    RowMeta { group: 8, nav: "set.about", top_room: 92.0, cond: Cond::Always, en: "Made with Show licenses open source credits", keywords: "开源许可 许可 致谢 ライセンス 오픈소스 라이선스" },
    // Appended slot (60) rendered in group 2 directly below `set.animated-backdrop` (`S-311`).
    RowMeta { group: 2, nav: "set.animated-backdrop-in-battle", top_room: 72.0, cond: Cond::Always, en: "Animated backdrop in battle keep playing pause", keywords: "界面外观 动态背景 对战动态背景 对战中不暂停 暂停 背景 视频 バトル中動的背景 배틀 중 동적 배경" },
    RowMeta { group: 7, nav: "set.oss-rom", top_room: 72.0, cond: Cond::ShowOss, en: "EXEOSS OSS Operate Shooting Star NDS ROM B6XJ", keywords: "游戏资源 流星洛克人 镜像 ロックマン エグゼ オペレート シューティングスター 록맨 에그제" },
    RowMeta { group: 3, nav: "set.classic-deletion-firework", top_room: 72.0, cond: Cond::ShowExe1Oss, en: "Deletion firework EXE1 EXEOSS OSS spiral classic radial orbs", keywords: "玩家击破烟花 死亡烟花 烟花 特效 螺旋 元祖 直线 EXE1 EXEOSS OSS デリート演出 渦巻き 初代風 삭제 폭죽 나선 클래식" },
    RowMeta { group: 4, nav: "set.oss-voices", top_room: 72.0, cond: Cond::ShowExe1Oss, en: "EXEOSS OSS battle voices EXE1 Lan MegaMan Shooting Star", keywords: "各作音频 EXEOSS对战语音 OSS对战语音 EXE1语音 流星洛克人 DS语音 语音 ボイス 음성" },
    RowMeta { group: 3, nav: "set.same-opponent-colors", top_room: 72.0, cond: Cond::ShowExe1Oss, en: "Opponent colors EXE1 EXEOSS OSS original same palette", keywords: "对手配色 对手颜色 同色 原版 相手の色 同じ色 상대 색상 같은 색" },
    RowMeta { group: 7, nav: "set.exe45-rom", top_room: 72.0, cond: Cond::Always, en: "EXE4.5 EXE45 GBA ROM BR4J SAITO_EXE45_ROM music BGM backgrounds", keywords: "游戏资源 背景 音乐 曲库 镜像 音楽 배경 음악" },
    RowMeta { group: 7, nav: "set.exegp-rom", top_room: 72.0, cond: Cond::Always, en: "EXEGP Battle Chip GP Battle Chip Challenge BNBCC GBA ROM A89J A89E SAITO_EXEGP_ROM music BGM backgrounds", keywords: "游戏资源 背景 音乐 曲库 镜像 音楽 배경 음악" },
    RowMeta { group: 0, nav: "set.name-code.import", top_room: 40.0, cond: Cond::Always, en: "ID recovery code 2FA restore transfer token unique player name", keywords: "恢复码 身份码 密钥 导入 重置 唯一ID 找回 换机 復旧コード リカバリーコード 복구 코드" },
    RowMeta { group: 5, nav: "set.oss-shield-shortcut", top_room: 72.0, cond: Cond::ShowOss, en: "EXEOSS OSS Star MegaMan Y shield B+← shortcut", keywords: "流星洛克人 举盾 护盾 一键 B+左 シールド 실드" },
    RowMeta { group: 3, nav: "set.left-align-chip-names", top_room: 72.0, cond: Cond::Always, en: "EXE4.5 chip name alignment hand left center", keywords: "手牌 芯片名称 对齐 居中 左对齐 チップ名 左寄せ 中央 칩 이름 정렬" },
    RowMeta { group: 4, nav: "set.exe45-navi-bgm", top_room: 72.0, cond: Cond::Always, en: "EXE4.5 build editor Navi theme music BGM character", keywords: "构筑编辑 领航员 主题曲 角色音乐 ナビ テーマ曲 ビルド編集 내비 테마곡 빌드 편집" },
    RowMeta { group: 7, nav: "set.exen1b-rom", top_room: 72.0, cond: Cond::Always, en: "EXEN1B N1 Battle WonderSwan Color WSC ROM SAITO_EXEN1B_ROM music BGM", keywords: "游戏资源 音乐 曲库 镜像 音楽 배경 음악 ワンダースワン" },
    RowMeta { group: 7, nav: "set.exetm-rom", top_room: 72.0, cond: Cond::Always, en: "EXETM Transmission MMNT GameCube GCN RVZ ISO GCM ZIP ROM SAITO_EXETM_ROM music BGM", keywords: "游戏资源 传输 音乐 曲库 镜像 トランスミッション ゲームキューブ 音楽 배경 음악" },
    RowMeta { group: 0, nav: "set.preload-games", top_room: 40.0, cond: Cond::Always, en: "Preload games background prewarm startup instant switch mainline all", keywords: "后台预热世代 预加载 预热 启动 加载 卡顿 切换 世代 正作 全部 プリロード 事前読み込み 切り替え 사전 로드 미리 불러오기" },
    RowMeta { group: 7, nav: "set.exews-rom", top_room: 72.0, cond: Cond::Always, en: "EXEWS Rockman EXE WS WonderSwan Color WSC ROM SAITO_EXEWS_ROM music BGM", keywords: "游戏资源 音乐 曲库 镜像 音楽 배경 음악 ワンダースワン" },
    RowMeta { group: 5, nav: "set.show-back-special", top_room: 72.0, cond: Cond::Always, en: "Show B+← button hide battle shortcut B+Left", keywords: "显示 B左 B+左 B← 隐藏 一键 按键提示 按钮 ボタンを表示 버튼 표시" },
    RowMeta { group: 7, nav: "set.pon-sp", top_room: 72.0, cond: Cond::Always, en: "EXEPoN Phantom of Network DoJa ScratchPad SP MFi music BGM", keywords: "游戏资源 音乐 曲库 音楽 배경 음악" },
    RowMeta { group: 7, nav: "set.lon-sp", top_room: 72.0, cond: Cond::Always, en: "EXELoN Legend of Network DoJa ScratchPad SP MFi music BGM", keywords: "游戏资源 音乐 曲库 音楽 배경 음악" },
];

/// Evaluated visibility & counts for the current settings search query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchResult {
    pub row_visible: [bool; ROW_COUNT],
    pub group_visible: [bool; GROUP_COUNT],
    pub group_counts: [i32; GROUP_COUNT],
    pub total: i32,
}

impl Default for SearchResult {
    fn default() -> Self {
        Self {
            row_visible: [true; ROW_COUNT],
            group_visible: [true; GROUP_COUNT],
            group_counts: [0; GROUP_COUNT],
            total: 0,
        }
    }
}

/// Filter all settings rows against `raw_query`, respecting platform/feature `avail`.
pub fn evaluate(raw_query: &str, avail: &Availability) -> SearchResult {
    let trimmed = raw_query.trim();
    if trimmed.is_empty() {
        return SearchResult::default();
    }
    let query = Query::with_options(
        trimmed,
        SearchOptions { match_description: true, fuzzy_multilang: true },
    );
    if query.is_empty() {
        return SearchResult::default();
    }

    let mut out = SearchResult {
        row_visible: [false; ROW_COUNT],
        group_visible: [false; GROUP_COUNT],
        group_counts: [0; GROUP_COUNT],
        total: 0,
    };

    for (idx, row) in ROWS.iter().enumerate() {
        if !row.cond.is_available(avail) {
            continue;
        }
        let group_kw = GROUP_KEYWORDS[row.group];
        let matched = query
            .match_item(row.en, &[row.keywords, group_kw, row.nav], None, &[])
            .is_some();
        if matched {
            out.row_visible[idx] = true;
            out.group_visible[row.group] = true;
            out.group_counts[row.group] += 1;
            out.total += 1;
        }
    }
    out
}

/// First focusable control ID and top scroll room for jumping to `group`, taking current
/// platform availability and optional active search filter into account.
pub fn first_anchor(group: usize, avail: &Availability, active_search: Option<&SearchResult>) -> Option<(&'static str, f32)> {
    if group >= GROUP_COUNT {
        return None;
    }
    for (idx, row) in ROWS.iter().enumerate() {
        if row.group != group || row.nav.is_empty() || !row.cond.is_available(avail) {
            continue;
        }
        if let Some(res) = active_search {
            if !res.row_visible[idx] {
                continue;
            }
        }
        // In About, leave extra room above `set.about` only when the Version row (58) above it is shown.
        let room = if row.nav == "set.about" && active_search.is_some_and(|r| !r.row_visible[58]) {
            40.0
        } else {
            row.top_room
        };
        return Some((row.nav, room));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desktop_avail() -> Availability {
        Availability {
            can_update: true,
            custom_themes_allowed: false,
            has_chip_codes: true,
            is_android: false,
            show_exe1_oss_settings: true,
            show_exe3_settings: true,
            show_oss: true,
            is_phone_app: false,
            is_phone: false,
            has_hd_art: false,
            can_send_nearby: true,
            can_move_install: false,
        }
    }

    #[test]
    fn empty_query_shows_everything() {
        let res = evaluate("", &desktop_avail());
        assert!(res.row_visible.iter().all(|&v| v));
        assert!(res.group_visible.iter().all(|&v| v));
        assert_eq!(res.total, 0);
    }

    #[test]
    fn matches_chinese_pinyin_and_english_keywords() {
        let avail = desktop_avail();
        let zh = evaluate("配卡", &avail);
        assert!(zh.group_visible[1]);
        assert!(zh.row_visible[4] && zh.row_visible[5] && zh.row_visible[6]);

        let py = evaluate("peika", &avail);
        assert!(py.group_visible[1]);
        assert!(py.total >= 3);

        let bgm = evaluate("bgm", &avail);
        assert!(bgm.group_visible[4]);
        assert!(bgm.row_visible[31] && bgm.row_visible[32] && bgm.row_visible[33]);

        let rom = evaluate("exe5ds", &avail);
        assert!(rom.group_visible[4]); // EXE5DS music/voices/mic
        assert!(rom.group_visible[7]); // EXE5DS ROM
        assert!(rom.row_visible[53]);
    }

    #[test]
    fn hides_platform_unavailable_rows_from_search() {
        let desktop = desktop_avail();
        for (query, slot) in [("EXE4.5", 65), ("EXEGP", 66), ("BR4J", 65), ("A89J", 66), ("A89E", 66), ("BNBCC", 66), ("EXEN1B", 71), ("WSC", 71), ("EXETM", 72), ("Transmission", 72), ("RVZ", 72), ("EXEWS", 74), ("WSC", 74), ("Phantom", 76), ("Legend of Network", 77)] {
            let result = evaluate(query, &desktop);
            assert!(result.row_visible[slot], "{query}");
        }
        let res = evaluate("orientation", &desktop);
        assert!(!res.row_visible[14]);
        assert_eq!(res.total, 0);

        let mut android = desktop;
        android.is_android = true;
        let res_android = evaluate("orientation", &android);
        assert!(res_android.row_visible[14]);
        assert_eq!(res_android.total, 1);

        let mut no_exe1_oss = desktop;
        no_exe1_oss.show_exe1_oss_settings = false;
        let res_hidden = evaluate("firework", &no_exe1_oss);
        assert!(!res_hidden.row_visible[62]);
        assert_eq!(res_hidden.total, 0);
        let res_shown = evaluate("firework", &desktop);
        assert!(res_shown.row_visible[62]);
        assert_eq!(res_shown.total, 1);

        let voices_hidden = evaluate("OSS对战语音", &no_exe1_oss);
        assert!(!voices_hidden.row_visible[63]);
        assert_eq!(voices_hidden.total, 0);
        let voices_shown = evaluate("OSS对战语音", &desktop);
        assert!(voices_shown.row_visible[63]);
        assert_eq!(voices_shown.total, 1);
        assert!(evaluate("左对齐", &desktop).row_visible[69]);
        assert!(evaluate("领航员主题曲", &desktop).row_visible[70]);
        assert!(evaluate("对手配色", &desktop).row_visible[64]);
        assert!(!evaluate("对手配色", &no_exe1_oss).row_visible[64]);
        assert!(evaluate("预热", &desktop).row_visible[73]);
        assert!(evaluate("preload", &desktop).row_visible[73]);
        assert!(evaluate("プリロード", &desktop).row_visible[73]);
    }

    #[test]
    fn back_special_button_is_searchable_without_oss() {
        let avail = Availability { show_oss: false, ..desktop_avail() };
        for query in ["B左", "B+←", "按键提示", "B+Left"] {
            let result = evaluate(query, &avail);
            assert!(result.row_visible[75], "{query}");
            assert_eq!(first_anchor(5, &avail, Some(&result)), Some(("set.show-back-special", 72.0)), "{query}");
        }
    }

    #[test]
    fn merge_codes_search_requires_chip_codes() {
        let mut avail = desktop_avail();
        assert!(evaluate("合并芯片代码", &avail).row_visible[6]);
        avail.has_chip_codes = false;
        assert!(!evaluate("合并芯片代码", &avail).row_visible[6]);
    }

    #[test]
    fn first_anchor_skips_hidden_controls() {
        let mut avail = desktop_avail();
        // Without custom themes, Video's first control is `set.ui-color`.
        assert_eq!(first_anchor(2, &avail, None).map(|(id, _)| id), Some("set.ui-color"));
        // With custom themes enabled, Video's first control is `set.ui-theme`.
        avail.custom_themes_allowed = true;
        assert_eq!(first_anchor(2, &avail, None).map(|(id, _)| id), Some("set.ui-theme"));
        // With search active matching only `set.fill` in Video, anchor jumps directly to `set.fill`.
        let filtered = evaluate("填满窗口", &avail);
        assert_eq!(first_anchor(2, &avail, Some(&filtered)).map(|(id, _)| id), Some("set.fill"));
    }
}
