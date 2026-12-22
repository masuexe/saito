//! Step through the three physical slot pairs of one selection. No timing,
//! hit chance, root action, Slot-In or transition to a new turn is inferred.

use super::{
    Battle, Error, Input, Side, Source,
    initiative::{self, Order, Reason, Record},
    selection::{draw, slot_paths},
};
use crate::{Catalog, Deck};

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
    pub word: Option<u16>,
    pub order: Order,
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
    live: Option<u16>,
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

    /// Estimated word immediately before the next action. None after an
    /// unmeasured effect or a stop condition. Never use this for a new turn.
    pub fn word(&self) -> Option<u16> {
        self.live
    }

    fn pair(&self, index: usize) -> Forecast {
        Forecast {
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
        for side in [Side::Left, Side::Right] {
            if self.hp()[side as usize] == 0 {
                return Status::KnockedOut(side);
            }
        }
        (0..3)
            .find_map(|i| self.attempt(i))
            .unwrap_or(Status::Complete)
    }

    /// Preview the remaining pairs assuming no chip destruction or KO.
    /// A missing word still allows an element or speed comparison.
    pub fn forecast(&self) -> [Forecast; 3] {
        if self.hp().contains(&0) {
            return [Forecast {
                order: Order::Skip,
                word: None,
            }; 3];
        }
        let mut turn = self.clone();
        std::array::from_fn(|i| {
            let forecast = turn.pair(i);
            while let Some(Status::Ready(action)) = turn.attempt(i) {
                turn.spend(action);
            }
            forecast
        })
    }

    fn spend(&mut self, action: Attempt) {
        self.close_before(action.pair);
        self.closed[action.side as usize][action.pair - 1] = true;
        self.live = self.live.and_then(|mut word| {
            // R8 plus the two-sided chip 68 follow-up. 30/31 have
            // variable effect draws. Never guess an unmeasured count.
            let draws = match action.chip {
                68 if action.side == Side::Right => 2,
                4 | 5 | 6 | 8 | 12 | 16 | 20 | 52 | 68 | 119 => 1,
                _ => return None,
            };
            for _ in 0..draws + usize::from(action.tied) {
                draw(&mut word);
            }
            Some(word)
        });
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
        let input = match outcome {
            Outcome::Hit => Input::Action(attempt.side, Source::Slot(attempt.slot)),
            Outcome::Observed(hp) => Input::Observe(hp),
        };
        self.battle.apply(0, input).map_err(TurnError::Battle)?;
        self.spend(attempt);
        if self.hp().contains(&0) {
            self.live = None;
        }
        Ok(attempt)
    }
}
