//! Neutral 200/200 previews, including the R14 opening and R15 automatic Slot-In.
use super::*;
use crate::{L, R};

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

// The 36–38 probes do not distinguish fixed targets from random hits
// across seeds. Keep 36 confined to the captured R14 example.
fn supported_attack(card: &Chip) -> bool {
    matches!(
        card.program(),
        Some(Program::Navi | Program::Rear | Program::Random | Program::All)
    ) || (
        card.id,
        card.hp,
        card.sp,
        card.ap,
        card.effect_word,
        card.accuracy,
    ) == (85, 100, 20, 120, 0x805, 75)
}

impl Turn {
    /// A custom neutral preview can continue across turns only if every
    /// regular slot uses a known attack. Sockets are checked on entry.
    pub fn neutral_preview(
        catalog: &Catalog,
        decks: [Deck; 2],
        seed: u16,
    ) -> Result<Option<Self>, Error> {
        let Some(navi) = catalog.get(200) else {
            return Ok(None);
        };
        if (
            navi.hp,
            navi.sp,
            navi.ap,
            navi.effect_word,
            navi.accuracy,
            navi.defense,
        ) != (500, 30, 50, 0x10, 97, 89)
        {
            return Ok(None);
        }
        let mut has_program = false;
        for deck in &decks {
            if deck.slots()[0] != 200 {
                return Ok(None);
            }
            for &id in &deck.slots()[1..R] {
                if id == 0 {
                    continue;
                }
                has_program = true;
                if !catalog.get(id).is_some_and(supported_attack) {
                    return Ok(None);
                }
            }
        }
        if !has_program {
            return Ok(None);
        }
        let mut turn = Self::for_stage(catalog, decks, seed, 0)?;
        turn.mirror = true;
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
            && self.stage == Some(0)
            && !self.field_settled
            && !self.hp().contains(&0)
            && !self.has_unresolved_barrier()
            && let Some(word) = self.live
        {
            return Ok(word);
        }
        Err(TurnError::Unexpected(self.status()))
    }

    /// A failed gate only peeks at the first draw. Entry commits both.
    /// Selection uses the record tag, even if the socket is already spent.
    pub fn mirror_entry(
        &self,
        gauge: u8,
        spent: &[bool; 12],
    ) -> Result<Option<SlotEntry>, TurnError> {
        let mut word = self.mirror_word()?;
        let slots = self.battle.slots(Side::Right).unwrap();
        let slot = if gauge >= 70 && slots[R].id != 0 {
            Socket::R
        } else if gauge >= 60 && slots[L].id != 0 {
            Socket::L
        } else {
            return Ok(None);
        };
        // R14 table at 08150EBC. Natural gauges reach 100 on action 20.
        let cut = *[81, 84, 88, 91, 93, 95, 96, 97, 100]
            .get(usize::from(gauge / 5 - 12))
            .ok_or(TurnError::Unexpected(self.status()))?;
        if draw(&mut word) % 100 >= 50 {
            return Ok(None);
        }
        let outcome = if draw(&mut word) % 100 >= cut {
            SlotOutcome::Short
        } else if spent[slot as usize] || self.socket_attack(slot)?.is_none() {
            SlotOutcome::Unavailable
        } else {
            SlotOutcome::Insert
        };
        let mut next = self.clone();
        next.live = Some(word);
        Ok(Some(SlotEntry {
            next,
            slot,
            outcome,
        }))
    }

    // Reject unsupported effects before committing the entry draws, but
    // only if the selected record can actually attack.
    fn socket_attack(&self, slot: Socket) -> Result<Option<&Chip>, TurnError> {
        let record = &self.battle.slots(Side::Right).unwrap()[slot as usize];
        let unsupported = TurnError::Battle(Error::UnsupportedChip(record.id));
        let chip = self.battle.catalog.get(record.id).ok_or(unsupported)?;
        if record.hp == 0 || chip.sp == 0 {
            return Ok(None);
        }
        supported_attack(chip)
            .then_some(Some(chip))
            .ok_or(unsupported)
    }

    /// External action, never consumes one of the three paired attempts.
    pub fn mirror_insert(&self, slot: Socket) -> Result<(Self, Impact, u8), TurnError> {
        self.mirror_word()?;
        let chip = self.socket_attack(slot)?.ok_or_else(|| {
            let id = self.battle.slots(Side::Right).unwrap()[slot as usize].id;
            TurnError::Battle(Error::UnsupportedChip(id))
        })?;
        self.resolve_attack(chip, None)
            .map_err(|reason| match reason {
                PredictionError::Battle(error) => TurnError::Battle(error),
                _ => TurnError::Unexpected(self.status()),
            })
    }

    pub fn mirror_navi(&self, spent: [bool; 2]) -> Result<(Self, Side, u8), TurnError> {
        let mut word = self.mirror_word()?;
        if self.status() != Status::Complete {
            return Err(TurnError::Unexpected(self.status()));
        }
        let card = self.battle.catalog.get(200).unwrap();
        let [left, right] = spent.map(|used| {
            if used {
                Record::default()
            } else {
                Record::from(card)
            }
        });
        let (side, tied) = match initiative::compare(left, right, Some(word)) {
            Order::Only(side) => (side, false),
            Order::First(side, reason) => (side, reason == Reason::Tie),
            _ => return Err(TurnError::Unexpected(self.status())),
        };
        let draws = 3 + u8::from(tied);
        for _ in 0..draws {
            draw(&mut word);
        }
        let mut next = self.clone();
        let foe = side.other();
        if let Some(slot) = self.last_living(foe) {
            let hp = self.chip_hp(foe, slot).unwrap().saturating_sub(card.ap);
            next.battle
                .apply(0, Input::ObserveChip(foe, slot, hp))
                .map_err(TurnError::Battle)?;
        }
        next.battle
            .resolve(0, side, Source::Slot(0))
            .map_err(TurnError::Battle)?;
        let victory = next.hp()[Side::Right as usize] == 0;
        if victory {
            draw(&mut word);
        }
        next.live = Some(word);
        Ok((next, side, draws + u8::from(victory)))
    }
}
