//! Drawing a battle: everything visible is derived from the engine's state
//! and the game's graphics.

use crate::audit::Problems;
use crate::compose::{self, Fade, Fades, Layer, Palettes, SpritePart};
use crate::custom::Layers;
use crate::smooth::{Lift, Nudge, Overlay, Smooth};
use crate::hud::HudState;
use crate::objects::{self, SpriteList, View};
use crate::graphics::GameGraphics;
use crate::seat::{Consoles, Seat, Shows};
use crate::stage::{Stage, StageClock};
use crate::textlayer::{Plane, Rect, TextItem, TextSink};
use crate::vfont::VectorFont;
use saito_assets::Bundle;
use saito_battle::Battle;
use saito_battle::battle::{FadeMode, mode};
use saito_battle::content::PaletteFlashOrder;
use saito_battle::transform::{SequencerState, TransformPhase};
use std::sync::Arc;

/// Which version's HUD and Custom Screen theme EXE3 uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Exe3HudStyle {
    /// Automatically derive White vs Black from the player's build (Black Giga chips or Shadow Style -> Black; else White).
    #[default]
    Auto,
    /// Always use EXE3 White's HUD & blue-silver Custom Screen.
    White,
    /// Always use EXE3 Black's green pointed banners & monochrome Custom Screen.
    Black,
}

impl Exe3HudStyle {
    pub const COUNT: usize = 3;

    pub fn as_index(self) -> usize {
        match self {
            Self::Auto => 0,
            Self::White => 1,
            Self::Black => 2,
        }
    }

    pub fn from_index(index: i32) -> Self {
        match index.rem_euclid(Self::COUNT as i32) {
            1 => Self::White,
            2 => Self::Black,
            _ => Self::Auto,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::White => "white",
            Self::Black => "black",
        }
    }
}

/// Where the opponent navi's in-battle HP number is displayed relative to its sprite.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OpponentHpPosition {
    /// Follow each game's original position (`HudLayout::navi_hp_dy`: above head in EXE3, below feet in EXE4–6).
    #[default]
    Original,
    /// Always show above the opponent navi's head (`dy = -50`).
    Above,
    /// Always show below the opponent navi's feet (`dy = 0`).
    Below,
}

impl OpponentHpPosition {
    pub const COUNT: usize = 3;
    /// Vertical offset (px) when shown above the navi's head (EXE3 `0x08019618+2` = `-50`).
    pub const ABOVE_DY: i32 = -50;
    /// Vertical offset (px) when shown below the navi's feet (EXE4–6 = `0`).
    pub const BELOW_DY: i32 = 0;

    pub fn as_index(self) -> usize {
        match self {
            Self::Original => 0,
            Self::Above => 1,
            Self::Below => 2,
        }
    }

    pub fn from_index(index: i32) -> Self {
        match index.rem_euclid(Self::COUNT as i32) {
            1 => Self::Above,
            2 => Self::Below,
            _ => Self::Original,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Above => "above",
            Self::Below => "below",
        }
    }
}

/// What to display in the top-right opponent name slot on the turn-1 custom screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OpponentNameDisplay {
    /// Show the opponent's character (Navi) name as in the original games.
    #[default]
    Original,
    /// Show the opponent's player ID / nickname (falls back to character name when unavailable).
    PlayerId,
    /// Hide the top-right opponent name completely.
    Hidden,
}

impl OpponentNameDisplay {
    pub const COUNT: usize = 3;

    pub fn as_index(self) -> usize {
        match self {
            Self::Original => 0,
            Self::PlayerId => 1,
            Self::Hidden => 2,
        }
    }

    pub fn from_index(index: i32) -> Self {
        match index.rem_euclid(Self::COUNT as i32) {
            1 => Self::PlayerId,
            2 => Self::Hidden,
            _ => Self::Original,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::PlayerId => "player-id",
            Self::Hidden => "hidden",
        }
    }
}

/// Color used for EXE4's tournament hologram-grid battle intro (grid lines,
/// HBlank scanline laser bar, and hologram Navi silhouettes).
///
/// Stored as 24-bit sRGB and quantized to GBA BGR555 when rendering.
/// Defaults to EXE4's original neon green (`#00FF00` -> BGR555 `0x03E0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TournamentIntroColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Default for TournamentIntroColor {
    fn default() -> Self {
        Self::GREEN
    }
}

impl TournamentIntroColor {
    /// Minimum peak channel value (out of 255) so hologram lines remain visible on black.
    pub const MIN_BRIGHTNESS: u8 = 64;
    /// Original EXE4 neon green (`#00FF00` -> `0x03E0`).
    pub const GREEN: Self = Self { r: 0x00, g: 0xFF, b: 0x00 };
    /// Neon red preset (`#FF0000` -> `0x001F`).
    pub const RED: Self = Self { r: 0xFF, g: 0x00, b: 0x00 };
    /// Neon yellow preset (`#FFFF00` -> `0x03FF`).
    pub const YELLOW: Self = Self { r: 0xFF, g: 0xFF, b: 0x00 };
    /// Electric hologram blue preset (`#0088FF` -> `0x7E20`).
    pub const BLUE: Self = Self { r: 0x00, g: 0x88, b: 0xFF };
    /// Cyber cyan preset (`#00FFFF` -> `0x7FE0`).
    pub const CYAN: Self = Self { r: 0x00, g: 0xFF, b: 0xFF };
    /// Neon magenta preset (`#FF00FF` -> `0x7C1F`).
    pub const MAGENTA: Self = Self { r: 0xFF, g: 0x00, b: 0xFF };
    /// Crisp white preset (`#FFFFFF` -> `0x7FFF`).
    pub const WHITE: Self = Self { r: 0xFF, g: 0xFF, b: 0xFF };

    /// Built-in quick presets in display order.
    pub const PRESETS: [(&'static str, Self); 7] = [
        ("green", Self::GREEN),
        ("red", Self::RED),
        ("yellow", Self::YELLOW),
        ("blue", Self::BLUE),
        ("cyan", Self::CYAN),
        ("magenta", Self::MAGENTA),
        ("white", Self::WHITE),
    ];

    /// Construct from 8-bit sRGB channels, clamping away pitch black.
    pub fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }.sanitized()
    }

    /// Ensure the color is bright enough to remain visible over the black intro backdrop.
    pub fn sanitized(self) -> Self {
        let peak = self.r.max(self.g).max(self.b);
        if peak == 0 {
            return Self::GREEN;
        }
        if peak >= Self::MIN_BRIGHTNESS {
            return self;
        }
        let scale = |c: u8| ((c as u32 * Self::MIN_BRIGHTNESS as u32 + (peak as u32 / 2)) / peak as u32).min(255) as u8;
        Self { r: scale(self.r), g: scale(self.g), b: scale(self.b) }
    }

    /// Convert to 8-bit RGB array `[r, g, b]`.
    pub const fn to_rgb(self) -> [u8; 3] {
        [self.r, self.g, self.b]
    }

    /// Convert to GBA BGR555 (`0x03E0` fallback if quantized color would be black).
    pub const fn to_bgr555(self) -> u16 {
        let r5 = ((self.r as u16 * 31 + 127) / 255) & 31;
        let g5 = ((self.g as u16 * 31 + 127) / 255) & 31;
        let b5 = ((self.b as u16 * 31 + 127) / 255) & 31;
        let packed = r5 | (g5 << 5) | (b5 << 10);
        if packed == 0 { TOURNAMENT_GREEN } else { packed }
    }

    /// 16-entry BGR555 sprite palette mapping every non-transparent pixel to this color.
    pub const fn to_palette(self) -> [u16; 16] {
        let c = self.to_bgr555();
        [0x0000, c, c, c, c, c, c, c, c, c, c, c, c, c, c, c]
    }

    /// Matching built-in preset index, or `None` for a custom color.
    pub fn preset_index(self) -> Option<usize> {
        Self::PRESETS.iter().position(|(_, c)| *c == self)
    }

    /// Return the preset at `index` (wrapping modulo `PRESETS.len()`).
    pub fn from_preset_index(index: i32) -> Self {
        Self::PRESETS[index.rem_euclid(Self::PRESETS.len() as i32) as usize].1
    }

    /// Whether this is the original EXE4 green default.
    pub fn is_default(self) -> bool {
        self == Self::GREEN
    }

    /// Uppercase `#RRGGBB` hex string.
    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Canonical config / CLI string: preset name if exact match, else `#RRGGBB`.
    pub fn to_config_str(self) -> String {
        if let Some(idx) = self.preset_index() {
            Self::PRESETS[idx].0.to_string()
        } else {
            self.to_hex()
        }
    }

    /// Parse a preset name (`green`, `red`, `yellow`, `blue`, `cyan`, `magenta`, `white`)
    /// or a 6-digit hex color (`#RRGGBB` or `RRGGBB`).
    pub fn parse(s: &str) -> Option<Self> {
        let trimmed = s.trim();
        let lower = trimmed.to_ascii_lowercase();
        match lower.as_str() {
            "green" | "original" | "default" => return Some(Self::GREEN),
            "red" => return Some(Self::RED),
            "yellow" => return Some(Self::YELLOW),
            "blue" => return Some(Self::BLUE),
            "cyan" => return Some(Self::CYAN),
            "magenta" | "purple" => return Some(Self::MAGENTA),
            "white" => return Some(Self::WHITE),
            _ => {}
        }
        let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
        Some(Self::from_rgb(r, g, b))
    }

    /// Convert to HSV `(hue 0..=359, saturation 0..=100, value 0..=100)`.
    pub fn to_hsv(self) -> (u16, u8, u8) {
        let r = self.r as f32 / 255.0;
        let g = self.g as f32 / 255.0;
        let b = self.b as f32 / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;
        let h = if delta <= 1e-6 {
            0.0
        } else if (max - r).abs() <= 1e-6 {
            60.0 * (((g - b) / delta).rem_euclid(6.0))
        } else if (max - g).abs() <= 1e-6 {
            60.0 * (((b - r) / delta) + 2.0)
        } else {
            60.0 * (((r - g) / delta) + 4.0)
        };
        let s = if max <= 1e-6 { 0.0 } else { (delta / max) * 100.0 };
        let v = max * 100.0;
        ((h.round() as u16) % 360, s.round().clamp(0.0, 100.0) as u8, v.round().clamp(0.0, 100.0) as u8)
    }

    /// Construct from HSV (`hue 0..360`, `saturation 0..=100`, `value 25..=100`).
    pub fn from_hsv(hue: u16, sat: u8, val: u8) -> Self {
        let h = (hue % 360) as f32;
        let s = (sat.min(100) as f32) / 100.0;
        let v = (val.clamp(25, 100) as f32) / 100.0;
        let c = v * s;
        let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
        let m = v - c;
        let (r1, g1, b1) = if h < 60.0 {
            (c, x, 0.0)
        } else if h < 120.0 {
            (x, c, 0.0)
        } else if h < 180.0 {
            (0.0, c, x)
        } else if h < 240.0 {
            (0.0, x, c)
        } else if h < 300.0 {
            (x, 0.0, c)
        } else {
            (c, 0.0, x)
        };
        let ch = |u: f32| ((u + m) * 255.0).round().clamp(0.0, 255.0) as u8;
        Self::from_rgb(ch(r1), ch(g1), ch(b1))
    }
}

/// Which of the graphics enhancements a battle is drawn with (the app's
/// "Graphics enhancements"). Each draws something the original draws more
/// finely, and each can be on or off alone; with none of them
/// ([`Enhancements::NONE`], the default) the frame is exactly the
/// original's: the reference the frame comparison and the tests use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Enhancements {
    /// Sharp text: the strings (chip names, the telops, the chatbox's
    /// descriptions and messages, the enemy names) in a vector font at the
    /// output's resolution, on a layer over the scaled frame
    /// (docs/design/text-rendering.md). Off, the game's own fonts draw them
    /// into the frame (where the game's graphics have no fonts of the
    /// language shown, pixel fonts: `pixeltext`).
    pub text: bool,
    /// Sharp HUD: the pictures' words in the lettering fonts (`lettering`),
    /// the numbers in the numbers' font (`numbers`), and the frames the
    /// game's graphics have drawings of drawn as shapes (`shapes`), at the
    /// output's resolution.
    pub hud: bool,
    /// Smooth motion: what the original moves in whole pixels or coarse
    /// steps drawn between them at the output's resolution (`smooth`, the
    /// background's glide: `Frame::glide`).
    pub motion: bool,
    /// Fill the window: the frame as large as `Renderer::size` asks, the
    /// HUD's pieces kept to its edges; off, the original's 240 by 160.
    pub fill: bool,
    /// Soften sudden full-screen white flashes in battle.
    pub reduce_flashes: bool,
    /// Hide the "200" number part drawn on LifeAura barriers (EXE4–5).
    pub hide_aura_number: bool,
    /// Sync EXE5 Dark/Light MegaMan's buster arm palette with his body palette (Normal, Sol Cross, Bass Cross).
    pub sync_dark_buster_arm: bool,
    /// Present EXE1/OSS player deletion orbs as Classic Mega Man straight-radial fireworks instead of the original ROM spiral.
    pub classic_deletion_firework: bool,
    /// Show both players in the local palette in EXE1 and OSS.
    pub same_opponent_colors: bool,
    /// Align localized EXE4.5 hand names with the first tile of the name area.
    pub left_align_chip_names: bool,
    /// Use Legacy Collection Vol. 2 high-resolution chip artwork where available.
    pub hd_chip_art: bool,
    /// EXE3 HUD & Custom Screen theme policy (Auto from build, always White, or always Black).
    pub exe3_hud_style: Exe3HudStyle,
    /// Opponent navi HP number position (Original per game, always Above, or always Below).
    pub opponent_hp_position: OpponentHpPosition,
    /// Top-right turn-1 opponent name display mode (Original character name, Player ID, or Hidden).
    pub opponent_name_display: OpponentNameDisplay,
    /// Color for EXE4's tournament hologram-grid battle intro (default original neon green).
    pub tournament_intro_color: TournamentIntroColor,
}

impl Enhancements {
    /// The original's picture exactly.
    pub const NONE: Enhancements = Enhancements { text: false, hud: false, motion: false, fill: false, reduce_flashes: false, hide_aura_number: false, sync_dark_buster_arm: false, classic_deletion_firework: false, same_opponent_colors: false, left_align_chip_names: false, hd_chip_art: false, exe3_hud_style: Exe3HudStyle::Auto, opponent_hp_position: OpponentHpPosition::Original, opponent_name_display: OpponentNameDisplay::Original, tournament_intro_color: TournamentIntroColor::GREEN };
    /// Every enhancement.
    pub const ALL: Enhancements = Enhancements { text: true, hud: true, motion: true, fill: true, reduce_flashes: false, hide_aura_number: false, sync_dark_buster_arm: false, classic_deletion_firework: false, same_opponent_colors: false, left_align_chip_names: false, hd_chip_art: false, exe3_hud_style: Exe3HudStyle::Auto, opponent_hp_position: OpponentHpPosition::Original, opponent_name_display: OpponentNameDisplay::Original, tournament_intro_color: TournamentIntroColor::GREEN };
    /// The enhancements by name, as `FromStr` reads them.
    pub const NAMES: [&str; 4] = ["text", "hud", "motion", "fill"];

    /// Whether the frame has anything finer than its own pixels to draw
    /// (text, shapes, motion between them, or HD chip art), so is worth presenting at more
    /// than one output pixel a frame pixel.
    pub fn fine(self) -> bool {
        self.text || self.hud || self.motion || self.hd_chip_art || self.opponent_name_display == OpponentNameDisplay::PlayerId
    }

    /// Whether the vector font is wanted: for the text, and for the HUD's
    /// lettering (its fonts are the text font's cut's).
    pub fn wants_font(self) -> bool {
        self.text || self.hud || self.opponent_name_display == OpponentNameDisplay::PlayerId
    }
}

impl std::str::FromStr for Enhancements {
    type Err = String;

    /// "original" (none), "enhanced" (all; "font" too: the tools' `--text`
    /// named it so first), or some of `NAMES` joined by commas
    /// ("text,hud").
    fn from_str(s: &str) -> Result<Enhancements, String> {
        match s {
            "original" | "none" => return Ok(Enhancements::NONE),
            "enhanced" | "font" | "all" => return Ok(Enhancements::ALL),
            _ => {}
        }
        let mut e = Enhancements::NONE;
        for name in s.split(',').map(str::trim) {
            match name {
                "text" => e.text = true,
                "hud" => e.hud = true,
                "motion" => e.motion = true,
                "fill" => e.fill = true,
                "reduce-flashes" | "reduce_flashes" => e.reduce_flashes = true,
                "hide-aura-number" | "hide_aura_number" => e.hide_aura_number = true,
                "sync-dark-buster-arm" | "sync_dark_buster_arm" => e.sync_dark_buster_arm = true,
                "classic-deletion-firework" | "classic_deletion_firework" => e.classic_deletion_firework = true,
                "same-opponent-colors" | "same_opponent_colors" => e.same_opponent_colors = true,
                "left-align-chip-names" | "left_align_chip_names" => e.left_align_chip_names = true,
                "hd-chip-art" | "hd_chip_art" => e.hd_chip_art = true,
                "exe3-hud=auto" | "exe3_hud_style=auto" => e.exe3_hud_style = Exe3HudStyle::Auto,
                "exe3-hud=white" | "exe3_hud_style=white" => e.exe3_hud_style = Exe3HudStyle::White,
                "exe3-hud=black" | "exe3-hud=blue" | "exe3_hud_style=black" | "exe3_hud_style=blue" => e.exe3_hud_style = Exe3HudStyle::Black,
                "hp-pos=original" | "opponent-hp-position=original" | "opponent_hp_position=original" => e.opponent_hp_position = OpponentHpPosition::Original,
                "hp-pos=above" | "opponent-hp-position=above" | "opponent_hp_position=above" => e.opponent_hp_position = OpponentHpPosition::Above,
                "hp-pos=below" | "opponent-hp-position=below" | "opponent_hp_position=below" => e.opponent_hp_position = OpponentHpPosition::Below,
                "opponent-name=original" | "opponent-name-display=original" | "opponent_name_display=original" => e.opponent_name_display = OpponentNameDisplay::Original,
                "opponent-name=player-id" | "opponent-name=player_id" | "opponent-name-display=player-id" | "opponent-name-display=player_id" | "opponent_name_display=player_id" => e.opponent_name_display = OpponentNameDisplay::PlayerId,
                "opponent-name=hidden" | "opponent-name-display=hidden" | "opponent_name_display=hidden" => e.opponent_name_display = OpponentNameDisplay::Hidden,
                s if s.starts_with("tournament-color=") || s.starts_with("tournament_intro_color=") => {
                    let val = s.split_once('=').map(|(_, v)| v).unwrap_or("");
                    e.tournament_intro_color = TournamentIntroColor::parse(val)
                        .ok_or_else(|| format!("invalid tournament intro color {val:?}"))?;
                }
                _ => return Err(format!("no graphics enhancement {name:?} (original, enhanced, or some of {} joined by commas)", Enhancements::NAMES.join(", "))),
            }
        }
        Ok(e)
    }
}

/// A drawn frame: the picture (BGR555), the original's 240 by 160 or more
/// ([`Frame::size`], `Renderer::size`), per pixel the depth key of what won
/// it (`compose::depth_key`), and the text items to draw over it at the
/// output's resolution (none without the sharp text or HUD).
#[derive(Clone, Debug, Default)]
pub struct Frame {
    /// Its columns and rows.
    pub size: compose::Size,
    pub pixels: Vec<u16>,
    pub depth: Vec<u32>,
    pub text: Vec<TextItem>,
    /// The background at the part of a pixel it has scrolled past the
    /// frame's whole pixels (the smooth motion): `present` shows
    /// it where the frame shows the background.
    pub glide: Option<Glide>,
    /// The frame drawn again with the custom gauge's fill a pixel longer
    /// (the smooth motion), for `present` to show between the two.
    pub nudge: Option<crate::smooth::Nudge>,
    /// The frame drawn again with the field layer a pixel up, where the
    /// camera's Y is between whole pixels (the smooth motion: the
    /// custom screen's slide), for `present` to show between the two.
    pub lift: Option<crate::smooth::Lift>,
    /// The squashed and turned sprites the smooth motion draws at
    /// the output's resolution (left out of `pixels`), front first.
    pub overlays: Vec<crate::smooth::Overlay>,
    /// The drawings (`Bundle::drawings`), for the text layer to have
    /// them rasterized before it draws the first of them (`present`).
    pub drawings: Option<Arc<Vec<saito_assets::shapes::Drawing>>>,
    /// Independently-scaled custom screen panels (e.g. DS OSS's 120x176 window)
    /// composited in `present()` at their own scale so the battle scene stays at
    /// exact GBA scale while the custom screen renders crisp without cropping.
    pub custom_panels: Vec<crate::custom::CustomPanel>,
    /// Active desktop drag overlay composited in `present()` above `sharp_hud`.
    pub drag: Option<crate::custom::DragVisual>,
}

impl Frame {
    /// Its columns.
    pub fn width(&self) -> usize {
        self.size.width
    }

    /// Its rows.
    pub fn height(&self) -> usize {
        self.size.height
    }
}

/// A background between two of the frame's pixels: `present` draws the
/// frame's background pixels from `pixels` (`width` by [`Glide::height`],
/// from the frame's top left, faded as the frame's are) moved on by `sub`
/// sixteenths of a pixel, at the output's resolution.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Glide {
    pub pixels: Vec<u16>,
    /// Its columns: a pixel more than the frame each way, for the part of
    /// one past it.
    pub width: usize,
    pub sub: (u8, u8),
    /// The background layer's depth key (`compose::layer_depth`): the
    /// frame's pixels it won, and the backdrop's, show the glide.
    pub depth: u32,
}

impl Glide {
    /// Its rows: the frame's and one.
    pub fn height(&self) -> usize {
        self.pixels.len() / self.width.max(1)
    }
}

/// Picks battles; keeps its layer buffers between frames. It owns what it
/// draws from (the game's graphics are shared), so it borrows nothing.
pub struct Renderer {
    /// The game's graphics: its assets (docs/design/rules-in-luau.md §7.4),
    /// the HUD's and the custom screen's frames, and the other games'
    /// backgrounds.
    graphics: GameGraphics,
    background: Layer,
    field: Layer,
    hud: Layer,
    /// BG0 carries custom screen names in front, or the shared EXE4.5
    /// chip columns behind field sprites during battle.
    names: Layer,
    /// On a screen of both, the right player's console's HUD layer and BG0
    /// (`Consoles::Both`): its pieces, shaken and faded as its console
    /// shakes and fades them.
    hud_right: Layer,
    names_right: Layer,
    /// BG0's chatbox, apart for its palette (background palette 15: the
    /// custom screen's fades of the window's palettes leave it be).
    dialogue: Layer,
    /// Rolling HUD numbers, the local console's; follow every tick with
    /// `observe`.
    pub hud_state: HudState,
    /// The other console's, followed alike: what a screen of both draws of
    /// it ([`Consoles::Both`]), and what a host shows of it at once.
    pub other_hud: HudState,
    /// Which consoles a frame shows: the local side's screen (the default),
    /// or both players' on one screen, the local side's on the left.
    pub consoles: Consoles,
    /// Layers a piece is laid out in before it is put in its place (the
    /// right seat's chip name, its custom screen's window and names).
    scratch: Layer,
    scratch_names: Layer,
    /// What the frames drawn so far named that the game's assets don't have.
    pub problems: Problems,
    /// What the last frame's sprite draw took of its budget and left out
    /// (`objects::SpriteDraw`).
    pub sprite_drawn: objects::SpriteDrawn,
    /// What a pointer finds where on the last frame's custom screens: each
    /// seat's that shows its own console's as it is, by side, in the frame's
    /// pixels (`Renderer::target_at`).
    targets: Vec<(u8, saito_battle::custom::layer::Target, Rect)>,
    /// Bounding rectangle of the local side's 5-slot pick column in the last
    /// frame rendered, in frame pixels (`Renderer::column_rect`).
    column_rect: Option<(u8, Rect)>,
    real_op_row: Option<Rect>,
    /// Keep the battlefield visible under the practice setup menu, including the first opening frame.
    pub hide_tactics: bool,
    tactics_targets: Vec<(crate::tactics::Choice, Rect)>,
    tactics_layout: crate::tactics::HitLayout,
    tactics_masks: Vec<crate::tactics::TargetMask>,
    tactics_distance_preview: Option<u8>,
    tactics_target_preview: Option<saito_battle::object::ObjectRef>,
    tactics_prompt_preview: Option<u8>,
    tactics_chip_preview: Option<u8>,
    /// Anchors the smooth 31-frame white highlight pulse when hover switches
    /// the local Tactics target so underlying cursor catch-up doesn't double-flash.
    tactics_flash_anchor: Option<(saito_battle::object::ObjectRef, u16)>,
    /// Optional floating chip ghost and drop target indicator overlaid on the
    /// rendered frame during desktop drag-and-drop (`Renderer::set_drag_overlay`).
    drag_overlay: Option<crate::custom::DragOverlay>,
    /// Local pointer peek scroll (`0..=custom::SLIDE`) sliding the local custom
    /// screen left while dragged (`Renderer::set_custom_peek`).
    custom_peek: u32,
    /// The version of the console whose screen is drawn, as its game's
    /// pack names its versions (EXE5's "protoman", "colonel"), for a game
    /// whose versions the engine doesn't tell apart: which chips are the
    /// other version's, whose art its ROM draws otherwise
    /// (`ChipArt::version`), and the soul icon's outline. None: the
    /// version the console's player brought, or the game's base version
    /// (`custom::console_version`).
    pub console_version: Option<&'static str>,
    /// The enhancements the battle is drawn with, and the font of the sharp
    /// text and the sharp HUD's lettering.
    enhancements: Enhancements,
    font: Option<Arc<VectorFont>>,
    /// The font's layouts, for what the frame places after a string (a
    /// chip's damage after its name) and where a lettering's ink is.
    measure: Option<std::cell::RefCell<crate::vfont::TextRenderer>>,
    /// What the frame draws strings with without the sharp text where the game's graphics have no
    /// lettering in the language shown (`render`): the pixel fonts in that
    /// language's cut, made when first needed.
    stand_in: Option<std::cell::RefCell<crate::pixeltext::PixelText>>,
    /// The player's language's strings table (`--lang`), if not the
    /// content's own.
    strings: Option<Arc<saito_content::locale::Strings>>,
    /// Make only the frame's lookups (`--audit`): nothing is drawn or
    /// composed, and `render` returns an empty frame.
    lookups_only: bool,
    /// How far the stage's scenery (the background's animation and scroll,
    /// the panels' own animations) is drawn ahead of the battle's clock: the
    /// frames it moved on while a host held the battle where it stands
    /// ([`Renderer::scenery_frame`]). Kept after the hold, so nothing jumps
    /// back; forgotten as a round or a battle starts ([`Renderer::reset`]).
    /// Drawing alone: the battle never sees it. None (zero) for a battle
    /// never held, whose frames are the clock's alone.
    scenery: StageClock,
    /// The HUD draws the custom gauge where the game does (the default);
    /// off, it is left out, full or filling, and nothing else of the frame
    /// changes: a host's picture of a fight no one plays (Practice's
    /// arena preview).
    pub custom_gauge: bool,
    /// The drawings, gathered as they are set.
    drawings: Arc<Vec<saito_assets::shapes::Drawing>>,
    /// How large the frames are with the window filled (the original's 240
    /// by 160, the default, or as large as a window shows them): without it
    /// the original's, whatever this says.
    pub size: compose::Size,
    /// Optional client-local background override (`Renderer::set_background_override`).
    background_override: Option<saito_battle::content::BackgroundId>,
    panel_style: Option<saito_battle::content::BackgroundId>,
    /// Cached scanline schedule `(seed, schedule)` for EXE4's tournament battle intro.
    tournament_schedule: Option<(u32, saito_battle::kinds::intro::ScanlineSchedule)>,
    /// Display player IDs / nicknames for side 0 and side 1 (`OpponentNameDisplay::PlayerId`).
    player_names: [String; 2],
}

