//! Deterministic, event-stepped A89J battle simulation.
//!
//! Selection runs on construction. Each advance commits one verified event.
//! The caller owns the clock and event history. A clone includes the shared
//! immutable catalog, phase and spent slots.
#![forbid(unsafe_code)]

mod continuity;
mod mirror;
use continuity::Phase;
pub use continuity::{Action, Event, NaviOutcome, poison_decks};
use exegp_compat::battle::turn::{Status, Turn};
pub use exegp_compat::{
    Catalog, Deck,
    battle::{
        Error, Side,
        turn::{
            Attempt, Decision, DecisionReason, Impact, PredictionError, SlotOutcome, Socket,
            TurnError,
        },
    },
};

/// HP in left/right order. The three program values on each side follow
/// the selected path, including empty and already spent positions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Health {
    pub navis: [u16; 2],
    pub programs: [[u16; 3]; 2],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct State {
    pub health: Health,
    pub stage: u8,
    /// Slot-In gauges in left/right order on supported neutral previews.
    pub gauges: Option<[u8; 2]>,
    pub barriers: [bool; 2],
    /// Active defense/barrier/aura/trap/object chip ID in left/right order.
    pub active_defense: [Option<u8>; 2],
    /// Navi paralysis status in left/right order.
    pub paralyzed: [bool; 2],
    /// Player R and L HP, including registered sockets awaiting removal.
    pub player_socket_hp: [u16; 2],
    /// Opponent R and L HP, including registered sockets awaiting removal.
    pub opponent_socket_hp: [u16; 2],
    /// Populated chip slots (`1..=11`) whose HP has dropped to 0 (permanently deleted).
    pub destroyed: [[bool; 12]; 2],
    pub turn: u32,
    pub paths: [[usize; 3]; 2],
    /// Physical slots whose SP has been consumed, including the Navi (0).
    pub spent: [[bool; 12]; 2],
    /// None after an external field observation.
    pub word: Option<u16>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProgramEvent {
    pub action: Attempt,
    pub impact: Impact,
    pub draws: u8,
    pub before: State,
    pub after: State,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stop {
    Unverified {
        action: Attempt,
        reason: PredictionError,
    },
    NaviActions,
    RequiresAdvance,
    /// The selected socket needs an unsupported attack.
    SlotIn {
        chip: u8,
    },
    SelectionLimit,
    /// The last event settled turn ten without a KO.
    Decided(Decision),
    Transition(TurnError),
    FieldSettled,
    MissingWord {
        pair: usize,
    },
    KnockedOut(Side),
}

/// Observations are separated from calculated outcomes. In particular,
/// the difference between the last program and this input is not field damage.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FieldEvent {
    pub observed_after_navis: Health,
    pub after: State,
}

#[derive(Clone, Debug)]
pub struct Battle {
    decks: [Deck; 2],
    turn: Turn,
    phase: Phase,
    verified_turns: u32,
    gauges: Option<[u8; 2]>,
    spent: [[bool; 12]; 2],
}

impl Battle {
    /// The seed is the word immediately before the opening selection.
    pub fn new(catalog: &Catalog, decks: [Deck; 2], seed: u16, stage: u8) -> Result<Self, Error> {
        Ok(Self {
            decks,
            phase: Phase::Programs,
            gauges: None,
            verified_turns: continuity::verified_turns(catalog, decks, seed, stage),
            spent: [[false; 12]; 2],
            turn: Turn::for_stage(catalog, decks, seed, stage)?,
        })
    }

    pub fn decks(&self) -> &[Deck; 2] {
        &self.decks
    }

    pub fn paths(&self) -> [[usize; 3]; 2] {
        self.turn.paths()
    }

    pub fn state(&self) -> State {
        let programs = [Side::Left, Side::Right].map(|side| {
            self.paths()[side as usize].map(|slot| self.turn.chip_hp(side, slot).unwrap())
        });
        let destroyed = [Side::Left, Side::Right].map(|side| {
            let slots = self.decks[side as usize].slots();
            std::array::from_fn(|slot| {
                slot != 0 && slots[slot] != 0 && self.turn.chip_hp(side, slot).unwrap_or(0) == 0
            })
        });
        State {
            turn: self.turn.number(),
            gauges: self.gauges,
            barriers: [Side::Left, Side::Right].map(|side| self.turn.barrier_active(side)),
            active_defense: [Side::Left, Side::Right].map(|side| self.turn.active_defense_chip(side)),
            paralyzed: [Side::Left, Side::Right].map(|side| self.turn.paralyzed(side)),
            player_socket_hp: [Socket::R, Socket::L]
                .map(|slot| self.turn.chip_hp(Side::Left, slot as usize).unwrap()),
            opponent_socket_hp: [Socket::R, Socket::L]
                .map(|slot| self.turn.chip_hp(Side::Right, slot as usize).unwrap()),
            destroyed,
            paths: self.paths(),
            spent: self.spent,
            health: Health {
                navis: self.turn.hp(),
                programs,
            },
            stage: self.turn.stage().expect("deck battles always have a stage"),
            word: self.turn.word(),
        }
    }

    /// Stop before an unresolved attempt without advancing the RNG or
    /// consuming the acting slot. Repeating a stopped step is safe.
    pub fn step(&mut self) -> Result<ProgramEvent, Stop> {
        // R14 interleaves inserted actions with program pairs.
        if self.gauges.is_some() {
            return Err(Stop::RequiresAdvance);
        }
        self.program()
    }

    fn program(&mut self) -> Result<ProgramEvent, Stop> {
        if self.phase == Phase::End {
            return Err(Stop::SelectionLimit);
        }
        let action = match self.turn.status() {
            Status::Ready(a) => a,
            Status::Complete => return Err(Stop::NaviActions),
            Status::FieldSettled => return Err(Stop::FieldSettled),
            Status::NeedsWord { pair } => return Err(Stop::MissingWord { pair }),
            Status::KnockedOut(side) => return Err(Stop::KnockedOut(side)),
        };
        let p = self
            .turn
            .try_predict()
            .map_err(|reason| Stop::Unverified { action, reason })?;
        let before = self.state();
        self.turn = p.next;
        self.spent[action.side as usize][action.slot] = true;
        Ok(ProgramEvent {
            action,
            impact: p.impact,
            draws: p.draws,
            before,
            after: self.state(),
        })
    }

    /// R12 verification entry point. Only accept losses to selected programs
    /// between the last pair and the field tick. Validate on a branch so a
    /// rejected observation cannot partially modify a future replay.
    pub fn field_after_navis(&mut self, observed: Health) -> Result<FieldEvent, TurnError> {
        let status = self.turn.status();
        if status != Status::Complete || self.phase != Phase::Programs || self.gauges.is_some() {
            return Err(TurnError::Unexpected(status));
        }
        let mut branch = self.turn.clone();
        let before = self.state().health;
        for side in [Side::Left, Side::Right] {
            let i = side as usize;
            for (j, slot) in self.paths()[i].into_iter().enumerate() {
                let hp = observed.programs[i][j];
                let old = before.programs[i][j];
                if hp > old {
                    return Err(TurnError::Battle(Error::InvalidChipHp(slot)));
                }
                if hp < old {
                    branch
                        .observe_chip(side, slot, hp)
                        .map_err(TurnError::Battle)?;
                }
            }
        }
        self.turn = branch.field_phase(observed.navis)?;
        Ok(FieldEvent {
            observed_after_navis: observed,
            after: self.state(),
        })
    }
}
