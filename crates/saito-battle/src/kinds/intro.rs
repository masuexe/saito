//! The battle-intro sequencer (effect #2): fades the screen in, then waits
//! for the navis waiting to appear. Its progress bits gate the intro.
//! See docs/engine/objects-and-player.md §A.4.
//!
//! When `TOURNAMENT_INTRO` (or `TOURNAMENT_INTRO_AUTO` on an EXE4 tournament
//! venue background) is active, runs EXE4's tournament hologram-grid battle
//! intro (`B4WE 0x08007464` / Effect #2 variant 4, `0x080E191C..0x080E1F62`)
//! across any game generation without consuming battle RNG (`RNG2`).

use crate::battle::{Battle, FadeMode};
use crate::content::SoundRole;
use crate::object::{ObjectRef, Vec3, flags, state};

#[derive(Clone, Debug, Default, Hash)]
pub struct Vars;

/// First and exclusive-end original-screen scanline rows swept by the HBlank
/// tournament laser bars (`B4WE 0x080E1B98..0x080E1BA0`: `0x28..0x98`, 112 rows).
pub const SCANLINE_Y_MIN: usize = 40;
pub const SCANLINE_Y_MAX: usize = 152;
pub const SCANLINE_COUNT: usize = SCANLINE_Y_MAX - SCANLINE_Y_MIN;

/// Phase durations verified from `B4WE 0x080E1964..0x080E1D66`.
pub const SCANLINE_TICKS: u16 = 59;
pub const GRID_TICKS: u16 = 30;
pub const FLASH_TICKS: u16 = 17;
pub const FLASH_GRID_CLEAR_TICK: u16 = 8;

/// Extra ticks added by EXE4's tournament intro (`Scanlines` 59 + `Grid` 30 +
/// `Flash` 17 = 106) over a standard 1v1 netbattle intro's remote fade-in
/// (1 enqueue tick + 16 × 2-tick mosaic steps = 33 ticks): `106 - 33 = 73` ticks.
///
/// Pausing `tick_flash` for these exact 73 ticks during `mode::INTRO` in games
/// whose flash timer runs during intro (`EXE5`: `FlashTimerFirst` with
/// `!status_timers_while_paused`) keeps opening StatusBug Invis duration
/// identical to a standard intro with 0-tick deviation (`S-235`).
pub const EXTRA_INTRO_TICKS: u16 = (SCANLINE_TICKS + GRID_TICKS + FLASH_TICKS) - 33;

/// Scanline laser bar widths and speed (`B4WE 0x080E1CB8`, `0x080E1CD2`).
pub const BAR_WIDTH_WIDE: i32 = 120;
pub const BAR_WIDTH_NARROW: i32 = 40;
pub const BAR_SPEED: i32 = 32;

/// Original-screen Y coordinates of the 5 horizontal green wireframe lines
/// (`B4WE 0x080E1C74`: BG3 tile rows `9, 12, 15, 18, 19`).
pub const GRID_H_ROWS: [i32; 5] = [72, 96, 120, 144, 152];

/// Original-screen X coordinates of the 5 vertical green wireframe lines
/// (`B4WE 0x080E1D98`: BG3 tile cols `5, 20, 10, 25, 15`, draw delays `0,2,4,6,8`,
/// trim delays `8,10,12,14,16`).
pub const GRID_V_COLS: [(i32, u16, u16); 5] = [
    (40, 0, 8),
    (160, 2, 10),
    (80, 4, 12),
    (200, 6, 14),
    (120, 8, 16),
];

/// Background fade-in speed (`B4WE 0x080E19B4`: fade mode `0x48`, speed `6`).
pub const BG_FADE_SPEED: u16 = 6;

