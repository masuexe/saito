//! Resolve physical slot pairs. The host schedules the separate R13 Navi,
//! field and selection operations. No timing or Slot-In input is inferred.

mod engine;
mod mirror;
use super::{
    Battle, Error, Input, Program, Side, Source,
    initiative::{self, Order, Reason, Record},
    selection::{draw, slot_paths},
};
use crate::{Catalog, Chip, Deck};
pub use engine::ActionResult;
pub use mirror::{Decision, DecisionReason, SlotEntry, SlotOutcome, Socket};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attempt {
    /// One-based position along the path, independent of the physical slot.
    pub pair: usize,
    pub side: Side,
    pub slot: usize,
    pub chip: u8,
    /// True only for the first action of a comparison decided by a draw.
    pub tied: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Forecast {
    /// A preceding effect requires a manual decision in the deck-based trial.
    pub blocked: bool,
    pub word: Option<u16>,
    pub order: Order,
    /// Remaining chip HP in left/right order at the start of this pair.
    pub chip_hp: [u16; 2],
}

/// Chip targets are physical slots on the other deck, even for empty positions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Impact {
    Field(u8),
    FieldFailed,
    Blocked,
    Barrier,
    DefenseSet,
    DefenseHit {
        destroyed: bool,
    },
    Absorbed,
    Countered,
    Multi(u8),
    Miss,
    Recover,
    BadMed,
    Buff {
        slot: usize,
        delta: u16,
    },
    BuffFailed,
    Gauge {
        side: Side,
        delta: i8,
    },
    Evasion {
        side: Side,
        delta: i8,
    },
    Wind {
        blown: bool,
    },
    Deleted {
        slot: Option<usize>,
    },
    Jealousy {
        destroyed: u8,
    },
    MindControl,
    Paralyzed,
    /// The opposing Navi lost HP with no additional program target.
    NaviOnly,
    /// Counts include spent positions. Individual losses are in the two states.
    All {
        affected: u8,
        destroyed: u8,
    },
    Hit {
        slot: usize,
        before: u16,
        after: u16,
    },
}

#[derive(Clone, Debug)]
pub struct Prediction {
    pub action: Attempt,
    pub draws: u8,
    pub impact: Impact,
    /// A speculative branch. Keep the original turn for undo or manual input.
    pub next: Turn,
}

