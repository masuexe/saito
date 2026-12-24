//! The selected game's look (`docs/ui-themes.md`): the theme's colors, optional custom
//! backdrop/fonts, and the ground behind the menus.
//!
//! Driven by the active theme (`crate::themes::ResolvedTheme`: built-in `pet-hd` or any user `.saitotheme`
//! plugin). Switching themes updates `Theme` immediately without restarting; switching games sweeps the new
//! game's ground across the window and cross-fades the colors over `Theme.settle`.

use saito_ui::{AppWindow, CircuitSegment, Ground, Look, PatternPaths, Theme};
use slint::{Color, ComponentHandle, Image, Model, ModelRc, VecModel};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::rc::Rc;
use std::time::Duration;
use web_time::Instant;

/// UI color & surface tone configuration passed from `Settings` into [`Looks`] (`S-279`, `S-302`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UiColorConfig {
    pub global: String,
    pub secondary: String,
    pub secondary_by_game: BTreeMap<String, String>,
    pub per_game: bool,
    pub by_game: BTreeMap<String, String>,
    pub light: bool,
    pub shift: i8,
}

fn luminance(c: Color) -> f32 {
    let linear = |v: u8| {
        let x = f32::from(v) / 255.0;
        if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * linear(c.red()) + 0.7152 * linear(c.green()) + 0.0722 * linear(c.blue())
}

fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

// Preserve the swatch and adjust foreground colors if they would disappear.
fn legible(fg: Color, bg: Color) -> Color {
    let ink = if luminance(bg) > 0.179 { Color::from_rgb_u8(0, 0, 0) } else { Color::from_rgb_u8(255, 255, 255) };
    (0..=10).map(|i| fg.mix(&ink, 1.0 - i as f32 / 10.0)).find(|&c| contrast(c, bg) >= 4.5).unwrap_or(ink)
}

// Keep the selected color between the two stops. Near the contrast threshold only
// shade away from the label, so the text stays readable across the entire button.
fn secondary_surface(fill: Color) -> (Color, Color, Color) {
    let white = Color::from_rgb_u8(255, 255, 255);
    let ink = if contrast(white, fill) >= 4.5 { white } else { legible(Color::from_rgb_u8(12, 25, 44), fill) };
    let top = fill.brighter(0.32).mix(&white, 0.94);
    let bottom = fill.darker(0.24);
    let readable = |stop| if contrast(ink, stop) >= 4.5 { stop } else { fill };
    (readable(top), readable(bottom), ink)
}

impl UiColorConfig {
    pub fn secondary_for(&self, game: Option<&str>) -> &str {
        if self.per_game {
            game.and_then(|g| self.secondary_by_game.get(g)).map(String::as_str).unwrap_or("")
        } else {
            &self.secondary
        }
    }

    fn secondary_fill(&self, game: Option<&str>, cursor: Color) -> Color {
        crate::themes::ui_color_swatch(self.secondary_for(game), cursor)
    }

    fn apply_secondary(&self, theme: &Theme, game: Option<&str>, look: &Look) {
        let fill = self.secondary_fill(game, look.cursor);
        theme.set_secondary(fill);
        let (top, bottom, ink) = secondary_surface(fill);
        theme.set_secondary_top(top);
        theme.set_secondary_bot(bottom);
        theme.set_secondary_ink(ink);
        theme.set_warning_text(legible(Color::from_rgb_u8(255, 184, 77), look.panel));
        theme.set_secondary_text(legible(fill, look.panel));
        theme.set_detail(legible(look.cursor, look.panel));
    }

    pub fn spec_for(&self, game: Option<&str>) -> &str {
        if self.per_game {
            game.and_then(|g| self.by_game.get(g))
                .map(|s| s.as_str())
                .unwrap_or("")
        } else {
            &self.global
        }
    }
}

/// The most grounds there are at once: a change over a change over a change; one more drops the oldest.
const MOST_GROUNDS: usize = 4;

/// How long after the last ground's sweep began those under it are dropped: its sweep, and a little for the
/// frame its clock starts in.
const SWEPT: Duration = Duration::from_millis(60);

/// The looks, active UI theme, UI color override, animated backdrop, and any game-change transition under way.
pub struct Looks {
    /// The active resolved theme.
    active: crate::themes::ResolvedTheme,
    /// Optional UI accent color & surface tone configuration (`S-279`, `S-302`).
    ui_color: UiColorConfig,
    /// Whether the Legacy Collection animated backdrop video is enabled.
    animated_backdrop: bool,
    /// Current animated backdrop video player, if a Legacy Collection video source was found.
    backdrop_player: Option<crate::backdrop::BackdropPlayer>,
    /// Last backdrop source that failed to start, to avoid retrying every frame until replaced.
    failed_backdrop: Option<saito_extract::BackdropSource>,
    /// The look shown, or being changed to.
    target: Look,
    /// The colors' cross-fade under way: since when.
    fading: Option<Instant>,
    /// A change's ground, to come in at the next frame.
    coming: Option<Ground>,
    /// The grounds the window shows, the last on top, and when each came.
    grounds: Rc<VecModel<Ground>>,
    came: Vec<Instant>,
}

impl Looks {
    /// Activate `theme_id` (defaulting to `pet-hd` if unknown), with optional `ui_color` and animated backdrop.
    pub fn new(
        ui: &AppWindow,
        theme_id: &str,
        ui_color: UiColorConfig,
        animated_backdrop: bool,
        backdrop_source: Option<saito_extract::BackdropSource>,
    ) -> Looks {
        let active = crate::themes::resolve_in(&crate::paths::themes(), theme_id);
        apply_theme_globals(ui, &active);
        let plain = crate::themes::apply_ui_color_styled(
            &active.default_look,
            ui_color.spec_for(None),
            ui_color.light,
            ui_color.shift,
        );
        let theme = ui.global::<Theme>();
        ui_color.apply_secondary(&theme, None, &plain);
        theme.set_was(plain.clone());
        theme.set_look(plain.clone());
        theme.set_fade(1.0);
        let grounds = Rc::new(VecModel::from(vec![Ground { look: plain.clone(), from: 0 }]));
        ui.global::<saito_ui::Shell>().set_grounds(ModelRc::from(grounds.clone()));
        let (backdrop_player, failed_backdrop) = if animated_backdrop {
            match backdrop_source {
                Some(src) => match crate::backdrop::BackdropPlayer::start(src.clone()) {
                    Some(p) => (Some(p), None),
                    None => (None, Some(src)),
                },
                None => (None, None),
            }
        } else {
            (None, None)
        };
        if backdrop_player.is_none() {
            theme.set_animated_backdrop_opacity(0.0);
        }
        Looks {
            active,
            ui_color,
            animated_backdrop,
            backdrop_player,
            failed_backdrop,
            target: plain,
            fading: None,
            coming: None,
            grounds,
            came: vec![Instant::now()],
        }
    }

    /// Hot-switch the active UI theme and immediately re-apply `current_game`'s look.
    pub fn set_theme(&mut self, ui: &AppWindow, theme_id: &str, current_game: Option<&str>) {
        self.active = crate::themes::resolve_in(&crate::paths::themes(), theme_id);
        apply_theme_globals(ui, &self.active);
        self.apply_immediate(ui, current_game);
    }

    /// Hot-switch the UI accent color & surface tone configuration (`S-279`, `S-302`).
    pub fn set_ui_color_config(&mut self, ui: &AppWindow, ui_color: UiColorConfig, preview_game: Option<&str>) {
        self.ui_color = ui_color;
        self.apply_immediate(ui, preview_game);
    }

    /// Return the base theme's cursor color for `game` (used as fallback swatch when "Follow game" is selected).
    pub fn base_cursor_color(&self, game: Option<&str>) -> Color {
        match game {
            Some(g) => self.active.games.get(g).unwrap_or(&self.active.default_look).cursor,
            None => self.active.default_look.cursor,
        }
    }

    /// Toggle the Legacy Collection animated backdrop video live (S-279).
    pub fn set_animated_backdrop(
        &mut self,
        ui: &AppWindow,
        enabled: bool,
        backdrop_source: Option<saito_extract::BackdropSource>,
    ) {
        self.animated_backdrop = enabled;
        self.failed_backdrop = None;
        if !enabled {
            self.backdrop_player = None;
            let theme = ui.global::<Theme>();
            theme.set_animated_backdrop_opacity(0.0);
            theme.set_animated_backdrop(Image::default());
        } else if self.backdrop_player.is_none() {
            if let Some(src) = backdrop_source {
                self.backdrop_player = crate::backdrop::BackdropPlayer::start(src.clone());
                if self.backdrop_player.is_none() {
                    self.failed_backdrop = Some(src);
                }
            }
        }
    }

    /// Clear any cached backdrop start failure (e.g. after importing a fresh `v1.dat` / `v2.dat`).
    pub fn reset_backdrop_retry(&mut self) {
        self.failed_backdrop = None;
    }

    /// Attach or swap the Legacy Collection animated backdrop source when ROMs / collection paths change.
    pub fn sync_backdrop_source(&mut self, ui: &AppWindow, source: Option<saito_extract::BackdropSource>) {
        if !self.animated_backdrop {
            return;
        }
        let same = match (&self.backdrop_player, &source) {
            (Some(p), Some(s)) => p.source() == s,
            (None, None) => true,
            (None, Some(s)) => self.failed_backdrop.as_ref() == Some(s),
            _ => false,
        };
        if same {
            return;
        }
        self.failed_backdrop = None;
        self.backdrop_player = match source {
            Some(src) => match crate::backdrop::BackdropPlayer::start(src.clone()) {
                Some(p) => Some(p),
                None => {
                    self.failed_backdrop = Some(src);
                    None
                }
            },
            None => None,
        };
        if self.backdrop_player.is_none() {
            let theme = ui.global::<Theme>();
            theme.set_animated_backdrop_opacity(0.0);
            theme.set_animated_backdrop(Image::default());
        }
    }

    fn apply_immediate(&mut self, ui: &AppWindow, current_game: Option<&str>) {
        let look = self.look_of_opt(current_game);
        let theme = ui.global::<Theme>();
        self.ui_color.apply_secondary(&theme, current_game, &look);
        theme.set_was(look.clone());
        theme.set_look(look.clone());
        theme.set_fade(1.0);
        self.target = look.clone();
        self.fading = None;
        self.coming = None;
        self.grounds.set_vec(vec![Ground { look, from: 0 }]);
        self.came = vec![Instant::now()];
    }

    /// The active theme's resolved ID.
    pub fn theme_id(&self) -> &str {
        &self.active.id
    }

    /// Whether an animated backdrop video player is currently loaded.
    pub fn has_animated_backdrop(&self) -> bool {
        self.backdrop_player.is_some()
    }

    /// Show game `game`'s look, its ground sweeping in from side `from` (-1 the left, 1 the right); `from` 0, or
    /// motion turned off, and it is there at once.
    /// Even when two games resolve to identical looks (e.g. unified global UI color between EXE2 and EXE6, which
    /// share `PatternKind::PetGrid`), an explicit directional switch (`from != 0` with motion enabled) still plays
    /// the sweep transition (`S-315`).
    pub fn show(&mut self, ui: &AppWindow, game: Option<&str>, from: i32) {
        let look = self.look_of_opt(game);
        let theme = ui.global::<Theme>();
        self.ui_color.apply_secondary(&theme, game, &look);
        let at_once = from == 0 || theme.get_settle() <= 0;
        if should_skip_show(at_once, &look, &self.target) {
            return;
        }
        let shown = blend(&theme.get_look(), &theme.get_was(), theme.get_fade());
        theme.set_was(shown);
        theme.set_look(look.clone());
        theme.set_fade(if at_once { 1.0 } else { 0.0 });
        self.fading = None;
        self.target = look.clone();
        if at_once {
            self.coming = None;
            self.grounds.set_vec(vec![Ground { look, from: 0 }]);
            self.came = vec![Instant::now()];
        } else {
            self.coming = Some(Ground { look, from: from.signum() });
        }
    }

    /// A frame at `now`, before it is drawn: a change's ground comes in, its colors fade, and the animated backdrop advances.
    pub fn frame(&mut self, ui: &AppWindow, now: Instant, in_battle: bool) {
        let theme = ui.global::<Theme>();
        let settle = Duration::from_millis(theme.get_settle().max(0) as u64);
        if let Some(ground) = self.coming.take() {
            self.grounds.push(ground);
            self.came.push(now);
            while self.grounds.row_count() > MOST_GROUNDS {
                self.grounds.remove(0);
                self.came.remove(0);
            }
            self.fading = Some(now);
        }
        if let Some(at) = self.fading {
            let linear = if settle.is_zero() { 1.0 } else { (now.saturating_duration_since(at).as_secs_f32() / settle.as_secs_f32()).min(1.0) };
            theme.set_fade(1.0 - (1.0 - linear).powi(3));
            if linear >= 1.0 {
                self.fading = None;
            }
        }
        if self.grounds.row_count() > 1 && self.came.last().is_some_and(|at| now.saturating_duration_since(*at) >= settle + SWEPT) {
            while self.grounds.row_count() > 1 {
                self.grounds.remove(0);
                self.came.remove(0);
            }
        }
        if let Some(player) = self.backdrop_player.as_mut() {
            let motion_on = theme.get_motion();
            let perf_mode = theme.get_performance_mode();
            let custom_img = theme.get_backdrop_image_opacity() > 0.0;
            let show_video = self.animated_backdrop && motion_on && !perf_mode && !custom_img;
            player.set_paused(!show_video || in_battle);
            if show_video && !in_battle {
                let shown = blend(&theme.get_look(), &theme.get_was(), theme.get_fade());
                let tint = crate::backdrop::BackdropTint::from_look(&shown);
                if let Some(img) = player.poll_frame(tint) {
                    theme.set_animated_backdrop(img);
                    if theme.get_animated_backdrop_opacity() <= 0.0 {
                        theme.set_animated_backdrop_opacity(0.72);
                    }
                }
            } else if !show_video && theme.get_animated_backdrop_opacity() > 0.0 {
                theme.set_animated_backdrop_opacity(0.0);
            }
        }
    }

    /// How many grounds the window has (the screenshot pass's report).
    #[cfg_attr(not(feature = "tour"), allow(dead_code))]
    pub fn grounds(&self) -> usize {
        self.grounds.row_count()
    }

    pub(crate) fn look_of_opt(&self, game: Option<&str>) -> Look {
        let base = match game {
            Some(g) => self.active.games.get(g).cloned().unwrap_or_else(|| self.active.default_look.clone()),
            None => self.active.default_look.clone(),
        };
        crate::themes::apply_ui_color_styled(&base, self.ui_color.spec_for(game), self.ui_color.light, self.ui_color.shift)
    }

    pub(crate) fn is_transitioning(&self) -> bool {
        self.fading.is_some() || self.coming.is_some()
    }
}

fn apply_theme_globals(ui: &AppWindow, active: &crate::themes::ResolvedTheme) {
    let theme = ui.global::<Theme>();
    theme.set_backdrop_image(active.assets.backdrop_image.clone().unwrap_or_else(Image::default));
    theme.set_backdrop_image_opacity(if active.assets.backdrop_image.is_some() { active.assets.backdrop_image_opacity } else { 0.0 });
    theme.set_custom_display_font(active.assets.display_font.as_deref().unwrap_or("").into());
    theme.set_custom_body_font(active.assets.body_font.as_deref().unwrap_or("").into());
    theme.set_custom_mono_font(active.assets.mono_font.as_deref().unwrap_or("").into());
}

/// `new`'s colors `fade` of the way from `old`'s, as the theme blends them (`Theme.blend`); the rest is `new`'s.
fn blend(new: &Look, old: &Look, fade: f32) -> Look {
    if fade >= 1.0 {
        return new.clone();
    }
    let mix = |a: Color, b: Color| a.mix(&b, fade);
    Look {
        ground_top: mix(new.ground_top, old.ground_top),
        ground_bottom: mix(new.ground_bottom, old.ground_bottom),
        panel: mix(new.panel, old.panel),
        raised: mix(new.raised, old.raised),
        line: mix(new.line, old.line),
        inset: mix(new.inset, old.inset),
        text: mix(new.text, old.text),
        muted: mix(new.muted, old.muted),
        dim: mix(new.dim, old.dim),
        cursor: mix(new.cursor, old.cursor),
        action: mix(new.action, old.action),
        action_ink: mix(new.action_ink, old.action_ink),
        frame_stroke: mix(new.frame_stroke, old.frame_stroke),
        btn_shadow: mix(new.btn_shadow, old.btn_shadow),
        active_top: mix(new.active_top, old.active_top),
        active_bot: mix(new.active_bot, old.active_bot),
        active_border: mix(new.active_border, old.active_border),
        active_shadow: mix(new.active_shadow, old.active_shadow),
        slot_bg: mix(new.slot_bg, old.slot_bg),
        slot_border: mix(new.slot_border, old.slot_border),
        bar_start: mix(new.bar_start, old.bar_start),
        bar_end: mix(new.bar_end, old.bar_end),
        ..new.clone()
    }
}

// ---- The patterns' paths ------------------------------------------------------------------------------------

const HEXAGON_TILE: (f32, f32) = (42.0, 72.75);
const GRID_TILE: (f32, f32) = (92.0, 53.116);
const STAR_TILE: (f32, f32) = (292.0, 244.0);

/// Paths are rebuilt on resize. Only the repeating patterns need an extra tile.
pub fn patterns(width: i32, height: i32, handheld: bool) -> PatternPaths {
    let [stars, far_stars, bright_stars] = starfield(width, height);
    let (pet_grid, pulses) = circuits(width, height, handheld);
    PatternPaths {
        hexagons: hexagons(width, height).into(),
        isometric_grid: isometric_grid(width, height).into(),
        pet_grid: pet_grid.into(),
        pulses: ModelRc::new(VecModel::from(pulses)),
        stars: stars.into(),
        far_stars: far_stars.into(),
        bright_stars: bright_stars.into(),
    }
}

/// Run the board along the window's long axis. Scale uniformly to preserve the diagonal bends.
/// Each lit trace uses a single clock, with the duration of each leg proportional to its length.
fn circuits(width: i32, height: i32, handheld: bool) -> (String, Vec<CircuitSegment>) {
    let (cx, cy) = (width as f32 / 2.0, height as f32 / 2.0);
    let usable_y = if handheld { cy } else { cy - 54.0 };
    let portrait = height > width;
    let (along, across) = if portrait { (usable_y, cx) } else { (cx, usable_y) };
    let scale = (along / 720.0).min(across / 400.0).max(0.01);
    // Extend only the straight outer ends on phones. The longest trace ends at 667,
    // leaving the same 14-unit inset as the desktop frame without stretching any bends.
    let extra = if handheld { ((along - 14.0) / scale - 667.0).max(0.0) as i32 } else { 0 };
    let project = |u: f32, v: f32| if portrait { (cx + v, cy + u) } else { (cx + u, cy + v) };
    let mut path = String::new();
    let mut pulses = Vec::new();
    let mut route = Vec::new();
    for quadrant in 0..4 {
        let sx = if quadrant % 2 == 0 { scale } else { -scale };
        let sy = if quadrant < 2 { scale } else { -scale };
        let point = |(x, y): (i32, i32)| project(sx * x as f32, sy * y as f32);
        let mut trace = |i: i32, points: &[(i32, i32)]| {
            // A trace starting on the axis continues through it. Give both halves one
            // path and clock so the light crosses the center without restarting.
            let through = points[0].0 == 0;
            let points = if through {
                let direction = (i + quadrant / 2) % 2;
                if quadrant % 2 != direction {
                    return;
                }
                route.clear();
                route.extend(points[1..].iter().rev().map(|&(x, y)| (-x, y)));
                route.extend_from_slice(&points[1..]);
                route.as_slice()
            } else {
                points
            };
            let (x, y) = point(points[0]);
            let _ = write!(path, "M{x:.2} {y:.2}");
            let length = |seg: &[(i32, i32)]| {
                let (x, y) = point(seg[0]);
                let (u, v) = point(seg[1]);
                (u - x).hypot(v - y)
            };
            let total: f32 = points.windows(2).map(length).sum();
            let mut distance = 0.0;
            for seg in points.windows(2) {
                let (x, y) = point(seg[0]);
                let (u, v) = point(seg[1]);
                let _ = write!(path, "L{u:.2} {v:.2}");
                if (i + quadrant) % 3 == 0 {
                    let start = distance / total;
                    distance += length(seg);
                    let seed = i + 7 * quadrant;
                    pulses.push(CircuitSegment {
                        x,
                        y,
                        dx: u - x,
                        dy: v - y,
                        start,
                        end: distance / total,
                        phase: (seed as f32 * 0.387 + 0.08).fract(),
                        seconds: (5.0 + (seed % 5) as f32 * 1.35) * if through { 2.0 } else { 1.0 },
                    });
                }
            }
        };
        for j in 0..4 {
            let u = j * 9;
            trace(j, &[(0, 11 + u), (241 - u, 11 + u), (286 - u, 56 + u), (498 - u, 56 + u), (577 - u, 135 + u), (654 - u + extra, 135 + u)]);
        }
        trace(4, &[(0, 90), (112, 90), (164, 142), (394, 142), (509, 257), (649 + extra, 257)]);
        trace(5, &[(0, 100), (108, 100), (160, 152), (389, 152), (504, 267), (621 + extra, 267)]);
        trace(6, &[(0, 110), (104, 110), (156, 162), (300, 162), (352, 214), (415, 214)]);
        trace(7, &[(0, 227), (240, 227), (319, 306), (420, 306), (475, 361), (642 + extra, 361)]);
        trace(8, &[(0, 238), (235, 238), (313, 316), (413, 316), (468, 371), (612 + extra, 371)]);
        trace(9, &[(0, 250), (230, 250), (306, 326), (376, 326)]);
        trace(10, &[(0, 264), (224, 264), (298, 338), (422, 338), (466, 382), (580 + extra, 382)]);
        trace(11, &[(0, 164), (78, 164), (119, 205), (293, 205)]);
        trace(12, &[(0, 175), (74, 175), (114, 215), (273, 215)]);
        trace(13, &[(0, 288), (110, 288), (145, 323), (246, 323)]);
        trace(14, &[(295, 11), (530, 11), (618, 99), (667 + extra, 99)]);
        trace(15, &[(312, 22), (525, 22), (614, 111), (641 + extra, 111)]);
        // This tip stops inside the bend of trace 15.
        trace(16, &[(354, 33), (515, 33), (561, 79), (568, 79)]);
        for pin in [(415, 214), (273, 215)] {
            let (x, y) = point(pin);
            let _ = write!(path, "M{:.2} {y:.2}a2 2 0 1 0 4 0a2 2 0 1 0 -4 0", x - 2.0);
        }
    }
    if handheld {
        return (path, pulses);
    }
    for side in [-1.0, 1.0] {
        let outer = side * (along - 14.0);
        let inner = outer - side * 8.0;
        let (x, y) = project(outer, -355.0 * scale);
        let _ = write!(path, "M{x} {y}");
        for (u, v) in [
            (outer, -151.0 * scale),
            (inner, -151.0 * scale + 8.0),
            (inner, 127.0 * scale),
            (outer, 127.0 * scale + 8.0),
            (outer, 355.0 * scale),
        ] {
            let (x, y) = project(u, v);
            let _ = write!(path, "L{x} {y}");
        }
    }
    (path, pulses)
}

/// The field of hexagons: each tile holds one hexagon and the stem to the one under it, and draws the edges its
/// neighbors don't.
fn hexagons(width: i32, height: i32) -> String {
    let (columns, rows) = ((width as f32 / HEXAGON_TILE.0).ceil() as i32 + 1, (height as f32 / HEXAGON_TILE.1).ceil() as i32 + 1);
    let mut path = String::new();
    for row in 0..rows {
        for column in 0..columns {
            let (x, y) = (column as f32 * HEXAGON_TILE.0, row as f32 * HEXAGON_TILE.1);
            let _ = write!(
                path,
                "M{:.2} {:.2}V{:.2}L{:.2} {:.2}L{:.2} {:.2}M{:.2} {:.2}L{:.2} {:.2}L{:.2} {:.2}M{:.2} {:.2}V{:.2}",
                x,
                y + 36.38,
                y + 12.12,
                x + 21.0,
                y,
                x + 42.0,
                y + 12.12,
                x,
                y + 36.38,
                x + 21.0,
                y + 48.5,
                x + 42.0,
                y + 36.38,
                x + 21.0,
                y + 48.5,
                y + 72.75,
            );
        }
    }
    path
}

/// The isometric grid: lines falling and rising at 30 degrees.
fn isometric_grid(width: i32, height: i32) -> String {
    let (w, h) = (width as f32 + GRID_TILE.0, height as f32 + GRID_TILE.1);
    let drop = w * 30f32.to_radians().tan();
    let lines = ((h + drop) / GRID_TILE.1).ceil() as i32;
    let mut path = String::new();
    for k in 0..=lines {
        let at = k as f32 * GRID_TILE.1;
        let _ = write!(path, "M0 {:.2}L{w:.2} {:.2}M0 {:.2}L{w:.2} {:.2}", at - drop, at, at, at - drop);
    }
    path
}

/// The starfield's three layers, each a lattice of dots.
fn starfield(width: i32, height: i32) -> [String; 3] {
    let (w, h) = (width as f32 + STAR_TILE.0, height as f32 + STAR_TILE.1);
    let layer = |per_tile: f32, offset: (f32, f32), radius: f32| {
        let step = (STAR_TILE.0 / per_tile, STAR_TILE.1 / per_tile);
        let mut path = String::new();
        let mut y = offset.1;
        while y < h {
            let mut x = offset.0;
            while x < w {
                let _ = write!(path, "M{:.2} {y:.2}a{radius} {radius} 0 1 0 {d} 0a{radius} {radius} 0 1 0 -{d} 0Z", x - radius, d = radius * 2.0);
                x += step.0;
            }
            y += step.1;
        }
        path
    };
    [layer(4.0, (0.0, 0.0), 1.2), layer(3.0, (31.0, 17.0), 1.2), layer(2.0, (55.0, 44.0), 1.55)]
}

/// Whether `Looks::show` can safely no-op without queueing a new ground sweep (`S-315`).
fn should_skip_show(at_once: bool, look: &Look, target: &Look) -> bool {
    at_once && look == target
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_ui::PatternKind;

    fn gold() -> Color {
        Color::from_rgb_u8(255, 218, 121)
    }

    #[test]
    fn secondary_follows_the_current_accent_unless_overridden_in_scope() {
        let blue = Color::from_rgb_u8(84, 200, 255);
        let mut config = UiColorConfig::default();
        assert_eq!(config.secondary_fill(Some("oss"), blue), blue);
        config.secondary = "#FFDA79".into();
        assert_eq!(config.secondary_fill(Some("oss"), blue), gold());
        config.per_game = true;
        config.secondary_by_game.insert("exe1".into(), "#FFDA79".into());
        assert_eq!(config.secondary_fill(Some("oss"), blue), blue);
        assert_eq!(config.secondary_fill(Some("exe1"), blue), gold());
    }

    #[test]
    fn secondary_buttons_keep_readable_gradients() {
        let presets = crate::themes::UI_COLOR_PRESETS.iter().map(|p| p.id);
        for spec in presets.chain(["#000000", "#ffffff", "#777777", "#9c0d25", "#254481"]) {
            let fill = crate::themes::ui_color_swatch(spec, gold());
            let (top, bottom, ink) = secondary_surface(fill);
            assert!(luminance(top) > luminance(bottom), "{spec}");
            for color in [top, fill, bottom] {
                assert!(contrast(ink, color) >= 4.5, "{spec} {color:?}");
            }
        }
    }

    #[test]
    fn highlights_keep_contrast_on_dark_and_light_panels() {
        for v in 0..=255 {
            let surface = Color::from_rgb_u8(v, v, v);
            for color in [gold(), surface, Color::from_rgb_u8(12,25,44)] {
                assert!(contrast(legible(color, surface), surface) >= 4.5);
            }
        }
        assert_eq!(legible(gold(), Color::from_rgb_u8(12,25,44)), gold());
    }

    #[test]
    fn the_patterns_cover_the_window_and_repeat_on_their_tiles() {
        assert!((GRID_TILE.0 * 30f32.to_radians().tan() - GRID_TILE.1).abs() < 0.01);
        assert!((GRID_TILE.1 * 30f32.to_radians().cos() - 46.0).abs() < 0.01, "the lines are 46 apart");
        let grid = isometric_grid(1280, 800);
        let moves = grid.matches('M').count();
        assert!(moves >= 2 * ((800.0 + 53.116 + 1372.0 * 0.5774) / 53.116) as usize, "{moves} lines");
        let (_, pulses) = circuits(1280, 800, false);
        assert!(!pulses.is_empty());
        for leg in pulses {
            assert!(leg.start < leg.end && leg.end <= 1.001);
            assert!(leg.dy == 0.0 || (leg.dx.abs() - leg.dy.abs()).abs() < 0.001);
            assert!(leg.x >= 0.0 && leg.x <= 1280.0 && leg.y > 44.0 && leg.y < 756.0);
        }
        let [stars, far, bright] = starfield(1280, 800);
        for (layer, per_tile) in [(&stars, 4.0), (&far, 3.0), (&bright, 2.0)] {
            let step = STAR_TILE.0 / per_tile;
            assert!((step * per_tile - STAR_TILE.0).abs() < 0.001);
            let dots = layer.matches('Z').count();
            let across = ((1280.0 + STAR_TILE.0) / step).floor() as usize;
            assert!(dots >= across * ((800.0 + STAR_TILE.1) / (STAR_TILE.1 / per_tile)).floor() as usize, "{dots} dots");
        }
        assert!(hexagons(1280, 800).starts_with("M0.00 36.38V12.12L21.00 0.00L42.00 12.12"));
    }

    #[test]
    fn pet_circuits_cross_the_center_on_desktop_and_phone() {
        for (w, h, phone) in [(1280, 800, false), (390, 872, true), (872, 390, true)] {
            let (path, pulses) = circuits(w, h, phone);
            let axis = |x: f32, y: f32| if w > h { x } else { y };
            let middle = axis(w as f32, h as f32) / 2.0;
            let mut crossings = 0;
            let mut nearest = middle;
            for line in path.split('M').skip(1).filter(|line| line.contains('L')) {
                let mut min = f32::INFINITY;
                let mut max = f32::NEG_INFINITY;
                for point in line.split('L') {
                    let (x, y) = point.split_once(' ').unwrap();
                    let u = axis(x.parse().unwrap(), y.parse().unwrap());
                    min = min.min(u);
                    max = max.max(u);
                }
                if min < middle && max > middle {
                    crossings += 1;
                }
                nearest = nearest.min(min).min(2.0 * middle - max);
            }
            // Fourteen mirrored pairs run through the center. Only desktop has two outer rails.
            assert_eq!(crossings, 28);
            assert_eq!(path.matches('M').count(), if phone { 48 } else { 50 });
            assert!((14.0..15.0).contains(&nearest));
            assert!(pulses.iter().any(|leg| {
                let start = axis(leg.x, leg.y) - middle;
                let end = start + axis(leg.dx, leg.dy);
                start * end < 0.0
            }));
        }
    }

    #[test]
    fn phone_circuits_reach_both_ends_and_keep_their_bends() {
        for (width, height) in [(390, 872), (390, 800), (872, 390)] {
            let (path, pulses) = circuits(width, height, true);
            let (w, h) = (width as f32, height as f32);
            let mut edges = [false; 4];
            for leg in pulses {
                assert!(leg.start < leg.end && leg.end <= 1.001);
                assert!(leg.dx == 0.0 || leg.dy == 0.0 || (leg.dx.abs() - leg.dy.abs()).abs() < 0.001);
                for (x, y) in [(leg.x, leg.y), (leg.x + leg.dx, leg.y + leg.dy)] {
                    assert!((0.0..=w).contains(&x) && (0.0..=h).contains(&y));
                    assert!(path.contains(&format!("{x:.2} {y:.2}")));
                    edges[0] |= x < w * 0.2;
                    edges[1] |= x > w * 0.8;
                    edges[2] |= y < h * 0.2;
                    edges[3] |= y > h * 0.8;
                }
            }
            assert!(edges.into_iter().all(|hit| hit), "{width}x{height}: {edges:?}");
        }
    }

    #[test]
    fn a_look_blends_from_the_one_before() {
        let mut old = Look { pattern: PatternKind::Hexagons, ..Default::default() };
        old.panel = Color::from_rgb_u8(0, 0, 0);
        old.frame_stroke = Color::from_rgb_u8(0, 0, 0);
        let mut new = Look { pattern: PatternKind::Starfield, pattern_strength: 0.22, ..Default::default() };
        new.panel = Color::from_rgb_u8(200, 100, 0);
        new.frame_stroke = Color::from_rgb_u8(100, 200, 50);
        assert_eq!(blend(&new, &old, 1.0), new);
        let half = blend(&new, &old, 0.5);
        assert_eq!((half.panel.red(), half.panel.green(), half.panel.blue()), (100, 50, 0));
        assert_eq!((half.frame_stroke.red(), half.frame_stroke.green(), half.frame_stroke.blue()), (50, 100, 25));
        assert_eq!((half.pattern, half.pattern_strength), (PatternKind::Starfield, 0.22));
    }

    /// Directional game switches still play the sweep transition even when two games resolve to the
    /// exact same `Look` (e.g. EXE2 <-> EXE6 under unified global UI color) (`S-315`).
    #[test]
    fn identical_look_only_skips_when_at_once() {
        let look = Look { pattern: PatternKind::PetGrid, ..Default::default() };
        assert!(should_skip_show(true, &look, &look));
        assert!(!should_skip_show(false, &look, &look));
        let other = Look { pattern: PatternKind::Hexagons, ..Default::default() };
        assert!(!should_skip_show(true, &other, &look));
        assert!(!should_skip_show(false, &other, &look));
    }
}
