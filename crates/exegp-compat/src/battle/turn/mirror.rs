//! Full A89J continuous battle previews (`0x0802831C..0x0802F9C8`).
use super::*;
use crate::{R, battle::effects};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(usize)]
pub enum Socket {
    R = crate::R,
    L = crate::L,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SlotOutcome {
    Insert,
    Short,
    Unavailable,
}

#[derive(Clone, Debug)]
pub struct SlotEntry {
    pub next: Turn,
    pub slot: Socket,
    pub outcome: SlotOutcome,
    pub draws: u8,
}

/// A89J time-up verdict. Counts and HP losses use left/right order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Decision {
    pub winner: Side,
    pub reason: DecisionReason,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DecisionReason {
    Destroyed([u8; 2]),
    HpLost([u16; 2]),
    Lottery,
}

const PLAYER: [u8; 12] = [200, 1, 31, 7, 6, 36, 19, 8, 30, 85, 4, 9];
const OPPONENT: [u8; 12] = [200, 1, 4, 7, 5, 1, 1, 23, 0, 1, 16, 1];

fn deck(catalog: &Catalog, ids: [u8; 12], side: Side) -> Result<Deck, Error> {
    ids.into_iter()
        .enumerate()
        .try_fold(Deck::default(), |d, (slot, id)| {
            d.replacing(catalog, slot, id)
                .map_err(|e| Error::Deck(side, e))
        })
}

/// Retained for legacy non-mirror trial fallback checks.
pub(super) fn navi_target(card: &Chip) -> Option<Program> {
    match (
        card.id,
        card.hp,
        card.sp,
        card.ap,
        card.effect_word,
        card.accuracy,
        card.defense,
    ) {
        (200, 500, 30, 50, 0x10, 97, 89) => Some(Program::Rear),
        (201, 400, 20, 50, 0x08, 79, 95) => Some(Program::Navi),
        (203, 550, 40, 60, 0x35, 88, 93) => Some(Program::Random),
        (210, 450, 160, 20, 0x4021, 82, 88) => Some(Program::All),
        (208, 500, 30, 60, 0x2040, 85, 96)
        | (209, 500, 40, 60, 0x1041, 84, 77)
        | (211, 600, 10, 80, 0x3040, 82, 73)
        | (239, 500, 50, 30, 0, 70, 75) => Some(Program::Navi),
        _ => None,
    }
}

impl Turn {
    /// All 49 Navis and all 190 chips on field 0 with optional R/L sockets.
    pub fn neutral_preview(
        catalog: &Catalog,
        decks: [Deck; 2],
        seed: u16,
    ) -> Result<Option<Self>, Error> {
        Self::stage_preview(catalog, decks, seed, 0)
    }

    /// All 49 Navis and all 190 chips on any field (0–6) with AI opponent Slot-In.
    pub fn stage_preview(
        catalog: &Catalog,
        decks: [Deck; 2],
        seed: u16,
        stage: u8,
    ) -> Result<Option<Self>, Error> {
        Self::stage_preview_with_mode(catalog, decks, seed, stage, true)
    }

    /// Dual-player PvP preview on any field (0–6) with manual Slot-In on both sides
    /// and AI Slot-In disabled (`stage[6] & 0x10`).
    pub fn stage_preview_pvp(
        catalog: &Catalog,
        decks: [Deck; 2],
        seed: u16,
        stage: u8,
    ) -> Result<Option<Self>, Error> {
        Self::stage_preview_with_mode(catalog, decks, seed, stage, false)
    }

    fn stage_preview_with_mode(
        catalog: &Catalog,
        decks: [Deck; 2],
        seed: u16,
        stage: u8,
        ai_slotin: bool,
    ) -> Result<Option<Self>, Error> {
        if stage > 6 {
            return Err(Error::UnsupportedStage(stage));
        }
        for deck in &decks {
            let navi_id = deck.slots()[0];
            if !(200..=248).contains(&navi_id) || catalog.get(navi_id).is_none() {
                return Ok(None);
            }
            for &id in &deck.slots()[1..] {
                if id != 0 && (!(1..=190).contains(&id) || catalog.get(id).is_none()) {
                    return Ok(None);
                }
            }
        }
        let mut turn = Self::for_stage(catalog, decks, seed, stage)?;
        turn.mirror = true;
        turn.manual_slots = true;
        turn.ai_slotin_enabled = ai_slotin;
        if !ai_slotin {
            // Link / PvP mode skips the 2 Turn-Start AI Slot-In draws (`0x0802E978`).
            let mut word = seed;
            for _ in 0..6 {
                draw(&mut word);
            }
            turn.live = Some(word);
        }
        Ok(Some(turn))
    }

