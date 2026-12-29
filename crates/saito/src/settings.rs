//! The player's settings, kept between runs: a TOML file in the app's data folder (`crate::paths::settings`),
//! written each time one changes and read as the app starts. A setting the file leaves out (or one it can't
//! read) is the app's own default.
//!
//! A screen that remembers something of its own (the builds Practice last used, the rounds last played) keeps
//! it by a key in [`Settings::remembered`], so it adds no field here.

use crate::input::{BUTTONS, Bindings, bind_name, bind_named, pad_name, pad_named};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The most a name is, as the lobby carries it.
pub const NAME_LENGTH: usize = saito_frontend::lobby::NAME_LENGTH;

/// The signaling server used when neither `$SAITO_SIGNAL` nor `Settings::signaling_server` is set.
pub const DEFAULT_SIGNAL_SERVER: &str = "wss://matchmaking.exessrhub.top";

/// The longest signaling server URL kept in settings.
pub const SIGNAL_SERVER_LENGTH: usize = 256;

/// Minimum and maximum scale multipliers for customizable virtual touch pad controls.
pub const TOUCH_SCALE_MIN: f32 = 0.6;
pub const TOUCH_SCALE_MAX: f32 = 1.6;

/// Minimum and maximum sensitivity gain for EXE5DS Danger microphone input.
pub const MIC_SENSITIVITY_MIN: f32 = saito_audio::mic::SENSITIVITY_MIN;
pub const MIC_SENSITIVITY_MAX: f32 = saito_audio::mic::SENSITIVITY_MAX;

/// Position offset (fraction of pad container) and size multiplier for one virtual touch pad control.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TouchControlLayout {
    pub dx: f32,
    pub dy: f32,
    pub scale: f32,
}

impl Default for TouchControlLayout {
    fn default() -> Self {
        Self { dx: 0.0, dy: 0.0, scale: 1.0 }
    }
}

impl TouchControlLayout {
    pub fn sanitized(self) -> Self {
        let dx = if self.dx.is_finite() { self.dx.clamp(-1.0, 1.0) } else { 0.0 };
        let dy = if self.dy.is_finite() { self.dy.clamp(-1.0, 1.0) } else { 0.0 };
        let scale = if self.scale.is_finite() { self.scale.clamp(TOUCH_SCALE_MIN, TOUCH_SCALE_MAX) } else { 1.0 };
        Self { dx, dy, scale }
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Landscape shortcuts can be hidden independently of the gameplay buttons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TouchActionLayout {
    #[serde(flatten)]
    pub pos: TouchControlLayout,
    pub hidden: bool,
}

impl TouchActionLayout {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Customizable virtual touch pad controls for one screen orientation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TouchPadLayout {
    #[serde(skip_serializing_if = "TouchControlLayout::is_default")]
    pub dpad: TouchControlLayout,
    #[serde(skip_serializing_if = "TouchControlLayout::is_default")]
    pub a: TouchControlLayout,
    #[serde(skip_serializing_if = "TouchControlLayout::is_default")]
    pub b: TouchControlLayout,
    #[serde(skip_serializing_if = "TouchControlLayout::is_default")]
    pub l: TouchControlLayout,
    #[serde(skip_serializing_if = "TouchControlLayout::is_default")]
    pub r: TouchControlLayout,
    #[serde(skip_serializing_if = "TouchControlLayout::is_default")]
    pub select: TouchControlLayout,
    #[serde(skip_serializing_if = "TouchControlLayout::is_default")]
    pub start: TouchControlLayout,
    #[serde(skip_serializing_if = "TouchControlLayout::is_default")]
    pub back_special: TouchControlLayout,
    #[serde(skip_serializing_if = "TouchControlLayout::is_default")]
    pub modern: TouchControlLayout,
    #[serde(skip_serializing_if = "TouchActionLayout::is_default")]
    pub pad_toggle: TouchActionLayout,
    #[serde(skip_serializing_if = "TouchActionLayout::is_default")]
    pub rotate: TouchActionLayout,
    #[serde(skip_serializing_if = "TouchActionLayout::is_default")]
    pub menu: TouchActionLayout,
}

impl TouchPadLayout {
    pub const LAST_CONTROL: i32 = 11;

    pub fn action_mut(&mut self, index: i32) -> Option<&mut TouchActionLayout> {
        match index {
            9 => Some(&mut self.pad_toggle),
            10 => Some(&mut self.rotate),
            11 => Some(&mut self.menu),
            _ => None,
        }
    }

    pub fn get_mut(&mut self, index: i32) -> Option<&mut TouchControlLayout> {
        Some(match index {
            0 => &mut self.dpad,
            1 => &mut self.a,
            2 => &mut self.b,
            3 => &mut self.l,
            4 => &mut self.r,
            5 => &mut self.select,
            6 => &mut self.start,
            7 => &mut self.back_special,
            8 => &mut self.modern,
            _ => &mut self.action_mut(index)?.pos,
        })
    }

    pub fn sanitized(mut self) -> Self {
        for index in 0..=Self::LAST_CONTROL {
            if let Some(pos) = self.get_mut(index) {
                *pos = pos.sanitized();
            }
        }
        self
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Portrait and landscape virtual touch pad layouts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TouchPadLayouts {
    #[serde(skip_serializing_if = "TouchPadLayout::is_default")]
    pub portrait: TouchPadLayout,
    #[serde(skip_serializing_if = "TouchPadLayout::is_default")]
    pub landscape: TouchPadLayout,
}

impl TouchPadLayouts {
    pub fn for_orientation_mut(&mut self, landscape: bool) -> &mut TouchPadLayout {
        if landscape { &mut self.landscape } else { &mut self.portrait }
    }

    pub fn sanitized(self) -> Self {
        Self { portrait: self.portrait.sanitized(), landscape: self.landscape.sanitized() }
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Background game preloading policy after startup (`4OK`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreloadGamesPref {
    /// Load other games only when selected (default on mobile/web to conserve RAM).
    Off,
    /// Prewarm mainline games (EXE1–EXE6) sequentially in the background after startup.
    Mainline,
    /// Prewarm all playable games sequentially in the background after startup.
    All,
}

impl Default for PreloadGamesPref {
    fn default() -> Self {
        #[cfg(any(target_os = "android", target_os = "ios", target_arch = "wasm32"))]
        {
            Self::Off
        }
        #[cfg(not(any(target_os = "android", target_os = "ios", target_arch = "wasm32")))]
        {
            Self::Mainline
        }
    }
}

impl PreloadGamesPref {
    pub fn as_index(self) -> usize {
        match self {
            Self::Off => 0,
            Self::Mainline => 1,
            Self::All => 2,
        }
    }

    pub fn from_index(index: i32) -> Self {
        match index.rem_euclid(3) {
            1 => Self::Mainline,
            2 => Self::All,
            _ => Self::Off,
        }
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn includes(self, category: crate::games::GameCategory) -> bool {
        match self {
            Self::Off => false,
            Self::Mainline => category == crate::games::GameCategory::Mainline,
            Self::All => true,
        }
    }
}

/// EXE3 HUD & Custom Screen version policy (`Settings::exe3_hud_style`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Exe3HudStylePref {
    /// Derive White vs Black from the build's exclusive Giga chips or Style.
    #[default]
    Auto,
    /// Always use EXE3 White's HUD and Custom Screen.
    White,
    /// Always use EXE3 Black's green pointed banners and monochrome Custom Screen.
    Black,
}

impl Exe3HudStylePref {
    pub fn as_index(self) -> usize {
        match self {
            Self::Auto => 0,
            Self::White => 1,
            Self::Black => 2,
        }
    }

    pub fn from_index(index: i32) -> Self {
        match index.rem_euclid(3) {
            1 => Self::White,
            2 => Self::Black,
            _ => Self::Auto,
        }
    }

    pub fn is_auto(&self) -> bool {
        *self == Self::Auto
    }

    pub fn to_render(self) -> saito_frontend::game::Exe3HudStyle {
        match self {
            Self::Auto => saito_frontend::game::Exe3HudStyle::Auto,
            Self::White => saito_frontend::game::Exe3HudStyle::White,
            Self::Black => saito_frontend::game::Exe3HudStyle::Black,
        }
    }

    pub fn from_render(style: saito_frontend::game::Exe3HudStyle) -> Self {
        match style {
            saito_frontend::game::Exe3HudStyle::Auto => Self::Auto,
            saito_frontend::game::Exe3HudStyle::White => Self::White,
            saito_frontend::game::Exe3HudStyle::Black => Self::Black,
        }
    }
}

/// Opponent navi in-battle HP display position (`Settings::opponent_hp_position`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpponentHpPositionPref {
    /// Follow each game's original placement (above head in EXE3, below feet in EXE4–6).
    #[default]
    Original,
    /// Always show above the opponent navi's head.
    Above,
    /// Always show below the opponent navi's feet.
    Below,
}

impl OpponentHpPositionPref {
    pub fn as_index(self) -> usize {
        match self {
            Self::Original => 0,
            Self::Above => 1,
            Self::Below => 2,
        }
    }

    pub fn from_index(index: i32) -> Self {
        match index.rem_euclid(3) {
            1 => Self::Above,
            2 => Self::Below,
            _ => Self::Original,
        }
    }

    pub fn is_original(&self) -> bool {
        *self == Self::Original
    }

    pub fn to_render(self) -> saito_frontend::game::OpponentHpPosition {
        match self {
            Self::Original => saito_frontend::game::OpponentHpPosition::Original,
            Self::Above => saito_frontend::game::OpponentHpPosition::Above,
            Self::Below => saito_frontend::game::OpponentHpPosition::Below,
        }
    }

    pub fn from_render(pos: saito_frontend::game::OpponentHpPosition) -> Self {
        match pos {
            saito_frontend::game::OpponentHpPosition::Original => Self::Original,
            saito_frontend::game::OpponentHpPosition::Above => Self::Above,
            saito_frontend::game::OpponentHpPosition::Below => Self::Below,
        }
    }
}

/// Top-right turn-1 opponent name display mode (`Settings::opponent_name_display`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpponentNameDisplayPref {
    /// Show the opponent's character (Navi) name as in the original games.
    #[default]
    Original,
    /// Show the opponent's player ID / nickname (falls back to character name when unavailable).
    PlayerId,
    /// Hide the top-right opponent name completely.
    Hidden,
}

impl OpponentNameDisplayPref {
    pub fn as_index(self) -> usize {
        match self {
            Self::Original => 0,
            Self::PlayerId => 1,
            Self::Hidden => 2,
        }
    }

    pub fn from_index(index: i32) -> Self {
        match index.rem_euclid(3) {
            1 => Self::PlayerId,
            2 => Self::Hidden,
            _ => Self::Original,
        }
    }

    pub fn is_original(&self) -> bool {
        *self == Self::Original
    }

    pub fn to_render(self) -> saito_frontend::game::OpponentNameDisplay {
        match self {
            Self::Original => saito_frontend::game::OpponentNameDisplay::Original,
            Self::PlayerId => saito_frontend::game::OpponentNameDisplay::PlayerId,
            Self::Hidden => saito_frontend::game::OpponentNameDisplay::Hidden,
        }
    }

    pub fn from_render(mode: saito_frontend::game::OpponentNameDisplay) -> Self {
        match mode {
            saito_frontend::game::OpponentNameDisplay::Original => Self::Original,
            saito_frontend::game::OpponentNameDisplay::PlayerId => Self::PlayerId,
            saito_frontend::game::OpponentNameDisplay::Hidden => Self::Hidden,
        }
    }
}

/// Number of user-saved custom color slots in UI color and Tournament intro color pickers (`S-303`).
pub const COLOR_SLOT_COUNT: usize = 6;

/// Minimum and maximum UI surface brightness fine-tuning percentage (`S-302`).
pub const UI_SURFACE_SHIFT_MIN: i8 = -20;
pub const UI_SURFACE_SHIFT_MAX: i8 = 20;

/// UI background/panel tone preset (`Settings::ui_surface_tone`, `S-302`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiSurfaceTone {
    /// Default dark PET cyber surfaces.
    #[default]
    Dark,
    /// High-contrast light surfaces tinted with the active accent color.
    Light,
}

impl UiSurfaceTone {
    // Keep the saved preference intact while the light palette is being refined.
    pub(crate) const LIGHT_ENABLED: bool = false;

    pub(crate) fn light_active(self) -> bool {
        Self::LIGHT_ENABLED && self.is_light()
    }

    pub fn is_dark(&self) -> bool {
        *self == Self::Dark
    }

    pub fn is_light(self) -> bool {
        self == Self::Light
    }

    pub fn as_index(self) -> i32 {
        match self {
            Self::Dark => 0,
            Self::Light => 1,
        }
    }

    pub fn from_index(index: i32) -> Self {
        if index == 1 { Self::Light } else { Self::Dark }
    }
}

fn is_zero_i8(v: &i8) -> bool {
    *v == 0
}

fn all_slots_empty(slots: &[String]) -> bool {
    slots.iter().all(|s| s.trim().is_empty())
}

fn normalize_color_slots(raw: &[String]) -> [Option<String>; COLOR_SLOT_COUNT] {
    let mut out: [Option<String>; COLOR_SLOT_COUNT] = Default::default();
    for (dst, src) in out.iter_mut().zip(raw.iter()) {
        let trimmed = src.trim();
        if !trimmed.is_empty() {
            *dst = Some(trimmed.to_string());
        }
    }
    out
}

fn set_color_slot(slots: &mut Vec<String>, index: usize, value: Option<String>) {
    if index >= COLOR_SLOT_COUNT {
        return;
    }
    if slots.len() < COLOR_SLOT_COUNT {
        slots.resize(COLOR_SLOT_COUNT, String::new());
    }
    slots[index] = value.map(|s| s.trim().to_string()).unwrap_or_default();
    while slots.last().is_some_and(|s| s.is_empty()) {
        slots.pop();
    }
}

/// Tournament hologram intro color preference (`Settings::tournament_intro_color`, `S-224`).
///
/// Serializes cleanly as a preset name (`"red"`, `"yellow"`, `"blue"`, ...) or `"#RRGGBB"`,
/// and omits itself from `settings.toml` when set to the default EXE4 green.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TournamentIntroColorPref(pub saito_frontend::game::TournamentIntroColor);

impl TournamentIntroColorPref {
    pub const DEFAULT: Self = Self(saito_frontend::game::TournamentIntroColor::GREEN);

    pub fn is_default(&self) -> bool {
        self.0.is_default()
    }

    pub fn to_render(self) -> saito_frontend::game::TournamentIntroColor {
        self.0
    }

    pub fn from_render(color: saito_frontend::game::TournamentIntroColor) -> Self {
        Self(color.sanitized())
    }
}

impl Serialize for TournamentIntroColorPref {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0.to_config_str())
    }
}

impl<'de> Deserialize<'de> for TournamentIntroColorPref {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Ok(Self(saito_frontend::game::TournamentIntroColor::parse(&s).unwrap_or_default()))
    }
}

/// Battle favorite BGM rotation mode (`Settings::favorite_battle_bgm`, `S-135`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FavoriteBgmMode {
    /// Do not override battle BGM with favorite tracks.
    #[default]
    Off,
    /// Pick a random favorite track each round (avoiding consecutive repeats when possible).
    Random,
    /// Step through favorite tracks in order, advancing each round.
    Sequential,
}

impl FavoriteBgmMode {
    pub const COUNT: usize = 3;