/// Why an automatic attempt cannot be committed. The inspector can still
/// use manual settlement. Callers must not consume any draws on failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PredictionError {
    Unexpected(Status),
    UnverifiedMaximum,
    UnverifiedBarrier,
    MissingWord,
    Battle(Error),
    LethalHit(Side),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ready(Attempt),
    NeedsWord { pair: usize },
    KnockedOut(Side),
    Complete,
    FieldSettled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The caller confirms the chip effect should resolve.
    Hit,
    /// HP after the attempt, including the case where neither side changed.
    Observed([u16; 2]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnError {
    Unexpected(Status),
    Battle(Error),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Barrier {
    None,
    Active,
    // An HP observation alone cannot distinguish a miss from absorption.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Settlement {
    Pending,
    Field,
    Decided,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DefenseSlot {
    None,
    Active { slot: usize },
    PendingDeathCounter { slot: usize },
}

#[derive(Clone, Debug)]
pub struct Turn {
    battle: Battle,
    paths: [[usize; 3]; 2],
    closed: [[bool; 3]; 2],
    live: Option<u16>,
    /// None preserves the fixed R9 comparison (neutral, 89/75).
    stage: Option<u8>,
    mirror: bool,
    manual_slots: bool,
    ai_slotin_enabled: bool,
    registered_on: [[Option<u32>; 2]; 2],
    socket_broken: [[bool; 2]; 2],
    settlement: Settlement,
    barriers: [Barrier; 2],
    defense: [DefenseSlot; 2],
    slot6_done: [bool; 2],
    ap: [[u16; 12]; 2],
    acc: [[u8; 12]; 2],
    aux: [[u16; 12]; 2],
    evasion: [u8; 2],
    last_navi_damage: [u16; 2],
}

// The low-HP branch takes the low byte of HP - 10 as the damage.
// At the threshold + 1 the normal subtraction leaves just 1 HP.
fn field_damage(hp: u16, damage: u16) -> u16 {
    if hp <= damage {
        if hp < 10 { 0 } else { 10 }
    } else {
        hp - damage
    }
}

enum Attack {
    Program(Attempt),
    Socket { side: Side, slot: Socket, tied: bool },
    Navi { side: Side, tied: bool },
    Defense { side: Side, slot: usize, tied: bool },
}

// Muramasa uses HP at the instant of the hit. Missing 1–9 HP still
// consumes the target draw, even though both targets take zero damage.
fn muramasa_damage(maximum: u16, current: u16) -> u16 {
    match maximum - current {
        0 => 10,
        missing => missing / 10 * 10,
    }
}

impl Turn {
    pub fn new(
        catalog: &Catalog,
        decks: [Deck; 2],
        maximum: [u16; 2],
        seed: u16,
    ) -> Result<Self, Error> {
        let mut turn = Self {
            battle: Battle::new(catalog, decks.map(Some), maximum)?,
            paths: slot_paths(seed),
            closed: [[false; 3]; 2],
            live: Some(initiative::opening_word(seed)),
            stage: None,
            mirror: false,
            manual_slots: false,
            ai_slotin_enabled: true,
            registered_on: [[None; 2]; 2],
            socket_broken: [[false; 2]; 2],
            settlement: Settlement::Pending,
            barriers: [Barrier::None; 2],
            defense: [DefenseSlot::None; 2],
            slot6_done: [false; 2],
            ap: [[0; 12]; 2],
            acc: [[0; 12]; 2],
            aux: [[0; 12]; 2],
            evasion: [0; 2],
            last_navi_damage: [0; 2],
        };
        turn.init_engine_state();
        Ok(turn)
    }

    /// Program trial with the Navis from the two physical decks.
    pub fn for_stage(
        catalog: &Catalog,
        decks: [Deck; 2],
        seed: u16,
        stage: u8,
    ) -> Result<Self, Error> {
        if stage > 6 {
            return Err(Error::UnsupportedStage(stage));
        }
        let maximum = decks.map(|d| catalog.get(d.slots()[0]).map_or(0, |c| c.hp));
        let mut turn = Self::new(catalog, decks, maximum, seed)?;
        turn.stage = Some(stage);
        Ok(turn)
    }

    pub fn paths(&self) -> [[usize; 3]; 2] {
        self.paths
    }

    pub fn stage(&self) -> Option<u8> {
        self.stage
    }

    fn navi(&self, side: Side) -> (u8, u8) {
        if self.stage.is_none() {
            return (0, [89, 75][side as usize]);
        }
        let id = self.battle.slots(side).unwrap()[0].id;
        let navi = self.battle.catalog.get(id).unwrap();
        (navi.element, navi.defense)
    }

    fn limit(&self, side: Side, accuracy: u8) -> i32 {
        let water_penalty = self.stage == Some(2) && self.navi(side).0 != 2;
        100 + i32::from(accuracy)
            - i32::from(self.navi(side.other()).1)
            - 15 * i32::from(water_penalty)
    }

    fn is_barrier(chip: &Chip) -> bool {
        (chip.id, chip.effect_word, chip.ap, chip.sp, chip.accuracy) == (145, 0x0283, 0, 200, 100)
    }

    fn field_setter(chip: &Chip) -> Option<u8> {
        if !(184..=190).contains(&chip.id) {
            return None;
        }
        let dest = [1, 2, 3, 4, 6, 5, 0][usize::from(chip.id - 184)];
        ((chip.effect_word, chip.ap, chip.sp, chip.accuracy)
            == (0x00e0 | u16::from(dest), 0, 60, 100))
            .then_some(dest)
    }

    // Field setters, holes and barrier activation bypass accuracy and targeting.
    fn before_accuracy(&self, chip: &Chip) -> Option<Impact> {
        let stage = self.stage?;
        if Self::is_barrier(chip) {
            return Some(Impact::Barrier);
        }
        if let Some(dest) = Self::field_setter(chip) {
            return Some(Impact::Field(dest));
        }
        const BLOCKED: [u16; 15] = [
            0x0011, 0x0031, 0x0032, 0x0033, 0x0034, 0x0040, 0x0805, 0x0821, 0x1022, 0x1030, 0x1040,
            0x2030, 0x2800, 0x3030, 0x4030,
        ];
        (stage == 5 && BLOCKED.contains(&chip.effect_word)).then_some(Impact::Blocked)
    }

    pub fn barrier_active(&self, side: Side) -> bool {
        self.barriers[side as usize] == Barrier::Active
    }

    /// Whether end-of-turn settlement emits a separate `Action::Field` event
    /// (1 draw) before `Action::Restore` / `Action::Decision` (0 draws).
    pub fn has_separate_field_phase(&self) -> bool {
        let barrier = self.barriers.contains(&Barrier::Active)
            || (self.mirror && self.has_any_defense_for_field_phase());
        let field = match self.stage {
            Some(6) => true,
            Some(1) => [Side::Left, Side::Right]
                .into_iter()
                .any(|side| self.navi(side).0 != 1),
            Some(3) => [Side::Left, Side::Right]
                .into_iter()
                .any(|side| self.navi(side).0 == 3),
            _ => false,
        };
        barrier || field
    }

    /// Only continuous previews can track a known shield through the Navi
    /// phase. An external observation may have consumed it without a trace.
    pub fn has_unresolved_barrier(&self) -> bool {
        self.barriers.contains(&Barrier::Unknown)
            || (!(self.mirror && self.stage.is_some()) && self.barriers.contains(&Barrier::Active))
    }

    pub fn can_confirm_hit(&self, chip: u8) -> bool {
        let Some(card) = self.battle.catalog.get(chip) else {
            return false;
        };
        if self.stage.is_none() {
            return card.has_verified_effect();
        }
        if self.before_accuracy(card).is_some() {
            return false;
        }
        match card.program() {
            None => false,
            Some(Program::Recover) => true,
            Some(_) => matches!(self.status(), Status::Ready(a)
                if self.barriers[a.side.other() as usize] == Barrier::None),
        }
    }

    fn hit(&mut self, action: Attempt) -> Result<(), Error> {
        let mut scale = 10;
        if let Some(stage) = self.stage {
            if !self.can_confirm_hit(action.chip) {
                return Err(Error::UnsupportedChip(action.chip));
            }
            let e = self.battle.catalog.get(action.chip).unwrap().element;
            let same = e != 0 && e == self.navi(action.side).0;
            let field = matches!((e, stage), (1, 3) | (4, 2 | 4));
            let weakness = super::hits_weakness(e, self.navi(action.side.other()).0);
            scale += 6 * (u32::from(same) + u32::from(field) + u32::from(weakness));
        }
        self.battle
            .resolve_scaled(0, action.side, Source::Slot(action.slot), scale)?;
        Ok(())
    }

    pub fn hp(&self) -> [u16; 2] {
        self.battle.hp()
    }

    /// Full resolved Navi damage from the most recent action, before HP clamping.
    pub fn last_navi_damage(&self) -> [u16; 2] {
        self.last_navi_damage
    }

    fn record(&self, side: Side, index: usize) -> Record {
        let i = side as usize;
        if self.closed[i][index] {
            return Record::default();
        }
        let slot = self.battle.slots(side).unwrap()[self.paths[i][index]];
        let Some(chip) = self.battle.catalog.get(slot.id) else {
            return Record::default();
        };
        Record {
            hp: slot.hp,
            ..Record::from(chip)
        }
    }

    /// Estimated word immediately before the next action. None after an
    /// unmeasured effect or a stop condition. Never use this for a new turn.
    pub fn word(&self) -> Option<u16> {
        self.live
    }

    fn pair(&self, index: usize) -> Forecast {
        Forecast {
            blocked: false,
            chip_hp: [Side::Left, Side::Right].map(|side| {
                self.chip_hp(side, self.paths[side as usize][index])
                    .unwrap()
            }),
            order: initiative::compare_with_skip(
                self.record(Side::Left, index),
                self.record(Side::Right, index),
                self.live,
                u8::from(self.ai_slotin_enabled),
            ),
            word: self.live,
        }
    }

    fn attempt(&self, index: usize) -> Option<Status> {
        let pair = index + 1;
        let order = self.pair(index).order;
        let side = match order {
            Order::Skip => return None,
            Order::NeedsState => return Some(Status::NeedsWord { pair }),
            Order::Only(side) | Order::First(side, _) => side,
        };
        let slot = self.paths[side as usize][index];
        let chip = self.battle.slots(side).unwrap()[slot].id;
        Some(Status::Ready(Attempt {
            pair,
            side,
            slot,
            chip,
            tied: matches!(order, Order::First(_, Reason::Tie)),
        }))
    }

    pub fn status(&self) -> Status {
        if self.settlement != Settlement::Pending {
            return Status::FieldSettled;
        }
        for side in [Side::Left, Side::Right] {
            if self.hp()[side as usize] == 0 {
                return Status::KnockedOut(side);
            }
        }
        (0..3)
            .find_map(|i| self.attempt(i))
            .unwrap_or(Status::Complete)
    }

    /// R12 starts after the intervening Navi actions. Supply both living
    /// Navis' HP at that point and use observe_chip for any chip losses.
    /// The returned branch is terminal, even when both sides survive.
    pub fn field_phase(&self, hp: [u16; 2]) -> Result<Self, TurnError> {
        let status = self.status();
        let (Status::Complete, Some(stage), false) =
            (status, self.stage, self.has_unresolved_barrier())
        else {
            return Err(TurnError::Unexpected(status));
        };
        let mut next = self.clone();
        next.last_navi_damage = [0; 2];
        next.battle.observe(0, hp).map_err(TurnError::Battle)?;
        let mut result = hp;
        for side in [Side::Left, Side::Right] {
            let i = side as usize;
            if hp[i] == 0 {
                return Err(TurnError::Battle(Error::KnockedOut(side)));
            }
            let element = self.navi(side).0;
            result[i] = match stage {
                1 if element != 1 => field_damage(hp[i], 50),
                3 if element == 3 => hp[i].saturating_add(50).min(self.battle.maximum[i]),
                6 => {
                    for slot in self.paths[i] {
                        let before = self.chip_hp(side, slot).unwrap();
                        if before > 0 {
                            next.battle
                                .apply(0, Input::ObserveChip(side, slot, before.saturating_sub(20)))
                                .map_err(TurnError::Battle)?;
                        }
                    }
                    field_damage(hp[i], 20)
                }
                _ => hp[i],
            };
            next.last_navi_damage[i] = hp[i].saturating_sub(result[i]);
        }
        next.battle.observe(0, result).map_err(TurnError::Battle)?;
        next.barriers = [Barrier::None; 2];
        next.defense = [DefenseSlot::None; 2];
        next.settlement = Settlement::Field;
        next.live = None;
        Ok(next)
    }

    pub fn number(&self) -> u32 {
        self.battle.turn()
    }

    /// R13 low-level operations. The caller checks the opening route and
    /// schedules 239, then 200, once each. A miss still advances the word.
    pub fn predict_navi(&self, side: Side) -> Result<(Self, bool, u8), TurnError> {
        let status = self.status();
        let (Status::Complete, Some(1 | 6), Some(mut word)) = (status, self.stage, self.live)
        else {
            return Err(TurnError::Unexpected(status));
        };
        if self.barriers[side.other() as usize] != Barrier::None {
            return Err(TurnError::Unexpected(status));
        }
        let id = self.battle.slots(side).unwrap()[0].id;
        let draws = match (side, id) {
            (Side::Right, 239) => 4,
            (Side::Left, 200) => 3,
            _ => return Err(TurnError::Battle(Error::UnsupportedChip(id))),
        };
        for _ in 0..draws {
            draw(&mut word);
        }
        let mut next = self.clone();
        next.last_navi_damage = [0; 2];
        next.live = Some(word);
        let card = self.battle.catalog.get(id).unwrap();
        if side == Side::Right && i32::from(word % 99 + 1) > self.limit(side, card.accuracy) {
            return Ok((next, false, draws));
        }
        let foe = side.other();
        next.battle
            .resolve(0, side, Source::Slot(0))
            .map_err(TurnError::Battle)?;
        if next.hp().contains(&0) {
            return Err(TurnError::Battle(Error::KnockedOut(foe)));
        }
        next.last_navi_damage[foe as usize] = self.hp()[foe as usize] - next.hp()[foe as usize];
        if side == Side::Left
            && let Some(slot) = self.last_living(foe)
        {
            let hp = self.chip_hp(foe, slot).unwrap().saturating_sub(card.ap);
            next.battle
                .apply(0, Input::ObserveChip(foe, slot, hp))
                .map_err(TurnError::Battle)?;
        }
        Ok((next, true, draws))
    }

    fn last_living(&self, side: Side) -> Option<usize> {
        self.paths[side as usize]
            .into_iter()
            .rev()
            .find(|&i| self.chip_hp(side, i).is_some_and(|hp| hp > 0))
    }

    /// Only measured automatic settlements retain a selection seed.
    /// A manual field_phase observation always leaves the word unknown.
    pub fn settle_field(&self) -> Result<Self, TurnError> {
        if !(matches!(self.stage, Some(1 | 6)) || self.mirror && self.stage.is_some()) {
            return Err(TurnError::Unexpected(self.status()));
        }
        let Some(mut word) = self.live else {
            return Err(TurnError::Unexpected(self.status()));
        };
        let mut next = self.field_phase(self.hp())?;
        if self.ai_slotin_enabled {
            next.live = Some(draw(&mut word));
        } else {
            next.live = Some(word);
        }
        Ok(next)
    }

    pub fn reselect(&self) -> Result<Self, TurnError> {
        let (next, _, _) = self.reselect_with_ai(&mut [0; 2])?;
        Ok(next)
    }

    /// Advance turn, run `gBattleStageArrayInit` (respecting MindControl `0x80`),
    /// and run Turn-Start AI Slot-In (`0x0802E978`) when `ai_slotin_enabled`.
    /// Returns `(next_turn, draw_count, optional_queued_opponent_socket)`.
    pub fn reselect_with_ai(
        &self,
        gauges: &mut [u8; 2],
    ) -> Result<(Self, u8, Option<Socket>), TurnError> {
        if self.mirror && self.number() >= 10 {
            return Err(TurnError::Unexpected(self.status()));
        }
        let (Settlement::Field, Some(mut word), false) =
            (self.settlement, self.live, self.has_unresolved_barrier())
        else {
            return Err(TurnError::Unexpected(self.status()));
        };
        let mut next = self.clone();
        next.last_navi_damage = [0; 2];
        next.restore_turn_records()?;
        next.battle
            .apply(0, Input::NextTurn)
            .map_err(TurnError::Battle)?;
        let mut draws = 0u8;
        for side in [Side::Left, Side::Right] {
            let i = side as usize;
            if next.aux[i][0] & 0x80 != 0 {
                // MindControl (`0x0003`): keep previous path and clear bit 0x80.
                next.aux[i][0] &= 0x7F;
            } else {
                let mut cur = 0usize;
                for (step, slot) in next.paths[i].iter_mut().enumerate() {
                    draws += 1;
                    cur += (step + 1) + usize::from(draw(&mut word) & 1);
                    *slot = cur;
                }
            }
        }
        next.closed = [[false; 3]; 2];
        next.settlement = Settlement::Pending;
        let mut queued = None;
        if next.ai_slotin_enabled {
            let (q, ai_draws) = next.turn_start_ai_slotin(gauges, &mut word);
            draws += ai_draws;
            queued = q;
        }
        next.live = Some(word);
        Ok((next, draws, queued))
    }

    /// A89J 0x08028F68, Action Plan redraw. The second candidate is
    /// disfavored only when it is empty and the first still has HP.
    pub fn redraw_path(&mut self, side: Side) -> bool {
        let Some(mut word) = self.live else { return false };
        let mut previous = 0;
        for row in 1..=3 {
            let lo = previous + row;
            let bits = draw(&mut word) & 3;
            let offset = if self.chip_hp(side, lo).unwrap_or(0) != 0 && self.chip_hp(side, lo + 1) == Some(0) {
                usize::from(bits == 0)
            } else {
                usize::from(bits >> 1)
            };
            previous = lo + offset;
            self.paths[side as usize][row - 1] = previous;
        }
        self.live = Some(word);
        true
    }

    /// Current slot HP, including spent or destroyed records.
    pub fn chip_hp(&self, side: Side, slot: usize) -> Option<u16> {
        self.battle.slots(side)?.get(slot).map(|s| s.hp)
    }

    fn damage_slot(
        &mut self,
        side: Side,
        slot: usize,
        loss: u16,
    ) -> Result<(u16, u16), PredictionError> {
        let before = self
            .chip_hp(side, slot)
            .ok_or(PredictionError::Battle(Error::InvalidSlot(slot)))?;
        let after = before.saturating_sub(loss);
        if before != after {
            if self.mirror {
                self.battle.set_chip_hp(side, slot, after);
            } else {
                self.battle
                    .apply(0, Input::ObserveChip(side, slot, after))
                    .map_err(PredictionError::Battle)?;
            }
        }
        Ok((before, after))
    }

    /// Predict one supported attempt. Stop at KO or a missing word.
    pub fn predict(&self) -> Option<Prediction> {
        self.try_predict().ok()
    }

    /// Compute the entire next state or report the first unverified rule.
    pub fn try_predict(&self) -> Result<Prediction, PredictionError> {
        let status = self.status();
        let Status::Ready(action) = status else {
            return Err(PredictionError::Unexpected(status));
        };
        if self.stage.is_none() && self.battle.maximum != [500; 2] {
            return Err(PredictionError::UnverifiedMaximum);
        }
        let unsupported = PredictionError::Battle(Error::UnsupportedChip(action.chip));
        let card = self.battle.catalog.get(action.chip).ok_or(unsupported)?;
        let (next, impact, draws) = self.resolve_attack(card, Attack::Program(action))?;
        Ok(Prediction {
            action,
            draws,
            impact,
            next,
        })
    }

    // Inserted attacks share targeting and damage rolls, leaving all pairs open.
    fn resolve_attack(
        &self,
        card: &Chip,
        attack: Attack,
    ) -> Result<(Self, Impact, u8), PredictionError> {
        let (side, tied, regular) = match attack {
            Attack::Program(a) => (a.side, a.tied, Some(a)),
            Attack::Socket { side, tied, .. }
            | Attack::Navi { side, tied }
            | Attack::Defense { side, tied, .. } => (side, tied, None),
        };
        let unsupported = PredictionError::Battle(Error::UnsupportedChip(card.id));
        let before_accuracy = self.before_accuracy(card);
        let program = match attack {
            Attack::Navi { .. } => mirror::navi_target(card),
            Attack::Program(_) if self.mirror && matches!(card.id, 36..=38) => {
                Some(Program::Random)
            }
            _ if self.mirror && card.id == 85 => Some(Program::Navi),
            _ => card.program(),
        };
        if before_accuracy.is_none() && program.is_none() {
            return Err(unsupported);
        }
        let mut word = self.live.ok_or(PredictionError::MissingWord)?;
        let base = if matches!(attack, Attack::Navi { .. }) {
            3
        } else {
            1
        };
        let mut draws = base + u8::from(tied);
        for _ in 0..draws {
            draw(&mut word);
        }
        let mut next = self.clone();
        next.last_navi_damage = [0; 2];
        let foe = side.other();
        // Variable Sword chooses damage and accuracy together, after initiative
        // and the ordinary action draw, even when the accuracy roll will miss.
        // Hole blocking short-circuits before the branch roll.
        let (ap, accuracy) =
            if before_accuracy.is_none() && self.mirror && regular.is_some() && card.id == 38 {
                draws += 1;
                [(70, 65), (80, 72), (90, 72), (180, 74)][usize::from(draw(&mut word) % 4)]
            } else {
                (card.ap, card.accuracy)
            };
        let limit = self.limit(side, accuracy);
        let missed =
            if before_accuracy.is_some() || program == Some(Program::Recover) || limit >= 100 {
                false
            } else {
                draws += 1;
                i32::from(draw(&mut word) % 99 + 1) > limit
            };
        let impact = if let Some(effect) = before_accuracy {
            effect
        } else if missed {
            Impact::Miss
        } else if program != Some(Program::Recover) && self.barriers[foe as usize] != Barrier::None
        {
            if self.barriers[foe as usize] == Barrier::Unknown {
                return Err(PredictionError::UnverifiedBarrier);
            }
            next.barriers[foe as usize] = Barrier::None;
            next.defense[foe as usize] = DefenseSlot::None;
            Impact::Absorbed
        } else {
            let loss = if self.mirror {
                // Scale the full hit before clamping HP on each target.
                // A Navi attack gets the weakness bonus but no same-element bonus.
                if program == Some(Program::Recover) {
                    0
                } else if card.id == 36 {
                    card.ap * self.number() as u16
                } else if card.id == 37 {
                    muramasa_damage(self.battle.maximum[side as usize], self.hp()[side as usize])
                } else if let Some(Program::Multi(hits)) = program {
                    let same = card.element != 0 && card.element == self.navi(side).0;
                    let field =
                        matches!((card.element, self.stage), (1, Some(3)) | (4, Some(2 | 4)));
                    let weakness = super::hits_weakness(card.element, self.navi(foe).0);
                    let scale = 10 + 6 * (u32::from(same) + u32::from(field) + u32::from(weakness));
                    super::scaled_damage(u32::from(ap) * u32::from(hits), scale) as u16
                } else {
                    let same = !matches!(attack, Attack::Navi { .. })
                        && card.element != 0
                        && card.element == self.navi(side).0;
                    let field =
                        matches!((card.element, self.stage), (1, Some(3)) | (4, Some(2 | 4)));
                    let weakness = super::hits_weakness(card.element, self.navi(foe).0);
                    let scale = 10 + 6 * (u32::from(same) + u32::from(field) + u32::from(weakness));
                    super::scaled_damage(u32::from(ap), scale) as u16
                }
            } else {
                next.hit(regular.ok_or(unsupported)?)
                    .map_err(PredictionError::Battle)?;
                if next.hp().contains(&0) {
                    return Err(PredictionError::LethalHit(foe));
                }
                self.hp()[foe as usize] - next.hp()[foe as usize]
            };
            let path = self.paths[foe as usize];
            let impact = match program.ok_or(unsupported)? {
                Program::Recover => Impact::Recover,
                Program::Navi => Impact::NaviOnly,
                Program::Multi(hits) => Impact::Multi(hits),
                Program::All => {
                    let mut affected = 0;
                    let mut destroyed = 0;
                    for slot in path {
                        let (before, after) = next.damage_slot(foe, slot, loss)?;
                        affected += u8::from(before != after);
                        destroyed += u8::from(before != 0 && after == 0);
                    }
                    Impact::All {
                        affected,
                        destroyed,
                    }
                }
                target @ (Program::Random | Program::Rear) => {
                    let slot = if target == Program::Random {
                        // Index the original path even if the chosen slot is empty or dead.
                        draws += 1;
                        Some(path[usize::from(draw(&mut word) % 3)])
                    } else {
                        self.last_living(foe)
                    };
                    if let Some(slot) = slot {
                        let (before, after) = next.damage_slot(foe, slot, loss)?;
                        Impact::Hit {
                            slot,
                            before,
                            after,
                        }
                    } else {
                        Impact::NaviOnly
                    }
                }
            };
            if self.mirror {
                if program == Some(Program::Recover) {
                    let max = self.battle.maximum[side as usize];
                    next.battle
                        .set_hp(side, self.hp()[side as usize].saturating_add(ap).min(max));
                } else {
                    // Commit KO only after resolving the same hit on the defender's path.
                    next.last_navi_damage[foe as usize] = loss;
                    next.battle
                        .set_hp(foe, self.hp()[foe as usize].saturating_sub(loss));
                }
            } else {
                next.last_navi_damage[foe as usize] = loss;
            }
            impact
        };
        // Roll recovers even on a failed accuracy check or a lethal hit.
        if matches!(attack, Attack::Navi { .. }) && card.id == 201 {
            next.battle
                .set_hp(side, (self.hp()[side as usize] + card.ap).min(card.hp));
        }
        // R8/R14 victories add a draw. The R15 loss at frame 13057
        // ends on the ordinary action draw (8C46 -> 4281).
        if next.hp()[Side::Right as usize] == 0 {
            draws += 1;
            draw(&mut word);
        }
        // Elemental field changes apply to programs, inserted sockets and
        // Navi attacks alike — even on a miss or an absorbed hit — after
        // damage is evaluated on the original field.
        if before_accuracy.is_none() {
            next.stage = match (card.element, next.stage) {
                (1, Some(3)) | (2, Some(1)) => Some(0),
                (3, Some(4)) => Some(3),
                _ => next.stage,
            };
        }
        if let Some(action) = regular {
            next.close(action, before_accuracy);
        }
        next.live = Some(word);
        Ok((next, impact, draws))
    }

    /// Deck-based trials stop projecting after the first manual step.
    /// The fixed sample still estimates known draw counts from that point,
    /// assuming the remaining chips survive.
    pub fn forecast(&self) -> [Forecast; 3] {
        if self.settlement != Settlement::Pending || self.hp().contains(&0) {
            return [Forecast {
                blocked: false,
                order: Order::Skip,
                word: None,
                chip_hp: [0; 2],
            }; 3];
        }
        let mut turn = self.clone();
        let mut projecting = true;
        std::array::from_fn(|i| {
            let mut forecast = turn.pair(i);
            if !projecting && self.stage.is_some() {
                forecast.blocked = true;
                forecast.word = None;
                forecast.order = Order::NeedsState;
                return forecast;
            }
            while let Some(Status::Ready(action)) = turn.attempt(i) {
                if projecting {
                    if let Some(prediction) = turn.predict() {
                        turn = prediction.next;
                        continue;
                    }
                    projecting = false;
                    if self.stage.is_some() {
                        break;
                    }
                }
                turn.spend(action);
            }
            forecast
        })
    }

    fn close(&mut self, action: Attempt, before_accuracy: Option<Impact>) {
        match before_accuracy {
            Some(Impact::Field(dest)) => self.stage = Some(dest),
            Some(Impact::Barrier) => {
                let i = action.side as usize;
                self.barriers[i] = Barrier::Active;
                self.defense[i] = DefenseSlot::Active { slot: action.slot };
                self.slot6_done[i] = false;
            }
            None => {
                // Elemental changes also occur on a miss or an absorbed hit.
                let card = self.battle.catalog.get(action.chip).unwrap();
                if card.program().is_some() {
                    self.stage = match (card.element, self.stage) {
                        (1, Some(3)) | (2, Some(1)) => Some(0),
                        (3, Some(4)) => Some(3),
                        _ => self.stage,
                    };
                }
            }
            _ => {}
        }
        self.close_before(action.pair);
        self.closed[action.side as usize][action.pair - 1] = true;
    }

    fn spend(&mut self, action: Attempt) {
        let card = self.battle.catalog.get(action.chip).unwrap();
        let before_accuracy = self.before_accuracy(card);
        let barrier = &mut self.barriers[action.side.other() as usize];
        if *barrier == Barrier::Active
            && before_accuracy.is_none()
            && card.program() != Some(Program::Recover)
        {
            *barrier = Barrier::Unknown;
        }
        self.live = self.live.and_then(|mut word| {
            // Manual overrides may contradict the roll. Keep only counts
            // independent of whether the attempt was successful.
            let draws = if before_accuracy.is_some() {
                1
            } else if let Some(program) = card.program() {
                if program == Program::Random {
                    return None;
                }
                1 + usize::from(
                    program != Program::Recover && self.limit(action.side, card.accuracy) < 100,
                )
            } else if self.stage.is_some() {
                return None;
            } else {
                match action.chip {
                    68 if action.side == Side::Right => 2,
                    4 | 5 | 6 | 8 | 12 | 16 | 20 | 52 | 68 | 119 => 1,
                    _ => return None,
                }
            };
            for _ in 0..draws + usize::from(action.tied) {
                draw(&mut word);
            }
            Some(word)
        });
        self.close(action, before_accuracy);
    }

    // A subsequent HP observation cannot reopen an earlier pair once a
    // later comparison or attempt has been confirmed.
    fn close_before(&mut self, pair: usize) {
        for path in &mut self.closed {
            path[..pair - 1].fill(true);
        }
    }

    /// Only supply a value at the point of comparison. An earlier effect
    /// can consume an unknown number of draws.
    pub fn supply_word(&mut self, word: u16) -> Result<(), TurnError> {
        let status = self.status();
        let Status::NeedsWord { pair } = status else {
            return Err(TurnError::Unexpected(status));
        };
        self.close_before(pair);
        self.live = Some(word);
        Ok(())
    }

    /// External damage can disable a later chip even after selection.
    pub fn observe_chip(&mut self, side: Side, slot: usize, hp: u16) -> Result<(), Error> {
        self.battle.apply(0, Input::ObserveChip(side, slot, hp))?;
        if hp == 0 {
            self.live = None;
        }
        Ok(())
    }

    /// Successful confirmations spend this physical slot even on zero damage.
    /// The shared settlement engine accepts ordered inputs at the same frame.
    pub fn settle(&mut self, outcome: Outcome) -> Result<Attempt, TurnError> {
        let status = self.status();
        let Status::Ready(attempt) = status else {
            return Err(TurnError::Unexpected(status));
        };
        match outcome {
            Outcome::Hit => self.hit(attempt),
            Outcome::Observed(hp) => self.battle.observe(0, hp),
        }
        .map_err(TurnError::Battle)?;
        self.spend(attempt);
        if self.hp().contains(&0) {
            self.live = None;
        }
        Ok(attempt)
    }
}

#[test]
fn muramasa_rounds_missing_hp_down_except_at_full_health() {
    for (hp, damage) in [
        (500, 10),
        (499, 0),
        (491, 0),
        (490, 10),
        (481, 10),
        (480, 20),
        (1, 490),
    ] {
        assert_eq!(muramasa_damage(500, hp), damage);
    }
    assert_eq!(muramasa_damage(550, 550), 10);
    assert_eq!(muramasa_damage(550, 500), 50);
    assert_eq!(muramasa_damage(550, 1), 540);
}

#[test]
fn mirror_try_predict_records_full_overkill_damage() {
    let mut rom = vec![0; 0x800000];
    rom[0xac..0xb0].copy_from_slice(b"A89J");
    for id in 0..249 {
        let addr = 0x2a6248 + 4 * id;
        rom[addr..addr + 4].copy_from_slice(&0x08140000u32.to_le_bytes());
    }
    rom[0x140000..0x140004].copy_from_slice(&[11, 0, 1, 0x80]);
    for (id, hp, sp, ap, effect, accuracy, defense) in [
        (200, 500, 30, 50, 0x10u16, 97u8, 89u8),
        (239, 20, 50, 30, 0, 70, 75),
        (1, 60, 150, 60, 0, 85, 0),
        (52, 120, 160, 20, 0x0a, 89, 0),
    ] {
        let base = 0x2a1ae0 + id * 16;
        for (i, value) in [hp, sp, ap, 10, effect].into_iter().enumerate() {
            let offset = base + 2 * i;
            rom[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
        }
        rom[base + 12] = accuracy;
        rom[base + 13] = defense;
    }
    let catalog = Catalog::read(&rom).unwrap();
    let deck = |navi, chip| {
        let mut d = Deck::default().replacing(&catalog, 0, navi).unwrap();
        for slot in 1..10 {
            d = d.replacing(&catalog, slot, chip).unwrap();
        }
        d
    };

    // Single-hit overkill: 60 damage vs 20 HP left.
    let mut single = Turn::stage_preview_pvp(&catalog, [deck(200, 1), deck(239, 0)], 0xe2ea, 0)
        .unwrap()
        .unwrap();
    single.live = Some(0);
    let pred = single.try_predict().unwrap();
    assert_eq!(pred.next.hp(), [500, 0]);
    assert_eq!(pred.next.last_navi_damage(), [0, 60]);

    // Multi-hit overkill: 3 x 20 = 60 damage vs 20 HP left.
    let mut multi = Turn::stage_preview_pvp(&catalog, [deck(200, 52), deck(239, 0)], 0xe2ea, 0)
        .unwrap()
        .unwrap();
    multi.live = Some(0);
    let pred = multi.try_predict().unwrap();
    assert_eq!(pred.next.hp(), [500, 0]);
    assert_eq!(pred.next.last_navi_damage(), [0, 60]);
}