impl Renderer {
    /// A renderer of a game's graphics `assets` alone, with no enhancements.
    pub fn new(assets: Arc<Bundle>) -> Renderer {
        Renderer::with_graphics(GameGraphics::new(assets))
    }

    /// A renderer of a game's graphics, with no enhancements.
    pub fn with_graphics(graphics: GameGraphics) -> Renderer {
        let drawings = graphics.drawings();
        Renderer {
            drawings,
            graphics,
            // Background priority 3 (BG1), field 2 (BG2), HUD 1 (BG3: the
            // game's `hud_priority`, set each frame).
            background: Layer::new(3, 1),
            field: Layer::new(2, 2),
            hud: Layer { palettes: Palettes::Hud, ..Layer::new(1, 3) },
            names: Layer { palettes: Palettes::Hud, ..Layer::new(0, 0) },
            hud_right: Layer { palettes: Palettes::OtherHud, ..Layer::new(1, 3) },
            names_right: Layer { palettes: Palettes::OtherHud, ..Layer::new(0, 0) },
            dialogue: Layer { palettes: Palettes::Dialogue, ..Layer::new(0, 0) },
            hud_state: HudState::default(),
            other_hud: HudState::default(),
            consoles: Consoles::One,
            scratch: Layer { palettes: Palettes::Hud, ..Layer::new(1, 3) },
            scratch_names: Layer { palettes: Palettes::Hud, ..Layer::new(0, 0) },
            problems: Problems::default(),
            sprite_drawn: objects::SpriteDrawn::default(),
            targets: Vec::new(),
            column_rect: None,
            real_op_row: None,
            hide_tactics: false,
            tactics_targets: Vec::new(),
            tactics_layout: crate::tactics::HitLayout::default(),
            tactics_masks: Vec::new(),
            tactics_distance_preview: None,
            tactics_target_preview: None,
            tactics_prompt_preview: None,
            tactics_chip_preview: None,
            tactics_flash_anchor: None,
            drag_overlay: None,
            custom_peek: 0,
            console_version: None,
            enhancements: Enhancements::NONE,
            font: None,
            measure: None,
            stand_in: None,
            strings: None,
            lookups_only: false,
            scenery: StageClock::default(),
            custom_gauge: true,
            size: compose::Size::ORIGINAL,
            background_override: None,
            panel_style: None,
            tournament_schedule: None,
            player_names: [String::new(), String::new()],
        }
    }

    /// Set the display player IDs / nicknames for side 0 and side 1 (shown in the
    /// turn-1 opponent name slot when `OpponentNameDisplay::PlayerId` is selected).
    pub fn set_player_names(&mut self, names: [String; 2]) {
        self.player_names = names;
    }

    /// The configured display player IDs / nicknames for side 0 and side 1.
    pub fn player_names(&self) -> &[String; 2] {
        &self.player_names
    }

    /// From now on make only the lookups a frame makes (`--audit`): what
    /// the frame names is asked of the game's graphics and the content as drawing
    /// asks it, and no pixel is drawn.
    pub fn set_lookups_only(&mut self, on: bool) {
        self.lookups_only = on;
    }

    /// Show content's display text from a language's strings table (the
    /// content's own strings where it has none); `None`, the content's
    /// own.
    pub fn set_strings(&mut self, strings: Option<Arc<saito_content::locale::Strings>>) {
        self.strings = strings;
        // (The pixel fonts are the language's cut: made again for the new one.)
        self.stand_in = None;
        self.problems.recheck();
    }

    /// The language's strings table it shows the content's text from
    /// (`None`: the content's own).
    pub fn strings(&self) -> Option<&Arc<saito_content::locale::Strings>> {
        self.strings.as_ref()
    }

    /// Draw with `enhancements` from now on. With the sharp text, the
    /// strings `font` has go to the text layer (without a font they are drawn
    /// as the original draws them); with the sharp HUD, the pictures' words
    /// the lettering fonts (`font`'s cut's) have, the numbers and the frames
    /// with drawings. Without the sharp text every string is drawn into the
    /// frame in the game's graphics' fonts, and with graphics that have no
    /// lettering in the language shown (their fonts are another language's)
    /// in the pixel fonts, at the frame's resolution (`render`, `pixeltext`).
    pub fn set_enhancements(&mut self, enhancements: Enhancements, font: Option<Arc<VectorFont>>) {
        if enhancements.hd_chip_art && !self.enhancements.hd_chip_art {
            self.graphics.prepare_hd_chip_art();
        }
        self.enhancements = enhancements;
        self.measure = font.clone().map(|f| std::cell::RefCell::new(crate::vfont::TextRenderer::new(f)));
        self.font = font;
        self.stand_in = None;
    }

    pub fn enhancements(&self) -> Enhancements {
        self.enhancements
    }

    /// Whether the frames draw what the original moves between its whole
    /// pixels and steps (the smooth motion).
    pub fn motion(&self) -> bool {
        self.enhancements.motion
    }

    /// How large the frames are: with the window filled as `size` says,
    /// else the original's.
    pub fn frame_size(&self) -> compose::Size {
        if self.enhancements.fill { self.size } else { compose::Size::ORIGINAL }
    }

    /// The strings the frames drawn so far had to lay out to place what
    /// follows them (the sharp text's: a chip's damage after its name), each
    /// the first time it was met.
    pub fn layouts_made(&self) -> u64 {
        self.measure.as_ref().map_or(0, |m| m.borrow().made().layouts)
    }

    /// The graphics it draws from (another renderer of the same: a clone).
    pub fn graphics(&self) -> &GameGraphics {
        &self.graphics
    }

    /// Override the background drawn for the current battle frame without
    /// altering battle simulation state or digests.
    pub fn set_background_override(&mut self, background: Option<saito_battle::content::BackgroundId>) {
        self.background_override = background;
    }

    /// Current client-local background override, if set.
    pub fn background_override(&self) -> Option<saito_battle::content::BackgroundId> {
        self.background_override
    }

    /// Practice only. None follows the backdrop. A fixed style changes
    /// only the panel art, preserving the arena and the ongoing round.
    pub fn set_panel_style(&mut self, style: Option<saito_battle::content::BackgroundId>) {
        self.panel_style = style;
    }

    /// Draw from other graphics from the next frame on: the same packs'
    /// in another language (with [`Renderer::set_strings`], its strings).
    /// Nothing the renderer follows over time is touched (the HUD's rolling
    /// numbers and timers are the battle's, not the graphics'), so a swap
    /// mid-battle is no reset. The frame's lookups are checked again
    /// against what is drawn from now.
    pub fn set_graphics(&mut self, graphics: GameGraphics) {
        if self.enhancements.hd_chip_art {
            graphics.prepare_hd_chip_art();
        }
        self.drawings = graphics.drawings();
        self.graphics = graphics;
        self.problems.recheck();
    }

    /// Follow a tick of the battle being shown (call after every tick): each
    /// console's HUD.
    pub fn observe(&mut self, b: &Battle) {
        let local = b.setup.local_side & 1;
        self.hud_state.tick(b, local);
        self.other_hud.tick(b, local ^ 1);
    }

    /// Forget presentation state (a new battle or round starts): the HUDs',
    /// and how far the scenery was ahead of the battle's clock.
    pub fn reset(&mut self) {
        self.real_op_row = None;
        self.tactics_targets.clear();
        self.tactics_layout = crate::tactics::HitLayout::default();
        self.tactics_masks.clear();
        self.tactics_distance_preview = None;
        self.tactics_target_preview = None;
        self.tactics_prompt_preview = None;
        self.tactics_chip_preview = None;
        self.tactics_flash_anchor = None;
        self.hud_state = HudState::default();
        self.other_hud = HudState::default();
        self.scenery = StageClock::default();
        self.drag_overlay = None;
        self.custom_peek = 0;
    }

    /// A frame of a battle held where it stands (a host's menu over it: no
    /// tick steps it): the stage's scenery moves on a frame as the battle's
    /// tick would have moved it, the background's animation and its scroll
    /// (the smooth motion's glide with it) and the panels' own animations,
    /// as the game's own pause shows them; nothing else of the frame moves.
    /// Drawing alone: `b` is read for where its round is, never changed.
    pub fn scenery_frame(&mut self, b: &Battle) {
        self.scenery.step(b);
    }

    /// The clock `b`'s stage is drawn on: its own ([`StageClock::of`]), and
    /// the frames its scenery moved on while it was held.
    pub fn stage_clock(&self, b: &Battle) -> StageClock {
        StageClock::of(b).ahead(self.scenery)
    }

    /// The view a battle is seen from: the local player's console's, whose
    /// camera a shake moves this tick (`camera_doShakeEffect_80301e8`) and
    /// the custom screen's window moves down while it is in.
    pub fn view(b: &Battle) -> View {
        Self::view_for(b, Consoles::One, [None; 2])
    }

    /// The view a frame showing `consoles` sees the battle from: the local
    /// console's, mirrored as it mirrors the field; its camera that of the
    /// console the field is seen through (`seat::field_side`: on a screen
    /// of both where the other player alone chooses, the other's, its
    /// shake the other way, as the mirror shows it).
    pub fn view_for(b: &Battle, consoles: Consoles, layers: Layers) -> View {
        let local = b.setup.local_side & 1;
        let field = crate::seat::field_side(consoles, b);
        let (x, y) = b.consoles[field as usize].camera.jitter;
        let x = if field == local { x } else { -x };
        let layer = layers[field as usize];
        let fade = crate::custom::object_fade(b, layer, field).unwrap_or_default();
        View { camera: (x, y + crate::custom::camera_y(b, layer, field), 0), mirror: local == 1, fade }
    }