/// Active phase of the EXE4 tournament hologram-grid battle intro.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TournamentPhase {
    /// Initial screen fade-in (`0x080E1B0C`, ~17–18 ticks) onto pitch-black mask.
    FadeIn,
    /// HBlank green laser scanlines sweeping `y = 40..152` to reveal green
    /// hologram Navis and the 5 horizontal grid lines (`0x080E1C98`, 59 ticks).
    Scanlines,
    /// Vertical neon-green laser beams shooting down panel column dividers and
    /// trimming to the 6×3 arena grid `y = 72..152` (`0x080E1CF4`, 30 ticks).
    Grid,
    /// Materialization flash (`0x080E1964`, 17 ticks): PA flash SFX, panels &
    /// Navis whiten (`BLDY` `15 -> 0`), wireframe clears on tick 8.
    Flash,
    /// Real stage background fading in from black at speed 6 (~43 ticks) behind
    /// the illuminated arena and `BATTLE START!` banner (`0x080E19B2`).
    BgFadeIn,
}

/// Compact deterministic state for EXE4's tournament battle intro (~12 bytes).
///
/// Scanline shuffle order and per-line laser sweep positions are pure functions
/// of `(seed, tick)`, keeping rollback snapshots tiny and never touching battle
/// RNG (`Battle::rng`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TournamentIntro {
    pub phase: TournamentPhase,
    /// 1-based tick counter within `Scanlines` (`1..=59`) and `Grid` (`1..=30`);
    /// 0-based tick counter within `Flash` (`0..17`).
    pub tick: u16,
    /// Remaining black fade level (`0..=256`) on the battle background during
    /// `BgFadeIn` (steps down by `BG_FADE_SPEED` = 6 per tick).
    pub bg_fade: u16,
    /// Visual-only RNG1 seed derived from round setup seed and round index.
    pub seed: u32,
}

/// Visual state of a single original-screen scanline during [`TournamentPhase::Scanlines`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanlineWindow {
    /// Not yet swept (`WIN0`): completely black.
    Hidden,
    /// Currently being swept across `[0, width)`.
    /// Pixels in `[bar_start, bar_end)` show solid neon green (`WIN1`);
    /// pixels in `[revealed_start, revealed_end)` show the hologram/grid (`WINOUT`);
    /// all other pixels remain black (`WIN0`).
    Sweeping {
        bar_start: i32,
        bar_end: i32,
        revealed_start: i32,
        revealed_end: i32,
    },
    /// Sweep finished (`WINOUT`): hologram/grid fully visible on this row.
    Revealed,
}

/// EXE4 visual `RNG1` step (`B4WE 0x08001B00`): `rotl(s, 1).wrapping_add(1) ^ 0x873CA9E5`.
#[inline]
fn rng1_step(state: &mut u32) -> u32 {
    let next = state.rotate_left(1).wrapping_add(1) ^ 0x873C_A9E5;
    *state = next;
    next
}

/// Precomputed deterministic scanline schedule for a given visual `seed`
/// covering original-screen rows `[y_min, y_max)`:
/// each entry is `(spawn_tick_0based, width_px, right_to_left)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanlineSchedule {
    pub y_min: i32,
    pub rows: Vec<(u16, i32, bool)>,
}

impl ScanlineSchedule {
    #[inline]
    pub fn y_max(&self) -> i32 {
        self.y_min + self.rows.len() as i32
    }
}

impl TournamentIntro {
    pub const fn new(seed: u32) -> Self {
        Self {
            phase: TournamentPhase::FadeIn,
            tick: 0,
            bg_fade: 0x100,
            seed: if seed == 0 { 0x1234_5678 } else { seed },
        }
    }

    /// Whether the real battle background should be suppressed (pitch black).
    pub const fn hides_background(self) -> bool {
        !matches!(self.phase, TournamentPhase::BgFadeIn)
    }

    /// Whether battle panels are hidden (`0x02037AB0 == 0` before `Flash`).
    pub const fn hides_panels(self) -> bool {
        matches!(self.phase, TournamentPhase::FadeIn | TournamentPhase::Scanlines | TournamentPhase::Grid)
    }

    /// Whether the HUD (HP box, gauge, emotion window) is hidden (deferred until `intro_bits |= 0x02`).
    pub const fn hides_hud(self) -> bool {
        !matches!(self.phase, TournamentPhase::BgFadeIn)
    }

    /// Whether sprites (Navis & stage objects) should render as monochrome hologram silhouettes.
    pub const fn green_hologram_sprites(self) -> bool {
        matches!(self.phase, TournamentPhase::FadeIn | TournamentPhase::Scanlines | TournamentPhase::Grid)
    }

