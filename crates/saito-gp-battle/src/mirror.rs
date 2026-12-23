//! Neutral mirrors share the R15 opponent Slot-In rules.
use super::*;

impl Battle {
    /// Editor and headless previews can follow neutral 200/200 attacks
    /// across turns. Other decks keep the standard limits.
    pub fn preview(
        catalog: &Catalog,
        decks: [Deck; 2],
        seed: u16,
        stage: u8,
    ) -> Result<Self, Error> {
        if stage == 0
            && let Some(turn) = Turn::neutral_preview(catalog, decks, seed)?
        {
            return Ok(Self::with_mirror(turn, decks));
        }
        Self::new(catalog, decks, seed, stage)
    }

    /// The mirror sample installs two identical Navis with different decks.
    /// Only the three captured pre-selection words are accepted.
    pub fn mirror(catalog: &Catalog, seed: u16) -> Result<Self, Error> {
        let (turn, decks) = Turn::mirror_opening(catalog, seed)?;
        Ok(Self::with_mirror(turn, decks))
    }

    fn with_mirror(turn: Turn, decks: [Deck; 2]) -> Self {
        Self {
            decks,
            turn,
            phase: Phase::Programs,
            verified_turns: 0,
            spent: [[false; 12]; 2],
            gauges: Some([0; 2]),
        }
    }

    fn mirror_action(&mut self, gauges: &mut [u8; 2]) -> Result<(Action, u8), Stop> {
        if let Status::KnockedOut(side) = self.turn.status() {
            return Err(Stop::KnockedOut(side));
        }
        match self.phase {
            Phase::Select => {
                self.turn = self.turn.reselect().map_err(Stop::Transition)?;
                self.phase = Phase::Programs;
                return Ok((Action::Selection, 8));
            }
            Phase::Insert(slot) => {
                let (next, impact, draws) =
                    self.turn.mirror_insert(slot).map_err(Stop::Transition)?;
                self.turn = next;
                self.spent[1][slot as usize] = true;
                self.phase = Phase::Programs;
                return Ok((
                    Action::SlotAttack {
                        slot,
                        chip: self.decks[1].slots()[slot as usize],
                        impact,
                    },
                    draws,
                ));
            }
            Phase::Programs => {
                // Check after selection and after each action, including the last
                // Navi. A short or unavailable entry leaves the queue intact.
                let entry = self
                    .turn
                    .mirror_entry(gauges[1], &self.spent[1])
                    .map_err(|error| match error {
                        TurnError::Battle(Error::UnsupportedChip(chip)) => Stop::SlotIn { chip },
                        other => Stop::Transition(other),
                    })?;
                if let Some(entry) = entry {
                    self.turn = entry.next;
                    gauges[1] = 0;
                    if entry.outcome == SlotOutcome::Insert {
                        self.phase = Phase::Insert(entry.slot);
                    }
                    return Ok((
                        Action::SlotIn {
                            slot: entry.slot,
                            outcome: entry.outcome,
                        },
                        2,
                    ));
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
            _ => return Err(Stop::SelectionLimit),
        }
        // Neutral settlement and SP restoration share a frame. The
        // inserted socket is outside the restored selection.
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

    pub(super) fn advance_mirror(&mut self, mut gauges: [u8; 2]) -> Result<Event, Stop> {
        let before = self.state();
        let (action, draws) = self.mirror_action(&mut gauges)?;
        if matches!(
            action,
            Action::Program(..) | Action::Navi { .. } | Action::SlotAttack { .. }
        ) {
            for gauge in &mut gauges {
                if *gauge < 100 {
                    *gauge += 5;
                }
            }
        }
        self.gauges = Some(gauges);
        Ok(Event {
            action,
            draws,
            before,
            after: self.state(),
        })
    }
}
