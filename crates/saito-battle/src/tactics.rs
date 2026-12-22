//! EXE4.5 Real Operation Tactics screen (`BR4J 0x0801FC8C..0x08021900`, `0x080259C2`).
//!
//! Pressing `UP` (Target selection) or `DOWN` (Distance selection) during active
//! Real Operation combat (when neither side is dimmed, battle-over, in PA input
//! mode, or holding `LEFT`/`RIGHT`) pauses the battle (`0x0800764A -> SetBattlePaused`)
//! and enters `fight::TACTICS`. Each player navigates their Tactics window (or
//! answers the Link Battle opponent-join prompt) with zero gauge cost, and once
//! both sides finish, their target and formation distance (`1..=5`, default `3`)
//! commit atomically. The opening exchange precedes the battle start banner.

use crate::battle::Battle;
use crate::collision::f1;
use crate::content::{Shown, SoundRole};
use crate::custom::chatbox::{Chatbox, Script};
use crate::input::{Joypad, keys};
use crate::object::{ObjectRef, flags};
use crate::setup::effects;

/// Default formation distance in panels (`BR4J 0x08024A8A`: `op-state +0x0E = 3`).
pub const DEFAULT_DISTANCE: u8 = 3;
/// Minimum formation distance (closest to target).
pub const MIN_DISTANCE: u8 = 1;
/// Maximum formation distance (furthest back).
pub const MAX_DISTANCE: u8 = 5;
/// Fully-open Tactics window height in 8px tile rows (`BR4J 0x08020A48`).
pub const WINDOW_MAX_HEIGHT: u8 = 16;
/// Window vertical expand/collapse step in tile rows per frame (8 frames total).
pub const WINDOW_STEP: u8 = 2;
/// Frames spent expanding/collapsing the Link Battle OpponentPrompt chatbox
/// across intermediate steps `0 -> 1 -> 2` (2 frames per step, 6 frames total).
pub const PROMPT_ANIM_TICKS: u8 = 6;
/// Target entries displayed per page (`BR4J 0x08020D70`).
pub const TARGETS_PER_PAGE: usize = 4;

/// Persistent per-side Real Operation tactics (`BR4J` op-state `+0x0E` distance
/// and `+0x44` target object).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RealOpTactics {
    /// Desired formation distance in panels (`1..=5`, default `3`).
    pub distance: u8,
    /// Selected target object (`None` = default opposing player Navi).
    pub target: Option<ObjectRef>,
}

impl Default for RealOpTactics {
    fn default() -> Self {
        Self { distance: DEFAULT_DISTANCE, target: None }
    }
}

/// What happens once a Tactics window finishes its 8-frame vertical collapse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CloseNext {
    /// Enter `Waiting` for link sync.
    Wait,
    /// Chained Target -> Distance: open Distance next (`mask & 1 != 0`).
    OpenDistance,
    /// B-pressed from chained Distance: re-open Target (`mask & 2 != 0`).
    ReopenTarget,
}

/// Active sub-state of one side's Tactics screen (`BR4J 0x0801FE3C`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TacticsPhase {
    /// 6-frame bottom chatbox expand (`window_height`: `1..=6` -> box steps `0, 1, 2`)
    /// before entering `OpponentPrompt`.
    PromptOpening,
    /// Sub-state 0 (`0x0801FEA2`): Link Battle opponent opened Tactics; ask this
    /// player whether they also want to change tactics (`0` = Yes, `1` = No).
    OpponentPrompt { choice: u8 },
    /// 6-frame bottom chatbox collapse (`window_height`: `6..=1` -> box steps `2, 1, 0`)
    /// before opening Target (`to_target = true`) or entering `Waiting` (`false`).
    PromptClosing { to_target: bool },
    /// 8-frame vertical expand (`window_height`: `2..=16` step `2`).
    Opening { to_target: bool },
    /// Sub-state 1 (`0x0801FFE4`): Target selection (`どのてきを / ねらう?`).
    Target,
    /// Sub-state 2 (`0x0802028A`): Distance selection (`てきとの / まあいは?`).
    Distance,
    /// Sub-state 7 (`0x080208A4`): R-button Battle Chip info card viewer.
    ChipInfo { slot: u8, return_to_target: bool },
    /// Sub-state 4 (`0x080205DC`): L-button run/no-running message chatbox.
    RunMessage { return_to_target: bool },
    /// 8-frame vertical collapse (`window_height`: `16..=0` step `2`).
    Closing { from_target: bool, next: CloseNext },
    /// Sub-state 3 (`0x0802046E`): Finished selecting; waiting for the other side.
    Waiting,
}