    pub fn as_index(self) -> usize {
        match self {
            Self::Off => 0,
            Self::Random => 1,
            Self::Sequential => 2,
        }
    }

    pub fn from_index(index: i32) -> Self {
        match index.rem_euclid(Self::COUNT as i32) {
            1 => Self::Random,
            2 => Self::Sequential,
            _ => Self::Off,
        }
    }

    pub fn is_off(&self) -> bool {
        *self == Self::Off
    }
}

/// When to show the battle input display (`Settings::input_display`, `S-236`, `S-247`):
/// Online matches show local live button highlights only (no history or frame counts);
/// Practice also shows command-input history with frame counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputDisplayPref {
    /// Off by default (Practice's own menu toggle still works independently).
    #[default]
    Off,
    /// Show automatically whenever a gamepad is being used.
    Gamepad,
    /// Always show during Practice and Online battles (gamepad, keyboard, or touch).
    On,
}

impl InputDisplayPref {
    pub const COUNT: usize = 3;

    pub fn as_index(self) -> usize {
        match self {
            Self::Off => 0,
            Self::Gamepad => 1,
            Self::On => 2,
        }
    }

    pub fn from_index(index: i32) -> Self {
        match index.rem_euclid(Self::COUNT as i32) {
            1 => Self::Gamepad,
            2 => Self::On,
            _ => Self::Off,
        }
    }

    pub fn is_off(&self) -> bool {
        *self == Self::Off
    }
}

/// Mobile screen orientation preference (`Settings::screen_orientation`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenOrientation {
    /// Lock upright portrait everywhere (default).
    #[default]
    Portrait,
    /// Lock landscape everywhere (allows 180-degree sensor flip).
    Landscape,
    /// Portrait in menus/lobby/builds; automatically landscape in battles, spectating, and replays.
    BattleLandscape,
    /// Follow the device's gravity / system auto-rotate setting.
    Auto,
}

impl ScreenOrientation {
    pub const COUNT: usize = 4;

    pub fn as_index(self) -> usize {
        match self {
            Self::Portrait => 0,
            Self::Landscape => 1,
            Self::BattleLandscape => 2,
            Self::Auto => 3,
        }
    }

    pub fn from_index(index: i32) -> Self {
        match index.rem_euclid(Self::COUNT as i32) {
            1 => Self::Landscape,
            2 => Self::BattleLandscape,
            3 => Self::Auto,
            _ => Self::Portrait,
        }
    }
}

/// Effective orientation lock sent to the mobile OS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrientationLock {
    /// Follow system auto-rotate / gravity (`SCREEN_ORIENTATION_UNSPECIFIED`).
    Auto,
    /// Lock upright portrait (`SCREEN_ORIENTATION_PORTRAIT`).
    Portrait,
    /// Lock landscape with 180-degree sensor flip (`SCREEN_ORIENTATION_SENSOR_LANDSCAPE`).
    Landscape,
}

impl OrientationLock {
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub fn as_android_mode(self) -> i32 {
        match self {
            Self::Auto => 0,
            Self::Portrait => 1,
            Self::Landscape => 2,
        }
    }
}

/// Resolve the active OS orientation lock from the saved preference, whether a full-screen battle/viewer is
/// active, and any temporary manual override (editor preview or in-battle toggle).
pub fn resolve_orientation(pref: ScreenOrientation, in_battle: bool, override_landscape: Option<bool>) -> OrientationLock {
    if let Some(landscape) = override_landscape {
        return if landscape { OrientationLock::Landscape } else { OrientationLock::Portrait };
    }
    match pref {
        ScreenOrientation::Portrait => OrientationLock::Portrait,
        ScreenOrientation::Landscape => OrientationLock::Landscape,
        ScreenOrientation::BattleLandscape => {
            if in_battle {
                OrientationLock::Landscape
            } else {
                OrientationLock::Portrait
            }
        }
        ScreenOrientation::Auto => OrientationLock::Auto,
    }
}

/// Named DoJa folders contain only Saito's encoded battle setup. The original
/// single-build fields remain readable until the first explicit library change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DojaFolder {
    pub name: String,
    pub build: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DojaLibrary {
    pub chosen: usize,
    pub folders: Vec<DojaFolder>,
}