    /// The part of a pixel (16.16) the camera's Y is past its whole
    /// pixels: what the projection leaves of the custom screen's slide,
    /// 1.5 pixels a tick (`custom::camera_y`). (A shake's jitter is whole
    /// pixels, and the camera's X has no part of a pixel.) `layers`: each
    /// side's custom screen layer, as `render` takes them.
    /// What a pointer finds on side `side`'s custom screen in the last
    /// frame drawn, with each target's box in the frame's pixels (none
    /// while no screen of its is at rest there: docs/design/custom-screen-actions.md §5).
    pub fn targets(&self, side: u8) -> impl Iterator<Item = (saito_battle::custom::layer::Target, Rect)> + '_ {
        self.targets.iter().filter(move |(s, _, _)| *s == side & 1).map(|&(_, t, r)| (t, r))
    }

    /// The target a pointer at `(x, y)` of the last frame (its pixels) is
    /// on, of side `side`'s custom screen: the first whose box holds it.
    pub fn target_at(&self, side: u8, x: i32, y: i32) -> Option<saito_battle::custom::layer::Target> {
        self.targets(side).find(|(_, r)| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h).map(|(t, _)| t)
    }

    /// Bounding rectangle of `side`'s 5-slot pick column from the last frame
    /// drawn, in frame pixels (none when the screen is absent, sliding, or
    /// showing a form list).
    pub fn column_rect(&self, side: u8) -> Option<Rect> {
        self.column_rect.filter(|&(s, _)| s == side & 1).map(|(_, r)| r)
    }

    /// Bounding rectangle of `target` on `side`'s custom screen in the last
    /// frame drawn, in frame pixels.
    pub fn target_rect(&self, side: u8, target: saito_battle::custom::layer::Target) -> Option<Rect> {
        self.targets(side).find(|&(t, _)| t == target).map(|(_, r)| r)
    }

    /// Show the local pointer's distance while the menu processes its input.
    pub fn set_tactics_distance_preview(&mut self, distance: Option<u8>) {
        self.tactics_distance_preview = distance;
    }

    /// Show the local pointer's target while the menu processes its input.
    pub fn set_tactics_target_preview(&mut self, target: Option<saito_battle::object::ObjectRef>) {
        self.tactics_target_preview = target;
    }

    /// Show the local pointer's OpponentPrompt choice (`0` = Yes, `1` = No) while input catches up.
    pub fn set_tactics_prompt_preview(&mut self, choice: Option<u8>) {
        self.tactics_prompt_preview = choice;
    }

    /// Show the local pointer's inspected chip slot (`0..=2`) while `R` + `LEFT`/`RIGHT` catches up.
    pub fn set_tactics_chip_preview(&mut self, slot: Option<u8>) {
        self.tactics_chip_preview = slot;
    }

    /// Local Tactics choices in the last frame. Only a single console accepts input.
    pub fn tactics_targets(&self) -> &[(crate::tactics::Choice, Rect)] {
        if self.consoles == Consoles::One { &self.tactics_targets } else { &[] }
    }

    /// The local Tactics choice at `(x, y)` in the last frame's pixels.
    /// UI controls win first; on the battlefield, opaque sprite pixels in
    /// front-to-back render order win before falling back to tight bounds.
    pub fn tactics_at(&self, x: i32, y: i32) -> Option<crate::tactics::Choice> {
        if self.consoles != Consoles::One {
            return None;
        }
        let ui_end = self.tactics_layout.field_start.min(self.tactics_targets.len());
        if let Some(&(choice, _)) = self.tactics_targets[..ui_end].iter().find(|&&(_, r)| r.contains(x, y)) {
            return Some(choice);
        }
        if let Some(field) = self.tactics_layout.field_rect && field.contains(x, y) {
            if let Some(mask) = self.tactics_masks.iter().find(|m| m.contains(x, y)) {
                return Some(crate::tactics::Choice::Target(mask.target));
            }
            if let Some(&(choice, _)) = self.tactics_targets[ui_end..].iter().find(|&&(_, r)| r.contains(x, y)) {
                return Some(choice);
            }
        }
        None
    }

    /// Region of the last frame where wheel scrolling pages the local Tactics target list.
    pub fn tactics_scroll_rect(&self) -> Option<Rect> {
        self.tactics_layout.scroll_rect.filter(|_| self.consoles == Consoles::One)
    }

    /// Full viewport bounds of the last frame while an interactive local Tactics menu is drawn.
    pub fn tactics_viewport(&self) -> Option<Rect> {
        self.tactics_layout.viewport.filter(|_| self.consoles == Consoles::One)
    }

    /// Bounding rectangle of the left Tactics window body (`Target` / `Distance`) in last-frame pixels.
    pub fn tactics_menu_rect(&self) -> Option<Rect> {
        self.tactics_layout.menu_rect.filter(|_| self.consoles == Consoles::One)
    }

    /// Clickable single-console operation bar in the last frame's pixels.
    pub fn real_op_row(&self) -> Option<Rect> {
        self.real_op_row.filter(|_| self.consoles == Consoles::One)
    }

    /// Set or clear the translucent drag ghost & drop-target indicator drawn
    /// on top of subsequent frames.
    pub fn set_drag_overlay(&mut self, overlay: Option<crate::custom::DragOverlay>) {
        self.drag_overlay = overlay;
    }

    /// Set the local custom screen's pointer peek scroll (`0..=custom::SLIDE`).
    pub fn set_custom_peek(&mut self, scroll: u32) {
        self.custom_peek = scroll.min(crate::custom::SLIDE);
    }

    pub fn camera_sub(&self, b: &Battle, layers: Layers) -> i32 {
        Self::view_for(b, self.consoles, layers).camera.1 & 0xFFFF
    }

    /// Draw a battle as a frame (`Renderer::frame_size`) with its text items.
    /// `layers`: each side's custom screen layer (`saito_battle::custom::
    /// Layer`), by side, which draws its cursor, its chip window, its
    /// window's counters and sprites, its hover's shade and what it has up
    /// over the chips; a side without one is drawn without them.
    pub fn render(&mut self, b: &Battle, layers: Layers) -> Frame {
        // (The smooth motion: the frame, and where the camera is
        // between whole pixels, the frame again with the field a pixel up;
        // where the gauge's fill ends between whole pixels, the frame again
        // with it a pixel longer. The later drawings' problems and sprite
        // count are the first's.)
        let on = self.motion() && !self.lookups_only;
        let mut frame = self.draw(b, layers, Smooth { on, ..Smooth::default() });
        if !on || frame.pixels.is_empty() {
            return frame;
        }
        let (problems, drawn) = (self.problems.clone(), self.sprite_drawn.clone());
        let camera = self.camera_sub(b, layers);
        if camera != 0 {
            let again = self.draw(b, layers, Smooth { on, lifted: true, ..Smooth::default() });
            frame.lift = Some(Lift { pixels: again.pixels, depth: again.depth, sub: camera });
        }
        // (The gauge is off the HUD while the custom screen's window
        // slides, so a lift and a nudge never meet; were they to, the gauge
        // would show at its whole pixels on the lifted rows.)
        let sub = crate::hud::gauge_sub(b, &self.hud_state, self.custom_gauge);
        if sub != 0 {
            let again = self.draw(b, layers, Smooth { on, nudged: true, ..Smooth::default() });
            frame.nudge = Some(Nudge { pixels: again.pixels, depth: again.depth, sub });
        }
        (self.problems, self.sprite_drawn) = (problems, drawn);
        frame
    }

    /// Keep a hovered Tactics target on one continuous 31-frame fade cycle
    /// while the underlying direction pulses catch up (preventing a second
    /// white flash when `tick_tactics` resets `target_shader` on arrival).
    fn update_tactics_flash_override(
        anchor: &mut Option<(saito_battle::object::ObjectRef, u16)>,
        b: &Battle,
        local: usize,
        preview: Option<saito_battle::object::ObjectRef>,
    ) -> Option<(saito_battle::object::ObjectRef, u16)> {
        let Some(st) = b
            .tactics
            .as_ref()
            .map(|t| &t.sides[local])
            .filter(|st| st.phase == saito_battle::tactics::TacticsPhase::Target)
        else {
            *anchor = None;
            return None;
        };
        let actual = st.highlighted_target()?;
        let preview = preview.filter(|r| st.targets.contains(r));
        let displayed = preview.unwrap_or(actual);
        match *anchor {
            Some((anchored, _)) if anchored == displayed => {}
            Some(_) => {
                *anchor = preview.map(|r| (r, st.elapsed_ticks));
            }
            None => {
                if let Some(r) = preview.filter(|&r| r != actual) {
                    *anchor = Some((r, st.elapsed_ticks));
                }
            }
        }
        let (target, start_tick) = (*anchor)?;
        let rem = u32::from(st.elapsed_ticks.saturating_sub(start_tick)) % 31;
        let level = if rem == 30 { 31 } else { 30 - rem };
        Some((target, level as u16 * 0x0421))
    }

    /// Draw a battle as a frame with its text items, its motion as `smooth`
    /// says.
    fn draw(&mut self, b: &Battle, screen_layers: Layers, smooth: Smooth) -> Frame {
        self.problems.known.clear();
        self.problems.marks.clear();
        self.targets.clear();
        self.column_rect = None;
        self.real_op_row = None;
        self.tactics_targets.clear();
        self.tactics_layout = crate::tactics::HitLayout::default();
        self.tactics_masks.clear();
        // (Every layer as large as the frame; what is drawn on the
        // original's screen in the middle of it, the background on to all
        // four edges, the HUD's pieces each where it keeps to: `hud::draw`,
        // `custom::draw`.)
        let size = self.frame_size();
        let layers = [
            &mut self.background,
            &mut self.field,
            &mut self.hud,
            &mut self.names,
            &mut self.hud_right,
            &mut self.names_right,
            &mut self.dialogue,
            &mut self.scratch,
            &mut self.scratch_names,
        ];
        for layer in layers {
            layer.set_size(size);
            layer.keep_to(compose::Anchor::CENTER);
        }
        // (The graphics for this frame: the layers and the problems are the
        // renderer's own fields, written while these are read.)
        let mut graphics = self.graphics.view();
        graphics.set_version(self.console_version);
        graphics.set_exe3_hud_style(self.enhancements.exe3_hud_style);
        let mut view = Self::view_for(b, self.consoles, screen_layers);
        if self.enhancements.reduce_flashes {
            view.fade = soften_flash(view.fade);
        }
        // (The background is its own game's, another game's too (the
        // background pool's), or where that game's isn't here, the stage's own;
        // the field, the game's: `FieldArt`.)
        let shown = self
            .background_override
            .filter(|&id| b.content.is_own_background(id) || graphics.background(&b.content, id).is_some())
            .unwrap_or_else(|| graphics.round_background(&b.content, &b.setup.settings));
        let background = crate::lookups::background(&graphics, &b.content, shown, &mut self.problems);
        // (The background, behind everything, where the caller asks.)
        if background.is_some()
            && !self.problems.marking.is_empty()
            && let Some(name) = crate::graphics::name(&b.content, saito_content_api::AssetKind::Background, shown.0)
        {
            let what = format!("background:{name}");
            if self.problems.wants(&what) {
                self.problems.mark([0, 0, compose::WIDTH as i32, compose::HEIGHT as i32], what);
            }
        }
        let draw = !self.lookups_only;
        // (A flash fills the stage's palettes with its white through a
        // palette transform's slot, and a dimming is one of the fade
        // system's transforms: where the game's flash comes before the
        // fades, EXE5's and EXE4's, its white is the stage's palettes, which
        // a background's palette shift shifts, a dimming darkens a quarter
        // down and a transformation's fade takes to black (EXE4's
        // JunkSoul's change's flash, 0x080EBB50: black until the fade
        // lifts); where it comes after, EXE6's, the white stands.)
        let flash = if self.enhancements.reduce_flashes { None } else { objects::palette_flash(b) };
        let flash_order = b.content.rules().effects.palette_flash_order;
        // EXE3's additive pulse (`PulseAdd`, variant 0, slot 17) always runs
        // after subtractive dimming (slot 15), leaving variant 1 and strobe
        // flashes governed by `palette_flash_order`.
        let is_pulse_add = matches!(flash, Some(objects::ActivePaletteFlash::Stage(Fade::AddWhite(_))));
        let flashed = flash.is_some() && !is_pulse_add && flash_order == PaletteFlashOrder::BeforeFades;
        let flash_before = if flashed { flash.unwrap().stage_fade() } else { Fade::None };
        let pre_flash_dim = if is_pulse_add { subtractive_dim_fade(b) } else { Fade::None };
        let tournament = b.tournament_intro;
        let clock = self.stage_clock(b);
        let stage = draw.then(|| {
            let panels = self.panel_style.and_then(|id| graphics.panel_style(&b.content, id));
            Stage::with_panels(&graphics, &b.content, background, panels, clock, flash_before, pre_flash_dim)
        });
        match &stage {
            Some(stage) => {
                self.background.clear();
                if !tournament.is_some_and(|t| t.hides_background()) {
                    stage.draw_background(&mut self.background);
                    if let Some(t) = tournament {
                        let bg_fade = t.background_fade_level();
                        if bg_fade > 0 {
                            let fade = Fade::Black(bg_fade);
                            for px in &mut self.background.pixels {
                                if *px != compose::CLEAR {
                                    *px = compose::apply_fade(*px, fade);
                                }
                            }
                        }
                    }
                }
                self.field.clear();
                if !tournament.is_some_and(|t| t.hides_panels()) {
                    // (The lifted drawing's field a pixel up: `Lift`.)
                    let field_view = match smooth.lifted {
                        true => View { camera: (view.camera.0, view.camera.1 + 0x10000, view.camera.2), ..view },
                        false => view,
                    };
                    stage.draw_field(b, &mut self.field, b.setup.local_side, &field_view, &mut self.problems);
                }
            }
            None => crate::stage::field_lookups(b, &graphics, b.setup.local_side, &mut self.problems),
        }
        let both = self.consoles == Consoles::Both;
        for layer in [&mut self.hud, &mut self.names, &mut self.dialogue, &mut self.scratch, &mut self.scratch_names, &mut self.hud_right, &mut self.names_right] {
            layer.drawn = draw;
        }
        self.hud.clear();
        self.names.clear();
        self.names.priority = 0;
        self.dialogue.clear();
        if both {
            self.hud_right.clear();
            self.names_right.clear();
            self.names_right.priority = 0;
        }
        // (The local player's custom screen and chatbox: the game's.)
        let local = b.setup.local_side as usize & 1;
        let own_game = graphics.bundle();
        // Graphics with no lettering in the language shown (Chinese: every
        // pack has English's and Japanese's) is drawn in its own
        // (`Bundle::for_language`): its pictures with words are that
        // language's, and so are its fonts, which lack most of the shown
        // language's characters. Without the sharp text the frame then lays
        // the strings out as the sharp text does, in boxes as wide as the
        // text, and draws them into the frame in pixel fonts (`pixeltext`):
        // the frame still carries all its text.
        let shown = self.strings.as_ref().map_or(saito_content::locale::OWN, |s| s.language.as_str());
        let e = self.enhancements;
        let stand_in = !e.text && own_game.hud.language() != shown;
        if stand_in && self.stand_in.is_none() {
            self.stand_in = crate::pixeltext::PixelText::new(crate::vfont::Cut::of(shown)).map(std::cell::RefCell::new);
        }
        let pixels = self.stand_in.as_ref().filter(|_| stand_in);
        if let Some(p) = pixels {
            p.borrow_mut().use_pack(&own_game.hud);
        }
        // (The font goes with the sharp HUD too, whose lettering fonts are
        // its cut's; it takes strings only with the sharp text.)
        let mut text = TextSink::new(e, self.font.as_deref())
            .measuring(self.measure.as_ref())
            .with_pixels(pixels)
            .with_language(self.strings.as_deref())
            .with_player_names(Some(&self.player_names));
        // (The consoles whose pieces the frame draws, each with its HUD's
        // state: the local one's, and on a screen of both the other's.)
        let seats = Seat::of(self.consoles, b);
        // (Each one's emblem, for its custom screen: the navi the screen is
        // for, which a switch on it changes, `sub_802812C`.)
        let emblems: Vec<(saito_assets::Tiles, saito_assets::Palette)> = seats
            .iter()
            .map(|seat| {
                let side = seat.side as usize & 1;
                let navi = b.custom.sides[side].screen.as_ref().map_or(b.stats[side].navi, |s| crate::custom::screen_navi(b, seat.side, s));
                let emblem = crate::lookups::emblem(&own_game.custom, &b.content, navi, &mut self.problems);
                (crate::custom::emblem_sprite(emblem), emblem.map_or([0; 16], |e| e.palette))
            })
            .collect();
        // (A chatbox the custom screen or EXE4.5 Tactics runs: the left player's,
        // else the right's, as its console draws it: it spans the screen.)
        let show_tactics = b.tactics.is_some() && !self.hide_tactics;
        let chatbox = seats
            .iter()
            .filter(|s| s.shows != Shows::Nothing)
            .find_map(|s| {
                crate::chatbox::prepare(b, screen_layers[s.side as usize & 1], s.side, own_game, &graphics, &text, &mut self.problems)
                    .or_else(|| {
                        if !show_tactics {
                            return None;
                        }
                        crate::chatbox::prepare_tactics(b, s.side, own_game, &graphics, &text, &mut self.problems)
                    })
            });
        let huds = (&self.hud_state, &self.other_hud);
        let hud_of = |seat: Seat| if seat.side == local as u8 { huds.0 } else { huds.1 };
        // (The glyphs the banners' and the telops' loads made of each
        // other's tiles, which the sprites below borrow; each console's.)
        let shared: Vec<_> = seats.iter().map(|&seat| crate::hud::shared_glyphs(b, own_game, &graphics, hud_of(seat), seat, &text, &mut self.problems)).collect();
        let mut list = SpriteList::default();
        // (On a screen of both, what either player sees.)
        let viewers: Vec<u8> = seats.iter().map(|s| s.side).collect();
        let local_target_preview = if self.consoles == Consoles::One { self.tactics_target_preview } else { None };
        let tactics_flash_override = if !both && show_tactics && draw {
            Self::update_tactics_flash_override(&mut self.tactics_flash_anchor, b, local, local_target_preview)
        } else {
            if !show_tactics || both {
                self.tactics_flash_anchor = None;
            }
            None
        };
        let collect_masks = !both && show_tactics && draw && !tournament.is_some_and(|t| t.hides_hud());
        self.sprite_drawn = objects::queue_objects_with_masks(
            b,
            &graphics,
            &view,
            &viewers,
            size,
            &mut list,
            &mut self.problems,
            !draw,
            self.enhancements,
            tactics_flash_override,
            collect_masks.then_some(&mut self.tactics_masks),
        );
        let mut targets = Vec::new();
        let mut raw_column: Option<(u8, Rect)> = None;
        let mut pending_panels: Vec<crate::custom::PendingCustomPanel> = Vec::new();
        if !tournament.is_some_and(|t| t.hides_hud()) {
            for (k, &seat) in seats.iter().enumerate() {
                if seat.shows == Shows::Nothing {
                    continue;
                }
                let mark = text.mark();
                let (hud, names) = if seat.mirrored() { (&mut self.hud_right, &mut self.names_right) } else { (&mut self.hud, &mut self.names) };
                let (emblem, emblem_palette) = &emblems[k];
                let scratch = (&mut self.scratch, &mut self.scratch_names);
                // (The sprites' fade of its console: on the right of a screen of
                // both its own, the frame's being the field's console's.)
                let screen_layer = screen_layers[seat.side as usize & 1];
                let sprite_fade = if flash == Some(objects::ActivePaletteFlash::FullWhite) { Fade::White(16) } else { crate::custom::sprite_fade(b, screen_layer, seat.side).unwrap_or_default() };
                let sprite_fade = if self.enhancements.reduce_flashes { soften_flash(sprite_fade) } else { sprite_fade };
                // (Kept to its part of a screen of both, where not all of it:
                // `Seat::clip`.)
                let clip = seat.clip(b, screen_layers, &seats, size);
                list.clip = clip;
                let peek = if !seat.mirrored() && seat.side as usize == local { self.custom_peek } else { 0 };
                let (found, col, panel) = crate::custom::draw(b, screen_layer, own_game, &graphics, emblem, *emblem_palette, (seat, sprite_fade, peek), smooth, (&mut *hud, &mut *names), scratch, &mut list, &mut text, &mut self.problems);
                if let Some(mut panel) = panel {
                    panel.clip_x = clip.map(|[a, b]| [a as i32, b as i32]);
                    pending_panels.push(panel);
                }
                targets.extend(found.into_iter().map(|(t, r)| (seat.side, t, r)));
                if let Some(col_rect) = col {
                    raw_column = Some((seat.side, col_rect));
                }
                crate::hud::draw(b, own_game, &graphics, hud_of(seat), &shared[k], (seat, &view, screen_layer, peek), self.custom_gauge, smooth, (&mut *hud, &mut self.scratch), &mut list, &mut text, &mut self.problems);
                self.real_op_row = crate::hud::real_op::draw(b, &own_game.hud, seat, hud_of(seat), (&mut *hud, &mut *names), &mut list, &mut text, &mut self.problems);
                if show_tactics {
                    let previews = crate::tactics::Previews {
                        distance: self.tactics_distance_preview,
                        target: local_target_preview,
                        prompt: self.tactics_prompt_preview,
                        chip: self.tactics_chip_preview,
                    };
                    crate::tactics::draw(b, own_game, &graphics, seat, previews, &view, &mut *hud, &mut self.dialogue, &mut list, &mut text, &mut self.problems);
                }
                list.clip = None;
                if let Some([x0, x1]) = clip {
                    hud.keep_columns(x0 as i32..x1 as i32);
                    names.keep_columns(x0 as i32..x1 as i32);
                    // (The frame's columns, all its rows, on the original's
                    // screen where each item is laid out.)
                    let kept = Rect::new(x0 as i32, 0, (x1 - x0) as i32, size.height as i32);
                    for (_, item) in text.since(mark) {
                        let (ox, oy) = size.origin(item.anchor);
                        item.clip = item.clip.intersect(kept.offset(-ox, -oy));
                    }
                }
                // (The right one's own HUD layer and BG0.)
                if seat.mirrored() {
                    for (plane, _) in text.since(mark) {
                        *plane = match *plane {
                            Plane::Hud => Plane::OtherHud,
                            Plane::Bg0 => Plane::OtherBg0,
                            p => p,
                        };
                    }
                }
            }
        }
        // (While both players' screens are each in its half: C1, and both
        // windows sliding in or out together.)
        if seats.iter().all(|s| s.shows == Shows::Half) {
            crate::hud::time_between(b, own_game, (&mut self.hud, &mut self.names), &mut text, &mut self.problems);
        }
        // (The chatbox with the field, both ways.)
        if let Some(c) = chatbox.as_ref().filter(|_| draw) {
            (list.anchor, text.anchor) = (compose::Anchor::CENTER, compose::Anchor::CENTER);
            crate::chatbox::draw(c, own_game, &mut self.dialogue, &mut list, &mut text);
        }
        let Some(stage) = stage else {
            note_missing_strings(&mut text, &mut self.problems);
            return Frame::default();
        };
        // (Each console's HUD layer shaken as its console shakes it: the
        // right one's the other way, as the mirror shows it.)
        let (jx, jy) = crate::custom::hud_jitter(b, screen_layers[local], local as u8);
        if !both && show_tactics && !tournament.is_some_and(|t| t.hides_hud())
            && own_game.hud.tactics.as_ref().is_some_and(|gfx| !gfx.is_empty())
        {
            self.tactics_layout = crate::tactics::hit_boxes(
                b,
                &own_game.hud,
                &view,
                size,
                (jx, jy),
                local_target_preview,
                self.tactics_chip_preview,
                &self.tactics_masks,
                &mut self.tactics_targets,
            );
        }
        self.hud.shift(-jx, -jy);
        let (bx, by) = size.origin(compose::Anchor::BOTTOM);
        self.real_op_row = self.real_op_row.map(|r| r.offset(bx - jx, by - jy));
        // (The window's places in the frame: from its anchor, shaken as the
        // HUD layer is.)
        let (ox, oy) = size.origin(compose::Anchor::TOP_LEFT);
        self.targets = targets.into_iter().map(|(side, t, r)| (side, t, r.offset(ox - jx, oy - jy))).collect();
        self.column_rect = raw_column.map(|(side, r)| (side, r.offset(ox - jx, oy - jy)));
        let (rx, ry) = if both { crate::custom::hud_jitter(b, screen_layers[local ^ 1], local as u8 ^ 1) } else { (0, 0) };
        self.hud_right.shift(rx, -ry);
        // (The HUD's BG3 is the game's priority: EXE4's 0 covers the HP
        // numbers' priority 1 where the custom screen is.)
        self.hud.priority = own_game.hud.layout.hud_priority;
        self.hud_right.priority = own_game.hud.layout.hud_priority;
        let (mut parts, tags, fines) = list.into_placed_parts();
        if tournament.is_some_and(|t| t.green_hologram_sprites()) {
            // EXE4 tournament intro (`B4WE 0x0800FCFC` + `0x0800FD80` + `0x080E1C30`):
            // render combatant Navis as frozen solid hologram silhouettes (default pure
            // neon green, or the configured preset/custom color) without ground shadows.
            let hologram_palette = self.enhancements.tournament_intro_color.to_palette();
            for p in &mut parts {
                if p.priority >= 3 {
                    p.height = 0;
                } else {
                    p.palette = hologram_palette;
                    p.alpha = None;
                    p.fade = None;
                }
            }
        }
        let backdrop = if tournament.is_some_and(|t| t.hides_background()) {
            0x0000
        } else if let Some(t) = tournament {
            let bg_fade = t.background_fade_level();
            if bg_fade > 0 { compose::apply_fade(stage.palettes[0][0], Fade::Black(bg_fade)) } else { stage.palettes[0][0] }
        } else {
            stage.palettes[0][0]
        };
        let scene = &stage;
        // The transformation's fade takes every background palette, a
        // dimming's the stage's; the custom screen's Beast Out the stage's
        // and the HUD's, its other fades the stage's (a dark chip's second
        // the HUD's).
        let transform = layer_fade(b);
        // (The custom screen's fades of the field and the sprites the
        // console's the field is seen through, each HUD layer's its own
        // console's.)
        let field = crate::seat::field_side(self.consoles, b);
        let field_layer = screen_layers[field as usize & 1];
        let custom = crate::custom::fade(b, field_layer, field).unwrap_or_default();
        let custom_hud = crate::custom::hud_fade(b, screen_layers[local], local as u8).unwrap_or_default();
        let other_custom_hud = crate::custom::hud_fade(b, screen_layers[local ^ 1], local as u8 ^ 1).unwrap_or_default();
        let stage = if flashed {
            // (The fade system's first record, a transformation's or a
            // dimming's: its slots come after the flash's.)
            if transform != Fade::None { transform } else { dim_fade(b) }
        } else if let Some(flash_fade) = flash.map(objects::ActivePaletteFlash::stage_fade) {
            flash_fade
        } else if transform != Fade::None {
            transform
        } else if custom != Fade::None {
            custom
        } else {
            dim_fade(b)
        };
        // (The flash takes the palette transform the transformation's fade
        // uses: on its frames the HUD's palettes are the flash's, which
        // leaves them be in variant 0: as the transformation's fade left
        // them, black through a form change. A Japanese console's chip
        // window shows there, drawn black over the white stage.)
        let full_white = flash == Some(objects::ActivePaletteFlash::FullWhite);
        let hud_fade_of = |custom_hud: Fade| match full_white {
            true => Fade::White(16),
            false if transform != Fade::None => transform,
            false => custom_hud,
        };
        let (hud, other_hud) = (hud_fade_of(custom_hud), hud_fade_of(other_custom_hud));
        // (The custom screen's fades of palettes 0-13 and 9-13 leave the
        // HUD's 14 and 15: the flash's, the transformation's and the custom
        // screen's white, which takes every palette, reach them.)
        let past_ranged_of = |side: u8| match full_white {
            true => Fade::White(16),
            false if transform != Fade::None => transform,
            false => crate::custom::sprite_fade(b, screen_layers[side as usize & 1], side).unwrap_or_default(),
        };
        let (hud_past_ranged, other_hud_past_ranged) = (past_ranged_of(local as u8), past_ranged_of(local as u8 ^ 1));
        let sprites = if full_white { Fade::White(16) } else { crate::custom::sprite_fade(b, field_layer, field).unwrap_or_default() };
        // (The chatbox's palette is past every ranged fade's palettes: a
        // dimming's 0-8, the custom screen's 0-13 and 9-13, the two-layer
        // flash's 0-14. The fades of every palette reach it: the
        // transformation's, and the custom screen's white.)
        let dialogue = if transform != Fade::None { transform } else { crate::custom::sprite_fade(b, field_layer, field).unwrap_or_default() };
        let mut fades = Fades { stage, hud, hud_past_ranged, other_hud, other_hud_past_ranged, dialogue, sprites, screen: screen_fade(b) };
        if let Some(level) = tournament.and_then(|t| t.flash_whiten_level()) {
            // EXE4 `0x080E1972`: `BLDCNT = 0x0094` whitens panels (`BG2`) and
            // sprites (`OBJ`) from `BLDY = 15` down to `0` over 16 ticks.
            let whiten = Fade::White(level);
            fades.stage = whiten;
            fades.sprites = whiten;
        }
        if self.enhancements.reduce_flashes {
            fades = Fades {
                stage: soften_flash(fades.stage),
                hud: soften_flash(fades.hud),
                hud_past_ranged: soften_flash(fades.hud_past_ranged),
                other_hud: soften_flash(fades.other_hud),
                other_hud_past_ranged: soften_flash(fades.other_hud_past_ranged),
                dialogue: soften_flash(fades.dialogue),
                sprites: soften_flash(fades.sprites),
                screen: soften_flash(fades.screen),
            };
        }
        let layers: Vec<&Layer> = match both {
            true => vec![&self.dialogue, &self.names, &self.names_right, &self.hud, &self.hud_right, &self.field, &self.background],
            false => vec![&self.dialogue, &self.names, &self.hud, &self.field, &self.background],
        };
        // (The squashed and turned sprites, and those whose true places
        // are between the frame's pixels, at the output's resolution, in
        // the smooth motion: left out of the frame, their places
        // in the order kept.)
        let smooth_sprites = smooth.on && !tournament.is_some_and(|t| t.hides_background());
        let overlays: Vec<(usize, Overlay)> = match smooth_sprites {
            true => parts
                .iter()
                .enumerate()
                .filter_map(|(i, p)| Some((i, Overlay::of(p, size, compose::sprite_depth(p.priority, i), [p.fade.unwrap_or(fades.sprites), fades.screen], fines[i])?)))
                .collect(),
            false => Vec::new(),
        };
        let (mut pixels, depth) = if overlays.is_empty() {
            compose::compose_sized(size, backdrop, &layers, &parts, fades)
        } else {
            let mut kept = parts.clone();
            for &(i, _) in &overlays {
                kept[i] = SpritePart { height: 0, ..kept[i].clone() };
            }
            compose::compose_sized(size, backdrop, &layers, &kept, fades)
        };
        if let Some(ti) = tournament {
            let color = self.enhancements.tournament_intro_color.to_bgr555();
            apply_tournament_overlay(&mut self.tournament_schedule, ti, color, size, &mut pixels);
        }
        let overlays = overlays.into_iter().map(|(_, o)| o).collect();
        // Each item's depth and fades: its layer's (the HUD layer's moved
        // with its shake), or its sprite parts' (an item whose parts the
        // sprite limit dropped isn't drawn); and its place in the frame,
        // where what keeps to its anchor goes (a sprite's item, its parts').
        note_missing_strings(&mut text, &mut self.problems);
        let text: Vec<crate::textlayer::TextItem> = text
            .into_items()
            .into_iter()
            .filter_map(|(plane, mut item)| {
                let (depth, fade) = match plane {
                    Plane::Hud => {
                        item.rect = item.rect.offset(-jx, -jy);
                        item.clip = item.clip.offset(-jx, -jy);
                        (compose::layer_depth(&self.hud), if item.past_ranged { fades.hud_past_ranged } else { fades.hud })
                    }
                    Plane::OtherHud => {
                        item.rect = item.rect.offset(rx, -ry);
                        item.clip = item.clip.offset(rx, -ry);
                        (compose::layer_depth(&self.hud_right), if item.past_ranged { fades.other_hud_past_ranged } else { fades.other_hud })
                    }
                    Plane::Bg0 => (compose::layer_depth(&self.names), fades.hud),
                    Plane::OtherBg0 => (compose::layer_depth(&self.names_right), fades.other_hud),
                    Plane::Sprite(tag) => {
                        let i = tags.iter().position(|&t| t == Some(tag))?;
                        item.anchor = parts[i].anchor;
                        (compose::sprite_depth(parts[i].priority, i), parts[i].fade.unwrap_or(fades.sprites))
                    }
                };
                item.depth = depth;
                item.fades = [fade, fades.screen];
                Some(item.placed(size))
            })
            .collect();
        // (The background between the whole pixels the frame shows, for the
        // output to glide: a scroll by sixteenths of a pixel a frame shows
        // a step every few frames otherwise.)
        let glide = (self.motion() && scene.background_sub() != (0, 0) && !tournament.is_some_and(|t| t.hides_background())).then(|| {
            let bg_black = tournament.map_or(Fade::None, |t| {
                let lv = t.background_fade_level();
                if lv > 0 { Fade::Black(lv) } else { Fade::None }
            });
            let color = |c: u16| compose::apply_fade(compose::apply_fade(compose::apply_fade(c, bg_black), fades.stage), fades.screen);
            let (ox, oy) = self.background.origin();
            let width = size.width + 1;
            let pixels = scene.draw_background_wide((-ox, -oy), (width, size.height + 1), scene.palettes[0][0], color);
            Glide { pixels, width, sub: scene.background_sub(), depth: compose::layer_depth(&self.background) }
        });
        let custom_panels: Vec<crate::custom::CustomPanel> = pending_panels
            .into_iter()
            .map(|p| {
                let (jitter, depth_key) = if p.right_aligned {
                    ((rx, -ry), compose::layer_depth(&self.hud_right))
                } else {
                    ((-jx, -jy), compose::layer_depth(&self.hud))
                };
                p.finalize(fades, jitter, depth_key)
            })
            .collect();
        let has_text = !text.is_empty() || custom_panels.iter().any(|p| !p.text.is_empty());
        let drawings = has_text.then(|| self.drawings.clone());
        let mut frame = Frame { size, pixels, depth, text, glide, nudge: None, lift: None, overlays, drawings, custom_panels, drag: None };
        if let Some(p) = self.stand_in.as_ref().filter(|_| stand_in) {
            p.borrow_mut().draw(&mut frame);
        }
        if draw
            && let Some(overlay) = self.drag_overlay
            && !smooth.lifted
            && !smooth.nudged
        {
            frame.drag = Some(crate::custom::prepare_drag_overlay(overlay, b, &graphics));
        }
        frame
    }
}

/// Draw EXE4's tournament hologram-grid wireframe and HBlank scanline laser
/// window mask onto the composed BGR555 frame (`B4WE 0x080E191C..0x080E1F62`).
fn apply_tournament_overlay(
    cache: &mut Option<(u32, saito_battle::kinds::intro::ScanlineSchedule)>,
    ti: saito_battle::kinds::intro::TournamentIntro,
    color: u16,
    size: compose::Size,
    pixels: &mut [u16],
) {
    use saito_battle::kinds::intro::{
        GRID_H_ROWS, GRID_V_COLS, SCANLINE_Y_MAX, SCANLINE_Y_MIN, ScanlineWindow, TournamentPhase,
    };

    let (ox, oy) = size.origin(compose::Anchor::CENTER);
    let w = size.width as i32;
    let h = size.height as i32;

    // Measure hologram sprite vertical bounds before drawing the wireframe grid
    // (whose bottom line sits at `orig_y = 152 == SCANLINE_Y_MAX`). Tall Navis
    // starting on the top row (e.g. EXE4.5) can extend above `orig_y = 40`;
    // expand the scanline band only as far as needed so standard battles stay
    // on the exact original `40..152` range.
    let mut scanline_y_min = SCANLINE_Y_MIN as i32;
    let mut scanline_y_max = SCANLINE_Y_MAX as i32;
    if ti.phase == TournamentPhase::Scanlines {
        let top_limit = (oy + SCANLINE_Y_MIN as i32).clamp(0, h) as usize;
        for fy in 0..top_limit {
            let row = &pixels[fy * size.width..(fy + 1) * size.width];
            if row.iter().any(|&px| px != 0x0000) {
                scanline_y_min = fy as i32 - oy;
                break;
            }
        }
        let bottom_start = (oy + SCANLINE_Y_MAX as i32).clamp(0, h) as usize;
        for fy in (bottom_start..size.height).rev() {
            let row = &pixels[fy * size.width..(fy + 1) * size.width];
            if row.iter().any(|&px| px != 0x0000) {
                scanline_y_max = fy as i32 - oy + 1;
                break;
            }
        }
    }

    // 1. Wireframe hologram grid (`BG3`, priority 0): 5 horizontal panel rows
    //    spanning the viewport width + 5 vertical panel column dividers.
    if ti.grid_visible() {
        for &orig_y in &GRID_H_ROWS {
            let fy = oy + orig_y;
            if (0..h).contains(&fy) {
                let row_start = (fy as usize) * size.width;
                pixels[row_start..row_start + size.width].fill(color);
            }
        }
        for (col_idx, &(orig_x, _, _)) in GRID_V_COLS.iter().enumerate() {
            let fx = ox + orig_x;
            if !(0..w).contains(&fx) {
                continue;
            }
            let fx_u = fx as usize;
            // In tall/fill viewports, extend top/bottom laser beams to the
            // viewport edges while tile rows 0 or 19 are lit during `Grid`.
            if ti.phase == TournamentPhase::Grid && ti.vertical_tile_lit(col_idx, 0) && oy > 0 {
                for fy in 0..oy.min(h) {
                    pixels[(fy as usize) * size.width + fx_u] = color;
                }
            }
            for tile_row in 0..20 {
                if !ti.vertical_tile_lit(col_idx, tile_row) {
                    continue;
                }
                let y0 = oy + tile_row * 8;
                for dy in 0..8 {
                    let fy = y0 + dy;
                    if (0..h).contains(&fy) {
                        pixels[(fy as usize) * size.width + fx_u] = color;
                    }
                }
            }
            if ti.phase == TournamentPhase::Grid && ti.vertical_tile_lit(col_idx, 19) && oy + 160 < h {
                for fy in (oy + 160).max(0)..h {
                    pixels[(fy as usize) * size.width + fx_u] = color;
                }
            }
        }
    }

    // 2. HBlank scanline laser bar & reveal mask (`WIN0`/`WIN1`/`WINOUT`).
    if ti.phase == TournamentPhase::FadeIn {
        pixels.fill(0x0000);
    } else if ti.phase == TournamentPhase::Scanlines {
        let schedule = match cache.as_ref() {
            Some((seed, sched))
                if *seed == ti.seed
                    && sched.y_min == scanline_y_min
                    && sched.y_max() == scanline_y_max =>
            {
                sched
            }
            _ => {
                let sched = ti.scanline_schedule_for_range(scanline_y_min, scanline_y_max);
                &cache.insert((ti.seed, sched)).1
            }
        };
        for fy in 0..size.height {
            let orig_y = fy as i32 - oy;
            let row = &mut pixels[fy * size.width..(fy + 1) * size.width];
            match ti.scanline_window(schedule, orig_y, w) {
                ScanlineWindow::Hidden => row.fill(0x0000),
                ScanlineWindow::Revealed => {}
                ScanlineWindow::Sweeping { bar_start, bar_end, revealed_start, revealed_end } => {
                    for (fx, px) in row.iter_mut().enumerate() {
                        let x = fx as i32;
                        if x >= bar_start && x < bar_end {
                            *px = color;
                        } else if !(x >= revealed_start && x < revealed_end) {
                            *px = 0x0000;
                        }
                    }
                }
            }
        }
    }
}

