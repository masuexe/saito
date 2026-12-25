//! Neutral previews. Socket support depends on both decks and their orientation.
use super::*;
use crate::R;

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

// Shared by ordinary slots and Slot-In. Swords 36–38, Recovery 117–124,
// Barrier 145 and field setters 184–190 are ordinary-only.
fn supported_attack(card: &Chip) -> bool {
    matches!(
        card.program(),
        Some(Program::Navi | Program::Multi(_) | Program::Rear | Program::Random | Program::All)
    ) || (
        card.id,
        card.hp,
        card.sp,
        card.ap,
        card.effect_word,
        card.accuracy,
    ) == (85, 100, 20, 120, 0x805, 75)
}

// R17, R18 and R20 measure these targets. An effect word alone does
// not establish the behavior of a different Navi.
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
    /// All eight verified Navis can face each other on field 0 with optional R/L sockets.
    pub fn neutral_preview(
        catalog: &Catalog,
        decks: [Deck; 2],
        seed: u16,
    ) -> Result<Option<Self>, Error> {
        Self::stage_preview(catalog, decks, seed, 0)
    }

    /// All eight verified Navis can face each other on any field (0–6) with optional R/L sockets.
    pub fn stage_preview(
        catalog: &Catalog,
        decks: [Deck; 2],
        seed: u16,
        stage: u8,
    ) -> Result<Option<Self>, Error> {
        if stage > 6 {
            return Err(Error::UnsupportedStage(stage));
        }
        let ids = decks.map(|deck| deck.slots()[0]);
        if ids
            .iter()
            .any(|&id| catalog.get(id).and_then(navi_target).is_none())
        {
            return Ok(None);
        }
        let [left, right] = decks.each_ref().map(Deck::slots);
        let special = stage != 0
            || decks.iter().any(|deck| {
                deck.slots()[1..R].iter().any(|id| {
                    matches!(
                        id,
                        36..=38 | 51..=54 | 75..=77 | 117..=124 | 145 | 184..=190
                    )
                })
            });
        let unrestricted = ids == [200; 2] && !special;
        let mut has_program = false;
        for deck in &decks {
            for &id in &deck.slots()[1..R] {
                if id == 0 {
                    continue;
                }
                has_program = true;
                if !catalog.get(id).is_some_and(|card| {
                    if matches!(id, 36..=38) {
                        matches!(
                            (
                                id,
                                card.hp,
                                card.sp,
                                card.ap,
                                card.effect_word,
                                card.accuracy
                            ),
                            (36, 150, 30, 30, 0x32, 70)
                                | (37, 60, 10, 10, 0x33, 61)
                                | (38, 160, 20, 0, 0x34, 70)
                        )
                    } else if id == 145 {
                        Self::is_barrier(card) && card.hp == 120
                    } else if matches!(id, 184..=190) {
                        Self::field_setter(card).is_some() && card.hp == 10
                    } else if card.program() == Some(Program::Recover) {
                        true
                    } else {
                        supported_attack(card)
                    }
                }) {
                    return Ok(None);
                }
            }
        }
        // Preserve the existing stop at the first unsupported insertion for
        // MegaMan mirrors with ordinary attack programs on field 0. Everywhere
        // else, require verified attack sockets up front.
        if !(unrestricted && has_program) {
            for &id in left[R..].iter().chain(&right[R..]) {
                if id != 0
                    && !catalog
                        .get(id)
                        .is_some_and(|chip| chip.hp > 0 && chip.sp > 0 && supported_attack(chip))
                {
                    return Ok(None);
                }
            }
        }
        let mut turn = Self::for_stage(catalog, decks, seed, stage)?;
        turn.mirror = true;
        // Only custom decks may branch away from the captured KO routes.
        turn.manual_slots = true;
        Ok(Some(turn))
    }

    pub fn mirror_opening(catalog: &Catalog, seed: u16) -> Result<(Self, [Deck; 2]), Error> {
        if !matches!(seed, 0xe2ea | 0x1b7d | 0x6a51) {
            return Err(Error::UnverifiedSeed(seed));
        }
        // These are the input records, not predicted event results.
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
        (side == Side::Right || self.manual_slots)
            && self.registered_on[side as usize][slot as usize - R].is_none()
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

    /// A failed opponent gate only peeks at the first draw. Previously
    /// registered sockets are excluded even if their entry ran short.
    /// On Hole (stage 5), AI Slot-In (A89J 0x0802EC7C / 0x0803FC2C) skips
    /// sockets whose attack is blocked on holes.
    pub fn mirror_entry(
        &self,
        gauge: u8,
        spent: &[bool; 12],
    ) -> Result<Option<SlotEntry>, TurnError> {
        let mut word = self.mirror_word()?;
        let eligible = |slot: Socket| {
            self.socket_available(Side::Right, slot)
                && !(self.stage == Some(5)
                    && self.battle.slots(Side::Right).is_some_and(|slots| {
                        self.battle
                            .catalog
                            .get(slots[slot as usize].id)
                            .and_then(|chip| self.before_accuracy(chip))
                            == Some(Impact::Blocked)
                    }))
        };
        let slot = if gauge >= 70 && eligible(Socket::R) {
            Socket::R
        } else if gauge >= 60 && eligible(Socket::L) {
            Socket::L
        } else {
            return Ok(None);
        };
        if draw(&mut word) % 100 >= 50 {
            return Ok(None);
        }
        self.slot_entry(Side::Right, slot, gauge, spent[slot as usize], word)
            .map(Some)
    }

    /// Player requests at an action boundary skip the opponent's 50% gate.
    pub fn player_entry(&self, gauge: u8, slot: Socket) -> Result<SlotEntry, TurnError> {
        if gauge < 5 || !self.socket_available(Side::Left, slot) {
            return Err(TurnError::Unexpected(self.status()));
        }
        self.slot_entry(Side::Left, slot, gauge, false, self.mirror_word()?)
    }

    fn slot_entry(
        &self,
        side: Side,
        slot: Socket,
        gauge: u8,
        spent: bool,
        mut word: u16,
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
        } else if spent || self.socket_attack(side, slot)?.is_none() {
            SlotOutcome::Unavailable
        } else {
            SlotOutcome::Insert
        };
        let mut next = self.clone();
        next.registered_on[side as usize][slot as usize - R] = Some(self.number());
        next.live = Some(word);
        Ok(SlotEntry {
            next,
            slot,
            outcome,
        })
    }

    fn socket_attack(&self, side: Side, slot: Socket) -> Result<Option<&Chip>, TurnError> {
        let record = &self.battle.slots(side).unwrap()[slot as usize];
        let unsupported = TurnError::Battle(Error::UnsupportedChip(record.id));
        let chip = self.battle.catalog.get(record.id).ok_or(unsupported)?;
        if record.hp == 0 || chip.sp == 0 {
            return Ok(None);
        }
        if !supported_attack(chip) {
            return Err(unsupported);
        }
        Ok(Some(chip))
    }

    /// Both entries are checked before comparing the inserted attacks.
    pub fn mirror_insert(
        &self,
        pending: [Option<Socket>; 2],
    ) -> Result<(Self, Side, Impact, u8), TurnError> {
        if pending[Side::Left as usize].is_some() && !self.manual_slots {
            return Err(TurnError::Unexpected(self.status()));
        }
        let mut cards = [None; 2];
        for side in [Side::Left, Side::Right] {
            let i = side as usize;
            if let Some(slot) = pending[i] {
                cards[i] = self.socket_attack(side, slot)?;
            }
        }
        self.resolve_pair(cards, |side, tied| Attack::Socket { side, tied })
    }

    /// Resolve A89J 0x0802E7BC after field settlement and socket cleanup.
    /// The host restores SP and records the terminal event.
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
        // All eleven chip records count, including cleared R/L sockets and
        // chips outside the final selected path. Empty slots never count.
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
        Ok(Decision {
            winner: if left_wins { Side::Left } else { Side::Right },
            reason,
        })
    }

    pub fn mirror_navi(&self, spent: [bool; 2]) -> Result<(Self, Side, Impact, u8), TurnError> {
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
        self.resolve_pair(cards, |side, tied| Attack::Navi { side, tied })
    }

    fn resolve_pair(
        &self,
        cards: [Option<&Chip>; 2],
        attack: impl FnOnce(Side, bool) -> Attack,
    ) -> Result<(Self, Side, Impact, u8), TurnError> {
        let word = self.mirror_word()?;
        let [left, right] = cards.map(|card| card.map(Record::from).unwrap_or_default());
        let (side, tied) = match initiative::compare(left, right, Some(word)) {
            Order::Only(side) => (side, false),
            Order::First(side, reason) => (side, reason == Reason::Tie),
            _ => return Err(TurnError::Unexpected(self.status())),
        };
        let card = cards[side as usize].ok_or(TurnError::Unexpected(self.status()))?;
        let (next, impact, draws) =
            self.resolve_attack(card, attack(side, tied))
                .map_err(|reason| match reason {
                    PredictionError::Battle(error) => TurnError::Battle(error),
                    _ => TurnError::Unexpected(self.status()),
                })?;
        Ok((next, side, impact, draws))
    }
}
