//! A89J R14, neutral 200/200 install at frame 2419. The observed opponent
//! record 22 is an input. No general R/L selection rule is implied.
use super::*;
use crate::L;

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

impl Turn {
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
    /// The boolean distinguishes insertion from skipping to settlement.
    pub fn mirror_entry(&self, gauge: u8) -> Result<Option<(Self, bool)>, TurnError> {
        let mut word = self.mirror_word()?;
        if gauge < 60 {
            return Ok(None);
        }
        // Only the part of 08150EBC reached by the verified seeds.
        let cut = match gauge / 5 {
            12 => 81,
            13 => 84,
            _ => return Err(TurnError::Unexpected(self.status())),
        };
        if draw(&mut word) % 100 >= 50 {
            return Ok(None);
        }
        let insert = draw(&mut word) % 100 < cut;
        let mut next = self.clone();
        next.live = Some(word);
        Ok(Some((next, insert)))
    }

    /// External action, never consumes one of the three paired attempts.
    pub fn mirror_insert(&self) -> Result<(Self, Impact, u8), TurnError> {
        let mut word = self.mirror_word()?;
        let side = Side::Right;
        let id = self.battle.slots(side).unwrap()[L].id;
        let chip = self.battle.catalog.get(id).unwrap();
        if id != 1 || chip.sp == 0 || self.chip_hp(side, L) == Some(0) {
            return Err(TurnError::Battle(Error::UnsupportedChip(id)));
        }
        let mut next = self.clone();
        draw(&mut word);
        let hit = i32::from(draw(&mut word) % 99 + 1) <= self.limit(side, chip);
        let impact = if hit {
            next.battle
                .resolve(0, side, Source::Slot(L))
                .map_err(TurnError::Battle)?;
            Impact::NaviOnly
        } else {
            Impact::Miss
        };
        next.live = Some(word);
        Ok((next, impact, 2))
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
        next.live = Some(word);
        next.battle
            .resolve(0, side, Source::Slot(0))
            .map_err(TurnError::Battle)?;
        let foe = side.other();
        if let Some(slot) = self.last_living(foe) {
            let hp = self.chip_hp(foe, slot).unwrap().saturating_sub(card.ap);
            next.battle
                .apply(0, Input::ObserveChip(foe, slot, hp))
                .map_err(TurnError::Battle)?;
        }
        Ok((next, side, draws))
    }
}
