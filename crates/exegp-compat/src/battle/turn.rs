//! Resolve physical slot pairs. The host schedules the separate R13 Navi,
//! field and selection operations. No timing or Slot-In input is inferred.

use super::{
    Battle, Error, Input, Side, Source,
    initiative::{self, Order, Reason, Record},
    selection::{draw, slot_paths},
};
use crate::{Catalog, Chip, Deck};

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
    Blocked,
    Miss,
    Recover,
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
    MissingWord,
    Battle(Error),
    LethalHit(Side),
    NoLivingTarget(Side),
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

#[derive(Clone, Debug)]
pub struct Turn {
    battle: Battle,
    paths: [[usize; 3]; 2],
    closed: [[bool; 3]; 2],
    live: Option<u16>,
    /// None preserves the fixed R9 comparison (neutral, 89/75).
    stage: Option<u8>,
    field_settled: bool,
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

impl Turn {
    pub fn new(
        catalog: &Catalog,
        decks: [Deck; 2],
        maximum: [u16; 2],
        seed: u16,
    ) -> Result<Self, Error> {
        Ok(Self {
            battle: Battle::new(catalog, decks.map(Some), maximum)?,
            paths: slot_paths(seed),
            closed: [[false; 3]; 2],
            live: Some(initiative::opening_word(seed)),
            stage: None,
            field_settled: false,
        })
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

    fn limit(&self, side: Side, chip: &Chip) -> i32 {
        let water_penalty = self.stage == Some(2) && self.navi(side).0 != 2;
        100 + i32::from(chip.accuracy)
            - i32::from(self.navi(side.other()).1)
            - 15 * i32::from(water_penalty)
    }

    fn measured(&self, chip: &Chip) -> bool {
        // R13 only measured this automatic shot after the first reselection.
        if self.battle.turn() == 2 && self.stage == Some(6) && chip.id == 5 {
            return (chip.ap, chip.accuracy, chip.effect_word) == (50, 115, 0x10);
        }
        matches!(
            (chip.id, chip.ap, chip.accuracy, chip.element),
            (4, 30, 112, 0)
                | (30, 90, 69, 2)
                | (31, 90, 68, 4)
                | (68, 60, 85, 4)
                | (119, 50, 100, 0)
        )
    }

    // R11: both paths finish before the accuracy and target draws.
    fn field_effect(&self, chip: &Chip) -> Option<Impact> {
        let stage = self.stage?;
        if (184..=190).contains(&chip.id) {
            let dest = [1, 2, 3, 4, 6, 5, 0][usize::from(chip.id - 184)];
            return ((chip.effect_word, chip.ap, chip.sp, chip.accuracy)
                == (0x00e0 | u16::from(dest), 0, 60, 100))
                .then_some(Impact::Field(dest));
        }
        const BLOCKED: [u16; 15] = [
            0x0011, 0x0031, 0x0032, 0x0033, 0x0034, 0x0040, 0x0805, 0x0821, 0x1022, 0x1030, 0x1040,
            0x2030, 0x2800, 0x3030, 0x4030,
        ];
        (stage == 5 && BLOCKED.contains(&chip.effect_word)).then_some(Impact::Blocked)
    }

    pub fn can_confirm_hit(&self, chip: u8) -> bool {
        self.battle.catalog.get(chip).is_some_and(|c| {
            if self.stage.is_some() {
                self.measured(c) && self.field_effect(c).is_none()
            } else {
                c.has_verified_effect()
            }
        })
    }

    fn hit(&mut self, action: Attempt) -> Result<(), Error> {
        let mut scale = 10;
        if let Some(stage) = self.stage {
            if !self.can_confirm_hit(action.chip) {
                return Err(Error::UnsupportedChip(action.chip));
            }
            let e = self.battle.catalog.get(action.chip).unwrap().element;
            let same = e != 0 && e == self.navi(action.side).0;
            let field = e == 4 && matches!(stage, 2 | 4);
            let weakness = matches!((e, self.navi(action.side.other()).0), (2, 1) | (4, 2));
            scale += 6 * (u32::from(same) + u32::from(field) + u32::from(weakness));
        }
        self.battle
            .resolve_scaled(0, action.side, Source::Slot(action.slot), scale)?;
        Ok(())
    }

    pub fn hp(&self) -> [u16; 2] {
        self.battle.hp()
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
            order: initiative::compare(
                self.record(Side::Left, index),
                self.record(Side::Right, index),
                self.live,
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
        if self.field_settled {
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
        let (Status::Complete, Some(stage)) = (status, self.stage) else {
            return Err(TurnError::Unexpected(status));
        };
        let mut next = self.clone();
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
        }
        next.battle.observe(0, result).map_err(TurnError::Battle)?;
        next.field_settled = true;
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
        next.live = Some(word);
        let card = self.battle.catalog.get(id).unwrap();
        if side == Side::Right && i32::from(word % 99 + 1) > self.limit(side, card) {
            return Ok((next, false, draws));
        }
        let foe = side.other();
        next.battle
            .resolve(0, side, Source::Slot(0))
            .map_err(TurnError::Battle)?;
        if next.hp().contains(&0) {
            return Err(TurnError::Battle(Error::KnockedOut(foe)));
        }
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

    /// Only the two measured automatic settlements retain a selection seed.
    /// A manual field_phase observation always leaves the word unknown.
    pub fn settle_field(&self) -> Result<Self, TurnError> {
        let (Some(1 | 6), Some(mut word)) = (self.stage, self.live) else {
            return Err(TurnError::Unexpected(self.status()));
        };
        let mut next = self.field_phase(self.hp())?;
        next.live = Some(draw(&mut word));
        Ok(next)
    }

    pub fn reselect(&self) -> Result<Self, TurnError> {
        let (true, Some(seed)) = (self.field_settled, self.live) else {
            return Err(TurnError::Unexpected(self.status()));
        };
        let mut next = self.clone();
        next.battle
            .apply(0, Input::NextTurn)
            .map_err(TurnError::Battle)?;
        next.paths = slot_paths(seed);
        next.live = Some(initiative::opening_word(seed));
        next.closed = [[false; 3]; 2];
        next.field_settled = false;
        Ok(next)
    }

    /// Current slot HP, including spent or destroyed records.
    pub fn chip_hp(&self, side: Side, slot: usize) -> Option<u16> {
        self.battle.slots(side)?.get(slot).map(|s| s.hp)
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
        let field_effect = self.field_effect(card);
        if field_effect.is_none() && !self.measured(card) {
            return Err(unsupported);
        }
        let mut word = self.live.ok_or(PredictionError::MissingWord)?;
        let mut draws = 1 + u8::from(action.tied);
        for _ in 0..draws {
            draw(&mut word);
        }
        let mut next = self.clone();
        let foe = action.side.other();
        let limit = self.limit(action.side, card);
        let missed = if field_effect.is_some() || card.id == 119 || limit >= 100 {
            false
        } else {
            draws += 1;
            i32::from(draw(&mut word) % 99 + 1) > limit
        };
        let impact = if let Some(effect) = field_effect {
            effect
        } else if missed {
            Impact::Miss
        } else {
            next.hit(action).map_err(PredictionError::Battle)?;
            if next.hp().contains(&0) {
                return Err(PredictionError::LethalHit(foe));
            }
            if card.id == 119 {
                Impact::Recover
            } else {
                let path = self.paths[foe as usize];
                let slot = if matches!(card.id, 30 | 31) {
                    // Never filter the path or reroll a destroyed or empty position.
                    draws += 1;
                    path[usize::from(draw(&mut word) % 3)]
                } else {
                    self.last_living(foe)
                        .ok_or(PredictionError::NoLivingTarget(foe))?
                };
                let before = self
                    .chip_hp(foe, slot)
                    .ok_or(PredictionError::Battle(Error::InvalidSlot(slot)))?;
                let loss = self.hp()[foe as usize] - next.hp()[foe as usize];
                let after = before.saturating_sub(loss);
                if before != after {
                    next.battle
                        .apply(0, Input::ObserveChip(foe, slot, after))
                        .map_err(PredictionError::Battle)?;
                }
                Impact::Hit {
                    slot,
                    before,
                    after,
                }
            }
        };
        next.close(action, field_effect);
        next.live = Some(word);
        Ok(Prediction {
            action,
            draws,
            impact,
            next,
        })
    }

    /// Deck-based trials stop projecting after the first manual step.
    /// The fixed sample still estimates known draw counts from that point,
    /// assuming the remaining chips survive.
    pub fn forecast(&self) -> [Forecast; 3] {
        if self.field_settled || self.hp().contains(&0) {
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

    fn close(&mut self, action: Attempt, field_effect: Option<Impact>) {
        if let Some(Impact::Field(dest)) = field_effect {
            self.stage = Some(dest);
        } else if self.stage == Some(1) && action.chip == 30 {
            self.stage = Some(0);
        }
        self.close_before(action.pair);
        self.closed[action.side as usize][action.pair - 1] = true;
    }

    fn spend(&mut self, action: Attempt) {
        let card = self.battle.catalog.get(action.chip).unwrap();
        let field_effect = self.field_effect(card);
        self.live = self.live.and_then(|mut word| {
            // Manual overrides may contradict the roll. Keep only counts
            // independent of whether the attempt was successful.
            let draws = if field_effect.is_some() {
                1
            } else if self.stage.is_some() {
                if !self.measured(card) || matches!(card.id, 30 | 31) {
                    return None;
                }
                1 + usize::from(card.id != 119 && self.limit(action.side, card) < 100)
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
        self.close(action, field_effect);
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
