//! 60Hz real-time playable Battle Chip GP session driving `saito-gp-battle::Battle`
//! and producing `RenderScene` snapshots + M4A audio cues.

use crate::assets::GpAssets;
use crate::render::{FighterView, HpTone, PipState, Portrait, RenderScene};
use exegp_compat::{Catalog, Deck, Region};
use saito_gp_battle::{
    Action, Battle, DecisionReason, Error, Event, Impact, NaviOutcome, Side, SlotOutcome, Socket,
    Stop,
};

pub const BGM_NAVI_BATTLE: u16 = 12;
pub const BGM_RIVAL_BATTLE: u16 = 13;
pub const BGM_FINAL_BATTLE: u16 = 14;
pub const BGM_VICTORY: u16 = 15;

pub const SFX_GUARD: u16 = 106;
pub const SFX_DAMAGE: u16 = 107;
pub const SFX_SLOT_IN: u16 = 114;
pub const SFX_RECOVER: u16 = 115;
pub const SFX_HIT: u16 = 118;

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

const OPENING_TICKS: u32 = 90;
const STEP_TICKS: u32 = 90;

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

/// A single deterministic Slot-In input recorded at a logical event step boundary.
///
/// Recording inputs by logical `step` (instead of animation frame ticks) ensures saved GP
/// replays remain 100% deterministic even as battle animations evolve.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReplayInput {
    pub step: u32,
    pub side: Side,
    pub socket: Socket,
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
    contact_tick: u32,
    contact_sfx_fired: bool,
    bgm_started: bool,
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
            current_event: None,
            step_index: 0,
            recorded_inputs: Vec::new(),
            replay_script,
            replay_cursor: 0,
            queued_press: [None; 2],
            contact_tick: 24,
            contact_sfx_fired: false,
            bgm_started: false,
            cues: Vec::new(),
        })
    }

    pub fn battle(&self) -> &Battle {
        &self.battle
    }

    pub fn decks(&self) -> [Deck; 2] {
        self.decks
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
        self.current_event = None;
        self.step_index = 0;
        self.replay_cursor = 0;
        self.queued_press = [None; 2];
        self.contact_tick = 24;
        self.contact_sfx_fired = false;
        self.bgm_started = false;
        self.cues.clear();

        if target_step == 0 {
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
        // Keep the sought event visually settled just after contact so stills & scrubs read clearly.
        if self.phase == RunPhase::PlayingStep {
            self.phase_tick = self.contact_tick.min(STEP_TICKS.saturating_sub(1));
            self.contact_sfx_fired = true;
        }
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

    /// Queue a real-time Slot-In button press (`R` or `L`) for `side`.
    /// Rejects empty, destroyed, or already-registered sockets so an invalid
    /// press can never deadlock the player's input queue.
    pub fn press(&mut self, side: Side, slot: Socket) -> bool {
        if self.replay_script.is_some() {
            return false;
        }
        if matches!(self.phase, RunPhase::Finished(_)) {
            return false;
        }
        if side == Side::Right && !self.pvp {
            return false;
        }
        if !self.battle.socket_available(side, slot) {
            return false;
        }
        if self.queued_press[side as usize].is_some() {
            return false;
        }
        self.queued_press[side as usize] = Some(slot);
        true
    }

    /// Drain audio cues emitted since the last call.
    pub fn take_cues(&mut self) -> Vec<AudioCue> {
        std::mem::take(&mut self.cues)
    }

    /// Advance the battle simulation & visual timeline by one 60Hz GBA frame.
    pub fn tick(&mut self) {
        if !self.bgm_started {
            let opp = self.battle.decks()[1].slots()[0];
            let bgm = if matches!(opp, 206 | 207) {
                BGM_FINAL_BATTLE
            } else {
                BGM_NAVI_BATTLE
            };
            self.cues.push(AudioCue::Bgm(bgm));
            self.bgm_started = true;
        }

        self.tick += 1;
        match self.phase {
            RunPhase::Opening => {
                self.phase_tick += 1;
                if self.phase_tick >= OPENING_TICKS {
                    self.advance_next_step();
                }
            }
            RunPhase::PlayingStep => {
                self.phase_tick += 1;
                if !self.contact_sfx_fired && self.phase_tick >= self.contact_tick {
                    self.contact_sfx_fired = true;
                    if let Some(ev) = self.current_event {
                        let ko = ev.after.health.navis.contains(&0);
                        if let Some(sfx) = action_sfx(ev.action, ko) {
                            self.cues.push(AudioCue::Sfx(sfx));
                        }
                    }
                }
                if self.phase_tick >= STEP_TICKS {
                    self.advance_next_step();
                }
            }
            RunPhase::Finished(_) => {
                self.phase_tick = self.phase_tick.saturating_add(1);
            }
        }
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
                    if self.battle.can_press_side(inp.side, inp.socket)
                        && let Ok(ev) = self.battle.press_side(inp.side, inp.socket)
                    {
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
                    if !self.battle.socket_available(side, slot) {
                        self.queued_press[side as usize] = None;
                    } else if self.battle.can_press_side(side, slot) {
                        self.queued_press[side as usize] = None;
                        if let Ok(ev) = self.battle.press_side(side, slot) {
                            self.recorded_inputs.push(ReplayInput {
                                step: cur_step,
                                side,
                                socket: slot,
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
                self.phase_tick = 0;
                self.cues.push(AudioCue::Bgm(BGM_VICTORY));
            }
        }
    }

    fn start_event(&mut self, ev: Event) {
        self.contact_tick = contact_frame(ev.action);
        self.contact_sfx_fired = false;
        self.current_event = Some(ev);
        self.phase = RunPhase::PlayingStep;
        self.phase_tick = 0;
    }

    /// Build the exact `RenderScene` snapshot for the current 60Hz frame.
    pub fn scene(&self, assets: &mut GpAssets) -> RenderScene {
        let state = self.battle.state();
        let before = self.current_event.map(|e| e.before).unwrap_or(state);
        let pending = self.phase == RunPhase::PlayingStep && self.phase_tick < self.contact_tick;
        let shown = if pending { before } else { state };

        let action = self.current_event.map(|e| e.action);
        let ids = self.battle.decks().map(|d| d.slots()[0]);

        let fighters = [Side::Left, Side::Right].map(|side| {
            let i = side as usize;
            let deck = self.battle.decks()[i].slots();
            let path = shown.paths[i];
            let max_hp = self
                .catalog
                .get(ids[i])
                .map_or(500, |c| c.hp);
            let hp = shown.health.navis[i];
            let delta = self
                .current_event
                .map_or(0i32, |e| i32::from(e.after.health.navis[i]) - i32::from(e.before.health.navis[i]));

            let active_step = self.phase == RunPhase::PlayingStep && !pending;
            let just_hit = active_step && delta < 0 && self.phase_tick < self.contact_tick + 26;
            let just_healed = active_step && delta > 0 && self.phase_tick < self.contact_tick + 26;
            let hp_tone = if just_hit || (hp > 0 && u32::from(hp) * 4 <= u32::from(max_hp)) {
                HpTone::Red
            } else if just_healed {
                HpTone::Blue
            } else {
                HpTone::White
            };

            let pips = std::array::from_fn(|j| {
                let slot = path[j];
                let chip_id = deck[slot];
                if chip_id == 0 || shown.spent[i][slot] || shown.health.programs[i][j] == 0 {
                    PipState::Spent
                } else {
                    let chip_max = self.catalog.get(chip_id).map_or(100, |c| c.hp);
                    let cur = shown.health.programs[i][j];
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

            let (pose_token, offset_x) = compute_pose(
                assets,
                ids[i],
                side,
                action,
                self.phase,
                self.phase_tick,
                self.contact_tick,
                active_step && delta < 0,
            );

            let elapsed_hit = self.phase_tick.saturating_sub(self.contact_tick);
            let hit_flash = just_hit && elapsed_hit < 12 && (elapsed_hit / 3).is_multiple_of(2);

            let popup = if !pending && self.phase == RunPhase::PlayingStep {
                let elapsed = self.phase_tick.saturating_sub(self.contact_tick);
                if elapsed < 42 {
                    let lift = (elapsed as i32 / 3).min(10);
                    if delta < 0 {
                        Some((format!("{delta}"), [255, 104, 96, 255], lift))
                    } else if delta > 0 {
                        Some((format!("+{delta}"), [96, 240, 144, 255], lift))
                    } else if is_miss_on(action, side) {
                        Some(("MISS".into(), [235, 235, 255, 255], lift))
                    } else if is_guard_on(action, side) {
                        Some(("GUARD".into(), [120, 228, 255, 255], lift))
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            };

            FighterView {
                navi_id: ids[i],
                hp,
                max_hp,
                hp_tone,
                pips,
                active_pip,
                pose_token,
                offset_x,
                hit_flash,
                defense_chip: shown.active_defense[i],
                paralyzed: shown.paralyzed[i],
                popup,
            }
        });

        let slot_in_flash = match action {
            Some(Action::SlotIn { side, slot, .. }) if self.phase == RunPhase::PlayingStep => {
                Some((side, slot == Socket::R))
            }
            _ => None,
        };

        let (portrait, message) = self.format_dialog(pending, &shown);
        let in_action = matches!(
            action,
            Some(
                Action::Program(..)
                    | Action::SlotAttack { .. }
                    | Action::Defense { .. }
                    | Action::Navi { .. }
            )
        ) && self.phase == RunPhase::PlayingStep;
        RenderScene {
            tick: self.tick,
            bg_id: self.bg_id,
            stage: shown.stage,
            turn: shown.turn as u8,
            fighters,
            gauges: shown.gauges.unwrap_or([0, 0]),
            slot_in_flash,
            portrait,
            message,
            show_prompt_arrow: matches!(self.phase, RunPhase::Opening | RunPhase::Finished(_)),
            in_action,
        }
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
        match self.phase {
            RunPhase::Opening => {
                let text = match (self.lang, self.region) {
                    (Lang::ZhHans, _) => "战斗开始！\n按 R / L 键可随时 Slot-In！".into(),
                    (Lang::Native, Region::Japan) => "バトルスタート！".into(),
                    (Lang::Native, Region::Us) => "BATTLE START!".into(),
                };
                return (Portrait::MrProg, text);
            }
            RunPhase::Finished(stop) => {
                let text = match stop {
                    Stop::KnockedOut(loser) => {
                        let winner = other_side(loser);
                        let wname = self.chip_name(self.battle.decks()[winner as usize].slots()[0]);
                        match (self.lang, self.region) {
                            (Lang::ZhHans, _) => {
                                format!("战斗结束！\n{} {wname} 获胜！", self.side_label(winner))
                            }
                            (Lang::Native, Region::Japan) => format!("{wname} の しょうり！"),
                            (Lang::Native, Region::Us) => format!("{wname} WINS!"),
                        }
                    }
                    Stop::Decided(d) => {
                        let wname = self.chip_name(self.battle.decks()[d.winner as usize].slots()[0]);
                        let why = match (self.lang, d.reason) {
                            (Lang::ZhHans, DecisionReason::Destroyed([l, r])) => {
                                format!("击破芯片 {l}/{r}")
                            }
                            (Lang::ZhHans, DecisionReason::HpLost([l, r])) => {
                                format!("损失HP {l}/{r}")
                            }
                            (Lang::ZhHans, DecisionReason::Lottery) => "抽签决胜".into(),
                            (Lang::Native, DecisionReason::Destroyed([l, r])) => {
                                format!("Broken {l}/{r}")
                            }
                            (Lang::Native, DecisionReason::HpLost([l, r])) => {
                                format!("HP Lost {l}/{r}")
                            }
                            (Lang::Native, DecisionReason::Lottery) => "Lottery".into(),
                        };
                        match (self.lang, self.region) {
                            (Lang::ZhHans, _) => format!("第10回合判定：{wname} 获胜！\n({why})"),
                            _ => format!("DECISION: {wname} WINS!\n({why})"),
                        }
                    }
                    _ => "战斗结束".into(),
                };
                return (Portrait::MrProg, text);
            }
            RunPhase::PlayingStep => {}
        }

        let Some(ev) = self.current_event else {
            return (Portrait::MrProg, String::new());
        };
        let ids = self.battle.decks().map(|d| d.slots()[0]);
        let dmg = |side: Side| {
            let foe = other_side(side) as usize;
            i32::from(ev.before.health.navis[foe]) - i32::from(ev.after.health.navis[foe])
        };

        let slot_hp = |side: Side, slot: usize| -> u16 {
            let i = side as usize;
            if slot == 0 {
                shown.health.navis[i]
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
        let card_portrait = |side: Side, slot: usize, chip_id: u8| -> Portrait {
            let max_hp = self.catalog.get(chip_id).map_or(100, |c| c.hp);
            let hp = slot_hp(side, slot);
            Portrait::Card {
                chip_id,
                hp,
                max_hp,
            }
        };

        match ev.action {
            Action::Program(a, impact) => {
                let nname = self.chip_name(ids[a.side as usize]);
                let cname = self.chip_name(a.chip);
                let line1 = match (self.lang, self.region) {
                    (Lang::ZhHans, _) => format!("\x01{nname}\x02 使用了\n\x01{cname}\x02！"),
                    (Lang::Native, Region::Japan) => format!("\x01{nname}\x02は\n\x01{cname}\x02をセットした！"),
                    (Lang::Native, Region::Us) => format!("\x01{nname}\x02 used\n\x01{cname}\x02!"),
                };
                let line2 = if pending {
                    String::new()
                } else {
                    self.impact_text(impact, dmg(a.side))
                };
                let msg = if line2.is_empty() {
                    line1
                } else {
                    format!("{line1}\n{line2}")
                };
                (card_portrait(a.side, a.slot, a.chip), msg)
            }
            Action::SlotAttack {
                side,
                slot,
                chip,
                impact,
            } => {
                let nname = self.chip_name(ids[side as usize]);
                let cname = self.chip_name(chip);
                let line1 = match self.lang {
                    Lang::ZhHans => format!("\x01{nname}\x02 {slot:?}插入\n\x01{cname}\x02！"),
                    Lang::Native => format!("\x01{nname}\x02 {slot:?} SLOT-IN\n\x01{cname}\x02!"),
                };
                let line2 = if pending {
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
                (card_portrait(side, deck_slot, chip), msg)
            }
            Action::Defense {
                side,
                slot,
                chip,
                impact,
            } => {
                let cname = self.chip_name(chip);
                let line1 = match self.lang {
                    Lang::ZhHans => format!("\x01{cname}\x02 触发！"),
                    Lang::Native => format!("\x01{cname}\x02!"),
                };
                let line2 = if pending {
                    String::new()
                } else {
                    self.impact_text(impact, dmg(side))
                };
                (card_portrait(side, slot, chip), format!("{line1}\n{line2}"))
            }
            Action::Navi { side, outcome } => {
                let nname = self.chip_name(ids[side as usize]);
                let line1 = match self.lang {
                    Lang::ZhHans => format!("\x01{nname}\x02 发动攻击！"),
                    Lang::Native => format!("\x01{nname}\x02 ATTACK!"),
                };
                let line2 = if pending {
                    String::new()
                } else {
                    match (self.lang, outcome) {
                        (Lang::ZhHans, NaviOutcome::Hit) => format!("造成 {} 点伤害！", dmg(side)),
                        (Lang::ZhHans, NaviOutcome::Miss) => "攻击落空了！".into(),
                        (Lang::ZhHans, NaviOutcome::Absorbed) => "被防护罩挡下了！".into(),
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
                (card_portrait(side, 0, ids[side as usize]), msg)
            }
            Action::SlotIn {
                side,
                slot,
                outcome,
            } => {
                let text = match (self.lang, outcome) {
                    (Lang::ZhHans, SlotOutcome::Insert) => {
                        format!("{} {slot:?}槽 Slot-In 成功！", self.side_label(side))
                    }
                    (Lang::ZhHans, SlotOutcome::Short) => {
                        format!("{} {slot:?}槽 Slot-In 未触发！", self.side_label(side))
                    }
                    (Lang::ZhHans, SlotOutcome::Unavailable) => {
                        format!("{} {slot:?}槽 已无法插入！", self.side_label(side))
                    }
                    (Lang::Native, SlotOutcome::Insert) => format!("{slot:?} SLOT-IN ENTRY!"),
                    (Lang::Native, _) => format!("{slot:?} SLOT-IN FAILED!"),
                };
                (Portrait::MrProg, text)
            }
            Action::Field => {
                let sname = self.stage_name(ev.before.stage);
                let text = match self.lang {
                    Lang::ZhHans => format!("{sname} 回合末结算！"),
                    Lang::Native => format!("{sname} FIELD EFFECT!"),
                };
                (Portrait::MrProg, text)
            }
            Action::Restore => {
                let text = match self.lang {
                    Lang::ZhHans => "回合结束，双方恢复芯片 SP！".into(),
                    Lang::Native => "TURN END - SP RESTORED!".into(),
                };
                (Portrait::MrProg, text)
            }
            Action::Selection => {
                let text = match self.lang {
                    Lang::ZhHans => format!("第 {} 回合！双方完成选槽！", ev.after.turn),
                    Lang::Native => format!("TURN {} - DECK SELECTED!", ev.after.turn),
                };
                (Portrait::MrProg, text)
            }
            Action::Decision(_) => (Portrait::MrProg, "第 10 回合胜负判定！".into()),
        }
    }

    fn impact_text(&self, impact: Impact, dmg: i32) -> String {
        match (self.lang, impact) {
            (Lang::ZhHans, Impact::Miss) => "攻击未命中！".into(),
            (Lang::ZhHans, Impact::Blocked) => "被空洞阻挡了！".into(),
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
            (Lang::ZhHans, Impact::Deleted { slot: Some(s) }) => format!("删除了对方 {s:02} 槽！"),
            (Lang::ZhHans, Impact::Deleted { slot: None }) => "删除未命中！".into(),
            (Lang::ZhHans, Impact::Jealousy { destroyed }) => {
                format!("删除对方 {destroyed} 枚插槽芯片！")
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
                if battle.can_press_side(inp.side, inp.socket)
                    && battle.press_side(inp.side, inp.socket).is_ok()
                {
                    step += 1;
                    fired = true;
                }
            }
            break;
        }
        if !fired {
            match battle.advance() {
                Ok(_) => step += 1,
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

fn contact_frame(action: Action) -> u32 {
    match action {
        Action::Program(a, _) => match a.chip {
            1..=7 => 12,
            16..=22 => 36,
            23..=38 | 175 | 177..=179 => 20,
            52 => 39,
            _ => 18,
        },
        Action::Navi { .. } => 34,
        Action::SlotAttack { .. } => 16,
        Action::Defense { .. } => 20,
        _ => 10,
    }
}

fn action_sfx(action: Action, ko: bool) -> Option<u16> {
    if ko {
        return Some(SFX_DAMAGE);
    }
    match action {
        Action::SlotIn {
            outcome: SlotOutcome::Insert,
            ..
        } => Some(SFX_SLOT_IN),
        Action::Program(_, impact)
        | Action::SlotAttack { impact, .. }
        | Action::Defense { impact, .. } => match impact {
            Impact::Barrier | Impact::DefenseSet | Impact::Absorbed | Impact::Blocked => {
                Some(SFX_GUARD)
            }
            Impact::Recover | Impact::Buff { .. } | Impact::Gauge { .. } => Some(SFX_RECOVER),
            Impact::Miss | Impact::FieldFailed | Impact::BuffFailed | Impact::Paralyzed => None,
            _ => Some(SFX_HIT),
        },
        Action::Navi { outcome, .. } => match outcome {
            NaviOutcome::Hit => Some(SFX_HIT),
            NaviOutcome::Absorbed => Some(SFX_GUARD),
            NaviOutcome::Countered => Some(SFX_DAMAGE),
            NaviOutcome::Miss | NaviOutcome::Paralyzed => None,
        },
        Action::Field => Some(SFX_DAMAGE),
        _ => None,
    }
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

fn is_guard_on(action: Option<Action>, defender: Side) -> bool {
    match action {
        Some(Action::Program(a, Impact::Absorbed | Impact::Blocked)) => {
            other_side(a.side) == defender
        }
        Some(Action::SlotAttack {
            side,
            impact: Impact::Absorbed | Impact::Blocked,
            ..
        }) => other_side(side) == defender,
        Some(Action::Navi {
            side,
            outcome: NaviOutcome::Absorbed,
        }) => other_side(side) == defender,
        _ => false,
    }
}

#[allow(clippy::too_many_arguments)]
fn compute_pose(
    assets: &mut GpAssets,
    navi_id: u8,
    side: Side,
    action: Option<Action>,
    phase: RunPhase,
    phase_tick: u32,
    contact_tick: u32,
    took_damage: bool,
) -> (u8, i32) {
    let Some(sprite) = assets.navi(navi_id) else {
        return (0, 0);
    };
    let sample_script = |script_idx: usize, t: u32| -> u8 {
        let frames = &sprite.scripts[script_idx.min(sprite.scripts.len() - 1)];
        frames[(t as usize).min(frames.len() - 1)]
    };

    if phase != RunPhase::PlayingStep {
        return (0, 0);
    }

    // Hurt recoil on defender after contact frame!
    if took_damage && phase_tick >= contact_tick {
        let dt = phase_tick - contact_tick;
        let tok = sample_script(3, dt);
        let dir = if side == Side::Left { -1 } else { 1 };
        let shake = if dt < 12 {
            dir * (if (dt / 2).is_multiple_of(2) { 3 } else { 1 })
        } else {
            0
        };
        return (tok, shake);
    }

    // Actor attack / guard pose!
    let (actor_side, chip_id, is_defense) = match action {
        Some(Action::Program(a, impact)) => (
            Some(a.side),
            a.chip,
            matches!(impact, Impact::Barrier | Impact::DefenseSet),
        ),
        Some(Action::SlotAttack {
            side, chip, impact, ..
        })
        | Some(Action::Defense {
            side, chip, impact, ..
        }) => (
            Some(side),
            chip,
            matches!(impact, Impact::Barrier | Impact::DefenseSet),
        ),
        Some(Action::Navi { side, outcome }) if outcome != NaviOutcome::Paralyzed => {
            (Some(side), navi_id, false)
        }
        _ => (None, 0, false),
    };

    if actor_side != Some(side) {
        return (0, 0);
    }

    if is_defense {
        // Script 6 is the vanish/shadow-only token on several Navis (e.g. ColoredMan);
        // keep the Navi standing visibly in idle while the barrier/aura ring appears.
        return (0, 0);
    }

    let script = match chip_id {
        23..=38 | 175 | 177..=179 => {
            if phase_tick < 12 {
                18
            } else if phase_tick < 28 {
                19
            } else {
                0
            }
        }
        16..=22 | 72..=74 | 95..=97 | 107..=109 => {
            if phase_tick < 18 {
                15
            } else if phase_tick < 42 {
                16
            } else {
                0
            }
        }
        200..=238 | 240..=248 => {
            if phase_tick < 24 {
                8
            } else if phase_tick < 36 {
                9
            } else if phase_tick < 52 {
                10
            } else {
                0
            }
        }
        _ => {
            if phase_tick < 10 {
                11
            } else if phase_tick < 30 {
                12
            } else if phase_tick < 44 {
                13
            } else {
                0
            }
        }
    };
    let tok = if script == 0 {
        0
    } else {
        sample_script(script, phase_tick)
    };
    let lunge = if matches!(chip_id, 23..=38 | 175 | 177..=179) && (8..30).contains(&phase_tick) {
        if side == Side::Left { 10 } else { -10 }
    } else {
        0
    };
    (tok, lunge)
}