/// Per-side active Tactics menu session state.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TacticsSideState {
    pub phase: TacticsPhase,
    /// 2-bit per-side open mask: bit 1 = Target, bit 0 = Distance.
    /// `1` = Distance only, `2` = Target only, `3` = Target -> Distance chained,
    /// `0` = passive (started on OpponentPrompt).
    pub mask: u8,
    /// Current window height in tile rows (`0..=16`).
    pub window_height: u8,
    /// Snapshot of valid targets collected when Tactics opened.
    pub targets: Vec<ObjectRef>,
    /// Selected index in `targets` (`0..targets.len()`).
    pub target_cursor: u8,
    /// Target active before Tactics opened (restored on unchained B-cancel).
    pub snapshot_target: Option<ObjectRef>,
    /// Pending target to commit when both sides finish.
    pub pending_target: Option<ObjectRef>,
    /// Pending distance (`1..=5`) to commit when both sides finish.
    pub distance: u8,
    /// Distance active before Tactics opened (restored on unchained B-cancel).
    pub snapshot_distance: u8,
    /// Per-side menu joypad with standard GBA auto-repeat.
    pub joypad: Joypad,
    /// 6-tick cursor animation counter (`0..18`, frames `0, 1, 2` per `0x0802107C`).
    pub cursor_tick: u8,
    /// Reticle/chip-arrow animation counter (`0..20`).
    pub anim_tick: u8,
    /// BR4J +0x7C. Add this RGB555 color only to the local cursor's target.
    pub target_shader: Shown<u16>,
    /// Presentation only. The sync label blinks from the first waiting frame (BR4J 0x0801557C).
    pub waiting_tick: Shown<u8>,
    /// Presentation only. Portrait animation updates since it appeared (`BR4J 0x08020AB2` / `0x08020B08`).
    pub portrait_tick: Shown<u32>,
    /// Interactive ticks spent in this Tactics session (checked against `RoundSetup::custom_screen_limit`).
    pub elapsed_ticks: u16,
    /// Active chatbox during `RunMessage`.
    pub chatbox: Option<Chatbox>,
}

impl TacticsSideState {
    /// Current 3-frame cursor animation index (`0..=2`).
    pub fn cursor_frame(&self) -> u8 {
        (self.cursor_tick / 6) % 3
    }

    /// Current 2-frame chip-info arrow animation index (`0..=1`).
    pub fn chip_arrow_frame(&self) -> u8 {
        (self.anim_tick / 8) & 1
    }

    /// Currently highlighted target object while in Target selection.
    pub fn highlighted_target(&self) -> Option<ObjectRef> {
        matches!(self.phase, TacticsPhase::Target | TacticsPhase::Opening { to_target: true })
            .then(|| self.targets.get(self.target_cursor as usize).copied())
            .flatten()
    }

    /// Chatbox opening step (`0..=3`) for `PromptOpening` / `OpponentPrompt` / `PromptClosing`.
    pub fn prompt_box_step(&self) -> Option<u8> {
        match self.phase {
            TacticsPhase::PromptOpening | TacticsPhase::PromptClosing { .. } => {
                Some((self.window_height.saturating_sub(1) / 2).min(2))
            }
            TacticsPhase::OpponentPrompt { .. } => Some(3),
            _ => None,
        }
    }

    /// Deterministic button pulse for non-human Practice opponents (or a disconnected
    /// second pad) to cleanly exit any active Tactics phase without softlocking.
    pub fn auto_dismiss_keys(&self) -> Option<u16> {
        let pulse = (self.cursor_tick & 1) == 0;
        match self.phase {
            TacticsPhase::Waiting => None,
            TacticsPhase::PromptOpening
            | TacticsPhase::PromptClosing { .. }
            | TacticsPhase::Opening { .. }
            | TacticsPhase::Closing { .. } => Some(0),
            TacticsPhase::OpponentPrompt { .. } | TacticsPhase::ChipInfo { .. } => Some(if pulse { keys::B } else { 0 }),
            TacticsPhase::Target | TacticsPhase::Distance | TacticsPhase::RunMessage { .. } => Some(if pulse { keys::A } else { 0 }),
        }
    }
}