/// What the file keeps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The player's name, shown to their opponent.
    pub name: String,
    /// Local 2FA-style recovery code (`SAITO-XXXX-XXXX-XXXX-XXXX`) proving ownership of the player's unique ID.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name_recovery_code: String,
    /// Normalized HTTPS (or loopback HTTP) origin that confirmed [`Settings::name_recovery_code`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name_recovery_origin: String,
    /// Replacement recovery code persisted before `/api/name/rotate` so interrupted rotations can be reconciled.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name_recovery_pending: String,
    /// The language, by its code (`ja`); none: the system's.
    pub language: Option<String>,
    /// Active UI theme ID (`pet-hd` or a user `.saitotheme` ID).
    pub ui_theme: String,
    /// Optional UI accent color override (`""` = follow active game, preset ID like `"cyan"`, `"hue:<deg>"`, or `"#RRGGBB"`; S-279, S-302).
    pub ui_color: String,
    /// Secondary highlights share the primary color's scope, with independent values.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ui_secondary_color: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ui_secondary_colors_by_game: BTreeMap<String, String>,
    /// When true, each game generation (`exe1`..`exe6`, `oss`) uses its own color from [`Settings::ui_colors_by_game`] (`S-302`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ui_color_per_game: bool,
    /// Per-game UI accent color overrides (game ID -> preset ID or `"#RRGGBB"`, absent/empty = follow game; `S-302`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ui_colors_by_game: BTreeMap<String, String>,
    /// UI surface tone preset (`dark` or `light`, `S-302`).
    #[serde(default, skip_serializing_if = "UiSurfaceTone::is_dark")]
    pub ui_surface_tone: UiSurfaceTone,
    /// UI surface brightness fine-tune offset in percent (`-20..=20`, default `0`; `S-302`).
    #[serde(default, skip_serializing_if = "is_zero_i8")]
    pub ui_surface_shift: i8,
    /// User-saved custom color slots for the UI color picker (`COLOR_SLOT_COUNT` slots, empty string = unused; `S-303`).
    #[serde(default, skip_serializing_if = "all_slots_empty")]
    pub ui_color_slots: Vec<String>,
    /// User-saved custom color slots for the tournament intro color picker (`COLOR_SLOT_COUNT` slots, empty string = unused; `S-303`).
    #[serde(default, skip_serializing_if = "all_slots_empty")]
    pub tournament_intro_color_slots: Vec<String>,
    /// Play the Legacy Collection looping animated backdrop video when available (`v1.dat` / `v2.dat`, S-279).
    pub animated_backdrop: bool,
    /// Keep the animated backdrop playing during battles instead of pausing it (`S-311`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub animated_backdrop_in_battle: bool,
    /// The game last used: the one the app opens on.
    pub game: Option<String>,
    /// Recently selected games (most recent first, capped at 4) for quick access in the 2A switcher.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recent_games: Vec<String>,
    /// Background preloading policy for non-active games after startup (`4OK`).
    #[serde(default, skip_serializing_if = "PreloadGamesPref::is_default")]
    pub preload_games: PreloadGamesPref,
    /// The most the battle's picture is, in multiples of 240 by 160; 0: the largest that fits.
    pub picture_size: u32,
    pub full_screen: bool,
    /// On-screen virtual touch pad shown over the battle in mobile landscape.
    pub landscape_touch_pad: bool,
    /// Hide Android's top status bar in landscape orientation.
    pub hide_landscape_status_bar: bool,
    /// Mobile screen orientation preference (portrait, landscape, battle-only landscape, or follow gravity).
    pub screen_orientation: ScreenOrientation,
    /// Pure keyboard mode on the custom screen: disables mouse/touch chip selection.
    pub keyboard_only_custom: bool,
    /// Show the on-screen B+Back button in supported games. Physical bindings stay active.
    pub show_back_special: bool,
    /// Use the back-special shortcut as native Y for Star MegaMan.
    pub oss_shield_shortcut: bool,
    /// When to show the live battle input display & command-input history (`S-236`).
    #[serde(skip_serializing_if = "InputDisplayPref::is_off")]
    pub input_display: InputDisplayPref,
    /// Motion turned down: everything is a cut. None: as the system asks.
    pub reduce_motion: Option<bool>,
    /// Performance mode for handhelds and low-power CPUs: caps CPU render density, skips multi-pass
    /// smooth motion, and hides animated UI backdrops during battle.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub performance_mode: bool,
    /// An installed app asks saito's GitHub releases at start whether a newer one is out (saito-updater).
    pub check_updates: bool,
    /// Match item descriptions and card effect text in build/ruleset library searches (default `false`, `S-197`).
    pub search_match_description: bool,
    /// Enable fuzzy (pinyin, romaji, GBA abbreviations, CJK subsequence) and cross-language matching in library searches (default `true`, `S-197`).
    pub search_fuzzy_multilang: bool,
    /// Merge same-name chips in the Folder editor's library into one row with inline code pills (default `true`; `false` = classic one-row-per-code list, `S-240`).
    pub folder_merge_codes: bool,
    /// Preferred separator for the build quick-naming helper (`" "`, `"·"`, `"-"`, `"_"`).
    pub build_name_sep: String,
    /// Custom placeholder template for the build quick-naming helper.
    pub build_name_format: String,
    /// The graphics enhancements battles are drawn with (`Enhancements`), each on or off; all off, as the game
    /// draws them. Sharp text: the strings in a font at the window's resolution.
    pub sharp_text: bool,
    /// Sharp HUD: the HUD's and the custom screen's frames, words and numbers redrawn at the window's resolution.
    pub sharp_hud: bool,
    /// Smooth motion: what the game moves in whole pixels drawn between them (the background's glide, the gauge's
    /// fill, the banners' squash, the custom screen's slide).
    pub smooth_motion: bool,
    /// Fill the window: the picture as wide and as tall as the window at its multiple, the HUD to its edges.
    pub fill_window: bool,
    /// Soften sudden full-screen white flashes in battle (photosensitive accessibility).
    pub reduce_flashes: bool,
    /// Hide the "200" number on LifeAura barriers (EXE4–5).
    pub hide_aura_number: bool,
    /// Sync EXE5 Dark/Light MegaMan's buster arm palette with his body palette (Normal, Sol Cross, Bass Cross).
    pub sync_dark_buster_arm: bool,
    /// Present EXE1/OSS player deletion orbs as Classic Mega Man straight-radial fireworks instead of the original ROM spiral.
    pub classic_deletion_firework: bool,
    /// Show both players in the local palette in EXE1 and OSS.
    pub same_opponent_colors: bool,
    /// Left-align enhanced hand labels in Real Operation.
    pub left_align_chip_names: bool,
    /// EXE3 HUD & Custom Screen version policy (`auto` from build, always `white`, or always `black`).
    #[serde(skip_serializing_if = "Exe3HudStylePref::is_auto")]
    pub exe3_hud_style: Exe3HudStylePref,
    /// Opponent navi HP position (`original` per game, always `above`, or always `below`).
    #[serde(skip_serializing_if = "OpponentHpPositionPref::is_original")]
    pub opponent_hp_position: OpponentHpPositionPref,
    #[serde(skip_serializing_if = "OpponentNameDisplayPref::is_original")]
    pub opponent_name_display: OpponentNameDisplayPref,
    /// Color for EXE4's tournament hologram intro (preset name or `#RRGGBB`, `S-224`).
    #[serde(skip_serializing_if = "TournamentIntroColorPref::is_default")]
    pub tournament_intro_color: TournamentIntroColorPref,
    /// Use Legacy Collection high-resolution chip artwork when available.
    pub hd_chip_art: bool,
    /// 0 to 100.
    pub music: u32,
    pub effects: u32,
    /// Independent one-tap mute toggles preserving the configured `music` / `effects` slider levels (`S-304`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub music_muted: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub effects_muted: bool,
    /// Play the dimming-sparkle SFX (`0x10D`) on EXE4 cut-ins, which are silent in the original GBA game (`S-180`).
    pub exe4_cut_in_sfx: bool,
    /// Play the active Navi's theme music in the EXE4.5 build editor (always overrides menu/submenu BGM while editing).
    pub exe45_navi_bgm: bool,
    /// Ordered list of favorited looping tracks (`"<game>/<song>"`, `S-135`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub favorite_music: Vec<String>,
    /// Optional subset of `favorite_music` used for favorite draws (empty = use all favorites).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub favorite_pool: Vec<String>,
    /// Auto-play favorite tracks in battle, switching each round (`S-135`).
    #[serde(skip_serializing_if = "FavoriteBgmMode::is_off")]
    pub favorite_battle_bgm: FavoriteBgmMode,
    /// Legacy global custom main-menu BGM (`"<game>/<song>"`, `S-135`); migrated into `menu_bgms` on load (`S-144`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub menu_bgm: Option<String>,
    /// Per-game custom main-menu BGM (`<game_id>` -> `"<track_game>/<song>"`, looping only; absent = game's title theme, `S-144`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub menu_bgms: BTreeMap<String, String>,
    /// When true, top-level Menu and secondary sub-screens (Play/Practice/Builds/Replays/Settings) use separate BGM slots
    /// (default: false = single unified menu BGM across all menu screens).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub split_menu_bgm: bool,
    /// Per-game custom secondary/submenu BGM (`<game_id>` -> `"<track_game>/<song>"`, looping only; absent = game's Internet theme).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub submenu_bgms: BTreeMap<String, String>,
    /// Per-game local BGM overrides for `StageMode::Escalating` (Normal / Single Match Point / Double Match Point).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub escalating_bgms: BTreeMap<String, EscalatingBgmOverrides>,
    /// Optional bound battle background (`"<game>:<background>"` pool key) per looping track (`"<game>/<song>"`, `S-146`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub music_backgrounds: BTreeMap<String, String>,
    /// Netplay's input delay, in frames: the value the lobby starts with (the library's
    /// `NetOptions::input_delay`).
    pub input_delay: u32,
    /// When true, automatically calculate netplay's input delay from the measured ping and jitter
    /// when a match starts (locked for the match; manual override still works in-match).
    pub auto_input_delay: bool,
    /// Custom signaling server URL (`ws://...` or `wss://...`); empty uses `DEFAULT_SIGNAL_SERVER`.
    pub signaling_server: String,
    /// Automatically upload completed online match replays to the signaling server's recent-replays feed.
    /// On by default (S-168).
    pub auto_upload_replays: bool,
    /// The folder the player chose the Legacy Collection's install in, where Steam doesn't list it (docs/app.md
    /// §17); none: Steam's alone.
    pub legacy_collection: Option<std::path::PathBuf>,
    /// Additional Legacy Collection folders chosen by the player (e.g. Vol. 1 and Vol. 2 kept in separate folders
    /// outside Steam), merged together with [`Settings::legacy_collection`] and Steam's installs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub legacy_collections: Vec<std::path::PathBuf>,
    /// A separately chosen OSS image. Mobile keeps a private copy instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oss_rom: Option<std::path::PathBuf>,
    /// Optional presentation-only GBA images by cartridge code.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra_gba_roms: BTreeMap<String, std::path::PathBuf>,
    /// Optional WonderSwan Color Rockman EXE N1 Battle (`.wsc`) image for music playback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exen1b_rom: Option<std::path::PathBuf>,
    /// Optional WonderSwan Color Rockman EXE WS (`.wsc`) image for music playback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exews_rom: Option<std::path::PathBuf>,
    /// Desktop ScratchPads are read in place. Never store temporary picker paths.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub doja_sp: BTreeMap<String, std::path::PathBuf>,
    /// Encoded folder and battle settings. Never contains source data.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pon_build: Vec<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lon_build: Vec<u8>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub doja_folders: BTreeMap<String, DojaLibrary>,
    /// Optional GameCube Rockman EXE Transmission (`.rvz`/`.iso`/`.gcm`/`.zip`/`.gcnbgm`) image for music playback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exetm_rom: Option<std::path::PathBuf>,
    /// True only when `exetm_rom` points to a Saito-extracted managed `.gcnbgm` audio pack under the data folder.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exetm_rom_managed: bool,
    /// Optional external folder scanned recursively for GBA and DS saves and `.saitotactic` builds (S-161).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saves_folder: Option<std::path::PathBuf>,
    /// Optional path to an EXE5DS (`.nds`) ROM for DS-authentic SolCross, Danger HUD artwork & battle music.
    pub exe5ds_rom: Option<std::path::PathBuf>,
    /// Whether EXE5 default / background / escalating battles use arranged EXE5DS battle music when a DS ROM is loaded.
    pub exe5ds_music: bool,
    /// Whether EXE5 battles play EXE5DS battle voices (Lan, MegaMan, ProtoMan, Colonel) when a DS ROM is loaded.
    pub exe5ds_voices: bool,
    /// Whether EXE1 and OSS battles play OSS battle voices (Lan, MegaMan, Shooting Star MegaMan) when an OSS ROM is loaded.
    pub oss_voices: bool,
    /// Opt-in privacy-first EXE5DS Danger microphone shout detection (default `false`).
    pub mic_shout_enabled: bool,
    /// Microphone sensitivity multiplier for EXE5DS Crisis Shout (`0.25..=4.0`, default `1.0`).
    pub mic_sensitivity: f32,
    /// Simulated shout volume tier sent by Quick-Shout key/button in Real 3-Tier mode (`1` = Low, `2` = Medium, `3` = High).
    pub quick_shout_tier: u8,
    /// Whether Modern Mode one-button commands are enabled locally in Practice / Allowed rooms (default `false` = Classic).
    pub modern_enabled: bool,
    /// Whether EXE4.5 Real Operation Auto Charge is enabled locally in Practice / Allowed rooms (default `false`).
    pub real_op_auto_charge_enabled: bool,
    /// Selected Modern Mode preset ID per game key (e.g. `"exe3"` -> `"exe3/varswrd-elemsonic"`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub modern_presets: BTreeMap<String, String>,
    /// The keys and the pad buttons bound, by the GBA button's name; one left out is the default.
    pub keys: BTreeMap<String, String>,
    pub pad: BTreeMap<String, String>,
    /// What screens remember, by their own keys (`play.build.<game>`).
    pub remembered: BTreeMap<String, String>,
    /// Custom virtual touch pad button offsets and sizes, separately for portrait and landscape.
    #[serde(skip_serializing_if = "TouchPadLayouts::is_default")]
    pub touch_pad_layout: TouchPadLayouts,
}

/// Per-game local BGM overrides for `StageMode::Escalating` (Normal / Single Match Point / Double Match Point).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EscalatingBgmOverrides {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normal: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub match_point: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub final_round: Option<String>,
}

impl EscalatingBgmOverrides {
    pub fn is_empty(&self) -> bool {
        self.normal.is_none() && self.match_point.is_none() && self.final_round.is_none()
    }

    pub fn get(&self, tier: usize) -> Option<&str> {
        match tier {
            0 => self.normal.as_deref(),
            1 => self.match_point.as_deref(),
            2 => self.final_round.as_deref(),
            _ => None,
        }
    }

    pub fn set(&mut self, tier: usize, key: Option<String>) {
        let slot = match tier {
            0 => &mut self.normal,
            1 => &mut self.match_point,
            2 => &mut self.final_round,
            _ => return,
        };
        *slot = key.filter(|k| crate::music::is_eligible_loop_key(k));
    }

    pub fn sanitize(&mut self) {
        for slot in [&mut self.normal, &mut self.match_point, &mut self.final_round] {
            if let Some(k) = slot.as_deref() {
                let migrated = migrate_legacy_track_key(k);
                if crate::music::is_eligible_loop_key(&migrated) {
                    *slot = Some(migrated);
                } else {
                    *slot = None;
                }
            }
        }
    }
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            name: crate::moderation::DEFAULT_PLAYER_NAME.into(),
            name_recovery_code: String::new(),
            name_recovery_origin: String::new(),
            name_recovery_pending: String::new(),
            language: None,
            ui_theme: crate::themes::DEFAULT_THEME.into(),
            ui_color: String::new(),
            ui_secondary_color: String::new(),
            ui_secondary_colors_by_game: BTreeMap::new(),
            ui_color_per_game: false,
            ui_colors_by_game: BTreeMap::new(),
            ui_surface_tone: UiSurfaceTone::Dark,
            ui_surface_shift: 0,
            ui_color_slots: Vec::new(),
            tournament_intro_color_slots: Vec::new(),
            animated_backdrop: true,
            animated_backdrop_in_battle: false,
            game: None,
            recent_games: Vec::new(),
            preload_games: PreloadGamesPref::default(),
            picture_size: 0,
            full_screen: false,
            landscape_touch_pad: true,
            hide_landscape_status_bar: false,
            screen_orientation: ScreenOrientation::default(),
            keyboard_only_custom: false,
            show_back_special: true,
            oss_shield_shortcut: false,
            input_display: InputDisplayPref::Off,
            reduce_motion: None,
            performance_mode: false,
            check_updates: true,
            search_match_description: false,
            search_fuzzy_multilang: true,
            folder_merge_codes: true,
            build_name_sep: " ".into(),
            build_name_format: crate::screens::builds::naming::DEFAULT_CUSTOM_FORMAT.into(),
            sharp_text: true,
            sharp_hud: true,
            smooth_motion: true,
            fill_window: true,
            reduce_flashes: false,
            hide_aura_number: false,
            sync_dark_buster_arm: false,
            classic_deletion_firework: false,
            same_opponent_colors: false,
            left_align_chip_names: false,
            exe3_hud_style: Exe3HudStylePref::Auto,
            opponent_hp_position: OpponentHpPositionPref::Original,
            opponent_name_display: OpponentNameDisplayPref::Original,
            tournament_intro_color: TournamentIntroColorPref::DEFAULT,
            hd_chip_art: false,
            music: 80,
            effects: 100,
            music_muted: false,
            effects_muted: false,
            exe4_cut_in_sfx: true,
            exe45_navi_bgm: true,
            favorite_music: Vec::new(),
            favorite_pool: Vec::new(),
            favorite_battle_bgm: FavoriteBgmMode::Off,
            menu_bgm: None,
            menu_bgms: BTreeMap::new(),
            split_menu_bgm: false,
            submenu_bgms: BTreeMap::new(),
            escalating_bgms: BTreeMap::new(),
            music_backgrounds: BTreeMap::new(),
            input_delay: saito_frontend::netplay::DEFAULT_INPUT_DELAY,
            auto_input_delay: false,
            signaling_server: String::new(),
            auto_upload_replays: true,
            keys: BTreeMap::new(),
            legacy_collection: None,
            legacy_collections: Vec::new(),
            oss_rom: None,
            extra_gba_roms: BTreeMap::new(),
            exen1b_rom: None,
            exews_rom: None,
            doja_sp: BTreeMap::new(),
            pon_build: Vec::new(),
            lon_build: Vec::new(),
            doja_folders: BTreeMap::new(),
            exetm_rom: None,
            exetm_rom_managed: false,
            saves_folder: None,
            exe5ds_rom: None,
            exe5ds_music: true,
            exe5ds_voices: true,
            oss_voices: true,
            mic_shout_enabled: false,
            mic_sensitivity: 1.0,
            quick_shout_tier: 3,
            modern_enabled: false,
            real_op_auto_charge_enabled: false,
            modern_presets: BTreeMap::new(),
            pad: BTreeMap::new(),
            remembered: BTreeMap::new(),
            touch_pad_layout: TouchPadLayouts::default(),
        }
    }
}