    /// Whether `tick_flash` should pause during this tick so the tournament intro's
    /// extra 73 ticks (`Scanlines` 59 + first 14 of `Grid`) do not drain opening
    /// StatusBug Invis duration faster than a standard 1v1 intro (`S-235`).
    pub const fn pauses_intro_flash_timer(self) -> bool {
        match self.phase {
            TournamentPhase::Scanlines => true,
            TournamentPhase::Grid => self.tick <= EXTRA_INTRO_TICKS - SCANLINE_TICKS,
            TournamentPhase::FadeIn | TournamentPhase::Flash | TournamentPhase::BgFadeIn => false,
        }
    }

    /// Whether the neon-green wireframe grid is currently drawn.
    pub const fn grid_visible(self) -> bool {
        match self.phase {
            TournamentPhase::Scanlines | TournamentPhase::Grid => true,
            TournamentPhase::Flash => self.tick < FLASH_GRID_CLEAR_TICK,
            TournamentPhase::FadeIn | TournamentPhase::BgFadeIn => false,
        }
    }

    /// Whiten level (`0..=15`) applied to panels (`BG2`) and sprites (`OBJ`) during `Flash`
    /// (`B4WE 0x080E1978..0x080E19C2`: `BLDCNT = 0x0094`, `BLDY` `15 -> 0`).
    pub const fn flash_whiten_level(self) -> Option<u8> {
        if matches!(self.phase, TournamentPhase::Flash) {
            Some(15u8.saturating_sub(self.tick as u8))
        } else {
            None
        }
    }

    /// Black fade level (`0..=16`) applied to the real battle background during `BgFadeIn`.
    pub const fn background_fade_level(self) -> u8 {
        if matches!(self.phase, TournamentPhase::BgFadeIn) {
            let level = (self.bg_fade >> 4) as u8;
            if level > 16 { 16 } else { level }
        } else {
            0
        }
    }

    /// Build the deterministic per-scanline sweep schedule from `self.seed`
    /// for the original EXE4 scanline band (`40..152`), matching `B4WE 0x080E1BA4`
    /// (112-swap shuffle via `RNG1`) and `0x080E1CA8..0x080E1CDC` (pairs of width
    /// 120 & 40 with random L/R direction).
    pub fn scanline_schedule(&self) -> ScanlineSchedule {
        self.scanline_schedule_for_range(SCANLINE_Y_MIN as i32, SCANLINE_Y_MAX as i32)
    }

    /// Build the deterministic per-scanline sweep schedule covering at least
    /// `40..152`, expanded to `[y_min, y_max)` when tall Navis (e.g. EXE4.5
    /// top-row starters) extend above `y = 40` or below `y = 152`.
    ///
    /// When `[y_min, y_max)` stays within `40..152`, this produces the exact
    /// original 112-row schedule. When expanded, extra rows are paced evenly
    /// across the same 56 spawn ticks so [`SCANLINE_TICKS`] stays unchanged.
    pub fn scanline_schedule_for_range(&self, y_min: i32, y_max: i32) -> ScanlineSchedule {
        let y_min = y_min.min(SCANLINE_Y_MIN as i32);
        let y_max = y_max.max(SCANLINE_Y_MAX as i32);
        let count = (y_max - y_min).max(0) as usize;

        let mut rng = self.seed;
        let mut order: Vec<usize> = (0..count).collect();
        for _ in 0..count {
            let a = ((rng1_step(&mut rng) & 0x7FFF_FFFF) as usize) % count;
            let b = ((rng1_step(&mut rng) & 0x7FFF_FFFF) as usize) % count;
            order.swap(a, b);
        }
        let mut rows = vec![(0u16, BAR_WIDTH_WIDE, false); count];
        let base_pairs = SCANLINE_COUNT / 2;
        let total_pairs = count.div_ceil(2);
        for pair in 0..total_pairs {
            let spawn_tick = ((pair * base_pairs) / total_pairs) as u16;
            let dir_a = (rng1_step(&mut rng) & 0x8000) != 0;
            let row_a = order[pair * 2];
            rows[row_a] = (spawn_tick, BAR_WIDTH_WIDE, dir_a);

            if pair * 2 + 1 < count {
                let dir_b = (rng1_step(&mut rng) & 0x8000) != 0;
                let row_b = order[pair * 2 + 1];
                rows[row_b] = (spawn_tick, BAR_WIDTH_NARROW, dir_b);
            }
        }
        ScanlineSchedule { y_min, rows }
    }

