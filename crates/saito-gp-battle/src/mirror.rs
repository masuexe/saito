//! Neutral mirrors share the R15 opponent Slot-In rules.
use super::*;

impl Battle {
    /// Editor and headless previews can follow supported decks across all
    /// seven fields (0–6). Other decks keep the standard program-trial limits.
    pub fn preview(
        catalog: &Catalog,
        decks: [Deck; 2],
        seed: u16,
        stage: u8,
    ) -> Result<Self, Error> {
        if let Some(turn) = Turn::stage_preview(catalog, decks, seed, stage)? {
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

    pub fn can_press(&self, slot: Socket) -> bool {
        self.phase == Phase::InputWindow
            && self.gauges.is_some_and(|g| g[0] >= 5)
            && !self.turn.hp().contains(&0)
            && self.turn.socket_available(Side::Left, slot)
    }

    /// Register one key during the preceding action and resolve the entry at
    /// the next event boundary. The automatic check follows on advance().
    pub fn press(&mut self, slot: Socket) -> Result<Event, TurnError> {
        if !self.can_press(slot) {
            return Err(TurnError::Unexpected(self.turn.status()));
        }
        let before = self.state();
        let gauges = self.gauges.as_mut().unwrap();
        let entry = self.turn.player_entry(gauges[0], slot)?;
        self.turn = entry.next;
        gauges[0] = 0;
        self.phase = if entry.outcome == SlotOutcome::Insert {
            Phase::PlayerReady(slot)
        } else {
            Phase::Programs
        };
        Ok(Event {
            before,
            after: self.state(),
            draws: 1,
            action: Action::SlotIn {
                side: Side::Left,
                slot,
                outcome: entry.outcome,
            },
        })
    }

    fn insert(&mut self, mut pending: [Option<Socket>; 2]) -> Result<(Action, u8), Stop> {
        let (next, side, impact, draws) =
            self.turn.mirror_insert(pending).map_err(Stop::Transition)?;
        let i = side as usize;
        let slot = pending[i].take().expect("acting socket");
        self.turn = next;
        self.spent[i][slot as usize] = true;
        self.phase = if pending == [None; 2] {
            Phase::Programs
        } else {
            Phase::Insert(pending)
        };
        Ok((
            Action::SlotAttack {
                side,
                slot,
                chip: self.decks[i].slots()[slot as usize],
                impact,
            },
            draws,
        ))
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
            Phase::Insert(pending) => return self.insert(pending),
            Phase::Programs | Phase::InputWindow | Phase::PlayerReady(_) => {
                let player = match self.phase {
                    Phase::PlayerReady(slot) => Some(slot),
                    _ => None,
                };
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
                    let opponent = (entry.outcome == SlotOutcome::Insert).then_some(entry.slot);
                    self.phase = if player.is_none() && opponent.is_none() {
                        Phase::Programs
                    } else {
                        Phase::Insert([player, opponent])
                    };
                    return Ok((
                        Action::SlotIn {
                            side: Side::Right,
                            slot: entry.slot,
                            outcome: entry.outcome,
                        },
                        2,
                    ));
                }
                if player.is_some() {
                    return self.insert([player, None]);
                }
                if self.turn.status() != Status::Complete {
                    let event = self.program()?;
                    return Ok((Action::Program(event.action, event.impact), event.draws));
                }
                let spent = self.spent.map(|slots| slots[0]);
                if spent != [true; 2] {
                    let (next, side, impact, draws) =
                        self.turn.mirror_navi(spent).map_err(Stop::Transition)?;
                    self.turn = next;
                    self.spent[side as usize][0] = true;
                    let outcome = match impact {
                        Impact::Miss => NaviOutcome::Miss,
                        Impact::Absorbed => NaviOutcome::Absorbed,
                        _ => NaviOutcome::Hit,
                    };
                    return Ok((Action::Navi { side, outcome }, draws));
                }
            }
            Phase::Decided(decision) => return Err(Stop::Decided(decision)),
            Phase::Restore => {}
            _ => return Err(Stop::SelectionLimit),
        }
        // Unused shields and active end-of-turn fields (Poison, Lava with a
        // non-Fire Navi, Grass with a Wood Navi) settle on a separate field
        // draw, even on turn ten. The later restore or verdict is separate.
        if self.phase != Phase::Restore && self.turn.has_separate_field_phase() {
            self.turn = self.turn.settle_field().map_err(Stop::Transition)?;
            self.phase = Phase::Restore;
            return Ok((Action::Field, 1));
        }
        // A separate shield expiry has already spent the field draw.
        let (mut next, mut draws) = if self.phase == Phase::Restore {
            (self.turn.clone(), 0)
        } else {
            (self.turn.settle_field().map_err(Stop::Transition)?, 1)
        };
        // Registered sockets lose HP during RestoreTurnRecords, after any
        // separate barrier/field expiry and before the turn-ten verdict.
        next.clear_registered_sockets().map_err(Stop::Transition)?;
        let action = if next.number() == 10 {
            let decision = next.mirror_decision().map_err(Stop::Transition)?;
            draws += u8::from(decision.reason == DecisionReason::Lottery);
            self.phase = Phase::Decided(decision);
            Action::Decision(decision)
        } else {
            self.phase = Phase::Select;
            Action::Restore
        };
        self.turn = next;
        // The inserted socket is outside the restored selection.
        for (slots, path) in self.spent.iter_mut().zip(self.turn.paths()) {
            slots[0] = false;
            for slot in path {
                slots[slot] = false;
            }
        }
        Ok((action, draws))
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
        // Manual Slot-In can register after a program, Navi, reselection,
        // completed inserted attack, or opponent short entry, without
        // interrupting a pending socket pair.
        if self.phase == Phase::Programs
            && matches!(
                action,
                Action::Program(..)
                    | Action::Navi { .. }
                    | Action::Selection
                    | Action::SlotAttack { .. }
                    | Action::SlotIn {
                        side: Side::Right,
                        outcome: SlotOutcome::Short,
                        ..
                    }
            )
        {
            self.phase = Phase::InputWindow;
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
