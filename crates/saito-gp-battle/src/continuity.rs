//! A89J round 13. Only the measured opening records can enter this sequence.
//! The stopping point is a selection, never a guessed first action.
use super::*;

const LEFT: [u8; 12] = [200, 188, 52, 31, 6, 36, 68, 8, 30, 85, 4, 9];
// The capture ends at opponent record 21. Leave the unused L socket empty.
const RIGHT: [u8; 12] = [239, 4, 4, 119, 5, 1, 1, 0, 0, 1, 16, 0];

pub fn poison_decks(catalog: &Catalog) -> Result<[Deck; 2], exegp_compat::Error> {
    let build = |ids: [u8; 12]| {
        ids.into_iter()
            .enumerate()
            .try_fold(Deck::default(), |deck, (slot, id)| {
                deck.replacing(catalog, slot, id)
            })
    };
    Ok([build(LEFT)?, build(RIGHT)?])
}

pub(super) fn verified_turns(catalog: &Catalog, decks: [Deck; 2], seed: u16, stage: u8) -> u32 {
    if seed != 0xe2ea || stage != 0 || *decks[1].slots() != RIGHT {
        return 0;
    }
    let left = *decks[0].slots();
    let mut lava = LEFT;
    lava[1] = 184;
    let blind = [200, 188, 31, 30, 6, 36, 68, 8, 52, 85, 4, 9];
    let turns = if left == LEFT {
        2
    } else if left == lava || left == blind {
        1
    } else {
        return 0;
    };
    // The game code alone also accepts edited catalogs. Require the measured
    // parameters of the actors and targets before scheduling the Navi tail.
    for (id, hp, sp, ap, effect, accuracy, defense) in [
        (200, 500, 30, 50, 0x10, 97, 89),
        (239, 500, 50, 30, 0, 70, 75),
        (4, 40, 180, 30, 0x10, 112, 0),
        (5, 70, 100, 50, 0x10, 115, 0),
        (8, 40, 160, 20, 0x2010, 112, 0),
        (30, 130, 90, 90, 0x2030, 69, 0),
        (31, 130, 90, 90, 0x4030, 68, 0),
        (68, 120, 100, 60, 0x4010, 85, 0),
        (119, 80, 130, 50, 0xd0, 100, 0),
        (184, 10, 60, 0, 0xe1, 100, 0),
        (188, 10, 60, 0, 0xe6, 100, 0),
    ] {
        if !left.contains(&id) && !RIGHT.contains(&id) {
            continue;
        }
        let c = catalog.get(id).unwrap();
        if (c.hp, c.sp, c.ap, c.effect_word, c.accuracy, c.defense)
            != (hp, sp, ap, effect, accuracy, defense)
        {
            return 0;
        }
    }
    turns
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Phase {
    Programs,
    Charge,
    InputWindow,
    /// Queued Turn-Start AI Slot-In (`0x0802E978`) awaiting `BattleSlotInStep` resolution.
    OpponentQueued { slot: Socket, gauge: u8 },
    /// Manual Slot-In(s) registered during `InputWindow` (supports both sides in PvP).
    ManualReady([Option<Socket>; 2]),
    Insert([Option<Socket>; 2]),
    Field,
    Restore,
    Select,
    Decided(Decision),
    End,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NaviOutcome {
    Hit,
    Miss,
    Absorbed,
    Paralyzed,
    Countered,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Program(Attempt, Impact),
    SlotIn {
        side: Side,
        slot: Socket,
        outcome: SlotOutcome,
    },
    SlotAttack {
        side: Side,
        slot: Socket,
        chip: u8,
        impact: Impact,
    },
    Navi {
        side: Side,
        outcome: NaviOutcome,
    },
    /// End-of-turn Slot-6 active defense trigger (`TimeBomb`, `Prism`, `Balloons`).
    Defense {
        side: Side,
        slot: usize,
        chip: u8,
        impact: Impact,
    },
    Field,
    Restore,
    Selection,
    Decision(Decision),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event {
    pub action: Action,
    pub draws: u8,
    pub before: State,
    pub after: State,
}

impl Battle {
    /// Advance one verified event. Includes the separate R14 example when selected.
    pub fn advance(&mut self) -> Result<Event, Stop> {
        if let Some(gauges) = self.gauges {
            return self.advance_mirror(gauges);
        }
        let before = self.state();
        let (action, draws) = match self.phase {
            Phase::Programs => match self.step() {
                Ok(e) => (Action::Program(e.action, e.impact), e.draws),
                Err(Stop::NaviActions) if self.verified_turns >= before.turn => {
                    self.navi(Side::Right)?
                }
                Err(reason) => return Err(reason),
            },
            Phase::Charge => self.navi(Side::Left)?,
            Phase::Field => {
                self.turn = self.turn.settle_field().map_err(Stop::Transition)?;
                self.phase = Phase::Restore;
                (Action::Field, 1)
            }
            Phase::Restore => {
                // Restore SP even on destroyed records. HP and RNG are unchanged.
                self.spent = [[false; 12]; 2];
                self.phase = Phase::Select;
                (Action::Restore, 0)
            }
            Phase::Select => {
                self.turn = self.turn.reselect().map_err(Stop::Transition)?;
                self.phase = if self.turn.number() > self.verified_turns {
                    Phase::End
                } else {
                    Phase::Programs
                };
                (Action::Selection, 8)
            }
            Phase::Decided(decision) => return Err(Stop::Decided(decision)),
            Phase::InputWindow
            | Phase::OpponentQueued { .. }
            | Phase::ManualReady(_)
            | Phase::Insert(_)
            | Phase::End => {
                return Err(Stop::SelectionLimit);
            }
        };
        self.last_damage = match action {
            Action::Program(..)
            | Action::SlotAttack { .. }
            | Action::Navi { .. }
            | Action::Defense { .. }
            | Action::Field => self.turn.last_navi_damage(),
            Action::SlotIn { .. } | Action::Restore | Action::Selection | Action::Decision(_) => {
                [0; 2]
            }
        };
        Ok(Event {
            action,
            draws,
            before,
            after: self.state(),
        })
    }

    fn navi(&mut self, side: Side) -> Result<(Action, u8), Stop> {
        let (next, hit, draws) = self.turn.predict_navi(side).map_err(Stop::Transition)?;
        self.turn = next;
        self.spent[side as usize][0] = true;
        self.phase = if side == Side::Right {
            Phase::Charge
        } else {
            Phase::Field
        };
        let outcome = if hit {
            NaviOutcome::Hit
        } else {
            NaviOutcome::Miss
        };
        Ok((Action::Navi { side, outcome }, draws))
    }
}