impl Settings {
    /// Record `id` at the front of `recent_games` (deduplicated, capped at 4).
    /// Returns true if the order changed.
    pub fn record_recent_game(&mut self, id: &str) -> bool {
        const MAX_RECENT: usize = 4;
        if self.recent_games.first().map(String::as_str) == Some(id) && self.recent_games.len() <= MAX_RECENT {
            return false;
        }
        self.recent_games.retain(|g| g != id);
        self.recent_games.insert(0, id.to_string());
        self.recent_games.truncate(MAX_RECENT);
        true
    }

    /// Current library search matching options (`S-197`).
    pub fn search_options(&self) -> crate::builds::search::SearchOptions {
        crate::builds::search::SearchOptions {
            match_description: self.search_match_description,
            fuzzy_multilang: self.search_fuzzy_multilang,
        }
    }

    /// Snapshot of all UI color & surface tone settings for [`crate::look::Looks`] (`S-302`).
    pub fn ui_color_config(&self) -> crate::look::UiColorConfig {
        crate::look::UiColorConfig {
            global: self.ui_color.clone(),
            per_game: self.ui_color_per_game,
            by_game: self.ui_colors_by_game.clone(),
            secondary: self.ui_secondary_color.clone(),
            secondary_by_game: self.ui_secondary_colors_by_game.clone(),
            light: self.ui_surface_tone.light_active(),
            shift: self.ui_surface_shift.clamp(UI_SURFACE_SHIFT_MIN, UI_SURFACE_SHIFT_MAX),
        }
    }

    /// Effective UI color spec for `game` (`""` = follow game default).
    pub fn ui_color_for_game(&self, game: Option<&str>) -> &str {
        if self.ui_color_per_game {
            game.and_then(|g| self.ui_colors_by_game.get(g))
                .map(|s| s.as_str())
                .unwrap_or("")
        } else {
            &self.ui_color
        }
    }

    /// Normalized fixed-length slice of saved UI color slots (`COLOR_SLOT_COUNT`).
    pub fn normalized_ui_color_slots(&self) -> [Option<String>; COLOR_SLOT_COUNT] {
        normalize_color_slots(&self.ui_color_slots)
    }

    /// Normalized fixed-length slice of saved tournament intro color slots (`COLOR_SLOT_COUNT`).
    pub fn normalized_tournament_color_slots(&self) -> [Option<String>; COLOR_SLOT_COUNT] {
        normalize_color_slots(&self.tournament_intro_color_slots)
    }

    /// Store or clear a saved UI color slot (`0..COLOR_SLOT_COUNT`).
    pub fn set_ui_color_slot(&mut self, index: usize, value: Option<String>) {
        set_color_slot(&mut self.ui_color_slots, index, value);
    }

    /// Store or clear a saved tournament intro color slot (`0..COLOR_SLOT_COUNT`).
    pub fn set_tournament_color_slot(&mut self, index: usize, value: Option<String>) {
        set_color_slot(&mut self.tournament_intro_color_slots, index, value);
    }

    /// All deduplicated Legacy Collection folders configured by the player (`legacy_collection` plus any
    /// additional folders in `legacy_collections`).
    pub fn legacy_collection_paths(&self) -> Vec<std::path::PathBuf> {
        let mut paths = Vec::new();
        if let Some(primary) = &self.legacy_collection {
            paths.push(primary.clone());
        }
        for extra in &self.legacy_collections {
            if !paths.contains(extra) {
                paths.push(extra.clone());
            }
        }
        paths
    }

    /// Record a Legacy Collection folder chosen by the player without discarding previously configured volumes.
    pub fn add_legacy_collection(&mut self, folder: std::path::PathBuf) {
        if self.legacy_collection.is_none() && self.legacy_collections.is_empty() {
            self.legacy_collection = Some(folder);
            return;
        }
        if self.legacy_collection.as_ref() == Some(&folder) || self.legacy_collections.contains(&folder) {
            return;
        }
        self.legacy_collections.push(folder);
    }

    /// The graphics enhancements battles are drawn with.
    pub fn enhancements(&self) -> saito_frontend::game::Enhancements {
        saito_frontend::game::Enhancements {
            text: self.sharp_text,
            hud: self.sharp_hud,
            motion: self.smooth_motion,
            fill: self.fill_window,
            reduce_flashes: self.reduce_flashes,
            hide_aura_number: self.hide_aura_number,
            sync_dark_buster_arm: self.sync_dark_buster_arm,
            classic_deletion_firework: self.classic_deletion_firework,
            same_opponent_colors: self.same_opponent_colors,
            left_align_chip_names: self.left_align_chip_names,
            hd_chip_art: self.hd_chip_art,
            exe3_hud_style: self.exe3_hud_style.to_render(),
            opponent_hp_position: self.opponent_hp_position.to_render(),
            opponent_name_display: self.opponent_name_display.to_render(),
            tournament_intro_color: self.tournament_intro_color.to_render(),
        }
    }

    /// Enhancements actually used for live rendering: when [`Settings::performance_mode`] is active,
    /// disables multi-pass `smooth_motion` without overwriting the player's saved toggle.
    pub fn effective_enhancements(&self) -> saito_frontend::game::Enhancements {
        let mut e = self.enhancements();
        if self.performance_mode {
            e.motion = false;
        }
        e
    }

    pub fn set_enhancements(&mut self, e: saito_frontend::game::Enhancements) {
        (self.sharp_text, self.sharp_hud, self.smooth_motion, self.fill_window, self.reduce_flashes, self.hide_aura_number, self.sync_dark_buster_arm, self.classic_deletion_firework, self.same_opponent_colors, self.hd_chip_art) =
            (e.text, e.hud, e.motion, e.fill, e.reduce_flashes, e.hide_aura_number, e.sync_dark_buster_arm, e.classic_deletion_firework, e.same_opponent_colors, e.hd_chip_art);
        self.left_align_chip_names = e.left_align_chip_names;
        self.exe3_hud_style = Exe3HudStylePref::from_render(e.exe3_hud_style);
        self.opponent_hp_position = OpponentHpPositionPref::from_render(e.opponent_hp_position);
        self.opponent_name_display = OpponentNameDisplayPref::from_render(e.opponent_name_display);
        self.tournament_intro_color = TournamentIntroColorPref::from_render(e.tournament_intro_color);
    }

    /// Step netplay's input delay across `Auto` (`-1`) and fixed `0..=MAX_INPUT_DELAY`.
    pub fn step_input_delay(&mut self, by: i32) {
        let cur = if self.auto_input_delay { -1 } else { self.input_delay as i32 };
        let next = (cur + by).clamp(-1, MAX_INPUT_DELAY as i32);
        if next < 0 {
            self.auto_input_delay = true;
        } else {
            self.auto_input_delay = false;
            self.input_delay = next as u32;
        }
    }

    /// Resolve the concrete input delay (in ticks) to apply to a netplay match from the latest
    /// measured ping. Falls back to `DEFAULT_INPUT_DELAY` when `auto_input_delay` is enabled but
    /// no ping sample has been measured yet.
    pub fn resolved_input_delay(&self, ping: Option<saito_frontend::connection::Ping>) -> u32 {
        if self.auto_input_delay {
            ping.map_or(saito_frontend::netplay::DEFAULT_INPUT_DELAY, saito_frontend::connection::Ping::suggested_input_delay)
        } else {
            self.input_delay
        }
    }

    /// Effective music output volume (`0` while `music_muted`, else `music`).
    pub fn effective_music(&self) -> u32 {
        if self.music_muted { 0 } else { self.music.min(100) }
    }

    /// Effective sound effects output volume (`0` while `effects_muted`, else `effects`).
    pub fn effective_effects(&self) -> u32 {
        if self.effects_muted { 0 } else { self.effects.min(100) }
    }

    /// Whether canonical track key `"<game>/<song>"` is currently in `favorite_music`.
    pub fn is_favorite_music(&self, key: &str) -> bool {
        self.favorite_music.iter().any(|k| k == key)
    }

    /// Toggle a looping track key in `favorite_music`; returns the new favorited state.
    /// Removing a track from favorites also removes it from `favorite_pool`.
    pub fn toggle_favorite_music(&mut self, key: &str) -> bool {
        if let Some(pos) = self.favorite_music.iter().position(|k| k == key) {
            self.favorite_music.remove(pos);
            self.favorite_pool.retain(|k| k != key);
            false
        } else if crate::music::is_eligible_loop_key(key) {
            self.favorite_music.push(key.to_string());
            true
        } else {
            false
        }
    }

    /// Whether canonical track key `"<game>/<song>"` is currently in the active draw pool (`favorite_pool`).
    pub fn is_in_favorite_pool(&self, key: &str) -> bool {
        self.favorite_pool.iter().any(|k| k == key)
    }

    /// Toggle a favorited track key in `favorite_pool`; returns the new in-pool state.
    /// Non-favorited or non-looping keys are rejected without altering `favorite_music`.
    pub fn toggle_favorite_pool(&mut self, key: &str) -> bool {
        if let Some(pos) = self.favorite_pool.iter().position(|k| k == key) {
            self.favorite_pool.remove(pos);
            false
        } else if self.is_favorite_music(key) && crate::music::is_eligible_loop_key(key) {
            self.favorite_pool.push(key.to_string());
            true
        } else {
            false
        }
    }

    /// Clear `favorite_pool` so favorite draws fall back to all tracks in `favorite_music`.
    /// Returns `true` if the pool was non-empty.
    pub fn clear_favorite_pool(&mut self) -> bool {
        if self.favorite_pool.is_empty() {
            return false;
        }
        self.favorite_pool.clear();
        true
    }

    /// Custom main-menu BGM configured for `game` (falling back to legacy global `menu_bgm` if not yet migrated).
    pub fn menu_bgm_for(&self, game: &str) -> Option<&str> {
        self.menu_bgms.get(game).map(String::as_str).or(self.menu_bgm.as_deref())
    }

    /// Set or clear the custom main-menu BGM for a specific `game` (`S-144`).
    pub fn set_menu_bgm_for(&mut self, game: &str, key: Option<String>) {
        if let Some(legacy) = self.menu_bgm.take()
            && crate::music::is_eligible_loop_key(&legacy)
        {
            for g in ["exe2", "exe3", "exe4", "exe5", "exe6"] {
                self.menu_bgms.entry(g.to_string()).or_insert_with(|| legacy.clone());
            }
            if let Some(active) = self.game.as_deref().filter(|g| !g.is_empty()) {
                self.menu_bgms.entry(active.to_string()).or_insert_with(|| legacy.clone());
            }
        }
        if game.is_empty() {
            return;
        }
        match key {
            Some(k) if crate::music::is_eligible_loop_key(&k) => {
                self.menu_bgms.insert(game.to_string(), k);
            }
            _ => {
                self.menu_bgms.remove(game);
            }
        }
    }