    pub fn mirror_opening(catalog: &Catalog, seed: u16) -> Result<(Self, [Deck; 2]), Error> {
        if !matches!(seed, 0xe2ea | 0x1b7d | 0x6a51) {
            return Err(Error::UnverifiedSeed(seed));
        }
        for (id, hp, sp, ap, effect, accuracy) in [
            (200, 500, 30, 50, 0x10, 97),
            (1, 60, 150, 60, 0, 85),
            (31, 130, 90, 90, 0x4030, 68),
            (7, 150, 80, 70, 0x10, 130),
            (6, 90, 90, 60, 0x10, 120),
            (36, 150, 30, 30, 0x32, 70),
            (19, 300, 50, 40, 0x20, 86),
            (8, 40, 160, 20, 0x2010, 112),
            (30, 130, 90, 90, 0x2030, 69),
            (85, 100, 20, 120, 0x805, 75),
            (4, 40, 180, 30, 0x10, 112),
            (9, 60, 90, 30, 0x2010, 115),
            (5, 70, 100, 50, 0x10, 115),
            (23, 40, 110, 70, 0x31, 65),
            (16, 120, 40, 10, 0x20, 89),
        ] {
            let card = catalog.get(id).ok_or(Error::UnsupportedChip(id))?;
            if (card.hp, card.sp, card.ap, card.effect_word, card.accuracy)
                != (hp, sp, ap, effect, accuracy)
                || (id == 200 && card.defense != 89)
            {
                return Err(Error::UnsupportedChip(id));
            }
        }
        let decks = [
            deck(catalog, PLAYER, Side::Left)?,
            deck(catalog, OPPONENT, Side::Right)?,
        ];
        let mut turn = Self::for_stage(catalog, decks, seed, 0)?;
        turn.mirror = true;
        Ok((turn, decks))
    }

    pub fn ai_slotin_enabled(&self) -> bool {
        self.ai_slotin_enabled
    }

    fn mirror_word(&self) -> Result<u16, TurnError> {
        if self.mirror
            && self.stage.is_some()
            && self.settlement == Settlement::Pending
            && !self.hp().contains(&0)
            && !self.has_unresolved_barrier()
            && let Some(word) = self.live
        {
            return Ok(word);
        }
        Err(TurnError::Unexpected(self.status()))
    }

    pub fn socket_available(&self, side: Side, slot: Socket) -> bool {
        let i = side as usize;
        let s_idx = slot as usize - R;
        let allowed_side = if self.ai_slotin_enabled {
            side == Side::Right || self.manual_slots
        } else {
            self.manual_slots
        };
        allowed_side
            && self.registered_on[i][s_idx].is_none()
            && !self.socket_broken[i][s_idx]
            && self
                .battle
                .slots(side)
                .is_some_and(|slots| slots[slot as usize].id != 0)
    }

    // Each registered socket loses HP during the following turn's restore
    // (RestoreTurnRecords, 0x0802D32C), after any separate field/barrier expiry.
    // A short entry locks it too, but only an actual attack spends SP.
    pub fn clear_registered_sockets(&mut self) -> Result<(), TurnError> {
        if self.settlement != Settlement::Field {
            return Err(TurnError::Unexpected(self.status()));
        }
        for side in [Side::Left, Side::Right] {
            for (i, registered) in self.registered_on[side as usize].into_iter().enumerate() {
                let slot = R + i;
                if registered.is_some_and(|turn| turn < self.number())
                    && self.chip_hp(side, slot).unwrap_or(0) > 0
                {
                    self.battle
                        .apply(0, Input::ObserveChip(side, slot, 0))
                        .map_err(TurnError::Battle)?;
                }
            }
        }
        Ok(())
    }