/// Pure neon-green BGR555 color (`0x03E0` = RGB(0, 31, 0)) used by EXE4's
/// tournament hologram-grid battle intro (`B4WE 0x080E1C30`).
const TOURNAMENT_GREEN: u16 = 0x03E0;

/// Note what the frame asked of the player's language's strings table that
/// it doesn't have.
fn note_missing_strings(text: &mut TextSink, problems: &mut Problems) {
    if let Some(lang) = text.strings.language() {
        let lang = lang.to_string();
        for what in text.strings.take_missing() {
            problems.note(format!("the {lang} strings table has no {what}: shown in the content's own"));
        }
    }
}

/// A dimming (`object_dimScreen`, `object_undimScreen`: fade modes 0x3C
/// and 0x38) darkens the first nine background palettes, the stage's, by a
/// sixteenth for every 0x10 of the fade's level: a quarter when dimmed.
/// The HUD's palettes and the sprites keep their colors. The Gregar and
/// Falzar chips' black-out (modes 0x88 and 0x84) darkens the same palettes
/// all the way.
pub fn dim_fade(b: &Battle) -> Fade {
    if !matches!(b.fade.mode, FadeMode::Dim | FadeMode::Undim | FadeMode::BlackOut | FadeMode::BlackOutBack) {
        return Fade::None;
    }
    Fade::Black((b.fade.level >> 4).min(16) as u8)
}

/// EXE3's dimming (EffectObj 0x08 variant 1, slot 15, `A3XE 0x080EE86A`)
/// uses saturated RGB555 channel subtraction (`0..=8` at full dim `0x40`)
/// before slot 17's additive pulse flash runs.
fn subtractive_dim_fade(b: &Battle) -> Fade {
    match b.fade.mode {
        FadeMode::Dim | FadeMode::Undim => {
            let level = (b.fade.level >> 3).min(8) as u8;
            if level == 0 { Fade::None } else { Fade::SubBlack(level) }
        }
        FadeMode::BlackOut | FadeMode::BlackOutBack => {
            let level = (b.fade.level >> 3).min(31) as u8;
            if level == 0 { Fade::None } else { Fade::SubBlack(level) }
        }
        _ => Fade::None,
    }
}

/// The transformation sequencer fades the tile layers (not the sprites)
/// out to black while the navis change form, and back in (a palette flash
/// takes its place: `objects::palette_flash`). The same two fades started
/// outside the sequencer (`battle.screen_fade`: EXE5's dark MegaMan's last
/// stand, his action 0x30) are drawn by the fade's own record: out as it
/// runs and black until the fade back in, which clears as it runs.
pub fn layer_fade(b: &Battle) -> Fade {
    let left = shown_remaining(b);
    match b.transform_seq.state {
        SequencerState::Transform { phase: TransformPhase::FadeOut, started: true } => Fade::Black(16u8.saturating_sub(left)),
        SequencerState::Transform { phase: TransformPhase::Change, .. } => Fade::Black(16),
        SequencerState::Transform { phase: TransformPhase::FadeIn, started } => Fade::Black(if started { left.min(16) } else { 16 }),
        _ => match b.fade.mode {
            FadeMode::TransformOut => Fade::Black(16u8.saturating_sub(left)),
            FadeMode::TransformIn if b.fade.active() => Fade::Black(left.min(16)),
            _ => Fade::None,
        },
    }
}

/// What the screen shows of the running fade: its steps left as a fade
/// that ends at its target counts them. A game whose fade toward clear ends
/// a step later (`effects.fade_clear`'s `past_target`: EXE4's) steps through
/// the same levels on the same frames and holds the clear screen that step
/// more: drawn alike.
fn shown_remaining(b: &Battle) -> u8 {
    b.fade.remaining(saito_battle::content::FadeClear::AtTarget)
}

/// The screen fade: the battle fades in while the intro's fade runs
/// (`Fade::TICKS` frames) and fades out to black at the end. The screen
/// shows the fade one frame late (it is applied to the palettes at the
/// next vblank).
pub fn screen_fade(b: &Battle) -> Fade {
    if let Some(ti) = b.tournament_intro {
        if ti.phase == saito_battle::kinds::intro::TournamentPhase::FadeIn {
            return Fade::Black(16);
        }
        if b.round.mode != mode::FADE_OUT && b.round.top != saito_battle::battle::top::END {
            return Fade::None;
        }
    }
    let total = saito_battle::battle::Fade::TICKS as u32;
    let left = (shown_remaining(b) as u32 + 1).min(total);
    if b.round.intro_bits & 0x01 == 0 {
        // Every battle fades in from black, as an EXE5 console shows it (its
        // `sub_80E0684` counterpart, 0x080E0698, tests an open-bus value,
        // never a first battle): EXE6's and EXE4's first battle of a set
        // faded in from white, a flash saito leaves out (the user: "remove
        // the white flash at the start of battles"). The simulation's fade
        // (`kinds::intro`) is the original's, white or black, and only
        // its timing is drawn.
        let fade = Fade::Black;
        // Before the intro fade starts the screen is fully faded.
        if b.round.intro_bits & 0x10 == 0 {
            return fade(16);
        }
        return fade(((left * 16) / total) as u8);
    }
    if b.round.mode == mode::FADE_OUT || b.round.top == saito_battle::battle::top::END {
        // The fade starts on the state's second tick.
        if b.round.top != saito_battle::battle::top::END && b.round.init == 0 {
            return Fade::None;
        }
        if b.fade.active() {
            return Fade::Black((16 - (left * 16) / total) as u8);
        }
        return Fade::Black(16);
    }
    Fade::None
}