    /// Compute the HBlank window state for original-screen row `orig_y` on a frame
    /// of width `frame_width` (240px in original mode, wider in `fill` mode).
    pub fn scanline_window(&self, schedule: &ScanlineSchedule, orig_y: i32, frame_width: i32) -> ScanlineWindow {
        if matches!(self.phase, TournamentPhase::FadeIn) {
            return ScanlineWindow::Hidden;
        }
        if !matches!(self.phase, TournamentPhase::Scanlines) {
            return ScanlineWindow::Revealed;
        }
        if orig_y < schedule.y_min || orig_y >= schedule.y_max() {
            return ScanlineWindow::Hidden;
        }
        let (spawn_pair, base_width, right_to_left) = schedule.rows[(orig_y - schedule.y_min) as usize];
        if self.tick <= spawn_pair {
            return ScanlineWindow::Hidden;
        }
        let age = (self.tick - spawn_pair) as i32;
        // Scale horizontal sweep speed & bar width proportionally when frame is wider than 240px
        // so laser bars sweep cleanly edge-to-edge in widescreen (`fill`) mode.
        let w = frame_width.max(240);
        let speed = (BAR_SPEED * w + 120) / 240;
        let bar_w = (base_width * w + 120) / 240;
        if !right_to_left {
            // Left -> Right (`B4WE 0x080E1DC0`): head advances 0 -> w, tail trails by bar_w.
            let head = (age * speed).clamp(0, w);
            let tail = (age * speed - bar_w).clamp(0, w);
            if tail >= w {
                ScanlineWindow::Revealed
            } else {
                ScanlineWindow::Sweeping {
                    bar_start: tail,
                    bar_end: head,
                    revealed_start: 0,
                    revealed_end: tail,
                }
            }
        } else {
            // Right -> Left (`B4WE 0x080E1E30`): head retreats w -> 0, tail trails by bar_w.
            let head = (w - age * speed).clamp(0, w);
            let tail = (w + bar_w - age * speed).clamp(0, w);
            if tail <= 0 {
                ScanlineWindow::Revealed
            } else {
                ScanlineWindow::Sweeping {
                    bar_start: head,
                    bar_end: tail,
                    revealed_start: tail,
                    revealed_end: w,
                }
            }
        }
    }

    /// Whether tile row `tile_row` (`0..20`, i.e., `y = tile_row * 8 .. (tile_row + 1) * 8`)
    /// of vertical grid column `col_idx` (`0..5`) is currently lit.
    ///
    /// Matches `B4WE 0x080E1A2C` (drawer, `row += 2` from 0) and `0x080E1A82`
    /// (trimmer, clears rows outside `9..=18`).
    pub const fn vertical_tile_lit(&self, col_idx: usize, tile_row: i32) -> bool {
        if col_idx >= GRID_V_COLS.len() || tile_row < 0 || tile_row >= 20 {
            return false;
        }
        match self.phase {
            TournamentPhase::Grid => {
                let (_, draw_delay, trim_delay) = GRID_V_COLS[col_idx];
                let t = self.tick as i32;
                let draw_steps = t - (draw_delay as i32 + 1);
                let draw_rows = if draw_steps <= 0 {
                    0
                } else if draw_steps >= 10 {
                    20
                } else {
                    draw_steps * 2
                };
                if tile_row >= draw_rows {
                    return false;
                }
                let trim_steps = t - (trim_delay as i32 + 1);
                let trim_rows = if trim_steps <= 0 {
                    0
                } else if trim_steps >= 10 {
                    20
                } else {
                    trim_steps * 2
                };
                let kept_panel_band = tile_row >= 9 && tile_row <= 18;
                !(tile_row < trim_rows && !kept_panel_band)
            }
            TournamentPhase::Flash if self.tick < FLASH_GRID_CLEAR_TICK => {
                tile_row >= 9 && tile_row <= 18
            }
            _ => false,
        }
    }
}

