//! Deterministic Modern Mode command synthesizer and standalone `B+←` shortcut.
//!
//! Unlike black-box emulator macros that fire wall-clock key timelines, this module
//! drives Saito's 59.7275 Hz deterministic [`saito_battle::Battle`] tick loop directly
//! with pure [`saito_battle::input::keys`] bitmasks. Every emitted input is a legal
//! 10-bit GBA button word, keeping `STRP` replays and netplay rollback deterministic.

use saito_battle::Battle;
use saito_battle::battle::Exe3DeltaRayState;
use saito_battle::input::keys;

/// Fixed per-step duration in ticks (5 ticks ≈ 83.7 ms at 59.7275 Hz).
pub const STEP_TICKS: u8 = 5;
/// Maximum stored charges for the standalone `B+←` shortcut.
pub const BACK_SPECIAL_MAX_CHARGES: u8 = 2;
/// Live fight ticks required to recharge one `B+←` shortcut charge (60 ticks ≈ 1.0 s).
pub const BACK_SPECIAL_RECHARGE_TICKS: u16 = 60;

/// EXE3 `DeltaRay` timing (`content/exe3/chips/giga/init.luau` / ROM `0x080D2608`):
/// 30t pre-warp aim wait (`stage 0`), followed by up to three 26t slashes
/// (`2t` warp out + `2t` warp in + `11t` pre-window where A disqualifies + `11t` acceptance window).
const DELTARAY_PRE_WARP_TICKS: i32 = 30;
const DELTARAY_SLASH_TICKS: i32 = 26;
const DELTARAY_WINDOW_START: i32 = 16;

/// Compute the 1-indexed global slash tick that the *next* `Battle::tick` (`input_delay == 0`)
/// will execute for `state`, where slash 1 occupies `1..=26` and slash 2 occupies `27..=52`.
fn exe3_deltaray_next_global_tick(state: Exe3DeltaRayState) -> Option<i32> {
    if state.stage == 0 {
        return Some(i32::from(state.sub_tick) - (DELTARAY_PRE_WARP_TICKS - 1));
    }
    let next_t = match state.stage {
        1 => 1 + i32::from(state.sub_tick),
        2 => 3 + i32::from(state.sub_tick),
        3 => 5 + i32::from(state.sub_tick),
        _ => return None,
    };
    let slash_idx = if next_t <= DELTARAY_WINDOW_START {
        state.slashes
    } else {
        state.slashes.saturating_sub(1)
    };
    Some(i32::from(slash_idx) * DELTARAY_SLASH_TICKS + next_t)
}

/// How a preset's step directions mirror when played on Side 1 or turned around.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MirrorMode {
    /// Never mirrors (EXE4 `VarSwrd` / `NeoVari` only inspect unflipped direction tables).
    None,
    /// Mirrors `LEFT` <-> `RIGHT` when `battle.player_flip(side) != 0` (EXE2/5/6).
    ByFlip,
    /// Mirrors `LEFT` <-> `RIGHT` when `(side & 1) != 0` (EXE3 `me.alliance`).
    ByAlliance,
}

/// Built-in Hold-A command preset for a specific game and chip.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Preset {
    pub id: &'static str,
    pub game: &'static str,
    pub chip_key: &'static str,
    /// Action key of the waiting state (`"varswrd/action"`, `"neovari/action"`, `"silvfist/action"`, `"gutstrgt/action"`, etc.).
    pub action_key: &'static str,
    /// True when the action enters an A-released wait state whose countdown continues if the user presses Modern again (`varswrd/action`, `neovari/action`).
    pub supports_wait_continue: bool,
    pub move_key: &'static str,
    pub mirror: MirrorMode,
    pub steps: &'static [u16],
}

const SEQ_LONGSWRD: &[u16] = &[0x81, 0x91, 0x11];
const SEQ_FTRSWORD: &[u16] = &[0x21, 0xA1, 0x81, 0x91, 0x11];
const SEQ_WIDESWRD: &[u16] = &[0x41, 0x11, 0x81];
const SEQ_LIFESWRD: &[u16] = &[0x81, 0x21, 0x41, 0x11, 0x81];
const SEQ_SONICBOM: &[u16] = &[0x21, 0x03, 0x11, 0x03];
const SEQ_ELEMSONIC: &[u16] = &[0x03, 0x01, 0x03, 0x21, 0x81, 0x41];