    /// Custom secondary/submenu BGM configured for `game` (absent = game's Internet theme when `split_menu_bgm` is enabled).
    pub fn submenu_bgm_for(&self, game: &str) -> Option<&str> {
        self.submenu_bgms.get(game).map(String::as_str)
    }

    /// Set or clear the custom secondary/submenu BGM for a specific `game`.
    pub fn set_submenu_bgm_for(&mut self, game: &str, key: Option<String>) {
        if game.is_empty() {
            return;
        }
        match key {
            Some(k) if crate::music::is_eligible_loop_key(&k) => {
                self.submenu_bgms.insert(game.to_string(), k);
            }
            _ => {
                self.submenu_bgms.remove(game);
            }
        }
    }

    /// Per-game local `StageMode::Escalating` BGM overrides, if any.
    pub fn escalating_bgms_for(&self, game: &str) -> Option<&EscalatingBgmOverrides> {
        self.escalating_bgms.get(game)
    }

    /// Local `StageMode::Escalating` BGM override for `game` and `tier` (`0` = Normal, `1` = Match Point, `2` = Final).
    pub fn escalating_bgm_for(&self, game: &str, tier: usize) -> Option<&str> {
        self.escalating_bgms.get(game).and_then(|o| o.get(tier))
    }

    /// Set or clear the local `StageMode::Escalating` BGM override for `game` and `tier`.
    pub fn set_escalating_bgm_for(&mut self, game: &str, tier: usize, key: Option<String>) {
        if game.is_empty() || tier > 2 {
            return;
        }
        let entry = self.escalating_bgms.entry(game.to_string()).or_default();
        entry.set(tier, key);
        if entry.is_empty() {
            self.escalating_bgms.remove(game);
        }
    }

    /// Clear all custom scene BGM overrides (menu, submenu, and escalating tiers) for `game`.
    pub fn reset_scene_bgms_for(&mut self, game: &str) {
        self.set_menu_bgm_for(game, None);
        self.submenu_bgms.remove(game);
        self.escalating_bgms.remove(game);
    }

    /// Whether `game` has any non-default scene BGM override configured.
    pub fn has_custom_scene_bgm_for(&self, game: &str) -> bool {
        let default_menu = crate::music::default_menu_bgm_key(game);
        let custom_menu = self.menu_bgm_for(game).is_some_and(|k| k != default_menu);
        let default_sub = crate::music::default_submenu_bgm_key(game);
        let custom_sub = self.submenu_bgm_for(game).is_some_and(|k| k != default_sub);
        let custom_esc = self.escalating_bgms.get(game).is_some_and(|o| !o.is_empty());
        custom_menu || custom_sub || custom_esc
    }

    /// Bound battle background (`"<game>:<background>"`) configured for a looping track (`S-146`).
    pub fn bound_background(&self, track_key: &str) -> Option<&str> {
        self.music_backgrounds.get(track_key).map(String::as_str)
    }

    /// Bind or clear a battle background (`"<game>:<background>"`) for a looping track (`S-146`).
    pub fn set_bound_background(&mut self, track_key: &str, bg: Option<String>) {
        if !crate::music::is_eligible_loop_key(track_key) {
            return;
        }
        match bg {
            Some(bg_key) if bg_key.split_once(':').is_some_and(|(g, n)| !g.is_empty() && !n.is_empty()) => {
                self.music_backgrounds.insert(track_key.to_string(), bg_key);
            }
            _ => {
                self.music_backgrounds.remove(track_key);
            }
        }
    }

    /// Sanitize music favorites, bound backgrounds, and per-game menu BGM (deduplicate, drop
    /// malformed or known non-looping keys, and migrate any legacy global `menu_bgm` into `menu_bgms`).
    pub fn sanitize_music(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.favorite_music = self
            .favorite_music
            .drain(..)
            .map(|k| migrate_legacy_track_key(&k))
            .filter(|k| crate::music::is_eligible_loop_key(k) && seen.insert(k.clone()))
            .collect();
        let mut pool_seen = std::collections::HashSet::new();
        self.favorite_pool = self
            .favorite_pool
            .drain(..)
            .map(|k| migrate_legacy_track_key(&k))
            .filter(|k| seen.contains(k) && pool_seen.insert(k.clone()))
            .collect();
        self.music_backgrounds = std::mem::take(&mut self.music_backgrounds)
            .into_iter()
            .map(|(track, bg)| (migrate_legacy_track_key(&track), bg))
            .filter(|(track, bg)| {
                crate::music::is_eligible_loop_key(track)
                    && bg.split_once(':').is_some_and(|(g, n)| !g.is_empty() && !n.is_empty())
            })
            .collect();
        if let Some(k) = self.menu_bgm.as_deref() {
            let migrated = migrate_legacy_track_key(k);
            self.menu_bgm = crate::music::is_eligible_loop_key(&migrated).then_some(migrated);
        }
        for map in [&mut self.menu_bgms, &mut self.submenu_bgms] {
            for v in map.values_mut() {
                *v = migrate_legacy_track_key(v);
            }
            map.retain(|game, k| !game.is_empty() && crate::music::is_eligible_loop_key(k));
        }
        self.escalating_bgms.retain(|game, o| {
            if game.is_empty() {
                return false;
            }
            o.sanitize();
            !o.is_empty()
        });
        if let Some(legacy) = self.menu_bgm.take() {
            for g in ["exe2", "exe3", "exe4", "exe5", "exe6"] {
                self.menu_bgms.entry(g.to_string()).or_insert_with(|| legacy.clone());
            }
            if let Some(active) = self.game.as_deref().filter(|g| !g.is_empty()) {
                self.menu_bgms.entry(active.to_string()).or_insert_with(|| legacy.clone());
            }
        }
    }
}

/// Migrate historical EXE2/EXE3 battle theme keys to the unified naming (`virus-battle` / `boss-battle` / `tournament-battle`).
fn migrate_legacy_track_key(key: &str) -> String {
    match key {
        "exe2/battle-spirit" => "exe2/boss-battle".to_string(),
        "exe3/netbattle-1" => "exe3/virus-battle".to_string(),
        "exe3/netbattle-2" => "exe3/boss-battle".to_string(),
        "exe3/netbattle-3" => "exe3/tournament-battle".to_string(),
        other => other.to_string(),
    }
}

/// The most the input delay can be set to: the library's.
pub const MAX_INPUT_DELAY: u32 = *saito_frontend::netplay::INPUT_DELAY.end();

/// Whether the system asks for less motion (its accessibility setting), where that can be asked without a
/// library of its own: macOS's and GNOME's.
pub fn system_reduces_motion() -> bool {
    let said = |program: &str, args: &[&str]| std::process::Command::new(program).args(args).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    if cfg!(target_os = "macos") {
        said("defaults", &["read", "com.apple.universalaccess", "reduceMotion"]).is_some_and(|v| v == "1")
    } else if cfg!(all(unix, not(target_os = "macos"))) {
        said("gsettings", &["get", "org.gnome.desktop.interface", "enable-animations"]).is_some_and(|v| v == "false")
    } else {
        false
    }
}

/// A name as it is kept: no control or invisible formatting characters, 16 at most.
pub fn clean_name(name: &str) -> String {
    name.chars().filter(|c| !crate::moderation::is_invisible_or_control(*c)).take(NAME_LENGTH).collect()
}

/// A signaling server URL while being typed: no control characters, [`SIGNAL_SERVER_LENGTH`] at most.
/// Untrimmed so the UI field doesn't jump its caret mid-edit.
pub fn clean_signaling_server_draft(url: &str) -> String {
    url.chars().filter(|c| !c.is_control()).take(SIGNAL_SERVER_LENGTH).collect()
}

/// A signaling server URL as it is saved or used: trimmed, no control characters, [`SIGNAL_SERVER_LENGTH`] at most.
pub fn clean_signaling_server(url: &str) -> String {
    clean_signaling_server_draft(url.trim())
}

impl Settings {
    /// The settings as the file has them (the defaults where it isn't there or doesn't read).
    pub fn load() -> Settings {
        let mut s: Settings = saito_files::read_to_string(crate::paths::settings()).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default();
        s.name = crate::moderation::sanitize_loaded_name(&s.name);
        s.name_recovery_code = crate::moderation::sanitize_loaded_recovery_code(&s.name_recovery_code);
        s.name_recovery_origin = crate::moderation::registry_origin(&s.name_recovery_origin).unwrap_or_default();
        s.name_recovery_pending = crate::moderation::sanitize_loaded_recovery_code(&s.name_recovery_pending);
        s.music = s.music.min(100);
        s.effects = s.effects.min(100);
        s.input_delay = s.input_delay.min(MAX_INPUT_DELAY);
        s.signaling_server = clean_signaling_server(&s.signaling_server);
        s.mic_sensitivity = if s.mic_sensitivity.is_finite() {
            s.mic_sensitivity.clamp(MIC_SENSITIVITY_MIN, MIC_SENSITIVITY_MAX)
        } else {
            1.0
        };
        s.quick_shout_tier = s.quick_shout_tier.clamp(1, 3);
        s.touch_pad_layout = s.touch_pad_layout.sanitized();
        s.sanitize_music();
        saito_extract::nds::set_exe5ds_rom_path(s.exe5ds_rom.clone());
        crate::music::set_prefer_ds_music(s.exe5ds_music);
        saito_frontend::ds_voices::set_enabled(s.exe5ds_voices);
        saito_frontend::ds_voices::set_oss_enabled(s.oss_voices);
        saito_frontend::session::set_exe4_cut_in_sfx(s.exe4_cut_in_sfx);
        s
    }

