//! Step through the three physical slot pairs of one selection. No timing,
//! hit chance, root action, Slot-In or transition to a new turn is inferred.

use super::{
    Battle, Error, Input, Side, Source,
    initiative::{self, Order, Record},
    selection::slot_paths,
};
use crate::{Catalog, Deck};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attempt {
    /// One-based position along the path, independent of the physical slot.
    pub pair: usize,
    pub side: Side,
    pub slot: usize,
    pub chip: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ready(Attempt),
    NeedsWord { pair: usize },
    KnockedOut(Side),
    Complete,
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
    live: Option<(usize, u16)>,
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
            live: Some((0, initiative::opening_word(seed))),
        })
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

    pub fn status(&self) -> Status {
        use Side::{Left, Right};
        for side in [Left, Right] {
            if self.hp()[side as usize] == 0 {
                return Status::KnockedOut(side);
            }
        }
        for index in 0..3 {
            let pair = index + 1;
            let word = self.live.filter(|&(i, _)| i == index).map(|(_, word)| word);
            let side = match initiative::compare(
                self.record(Left, index),
                self.record(Right, index),
                word,
            ) {
                Order::Skip => continue,
                Order::NeedsState => return Status::NeedsWord { pair },
                Order::Only(side) | Order::First(side, _) => side,
            };
            let slot = self.paths[side as usize][index];
            let chip = self.battle.slots(side).unwrap()[slot].id;
            return Status::Ready(Attempt {
                pair,
                side,
                slot,
                chip,
            });
        }
        Status::Complete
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
        self.live = Some((pair - 1, word));
        Ok(())
    }

    /// External damage can disable a later chip even after selection.
    pub fn observe_chip(&mut self, side: Side, slot: usize, hp: u16) -> Result<(), Error> {
        self.battle.apply(0, Input::ObserveChip(side, slot, hp))?;
        Ok(())
    }

    /// Successful confirmations spend this physical slot even on zero damage.
    /// The shared settlement engine accepts ordered inputs at the same frame.
    pub fn settle(&mut self, outcome: Outcome) -> Result<Attempt, TurnError> {
        let status = self.status();
        let Status::Ready(attempt) = status else {
            return Err(TurnError::Unexpected(status));
        };
        let input = match outcome {
            Outcome::Hit => Input::Action(attempt.side, Source::Slot(attempt.slot)),
            Outcome::Observed(hp) => Input::Observe(hp),
        };
        self.battle.apply(0, input).map_err(TurnError::Battle)?;
        self.close_before(attempt.pair);
        self.closed[attempt.side as usize][attempt.pair - 1] = true;
        self.live = None;
        Ok(attempt)
    }
}