const SEQ_CROSSWRD: &[u16] = &[0x81, 0x11, 0x41];
const SEQ_SPRSONIC: &[u16] = &[0x21, 0x11, 0x21, 0x03];
const SEQ_DBLDREAM: &[u16] = &[0x41, 0x03, 0x81, 0x03, 0x41, 0x03];

const SEQ_BRNZFIST: &[u16] = &[0x81, 0x91, 0x11];
const SEQ_SILVFIST: &[u16] = &[0x11, 0x21, 0x81, 0x11];
const SEQ_GOLDFIST: &[u16] = &[0x03, 0x81, 0x91, 0x11, 0x03];

const SEQ_GUTPUNCH: &[u16] = &[0x81, 0x91, 0x11];
const SEQ_GUTSTRGT: &[u16] = &[0x03, 0x01, 0x03, 0x81, 0x21, 0x11, 0x03];
const SEQ_GUTIMPCT: &[u16] = &[0x21, 0x03, 0x81, 0x03, 0x81, 0x03];

/// All 41 ROM-verified Hold-A command presets across EXE2–EXE6.
pub const PRESETS: &[Preset] = &[
    // EXE2 (8 presets, MirrorMode::ByFlip)
    Preset { id: "exe2/varswrd-longswrd", game: "exe2", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "longswrd", mirror: MirrorMode::ByFlip, steps: SEQ_LONGSWRD },
    Preset { id: "exe2/varswrd-ftrsword", game: "exe2", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "ftrsword", mirror: MirrorMode::ByFlip, steps: SEQ_FTRSWORD },
    Preset { id: "exe2/varswrd-wideswrd", game: "exe2", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "wideswrd", mirror: MirrorMode::ByFlip, steps: SEQ_WIDESWRD },
    Preset { id: "exe2/varswrd-lifeswrd", game: "exe2", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "lifeswrd", mirror: MirrorMode::ByFlip, steps: SEQ_LIFESWRD },
    Preset { id: "exe2/varswrd-sonicbom", game: "exe2", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "sonicbom", mirror: MirrorMode::ByFlip, steps: SEQ_SONICBOM },
    Preset { id: "exe2/brnzfist", game: "exe2", chip_key: "brnzfist", action_key: "brnzfist/action", supports_wait_continue: false, move_key: "brnzfist", mirror: MirrorMode::ByFlip, steps: SEQ_BRNZFIST },
    Preset { id: "exe2/silvfist", game: "exe2", chip_key: "silvfist", action_key: "silvfist/action", supports_wait_continue: false, move_key: "silvfist", mirror: MirrorMode::ByFlip, steps: SEQ_SILVFIST },
    Preset { id: "exe2/goldfist", game: "exe2", chip_key: "goldfist", action_key: "goldfist/action", supports_wait_continue: false, move_key: "goldfist", mirror: MirrorMode::ByFlip, steps: SEQ_GOLDFIST },
    // EXE3 (9 presets, MirrorMode::ByAlliance)
    Preset { id: "exe3/varswrd-longswrd", game: "exe3", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "longswrd", mirror: MirrorMode::ByAlliance, steps: SEQ_LONGSWRD },
    Preset { id: "exe3/varswrd-ftrsword", game: "exe3", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "ftrsword", mirror: MirrorMode::ByAlliance, steps: SEQ_FTRSWORD },
    Preset { id: "exe3/varswrd-wideswrd", game: "exe3", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "wideswrd", mirror: MirrorMode::ByAlliance, steps: SEQ_WIDESWRD },
    Preset { id: "exe3/varswrd-lifeswrd", game: "exe3", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "lifeswrd", mirror: MirrorMode::ByAlliance, steps: SEQ_LIFESWRD },
    Preset { id: "exe3/varswrd-sonicbom", game: "exe3", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "sonicbom", mirror: MirrorMode::ByAlliance, steps: SEQ_SONICBOM },
    Preset { id: "exe3/varswrd-elemsonic", game: "exe3", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "elemsonic", mirror: MirrorMode::ByAlliance, steps: SEQ_ELEMSONIC },
    Preset { id: "exe3/gutpunch", game: "exe3", chip_key: "gutpunch", action_key: "gutpunch/action", supports_wait_continue: false, move_key: "gutpunch", mirror: MirrorMode::ByAlliance, steps: SEQ_GUTPUNCH },
    Preset { id: "exe3/gutstrgt", game: "exe3", chip_key: "gutstrgt", action_key: "gutstrgt/action", supports_wait_continue: false, move_key: "gutstrgt", mirror: MirrorMode::ByAlliance, steps: SEQ_GUTSTRGT },
    Preset { id: "exe3/gutimpct", game: "exe3", chip_key: "gutimpct", action_key: "gutimpct/action", supports_wait_continue: false, move_key: "gutimpct", mirror: MirrorMode::ByAlliance, steps: SEQ_GUTIMPCT },
    // EXE4 (8 presets, MirrorMode::None)
    Preset { id: "exe4/varswrd-longswrd", game: "exe4", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "longswrd", mirror: MirrorMode::None, steps: SEQ_LONGSWRD },
    Preset { id: "exe4/varswrd-ftrsword", game: "exe4", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "ftrsword", mirror: MirrorMode::None, steps: SEQ_FTRSWORD },
    Preset { id: "exe4/varswrd-wideswrd", game: "exe4", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "wideswrd", mirror: MirrorMode::None, steps: SEQ_WIDESWRD },
    Preset { id: "exe4/varswrd-lifeswrd", game: "exe4", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "lifeswrd", mirror: MirrorMode::None, steps: SEQ_LIFESWRD },
    Preset { id: "exe4/varswrd-sonicbom", game: "exe4", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "sonicbom", mirror: MirrorMode::None, steps: SEQ_SONICBOM },
    Preset { id: "exe4/neovari-crosswrd", game: "exe4", chip_key: "neovari", action_key: "neovari/action", supports_wait_continue: true, move_key: "crosswrd", mirror: MirrorMode::None, steps: SEQ_CROSSWRD },
    Preset { id: "exe4/neovari-sprsonic", game: "exe4", chip_key: "neovari", action_key: "neovari/action", supports_wait_continue: true, move_key: "sprsonic", mirror: MirrorMode::None, steps: SEQ_SPRSONIC },
    Preset { id: "exe4/neovari-dbldream", game: "exe4", chip_key: "neovari", action_key: "neovari/action", supports_wait_continue: true, move_key: "dbldream", mirror: MirrorMode::None, steps: SEQ_DBLDREAM },
    // EXE5 (8 presets, MirrorMode::ByFlip)
    Preset { id: "exe5/varswrd-longswrd", game: "exe5", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "longswrd", mirror: MirrorMode::ByFlip, steps: SEQ_LONGSWRD },
    Preset { id: "exe5/varswrd-ftrsword", game: "exe5", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "ftrsword", mirror: MirrorMode::ByFlip, steps: SEQ_FTRSWORD },
    Preset { id: "exe5/varswrd-wideswrd", game: "exe5", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "wideswrd", mirror: MirrorMode::ByFlip, steps: SEQ_WIDESWRD },
    Preset { id: "exe5/varswrd-lifeswrd", game: "exe5", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "lifeswrd", mirror: MirrorMode::ByFlip, steps: SEQ_LIFESWRD },
    Preset { id: "exe5/varswrd-sonicbom", game: "exe5", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "sonicbom", mirror: MirrorMode::ByFlip, steps: SEQ_SONICBOM },
    Preset { id: "exe5/neovari-crosswrd", game: "exe5", chip_key: "neovari", action_key: "neovari/action", supports_wait_continue: true, move_key: "crosswrd", mirror: MirrorMode::ByFlip, steps: SEQ_CROSSWRD },
    Preset { id: "exe5/neovari-sprsonic", game: "exe5", chip_key: "neovari", action_key: "neovari/action", supports_wait_continue: true, move_key: "sprsonic", mirror: MirrorMode::ByFlip, steps: SEQ_SPRSONIC },
    Preset { id: "exe5/neovari-dbldream", game: "exe5", chip_key: "neovari", action_key: "neovari/action", supports_wait_continue: true, move_key: "dbldream", mirror: MirrorMode::ByFlip, steps: SEQ_DBLDREAM },
    // EXE6 (8 presets, MirrorMode::ByFlip)
    Preset { id: "exe6/varswrd-longswrd", game: "exe6", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "longswrd", mirror: MirrorMode::ByFlip, steps: SEQ_LONGSWRD },
    Preset { id: "exe6/varswrd-ftrsword", game: "exe6", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "ftrsword", mirror: MirrorMode::ByFlip, steps: SEQ_FTRSWORD },
    Preset { id: "exe6/varswrd-wideswrd", game: "exe6", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "wideswrd", mirror: MirrorMode::ByFlip, steps: SEQ_WIDESWRD },
    Preset { id: "exe6/varswrd-lifeswrd", game: "exe6", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "lifeswrd", mirror: MirrorMode::ByFlip, steps: SEQ_LIFESWRD },
    Preset { id: "exe6/varswrd-sonicbom", game: "exe6", chip_key: "varswrd", action_key: "varswrd/action", supports_wait_continue: true, move_key: "sonicbom", mirror: MirrorMode::ByFlip, steps: SEQ_SONICBOM },
    Preset { id: "exe6/neovari-crosswrd", game: "exe6", chip_key: "neovari", action_key: "neovari/action", supports_wait_continue: true, move_key: "crosswrd", mirror: MirrorMode::ByFlip, steps: SEQ_CROSSWRD },
    Preset { id: "exe6/neovari-sprsonic", game: "exe6", chip_key: "neovari", action_key: "neovari/action", supports_wait_continue: true, move_key: "sprsonic", mirror: MirrorMode::ByFlip, steps: SEQ_SPRSONIC },
    Preset { id: "exe6/neovari-dbldream", game: "exe6", chip_key: "neovari", action_key: "neovari/action", supports_wait_continue: true, move_key: "dbldream", mirror: MirrorMode::ByFlip, steps: SEQ_DBLDREAM },
];