/// Spawn the sequencer (`sub_80E06F8`), before the navis.
pub fn spawn(b: &mut Battle) {
    // The spawn position is whatever the caller's registers held; it is
    // never read.
    if let Some(r) = crate::kinds::spawn_engine(b, crate::kinds::EngineKind::Intro, Vec3::default(), [2, 0, 0, 0]) {
        b.objects.get_mut(r).flags |= flags::RUN_WHILE_PAUSED;
    }
}

pub fn update(b: &mut Battle, r: ObjectRef) {
    if b.objects.get(r).state == state::INIT {
        let o = b.objects.get_mut(r);
        o.flags |= flags::NO_SPRITE_UPDATE;
        o.state = state::UPDATE;
    }
    if b.tournament_intro_enabled() {
        update_tournament(b, r);
        return;
    }
    match b.objects.get(r).phase {
        0 => {
            if b.objects.get(r).phase_init == 0 {
                // sub_80E0684: the first battle of a set clears from white,
                // later ones from black.
                b.round.intro_bits |= 0x10;
                let s = &b.setup.settings;
                let later = if s.effects & crate::setup::effects::SET != 0 {
                    b.round.round > 1
                } else {
                    b.content.stage(s.stage).battle_number >= 2
                };
                let mode = if later { FadeMode::IntroFromBlack } else { FadeMode::IntroFromWhite };
                b.fade.start(mode, 0x10);
                b.objects.get_mut(r).phase_init = 4;
            }
            if !b.fade.active() {
                b.round.intro_bits |= 0x01;
                let o = b.objects.get_mut(r);
                o.phase = 4;
                o.phase_init = 0;
            }
        }
        _ => {
            if b.fadein_queue.iter().all(|e| e.is_none()) {
                b.round.intro_bits |= 0x02;
                b.objects.free(r);
            }
        }
    }
}