fn soften_flash(fade: Fade) -> Fade {
    match fade {
        Fade::White(n) => Fade::Black((n / 2).min(8)),
        Fade::AddWhite(n) => Fade::Black((n / 4).min(8)),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_battle::content::testing;

    #[test]
    fn soften_flash_replaces_white_fades_with_mild_darken() {
        assert_eq!(soften_flash(Fade::White(16)), Fade::Black(8));
        assert_eq!(soften_flash(Fade::White(5)), Fade::Black(2));
        assert_eq!(soften_flash(Fade::Black(12)), Fade::Black(12));
        assert_eq!(soften_flash(Fade::None), Fade::None);
        assert_eq!("reduce-flashes".parse::<Enhancements>(), Ok(Enhancements { reduce_flashes: true, ..Enhancements::NONE }));
    }

    #[test]
    fn reduce_flashes_suppresses_palette_flash_whiteout() {
        let mut c: saito_battle::content::Content = testing::build();
        c.define().unwrap_or_else(|e| panic!("{e}"));
        let content = Arc::new(c);
        let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&content));
        testing::on(&mut setup, &content);
        let mut b = Battle::new(setup, content);
        b.round.intro_bits = 0x11;
        let r = saito_battle::kinds::palette_flash::spawn_variant(&mut b, 1, 4, true, true).unwrap();
        b.objects.get_mut(r).state = saito_battle::object::state::UPDATE;
        assert_eq!(objects::palette_flash(&b), Some(objects::ActivePaletteFlash::FullWhite));

        let assets = Arc::new(Bundle::default());
        let mut normal = Renderer::new(Arc::clone(&assets));
        let mut reduced = Renderer::new(assets);
        reduced.set_enhancements(Enhancements { reduce_flashes: true, ..Enhancements::NONE }, None);
        let f_normal = normal.render(&b, [None; 2]);
        let f_reduced = reduced.render(&b, [None; 2]);
        assert!(f_normal.pixels.iter().all(|&c| c == 0x7FFF), "normal flash whitens the frame");
        assert!(f_reduced.pixels.iter().all(|&c| c == 0), "reduced flashes suppress full-screen whiteout");
    }

    #[test]
    fn exe3_pulse_add_palette_flash_alternates_16_and_24_without_dropping_to_dark() {
        use saito_battle::content::{PaletteFlashOrder, PaletteFlashStyle, Shown};

        let mut base_c: saito_battle::content::Content = testing::build();
        base_c.define().unwrap_or_else(|e| panic!("{e}"));
        base_c.rules_mut().effects.palette_flash_order = PaletteFlashOrder::BeforeFades;
        let orig_hash = base_c.hash();

        let mut c: saito_battle::content::Content = testing::build();
        c.define().unwrap_or_else(|e| panic!("{e}"));
        c.rules_mut().effects.palette_flash_order = PaletteFlashOrder::BeforeFades;
        c.rules_mut().effects.palette_flash_style = Shown(PaletteFlashStyle::PulseAdd);
        assert_eq!(c.hash(), orig_hash, "presentation-only palette_flash_style must not change Content::hash()");

        let content = Arc::new(c);
        let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&content));
        testing::on(&mut setup, &content);
        let mut b = Battle::new(setup, content);
        b.round.intro_bits = 0x11;

        let r = saito_battle::kinds::palette_flash::spawn_variant(&mut b, 0, 12, true, false).unwrap();
        let mut assets = Bundle::default();
        let base_color: u16 = 4 | (8 << 5) | (20 << 10);
        assets.field.palettes.push([base_color; 16]);
        let assets = Arc::new(assets);
        let mut renderer = Renderer::new(Arc::clone(&assets));
        let mut reduced = Renderer::new(assets);
        reduced.set_enhancements(Enhancements { reduce_flashes: true, ..Enhancements::NONE }, None);

        // Tick 1..=3: timer & 4 == 0 -> +16 (`0x4210`), never dark.
        // Tick 4..=7: timer & 4 != 0 -> +24 (`0x6318`), never dark.
        // Tick 8..=11: timer & 4 == 0 -> +16 (`0x4210`).
        for tick in 1u16..=12 {
            saito_battle::kinds::palette_flash::update(&mut b, r);
            let want_level = if tick & 4 == 0 { 16 } else { 24 };
            assert_eq!(
                objects::palette_flash(&b),
                Some(objects::ActivePaletteFlash::Stage(Fade::AddWhite(want_level))),
                "tick {tick}"
            );
            let f = renderer.render(&b, [None; 2]);
            let want_px = compose::apply_fade(base_color, Fade::AddWhite(want_level));
            assert_eq!(f.pixels[0], want_px, "tick {tick} rendered backdrop");
            let fr = reduced.render(&b, [None; 2]);
            assert_eq!(fr.pixels[0], base_color, "reduce_flashes suppresses pulse_add on tick {tick}");
        }

        // With dimming active (slot 15 SUB 8 before slot 17 ADD +24 on tick 12):
        // base (4, 8, 20) -> SUB 8 -> (0, 0, 12) -> ADD 24 -> (24, 24, 31).
        b.fade.mode = FadeMode::Dim;
        b.fade.level = 0x40;
        let f_dimmed = renderer.render(&b, [None; 2]);
        assert_eq!(f_dimmed.pixels[0], 24 | (24 << 5) | (31 << 10), "subtractive dim (slot 15) applies before EXE3 pulse flash (slot 17)");

        // Tick 13: flash expires and backdrop returns to dimmed base.
        saito_battle::kinds::palette_flash::update(&mut b, r);
        assert_eq!(objects::palette_flash(&b), None);
        assert_eq!(renderer.render(&b, [None; 2]).pixels[0], compose::apply_fade(base_color, Fade::Black(4)));

        // Variant 1 (`FullWhite`) still respects `palette_flash_order = BeforeFades`
        // so dimming darkens its white stage as before.
        let r1 = saito_battle::kinds::palette_flash::spawn_variant(&mut b, 1, 4, true, true).unwrap();
        b.objects.get_mut(r1).state = saito_battle::object::state::UPDATE;
        assert_eq!(objects::palette_flash(&b), Some(objects::ActivePaletteFlash::FullWhite));
        assert_eq!(renderer.render(&b, [None; 2]).pixels[0], compose::apply_fade(0x7FFF, Fade::Black(4)));
    }

    #[test]
    fn drag_overlay_renders_at_edges_without_panic_and_preserves_none_frame() {
        use crate::custom::{DragOverlay, DropVisual};

        let mut c: saito_battle::content::Content = testing::build();
        c.define().unwrap_or_else(|e| panic!("{e}"));
        let content = Arc::new(c);
        let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&content));
        testing::on(&mut setup, &content);
        let b = Battle::new(setup, content);

        let mut r = Renderer::new(Arc::new(Bundle::default()));
        let base = r.render(&b, [None; 2]);
        assert!(base.drag.is_none());
        r.set_drag_overlay(None);
        let none_frame = r.render(&b, [None; 2]);
        assert!(none_frame.drag.is_none());
        assert_eq!(none_frame.pixels, base.pixels);

        let (w, h) = (480, 320);
        let mut base_out = vec![0u32; w * h];
        crate::present::present(&base, None, &mut base_out, w, h);

        for (x, y, chip, target) in [
            (0, 0, None, Some(DropVisual::InsertLine { x: 100, y: 20, w: 24 })),
            (239, 159, Some(saito_content_api::ChipHandle(0)), Some(DropVisual::Highlight(Rect::new(100, 16, 24, 16)))),
            (120, 80, None, Some(DropVisual::Remove)),
        ] {
            r.set_drag_overlay(Some(DragOverlay { side: 0, chip, x, y, target }));
            let frame = r.render(&b, [None; 2]);
            assert!(frame.drag.is_some());
            assert_eq!(frame.pixels, base.pixels);
            let mut out = vec![0u32; w * h];
            crate::present::present(&frame, None, &mut out, w, h);
            assert_ne!(out, base_out, "overlay ({x}, {y}, {target:?}) should composite visibly in present()");
        }
    }

    #[test]
    fn drag_overlay_composites_above_text_and_without_black_border() {
        use crate::compose::{HEIGHT, WIDTH, to_rgb};
        use crate::custom::DragVisual;
        use crate::vfont::{Role, TextRenderer};

        // 1. Z-order: dragged icon must composite AFTER TextRenderer::draw_over (over sharp HUD/text).
        let text_item = TextItem {
            depth: 0,
            ..TextItem::new("MMMM", Role::Cell, Rect::new(40, 40, 48, 16), 0x7FFF, None)
        };
        let mut frame = Frame {
            size: compose::Size::new(WIDTH, HEIGHT),
            pixels: vec![0; WIDTH * HEIGHT],
            depth: vec![u32::MAX; WIDTH * HEIGHT],
            text: vec![text_item],
            ..Frame::default()
        };
        let (w, h) = (WIDTH * 2, HEIGHT * 2);
        let mut tr = TextRenderer::new(Arc::new(VectorFont::bundled()));
        let mut text_only = vec![0u32; w * h];
        crate::present::present(&frame, Some(&mut tr), &mut text_only, w, h);
        assert!(
            (80..112).any(|y| (80..176).any(|x| text_only[y * w + x] == 0x00FF_FFFF)),
            "sharp text should render lit white pixels"
        );

        let solid_red = Box::new([Some(0x00FF_0000); 256]);
        frame.drag = Some(DragVisual { x: 48, y: 48, target: None, icon: Some(solid_red) });
        let mut with_drag = vec![0u32; w * h];
        crate::present::present(&frame, Some(&mut tr), &mut with_drag, w, h);
        assert!(
            (80..112).any(|y| (80..112).any(|x| {
                let p = with_drag[y * w + x];
                let (r, g, b) = ((p >> 16) & 0xFF, (p >> 8) & 0xFF, p & 0xFF);
                text_only[y * w + x] == 0x00FF_FFFF && r > g && r > b
            })),
            "drag icon must blend over rendered sharp text pixels rather than being covered"
        );

        // 2. Borderless: transparent outer ring of 16x16 icon and +/-1px surround must stay untouched (no black border).
        let mut inner_blue = Box::new([None; 256]);
        for py in 1..15 {
            for px in 1..15 {
                inner_blue[py * 16 + px] = Some(0x0000_00FF);
            }
        }
        let white_frame = Frame {
            size: compose::Size::new(WIDTH, HEIGHT),
            pixels: vec![0x7FFF; WIDTH * HEIGHT],
            depth: vec![0; WIDTH * HEIGHT],
            drag: Some(DragVisual { x: 100, y: 80, target: None, icon: Some(inner_blue) }),
            ..Frame::default()
        };
        let mut out_1x = vec![0u32; WIDTH * HEIGHT];
        crate::present::present(&white_frame, None, &mut out_1x, WIDTH, HEIGHT);
        let white = to_rgb(0x7FFF);
        let (gx0, gy0) = (100 - 8, 80 - 8);
        for d in -1..=16 {
            for ring in [-1, 0, 15, 16] {
                let px = (gx0 + d) as usize;
                let py = (gy0 + ring) as usize;
                assert_eq!(out_1x[py * WIDTH + px], white, "unexpected border pixel at ({px}, {py})");
                let px2 = (gx0 + ring) as usize;
                let py2 = (gy0 + d) as usize;
                assert_eq!(out_1x[py2 * WIDTH + px2], white, "unexpected border pixel at ({px2}, {py2})");
            }
        }
        let center = out_1x[80 * WIDTH + 100];
        assert!((center & 0xFF) > ((center >> 16) & 0xFF) && center != white, "inner pixel should blend blue");
    }

    #[test]
    fn hide_aura_number_enhancement_parses_and_culls_part_6() {
        use saito_assets::{SpriteFrame, SpriteSheet, Tiles};

        assert!(!Enhancements::NONE.hide_aura_number);
        assert!(!Enhancements::ALL.hide_aura_number);
        assert_eq!("hide-aura-number".parse::<Enhancements>(), Ok(Enhancements { hide_aura_number: true, ..Enhancements::NONE }));
        assert_eq!("hide_aura_number".parse::<Enhancements>(), Ok(Enhancements { hide_aura_number: true, ..Enhancements::NONE }));

        let content = testing::content();
        let aura_id = testing::sprite_named(&content, "aura");
        let barrier_id = testing::sprite_named(&content, "barrier");
        let numbers = testing::asset_numbers(&content);
        let aura_num = testing::sprite_number(&content, aura_id);
        let barrier_num = testing::sprite_number(&content, barrier_id);
        let kind = (0..content.defs.kinds.len() as u16)
            .map(saito_content_api::KindHandle)
            .find(|&k| saito_content_api::keys::local(&content.defs.kind(k).key) == "barrier-visual")
            .expect("barrier-visual kind in test content");

        let make_sheet = |category: u8, index: u8| -> SpriteSheet {
            let parts: Vec<saito_assets::SpritePart> = (0..7)
                .map(|i| saito_assets::SpritePart {
                    x: if i == 6 { 77 } else { 0 },
                    y: 0,
                    width: 8,
                    height: 8,
                    ..saito_assets::SpritePart::default()
                })
                .collect();
            SpriteSheet {
                category,
                index,
                tilesets: vec![Tiles { pixels: vec![1; 4 * Tiles::TILE] }],
                palette_sets: vec![vec![[0x7FFF; 16]]],
                part_lists: vec![parts],
                animations: vec![vec![SpriteFrame::default()]],
            }
        };
        let mut sprites = vec![make_sheet(aura_num.category, aura_num.index), make_sheet(barrier_num.category, barrier_num.index)];
        sprites.sort_by_key(|s| (s.category, s.index));
        let assets = Arc::new(Bundle { sprites, ..Bundle::default() });
        let graphics = crate::graphics::Graphics::of(&assets).with_numbers(&numbers);

        let setup = || {
            let mut s = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&content));
            testing::on(&mut s, &content);
            s
        };
        let queue_for = |sprite_id: saito_battle::content::SpriteId, hide: bool| -> Vec<SpritePart<'_>> {
            let mut b = Battle::new(setup(), Arc::clone(&content));
            let r = saito_battle::kinds::spawn(&mut b, kind, saito_content_api::SpawnAt::AfterCurrent, Default::default(), [0; 4]).unwrap();
            let o = b.objects.get_mut(r);
            o.flags = (o.flags & !saito_battle::object::flags::NO_SPRITE_UPDATE) | saito_battle::object::flags::VISIBLE;
            b.objects.sprite_mut(r).load(sprite_id);
            let mut list = SpriteList::default();
            let mut problems = Problems::default();
            objects::queue_objects(&b, &graphics, &View::default(), &[0], compose::Size::ORIGINAL, &mut list, &mut problems, false, Enhancements { hide_aura_number: hide, ..Enhancements::NONE }, None);
            list.into_parts()
        };

        let aura_shown = queue_for(aura_id, false);
        let aura_hidden = queue_for(aura_id, true);
        let barrier_hidden = queue_for(barrier_id, true);
        // Projecting at (0, 0, 0) puts screen anchor at (120, 80); part 6 has x = 77 -> screen x = 197.
        assert!(aura_shown.iter().any(|p| p.x == 120 + 77), "part 6 shown when hide_aura_number is false");
        assert!(!aura_hidden.iter().any(|p| p.x == 120 + 77), "part 6 hidden on aura when hide_aura_number is true");
        assert_eq!(aura_hidden.len() + 1, aura_shown.len());
        assert!(barrier_hidden.iter().any(|p| p.x == 120 + 77), "non-aura barriers keep all parts");
    }

    #[test]
    fn sync_dark_buster_arm_parses_and_matches_owner_karma_palette() {
        use saito_assets::{SpriteFrame, SpriteSheet, Tiles};
        use saito_content_api::{AssetKind, AssetNames, PackKind, PackManifest};

        assert!(!Enhancements::NONE.sync_dark_buster_arm);
        assert!(!Enhancements::ALL.sync_dark_buster_arm);
        assert_eq!("sync-dark-buster-arm".parse::<Enhancements>(), Ok(Enhancements { sync_dark_buster_arm: true, ..Enhancements::NONE }));
        assert_eq!("sync_dark_buster_arm".parse::<Enhancements>(), Ok(Enhancements { sync_dark_buster_arm: true, ..Enhancements::NONE }));

        let clean_content = testing::content();
        let with_pack = |game_id: &str| -> Arc<saito_battle::content::Content> {
            let mut c = (*clean_content).clone();
            let mut entries: Vec<(AssetKind, String)> = c.assets.all().map(|(k, n)| (k, n.to_string())).collect();
            for name in ["megaman", "solcross-megaman", "buster-arm"] {
                entries.push((AssetKind::Sprite, name.to_string()));
            }
            c.assets = AssetNames::of(entries);
            c.scripts.packs = vec![PackManifest { id: game_id.to_string(), kind: PackKind::Game, depends: Vec::new() }];
            Arc::new(c)
        };
        let exe5 = with_pack("exe5");
        let exe6 = with_pack("exe6");
        let megaman_id = testing::sprite_named(&exe5, "megaman");
        let sol_id = testing::sprite_named(&exe5, "solcross-megaman");
        let arm_id = testing::sprite_named(&exe5, "buster-arm");
        let mut numbers = testing::asset_numbers(&clean_content);
        numbers.sprites = exe5
            .assets
            .list(AssetKind::Sprite)
            .iter()
            .enumerate()
            .map(|(i, name)| match name.as_str() {
                "megaman" => saito_content_api::SpriteNumber { category: 0x00, index: 0x00 },
                "solcross-megaman" => saito_content_api::SpriteNumber { category: 0x00, index: 0x0d },
                "buster-arm" => saito_content_api::SpriteNumber { category: 0x0c, index: 0x03 },
                _ => saito_content_api::SpriteNumber { category: 0x70, index: i as u8 },
            })
            .collect();
        let megaman_num = numbers.sprite(megaman_id.0).unwrap();
        let sol_num = numbers.sprite(sol_id.0).unwrap();
        let arm_num = numbers.sprite(arm_id.0).unwrap();
        let attach_kind = (0..clean_content.defs.kinds.len() as u16)
            .map(saito_content_api::KindHandle)
            .find(|&k| saito_content_api::keys::local(&clean_content.defs.kind(k).key) == "attachment")
            .unwrap_or(saito_content_api::KindHandle(0));

        let pal_light = [0x1111u16; 16];
        let pal_no_charge = [0x2222u16; 16];
        let pal_dark = [0x3333u16; 16];
        let pal_half_dark = [0x4444u16; 16];
        let pal_fs = [0x5555u16; 16];
        let pal_sol_dark = [0x7777u16; 16];
        let pal_arm_default = [0x6666u16; 16];

        let megaman_sheet = SpriteSheet {
            category: megaman_num.category,
            index: megaman_num.index,
            tilesets: vec![Tiles { pixels: vec![1; Tiles::TILE] }],
            palette_sets: vec![vec![pal_light, pal_no_charge, pal_dark, pal_half_dark, pal_fs]],
            part_lists: vec![vec![saito_assets::SpritePart { width: 8, height: 8, ..Default::default() }]],
            animations: vec![vec![SpriteFrame::default()]],
        };
        let sol_sheet = SpriteSheet {
            category: sol_num.category,
            index: sol_num.index,
            tilesets: vec![Tiles { pixels: vec![1; Tiles::TILE] }],
            palette_sets: vec![vec![pal_light, pal_no_charge, pal_sol_dark, pal_half_dark, pal_fs]],
            part_lists: vec![vec![saito_assets::SpritePart { width: 8, height: 8, ..Default::default() }]],
            animations: vec![vec![SpriteFrame::default()]],
        };
        let arm_sheet = SpriteSheet {
            category: arm_num.category,
            index: arm_num.index,
            tilesets: vec![Tiles { pixels: vec![1; Tiles::TILE] }],
            palette_sets: vec![vec![pal_arm_default]],
            part_lists: vec![vec![
                saito_assets::SpritePart { width: 8, height: 8, ..Default::default() },
                saito_assets::SpritePart { x: 42, y: 0, width: 8, height: 8, ..Default::default() },
            ]],
            animations: vec![vec![SpriteFrame::default()]; 15],
        };
        let mut sprites = vec![megaman_sheet, sol_sheet, arm_sheet];
        sprites.sort_by_key(|s| (s.category, s.index));
        let assets = Arc::new(Bundle { sprites, ..Bundle::default() });
        let graphics = crate::graphics::Graphics::of(&assets).with_numbers(&numbers);

        let run = |tagged: &Arc<saito_battle::content::Content>, owner_sprite: saito_battle::content::SpriteId, arm_anim: u8, owner_pal: u8, sync: bool| -> [u16; 16] {
            let mut s = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&clean_content));
            testing::on(&mut s, &clean_content);
            let mut b = Battle::new(s, Arc::clone(&clean_content));
            b.content = Arc::clone(tagged);
            let owner = saito_battle::kinds::spawn(&mut b, attach_kind, saito_content_api::SpawnAt::AfterCurrent, Default::default(), [0; 4]).unwrap();
            let owner_obj = b.objects.get_mut(owner);
            owner_obj.flags = (owner_obj.flags & !saito_battle::object::flags::NO_SPRITE_UPDATE) | saito_battle::object::flags::VISIBLE;
            b.objects.sprite_mut(owner).load(owner_sprite);
            b.objects.sprite_mut(owner).look.palette = owner_pal;
            let arm = saito_battle::kinds::spawn(&mut b, attach_kind, saito_content_api::SpawnAt::AfterCurrent, Default::default(), [0; 4]).unwrap();
            let o = b.objects.get_mut(arm);
            o.flags = (o.flags & !saito_battle::object::flags::NO_SPRITE_UPDATE) | saito_battle::object::flags::VISIBLE;
            o.related[0] = Some(owner);
            let sp = b.objects.sprite_mut(arm);
            sp.load(arm_id);
            sp.anim = arm_anim;
            let mut list = SpriteList::default();
            let mut problems = Problems::default();
            objects::queue_objects(&b, &graphics, &View::default(), &[0], compose::Size::ORIGINAL, &mut list, &mut problems, false, Enhancements { sync_dark_buster_arm: sync, ..Enhancements::NONE }, None);
            list.into_parts().into_iter().find(|p| p.x == 120 + 42).expect("buster-arm queued").palette
        };

        assert_eq!(run(&exe5, megaman_id, 0, 2, false), pal_arm_default, "off keeps original buster-arm palette");
        assert_eq!(run(&exe5, megaman_id, 0, 2, true), pal_dark, "dark MegaMan syncs buster-arm to dark body palette");
        assert_eq!(run(&exe5, megaman_id, 13, 2, true), pal_dark, "FCR dark MegaMan (anim 13) syncs buster-arm");
        assert_eq!(run(&exe5, megaman_id, 0, 3, true), pal_half_dark, "half-dark MegaMan syncs buster-arm");
        assert_eq!(run(&exe5, megaman_id, 0, 4, true), pal_fs, "full-synchro/max-light MegaMan syncs buster-arm");
        assert_eq!(run(&exe5, megaman_id, 0, 0, true), pal_arm_default, "normal MegaMan keeps original buster-arm palette");
        assert_eq!(run(&exe5, sol_id, 14, 2, true), pal_sol_dark, "dark Sol Cross MegaMan (anim 14) syncs buster-arm");
        assert_eq!(run(&exe6, megaman_id, 0, 2, true), pal_arm_default, "non-EXE5 games never rewrite buster-arm palette");
    }

    #[test]
    fn classic_deletion_firework_parses_and_switches_between_spiral_and_straight_orbs() {
        use saito_assets::{Bundle, SpriteFrame, SpriteSheet, Tiles};
        use saito_content_api::{AssetKind, AssetNames, PackKind, PackManifest};

        assert!(!Enhancements::NONE.classic_deletion_firework);
        assert!(!Enhancements::ALL.classic_deletion_firework);
        assert_eq!(
            "classic-deletion-firework".parse::<Enhancements>(),
            Ok(Enhancements { classic_deletion_firework: true, ..Enhancements::NONE })
        );
        assert_eq!(
            "classic_deletion_firework".parse::<Enhancements>(),
            Ok(Enhancements { classic_deletion_firework: true, ..Enhancements::NONE })
        );

        let clean_content = testing::content();
        let mut c = (*clean_content).clone();
        let mut entries: Vec<(AssetKind, String)> = c.assets.all().map(|(k, n)| (k, n.to_string())).collect();
        entries.push((AssetKind::Sprite, "deletion-orb".to_string()));
        c.assets = AssetNames::of(entries);
        c.scripts.packs = vec![PackManifest { id: "oss".to_string(), kind: PackKind::Game, depends: Vec::new() }];
        let tagged = Arc::new(c);
        let orb_id = testing::sprite_named(&tagged, "deletion-orb");
        let mut numbers = testing::asset_numbers(&clean_content);
        numbers.sprites = tagged
            .assets
            .list(AssetKind::Sprite)
            .iter()
            .enumerate()
            .map(|(i, name)| match name.as_str() {
                "deletion-orb" => saito_content_api::SpriteNumber { category: 0x00, index: 0xEC },
                _ => saito_content_api::SpriteNumber { category: 0x70, index: i as u8 },
            })
            .collect();
        let orb_num = numbers.sprite(orb_id.0).unwrap();
        let orb_kind = (0..clean_content.defs.kinds.len() as u16)
            .map(saito_content_api::KindHandle)
            .find(|&k| saito_content_api::keys::local(&clean_content.defs.kind(k).key) == "attachment")
            .unwrap_or(saito_content_api::KindHandle(0));
        let sheet = SpriteSheet {
            category: orb_num.category,
            index: orb_num.index,
            tilesets: vec![Tiles { pixels: vec![1; Tiles::TILE] }],
            palette_sets: vec![vec![[0x7FFF; 16]]],
            part_lists: vec![vec![saito_assets::SpritePart { width: 8, height: 8, ..Default::default() }]],
            animations: vec![vec![SpriteFrame::default()]],
        };
        let assets = Arc::new(Bundle { sprites: vec![sheet], ..Bundle::default() });
        let graphics = crate::graphics::Graphics::of(&assets).with_numbers(&numbers);

        let draw_orb = |sim_visible: bool, timer: u16, classic: bool| -> Option<i32> {
            let mut s = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&clean_content));
            testing::on(&mut s, &clean_content);
            let mut b = Battle::new(s, Arc::clone(&clean_content));
            b.content = Arc::clone(&tagged);
            let r = saito_battle::kinds::spawn(&mut b, orb_kind, saito_content_api::SpawnAt::AfterCurrent, Default::default(), [0; 4]).unwrap();
            let o = b.objects.get_mut(r);
            o.flags &= !saito_battle::object::flags::NO_SPRITE_UPDATE;
            o.set_visible(sim_visible);
            // Simulated spiral position drifted +20px in X; origin saved in vel=(0,0,0), action=0 (straight down).
            o.pos = saito_battle::object::Vec3 { x: 20 << 16, y: 0, z: -(20 << 16) };
            o.vel = saito_battle::object::Vec3 { x: 0, y: 0, z: 0 };
            o.action = 0;
            o.timer = timer;
            let sp = b.objects.sprite_mut(r);
            sp.load(orb_id);
            sp.look.shadow = saito_battle::object::sprite::Shadow::WithSprite;
            let mut list = SpriteList::default();
            let mut problems = Problems::default();
            objects::queue_objects(&b, &graphics, &View::default(), &[0], compose::Size::ORIGINAL, &mut list, &mut problems, false, Enhancements { classic_deletion_firework: classic, ..Enhancements::NONE }, None);
            list.into_parts().into_iter().next().map(|p| p.x)
        };

        assert_eq!(draw_orb(true, 11, false), Some(120 + 20), "original mode draws at simulated spiral position");
        assert_eq!(draw_orb(false, 11, false), None, "original mode obeys simulated checkerboard visibility");
        assert_eq!(draw_orb(false, 11, true), Some(120), "classic mode overrides alternating visibility and draws straight radial on odd ticks");
        assert_eq!(draw_orb(true, 12, true), None, "classic mode hides all orbs synchronously on even ticks");
    }

    #[test]
    fn exe45_bass_rapid_uses_boss_pose_cape_and_aligned_sparks() {
        use saito_assets::{Bundle, SpriteFrame, SpriteSheet, Tiles};
        use saito_battle::content::{ActionDef, SchemaDef};
        use saito_battle::kinds::player::NaviAction;
        use saito_content_api::{ActionHandle, AssetKind, AssetNames, FieldDef, FieldType, FieldValue, FnId, PackKind, PackManifest, Schema, StateId};

        let clean_content = testing::content();
        let rapid_schema = Schema::new(vec![
            FieldDef::new("tick", FieldType::U16),
            FieldDef::new("x", FieldType::I8),
            FieldDef::new("y", FieldType::I8),
        ])
        .unwrap();
        let make_content = |game_id: &str| -> (Arc<saito_battle::content::Content>, ActionHandle, ActionHandle, StateId) {
            let mut c = (*clean_content).clone();
            let mut entries: Vec<(AssetKind, String)> = c.assets.all().map(|(k, n)| (k, n.to_string())).collect();
            for name in ["exe45:bass-navi", "exe45:bass-cape", "exe45:bass", "exe45:hit-sparks"] {
                entries.push((AssetKind::Sprite, name.to_string()));
            }
            c.assets = AssetNames::of(entries);
            c.scripts.packs = vec![PackManifest { id: game_id.to_string(), kind: PackKind::Game, depends: Vec::new() }];
            let schema_id = StateId(c.defs.schemas.len() as u16);
            c.defs.schemas.push(SchemaDef { key: "exe45:operator/rapid/action".into(), schema: rapid_schema.clone() });
            let rapid_action = ActionHandle(c.defs.actions.len() as u16);
            c.defs.actions.push(ActionDef { key: "exe45:operator/rapid/action".into(), update: FnId(0), schema: schema_id });
            let vulcan_action = ActionHandle(c.defs.actions.len() as u16);
            c.defs.actions.push(ActionDef { key: "exe45:vulcan/action".into(), update: FnId(0), schema: schema_id });
            (Arc::new(c), rapid_action, vulcan_action, schema_id)
        };
        let (exe45, rapid_action, vulcan_action, schema_id) = make_content("exe45");
        let (exe4, exe4_rapid_action, _, exe4_schema_id) = make_content("exe4");
        let sprite_id = |c: &saito_battle::content::Content, name: &str| {
            saito_battle::content::SpriteId(c.assets.handle(AssetKind::Sprite, name).unwrap())
        };
        let bass_navi_id = sprite_id(&exe45, "exe45:bass-navi");
        let bass_cape_id = sprite_id(&exe45, "exe45:bass-cape");
        let bass_boss_id = sprite_id(&exe45, "exe45:bass");
        let sparks_id = sprite_id(&exe45, "exe45:hit-sparks");

        let mut numbers = testing::asset_numbers(&clean_content);
        numbers.sprites = exe45
            .assets
            .list(AssetKind::Sprite)
            .iter()
            .enumerate()
            .map(|(i, name)| match name.as_str() {
                "exe45:bass-navi" => saito_content_api::SpriteNumber { category: 0x08, index: 0x21 },
                "exe45:bass-cape" => saito_content_api::SpriteNumber { category: 0x10, index: 0x53 },
                "exe45:bass" => saito_content_api::SpriteNumber { category: 0x08, index: 0x19 },
                "exe45:hit-sparks" => saito_content_api::SpriteNumber { category: 0x14, index: 0x05 },
                _ => saito_content_api::SpriteNumber { category: 0x70, index: i as u8 },
            })
            .collect();

        let pal_navi = [0x1234u16; 16];
        let pal_cape = [0x5678u16; 16];
        let pal_boss_body = [0x1111u16; 16];
        let pal_boss_cape = [0x2222u16; 16];
        let pal_spark = [0x7777u16; 16];

        let one_tile = vec![Tiles { pixels: vec![1; Tiles::TILE] }];
        let navi_sheet = SpriteSheet {
            category: 0x08,
            index: 0x21,
            tilesets: one_tile.clone(),
            palette_sets: vec![vec![pal_navi]],
            part_lists: vec![vec![
                saito_assets::SpritePart { x: 0, y: 0, width: 8, height: 8, ..Default::default() },
                saito_assets::SpritePart { x: 10, y: 0, width: 8, height: 8, ..Default::default() },
            ]],
            animations: vec![vec![SpriteFrame::default()]; 19],
        };
        let cape_sheet = SpriteSheet {
            category: 0x10,
            index: 0x53,
            tilesets: one_tile.clone(),
            palette_sets: vec![vec![pal_cape]],
            part_lists: vec![vec![saito_assets::SpritePart { x: 11, y: 0, width: 8, height: 8, ..Default::default() }]],
            animations: vec![vec![SpriteFrame::default()]; 19],
        };
        // Boss sheet 08-19: tag each relevant anim/frame with a distinct x offset:
        // body: A3 F0 -> 30, A4 F0 -> 40, A4 F1 -> 41, A5 F0 -> 50, A5 F1 -> 51
        // cape: A17 F0 -> part0=99 (must be skipped!), part1=60; A18 F0 -> 70, F1 -> 71; A19 F0 -> 80, F1 -> 81
        let mut boss_parts = vec![vec![saito_assets::SpritePart { x: 0, y: 0, width: 8, height: 8, ..Default::default() }]];
        let mut add_parts = |p0: i8, tag: i8, pal: u8| -> u16 {
            let idx = boss_parts.len() as u16;
            boss_parts.push(vec![
                saito_assets::SpritePart { x: p0, y: 0, width: 8, height: 8, palette: pal, ..Default::default() },
                saito_assets::SpritePart { x: tag, y: 0, width: 8, height: 8, palette: pal, ..Default::default() },
            ]);
            idx
        };
        let mut boss_anims = vec![vec![SpriteFrame::default()]; 20];
        let frame_with = |parts: u16| SpriteFrame { parts, ..SpriteFrame::default() };
        boss_anims[3] = vec![frame_with(add_parts(0, 30, 0))];
        boss_anims[4] = vec![frame_with(add_parts(0, 40, 0)), frame_with(add_parts(0, 41, 0))];
        boss_anims[5] = vec![frame_with(add_parts(0, 50, 0)), frame_with(add_parts(0, 51, 0))];
        boss_anims[17] = vec![frame_with(add_parts(99, 60, 1))];
        boss_anims[18] = vec![frame_with(add_parts(99, 70, 1)), frame_with(add_parts(99, 71, 1))];
        boss_anims[19] = vec![frame_with(add_parts(99, 80, 1)), frame_with(add_parts(99, 81, 1))];
        let boss_sheet = SpriteSheet {
            category: 0x08,
            index: 0x19,
            tilesets: one_tile.clone(),
            palette_sets: vec![vec![pal_boss_body, pal_boss_cape]],
            part_lists: boss_parts,
            animations: boss_anims,
        };
        let sparks_sheet = SpriteSheet {
            category: 0x14,
            index: 0x05,
            tilesets: one_tile,
            palette_sets: vec![vec![pal_spark]],
            part_lists: vec![vec![saito_assets::SpritePart { x: 0, y: 0, width: 8, height: 8, ..Default::default() }]],
            animations: vec![vec![SpriteFrame::default()]; 9],
        };
        let _ = bass_boss_id;
        let mut sprites = vec![navi_sheet, cape_sheet, boss_sheet, sparks_sheet];
        sprites.sort_by_key(|s| (s.category, s.index));
        let assets = Arc::new(Bundle { sprites, ..Bundle::default() });
        let graphics = crate::graphics::Graphics::of(&assets).with_numbers(&numbers);

        let setup_scene = |content: &Arc<saito_battle::content::Content>, side: u8, action: NaviAction, schema: StateId, anim: u8, tick: u16, spark_offset: Option<(i32, i32)>| {
            let mut s = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&clean_content));
            testing::on(&mut s, &clean_content);
            let mut b = Battle::new(s, Arc::clone(&clean_content));
            b.spawn_actors();
            b.content = Arc::clone(content);
            if let Some(other) = b.player(1 - side) {
                b.objects.get_mut(other).set_visible(false);
            }
            let player = b.player(side).unwrap();
            let actor_id = b.objects.get(player).actor.unwrap();
            {
                let obj = b.objects.get_mut(player);
                obj.flags = (obj.flags & !saito_battle::object::flags::NO_SPRITE_UPDATE) | saito_battle::object::flags::VISIBLE;
                obj.alliance = side;
                obj.flip = 0;
                obj.pos = saito_battle::object::Vec3 { x: 0, y: 0, z: 0 };
            }
            {
                let sp = b.objects.sprite_mut(player);
                sp.load(bass_navi_id);
                sp.anim = anim;
                sp.look.shadow = saito_battle::object::sprite::Shadow::Ground;
                sp.look.palette = 0;
            }
            b.actors.get_mut(actor_id).navi_action = action;
            b.actors.set_action_state(actor_id, schema, rapid_schema.size());
            if let Some(mut st) = b.actors.action_state_mut(actor_id) {
                let tick_idx = rapid_schema.index_of("tick").unwrap();
                st.set(&rapid_schema, tick_idx, FieldValue::U16(tick).load()).unwrap();
            }
            // Spawn Bass's worn cape (FormOverlay).
            let cape = saito_battle::kinds::form_overlay::spawn(&mut b, player, bass_cape_id, false).unwrap();
            b.objects.get_mut(player).related[1] = Some(cape);
            {
                let cobj = b.objects.get_mut(cape);
                cobj.flags = (cobj.flags & !saito_battle::object::flags::NO_SPRITE_UPDATE) | saito_battle::object::flags::VISIBLE;
                cobj.pos = saito_battle::object::Vec3 { x: 0, y: 0, z: 0 };
            }
            {
                let csp = b.objects.sprite_mut(cape);
                csp.load(bass_cape_id);
                csp.anim = anim;
                csp.look.shadow = saito_battle::object::sprite::Shadow::WithSprite;
                csp.look.palette = 0;
            }
            // Optionally spawn a muzzle flash hit-sparks anim 8 effect.
            if let Some((dx_px, dz_px)) = spark_offset {
                let eff = saito_battle::kinds::spawn_engine(
                    &mut b,
                    saito_battle::kinds::EngineKind::Effect,
                    saito_battle::object::Vec3 { x: dx_px << 16, y: 0, z: dz_px << 16 },
                    [0, side, 0, 0],
                )
                .unwrap();
                let eobj = b.objects.get_mut(eff);
                eobj.flags = (eobj.flags & !saito_battle::object::flags::NO_SPRITE_UPDATE) | saito_battle::object::flags::VISIBLE;
                let esp = b.objects.sprite_mut(eff);
                esp.load(sparks_id);
                esp.anim = 8;
                esp.look.shadow = saito_battle::object::sprite::Shadow::WithSprite;
                esp.look.palette = 0;
            }
            let mut list = SpriteList::default();
            let mut problems = Problems::default();
            objects::queue_objects(&b, &graphics, &View::default(), &[0], compose::Size::ORIGINAL, &mut list, &mut problems, false, Enhancements::NONE, None);
            list.into_parts()
        };

        let find_x = |parts: &[compose::SpritePart], pal: [u16; 16]| -> Vec<(i32, i32)> {
            parts.iter().filter(|p| p.palette == pal && p.x != 120).map(|p| (p.x - 120, p.y - 80)).collect()
        };

        // Tick 1 (raise): Boss anim 3 F0 (x=30) + Boss cape anim 17 F0 (x=60, skipping part0=99), preserving original palettes.
        let p = setup_scene(&exe45, 0, NaviAction::Content(rapid_action), schema_id, 17, 1, None);
        assert_eq!(find_x(&p, pal_navi), vec![(30, 0)], "tick 1 body uses Boss anim 3 F0 with bass-navi palette");
        assert_eq!(find_x(&p, pal_cape), vec![(60, 0)], "tick 1 cape uses Boss anim 17 F0 with bass-cape palette and skips part 0");

        // Tick 2 & Tick 6 (volleys): Boss anim 4 F0/F1 (x=40/41) + cape anim 18 F0/F1 (x=70/71), plus aligned muzzle spark.
        let p2 = setup_scene(&exe45, 0, NaviAction::Content(rapid_action), schema_id, 17, 2, Some((26, 40)));
        assert_eq!(find_x(&p2, pal_navi), vec![(40, 0)], "tick 2 body uses Boss anim 4 F0");
        assert_eq!(find_x(&p2, pal_cape), vec![(70, 0)], "tick 2 cape uses Boss anim 18 F0");
        assert_eq!(find_x(&p2, pal_spark), vec![(20, -36)], "side 0 muzzle spark aligns to Boss hands (+20x, +36z)");

        let p_jitter = setup_scene(&exe45, 0, NaviAction::Content(rapid_action), schema_id, 17, 2, Some((37, 25)));
        assert_eq!(find_x(&p_jitter, pal_spark), vec![(25, -29)], "extreme 0x1F jitter tightens onto Boss gauntlets");

        let p6 = setup_scene(&exe45, 0, NaviAction::Content(rapid_action), schema_id, 17, 6, None);
        assert_eq!(find_x(&p6, pal_navi), vec![(41, 0)], "tick 6 body uses Boss anim 4 F1");
        assert_eq!(find_x(&p6, pal_cape), vec![(71, 0)], "tick 6 cape uses Boss anim 18 F1");

        // Side 1 (facing left): muzzle spark at (-26, 40) aligns to (-20, -36).
        let p_right = setup_scene(&exe45, 1, NaviAction::Content(rapid_action), schema_id, 17, 2, Some((-26, 40)));
        assert_eq!(find_x(&p_right, pal_spark), vec![(-20, -36)], "side 1 muzzle spark aligns to (-20x, +36z)");

        // Unrelated hit-sparks far from Bass's muzzle is not shifted.
        let p_far = setup_scene(&exe45, 0, NaviAction::Content(rapid_action), schema_id, 17, 2, Some((80, 40)));
        assert_eq!(find_x(&p_far, pal_spark), vec![(80, -40)], "distant hit-sparks stays unshifted");

        // Tick 66 & 71 (recovery lower): Boss anim 5 F0/F1 (x=50/51) + cape anim 19 F0/F1 (x=80/81).
        let p66 = setup_scene(&exe45, 0, NaviAction::Content(rapid_action), schema_id, 0, 66, None);
        assert_eq!(find_x(&p66, pal_navi), vec![(50, 0)], "tick 66 body uses Boss anim 5 F0");
        assert_eq!(find_x(&p66, pal_cape), vec![(80, 0)], "tick 66 cape uses Boss anim 19 F0");

        let p71 = setup_scene(&exe45, 0, NaviAction::Content(rapid_action), schema_id, 0, 71, None);
        assert_eq!(find_x(&p71, pal_navi), vec![(51, 0)], "tick 71 body uses Boss anim 5 F1");
        assert_eq!(find_x(&p71, pal_cape), vec![(81, 0)], "tick 71 cape uses Boss anim 19 F1");

        // Tick 76 (end of recovery): returns to normal bass-navi (x=10) + bass-cape (x=11).
        let p76 = setup_scene(&exe45, 0, NaviAction::Content(rapid_action), schema_id, 0, 76, None);
        assert_eq!(find_x(&p76, pal_navi), vec![(10, 0)], "tick 76 returns to bass-navi");
        assert_eq!(find_x(&p76, pal_cape), vec![(11, 0)], "tick 76 returns to bass-cape");

        // Other action in anim 17 (e.g. Vulcan chip) or Flinch keeps original bass-navi + bass-cape.
        let p_vulcan = setup_scene(&exe45, 0, NaviAction::Content(vulcan_action), schema_id, 17, 2, None);
        assert_eq!(find_x(&p_vulcan, pal_navi), vec![(10, 0)], "Vulcan anim 17 is never overridden");
        assert_eq!(find_x(&p_vulcan, pal_cape), vec![(11, 0)], "Vulcan cape anim 17 is never overridden");

        let p_flinch = setup_scene(&exe45, 0, NaviAction::Flinch, schema_id, 17, 2, None);
        assert_eq!(find_x(&p_flinch, pal_navi), vec![(10, 0)], "interrupted Flinch keeps bass-navi");

        // Non-EXE4.5 games never override.
        let p_exe4 = setup_scene(&exe4, 0, NaviAction::Content(exe4_rapid_action), exe4_schema_id, 17, 2, Some((26, 40)));
        assert_eq!(find_x(&p_exe4, pal_navi), vec![(10, 0)], "non-EXE4.5 never overrides body");
        assert_eq!(find_x(&p_exe4, pal_cape), vec![(11, 0)], "non-EXE4.5 never overrides cape");
        assert_eq!(find_x(&p_exe4, pal_spark), vec![(26, -40)], "non-EXE4.5 never shifts spark");
    }

    #[test]
    fn exe3_hud_style_parses_and_resolves_overrides() {
        assert_eq!(Enhancements::NONE.exe3_hud_style, Exe3HudStyle::Auto);
        assert_eq!(Enhancements::ALL.exe3_hud_style, Exe3HudStyle::Auto);
        assert_eq!("exe3-hud=white".parse::<Enhancements>(), Ok(Enhancements { exe3_hud_style: Exe3HudStyle::White, ..Enhancements::NONE }));
        assert_eq!("exe3-hud=black".parse::<Enhancements>(), Ok(Enhancements { exe3_hud_style: Exe3HudStyle::Black, ..Enhancements::NONE }));
        assert_eq!("text,hud,exe3-hud=black".parse::<Enhancements>(), Ok(Enhancements { text: true, hud: true, exe3_hud_style: Exe3HudStyle::Black, ..Enhancements::NONE }));
        for idx in 0..3 {
            assert_eq!(Exe3HudStyle::from_index(idx).as_index(), idx as usize);
        }
    }

    #[test]
    fn opponent_hp_position_parses_and_roundtrips() {
        assert_eq!(Enhancements::NONE.opponent_hp_position, OpponentHpPosition::Original);
        assert_eq!(Enhancements::ALL.opponent_hp_position, OpponentHpPosition::Original);
        assert_eq!("hp-pos=original".parse::<Enhancements>(), Ok(Enhancements { opponent_hp_position: OpponentHpPosition::Original, ..Enhancements::NONE }));
        assert_eq!("hp-pos=above".parse::<Enhancements>(), Ok(Enhancements { opponent_hp_position: OpponentHpPosition::Above, ..Enhancements::NONE }));
        assert_eq!("hp-pos=below".parse::<Enhancements>(), Ok(Enhancements { opponent_hp_position: OpponentHpPosition::Below, ..Enhancements::NONE }));
        assert_eq!(
            "text,hud,opponent-hp-position=above".parse::<Enhancements>(),
            Ok(Enhancements { text: true, hud: true, opponent_hp_position: OpponentHpPosition::Above, ..Enhancements::NONE })
        );
        for idx in 0..3 {
            assert_eq!(OpponentHpPosition::from_index(idx).as_index(), idx as usize);
        }
    }

    #[test]
    fn opponent_name_display_parses_and_roundtrips() {
        assert_eq!(Enhancements::NONE.opponent_name_display, OpponentNameDisplay::Original);
        assert_eq!(Enhancements::ALL.opponent_name_display, OpponentNameDisplay::Original);
        assert!(!Enhancements::NONE.wants_font());
        assert!(Enhancements { opponent_name_display: OpponentNameDisplay::PlayerId, ..Enhancements::NONE }.wants_font());
        assert!(Enhancements { opponent_name_display: OpponentNameDisplay::PlayerId, ..Enhancements::NONE }.fine());
        assert_eq!(
            "opponent-name=original".parse::<Enhancements>(),
            Ok(Enhancements { opponent_name_display: OpponentNameDisplay::Original, ..Enhancements::NONE })
        );
        assert_eq!(
            "opponent-name=player-id".parse::<Enhancements>(),
            Ok(Enhancements { opponent_name_display: OpponentNameDisplay::PlayerId, ..Enhancements::NONE })
        );
        assert_eq!(
            "opponent-name=hidden".parse::<Enhancements>(),
            Ok(Enhancements { opponent_name_display: OpponentNameDisplay::Hidden, ..Enhancements::NONE })
        );
        assert_eq!(
            "text,hud,opponent-name-display=player_id".parse::<Enhancements>(),
            Ok(Enhancements { text: true, hud: true, opponent_name_display: OpponentNameDisplay::PlayerId, ..Enhancements::NONE })
        );
        for idx in 0..3 {
            assert_eq!(OpponentNameDisplay::from_index(idx).as_index(), idx as usize);
        }
    }

    #[test]
    fn turn_one_opponent_name_draws_without_name_bar_and_respects_display_modes() {
        let mut c: saito_battle::content::Content = testing::build();
        c.define().unwrap_or_else(|e| panic!("{e}"));
        let content = Arc::new(c);
        let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&content));
        testing::on(&mut setup, &content);
        let mut b = Battle::new(setup, content);
        // Advance until turn 1 custom screen is open and interactive (not opening/closing).
        for _ in 0..120 {
            b.tick(&[saito_battle::PlayerTick::default(); 2], saito_battle::TickEvents::default());
            if b.round.turn == 1
                && b.custom.sides[0].screen.as_ref().is_some_and(|s| matches!(s.phase, saito_battle::custom::screen::Phase::Choosing { .. }))
            {
                break;
            }
        }
        assert_eq!(b.round.turn, 1);
        assert!(b.custom.sides[0].screen.is_some());

        // Construct a minimal non-empty CustomScreen with empty `name_bar` (just like EXE1-4).
        let mut raw_bundle = Bundle::default();
        raw_bundle.custom.window_tiles = saito_assets::Tiles { pixels: vec![0; saito_assets::Tiles::TILE] };
        raw_bundle.hud.hp_palettes[0][1] = 0x7FFF;
        let bundle = Arc::new(raw_bundle);
        assert!(!bundle.custom.is_empty());
        assert!(bundle.custom.name_bar.is_empty());
        let font = Arc::new(VectorFont::bundled());

        // 1) Original mode draws the opponent Navi name even without `name_bar` (S-292),
        //    using `Role::Cell` so Latin descenders (g, j, p, q, y) are not squashed (S-297).
        let mut r = Renderer::new(bundle.clone());
        r.set_enhancements(Enhancements::ALL, Some(font.clone()));
        let frame = r.render(&b, Layers::default());
        let top_right_items: Vec<_> = frame.text.iter().filter(|t| t.rect.y == 0 && t.rect.x >= 160).collect();
        assert_eq!(top_right_items.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), vec!["MegaMan"], "turn-1 opponent Navi name should render even when name_bar is empty");
        assert_eq!(top_right_items[0].role, crate::vfont::Role::Cell);

        // 2) PlayerId mode shows the opponent's player ID when configured (S-293)
        //    without descender squashing or horizontal narrowing (S-297).
        r.set_player_names(["LocalPlayer".into(), "OrigamiK-Phone".into()]);
        r.set_enhancements(Enhancements { opponent_name_display: OpponentNameDisplay::PlayerId, ..Enhancements::ALL }, Some(font.clone()));
        let frame = r.render(&b, Layers::default());
        let origami_item = frame.text.iter().find(|t| t.rect.y == 0 && t.rect.x >= 160).expect("Origami player ID item");
        assert_eq!(origami_item.role, crate::vfont::Role::Cell, "opponent player ID must not use FittedCell descender squashing");
        assert!(origami_item.rect.x >= 240 - 72, "player ID must not overlap HP box: rect={:?}", origami_item.rect);
        // Verify natural width fits inside rect.w - 1px margin so glyphs are not horizontally narrowed.
        let mut tr = crate::vfont::TextRenderer::new(font.clone());
        let natural_w = tr.fitted_width(&origami_item.text, crate::vfont::Role::Cell, i32::MAX);
        assert!(natural_w <= (origami_item.rect.w as f32 - 1.0) + 1e-3, "player ID {:?} width {natural_w} exceeded rect.w-1 {}", origami_item.text, origami_item.rect.w - 1);
        // Verify descender letters (g, j, p, q, y) render with full descender depth (below row 15) rather than squashed to 1px.
        for sample in ["Origami", "gjpqy"] {
            r.set_player_names(["LocalPlayer".into(), sample.into()]);
            let sample_frame = r.render(&b, Layers::default());
            let sample_item = sample_frame.text.iter().find(|t| t.rect.y == 0 && t.rect.x >= 160).expect("sample player ID item");
            assert_eq!(sample_item.role, crate::vfont::Role::Cell);
            let scale = 4;
            let (w, h) = (crate::compose::WIDTH * scale, crate::compose::HEIGHT * scale);
            let mut out = vec![0u32; w * h];
            let isolated = crate::render::Frame {
                pixels: vec![0; crate::compose::WIDTH * crate::compose::HEIGHT],
                depth: vec![u32::MAX; crate::compose::WIDTH * crate::compose::HEIGHT],
                text: vec![crate::textlayer::TextItem { shadow: None, ..sample_item.clone() }],
                glide: None,
                ..crate::render::Frame::default()
            };
            crate::present::present(&isolated, Some(&mut tr), &mut out, w, h);
            let max_y = (0..w * h).filter(|&i| out[i] != 0).map(|i| i / w).max().unwrap();
            // Baseline is row 14; unshortened descenders extend > 2 frame pixels below baseline (max_y >= 16 * scale).
            assert!(max_y >= 16 * scale, "{sample}: descender appears squashed (max_y={max_y}, baseline_y={})", 14 * scale);
        }

        // 3) Short PlayerId renders verbatim.
        r.set_player_names(["LocalPlayer".into(), "FME-514".into()]);
        let frame = r.render(&b, Layers::default());
        let top_right_texts: Vec<&str> = frame.text.iter().filter(|t| t.rect.y == 0 && t.rect.x >= 160).map(|t| t.text.as_str()).collect();
        assert_eq!(top_right_texts, vec!["FME-514"]);

        // 4) PlayerId mode truncates overly long names so they stay within the 9-cell (72px) right slot.
        r.set_player_names(["LocalPlayer".into(), "VeryLongOpponentPlayerIdName12345".into()]);
        let frame = r.render(&b, Layers::default());
        let long_item = frame.text.iter().find(|t| t.rect.y == 0 && t.rect.x >= 160).expect("truncated player ID item");
        assert!(long_item.rect.x >= 240 - 72, "player ID must not overlap HP box: rect={:?}", long_item.rect);
        assert!(long_item.text.ends_with('…') || long_item.text.ends_with("..."), "long player ID should be truncated: {:?}", long_item.text);

        // 5) PlayerId mode falls back to Navi name when opponent player ID is empty.
        r.set_player_names(["LocalPlayer".into(), "   ".into()]);
        let frame = r.render(&b, Layers::default());
        let top_right_texts: Vec<&str> = frame.text.iter().filter(|t| t.rect.y == 0 && t.rect.x >= 160).map(|t| t.text.as_str()).collect();
        assert_eq!(top_right_texts, vec!["MegaMan"]);

        // 6) Hidden mode suppresses the opponent name completely.
        r.set_player_names(["LocalPlayer".into(), "FME-514".into()]);
        r.set_enhancements(Enhancements { opponent_name_display: OpponentNameDisplay::Hidden, ..Enhancements::ALL }, Some(font));
        let frame = r.render(&b, Layers::default());
        let top_right_texts: Vec<&str> = frame.text.iter().filter(|t| t.rect.y == 0 && t.rect.x >= 160).map(|t| t.text.as_str()).collect();
        assert!(top_right_texts.is_empty(), "Hidden mode should suppress opponent name: {top_right_texts:?}");
    }

    /// EXE5/EXE6 player ID nameplate strip fully backs the rendered text and stretches vertically for
    /// descenders (`g`, `y`, `p`, `j`, `q`) so glyphs never dangle outside the dark bar (`S-313`).
    #[test]
    fn exe5_exe6_player_id_name_bar_fully_backs_text_and_stretches_for_descenders() {
        let mut c: saito_battle::content::Content = testing::build();
        c.define().unwrap_or_else(|e| panic!("{e}"));
        let content = Arc::new(c);
        let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&content));
        testing::on(&mut setup, &content);
        let mut b = Battle::new(setup, content);
        for _ in 0..120 {
            b.tick(&[saito_battle::input::PlayerTick::default(); 2], Default::default());
            if b.round.turn == 1
                && b.custom.sides[0].screen.as_ref().is_some_and(|s| matches!(s.phase, saito_battle::custom::screen::Phase::Choosing { .. }))
            {
                break;
            }
        }

        // Construct a CustomScreen with non-empty `name_bar` + palette[2] dark bar color (like EXE5/EXE6).
        let mut raw_bundle = Bundle::default();
        raw_bundle.custom.window_tiles = saito_assets::Tiles { pixels: vec![0; saito_assets::Tiles::TILE] };
        raw_bundle.custom.name_bar = saito_assets::Tiles { pixels: vec![2; 4 * saito_assets::Tiles::TILE] };
        raw_bundle.hud.hp_palettes[0][1] = 0x7FFF;
        raw_bundle.hud.hp_palettes[0][2] = 0x14A5; // dark gray (#292929)
        let bundle = Arc::new(raw_bundle);
        let font = Arc::new(VectorFont::bundled());

        let mut r = Renderer::new(bundle);
        r.set_enhancements(Enhancements { opponent_name_display: OpponentNameDisplay::PlayerId, ..Enhancements::ALL }, Some(font.clone()));

        // The fully open chip window shifts the 48px HP and emotion windows to x=120..168 (S-327).
        let header_right = crate::custom::hud_shift(&b, None, 0) + 48;
        assert_eq!(header_right, 168);
        let check_backing = |r: &mut Renderer, name: &str, expected_bar_h: i32| {
            r.set_player_names(["LocalPlayer".into(), name.into()]);
            let frame = r.render(&b, Layers::default());
            let bar = frame
                .text
                .iter()
                .find(|t| t.drawn.is_some() && t.rect.y == 0 && t.rect.x + t.rect.w == crate::compose::WIDTH as i32)
                .unwrap_or_else(|| panic!("{name}: missing fitted name bar shape"));
            let label = frame
                .text
                .iter()
                .find(|t| t.is_string() && t.rect.y == 0 && t.rect.x >= 120)
                .unwrap_or_else(|| panic!("{name}: missing player ID text"));
            assert_eq!(bar.rect.h, expected_bar_h, "{name}: unexpected bar height");
            assert!(bar.rect.x <= label.rect.x, "{name}: bar left {} should cover text left {}", bar.rect.x, label.rect.x);
            assert!(
                bar.rect.x >= header_right,
                "{name}: name bar overlaps the header: {:?}",
                bar.rect
            );
            if name == "OrigamiK" {
                assert_eq!(label.text, name);
            }

            // Rasterize bar and text independently at 4x and confirm every painted text pixel sits inside the bar.
            let scale = 4usize;
            let (w, h) = (crate::compose::WIDTH * scale, crate::compose::HEIGHT * scale);
            let mut tr = crate::vfont::TextRenderer::new(font.clone());
            let mut bar_out = vec![0u32; w * h];
            let bar_frame = crate::render::Frame {
                pixels: vec![0; crate::compose::WIDTH * crate::compose::HEIGHT],
                depth: vec![u32::MAX; crate::compose::WIDTH * crate::compose::HEIGHT],
                text: vec![bar.clone()],
                ..crate::render::Frame::default()
            };
            crate::present::present(&bar_frame, Some(&mut tr), &mut bar_out, w, h);

            let mut text_out = vec![0u32; w * h];
            let text_frame = crate::render::Frame {
                pixels: vec![0; crate::compose::WIDTH * crate::compose::HEIGHT],
                depth: vec![u32::MAX; crate::compose::WIDTH * crate::compose::HEIGHT],
                text: vec![label.clone()],
                ..crate::render::Frame::default()
            };
            crate::present::present(&text_frame, Some(&mut tr), &mut text_out, w, h);

            let bar_bg = bar_out[0];
            let text_bg = text_out[0];
            let mut painted = 0usize;
            let mut outside = 0usize;
            for i in 0..w * h {
                if text_out[i] != text_bg {
                    painted += 1;
                    if bar_out[i] == bar_bg {
                        outside += 1;
                    }
                }
            }
            assert!(painted > 0, "{name}: text should paint pixels");
            assert_eq!(outside, 0, "{name}: {outside}/{painted} ink pixels fell outside the dark name bar");
        };

        check_backing(&mut r, "Diiive", 16);
        check_backing(&mut r, "OrigamiK", 19);
        check_backing(&mut r, "gypj", 19);
        check_backing(&mut r, "WWWWWWWWWW", 16);
        check_backing(&mut r, "gypjWWWWWW", 19);
    }

    /// On the mirrored right seat of a dual-console view (`Consoles::Both`, when P2 alone is still
    /// choosing on turn 1), the EXE5/EXE6 fitted opponent name bar must mirror horizontally to the
    /// top-left corner (vertical edge at `x = 0`, right-hand `\` slant) with left-aligned text fully
    /// backed by the mirrored bar (`S-410`).
    #[test]
    fn mirrored_opponent_name_bar_flips_slant_and_left_aligns_text() {
        let mut c: saito_battle::content::Content = testing::build();
        c.define().unwrap_or_else(|e| panic!("{e}"));
        let content = Arc::new(c);
        let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&content));
        testing::on(&mut setup, &content);
        let mut b = Battle::new(setup, content);
        for _ in 0..120 {
            b.tick(&[saito_battle::input::PlayerTick::default(); 2], Default::default());
            if b.round.turn == 1
                && b.custom.sides[0].screen.as_ref().is_some_and(|s| matches!(s.phase, saito_battle::custom::screen::Phase::Choosing { .. }))
                && b.custom.sides[1].screen.as_ref().is_some_and(|s| matches!(s.phase, saito_battle::custom::screen::Phase::Choosing { .. }))
            {
                break;
            }
        }
        // P1 sends its custom screen while P2 stays open, putting P2 on `At::Right, Shows::Screen`.
        b.custom.sides[0].screen = None;
        let seats = crate::seat::Seat::of(crate::seat::Consoles::Both, &b);
        assert_eq!(seats[1].at, crate::seat::At::Right);
        assert_eq!(seats[1].shows, crate::seat::Shows::Screen);

        let mut raw_bundle = Bundle::default();
        raw_bundle.custom.window_tiles = saito_assets::Tiles { pixels: vec![0; saito_assets::Tiles::TILE] };
        raw_bundle.custom.name_bar = saito_assets::Tiles { pixels: vec![2; 4 * saito_assets::Tiles::TILE] };
        raw_bundle.hud.hp_palettes[0][1] = 0x7FFF;
        raw_bundle.hud.hp_palettes[0][2] = 0x14A5;
        let bundle = Arc::new(raw_bundle);
        let font = Arc::new(VectorFont::bundled());

        let mut r = Renderer::new(bundle);
        r.consoles = crate::seat::Consoles::Both;
        r.set_enhancements(Enhancements::ALL, Some(font.clone()));

        let check_mirrored = |r: &mut Renderer, expected_text: &str, expected_bar_h: i32, expect_slant: bool| {
            let frame = r.render(&b, Layers::default());
            let bar = frame
                .text
                .iter()
                .find(|t| t.drawn.is_some() && t.rect.y == 0 && t.rect.x == 0)
                .unwrap_or_else(|| panic!("{expected_text}: missing mirrored fitted name bar at x=0"));
            let label = frame
                .text
                .iter()
                .find(|t| t.is_string() && t.rect.y == 0 && t.rect.x == 0)
                .unwrap_or_else(|| panic!("{expected_text}: missing mirrored opponent name text at x=0"));

            assert_eq!(label.text, expected_text);
            assert_eq!(label.align, crate::textlayer::Align::Left, "{expected_text}: mirrored opponent name must be left-aligned");
            assert_eq!(label.anchor, crate::compose::Anchor::TOP_LEFT);
            assert_eq!(bar.anchor, crate::compose::Anchor::TOP_LEFT);
            assert_eq!(bar.rect.h, expected_bar_h);
            assert!(bar.rect.w <= 72, "{expected_text}: mirrored bar {:?} overlaps shifted HP/emotion header", bar.rect);
            let piece = &bar.drawn.as_ref().unwrap().pieces[0];
            assert!(piece.flip.0, "{expected_text}: mirrored fitted name bar must be horizontally flipped");

            // Rasterize bar and text independently at 4x to verify slant direction and full backing.
            let scale = 4usize;
            let (w, h) = (crate::compose::WIDTH * scale, crate::compose::HEIGHT * scale);
            let mut tr = crate::vfont::TextRenderer::new(font.clone());
            let mut bar_out = vec![0u32; w * h];
            let bar_frame = crate::render::Frame {
                pixels: vec![0; crate::compose::WIDTH * crate::compose::HEIGHT],
                depth: vec![u32::MAX; crate::compose::WIDTH * crate::compose::HEIGHT],
                text: vec![bar.clone()],
                ..crate::render::Frame::default()
            };
            crate::present::present(&bar_frame, Some(&mut tr), &mut bar_out, w, h);

            let bar_bg = bar_out[0];
            let top_row = 3 * scale;
            let bot_row = expected_bar_h as usize * scale - 1;
            let row_span = |row: usize| -> (usize, usize) {
                let first = (0..w).find(|&x| bar_out[row * w + x] != bar_bg).expect("bar row painted");
                let last = (0..w).rev().find(|&x| bar_out[row * w + x] != bar_bg).expect("bar row painted");
                (first, last)
            };
            let (top_l, top_r) = row_span(top_row);
            let (bot_l, bot_r) = row_span(bot_row);
            // Left edge at x=0 must be flush vertical from top to bottom (not slanted on the left).
            assert_eq!(top_l, 0, "{expected_text}: top-left of mirrored bar must start at x=0");
            assert_eq!(bot_l, 0, "{expected_text}: bottom-left of mirrored bar must start at x=0");
            if expect_slant {
                // Right edge slants down-right (`\`): bottom extends further right than top,
                // reaching within 0.5 frame px of `bar.rect.w` (when `h = 19` has a half-pixel slant).
                assert!(top_r + scale < bot_r, "{expected_text}: expected right-hand slant (top_r={top_r}, bot_r={bot_r})");
                assert!(
                    bot_r + scale >= bar.rect.w as usize * scale,
                    "{expected_text}: bottom-right corner ({bot_r}) should reach near bar edge {}",
                    bar.rect.w as usize * scale
                );
            }

            let mut text_out = vec![0u32; w * h];
            let text_frame = crate::render::Frame {
                pixels: vec![0; crate::compose::WIDTH * crate::compose::HEIGHT],
                depth: vec![u32::MAX; crate::compose::WIDTH * crate::compose::HEIGHT],
                text: vec![label.clone()],
                ..crate::render::Frame::default()
            };
            crate::present::present(&text_frame, Some(&mut tr), &mut text_out, w, h);

            let text_bg = text_out[0];
            let mut painted = 0usize;
            let mut outside = 0usize;
            for i in 0..w * h {
                if text_out[i] != text_bg {
                    painted += 1;
                    if bar_out[i] == bar_bg {
                        outside += 1;
                    }
                }
            }
            assert!(painted > 0, "{expected_text}: text should paint pixels");
            assert_eq!(outside, 0, "{expected_text}: {outside}/{painted} ink pixels fell outside the mirrored name bar");
        };

        // 1) Original Navi name mode ("MegaMan" has descender 'g' -> height 19).
        check_mirrored(&mut r, "MegaMan", 19, true);

        // 2) PlayerId mode with katakana, ASCII, descenders, and full-width names.
        r.set_enhancements(Enhancements { opponent_name_display: OpponentNameDisplay::PlayerId, ..Enhancements::ALL }, Some(font.clone()));
        for (name, exact, bar_h, expect_slant) in [
            ("ブルース", true, 16, true),
            ("Diiive", true, 16, true),
            ("OrigamiK", true, 19, true),
            ("gypj", true, 19, true),
            ("WWWWWWWWWW", false, 16, false),
            ("gypjWWWWWW", false, 19, false),
        ] {
            r.set_player_names([name.into(), "P2Player".into()]);
            let frame = r.render(&b, Layers::default());
            let shown = frame.text.iter().find(|t| t.is_string() && t.rect.y == 0 && t.rect.x == 0).unwrap().text.clone();
            if exact {
                assert_eq!(shown, name);
            }
            check_mirrored(&mut r, &shown, bar_h, expect_slant);
        }

        // 3) Widescreen Fill mode keeps both the mirrored bar and label anchored to TOP_LEFT at x = 0.
        r.set_player_names(["ブルース".into(), "P2Player".into()]);
        r.size = crate::compose::Size::new(360, 160);
        let wide_frame = r.render(&b, Layers::default());
        let wide_bar = wide_frame
            .text
            .iter()
            .find(|t| t.drawn.is_some() && t.rect.y == 0 && t.rect.x == 0)
            .expect("widescreen mirrored fitted name bar at x=0");
        let wide_label = wide_frame
            .text
            .iter()
            .find(|t| t.is_string() && t.rect.y == 0 && t.rect.x == 0)
            .expect("widescreen mirrored opponent name at x=0");
        assert_eq!(wide_label.text, "ブルース");
        assert_eq!(wide_bar.anchor, crate::compose::Anchor::TOP_LEFT);
        assert_eq!(wide_label.anchor, crate::compose::Anchor::TOP_LEFT);
        assert_eq!(wide_label.align, crate::textlayer::Align::Left);
        assert!(wide_bar.drawn.as_ref().unwrap().pieces[0].flip.0);
    }

    #[test]
    fn tournament_intro_renders_scanlines_grid_flash_and_widescreen() {
        use saito_battle::kinds::intro::{GRID_H_ROWS, GRID_V_COLS, TournamentIntro, TournamentPhase};

        let mut c: saito_battle::content::Content = testing::build();
        c.define().unwrap_or_else(|e| panic!("{e}"));
        let content = Arc::new(c);
        let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&content));
        testing::on(&mut setup, &content);
        setup.settings.effects |= saito_battle::setup::effects::TOURNAMENT_INTRO;
        let mut b = Battle::new(setup, content);

        let assets = Arc::new(Bundle::default());
        let mut renderer = Renderer::new(Arc::clone(&assets));

        // 1. FadeIn: pitch black frame.
        b.tournament_intro = Some(TournamentIntro { phase: TournamentPhase::FadeIn, tick: 0, bg_fade: 0x100, seed: 42 });
        let f_fade = renderer.render(&b, [None; 2]);
        assert!(f_fade.pixels.iter().all(|&p| p == 0x0000), "FadeIn frame must be pitch black");

        // 2. Scanlines (mid-sweep): contains neon-green laser bars (0x03E0) and black unrevealed rows.
        b.tournament_intro = Some(TournamentIntro { phase: TournamentPhase::Scanlines, tick: 25, bg_fade: 0x100, seed: 42 });
        let f_scan = renderer.render(&b, [None; 2]);
        assert!(f_scan.pixels.contains(&TOURNAMENT_GREEN), "Scanlines must draw neon-green laser bars");
        assert!(f_scan.pixels.contains(&0x0000), "Scanlines must keep unrevealed pixels black");

        // 3. Grid (completed tick 29): 5 horizontal rows and 5 vertical cols (y = 72..152) are lit in TOURNAMENT_GREEN.
        b.tournament_intro = Some(TournamentIntro { phase: TournamentPhase::Grid, tick: 29, bg_fade: 0x100, seed: 42 });
        let f_grid = renderer.render(&b, [None; 2]);
        for &y in &GRID_H_ROWS {
            assert_eq!(f_grid.pixels[y as usize * 240 + 10], TOURNAMENT_GREEN, "horizontal row {y} lit");
        }
        for &(x, _, _) in &GRID_V_COLS {
            assert_eq!(f_grid.pixels[100 * 240 + x as usize], TOURNAMENT_GREEN, "vertical col {x} lit in panel band");
            assert_eq!(f_grid.pixels[20 * 240 + x as usize], 0x0000, "vertical col {x} trimmed above panel band");
        }

        // 4. Flash tick 0 keeps wireframe grid; tick 8 clears wireframe grid.
        b.tournament_intro = Some(TournamentIntro { phase: TournamentPhase::Flash, tick: 0, bg_fade: 0x100, seed: 42 });
        let f_flash0 = renderer.render(&b, [None; 2]);
        assert_eq!(f_flash0.pixels[72 * 240 + 10], TOURNAMENT_GREEN, "grid still visible at Flash tick 0");
        b.tournament_intro = Some(TournamentIntro { phase: TournamentPhase::Flash, tick: 8, bg_fade: 0x100, seed: 42 });
        let f_flash8 = renderer.render(&b, [None; 2]);
        assert_ne!(f_flash8.pixels[72 * 240 + 10], TOURNAMENT_GREEN, "grid cleared at Flash tick 8");

        // 5. Widescreen fill mode renders cleanly without panicking and extends horizontal lines across full width.
        renderer.set_enhancements(Enhancements { fill: true, reduce_flashes: true, ..Enhancements::NONE }, None);
        renderer.size = compose::Size { width: 320, height: 180 };
        b.tournament_intro = Some(TournamentIntro { phase: TournamentPhase::Grid, tick: 29, bg_fade: 0x100, seed: 42 });
        let f_wide = renderer.render(&b, [None; 2]);
        let (_, oy) = renderer.size.origin(compose::Anchor::CENTER);
        let y72 = (oy + 72) as usize;
        assert_eq!(f_wide.pixels[y72 * 320], TOURNAMENT_GREEN, "widescreen grid reaches left edge");
        assert_eq!(f_wide.pixels[y72 * 320 + 319], TOURNAMENT_GREEN, "widescreen grid reaches right edge");

        // 6. Custom & preset tournament intro colors recolor both scanlines and wireframe grid.
        let red_bgr = TournamentIntroColor::RED.to_bgr555();
        assert_eq!(red_bgr, 0x001F);
        renderer.set_enhancements(
            Enhancements { tournament_intro_color: TournamentIntroColor::RED, ..Enhancements::NONE },
            None,
        );
        b.tournament_intro = Some(TournamentIntro { phase: TournamentPhase::Scanlines, tick: 25, bg_fade: 0x100, seed: 42 });
        let f_scan_red = renderer.render(&b, [None; 2]);
        assert!(f_scan_red.pixels.contains(&red_bgr), "Scanlines use configured red color");
        assert!(!f_scan_red.pixels.contains(&TOURNAMENT_GREEN), "No leftover green scanlines when red is selected");

        let custom = TournamentIntroColor::from_rgb(0xFF, 0x80, 0x20);
        let custom_bgr = custom.to_bgr555();
        renderer.set_enhancements(
            Enhancements { tournament_intro_color: custom, ..Enhancements::NONE },
            None,
        );
        b.tournament_intro = Some(TournamentIntro { phase: TournamentPhase::Grid, tick: 29, bg_fade: 0x100, seed: 42 });
        let f_grid_custom = renderer.render(&b, [None; 2]);
        for &y in &GRID_H_ROWS {
            assert_eq!(f_grid_custom.pixels[y as usize * 240 + 10], custom_bgr, "horizontal row {y} uses custom color");
        }
        for &(x, _, _) in &GRID_V_COLS {
            assert_eq!(f_grid_custom.pixels[100 * 240 + x as usize], custom_bgr, "vertical col {x} uses custom color");
        }
    }

    #[test]
    fn tournament_intro_scanlines_cover_tall_top_row_sprites_without_clipping() {
        use saito_battle::kinds::intro::{
            SCANLINE_TICKS, SCANLINE_Y_MAX, SCANLINE_Y_MIN, TournamentIntro, TournamentPhase,
        };

        let size = compose::Size { width: 240, height: 160 };
        let mut cache = None;

        // 1. Standard sprite within 40..152 keeps the exact original 40..152 band
        //    (the y=152 bottom grid line must NOT expand y_max to 153).
        let mut std_pixels = vec![0x0000u16; size.width * size.height];
        std_pixels[80 * size.width + 60] = TOURNAMENT_GREEN;
        let ti_std = TournamentIntro { phase: TournamentPhase::Scanlines, tick: 25, bg_fade: 0x100, seed: 77 };
        apply_tournament_overlay(&mut cache, ti_std, TOURNAMENT_GREEN, size, &mut std_pixels);
        let (_, sched) = cache.as_ref().expect("schedule cached");
        assert_eq!(sched.y_min, SCANLINE_Y_MIN as i32);
        assert_eq!(sched.y_max(), SCANLINE_Y_MAX as i32);

        // 2. Tall top-row Navi extending to orig_y = 16 (< 40) expands y_min to 16,
        //    sweeps and reveals y = 16 during Scanlines, and keeps y = 15 pure black.
        let mut saw_laser_on_16 = false;
        let mut saw_revealed_sprite_on_16 = false;
        for tick in 1..=SCANLINE_TICKS {
            let mut pixels = vec![0x0000u16; size.width * size.height];
            pixels[16 * size.width + 60] = TOURNAMENT_GREEN;
            let ti = TournamentIntro { phase: TournamentPhase::Scanlines, tick, bg_fade: 0x100, seed: 77 };
            apply_tournament_overlay(&mut cache, ti, TOURNAMENT_GREEN, size, &mut pixels);

            let (_, sched) = cache.as_ref().expect("expanded schedule cached");
            assert_eq!(sched.y_min, 16);
            assert_eq!(sched.y_max(), SCANLINE_Y_MAX as i32);
            assert!(
                pixels[15 * size.width..16 * size.width].iter().all(|&p| p == 0x0000),
                "row above tall sprite head stays black on tick {tick}"
            );
            let row16 = &pixels[16 * size.width..17 * size.width];
            if row16.iter().filter(|&&p| p == TOURNAMENT_GREEN).count() > 1 {
                saw_laser_on_16 = true;
            }
            if row16[60] == TOURNAMENT_GREEN && row16.iter().filter(|&&p| p == TOURNAMENT_GREEN).count() == 1 {
                saw_revealed_sprite_on_16 = true;
            }
        }
        assert!(saw_laser_on_16, "row 16 must be swept by a scanline laser bar");
        assert!(saw_revealed_sprite_on_16, "tall sprite pixel at row 16 must be revealed during Scanlines");
    }

    #[test]
    fn tournament_intro_color_presets_parsing_sanitizing_and_hsv_roundtrip() {
        assert_eq!(TournamentIntroColor::default(), TournamentIntroColor::GREEN);
        assert_eq!(TournamentIntroColor::GREEN.to_bgr555(), TOURNAMENT_GREEN);
        assert_eq!(TournamentIntroColor::RED.to_bgr555(), 0x001F);
        assert_eq!(TournamentIntroColor::YELLOW.to_bgr555(), 0x03FF);
        assert_eq!(TournamentIntroColor::CYAN.to_bgr555(), 0x7FE0);
        assert_eq!(TournamentIntroColor::WHITE.to_bgr555(), 0x7FFF);

        // Pitch black falls back to default green; very dark colors lift to MIN_BRIGHTNESS.
        assert_eq!(TournamentIntroColor::from_rgb(0, 0, 0), TournamentIntroColor::GREEN);
        let lifted = TournamentIntroColor::from_rgb(16, 8, 0);
        assert!(lifted.r >= TournamentIntroColor::MIN_BRIGHTNESS);
        assert_ne!(lifted.to_bgr555(), 0);

        // Parsing presets and hex strings.
        assert_eq!(TournamentIntroColor::parse("green"), Some(TournamentIntroColor::GREEN));
        assert_eq!(TournamentIntroColor::parse("RED"), Some(TournamentIntroColor::RED));
        assert_eq!(TournamentIntroColor::parse("yellow"), Some(TournamentIntroColor::YELLOW));
        assert_eq!(TournamentIntroColor::parse("blue"), Some(TournamentIntroColor::BLUE));
        assert_eq!(TournamentIntroColor::parse("#ff8040"), Some(TournamentIntroColor::from_rgb(0xFF, 0x80, 0x40)));
        assert_eq!(TournamentIntroColor::parse("00ff00"), Some(TournamentIntroColor::GREEN));
        assert_eq!(TournamentIntroColor::parse("not-a-color"), None);

        // Enhancements::from_str supports preset and hex colors.
        assert_eq!(
            "text,tournament-color=blue".parse::<Enhancements>(),
            Ok(Enhancements { text: true, tournament_intro_color: TournamentIntroColor::BLUE, ..Enhancements::NONE })
        );
        assert_eq!(
            "tournament-color=#ff8800".parse::<Enhancements>(),
            Ok(Enhancements { tournament_intro_color: TournamentIntroColor::from_rgb(0xFF, 0x88, 0x00), ..Enhancements::NONE })
        );

        // HSV roundtrip for all presets.
        for (_, preset) in TournamentIntroColor::PRESETS {
            let (h, s, v) = preset.to_hsv();
            let back = TournamentIntroColor::from_hsv(h, s, v);
            assert!(
                (back.r as i16 - preset.r as i16).abs() <= 3
                    && (back.g as i16 - preset.g as i16).abs() <= 3
                    && (back.b as i16 - preset.b as i16).abs() <= 3,
                "HSV roundtrip drifted for {preset:?} -> ({h}, {s}, {v}) -> {back:?}"
            );
        }
    }

    #[test]
    fn tournament_bg_fade_in_does_not_double_fade_glide_backdrop() {
        use saito_assets::{Background, MapEntry, Tiles};
        use saito_battle::kinds::intro::{TournamentIntro, TournamentPhase};

        let mut c: saito_battle::content::Content = testing::build();
        c.define().unwrap_or_else(|e| panic!("{e}"));
        let content = Arc::new(c);
        let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&content));
        testing::on(&mut setup, &content);
        setup.settings.effects |= saito_battle::setup::effects::TOURNAMENT_INTRO;
        let mut b = Battle::new(setup, Arc::clone(&content));
        b.round.intro_bits = 0x13;

        // A scrolling background whose tile pixels are mostly transparent (index 0 -> backdrop 0x0320)
        // with an opaque stripe (index 1 -> 0x27FF), matching backgrounds like EXE3 yoka-net-2.
        let mut tile = vec![0u8; Tiles::TILE];
        tile[..8].fill(1);
        let mut palette = [0u16; 16];
        palette[0] = 0x0320;
        palette[1] = 0x27FF;
        let bg = Background {
            tiles: Tiles { pixels: tile },
            first_tile: 0,
            map: vec![MapEntry { tile: 0, hflip: false, vflip: false, palette: 0 }; 32 * 32],
            map_width: 32,
            map_height: 32,
            palette: Some(palette),
            scroll: (-8, -4),
            ..Background::default()
        };
        let own = content.stage_background().expect("test content stage background");
        let numbers = testing::asset_numbers(&content);
        let bg_slot = numbers.number(saito_content_api::AssetKind::Background, own.0).expect("background number") as usize;
        let mut backgrounds = vec![None; bg_slot + 1];
        backgrounds[bg_slot] = Some(bg);
        let assets = Arc::new(Bundle { backgrounds, ..Bundle::default() });
        b.setup.settings.background = own;

        let mut renderer = Renderer::with_graphics(GameGraphics::new(assets).with_numbers(Arc::new(numbers)));
        renderer.set_enhancements(Enhancements { motion: true, ..Enhancements::NONE }, None);

        for bg_fade in [0xF0u16, 0xC0, 0x80, 0x40] {
            let level = (bg_fade >> 4) as u8;
            let want_backdrop = compose::apply_fade(0x0320, Fade::Black(level));
            let want_tile = compose::apply_fade(0x27FF, Fade::Black(level));
            b.tournament_intro = Some(TournamentIntro { phase: TournamentPhase::BgFadeIn, tick: 0, bg_fade, seed: 42 });

            // Sub-pixel scroll frame (`sub != (0, 0)`): `glide` is active.
            b.round.frames = 1;
            let f_glide = renderer.render(&b, [None; 2]);
            let glide = f_glide.glide.as_ref().expect("sub-pixel scroll frame should emit glide");
            let mut saw_backdrop = false;
            let mut saw_tile = false;
            for y in 0..40 {
                for x in 0..f_glide.width() {
                    let d = f_glide.depth[y * f_glide.width() + x];
                    let fp = f_glide.pixels[y * f_glide.width() + x];
                    let gp = glide.pixels[y * glide.width + x];
                    if d == compose::BACKDROP_DEPTH {
                        assert_eq!(fp, want_backdrop, "frame backdrop mismatch at level {level}");
                        assert_eq!(gp, want_backdrop, "glide backdrop double-faded at level {level}");
                        saw_backdrop = true;
                    } else if d == glide.depth {
                        assert_eq!(fp, want_tile, "frame tile mismatch at level {level}");
                        assert_eq!(gp, want_tile, "glide tile mismatch at level {level}");
                        saw_tile = true;
                    }
                }
            }
            assert!(saw_backdrop && saw_tile, "test frame must contain both backdrop and opaque background pixels");

            // Integer-pixel scroll frame (`sub == (0, 0)`): `glide` is None, backdrop matches glide frames.
            // (`head_start` is 1 on round 0, so `frames = 3` gives `clock.background = 4`, `sub = (0, 0)`.)
            b.round.frames = 3;
            let f_plain = renderer.render(&b, [None; 2]);
            assert!(f_plain.glide.is_none());
            assert!(
                f_plain
                    .pixels
                    .iter()
                    .zip(&f_plain.depth)
                    .any(|(&p, &d)| d == compose::BACKDROP_DEPTH && p == want_backdrop),
                "non-glide backdrop must match glide backdrop at level {level}"
            );
        }
    }

    #[test]
    fn tournament_intro_hologram_freezes_navis_hides_overlays_and_masks_pre_fight_invis() {
        use saito_assets::{SpriteFrame, SpriteSheet, Tiles};
        use saito_battle::collision::f1;
        use saito_battle::kinds::intro::{TournamentIntro, TournamentPhase};
        use saito_battle::object::Vec3;

        let content = testing::content();
        let numbers = testing::asset_numbers(&content);
        let navi_sprite_id = testing::sprite_named(&content, "aura");
        let barrier_sprite_id = testing::sprite_named(&content, "barrier");
        let navi_num = testing::sprite_number(&content, navi_sprite_id);
        let barrier_num = testing::sprite_number(&content, barrier_sprite_id);

        // 2-frame Navi sprite: frame 0 has body part at x=11, frame 1 moves it to x=33.
        // Part 0 is the ground shadow (`x=0`), part 1 is the body.
        let navi_sheet = SpriteSheet {
            category: navi_num.category,
            index: navi_num.index,
            tilesets: vec![Tiles { pixels: vec![1; 4 * Tiles::TILE] }],
            palette_sets: vec![vec![[0x7FFF; 16]]],
            part_lists: vec![
                vec![
                    saito_assets::SpritePart { x: 0, y: 0, width: 8, height: 8, ..Default::default() },
                    saito_assets::SpritePart { x: 11, y: 0, width: 8, height: 8, ..Default::default() },
                ],
                vec![
                    saito_assets::SpritePart { x: 0, y: 0, width: 8, height: 8, ..Default::default() },
                    saito_assets::SpritePart { x: 33, y: 0, width: 8, height: 8, ..Default::default() },
                ],
            ],
            animations: vec![vec![
                SpriteFrame { parts: 0, duration: 1, ..Default::default() },
                SpriteFrame { parts: 1, duration: 1, ..Default::default() },
            ]],
        };
        // Barrier overlay sprite: part 0 is shadow placeholder, part 1 is body at x=66.
        let barrier_sheet = SpriteSheet {
            category: barrier_num.category,
            index: barrier_num.index,
            tilesets: vec![Tiles { pixels: vec![1; 4 * Tiles::TILE] }],
            palette_sets: vec![vec![[0x7FFF; 16]]],
            part_lists: vec![
                vec![
                    saito_assets::SpritePart { x: 0, y: 0, width: 8, height: 8, ..Default::default() },
                    saito_assets::SpritePart { x: 66, y: 0, width: 8, height: 8, ..Default::default() },
                ],
                vec![
                    saito_assets::SpritePart { x: 75, y: 0, width: 8, height: 8, ..Default::default() },
                    saito_assets::SpritePart { x: 77, y: 0, width: 8, height: 8, ..Default::default() },
                ],
            ],
            animations: vec![
                vec![SpriteFrame { parts: 0, duration: 1, ..Default::default() }],
                vec![SpriteFrame { parts: 1, duration: 1, ..Default::default() }],
            ],
        };
        let mut sprites = vec![navi_sheet, barrier_sheet];
        sprites.sort_by_key(|s| (s.category, s.index));
        let assets = Arc::new(Bundle { sprites, ..Bundle::default() });
        let graphics = crate::graphics::Graphics::of(&assets).with_numbers(&numbers);

        let mut stats = testing::megaman_on(&content);
        stats.hp = 300;
        stats.max_hp = 300;
        stats.max_base_hp = 300;
        let mut setup = testing::round_setup(testing::LINK_BATTLE, stats);
        testing::on(&mut setup, &content);
        setup.settings.effects |= saito_battle::setup::effects::TOURNAMENT_INTRO;
        let mut b = Battle::new(setup, Arc::clone(&content));
        b.spawn_actors();

        let p0 = b.player(0).expect("player 0 spawned");
        let p1 = b.player(1).expect("player 1 spawned");
        for p in [p0, p1] {
            let o = b.objects.get_mut(p);
            o.pos = Vec3::default();
            o.flags &= !saito_battle::object::flags::NO_SPRITE_UPDATE;
            o.set_visible(true);
            let s = b.objects.sprite_mut(p);
            s.id = Some(navi_sprite_id);
            s.anim = 0;
            s.steps = 2; // Frame 1 (x=33) if not frozen!
            s.started = true;
            s.look.hflip = false;
            s.look.shadow = saito_battle::object::sprite::Shadow::Ground;
        }
        // Simulate opening StatusBug Invis blinking off on player 1.
        b.create_collision(p1);
        let c1 = b.objects.get(p1).collision.unwrap();
        b.collision.get_mut(c1).f1 |= f1::INVISIBLE;
        b.objects.get_mut(p1).set_visible(false);

        // Spawn a non-combatant barrier overlay object (FirstBarrier visual).
        let barrier_kind = (0..content.defs.kinds.len() as u16)
            .map(saito_content_api::KindHandle)
            .find(|&k| saito_content_api::keys::local(&content.defs.kind(k).key) == "barrier-visual")
            .unwrap_or(saito_content_api::KindHandle(0));
        let barrier = saito_battle::kinds::spawn(&mut b, barrier_kind, saito_content_api::SpawnAt::AfterCurrent, Vec3::default(), [0; 4]).unwrap();
        {
            let bo = b.objects.get_mut(barrier);
            bo.flags &= !saito_battle::object::flags::NO_SPRITE_UPDATE;
            bo.set_visible(true);
        }
        let bs = b.objects.sprite_mut(barrier);
        bs.id = Some(barrier_sprite_id);
        bs.started = true;

        // Spawn a worn body layer attached to p1 (like Bass's cape/arms in owner.related[1]),
        // using anim 1 (x=77). It must render during hologram_phase AND stay solid under
        // pre-fight Invis suppression while non-worn barrier overlays stay hidden.
        let cape = saito_battle::kinds::spawn(&mut b, barrier_kind, saito_content_api::SpawnAt::AfterCurrent, Vec3::default(), [0; 4]).unwrap();
        {
            let co = b.objects.get_mut(cape);
            co.flags &= !saito_battle::object::flags::NO_SPRITE_UPDATE;
            co.related[0] = Some(p1);
            co.set_visible(false);
        }
        let cs = b.objects.sprite_mut(cape);
        cs.id = Some(barrier_sprite_id);
        cs.anim = 1;
        cs.started = true;
        cs.look.shadow = saito_battle::object::sprite::Shadow::WithSprite;
        b.objects.get_mut(p1).related[1] = Some(cape);

        let collect_parts = |b: &Battle| {
            let mut list = objects::SpriteList::default();
            let mut problems = Problems::default();
            objects::queue_objects(b, &graphics, &View::default(), &[0], compose::Size::ORIGINAL, &mut list, &mut problems, false, crate::Enhancements::NONE, None);
            list.into_parts()
        };

        // 1. Hologram Grid phase: frozen at frame 0 (x = 120 + 11 = 131), never frame 1 (153),
        //    ground shadow skipped, barrier overlay hidden (no x = 186), worn cape shown (x = 197),
        //    and Invis p1 stays solid.
        b.tournament_intro = Some(TournamentIntro { phase: TournamentPhase::Grid, tick: 15, bg_fade: 0x100, seed: 42 });
        b.round.battle_time = 0;
        let holo = collect_parts(&b);
        assert_eq!(holo.iter().filter(|p| p.x == 120 + 11).count(), 2, "both Navis render frozen frame 0");
        assert!(!holo.iter().any(|p| p.x == 120 + 33), "Navis must not animate during hologram phase");
        assert!(!holo.iter().any(|p| p.x == 120 + 66), "FirstBarrier/overlays must be hidden during hologram phase");
        assert!(!holo.iter().any(|p| p.x == 120), "combatant ground shadows (Shadow::Ground part 0) must be hidden during hologram phase");
        assert!(holo.iter().any(|p| p.x == 120 + 75), "worn layer part 0 (Shadow::WithSprite, e.g. Bass upper cape / FireMan flame) must render during hologram phase");
        assert!(holo.iter().any(|p| p.x == 120 + 77), "combatant worn layers (e.g. Bass cape/arms) must render during hologram phase");

        // 2. Flash phase (and pre-fight BANNER/CUSTOM while battle_time == 0):
        //    real animated frame (x = 153) & barrier overlay (x = 186) appear, while Invis p1 and its worn layer stay solidly visible.
        b.tournament_intro = Some(TournamentIntro { phase: TournamentPhase::Flash, tick: 4, bg_fade: 0x100, seed: 42 });
        let flash = collect_parts(&b);
        assert_eq!(flash.iter().filter(|p| p.x == 120 + 33).count(), 2, "Invis p1 stays solid during Flash");
        assert!(flash.iter().any(|p| p.x == 120 + 66), "barrier overlay materializes during Flash");
        assert!(flash.iter().any(|p| p.x == 120 + 77), "Invis p1 worn layer stays solid during Flash");

        b.tournament_intro = None;
        b.round.battle_time = 0;
        let pre_fight = collect_parts(&b);
        assert_eq!(pre_fight.iter().filter(|p| p.x == 120 + 33).count(), 2, "Invis p1 stays solid before Round 1 fighting starts");
        assert!(pre_fight.iter().any(|p| p.x == 120 + 77), "Invis p1 worn layer stays solid before Round 1 fighting starts");

        // 3. Once Round 1 real-time fighting starts (battle_time >= 1), Invis p1 and its worn layer hide normally on off-blink ticks.
        b.round.battle_time = 1;
        let fighting = collect_parts(&b);
        assert_eq!(fighting.iter().filter(|p| p.x == 120 + 33).count(), 1, "Invis p1 hides normally once fighting begins");
        assert!(!fighting.iter().any(|p| p.x == 120 + 77), "Invis p1 worn layer hides normally once fighting begins");
    }

    /// S-350: On Fill Screen frames wider or taller than 240x160, an on-screen
    /// sprite's peripheral parts (e.g. Falzar's wings when summoned from col 1/6
    /// or row 1) must not be culled by the GBA's 240x160 culling window while
    /// overlapping the extended frame, whereas objects parked completely past
    /// the GBA culling box stay hidden.
    #[test]
    fn fill_screen_keeps_visible_peripheral_parts_and_keeps_far_offscreen_hidden() {
        use saito_assets::{Bundle, SpriteFrame, SpriteSheet, Tiles};
        use saito_battle::object::Vec3;

        let content = testing::content();
        let mut s = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&content));
        testing::on(&mut s, &content);
        let mut b = Battle::new(s, Arc::clone(&content));
        b.spawn_actors();
        let numbers = testing::asset_numbers(&content);
        let sprite_id = saito_battle::content::SpriteId(0);
        let num = numbers.sprite(sprite_id.0).unwrap();

        // Simulate Falzar's wing parts:
        // - part 0: body inside 240x160 (x = -22, y = -20, 32x32)
        // - part 1: outer wing past GBA left cull at col 1 (x = -88, y = -47, 64x64) -> px = 20 - 88 = -68 < -64
        // - part 2: high wing tip past GBA top cull at row 1 (x = 8, y = -85, 32x32) -> py = 48 - 85 = -37 < -32
        // Separate anim 1 simulates Falzar's third piece (only outer wing tip at x = -120, 32x32 -> px = -100).
        let sheet = SpriteSheet {
            category: num.category,
            index: num.index,
            tilesets: vec![Tiles { pixels: vec![1; 64 * Tiles::TILE] }],
            palette_sets: vec![vec![[0x7FFF; 16]]],
            part_lists: vec![
                vec![
                    saito_assets::SpritePart { x: -22, y: -20, width: 32, height: 32, ..Default::default() },
                    saito_assets::SpritePart { x: -88, y: -47, width: 64, height: 64, ..Default::default() },
                    saito_assets::SpritePart { x: 8, y: -85, width: 32, height: 32, ..Default::default() },
                ],
                vec![saito_assets::SpritePart { x: -120, y: -78, width: 32, height: 32, ..Default::default() }],
            ],
            animations: vec![
                vec![SpriteFrame { tileset: 0, palette_set: 0, parts: 0, duration: 1, flags: 0 }],
                vec![SpriteFrame { tileset: 0, palette_set: 0, parts: 1, duration: 1, flags: 0 }],
            ],
        };
        let assets = Arc::new(Bundle { sprites: vec![sheet], ..Bundle::default() });
        let graphics = crate::graphics::Graphics::of(&assets).with_numbers(&numbers);

        // Hide the two default players so only our test summons/effects draw.
        for side in 0..2 {
            if let Some(p) = b.player(side) {
                b.objects.get_mut(p).set_visible(false);
            }
        }
        let kind = (0..content.defs.kinds.len() as u16)
            .map(saito_content_api::KindHandle)
            .find(|&k| saito_content_api::keys::local(&content.defs.kind(k).key) == "attachment")
            .unwrap_or(saito_content_api::KindHandle(0));

        let spawn_piece = |b: &mut Battle, pos: Vec3, anim: u8, hflip: bool| {
            let r = saito_battle::kinds::spawn(b, kind, saito_content_api::SpawnAt::AfterCurrent, pos, [0; 4]).unwrap();
            let o = b.objects.get_mut(r);
            o.flags &= !saito_battle::object::flags::NO_SPRITE_UPDATE;
            o.set_visible(true);
            let sp = b.objects.sprite_mut(r);
            sp.load(sprite_id);
            sp.anim = anim;
            sp.look.shadow = saito_battle::object::sprite::Shadow::WithSprite;
            sp.look.hflip = hflip;
            r
        };

        // Left side col 1, row 1, z = 36 -> projected (20, 48).
        let pos_left = Vec3::px(-100, 4, 36);
        let _body_l = spawn_piece(&mut b, pos_left, 0, false);
        let _tip_l = spawn_piece(&mut b, pos_left, 1, false);
        // Right side col 6, row 1, z = 36, hflip = true -> projected (220, 48).
        let pos_right = Vec3::px(100, 4, 36);
        let _body_r = spawn_piece(&mut b, pos_right, 0, true);
        // Far off-screen parked non-combatant (like WaveArm at x = 0xF0 -> projected x = 360).
        let _far = spawn_piece(&mut b, Vec3::px(240, 28, 0), 0, false);

        let collect = |b: &Battle, size: compose::Size| {
            let mut list = objects::SpriteList::default();
            let mut problems = Problems::default();
            objects::queue_objects(b, &graphics, &View::default(), &[0, 1], size, &mut list, &mut problems, false, Enhancements::ALL, None);
            list.into_parts()
        };

        // At 240x160, original GBA culling drops outer wings (-68 < -64, 308 >= 305), tip (-100), and top (-37 < -32).
        let orig = collect(&b, compose::Size::ORIGINAL);
        assert!(!orig.iter().any(|p| p.x == -68), "240x160 keeps exact GBA left cull");
        assert!(!orig.iter().any(|p| p.x == 244), "240x160 keeps exact GBA right cull");
        assert!(!orig.iter().any(|p| p.x == -100), "240x160 keeps exact GBA wing-tip cull");
        assert!(!orig.iter().any(|p| p.y == -37), "240x160 keeps exact GBA top cull");

        // At 347x160 (Fill Screen landscape, x = -53..294), both 64x64 outer wings appear, while far x=360 stays hidden.
        let wide = collect(&b, compose::Size::new(347, 160));
        assert!(wide.iter().any(|p| p.x == -68 && p.width == 64), "left outer wing visible on 347x160");
        assert!(wide.iter().any(|p| p.x == 244 && p.width == 64), "right outer wing visible on 347x160");
        assert!(!wide.iter().any(|p| p.x > 300), "far off-screen non-combatant stays hidden");

        // At 427x160 (wider Fill Screen, x = -93..334), even the separate wing-tip piece (-100..-68) appears.
        let ultrawide = collect(&b, compose::Size::new(427, 160));
        assert!(ultrawide.iter().any(|p| p.x == -100 && p.width == 32), "wing-tip piece visible on 427x160");
        assert!(!ultrawide.iter().any(|p| p.x > 330), "far off-screen non-combatant stays hidden even on ultrawide");

        // At 240x320 (portrait Fill Screen, y = -80..240), upper wing parts above y=0 appear.
        let tall = collect(&b, compose::Size::new(240, 320));
        assert!(tall.iter().any(|p| p.y == -37 && p.height == 32), "upper wing visible on portrait 240x320");

        // Smooth-motion edge case: at 376x160 (min_x = -68), the 32px wing tip (-100..-68)
        // sits flush on the left boundary; with sub-pixel fine offset it is still kept for Overlay::of.
        let edge = collect(&b, compose::Size::new(376, 160));
        assert!(edge.iter().any(|p| p.x == -100 && p.width == 32), "1px guard band keeps smooth-motion boundary part");

        // Vanished clone parked overhead at z = 160 (p.y = -28 on row 3) with Shadow::Ground:
        // its ground shadow passes GBA culling, but body parts must NOT reappear on 240x320 Fill Screen.
        let shadow_clone = spawn_piece(&mut b, Vec3::px(-60, 52, 160), 0, false);
        b.objects.sprite_mut(shadow_clone).look.shadow = saito_battle::object::sprite::Shadow::Ground;
        let tall_with_clone = collect(&b, compose::Size::new(240, 320));
        assert!(
            !tall_with_clone.iter().any(|p| p.x == 60 - 88 && p.y == -28 - 47),
            "ground shadow alone must not restore vanished overhead body parts on tall Fill Screen"
        );

        // Restored Fill Screen peripheral parts must not consume MAX_PARTS and discard the sprite or HUD.
        let mut near_full = objects::SpriteList::default();
        let dummy_tiles = Tiles { pixels: vec![1; Tiles::TILE] };
        let dummy = SpritePart {
            x: 0,
            y: 0,
            width: 8,
            height: 8,
            tiles: &dummy_tiles,
            first_tile: 0,
            hflip: false,
            vflip: false,
            palette: [0; 16],
            priority: 2,
            alpha: None,
            mosaic: None,
            vscale: None,
            affine: None,
            fade: None,
            clip: None,
            anchor: compose::Anchor::CENTER,
        };
        for _ in 0..(objects::MAX_PARTS - 2) {
            near_full.insert_at(0, 0, vec![dummy.clone()]);
        }
        // Keep only _body_l visible (1 GBA part + 1 Fill Screen outer wing part at 347x160).
        for r in b.objects.in_order().collect::<Vec<_>>() {
            if r != _body_l {
                b.objects.get_mut(r).set_visible(false);
            }
        }
        let mut problems = Problems::default();
        objects::queue_objects(&b, &graphics, &View::default(), &[0, 1], compose::Size::new(347, 160), &mut near_full, &mut problems, false, Enhancements::ALL, None);
        // 1 GBA part used -> count is 127, so 1 HUD slot still remains!
        near_full.insert_at(0, 0, vec![SpritePart { x: 77, ..dummy }]);
        let parts = near_full.into_parts();
        assert!(parts.iter().any(|p| p.x == 20 - 22), "on-screen body must not be discarded by restored wing part");
        assert!(parts.iter().any(|p| p.x == -68 && p.width == 64), "restored peripheral wing part draws");
        assert!(parts.iter().any(|p| p.x == 77), "restored peripheral part must not displace subsequent HUD part");
    }

    /// S-351: Combatants parked off the original 240x160 screen (GroundCross `AWAY = 0xB4_0000`,
    /// ToadMan `panel (0, 0)`, ShadowMan `AWAY = 0xA0_0000`) and their riding overlays must not
    /// become visible in Fill Screen margins, while independent effects on the field stay shown.
    #[test]
    fn fill_screen_hides_parked_offscreen_combatants_and_their_overlays() {
        use saito_assets::{Bundle, SpriteFrame, SpriteSheet, Tiles};
        use saito_battle::object::Vec3;

        let content = testing::content();
        let mut s = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&content));
        testing::on(&mut s, &content);
        let mut b = Battle::new(s, Arc::clone(&content));
        b.spawn_actors();
        let numbers = testing::asset_numbers(&content);
        let sprite_id = saito_battle::content::SpriteId(0);
        let num = numbers.sprite(sprite_id.0).unwrap();

        let sheet = SpriteSheet {
            category: num.category,
            index: num.index,
            tilesets: vec![Tiles { pixels: vec![1; 4 * Tiles::TILE] }],
            palette_sets: vec![vec![[0x7FFF; 16]]],
            part_lists: vec![vec![saito_assets::SpritePart { x: -16, y: -16, width: 32, height: 32, ..Default::default() }]],
            animations: vec![vec![SpriteFrame::default()]],
        };
        let assets = Arc::new(Bundle { sprites: vec![sheet], ..Bundle::default() });
        let graphics = crate::graphics::Graphics::of(&assets).with_numbers(&numbers);

        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        for p in [p0, p1] {
            let o = b.objects.get_mut(p);
            o.flags &= !saito_battle::object::flags::NO_SPRITE_UPDATE;
            o.set_visible(true);
            let sp = b.objects.sprite_mut(p);
            sp.load(sprite_id);
            sp.look.shadow = saito_battle::object::sprite::Shadow::WithSprite;
        }
        // p0 parked like GroundCross (`AWAY = 0xB4_0000` -> projected x = 300).
        b.objects.get_mut(p0).pos = Vec3::px(0xB4, 28, 0);
        // p1 parked like ToadMan (`panel (0, 0)` -> projected x = -20, y = 60).
        b.objects.get_mut(p1).pos = Vec3::px(-140, -20, 0);

        // Attach a riding overlay to p0 at p0's off-screen parking spot, and an
        // independent on-field effect whose `related[0]` is p1 (e.g. a flight/effect).
        let kind = (0..content.defs.kinds.len() as u16)
            .map(saito_content_api::KindHandle)
            .find(|&k| saito_content_api::keys::local(&content.defs.kind(k).key) == "attachment")
            .unwrap_or(saito_content_api::KindHandle(0));
        let overlay = saito_battle::kinds::spawn(&mut b, kind, saito_content_api::SpawnAt::AfterCurrent, Vec3::px(0xB4, 28, 0), [0; 4]).unwrap();
        {
            let o = b.objects.get_mut(overlay);
            o.flags &= !saito_battle::object::flags::NO_SPRITE_UPDATE;
            o.set_visible(true);
            o.related[0] = Some(p0);
            let sp = b.objects.sprite_mut(overlay);
            sp.load(sprite_id);
            sp.look.shadow = saito_battle::object::sprite::Shadow::WithSprite;
        }
        let field_effect = saito_battle::kinds::spawn(&mut b, kind, saito_content_api::SpawnAt::AfterCurrent, Vec3::px(-60, 28, 0), [0; 4]).unwrap();
        {
            let o = b.objects.get_mut(field_effect);
            o.flags &= !saito_battle::object::flags::NO_SPRITE_UPDATE;
            o.set_visible(true);
            o.related[0] = Some(p1);
            let sp = b.objects.sprite_mut(field_effect);
            sp.load(sprite_id);
            sp.look.shadow = saito_battle::object::sprite::Shadow::WithSprite;
        }

        let collect = |b: &Battle, size: compose::Size, mirror: bool| {
            let mut list = objects::SpriteList::default();
            let mut problems = Problems::default();
            objects::queue_objects(b, &graphics, &View { mirror, ..View::default() }, &[0, 1], size, &mut list, &mut problems, false, Enhancements::ALL, None);
            list.into_parts()
        };

        // On Fill Screen (both normal and mirrored), both parked combatants and p0's overlay are hidden;
        // only the on-field effect (x = 60 - 16 = 44, or mirrored 180 - 16 = 164) is drawn.
        let wide = collect(&b, compose::Size::new(427, 160), false);
        assert_eq!(wide.iter().map(|p| p.x).collect::<Vec<_>>(), vec![44]);
        let wide_m = collect(&b, compose::Size::new(427, 160), true);
        assert_eq!(wide_m.iter().map(|p| p.x).collect::<Vec<_>>(), vec![164]);

        // ShadowMan-style vertical off-screen hide (`z = 0xA0_0000` -> y < 0) is hidden on tall Fill Screen.
        b.objects.get_mut(p0).pos = Vec3::px(-60, 28, 0xA0);
        b.objects.get_mut(overlay).pos = Vec3::px(-60, 28, 0xA0);
        let tall = collect(&b, compose::Size::new(240, 320), false);
        assert_eq!(tall.iter().map(|p| p.x).collect::<Vec<_>>(), vec![44]);

        // Once p0 returns to a valid panel, p0 and its overlay reappear even under camera shake.
        b.objects.get_mut(p0).pos = Vec3::px(-100, 4, 0);
        b.objects.get_mut(overlay).pos = Vec3::px(-100, 4, 0);
        let mut list = objects::SpriteList::default();
        let mut problems = Problems::default();
        let shaken = View { camera: (6 << 16, -6 << 16, 0), ..View::default() };
        objects::queue_objects(&b, &graphics, &shaken, &[0, 1], compose::Size::new(427, 160), &mut list, &mut problems, false, Enhancements::ALL, None);
        assert_eq!(list.into_parts().len(), 3, "returned combatant + overlay + field effect all draw");

        // An actively charging combatant with a live collision region (e.g. ChargeMan at wx = 120..138)
        // stays visible symmetrically in both normal and mirrored views.
        b.create_collision(p0);
        let c0 = b.objects.get(p0).collision.unwrap();
        b.collision.get_mut(c0).region = Some(saito_content_api::RegionHandle(0));
        b.objects.get_mut(p0).pos = Vec3::px(126, 28, 0);
        b.objects.get_mut(overlay).set_visible(false);
        let charging_normal = collect(&b, compose::Size::new(427, 160), false);
        let charging_mirrored = collect(&b, compose::Size::new(427, 160), true);
        assert!(charging_normal.iter().any(|p| p.x == 120 + 126 - 16), "charging combatant visible in normal view");
        assert!(charging_mirrored.iter().any(|p| p.x == 120 - 126 - 16), "charging combatant visible in mirrored view");
    }

    #[test]
    fn fill_screen_hides_off_field_sentinel_effects_while_keeping_edge_slashes() {
        use saito_assets::{Bundle, SpriteFrame, SpriteSheet, Tiles};
        use saito_battle::object::Vec3;

        let content = testing::content();
        let mut s = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&content));
        testing::on(&mut s, &content);
        let mut b = Battle::new(s, Arc::clone(&content));
        b.spawn_actors();
        for side in 0..2 {
            if let Some(p) = b.player(side) {
                b.objects.get_mut(p).set_visible(false);
            }
        }
        let numbers = testing::asset_numbers(&content);
        let sprite_id = saito_battle::content::SpriteId(0);
        let num = numbers.sprite(sprite_id.0).unwrap();

        let sheet = SpriteSheet {
            category: num.category,
            index: num.index,
            tilesets: vec![Tiles { pixels: vec![1; 4 * Tiles::TILE] }],
            palette_sets: vec![vec![[0x7FFF; 16]]],
            part_lists: vec![vec![saito_assets::SpritePart { x: -16, y: -16, width: 32, height: 32, ..Default::default() }]],
            animations: vec![vec![SpriteFrame::default()]],
        };
        let assets = Arc::new(Bundle { sprites: vec![sheet], ..Bundle::default() });
        let graphics = crate::graphics::Graphics::of(&assets).with_numbers(&numbers);

        let spawn_effect = |b: &mut Battle, pos: Vec3| {
            let r = saito_battle::kinds::spawn_engine(b, saito_battle::kinds::EngineKind::Effect, pos, [0; 4]).unwrap();
            let o = b.objects.get_mut(r);
            o.flags &= !saito_battle::object::flags::NO_SPRITE_UPDATE;
            o.set_visible(true);
            let sp = b.objects.sprite_mut(r);
            sp.load(sprite_id);
            sp.look.shadow = saito_battle::object::sprite::Shadow::WithSprite;
            r
        };

        // DeltaRay missed target mark: `field.center(0, 0)` -> `(-140, -20, 0)` (projected `(-20, 60)` / mirrored `(260, 60)`).
        let _missed_mark = spawn_effect(&mut b, Vec3::px(-140, -20, 0));
        // Far off-screen sentinel effect.
        let _far_effect = spawn_effect(&mut b, Vec3::px(200, 28, 0));
        // Legitimate on-row off-edge sword slash at panel (7, 1) -> `(140, 4, 16)` (projected `(260, 68)`).
        let _edge_slash = spawn_effect(&mut b, Vec3::px(140, 4, 16));
        // Legitimate on-field jittered effect above row 1 -> `(-100, -12, 60)` (projected `(20, 8)`, top at `-8`).
        let _high_jitter = spawn_effect(&mut b, Vec3::px(-100, -12, 60));

        let collect = |size: compose::Size, mirror: bool| {
            let mut list = objects::SpriteList::default();
            let mut problems = Problems::default();
            objects::queue_objects(&b, &graphics, &View { mirror, ..View::default() }, &[0, 1], size, &mut list, &mut problems, false, Enhancements::ALL, None);
            list.into_parts()
        };

        // Wide Fill Screen (normal & mirrored): off-field (0,0) mark and far effect stay hidden; edge slash stays shown.
        let wide = collect(compose::Size::new(347, 160), false);
        assert!(!wide.iter().any(|p| p.x == -20 - 16 && p.y == 60 - 16), "panel (0,0) effect must be hidden in normal Fill Screen");
        assert!(!wide.iter().any(|p| p.x == 320 - 16), "far off-screen effect must be hidden in Fill Screen");
        assert!(wide.iter().any(|p| p.x == 260 - 16 && p.y == 68 - 16), "on-row edge slash stays visible in normal Fill Screen");

        let wide_m = collect(compose::Size::new(347, 160), true);
        assert!(!wide_m.iter().any(|p| p.x == 260 - 16 && p.y == 60 - 16), "panel (0,0) effect must be hidden in mirrored Fill Screen");
        assert!(wide_m.iter().any(|p| p.x == -20 - 16 && p.y == 68 - 16), "on-row edge slash stays visible in mirrored Fill Screen");

        // Tall Fill Screen: jittered effect on a valid column with `wy < 0` stays visible while (0,0) stays hidden.
        let tall = collect(compose::Size::new(240, 320), false);
        assert!(tall.iter().any(|p| p.x == 20 - 16 && p.y == 8 - 16), "on-column jittered effect stays visible on tall Fill Screen");
        assert!(!tall.iter().any(|p| p.x == -20 - 16 && p.y == 60 - 16), "panel (0,0) effect stays hidden on tall Fill Screen");
    }

    #[test]
    fn fill_screen_closes_exe4_bass_dark_overload_blast_mirror_cap() {
        use saito_assets::{SpriteFrame, SpriteSheet, Tiles};
        use saito_battle::object::Vec3;
        use saito_content_api::{AssetKind, AssetNames, PackKind, PackManifest};

        let clean_content = testing::content();
        let mut raw_content = (*clean_content).clone();
        let mut entries: Vec<(AssetKind, String)> = raw_content.assets.all().map(|(k, n)| (k, n.to_string())).collect();
        entries.push((AssetKind::Sprite, "exe45:bass".into()));
        raw_content.assets = AssetNames::of(entries);
        raw_content.scripts.packs = vec![PackManifest { id: "exe45".into(), kind: PackKind::Game, depends: Vec::new() }];
        raw_content.rules.as_mut().unwrap().effects.sprite_depth = saito_battle::content::SpriteDepth::GroundAndPriority;
        let content = Arc::new(raw_content);

        let mut s = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&clean_content));
        testing::on(&mut s, &clean_content);
        let mut b = Battle::new(s, Arc::clone(&clean_content));
        b.spawn_actors();
        b.content = Arc::clone(&content);

        let bass_id = saito_battle::content::SpriteId(content.assets.handle(AssetKind::Sprite, "exe45:bass").unwrap());
        let mut numbers = testing::asset_numbers(&clean_content);
        numbers.sprites = content
            .assets
            .list(AssetKind::Sprite)
            .iter()
            .enumerate()
            .map(|(i, name)| match name.as_str() {
                "exe45:bass" => saito_content_api::SpriteNumber { category: 0x08, index: 0x19 },
                _ => saito_content_api::SpriteNumber { category: 0x70, index: i as u8 },
            })
            .collect();

        // Two frames matching ROM `08-19` anim 35:
        // - frame 0 (full blast, `x = 40..120`, peak at `x = 100`): left arc part `[40..72)` + center `[88..120)`
        // - frame 1 (small open/close, `x = 80..120`, peak at `x = 104`): left arc `[80..88)` + center `[88..120)`
        let mut animations = vec![vec![SpriteFrame::default()]; 36];
        animations[35] = vec![
            SpriteFrame { parts: 0, duration: 3, ..SpriteFrame::default() },
            SpriteFrame { parts: 1, duration: 3, ..SpriteFrame::default() },
        ];
        let sheet = SpriteSheet {
            category: 0x08,
            index: 0x19,
            tilesets: vec![Tiles { pixels: vec![1; 16 * Tiles::TILE] }],
            palette_sets: vec![vec![[0x7FFF; 16]]],
            part_lists: vec![
                vec![
                    saito_assets::SpritePart { x: 88, y: -32, width: 32, height: 32, ..Default::default() },
                    saito_assets::SpritePart { x: 40, y: -32, width: 32, height: 32, ..Default::default() },
                ],
                vec![
                    saito_assets::SpritePart { x: 88, y: -32, width: 32, height: 32, ..Default::default() },
                    saito_assets::SpritePart { x: 80, y: -32, width: 8, height: 32, ..Default::default() },
                ],
            ],
            animations,
        };
        let assets = Arc::new(Bundle { sprites: vec![sheet], ..Bundle::default() });
        let graphics = crate::graphics::Graphics::of(&assets).with_numbers(&numbers);

        let kind = (0..content.defs.kinds.len() as u16)
            .map(saito_content_api::KindHandle)
            .next()
            .unwrap();
        let blast = saito_battle::kinds::spawn(&mut b, kind, saito_content_api::SpawnAt::AfterCurrent, Vec3::px(0, 0x24, 1), [0; 4]).unwrap();
        {
            let o = b.objects.get_mut(blast);
            o.flags &= !saito_battle::object::flags::NO_SPRITE_UPDATE;
            o.set_visible(true);
            let sp = b.objects.sprite_mut(blast);
            sp.load(bass_id);
            sp.anim = 35;
            sp.steps = 0;
            sp.look.shadow = saito_battle::object::sprite::Shadow::WithSprite;
        }

        let collect = |b: &Battle, size: compose::Size, view: View| {
            let mut list = objects::SpriteList::default();
            let mut problems = Problems::default();
            objects::queue_objects(b, &graphics, &view, &[0], size, &mut list, &mut problems, false, Enhancements::ALL, None);
            list.into_parts()
        };

        // 1. Original 240x160 emits only the two ROM parts, no mirrored cap.
        let orig = collect(&b, compose::Size::ORIGINAL, View::default());
        assert_eq!(orig.len(), 2);
        assert!(orig.iter().all(|p| p.clip.is_none()));

        // 2. Fill Screen 360x160 (`origin_x = 60`): full frame (`axis_x = 100`) mirrors `[40..72)` to `[128..160)`
        //    -> screen `x = 120 + 128 = 248`, hflipped, clipped strictly to `[60 + 240, 360] = [300, 360]`.
        let wide = collect(&b, compose::Size::new(360, 160), View::default());
        assert_eq!(wide.len(), 3);
        let cap = wide.iter().find(|p| p.clip.is_some()).expect("mirrored cap part");
        assert_eq!(cap.x, 248);
        assert!(cap.hflip);
        assert_eq!(cap.clip, Some([300, 360]));

        // 3. Mirrored view (`hflip = true`): seam at left edge `origin_x = 60`, cap at `x = 120 - 160 = -40`.
        let wide_m = collect(&b, compose::Size::new(360, 160), View { mirror: true, ..View::default() });
        assert_eq!(wide_m.len(), 3);
        let cap_m = wide_m.iter().find(|p| p.clip.is_some()).expect("left-side mirrored cap");
        assert_eq!(cap_m.x, -40);
        assert!(!cap_m.hflip);
        assert_eq!(cap_m.clip, Some([0, 60]));

        // 4. Horizontal camera shake shifts the seam with `p.x` so there is no gap or overlap.
        let shaken = collect(&b, compose::Size::new(360, 160), View { camera: (4 << 16, 0, 0), ..View::default() });
        let cap_s = shaken.iter().find(|p| p.clip.is_some()).expect("shaken cap");
        assert_eq!(cap_s.x, 244);
        assert_eq!(cap_s.clip, Some([296, 360]));

        // 5. Small open/close frame (`x = 80..120`, `axis_x = 104`) mirrors `[80..88)` to `[120..128)` -> `x = 240`.
        b.objects.sprite_mut(blast).steps = 3;
        let small = collect(&b, compose::Size::new(360, 160), View::default());
        assert_eq!(small.len(), 3);
        let small_cap = small.iter().find(|p| p.clip.is_some()).expect("small frame cap");
        assert_eq!(small_cap.x, 240);
        assert_eq!(small_cap.clip, Some([300, 360]));
    }
}
