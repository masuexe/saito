//! Round 14, from the initial selection through the KO frame. Keep the
//! measured L-slot input separate from normal deck trials and R13 playback.
use super::*;
use exegp_compat::L;

#[derive(Clone, Copy, Debug)]
pub(super) struct Mirror {
    pub(super) gauges: [u8; 2],
    input: SlotInput,
}

#[derive(Clone, Copy, Debug)]
enum SlotInput {
    Unknown,
    MeasuredL,
}

impl Battle {
    /// Editor and headless previews can follow neutral 200/200 attacks until
    /// an unresolved opponent Slot-In decision. Other decks keep the standard limits.
    pub fn preview(
        catalog: &Catalog,
        decks: [Deck; 2],
        seed: u16,
        stage: u8,
    ) -> Result<Self, Error> {
        if stage == 0
            && let Some(turn) = Turn::neutral_preview(catalog, decks, seed)?
        {
            return Ok(Self::with_mirror(turn, decks, SlotInput::Unknown));
        }
        Self::new(catalog, decks, seed, stage)
    }

    /// The mirror sample installs two identical Navis with different decks.
    /// Only the three captured pre-selection words are accepted.
    pub fn mirror(catalog: &Catalog, seed: u16) -> Result<Self, Error> {
        let (turn, decks) = Turn::mirror_opening(catalog, seed)?;
        Ok(Self::with_mirror(turn, decks, SlotInput::MeasuredL))
    }

    fn with_mirror(turn: Turn, decks: [Deck; 2], input: SlotInput) -> Self {
        Self {
            decks,
            turn,
            phase: Phase::Programs,
            verified_turns: 0,
            spent: [[false; 12]; 2],
            mirror: Some(Mirror {
                gauges: [0; 2],
                input,
            }),
        }
    }

    fn mirror_action(&mut self, mirror: &mut Mirror) -> Result<(Action, u8), Stop> {
        if let Status::KnockedOut(side) = self.turn.status() {
            return Err(Stop::KnockedOut(side));
        }
        match self.phase {
            Phase::Select => {
                self.turn = self.turn.reselect().map_err(Stop::Transition)?;
                self.phase = Phase::Programs;
                return Ok((Action::Selection, 8));
            }
            Phase::Insert => {
                let (next, impact, draws) = self.turn.mirror_insert().map_err(Stop::Transition)?;
                self.turn = next;
                self.spent[1][L] = true;
                self.phase = Phase::Programs;
                return Ok((
                    Action::SlotAttack {
                        chip: self.decks[1].slots()[L],
                        impact,
                    },
                    draws,
                ));
            }
            Phase::Programs => {
                // R15 also observes checks immediately after reselection.
                if let Some((next, insert)) = self
                    .turn
                    .mirror_entry(mirror.gauges[1])
                    .map_err(Stop::Transition)?
                {
                    // A short entry after both Navis (6A51) settles without
                    // selecting a socket. Mid-turn short entries are unresolved.
                    if matches!(mirror.input, SlotInput::Unknown)
                        && (insert || !self.spent.iter().all(|side| side[0]))
                    {
                        return Err(Stop::SlotIn);
                    }
                    if insert && self.spent[1][L] {
                        return Err(Stop::Transition(TurnError::Unexpected(self.turn.status())));
                    }
                    self.turn = next;
                    mirror.gauges[1] = 0;
                    self.phase = if insert {
                        Phase::Insert
                    } else {
                        Phase::Restore
                    };
                    return Ok((Action::SlotIn { insert }, 2));
                }
                if self.turn.status() != Status::Complete {
                    let event = self.program()?;
                    return Ok((Action::Program(event.action, event.impact), event.draws));
                }
                let spent = self.spent.map(|slots| slots[0]);
                if spent != [true; 2] {
                    let (next, side, draws) =
                        self.turn.mirror_navi(spent).map_err(Stop::Transition)?;
                    self.turn = next;
                    self.spent[side as usize][0] = true;
                    return Ok((Action::Navi { side, hit: true }, draws));
                }
            }
            Phase::Restore => {}
            _ => return Err(Stop::SelectionLimit),
        }
        // Neutral settlement and SP restoration share a frame. The
        // inserted L socket is outside the restored selection.
        self.turn = self.turn.settle_field().map_err(Stop::Transition)?;
        for (slots, path) in self.spent.iter_mut().zip(self.turn.paths()) {
            slots[0] = false;
            for slot in path {
                slots[slot] = false;
            }
        }
        self.phase = Phase::Select;
        Ok((Action::Restore, 1))
    }

    pub(super) fn advance_mirror(&mut self, mut mirror: Mirror) -> Result<Event, Stop> {
        let before = self.state();
        let (action, draws) = self.mirror_action(&mut mirror)?;
        if matches!(
            action,
            Action::Program(..) | Action::Navi { .. } | Action::SlotAttack { .. }
        ) {
            for gauge in &mut mirror.gauges {
                *gauge = (*gauge + 5).min(99);
            }
        }
        self.mirror = Some(mirror);
        Ok(Event {
            action,
            draws,
            before,
            after: self.state(),
        })
    }
}