/// Return all presets belonging to `game` (empty slice for EXE1 / OSS).
pub fn presets_for_game(game: &str) -> Vec<&'static Preset> {
    PRESETS.iter().filter(|p| p.game == game).collect()
}

/// Look up a built-in preset by its stable ID.
pub fn preset_by_id(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == id)
}

/// Swap `LEFT` and `RIGHT` in a GBA button word when `mirrored` is true.
pub const fn mirror_word(word: u16, mirrored: bool) -> u16 {
    if !mirrored {
        return word;
    }
    let rest = word & !(keys::LEFT | keys::RIGHT);
    let left_to_right = if word & keys::LEFT != 0 { keys::RIGHT } else { 0 };
    let right_to_left = if word & keys::RIGHT != 0 { keys::LEFT } else { 0 };
    rest | left_to_right | right_to_left
}

/// Format a preset's step words as a compact arrow/button sequence string (e.g. `"↓ ↘ →"`).
pub fn format_steps_arrows(steps: &[u16]) -> String {
    const DIRS: u16 = keys::UP | keys::DOWN | keys::LEFT | keys::RIGHT;
    steps
        .iter()
        .filter_map(|&w| {
            let dir = match w & DIRS {
                x if x == keys::DOWN => "↓",
                x if x == keys::UP => "↑",
                x if x == keys::LEFT => "←",
                x if x == keys::RIGHT => "→",
                x if x == (keys::DOWN | keys::RIGHT) => "↘",
                x if x == (keys::DOWN | keys::LEFT) => "↙",
                x if x == (keys::UP | keys::RIGHT) => "↗",
                x if x == (keys::UP | keys::LEFT) => "↖",
                _ => "",
            };
            if w & keys::B != 0 && !dir.is_empty() {
                Some(format!("{dir}+B"))
            } else if w & keys::B != 0 {
                Some("B".to_string())
            } else if !dir.is_empty() {
                Some(dir.to_string())
            } else {
                None
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BackPulse {
    None,
    /// Release already-held B / back direction on this tick, then fire on the next tick.
    ReleaseThenFire(u16),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ActiveSequence {
    preset: &'static Preset,
    mirrored: bool,
    launch: [u16; STEP_TICKS as usize],
    launch_pos: u8,
    step_idx: usize,
    step_tick: u8,
    entered_action: bool,
}

impl ActiveSequence {
    fn is_mirrored(preset: &Preset, battle: &Battle, side: u8) -> bool {
        match preset.mirror {
            MirrorMode::None => false,
            MirrorMode::ByFlip => battle.player_flip(side) != 0,
            MirrorMode::ByAlliance => (side & 1) != 0,
        }
    }

    fn from_hand(preset: &'static Preset, battle: &Battle, side: u8) -> Self {
        let a_held = battle.player_held_buttons(side) & keys::A != 0;
        let a_chargeable = battle.player_a_chargeable(side);
        let launch = if a_held {
            [0, keys::A, keys::A, keys::A, keys::A]
        } else if a_chargeable {
            [keys::A, 0, keys::A, keys::A, keys::A]
        } else {
            [keys::A, keys::A, keys::A, keys::A, keys::A]
        };
        ActiveSequence {
            preset,
            mirrored: Self::is_mirrored(preset, battle, side),
            launch,
            launch_pos: 0,
            step_idx: 0,
            step_tick: 0,
            entered_action: false,
        }
    }

    fn from_waiting_action(preset: &'static Preset, battle: &Battle, side: u8) -> Self {
        ActiveSequence {
            preset,
            mirrored: Self::is_mirrored(preset, battle, side),
            launch: [keys::A; STEP_TICKS as usize],
            launch_pos: STEP_TICKS,
            step_idx: 0,
            step_tick: 0,
            entered_action: true,
        }
    }

    fn current_word(&self) -> u16 {
        if (self.launch_pos as usize) < self.launch.len() {
            self.launch[self.launch_pos as usize]
        } else {
            mirror_word(self.preset.steps[self.step_idx], self.mirrored)
        }
    }

    /// Advance by one committed tick; returns `false` when the sequence has finished its final tick.
    fn advance(&mut self) -> bool {
        if (self.launch_pos as usize) < self.launch.len() {
            self.launch_pos += 1;
            return true;
        }
        let is_last = self.step_idx + 1 >= self.preset.steps.len();
        let limit = if is_last { 2 } else { STEP_TICKS };
        self.step_tick += 1;
        if self.step_tick >= limit {
            self.step_tick = 0;
            self.step_idx += 1;
            if self.step_idx >= self.preset.steps.len() {
                return false;
            }
        }
        true
    }
}

/// Pure, tick-synchronized state machine for Modern Mode one-button commands, EXE3 DeltaRay
/// mash-A timing assist, and the standalone `B+←` shortcut.
///
/// Hosts call [`AssistState::plan_tick`] before stepping the simulation and commit the returned next state
/// only when a tick actually ran (`Session::fresh == true`), preventing netplay stalls from eating steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssistState {
    modern_preset: Option<&'static Preset>,
    active: Option<ActiveSequence>,
    prev_modern_down: bool,
    prev_back_down: bool,
    prev_raw_a_down: bool,
    prev_emitted_a: bool,
    deltaray_pending_slash: Option<u8>,
    deltaray_fired_slash: Option<u8>,
    back_charges: u8,
    back_recharge: u16,
    back_pulse: BackPulse,
}

impl Default for AssistState {
    fn default() -> Self {
        Self::new(None)
    }
}

impl AssistState {
    pub fn new(modern_preset: Option<&'static Preset>) -> Self {
        Self {
            modern_preset,
            active: None,
            prev_modern_down: false,
            prev_back_down: false,
            prev_raw_a_down: false,
            prev_emitted_a: false,
            deltaray_pending_slash: None,
            deltaray_fired_slash: None,
            back_charges: BACK_SPECIAL_MAX_CHARGES,
            back_recharge: 0,
            back_pulse: BackPulse::None,
        }
    }

    pub fn set_modern_preset(&mut self, preset: Option<&'static Preset>) {
        self.modern_preset = preset;
        self.active = None;
        self.deltaray_pending_slash = None;
        self.deltaray_fired_slash = None;
    }

    pub fn modern_preset(&self) -> Option<&'static Preset> {
        self.modern_preset
    }

    /// Reset transient sequence/charge state at the start of a new round while keeping the locked preset.
    pub fn reset_round(&mut self) {
        self.active = None;
        self.prev_modern_down = false;
        self.prev_back_down = false;
        self.prev_raw_a_down = false;
        self.prev_emitted_a = false;
        self.deltaray_pending_slash = None;
        self.deltaray_fired_slash = None;
        self.back_charges = BACK_SPECIAL_MAX_CHARGES;
        self.back_recharge = 0;
        self.back_pulse = BackPulse::None;
    }

    pub fn back_special_charges(&self) -> u8 {
        self.back_charges
    }

    pub fn back_special_recharge(&self) -> u16 {
        self.back_recharge
    }

    pub fn modern_sequence_active(&self) -> bool {
        self.active.is_some()
    }

    /// Plan one deterministic tick of input without mutating `self`.
    /// `input_delay` is how many ticks ahead of `battle` the returned button word will land
    /// (`0` for unbuffered offline play, `present_delay` for netplay).
    /// Returns `(effective_gba_buttons, next_state)`.
    pub fn plan_tick(
        &self,
        battle: &Battle,
        side: u8,
        raw_buttons: u16,
        modern_down: bool,
        back_down: bool,
        input_delay: u32,
    ) -> (u16, Self) {
        let mut next = self.clone();
        let raw = raw_buttons & 0x3FF;
        let modern_pressed = modern_down && !self.prev_modern_down;
        let back_pressed = back_down && !self.prev_back_down;
        let raw_a_down = raw & keys::A != 0;
        let raw_a_pressed = raw_a_down && !self.prev_raw_a_down;
        next.prev_modern_down = modern_down;
        next.prev_back_down = back_down;
        next.prev_raw_a_down = raw_a_down;

        let finish = |eff: u16, mut state: Self| -> (u16, Self) {
            state.prev_emitted_a = eff & keys::A != 0;
            (eff, state)
        };

        let in_fight = battle.player_in_fight_mode();
        let dimmed = battle.is_dimmed();
        let over = battle.is_battle_over();
        let paused = battle.paused;

        let matching_modern = next.modern_preset.is_some_and(|p| p.game == battle.content.game());
        let deltaray = if matching_modern && in_fight && !over {
            battle.exe3_deltaray_state(side)
        } else {
            None
        };
        if deltaray.is_none() {
            next.deltaray_pending_slash = None;
            next.deltaray_fired_slash = None;
        }

        // 1. Recharge `B+←` strictly during live, unpaused, undimmed fighting ticks.
        if in_fight && !dimmed && !over && !paused && next.back_charges < BACK_SPECIAL_MAX_CHARGES {
            if next.back_recharge > 0 {
                next.back_recharge -= 1;
            }
            if next.back_recharge == 0 {
                next.back_charges += 1;
                if next.back_charges < BACK_SPECIAL_MAX_CHARGES {
                    next.back_recharge = BACK_SPECIAL_RECHARGE_TICKS;
                }
            }
        }

        // 2. Abort any active Modern sequence if the battle left live undimmed play or START was pressed.
        if let Some(mut seq) = next.active.take() {
            let active_action = battle.player_active_action_key(side);
            if !in_fight || dimmed || over || paused || (raw & keys::START != 0) {
                return finish(raw, next);
            }
            // Repeat press breaks the sequence and releases A so the player cannot mash to buffer.
            if modern_pressed {
                return finish(raw & !keys::A, next);
            }
            // Track entry into / exit from the command-wait action.
            if !seq.entered_action {
                if active_action == Some(seq.preset.action_key) {
                    seq.entered_action = true;
                } else if seq.launch_pos > 0
                    && (!battle.player_can_use_chip(side) || battle.player_next_chip_key(side) != Some(seq.preset.chip_key))
                {
                    return finish(raw, next);
                }
            } else if active_action != Some(seq.preset.action_key) {
                return finish(raw, next);
            }

            let word = seq.current_word();
            if seq.advance() {
                next.active = Some(seq);
            }
            return finish(word, next);
        }

        // 3. Complete any pending 2-tick `B+←` pulse (release pre-held bits -> fire on this tick).
        if let BackPulse::ReleaseThenFire(back_dir) = next.back_pulse {
            next.back_pulse = BackPulse::None;
            if in_fight && !over && !paused && (raw & keys::START == 0) {
                return finish(emit_back_special(raw, back_dir), next);
            }
            return finish(raw, next);
        }

        // 4. Try starting a new Modern sequence on a rising edge (strictly gated, no buffering).
        if modern_pressed && in_fight && !dimmed && !over && !paused && (raw & keys::START == 0)
            && let Some(preset) = next.modern_preset
        {
            let continuing_wait = preset.supports_wait_continue
                && battle.player_active_action_key(side) == Some(preset.action_key)
                && battle
                    .player_attack_step_and_count(side)
                    .is_some_and(|(step, count)| step == 0 || (step == 4 && count > 0));
            let fresh_from_hand = !continuing_wait
                && battle.player_can_use_chip(side)
                && battle.player_next_chip_key(side) == Some(preset.chip_key);

            if continuing_wait || fresh_from_hand {
                let mut seq = if continuing_wait {
                    ActiveSequence::from_waiting_action(preset, battle, side)
                } else {
                    ActiveSequence::from_hand(preset, battle, side)
                };
                let word = seq.current_word();
                if seq.advance() {
                    next.active = Some(seq);
                }
                return finish(word, next);
            }
        }

        // 5. Try firing standalone `B+←` shortcut on rising edge (allowed while dimmed too, e.g. Colonel).
        if back_pressed && in_fight && !over && !paused && (raw & keys::START == 0) && next.back_charges > 0 {
            next.back_charges -= 1;
            if next.back_recharge == 0 {
                next.back_recharge = BACK_SPECIAL_RECHARGE_TICKS;
            }
            let back_dir = battle.player_back_special_key(side);
            let held_on_actor = battle.player_held_buttons(side);
            if held_on_actor & (keys::B | back_dir) != 0 {
                next.back_pulse = BackPulse::ReleaseThenFire(back_dir);
                return finish(raw & !(keys::B | keys::LEFT | keys::RIGHT | keys::A), next);
            }
            return finish(emit_back_special(raw, back_dir), next);
        }

        // 6. EXE3 Modern Mode mash-A assist for DeltaRay:
        //    Mask early A presses during the 15-tick pre-window (preventing ROM `0x080D2608`
        //    early-A disqualification) and emit a legal A rising edge once the slash window opens.
        if let Some(dr) = deltaray
            && !paused
            && let Some(next_global_t) = exe3_deltaray_next_global_tick(dr)
        {
            let land_t = next_global_t + i32::try_from(input_delay).unwrap_or(0);
            if (1..=DELTARAY_SLASH_TICKS * 2).contains(&land_t) {
                let slash = ((land_t - 1) / DELTARAY_SLASH_TICKS) as u8;
                let phase_t = (land_t - 1) % DELTARAY_SLASH_TICKS + 1;
                if slash == 0 && next.deltaray_fired_slash == Some(1) {
                    next.deltaray_fired_slash = None;
                    next.deltaray_pending_slash = None;
                }
                let slash_active = slash == 0
                    || next_global_t > DELTARAY_SLASH_TICKS
                    || dr.a_state == 1
                    || next.deltaray_fired_slash == Some(0);
                if slash_active {
                    if raw_a_pressed && next.deltaray_fired_slash != Some(slash) {
                        next.deltaray_pending_slash = Some(slash);
                    }
                    let eff = if phase_t < DELTARAY_WINDOW_START {
                        raw & !keys::A
                    } else if next.deltaray_pending_slash == Some(slash) && next.deltaray_fired_slash != Some(slash) {
                        if self.prev_emitted_a {
                            // Guarantee a clean 0 -> 1 rising edge on the next tick.
                            raw & !keys::A
                        } else {
                            next.deltaray_pending_slash = None;
                            next.deltaray_fired_slash = Some(slash);
                            raw | keys::A
                        }
                    } else {
                        raw & !keys::A
                    };
                    return finish(eff, next);
                }
            }
        }

        finish(raw, next)
    }
}

const fn emit_back_special(raw: u16, back_dir: u16) -> u16 {
    (raw & !(keys::UP | keys::DOWN | keys::LEFT | keys::RIGHT | keys::A)) | keys::B | back_dir
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exe3_deltaray_global_tick_timeline_is_contiguous() {
        assert_eq!(
            exe3_deltaray_next_global_tick(Exe3DeltaRayState { stage: 0, slashes: 0, a_state: 0, sub_tick: 1 }),
            Some(-28)
        );
        assert_eq!(
            exe3_deltaray_next_global_tick(Exe3DeltaRayState { stage: 0, slashes: 0, a_state: 0, sub_tick: 29 }),
            Some(0)
        );
        // Slash 1: 1..=26
        assert_eq!(
            exe3_deltaray_next_global_tick(Exe3DeltaRayState { stage: 1, slashes: 0, a_state: 0, sub_tick: 0 }),
            Some(1)
        );
        assert_eq!(
            exe3_deltaray_next_global_tick(Exe3DeltaRayState { stage: 3, slashes: 0, a_state: 0, sub_tick: 11 }),
            Some(16)
        );
        assert_eq!(
            exe3_deltaray_next_global_tick(Exe3DeltaRayState { stage: 3, slashes: 1, a_state: 1, sub_tick: 12 }),
            Some(17)
        );
        assert_eq!(
            exe3_deltaray_next_global_tick(Exe3DeltaRayState { stage: 3, slashes: 1, a_state: 1, sub_tick: 21 }),
            Some(26)
        );
        // Slash 2: 27..=52
        assert_eq!(
            exe3_deltaray_next_global_tick(Exe3DeltaRayState { stage: 1, slashes: 1, a_state: 0, sub_tick: 0 }),
            Some(27)
        );
        assert_eq!(
            exe3_deltaray_next_global_tick(Exe3DeltaRayState { stage: 3, slashes: 1, a_state: 0, sub_tick: 11 }),
            Some(42)
        );
        assert_eq!(
            exe3_deltaray_next_global_tick(Exe3DeltaRayState { stage: 3, slashes: 2, a_state: 1, sub_tick: 21 }),
            Some(52)
        );
        // Slash 3: 53..=78
        assert_eq!(
            exe3_deltaray_next_global_tick(Exe3DeltaRayState { stage: 1, slashes: 2, a_state: 0, sub_tick: 0 }),
            Some(53)
        );
    }

    #[test]
    fn preset_table_count_and_uniqueness() {
        assert_eq!(PRESETS.len(), 41);
        for (i, p) in PRESETS.iter().enumerate() {
            assert!(!p.steps.is_empty());
            assert!(PRESETS[..i].iter().all(|q| q.id != p.id), "duplicate preset id {}", p.id);
        }
        assert_eq!(presets_for_game("exe1").len(), 0);
        assert_eq!(presets_for_game("exe2").len(), 8);
        assert_eq!(presets_for_game("exe3").len(), 9);
        assert_eq!(presets_for_game("exe4").len(), 8);
        assert_eq!(presets_for_game("exe5").len(), 8);
        assert_eq!(presets_for_game("exe6").len(), 8);
    }

    #[test]
    fn mirror_word_swaps_left_and_right_only() {
        assert_eq!(mirror_word(0x91, false), 0x91);
        assert_eq!(mirror_word(0x91, true), 0xA1);
        assert_eq!(mirror_word(0x21, true), 0x11);
        assert_eq!(mirror_word(0x03, true), 0x03);
    }

    #[test]
    fn arrow_formatting_matches_sequences() {
        assert_eq!(format_steps_arrows(SEQ_LONGSWRD), "↓ ↘ →");
        assert_eq!(format_steps_arrows(SEQ_ELEMSONIC), "B B ← ↓ ↑");
        assert_eq!(format_steps_arrows(SEQ_GUTSTRGT), "B B ↓ ← → B");
    }
}