    /// `0x0802E978`: Turn-Start (post-selection) defensive/counter AI Slot-In for `Side::Right`.
    /// Draws 1 RNG for R; if R triggers, zeroes `gauges[1]` and returns `(Some(R), 1)`.
    /// Else draws 1 RNG for L; if L triggers, zeroes `gauges[1]` and returns `(Some(L), 2)`.
    /// Else returns `(None, 2)`.
    pub(super) fn turn_start_ai_slotin(
        &self,
        gauges: &mut [u8; 2],
        word: &mut u16,
    ) -> (Option<Socket>, u8) {
        let left_effects: [u16; 4] = [
            self.slot_chip(Side::Left, 0).map_or(0, |c| c.effect_word),
            self.slot_chip(Side::Left, self.paths[0][0])
                .map_or(0, |c| c.effect_word),
            self.slot_chip(Side::Left, self.paths[0][1])
                .map_or(0, |c| c.effect_word),
            self.slot_chip(Side::Left, self.paths[0][2])
                .map_or(0, |c| c.effect_word),
        ];
        let matches_turn_start = |eff: u16| -> bool {
            if effects::is_defensive_slotin(eff) {
                return true;
            }
            for opp_eff in left_effects {
                let res = effects::ai_counter_trap_match(eff, opp_eff);
                if res == 0 {
                    return false;
                }
                if res == 2 {
                    return true;
                }
            }
            false
        };
        let gauge = gauges[1];
        let mut draws = 0u8;
        for (slot, thresh) in [(Socket::R, 70u8), (Socket::L, 60u8)] {
            draws += 1;
            let roll = draw(word) % 100;
            if roll <= 49
                && gauge >= thresh
                && self.socket_available(Side::Right, slot)
                && self
                    .slot_chip(Side::Right, slot as usize)
                    .is_some_and(|c| matches_turn_start(c.effect_word))
            {
                gauges[1] = 0;
                return (Some(slot), draws);
            }
        }
        (None, draws)
    }

    /// Resolve a socket queued during `reselect_with_ai` (`0x0802E978`) using the
    /// pre-zero gauge (`1` draw from `BattleSlotInStep`).
    pub fn resolve_queued_opponent_entry(
        &self,
        slot: Socket,
        pre_zero_gauge: u8,
        spent: &[bool; 12],
    ) -> Result<SlotEntry, TurnError> {
        let word = self.mirror_word()?;
        self.slot_entry(Side::Right, slot, pre_zero_gauge, spent[slot as usize], word, 1)
    }

    /// `0x0802EC7C` (`BattleAiSlotInCheck`): Regular AI Slot-In check for `Side::Right`.
    /// Peeks at 1 shared draw; if R or L triggers, resolves `BattleSlotInStep` (+1 draw = 2).
    pub fn mirror_entry(
        &self,
        gauge: u8,
        spent: &[bool; 12],
    ) -> Result<Option<SlotEntry>, TurnError> {
        if !self.ai_slotin_enabled {
            return Ok(None);
        }
        let mut word = self.mirror_word()?;
        let stage = self.stage.unwrap_or(0);
        let float_flag = self.float_flag(Side::Right);
        let roll = draw(&mut word) % 100;
        let navi_hp = self.hp()[Side::Right as usize];
        let max_hp = self.battle.maximum[Side::Right as usize];

        let check = |slot: Socket, thresh: u8| -> bool {
            if gauge < thresh || !self.socket_available(Side::Right, slot) {
                return false;
            }
            let Some(chip) = self.slot_chip(Side::Right, slot as usize) else {
                return false;
            };
            let eff = chip.effect_word;
            if effects::is_recovery_effect(eff) {
                return navi_hp <= max_hp / 5;
            }
            if effects::is_field_setter(eff) {
                return (eff & 0xF) as u8 != stage && roll <= 49;
            }
            let gate = effects::ai_slotin_field_gate(eff, stage, float_flag);
            if gate != 0 {
                return gate == 2 && roll <= 49;
            }
            !effects::is_defensive_slotin(eff)
                && !effects::is_timebomb(eff)
                && effects::ai_counter_trap_match(eff, 0) == 0
                && roll <= 49
        };

        let slot = if check(Socket::R, 70) {
            Socket::R
        } else if check(Socket::L, 60) {
            Socket::L
        } else {
            return Ok(None);
        };
        self.slot_entry(Side::Right, slot, gauge, spent[slot as usize], word, 2)
            .map(Some)
    }

