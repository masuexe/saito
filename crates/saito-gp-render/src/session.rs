//! 60Hz real-time playable Battle Chip GP session driving `saito-gp-battle::Battle`
//! and producing `RenderScene` snapshots + M4A audio cues.

use crate::assets::{BannerKind, GpAssets, RomVfxTables};
use crate::render::{
    card_hp_ticks, BannerOverlay, BgFade, BgFadeTone, CardFx, CutInOverlay, DamagePopup,
    DeckSelectionView, DefenseVisual, FighterView, HpTone, PipState, PopupKind, Portrait,
    RenderScene, RomDefenseSlot, RomDefenseState, RomVfxEffect, SpeedlineBg, StageVfx,
    StageVfxKind, SummonKind,
};
use exegp_compat::battle::effects;
use exegp_compat::{Catalog, Deck, Region};
use saito_gp_battle::{
    Action, Battle, DecisionReason, Error, Event, Impact, NaviOutcome, Side, SlotOutcome, Socket,
    Stop,
};

mod dialogue;
mod route;
mod slot_in;
use slot_in::SlotIn;

pub const BGM_NAVI_BATTLE: u16 = 12;
pub const BGM_RIVAL_BATTLE: u16 = 13;
pub const BGM_FINAL_BATTLE: u16 = 14;
pub const BGM_VICTORY: u16 = 15;

pub const SFX_GUARD: u16 = 106;
pub const SFX_DAMAGE: u16 = 107;
pub const SFX_SLOT_MISS: u16 = 108;
pub const SFX_SLOT_CUTIN: u16 = 110;
pub const SFX_SLOT_IN: u16 = 114;
pub const SFX_DECK_TICK: u16 = 114;
pub const SFX_RECOVER: u16 = 115;
pub const SFX_HIT: u16 = 118;
/// M4A SFX `118` (`A89J 0x0800F8E4`/`0x0800F8F0`, `A89E 0x0800FB32`/`0x0800FB3E`):
/// 24-tick card HP bar drain/refill tick emitted once per segment every 3 frames.
pub const SFX_HP_TICK: u16 = 118;
pub const SFX_BUSTER: u16 = 122;
pub const SFX_IMPACT_ALT: u16 = 123;
pub const SFX_CANNON: u16 = 128;
pub const SFX_SWORD_SLASH: u16 = 129;
pub const SFX_IMPACT_ELEM: u16 = 130;
pub const SFX_ELEC: u16 = 131;
pub const SFX_THROW: u16 = 131;
pub const SFX_BARRIER: u16 = 132;
pub const SFX_SWORD: u16 = 135;
pub const SFX_WIND: u16 = 138;
pub const SFX_AQUA: u16 = 141;
pub const SFX_THROW_ALT: u16 = 146;
pub const SFX_FLAME: u16 = 149;
pub const SFX_DASH: u16 = 150;
pub const SFX_WARP: u16 = 152;
pub const SFX_IMPACT: u16 = 155;
pub const SFX_HEAVY_HIT: u16 = 159;
pub const SFX_HEAL_BUFF: u16 = 160;
pub const SFX_DECK_CONFIRM: u16 = 163;
pub const SFX_SHOT: u16 = 164;
pub const SFX_BUSTER_CHARGE: u16 = 166;
/// M4A SFX `167` (`A89J 0x0800F96E`, `A89E 0x0800FBBC`):
/// CRT TV static noise emitted when a 0-HP card switches to static (`card_id = 0xC7`).
pub const SFX_CARD_STATIC: u16 = 167;
pub const SFX_KO: u16 = 169;

/// Dialogue text language inside the 240x160 GBA message box.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Lang {
    /// Simplified Chinese (Saito default).
    ZhHans,
    /// Native ROM language (Japanese for A89J, English for A89E).
    Native,
}

/// Optional M4A audio cues emitted by [`GpSession::tick`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AudioCue {
    Bgm(u16),
    Sfx(u16),
    Stop,
}

const OPENING_BANNER_TICKS: u32 = 66;
const DECK_SELECT_TICKS: u32 = 82;
const DECK_READY_TICK: u32 = 44;
const DECK_CLOSE_TICK: u32 = DECK_SELECT_TICKS - 9;
// The deck closes into state 0 for one frame before state 5 starts.
const TURN_BANNER_START: u32 = DECK_SELECT_TICKS + 1;
const TURN_BANNER_TICKS: u32 = 66;
const TURN_PAGE_START: u32 = TURN_BANNER_START + TURN_BANNER_TICKS;
// One-line automatic pages, including the transition back to the dispatcher.
// The page clock pauses on the final prompt frame for extra lines or manual input.
const CALLOUT_TICKS: u32 = 35;
const FIRST_SELECTION: u32 = OPENING_BANNER_TICKS + CALLOUT_TICKS;
const FIRST_TURN_PAGE: u32 = FIRST_SELECTION + TURN_PAGE_START;
// A89J's first turn page starts at phase 28 on the 32-frame prompt clock.
pub(crate) const PROMPT_OFFSET: u64 = (28 + 32 - FIRST_TURN_PAGE % 32) as u64;
// State 12 first text frame, followed by a ten-frame prompt and seven
// transition frames. Further lines extend the prompt deadline in hold_page.
const SAME_CARD: u32 = 5;
const OPEN_CARD: u32 = 11;
const SWAP_CARD: u32 = 14;
const SWAP_SIDE: u32 = 21;
const CARD_CLOSE_TICKS: u32 = 7;
const CARD_TAIL: u32 = 1 + dialogue::AUTO_PROMPT_TICKS as u32 + CARD_CLOSE_TICKS;
// A89J, relative to the end of the launch card. The normal sword warp would be
// tick 1. On holes the failure cue follows one tick later, then the mark at +4.
const HOLE_SFX_TICK: u32 = 2;
const HOLE_MARK_START: u32 = HOLE_SFX_TICK + 2;
const HOLE_MARK_END: u32 = HOLE_MARK_START + 30;
const HOLE_REPLY_START: u32 = HOLE_MARK_END + 1;
const SELECTION_STEP_TICKS: u32 = TURN_PAGE_START + CALLOUT_TICKS;
const OPENING_TICKS: u32 = FIRST_SELECTION + SELECTION_STEP_TICKS;
const STEP_TICKS: u32 = 90;
const QUICK_STEP_TICKS: u32 = 64;
const DIALOG_SLIDE_TICKS: u32 = 8;
const CARD_SETTLE_TICKS: u32 = 6;
const BANNER_OUTRO_TICKS: u32 = 76;
const GUARD_FLY_TICKS: u32 = 36;
// A89J Barrier: impact 58 at frame 2984, badge at 3020, cursor at 3090.
// Obj12 (0x0801D9B8) closes for 14 frames, then holds pose 22 while
// flashing the Navi for eight frames and playing the recovery sound once.
const GUARD_MARK_START: u32 = 4;
const GUARD_BADGE_START: u32 = GUARD_MARK_START + 36;
const GUARD_CURSOR_START: u32 = GUARD_MARK_START + 106;
const GUARD_LOCK: u32 = GUARD_CURSOR_START + 14;
const GUARD_CURSOR_END: u32 = GUARD_LOCK + 33;
const SFX_GUARD_LOCK: u16 = 126;
const AURA_LOOP_TICKS: u32 = 9;
const AURA_DISMISS_TICKS: u32 = 19;
const CANNON_IMPACT_TICKS: u32 = 14;
const MULTI_HIT_STRIDE: u32 = 7;
const SHAKE_TICKS: u32 = 10;
// A89J lethal Cannon, in frames from the last hit. The damage digits precede
// the looping deletion effect by one frame. Removal follows sound 127 by two.
const KO_DIGITS: u32 = 23;
const KO_BURST: u32 = 24;
const KO_BURST_END: u32 = 60;
const KO_VANISH: u32 = 65;
const KO_LOGOUT_START: u32 = SAME_CARD + CARD_TAIL;
const KO_LOGOUT_TICKS: u32 = 119;
const KO_RESULT_START: u32 = KO_LOGOUT_START + KO_LOGOUT_TICKS;
const SFX_VANISH: u16 = 127;

// Authentic GBA post-hit card-by-card damage & 24-tick Chip HP bar drain timings (`00:20..00:25`, `00:48..00:53`).
// After the card changes sides, one HP segment disappears every three
// frames. The first line replaces the next segment update (A89J/A89E).
const NAVI_DRAIN_START: u32 = SWAP_SIDE;
const HP_SEGMENT_TICKS: u32 = 3;
const DECK_SPLASH_BEAT_TICKS: u32 = 56;
const CHIP_DRAIN_START: u32 = 6;
const CHIP_DMG_TAIL: u32 = 54;
const CHIP_DEL_BEAT_TICKS: u32 = 54;
const GUARD_BROKEN_BEAT_TICKS: u32 = 82;
const GUARD_STATIC_TICK: u32 = 35;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ReportBeat {
    Reply(dialogue::Reply),
    /// Defender Navi card flashes red while its 24-tick HP bar drains `before_hp -> after_hp`.
    NaviDamage {
        side: Side,
        navi_id: u8,
        max_hp: u16,
        before_hp: u16,
        after_hp: u16,
    },
    /// Attacker's chip announces splash onto the Program Deck before per-chip cards begin.
    DeckSplashIntro {
        attacker: Side,
        slot: usize,
        chip_id: u8,
    },
    /// One damaged chip: card swaps in, alternates crimson red flash while the 24-tick green
    /// Chip HP bar drains `before_hp -> after_hp`, then displays the exact chip damage readout.
    ChipDamage {
        side: Side,
        slot: usize,
        chip_id: u8,
        max_hp: u16,
        before_hp: u16,
        after_hp: u16,
    },
    /// Chip HP hit 0 (or instant delete): CRT TV static card + Program Deck deletion readout.
    ChipDeleted {
        side: Side,
        slot: usize,
        chip_id: u8,
    },
    /// Active defense chip in the Guard Box shattered / was removed (`Guardian`, `Barrier`, etc.).
    GuardBroken {
        side: Side,
        chip_id: u8,
        expired: bool,
    },
}

impl ReportBeat {
    fn text_start(self, local: u32) -> u32 {
        match self {
            ReportBeat::NaviDamage { before_hp, after_hp, max_hp, .. } => {
                let lost = card_hp_ticks(before_hp, max_hp)
                    .saturating_sub(card_hp_ticks(after_hp, max_hp));
                NAVI_DRAIN_START + lost * HP_SEGMENT_TICKS
            }
            ReportBeat::Reply(dialogue::Reply::NoDamage(..)) => SAME_CARD,
            ReportBeat::Reply(dialogue::Reply::Guarded(..) | dialogue::Reply::Evaded(..)) => SWAP_SIDE,
            ReportBeat::Reply(dialogue::Reply::Recovered {
                before_hp,
                after_hp,
                max_hp,
                ..
            }) => {
                let gained = card_hp_ticks(after_hp, max_hp)
                    .saturating_sub(card_hp_ticks(before_hp, max_hp));
                SWAP_CARD + gained * HP_SEGMENT_TICKS
            }
            ReportBeat::Reply(_) => SWAP_CARD,
            ReportBeat::DeckSplashIntro { .. } => 4,
            ReportBeat::ChipDamage { before_hp, after_hp, max_hp, .. } => {
                let lost = card_hp_ticks(before_hp, max_hp)
                    .saturating_sub(card_hp_ticks(after_hp, max_hp));
                CHIP_DRAIN_START + lost * HP_SEGMENT_TICKS
            }
            ReportBeat::ChipDeleted { .. } => 4,
            ReportBeat::GuardBroken { .. } => {
                if local < GUARD_STATIC_TICK {
                    2
                } else {
                    GUARD_STATIC_TICK + 2
                }
            }
        }
    }

    fn duration(self) -> u32 {
        match self {
            Self::Reply(_) | Self::NaviDamage { .. } => self.text_start(0) + CARD_TAIL,
            Self::DeckSplashIntro { .. } => DECK_SPLASH_BEAT_TICKS,
            Self::ChipDamage { .. } => self.text_start(0) + CHIP_DMG_TAIL,
            Self::ChipDeleted { .. } => CHIP_DEL_BEAT_TICKS,
            Self::GuardBroken { .. } => GUARD_BROKEN_BEAT_TICKS,
        }
    }
}

fn other_side(side: Side) -> Side {
    if side == Side::Left {
        Side::Right
    } else {
        Side::Left
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum RunPhase {
    Opening,
    PlayingStep,
    Finished(Stop),
}

/// A deterministic Slot-In or route change recorded at a logical event step boundary.
///
/// Recording inputs by logical `step` (instead of animation frame ticks) ensures saved GP
/// replays remain 100% deterministic even as battle animations evolve.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReplayInput {
    pub step: u32,
    pub side: Side,
    /// None records a confirmed Action Plan redraw on this selection step.
    pub socket: Option<Socket>,
}

/// Fast headless summary of a deterministic GP replay (total logical steps, turn boundaries, outcome).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReplaySummary {
    pub total_steps: u32,
    /// Step index at which each turn begins (index 0 = Turn 1).
    pub turn_starts: Vec<u32>,
    pub final_turn: u32,
    pub stop: Option<Stop>,
}

/// Real-time 60Hz playable & deterministic Battle Chip GP battle runner.
#[derive(Clone)]
pub struct GpSession {
    catalog: Catalog,
    region: Region,
    decks: [Deck; 2],
    seed: u16,
    stage: u8,
    battle: Battle,
    bg_id: u8,
    pvp: bool,
    lang: Lang,
    tick: u64,
    phase: RunPhase,
    phase_tick: u32,
    auto_confirm: bool,
    route: route::RouteInput,
    dismiss_page: bool,
    readout: dialogue::Readout,
    /// Card dialogue runs ahead of the combat animation, including its sound cues.
    actor_page: Option<dialogue::Page>,
    last_card: Option<(Side, u8)>,
    card_tick: u32,
    announcement_ticks: u32,
    current_event: Option<Event>,
    /// Count of logical `advance_next_step` events executed so far.
    step_index: u32,
    /// Logical inputs actually executed during live play (sorted by `step`).
    recorded_inputs: Vec<ReplayInput>,
    /// Optional deterministic replay input script (`Some` = replay playback mode).
    replay_script: Option<Vec<ReplayInput>>,
    replay_cursor: usize,
    /// Queued real-time manual Slot-In press requests per side (`Left`, `Right`).
    queued_press: [Option<Socket>; 2],
    /// Confirmed Slot-In entries whose `SlotAttack` has not yet begun (keeps row 19 lit across paired Slot-Ins).
    pending_slot_attack: [Option<Socket>; 2],
    entry_started: [Option<u64>; 2],
    entry_leaving: [Option<(Socket, u64)>; 2],
    /// Authentic GBA Slot-In speedline BG2 takeover (`A89J` `0x0801CC88` / `0x0801CD3C`):
    /// `Left` Slot-In -> `Blue` (`0x3D`), `Right` Slot-In -> `Orange` (`0x3E`); persists for the
    /// remainder of the turn and resets to normal stage BG on `Restore`/`Selection` (`0x0803420E`).
    slot_in_speedlines: Option<SpeedlineBg>,
    /// Background before the incoming Slot-In changes the speedlines.
    prev_speedlines: Option<SpeedlineBg>,
    /// Turn-end BG2 black-fade transition (`A89J 0x0803420E -> 0x0800E9A0 -> 0x0800BC90(bg, 0x00)`):
    /// holds `(outgoing_speedlines, elapsed)` across `Action::Restore` into `Action::Selection`.
    bg_restore_fade: Option<(SpeedlineBg, u32)>,
    step_duration: u32,
    contact_tick: u32,
    /// Frame at which post-hit card-by-card damage/drain/delete report beats begin.
    report_start_tick: u32,
    /// Ordered post-hit card beats (Navi damage -> deck splash -> per-chip HP drain -> delete -> guard break).
    report_beats: Vec<ReportBeat>,
    warp_sfx_fired: bool,
    launch_sfx_fired: bool,
    contact_sfx_fired: bool,
    /// Optional ROM battle VFX tables (`GpAssets::rom_vfx`) enabling exact per-step impact SFX & Navi anchors.
    rom_vfx: Option<std::sync::Arc<RomVfxTables>>,
    /// Next step index inside the current event's `RomVfxEffect::Impact` whose M4A SFX has not yet been emitted.
    rom_impact_sfx_cursor: usize,
    /// Number of staggered strikes already emitted for the current event (`0..=hit_count`).
    emitted_hits: u32,
    /// Active impact screen-shake countdown (`0` = steady) and peak pixel amplitude (`2` or `3`).
    shake_remaining: u32,
    shake_amp: i32,
    /// Smoothly rolling displayed Navi HP (`0..=999`) for authentic GBA tick-down/up.
    displayed_hp: [u16; 2],
    /// Smoothly rolling displayed Slot-In gauges (`0..=100`).
    displayed_gauges: [u8; 2],
    /// Consecutive frames the bottom dialogue box has been open (drives slide-up on open).
    dialog_open_ticks: u32,
    /// Active `GUARD` badge fly-in animation clock per side (`Some(0..GUARD_FLY_TICKS)`).
    guard_fly_ticks: [Option<u32>; 2],
    /// Last observed `active_defense` per side (to detect fresh defense deployment transitions).
    last_defense: [Option<u8>; 2],
    /// True right after `seek_to_step` so stills & scrubs render settled without mid-slide/typewriter.
    settled_seek: bool,
    bgm: Option<u16>,
    cues: Vec<AudioCue>,
}

impl GpSession {
    pub fn new(
        catalog: Catalog,
        decks: [Deck; 2],
        seed: u16,
        stage: u8,
        bg_id: u8,
        pvp: bool,
        lang: Lang,
    ) -> Result<Self, Error> {
        Self::build(catalog, decks, seed, stage, bg_id, pvp, lang, None)
    }

    /// Create a deterministic replay playback session from recorded event-level Slot-In inputs.
    #[allow(clippy::too_many_arguments)]
    pub fn replay(
        catalog: Catalog,
        decks: [Deck; 2],
        seed: u16,
        stage: u8,
        bg_id: u8,
        pvp: bool,
        lang: Lang,
        mut inputs: Vec<ReplayInput>,
    ) -> Result<Self, Error> {
        inputs.sort_by_key(|i| i.step);
        Self::build(catalog, decks, seed, stage, bg_id, pvp, lang, Some(inputs))
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        catalog: Catalog,
        decks: [Deck; 2],
        seed: u16,
        stage: u8,
        bg_id: u8,
        pvp: bool,
        lang: Lang,
        replay_script: Option<Vec<ReplayInput>>,
    ) -> Result<Self, Error> {
        let region = catalog.region();
        let battle = if pvp {
            Battle::preview_pvp(&catalog, decks, seed, stage)?
        } else {
            Battle::preview(&catalog, decks, seed, stage)?
        };
        let initial_hp = battle.state().health.navis;
        let initial_gauges = battle.state().gauges.unwrap_or([0, 0]);
        let initial_defense = battle.state().active_defense;
        Ok(Self {
            catalog,
            region,
            decks,
            seed,
            stage,
            battle,
            bg_id: bg_id % 57,
            pvp,
            lang,
            tick: 0,
            phase: RunPhase::Opening,
            phase_tick: 0,
            auto_confirm: true,
            route: route::RouteInput::default(),
            dismiss_page: false,
            readout: dialogue::Readout::default(),
            actor_page: None,
            last_card: None,
            card_tick: 0,
            announcement_ticks: 0,
            current_event: None,
            step_index: 0,
            recorded_inputs: Vec::new(),
            replay_script,
            replay_cursor: 0,
            queued_press: [None; 2],
            pending_slot_attack: [None; 2],
            entry_started: [None; 2],
            entry_leaving: [None; 2],
            slot_in_speedlines: None,
            prev_speedlines: None,
            bg_restore_fade: None,
            step_duration: OPENING_TICKS,
            contact_tick: 24,
            report_start_tick: OPENING_TICKS,
            report_beats: Vec::new(),
            warp_sfx_fired: false,
            launch_sfx_fired: false,
            contact_sfx_fired: false,
            rom_vfx: None,
            rom_impact_sfx_cursor: 0,
            emitted_hits: 0,
            shake_remaining: 0,
            shake_amp: 0,
            displayed_hp: initial_hp,
            displayed_gauges: initial_gauges,
            dialog_open_ticks: 0,
            guard_fly_ticks: [None; 2],
            last_defense: initial_defense,
            settled_seek: false,
            bgm: None,
            cues: Vec::new(),
        })
    }

    pub fn battle(&self) -> &Battle {
        &self.battle
    }

    pub fn decks(&self) -> [Deck; 2] {
        self.decks
    }

    /// Attach authentic ROM battle VFX tables (`GpAssets::rom_vfx.clone()`) so `tick()`
    /// emits exact per-step `gBattleImpactScripts` M4A SFX and per-Navi VFX spawn anchors.
    pub fn with_rom_vfx(mut self, tables: RomVfxTables) -> Self {
        self.rom_vfx = Some(std::sync::Arc::new(tables));
        self
    }

    pub fn set_rom_vfx(&mut self, tables: RomVfxTables) {
        self.rom_vfx = Some(std::sync::Arc::new(tables));
    }

    pub fn seed(&self) -> u16 {
        self.seed
    }

    pub fn stage(&self) -> u8 {
        self.stage
    }

    pub fn step_index(&self) -> u32 {
        self.step_index
    }

    /// Recorded event-level manual Slot-In inputs executed during this session.
    pub fn recorded_inputs(&self) -> &[ReplayInput] {
        &self.recorded_inputs
    }

    pub fn is_replay(&self) -> bool {
        self.replay_script.is_some()
    }

    /// Deterministically jump to logical event `target_step` (0 = Opening screen).
    /// Runs the underlying `Battle` headlessly from step 0 so seeking is exact and sub-millisecond.
    pub fn seek_to_step(&mut self, target_step: u32) -> Result<(), Error> {
        let battle = if self.pvp {
            Battle::preview_pvp(&self.catalog, self.decks, self.seed, self.stage)?
        } else {
            Battle::preview(&self.catalog, self.decks, self.seed, self.stage)?
        };
        self.battle = battle;
        self.tick = 0;
        self.phase = RunPhase::Opening;
        self.phase_tick = 0;
        self.dismiss_page = false;
        self.readout = dialogue::Readout::default();
        self.actor_page = None;
        self.last_card = None;
        self.card_tick = 0;
        self.announcement_ticks = 0;
        self.current_event = None;
        self.step_index = 0;
        self.replay_cursor = 0;
        self.route.reset();
        self.queued_press = [None; 2];
        self.entry_started = [None; 2];
        self.entry_leaving = [None; 2];
        self.pending_slot_attack = [None; 2];
        self.slot_in_speedlines = None;
        self.prev_speedlines = None;
        self.bg_restore_fade = None;
        self.step_duration = OPENING_TICKS;
        self.contact_tick = 24;
        self.report_start_tick = OPENING_TICKS;
        self.report_beats.clear();
        self.warp_sfx_fired = false;
        self.launch_sfx_fired = false;
        self.contact_sfx_fired = false;
        self.rom_impact_sfx_cursor = 0;
        self.emitted_hits = 0;
        self.shake_remaining = 0;
        self.shake_amp = 0;
        self.displayed_hp = self.battle.state().health.navis;
        self.displayed_gauges = self.battle.state().gauges.unwrap_or([0, 0]);
        self.dialog_open_ticks = 0;
        self.guard_fly_ticks = [None; 2];
        self.last_defense = self.battle.state().active_defense;
        self.settled_seek = false;
        self.bgm = None;
        self.cues.clear();

        if target_step == 0 {
            // Land mid-banner on Opening (`BATTLE START!` dead-center) for crisp stills.
            self.phase_tick = 26;
            self.settled_seek = true;
            return Ok(());
        }
        for _ in 0..target_step {
            if matches!(self.phase, RunPhase::Finished(_)) {
                break;
            }
            self.advance_next_step();
            // Clear transient SFX cues produced while fast-forwarding through earlier steps.
            self.cues.clear();
        }
        // The first tick after seeking must still start music.
        self.bgm = None;
        // Clear any turn-end BG2 restore fade triggered during fast-forward so seeks land settled.
        self.bg_restore_fade = None;
        // Keep the sought event visually settled just after contact so stills & scrubs read clearly.
        match self.phase {
            RunPhase::PlayingStep => {
                self.phase_tick = match self.current_event.map(|e| e.action) {
                    Some(Action::Selection) => 48,
                    Some(Action::SlotIn { .. }) => self.slot_in().unwrap().seek_tick(),
                    Some(action) if defense_deploy_side(action).is_some() => GUARD_CURSOR_END - 1,
                    _ => {
                        let hits = self.current_event.map_or(1, event_hit_count);
                        let last_strike =
                            self.contact_tick + hits.saturating_sub(1) * MULTI_HIT_STRIDE;
                        last_strike.min(self.step_duration.saturating_sub(1))
                    }
                };
                self.actor_page = None;
                self.card_tick = self.announcement_ticks + self.phase_tick;
                self.warp_sfx_fired = true;
                self.launch_sfx_fired = true;
                self.contact_sfx_fired = true;
                self.emitted_hits = self.current_event.map_or(1, event_hit_count);
                // Advance ROM impact SFX cursor past steps already elapsed at the sought tick
                // so resuming playback never replays stale SFX while preserving genuinely future cues.
                self.advance_rom_impact_sfx_cursor_silently();
                // Drop deferred report beats on settled seek so resuming playback never stalls
                // across invisible suppressed beats before advancing to the next event.
                if !self.report_beats.is_empty() {
                    self.report_beats.clear();
                    self.step_duration = self.report_start_tick.min(self.step_duration);
                }
                self.shake_remaining = 0;
                self.shake_amp = 0;
                self.dialog_open_ticks = if self.uses_dialog_box() {
                    DIALOG_SLIDE_TICKS
                } else {
                    0
                };
            }
            RunPhase::Finished(stop) => {
                self.phase_tick = outro_duration(stop);
                self.dialog_open_ticks = DIALOG_SLIDE_TICKS;
            }
            RunPhase::Opening => {}
        }
        self.settled_seek = true;
        self.displayed_hp = self.battle.state().health.navis;
        self.displayed_gauges = self.battle.state().gauges.unwrap_or([0, 0]);
        self.guard_fly_ticks = [None; 2];
        self.last_defense = self.battle.state().active_defense;
        self.pending_slot_attack = [None; 2];
        Ok(())
    }

    pub fn bg_id(&self) -> u8 {
        self.bg_id
    }

    pub fn set_bg_id(&mut self, bg_id: u8) {
        self.bg_id = bg_id % 57;
    }

    pub fn lang(&self) -> Lang {
        self.lang
    }

    pub fn set_lang(&mut self, lang: Lang) {
        self.lang = lang;
    }

    pub fn pvp(&self) -> bool {
        self.pvp
    }

    pub fn finished(&self) -> Option<Stop> {
        match self.phase {
            RunPhase::Finished(stop) => Some(stop),
            _ => None,
        }
    }

    /// True once the battle has finished AND its end-of-battle banner/result outro
    /// (`NETNAVI LOGOUT` -> `WIN`/`LOSE`, or `TIME UP` -> `judgment pages` -> `WIN`/`LOSE`)
    /// has finished playing.
    pub fn outro_done(&self) -> bool {
        match self.phase {
            RunPhase::Finished(stop) => self.phase_tick >= outro_duration(stop),
            _ => false,
        }
    }

    /// Queue a real-time Slot-In button press (`R` or `L`) for `side`.
    /// Rejects empty, destroyed, or already-registered sockets so an invalid
    /// press can never deadlock the player's input queue.
    pub fn press(&mut self, side: Side, slot: Socket) -> bool {
        if !self.can_queue_slot(side, slot) || self.replay_script.is_some() {
            return false;
        }
        if matches!(self.phase, RunPhase::Finished(_)) {
            return false;
        }
        if side == Side::Right && !self.pvp {
            return false;
        }
        self.queued_press[side as usize] = Some(slot);
        self.entry_started[side as usize] = Some(self.tick);
        true
    }

    /// Drain audio cues emitted since the last call.
    pub fn take_cues(&mut self) -> Vec<AudioCue> {
        std::mem::take(&mut self.cues)
    }

    /// Present a netplay snapshot. Catch-up can skip the frame that started
    /// the current track. Keep only this frame's effects and restore the music.
    pub fn present_from(&mut self, frame: &Self) {
        let previous = self.bgm;
        self.clone_from(frame);
        if let Some(track) = self.bgm
            && previous != self.bgm
            && !self.cues.contains(&AudioCue::Bgm(track))
        {
            self.cues.insert(0, AudioCue::Bgm(track));
        }
    }

    fn play_bgm(&mut self, track: u16) {
        self.bgm = Some(track);
        self.cues.push(AudioCue::Bgm(track));
    }

    /// Advance the battle simulation & visual timeline by one 60Hz GBA frame.
    pub fn tick(&mut self) {
        if self.bgm.is_none() {
            let opp = self.battle.decks()[1].slots()[0];
            let bgm = if matches!(opp, 206 | 207) {
                BGM_FINAL_BATTLE
            } else {
                BGM_NAVI_BATTLE
            };
            self.play_bgm(bgm);
        }

        self.tick += 1;
        if let Some((_, ref mut elapsed)) = self.bg_restore_fade {
            *elapsed += 1;
            if *elapsed >= slot_in::BG_FADE_FRAMES {
                self.bg_restore_fade = None;
            }
        }
        if self.shake_remaining > 0 {
            self.shake_remaining -= 1;
        }
        match self.phase {
            // Keep the HUD, idle sprites and audio clock running while the
            // current page waits, without repeating the page's sound cues.
            _ if self.hold_page() => {}
            _ if self.selection_tick().is_some_and(|t| t < TURN_BANNER_START) => {
                self.advance_deck();
            }
            RunPhase::Opening => {
                self.phase_tick += 1;
                if self.phase_tick == FIRST_SELECTION {
                    self.cues.push(AudioCue::Sfx(SFX_DECK_CONFIRM));
                }
                if self.phase_tick >= self.step_duration {
                    self.advance_next_step();
                }
            }
            RunPhase::PlayingStep if self.actor_page.is_some() => {
                self.actor_page = self.actor_page.and_then(dialogue::Page::next_card_frame);
            }
            RunPhase::PlayingStep if self.announcing() => {
                self.card_tick += 1;
            }
            RunPhase::PlayingStep => {
                self.card_tick += 1;
                self.phase_tick += 1;
                if let Some(ev) = self.current_event
                    && hole_blocked_actor(ev.action).is_some()
                {
                    // The field check fails before either attack or defense dispatch.
                    if self.phase_tick == HOLE_SFX_TICK {
                        self.cues.push(AudioCue::Sfx(SFX_SLOT_MISS));
                    }
                } else if let Some(ev) = self.current_event {
                    // Authentic ROM SFX during PROGRAM DECK route selection & Slot-In Cut-In.
                    match ev.action {
                        Action::SlotIn { .. } => {
                            let slot = self.slot_in().unwrap();
                            if self.phase_tick == 1 {
                                self.cues.push(AudioCue::Sfx(if slot.success { SFX_DECK_CONFIRM } else { SFX_SLOT_MISS }));
                            } else if slot.success && self.phase_tick == slot.cue_tick() {
                                self.cues.push(AudioCue::Sfx(SFX_SLOT_CUTIN));
                            }
                        }
                        _ => {}
                    }

                    // Warp/charge-start SFX at action onset (`SFX_WARP = 152` on Swords/Melee/Warping Navis,
                    // `SFX_BUSTER_CHARGE = 166` on MegaMan/HubStyle).
                    if !self.warp_sfx_fired && self.phase_tick >= 1 {
                        self.warp_sfx_fired = true;
                        let navis = self.battle.decks().map(|d| d.slots()[0]);
                        if let Some(sfx) = onset_sfx(&self.catalog, ev.action, navis) {
                            self.cues.push(AudioCue::Sfx(sfx));
                        }
                    }

                    // Per-step authentic M4A SFX from `gBattleImpactScripts` when `rom_vfx` tables are attached.
                    let navis = self.battle.decks().map(|d| d.slots()[0]);
                    let rom_impact_drives_sfx = self.emit_rom_impact_sfx(ev, navis);

                    if !self.launch_sfx_fired
                        && let Some(sfx) = launch_sfx(&self.catalog, ev.action, navis)
                        && self.phase_tick >= launch_sfx_tick(sfx, ev.action, navis, self.contact_tick)
                    {
                        self.launch_sfx_fired = true;
                        if !self.rom_impact_owns_launch_sfx(ev, navis) {
                            self.cues.push(AudioCue::Sfx(sfx));
                        }
                    }

                    if self.phase_tick == GUARD_LOCK && self.guard_cursor().is_some() {
                        self.cues.push(AudioCue::Sfx(SFX_GUARD_LOCK));
                    }

                    // Staggered multi-hit strikes (each strike fires its own hit SFX + screen shake!).
                    let hits = event_hit_count(ev);
                    let total_dmg = event_max_damage(ev);
                    let ko = ev.after.health.navis.contains(&0);
                    while self.emitted_hits < hits {
                        let strike_tick = self.contact_tick + self.emitted_hits * MULTI_HIT_STRIDE;
                        if self.phase_tick < strike_tick {
                            break;
                        }
                        let is_last = self.emitted_hits + 1 == hits;
                        self.emitted_hits += 1;
                        if !self.contact_sfx_fired {
                            self.contact_sfx_fired = true;
                            if let Some(deploy_side) = defense_deploy_side(ev.action) {
                                self.guard_fly_ticks[deploy_side as usize] = Some(0);
                            }
                        }
                        if total_dmg > 0 {
                            let per_hit = split_hit_damage(total_dmg, hits, self.emitted_hits - 1);
                            if !rom_impact_drives_sfx {
                                let sfx = if per_hit >= 100 || (hits > 1 && is_last) {
                                    SFX_HEAVY_HIT
                                } else {
                                    SFX_IMPACT
                                };
                                self.cues.push(AudioCue::Sfx(sfx));
                            }
                            self.shake_remaining = SHAKE_TICKS;
                            self.shake_amp = if ko || per_hit >= 100 { 3 } else { 2 };
                        } else if self.emitted_hits == 1
                            && !rom_impact_drives_sfx
                            && let Some(sfx) = action_sfx(ev.action, ko)
                        {
                            self.cues.push(AudioCue::Sfx(sfx));
                        }
                    }

                    if ko && self.phase_tick == self.contact_tick + (hits - 1) * MULTI_HIT_STRIDE + KO_VANISH - 2 {
                        self.cues.push(AudioCue::Sfx(SFX_VANISH));
                    }

                    // Authentic GBA M4A SFX for post-hit 24-tick HP drain (`118` every 3 frames,
                    // A89J `0x0800F8E4`) and 0-HP CRT static card transition (`167`, `0x0800F96E`).
                    if let Some((beat, local)) = self.active_report_beat() {
                        match beat {
                            ReportBeat::NaviDamage { after_hp, .. } => {
                                if after_hp == 0 && local + 4 == beat.duration() {
                                    self.cues.push(AudioCue::Sfx(SFX_CARD_STATIC));
                                }
                                let text_start = beat.text_start(local);
                                if local >= NAVI_DRAIN_START
                                    && local < text_start
                                    && (local - NAVI_DRAIN_START).is_multiple_of(HP_SEGMENT_TICKS)
                                {
                                    self.cues.push(AudioCue::Sfx(SFX_HP_TICK));
                                }
                            }
                            ReportBeat::ChipDamage { .. } => {
                                let text_start = beat.text_start(local);
                                if local >= CHIP_DRAIN_START
                                    && local < text_start
                                    && (local - CHIP_DRAIN_START).is_multiple_of(HP_SEGMENT_TICKS)
                                {
                                    self.cues.push(AudioCue::Sfx(SFX_HP_TICK));
                                }
                            }
                            ReportBeat::Reply(dialogue::Reply::Recovered { .. }) => {
                                let text_start = beat.text_start(local);
                                if local >= SWAP_CARD
                                    && local < text_start
                                    && (local - SWAP_CARD).is_multiple_of(HP_SEGMENT_TICKS)
                                {
                                    self.cues.push(AudioCue::Sfx(SFX_HP_TICK));
                                }
                            }
                            ReportBeat::ChipDeleted { .. } if local == 0 => {
                                self.cues.push(AudioCue::Sfx(SFX_CARD_STATIC));
                            }
                            ReportBeat::GuardBroken { .. } if local == GUARD_STATIC_TICK => {
                                self.cues.push(AudioCue::Sfx(SFX_CARD_STATIC));
                            }
                            _ => {}
                        }
                    }
                }
                if self.phase_tick >= self.step_duration {
                    self.advance_next_step();
                }
            }
            RunPhase::Finished(_) => {
                self.phase_tick = self.phase_tick.saturating_add(1);
            }
        }
        self.dismiss_page = false;
        self.update_readout();

        // Track continuous dialogue box visibility for authentic slide-up when opening.
        if self.uses_dialog_box() {
            self.dialog_open_ticks = self.dialog_open_ticks.saturating_add(1);
        } else {
            self.dialog_open_ticks = 0;
        }

        // Smoothly roll displayed HP & Slot-In gauges toward current target state,
        // and track `GUARD` badge fly-in when a fresh defense chip deploys.
        let target_state = self.shown_state();
        for i in 0..2 {
            let cur_def = target_state.active_defense[i];
            if cur_def.is_some() && cur_def != self.last_defense[i] {
                self.guard_fly_ticks[i] = Some(0);
            } else if cur_def.is_none() {
                self.guard_fly_ticks[i] = None;
            } else if let Some(t) = self.guard_fly_ticks[i] {
                if t + 1 >= GUARD_FLY_TICKS {
                    self.guard_fly_ticks[i] = None;
                } else {
                    self.guard_fly_ticks[i] = Some(t + 1);
                }
            }
            self.last_defense[i] = cur_def;
        }
        for i in 0..2 {
            let target = self.step_target_hp(i, &target_state);
            let cur = self.displayed_hp[i];
            if cur > target {
                let diff = cur - target;
                let step = diff.div_ceil(8).clamp(2, 10).min(diff);
                self.displayed_hp[i] = cur - step;
            } else if cur < target {
                let diff = target - cur;
                let step = diff.div_ceil(8).clamp(2, 10).min(diff);
                self.displayed_hp[i] = cur + step;
            }
        }
        let target_gauges = target_state.gauges.unwrap_or([0, 0]);
        for i in 0..2 {
            let target = target_gauges[i].min(100);
            let cur = self.displayed_gauges[i];
            if cur != target {
                let diff = cur.abs_diff(target);
                let step = if diff > 12 {
                    diff.div_ceil(8)
                } else if self.tick.is_multiple_of(2) {
                    1
                } else {
                    0
                };
                if cur < target {
                    self.displayed_gauges[i] = (cur + step).min(target);
                } else {
                    self.displayed_gauges[i] = cur.saturating_sub(step).max(target);
                }
            }
        }
    }