/// Active Tactics screen state across both players (`Battle::tactics`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TacticsScreenState {
    pub sides: [TacticsSideState; 2],
}

/// Whether `r` is currently a valid target for `side` (`BR4J 0x080259C2` `ValidateOpTargets`).
pub fn is_valid_target(b: &Battle, side: u8, r: ObjectRef) -> bool {
    if !b.objects.is_allocated(r) {
        return false;
    }
    let o = b.objects.get(r);
    // BR4J 08020C24 lists registered obstacles. A stage boulder can
    // lack ACTIVE despite owning a live slot (see exelib/boulder).
    let stage = b.field.objects.slots[6..].contains(&Some(r));
    if (o.flags & flags::ACTIVE == 0 && !stage) || o.hp == 0 {
        return false;
    }
    if o.collision.is_some_and(|c| b.collision.get(c).f1 & f1::DEAD != 0) {
        return false;
    }
    let other = (side ^ 1) as usize & 1;
    let is_enemy_actor = b.round.alive_actors[other].iter().any(|&slot| slot == Some(r));
    // BR4J 08020C5A / 080218F8 only lists obstacles present in its target table
    // (excluding hidden mines and flying propeller bombs).
    let is_obstacle = b.field.objects.slots.iter().any(|&slot| slot == Some(r))
        && o.collision.is_some()
        && !matches!(b.local_kind_key(r), "mine/land-mine" | "propbom/bomb");
    is_enemy_actor || is_obstacle
}

/// Collect targetable objects for `side` (`BR4J 0x08020B80`):
/// opposing player/actors first, then active field obstacles (enemy side, stage, own side).
pub fn collect_targets(b: &Battle, side: u8) -> Vec<ObjectRef> {
    let other = (side ^ 1) as usize & 1;
    let own = side as usize & 1;
    let mut out = Vec::new();
    let mut push_if_valid = |r: ObjectRef| {
        if !out.contains(&r) && is_valid_target(b, side, r) {
            out.push(r);
        }
    };
    for slot in b.round.alive_actors[other].iter().flatten() {
        push_if_valid(*slot);
    }
    // Enemy-side obstacles, stage obstacles, then own-side obstacles.
    for idx in [other * 3, other * 3 + 1, other * 3 + 2, 6, 7, own * 3, own * 3 + 1, own * 3 + 2] {
        if let Some(r) = b.field.objects.slots[idx] {
            push_if_valid(r);
        }
    }
    out
}

/// First occupied visible chip slot in `side`'s Real Operation bar (starting from `cursor`).
fn first_visible_chip_slot(b: &Battle, side: u8) -> Option<u8> {
    let hud = b.real_op_hud[side as usize & 1]?;
    let cur = (hud.cursor as usize).min(2);
    for off in 0..3 {
        let idx = (cur + off) % 3;
        if hud.slots[idx].is_some() {
            return Some(idx as u8);
        }
    }
    None
}

/// Next/previous occupied visible chip slot in `side`'s Real Operation bar.
fn step_visible_chip_slot(b: &Battle, side: u8, cur: u8, dir: i8) -> Option<u8> {
    let hud = b.real_op_hud[side as usize & 1]?;
    for step in 1..=2i8 {
        let cand = (cur as i8 + dir * step).rem_euclid(3) as usize;
        if hud.slots[cand].is_some() {
            return Some(cand as u8);
        }
    }
    None
}

/// Build the `Chatbox` for a side's L-button no-running message (`BR4J 0x080205DC`).
fn run_message_chatbox(b: &Battle, side: u8) -> Chatbox {
    let navi = b.stats[side as usize & 1].navi;
    let data = b.content.navi(navi);
    let mut lines = [0u8; 3];
    for (dst, &src) in lines.iter_mut().zip(data.run_message.counts.iter()) {
        *dst = src;
    }
    if lines == [0, 0, 0] {
        lines = [16, 0, 0];
    }
    let rules = &b.game_rules().custom_screen;
    Chatbox::new(Script::RunMessage { lines })
        .commands_wait_for_text(rules.chatbox_commands_wait_for_text)
        .end_clears_tiles(rules.chatbox_end_clears_tiles)
        .character_ends_tick(rules.chatbox_character_ends_tick)
        .talking(*data.run_message.talking)
}