/// EXE4 tournament hologram-grid battle intro (`B4WE 0x080E191C..0x080E1F62`).
fn update_tournament(b: &mut Battle, r: ObjectRef) {
    match b.objects.get(r).phase {
        // Phase 0: initial fade-in onto pitch-black mask (`0x080E1B0C`).
        0 => {
            if b.objects.get(r).phase_init == 0 {
                b.round.intro_bits |= 0x10;
                let s = &b.setup.settings;
                let later = if s.effects & crate::setup::effects::SET != 0 {
                    b.round.round > 1
                } else {
                    b.content.stage(s.stage).battle_number >= 2
                };
                let mode = if later { FadeMode::IntroFromBlack } else { FadeMode::IntroFromWhite };
                b.fade.start(mode, 0x10);
                let seed = b.setup.rng ^ (b.round.round as u32).wrapping_mul(0x9E37_79B9);
                b.tournament_intro = Some(TournamentIntro::new(seed));
                b.objects.get_mut(r).phase_init = 4;
            }
            if !b.fade.active() {
                if let Some(ti) = b.tournament_intro.as_mut() {
                    ti.phase = TournamentPhase::Scanlines;
                    ti.tick = 1;
                }
                let o = b.objects.get_mut(r);
                o.phase = 4;
                o.phase_init = 0;
            }
        }
        // Phase 4: HBlank green scanline bars sweeping `y = 40..152` (59 ticks, `0x080E1C98`).
        4 => {
            let done = if let Some(ti) = b.tournament_intro.as_mut() {
                if ti.tick < SCANLINE_TICKS {
                    ti.tick += 1;
                    false
                } else {
                    ti.phase = TournamentPhase::Grid;
                    ti.tick = 1;
                    true
                }
            } else {
                true
            };
            if done {
                let o = b.objects.get_mut(r);
                o.phase = 8;
                o.phase_init = 0;
            }
        }
        // Phase 8: vertical green laser beams drawing & trimming the 6x3 grid (30 ticks, `0x080E1CF4`).
        8 => {
            let done = if let Some(ti) = b.tournament_intro.as_mut() {
                if ti.tick < GRID_TICKS {
                    ti.tick += 1;
                    false
                } else {
                    ti.phase = TournamentPhase::Flash;
                    ti.tick = 0;
                    true
                }
            } else {
                true
            };
            if done {
                b.round.intro_bits |= 0x01;
                b.sound(SoundRole::ProgramAdvance);
                let o = b.objects.get_mut(r);
                o.phase = 12;
                o.phase_init = 0;
            }
        }
        // Phase 12: whiteout materialization flash (`BLDY` 15 -> 0, 17 ticks, `0x080E1964`).
        _ => {
            let done = if let Some(ti) = b.tournament_intro.as_mut() {
                if ti.tick + 1 < FLASH_TICKS {
                    ti.tick += 1;
                    false
                } else {
                    ti.phase = TournamentPhase::BgFadeIn;
                    ti.tick = 0;
                    ti.bg_fade = 0x100;
                    true
                }
            } else {
                true
            };
            if done {
                b.round.intro_bits |= 0x02;
                b.objects.free(r);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battle::mode;
    use crate::content::{BackgroundPool, testing};
    use crate::input::PlayerTick;
    use crate::setup::effects;
    use crate::sound::SoundCue;
    use std::sync::Arc;

    #[test]
    fn tournament_intro_full_phase_timeline_pa_sound_and_rng_isolation() {
        let content = testing::content();
        let make = |extra_fx: u32| {
            let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::stats(300));
            setup.rng = 0x1357_9BDF;
            setup.settings.effects |= extra_fx;
            Battle::new(setup, Arc::clone(&content))
        };

        let mut normal = make(0);
        let mut tourney = make(effects::TOURNAMENT_INTRO);
        let idle = [PlayerTick::default(); 2];

        // Run normal battle until mode::BANNER and record its battle RNG2 state.
        for _ in 0..100 {
            normal.tick(&idle, Default::default());
            if normal.round.mode == mode::BANNER {
                break;
            }
        }
        assert_eq!(normal.round.mode, mode::BANNER);
        assert!(normal.tournament_intro.is_none());

        let mut saw_phases = Vec::new();
        let mut pa_sound_ticks = Vec::new();
        let mut entered_banner_rng = None;
        let mut scanline_ticks = 0u16;
        let mut grid_ticks = 0u16;
        let mut flash_ticks = 0u16;
        let mut bg_fade_ticks = 0u16;
        let mut snapshot_mid = None;
        let mut digest_mid = None;

        let pa_sound = content.defs.roles().sound(SoundRole::ProgramAdvance);
        for t in 0..300 {
            tourney.tick(&idle, Default::default());
            if tourney.sound_cues().contains(&SoundCue::from(pa_sound)) {
                pa_sound_ticks.push(t);
            }
            if let Some(ti) = tourney.tournament_intro {
                if saw_phases.last() != Some(&ti.phase) {
                    saw_phases.push(ti.phase);
                }
                match ti.phase {
                    TournamentPhase::FadeIn => {}
                    TournamentPhase::Scanlines => scanline_ticks += 1,
                    TournamentPhase::Grid => grid_ticks += 1,
                    TournamentPhase::Flash => flash_ticks += 1,
                    TournamentPhase::BgFadeIn => bg_fade_ticks += 1,
                }
            }
            if t == 50 {
                snapshot_mid = Some(tourney.save_state());
                digest_mid = Some(tourney.digest());
            }
            if tourney.round.mode == mode::BANNER && entered_banner_rng.is_none() {
                entered_banner_rng = Some(tourney.rng.state);
            }
            if tourney.round.mode != mode::INTRO && tourney.tournament_intro.is_none() {
                break;
            }
        }

        assert_eq!(
            saw_phases,
            [
                TournamentPhase::FadeIn,
                TournamentPhase::Scanlines,
                TournamentPhase::Grid,
                TournamentPhase::Flash,
                TournamentPhase::BgFadeIn,
            ]
        );
        assert_eq!(scanline_ticks, SCANLINE_TICKS);
        assert_eq!(grid_ticks, GRID_TICKS);
        assert_eq!(flash_ticks, FLASH_TICKS);
        assert_eq!(bg_fade_ticks, 42); // 256 -> 250 -> ... -> 4 (42 ticks > 0, clears to None on 43rd)
        assert_eq!(pa_sound_ticks.len(), 1, "PA flash sound must fire exactly once at Flash start");
        assert_eq!(
            entered_banner_rng,
            Some(normal.rng.state),
            "tournament intro must never consume battle RNG2"
        );
        assert!(tourney.tournament_intro.is_none(), "tournament intro clears cleanly after BgFadeIn");

        // Rollback snapshot restores identical state and digest.
        let snap = snapshot_mid.unwrap();
        let mut restored = make(effects::TOURNAMENT_INTRO);
        restored.load_state(&snap);
        assert_eq!(restored.digest(), digest_mid.unwrap());
    }

    #[test]
    fn tournament_intro_auto_triggers_only_on_exe4_tournament_venues() {
        let mut c = testing::build();
        c.background_pool = BackgroundPool::new([
            ("exe4".into(), "stadium".into()),
            ("exe4".into(), "air-stadium".into()),
            ("exe4".into(), "colosseum".into()),
            ("exe4".into(), "acdc-area".into()),
            ("exe6".into(), "central-area".into()),
        ]);
        c.define().unwrap();
        let content = Arc::new(c);

        for (game, name, want) in [
            ("exe4", "stadium", true),
            ("exe4", "air-stadium", true),
            ("exe4", "colosseum", true),
            ("exe4", "acdc-area", false),
            ("exe6", "central-area", false),
        ] {
            let bg = content.background_handle(game, name).unwrap();
            let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&content));
            testing::on(&mut setup, &content);
            setup.settings.background = bg;
            setup.settings.effects |= effects::TOURNAMENT_INTRO_AUTO;
            let b = Battle::new(setup, Arc::clone(&content));
            assert_eq!(b.tournament_intro_enabled(), want, "{game}:{name}");
        }
    }

    fn exe5_intro_content() -> Arc<crate::content::Content> {
        let mut c = testing::build();
        c.define().unwrap();
        c.rules_mut().reactions = crate::content::Reactions::FlashTimerFirst;
        c.rules_mut().status_timers_while_paused = false;
        c.rules_mut().flash_hides_on_clear = true;
        Arc::new(c)
    }

    #[test]
    fn tournament_intro_keeps_opening_invis_on_its_owner_for_both_viewers() {
        let content = exe5_intro_content();
        for local in [0u8, 1] {
            let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::stats(300));
            testing::on(&mut setup, &content);
            setup.settings.effects |= effects::TOURNAMENT_INTRO;
            setup.local_side = local;
            setup.navi_stats[local as usize].bugs.battle_start = 3; // Blind
            setup.navi_stats[(local ^ 1) as usize].bugs.battle_start = 1; // Invis
            let mut b = Battle::new(setup, Arc::clone(&content));
            let mut saw_blink = false;
            for _ in 0..200 {
                b.tick(&[PlayerTick::default(); 2], Default::default());
                if !b.tournament_intro.is_some_and(|t| t.phase == TournamentPhase::Flash) {
                    continue;
                }
                let blind = b.player(local).unwrap();
                let invis = b.player(local ^ 1).unwrap();
                // The renderer masks the Invis owner's blink until combat.
                // A blink copied onto the other navi would escape that mask.
                saw_blink |= !b.visible_to(invis, local);
                assert!(b.visible_to(blind, 0) && b.visible_to(blind, 1));
                assert_eq!(b.visible_to(invis, 0), b.visible_to(invis, 1));
            }
            assert!(saw_blink);
        }
    }

    #[test]
    fn tournament_intro_preserves_exact_exe5_opening_invis_duration_and_sound() {
        use crate::collision::{f1, timer};

        let content = exe5_intro_content();
        let invis_sound = content.defs.roles().sound(SoundRole::Invisible);

        for (bug_variant, expected_start) in [(1u8, 300u16), (5u8, 600u16)] {
            let make = |extra_fx: u32| {
                let mut stats = testing::megaman_on(&content);
                stats.hp = 300;
                stats.max_hp = 300;
                stats.max_base_hp = 300;
                stats.bugs.battle_start = bug_variant;
                let mut setup = testing::round_setup(testing::LINK_BATTLE, stats);
                testing::on(&mut setup, &content);
                setup.rng = 0x2468_ACE0;
                setup.settings.effects |= extra_fx;
                Battle::new(setup, Arc::clone(&content))
            };

            let run_to_custom = |b: &mut Battle| {
                let idle = [PlayerTick::default(); 2];
                let mut heard_invis = 0usize;
                for _ in 0..400 {
                    b.tick(&idle, Default::default());
                    heard_invis += b.sound_cues().iter().filter(|&&c| c == SoundCue::from(invis_sound)).count();
                    if b.round.mode == mode::CUSTOM {
                        break;
                    }
                }
                assert_eq!(b.round.mode, mode::CUSTOM);
                let rem = [0u8, 1].map(|side| {
                    let p = b.player(side).unwrap();
                    let cid = b.objects.get(p).collision.unwrap();
                    let col = b.collision.get(cid);
                    assert_ne!(col.f1 & f1::INVISIBLE, 0, "side {side} stays invisible until Round 1 starts");
                    assert!(b.visible_to(p, 0) && b.visible_to(p, 1), "side {side} stays visible on Turn 1 custom screen");
                    col.status_timers[timer::FLASH]
                });
                (rem, heard_invis)
            };

            let mut normal = make(0);
            let mut tourney = make(effects::TOURNAMENT_INTRO);
            let (normal_rem, normal_sfx) = run_to_custom(&mut normal);
            let (tourney_rem, tourney_sfx) = run_to_custom(&mut tourney);

            assert_eq!(normal_sfx, 2, "both sides play opening Invis sound in normal intro");
            assert_eq!(tourney_sfx, 2, "opening Invis sound must be preserved in tournament intro");
            assert!(
                normal_rem[0] < expected_start,
                "EXE5 FlashTimerFirst ticks during normal intro: normal={normal_rem:?}, tourney={tourney_rem:?}, reactions={:?}",
                normal.game_rules().reactions
            );
            assert_eq!(
                tourney_rem, normal_rem,
                "tournament intro must match normal EXE5 opening Invis remaining ticks with 0-tick delta (variant {bug_variant})"
            );
        }
    }

    #[test]
    fn tournament_intro_scanline_schedule_expands_for_tall_top_row_navis() {
        let mut ti = TournamentIntro::new(0xDEAD_BEEF);
        ti.phase = TournamentPhase::Scanlines;
        ti.tick = SCANLINE_TICKS;

        // Default range preserves the exact original 112-row band (40..152).
        let base = ti.scanline_schedule();
        assert_eq!(base.y_min, SCANLINE_Y_MIN as i32);
        assert_eq!(base.y_max(), SCANLINE_Y_MAX as i32);
        assert_eq!(base.rows.len(), SCANLINE_COUNT);
        assert_eq!(ti.scanline_window(&base, 39, 240), ScanlineWindow::Hidden);
        assert_eq!(ti.scanline_window(&base, 152, 240), ScanlineWindow::Hidden);

        // Expanded range (including odd row count, e.g. tall top-row EXE4.5 Navi
        // reaching y=17 and an extra bottom row y=154) sweeps every row within
        // the original SCANLINE_TICKS budget without leaving any row hidden.
        for (y_min, y_max) in [(17, 152), (16, 155), (-4, 152)] {
            let expanded = ti.scanline_schedule_for_range(y_min, y_max);
            assert_eq!(expanded.y_min, y_min);
            assert_eq!(expanded.y_max(), y_max);
            assert_eq!(expanded.rows.len(), (y_max - y_min) as usize);
            assert_eq!(ti.scanline_window(&expanded, y_min - 1, 240), ScanlineWindow::Hidden);
            assert_eq!(ti.scanline_window(&expanded, y_max, 240), ScanlineWindow::Hidden);
            for y in y_min..y_max {
                let (spawn_tick, _, _) = expanded.rows[(y - y_min) as usize];
                assert!(
                    spawn_tick < SCANLINE_TICKS,
                    "row {y} spawn tick {spawn_tick} must precede SCANLINE_TICKS"
                );
                assert_ne!(
                    ti.scanline_window(&expanded, y, 240),
                    ScanlineWindow::Hidden,
                    "row {y} must be swept/revealed by end of Scanlines phase"
                );
            }
        }
    }
}
