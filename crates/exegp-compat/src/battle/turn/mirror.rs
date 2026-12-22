//! A89J R14, neutral 200/200 install at frame 2419. The observed opponent
//! record 22 is an input. No general R/L selection rule is implied.
use super::*;
use crate::{L, R};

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
    /// regular slot uses a known attack. Slot-In remains a separate input.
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
    /// The boolean distinguishes insertion from skipping to settlement.
    pub fn mirror_entry(&self, gauge: u8) -> Result<Option<(Self, bool)>, TurnError> {
        let mut word = self.mirror_word()?;
        // R15: L is eligible from 60, R from 70. Empty sockets cannot
        // trigger entry. HP and SP affect the later attack only.
        let slots = self.battle.slots(Side::Right).unwrap();
        if gauge < 60 || (slots[L].id == 0 && (gauge < 70 || slots[R].id == 0)) {
            return Ok(None);
        }
        // R14 table at 08150EBC. Natural gauges saturate at 99.
        let cut = *[81, 84, 88, 91, 93, 95, 96, 97]
            .get(usize::from(gauge / 5 - 12))
            .ok_or(TurnError::Unexpected(self.status()))?;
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
        let chip = self
            .battle
            .catalog
            .get(id)
            .ok_or(TurnError::Battle(Error::UnsupportedChip(id)))?;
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