/// Determine the 4-bit Tactics open mask on a `fight::FIGHTING` tick (`BR4J 0x08008304` + `0x0800834C`).
///
/// Bit layout:
/// - Side 0: bit 0 (`0x01`) = Distance (`DOWN`), bit 1 (`0x02`) = Target (`UP`)
/// - Side 1: bit 2 (`0x04`) = Distance (`DOWN`), bit 3 (`0x08`) = Target (`UP`)
pub fn open_request_mask(b: &Battle) -> u8 {
    if !b.game_rules().flow.tactics() || b.is_dimmed() || b.is_battle_over() {
        return 0;
    }
    if b.real_op_hud.iter().any(|h| h.is_some_and(|h| h.pa_mode)) {
        return 0;
    }
    let link = b.setup.settings.effects & effects::LINK != 0;
    let mut mask = 0u8;
    for side in 0..2u8 {
        if side == 1 && !link {
            continue;
        }
        let pressed = b.inputs[side as usize].pressed;
        // BR4J 0x0800834C: LEFT | RIGHT (0x30) cancels Tactics opening on that tick.
        if pressed & (keys::LEFT | keys::RIGHT) != 0 {
            continue;
        }
        if pressed & keys::UP != 0 {
            mask |= 2 << (side * 2);
        } else if pressed & keys::DOWN != 0 {
            mask |= 1 << (side * 2);
        }
    }
    mask
}

impl TacticsScreenState {
    /// Open a new Tactics session for the 4-bit request mask (`open_request_mask`).
    pub fn open(b: &Battle, full_mask: u8) -> Self {
        let link = b.setup.settings.effects & effects::LINK != 0;
        let sides = std::array::from_fn(|s| {
            let side = s as u8;
            let side_mask = (full_mask >> (side * 2)) & 3;
            let targets = collect_targets(b, side);
            let current = b.real_op_tactics[s];
            let current_target = current.target.filter(|&r| is_valid_target(b, side, r));
            let target_cursor = current_target
                .and_then(|r| targets.iter().position(|&t| t == r))
                .unwrap_or(0) as u8;
            let distance = current.distance.clamp(MIN_DISTANCE, MAX_DISTANCE);

            let (phase, window_height) = if side_mask != 0 {
                let to_target = (side_mask & 2) != 0;
                (TacticsPhase::Opening { to_target }, WINDOW_STEP)
            } else if link {
                (TacticsPhase::PromptOpening, 1)
            } else {
                (TacticsPhase::Waiting, 0)
            };

            // Seed joypad with currently held buttons so the opening UP/DOWN press
            // does not immediately fire a cursor step on the first Tactics tick.
            let mut joypad = Joypad::new(b.setup.players[s].joypad_phase);
            joypad.update(b.inputs[s].held);

            TacticsSideState {
                phase,
                mask: side_mask,
                window_height,
                targets,
                target_cursor,
                snapshot_target: current_target,
                pending_target: current_target,
                distance,
                snapshot_distance: distance,
                joypad,
                cursor_tick: 0,
                anim_tick: 0,
                target_shader: Shown(0),
                waiting_tick: Shown(0),
                portrait_tick: Shown(0),
                elapsed_ticks: 0,
                chatbox: None,
            }
        });
        Self { sides }
    }

    /// Whether both sides have finished and are ready to sync and return to combat.
    pub fn both_waiting(&self) -> bool {
        self.sides[0].phase == TacticsPhase::Waiting && self.sides[1].phase == TacticsPhase::Waiting
    }
}