    fn uses_dialog_box(&self) -> bool {
        match self.phase {
            RunPhase::Opening => false,
            RunPhase::PlayingStep => match self.current_event.map(|e| e.action) {
                Some(Action::Selection | Action::Restore | Action::Decision(_)) => false,
                Some(Action::Field) => self
                    .current_event
                    .is_some_and(|ev| ev.before.health != ev.after.health),
                Some(Action::SlotIn { .. }) => {
                    let slot = self.slot_in().unwrap();
                    self.phase_tick < slot.cue_tick() || self.phase_tick >= slot.report()
                }
                _ => true,
            },
            RunPhase::Finished(Stop::Decided(_)) => self.phase_tick >= 70,
            RunPhase::Finished(_) => true,
        }
    }

    fn shown_state(&self) -> saito_gp_battle::State {
        let state = self.battle.state();
        let before = self.current_event.map(|e| e.before).unwrap_or(state);
        let pending = self.phase == RunPhase::PlayingStep && self.phase_tick < self.contact_tick;
        if pending && self.selection_tick().is_none() { before } else { state }
    }

    /// Progressive per-strike target HP so multi-hit attacks roll the HP counter across every hit.
    fn step_target_hp(&self, side_idx: usize, shown: &saito_gp_battle::State) -> u16 {
        if self.phase != RunPhase::PlayingStep || self.settled_seek {
            return shown.health.navis[side_idx];
        }
        let Some(ev) = self.current_event else {
            return shown.health.navis[side_idx];
        };
        let before_hp = ev.before.health.navis[side_idx];
        let after_hp = ev.after.health.navis[side_idx];
        let hits = event_hit_count(ev);
        if hits <= 1 || before_hp <= after_hp || self.phase_tick < self.contact_tick {
            return shown.health.navis[side_idx];
        }
        let total_dmg = before_hp - after_hp;
        let landed = ((self.phase_tick - self.contact_tick) / MULTI_HIT_STRIDE + 1).min(hits);
        if landed >= hits {
            return after_hp;
        }
        let mut dealt = 0u16;
        for k in 0..landed {
            dealt = dealt.saturating_add(split_hit_damage(total_dmg, hits, k));
        }
        before_hp.saturating_sub(dealt)
    }

    fn advance_next_step(&mut self) {
        let cur_step = self.step_index;

        if let Some(script) = &self.replay_script {
            while let Some(&inp) = script.get(self.replay_cursor) {
                if inp.step < cur_step {
                    self.replay_cursor += 1;
                    continue;
                }
                if inp.step == cur_step {
                    self.replay_cursor += 1;
                    if let Some(slot) = inp.socket
                        && self.battle.can_press_side(inp.side, slot)
                        && let Ok(ev) = self.battle.press_side(inp.side, slot)
                    {
                        self.cues.push(AudioCue::Sfx(SFX_SLOT_IN));
                        self.step_index = self.step_index.saturating_add(1);
                        self.start_event(ev);
                        return;
                    }
                }
                break;
            }
        } else {
            // Check queued manual Slot-In inputs (Left-before-Right, matching A89J 0x08028E1C).
            // Discard any request whose socket became permanently unavailable (e.g. Jealousy / Short).
            for side in [Side::Left, Side::Right] {
                if let Some(slot) = self.queued_press[side as usize] {
                    if !self.battle.socket_available(side, slot)
                        || (self.route.live && !self.battle.can_press_side(side, slot))
                    {
                        self.queued_press[side as usize] = None;
                        self.entry_started[side as usize] = None;
                    } else if self.battle.can_press_side(side, slot) {
                        self.queued_press[side as usize] = None;
                        if let Ok(ev) = self.battle.press_side(side, slot) {
                            self.cues.push(AudioCue::Sfx(SFX_SLOT_IN));
                            self.recorded_inputs.push(ReplayInput {
                                step: cur_step,
                                side,
                                socket: Some(slot),
                            });
                            self.step_index = self.step_index.saturating_add(1);
                            self.start_event(ev);
                            return;
                        }
                    }
                }
            }
        }

        match self.battle.advance() {
            Ok(ev) => {
                self.step_index = self.step_index.saturating_add(1);
                self.start_event(ev);
            }
            Err(stop) => {
                self.step_index = self.step_index.saturating_add(1);
                self.phase = RunPhase::Finished(stop);
                self.actor_page = None;
                self.announcement_ticks = 0;
                self.phase_tick = 0;
                self.report_beats.clear();
                self.report_start_tick = 0;
                self.queued_press = [None; 2];
                self.pending_slot_attack = [None; 2];
                self.settled_seek = false;
                self.play_bgm(BGM_VICTORY);
            }
        }
    }

    fn plan_step_timing(&mut self, ev: Event) {
        if hole_blocked_actor(ev.action).is_some() {
            self.report_beats.clear();
            self.contact_tick = HOLE_MARK_START;
            self.report_start_tick = HOLE_REPLY_START;
            self.step_duration = HOLE_REPLY_START + SAME_CARD + CARD_TAIL;
            return;
        }
        let hits = event_hit_count(ev);
        let extra_multi = hits.saturating_sub(1) * MULTI_HIT_STRIDE;
        let navis = self.battle.decks().map(|d| d.slots()[0]);
        let base_contact = contact_frame(&self.catalog, ev.action, navis);
        let min_contact = self.rom_impact_min_contact_tick(ev, navis);
        let aura = [Side::Left, Side::Right]
            .into_iter()
            .any(|side| matches!(reacting_defense(&ev, side, &self.decks[side as usize]), Some(152..=154)));
        self.contact_tick = base_contact.max(min_contact);
        self.report_beats = self.build_report_beats(ev);
        let mut rom_impact_end = self.rom_impact_end_tick(ev, navis);
        if defense_deploy_side(ev.action).is_some() {
            rom_impact_end = rom_impact_end.max(GUARD_CURSOR_END);
        }
        if aura {
            rom_impact_end = rom_impact_end.max(self.aura_dismiss_tick() + AURA_DISMISS_TICKS);
        }
        if ev.action == Action::Field && self.report_beats.is_empty() {
            // Silent end-of-turn expiration still consumes its logical replay step.
            self.step_duration = 3;
            self.report_start_tick = 3;
        } else if self.report_beats.is_empty() {
            self.step_duration = (step_duration_for(ev.action, navis) + extra_multi).max(rom_impact_end);
            self.report_start_tick = self.step_duration;
        } else {
            let recovery = if ev.after.health.navis.contains(&0) { KO_VANISH + 3 } else { 30 };
            let attack_end = (self.contact_tick + extra_multi + recovery).max(rom_impact_end);
            let report_total: u32 = self.report_beats.iter().map(|b| b.duration()).sum();
            self.report_start_tick = attack_end;
            self.step_duration = attack_end + report_total;
        }
    }

    fn start_event(&mut self, ev: Event) {
        self.plan_step_timing(ev);
        self.warp_sfx_fired = false;
        self.launch_sfx_fired = false;
        self.contact_sfx_fired = false;
        self.rom_impact_sfx_cursor = 0;
        self.emitted_hits = 0;
        self.settled_seek = false;
        self.prev_speedlines = self.slot_in_speedlines;
        if let Action::SlotIn { side, .. } = ev.action {
            self.entry_started[side as usize].get_or_insert(self.tick);
        }
        if let Some(Action::SlotIn { side, slot, outcome: SlotOutcome::Short }) = self.current_event.map(|e| e.action) {
            self.entry_leaving[side as usize] = Some((slot, self.tick));
            self.entry_started[side as usize] = None;
        }
        match ev.action {
            Action::SlotIn {
                side,
                slot,
                outcome: SlotOutcome::Insert,
            } => {
                self.pending_slot_attack[side as usize] = Some(slot);
                self.bg_restore_fade = None;
                // Verified ROM rule (`A89J` `0x0801CC88` / `0x0801CD3C`):
                // Left (P1) Slot-In -> 0x3D Blue speedlines; Right (P2) Slot-In -> 0x3E Orange speedlines.
                self.slot_in_speedlines = Some(if side == Side::Left {
                    SpeedlineBg::Blue
                } else {
                    SpeedlineBg::Orange
                });
            }
            Action::SlotAttack { side, slot, .. } => {
                self.entry_leaving[side as usize] = Some((slot, self.tick));
                self.entry_started[side as usize] = None;
                self.pending_slot_attack[side as usize] = None;
            }
            Action::Selection | Action::Restore => {
                self.pending_slot_attack = [None; 2];
                if let Some(prev) = self.slot_in_speedlines.take() {
                    self.bg_restore_fade = Some((prev, 0));
                }
            }
            _ => {}
        }
        self.current_event = Some(ev);
        self.phase = RunPhase::PlayingStep;
        self.phase_tick = 0;
        self.card_tick = 0;
        // A slot-6 defense activates on its own, without a new Navi turn.
        self.actor_page = dialogue::acting_navi(ev.action).map(|side| {
            let first = match self.last_card {
                None => OPEN_CARD,
                Some((previous, _)) if previous != side => SWAP_SIDE,
                Some((_, id)) if id == self.decks[side as usize].slots()[0] => SAME_CARD,
                _ => SWAP_CARD,
            };
            dialogue::Page::card(0, first)
        });
        if ev.action == Action::Selection {
            self.route.reset();
            self.replay_redraws();
            self.cues.push(AudioCue::Sfx(SFX_DECK_CONFIRM));
        }
        // A89J scene 12 (dialogue) precedes scene 6 (0x0800E270), which dispatches
        // both actors together. The Navi's own attack keeps its card in place.
        self.announcement_ticks = match ev.action {
            Action::Navi { .. } => SAME_CARD + CARD_TAIL,
            action if is_action_card(action) => SWAP_CARD + CARD_TAIL,
            _ => 0,
        };
    }

    fn announcing(&self) -> bool {
        self.actor_page.is_some() || self.card_tick < self.announcement_ticks
    }

    fn aura_dismiss_tick(&self) -> u32 {
        // A89J 0x0801791C: script 0 restarts once, waits 25 ticks, then polls
        // sync > 6. Approximate that signal with the observed Cannon impact span.
        (AURA_LOOP_TICKS + 25 + 1).max(self.contact_tick + CANNON_IMPACT_TICKS)
    }

    /// Return the currently playing post-hit report beat and its elapsed local frame (`0..dur`).
    fn active_report_beat(&self) -> Option<(ReportBeat, u32)> {
        if self.phase != RunPhase::PlayingStep
            || self.settled_seek
            || self.report_beats.is_empty()
            || self.phase_tick < self.report_start_tick
        {
            return None;
        }
        let mut rem = self.phase_tick - self.report_start_tick;
        for &beat in &self.report_beats {
            let dur = beat.duration();
            if rem < dur {
                return Some((beat, rem));
            }
            rem -= dur;
        }
        None
    }

    /// True if `(side, slot)` still has an unfinished `ChipDamage` (or standalone `ChipDeleted`)
    /// beat ahead so its top HUD `PROGRAM` pip stays at `before` HP until its drain finishes.
    fn chip_report_pending(&self, side: Side, slot: usize) -> bool {
        if self.phase != RunPhase::PlayingStep || self.settled_seek || self.report_beats.is_empty() {
            return false;
        }
        let mut cursor = self.report_start_tick;
        for &beat in &self.report_beats {
            let dur = beat.duration();
            match beat {
                ReportBeat::ChipDamage {
                    side: bs,
                    slot: bslot,
                    ..
                } if bs == side && bslot == slot => {
                    // Once the ChipDamage 24-tick HP bar finishes draining at `text_start(0)`,
                    // immediately reflect `after_hp` on the top HUD pip (do not wait for ChipDeleted).
                    return self.phase_tick < cursor + beat.text_start(0);
                }
                ReportBeat::ChipDeleted {
                    side: bs,
                    slot: bslot,
                    ..
                } if bs == side && bslot == slot => {
                    return self.phase_tick < cursor;
                }
                _ => {}
            }
            cursor += dur;
        }
        false
    }

    /// True if `side` has an active `GuardBroken` beat whose CRT static transition (`GUARD_STATIC_TICK`)
    /// has not yet fired, keeping the corner `GUARD` badge visible until the shatter message plays.
    fn guard_break_pending(&self, side: Side) -> bool {
        if self.phase != RunPhase::PlayingStep || self.settled_seek || self.report_beats.is_empty() {
            return false;
        }
        let mut cursor = self.report_start_tick;
        for &beat in &self.report_beats {
            let dur = beat.duration();
            if let ReportBeat::GuardBroken { side: bs, .. } = beat
                && bs == side
                && self.phase_tick < cursor + GUARD_STATIC_TICK
            {
                return true;
            }
            cursor += dur;
        }
        false
    }

    fn build_report_beats(&self, ev: Event) -> Vec<ReportBeat> {
        if ev.action == Action::Field {
            return self.field_reports(ev);
        }
        let (actor_side, actor_slot, actor_chip, impact, is_countered, is_instant_delete) =
            match ev.action {
                Action::Program(a, imp) => (
                    a.side,
                    a.slot,
                    a.chip,
                    Some(imp),
                    imp == Impact::Countered,
                    matches!(
                        imp,
                        Impact::Deleted { slot: Some(_) } | Impact::Jealousy { destroyed: 1.. }
                    ),
                ),
                Action::SlotAttack {
                    side,
                    slot,
                    chip,
                    impact: imp,
                } => (
                    side,
                    match slot {
                        Socket::R => exegp_compat::R,
                        Socket::L => exegp_compat::L,
                    },
                    chip,
                    Some(imp),
                    imp == Impact::Countered,
                    matches!(
                        imp,
                        Impact::Deleted { slot: Some(_) } | Impact::Jealousy { destroyed: 1.. }
                    ),
                ),
                Action::Defense {
                    side,
                    slot,
                    chip,
                    impact: imp,
                } => (
                    side,
                    slot,
                    chip,
                    Some(imp),
                    imp == Impact::Countered,
                    false,
                ),
                Action::Navi { side, outcome } => {
                    // The battle summary folds DefenseHit into Absorbed. A spent
                    // Barrier disappears without losing HP, unlike a broken guard.
                    let target = other_side(side);
                    let i = target as usize;
                    let impact = (outcome == NaviOutcome::Absorbed).then(|| {
                        if let Some(chip) = ev.before.active_defense[i]
                            && defense_lost_hp(&ev, target, &self.decks[i], chip)
                        {
                            Impact::DefenseHit {
                                destroyed: ev.after.active_defense[i].is_none(),
                            }
                        } else {
                            Impact::Absorbed
                        }
                    });
                    (
                        side,
                        0,
                        self.decks[side as usize].slots()[0],
                        impact,
                        outcome == NaviOutcome::Countered,
                        false,
                    )
                }
                _ => return Vec::new(),
            };

        // The victim still has a damage page before CRITICAL DAMAGE.
        let knockout = ev.after.health.navis.contains(&0);
        let mut beats = if knockout {
            Vec::new()
        } else {
            self.replies(ev, actor_side, actor_chip, impact)
        };
        let decks = self.battle.decks().map(|d| *d.slots());
        let order = [other_side(actor_side), actor_side];

        // 1. Collect per-side Guard Box removals & identify self-consumed defenses (e.g. Guardian counter,
        //    Barrier absorb, Wind blow-away) ONLY on the defending/countering side so attacker-side
        //    duplicate chips destroyed by counter splash are never suppressed.
        let mut guard_broken: Vec<(Side, u8)> = Vec::new();
        let mut self_consumed_def: [Option<u8>; 2] = [None; 2];
        let defender_side = other_side(actor_side);
        for side in order {
            let i = side as usize;
            if let Some(def_chip) = ev.before.active_defense[i]
                && ev.after.active_defense[i].is_none()
            {
                let consumed_by_job = (side == defender_side
                    && (is_countered
                        || matches!(
                            impact,
                            Some(Impact::Absorbed | Impact::Wind { blown: true })
                        )))
                    || matches!(ev.action, Action::Defense { side: ds, impact: imp, .. } if ds == side && imp != Impact::Countered);
                if consumed_by_job {
                    self_consumed_def[i] = Some(def_chip);
                }
                guard_broken.push((side, def_chip));
            }
        }

        // 2. Collect every damaged chip across path slots (0..3) and R/L sockets on both sides.
        let mut chip_damages: Vec<(Side, usize, u8, u16, u16)> = Vec::new();
        for side in order {
            let i = side as usize;
            let mut seen_slots = [false; 12];
            for j in 0..3 {
                let slot = ev.before.paths[i][j];
                if slot >= 12 || seen_slots[slot] {
                    continue;
                }
                seen_slots[slot] = true;
                let before_hp = ev.before.health.programs[i][j];
                let after_hp = ev.after.health.programs[i][j];
                let chip_id = decks[i][slot];
                if chip_id != 0 && before_hp > after_hp {
                    if self_consumed_def[i] == Some(chip_id) && after_hp == 0 {
                        // Suppress only the single self-consumed defense slot (preserve any duplicate copy).
                        self_consumed_def[i] = None;
                        continue;
                    }
                    chip_damages.push((side, slot, chip_id, before_hp, after_hp));
                }
            }
            let (before_sock, after_sock) = if side == Side::Left {
                (ev.before.player_socket_hp, ev.after.player_socket_hp)
            } else {
                (ev.before.opponent_socket_hp, ev.after.opponent_socket_hp)
            };
            for (k, slot) in [exegp_compat::R, exegp_compat::L].into_iter().enumerate() {
                if seen_slots[slot] {
                    continue;
                }
                let before_hp = before_sock[k];
                let after_hp = after_sock[k];
                let chip_id = decks[i][slot];
                if chip_id != 0 && before_hp > after_hp {
                    if self_consumed_def[i] == Some(chip_id) && after_hp == 0 {
                        self_consumed_def[i] = None;
                        continue;
                    }
                    chip_damages.push((side, slot, chip_id, before_hp, after_hp));
                }
            }
        }

        // 3. Emit defender Navi damage card beat whenever a Navi took damage (authentic GBA flip to victim card).
        for side in order {
            let i = side as usize;
            let before_hp = ev.before.health.navis[i];
            let after_hp = ev.after.health.navis[i];
            if before_hp > after_hp {
                beats.push(ReportBeat::NaviDamage {
                    side,
                    navi_id: decks[i][0],
                    max_hp: self.catalog.get(decks[i][0]).map_or(500, |c| c.hp),
                    before_hp,
                    after_hp,
                });
            }
        }

        if knockout {
            return beats;
        }

        // 4. A Navi signature move can also hit chips on the Program Deck.
        if !is_instant_delete
            && !chip_damages.is_empty()
            && !is_countered
            && !matches!(impact, Some(Impact::DefenseHit { .. }))
        {
            beats.push(ReportBeat::DeckSplashIntro {
                attacker: actor_side,
                slot: actor_slot,
                chip_id: actor_chip,
            });
        }

        // 5. Emit per-chip HP-drain + damage readout, followed by CRT static delete if HP reached 0.
        for (side, slot, chip_id, before_hp, after_hp) in chip_damages {
            if is_instant_delete && after_hp == 0 {
                beats.push(ReportBeat::ChipDeleted {
                    side,
                    slot,
                    chip_id,
                });
            } else {
                beats.push(ReportBeat::ChipDamage {
                    side,
                    slot,
                    chip_id,
                    max_hp: self.catalog.get(chip_id).map_or(100, |c| c.hp),
                    before_hp,
                    after_hp,
                });
                if after_hp == 0 {
                    beats.push(ReportBeat::ChipDeleted {
                        side,
                        slot,
                        chip_id,
                    });
                }
            }
        }

        // 6. Emit Guard Box shattered/removed beats (`Guardian` counter break, `Barrier` break, etc.).
        for (side, chip_id) in guard_broken {
            beats.push(ReportBeat::GuardBroken {
                side,
                chip_id,
                expired: side == defender_side && impact == Some(Impact::Absorbed),
            });
        }

        beats
    }

    fn guard_cursor(&self) -> Option<Side> {
        if self.phase != RunPhase::PlayingStep || self.settled_seek
            || !(GUARD_CURSOR_START..GUARD_CURSOR_END).contains(&self.phase_tick)
        {
            return None;
        }
        defense_deploy_side(self.current_event?.action)
    }

    /// Build the exact `RenderScene` snapshot for the current 60Hz frame.
    pub fn scene(&self, assets: &mut GpAssets) -> RenderScene {
        self.scene_for(assets, None)
    }

    /// Keep a peer's private confirmation prompt off the other player's route board.
    pub fn scene_for(&self, assets: &mut GpAssets, seat: Option<Side>) -> RenderScene {
        let pending = self.phase == RunPhase::PlayingStep && self.phase_tick < self.contact_tick;
        let shown = self.shown_state();

        let announcing = self.announcing();
        let action = self.current_event.map(|e| e.action);
        let blocked = action
            .filter(|_| self.phase == RunPhase::PlayingStep)
            .and_then(hole_blocked_actor);
        let ids = self.battle.decks().map(|d| d.slots()[0]);

        let hits = self.current_event.map_or(1, event_hit_count);
        let last_hit = self.contact_tick + (hits - 1) * MULTI_HIT_STRIDE;
        let ko_age = self.phase_tick.checked_sub(last_hit);
        let guard_cursor = self.guard_cursor();
        let mut deletion = [None, None];
        let fighters = [Side::Left, Side::Right].map(|side| {
            let i = side as usize;
            let deck = self.battle.decks()[i].slots();
            let path = shown.paths[i];
            let max_hp = self
                .catalog
                .get(ids[i])
                .map_or(500, |c| c.hp);
            let target_hp = shown.health.navis[i];
            let hp = self.displayed_hp[i];
            let delta = self
                .current_event
                .map_or(0i32, |e| i32::from(e.after.health.navis[i]) - i32::from(e.before.health.navis[i]));

            let active_step = self.phase == RunPhase::PlayingStep && !pending;
            let rolling_down = hp > target_hp;
            let rolling_up = hp < target_hp;
            let just_hit = active_step && delta < 0 && self.phase_tick < self.contact_tick + 26;
            let just_healed = active_step && delta > 0 && self.phase_tick < self.contact_tick + 26;
            let hp_tone = if rolling_down
                || just_hit
                || (hp > 0 && u32::from(hp) * 4 <= u32::from(max_hp))
            {
                HpTone::Red
            } else if rolling_up || just_healed {
                HpTone::Blue
            } else {
                HpTone::White
            };

            let pips = std::array::from_fn(|j| {
                let slot = path[j];
                let chip_id = deck[slot];
                let cur = if self.chip_report_pending(side, slot) {
                    self.current_event
                        .map_or(shown.health.programs[i][j], |e| e.before.health.programs[i][j])
                } else {
                    shown.health.programs[i][j]
                };
                if chip_id == 0 || shown.spent[i][slot] || cur == 0 {
                    PipState::Spent
                } else {
                    let chip_max = self.catalog.get(chip_id).map_or(100, |c| c.hp);
                    if u32::from(cur) * 4 <= u32::from(chip_max) {
                        PipState::Critical
                    } else if cur < chip_max {
                        PipState::Damaged
                    } else {
                        PipState::Ready
                    }
                }
            });

            let active_pip = match action {
                Some(Action::Program(a, _)) if a.side == side && self.phase == RunPhase::PlayingStep => {
                    path.iter().position(|&s| s == a.slot)
                }
                _ => None,
            };

            let reaction = self.current_event.as_ref().and_then(|ev| reacting_defense(ev, side, &self.decks[i]));
            let life_aura = matches!(reaction, Some(152..=154));
            let lethal = active_step && delta < 0 && self.current_event.is_some_and(|e| e.after.health.navis[i] == 0);
            let age = ko_age.filter(|_| lethal);
            // LifeAura itself shows the block. The defender stays idle behind it.
            let (pose_token, offset_x, pose_hidden) = compute_pose(
                &self.catalog,
                assets,
                ids[i],
                side,
                if announcing || life_aura || blocked.is_some() { None } else { action },
                self.phase,
                self.phase_tick,
                self.contact_tick,
                self.report_start_tick,
                self.tick,
                shown.paralyzed[i],
                active_step && delta < 0,
                hits,
                age,
            );

            let dodge = if !announcing && self.phase == RunPhase::PlayingStep && is_miss_on(action, side) {
                dodge_offset(self.phase_tick as i32 - self.contact_tick as i32, side)
            } else {
                (0, 0)
            };
            let logged_out = matches!(self.phase, RunPhase::Finished(Stop::KnockedOut(loser)) if loser == side);
            let ko_visible = !logged_out && age.is_none_or(|t| t < KO_VANISH);
            let visible = ko_visible && !pose_hidden;
            let ko_flash = age.is_some_and(|t| t < 10 || (KO_BURST..KO_VANISH).contains(&t));
            if let Some(t) = age.filter(|t| (KO_BURST..KO_BURST_END).contains(t)) {
                // Palette 4, anchored at the defeated Navi's feet. Script 0
                // loops after 22 frames and is cut short on its second pass.
                deletion[i] = Some(RomVfxEffect::Sprite {
                    cat: 3,
                    sub: 6,
                    pal: 0,
                    script: 0,
                    side,
                    x_fp: -60 << 8,
                    y_fp: 0,
                    elapsed: t - KO_BURST,
                    behind_navi: false,
                    hold_last: false,
                });
            }

            let strike_hit_flash = if active_step && delta < 0 {
                let elapsed = self.phase_tick.saturating_sub(self.contact_tick);
                let strike_idx = (elapsed / MULTI_HIT_STRIDE).min(hits.saturating_sub(1));
                let local_dt = elapsed.saturating_sub(strike_idx * MULTI_HIT_STRIDE);
                local_dt < 6 && (local_dt / 2).is_multiple_of(2)
            } else {
                false
            };
            let guard_flash = guard_cursor == Some(side) && (GUARD_LOCK..GUARD_LOCK + 8).contains(&self.phase_tick);
            let hit_flash = ko_flash || strike_hit_flash || guard_flash;

            let mut popups = Vec::new();
            if !pending && self.phase == RunPhase::PlayingStep {
                let total_dmg = self.current_event.map_or(0, |e| event_navi_damage(e, side));
                if let Some(total_dmg) = navi_popup_damage(delta, total_dmg) {
                    // Non-overlapping staggered slots (>= 11px vertical or >= 28px horizontal separation).
                    const STAGGER_XY: [(i32, i32); 8] = [
                        (0, 2),
                        (-14, -9),
                        (14, -9),
                        (-12, -20),
                        (12, -20),
                        (0, -29),
                        (-14, 13),
                        (14, 13),
                    ];
                    let lifetime = if hits > 1 { 30 } else { 42 };
                    for k in 0..hits {
                        let final_ko = lethal && k + 1 == hits;
                        let delay = if final_ko { KO_DIGITS } else { 0 };
                        let start = self.contact_tick + k * MULTI_HIT_STRIDE + delay;
                        if self.phase_tick < start {
                            break;
                        }
                        let elapsed = self.phase_tick - start;
                        let duration = if final_ko { KO_BURST_END - KO_DIGITS } else { lifetime };
                        if elapsed < duration {
                            let amt = split_hit_damage(total_dmg, hits, k);
                            let (ox, oy) = if hits > 1 && !final_ko {
                                STAGGER_XY[(k as usize) % STAGGER_XY.len()]
                            } else {
                                (0, 0)
                            };
                            popups.push(DamagePopup {
                                kind: PopupKind::Damage(amt),
                                lethal: final_ko,
                                elapsed,
                                offset_x: ox,
                                offset_y: oy,
                            });
                        }
                    }
                }
            }

            let in_report = self.active_report_beat().is_some();
            // Authentic GBA ROM rule (`def_action == 2/4/6/7`, `obj[5]` `0x08015AA5` / `0x08017AB0`):
            // Active defenses (LifeAura, Barriers, Auras, BubbleWrap, RockCube, Prism, Guardian,
            // TimeBomb, Invis, StoneBody, etc.) NEVER stay materialized on the stage while idle.
            // Between attacks, only the corner `GUARD` badge (`defense_chip`) indicates the armed
            // defense; the stage sprite materializes strictly when an incoming attack targets this
            // side or when the defense itself triggers (`Action::Defense` / counterattack).
            let is_counter_firing = self.phase == RunPhase::PlayingStep
                && !in_report
                && match action {
                    Some(Action::Defense {
                        side: dside,
                        impact: Impact::Countered,
                        ..
                    }) => other_side(dside) == side,
                    Some(Action::Defense { side: dside, .. }) => dside == side,
                    Some(Action::Program(a, Impact::Countered)) => other_side(a.side) == side,
                    Some(Action::SlotAttack {
                        side: aside,
                        impact: Impact::Countered,
                        ..
                    })
                    | Some(Action::Navi {
                        side: aside,
                        outcome: NaviOutcome::Countered,
                    }) => other_side(aside) == side,
                    _ => false,
                };
            let visual_def_chip = if ko_visible && self.phase == RunPhase::PlayingStep
                && !in_report && !announcing
            {
                reaction
            } else {
                None
            };
            let defense_visual = visual_def_chip.and_then(|cid| {
                classify_defense_visual(&self.catalog, cid, is_counter_firing)
            });
            let rom_defense = visual_def_chip.and_then(|cid| {
                let anim = self.catalog.get(cid)?.anim;
                if anim[2] != 2 {
                    return None;
                }
                let def_sub = anim[3];
                let (hold, dismiss) = if life_aura {
                    (AURA_LOOP_TICKS, self.aura_dismiss_tick())
                } else {
                    let broken = self.current_event.is_some_and(|e| e.after.active_defense[i].is_none());
                    (self.contact_tick, self.contact_tick + if broken { 0 } else { 22 })
                };
                let (state, elapsed) = if self.phase_tick < hold {
                    (RomDefenseState::Idle, self.phase_tick)
                } else if self.phase_tick < dismiss {
                    (RomDefenseState::Hit, self.phase_tick - hold)
                } else {
                    (RomDefenseState::Break, self.phase_tick - dismiss)
                };
                Some(RomDefenseSlot {
                    def_sub,
                    state,
                    elapsed,
                })
            });
            let defense_chip = shown.active_defense[i].or_else(|| {
                if self.guard_break_pending(side) {
                    self.current_event.and_then(|e| e.before.active_defense[i])
                } else {
                    None
                }
            });

            FighterView {
                navi_id: ids[i],
                hp,
                max_hp,
                hp_tone,
                pips,
                active_pip,
                pose_token,
                offset_x: offset_x + dodge.0,
                offset_y: dodge.1,
                visible,
                hit_flash,
                defense_chip,
                defense_visual,
                rom_defense,
                guard_fly_in: self.guard_fly_ticks[i],
                paralyzed: shown.paralyzed[i],
                popups,
            }
        });

        let (speedlines, bg_fade) = self.active_bg_state();
        let (mut rom_vfx, suppress_legacy_vfx) = if announcing {
            (Vec::new(), true)
        } else if let Some(side) = blocked {
            let mark = (HOLE_MARK_START..HOLE_MARK_END).contains(&self.phase_tick).then(|| {
                // The ROM pose origin (+16, -48) puts the 32px OBJ at (76,22)
                // or (133,22) after mirroring. Script 0 ends after eight ticks.
                RomVfxEffect::Sprite {
                    cat: 2,
                    sub: 26,
                    pal: 0,
                    script: 0,
                    side,
                    x_fp: -60 << 8,
                    y_fp: -10 << 8,
                    elapsed: self.phase_tick - HOLE_MARK_START,
                    behind_navi: false,
                    hold_last: true,
                }
            });
            (mark.into_iter().collect(), true)
        } else {
            self.active_rom_vfx(ids, Some(&assets.rom_vfx))
        };
        if let Some(side) = guard_cursor {
            let locked = self.phase_tick >= GUARD_LOCK;
            rom_vfx.push(RomVfxEffect::Sprite {
                cat: 5,
                sub: 1,
                pal: 0,
                script: if locked { 12 } else { 10 },
                side,
                // The original cursor is unflipped. Compensate for the mirrored
                // blitter's inclusive origin so the right box spans x=164..195.
                x_fp: if side == Side::Left { -60 } else { -59 } << 8,
                y_fp: -18 << 8,
                elapsed: self.phase_tick - if locked { GUARD_LOCK } else { GUARD_CURSOR_START },
                behind_navi: false,
                hold_last: false,
            });
        }
        rom_vfx.extend(deletion.into_iter().flatten());
        let vfx = if suppress_legacy_vfx {
            Vec::new()
        } else {
            self.active_stage_vfx(ids)
        };

        let slot_in_flash = match action {
            Some(Action::SlotIn { side, slot, .. }) if self.phase == RunPhase::PlayingStep => {
                Some((side, slot == Socket::R))
            }
            _ => None,
        };

        let mut slot_in_entry = [
            self.queued_press[0].or(self.pending_slot_attack[0]),
            self.queued_press[1].or(self.pending_slot_attack[1]),
        ];
        if self.phase == RunPhase::PlayingStep
            && let Some(Action::SlotIn { side, slot, .. }) = action
        {
            slot_in_entry[side as usize] = Some(slot);
        }

        // Bottom-row tile offsets sampled on A89J. Each strip moves away from the center.
        let entry_offset = std::array::from_fn(|i| {
            if slot_in_entry[i].is_some() {
                let age = self.tick.saturating_sub(self.entry_started[i].unwrap_or(0));
                return [12, 12, 9, 7, 6, 5, 4, 3, 2, 1].get(age as usize).copied().unwrap_or(0);
            }
            if let Some((socket, start)) = self.entry_leaving[i]
                && let Some(&offset) = [3, 6, 8, 9, 10, 11].get(self.tick.saturating_sub(start) as usize)
            {
                slot_in_entry[i] = Some(socket);
                return offset;
            }
            12
        });

        let asking = self.route_waiting() && match seat {
            Some(side) => self.route_asking(side),
            None => self.route_asking(Side::Left) || self.route_asking(Side::Right),
        };
        let deck_selection = if asking { None } else { self.active_deck_selection(&shown) };
        let cut_in = self.slot_in().and_then(|slot| slot.cut_in(self.phase_tick));
        let prog_page = self.prog_page();
        let actor_tick = self.actor_page.map(|p| p.tick);
        let (portrait, message) = if asking {
            let prompt = match (self.lang, self.region) {
                (Lang::ZhHans, _) => "消耗全部计量槽，重选路线？\nA 确定    B 取消",
                (_, Region::Japan) => "アクションプラン チェンジしますか？\nA はい    B いいえ",
                _ => "Change plan? Use full gauge.\nA Yes    B No",
            };
            (Portrait::MrProg, prompt.to_owned())
        } else {
            self.current_dialog()
        };
        let banner = self.active_banner();

        let dialog_slide_y = if let Some(slot) = self.slot_in()
            && self.phase_tick < slot.report()
        {
            slot.slide(self.phase_tick)
        } else if let Some(page) = prog_page {
            page.slide_y()
        } else if let Some(t) = actor_tick.filter(|_| self.dialog_open_ticks <= DIALOG_SLIDE_TICKS)
        {
            if t < 2 {
                64
            } else {
                DIALOG_SLIDE_TICKS.saturating_sub(t) as i32 * 8
            }
        } else if matches!(portrait, Portrait::None) {
            64
        } else if self.settled_seek || self.dialog_open_ticks >= DIALOG_SLIDE_TICKS {
            0
        } else {
            ((DIALOG_SLIDE_TICKS - self.dialog_open_ticks) as i32) * 8
        };

        let text_reveal = self.text_reveal(&message);

        let in_action = self.phase == RunPhase::PlayingStep
            && !announcing
            && action.is_some_and(is_action_card);
        let (shake_x, shake_y) = if self.shake_remaining > 0 && !self.settled_seek {
            let mag = ((self.shake_remaining as i32 * self.shake_amp) + SHAKE_TICKS as i32 - 1)
                / SHAKE_TICKS as i32;
            let sx = if (self.shake_remaining / 2).is_multiple_of(2) {
                mag
            } else {
                -mag
            };
            let sy = if self.shake_remaining.is_multiple_of(2) {
                mag / 2
            } else {
                -(mag / 2)
            };
            (sx, sy)
        } else {
            (0, 0)
        };

        RenderScene {
            tick: self.tick,
            bg_id: self.bg_id,
            speedlines,
            bg_fade,
            stage: shown.stage,
            turn: shown.turn as u8,
            shake_x,
            shake_y,
            fighters,
            vfx,
            rom_vfx,
            gauges: self.displayed_gauges,
            slot_in_entry,
            entry_offset,
            slot_in_flash,
            deck_selection,
            cut_in,
            slot_flash_alpha: self.slot_in().map_or(0, |slot| slot.flash_alpha(self.phase_tick)),
            native_text: self.lang == Lang::Native,
            prog_speaking: portrait == Portrait::MrProg && self.prog_speaking(),
            portrait,
            show_prompt_arrow: self.prompt_visible() && !message.is_empty(),
            message,
            dialog_slide_y: if asking { 0 } else { dialog_slide_y },
            text_reveal: if asking { None } else { text_reveal },
            banner,
            auto_confirm: self.auto_confirm && !(self.pvp && self.route_open()),
            in_action,
        }
    }