    /// `0x0802F0BC`: Pre-Navi reactive/defensive AI Slot-In for `Side::Right`.
    /// Called right before a Navi attack (`slot 2`). Checks R (`is_timebomb`) then
    /// L (`is_defensive_slotin`) with independent 50% rolls.
    pub fn pre_navi_entry(
        &self,
        gauge: u8,
        spent: &[bool; 12],
        navi_tied: bool,
    ) -> Result<Option<SlotEntry>, TurnError> {
        if !self.ai_slotin_enabled {
            return Ok(None);
        }
        let mut word = self.mirror_word()?;
        // Consume the `0x0802EC7C` draw (1) + optional Navi tie draw (0/1) first.
        let mut draws = 1 + u8::from(navi_tied);
        for _ in 0..draws {
            draw(&mut word);
        }
        // R socket: `0x0803FC18` (TimeBomb `0x0226` ONLY).
        draws += 1;
        let r_roll = draw(&mut word) % 100;
        if r_roll <= 49
            && gauge >= 70
            && self.socket_available(Side::Right, Socket::R)
            && self
                .slot_chip(Side::Right, Socket::R as usize)
                .is_some_and(|c| effects::is_timebomb(c.effect_word))
        {
            return self
                .slot_entry(
                    Side::Right,
                    Socket::R,
                    gauge,
                    spent[Socket::R as usize],
                    word,
                    draws + 1,
                )
                .map(Some);
        }
        // L socket: `0x0803FB64` (all defensive/barrier/aura/invis/obstacle/ball/trap chips).
        draws += 1;
        let l_roll = draw(&mut word) % 100;
        if l_roll <= 49
            && gauge >= 60
            && self.socket_available(Side::Right, Socket::L)
            && self
                .slot_chip(Side::Right, Socket::L as usize)
                .is_some_and(|c| effects::is_defensive_slotin(c.effect_word))
        {
            return self
                .slot_entry(
                    Side::Right,
                    Socket::L,
                    gauge,
                    spent[Socket::L as usize],
                    word,
                    draws + 1,
                )
                .map(Some);
        }
        Ok(None)
    }

    /// Player requests at an action boundary skip the opponent's 50% gate.
    pub fn player_entry(&self, gauge: u8, slot: Socket) -> Result<SlotEntry, TurnError> {
        self.player_entry_side(Side::Left, gauge, slot)
    }

    /// Manual Slot-In for either side (`Side::Right` allowed in PvP mode).
    pub fn player_entry_side(
        &self,
        side: Side,
        gauge: u8,
        slot: Socket,
    ) -> Result<SlotEntry, TurnError> {
        if (side == Side::Right && self.ai_slotin_enabled)
            || gauge < 5
            || !self.socket_available(side, slot)
        {
            return Err(TurnError::Unexpected(self.status()));
        }
        self.slot_entry(side, slot, gauge, false, self.mirror_word()?, 1)
    }

    fn slot_entry(
        &self,
        side: Side,
        slot: Socket,
        gauge: u8,
        spent: bool,
        mut word: u16,
        draws: u8,
    ) -> Result<SlotEntry, TurnError> {
        // A89J 08150EBC, verified for every natural gauge in R16.
        const CUT: [u16; 21] = [
            0, 10, 20, 22, 25, 30, 38, 48, 59, 67, 73, 77, 81, 84, 88, 91, 93, 95, 96, 97, 100,
        ];
        let cut = *CUT
            .get(usize::from(gauge / 5))
            .ok_or(TurnError::Unexpected(self.status()))?;
        let outcome = if draw(&mut word) % 100 >= cut {
            SlotOutcome::Short
        } else if spent || self.socket_chip(side, slot)?.is_none() {
            SlotOutcome::Unavailable
        } else {
            SlotOutcome::Insert
        };
        let mut next = self.clone();
        next.last_navi_damage = [0; 2];
        next.registered_on[side as usize][slot as usize - R] = Some(self.number());
        next.live = Some(word);
        Ok(SlotEntry {
            next,
            slot,
            outcome,
            draws,
        })
    }