/// Run one tick of `fight::TACTICS` (`BR4J 0x0801FC8C`).
pub fn tick_tactics(b: &mut Battle) {
    let Some(mut state) = b.tactics.take() else {
        return;
    };

    for s in 0..2usize {
        let side = s as u8;
        let held = b.inputs[s].held;
        let st = &mut state.sides[s];
        st.joypad.update(held);
        let pressed = st.joypad.pressed;
        // BR4J 0x080200C4 / 0x08020330 read `eJoypad.repeat` ([r7+4]) alone for D-pad navigation;
        // `Joypad::repeat` fires on hold frame 1 then every 5 frames from frame 16, so ORing with
        // `pressed` would fire twice on every normal multi-frame tap.
        let repeat = st.joypad.repeat;
        st.cursor_tick = (st.cursor_tick + 1) % 18;
        st.anim_tick = (st.anim_tick + 1) % 20;

        // Honor `RoundSetup::custom_screen_limit` deterministically so neither player
        // can stall a timed Link Battle indefinitely on `OpponentPrompt` or any sub-menu.
        let interactive = matches!(
            st.phase,
            TacticsPhase::OpponentPrompt { .. }
                | TacticsPhase::Target
                | TacticsPhase::Distance
                | TacticsPhase::ChipInfo { .. }
                | TacticsPhase::RunMessage { .. }
        );
        if interactive {
            st.elapsed_ticks = st.elapsed_ticks.saturating_add(1);
            if b.setup.custom_screen_limit.is_some_and(|limit| st.elapsed_ticks >= limit) {
                st.chatbox = None;
                st.portrait_tick.0 = 0;
                match st.phase {
                    TacticsPhase::OpponentPrompt { .. } => {
                        st.window_height = PROMPT_ANIM_TICKS;
                        st.phase = TacticsPhase::PromptClosing { to_target: false };
                    }
                    TacticsPhase::Target | TacticsPhase::ChipInfo { return_to_target: true, .. } | TacticsPhase::RunMessage { return_to_target: true } => {
                        st.phase = TacticsPhase::Closing { from_target: true, next: CloseNext::Wait };
                    }
                    TacticsPhase::Distance | TacticsPhase::ChipInfo { return_to_target: false, .. } | TacticsPhase::RunMessage { return_to_target: false } => {
                        st.phase = TacticsPhase::Closing { from_target: false, next: CloseNext::Wait };
                    }
                    TacticsPhase::PromptOpening
                    | TacticsPhase::PromptClosing { .. }
                    | TacticsPhase::Opening { .. }
                    | TacticsPhase::Closing { .. }
                    | TacticsPhase::Waiting => {}
                }
                continue;
            }
        }

        match st.phase {
            TacticsPhase::PromptOpening => {
                if st.window_height >= PROMPT_ANIM_TICKS {
                    st.window_height = 0;
                    st.phase = TacticsPhase::OpponentPrompt { choice: 0 };
                } else {
                    st.window_height += 1;
                }
            }
            TacticsPhase::OpponentPrompt { mut choice } => {
                if repeat & (keys::LEFT | keys::RIGHT) != 0 {
                    choice ^= 1;
                    st.phase = TacticsPhase::OpponentPrompt { choice };
                    b.sound_for(side, SoundRole::CustomCursor);
                } else if pressed & keys::A != 0 {
                    if choice == 0 {
                        // Yes -> collapse prompt chatbox, then open chained Target -> Distance (`mask = 3`).
                        st.mask = 3;
                        st.window_height = PROMPT_ANIM_TICKS;
                        st.phase = TacticsPhase::PromptClosing { to_target: true };
                        b.sound_for(side, SoundRole::CustomOk);
                    } else {
                        st.window_height = PROMPT_ANIM_TICKS;
                        st.phase = TacticsPhase::PromptClosing { to_target: false };
                        b.sound_for(side, SoundRole::CustomOk);
                    }
                } else if pressed & keys::B != 0 {
                    st.window_height = PROMPT_ANIM_TICKS;
                    st.phase = TacticsPhase::PromptClosing { to_target: false };
                    b.sound_for(side, SoundRole::CustomBack);
                }
            }
            TacticsPhase::PromptClosing { to_target } => {
                if st.window_height <= 1 {
                    if to_target {
                        st.window_height = WINDOW_STEP;
                        st.phase = TacticsPhase::Opening { to_target: true };
                        b.sound_for(side, SoundRole::CustomOpen);
                    } else {
                        st.window_height = 0;
                        st.phase = TacticsPhase::Waiting;
                    }
                } else {
                    st.window_height -= 1;
                }
            }
            TacticsPhase::Opening { to_target } => {
                if st.window_height >= WINDOW_MAX_HEIGHT {
                    st.window_height = WINDOW_MAX_HEIGHT;
                    st.phase = if to_target { TacticsPhase::Target } else { TacticsPhase::Distance };
                } else {
                    st.window_height = (st.window_height + WINDOW_STEP).min(WINDOW_MAX_HEIGHT);
                }
            }
            TacticsPhase::Target => {
                let len = st.targets.len();
                if len > 0 && repeat & keys::UP != 0 {
                    let cur = st.target_cursor as usize;
                    st.target_cursor = if cur == 0 { (len - 1) as u8 } else { (cur - 1) as u8 };
                    st.anim_tick = 0;
                    st.target_shader.0 = 0;
                    b.sound_for(side, SoundRole::CustomCursor);
                } else if len > 0 && repeat & keys::DOWN != 0 {
                    st.target_cursor = ((st.target_cursor as usize + 1) % len) as u8;
                    st.anim_tick = 0;
                    st.target_shader.0 = 0;
                    b.sound_for(side, SoundRole::CustomCursor);
                } else if len > TARGETS_PER_PAGE && repeat & (keys::LEFT | keys::RIGHT) != 0 {
                    let pages = len.div_ceil(TARGETS_PER_PAGE);
                    let cur_page = (st.target_cursor as usize) / TARGETS_PER_PAGE;
                    let next_page = if repeat & keys::LEFT != 0 {
                        (cur_page + pages - 1) % pages
                    } else {
                        (cur_page + 1) % pages
                    };
                    st.target_cursor = (next_page * TARGETS_PER_PAGE) as u8;
                    st.anim_tick = 0;
                    st.target_shader.0 = 0;
                    b.sound_for(side, SoundRole::CustomCursor);
                } else if pressed & keys::A != 0 {
                    st.pending_target = st.targets.get(st.target_cursor as usize).copied();
                    b.sound_for(side, SoundRole::CustomOk);
                    let next = if st.mask & 1 != 0 { CloseNext::OpenDistance } else { CloseNext::Wait };
                    st.phase = TacticsPhase::Closing { from_target: true, next };
                } else if pressed & keys::B != 0 {
                    if st.mask & 1 != 0 {
                        // BR4J 0x080201C2: cannot B-cancel out of chained Target->Distance.
                        b.sound_for(side, SoundRole::Refused);
                    } else {
                        st.pending_target = st.snapshot_target;
                        b.sound_for(side, SoundRole::CustomBack);
                        st.phase = TacticsPhase::Closing { from_target: true, next: CloseNext::Wait };
                    }
                } else if pressed & keys::R != 0 {
                    if let Some(slot) = first_visible_chip_slot(b, side) {
                        st.phase = TacticsPhase::ChipInfo { slot, return_to_target: true };
                        st.anim_tick = 0;
                        b.sound_for(side, SoundRole::CustomDescription);
                    } else {
                        b.sound_for(side, SoundRole::Refused);
                    }
                } else if pressed & keys::L != 0 && !b.setup.host_keys.run {
                    st.chatbox = Some(run_message_chatbox(b, side));
                    st.phase = TacticsPhase::RunMessage { return_to_target: true };
                }
                if st.phase == TacticsPhase::Target {
                    // 08020EE4 seeds white on entry and cursor movement.
                    // 08020EC4 subtracts before drawing, wrapping 1 back to 31.
                    st.target_shader.0 = match st.target_shader.0 {
                        0 => 0x7FFF - 0x0421,
                        0x0421 => 0x7FFF,
                        c => c - 0x0421,
                    };
                } else {
                    // 08020EA2 restores the sprite before dispatch. A
                    // sub-menu return re-enters target setup (08021464).
                    st.target_shader.0 = 0;
                }
            }
            TacticsPhase::Distance => {
                if repeat & keys::LEFT != 0 {
                    // BR4J 0x08021230: LEFT increments distance 1->2->3->4->5->1 (cursor moves left).
                    st.distance = if st.distance >= MAX_DISTANCE { MIN_DISTANCE } else { st.distance + 1 };
                    b.sound_for(side, SoundRole::CustomCursor);
                } else if repeat & keys::RIGHT != 0 {
                    // BR4J 0x08021246: RIGHT decrements distance 5->4->3->2->1->5 (cursor moves right).
                    st.distance = if st.distance <= MIN_DISTANCE { MAX_DISTANCE } else { st.distance - 1 };
                    b.sound_for(side, SoundRole::CustomCursor);
                } else if pressed & keys::A != 0 {
                    b.sound_for(side, SoundRole::CustomOk);
                    st.phase = TacticsPhase::Closing { from_target: false, next: CloseNext::Wait };
                } else if pressed & keys::B != 0 {
                    b.sound_for(side, SoundRole::CustomBack);
                    if st.mask & 2 != 0 {
                        // Chained from Target: return to Target selection.
                        st.phase = TacticsPhase::Closing { from_target: false, next: CloseNext::ReopenTarget };
                    } else {
                        st.distance = st.snapshot_distance;
                        st.phase = TacticsPhase::Closing { from_target: false, next: CloseNext::Wait };
                    }
                } else if pressed & keys::R != 0 {
                    if let Some(slot) = first_visible_chip_slot(b, side) {
                        st.phase = TacticsPhase::ChipInfo { slot, return_to_target: false };
                        st.anim_tick = 0;
                        b.sound_for(side, SoundRole::CustomDescription);
                    } else {
                        b.sound_for(side, SoundRole::Refused);
                    }
                } else if pressed & keys::L != 0 && !b.setup.host_keys.run {
                    st.chatbox = Some(run_message_chatbox(b, side));
                    st.phase = TacticsPhase::RunMessage { return_to_target: false };
                }
            }
            TacticsPhase::ChipInfo { slot, return_to_target } => {
                if pressed & (keys::B | keys::R) != 0 {
                    b.sound_for(side, SoundRole::CustomBack);
                    st.phase = if return_to_target { TacticsPhase::Target } else { TacticsPhase::Distance };
                } else if repeat & keys::LEFT != 0 {
                    if let Some(next) = step_visible_chip_slot(b, side, slot, -1) {
                        st.phase = TacticsPhase::ChipInfo { slot: next, return_to_target };
                        b.sound_for(side, SoundRole::CustomCursor);
                    }
                } else if repeat & keys::RIGHT != 0 {
                    if let Some(next) = step_visible_chip_slot(b, side, slot, 1) {
                        st.phase = TacticsPhase::ChipInfo { slot: next, return_to_target };
                        b.sound_for(side, SoundRole::CustomCursor);
                    }
                }
            }
            TacticsPhase::RunMessage { return_to_target } => {
                if let Some(cb) = st.chatbox.as_mut() {
                    cb.update(st.joypad.held, pressed);
                    if !cb.is_open() {
                        st.chatbox = None;
                        st.phase = if return_to_target { TacticsPhase::Target } else { TacticsPhase::Distance };
                    }
                } else {
                    st.phase = if return_to_target { TacticsPhase::Target } else { TacticsPhase::Distance };
                }
            }
            TacticsPhase::Closing { next, .. } => {
                if st.window_height <= WINDOW_STEP {
                    st.window_height = 0;
                    match next {
                        CloseNext::Wait => st.phase = TacticsPhase::Waiting,
                        CloseNext::OpenDistance => {
                            st.window_height = WINDOW_STEP;
                            st.phase = TacticsPhase::Opening { to_target: false };
                            b.sound_for(side, SoundRole::CustomOpen);
                        }
                        CloseNext::ReopenTarget => {
                            st.window_height = WINDOW_STEP;
                            st.phase = TacticsPhase::Opening { to_target: true };
                            b.sound_for(side, SoundRole::CustomOpen);
                        }
                    }
                } else {
                    st.window_height -= WINDOW_STEP;
                }
            }
            TacticsPhase::Waiting => st.waiting_tick.0 = (st.waiting_tick.0 + 1) & 0x3F,
        }

        // BR4J 0x0801FE30 calls 0x08020B08 after the active sub-state handler to step the
        // Tactics portrait sprite once per frame while visible (first visible tick = 1).
        if matches!(
            st.phase,
            TacticsPhase::OpponentPrompt { .. }
                | TacticsPhase::Target
                | TacticsPhase::Distance
                | TacticsPhase::RunMessage { .. }
        ) {
            st.portrait_tick.0 = st.portrait_tick.0.wrapping_add(1);
        } else {
            st.portrait_tick.0 = 0;
        }
    }

    if state.both_waiting() {
        for s in 0..2usize {
            let side = s as u8;
            let distance = state.sides[s].distance.clamp(MIN_DISTANCE, MAX_DISTANCE);
            let target = state.sides[s].pending_target.filter(|&r| is_valid_target(b, side, r));
            b.real_op_tactics[s] = RealOpTactics { distance, target };
        }
    } else {
        b.tactics = Some(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battle::Battle;
    use crate::content::testing;
    use crate::input::keys;

    #[test]
    fn portrait_tick_advances_while_visible_and_resets_across_transitions() {
        let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::stats(100));
        setup.settings.effects |= effects::SET;
        let mut b = Battle::new(setup, testing::content());
        b.tactics = Some(TacticsScreenState::open(&b, 0b0011));
        assert_eq!(b.tactics.as_ref().unwrap().sides[0].portrait_tick.0, 0);
        assert_eq!(b.tactics.as_ref().unwrap().sides[1].portrait_tick.0, 0);

        let step = |b: &mut Battle, l: u16, r: u16| {
            b.inputs[0].held = l;
            b.inputs[1].held = r;
            tick_tactics(b);
        };

        // Side 0 opens over 8 ticks (window_height 2..=16, then enters Target).
        // Side 1 expands the OpponentPrompt chatbox over 6 ticks (box steps 0, 0, 1, 1, 2, 2),
        // then enters OpponentPrompt (box step 3, portrait_tick starts at 1 on tick 6).
        let expected_steps = [0u8, 0, 1, 1, 2, 2];
        assert_eq!(b.tactics.as_ref().unwrap().sides[1].prompt_box_step(), Some(expected_steps[0]));
        for tick in 1..=7 {
            step(&mut b, 0, 0);
            let t = b.tactics.as_ref().unwrap();
            assert!(matches!(t.sides[0].phase, TacticsPhase::Opening { to_target: true }));
            assert_eq!(t.sides[0].portrait_tick.0, 0);
            if tick < PROMPT_ANIM_TICKS {
                assert_eq!(t.sides[1].phase, TacticsPhase::PromptOpening);
                assert_eq!(t.sides[1].prompt_box_step(), Some(expected_steps[tick as usize]));
                assert_eq!(t.sides[1].portrait_tick.0, 0);
            } else {
                assert!(matches!(t.sides[1].phase, TacticsPhase::OpponentPrompt { choice: 0 }));
                assert_eq!(t.sides[1].prompt_box_step(), Some(3));
                assert_eq!(t.sides[1].portrait_tick.0, u32::from(tick - PROMPT_ANIM_TICKS + 1));
            }
        }
        // Tick 8 transitions side 0 from Opening -> Target; portrait_tick becomes 1 on the first Target tick.
        step(&mut b, 0, 0);
        assert_eq!(b.tactics.as_ref().unwrap().sides[0].phase, TacticsPhase::Target);
        assert_eq!(b.tactics.as_ref().unwrap().sides[0].portrait_tick.0, 1);

        // Advances while in Target.
        step(&mut b, 0, 0);
        assert_eq!(b.tactics.as_ref().unwrap().sides[0].portrait_tick.0, 2);

        // Continues advancing during RunMessage (L) while the header remains visible.
        step(&mut b, keys::L, 0);
        assert!(matches!(b.tactics.as_ref().unwrap().sides[0].phase, TacticsPhase::RunMessage { return_to_target: true }));
        assert_eq!(b.tactics.as_ref().unwrap().sides[0].portrait_tick.0, 3);
        // Return to Target and confirm (A) -> Closing resets portrait_tick to 0.
        b.tactics.as_mut().unwrap().sides[0].chatbox = None;
        step(&mut b, 0, 0);
        assert_eq!(b.tactics.as_ref().unwrap().sides[0].phase, TacticsPhase::Target);
        assert_eq!(b.tactics.as_ref().unwrap().sides[0].portrait_tick.0, 4);

        // Confirming Target enters Closing (portrait hidden -> 0), then Opening Distance (0), then Distance (1).
        step(&mut b, keys::A, 0);
        assert!(matches!(b.tactics.as_ref().unwrap().sides[0].phase, TacticsPhase::Closing { .. }));
        assert_eq!(b.tactics.as_ref().unwrap().sides[0].portrait_tick.0, 0);
        for _ in 0..30 {
            step(&mut b, 0, 0);
            let s0 = &b.tactics.as_ref().unwrap().sides[0];
            if s0.phase == TacticsPhase::Distance {
                assert_eq!(s0.portrait_tick.0, 1);
                return;
            }
            assert_eq!(s0.portrait_tick.0, 0);
        }
        panic!("side 0 never reached Distance phase");
    }
}