    // The opening banner and greeting precede the shared selection timeline.
    fn selection_tick(&self) -> Option<u32> {
        match self.phase {
            RunPhase::Opening => self.phase_tick.checked_sub(FIRST_SELECTION),
            RunPhase::PlayingStep
                if matches!(
                    self.current_event.map(|e| e.action),
                    Some(Action::Selection)
                ) =>
            {
                Some(self.phase_tick)
            }
            _ => None,
        }
    }

    fn active_deck_selection(
        &self,
        shown: &saito_gp_battle::State,
    ) -> Option<DeckSelectionView> {
        let local_t = self.selection_tick()?;
        if local_t >= DECK_SELECT_TICKS {
            return None;
        }
        let progress = self.deck_progress(local_t);
        let travel = 19_u32.saturating_sub(progress).max(progress.saturating_sub(DECK_CLOSE_TICK * 2));
        let slide_x = (120 * travel * travel / (19 * 19)) as i32;
        // The first tick lights the Navi, followed by one route chip on each tick.
        let lit_steps = [42, 65, 88].into_iter().filter(|&at| progress >= at).count();
        let active_step = (19..88).contains(&progress).then_some(lit_steps);
        let decks = self.battle.decks();
        let slots = [*decks[0].slots(), *decks[1].slots()];
        let mut spent = shown.spent;
        // Mark every permanently deleted chip slot (`HP == 0`) as destroyed (`X`), including
        // off-path chips deleted in earlier turns after `Action::Restore` clears SP `spent`.
        for side_idx in 0..2 {
            for slot in 1..12usize {
                if shown.destroyed[side_idx][slot] {
                    spent[side_idx][slot] = true;
                }
            }
        }
        Some(DeckSelectionView {
            slide_x,
            slots,
            spent,
            paths: shown.paths,
            lit_steps,
            active_step,
        })
    }

    fn active_bg_state(&self) -> (Option<SpeedlineBg>, Option<BgFade>) {
        if let Some(slot) = self.slot_in()
            && slot.success
            && self.prev_speedlines != self.slot_in_speedlines
        {
            let start = slot.bg_fade_start_tick();
            if self.phase_tick < start {
                return (self.prev_speedlines, None);
            }
            let elapsed = self.phase_tick - start;
            let speed = if elapsed < slot_in::BG_FADE_SWAP_TICK {
                self.prev_speedlines
            } else {
                self.slot_in_speedlines
            };
            let fade = (!self.settled_seek)
                .then(|| slot_in::bg_fade_at(BgFadeTone::White, elapsed))
                .flatten();
            return (speed, fade);
        }
        if let Some((prev, elapsed)) = self.bg_restore_fade {
            let speed = if elapsed < slot_in::BG_FADE_SWAP_TICK {
                Some(prev)
            } else {
                None
            };
            return (speed, slot_in::bg_fade_at(BgFadeTone::Black, elapsed));
        }
        (self.slot_in_speedlines, None)
    }