    fn socket_chip(&self, side: Side, slot: Socket) -> Result<Option<&Chip>, TurnError> {
        let record = &self.battle.slots(side).unwrap()[slot as usize];
        let unsupported = TurnError::Battle(Error::UnsupportedChip(record.id));
        let chip = self.battle.catalog.get(record.id).ok_or(unsupported)?;
        if record.hp == 0 || chip.sp == 0 {
            return Ok(None);
        }
        Ok(Some(chip))
    }

    /// Execute the next ready ordinary program pair in full preview mode.
    pub fn mirror_program(
        &self,
        gauges: &mut [u8; 2],
    ) -> Result<(Attempt, ActionResult), PredictionError> {
        let status = self.status();
        let Status::Ready(action) = status else {
            return Err(PredictionError::Unexpected(status));
        };
        let unsupported = PredictionError::Battle(Error::UnsupportedChip(action.chip));
        let card = self.battle.catalog.get(action.chip).ok_or(unsupported)?;
        let res = self.execute_full_action(card, Attack::Program(action), Some(gauges))?;
        Ok((action, res))
    }

    /// Both entries are checked before comparing the inserted attacks.
    pub fn mirror_insert(
        &self,
        pending: [Option<Socket>; 2],
    ) -> Result<(Self, Side, Impact, u8), TurnError> {
        self.mirror_insert_with_gauges(pending, &mut [0; 2])
    }

    /// Execute one pending Slot-In pair, updating gauges atomically.
    pub fn mirror_insert_with_gauges(
        &self,
        pending: [Option<Socket>; 2],
        gauges: &mut [u8; 2],
    ) -> Result<(Self, Side, Impact, u8), TurnError> {
        if pending[Side::Left as usize].is_some() && !self.manual_slots {
            return Err(TurnError::Unexpected(self.status()));
        }
        let mut cards = [None; 2];
        for side in [Side::Left, Side::Right] {
            let i = side as usize;
            if let Some(slot) = pending[i] {
                cards[i] = self.socket_chip(side, slot)?;
            }
        }
        let (side, tied) = self.compare_pair(cards)?;
        let slot = pending[side as usize].unwrap();
        let card = cards[side as usize].unwrap();
        let res = self
            .execute_full_action(card, Attack::Socket { side, slot, tied }, Some(gauges))
            .map_err(|reason| match reason {
                PredictionError::Battle(error) => TurnError::Battle(error),
                _ => TurnError::Unexpected(self.status()),
            })?;
        Ok((res.next, side, res.impact, res.draws))
    }

    /// Check whether the next Navi pair would tie initiative (needed by `pre_navi_entry`).
    pub fn navi_pair_is_tied(&self, spent: [bool; 2]) -> Result<bool, TurnError> {
        if self.status() != Status::Complete {
            return Ok(false);
        }
        let cards = [Side::Left, Side::Right].map(|side| {
            let id = self.battle.slots(side).unwrap()[0].id;
            self.battle
                .catalog
                .get(id)
                .filter(|_| !spent[side as usize])
        });
        let word = self.mirror_word()?;
        let [left, right] = cards.map(|card| card.map(Record::from).unwrap_or_default());
        Ok(matches!(
            initiative::compare_with_skip(
                left,
                right,
                Some(word),
                u8::from(self.ai_slotin_enabled),
            ),
            Order::First(_, Reason::Tie)
        ))
    }

    /// Resolve A89J 0x0802E7BC after field settlement and socket cleanup.
    pub fn mirror_decision(&mut self) -> Result<Decision, TurnError> {
        let Some(mut word) = self.live.filter(|_| {
            self.mirror
                && self.stage.is_some()
                && self.number() == 10
                && self.settlement == Settlement::Field
        }) else {
            return Err(TurnError::Unexpected(self.status()));
        };
        self.clear_registered_sockets()?;
        let destroyed = [Side::Left, Side::Right].map(|side| {
            self.battle.slots(side).unwrap()[1..]
                .iter()
                .filter(|slot| slot.id != 0 && slot.hp == 0)
                .count() as u8
        });
        let lost = std::array::from_fn(|i| self.battle.maximum[i] - self.hp()[i]);
        let reason = if destroyed[0] != destroyed[1] {
            DecisionReason::Destroyed(destroyed)
        } else if lost[0] != lost[1] {
            DecisionReason::HpLost(lost)
        } else {
            DecisionReason::Lottery
        };
        let left_wins = match reason {
            DecisionReason::Destroyed([left, right]) => left < right,
            DecisionReason::HpLost([left, right]) => left < right,
            DecisionReason::Lottery => draw(&mut word) & 1 == 0,
        };
        self.live = Some(word);
        self.settlement = Settlement::Decided;
        self.last_navi_damage = [0; 2];
        Ok(Decision {
            winner: if left_wins { Side::Left } else { Side::Right },
            reason,
        })
    }