    /// Write the settings to the file.
    pub fn save(&self) -> Result<(), String> {
        let path = crate::paths::settings();
        if let Some(dir) = path.parent() {
            saito_files::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let text = toml::to_string(self).map_err(|e| e.to_string())?;
        saito_files::write(&path, format!("# saito's settings.\n\n{text}")).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The battle's buttons as bound: the defaults, with what the file binds otherwise.
    pub fn bindings(&self) -> Bindings {
        let mut b = Bindings::default();
        for (i, (_, name)) in BUTTONS.iter().enumerate() {
            if let Some(key) = self.keys.get(*name).and_then(|k| bind_named(k)) {
                b.keys[i] = key;
            }
            if let Some(button) = self.pad.get(*name).and_then(|p| pad_named(p)) {
                b.pad[i] = button;
            }
        }
        b
    }

    /// The configured Modern Mode preset for `game` (falling back to the game's first preset if available).
    pub fn modern_preset_for(&self, game: &str) -> Option<&'static saito_frontend::modern::Preset> {
        self.modern_presets
            .get(game)
            .and_then(|id| saito_frontend::modern::preset_by_id(id))
            .filter(|preset| preset.game == game)
            .or_else(|| saito_frontend::modern::presets_for_game(game).first().copied())
    }

    /// Persist `preset_id` as the configured Modern Mode preset for `game` when valid for that game.
    pub fn set_modern_preset_for(&mut self, game: &str, preset_id: &str) {
        if saito_frontend::modern::preset_by_id(preset_id).is_some_and(|preset| preset.game == game) {
            self.modern_presets.insert(game.to_string(), preset_id.to_string());
        }
    }

    /// Keep `bindings`: what differs from the defaults.
    pub fn set_bindings(&mut self, bindings: &Bindings) {
        let usual = Bindings::default();
        self.keys.clear();
        self.pad.clear();
        for (i, (_, name)) in BUTTONS.iter().enumerate() {
            if bindings.keys[i] != usual.keys[i]
                && let Some(key) = bind_name(bindings.keys[i])
            {
                self.keys.insert(name.to_string(), key.to_string());
            }
            if bindings.pad[i] != usual.pad[i]
                && let Some(button) = pad_name(bindings.pad[i])
            {
                self.pad.insert(name.to_string(), button.to_string());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use i_slint_backend_winit::winit::event::MouseButton;
    use i_slint_backend_winit::winit::keyboard::KeyCode;

    /// Settings read back as written; a file of other keys, or none, is the defaults.
    #[test]
    fn settings_read_back() {
        let mut s = Settings {
            name: "Lan".into(),
            language: Some("ja".into()),
            music: 30,
            full_screen: true,
            hide_landscape_status_bar: true,
            keyboard_only_custom: true,
            show_back_special: false,
            oss_shield_shortcut: true,
            input_display: InputDisplayPref::Gamepad,
            input_delay: 2,
            signaling_server: "wss://signal.example.com".into(),
            legacy_collection: Some("Steam Library/Legacy Collection Vol. 2".into()),
            ..Settings::default()
        };
        s.remembered.insert("play.build.exe6".into(), "Falzar heat".into());
        s.keys.insert("a".into(), "KeyJ".into());
        let text = toml::to_string(&s).unwrap();
        assert_eq!(toml::from_str::<Settings>(&text).unwrap(), s);
        let other: Settings = toml::from_str("music = 40\nunknown = 1\n").unwrap();
        assert_eq!(other, Settings { music: 40, ..Settings::default() });
        assert!(!other.music_muted && !other.effects_muted, "default mute toggles off");
        assert_eq!((other.effective_music(), other.effective_effects()), (40, 100));
        let muted = Settings { music: 65, effects: 45, music_muted: true, effects_muted: true, ..Settings::default() };
        assert_eq!((muted.effective_music(), muted.effective_effects()), (0, 0));
        assert_eq!((muted.music, muted.effects), (65, 45), "muting preserves slider levels");
        let muted_text = toml::to_string(&muted).unwrap();
        assert_eq!(toml::from_str::<Settings>(&muted_text).unwrap(), muted);
        assert!(other.landscape_touch_pad, "default landscape touch pad on");
        assert!(!other.hide_landscape_status_bar, "default landscape status bar visible");
        assert!(!other.keyboard_only_custom, "default mouse custom selection enabled");
        assert!(other.show_back_special, "older settings keep the B+Back button visible");
        assert_eq!(other.input_display, InputDisplayPref::Off, "default battle input display off");
        assert!(!other.hide_aura_number, "default LifeAura number visible");
        assert!(!other.sync_dark_buster_arm, "default EXE5 dark buster arm sync off");
        assert!(!other.classic_deletion_firework, "default EXE1/OSS deletion firework is original spiral");
        assert!(!other.same_opponent_colors, "default EXE1/OSS uses original opponent colors");
        assert_eq!(other.exe3_hud_style, Exe3HudStylePref::Auto, "default EXE3 HUD style is Auto");
        assert_eq!(other.opponent_hp_position, OpponentHpPositionPref::Original, "default opponent HP position is Original");
        assert_eq!(other.opponent_name_display, OpponentNameDisplayPref::Original, "default opponent name display is Original");
        assert_eq!(other.tournament_intro_color, TournamentIntroColorPref::DEFAULT, "default tournament intro color is Green");
        assert!(!other.hd_chip_art, "default HD chip art off");
        let custom_tcolor = TournamentIntroColorPref::from_render(saito_frontend::game::TournamentIntroColor::from_rgb(0xFF, 0x80, 0x20));
        let mut toggled = Settings {
            hide_aura_number: true,
            sync_dark_buster_arm: true,
            classic_deletion_firework: true,
            same_opponent_colors: true,
            left_align_chip_names: true,
            exe3_hud_style: Exe3HudStylePref::Black,
            opponent_hp_position: OpponentHpPositionPref::Above,
            opponent_name_display: OpponentNameDisplayPref::PlayerId,
            tournament_intro_color: custom_tcolor,
            hd_chip_art: true,
            ..Settings::default()
        };
        assert!(toggled.enhancements().hide_aura_number);
        assert!(toggled.enhancements().sync_dark_buster_arm);
        assert!(toggled.enhancements().classic_deletion_firework);
        assert!(toggled.enhancements().same_opponent_colors);
        assert!(toggled.enhancements().left_align_chip_names);
        assert_eq!(toggled.enhancements().exe3_hud_style, saito_frontend::game::Exe3HudStyle::Black);
        assert_eq!(toggled.enhancements().opponent_hp_position, saito_frontend::game::OpponentHpPosition::Above);
        assert_eq!(toggled.enhancements().opponent_name_display, saito_frontend::game::OpponentNameDisplay::PlayerId);
        assert_eq!(toggled.enhancements().tournament_intro_color, custom_tcolor.to_render());
        assert!(toggled.enhancements().hd_chip_art);
        let toggled_toml = toml::to_string(&toggled).unwrap();
        assert!(toggled_toml.contains("tournament_intro_color = \"#FF8020\""));
        assert_eq!(toml::from_str::<Settings>(&toggled_toml).unwrap(), toggled);
        let preset_red: Settings = toml::from_str("tournament_intro_color = \"red\"\n").unwrap();
        assert_eq!(preset_red.tournament_intro_color.to_render(), saito_frontend::game::TournamentIntroColor::RED);
        let invalid_tcolor: Settings = toml::from_str("tournament_intro_color = \"bogus\"\n").unwrap();
        assert_eq!(invalid_tcolor.tournament_intro_color, TournamentIntroColorPref::DEFAULT);
        toggled.set_enhancements(saito_frontend::game::Enhancements::NONE);
        assert!(!toggled.hide_aura_number);
        assert!(!toggled.sync_dark_buster_arm);
        assert!(!toggled.classic_deletion_firework);
        assert!(!toggled.same_opponent_colors);
        assert!(!toggled.left_align_chip_names);
        assert_eq!(toggled.exe3_hud_style, Exe3HudStylePref::Auto);
        assert_eq!(toggled.opponent_hp_position, OpponentHpPositionPref::Original);
        assert_eq!(toggled.opponent_name_display, OpponentNameDisplayPref::Original);
        assert_eq!(toggled.tournament_intro_color, TournamentIntroColorPref::DEFAULT);
        assert!(!toggled.hd_chip_art);
        assert_eq!(other.signaling_server, "");
        assert_eq!(Settings::default().input_delay, 4, "the input delay is 4 until the player sets another");
        assert_eq!(clean_signaling_server("  ws://127.0.0.1:8787\n "), "ws://127.0.0.1:8787");
        assert_eq!(clean_signaling_server("   "), "");

        // Adding multiple Legacy Collection folders preserves both volumes and deduplicates.
        let mut multi = Settings::default();
        multi.add_legacy_collection("Vol2".into());
        multi.add_legacy_collection("Vol1".into());
        multi.add_legacy_collection("Vol2".into());
        multi.add_legacy_collection("Vol1".into());
        assert_eq!(multi.legacy_collection, Some("Vol2".into()));
        assert_eq!(multi.legacy_collections, vec![std::path::PathBuf::from("Vol1")]);
        assert_eq!(multi.legacy_collection_paths(), vec![std::path::PathBuf::from("Vol2"), std::path::PathBuf::from("Vol1")]);
        let multi_toml = toml::to_string(&multi).unwrap();
        assert_eq!(toml::from_str::<Settings>(&multi_toml).unwrap(), multi);
    }

    /// The bindings kept are those that differ from the defaults, and read back.
    #[test]
    fn bindings_read_back() {
        let mut s = Settings::default();
        let mut b = s.bindings();
        assert_eq!(b, Bindings::default());
        b.bind_key(4, KeyCode::KeyJ);
        b.bind_key(5, MouseButton::Right);
        b.bind_pad(5, saito_gamepad::Button::RightPaddle2);
        s.set_bindings(&b);
        assert_eq!((s.keys.len(), s.pad.len()), (2, 1));
        assert_eq!(s.keys.get("b").map(String::as_str), Some("MouseRight"));
        assert_eq!(s.bindings(), b);
        b.bind_key(13, KeyCode::KeyQ);
        b.bind_pad(14, saito_gamepad::Button::RightPaddle1);
        s.set_bindings(&b);
        assert_eq!(s.keys.get("modern-command").map(String::as_str), Some("KeyQ"));
        assert_eq!(s.pad.get("back-special").map(String::as_str), Some("right-paddle-1"));
        assert_eq!(s.bindings(), b);
    }

    #[test]
    fn trigger_bindings_survive_a_settings_roundtrip() {
        use crate::input::{BACK_SPECIAL, MODERN, button_index};
        use saito_gamepad::Button;
        let mut settings = Settings::default();
        let mut bindings = settings.bindings();
        bindings.bind_pad(button_index(BACK_SPECIAL), Button::RightTrigger);
        bindings.bind_pad(button_index(MODERN), Button::LeftTrigger);
        settings.set_bindings(&bindings);
        assert_eq!(settings.pad["back-special"], "right-trigger");
        assert_eq!(settings.pad["modern-command"], "left-trigger");
        let loaded: Settings = toml::from_str(&toml::to_string(&settings).unwrap()).unwrap();
        assert_eq!(loaded.bindings(), bindings);
    }

    #[test]
    fn modern_settings_default_and_roundtrip() {
        let legacy: Settings = toml::from_str("music = 60\n").unwrap();
        assert!(!legacy.modern_enabled, "Modern Mode must default to off (Classic)");
        assert!(!legacy.real_op_auto_charge_enabled, "EXE4.5 Auto Charge must default to off");
        assert!(legacy.modern_presets.is_empty());
        assert_eq!(legacy.modern_preset_for("exe1").map(|p| p.id), None);
        assert_eq!(
            legacy.modern_preset_for("exe3").map(|p| p.id),
            saito_frontend::modern::presets_for_game("exe3").first().map(|p| p.id)
        );

        let mut custom = Settings { modern_enabled: true, ..Settings::default() };
        custom.set_modern_preset_for("exe3", "exe3/varswrd-elemsonic");
        custom.set_modern_preset_for("exe3", "exe6/varswrd-sonicbom"); // Wrong game ignored.
        assert_eq!(custom.modern_preset_for("exe3").map(|p| p.id), Some("exe3/varswrd-elemsonic"));
        let encoded = toml::to_string(&custom).unwrap();
        let decoded: Settings = toml::from_str(&encoded).unwrap();
        assert_eq!(decoded, custom);
    }

    #[test]
    fn touch_pad_layout_roundtrips_and_sanitizes() {
        let mut s = Settings::default();
        assert!(!toml::to_string(&s).unwrap().contains("touch_pad_layout"), "default layout omitted from TOML");

        s.touch_pad_layout.portrait.a = TouchControlLayout { dx: -0.25, dy: 0.15, scale: 1.3 };
        s.touch_pad_layout.landscape.dpad = TouchControlLayout { dx: 0.2, dy: -0.1, scale: 0.8 };
        let text = toml::to_string(&s).unwrap();
        assert!(text.contains("touch_pad_layout"));
        let decoded: Settings = toml::from_str(&text).unwrap();
        assert_eq!(decoded.touch_pad_layout, s.touch_pad_layout);

        let dirty = TouchControlLayout { dx: 4.0, dy: f32::NAN, scale: 0.1 }.sanitized();
        assert_eq!(dirty, TouchControlLayout { dx: 1.0, dy: 0.0, scale: TOUCH_SCALE_MIN });
        let infinite = TouchControlLayout { dx: f32::NEG_INFINITY, dy: -2.5, scale: f32::INFINITY }.sanitized();
        assert_eq!(infinite, TouchControlLayout { dx: 0.0, dy: -1.0, scale: 1.0 });
    }

    #[test]
    fn exe5ds_mic_and_rom_settings_roundtrip_and_default() {
        // Older settings.toml without new EXE5DS fields deserializes cleanly to privacy-first defaults.
        let legacy: Settings = toml::from_str("music = 55\n").unwrap();
        assert_eq!(legacy.exe5ds_rom, None);
        assert!(legacy.exe5ds_music);
        assert!(legacy.exe5ds_voices);
        assert!(legacy.oss_voices);
        assert!(!legacy.mic_shout_enabled, "microphone shout must be opt-in by default");
        assert_eq!(legacy.mic_sensitivity, 1.0);
        assert_eq!(legacy.quick_shout_tier, 3);

        // Full roundtrip with custom EXE5DS ROM & mic settings.
        let s = Settings {
            exe5ds_rom: Some("/roms/exe5ds.nds".into()),
            exe5ds_music: false,
            exe5ds_voices: false,
            oss_voices: false,
            mic_shout_enabled: true,
            mic_sensitivity: 1.75,
            quick_shout_tier: 2,
            ..Settings::default()
        };
        let encoded = toml::to_string(&s).unwrap();
        let decoded: Settings = toml::from_str(&encoded).unwrap();
        assert_eq!(decoded, s);
    }

    #[test]
    fn exe4_cut_in_sfx_defaults_on_and_roundtrips() {
        let legacy: Settings = toml::from_str("music = 70\n").unwrap();
        assert!(legacy.exe4_cut_in_sfx, "EXE4 cut-in SFX defaults to enabled (S-180)");

        let off = Settings { exe4_cut_in_sfx: false, ..Settings::default() };
        let encoded = toml::to_string(&off).unwrap();
        let decoded: Settings = toml::from_str(&encoded).unwrap();
        assert_eq!(decoded, off);
        assert!(!decoded.exe4_cut_in_sfx);
    }

    #[test]
    fn exe45_navi_bgm_defaults_on_and_roundtrips() {
        let legacy: Settings = toml::from_str("music = 70\n").unwrap();
        assert!(legacy.exe45_navi_bgm, "EXE4.5 build editor Navi theme BGM defaults to enabled");

        let off = Settings { exe45_navi_bgm: false, ..Settings::default() };
        let encoded = toml::to_string(&off).unwrap();
        let decoded: Settings = toml::from_str(&encoded).unwrap();
        assert_eq!(decoded, off);
        assert!(!decoded.exe45_navi_bgm);
    }

    #[test]
    fn search_matching_options_default_and_roundtrip() {
        let legacy: Settings = toml::from_str("music = 70\n").unwrap();
        assert!(!legacy.search_match_description, "description search defaults off (S-197)");
        assert!(legacy.search_fuzzy_multilang, "fuzzy & cross-language search defaults on (S-197)");
        assert!(legacy.folder_merge_codes, "folder merged code pills default on (S-240)");
        assert_eq!(
            legacy.search_options(),
            crate::builds::search::SearchOptions { match_description: false, fuzzy_multilang: true }
        );

        let custom = Settings {
            search_match_description: true,
            search_fuzzy_multilang: false,
            folder_merge_codes: false,
            ..Settings::default()
        };
        let encoded = toml::to_string(&custom).unwrap();
        let decoded: Settings = toml::from_str(&encoded).unwrap();
        assert_eq!(decoded, custom);
        assert!(!decoded.folder_merge_codes);
        assert_eq!(
            decoded.search_options(),
            crate::builds::search::SearchOptions { match_description: true, fuzzy_multilang: false }
        );
    }

    #[test]
    fn screen_orientation_roundtrip_default_and_resolution() {
        let legacy: Settings = toml::from_str("music = 60\n").unwrap();
        assert_eq!(legacy.screen_orientation, ScreenOrientation::Portrait, "default screen orientation is Portrait");

        for (i, pref) in [
            ScreenOrientation::Portrait,
            ScreenOrientation::Landscape,
            ScreenOrientation::BattleLandscape,
            ScreenOrientation::Auto,
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(pref.as_index(), i);
            assert_eq!(ScreenOrientation::from_index(i as i32), pref);
            let s = Settings { screen_orientation: pref, ..Settings::default() };
            let encoded = toml::to_string(&s).unwrap();
            let decoded: Settings = toml::from_str(&encoded).unwrap();
            assert_eq!(decoded.screen_orientation, pref);
        }
        assert_eq!(ScreenOrientation::from_index(-1), ScreenOrientation::Auto);
        assert_eq!(ScreenOrientation::from_index(4), ScreenOrientation::Portrait);

        // No override: follows preference and battle state.
        assert_eq!(resolve_orientation(ScreenOrientation::Portrait, false, None), OrientationLock::Portrait);
        assert_eq!(resolve_orientation(ScreenOrientation::Portrait, true, None), OrientationLock::Portrait);
        assert_eq!(resolve_orientation(ScreenOrientation::Landscape, false, None), OrientationLock::Landscape);
        assert_eq!(resolve_orientation(ScreenOrientation::Landscape, true, None), OrientationLock::Landscape);
        assert_eq!(resolve_orientation(ScreenOrientation::BattleLandscape, false, None), OrientationLock::Portrait);
        assert_eq!(resolve_orientation(ScreenOrientation::BattleLandscape, true, None), OrientationLock::Landscape);
        assert_eq!(resolve_orientation(ScreenOrientation::Auto, false, None), OrientationLock::Auto);
        assert_eq!(resolve_orientation(ScreenOrientation::Auto, true, None), OrientationLock::Auto);

        // Temporary manual override always takes precedence over preference (including Auto).
        for pref in [
            ScreenOrientation::Portrait,
            ScreenOrientation::Landscape,
            ScreenOrientation::BattleLandscape,
            ScreenOrientation::Auto,
        ] {
            assert_eq!(resolve_orientation(pref, true, Some(true)), OrientationLock::Landscape);
            assert_eq!(resolve_orientation(pref, true, Some(false)), OrientationLock::Portrait);
        }
        assert_eq!(OrientationLock::Auto.as_android_mode(), 0);
        assert_eq!(OrientationLock::Portrait.as_android_mode(), 1);
        assert_eq!(OrientationLock::Landscape.as_android_mode(), 2);
    }

    #[test]
    fn auto_input_delay_steps_resolves_and_roundtrips() {
        let legacy: Settings = toml::from_str("input_delay = 3\n").unwrap();
        assert!(!legacy.auto_input_delay);
        assert_eq!(legacy.input_delay, 3);

        let mut s = Settings { input_delay: 1, auto_input_delay: false, ..Settings::default() };
        s.step_input_delay(-1);
        assert!(!s.auto_input_delay && s.input_delay == 0);
        s.step_input_delay(-1);
        assert!(s.auto_input_delay, "stepping below 0 enters Auto");
        s.step_input_delay(-1);
        assert!(s.auto_input_delay, "Auto clamps at the lower bound");

        // Resolved delay in Auto mode uses ping+jitter or falls back to default when unmeasured.
        assert_eq!(s.resolved_input_delay(None), saito_frontend::netplay::DEFAULT_INPUT_DELAY);
        assert_eq!(s.resolved_input_delay(Some(saito_frontend::connection::Ping { ms: 50.0, jitter_ms: 5.0 })), 2);

        // Roundtrip in TOML.
        let encoded = toml::to_string(&s).unwrap();
        let decoded: Settings = toml::from_str(&encoded).unwrap();
        assert!(decoded.auto_input_delay);

        // Stepping right from Auto returns to 0 and clamps at MAX_INPUT_DELAY.
        s.step_input_delay(1);
        assert!(!s.auto_input_delay && s.input_delay == 0);
        assert_eq!(s.resolved_input_delay(Some(saito_frontend::connection::Ping { ms: 200.0, jitter_ms: 10.0 })), 0);
        s.step_input_delay(99);
        assert!(!s.auto_input_delay && s.input_delay == MAX_INPUT_DELAY);
    }

    #[test]
    fn favorite_music_and_menu_bgm_roundtrip_and_reject_non_looping() {
        let legacy: Settings = toml::from_str("music = 70\n").unwrap();
        assert!(legacy.favorite_music.is_empty());
        assert_eq!(legacy.favorite_battle_bgm, FavoriteBgmMode::Off);
        assert_eq!(legacy.menu_bgm, None);

        let mut s = Settings::default();
        assert!(s.toggle_favorite_music("exe6/virus-battle"));
        assert!(s.toggle_favorite_music("exe5/ds-liberate"));
        // Non-looping jingles are preview-only and must be rejected from favorites.
        assert!(!s.toggle_favorite_music("exe6/transmission"));
        assert!(!s.toggle_favorite_music("exe6/game-over"));
        assert!(!s.toggle_favorite_music("exe5/ds-1turn-delete"));
        assert!(!s.toggle_favorite_music("malformed-no-slash"));
        assert_eq!(s.favorite_music, vec!["exe6/virus-battle", "exe5/ds-liberate"]);

        // Toggling an existing favorite removes it.
        assert!(!s.toggle_favorite_music("exe6/virus-battle"));
        assert_eq!(s.favorite_music, vec!["exe5/ds-liberate"]);

        s.favorite_battle_bgm = FavoriteBgmMode::Sequential;
        s.menu_bgm = Some("exe6/acdc-town".into());
        let encoded = toml::to_string(&s).unwrap();
        let decoded: Settings = toml::from_str(&encoded).unwrap();
        assert_eq!(decoded, s);

        // Sanitization deduplicates and drops non-looping entries from hand-edited TOML.
        let mut dirty: Settings = toml::from_str(
            "favorite_music = [\"exe6/acdc-town\", \"exe6/winner-1\", \"exe6/acdc-town\", \"bad\"]\nmenu_bgm = \"exe4/game-over\"\n",
        )
        .unwrap();
        dirty.sanitize_music();
        assert_eq!(dirty.favorite_music, vec!["exe6/acdc-town"]);
        assert_eq!(dirty.menu_bgm, None);
        assert!(dirty.menu_bgms.is_empty());
    }

    #[test]
    fn favorite_pool_stays_subset_of_favorites_and_roundtrips() {
        let mut s = Settings::default();
        assert!(s.toggle_favorite_music("exe6/virus-battle"));
        assert!(s.toggle_favorite_music("exe6/boss-battle"));
        assert!(s.toggle_favorite_music("exe5/ds-liberate"));

        // Non-favorited or non-looping keys are rejected without touching favorites.
        assert!(!s.toggle_favorite_pool("exe4/virus-battle"));
        assert!(!s.toggle_favorite_pool("exe6/game-over"));
        assert!(s.favorite_pool.is_empty());

        // Favorited tracks can be toggled in and out of the draw pool.
        assert!(s.toggle_favorite_pool("exe6/virus-battle"));
        assert!(s.toggle_favorite_pool("exe5/ds-liberate"));
        assert!(s.is_in_favorite_pool("exe6/virus-battle"));
        assert_eq!(s.favorite_pool, vec!["exe6/virus-battle", "exe5/ds-liberate"]);

        // Removing a favorite automatically removes it from the draw pool.
        assert!(!s.toggle_favorite_music("exe6/virus-battle"));
        assert!(!s.is_in_favorite_pool("exe6/virus-battle"));
        assert_eq!(s.favorite_pool, vec!["exe5/ds-liberate"]);

        // TOML roundtrip preserves favorite_pool.
        let encoded = toml::to_string(&s).unwrap();
        let decoded: Settings = toml::from_str(&encoded).unwrap();
        assert_eq!(decoded.favorite_pool, vec!["exe5/ds-liberate"]);

        // Clearing the draw pool leaves favorite_music intact.
        assert!(s.clear_favorite_pool());
        assert!(!s.clear_favorite_pool());
        assert!(s.favorite_pool.is_empty());
        assert_eq!(s.favorite_music, vec!["exe6/boss-battle", "exe5/ds-liberate"]);

        // Sanitization drops duplicates and non-favorited pool entries from hand-edited TOML.
        let mut dirty: Settings = toml::from_str(
            "favorite_music = [\"exe6/acdc-town\", \"exe6/boss-battle\"]\nfavorite_pool = [\"exe6/boss-battle\", \"exe4/virus-battle\", \"exe6/boss-battle\", \"exe6/winner-1\"]\n",
        )
        .unwrap();
        dirty.sanitize_music();
        assert_eq!(dirty.favorite_pool, vec!["exe6/boss-battle"]);
    }

    #[test]
    fn per_game_menu_bgm_migrates_legacy_and_roundtrips() {
        // Legacy global menu_bgm migrates cleanly into per-game slots on sanitize_music().
        let mut legacy: Settings = toml::from_str("menu_bgm = \"exe6/acdc-town\"\n").unwrap();
        assert_eq!(legacy.menu_bgm_for("exe6"), Some("exe6/acdc-town"));
        legacy.sanitize_music();
        assert_eq!(legacy.menu_bgm, None, "legacy global key cleared after migration");
        for game in ["exe2", "exe3", "exe4", "exe5", "exe6"] {
            assert_eq!(legacy.menu_bgm_for(game), Some("exe6/acdc-town"), "{game} inherited legacy BGM");
        }

        // Changing or clearing one game's menu BGM leaves other games untouched.
        legacy.set_menu_bgm_for("exe6", None);
        legacy.set_menu_bgm_for("exe5", Some("exe5/ds-liberate".into()));
        // Non-looping jingle is rejected.
        legacy.set_menu_bgm_for("exe4", Some("exe4/game-over".into()));
        assert_eq!(legacy.menu_bgm_for("exe6"), None);
        assert_eq!(legacy.menu_bgm_for("exe5"), Some("exe5/ds-liberate"));
        assert_eq!(legacy.menu_bgm_for("exe4"), None);
        assert_eq!(legacy.menu_bgm_for("exe3"), Some("exe6/acdc-town"));

        let encoded = toml::to_string(&legacy).unwrap();
        let mut decoded: Settings = toml::from_str(&encoded).unwrap();
        decoded.sanitize_music();
        assert_eq!(decoded.menu_bgms, legacy.menu_bgms);
    }

    #[test]
    fn scene_bgm_submenu_and_escalating_roundtrip_and_sanitize() {
        let mut s = Settings::default();
        assert!(!s.split_menu_bgm);
        assert!(!s.has_custom_scene_bgm_for("exe6"));

        s.split_menu_bgm = true;
        s.set_submenu_bgm_for("exe6", Some("exe5/ds-network".into()));
        s.set_escalating_bgm_for("exe6", 1, Some("exe4/tournament-battle".into()));
        s.set_escalating_bgm_for("exe6", 2, Some("exe6/crossover-battle".into()));
        // Non-looping jingle is ignored.
        s.set_escalating_bgm_for("exe6", 0, Some("exe6/game-over".into()));

        assert!(s.has_custom_scene_bgm_for("exe6"));
        assert_eq!(s.submenu_bgm_for("exe6"), Some("exe5/ds-network"));
        assert_eq!(s.escalating_bgm_for("exe6", 0), None);
        assert_eq!(s.escalating_bgm_for("exe6", 1), Some("exe4/tournament-battle"));
        assert_eq!(s.escalating_bgm_for("exe6", 2), Some("exe6/crossover-battle"));

        let encoded = toml::to_string(&s).unwrap();
        let mut decoded: Settings = toml::from_str(&encoded).unwrap();
        decoded.sanitize_music();
        assert!(decoded.split_menu_bgm);
        assert_eq!(decoded.submenu_bgm_for("exe6"), Some("exe5/ds-network"));
        assert_eq!(decoded.escalating_bgm_for("exe6", 1), Some("exe4/tournament-battle"));
        assert_eq!(decoded.escalating_bgm_for("exe6", 2), Some("exe6/crossover-battle"));

        decoded.reset_scene_bgms_for("exe6");
        assert!(!decoded.has_custom_scene_bgm_for("exe6"));
        assert!(decoded.escalating_bgms_for("exe6").is_none());
    }

    #[test]
    fn music_bound_backgrounds_roundtrip_and_reject_non_looping() {
        let mut s = Settings::default();
        s.set_bound_background("exe6/virus-battle", Some("exe6:graveyard".into()));
        s.set_bound_background("exe5/ds-liberate", Some("exe5:nebula-area".into()));
        // Non-looping jingle and malformed background keys are rejected.
        s.set_bound_background("exe6/transmission", Some("exe6:comp".into()));
        s.set_bound_background("exe6/acdc-town", Some("no-colon".into()));
        assert_eq!(s.bound_background("exe6/virus-battle"), Some("exe6:graveyard"));
        assert_eq!(s.bound_background("exe5/ds-liberate"), Some("exe5:nebula-area"));
        assert_eq!(s.bound_background("exe6/transmission"), None);
        assert_eq!(s.bound_background("exe6/acdc-town"), None);

        let encoded = toml::to_string(&s).unwrap();
        let decoded: Settings = toml::from_str(&encoded).unwrap();
        assert_eq!(decoded.music_backgrounds, s.music_backgrounds);

        // Clearing removes the binding cleanly.
        s.set_bound_background("exe6/virus-battle", None);
        assert_eq!(s.bound_background("exe6/virus-battle"), None);

        // Sanitization drops invalid entries from hand-edited TOML.
        let mut dirty: Settings = toml::from_str(
            "[music_backgrounds]\n\"exe6/acdc-town\" = \"exe6:acdc-area\"\n\"exe6/game-over\" = \"exe6:comp\"\n\"exe5/virus-battle\" = \"bad\"\n",
        )
        .unwrap();
        dirty.sanitize_music();
        assert_eq!(dirty.bound_background("exe6/acdc-town"), Some("exe6:acdc-area"));
        assert_eq!(dirty.bound_background("exe6/game-over"), None);
        assert_eq!(dirty.bound_background("exe5/virus-battle"), None);
    }

    #[test]
    fn auto_upload_replays_defaults_to_on_and_respects_explicit_off() {
        assert!(Settings::default().auto_upload_replays);
        let missing: Settings = toml::from_str("").unwrap();
        assert!(missing.auto_upload_replays);
        let explicit_off: Settings = toml::from_str("auto_upload_replays = false\n").unwrap();
        assert!(!explicit_off.auto_upload_replays);
    }

    #[test]
    fn landscape_shortcuts_are_independent_and_default_to_visible() {
        let old = "[touch_pad_layout.landscape.a]\ndx = 0.25\n";
        let mut settings: Settings = toml::from_str(old).unwrap();
        let layout = &mut settings.touch_pad_layout.landscape;
        assert_eq!(layout.a.dx, 0.25);
        assert!(layout.action_mut(8).is_none());
        for index in 9..=11 {
            assert_eq!(*layout.action_mut(index).unwrap(), TouchActionLayout::default());
            layout.action_mut(index).unwrap().hidden = index != 10;
            *layout.get_mut(index).unwrap() = TouchControlLayout { dx: (index - 10) as f32, dy: -1.2, scale: 2.0 };
        }
        let saved = toml::to_string(&settings).unwrap();
        let loaded: Settings = toml::from_str(&saved).unwrap();
        assert_eq!(loaded.touch_pad_layout, settings.touch_pad_layout);
        let layouts = loaded.touch_pad_layout.sanitized();
        assert!(layouts.portrait.is_default());
        let l = layouts.landscape;
        assert_eq!([l.pad_toggle.hidden, l.rotate.hidden, l.menu.hidden], [true, false, true]);
        assert_eq!([l.pad_toggle.pos.dx, l.rotate.pos.dx, l.menu.pos.dx], [-1.0, 0.0, 1.0]);
        for action in [l.pad_toggle, l.rotate, l.menu] {
            assert_eq!((action.pos.dy, action.pos.scale), (-1.0, TOUCH_SCALE_MAX));
        }
        *settings.touch_pad_layout.for_orientation_mut(true) = TouchPadLayout::default();
        assert!(!toml::to_string(&settings).unwrap().contains("touch_pad_layout"));
    }

    #[test]
    fn touch_pad_layout_includes_assist_controls() {
        let mut layout = TouchPadLayout::default();
        assert!(layout.is_default());
        assert!(layout.get_mut(7).is_some());
        assert!(layout.get_mut(8).is_some());
        assert!(layout.get_mut(TouchPadLayout::LAST_CONTROL + 1).is_none());

        *layout.get_mut(7).unwrap() = TouchControlLayout { dx: -0.25, dy: 0.15, scale: 1.2 };
        *layout.get_mut(8).unwrap() = TouchControlLayout { dx: 2.0, dy: -2.0, scale: 3.0 };
        let sanitized = layout.sanitized();
        assert_eq!(sanitized.back_special, TouchControlLayout { dx: -0.25, dy: 0.15, scale: 1.2 });
        assert_eq!(sanitized.modern, TouchControlLayout { dx: 1.0, dy: -1.0, scale: TOUCH_SCALE_MAX });

        let mut s = Settings::default();
        s.touch_pad_layout.portrait = sanitized;
        let encoded = toml::to_string(&s).unwrap();
        let decoded: Settings = toml::from_str(&encoded).unwrap();
        assert_eq!(decoded.touch_pad_layout.portrait.back_special, sanitized.back_special);
        assert_eq!(decoded.touch_pad_layout.portrait.modern, sanitized.modern);
    }

    #[test]
    fn performance_mode_disables_effective_smooth_motion_without_overwriting_saved_toggle() {
        let mut s = Settings::default();
        assert!(!s.performance_mode);
        assert!(s.smooth_motion);
        assert!(s.effective_enhancements().motion);
        // Default false is omitted when serialized.
        let encoded_off = toml::to_string(&s).unwrap();
        assert!(!encoded_off.contains("performance_mode"));

        s.performance_mode = true;
        assert!(s.smooth_motion, "saved smooth_motion toggle stays intact");
        assert!(!s.effective_enhancements().motion, "effective enhancements skip multi-pass smooth motion");
        assert!(s.effective_enhancements().text);
        assert!(s.effective_enhancements().hud);

        let encoded_on = toml::to_string(&s).unwrap();
        let decoded: Settings = toml::from_str(&encoded_on).unwrap();
        assert!(decoded.performance_mode);
        assert!(decoded.smooth_motion);
    }

    #[test]
    fn ui_color_per_game_tone_and_save_slots_round_trip() {
        let mut s = Settings::default();
        let default_toml = toml::to_string(&s).unwrap();
        assert!(!default_toml.contains("ui_color_per_game"));
        assert!(!default_toml.contains("ui_surface_tone"));
        assert!(!default_toml.contains("ui_surface_shift"));
        assert!(!default_toml.contains("ui_color_slots"));
        assert!(!default_toml.contains("tournament_intro_color_slots"));

        s.ui_color_per_game = true;
        assert!(!default_toml.contains("ui_secondary"));
        s.ui_secondary_color = "#EFDA55".into();
        s.ui_secondary_colors_by_game.insert("exe2".into(), "#223344".into());
        s.ui_colors_by_game.insert("exe2".into(), "#3AE4C2".into());
        s.ui_colors_by_game.insert("exe6".into(), "#FF5C7A".into());
        s.ui_surface_tone = UiSurfaceTone::Light;
        s.ui_surface_shift = 12;
        s.set_ui_color_slot(0, Some("#5AF4FF".into()));
        s.set_ui_color_slot(3, Some("#FFBE42".into()));
        s.set_tournament_color_slot(2, Some("#00E5FF".into()));

        let encoded = toml::to_string(&s).unwrap();
        let decoded: Settings = toml::from_str(&encoded).unwrap();
        assert!(decoded.ui_color_per_game);
        assert_eq!(decoded.ui_secondary_color, "#EFDA55");
        let config = decoded.ui_color_config();
        assert_eq!(config.secondary_for(Some("exe2")), "#223344");
        assert_eq!(config.secondary_for(Some("exe6")), "");
        assert_eq!(decoded.ui_color_for_game(Some("exe2")), "#3AE4C2");
        assert_eq!(decoded.ui_color_for_game(Some("exe6")), "#FF5C7A");
        assert_eq!(decoded.ui_color_for_game(Some("exe4")), "");
        assert_eq!(decoded.ui_surface_tone, UiSurfaceTone::Light);
        assert_eq!(config.light, UiSurfaceTone::LIGHT_ENABLED);
        assert_eq!(config.shift, 12);
        assert_eq!(decoded.ui_surface_shift, 12);
        assert_eq!(decoded.normalized_ui_color_slots()[0].as_deref(), Some("#5AF4FF"));
        assert_eq!(decoded.normalized_ui_color_slots()[1], None);
        assert_eq!(decoded.normalized_ui_color_slots()[3].as_deref(), Some("#FFBE42"));
        assert_eq!(decoded.normalized_tournament_color_slots()[2].as_deref(), Some("#00E5FF"));
    }

    #[test]
    fn preload_games_and_recent_games_round_trip() {
        use crate::games::GameCategory;

        assert!(!PreloadGamesPref::Off.includes(GameCategory::Mainline));
        assert!(PreloadGamesPref::Mainline.includes(GameCategory::Mainline));
        assert!(!PreloadGamesPref::Mainline.includes(GameCategory::Spinoff));
        assert!(PreloadGamesPref::All.includes(GameCategory::Spinoff));
        assert!(PreloadGamesPref::All.includes(GameCategory::Minigame));

        let mut s = Settings::default();
        let default_toml = toml::to_string(&s).unwrap();
        assert!(!default_toml.contains("preload_games"));
        assert!(!default_toml.contains("recent_games"));

        s.preload_games = PreloadGamesPref::All;
        for id in ["exe1", "exe2", "exe45", "oss", "exe6", "exe45"] {
            s.record_recent_game(id);
        }
        assert_eq!(s.recent_games, ["exe45", "exe6", "oss", "exe2"]);
        assert!(!s.record_recent_game("exe45"));

        let encoded = toml::to_string(&s).unwrap();
        let decoded: Settings = toml::from_str(&encoded).unwrap();
        assert_eq!(decoded.preload_games, PreloadGamesPref::All);
        assert_eq!(decoded.recent_games, ["exe45", "exe6", "oss", "exe2"]);
    }
}