    fn active_rom_vfx(
        &self,
        navi_ids: [u8; 2],
        tables_override: Option<&RomVfxTables>,
    ) -> (Vec<RomVfxEffect>, bool) {
        let tables = tables_override.or(self.rom_vfx.as_deref());
        let mut out = Vec::new();
        if self.active_report_beat().is_some() || self.phase != RunPhase::PlayingStep {
            return (out, false);
        }
        let Some(ev) = self.current_event else {
            return (out, false);
        };
        let ev_hits = event_hit_count(ev);
        let ev_dmg = event_max_damage(ev);
        // Handle direct Navi signature attacks (`Action::Navi` with `Hit | Miss | Absorbed`).
        if let Action::Navi { side, outcome } = ev.action {
            if outcome == NaviOutcome::Paralyzed {
                return (out, false);
            }
            if outcome != NaviOutcome::Countered {
                let atk_navi = navi_ids[side as usize];
                let def_navi = navi_ids[other_side(side) as usize];
                let (atk_ax, atk_ay) = tables.map_or((0, 0), |t| t.navi_vfx_anchor(atk_navi));
                let missed = outcome == NaviOutcome::Miss;
                let guarded = outcome == NaviOutcome::Absorbed;
                self.push_rom_navi(
                    &mut out, tables, side, atk_navi, def_navi, atk_ax, atk_ay, missed, guarded,
                    ev_hits, ev_dmg,
                );
                return (out, true);
            }
        }

        let Some((attacker, chip_id, impact, foe_def)) = (match ev.action {
            Action::Program(a, imp) => Some((
                a.side,
                a.chip,
                Some(imp),
                ev.before.active_defense[other_side(a.side) as usize],
            )),
            Action::SlotAttack {
                side, chip, impact, ..
            } => Some((
                side,
                chip,
                Some(impact),
                ev.before.active_defense[other_side(side) as usize],
            )),
            Action::Defense {
                side, chip, impact, ..
            } => Some((
                side,
                chip,
                Some(impact),
                ev.before.active_defense[other_side(side) as usize],
            )),
            Action::Navi {
                side,
                outcome: NaviOutcome::Countered,
            } => {
                let foe = other_side(side);
                ev.before.active_defense[foe as usize].map(|cid| (foe, cid, None, None))
            }
            _ => None,
        }) else {
            return (out, false);
        };

        if matches!(
            impact,
            Some(Impact::Paralyzed | Impact::FieldFailed | Impact::BuffFailed | Impact::BadMed)
        ) {
            return (out, false);
        }

        // Counterattacks play the counter chip's own ROM attack script from the defender's side.
        let is_counter = matches!(impact, Some(Impact::Countered))
            || matches!(
                ev.action,
                Action::Navi {
                    outcome: NaviOutcome::Countered,
                    ..
                }
            );
        let (eff_attacker, eff_chip, eff_impact) = if matches!(impact, Some(Impact::Countered)) {
            let Some(cid) = foe_def else {
                return (out, false);
            };
            (other_side(attacker), cid, None)
        } else {
            (attacker, chip_id, impact)
        };

        let def_side = other_side(eff_attacker);
        let atk_navi = navi_ids[eff_attacker as usize];
        let def_navi = navi_ids[def_side as usize];
        let (atk_ax, atk_ay) = tables.map_or((0, 0), |t| t.navi_vfx_anchor(atk_navi));

        let missed = matches!(eff_impact, Some(Impact::Miss))
            || (is_counter && event_max_damage(ev) == 0);
        let guarded = matches!(
            eff_impact,
            Some(Impact::Absorbed | Impact::DefenseHit { .. })
        );

        // Deploying a barrier/trap/summon (`Impact::DefenseSet | Impact::Barrier`) always plays the
        // ROM exclamation mark (`Act6 sub=7` -> `impact 58`) so counters like Guardian/AntiFire/Slasher
        // never fire their counterattack storm during setup.
        if matches!(eff_impact, Some(Impact::DefenseSet | Impact::Barrier)) {
            let start_t = GUARD_MARK_START;
            if self.phase_tick >= start_t {
                out.push(RomVfxEffect::Impact {
                    impact_id: 58,
                    attacker: eff_attacker,
                    def_navi,
                    base_x_fp: (-60i16 << 8).wrapping_add(atk_ax),
                    base_y_fp: atk_ay,
                    elapsed: self.phase_tick - start_t,
                    missed: false,
                    guarded: false,
                });
            }
            return (out, true);
        }

        let (atk_act, atk_sub) = rom_chip_anim(&self.catalog, eff_chip);
        match atk_act {
            // Action 0: `VarSwrd` (`38`) plays Sword slash (`impact 30`); `115` falls through.
            0 if eff_chip == 38 => {
                let start_t = self.contact_tick.saturating_sub(3);
                if self.phase_tick >= start_t {
                    out.push(RomVfxEffect::Impact {
                        impact_id: 30,
                        attacker: eff_attacker,
                        def_navi,
                        base_x_fp: atk_ax.wrapping_add(0x2200),
                        base_y_fp: atk_ay.wrapping_sub(0x0f00),
                        elapsed: self.phase_tick - start_t,
                        missed,
                        guarded,
                    });
                }
                (out, true)
            }
            // Action 1 (`Cannon`, `HiCannon`, `M-Cannon`, `116`, `155`): `cat 2 sub 0 pal=atk_sub` + `impact 1`.
            1 => {
                let launch_t = self.contact_tick.saturating_sub(CANNON_LEAD);
                if self.phase_tick >= launch_t {
                    out.push(RomVfxEffect::Sprite {
                        cat: 2,
                        sub: 0,
                        pal: atk_sub,
                        script: 0,
                        side: eff_attacker,
                        x_fp: (-60i16 << 8).wrapping_add(atk_ax),
                        y_fp: atk_ay,
                        elapsed: self.phase_tick - launch_t,
                        behind_navi: false,
                        hold_last: false,
                    });
                }
                if self.phase_tick >= self.contact_tick {
                    out.push(RomVfxEffect::Impact {
                        impact_id: 1,
                        attacker: eff_attacker,
                        def_navi,
                        base_x_fp: 60 << 8,
                        base_y_fp: -22 << 8,
                        elapsed: self.phase_tick - self.contact_tick,
                        missed,
                        guarded,
                    });
                }
                (out, true)
            }
            // Action 2 (`ShotGun..HeatShot` 4..=15, NormalNavi): `obj[4]` muzzle (`cat 2 sub 5`) + `impact 2..=13`.
            2 => {
                let launch_t = self.contact_tick.saturating_sub(2);
                if self.phase_tick >= launch_t {
                    out.push(RomVfxEffect::Sprite {
                        cat: 2,
                        sub: 5,
                        pal: 0,
                        script: 0,
                        side: eff_attacker,
                        x_fp: (-60i16 << 8).wrapping_add(atk_ax),
                        y_fp: atk_ay,
                        elapsed: self.phase_tick - launch_t,
                        behind_navi: false,
                        hold_last: false,
                    });
                }
                let imp_id = rom_obj4_impact(tables, atk_sub);
                if self.phase_tick >= self.contact_tick {
                    out.push(RomVfxEffect::Impact {
                        impact_id: imp_id,
                        attacker: eff_attacker,
                        def_navi,
                        base_x_fp: 60 << 8,
                        base_y_fp: -22 << 8,
                        elapsed: self.phase_tick - self.contact_tick,
                        missed,
                        guarded,
                    });
                }
                (out, true)
            }
            // Action 3 (`sub 0..=15` Bombs via `obj[9]`; `sub 16..=18` via `act3_obj7`) & Action 4 (`JungleBomb`).
            3 if atk_sub <= 15 => {
                self.push_rom_obj9_bomb(
                    &mut out,
                    tables,
                    eff_attacker,
                    def_navi,
                    atk_sub,
                    (-60i16 << 8).wrapping_add(atk_ax),
                    atk_ay,
                    missed,
                    guarded,
                );
                (out, true)
            }
            4 => {
                self.push_rom_obj9_bomb(
                    &mut out,
                    tables,
                    eff_attacker,
                    def_navi,
                    atk_sub,
                    -100i16 << 8,
                    atk_ay,
                    missed,
                    guarded,
                );
                (out, true)
            }
            3 if (16..=18).contains(&atk_sub) => {
                let imp_id = rom_act3_impact(tables, atk_sub - 16);
                let start_t = self.contact_tick.saturating_sub(4);
                if self.phase_tick >= start_t {
                    out.push(RomVfxEffect::Impact {
                        impact_id: imp_id,
                        attacker: eff_attacker,
                        def_navi,
                        base_x_fp: 60 << 8,
                        base_y_fp: -25 << 8,
                        elapsed: self.phase_tick - start_t,
                        missed,
                        guarded,
                    });
                }
                (out, true)
            }
            // Action 3 (`sub 19..=24` -> `0x0829E407` -> `obj[6][7..=8]`).
            3 if (19..=24).contains(&atk_sub) => {
                let (o6_id, param) = rom_act3_obj6(tables, atk_sub - 19);
                self.push_rom_obj6(
                    &mut out, tables, eff_attacker, def_navi, o6_id, param, 1, atk_ax, atk_ay,
                    missed, guarded,
                );
                (out, true)
            }
            // Action 5 (All 21 Sword chips): `act5_obj7` -> `impact 30..=40, 115..=118`.
            5 => {
                let imp_id = rom_act5_impact(tables, atk_sub);
                let start_t = self.contact_tick.saturating_sub(3);
                if self.phase_tick >= start_t {
                    out.push(RomVfxEffect::Impact {
                        impact_id: imp_id,
                        attacker: eff_attacker,
                        def_navi,
                        base_x_fp: atk_ax.wrapping_add(0x2200),
                        base_y_fp: atk_ay.wrapping_sub(0x0f00),
                        elapsed: self.phase_tick - start_t,
                        missed,
                        guarded,
                    });
                }
                (out, true)
            }
            // Action 6 (All 67 Support / Wave / Recover / Candle / Stage / Counter chips): `act6_obj7`.
            6 => {
                let imp_id = rom_act6_impact(tables, atk_sub);
                // Align wave/counter impact steps so the strike hits right on `contact_tick`.
                let lead = match atk_sub {
                    0 | 19 => 20,
                    1 | 3..=5 => 14,
                    2 => 8,
                    9 => 45,
                    13..=18 => 25,
                    21 => 20,
                    _ => 4,
                };
                let start_t = self.contact_tick.saturating_sub(lead);
                if self.phase_tick >= start_t {
                    out.push(RomVfxEffect::Impact {
                        impact_id: imp_id,
                        attacker: eff_attacker,
                        def_navi,
                        base_x_fp: (-60i16 << 8).wrapping_add(atk_ax),
                        base_y_fp: atk_ay,
                        elapsed: self.phase_tick - start_t,
                        missed,
                        guarded,
                    });
                }
                (out, true)
            }
            // Action 7 (All 7 Heavy melee chips): `act7_obj7`.
            7 => {
                let imp_id = rom_act7_impact(tables, atk_sub);
                let start_t = self.contact_tick.saturating_sub(3);
                if self.phase_tick >= start_t {
                    out.push(RomVfxEffect::Impact {
                        impact_id: imp_id,
                        attacker: eff_attacker,
                        def_navi,
                        base_x_fp: atk_ax.wrapping_sub(0x0100),
                        base_y_fp: atk_ay.wrapping_sub(0x0200),
                        elapsed: self.phase_tick - start_t,
                        missed,
                        guarded,
                    });
                }
                (out, true)
            }
            // Action 8 (Navi chip / Navi counter using Navi ID `200..=248`).
            8 if (200..=248).contains(&eff_chip) => {
                self.push_rom_navi(
                    &mut out, tables, eff_attacker, eff_chip, def_navi, atk_ax, atk_ay, missed,
                    guarded, ev_hits, ev_dmg,
                );
                (out, true)
            }
            // Action 9 (`17` chips -> `0x0829E4F0` -> `obj[6]`).
            9 => {
                let (o6_id, param) = rom_act9_obj6(tables, atk_sub);
                self.push_rom_obj6(
                    &mut out, tables, eff_attacker, def_navi, o6_id, param, 1, atk_ax, atk_ay,
                    missed, guarded,
                );
                (out, true)
            }
            // Action 10 (`7` chips, Yo-Yo/Substitute -> `0x0829E512` -> `obj[6]`).
            10 => {
                let (o6_id, param) = rom_act10_obj6(tables, atk_sub);
                self.push_rom_obj6(
                    &mut out, tables, eff_attacker, def_navi, o6_id, param, 1, atk_ax, atk_ay,
                    missed, guarded,
                );
                (out, true)
            }
            // Action 11 (`DashAtk` 48 -> `0x0829E520` -> `obj[6][9]`).
            11 => {
                let (o6_id, param) = rom_act11_obj6(tables);
                self.push_rom_obj6(
                    &mut out, tables, eff_attacker, def_navi, o6_id, param, 1, atk_ax, atk_ay,
                    missed, guarded,
                );
                (out, true)
            }
            // Action 12 (`10` chips -> `0x0829E522` -> `obj[10]`).
            12 => {
                let (o10_id, param) = rom_act12_obj10(tables, atk_sub);
                self.push_rom_obj10(
                    &mut out, tables, eff_attacker, def_navi, o10_id, param, atk_ax, atk_ay,
                    missed, guarded, ev_hits, ev_dmg,
                );
                (out, true)
            }
            // Action 13 (`15` chips -> `0x0829E536` -> `obj[10]`).
            13 => {
                let (o10_id, param) = rom_act13_obj10(tables, atk_sub);
                self.push_rom_obj10(
                    &mut out, tables, eff_attacker, def_navi, o10_id, param, atk_ax, atk_ay,
                    missed, guarded, ev_hits, ev_dmg,
                );
                (out, true)
            }
            // Action 14 (`FlameCrash`): `obj7 = 48` -> `impact 136`.
            14 => {
                let imp_id = tables.and_then(|t| t.obj7_impact_id(48)).unwrap_or(136);
                let start_t = self.contact_tick.saturating_sub(3);
                if self.phase_tick >= start_t {
                    out.push(RomVfxEffect::Impact {
                        impact_id: imp_id,
                        attacker: eff_attacker,
                        def_navi,
                        base_x_fp: atk_ax.wrapping_add(0x2200),
                        base_y_fp: atk_ay.wrapping_sub(0x0f00),
                        elapsed: self.phase_tick - start_t,
                        missed,
                        guarded,
                    });
                }
                (out, true)
            }
            _ => (out, false),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push_rom_obj9_bomb(
        &self,
        out: &mut Vec<RomVfxEffect>,
        tables: Option<&RomVfxTables>,
        attacker: Side,
        def_navi: u8,
        sub: u8,
        start_x_fp: i16,
        start_y_fp: i16,
        missed: bool,
        guarded: bool,
    ) {
        // Release after the throw windup (`script 15`) and arc smoothly to the exact
        // `(+60.0, -15.0)` impact origin right on `contact_tick` with zero teleport gap.
        const FLIGHT_TICKS: u32 = 18;
        let launch_t = self.contact_tick.saturating_sub(FLIGHT_TICKS);
        if self.phase_tick >= launch_t && self.phase_tick < self.contact_tick {
            let t = (self.phase_tick - launch_t) as i32;
            let flight = FLIGHT_TICKS as i32;
            let (cat2_sub, script) = rom_obj9_sprite(tables, sub);
            let end_x_fp: i32 = 60 << 8;
            let end_y_fp: i32 = -15 << 8;
            let sx = i32::from(start_x_fp);
            let sy = i32::from(start_y_fp);
            let x_fp = (sx + ((end_x_fp - sx) * t) / flight)
                .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
            // Smooth parabolic arc peaking ~36px above the chord at midpoint and landing at `end_y_fp`.
            let linear_y = sy + ((end_y_fp - sy) * t) / flight;
            let arc_lift = (36 << 8) * 4 * t * (flight - t) / (flight * flight);
            let y_fp = (linear_y - arc_lift)
                .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
            out.push(RomVfxEffect::Sprite {
                cat: 2,
                sub: cat2_sub,
                pal: 0,
                script,
                side: attacker,
                x_fp,
                y_fp,
                elapsed: t as u32,
                behind_navi: false,
                hold_last: true,
            });
        } else if self.phase_tick >= self.contact_tick {
            let imp_id = if guarded {
                14
            } else {
                rom_obj9_impact(tables, sub)
            };
            out.push(RomVfxEffect::Impact {
                impact_id: imp_id,
                attacker,
                def_navi,
                base_x_fp: 60 << 8,
                base_y_fp: -15 << 8,
                elapsed: self.phase_tick - self.contact_tick,
                missed,
                guarded,
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push_rom_obj6(
        &self,
        out: &mut Vec<RomVfxEffect>,
        tables: Option<&RomVfxTables>,
        attacker: Side,
        def_navi: u8,
        o6_id: u8,
        param: u8,
        count: u8,
        atk_ax: i16,
        atk_ay: i16,
        missed: bool,
        guarded: bool,
    ) {
        let spec = rom_obj6_spec(o6_id, param);
        let pal = if spec.pal_from_param {
            param
        } else {
            spec.fixed_pal
        };
        let sx = if spec.relative_to_atk {
            spec.start_x_fp.wrapping_add(atk_ax)
        } else {
            spec.start_x_fp
        };
        let sy = if spec.relative_to_atk {
            spec.start_y_fp.wrapping_add(atk_ay)
        } else {
            spec.start_y_fp
        };
        let imp_start = match spec.motion {
            Obj6Motion::Stationary(_) | Obj6Motion::NumberDie => {
                let lead = rom_impact_lead_ticks(tables, spec.impact_id, guarded);
                self.contact_tick.saturating_sub(lead)
            }
            _ => self.contact_tick,
        };
        let n = count.max(1);
        match spec.motion {
            Obj6Motion::Stationary(stages) => {
                let intro_start = imp_start.saturating_sub(stages.intro_ticks);
                if let Some((act_script, act_pal, extra_hold)) = stages.active {
                    let imp_dur = rom_impact_total_delay(tables, spec.impact_id).max(16);
                    let act_end = imp_start.saturating_add(imp_dur).saturating_add(extra_hold);
                    if self.phase_tick >= intro_start && self.phase_tick < imp_start {
                        out.push(RomVfxEffect::Sprite {
                            cat: 2,
                            sub: spec.cat2_sub,
                            pal,
                            script: spec.script,
                            side: attacker,
                            x_fp: sx,
                            y_fp: sy,
                            elapsed: self.phase_tick - intro_start,
                            behind_navi: spec.behind_navi,
                            hold_last: true,
                        });
                    } else if self.phase_tick >= imp_start && self.phase_tick < act_end {
                        out.push(RomVfxEffect::Sprite {
                            cat: 2,
                            sub: spec.cat2_sub,
                            pal: act_pal,
                            script: act_script,
                            side: attacker,
                            x_fp: sx,
                            y_fp: sy,
                            elapsed: self.phase_tick - imp_start,
                            behind_navi: spec.behind_navi,
                            hold_last: true,
                        });
                    } else if let Some((dis_script, dis_pal, dis_dur)) = stages.dismiss
                        && self.phase_tick >= act_end
                        && self.phase_tick < act_end.saturating_add(dis_dur)
                    {
                        out.push(RomVfxEffect::Sprite {
                            cat: 2,
                            sub: spec.cat2_sub,
                            pal: dis_pal,
                            script: dis_script,
                            side: attacker,
                            x_fp: sx,
                            y_fp: sy,
                            elapsed: self.phase_tick - act_end,
                            behind_navi: spec.behind_navi,
                            hold_last: false,
                        });
                    }
                } else if let Some((dis_script, dis_pal, dis_dur)) = stages.dismiss {
                    // Two-stage stationary (e.g. KnightMan `obj6[21]`: scr 0 swing out -> scr 1 retract).
                    if self.phase_tick >= intro_start && self.phase_tick < imp_start {
                        out.push(RomVfxEffect::Sprite {
                            cat: 2,
                            sub: spec.cat2_sub,
                            pal,
                            script: spec.script,
                            side: attacker,
                            x_fp: sx,
                            y_fp: sy,
                            elapsed: self.phase_tick - intro_start,
                            behind_navi: spec.behind_navi,
                            hold_last: true,
                        });
                    } else if self.phase_tick >= imp_start
                        && self.phase_tick < imp_start.saturating_add(dis_dur)
                    {
                        out.push(RomVfxEffect::Sprite {
                            cat: 2,
                            sub: spec.cat2_sub,
                            pal: dis_pal,
                            script: dis_script,
                            side: attacker,
                            x_fp: sx,
                            y_fp: sy,
                            elapsed: self.phase_tick - imp_start,
                            behind_navi: spec.behind_navi,
                            hold_last: false,
                        });
                    }
                } else if stages.hold_intro {
                    if self.phase_tick >= intro_start && self.phase_tick < imp_start {
                        out.push(RomVfxEffect::Sprite {
                            cat: 2,
                            sub: spec.cat2_sub,
                            pal,
                            script: spec.script,
                            side: attacker,
                            x_fp: sx,
                            y_fp: sy,
                            elapsed: self.phase_tick - intro_start,
                            behind_navi: spec.behind_navi,
                            hold_last: true,
                        });
                    }
                } else if self.phase_tick >= intro_start {
                    out.push(RomVfxEffect::Sprite {
                        cat: 2,
                        sub: spec.cat2_sub,
                        pal,
                        script: spec.script,
                        side: attacker,
                        x_fp: sx,
                        y_fp: sy,
                        elapsed: self.phase_tick - intro_start,
                        behind_navi: spec.behind_navi,
                        hold_last: false,
                    });
                }
            }
            Obj6Motion::NumberDie => {
                // NumberMan `obj6[20]` (`0x080196B4`, `cat 2 sub 55`):
                // scr 0 (30t appear/spin) -> scr 7 (16t bounce drop to y=-5) ->
                // scr 1..=6 (20t die face) -> scr 8 (15t flash loop) -> impact 89 (81t total).
                const TOTAL_PRE: u32 = 81;
                let die_start = imp_start.saturating_sub(TOTAL_PRE);
                if self.phase_tick >= die_start && self.phase_tick < imp_start {
                    let dt = self.phase_tick - die_start;
                    let x_fp = 20 << 8;
                    let (script, y_fp, elapsed) = if dt < 30 {
                        (0u8, -70 << 8, dt)
                    } else if dt < 46 {
                        let b = (dt - 30) as i32;
                        let y_px = if b < 8 {
                            -70 + (65 * b * b) / 64
                        } else {
                            let h = b - 8;
                            -5 - (14 * h * (8 - h)) / 16
                        };
                        (7u8, (y_px << 8) as i16, dt - 30)
                    } else if dt < 66 {
                        let face =
                            ((u64::from(self.seed) ^ u64::from(self.step_index)) % 6) as u8 + 1;
                        (face, -5 << 8, dt - 46)
                    } else {
                        (8u8, -5 << 8, dt - 66)
                    };
                    out.push(RomVfxEffect::Sprite {
                        cat: 2,
                        sub: spec.cat2_sub,
                        pal,
                        script,
                        side: attacker,
                        x_fp,
                        y_fp,
                        elapsed,
                        behind_navi: spec.behind_navi,
                        hold_last: true,
                    });
                }
            }
            Obj6Motion::SproutThenFly {
                sprout_ticks,
                fly_script,
                flight,
            } => {
                // SnakeMan `obj6[23]` (`0x08019AC8`, `cat 2 sub 62`):
                // scr 0 stationary sprout (19t) -> scr 1 accelerating lunge to x=+60 (14t).
                let fly_start = self.contact_tick.saturating_sub(flight);
                let sprout_start = fly_start.saturating_sub(sprout_ticks);
                if self.phase_tick >= sprout_start && self.phase_tick < fly_start {
                    out.push(RomVfxEffect::Sprite {
                        cat: 2,
                        sub: spec.cat2_sub,
                        pal,
                        script: spec.script,
                        side: attacker,
                        x_fp: sx,
                        y_fp: sy,
                        elapsed: self.phase_tick - sprout_start,
                        behind_navi: spec.behind_navi,
                        hold_last: true,
                    });
                } else if self.phase_tick >= fly_start && self.phase_tick < self.contact_tick {
                    let t = (self.phase_tick - fly_start) as i32;
                    let f = flight.max(1) as i32;
                    let end_x_fp: i32 = 60 << 8;
                    // Blend linear + quadratic acceleration matching ROM `vx=4, ax=10/256`.
                    let x_fp = (i32::from(sx)
                        + (((end_x_fp - i32::from(sx)) * (t * (f + t))) / (2 * f * f)))
                        .clamp(i32::from(i16::MIN), i32::from(i16::MAX))
                        as i16;
                    out.push(RomVfxEffect::Sprite {
                        cat: 2,
                        sub: spec.cat2_sub,
                        pal,
                        script: fly_script,
                        side: attacker,
                        x_fp,
                        y_fp: sy,
                        elapsed: t as u32,
                        behind_navi: spec.behind_navi,
                        hold_last: true,
                    });
                }
            }
            Obj6Motion::FlyHorizontal { flight } => {
                let end_x_fp: i32 = 60 << 8;
                for k in 0..u32::from(n) {
                    let arrive = self.contact_tick + k * 5;
                    let launch_t = arrive.saturating_sub(flight);
                    if self.phase_tick >= launch_t && self.phase_tick < arrive {
                        let t = (self.phase_tick - launch_t) as i32;
                        let f = flight.max(1) as i32;
                        let x_fp = (i32::from(sx) + ((end_x_fp - i32::from(sx)) * t) / f)
                            .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
                        let y_off = if n > 1 { ((k as i32) - 1) * (8 << 8) } else { 0 };
                        let y_fp = (i32::from(sy) + y_off)
                            .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
                        out.push(RomVfxEffect::Sprite {
                            cat: 2,
                            sub: spec.cat2_sub,
                            pal,
                            script: spec.script,
                            side: attacker,
                            x_fp,
                            y_fp,
                            elapsed: t as u32,
                            behind_navi: spec.behind_navi,
                            hold_last: true,
                        });
                    }
                }
            }
            Obj6Motion::Boomerang { flight } => {
                let end_x_fp: i32 = 60 << 8;
                let f = flight.max(1) as i32;
                for k in 0..u32::from(n) {
                    let arrive = self.contact_tick + k * 5;
                    let launch_t = arrive.saturating_sub(flight);
                    let ret_end = arrive + flight;
                    if self.phase_tick >= launch_t && self.phase_tick < ret_end {
                        let raw = (self.phase_tick - launch_t) as i32;
                        let prog = if raw <= f { raw } else { (2 * f - raw).max(0) };
                        let x_fp = (i32::from(sx) + ((end_x_fp - i32::from(sx)) * prog) / f)
                            .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
                        let y_off = if n > 1 {
                            if k == 0 { -(10 << 8) } else { 6 << 8 }
                        } else {
                            0
                        };
                        let y_fp = (i32::from(sy) + y_off)
                            .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
                        out.push(RomVfxEffect::Sprite {
                            cat: 2,
                            sub: spec.cat2_sub,
                            pal,
                            script: spec.script,
                            side: attacker,
                            x_fp,
                            y_fp,
                            elapsed: raw as u32,
                            behind_navi: spec.behind_navi,
                            hold_last: true,
                        });
                    }
                }
            }
            Obj6Motion::Parabolic { flight, arc_px } => {
                let end_x_fp: i32 = 60 << 8;
                let end_y_fp: i32 = i32::from(spec.impact_base_y_fp);
                let launch_t = self.contact_tick.saturating_sub(flight);
                if self.phase_tick >= launch_t && self.phase_tick < self.contact_tick {
                    let t = (self.phase_tick - launch_t) as i32;
                    let f = flight.max(1) as i32;
                    let x_fp = (i32::from(sx) + ((end_x_fp - i32::from(sx)) * t) / f)
                        .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
                    let lin_y = i32::from(sy) + ((end_y_fp - i32::from(sy)) * t) / f;
                    let lift = (arc_px << 8) * 4 * t * (f - t) / (f * f);
                    let y_fp = (lin_y - lift)
                        .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
                    out.push(RomVfxEffect::Sprite {
                        cat: 2,
                        sub: spec.cat2_sub,
                        pal,
                        script: spec.script,
                        side: attacker,
                        x_fp,
                        y_fp,
                        elapsed: t as u32,
                        behind_navi: spec.behind_navi,
                        hold_last: true,
                    });
                }
            }
            Obj6Motion::DiagonalDrop {
                flight,
                end_x_fp,
                end_y_fp,
                stick_stages,
            } => {
                let f = flight.max(1) as i32;
                for k in 0..u32::from(n) {
                    let arrive = self.contact_tick + k * 6;
                    let launch_t = arrive.saturating_sub(flight);
                    let spread = if n > 1 { ((k as i32) - 1) * (10 << 8) } else { 0 };
                    let x0 = i32::from(sx) + spread;
                    let x1 = i32::from(end_x_fp) + spread;
                    if self.phase_tick >= launch_t && self.phase_tick < arrive {
                        let t = (self.phase_tick - launch_t) as i32;
                        let x_fp = (x0 + ((x1 - x0) * t) / f)
                            .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
                        let y_fp = (i32::from(sy) + ((i32::from(end_y_fp) - i32::from(sy)) * t) / f)
                            .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
                        out.push(RomVfxEffect::Sprite {
                            cat: 2,
                            sub: spec.cat2_sub,
                            pal,
                            script: spec.script,
                            side: attacker,
                            x_fp,
                            y_fp,
                            elapsed: t as u32,
                            behind_navi: spec.behind_navi,
                            hold_last: true,
                        });
                    } else if let Some((land_scr, land_dur, blink_scr, blink_dur)) = stick_stages
                        && self.phase_tick >= arrive
                    {
                        // ROM `obj6[28]`/`obj6[30]` (`0x0801A234`/`0x0801A4DC`):
                        // stick into ground (`scr 1` for 7t), then blink out (`scr 2` for 30t, visible when `(dt & 4) == 0`).
                        let dt = self.phase_tick - arrive;
                        let landed_x = x1.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
                        if dt < land_dur {
                            out.push(RomVfxEffect::Sprite {
                                cat: 2,
                                sub: spec.cat2_sub,
                                pal,
                                script: land_scr,
                                side: attacker,
                                x_fp: landed_x,
                                y_fp: end_y_fp,
                                elapsed: dt,
                                behind_navi: spec.behind_navi,
                                hold_last: true,
                            });
                        } else if dt < land_dur + blink_dur && ((dt - land_dur) & 4) == 0 {
                            out.push(RomVfxEffect::Sprite {
                                cat: 2,
                                sub: spec.cat2_sub,
                                pal,
                                script: blink_scr,
                                side: attacker,
                                x_fp: landed_x,
                                y_fp: end_y_fp,
                                elapsed: dt - land_dur,
                                behind_navi: spec.behind_navi,
                                hold_last: true,
                            });
                        }
                    }
                }
            }
        }
        if self.phase_tick >= imp_start {
            out.push(RomVfxEffect::Impact {
                impact_id: spec.impact_id,
                attacker,
                def_navi,
                base_x_fp: spec.impact_base_x_fp,
                base_y_fp: spec.impact_base_y_fp,
                elapsed: self.phase_tick - imp_start,
                missed,
                guarded,
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push_rom_obj10(
        &self,
        out: &mut Vec<RomVfxEffect>,
        tables: Option<&RomVfxTables>,
        attacker: Side,
        def_navi: u8,
        o10_id: u8,
        param: u8,
        atk_ax: i16,
        atk_ay: i16,
        missed: bool,
        guarded: bool,
        event_hits: u32,
        event_dmg: u16,
    ) {
        let spec = rom_obj10_spec(o10_id, param);
        let cx = if spec.caster_rel {
            spec.caster_x_fp.wrapping_add(atk_ax)
        } else {
            spec.caster_x_fp
        };
        let cy = if spec.caster_rel {
            spec.caster_y_fp.wrapping_add(atk_ay)
        } else {
            spec.caster_y_fp
        };
        let volley = resolve_obj10_volley(&spec, event_hits, missed, guarded, event_dmg);
        let eff_stagger = if spec.repeat_impact_per_proj {
            MULTI_HIT_STRIDE
        } else {
            spec.proj_stagger()
        };
        if let Some(stages) = spec.caster_stages {
            // Multi-stage obj[10] casters (WoodShield/Tornado `obj10[2]`, PlantMan `obj10[11]`):
            // Anchor the active transition to projectile launch when projectiles exist so the
            // caster appears before its first projectile spawns, then dismiss after impact ends.
            let proj_flight = match spec.proj {
                Some(
                    RomObj8Proj::Horizontal { flight, .. }
                    | RomObj8Proj::DiagonalRain { flight, .. }
                    | RomObj8Proj::SkyDrop { flight, .. },
                ) => flight,
                _ => 0,
            };
            let active_start = self.contact_tick.saturating_sub(proj_flight);
            let intro_start = active_start.saturating_sub(stages.intro_ticks);
            let imp_dur = rom_impact_total_delay(tables, spec.impact_id).max(16);
            if let Some((act_script, act_pal, extra_hold)) = stages.active {
                let act_end = self
                    .contact_tick
                    .saturating_add(imp_dur)
                    .saturating_add(extra_hold);
                if self.phase_tick >= intro_start && self.phase_tick < active_start {
                    out.push(RomVfxEffect::Sprite {
                        cat: 2,
                        sub: spec.caster_sub,
                        pal: spec.caster_pal,
                        script: spec.caster_script,
                        side: attacker,
                        x_fp: cx,
                        y_fp: cy,
                        elapsed: self.phase_tick - intro_start,
                        behind_navi: false,
                        hold_last: true,
                    });
                } else if self.phase_tick >= active_start && self.phase_tick < act_end {
                    out.push(RomVfxEffect::Sprite {
                        cat: 2,
                        sub: spec.caster_sub,
                        pal: act_pal,
                        script: act_script,
                        side: attacker,
                        x_fp: cx,
                        y_fp: cy,
                        elapsed: self.phase_tick - active_start,
                        behind_navi: false,
                        hold_last: true,
                    });
                } else if let Some((dis_script, dis_pal, dis_dur)) = stages.dismiss
                    && self.phase_tick >= act_end
                    && self.phase_tick < act_end.saturating_add(dis_dur)
                {
                    out.push(RomVfxEffect::Sprite {
                        cat: 2,
                        sub: spec.caster_sub,
                        pal: dis_pal,
                        script: dis_script,
                        side: attacker,
                        x_fp: cx,
                        y_fp: cy,
                        elapsed: self.phase_tick - act_end,
                        behind_navi: false,
                        hold_last: false,
                    });
                }
            }
        } else {
            let cast_t = self.contact_tick.saturating_sub(14);
            let cast_end = self
                .contact_tick
                .saturating_add(volley.saturating_sub(1) * eff_stagger)
                .saturating_add(14);
            if self.phase_tick >= cast_t && self.phase_tick < cast_end {
                out.push(RomVfxEffect::Sprite {
                    cat: 2,
                    sub: spec.caster_sub,
                    pal: spec.caster_pal,
                    script: spec.caster_script,
                    side: attacker,
                    x_fp: cx,
                    y_fp: cy,
                    elapsed: self.phase_tick - cast_t,
                    behind_navi: false,
                    // Keep 1-frame non-looping casters (sub 37, sub 76, sub 78 Wind/Fan) visible
                    // across the entire volley until `cast_end`.
                    hold_last: true,
                });
            }
        }
        if let Some(proj) = spec.proj {
            match proj {
                RomObj8Proj::Horizontal {
                    cat2_sub,
                    script,
                    pal,
                    count,
                    stagger,
                    flight,
                } => {
                    let f = flight.max(1) as i32;
                    let n = if spec.repeat_impact_per_proj {
                        volley
                    } else {
                        u32::from(count.max(1))
                    };
                    let st = if spec.repeat_impact_per_proj {
                        MULTI_HIT_STRIDE
                    } else {
                        stagger
                    };
                    for k in 0..n {
                        let arrive = self.contact_tick + k * st;
                        let launch_t = arrive.saturating_sub(flight);
                        if self.phase_tick >= launch_t && self.phase_tick < arrive {
                            let t = (self.phase_tick - launch_t) as i32;
                            let x_fp = (i32::from(cx) + (((60 << 8) - i32::from(cx)) * t) / f)
                                .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
                            let y_off = if n > 1 {
                                ((k as i32 % 3) - 1) * (8 << 8)
                            } else {
                                0
                            };
                            let y_fp = (i32::from(cy) + y_off)
                                .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
                            out.push(RomVfxEffect::Sprite {
                                cat: 2,
                                sub: cat2_sub,
                                pal,
                                script,
                                side: attacker,
                                x_fp,
                                y_fp,
                                elapsed: t as u32,
                                behind_navi: false,
                                hold_last: true,
                            });
                        }
                    }
                }
                RomObj8Proj::DiagonalRain {
                    cat2_sub,
                    script,
                    count,
                    stagger,
                    flight,
                } => {
                    let f = flight.max(1) as i32;
                    let n = if spec.repeat_impact_per_proj {
                        volley
                    } else {
                        u32::from(count.max(1))
                    };
                    let st = if spec.repeat_impact_per_proj {
                        MULTI_HIT_STRIDE
                    } else {
                        stagger
                    };
                    for k in 0..n {
                        let arrive = self.contact_tick + k * st;
                        let launch_t = arrive.saturating_sub(flight);
                        if self.phase_tick >= launch_t && self.phase_tick < arrive {
                            let t = (self.phase_tick - launch_t) as i32;
                            let spread = ((k as i32 % 3) - 1) * (12 << 8);
                            let x0: i32 = (-10 << 8) + spread;
                            let x1: i32 = (60 << 8) + spread;
                            let y0: i32 = -78 << 8;
                            let y1: i32 = -8 << 8;
                            let x_fp = (x0 + ((x1 - x0) * t) / f)
                                .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
                            let y_fp = (y0 + ((y1 - y0) * t) / f)
                                .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
                            out.push(RomVfxEffect::Sprite {
                                cat: 2,
                                sub: cat2_sub,
                                pal: 0,
                                script,
                                side: attacker,
                                x_fp,
                                y_fp,
                                elapsed: t as u32,
                                behind_navi: false,
                                hold_last: true,
                            });
                        }
                    }
                }
                RomObj8Proj::SkyDrop {
                    cat2_sub,
                    script,
                    count,
                    stagger,
                    flight,
                } => {
                    let f = flight.max(1) as i32;
                    let n = if spec.repeat_impact_per_proj {
                        volley
                    } else {
                        u32::from(count.max(1))
                    };
                    let st = if spec.repeat_impact_per_proj {
                        MULTI_HIT_STRIDE
                    } else {
                        stagger
                    };
                    for k in 0..n {
                        let arrive = self.contact_tick + k * st;
                        let launch_t = arrive.saturating_sub(flight);
                        if self.phase_tick >= launch_t && self.phase_tick < arrive {
                            let t = (self.phase_tick - launch_t) as i32;
                            let spread = ((k as i32 % 3) - 1) * (10 << 8);
                            let x_fp = ((60 << 8) + spread)
                                .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
                            let y0: i32 = -76 << 8;
                            let y1: i32 = -6 << 8;
                            let y_fp = (y0 + ((y1 - y0) * t * t) / (f * f))
                                .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
                            out.push(RomVfxEffect::Sprite {
                                cat: 2,
                                sub: cat2_sub,
                                pal: 0,
                                script,
                                side: attacker,
                                x_fp,
                                y_fp,
                                elapsed: t as u32,
                                behind_navi: false,
                                hold_last: true,
                            });
                        }
                    }
                }
                RomObj8Proj::OverheadStrike { cat2_sub, script } => {
                    let start_t = self.contact_tick.saturating_sub(6);
                    if self.phase_tick >= start_t {
                        out.push(RomVfxEffect::Sprite {
                            cat: 2,
                            sub: cat2_sub,
                            pal: 0,
                            script,
                            side: attacker,
                            x_fp: 60 << 8,
                            y_fp: -20 << 8,
                            elapsed: self.phase_tick - start_t,
                            behind_navi: false,
                            hold_last: false,
                        });
                    }
                }
            }
        }
        let imp_reps = if spec.repeat_impact_per_proj {
            volley
        } else {
            1
        };
        for k in 0..imp_reps {
            let start_k = self.contact_tick + k * MULTI_HIT_STRIDE;
            if self.phase_tick >= start_k {
                out.push(RomVfxEffect::Impact {
                    impact_id: spec.impact_id,
                    attacker,
                    def_navi,
                    base_x_fp: 60 << 8,
                    base_y_fp: spec.impact_y_fp,
                    elapsed: self.phase_tick - start_k,
                    missed,
                    guarded,
                });
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push_rom_navi(
        &self,
        out: &mut Vec<RomVfxEffect>,
        tables: Option<&RomVfxTables>,
        attacker: Side,
        navi_id: u8,
        def_navi: u8,
        atk_ax: i16,
        atk_ay: i16,
        missed: bool,
        guarded: bool,
        event_hits: u32,
        event_dmg: u16,
    ) {
        match navi_rom_vfx_plan(navi_id) {
            NaviRomVfx::DirectImpact {
                impact_id,
                base_x_fp,
                base_y_fp,
                pre_obj15,
                post_heal_heart,
                ..
            } => {
                if let Some(o15) = pre_obj15 {
                    // `obj15[63]` (MegaMan/HubStyle charge) runs 25t step 0 + 15t step 1 = 40t;
                    // start at `contact_tick - 24` (tick 0) and let `draw_rom_obj15` finish naturally.
                    let pre_lead = if o15 == 63 { 24 } else { 16 };
                    let pre_t = self.contact_tick.saturating_sub(pre_lead);
                    if self.phase_tick >= pre_t {
                        out.push(RomVfxEffect::Obj15 {
                            obj15_id: o15,
                            side: attacker,
                            x_fp: (-60i16 << 8).wrapping_add(atk_ax),
                            y_fp: atk_ay,
                            elapsed: self.phase_tick - pre_t,
                            behind_navi: false,
                        });
                    }
                }
                let lead = rom_impact_lead_ticks(tables, impact_id, guarded);
                let start_t = self.contact_tick.saturating_sub(lead);
                if self.phase_tick >= start_t {
                    out.push(RomVfxEffect::Impact {
                        impact_id,
                        attacker,
                        def_navi,
                        base_x_fp,
                        base_y_fp,
                        elapsed: self.phase_tick - start_t,
                        missed,
                        guarded,
                    });
                }
                if post_heal_heart && self.phase_tick >= self.contact_tick + 6 {
                    out.push(RomVfxEffect::Sprite {
                        cat: 2,
                        sub: 91,
                        pal: 0,
                        script: 0,
                        side: attacker,
                        x_fp: (-60i16 << 8).wrapping_add(atk_ax),
                        y_fp: (-26i16 << 8).wrapping_add(atk_ay),
                        elapsed: self.phase_tick - (self.contact_tick + 6),
                        behind_navi: false,
                        hold_last: false,
                    });
                }
            }
            NaviRomVfx::Obj6 {
                id,
                param,
                count,
                pre_obj15,
            } => {
                if let Some(o15) = pre_obj15 {
                    let pre_t = if o15 == 36 {
                        // NumberMan `obj15[36]` (35t) plays as the die appears at tick 0.
                        0
                    } else {
                        self.contact_tick.saturating_sub(16)
                    };
                    if self.phase_tick >= pre_t {
                        out.push(RomVfxEffect::Obj15 {
                            obj15_id: o15,
                            side: attacker,
                            x_fp: (-60i16 << 8).wrapping_add(atk_ax),
                            y_fp: atk_ay,
                            elapsed: self.phase_tick - pre_t,
                            behind_navi: false,
                        });
                    }
                }
                self.push_rom_obj6(
                    out, tables, attacker, def_navi, id, param, count, atk_ax, atk_ay, missed,
                    guarded,
                );
            }
            NaviRomVfx::RingDual => {
                // Ring (`205`, `0x08012DD4`): boomerang 1 (`obj6[2]` -> `impact 62`) + boomerang 2 (`obj6[3]` -> `impact 63`).
                const FLIGHT: u32 = 14;
                let f = FLIGHT as i32;
                let sx = -55i32 << 8;
                let end_x_fp = 60i32 << 8;
                for (k, imp_id) in [(0u32, 62u8), (1u32, 63u8)] {
                    let arrive = self.contact_tick + k * MULTI_HIT_STRIDE;
                    let launch_t = arrive.saturating_sub(FLIGHT);
                    let ret_end = arrive + FLIGHT;
                    if self.phase_tick >= launch_t && self.phase_tick < ret_end {
                        let raw = (self.phase_tick - launch_t) as i32;
                        let prog = if raw <= f { raw } else { (2 * f - raw).max(0) };
                        let x_fp = (sx + ((end_x_fp - sx) * prog) / f)
                            .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
                        let y_fp = if k == 0 { -30 << 8 } else { -14 << 8 };
                        out.push(RomVfxEffect::Sprite {
                            cat: 2,
                            sub: 28,
                            pal: 0,
                            script: 0,
                            side: attacker,
                            x_fp,
                            y_fp,
                            elapsed: raw as u32,
                            behind_navi: false,
                            hold_last: true,
                        });
                    }
                    if self.phase_tick >= arrive {
                        out.push(RomVfxEffect::Impact {
                            impact_id: imp_id,
                            attacker,
                            def_navi,
                            base_x_fp: 60 << 8,
                            base_y_fp: -18 << 8,
                            elapsed: self.phase_tick - arrive,
                            missed,
                            guarded,
                        });
                    }
                }
            }
            NaviRomVfx::Obj10 { id, param } => {
                self.push_rom_obj10(
                    out, tables, attacker, def_navi, id, param, atk_ax, atk_ay, missed, guarded,
                    event_hits, event_dmg,
                );
            }
            NaviRomVfx::Obj4 { sub } => {
                let launch_t = self.contact_tick.saturating_sub(2);
                if self.phase_tick >= launch_t {
                    out.push(RomVfxEffect::Sprite {
                        cat: 2,
                        sub: 5,
                        pal: 0,
                        script: 0,
                        side: attacker,
                        x_fp: (-60i16 << 8).wrapping_add(atk_ax),
                        y_fp: atk_ay,
                        elapsed: self.phase_tick - launch_t,
                        behind_navi: false,
                        hold_last: false,
                    });
                }
                let imp_id = rom_obj4_impact(tables, sub);
                if self.phase_tick >= self.contact_tick {
                    out.push(RomVfxEffect::Impact {
                        impact_id: imp_id,
                        attacker,
                        def_navi,
                        base_x_fp: 60 << 8,
                        base_y_fp: -22 << 8,
                        elapsed: self.phase_tick - self.contact_tick,
                        missed,
                        guarded,
                    });
                }
            }
            NaviRomVfx::BeastClaw => {
                // BeastMan (`229`, `0x0801B324` `obj8[9]`): 3 claws using ROM `0x08146084` scripts `[0, 1, 2]` + `impact 131`.
                const FLIGHT: u32 = 16;
                for k in 0..3u32 {
                    let arrive = self.contact_tick + k * MULTI_HIT_STRIDE;
                    let launch_t = arrive.saturating_sub(FLIGHT);
                    if self.phase_tick >= launch_t && self.phase_tick < arrive {
                        let t = (self.phase_tick - launch_t) as i32;
                        let sx = i32::from((-60i16 << 8).wrapping_add(atk_ax));
                        let x_fp = (sx + (((60 << 8) - sx) * t) / FLIGHT as i32)
                            .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
                        let y_fp = ((-16 + (k as i32 - 1) * 10) << 8) as i16;
                        out.push(RomVfxEffect::Sprite {
                            cat: 2,
                            sub: 87,
                            pal: 0,
                            script: k as u8,
                            side: attacker,
                            x_fp,
                            y_fp,
                            elapsed: t as u32,
                            behind_navi: false,
                            hold_last: true,
                        });
                    }
                    if self.phase_tick >= arrive {
                        out.push(RomVfxEffect::Impact {
                            impact_id: 131,
                            attacker,
                            def_navi,
                            base_x_fp: 60 << 8,
                            base_y_fp: -20 << 8,
                            elapsed: self.phase_tick - arrive,
                            missed,
                            guarded,
                        });
                    }
                }
            }
        }
    }

    /// Minimum `contact_tick` required so long ROM impact scripts (e.g. WoodMan `impact 85` at tick 35,
    /// ElecMan `94` at 33, FreezeMan `87` at 31, NumberMan `obj6[20]` die at 91, SnakeMan `obj6[23]` at 33)
    /// start at tick >= 0 and hit right on `contact_tick`, even when `with_rom_vfx` was not called.
    fn rom_impact_min_contact_tick(&self, ev: Event, navis: [u8; 2]) -> u32 {
        let tables = self.rom_vfx.as_deref();
        let navi_plan_lead = |nid: u8, guarded: bool| -> u32 {
            match navi_rom_vfx_plan(nid) {
                NaviRomVfx::DirectImpact { impact_id, .. } => {
                    rom_impact_lead_ticks(tables, impact_id, guarded)
                }
                NaviRomVfx::Obj6 { id, param, .. } => {
                    let spec = rom_obj6_spec(id, param);
                    match spec.motion {
                        Obj6Motion::Stationary(_) => {
                            rom_impact_lead_ticks(tables, spec.impact_id, guarded)
                        }
                        Obj6Motion::NumberDie => {
                            let imp_lead = tables.map_or(10, |_| {
                                rom_impact_lead_ticks(tables, spec.impact_id, guarded)
                            });
                            81u32.saturating_add(imp_lead)
                        }
                        Obj6Motion::SproutThenFly {
                            sprout_ticks,
                            flight,
                            ..
                        } => sprout_ticks.saturating_add(flight),
                        _ => 0,
                    }
                }
                _ => 0,
            }
        };
        if let Action::Navi { side, outcome } = ev.action {
            if outcome == NaviOutcome::Paralyzed {
                return 0;
            }
            if outcome != NaviOutcome::Countered {
                return navi_plan_lead(navis[side as usize], outcome == NaviOutcome::Absorbed);
            }
        }
        let (chip_id, impact, foe_def) = match ev.action {
            Action::Program(a, imp) => (
                a.chip,
                Some(imp),
                ev.before.active_defense[other_side(a.side) as usize],
            ),
            Action::SlotAttack {
                side, chip, impact, ..
            }
            | Action::Defense {
                side, chip, impact, ..
            } => (
                chip,
                Some(impact),
                ev.before.active_defense[other_side(side) as usize],
            ),
            Action::Navi {
                side,
                outcome: NaviOutcome::Countered,
            } => {
                let foe = other_side(side);
                let Some(def) = ev.before.active_defense[foe as usize] else {
                    return 0;
                };
                (def, None, None)
            }
            _ => return 0,
        };
        let eff_chip = if matches!(impact, Some(Impact::Countered)) {
            let Some(def) = foe_def else { return 0 };
            def
        } else {
            chip_id
        };
        let guarded = matches!(
            impact,
            Some(Impact::Absorbed | Impact::DefenseHit { .. })
        );
        let (atk_act, atk_sub) = rom_chip_anim(&self.catalog, eff_chip);
        match atk_act {
            8 if (200..=248).contains(&eff_chip) => navi_plan_lead(eff_chip, guarded),
            9 => {
                let (o6_id, param) = rom_act9_obj6(tables, atk_sub);
                let spec = rom_obj6_spec(o6_id, param);
                if matches!(spec.motion, Obj6Motion::Stationary(_)) {
                    rom_impact_lead_ticks(tables, spec.impact_id, guarded)
                } else {
                    0
                }
            }
            _ => 0,
        }
    }

    /// Resolve the planned ROM impact timeline for `ev` (independent of current `phase_tick`).
    fn planned_rom_impact(&self, ev: Event, navis: [u8; 2]) -> Option<PlannedRomImpact> {
        let tables = self.rom_vfx.as_deref();
        let ev_hits = event_hit_count(ev);
        let ev_dmg = event_max_damage(ev);
        let single = |impact_id, start_tick, missed, guarded, owns_launch| PlannedRomImpact {
            impact_id,
            start_tick,
            missed,
            guarded,
            owns_launch,
            repeat_count: 1,
            repeat_stride: MULTI_HIT_STRIDE,
            extra_tail_ticks: 0,
            min_span_ticks: 0,
        };
        let plan_obj6 = |o6_id: u8, param: u8, count: u8, missed: bool, guarded: bool| {
            let spec = rom_obj6_spec(o6_id, param);
            let (start_t, extra_tail, min_span) = match spec.motion {
                Obj6Motion::Stationary(stages) => {
                    let tail = stages
                        .active
                        .map_or(0, |(_, _, extra)| extra)
                        .saturating_add(stages.dismiss.map_or(0, |(_, _, d)| d));
                    (
                        self.contact_tick
                            .saturating_sub(rom_impact_lead_ticks(tables, spec.impact_id, guarded)),
                        tail,
                        0,
                    )
                }
                Obj6Motion::NumberDie => (
                    self.contact_tick
                        .saturating_sub(rom_impact_lead_ticks(tables, spec.impact_id, guarded)),
                    0,
                    0,
                ),
                Obj6Motion::DiagonalDrop {
                    stick_stages: Some((_, land_dur, _, blink_dur)),
                    ..
                } => {
                    // Kunai landing & blink stages run concurrently with the impact script.
                    let stagger_span = u32::from(count.saturating_sub(1)) * 6;
                    (self.contact_tick, 0, stagger_span + land_dur + blink_dur)
                }
                _ => (self.contact_tick, 0, 0),
            };
            PlannedRomImpact {
                extra_tail_ticks: extra_tail,
                min_span_ticks: min_span,
                ..single(spec.impact_id, start_t, missed, guarded, false)
            }
        };
        let plan_obj10 = |o10_id: u8, param: u8, missed: bool, guarded: bool| {
            let spec = rom_obj10_spec(o10_id, param);
            let reps = if spec.repeat_impact_per_proj {
                resolve_obj10_volley(&spec, ev_hits, missed, guarded, ev_dmg)
            } else {
                1
            };
            let extra_tail = spec.caster_stages.map_or(0, |st| {
                st.active
                    .map_or(0, |(_, _, extra)| extra)
                    .saturating_add(st.dismiss.map_or(0, |(_, _, d)| d))
            });
            PlannedRomImpact {
                impact_id: spec.impact_id,
                start_tick: self.contact_tick,
                missed,
                guarded,
                owns_launch: false,
                repeat_count: reps,
                repeat_stride: MULTI_HIT_STRIDE,
                extra_tail_ticks: extra_tail,
                min_span_ticks: 0,
            }
        };
        let plan_navi = |nid: u8, missed: bool, guarded: bool| match navi_rom_vfx_plan(nid) {
            NaviRomVfx::DirectImpact {
                impact_id,
                owns_launch,
                ..
            } => {
                let lead = rom_impact_lead_ticks(tables, impact_id, guarded);
                single(
                    impact_id,
                    self.contact_tick.saturating_sub(lead),
                    missed,
                    guarded,
                    owns_launch,
                )
            }
            NaviRomVfx::Obj6 {
                id, param, count, ..
            } => plan_obj6(id, param, count, missed, guarded),
            NaviRomVfx::RingDual => PlannedRomImpact {
                impact_id: 62,
                start_tick: self.contact_tick,
                missed,
                guarded,
                owns_launch: false,
                repeat_count: 2,
                repeat_stride: MULTI_HIT_STRIDE,
                extra_tail_ticks: 0,
                min_span_ticks: 14,
            },
            NaviRomVfx::Obj10 { id, param } => plan_obj10(id, param, missed, guarded),
            NaviRomVfx::Obj4 { sub } => {
                single(rom_obj4_impact(tables, sub), self.contact_tick, missed, guarded, false)
            }
            NaviRomVfx::BeastClaw => PlannedRomImpact {
                impact_id: 131,
                start_tick: self.contact_tick,
                missed,
                guarded,
                owns_launch: false,
                repeat_count: 3,
                repeat_stride: MULTI_HIT_STRIDE,
                extra_tail_ticks: 0,
                min_span_ticks: 0,
            },
        };

        if let Action::Navi { side, outcome } = ev.action {
            if outcome == NaviOutcome::Paralyzed {
                return None;
            }
            if outcome != NaviOutcome::Countered {
                return Some(plan_navi(
                    navis[side as usize],
                    outcome == NaviOutcome::Miss,
                    outcome == NaviOutcome::Absorbed,
                ));
            }
        }
        let (_attacker, chip_id, impact, foe_def) = match ev.action {
            Action::Program(a, imp) => (
                a.side,
                a.chip,
                Some(imp),
                ev.before.active_defense[other_side(a.side) as usize],
            ),
            Action::SlotAttack {
                side, chip, impact, ..
            } => (
                side,
                chip,
                Some(impact),
                ev.before.active_defense[other_side(side) as usize],
            ),
            Action::Defense {
                side, chip, impact, ..
            } => (
                side,
                chip,
                Some(impact),
                ev.before.active_defense[other_side(side) as usize],
            ),
            Action::Navi {
                side,
                outcome: NaviOutcome::Countered,
            } => {
                let foe = other_side(side);
                (foe, ev.before.active_defense[foe as usize]?, None, None)
            }
            _ => return None,
        };
        if matches!(
            impact,
            Some(Impact::Paralyzed | Impact::FieldFailed | Impact::BuffFailed | Impact::BadMed)
        ) {
            return None;
        }
        let is_counter = matches!(impact, Some(Impact::Countered))
            || matches!(
                ev.action,
                Action::Navi {
                    outcome: NaviOutcome::Countered,
                    ..
                }
            );
        let (eff_chip, eff_impact) = if matches!(impact, Some(Impact::Countered)) {
            (foe_def?, None)
        } else {
            (chip_id, impact)
        };
        let missed = matches!(eff_impact, Some(Impact::Miss))
            || (is_counter && ev_dmg == 0);
        let guarded = matches!(
            eff_impact,
            Some(Impact::Absorbed | Impact::DefenseHit { .. })
        );
        if matches!(eff_impact, Some(Impact::DefenseSet | Impact::Barrier)) {
            return Some(single(58, GUARD_MARK_START, false, false, true));
        }
        let (atk_act, atk_sub) = rom_chip_anim(&self.catalog, eff_chip);
        match atk_act {
            0 if eff_chip == 38 => Some(single(
                30,
                self.contact_tick.saturating_sub(3),
                missed,
                guarded,
                true,
            )),
            1 => Some(single(1, self.contact_tick, missed, guarded, false)),
            2 => Some(single(
                rom_obj4_impact(tables, atk_sub),
                self.contact_tick,
                missed,
                guarded,
                false,
            )),
            3 if atk_sub <= 15 => Some(single(
                if guarded {
                    14
                } else {
                    rom_obj9_impact(tables, atk_sub)
                },
                self.contact_tick,
                missed,
                guarded,
                false,
            )),
            4 => Some(single(
                if guarded {
                    14
                } else {
                    rom_obj9_impact(tables, atk_sub)
                },
                self.contact_tick,
                missed,
                guarded,
                false,
            )),
            3 if (16..=18).contains(&atk_sub) => Some(single(
                rom_act3_impact(tables, atk_sub - 16),
                self.contact_tick.saturating_sub(4),
                missed,
                guarded,
                true,
            )),
            3 if (19..=24).contains(&atk_sub) => {
                let (o6_id, param) = rom_act3_obj6(tables, atk_sub - 19);
                Some(plan_obj6(o6_id, param, 1, missed, guarded))
            }
            5 => Some(single(
                rom_act5_impact(tables, atk_sub),
                self.contact_tick.saturating_sub(3),
                missed,
                guarded,
                true,
            )),
            6 => {
                let lead = match atk_sub {
                    0 | 19 => 20,
                    1 | 3..=5 => 14,
                    2 => 8,
                    9 => 45,
                    13..=18 => 25,
                    21 => 20,
                    _ => 4,
                };
                Some(single(
                    rom_act6_impact(tables, atk_sub),
                    self.contact_tick.saturating_sub(lead),
                    missed,
                    guarded,
                    true,
                ))
            }
            7 => Some(single(
                rom_act7_impact(tables, atk_sub),
                self.contact_tick.saturating_sub(3),
                missed,
                guarded,
                true,
            )),
            8 if (200..=248).contains(&eff_chip) => Some(plan_navi(eff_chip, missed, guarded)),
            9 => {
                let (o6_id, param) = rom_act9_obj6(tables, atk_sub);
                Some(plan_obj6(o6_id, param, 1, missed, guarded))
            }
            10 => {
                let (o6_id, param) = rom_act10_obj6(tables, atk_sub);
                Some(plan_obj6(o6_id, param, 1, missed, guarded))
            }
            11 => {
                let (o6_id, param) = rom_act11_obj6(tables);
                Some(plan_obj6(o6_id, param, 1, missed, guarded))
            }
            12 => {
                let (o10_id, param) = rom_act12_obj10(tables, atk_sub);
                Some(plan_obj10(o10_id, param, missed, guarded))
            }
            13 => {
                let (o10_id, param) = rom_act13_obj10(tables, atk_sub);
                Some(plan_obj10(o10_id, param, missed, guarded))
            }
            14 => Some(single(
                tables.and_then(|t| t.obj7_impact_id(48)).unwrap_or(136),
                self.contact_tick.saturating_sub(3),
                missed,
                guarded,
                true,
            )),
            _ => None,
        }
    }

    /// End tick (`last_rep_start + script_span + 14`) needed so longer / repeated ROM impact scripts
    /// finish cleanly before damage reports.
    fn rom_impact_end_tick(&self, ev: Event, navis: [u8; 2]) -> u32 {
        let Some(tables) = self.rom_vfx.as_deref() else {
            return 0;
        };
        let Some(plan) = self.planned_rom_impact(ev, navis) else {
            return 0;
        };
        let Some(steps) = tables.impact_scripts.get(usize::from(plan.impact_id)) else {
            return 0;
        };
        let mut t = 0u32;
        let mut last_active_end = 0u32;
        for step in steps {
            let step_end = t.saturating_add(u32::from(step.delay));
            if rom_impact_step_runs(step.flags, plan.missed, plan.guarded) {
                last_active_end = step_end;
            }
            t = step_end;
        }
        let base_span = if plan.extra_tail_ticks > 0 {
            t.saturating_add(plan.extra_tail_ticks)
        } else {
            last_active_end
        };
        let span = base_span.max(plan.min_span_ticks);
        let last_rep_start = plan
            .start_tick
            .saturating_add(plan.repeat_count.saturating_sub(1) * plan.repeat_stride);
        last_rep_start.saturating_add(span).saturating_add(10)
    }

    /// True when the planned ROM impact script owns the launch cue (e.g. Action 5 Sword SFX 129,
    /// Action 6/7/14, or elemental Navi impact scripts) so fallback `launch_sfx` does not duplicate it.
    fn rom_impact_owns_launch_sfx(&self, ev: Event, navis: [u8; 2]) -> bool {
        let Some(tables) = self.rom_vfx.as_deref() else {
            return false;
        };
        let Some(plan) = self.planned_rom_impact(ev, navis) else {
            return false;
        };
        if !plan.owns_launch {
            return false;
        }
        let Some(steps) = tables.impact_scripts.get(usize::from(plan.impact_id)) else {
            return false;
        };
        steps
            .iter()
            .any(|step| rom_impact_step_runs(step.flags, plan.missed, plan.guarded) && step.sfx != 0)
    }

    fn advance_rom_impact_sfx_cursor_silently(&mut self) {
        if self.rom_vfx.is_some() {
            self.rom_impact_sfx_cursor = self.phase_tick.max(1) as usize;
        }
    }

    /// Emit authentic per-step M4A SFX from `gBattleImpactScripts` when `rom_vfx` is attached.
    /// Returns `true` if the active `RomVfxEffect::Impact` owns hit/contact SFX cues for this event.
    fn emit_rom_impact_sfx(&mut self, ev: Event, navis: [u8; 2]) -> bool {
        if self.rom_vfx.is_none()
            || self.phase_tick >= self.report_start_tick
            || self.phase_tick >= self.step_duration
            || self.active_report_beat().is_some()
        {
            return false;
        }
        let Some(plan) = self.planned_rom_impact(ev, navis) else {
            return false;
        };
        let Some(tables) = self.rom_vfx.as_deref() else {
            return false;
        };
        let Some(steps) = tables.impact_scripts.get(usize::from(plan.impact_id)) else {
            return false;
        };
        let prev_tick = self.rom_impact_sfx_cursor as u32;
        let now = self.phase_tick;
        let mut any_sfx = false;
        for rep in 0..plan.repeat_count.max(1) {
            let rep_start = plan.start_tick.saturating_add(rep * plan.repeat_stride);
            let mut step_t = 0u32;
            for step in steps {
                let run = rom_impact_step_runs(step.flags, plan.missed, plan.guarded);
                if run && step.sfx != 0 {
                    any_sfx = true;
                    let fire_tick = rep_start.saturating_add(step_t);
                    let in_window = if prev_tick == 0 {
                        fire_tick <= now
                    } else {
                        fire_tick > prev_tick && fire_tick <= now
                    };
                    if in_window {
                        self.cues.push(AudioCue::Sfx(step.sfx));
                    }
                }
                step_t = step_t.saturating_add(u32::from(step.delay));
            }
        }
        self.rom_impact_sfx_cursor = now.max(1) as usize;
        any_sfx && now >= plan.start_tick
    }

    fn active_stage_vfx(&self, navi_ids: [u8; 2]) -> Vec<StageVfx> {
        let mut out = Vec::new();
        if self.active_report_beat().is_some() {
            return out;
        }
        // The KO already played at contact. Do not spawn a second explosion after the report.
        if self.phase != RunPhase::PlayingStep {
            return out;
        }

        let Some(ev) = self.current_event else {
            return out;
        };
        let hits = event_hit_count(ev);
        let dmg = event_max_damage(ev);

        match ev.action {
            Action::Program(a, impact) => {
                self.push_attack_vfx(
                    &mut out,
                    a.side,
                    a.chip,
                    Some(impact),
                    ev.before.active_defense[other_side(a.side) as usize],
                    hits,
                    dmg > 0,
                );
            }
            Action::SlotAttack {
                side, chip, impact, ..
            } => {
                self.push_attack_vfx(
                    &mut out,
                    side,
                    chip,
                    Some(impact),
                    ev.before.active_defense[other_side(side) as usize],
                    hits,
                    dmg > 0,
                );
            }
            Action::Defense {
                side, chip, impact, ..
            } => {
                self.push_attack_vfx(
                    &mut out,
                    side,
                    chip,
                    Some(impact),
                    ev.before.active_defense[other_side(side) as usize],
                    hits,
                    dmg > 0,
                );
            }
            Action::Navi { side, outcome } => {
                if outcome == NaviOutcome::Paralyzed {
                    return out;
                }
                let navi_id = navi_ids[side as usize];
                let foe = other_side(side);
                if outcome == NaviOutcome::Countered {
                    let def_chip = ev.before.active_defense[foe as usize];
                    let kind = counter_vfx_kind(def_chip);
                    out.push(StageVfx {
                        kind,
                        attacker: foe,
                        target: side,
                        elapsed: self.phase_tick,
                        contact: self.contact_tick,
                        hits: 1,
                        element: if matches!(kind, StageVfxKind::ElecStrike { .. }) { 4 } else { 0 },
                        connected: dmg > 0,
                    });
                } else {
                    let eff = self.catalog.get(navi_id).map_or(0, |c| c.effect_word);
                    let elem = effects::effective_element(eff);
                    let kind = navi_vfx_kind(navi_id, elem);
                    out.push(StageVfx {
                        kind,
                        attacker: side,
                        target: foe,
                        elapsed: self.phase_tick,
                        contact: self.contact_tick,
                        hits,
                        element: elem,
                        connected: outcome == NaviOutcome::Hit,
                    });
                    if outcome == NaviOutcome::Absorbed {
                        out.push(StageVfx {
                            kind: StageVfxKind::GuardFlash,
                            attacker: side,
                            target: foe,
                            elapsed: self.phase_tick,
                            contact: self.contact_tick,
                            hits: 1,
                            element: elem,
                            connected: true,
                        });
                    }
                }
            }
            _ => {}
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn push_attack_vfx(
        &self,
        out: &mut Vec<StageVfx>,
        attacker: Side,
        chip_id: u8,
        impact: Option<Impact>,
        foe_defense: Option<u8>,
        hits: u32,
        dealt_damage: bool,
    ) {
        if matches!(
            impact,
            Some(Impact::Paralyzed | Impact::FieldFailed | Impact::BuffFailed)
        ) {
            return;
        }
        let foe = other_side(attacker);
        let eff = self.catalog.get(chip_id).map_or(0, |c| c.effect_word);
        let elem = effects::effective_element(eff);

        // Self-targeted or opponent-targeted support, buff, recovery, and defense setup visuals.
        match impact {
            Some(Impact::Recover) => {
                out.push(StageVfx {
                    kind: StageVfxKind::HealAura { is_heal: true },
                    attacker,
                    target: attacker,
                    elapsed: self.phase_tick,
                    contact: self.contact_tick,
                    hits: 1,
                    element: 3,
                    connected: true,
                });
                return;
            }
            Some(Impact::BadMed) => {
                // AntiRecovery / BadMed backfires damage onto the caster rather than healing.
                out.push(StageVfx {
                    kind: StageVfxKind::ShockImpact,
                    attacker: foe,
                    target: attacker,
                    elapsed: self.phase_tick,
                    contact: self.contact_tick,
                    hits: 1,
                    element: 3,
                    connected: dealt_damage,
                });
                return;
            }
            Some(Impact::Gauge { side, .. } | Impact::Evasion { side, .. }) => {
                out.push(StageVfx {
                    kind: if side == attacker {
                        StageVfxKind::HealAura { is_heal: false }
                    } else {
                        StageVfxKind::LockOnReticle
                    },
                    attacker,
                    target: side,
                    elapsed: self.phase_tick,
                    contact: self.contact_tick,
                    hits: 1,
                    element: elem,
                    connected: true,
                });
                return;
            }
            Some(Impact::Buff { .. } | Impact::Field(_)) => {
                out.push(StageVfx {
                    kind: StageVfxKind::HealAura { is_heal: false },
                    attacker,
                    target: attacker,
                    elapsed: self.phase_tick,
                    contact: self.contact_tick,
                    hits: 1,
                    element: elem,
                    connected: true,
                });
                return;
            }
            Some(Impact::Barrier | Impact::DefenseSet) => {
                // Invis/Shadow/DropDown/PopUp show the iconic target lock-on reticle on self (`01:18`),
                // while Barriers/Auras pulse a crisp expanding guard flash.
                let is_invis = matches!(eff, 0x0280 | 0x0281 | 0x03A4);
                out.push(StageVfx {
                    kind: if is_invis {
                        StageVfxKind::LockOnReticle
                    } else {
                        StageVfxKind::GuardFlash
                    },
                    attacker,
                    target: attacker,
                    elapsed: self.phase_tick,
                    contact: 6,
                    hits: 1,
                    element: elem,
                    connected: true,
                });
                return;
            }
            Some(Impact::Deleted { .. } | Impact::Jealousy { .. } | Impact::MindControl) => {
                out.push(StageVfx {
                    kind: StageVfxKind::LockOnReticle,
                    attacker,
                    target: foe,
                    elapsed: self.phase_tick,
                    contact: self.contact_tick,
                    hits: 1,
                    element: 0,
                    connected: true,
                });
                return;
            }
            Some(Impact::Countered) => {
                let kind = counter_vfx_kind(foe_defense);
                out.push(StageVfx {
                    kind,
                    attacker: foe,
                    target: attacker,
                    elapsed: self.phase_tick,
                    contact: self.contact_tick,
                    hits: 1,
                    element: if matches!(kind, StageVfxKind::ElecStrike { .. }) { 4 } else { 0 },
                    connected: dealt_damage,
                });
                return;
            }
            _ => {}
        }

        let kind = classify_chip_vfx(chip_id, eff, elem);
        let connected = dealt_damage
            || matches!(
                impact,
                Some(Impact::DefenseHit { .. } | Impact::Wind { blown: true })
            );
        out.push(StageVfx {
            kind,
            attacker,
            target: foe,
            elapsed: self.phase_tick,
            contact: self.contact_tick,
            hits,
            element: elem,
            connected,
        });

        if matches!(
            impact,
            Some(Impact::Absorbed | Impact::DefenseHit { .. })
        ) {
            out.push(StageVfx {
                kind: StageVfxKind::GuardFlash,
                attacker,
                target: foe,
                elapsed: self.phase_tick,
                contact: self.contact_tick,
                hits: 1,
                element: elem,
                connected: true,
            });
        }
    }

    fn active_banner(&self) -> Option<BannerOverlay> {
        match self.phase {
            RunPhase::Opening if self.phase_tick < OPENING_BANNER_TICKS => Some(BannerOverlay {
                kind: BannerKind::BattleStart,
                elapsed: self.phase_tick,
                duration: OPENING_BANNER_TICKS,
            }),
            RunPhase::Opening | RunPhase::PlayingStep => {
                let elapsed = self.selection_tick()?.checked_sub(TURN_BANNER_START)?;
                (elapsed < TURN_BANNER_TICKS).then_some(BannerOverlay {
                    kind: if self.battle.state().turn >= 10 {
                        BannerKind::FinalTurn
                    } else {
                        BannerKind::TurnStart
                    },
                    elapsed,
                    duration: TURN_BANNER_TICKS,
                })
            }
            RunPhase::Finished(Stop::KnockedOut(loser)) => {
                if (KO_LOGOUT_START..KO_RESULT_START).contains(&self.phase_tick) {
                    Some(BannerOverlay {
                        kind: BannerKind::NetNaviLogout,
                        elapsed: self.phase_tick - KO_LOGOUT_START,
                        duration: KO_LOGOUT_TICKS,
                    })
                } else if (KO_RESULT_START..KO_RESULT_START + BANNER_OUTRO_TICKS).contains(&self.phase_tick) {
                    Some(BannerOverlay {
                        kind: if loser == Side::Right {
                            BannerKind::Win
                        } else {
                            BannerKind::Lose
                        },
                        elapsed: self.phase_tick - KO_RESULT_START,
                        duration: BANNER_OUTRO_TICKS,
                    })
                } else {
                    None
                }
            }
            RunPhase::Finished(Stop::Decided(d)) => {
                if self.phase_tick < 70 {
                    Some(BannerOverlay {
                        kind: BannerKind::TimeUp,
                        elapsed: self.phase_tick,
                        duration: 70,
                    })
                } else if (result_tick(d.reason)..result_tick(d.reason) + BANNER_OUTRO_TICKS)
                    .contains(&self.phase_tick)
                {
                    Some(BannerOverlay {
                        kind: if d.winner == Side::Left {
                            BannerKind::Win
                        } else {
                            BannerKind::Lose
                        },
                        elapsed: self.phase_tick - result_tick(d.reason),
                        duration: BANNER_OUTRO_TICKS,
                    })
                } else {
                    None
                }
            }
            RunPhase::Finished(_) => None,
        }
    }

    fn colored_name(&self, side: Side, id: u8) -> String {
        let name = self.chip_name(id);
        // Authentic GBA: Left (P1 / red panels) uses BG_PAL[13] red ink (`\x03`),
        // Right (P2 / blue panels) uses BG_PAL[14] blue ink (`\x01`).
        let tag = if side == Side::Left { '\x03' } else { '\x01' };
        format!("{tag}{name}\x02")
    }

    fn chip_name(&self, id: u8) -> String {
        let Some(chip) = self.catalog.get(id) else {
            return format!("#{id}");
        };
        match self.lang {
            Lang::ZhHans => chip.display_name().to_string(),
            Lang::Native => chip.name.clone(),
        }
    }

    fn side_label(&self, side: Side) -> &'static str {
        match (self.lang, self.region, side) {
            (Lang::ZhHans, _, Side::Left) if self.pvp => "P1",
            (Lang::ZhHans, _, Side::Right) if self.pvp => "P2",
            (Lang::ZhHans, _, Side::Left) => "我方",
            (Lang::ZhHans, _, Side::Right) => "对手",
            (Lang::Native, Region::Japan, Side::Left) => "Ｐ１",
            (Lang::Native, Region::Japan, Side::Right) => "Ｐ２",
            (Lang::Native, Region::Us, Side::Left) => "P1",
            (Lang::Native, Region::Us, Side::Right) => "P2",
        }
    }

    fn stage_name(&self, stage: u8) -> &'static str {
        match (self.lang, self.region, stage) {
            (Lang::ZhHans, _, 0) => "普通场地",
            (Lang::ZhHans, _, 1) => "岩浆场地",
            (Lang::ZhHans, _, 2) => "冰面场地",
            (Lang::ZhHans, _, 3) => "草地场地",
            (Lang::ZhHans, _, 4) => "铝地场地",
            (Lang::ZhHans, _, 5) => "空洞场地",
            (Lang::ZhHans, _, _) => "毒地场地",
            (Lang::Native, Region::Japan, 0) => "ノーマル",
            (Lang::Native, Region::Japan, 1) => "マグマ",
            (Lang::Native, Region::Japan, 2) => "アイス",
            (Lang::Native, Region::Japan, 3) => "クサムラ",
            (Lang::Native, Region::Japan, 4) => "メタル",
            (Lang::Native, Region::Japan, 5) => "アナ",
            (Lang::Native, Region::Japan, _) => "ドクヌマ",
            (Lang::Native, Region::Us, 0) => "Normal",
            (Lang::Native, Region::Us, 1) => "Lava",
            (Lang::Native, Region::Us, 2) => "Ice",
            (Lang::Native, Region::Us, 3) => "Grass",
            (Lang::Native, Region::Us, 4) => "Metal",
            (Lang::Native, Region::Us, 5) => "Hole",
            (Lang::Native, Region::Us, _) => "Poison",
        }
    }

    fn format_dialog(&self, pending: bool, shown: &saito_gp_battle::State) -> (Portrait, String) {
        let ids = self.battle.decks().map(|d| d.slots()[0]);
        match self.phase {
            RunPhase::Opening => {
                // Clean unobstructed arena while `BATTLE START!` banner flies across.
                return (Portrait::None, String::new());
            }
            RunPhase::Finished(stop) => match stop {
                Stop::KnockedOut(loser) => {
                    let loser_id = ids[loser as usize];
                    let loser_max_hp = self.catalog.get(loser_id).map_or(500, |c| c.hp);
                    let lname = self.colored_name(loser, loser_id);
                    let fx = CardFx::Static;
                    let text = match (self.lang, self.region) {
                        (Lang::ZhHans, _) => {
                            format!("\x03致命一击！！\x02\n{lname} 登出对战场地！")
                        }
                        (Lang::Native, Region::Japan) => format!(
                            "クリティカルダメージ!!\n{lname}は\nバトルフィールドからログアウト!"
                        ),
                        (Lang::Native, Region::Us) => {
                            format!("Critical damage!\n{lname} has\nlogged out!")
                        }
                    };
                    return (
                        Portrait::Card {
                            side: loser,
                            chip_id: loser_id,
                            hp: self.displayed_hp[loser as usize],
                            max_hp: loser_max_hp,
                            fx,
                        },
                        text,
                    );
                }
                Stop::Decided(d) => {
                    if self.phase_tick < 70 {
                        return (Portrait::None, String::new());
                    }
                    let page = if self.phase_tick >= result_tick(d.reason) {
                        4
                    } else {
                        (self.phase_tick - 70) / JUDGE_PAGE_TICKS
                    };
                    return self.decision_line(d, page);
                }
                _ => return (Portrait::MrProg, "战斗结束".into()),
            },
            RunPhase::PlayingStep => {}
        }

        let Some(ev) = self.current_event else {
            return (Portrait::MrProg, String::new());
        };
        if let Some((beat, local)) = self.active_report_beat() {
            return self.format_report_beat(beat, local, ids, shown);
        }
        let dmg = |side: Side| {
            let foe = other_side(side) as usize;
            i32::from(ev.before.health.navis[foe]) - i32::from(ev.after.health.navis[foe])
        };

        let slot_hp = |side: Side, slot: usize| -> u16 {
            let i = side as usize;
            if slot == 0 {
                self.displayed_hp[i]
            } else if slot == exegp_compat::R {
                if side == Side::Left {
                    shown.player_socket_hp[0]
                } else {
                    shown.opponent_socket_hp[0]
                }
            } else if slot == exegp_compat::L {
                if side == Side::Left {
                    shown.player_socket_hp[1]
                } else {
                    shown.opponent_socket_hp[1]
                }
            } else if let Some(pos) = shown.paths[i].iter().position(|&s| s == slot) {
                shown.health.programs[i][pos]
            } else {
                self.battle.decks()[i]
                    .slots()
                    .get(slot)
                    .and_then(|&id| self.catalog.get(id))
                    .map_or(0, |c| c.hp)
            }
        };

        let transition_fx = |red_hit: bool| -> CardFx {
            if self.settled_seek {
                return CardFx::Normal;
            }
            if red_hit
                && !pending
                && self.phase_tick < self.contact_tick.saturating_add(10)
            {
                CardFx::RedFlash
            } else if self.card_tick < CARD_SETTLE_TICKS {
                // Brief dark-to-bright card reveal on swap.
                let l = 70 + ((self.card_tick * 185) / CARD_SETTLE_TICKS) as u8;
                CardFx::Dim(l)
            } else if self.phase_tick.saturating_add(6) >= self.step_duration {
                // Authentic GBA fade-to-dark before next card swaps in.
                let rem = self.step_duration.saturating_sub(self.phase_tick);
                CardFx::Dim(55 + (rem * 32).min(200) as u8)
            } else {
                CardFx::Normal
            }
        };

        let card_portrait = |side: Side, slot: usize, chip_id: u8, fx: CardFx| -> Portrait {
            let max_hp = self.catalog.get(chip_id).map_or(100, |c| c.hp);
            let hp = slot_hp(side, slot);
            Portrait::Card {
                side,
                chip_id,
                hp,
                max_hp,
                fx,
            }
        };

        // On successful Delete / Jealousy after contact, switch the card window to the
        // DEFENDER's deleted chip with ROM CRT static ONLY when deferred `ChipDeleted`
        // report beats will not already display the deletion static cleanly right after.
        let has_deferred_delete_beat = !self.settled_seek
            && self
                .report_beats
                .iter()
                .any(|b| matches!(b, ReportBeat::ChipDeleted { .. }));
        let has_deferred_report = !self.settled_seek && !self.report_beats.is_empty();
        let deleted_target_card = |attacker: Side, impact: Impact| -> Option<Portrait> {
            if pending || has_deferred_delete_beat {
                return None;
            }
            let foe = other_side(attacker);
            let foe_slots = self.battle.decks()[foe as usize].slots();
            match impact {
                Impact::Deleted { slot: Some(s) } => {
                    let chip_id = *foe_slots.get(s).filter(|&&id| id != 0)?;
                    let max_hp = self.catalog.get(chip_id).map_or(100, |c| c.hp);
                    Some(Portrait::Card {
                        side: foe,
                        chip_id,
                        hp: 0,
                        max_hp,
                        fx: CardFx::Static,
                    })
                }
                Impact::Jealousy { destroyed: 1.. } => {
                    let (before_sock, after_sock) = if foe == Side::Left {
                        (ev.before.player_socket_hp, ev.after.player_socket_hp)
                    } else {
                        (ev.before.opponent_socket_hp, ev.after.opponent_socket_hp)
                    };
                    let chip_id = [exegp_compat::R, exegp_compat::L]
                        .into_iter()
                        .enumerate()
                        .find_map(|(k, s)| {
                            (before_sock[k] > 0 && after_sock[k] == 0)
                                .then(|| foe_slots.get(s).copied().filter(|&id| id != 0))
                                .flatten()
                        })
                        .or_else(|| {
                            [exegp_compat::R, exegp_compat::L]
                                .into_iter()
                                .find_map(|s| foe_slots.get(s).copied().filter(|&id| id != 0))
                        })?;
                    let max_hp = self.catalog.get(chip_id).map_or(100, |c| c.hp);
                    Some(Portrait::Card {
                        side: foe,
                        chip_id,
                        hp: 0,
                        max_hp,
                        fx: CardFx::Static,
                    })
                }
                _ => None,
            }
        };

        match ev.action {
            Action::Program(a, impact) => {
                let self_hit = matches!(impact, Impact::BadMed | Impact::Countered);
                let line1 = self.program_line(a.side, a.chip, impact);
                // When post-hit report beats will present Navi/Chip damage & Guard breaks cleanly,
                // keep the attack window focused on the concise launch line (matching GBA).
                let line2 = if pending || has_deferred_report || impact == Impact::Paralyzed {
                    String::new()
                } else {
                    self.impact_text(impact, dmg(a.side))
                };
                let msg = if line2.is_empty() {
                    line1
                } else {
                    format!("{line1}\n{line2}")
                };
                let portrait = deleted_target_card(a.side, impact).unwrap_or_else(|| {
                    card_portrait(a.side, a.slot, a.chip, transition_fx(self_hit))
                });
                (portrait, msg)
            }
            Action::SlotAttack {
                side,
                slot,
                chip,
                impact,
            } => {
                let self_hit = matches!(impact, Impact::BadMed | Impact::Countered);
                let line1 = self.program_line(side, chip, impact);
                let line2 = if pending || has_deferred_report || impact == Impact::Paralyzed {
                    String::new()
                } else {
                    self.impact_text(impact, dmg(side))
                };
                let msg = if line2.is_empty() {
                    line1
                } else {
                    format!("{line1}\n{line2}")
                };
                let deck_slot = match slot {
                    Socket::R => exegp_compat::R,
                    Socket::L => exegp_compat::L,
                };
                let portrait = deleted_target_card(side, impact).unwrap_or_else(|| {
                    card_portrait(side, deck_slot, chip, transition_fx(self_hit))
                });
                (portrait, msg)
            }
            Action::Defense {
                side,
                slot,
                chip,
                impact,
            } => {
                let cname = self.colored_name(side, chip);
                let line1 = match self.lang {
                    Lang::ZhHans => format!("{cname} 触发！"),
                    Lang::Native => format!("{cname}!"),
                };
                let line2 = if pending || has_deferred_report {
                    String::new()
                } else {
                    self.impact_text(impact, dmg(side))
                };
                let msg = if line2.is_empty() {
                    line1
                } else {
                    format!("{line1}\n{line2}")
                };
                (
                    card_portrait(side, slot, chip, transition_fx(false)),
                    msg,
                )
            }
            Action::Navi { side, outcome } => {
                let nname = self.navi_name(side);
                let attack = self.move_name(side);
                let line1 = if outcome == NaviOutcome::Paralyzed {
                    self.stunned_line(side)
                } else {
                    match (self.lang, self.region) {
                        (Lang::ZhHans, _) => format!("{nname}的\n{attack}！"),
                        (Lang::Native, Region::Japan) => format!("{nname}の\n{attack}!"),
                        (Lang::Native, Region::Us) => format!("It's {nname}'s\n{attack}!"),
                    }
                };
                let line2 = if pending || has_deferred_report || outcome == NaviOutcome::Paralyzed {
                    String::new()
                } else {
                    match (self.lang, outcome) {
                        (Lang::ZhHans, NaviOutcome::Hit) => format!("造成 {} 点伤害！", dmg(side)),
                        (Lang::ZhHans, NaviOutcome::Miss) => "攻击落空了！".into(),
                        (Lang::ZhHans, NaviOutcome::Absorbed) => "被对方的防御挡下了！".into(),
                        (Lang::ZhHans, NaviOutcome::Paralyzed) => "麻痹无法行动！".into(),
                        (Lang::ZhHans, NaviOutcome::Countered) => "触发了对方反击！".into(),
                        (Lang::Native, NaviOutcome::Hit) => format!("{} DMG!", dmg(side)),
                        (Lang::Native, NaviOutcome::Miss) => "MISS!".into(),
                        (Lang::Native, NaviOutcome::Absorbed) => "GUARDED!".into(),
                        (Lang::Native, NaviOutcome::Paralyzed) => "PARALYZED!".into(),
                        (Lang::Native, NaviOutcome::Countered) => "COUNTERED!".into(),
                    }
                };
                let msg = if line2.is_empty() {
                    line1
                } else {
                    format!("{line1}\n{line2}")
                };
                let countered = outcome == NaviOutcome::Countered;
                (
                    card_portrait(side, 0, ids[side as usize], transition_fx(countered)),
                    msg,
                )
            }
            Action::SlotIn { side, slot, .. } => {
                let timeline = self.slot_in().unwrap();
                if self.phase_tick < timeline.cue_tick() {
                    return self.operator_line(timeline);
                }
                if !timeline.success || self.phase_tick < timeline.report() {
                    return (Portrait::None, String::new());
                }
                let index = if slot == Socket::R { exegp_compat::R } else { exegp_compat::L };
                let chip = self.decks[side as usize].slots()[index];
                let c = self.colored_name(side, chip);
                let n = self.navi_name(side);
                let text = match (self.lang, self.region) {
                    (Lang::ZhHans, _) => format!("{c}芯片\n插入了{n}的\n程序卡组！"),
                    (Lang::Native, Region::Japan) => format!("{n}のデッキに\n{c}チップが\n組みこまれた!"),
                    (Lang::Native, Region::Us) => format!("{c} chip\nplaced in\n{n}'s box!!"),
                };
                (card_portrait(side, index, chip, CardFx::Normal), text)
            }
            Action::Field if ev.before.health != ev.after.health => {
                self.field_line(ev.before.stage)
            }
            Action::Field => (Portrait::None, String::new()),
            // No extra SP or verdict page before the next deck or TIME UP.
            Action::Restore | Action::Selection | Action::Decision(_) => {
                (Portrait::None, String::new())
            }
        }
    }

    fn format_report_beat(
        &self,
        beat: ReportBeat,
        local: u32,
        navi_ids: [u8; 2],
        shown: &saito_gp_battle::State,
    ) -> (Portrait, String) {
        match beat {
            ReportBeat::Reply(reply) => self.reply_line(reply, local, beat.text_start(local)),
            ReportBeat::NaviDamage {
                side,
                navi_id,
                max_hp,
                before_hp,
                after_hp,
            } => {
                let text_start = beat.text_start(local);
                let (hp, bar_max_hp) = if local < NAVI_DRAIN_START {
                    (before_hp, max_hp)
                } else if local >= text_start {
                    (after_hp, max_hp)
                } else {
                    let lost = 1 + (local - NAVI_DRAIN_START) / HP_SEGMENT_TICKS;
                    let lit = card_hp_ticks(before_hp, max_hp).saturating_sub(lost);
                    (lit as u16, 24)
                };
                let fx = if after_hp == 0 && local + 4 >= beat.duration() {
                    CardFx::Static
                } else if local < NAVI_DRAIN_START {
                    CardFx::Dim(80 + (local * 44).min(175) as u8)
                } else if local < text_start {
                    if ((local - NAVI_DRAIN_START) / 4).is_multiple_of(2) {
                        CardFx::RedFlash
                    } else {
                        CardFx::Normal
                    }
                } else {
                    CardFx::Normal
                };
                let dmg = self.current_event.map_or(0, |ev| event_navi_damage(ev, side))
                    .max(before_hp.saturating_sub(after_hp));
                let msg = if local < text_start {
                    String::new()
                } else {
                    let nname = self.colored_name(side, navi_id);
                    match (self.lang, self.region) {
                        (Lang::ZhHans, _) => format!("{nname} 受到了\n{dmg} 点伤害！！"),
                        (Lang::Native, Region::Japan) => format!("{nname}は\n{dmg}のダメージ！！"),
                        (Lang::Native, Region::Us) => format!("{nname} received\n{dmg} damage!"),
                    }
                };
                (
                    Portrait::Card {
                        side,
                        chip_id: navi_id,
                        hp,
                        max_hp: bar_max_hp,
                        fx,
                    },
                    msg,
                )
            }
            ReportBeat::DeckSplashIntro {
                attacker,
                slot,
                chip_id,
            } => {
                let i = attacker as usize;
                let max_hp = self.catalog.get(chip_id).map_or(100, |c| c.hp);
                let hp = if slot == 0 {
                    self.displayed_hp[i]
                } else if slot == exegp_compat::R {
                    if attacker == Side::Left {
                        shown.player_socket_hp[0]
                    } else {
                        shown.opponent_socket_hp[0]
                    }
                } else if slot == exegp_compat::L {
                    if attacker == Side::Left {
                        shown.player_socket_hp[1]
                    } else {
                        shown.opponent_socket_hp[1]
                    }
                } else if let Some(pos) = shown.paths[i].iter().position(|&s| s == slot) {
                    shown.health.programs[i][pos]
                } else {
                    max_hp
                };
                let fx = if local < 4 {
                    CardFx::Dim(90 + (local * 40).min(165) as u8)
                } else {
                    CardFx::Normal
                };
                let nname = self.colored_name(attacker, navi_ids[i]);
                let cname = if slot == 0 {
                    self.move_name(attacker)
                } else {
                    self.colored_name(attacker, chip_id)
                };
                let msg = match (self.lang, self.region) {
                    (Lang::ZhHans, _) => format!("{nname}的{cname}\n攻击了程序卡组！"),
                    (Lang::Native, Region::Japan) => {
                        format!("{nname}の\n{cname}が\nプログラムデッキを攻撃！")
                    }
                    (Lang::Native, Region::Us) => format!("{nname}'s\n{cname}\nattacked deck!"),
                };
                (
                    Portrait::Card {
                        side: attacker,
                        chip_id,
                        hp,
                        max_hp,
                        fx,
                    },
                    msg,
                )
            }
            ReportBeat::ChipDamage {
                side,
                chip_id,
                max_hp,
                before_hp,
                after_hp,
                ..
            } => {
                // Authentic GBA "掉血动画" (`A89J 0x0800F74C`): card flashes crimson while
                // the 24-tick green Chip HP bar drops 1 segment every 3 frames (box stays blank).
                let text_start = beat.text_start(local);
                let (hp, bar_max_hp) = if local < CHIP_DRAIN_START {
                    (before_hp, max_hp)
                } else if local >= text_start {
                    (after_hp, max_hp)
                } else {
                    let lost = 1 + (local - CHIP_DRAIN_START) / HP_SEGMENT_TICKS;
                    let lit = card_hp_ticks(before_hp, max_hp).saturating_sub(lost);
                    (lit as u16, 24)
                };
                let fx = if local < CHIP_DRAIN_START {
                    CardFx::Dim(72 + (local * 30).min(183) as u8)
                } else if local < text_start {
                    if ((local - CHIP_DRAIN_START) / 4).is_multiple_of(2) {
                        CardFx::RedFlash
                    } else {
                        CardFx::Normal
                    }
                } else {
                    CardFx::Normal
                };
                let dmg = before_hp.saturating_sub(after_hp);
                let msg = if local < text_start {
                    String::new()
                } else {
                    let owner = self.colored_name(side, navi_ids[side as usize]);
                    let cname = self.colored_name(side, chip_id);
                    match (self.lang, self.region) {
                        (Lang::ZhHans, _) => {
                            format!("{owner}的\n{cname}芯片\n受到了 {dmg} 点伤害！")
                        }
                        (Lang::Native, Region::Japan) => {
                            format!("{owner}の\n{cname}チップは\n{dmg}のダメージ！")
                        }
                        (Lang::Native, Region::Us) => {
                            format!("{owner}'s\n{cname} chip got\n{dmg} damage!")
                        }
                    }
                };
                (
                    Portrait::Card {
                        side,
                        chip_id,
                        hp,
                        max_hp: bar_max_hp,
                        fx,
                    },
                    msg,
                )
            }
            ReportBeat::ChipDeleted { side, chip_id, .. } => {
                let max_hp = self.catalog.get(chip_id).map_or(100, |c| c.hp);
                let cname = self.colored_name(side, chip_id);
                let msg = match (self.lang, self.region) {
                    (Lang::ZhHans, _) => format!("{cname}芯片\n从程序卡组中被删除！"),
                    (Lang::Native, Region::Japan) => {
                        format!("{cname}チップは\nプログラムデッキから デリート！")
                    }
                    (Lang::Native, Region::Us) => {
                        format!("{cname} chip\ndeleted from\nbattle deck!")
                    }
                };
                (
                    Portrait::Card {
                        side,
                        chip_id,
                        hp: 0,
                        max_hp,
                        fx: CardFx::Static,
                    },
                    msg,
                )
            }
            ReportBeat::GuardBroken {
                side,
                chip_id,
                expired,
            } => {
                let max_hp = self.catalog.get(chip_id).map_or(100, |c| c.hp);
                let owner = self.colored_name(side, navi_ids[side as usize]);
                let cname = self.colored_name(side, chip_id);
                if local < GUARD_STATIC_TICK {
                    let msg = match (self.lang, self.region) {
                        (Lang::ZhHans, _) if expired => format!("{cname}的效果结束了！"),
                        (Lang::Native, Region::Japan) if expired => {
                            format!("{cname}の\nコウカが きれた")
                        }
                        (Lang::Native, Region::Us) if expired => {
                            format!("{cname}'s\neffect ended!")
                        }
                        (Lang::ZhHans, _) => format!("{cname} 碎裂了！"),
                        (Lang::Native, Region::Japan) => format!("{cname}はくだけちった！"),
                        (Lang::Native, Region::Us) => format!("{cname} shattered!"),
                    };
                    (
                        Portrait::Card {
                            side,
                            chip_id,
                            hp: 0,
                            max_hp,
                            fx: CardFx::Normal,
                        },
                        msg,
                    )
                } else {
                    let msg = match (self.lang, self.region) {
                        (Lang::ZhHans, _) => format!("{owner}的防御槽\n战斗芯片已卸除！"),
                        (Lang::Native, Region::Japan) => {
                            format!("{owner}のガードボックス\nからバトルチップが はずれた！")
                        }
                        (Lang::Native, Region::Us) => {
                            format!("Chip taken from\n{owner}'s box!")
                        }
                    };
                    (
                        Portrait::Card {
                            side,
                            chip_id,
                            hp: 0,
                            max_hp,
                            fx: CardFx::Static,
                        },
                        msg,
                    )
                }
            }
        }
    }

    fn impact_text(&self, impact: Impact, dmg: i32) -> String {
        match (self.lang, impact) {
            (Lang::ZhHans, Impact::Miss) => "攻击未命中！".into(),
            (_, Impact::Blocked) => String::new(), // Separate same-card failure page.
            (Lang::ZhHans, Impact::Barrier) => "展开防护罩！".into(),
            (Lang::ZhHans, Impact::DefenseSet) => "部署防御/陷阱！".into(),
            (Lang::ZhHans, Impact::Absorbed) => "被防御挡下了！".into(),
            (Lang::ZhHans, Impact::DefenseHit { destroyed: true }) => "击破了对方防御！".into(),
            (Lang::ZhHans, Impact::DefenseHit { destroyed: false }) => "削弱了对方防御！".into(),
            (Lang::ZhHans, Impact::Countered) => "触发了对方反击！".into(),
            (Lang::ZhHans, Impact::Paralyzed) => "麻痹无法行动！".into(),
            (Lang::ZhHans, Impact::Recover) => "回复了 HP！".into(),
            (Lang::ZhHans, Impact::BadMed) => "劣质药品反噬！".into(),
            (Lang::ZhHans, Impact::Field(dest)) => {
                format!("场地变为{}！", self.stage_name(dest))
            }
            (Lang::ZhHans, Impact::FieldFailed) => "当前场地无法发动！".into(),
            (Lang::ZhHans, Impact::Buff { delta, .. }) => format!("攻击力 +{delta}！"),
            (Lang::ZhHans, Impact::BuffFailed) => "没有可强化目标！".into(),
            (Lang::ZhHans, Impact::Gauge { delta, .. }) => format!("Slot-In 量表 {delta:+}%！"),
            (Lang::ZhHans, Impact::Evasion { delta, .. }) => format!("闪避调整 {delta:+}！"),
            (Lang::ZhHans, Impact::Wind { blown: true }) => "吹散了对方防御！".into(),
            (Lang::ZhHans, Impact::Wind { blown: false }) => "调整了命中与闪避！".into(),
            (Lang::ZhHans, Impact::Deleted { slot: Some(s) }) => {
                format!("\x03删除了对方 {s:02} 槽！\x02")
            }
            (Lang::ZhHans, Impact::Deleted { slot: None }) => "删除未命中！".into(),
            (Lang::ZhHans, Impact::Jealousy { destroyed }) => {
                format!("\x03删除对方 {destroyed} 枚插槽芯片！\x02")
            }
            (Lang::ZhHans, Impact::MindControl) => "锁定对方下回合路径！".into(),
            (Lang::ZhHans, Impact::Multi(hits)) => format!("{hits} 连击，造成 {dmg} 点伤害！"),
            (Lang::ZhHans, _) if dmg > 0 => format!("命中！造成 {dmg} 点伤害！"),
            (Lang::ZhHans, _) => "命中！".into(),
            (Lang::Native, Impact::Miss) => "MISS!".into(),
            (Lang::Native, Impact::Absorbed) => "GUARDED!".into(),
            (Lang::Native, Impact::Barrier) => "BARRIER!".into(),
            (Lang::Native, Impact::Recover) => "RECOVER!".into(),
            (Lang::Native, _) if dmg > 0 => format!("{dmg} DAMAGE!"),
            (Lang::Native, _) => "OK!".into(),
        }
    }
}

/// Fast headless simulation of a GP replay returning total logical steps, turn start indices,
/// and final KO/Decision outcome without rendering any pixels.
pub fn summarize_replay(
    catalog: &Catalog,
    decks: [Deck; 2],
    seed: u16,
    stage: u8,
    pvp: bool,
    inputs: &[ReplayInput],
) -> Result<ReplaySummary, Error> {
    let mut sorted = inputs.to_vec();
    sorted.sort_by_key(|i| i.step);
    let mut battle = if pvp {
        Battle::preview_pvp(catalog, decks, seed, stage)?
    } else {
        Battle::preview(catalog, decks, seed, stage)?
    };
    let mut step = 0u32;
    let mut cursor = 0usize;
    let mut selection = false;
    let mut turn_starts = vec![0u32];
    let mut last_turn = battle.state().turn;
    let mut stop = None;
    const MAX_STEPS: u32 = 1024;

    while step < MAX_STEPS {
        let mut fired = false;
        while let Some(&inp) = sorted.get(cursor) {
            if inp.step < step {
                cursor += 1;
                continue;
            }
            if inp.step == step {
                cursor += 1;
                let Some(slot) = inp.socket else {
                    if selection {
                        battle.redraw_path(inp.side);
                    }
                    continue;
                };
                if battle.can_press_side(inp.side, slot)
                    && battle.press_side(inp.side, slot).is_ok()
                {
                    step += 1;
                    selection = false;
                    fired = true;
                }
            }
            break;
        }
        if !fired {
            match battle.advance() {
                Ok(event) => {
                    selection = event.action == Action::Selection;
                    step += 1;
                }
                Err(s) => {
                    step += 1;
                    stop = Some(s);
                    break;
                }
            }
        }
        let cur_turn = battle.state().turn;
        if cur_turn > last_turn {
            turn_starts.push(step);
            last_turn = cur_turn;
        }
    }
    Ok(ReplaySummary {
        total_steps: step,
        turn_starts,
        final_turn: battle.state().turn,
        stop,
    })
}

const JUDGE_PAGE_TICKS: u32 = 62;

fn result_tick(reason: DecisionReason) -> u32 {
    let pages = match reason {
        DecisionReason::Destroyed(_) => 2,
        DecisionReason::HpLost(_) => 3,
        DecisionReason::Lottery => 4,
    };
    70 + pages * JUDGE_PAGE_TICKS
}

fn outro_duration(stop: Stop) -> u32 {
    match stop {
        Stop::KnockedOut(_) => KO_RESULT_START + BANNER_OUTRO_TICKS + 2,
        Stop::Decided(d) => result_tick(d.reason) + BANNER_OUTRO_TICKS + 2,
        _ => 60,
    }
}

fn hole_blocked_actor(action: Action) -> Option<Side> {
    match action {
        Action::Program(a, Impact::Blocked) => Some(a.side),
        Action::SlotAttack { side, impact: Impact::Blocked, .. } => Some(side),
        _ => None,
    }
}

fn defense_deploy_side(action: Action) -> Option<Side> {
    match action {
        Action::Program(a, Impact::Barrier | Impact::DefenseSet) => Some(a.side),
        Action::SlotAttack {
            side,
            impact: Impact::Barrier | Impact::DefenseSet,
            ..
        }
        | Action::Defense {
            side,
            impact: Impact::Barrier | Impact::DefenseSet,
            ..
        } => Some(side),
        _ => None,
    }
}

fn step_duration_for(action: Action, navis: [u8; 2]) -> u32 {
    match action {
        Action::Selection => SELECTION_STEP_TICKS,
        Action::SlotIn { .. } => SlotIn::new(action, navis).unwrap().duration(),
        Action::Field => QUICK_STEP_TICKS,
        Action::Restore | Action::Decision(_) => 3,
        _ => STEP_TICKS,
    }
}

fn event_hit_count(ev: Event) -> u32 {
    let dmg = event_max_damage(ev);
    if dmg == 0 {
        return 1;
    }
    match ev.action {
        Action::Program(_, Impact::Multi(h))
        | Action::SlotAttack {
            impact: Impact::Multi(h),
            ..
        }
        | Action::Defense {
            impact: Impact::Multi(h),
            ..
        } if h >= 2 => u32::from(h).clamp(2, 8),
        // ROM 3-hit Impact::All chips (`0x0024` 59, `0x3022` 60, `0x1023` 61).
        Action::Program(a, Impact::All { .. }) if matches!(a.chip, 59..=61) => 3,
        Action::SlotAttack {
            chip: 59..=61,
            impact: Impact::All { .. },
            ..
        } => 3,
        _ => 1,
    }
}

fn navi_popup_damage(delta: i32, resolved_dmg: u16) -> Option<u16> {
    (delta < 0 || (delta == 0 && resolved_dmg > 0)).then_some(resolved_dmg)
}

fn event_navi_damage(ev: Event, side: Side) -> u16 {
    let i = side as usize;
    let cap = ev.before.health.navis[i].saturating_sub(ev.after.health.navis[i]);
    match ev.action {
        Action::Program(..)
        | Action::SlotAttack { .. }
        | Action::Navi { .. }
        | Action::Defense { .. } => ev.after.last_damage[i].max(cap),
        Action::Field => cap,
        Action::SlotIn { .. } | Action::Restore | Action::Selection | Action::Decision(_) => 0,
    }
}

fn event_max_damage(ev: Event) -> u16 {
    event_navi_damage(ev, Side::Left).max(event_navi_damage(ev, Side::Right))
}

fn split_hit_damage(total: u16, hits: u32, idx: u32) -> u16 {
    let h = hits.max(1) as u16;
    let base = total / h;
    let rem = total % h;
    if idx + 1 == hits { base + rem } else { base }
}

fn classify_defense_visual(
    catalog: &Catalog,
    chip_id: u8,
    counter_firing: bool,
) -> Option<DefenseVisual> {
    let eff = catalog.get(chip_id).map_or(0, |c| c.effect_word);
    match chip_id {
        // BubbleWrap (large translucent cyan sphere with glossy highlight)
        146 => Some(DefenseVisual::Barrier {
            tint: [120, 216, 255, 255],
            is_bubble: true,
        }),
        // Invisible / DropDown / PopUp / Shadow ghosting
        135..=139 | 141..=143 => Some(DefenseVisual::Invisible),
        // StoneBody metallic gray
        140 => Some(DefenseVisual::StoneBody),
        // Guardian / Ojizousan statue (calm stone at rest, electrified dark angry when countering!)
        131 => Some(DefenseVisual::Summon(SummonKind::Guardian {
            angry: counter_firing,
        })),
        // RockCube stone block
        129 => Some(DefenseVisual::Summon(SummonKind::RockCube)),
        // Prism shimmering crystal
        130 => Some(DefenseVisual::Summon(SummonKind::Prism)),
        // TimeBomb1..3
        95..=97 => Some(DefenseVisual::Summon(SummonKind::TimeBomb)),
        // Barriers & Elemental/Life Auras
        145 | 147..=154 => {
            let tint = match chip_id {
                147 | 150 => [96, 236, 128, 255],  // LeafShld / WoodAura
                148 => [96, 192, 255, 255],        // AquaAura
                149 => [255, 124, 64, 255],        // FireAura
                151 => [255, 232, 80, 255],        // ElecAura
                152..=154 => [255, 240, 168, 255], // LifeAura1..3
                _ => [112, 216, 255, 255],         // Barrier
            };
            Some(DefenseVisual::Barrier {
                tint,
                is_bubble: false,
            })
        }
        // Elemental balloons, Remobit, Sparker, Sensors, Anubis, BlkBomb, FireRatn
        58 | 102..=109 | 134 | 174 | 176 => Some(DefenseVisual::Summon(
            SummonKind::ElementalOrb(effects::effective_element(eff)),
        )),
        // Passive/trap defenses (Guard, AntiSwrd, AntiFire, UnderSht, AirShoes) only show GUARD badge
        _ => None,
    }
}

fn counter_vfx_kind(def_chip: Option<u8>) -> StageVfxKind {
    match def_chip {
        Some(131 | 157 | 104..=106 | 174) => StageVfxKind::ElecStrike { lightning: true },
        Some(58 | 156 | 176) => StageVfxKind::FireBreath,
        Some(158) => StageVfxKind::AquaWave,
        Some(39 | 160 | 141..=143) => StageVfxKind::SwordSlash { pal_idx: 3 },
        _ => StageVfxKind::ShockImpact,
    }
}

fn classify_chip_vfx(chip_id: u8, eff: u16, elem: u8) -> StageVfxKind {
    if effects::is_meteor_effect(eff) {
        return StageVfxKind::Meteors;
    }
    if effects::is_sword_effect(eff) || matches!(chip_id, 23..=39 | 160 | 175 | 177..=179) {
        let pal_idx = match elem {
            1 | 5 => 5, // Orange FireSwrd / FireBlde
            2 => 4,     // Blue AquaSwrd / AquaBlde
            3 => 8,     // Green GaiaSwrd
            4 => 2,     // Yellow ElecSwrd / ElecBlde
            _ => match chip_id {
                32 => 3, // Pink StepSwrd
                37 => 1, // Purple Muramasa
                _ => 0,  // Classic Cyan Sword / HeroSwrd
            },
        };
        return StageVfxKind::SwordSlash { pal_idx };
    }
    match chip_id {
        // Yo-Yo1..3 spinning sawblades (`0x3D78AC`: Red, Green, Blue palettes)
        75..=77 => {
            let pal_idx = usize::from(chip_id - 75) % 3;
            StageVfxKind::YoYoBlade { pal_idx }
        }
        // Guardian / AntiElec / Remobit / Sparker / ZapRing / Satelit / MagBomb / ElecBall
        63..=68 | 72..=74 | 104..=106 | 108 | 131 | 157 | 174 => StageVfxKind::ElecStrike {
            lightning: matches!(chip_id, 104..=106 | 131 | 157 | 174),
        },
        // HeatShot..Sprd / FireRatn / Blower / Burner / HeatBall / LavaDrag / AntiFire / BgRedWav / BlkBomb
        12..=15 | 58 | 61..=62 | 109 | 111 | 156 | 172 | 176 => StageVfxKind::FireBreath,
        // Bubbler..Sprd / ColdPnch / Clouds / AquaBall / Geyser / AntiWatr / FreezBom
        8..=11 | 47 | 98..=100 | 107 | 110 | 158 | 173 => StageVfxKind::AquaWave,
        // TreeBom1..3 / Twister / Spice1..3 / OldWood
        20..=22 | 60 | 69..=71 | 113 => StageVfxKind::WoodBurst,
        // Bombs, Shockwaves, Quakes, Punches, Wrecker, Hammers, Tornado, Whirlpl/Blckhole, TimeBomb, Mine, Poltrgst
        16..=19 | 40..=46 | 48..=50 | 59 | 81..=82 | 84..=86 | 89..=90 | 95..=97 | 101 | 181 => {
            StageVfxKind::ShockImpact
        }
        _ => match elem {
            1 | 5 => StageVfxKind::FireBreath,
            2 => StageVfxKind::AquaWave,
            3 => StageVfxKind::WoodBurst,
            4 => StageVfxKind::ElecStrike { lightning: false },
            _ => StageVfxKind::ShotBolt,
        },
    }
}

fn navi_vfx_kind(navi_id: u8, elem: u8) -> StageVfxKind {
    match navi_id {
        // ProtoMan, QuickMan, ShadowMan, BeastMan -> SwordSlash
        203 | 215 | 219 | 229 => StageVfxKind::SwordSlash { pal_idx: 0 },
        // ElecMan, ThunderMan, MagnetMan, FlashMan, ElecTeam -> Lightning; Ring, ToadMan, Navi-E -> ElecStrike
        210 | 216 | 221 | 228 | 236 => StageVfxKind::ElecStrike { lightning: true },
        205 | 224 | 247 => StageVfxKind::ElecStrike { lightning: false },
        // TurboMan, FireMan, HeatMan, MagicMan, FlameMan, HeatGuts, Navi-F -> FireBreath
        204 | 209 | 225 | 227 | 231 | 235 | 244 => StageVfxKind::FireBreath,
        // IceMan, SharkMan, FreezeMan, AquaCust, Navi-A -> AquaWave
        208 | 218 | 222 | 238 | 245 => StageVfxKind::AquaWave,
        // WoodMan, SnakeMan, PlantMan, WoodShld, Navi-W -> WoodBurst
        211 | 223 | 230 | 237 | 246 => StageVfxKind::WoodBurst,
        // GutsMan, BassGS, Bass, KnightMan, MetalMan, KingMan -> ShockImpact
        202 | 206 | 207 | 220 | 232 | 233 => StageVfxKind::ShockImpact,
        _ => match elem {
            1 | 5 => StageVfxKind::FireBreath,
            2 => StageVfxKind::AquaWave,
            3 => StageVfxKind::WoodBurst,
            4 => StageVfxKind::ElecStrike { lightning: false },
            _ => StageVfxKind::ShotBolt,
        },
    }
}

/// Resolve a chip's verified ROM `(atk_action, atk_sub)` pair from `A89J 0x081CCD04` / `A89E 0x08173A08`.
/// Note: `VarSwrd` (`chip_id == 38`) stores `(0, 0)` in ROM because it picks its attack dynamically,
/// so it falls back to Sword `Action 5` when attacking.
fn rom_chip_anim(catalog: &Catalog, chip_id: u8) -> (u8, u8) {
    let (act, sub) = catalog
        .get(chip_id)
        .map_or((0, 0), |c| (c.anim[0], c.anim[1]));
    if act == 0 && chip_id == 38 {
        (5, 0)
    } else {
        (act, sub)
    }
}

/// Verified per-Navi attack choreography from `A89J 0x0829E42C` (`49` Navi handlers `200..=248`).
#[derive(Clone, Copy)]
struct NaviAttackPlan {
    /// Forward horizontal warp distance in facing-direction pixels (`0` = stands on home panel).
    warp_forward_px: i32,
    /// Optional `script 1` (appear) right after warping in (Roll `201`, MetalMan `232`).
    appear_before_attack: bool,
    /// Whether the Navi vanishes & returns home at the end (includes KingMan `233`).
    warp_back: bool,
    /// Main attack script sequence (up to 3 scripts; the hold script waits for contact).
    scripts: [Option<usize>; 3],
    /// Index into `scripts` (`0..3`) that holds across `contact_tick`.
    hold_idx: usize,
    /// Onset SFX played at tick 1 (e.g. `152` warp, `166` MegaMan charge).
    onset_sfx: Option<u16>,
    /// Launch SFX played right before contact (e.g. `122` buster, `135` slash, `149` flame, `164` shot).
    launch_sfx: Option<u16>,
}

fn navi_attack_plan(navi_id: u8) -> NaviAttackPlan {
    let default = NaviAttackPlan {
        warp_forward_px: 0,
        appear_before_attack: false,
        warp_back: false,
        scripts: [Some(8), Some(9), Some(10)],
        hold_idx: 1,
        onset_sfx: None,
        launch_sfx: Some(SFX_SHOT),
    };
    match navi_id {
        // MegaMan / HubStyle (`0x080127EC`): charge `166` -> buster `122`.
        200 | 248 => NaviAttackPlan {
            onset_sfx: Some(SFX_BUSTER_CHARGE),
            launch_sfx: Some(SFX_BUSTER),
            ..default
        },
        // Roll (`0x08012930`): warp `+64px` (`+4.0`) with `152`, `1 -> 9 -> 10 -> 2 -> 1`.
        201 => NaviAttackPlan {
            warp_forward_px: 64,
            appear_before_attack: true,
            warp_back: true,
            scripts: [Some(9), Some(10), None],
            hold_idx: 0,
            onset_sfx: Some(SFX_WARP),
            launch_sfx: None,
        },
        // GutsMan (`0x08012AD8`): warp `+54px` (`-6.0`) with `152`, `9 -> 10 -> 2 -> 1`, punch `123`.
        202 => NaviAttackPlan {
            warp_forward_px: 54,
            appear_before_attack: false,
            warp_back: true,
            scripts: [Some(9), Some(10), None],
            hold_idx: 0,
            onset_sfx: Some(SFX_WARP),
            launch_sfx: Some(SFX_IMPACT_ALT),
        },
        // TurboMan (`0x08012CFC`): SFX `144`.
        204 => NaviAttackPlan {
            launch_sfx: Some(144),
            ..default
        },
        // Ring (`0x08012DD4`): SFX `152`.
        205 => NaviAttackPlan {
            onset_sfx: Some(SFX_WARP),
            launch_sfx: Some(SFX_SHOT),
            ..default
        },
        // BassGS (`0x08012EE8`): warp `+40px` (`-20.0`) -> appear `1` -> `8 -> 9 (hold across Gospel breath) -> 10 -> 2 -> 1`, SFX `160`.
        206 => NaviAttackPlan {
            warp_forward_px: 40,
            appear_before_attack: true,
            warp_back: true,
            scripts: [Some(8), Some(9), Some(10)],
            hold_idx: 1,
            onset_sfx: None,
            launch_sfx: Some(160),
        },
        // IceMan (`0x08013118`): `15 -> 16`.
        208 => NaviAttackPlan {
            scripts: [Some(15), Some(16), None],
            hold_idx: 1,
            launch_sfx: Some(SFX_AQUA),
            ..default
        },
        // SkullMan (`0x080134B8`): SFX `163`.
        212 => NaviAttackPlan {
            launch_sfx: Some(SFX_DECK_CONFIRM),
            ..default
        },
        // NumberMan (`0x08013594`, `obj6[20]` `0x0801971C`): die drop SFX `132`.
        213 => NaviAttackPlan {
            launch_sfx: Some(SFX_BARRIER),
            ..default
        },
        // AirMan (`0x080136B4`): SFX `165`.
        214 => NaviAttackPlan {
            launch_sfx: Some(165),
            ..default
        },
        // SharkMan (`0x08013A5C`): SFX `148`.
        218 => NaviAttackPlan {
            launch_sfx: Some(148),
            ..default
        },
        // KnightMan (`0x08013CD4`): warp `+54px` (`-6.0`) with `152`, `8 -> 9 -> 10 -> 2 -> 1`.
        220 => NaviAttackPlan {
            warp_forward_px: 54,
            appear_before_attack: false,
            warp_back: true,
            scripts: [Some(8), Some(9), Some(10)],
            hold_idx: 1,
            onset_sfx: Some(SFX_WARP),
            launch_sfx: Some(SFX_HEAVY_HIT),
        },
        // SnakeMan (`0x08013FF8`): `8 -> 9`.
        223 => NaviAttackPlan {
            scripts: [Some(8), Some(9), None],
            hold_idx: 1,
            ..default
        },
        // Fire Navis (`0x08014470`, `0x080145AC`, FlameMan `231`): SFX `149`.
        228 | 229 | 231 => NaviAttackPlan {
            launch_sfx: Some(SFX_FLAME),
            ..default
        },
        // PlantMan (`0x080146F4`) & ElecBrother (`0x08014E4C`): `11 -> 9 -> 10`.
        230 | 236 | 247 => NaviAttackPlan {
            scripts: [Some(11), Some(9), Some(10)],
            hold_idx: 1,
            ..default
        },
        // MetalMan (`0x08014904`): warp `+54px` (`-6.0`) with `152`, `1 -> 8 -> 9 -> 10` + `135`.
        232 => NaviAttackPlan {
            warp_forward_px: 54,
            appear_before_attack: true,
            warp_back: true,
            scripts: [Some(8), Some(9), Some(10)],
            hold_idx: 1,
            onset_sfx: Some(SFX_WARP),
            launch_sfx: Some(SFX_SWORD),
        },
        // KingMan (`0x08014AA0`): warp SFX `152` -> `162` -> slash `135`, `8 -> 9 -> 10 -> 2 -> 1`.
        233 => NaviAttackPlan {
            warp_forward_px: 0,
            appear_before_attack: false,
            warp_back: true,
            scripts: [Some(8), Some(9), Some(10)],
            hold_idx: 1,
            onset_sfx: Some(SFX_WARP),
            launch_sfx: Some(SFX_SWORD),
        },
        // WoodShield (`0x08014F4C`): `11 -> 12`.
        237 | 246 => NaviAttackPlan {
            scripts: [Some(11), Some(12), None],
            hold_idx: 1,
            ..default
        },
        // AquaCustom (`0x08015028`) & NormalNavis (`239..=243`, ROM anim `[2, 0, 0, 0]`): `11 -> 12 -> 13`, SFX `164`.
        238..=243 | 245 => NaviAttackPlan {
            scripts: [Some(11), Some(12), Some(13)],
            hold_idx: 1,
            launch_sfx: Some(SFX_SHOT),
            ..default
        },
        _ => default,
    }
}

fn onset_sfx(catalog: &Catalog, action: Action, navis: [u8; 2]) -> Option<u16> {
    match action {
        Action::Program(a, imp)
            if !matches!(
                imp,
                Impact::Paralyzed
                    | Impact::FieldFailed
                    | Impact::BuffFailed
                    | Impact::DefenseSet
                    | Impact::Barrier
            ) =>
        {
            match rom_chip_anim(catalog, a.chip).0 {
                // Actions 4 (JungleBomb), 5 (Swords), 7 (Heavy Melee) play ROM warp SFX `152`.
                4 | 5 | 7 => Some(SFX_WARP),
                _ => None,
            }
        }
        Action::SlotAttack { chip, impact, .. }
            if !matches!(
                impact,
                Impact::Paralyzed
                    | Impact::FieldFailed
                    | Impact::BuffFailed
                    | Impact::DefenseSet
                    | Impact::Barrier
            ) =>
        {
            match rom_chip_anim(catalog, chip).0 {
                4 | 5 | 7 => Some(SFX_WARP),
                _ => None,
            }
        }
        Action::Navi { side, outcome } if outcome != NaviOutcome::Paralyzed => {
            navi_attack_plan(navis[side as usize]).onset_sfx
        }
        _ => None,
    }
}

fn launch_sfx(catalog: &Catalog, action: Action, navis: [u8; 2]) -> Option<u16> {
    let (chip_id, impact, navi_id) = match action {
        Action::Program(a, imp) => (a.chip, Some(imp), None),
        Action::SlotAttack { chip, impact, .. } => (chip, Some(impact), None),
        Action::Navi { side, outcome } if outcome != NaviOutcome::Paralyzed => {
            (0, None, Some(navis[side as usize]))
        }
        _ => return None,
    };
    if matches!(
        impact,
        Some(
            Impact::Paralyzed
                | Impact::FieldFailed
                | Impact::BuffFailed
                | Impact::DefenseSet
                | Impact::Barrier
        )
    ) {
        return None;
    }
    if let Some(nid) = navi_id {
        return navi_attack_plan(nid).launch_sfx;
    }
    let (atk_act, atk_sub) = rom_chip_anim(catalog, chip_id);
    match atk_act {
        // Action 1 (`Cannon` 1..3): `obj6[22]` (`0x080199FE`) -> SFX `128`.
        1 => Some(SFX_CANNON),
        // Action 2 (`ShotGun/Spreader/Bubbler/HeatShot` 4..15): `0x080120C8` -> SFX `164`.
        2 => Some(SFX_SHOT),
        // Action 3 (Bombs/Throw/Elec/Raton): `0x080121EC` plays `146` for sub `16..=18`, `138` for `19..=24`, else `131`.
        3 => Some(match atk_sub {
            16..=18 => SFX_THROW_ALT,
            19..=24 => SFX_WIND,
            _ => SFX_THROW,
        }),
        // Action 4 (`JungleBomb` 20..22): `0x0801234C` -> SFX `131`.
        4 => Some(SFX_THROW),
        // Action 5 (All Swords): `gBattleImpactScripts[30..=40, 115..=118]` Step 0 -> SFX `129`.
        5 => Some(SFX_SWORD_SLASH),
        // Action 6 (Support / Barrier / Recover / Field / Obstacles): resolved at contact in `action_sfx`.
        6 => None,
        // Action 7 (Heavy melee punches): `0x0801A944` -> SFX `159`.
        7 => Some(SFX_HEAVY_HIT),
        // Action 8 (Navi signature chip `200..=248`): delegate to Navi plan.
        8 if (200..=248).contains(&chip_id) => navi_attack_plan(chip_id).launch_sfx,
        // Action 9 (`0x0829E4F0` -> `obj6`): Aqua subs `3..=5, 12..=13` (`141`), Barrier sub `14` (`132`), else `159`.
        9 => match atk_sub {
            3..=5 | 12..=13 => Some(SFX_AQUA),
            14 => Some(SFX_BARRIER),
            _ => Some(SFX_HEAVY_HIT),
        },
        // Action 10 (`0x0829E512` -> `obj6`): Yo-Yo/Substitute `0..=2, 6` (`163`), else `159`.
        10 => Some(if matches!(atk_sub, 0..=2 | 6) {
            SFX_DECK_CONFIRM
        } else {
            SFX_HEAVY_HIT
        }),
        // Action 11 (`DashAtk` 48): `obj6[9]` (`0x08018712`) -> SFX `150`.
        11 => Some(SFX_DASH),
        // Action 12 (`0x0829E522` -> `obj10`): Vulcan/Tornado `0..=3, 7..=9` (`159`), subs `4..=6` (`146`).
        12 => Some(if matches!(atk_sub, 4..=6) {
            SFX_THROW_ALT
        } else {
            SFX_HEAVY_HIT
        }),
        // Action 13 (`0x0829E536` -> `obj10`): Wind/Fan `13..=14` (`138`), sub `7` (`132`), else `159`.
        13 => match atk_sub {
            13..=14 => Some(SFX_WIND),
            7 => Some(SFX_BARRIER),
            _ => Some(SFX_HEAVY_HIT),
        },
        // Action 14 (`FlameCrash` 62): SFX `149`.
        14 => Some(SFX_FLAME),
        _ => None,
    }
}

fn launch_sfx_tick(sfx: u16, action: Action, navis: [u8; 2], contact_tick: u32) -> u32 {
    // obj6[22] emits SFX 128 on tick 14, with the first muzzle flash.
    if sfx == SFX_CANNON {
        return contact_tick.saturating_sub(2);
    }
    let is_numberman = match action {
        Action::Navi { side, outcome } if outcome != NaviOutcome::Paralyzed => {
            navis[side as usize] == 213
        }
        Action::Program(a, _) => a.chip == 213,
        Action::SlotAttack { chip, .. } => chip == 213,
        _ => false,
    };
    if is_numberman {
        // NumberMan `obj6[20]` (`0x0801971C`) plays SFX `132` as the die starts its drop/bounce
        // at `die_start + 30` (= `imp_start - 51` = `contact_tick - 61`, tick 30).
        contact_tick.saturating_sub(61)
    } else {
        contact_tick.saturating_sub(6)
    }
}

// A89J script 11 lengths by Navi sprite slot (0x08440644). Needed before
// scene() loads the sprites, including in headless playback and seek_to_step.
pub(crate) const CANNON_WINDUP: [u8; 40] = [
    1, 6, 1, 1, 3, 10, 24, 15, 7, 6, 2, 15, 19, 14, 9, 1, 5, 8, 5, 2,
    18, 29, 4, 32, 8, 3, 20, 6, 19, 2, 2, 14, 14, 11, 1, 1, 1, 1, 1, 1,
];

// From obj6[22] spawn to the first visible impact (A89J 0x080199CC).
const CANNON_LEAD: u32 = 16;

fn contact_frame(catalog: &Catalog, action: Action, navis: [u8; 2]) -> u32 {
    let cannon_contact = |side: Side| {
        let slot = crate::assets::NaviSprite::sprite_slot(navis[side as usize]).unwrap_or(0);
        u32::from(CANNON_WINDUP[slot]) + CANNON_LEAD
    };
    match action {
        _ if defense_deploy_side(action).is_some() => GUARD_BADGE_START,
        Action::Program(a, _) => match rom_chip_anim(catalog, a.chip).0 {
            1 => cannon_contact(a.side),
            2 | 10 | 12 => 18,
            3 | 9 | 13 => 24,
            4 | 5 | 14 => 24,
            7 => 30,
            11 => 22,
            6 => 18,
            _ => 18,
        },
        Action::SlotAttack { side, chip, .. } => match rom_chip_anim(catalog, chip).0 {
            1 => cannon_contact(side),
            4 | 5 | 14 => 24,
            7 => 28,
            3 | 9 | 13 => 22,
            _ => 18,
        },
        Action::Navi { side, .. } => {
            let nid = navis[side as usize];
            if (239..=243).contains(&nid) {
                18
            } else if navi_attack_plan(nid).warp_forward_px != 0 {
                26
            } else {
                24
            }
        }
        Action::Defense { .. } => 20,
        Action::Field => 32,
        _ => 10,
    }
}

fn action_sfx(action: Action, ko: bool) -> Option<u16> {
    if ko {
        return Some(SFX_KO);
    }
    match action {
        // Slot-In decision and portrait cues
        // are emitted directly by the cut-in timeline in `tick()` without double-firing.
        Action::SlotIn { .. } => None,
        Action::Program(_, impact)
        | Action::SlotAttack { impact, .. }
        | Action::Defense { impact, .. } => match impact {
            Impact::Barrier | Impact::DefenseSet | Impact::Absorbed => {
                Some(SFX_BARRIER)
            }
            Impact::Recover | Impact::Buff { .. } | Impact::Gauge { .. } => Some(SFX_HEAL_BUFF),
            Impact::DefenseHit { destroyed: true } => Some(SFX_HEAVY_HIT),
            Impact::DefenseHit { destroyed: false } => Some(SFX_IMPACT),
            Impact::Deleted { slot: Some(_) } | Impact::Jealousy { destroyed: 1.. } => {
                Some(SFX_HEAVY_HIT)
            }
            Impact::Miss
            | Impact::Blocked
            | Impact::FieldFailed
            | Impact::BuffFailed
            | Impact::Paralyzed
            | Impact::Deleted { slot: None }
            | Impact::Jealousy { destroyed: 0 } => None,
            _ => Some(SFX_IMPACT),
        },
        Action::Navi { outcome, .. } => match outcome {
            NaviOutcome::Hit => Some(SFX_IMPACT),
            NaviOutcome::Absorbed => Some(SFX_BARRIER),
            NaviOutcome::Countered => Some(SFX_HEAVY_HIT),
            NaviOutcome::Miss | NaviOutcome::Paralyzed => None,
        },
        Action::Field => Some(SFX_IMPACT_ELEM),
        _ => None,
    }
}

/// Cannon dodge relative to the contact frame. Both feet move with the sprite.
fn dodge_offset(dt: i32, side: Side) -> (i32, i32) {
    let y = match dt {
        -12..=-11 | 15..=16 => -4,
        -10..=14 => -5,
        _ => return (0, 0),
    };
    (if side == Side::Left { -20 } else { 20 }, y)
}

fn is_miss_on(action: Option<Action>, defender: Side) -> bool {
    match action {
        Some(Action::Program(a, Impact::Miss)) => other_side(a.side) == defender,
        Some(Action::SlotAttack {
            side,
            impact: Impact::Miss,
            ..
        }) => other_side(side) == defender,
        Some(Action::Navi {
            side,
            outcome: NaviOutcome::Miss,
        }) => other_side(side) == defender,
        _ => false,
    }
}

fn is_action_card(action: Action) -> bool {
    matches!(
        action,
        Action::Program(..) | Action::SlotAttack { .. } | Action::Defense { .. } | Action::Navi { .. }
    )
}

fn visible_chars(message: &str) -> usize {
    message
        .chars()
        .filter(|c| !matches!(c, '\x01' | '\x02' | '\x03' | '\n'))
        .count()
}

fn defense_lost_hp(ev: &Event, side: Side, deck: &Deck, chip: u8) -> bool {
    let i = side as usize;
    let (before, after) = if side == Side::Left {
        (ev.before.player_socket_hp, ev.after.player_socket_hp)
    } else {
        (ev.before.opponent_socket_hp, ev.after.opponent_socket_hp)
    };
    ev.before.paths[i].iter().enumerate().any(|(j, &slot)| {
        deck.slots()[slot] == chip && ev.before.health.programs[i][j] > ev.after.health.programs[i][j]
    }) || [exegp_compat::R, exegp_compat::L]
        .into_iter()
        .enumerate()
        .any(|(j, slot)| deck.slots()[slot] == chip && before[j] > after[j])
}

fn reacting_defense(ev: &Event, side: Side, deck: &Deck) -> Option<u8> {
    let i = side as usize;
    let chip = ev.before.active_defense[i]?;
    // Pierce and Delete can damage a surviving defense. Check the armed chip
    // specifically, since an unrelated program may also take splash damage.
    let damaged =
        || ev.after.active_defense[i] != Some(chip) || defense_lost_hp(ev, side, deck, chip);
    let (attacker, impact) = match ev.action {
        Action::Program(a, impact) => (a.side, impact),
        Action::SlotAttack { side, impact, .. } => (side, impact),
        Action::Defense { side: owner, .. } if owner == side => return Some(chip),
        Action::Defense { side, impact, .. } => (side, impact),
        Action::Navi { side: actor, outcome } => {
            let reacts = match outcome {
                NaviOutcome::Miss | NaviOutcome::Paralyzed => false,
                NaviOutcome::Absorbed | NaviOutcome::Countered => true,
                // The battle summary also folds hole-blocked Navi actions into Hit.
                NaviOutcome::Hit => damaged(),
            };
            return (actor != side && reacts).then_some(chip);
        }
        _ => return None,
    };
    if attacker == side {
        return None;
    }
    if matches!(impact, Impact::NaviOnly | Impact::Deleted { .. }) {
        return damaged().then_some(chip);
    }
    // Accuracy and hole checks run before defense resolution. Neither a dodge
    // nor a shot blocked by the field dispatches the armed Guard Box sprite.
    matches!(
        impact,
        Impact::Hit { .. }
            | Impact::Multi { .. }
            | Impact::All { .. }
            | Impact::Absorbed
            | Impact::DefenseHit { .. }
            | Impact::Countered
            | Impact::Wind { .. }
    )
    .then_some(chip)
}

fn is_guard_on(action: Option<Action>, defender: Side) -> bool {
    match action {
        Some(Action::Program(a, Impact::Absorbed)) => {
            other_side(a.side) == defender
        }
        Some(Action::SlotAttack {
            side,
            impact: Impact::Absorbed,
            ..
        }) => other_side(side) == defender,
        Some(Action::Navi {
            side,
            outcome: NaviOutcome::Absorbed,
        }) => other_side(side) == defender,
        _ => false,
    }
}

#[derive(Clone, Copy)]
struct PoseSeg {
    /// ROM Navi script index (`0..=22`), or `None` when vanished off-screen (`Action 11` DashAtk).
    script: Option<usize>,
    /// Forward horizontal displacement in facing-direction pixels (`+54` = right in front of foe).
    forward_px: i32,
    /// Duration of this segment in 60Hz ticks.
    ticks: u32,
}

#[allow(clippy::too_many_arguments)]
fn compute_pose(
    catalog: &Catalog,
    assets: &mut GpAssets,
    navi_id: u8,
    side: Side,
    action: Option<Action>,
    phase: RunPhase,
    phase_tick: u32,
    contact_tick: u32,
    attack_end_tick: u32,
    global_tick: u64,
    paralyzed: bool,
    took_damage: bool,
    hit_count: u32,
    ko_age: Option<u32>,
) -> (u8, i32, bool) {
    let Some(sprite) = assets.navi(navi_id) else {
        return (0, 0, false);
    };
    let sample_script = |script_idx: usize, t: u32| -> u8 {
        let frames = &sprite.scripts[script_idx.min(sprite.scripts.len() - 1)];
        frames[(t as usize).min(frames.len() - 1)]
    };
    let sample_loop = |script_idx: usize, t: u64| -> u8 {
        let frames = &sprite.scripts[script_idx.min(sprite.scripts.len() - 1)];
        frames[(t as usize) % frames.len().max(1)]
    };
    let script_len = |script_idx: usize, min_t: u32| -> u32 {
        let len = sprite
            .scripts
            .get(script_idx)
            .map_or(min_t, |f| f.len() as u32);
        len.max(min_t)
    };

    let idle_tok = sprite.idle_token(global_tick);

    if phase != RunPhase::PlayingStep {
        return (
            if paralyzed {
                sample_loop(7, global_tick)
            } else {
                idle_tok
            },
            0,
            false,
        );
    }

    // The deletion sequence reuses the stunned poses, holding the last one
    // until a single white idle frame immediately before removal.
    if let Some(age) = ko_age.filter(|&age| age >= KO_DIGITS) {
        let pose = if age < KO_VANISH - 1 { sample_script(7, age - KO_DIGITS) } else { idle_tok };
        return (pose, 0, false);
    }

    // Hurt recoil on defender after contact (re-triggers on every strike of a multi-hit burst!),
    // returning cleanly to idle (`script 0`, or `script 7` if paralyzed) once `script 3` finishes.
    if took_damage && phase_tick >= contact_tick {
        let elapsed = phase_tick - contact_tick;
        let strike_idx = (elapsed / MULTI_HIT_STRIDE).min(hit_count.saturating_sub(1));
        let dt = elapsed - strike_idx * MULTI_HIT_STRIDE;
        let hurt_dur = script_len(3, 16);
        if dt < hurt_dur {
            let tok = sample_script(3, dt);
            let dir = if side == Side::Left { -1 } else { 1 };
            let shake = if dt < 10 {
                dir * (if (dt / 2).is_multiple_of(2) { 4 } else { 1 })
            } else {
                0
            };
            return (tok, shake, false);
        }
    }

    // Defender brace/guard pose when blocking an incoming strike, returning to idle once `script 4` finishes.
    if is_guard_on(action, side) && phase_tick >= contact_tick.saturating_sub(2) {
        let dt = phase_tick.saturating_sub(contact_tick.saturating_sub(2));
        let guard_dur = script_len(4, 16);
        if dt < guard_dur {
            return (sample_script(4, dt), 0, false);
        }
    }

    // Actor attack choreography driven directly by ROM `0x081CCD04` (`15` actions) & `0x0829E42C` (`49` Navis).
    let (actor_side, chip_id, impact, is_navi) = match action {
        Some(Action::Program(a, imp)) => (Some(a.side), a.chip, Some(imp), false),
        Some(Action::SlotAttack {
            side, chip, impact, ..
        })
        | Some(Action::Defense {
            side, chip, impact, ..
        }) => (Some(side), chip, Some(impact), false),
        Some(Action::Navi { side, outcome }) if outcome != NaviOutcome::Paralyzed => {
            (Some(side), navi_id, None, true)
        }
        _ => (None, 0, None, false),
    };

    if actor_side != Some(side) {
        return (
            if paralyzed {
                sample_loop(7, global_tick)
            } else {
                idle_tok
            },
            0,
            false,
        );
    }
    if matches!(impact, Some(Impact::Paralyzed)) {
        return (sample_loop(7, global_tick), 0, false);
    }
    // Installing a trap/counter/barrier (`Slasher 39`, `Shadow 141..=143`, `AntiSword 160`, etc.)
    // stays idle at home (`Action 6`) until the counter actually triggers.
    if matches!(impact, Some(Impact::DefenseSet | Impact::Barrier)) {
        return (idle_tok, 0, false);
    }

    let dir = if side == Side::Left { 1 } else { -1 };
    let hold_until = contact_tick + 10;
    // Cap windup segments so the strike frame always begins on or before `contact_tick`
    // and return-warp segments finish cleanly before `step_duration`.
    let cap_windup = |raw: u32, prefix: u32| -> u32 {
        raw.min(contact_tick.saturating_sub(prefix).max(4))
    };
    let mut seq: Vec<PoseSeg> = Vec::with_capacity(8);

    if is_navi {
        let plan = navi_attack_plan(navi_id);
        let mut t = 0u32;
        if plan.warp_forward_px != 0 {
            let d2 = script_len(2, 4).min(8);
            seq.push(PoseSeg {
                script: Some(2),
                forward_px: 0,
                ticks: d2,
            });
            t += d2;
            if plan.appear_before_attack {
                let d1 = script_len(1, 4).min(8);
                seq.push(PoseSeg {
                    script: Some(1),
                    forward_px: plan.warp_forward_px,
                    ticks: d1,
                });
                t += d1;
            }
        }
        // Hold the Navi's active pose (`hold_idx`) across the full VFX duration so warping and
        // sustained-attack Navis (Roll, BassGS, Bass, ElecMan, WoodMan, NumberMan, AirMan,
        // KnightMan, FreezeMan, ColorMan, MagicMan, PlantMan, FlameMan, KingMan, HeatGuts,
        // WoodShield) finish their ROM attack before returning to idle or warping home.
        let post_hold_ticks: u32 = plan.scripts[plan.hold_idx + 1..]
            .iter()
            .flatten()
            .map(|&s| script_len(s, 6).min(12))
            .sum();
        let warp_back_ticks = if plan.warp_back {
            script_len(2, 4).min(8) + script_len(1, 4).min(8)
        } else {
            0
        };
        let tail_reserve = post_hold_ticks + warp_back_ticks + 6;
        let navi_hold_until = hold_until.max(attack_end_tick.saturating_sub(tail_reserve));
        for (idx, sc) in plan.scripts.into_iter().enumerate() {
            let Some(s) = sc else {
                continue;
            };
            let base_d = script_len(s, 6);
            let d = if idx < plan.hold_idx {
                cap_windup(base_d, t)
            } else if idx == plan.hold_idx {
                base_d.max(navi_hold_until.saturating_sub(t)).min(140)
            } else {
                base_d.min(12)
            };
            seq.push(PoseSeg {
                script: Some(s),
                forward_px: plan.warp_forward_px,
                ticks: d,
            });
            t += d;
        }
        if plan.warp_back {
            let d2 = script_len(2, 4).min(8);
            seq.push(PoseSeg {
                script: Some(2),
                forward_px: plan.warp_forward_px,
                ticks: d2,
            });
            let d1 = script_len(1, 4).min(8);
            seq.push(PoseSeg {
                script: Some(1),
                forward_px: 0,
                ticks: d1,
            });
        }
    } else {
        let (atk_act, _) = rom_chip_anim(catalog, chip_id);
        match atk_act {
            // A89J 0x08011F40 spawns the cannon at the end of 11, then holds
            // the last pose of 13 until the impact completes (sync > 6).
            1 => {
                let windup = script_len(11, 1);
                let release = script_len(12, 1);
                let recovery = (contact_tick + CANNON_IMPACT_TICKS).saturating_sub(windup + release);
                seq.push(PoseSeg { script: Some(11), forward_px: 0, ticks: windup });
                seq.push(PoseSeg { script: Some(12), forward_px: 0, ticks: release });
                seq.push(PoseSeg { script: Some(13), forward_px: 0, ticks: recovery });
            }
            // Actions 2 (Shot/Gun), 10 (Yo-Yo/Substitute): `11 -> 12 (hold) -> 13 -> 0`.
            2 | 10 => {
                let d11 = cap_windup(script_len(11, 6), 0);
                let d12 = script_len(12, 6).max(hold_until.saturating_sub(d11)).min(24);
                let d13 = script_len(13, 6).min(12);
                seq.push(PoseSeg { script: Some(11), forward_px: 0, ticks: d11 });
                seq.push(PoseSeg { script: Some(12), forward_px: 0, ticks: d12 });
                seq.push(PoseSeg { script: Some(13), forward_px: 0, ticks: d13 });
            }
            // Action 3 (Bombs/Throw/Elec/Raton): `15 -> 16 (hold) -> 0`.
            3 => {
                let d15 = cap_windup(script_len(15, 10), 0);
                let d16 = script_len(16, 8).max(hold_until.saturating_sub(d15)).min(24);
                seq.push(PoseSeg { script: Some(15), forward_px: 0, ticks: d15 });
                seq.push(PoseSeg { script: Some(16), forward_px: 0, ticks: d16 });
            }
            // Action 4 (`JungleBomb` 20..22): vanish -> warp rear panel `-40px` -> `15 -> 16` -> vanish -> home `1`.
            4 => {
                let d2 = script_len(2, 4).min(8);
                let d15 = cap_windup(script_len(15, 10), d2);
                let d16 = script_len(16, 8).max(hold_until.saturating_sub(d2 + d15)).min(20);
                let d1 = script_len(1, 4).min(8);
                seq.push(PoseSeg { script: Some(2), forward_px: 0, ticks: d2 });
                seq.push(PoseSeg { script: Some(15), forward_px: -40, ticks: d15 });
                seq.push(PoseSeg { script: Some(16), forward_px: -40, ticks: d16 });
                seq.push(PoseSeg { script: Some(2), forward_px: -40, ticks: d2 });
                seq.push(PoseSeg { script: Some(1), forward_px: 0, ticks: d1 });
            }
            // Action 5 (All Swords): vanish -> warp `+54px` -> appear `1` -> `18 -> 19 (hold)` -> vanish -> home `1`.
            5 => {
                let d2 = script_len(2, 4).min(8);
                let d1 = script_len(1, 4).min(8);
                let d18 = cap_windup(script_len(18, 8), d2 + d1);
                let d19 = script_len(19, 10).max(hold_until.saturating_sub(d2 + d1 + d18)).min(20);
                seq.push(PoseSeg { script: Some(2), forward_px: 0, ticks: d2 });
                seq.push(PoseSeg { script: Some(1), forward_px: 54, ticks: d1 });
                seq.push(PoseSeg { script: Some(18), forward_px: 54, ticks: d18 });
                seq.push(PoseSeg { script: Some(19), forward_px: 54, ticks: d19 });
                seq.push(PoseSeg { script: Some(2), forward_px: 54, ticks: d2 });
                seq.push(PoseSeg { script: Some(1), forward_px: 0, ticks: d1 });
            }
            // Action 7 (Heavy melee punches): vanish -> warp `+54px` -> appear `1` -> `21 -> 22 (hold)` -> vanish -> home `1`.
            7 => {
                let d2 = script_len(2, 4).min(8);
                let d1 = script_len(1, 4).min(8);
                let d21 = cap_windup(script_len(21, 10), d2 + d1);
                let d22 = script_len(22, 8).max(hold_until.saturating_sub(d2 + d1 + d21)).min(20);
                seq.push(PoseSeg { script: Some(2), forward_px: 0, ticks: d2 });
                seq.push(PoseSeg { script: Some(1), forward_px: 54, ticks: d1 });
                seq.push(PoseSeg { script: Some(21), forward_px: 54, ticks: d21 });
                seq.push(PoseSeg { script: Some(22), forward_px: 54, ticks: d22 });
                seq.push(PoseSeg { script: Some(2), forward_px: 54, ticks: d2 });
                seq.push(PoseSeg { script: Some(1), forward_px: 0, ticks: d1 });
            }
            // Action 11 (`DashAtk` 48): vanish -> hidden during dash sweep -> appear `1`.
            11 => {
                let d2 = script_len(2, 4).min(8);
                let d_hide = hold_until.saturating_sub(d2).max(16);
                let d1 = script_len(1, 4).min(8);
                seq.push(PoseSeg { script: Some(2), forward_px: 0, ticks: d2 });
                seq.push(PoseSeg { script: None, forward_px: 0, ticks: d_hide });
                seq.push(PoseSeg { script: Some(1), forward_px: 0, ticks: d1 });
            }
            // Action 12 (Vulcan/Tornado `51..54, 59..61, 63..65`): `11 -> 12 (hold) -> 0`.
            12 => {
                let d11 = cap_windup(script_len(11, 6), 0);
                let d12 = script_len(12, 8).max(hold_until.saturating_sub(d11)).min(24);
                seq.push(PoseSeg { script: Some(11), forward_px: 0, ticks: d11 });
                seq.push(PoseSeg { script: Some(12), forward_px: 0, ticks: d12 });
            }
            // Action 14 (`FlameCrash` 62): vanish -> warp `+80px` -> appear `1` -> `15 -> 16 (hold)` -> vanish -> home `1`.
            14 => {
                let d2 = script_len(2, 4).min(8);
                let d1 = script_len(1, 4).min(8);
                let d15 = cap_windup(script_len(15, 8), d2 + d1);
                let d16 = script_len(16, 8).max(hold_until.saturating_sub(d2 + d1 + d15)).min(20);
                seq.push(PoseSeg { script: Some(2), forward_px: 0, ticks: d2 });
                seq.push(PoseSeg { script: Some(1), forward_px: 80, ticks: d1 });
                seq.push(PoseSeg { script: Some(15), forward_px: 80, ticks: d15 });
                seq.push(PoseSeg { script: Some(16), forward_px: 80, ticks: d16 });
                seq.push(PoseSeg { script: Some(2), forward_px: 80, ticks: d2 });
                seq.push(PoseSeg { script: Some(1), forward_px: 0, ticks: d1 });
            }
            // Actions 0, 6 (Support/Barrier/Recover/Field), 9, 13: stand in idle (`script 0`) while VFX plays.
            _ => {}
        }
    }

    let mut elapsed = phase_tick;
    for seg in seq {
        if elapsed < seg.ticks {
            let off_x = dir * seg.forward_px;
            return match seg.script {
                Some(sc) => (sample_script(sc, elapsed), off_x, false),
                None => (0, off_x, true),
            };
        }
        elapsed -= seg.ticks;
    }

    (idle_tok, 0, false)
}

// Verified byte-identical `A89J` / `A89E` fallback lookups when `GpSession::with_rom_vfx` was not called.
const FALLBACK_OBJ7_TO_IMPACT: [u8; 50] = [
    30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52,
    53, 54, 55, 56, 57, 58, 59, 61, 98, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112, 114,
    115, 116, 117, 118, 123, 136, 137,
];
const FALLBACK_OBJ4_IMPACT: [u8; 12] = [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13];
const FALLBACK_OBJ9_SPRITES: [(u8, u8); 16] = [
    (3, 1),
    (3, 1),
    (3, 1),
    (3, 1),
    (6, 0),
    (6, 0),
    (6, 0),
    (7, 0),
    (7, 0),
    (3, 1),
    (3, 1),
    (3, 1),
    (3, 1),
    (3, 1),
    (3, 1),
    (3, 1),
];
const FALLBACK_OBJ9_IMPACT: [u8; 16] = [
    15, 16, 17, 18, 27, 28, 29, 19, 20, 21, 22, 23, 24, 25, 26, 113,
];
const FALLBACK_ACT3_OBJ7: [u8; 3] = [11, 12, 13];
const FALLBACK_ACT5_OBJ7: [u8; 15] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 43, 44, 45, 46];
const FALLBACK_ACT6_OBJ7: [u8; 23] = [
    14, 15, 16, 22, 23, 24, 27, 28, 29, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 47, 49,
];
const FALLBACK_ACT7_OBJ7: [u8; 7] = [17, 18, 19, 20, 21, 25, 26];

fn rom_obj4_impact(tables: Option<&RomVfxTables>, sub: u8) -> u8 {
    let idx = usize::from(sub);
    tables
        .and_then(|t| t.obj4_impact.get(idx).copied())
        .or_else(|| FALLBACK_OBJ4_IMPACT.get(idx).copied())
        .unwrap_or(2)
}

fn rom_obj9_sprite(tables: Option<&RomVfxTables>, sub: u8) -> (u8, u8) {
    let idx = usize::from(sub);
    tables
        .and_then(|t| t.obj9_sprites.get(idx).copied())
        .or_else(|| FALLBACK_OBJ9_SPRITES.get(idx).copied())
        .unwrap_or((3, 1))
}

fn rom_obj9_impact(tables: Option<&RomVfxTables>, sub: u8) -> u8 {
    let idx = usize::from(sub);
    tables
        .and_then(|t| t.obj9_impact.get(idx).copied())
        .or_else(|| FALLBACK_OBJ9_IMPACT.get(idx).copied())
        .unwrap_or(15)
}

fn rom_obj7_to_impact(tables: Option<&RomVfxTables>, obj7: u8) -> u8 {
    let idx = usize::from(obj7);
    tables
        .and_then(|t| t.obj7_to_impact.get(idx).copied())
        .or_else(|| FALLBACK_OBJ7_TO_IMPACT.get(idx).copied())
        .unwrap_or(30)
}

fn rom_act3_impact(tables: Option<&RomVfxTables>, idx: u8) -> u8 {
    let i = usize::from(idx);
    let o7 = tables
        .and_then(|t| t.act3_obj7.get(i).copied())
        .or_else(|| FALLBACK_ACT3_OBJ7.get(i).copied())
        .unwrap_or(11);
    rom_obj7_to_impact(tables, o7)
}

fn rom_act5_impact(tables: Option<&RomVfxTables>, sub: u8) -> u8 {
    let i = usize::from(sub);
    let o7 = tables
        .and_then(|t| t.act5_obj7.get(i).copied())
        .or_else(|| FALLBACK_ACT5_OBJ7.get(i).copied())
        .unwrap_or(0);
    rom_obj7_to_impact(tables, o7)
}

fn rom_act6_impact(tables: Option<&RomVfxTables>, sub: u8) -> u8 {
    let i = usize::from(sub);
    let o7 = tables
        .and_then(|t| t.act6_obj7.get(i).copied())
        .or_else(|| FALLBACK_ACT6_OBJ7.get(i).copied())
        .unwrap_or(28);
    rom_obj7_to_impact(tables, o7)
}

fn rom_act7_impact(tables: Option<&RomVfxTables>, sub: u8) -> u8 {
    let i = usize::from(sub);
    let o7 = tables
        .and_then(|t| t.act7_obj7.get(i).copied())
        .or_else(|| FALLBACK_ACT7_OBJ7.get(i).copied())
        .unwrap_or(17);
    rom_obj7_to_impact(tables, o7)
}

const FALLBACK_ACT3_OBJ6: [(u8, u8); 6] = [(7, 0), (7, 1), (7, 2), (8, 0), (8, 1), (8, 2)];
const FALLBACK_ACT9_OBJ6: [(u8, u8); 17] = [
    (4, 0),
    (4, 1),
    (4, 2),
    (6, 0),
    (6, 1),
    (6, 2),
    (10, 0),
    (10, 1),
    (10, 2),
    (11, 0),
    (12, 0),
    (12, 1),
    (13, 0),
    (13, 1),
    (25, 0),
    (26, 0),
    (27, 0),
];
const FALLBACK_ACT10_OBJ6: [(u8, u8); 7] =
    [(5, 0), (5, 1), (5, 2), (14, 0), (14, 1), (14, 2), (28, 0)];
const FALLBACK_ACT11_OBJ6: (u8, u8) = (9, 0);
const FALLBACK_ACT12_OBJ10: [(u8, u8); 10] = [
    (0, 0),
    (0, 1),
    (0, 2),
    (0, 3),
    (1, 0),
    (1, 1),
    (1, 2),
    (2, 0),
    (2, 1),
    (2, 2),
];
const FALLBACK_ACT13_OBJ10: [(u8, u8); 15] = [
    (3, 0),
    (3, 1),
    (3, 2),
    (3, 3),
    (4, 0),
    (4, 1),
    (4, 2),
    (5, 0),
    (6, 0),
    (7, 0),
    (8, 0),
    (8, 1),
    (8, 2),
    (9, 0),
    (10, 0),
];

fn rom_act3_obj6(tables: Option<&RomVfxTables>, idx: u8) -> (u8, u8) {
    let i = usize::from(idx);
    tables
        .and_then(|t| t.act3_obj6.get(i).copied())
        .or_else(|| FALLBACK_ACT3_OBJ6.get(i).copied())
        .unwrap_or((7, 0))
}

fn rom_act9_obj6(tables: Option<&RomVfxTables>, sub: u8) -> (u8, u8) {
    let i = usize::from(sub);
    tables
        .and_then(|t| t.act9_obj6.get(i).copied())
        .or_else(|| FALLBACK_ACT9_OBJ6.get(i).copied())
        .unwrap_or((4, 0))
}

fn rom_act10_obj6(tables: Option<&RomVfxTables>, sub: u8) -> (u8, u8) {
    let i = usize::from(sub);
    tables
        .and_then(|t| t.act10_obj6.get(i).copied())
        .or_else(|| FALLBACK_ACT10_OBJ6.get(i).copied())
        .unwrap_or((5, 0))
}

fn rom_act11_obj6(tables: Option<&RomVfxTables>) -> (u8, u8) {
    tables.map_or(FALLBACK_ACT11_OBJ6, |t| t.act11_obj6)
}

fn rom_act12_obj10(tables: Option<&RomVfxTables>, sub: u8) -> (u8, u8) {
    let i = usize::from(sub);
    tables
        .and_then(|t| t.act12_obj10.get(i).copied())
        .or_else(|| FALLBACK_ACT12_OBJ10.get(i).copied())
        .unwrap_or((0, 0))
}

fn rom_act13_obj10(tables: Option<&RomVfxTables>, sub: u8) -> (u8, u8) {
    let i = usize::from(sub);
    tables
        .and_then(|t| t.act13_obj10.get(i).copied())
        .or_else(|| FALLBACK_ACT13_OBJ10.get(i).copied())
        .unwrap_or((3, 0))
}

#[derive(Clone, Copy)]
struct StationaryStages {
    /// Ticks before `imp_start` when the intro script (`spec.script`, `pal`) starts.
    intro_ticks: u32,
    /// When `active` is `None`, hold the final frame of the intro script until `imp_start`.
    hold_intro: bool,
    /// Multi-stage active loop during impact: `(script_id, pal, extra_hold_after_impact)`.
    active: Option<(u8, u8, u32)>,
    /// Post-impact dismiss stage: `(script_id, pal, duration_ticks)`.
    dismiss: Option<(u8, u8, u32)>,
}

const SIMPLE_STATIONARY: StationaryStages = StationaryStages {
    intro_ticks: 10,
    hold_intro: false,
    active: None,
    dismiss: None,
};

#[derive(Clone, Copy)]
enum Obj6Motion {
    Stationary(StationaryStages),
    /// NumberMan `obj6[20]` (`0x080196B4`): spin -> bounce -> face `1..=6` -> flash -> `impact 89`.
    NumberDie,
    /// SnakeMan `obj6[23]` (`0x08019AC8`): stationary sprout `scr 0` -> accelerating lunge `scr 1`.
    SproutThenFly {
        sprout_ticks: u32,
        fly_script: u8,
        flight: u32,
    },
    FlyHorizontal {
        flight: u32,
    },
    Boomerang {
        flight: u32,
    },
    Parabolic {
        flight: u32,
        arc_px: i32,
    },
    DiagonalDrop {
        flight: u32,
        end_x_fp: i16,
        end_y_fp: i16,
        /// Optional post-landing stages `(land_script, land_ticks, blink_script, blink_ticks)`.
        stick_stages: Option<(u8, u32, u8, u32)>,
    },
}

#[derive(Clone, Copy)]
struct PlannedRomImpact {
    impact_id: u8,
    start_tick: u32,
    missed: bool,
    guarded: bool,
    owns_launch: bool,
    repeat_count: u32,
    repeat_stride: u32,
    extra_tail_ticks: u32,
    min_span_ticks: u32,
}

fn rom_impact_step_runs(flags: u8, missed: bool, guarded: bool) -> bool {
    if (flags & 0x10) != 0 && missed {
        return false;
    }
    if (flags & 0x20) != 0 && guarded {
        return false;
    }
    if ((flags >> 4) & 7) == 4 && !guarded {
        return false;
    }
    true
}

#[derive(Clone, Copy)]
struct RomObj6Spec {
    cat2_sub: u8,
    script: u8,
    pal_from_param: bool,
    fixed_pal: u8,
    relative_to_atk: bool,
    start_x_fp: i16,
    start_y_fp: i16,
    impact_base_x_fp: i16,
    impact_base_y_fp: i16,
    behind_navi: bool,
    motion: Obj6Motion,
    impact_id: u8,
}

/// Verified ROM `obj[6]` table (`0x082A0C84` init / `0x082A0D04` tick, `32` handlers `0..=31`).
fn rom_obj6_spec(o6_id: u8, param: u8) -> RomObj6Spec {
    const fn base(
        cat2_sub: u8,
        start_x: i16,
        start_y: i16,
        motion: Obj6Motion,
        impact_id: u8,
    ) -> RomObj6Spec {
        RomObj6Spec {
            cat2_sub,
            script: 0,
            pal_from_param: false,
            fixed_pal: 0,
            relative_to_atk: false,
            start_x_fp: start_x << 8,
            start_y_fp: start_y << 8,
            impact_base_x_fp: 60 << 8,
            impact_base_y_fp: -18 << 8,
            behind_navi: false,
            motion,
            impact_id,
        }
    }
    match o6_id {
        // 0: TurboMan wheel (`cat 2 sub 27`), parabolic arc -> impact 13.
        0 => base(27, -60, -44, Obj6Motion::Parabolic { flight: 18, arc_px: 26 }, 13),
        // 1: ProtoMan SonicBoom (`cat 2 sub 12`, pal 1, scr 1), fast horizontal -> impact 2.
        1 => RomObj6Spec {
            script: 1,
            fixed_pal: 1,
            ..base(12, -55, -18, Obj6Motion::FlyHorizontal { flight: 12 }, 2)
        },
        // 2..=3: RingMan boomerang (`cat 2 sub 28`) -> impact 62 / 63.
        2 => base(28, -55, -20, Obj6Motion::Boomerang { flight: 14 }, 62),
        3 => base(28, -55, -20, Obj6Motion::Boomerang { flight: 14 }, 63),
        // 4: Act 9 wave (`cat 2 sub 31`, pal=param) -> impact 64.
        4 => RomObj6Spec {
            pal_from_param: true,
            relative_to_atk: true,
            ..base(31, -45, 0, Obj6Motion::FlyHorizontal { flight: 20 }, 64)
        },
        // 5: Yo-Yo 1..3 (`cat 2 sub 29`, pal=param, scr 1) -> impact 92.
        5 => RomObj6Spec {
            script: 1,
            pal_from_param: true,
            relative_to_atk: true,
            ..base(29, -45, -8, Obj6Motion::Boomerang { flight: 15 }, 92)
        },
        // 6: Act 9 Aqua/Wave (`cat 2 sub 30`, pal=param) -> impact 93.
        6 => RomObj6Spec {
            pal_from_param: true,
            relative_to_atk: true,
            ..base(30, -60, 0, Obj6Motion::FlyHorizontal { flight: 16 }, 93)
        },
        // 7: Act 3 sub 19..=21 (`cat 2 sub 32`, pal=param) -> impact 64.
        7 => RomObj6Spec {
            pal_from_param: true,
            relative_to_atk: true,
            ..base(32, -55, 0, Obj6Motion::FlyHorizontal { flight: 18 }, 64)
        },
        // 8: Act 3 sub 22..=24 (`cat 2 sub 33`) -> impact 64.
        8 => RomObj6Spec {
            relative_to_atk: true,
            ..base(33, -40, -35, Obj6Motion::Parabolic { flight: 18, arc_px: 22 }, 64)
        },
        // 9: DashAtk (`cat 2 sub 34`) -> impact 65.
        9 => base(34, -60, 0, Obj6Motion::FlyHorizontal { flight: 16 }, 65),
        // 10: Act 9 stationary (`cat 2 sub 35`) -> impact 66.
        10 => base(35, 20, 0, Obj6Motion::Stationary(SIMPLE_STATIONARY), 66),
        // 11: Act 9 missile (`cat 2 sub 39`) -> impact 70 (or 69 when param==1).
        11 => RomObj6Spec {
            relative_to_atk: true,
            ..base(
                39,
                -46,
                0,
                Obj6Motion::FlyHorizontal { flight: 18 },
                if param == 1 { 69 } else { 70 },
            )
        },
        // 12: Act 9 (`cat 2 sub 41`, pal=param) -> impact 93.
        12 => RomObj6Spec {
            pal_from_param: true,
            relative_to_atk: true,
            ..base(41, -46, -5, Obj6Motion::FlyHorizontal { flight: 18 }, 93)
        },
        // 13: Act 9 stationary (`cat 2 sub 46`, `0x08018D68`): scr 0 (14t) -> scr [1,2][param] loop -> impact [79, 80][param].
        13 => base(
            46,
            -20,
            0,
            Obj6Motion::Stationary(StationaryStages {
                intro_ticks: 14,
                hold_intro: false,
                active: Some((if param == 0 { 1 } else { 2 }, 0, 0)),
                dismiss: None,
            }),
            if param == 0 { 79 } else { 80 },
        ),
        // 14: Act 10 (`cat 2 sub 47`, pal=param) -> impact [81, 82, 83][param].
        14 => RomObj6Spec {
            pal_from_param: true,
            relative_to_atk: true,
            ..base(
                47,
                -26,
                -25,
                Obj6Motion::FlyHorizontal { flight: 20 },
                [81, 82, 83][usize::from(param.min(2))],
            )
        },
        // 15: IceMan (`cat 2 sub 3`) -> impact 84.
        15 => base(3, -50, -8, Obj6Motion::Parabolic { flight: 18, arc_px: 30 }, 84),
        // 16: SkullMan (`cat 2 sub 49`) -> impact 2.
        16 => base(49, -60, -25, Obj6Motion::FlyHorizontal { flight: 18 }, 2),
        // 17: QuickMan boomerang (`cat 2 sub 50`) -> impact 63.
        17 => base(50, -60, -35, Obj6Motion::Boomerang { flight: 14 }, 63),
        // 18: ThunderMan (`cat 2 sub 51`) -> impact 82.
        18 => RomObj6Spec {
            relative_to_atk: true,
            ..base(51, -60, -20, Obj6Motion::FlyHorizontal { flight: 18 }, 82)
        },
        // 19: MagnetMan (`cat 2 sub 54`) -> impact 82.
        19 => RomObj6Spec {
            relative_to_atk: true,
            ..base(54, -60, -20, Obj6Motion::FlyHorizontal { flight: 18 }, 82)
        },
        // 20: NumberMan die (`cat 2 sub 55`, `0x080196B4`): scr 0 -> bounce scr 7 -> face 1..6 -> flash scr 8 -> impact 89.
        20 => base(55, 20, -70, Obj6Motion::NumberDie, 89),
        // 21: KnightMan morningstar (`cat 2 sub 61`, `0x0801985C`): scr 0 (13t swing) -> impact 93 -> scr 1 (18t retract).
        21 => RomObj6Spec {
            relative_to_atk: true,
            ..base(
                61,
                -60,
                0,
                Obj6Motion::Stationary(StationaryStages {
                    intro_ticks: 13,
                    hold_intro: false,
                    active: None,
                    dismiss: Some((1, 0, 18)),
                }),
                93,
            )
        },
        // 22: Cannon (`cat 2 sub 0`, pal=param) -> impact 1.
        22 => RomObj6Spec {
            pal_from_param: true,
            relative_to_atk: true,
            ..base(0, -60, 0, Obj6Motion::Stationary(SIMPLE_STATIONARY), 1)
        },
        // 23: SnakeMan (`cat 2 sub 62`, `0x08019AC8`): scr 0 sprout (19t) -> scr 1 lunge (14t) -> impact 93.
        23 => base(
            62,
            -20,
            0,
            Obj6Motion::SproutThenFly {
                sprout_ticks: 19,
                fly_script: 1,
                flight: 14,
            },
            93,
        ),
        // 24: HeatGuts (`cat 2 sub 58`, `0x08019C2C`): scr 0 (10t) -> scr 1 loop during `impact 95` -> scr 0 (10t).
        24 => RomObj6Spec {
            relative_to_atk: true,
            impact_base_x_fp: 0,
            impact_base_y_fp: 0,
            ..base(
                58,
                -60,
                0,
                Obj6Motion::Stationary(StationaryStages {
                    intro_ticks: 10,
                    hold_intro: false,
                    active: Some((1, 0, 0)),
                    dismiss: Some((0, 0, 10)),
                }),
                95,
            )
        },
        // 25: Act 9 (`cat 2 sub 64`, `0x08019D68`): scr 0..2 -> scr 3 loop during `impact 99` -> scr 6 dismiss.
        25 => RomObj6Spec {
            impact_base_x_fp: 10 << 8,
            impact_base_y_fp: 0,
            ..base(
                64,
                10,
                0,
                Obj6Motion::Stationary(StationaryStages {
                    intro_ticks: 8,
                    hold_intro: false,
                    active: Some((3, 0, 0)),
                    dismiss: Some((6, 0, 6)),
                }),
                99,
            )
        },
        // 26: Act 9 (`cat 2 sub 72`) -> impact 102.
        26 => base(72, -20, 0, Obj6Motion::Stationary(SIMPLE_STATIONARY), 102),
        // 27: Act 9 (`cat 2 sub 69`, `0x0801A0F4`): 1-frame sprite held 18t before `impact 119`.
        27 => base(
            69,
            -20,
            -3,
            Obj6Motion::Stationary(StationaryStages {
                intro_ticks: 18,
                hold_intro: true,
                active: None,
                dismiss: None,
            }),
            119,
        ),
        // 28: Act 10 kunai (`cat 2 sub 82`, `0x0801A234`): drop -> scr 1 stick (7t) -> scr 2 blink (30t) -> impact 93.
        28 => base(
            82,
            -20,
            -80,
            Obj6Motion::DiagonalDrop {
                flight: 14,
                end_x_fp: 55 << 8,
                end_y_fp: -5 << 8,
                stick_stages: Some((1, 7, 2, 30)),
            },
            93,
        ),
        // 29: ColorMan tower (`cat 2 sub 81`, `0x0801A3A0`): open scr 0 (3t) -> hold scr 1 during `impact 124` + 15t -> close scr 2 (3t).
        29 => base(
            81,
            60,
            0,
            Obj6Motion::Stationary(StationaryStages {
                intro_ticks: 3,
                hold_intro: false,
                active: Some((1, 0, 15)),
                dismiss: Some((2, 0, 3)),
            }),
            124,
        ),
        // 30: ShadowMan 3x kunai (`cat 2 sub 82`, `0x0801A4DC`): drop -> scr 1 stick (7t) -> scr 2 blink (30t) -> impact 92.
        30 => base(
            82,
            -20,
            -80,
            Obj6Motion::DiagonalDrop {
                flight: 14,
                end_x_fp: 55 << 8,
                end_y_fp: -5 << 8,
                stick_stages: Some((1, 7, 2, 30)),
            },
            92,
        ),
        // 31: BassGS Gospel head (`cat 2 sub 88`, `0x0801A5CC`/`0x0801A64C`):
        //     scr 0 pal 0 (7t appear) -> scr 1 pal 1 (12t loop across 50t `impact 134`) -> scr 2 pal 0 (5t dismiss).
        31 => base(
            88,
            20,
            0,
            Obj6Motion::Stationary(StationaryStages {
                intro_ticks: 7,
                hold_intro: false,
                active: Some((1, 1, 0)),
                dismiss: Some((2, 0, 5)),
            }),
            134,
        ),
        _ => base(31, -45, 0, Obj6Motion::FlyHorizontal { flight: 18 }, 64),
    }
}

#[derive(Clone, Copy)]
enum RomObj8Proj {
    Horizontal {
        cat2_sub: u8,
        script: u8,
        pal: u8,
        count: u8,
        stagger: u32,
        flight: u32,
    },
    DiagonalRain {
        cat2_sub: u8,
        script: u8,
        count: u8,
        stagger: u32,
        flight: u32,
    },
    SkyDrop {
        cat2_sub: u8,
        script: u8,
        count: u8,
        stagger: u32,
        flight: u32,
    },
    OverheadStrike {
        cat2_sub: u8,
        script: u8,
    },
}

#[derive(Clone, Copy)]
struct RomObj10Spec {
    caster_sub: u8,
    caster_pal: u8,
    caster_script: u8,
    caster_rel: bool,
    caster_x_fp: i16,
    caster_y_fp: i16,
    impact_y_fp: i16,
    proj: Option<RomObj8Proj>,
    impact_id: u8,
    /// True when `impact_id` encodes a single strike and must repeat once per landed projectile.
    repeat_impact_per_proj: bool,
    /// True when a single-hit battle event (e.g. Meteors 1-hit draw) should match volley=1.
    match_single_hit_volley: bool,
    /// Optional multi-stage caster transitions (appear -> active loop/hold -> dismiss).
    caster_stages: Option<StationaryStages>,
}

impl RomObj10Spec {
    fn proj_count(&self) -> u8 {
        match self.proj {
            Some(
                RomObj8Proj::Horizontal { count, .. }
                | RomObj8Proj::DiagonalRain { count, .. }
                | RomObj8Proj::SkyDrop { count, .. },
            ) => count.max(1),
            _ => 1,
        }
    }

    fn proj_stagger(&self) -> u32 {
        match self.proj {
            Some(
                RomObj8Proj::Horizontal { stagger, .. }
                | RomObj8Proj::DiagonalRain { stagger, .. }
                | RomObj8Proj::SkyDrop { stagger, .. },
            ) => stagger,
            _ => MULTI_HIT_STRIDE,
        }
    }
}

fn resolve_obj10_volley(
    spec: &RomObj10Spec,
    event_hits: u32,
    missed: bool,
    guarded: bool,
    event_dmg: u16,
) -> u32 {
    if !spec.repeat_impact_per_proj {
        return u32::from(spec.proj_count());
    }
    if event_hits >= 2 {
        event_hits
    } else if spec.match_single_hit_volley && !missed && !guarded && event_dmg > 0 {
        1
    } else {
        u32::from(spec.proj_count())
    }
}

/// Verified ROM `obj[10]` + `obj[8]` table (`0x082A103C` / `0x082A0E84`, `12` handlers `0..=11`).
fn rom_obj10_spec(o10_id: u8, param: u8) -> RomObj10Spec {
    match o10_id {
        // 0: Vulcan1..3/SuperVulcan (`51..=54`: 2/3/4/5 hits -> `cat 2 sub 36` + repeated `impact 67`).
        0 => RomObj10Spec {
            caster_sub: 36,
            caster_pal: 0,
            caster_script: 0,
            caster_rel: true,
            caster_x_fp: -60 << 8,
            caster_y_fp: 0,
            impact_y_fp: -18 << 8,
            proj: Some(RomObj8Proj::Horizontal {
                cat2_sub: 36,
                script: 0,
                pal: 0,
                count: match param {
                    0 => 2,
                    1 => 3,
                    2 => 4,
                    _ => 5,
                },
                stagger: MULTI_HIT_STRIDE,
                flight: 10,
            }),
            impact_id: 67,
            repeat_impact_per_proj: true,
            match_single_hit_volley: true,
            caster_stages: None,
        },
        // 1: ElecTeam (`cat 2 sub 37` caster + `obj8[1]` horizontal `sub 38`) -> impact 68.
        1 => RomObj10Spec {
            caster_sub: 37,
            caster_pal: 0,
            caster_script: 0,
            caster_rel: true,
            caster_x_fp: -60 << 8,
            caster_y_fp: 0,
            impact_y_fp: -18 << 8,
            proj: Some(RomObj8Proj::Horizontal {
                cat2_sub: 38,
                script: 0,
                pal: 0,
                count: 1,
                stagger: MULTI_HIT_STRIDE,
                flight: 14,
            }),
            impact_id: 68,
            repeat_impact_per_proj: false,
            match_single_hit_volley: false,
            caster_stages: None,
        },
        // 2: Tornado / WoodShield (`cat 2 sub 40`, `0x0801BCC0`): scr 0 (11t) -> scr 1 loop across 56t impact -> scr 2 (5t).
        2 => RomObj10Spec {
            caster_sub: 40,
            caster_pal: 0,
            caster_script: 0,
            caster_rel: true,
            caster_x_fp: -60 << 8,
            caster_y_fp: 0,
            impact_y_fp: -18 << 8,
            proj: None,
            impact_id: [71, 72, 73][usize::from(param.min(2))],
            repeat_impact_per_proj: false,
            match_single_hit_volley: false,
            caster_stages: Some(StationaryStages {
                intro_ticks: 11,
                hold_intro: false,
                active: Some((1, 0, 0)),
                dismiss: Some((2, 0, 5)),
            }),
        },
        // 3: Meteors (`cat 2 sub 42` caster + `obj8[2]` diagonal rain `sub 43`) -> repeated impact [74, 75].
        3 => RomObj10Spec {
            caster_sub: 42,
            caster_pal: 0,
            caster_script: 0,
            caster_rel: false,
            caster_x_fp: -20 << 8,
            caster_y_fp: 0,
            impact_y_fp: -16 << 8,
            proj: Some(RomObj8Proj::DiagonalRain {
                cat2_sub: 43,
                script: 0,
                count: 3u8.saturating_add(param.min(3)),
                stagger: MULTI_HIT_STRIDE,
                flight: 14,
            }),
            impact_id: [74, 75][usize::from(param.min(1))],
            repeat_impact_per_proj: true,
            match_single_hit_volley: true,
            caster_stages: None,
        },
        // 4: Act 13 overhead (`cat 2 sub 44` caster + `obj8[3]` strike `sub 45`) -> multi-hit impact [76, 77, 78].
        4 => RomObj10Spec {
            caster_sub: 44,
            caster_pal: 0,
            caster_script: 0,
            caster_rel: false,
            caster_x_fp: 0,
            caster_y_fp: -70 << 8,
            impact_y_fp: -20 << 8,
            proj: Some(RomObj8Proj::OverheadStrike {
                cat2_sub: 45,
                script: 0,
            }),
            impact_id: [76, 77, 78][usize::from(param.min(2))],
            repeat_impact_per_proj: false,
            match_single_hit_volley: false,
            caster_stages: None,
        },
        // 5: Act 13 sky drop (`cat 2 sub 66` scr 1 + `obj8[4]` sky drop `sub 66` scr 2) -> repeated impact [100, 101].
        5 => RomObj10Spec {
            caster_sub: 66,
            caster_pal: 0,
            caster_script: 1,
            caster_rel: false,
            caster_x_fp: -20 << 8,
            caster_y_fp: -90 << 8,
            impact_y_fp: -14 << 8,
            proj: Some(RomObj8Proj::SkyDrop {
                cat2_sub: 66,
                script: 2,
                count: 3,
                stagger: MULTI_HIT_STRIDE,
                flight: 14,
            }),
            impact_id: [100, 101][usize::from(param.min(1))],
            repeat_impact_per_proj: true,
            match_single_hit_volley: false,
            caster_stages: None,
        },
        // 6: Act 13 meteor variant (`cat 2 sub 42` + `obj8[2]` `sub 43`) -> repeated impact 75.
        6 => RomObj10Spec {
            caster_sub: 42,
            caster_pal: 0,
            caster_script: 0,
            caster_rel: false,
            caster_x_fp: -20 << 8,
            caster_y_fp: 0,
            impact_y_fp: -16 << 8,
            proj: Some(RomObj8Proj::DiagonalRain {
                cat2_sub: 43,
                script: 0,
                count: 3,
                stagger: MULTI_HIT_STRIDE,
                flight: 14,
            }),
            impact_id: 75,
            repeat_impact_per_proj: true,
            match_single_hit_volley: false,
            caster_stages: None,
        },
        // 7: Act 13 (`cat 2 sub 42` + `obj8[5]` horizontal `sub 70` scr 2) -> repeated impact 120.
        7 => RomObj10Spec {
            caster_sub: 42,
            caster_pal: 0,
            caster_script: 0,
            caster_rel: false,
            caster_x_fp: -20 << 8,
            caster_y_fp: 0,
            impact_y_fp: -18 << 8,
            proj: Some(RomObj8Proj::Horizontal {
                cat2_sub: 70,
                script: 2,
                pal: 0,
                count: 3,
                stagger: MULTI_HIT_STRIDE,
                flight: 16,
            }),
            impact_id: 120,
            repeat_impact_per_proj: true,
            match_single_hit_volley: false,
            caster_stages: None,
        },
        // 8: Act 13 (`cat 2 sub 76` scr 2 pal=param + `obj8[6]` horizontal `sub 76` scr 4 pal=param) -> multi-hit impact 121.
        8 => RomObj10Spec {
            caster_sub: 76,
            caster_pal: param,
            caster_script: 2,
            caster_rel: false,
            caster_x_fp: -20 << 8,
            caster_y_fp: 0,
            impact_y_fp: -18 << 8,
            proj: Some(RomObj8Proj::Horizontal {
                cat2_sub: 76,
                script: 4,
                pal: param,
                count: 1,
                stagger: MULTI_HIT_STRIDE,
                flight: 14,
            }),
            impact_id: 121,
            repeat_impact_per_proj: false,
            match_single_hit_volley: false,
            caster_stages: None,
        },
        // 9: Wind (`cat 2 sub 78` pal 0 + `obj8[7]` horizontal `sub 79`) -> multi-hit impact 122.
        9 => RomObj10Spec {
            caster_sub: 78,
            caster_pal: 0,
            caster_script: 0,
            caster_rel: false,
            caster_x_fp: -20 << 8,
            caster_y_fp: 0,
            impact_y_fp: -18 << 8,
            proj: Some(RomObj8Proj::Horizontal {
                cat2_sub: 79,
                script: 0,
                pal: 0,
                count: 2,
                stagger: MULTI_HIT_STRIDE,
                flight: 14,
            }),
            impact_id: 122,
            repeat_impact_per_proj: false,
            match_single_hit_volley: false,
            caster_stages: None,
        },
        // 10: Fan (`cat 2 sub 78` pal 1 + `obj8[7]` horizontal `sub 79`) -> multi-hit impact 122.
        10 => RomObj10Spec {
            caster_sub: 78,
            caster_pal: 1,
            caster_script: 0,
            caster_rel: false,
            caster_x_fp: -20 << 8,
            caster_y_fp: 0,
            impact_y_fp: -18 << 8,
            proj: Some(RomObj8Proj::Horizontal {
                cat2_sub: 79,
                script: 0,
                pal: 0,
                count: 2,
                stagger: MULTI_HIT_STRIDE,
                flight: 14,
            }),
            impact_id: 122,
            repeat_impact_per_proj: false,
            match_single_hit_volley: false,
            caster_stages: None,
        },
        // 11: PlantMan (`cat 2 sub 85`, `0x0801C8F4`): scr 0 (9t) -> scr 1 + `obj8[8]` + 51t `impact 128` + 15t -> scr 2 (9t).
        11 => RomObj10Spec {
            caster_sub: 85,
            caster_pal: 0,
            caster_script: 0,
            caster_rel: false,
            caster_x_fp: 20 << 8,
            caster_y_fp: 0,
            impact_y_fp: -18 << 8,
            proj: Some(RomObj8Proj::Horizontal {
                cat2_sub: 85,
                script: 3,
                pal: 0,
                count: 2,
                stagger: MULTI_HIT_STRIDE,
                flight: 14,
            }),
            impact_id: 128,
            repeat_impact_per_proj: false,
            match_single_hit_volley: false,
            caster_stages: Some(StationaryStages {
                intro_ticks: 9,
                hold_intro: false,
                active: Some((1, 0, 15)),
                dismiss: Some((2, 0, 9)),
            }),
        },
        _ => rom_obj10_spec(0, 0),
    }
}

#[derive(Clone, Copy)]
enum NaviRomVfx {
    DirectImpact {
        impact_id: u8,
        base_x_fp: i16,
        base_y_fp: i16,
        pre_obj15: Option<u8>,
        post_heal_heart: bool,
        owns_launch: bool,
    },
    Obj6 {
        id: u8,
        param: u8,
        count: u8,
        pre_obj15: Option<u8>,
    },
    RingDual,
    Obj10 {
        id: u8,
        param: u8,
    },
    Obj4 {
        sub: u8,
    },
    BeastClaw,
}

/// Verified ROM `gNaviAttackHandlers` (`0x0829E42C`, all `49` Navis `200..=248`).
fn navi_rom_vfx_plan(navi_id: u8) -> NaviRomVfx {
    const fn direct(
        impact_id: u8,
        bx: i16,
        by: i16,
        pre_obj15: Option<u8>,
        post_heal_heart: bool,
        owns_launch: bool,
    ) -> NaviRomVfx {
        NaviRomVfx::DirectImpact {
            impact_id,
            base_x_fp: bx << 8,
            base_y_fp: by << 8,
            pre_obj15,
            post_heal_heart,
            owns_launch,
        }
    }
    const fn obj6(id: u8, param: u8, count: u8, pre_obj15: Option<u8>) -> NaviRomVfx {
        NaviRomVfx::Obj6 {
            id,
            param,
            count,
            pre_obj15,
        }
    }
    match navi_id {
        // 200 MegaMan / 248 NormNavX: charge `obj15[63]` + buster `impact 135`.
        200 | 248 => direct(135, 55, -22, Some(63), false, false),
        // 201 Roll: `impact 61` + heal heart (`cat 2 sub 91`).
        201 => direct(61, 60, -22, None, true, false),
        // 202 GutsMan: punch `impact 138`.
        202 => direct(138, 60, -22, None, false, false),
        // 203 ProtoMan: SonicBoom `obj6[1]`.
        203 => obj6(1, 0, 1, None),
        // 204 TurboMan: wheel `obj6[0]`.
        204 => obj6(0, 0, 1, None),
        // 205 Ring: dual boomerang `obj6[2]` (`impact 62`) + `obj6[3]` (`impact 63`).
        205 => NaviRomVfx::RingDual,
        // 206 BassGS: Gospel head `obj6[31]`.
        206 => obj6(31, 0, 1, None),
        // 207 Bass: `impact 133` (step 1 fires shot SFX `164` at `t=0`).
        207 => direct(133, 60, 0, None, false, true),
        // 208 IceMan: `obj6[15]`.
        208 => obj6(15, 0, 1, None),
        // 209 FireMan: `impact 91`.
        209 => direct(91, -20, 0, None, false, true),
        // 210 ElecMan: `impact 94`.
        210 => direct(94, 100, 0, None, false, true),
        // 211 WoodMan: `impact 85`.
        211 => direct(85, -20, 0, None, false, true),
        // 212 SkullMan: `obj6[16]`.
        212 => obj6(16, 0, 1, None),
        // 213 NumberMan: `obj15[36]` + die `obj6[20]`.
        213 => obj6(20, 0, 1, Some(36)),
        // 214 AirMan: `impact 71`.
        214 => direct(71, 60, -20, None, false, false),
        // 215 QuickMan: `obj6[17]`.
        215 => obj6(17, 0, 1, None),
        // 216 ThunderMan: `obj6[18]`.
        216 => obj6(18, 0, 1, None),
        // 217 GateMan: `obj15[33]` + `impact 86`.
        217 => direct(86, -20, 0, Some(33), false, true),
        // 218 SharkMan: `impact 126`.
        218 => direct(126, 60, 0, None, false, false),
        // 219 ShadowMan: 3x kunai `obj6[30]`.
        219 => obj6(30, 0, 3, None),
        // 220 KnightMan: `obj6[21]`.
        220 => obj6(21, 0, 1, None),
        // 221 MagnetMan: `obj6[19]`.
        221 => obj6(19, 0, 1, None),
        // 222 FreezeMan: `impact 87`.
        222 => direct(87, -20, 0, None, false, true),
        // 223 SnakeMan: `obj6[23]`.
        223 => obj6(23, 0, 1, None),
        // 224 ToadMan: `impact 88`.
        224 => direct(88, -20, 0, None, false, true),
        // 225 HeatMan: `impact 90`.
        225 => direct(90, -20, 0, None, false, true),
        // 226 ColorMan: `obj6[29]`.
        226 => obj6(29, 0, 1, None),
        // 227 MagicMan: `impact 129`.
        227 => direct(129, -20, 0, None, false, true),
        // 228 FlashMan: `impact 130`.
        228 => direct(130, -20, 0, None, false, false),
        // 229 BeastMan: 3x `cat 2 sub 87` (`scripts [0, 1, 2]`) + `impact 131`.
        229 => NaviRomVfx::BeastClaw,
        // 230 PlantMan: `obj10[11]`.
        230 => NaviRomVfx::Obj10 { id: 11, param: 0 },
        // 231 FlameMan: `impact 125`.
        231 => direct(125, -20, 0, None, false, true),
        // 232 MetalMan: `impact 132`.
        232 => direct(132, 60, 0, None, false, false),
        // 233 KingMan: `impact 127`.
        233 => direct(127, 60, 0, None, false, false),
        // 234 HubStyle: `impact 97`.
        234 => direct(97, -40, -18, None, false, true),
        // 235 HeatGuts / 244 Navi-F: `obj6[24]`.
        235 | 244 => obj6(24, 0, 1, None),
        // 236 ElecTeam / 247 Navi-E: `obj10[1]`.
        236 | 247 => NaviRomVfx::Obj10 { id: 1, param: 0 },
        // 237 WoodShield / 246 Navi-W: `obj10[2]` (param 1).
        237 | 246 => NaviRomVfx::Obj10 { id: 2, param: 1 },
        // 238 AquaCustom / 245 Navi-A: `obj4[4]`.
        238 | 245 => NaviRomVfx::Obj4 { sub: 4 },
        // 239..=243 NormNav1..5: ROM anim `[2, 0, 0, 0]` -> Action 2 (`obj4[0]` muzzle + `impact 2`, SFX `164`).
        239..=243 => NaviRomVfx::Obj4 { sub: 0 },
        _ => direct(135, 55, -22, None, false, false),
    }
}

/// Total delay duration of a ROM impact script (`sum(step.delay)`).
fn rom_impact_total_delay(tables: Option<&RomVfxTables>, impact_id: u8) -> u32 {
    tables
        .and_then(|t| t.impact_scripts.get(usize::from(impact_id)))
        .map_or(0, |steps| steps.iter().map(|s| u32::from(s.delay)).sum())
}

/// Lead-in ticks from script start to the first applicable strike step (or guard spark when `guarded`).
fn rom_impact_lead_ticks(tables: Option<&RomVfxTables>, impact_id: u8, guarded: bool) -> u32 {
    let Some(steps) = tables.and_then(|t| t.impact_scripts.get(usize::from(impact_id))) else {
        return 0;
    };
    let mut t = 0u32;
    let mut fallback_kind0: Option<u32> = None;
    for step in steps {
        let guard_only = ((step.flags >> 4) & 7) == 4;
        if guarded {
            if guard_only || ((step.flags & 0x20) == 0 && (step.signal != 0 || step.kind == 0)) {
                return t;
            }
        } else if !guard_only {
            if step.signal != 0 {
                return t;
            }
            if step.kind == 0 && fallback_kind0.is_none() {
                fallback_kind0 = Some(t);
            }
        }
        t = t.saturating_add(u32::from(step.delay));
    }
    fallback_kind0.unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_gp_battle::Attempt;
    use std::{env, fs};

    fn synthetic_state(navis: [u16; 2], last_damage: [u16; 2]) -> saito_gp_battle::State {
        saito_gp_battle::State {
            health: saito_gp_battle::Health {
                navis,
                programs: [[0; 3]; 2],
            },
            last_damage,
            stage: 0,
            gauges: Some([0; 2]),
            barriers: [false; 2],
            active_defense: [None; 2],
            paralyzed: [false; 2],
            player_socket_hp: [0; 2],
            opponent_socket_hp: [0; 2],
            destroyed: [[false; 12]; 2],
            turn: 1,
            paths: [[1, 3, 6]; 2],
            spent: [[false; 12]; 2],
            word: Some(0),
        }
    }

    #[test]
    fn event_damage_and_popup_amounts_preserve_overkill_and_ignore_stale_non_damage() {
        let atk = Attempt {
            pair: 1,
            side: Side::Left,
            slot: 1,
            chip: 1,
            tied: false,
        };
        let make = |action, before_hp, after_hp, last_damage| Event {
            action,
            draws: 0,
            before: synthetic_state(before_hp, [0, 0]),
            after: synthetic_state(after_hp, last_damage),
        };

        // Single-hit lethal overkill: 250 vs 20 HP left.
        for action in [
            Action::Program(atk, Impact::NaviOnly),
            Action::SlotAttack {
                side: Side::Left,
                slot: Socket::R,
                chip: 1,
                impact: Impact::NaviOnly,
            },
            Action::Navi {
                side: Side::Left,
                outcome: NaviOutcome::Hit,
            },
            Action::Defense {
                side: Side::Left,
                slot: 6,
                chip: 95,
                impact: Impact::NaviOnly,
            },
        ] {
            let ev = make(action, [500, 20], [500, 0], [0, 250]);
            assert_eq!(event_navi_damage(ev, Side::Left), 0);
            assert_eq!(event_navi_damage(ev, Side::Right), 250);
            assert_eq!(event_max_damage(ev), 250);
            assert_eq!(navi_popup_damage(-20, event_navi_damage(ev, Side::Right)), Some(250));
        }

        // Multi-hit lethal overkill: 3 x 50 = 150 vs 20 HP left.
        let multi = make(
            Action::Program(atk, Impact::Multi(3)),
            [500, 20],
            [500, 0],
            [0, 150],
        );
        assert_eq!(event_max_damage(multi), 150);
        assert_eq!(event_hit_count(multi), 3);
        let hits: Vec<u16> = (0..3).map(|k| split_hit_damage(150, 3, k)).collect();
        assert_eq!(hits, vec![50, 50, 50]);

        // Undershirt staying at 10 HP still shows resolved damage 250.
        let shirt = make(
            Action::Program(atk, Impact::NaviOnly),
            [500, 10],
            [500, 10],
            [0, 250],
        );
        assert_eq!(event_navi_damage(shirt, Side::Right), 250);
        assert_eq!(navi_popup_damage(0, event_navi_damage(shirt, Side::Right)), Some(250));
        // Heal and zero-damage cases keep their existing behavior.
        assert_eq!(navi_popup_damage(30, 0), None);
        assert_eq!(navi_popup_damage(0, 0), None);

        // Counter lethal overkill attributes damage to the original attacker.
        let counter = make(
            Action::Program(atk, Impact::Countered),
            [20, 500],
            [0, 500],
            [250, 0],
        );
        assert_eq!(event_navi_damage(counter, Side::Left), 250);
        assert_eq!(event_navi_damage(counter, Side::Right), 0);
        assert_eq!(event_max_damage(counter), 250);

        // Field uses HP delta, ignoring any stale last_damage value.
        let field = make(Action::Field, [30, 500], [10, 500], [250, 0]);
        assert_eq!(event_navi_damage(field, Side::Left), 20);
        assert_eq!(event_max_damage(field), 20);

        // Non-damaging events never leak stale last_damage.
        for action in [
            Action::SlotIn {
                side: Side::Left,
                slot: Socket::R,
                outcome: SlotOutcome::Insert,
            },
            Action::Restore,
            Action::Selection,
        ] {
            let ev = make(action, [500, 20], [500, 20], [250, 250]);
            assert_eq!(event_max_damage(ev), 0);
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn manual_field_confirmation_preserves_both_deletion_effects() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();
        let mut game = GpSession::new(catalog, [Deck::default(); 2], 0x3f52, 6, 0, false, Lang::ZhHans)
            .unwrap().with_rom_vfx(assets.rom_vfx.clone());
        game.enable_route_input(false);
        let mut before = game.battle().state();
        before.health.navis = [10; 2];
        let mut after = before;
        after.health.navis = [0; 2];
        game.start_event(Event { before, after, action: Action::Field, draws: 0 });
        game.phase_tick = game.contact_tick - 1;
        let mut bursts = [0; 2];
        let mut sounds = Vec::new();
        for age in 0..=KO_VANISH {
            game.tick();
            for fx in game.scene(&mut assets).rom_vfx {
                if let RomVfxEffect::Sprite { cat: 3, sub: 6, side, .. } = fx {
                    bursts[side as usize] += 1;
                }
            }
            if game.take_cues().contains(&AudioCue::Sfx(SFX_VANISH)) {
                sounds.push(age);
            }
            game.confirm();
        }
        assert_eq!(sounds, [63]);
        assert_eq!(bursts, [36, 36]);
        game.tick();
        assert!(matches!(game.active_report_beat(), Some((ReportBeat::NaviDamage { .. }, 0))));
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn lethal_cannon_repeats_the_deletion_effect_before_the_hp_report() {
        let jp = env::var_os("SAITO_EXEGP_ROM").unwrap();
        for path in std::iter::once(jp).chain(env::var_os("SAITO_EXEGP_US_ROM")) {
            let rom = fs::read(path).unwrap();
            let catalog = Catalog::read(&rom).unwrap();
            let mut assets = GpAssets::read(&rom).unwrap();
            let sprite = assets.vfx_sprite(3, 6).unwrap();
            assert_eq!(sprite.script_duration(0), 22);
            assert_eq!(sprite.sample_script(0, 22), Some(0));
            let deck = Deck::default().replacing(&catalog, 1, 1).unwrap();
            for side in [Side::Left, Side::Right] {
                let i = other_side(side) as usize;
                let mut session = GpSession::new(catalog.clone(), [deck; 2], 0x3f52, 0, 0, false, Lang::Native)
                    .unwrap().with_rom_vfx(assets.rom_vfx.clone());
                let mut before = session.battle().state();
                before.health.navis[i] = 10;
                let mut after = before;
                after.health.navis[i] = 0;
                after.last_damage[i] = 60;
                let cannon = Attempt { side, slot: 1, chip: 1, pair: 1, tied: false };
                let action = Action::Program(cannon, Impact::NaviOnly);
                session.start_event(Event { before, after, action, draws: 1 });
                session.actor_page = None;
                session.card_tick = session.announcement_ticks;
                session.phase_tick = session.contact_tick - 1;
                for age in 0..=68 {
                    session.tick();
                    let scene = session.scene(&mut assets);
                    let loser = &scene.fighters[i];
                    assert_eq!(loser.visible, age < 65);
                    assert_eq!(loser.hit_flash, age < 10 || (24..65).contains(&age));
                    assert_eq!(!loser.popups.is_empty(), (23..60).contains(&age));
                    let burst = scene.rom_vfx.iter().find_map(|fx| match *fx {
                        RomVfxEffect::Sprite { cat: 3, sub: 6, side, elapsed, .. } => Some((side, elapsed)),
                        _ => None,
                    });
                    assert_eq!(burst, (24..60).contains(&age).then(|| (other_side(side), age - 24)));
                    assert_eq!(session.take_cues().contains(&AudioCue::Sfx(127)), age == 63);
                }
                let (beat, local) = session.active_report_beat().unwrap();
                assert!(matches!((beat, local), (ReportBeat::NaviDamage { .. }, 0)));
                let (_, message) = session.format_report_beat(beat, beat.text_start(0), [200; 2], &after);
                assert!(message.contains("\n60"), "{message}");
            }
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn guard_cursor_closes_and_flashes_only_the_deploying_navi() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();
        let mut font = crate::PixelFont::new();
        let mut frame = crate::Frame::new();
        let decks = [145, 135].map(|chip| {
            [(0, 200), (1, chip), (3, chip), (6, chip)]
                .into_iter()
                .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap())
        });
        let mut session = GpSession::replay(catalog, decks, 0x3f52, 0, 0, false, Lang::Native, vec![])
            .unwrap()
            .with_rom_vfx(assets.rom_vfx.clone());
        let mut seen = [false; 2];
        for _ in 0..3000 {
            session.tick();
            let cues = session.take_cues();
            let Some(side) = session.current_event.and_then(|e| defense_deploy_side(e.action)) else {
                continue;
            };
            let t = session.phase_tick;
            let scene = session.scene(&mut assets);
            let i = side as usize;
            let cursor = scene.rom_vfx.iter().find_map(|fx| match *fx {
                RomVfxEffect::Sprite { cat: 5, sub: 1, side, script, elapsed, .. } => Some((side, script, elapsed)),
                _ => None,
            });
            let expected = match t {
                110..=123 => Some((side, 10, t - 110)),
                124..=156 => Some((side, 12, t - 124)),
                _ => None,
            };
            assert_eq!(cursor, expected);
            assert_eq!(scene.fighters[i].hit_flash, (124..132).contains(&t));
            assert!(!scene.fighters[1 - i].hit_flash);
            assert_eq!(cues.iter().filter(|c| **c == AudioCue::Sfx(126)).count(), usize::from(t == 124));
            if t == 132 {
                assert!(scene.fighters[i].guard_fly_in.is_none());
                crate::render_scene(&mut assets, &mut font, &scene, &mut frame);
                let locked = frame.rgba.clone();
                let mut without = scene;
                without.rom_vfx.clear();
                crate::render_scene(&mut assets, &mut font, &without, &mut frame);
                let xs: Vec<_> = locked.chunks_exact(4).zip(frame.rgba.chunks_exact(4))
                    .enumerate().filter(|(_, (a, b))| a != b)
                    .map(|(pos, _)| pos % crate::WIDTH).collect();
                let center = [60, 180][i];
                assert_eq!(xs.iter().min(), Some(&(center - 16)));
                assert_eq!(xs.iter().max(), Some(&(center + 15)));
            }
            if t == 157 {
                seen[i] = true;
                if seen == [true; 2] {
                    let step = session.step_index();
                    session.seek_to_step(step).unwrap();
                    assert_eq!(session.guard_cursor(), None);
                    session.tick();
                    assert!(!session.take_cues().contains(&AudioCue::Sfx(126)));
                    assert!(session.step_index() > step);
                    return;
                }
            }
        }
        panic!("missing Guard deployment: {seen:?}");
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn holes_cancel_the_sword_before_warp_and_show_the_attackers_mark() {
        let jp = env::var_os("SAITO_EXEGP_ROM").unwrap();
        for path in std::iter::once(jp).chain(env::var_os("SAITO_EXEGP_US_ROM")) {
            let rom = fs::read(path).unwrap();
            let catalog = Catalog::read(&rom).unwrap();
            let mut assets = GpAssets::read(&rom).unwrap();
            let mut font = crate::PixelFont::new();
            let mut frame = crate::Frame::new();
            let deck = [(0, 200), (1, 177), (exegp_compat::R, 23)]
                .into_iter()
                .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
            for side in [Side::Left, Side::Right] {
                let mut session =
                    GpSession::new(catalog.clone(), [deck; 2], 0xe2ea, 5, 0, true, Lang::Native).unwrap();
                let action = if side == Side::Left {
                    session.set_rom_vfx(assets.rom_vfx.clone());
                    let a = Attempt { side, slot: 1, chip: 177, pair: 1, tied: false };
                    Action::Program(a, Impact::Blocked)
                } else {
                    Action::SlotAttack { side, slot: Socket::R, chip: 23, impact: Impact::Blocked }
                };
                let mut before = session.battle().state();
                before.active_defense[other_side(side) as usize] = Some(145);
                session.start_event(Event { action, before, after: before, draws: 1 });
                let mut sounds = Vec::new();
                let mut frames = 0;
                let mut reply = false;
                for _ in 0..200 {
                    session.tick();
                    if session.current_event.map(|e| e.action) != Some(action) {
                        break;
                    }
                    let t = session.phase_tick;
                    let scene = session.scene(&mut assets);
                    for cue in session.take_cues() {
                        if let AudioCue::Sfx(id) = cue {
                            sounds.push((t, id));
                        }
                    }
                    for f in &scene.fighters {
                        assert!(f.visible && f.offset_x == 0 && f.rom_defense.is_none());
                        assert_eq!(f.pose_token, assets.navi(f.navi_id).unwrap().idle_token(scene.tick));
                    }
                    assert!(scene.vfx.is_empty());
                    if (4..34).contains(&t) {
                        frames += 1;
                        assert!(matches!(scene.rom_vfx.as_slice(),
                            [RomVfxEffect::Sprite { cat: 2, sub: 26, side: s, elapsed, .. }]
                            if *s == side && *elapsed == t - 4));
                        // Verify final pixels, including the mirrored origin and the held small pose.
                        crate::render_scene(&mut assets, &mut font, &scene, &mut frame);
                        let x = if side == Side::Left { 76 } else { 133 };
                        let purple = (22..54)
                            .flat_map(|y| (x..x + 32).map(move |x| (y * crate::WIDTH + x) * 4))
                            .filter(|&i| frame.rgba[i..i + 3] == [206, 132, 239])
                            .count();
                        assert_eq!(purple, if matches!(t, 4 | 5 | 8 | 9) { 475 } else { 280 });
                    } else {
                        assert!(scene.rom_vfx.is_empty());
                    }
                    if t == 40 {
                        let keyword =
                            if session.region == Region::Japan { "あなパネル" } else { "holes" };
                        assert!(scene.message.contains(keyword));
                        reply = true;
                    }
                }
                assert_eq!(sounds, [(2, 108)]);
                assert_eq!(frames, 30);
                assert!(reply);
            }
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn sword_replay_respects_active_air_shoes_and_seek_skips_past_cues() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();
        for (field, first, blocked) in [(5, 0, true), (5, 125, false), (0, 0, false)] {
            let left = [(0, 206), (1, first), (3, 177)]
                .into_iter()
                .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
            let mut s = GpSession::replay(
                catalog.clone(),
                [left, Deck::default()],
                0xe2ea,
                field,
                0,
                true,
                Lang::ZhHans,
                vec![],
            )
            .unwrap()
            .with_rom_vfx(assets.rom_vfx.clone());
            let step = if first == 125 { 2 } else { 1 };
            s.seek_to_step(step).unwrap();
            let ev = s.current_event.unwrap();
            assert!(matches!(ev.action, Action::Program(a, _) if a.chip == 177), "{ev:?}");
            assert_eq!(matches!(ev.action, Action::Program(_, Impact::Blocked)), blocked);
            let scene = s.scene(&mut assets);
            if blocked {
                assert_eq!(ev.before.health.navis, ev.after.health.navis);
                assert!(matches!(scene.rom_vfx.as_slice(), [RomVfxEffect::Sprite { sub: 26, .. }]));
                for _ in 0..40 {
                    s.tick();
                    assert!(!s.take_cues().iter().any(|c| matches!(c, AudioCue::Sfx(_))));
                }
                assert!(s.scene(&mut assets).message.contains("空洞"));
            } else {
                assert_eq!(scene.fighters[0].offset_x, 54);
                assert!(ev.after.health.navis[1] < ev.before.health.navis[1]);
            }
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn guard_reactions_follow_pierce_delete_and_hole_resolution() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();
        let deck = |ids: [u8; 4]| {
            [0, 1, 3, 6].into_iter().zip(ids)
                .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap())
        };
        let battle = |left, right, stage| {
            GpSession::new(catalog.clone(), [deck(left), deck(right)], 0xe2ea, stage, 0, true, Lang::ZhHans)
                .unwrap()
                .with_rom_vfx(assets.rom_vfx.clone())
        };
        let mut cube = battle([200, 145, 40, 89], [239, 129, 0, 0], 0);
        let mut blocked = battle([220, 0, 0, 0], [239, 154, 0, 0], 5);
        let mut floating = battle([220, 125, 0, 0], [239, 154, 0, 0], 5);

        // ShockWave pierces RockCube. Whirlpool hits the same surviving cube.
        for (step, hp) in [(3, 200), (4, 190)] {
            cube.seek_to_step(step).unwrap();
            assert_eq!(cube.battle().state().health.programs[1][0], hp);
            let sc = cube.scene(&mut assets);
            assert_eq!(sc.fighters[1].defense_chip, Some(129));
            assert!(sc.fighters[1].rom_defense.is_some());
        }

        // The same KnightMan attack can reach LifeAura on Hole only with AirShoes.
        for (session, step, reacts) in [(&mut blocked, 3, false), (&mut floating, 4, true)] {
            session.seek_to_step(step).unwrap();
            assert!(matches!(session.current_event.unwrap().action, Action::Navi { side: Side::Left, .. }));
            let sc = session.scene(&mut assets);
            assert_eq!(sc.fighters[1].defense_chip, Some(154));
            assert_eq!(sc.fighters[1].rom_defense.is_some(), reacts);
            assert_eq!(sc.fighters[1].defense_visual.is_some(), reacts);
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn launch_cards_hold_both_actors_and_audio_until_the_last_character() {
        let jp = env::var_os("SAITO_EXEGP_ROM").unwrap();
        for path in std::iter::once(jp).chain(env::var_os("SAITO_EXEGP_US_ROM")) {
            let rom = fs::read(path).unwrap();
            let catalog = Catalog::read(&rom).unwrap();
            let mut assets = GpAssets::read(&rom).unwrap();
            let deck = [(0, 200), (1, 23), (3, 145), (6, 95), (exegp_compat::R, 3)]
                .into_iter()
                .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
            let mut session = GpSession::new(catalog, [deck; 2], 0xe2ea, 0, 0, true, Lang::Native)
                .unwrap()
                .with_rom_vfx(assets.rom_vfx.clone());
            let side = Side::Left;
            let sword = Attempt { side, slot: 1, chip: 23, pair: 1, tied: false };
            let mut before = session.battle().state();
            before.active_defense[1] = Some(145);
            let event = |action| Event { action, before, after: before, draws: 0 };

            for action in [
                Action::Program(sword, Impact::Absorbed),
                Action::SlotAttack { side, slot: Socket::R, chip: 3, impact: Impact::Absorbed },
                Action::Navi { side, outcome: NaviOutcome::Absorbed },
                Action::Defense { side, slot: 6, chip: 95, impact: Impact::Absorbed },
            ] {
                session.set_lang(Lang::Native);
                session.start_event(event(action));
                let mut spawned = false;
                for t in 0..SWAP_SIDE + CARD_TAIL + 80 {
                    if t == 9 && matches!(action, Action::SlotAttack { .. }) {
                        session.set_lang(Lang::ZhHans);
                    }
                    let sc = session.scene(&mut assets);
                    if let Some(defense) = sc.fighters[1].rom_defense {
                        assert_eq!(defense.elapsed, 0);
                        assert!(sc.text_reveal.unwrap() >= visible_chars(&sc.message), "{action:?}");
                        spawned = true;
                        break;
                    }
                    assert!(sc.rom_vfx.is_empty() && sc.vfx.is_empty());
                    assert!(session.take_cues().iter().all(|cue| !matches!(cue, AudioCue::Sfx(_))));
                    for f in sc.fighters {
                        assert_eq!(f.pose_token, assets.navi(f.navi_id).unwrap().idle_token(sc.tick));
                        assert!(f.visible && f.offset_x == 0 && f.defense_visual.is_none());
                    }
                    session.tick();
                }
                assert!(spawned, "{action:?}");
            }

            for action in [
                Action::Program(sword, Impact::Blocked),
                Action::SlotAttack { side, slot: Socket::R, chip: 3, impact: Impact::Miss },
                Action::Navi { side, outcome: NaviOutcome::Miss },
            ] {
                assert_eq!(reacting_defense(&event(action), Side::Right, &deck), None);
            }

            // A sword without a Guard Box target must wait for the same cue.
            let mut unguarded = event(Action::Program(sword, Impact::NaviOnly));
            unguarded.before.active_defense[1] = None;
            unguarded.after = unguarded.before;
            session.start_event(unguarded);
            let mut warps = 0;
            for _ in 0..SWAP_SIDE + CARD_TAIL + 70 {
                session.tick();
                if session.take_cues().contains(&AudioCue::Sfx(SFX_WARP)) {
                    let sc = session.scene(&mut assets);
                    assert!(sc.text_reveal.unwrap() >= visible_chars(&sc.message));
                    warps += 1;
                    session.set_lang(Lang::ZhHans);
                }
            }
            assert_eq!(warps, 1);
        }
    }
}