    pub fn mirror_navi(&self, spent: [bool; 2]) -> Result<(Self, Side, Impact, u8), TurnError> {
        let (next, side, impact, _, draws) = self.mirror_navi_with_gauges(spent, &mut [0; 2])?;
        Ok((next, side, impact, draws))
    }

    pub fn mirror_navi_with_gauges(
        &self,
        spent: [bool; 2],
        gauges: &mut [u8; 2],
    ) -> Result<(Self, Side, Impact, bool, u8), TurnError> {
        if self.status() != Status::Complete {
            return Err(TurnError::Unexpected(self.status()));
        }
        let cards = [Side::Left, Side::Right].map(|side| {
            let id = self.battle.slots(side).unwrap()[0].id;
            self.battle
                .catalog
                .get(id)
                .filter(|_| !spent[side as usize])
        });
        let (side, tied) = self.compare_pair(cards)?;
        let card = cards[side as usize].unwrap();
        let res = self
            .execute_full_action(card, Attack::Navi { side, tied }, Some(gauges))
            .map_err(|reason| match reason {
                PredictionError::Battle(error) => TurnError::Battle(error),
                _ => TurnError::Unexpected(self.status()),
            })?;
        Ok((res.next, side, res.impact, res.countered, res.draws))
    }

    /// Execute the next ready Slot-6 end-of-turn defense trigger (`TimeBomb`, `Prism`, `Balloons`).
    #[allow(clippy::type_complexity)]
    pub fn mirror_slot6(
        &self,
        gauges: &mut [u8; 2],
    ) -> Result<Option<(Self, Side, usize, u8, Impact, u8)>, TurnError> {
        let slots = [
            self.slot6_ready(Side::Left),
            self.slot6_ready(Side::Right),
        ];
        if slots == [None, None] {
            return Ok(None);
        }
        let cards = [Side::Left, Side::Right].map(|side| {
            let slot = slots[side as usize]?;
            self.slot_chip(side, slot)
        });
        let records = cards.map(|card| {
            card.map(|c| Record {
                hp: 1,
                sp: 1, // Live SP is 0 on both sides after defense installation; compare element then tie.
                element: effects::effective_element(c.effect_word),
            })
            .unwrap_or_default()
        });
        let word = self.mirror_word()?;
        let (side, tied) = match initiative::compare_with_skip(
            records[0],
            records[1],
            Some(word),
            u8::from(self.ai_slotin_enabled),
        ) {
            Order::Only(side) => (side, false),
            Order::First(side, reason) => (side, reason == Reason::Tie),
            _ => return Err(TurnError::Unexpected(self.status())),
        };
        let slot = slots[side as usize].unwrap();
        let card = cards[side as usize].unwrap();
        let res = self
            .execute_full_action(card, Attack::Defense { side, slot, tied }, Some(gauges))
            .map_err(|reason| match reason {
                PredictionError::Battle(error) => TurnError::Battle(error),
                _ => TurnError::Unexpected(self.status()),
            })?;
        Ok(Some((res.next, side, slot, card.id, res.impact, res.draws)))
    }

    fn compare_pair(&self, cards: [Option<&Chip>; 2]) -> Result<(Side, bool), TurnError> {
        let word = self.mirror_word()?;
        let [left, right] = cards.map(|card| card.map(Record::from).unwrap_or_default());
        match initiative::compare_with_skip(
            left,
            right,
            Some(word),
            u8::from(self.ai_slotin_enabled),
        ) {
            Order::Only(side) => Ok((side, false)),
            Order::First(side, reason) => Ok((side, reason == Reason::Tie)),
            _ => Err(TurnError::Unexpected(self.status())),
        }
    }
}
