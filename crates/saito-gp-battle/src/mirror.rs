//! Continuous A89J previews (`Battle::preview` and `Battle::preview_pvp`).
use super::*;

impl Battle {
    /// Editor and headless previews follow all 190 chips and all 49 Navis across
    /// all seven fields (0–6) with A89J AI opponent Slot-In.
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

    /// Dual-player PvP preview across all seven fields (0–6): AI opponent Slot-In
    /// is disabled (`stage[6] & 0x10`) and both sides can manually press R/L.
    pub fn preview_pvp(
        catalog: &Catalog,
        decks: [Deck; 2],
        seed: u16,
        stage: u8,
    ) -> Result<Self, Error> {
        if let Some(turn) = Turn::stage_preview_pvp(catalog, decks, seed, stage)? {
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
            last_damage: [0; 2],
        }
    }

    pub fn is_pvp(&self) -> bool {
        self.gauges.is_some() && !self.turn.ai_slotin_enabled()
    }

    /// Whether `side`'s Slot-In socket is populated, living, and unregistered.
    pub fn socket_available(&self, side: Side, slot: Socket) -> bool {
        self.turn.socket_available(side, slot)
    }

    /// Called at the route display boundary, before the first program runs.
    pub fn redraw_path(&mut self, side: Side) -> bool {
        if side == Side::Right && !self.is_pvp() {
            return false;
        }
        let Some(gauges) = &mut self.gauges else { return false };
        if gauges[side as usize] < 50 || !self.turn.redraw_path(side) {
            return false;
        }
        gauges[side as usize] = 0;
        true
    }

    pub fn can_press(&self, slot: Socket) -> bool {
        self.can_press_side(Side::Left, slot)
    }

    pub fn can_press_side(&self, side: Side, slot: Socket) -> bool {
        let i = side as usize;
        let in_window = match self.phase {
            Phase::InputWindow => true,
            // In PvP mode, the second player may also press in the same boundary window
            // before the pair executes.
            Phase::ManualReady(pending) if !self.turn.ai_slotin_enabled() => pending[i].is_none(),
            _ => false,
        };
        in_window
            && (side == Side::Left || !self.turn.ai_slotin_enabled())
            && self.gauges.is_some_and(|g| g[i] >= 5)
            && !self.turn.hp().contains(&0)
            && self.turn.socket_available(side, slot)
    }

    /// Register one key for `Side::Left` during the preceding action and resolve
    /// the entry at the next event boundary.
    pub fn press(&mut self, slot: Socket) -> Result<Event, TurnError> {
        self.press_side(Side::Left, slot)
    }

    /// Register one manual Slot-In key for `side` (`Side::Right` allowed in PvP mode).
    pub fn press_side(&mut self, side: Side, slot: Socket) -> Result<Event, TurnError> {
        if !self.can_press_side(side, slot) {
            return Err(TurnError::Unexpected(self.turn.status()));
        }
        let before = self.state();
        let i = side as usize;
        let gauges = self.gauges.as_mut().unwrap();
        let entry = self.turn.player_entry_side(side, gauges[i], slot)?;
        self.turn = entry.next;
        self.last_damage = [0; 2];
        gauges[i] = 0;
        let mut pending = match self.phase {
            Phase::ManualReady(p) => p,
            _ => [None; 2],
        };
        if entry.outcome == SlotOutcome::Insert {
            pending[i] = Some(slot);
        }
        self.phase = if pending == [None; 2] {
            if self.turn.ai_slotin_enabled() {
                Phase::Programs
            } else {
                Phase::InputWindow
            }
        } else {
            Phase::ManualReady(pending)
        };
        Ok(Event {
            before,
            after: self.state(),
            draws: entry.draws,
            action: Action::SlotIn {
                side,
                slot,
                outcome: entry.outcome,
            },
        })
    }

    /// Register simultaneous manual Slot-In keys for both sides in PvP mode.
    /// Always resolves `Side::Left` before `Side::Right` (matching A89J `0x08028E1C`).
    pub fn press_both(&mut self, left: Socket, right: Socket) -> Result<[Event; 2], TurnError> {
        if !self.can_press_side(Side::Left, left) || !self.can_press_side(Side::Right, right) {
            return Err(TurnError::Unexpected(self.turn.status()));
        }
        let first = self.press_side(Side::Left, left)?;
        let second = self.press_side(Side::Right, right)?;
        Ok([first, second])
    }

    fn insert(
        &mut self,
        mut pending: [Option<Socket>; 2],
        gauges: &mut [u8; 2],
    ) -> Result<(Action, u8), Stop> {
        let (next, side, impact, draws) = self
            .turn
            .mirror_insert_with_gauges(pending, gauges)
            .map_err(Stop::Transition)?;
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
                let pre_gauge = gauges[1];
                let (next, draws, queued) = self
                    .turn
                    .reselect_with_ai(gauges)
                    .map_err(Stop::Transition)?;
                self.turn = next;
                self.phase = match queued {
                    Some(slot) => Phase::OpponentQueued {
                        slot,
                        gauge: pre_gauge,
                    },
                    None => Phase::Programs,
                };
                return Ok((Action::Selection, draws));
            }
            Phase::OpponentQueued { slot, gauge } => {
                let entry = self
                    .turn
                    .resolve_queued_opponent_entry(slot, gauge, &self.spent[1])
                    .map_err(Stop::Transition)?;
                self.turn = entry.next;
                self.phase = if entry.outcome == SlotOutcome::Insert {
                    Phase::Insert([None, Some(slot)])
                } else {
                    Phase::Programs
                };
                return Ok((
                    Action::SlotIn {
                        side: Side::Right,
                        slot,
                        outcome: entry.outcome,
                    },
                    entry.draws,
                ));
            }
            Phase::Insert(pending) => return self.insert(pending, gauges),
            Phase::Programs | Phase::InputWindow | Phase::ManualReady(_) => {
                let manual = match self.phase {
                    Phase::ManualReady(p) => p,
                    _ => [None; 2],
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
                    let pending = [manual[0], opponent];
                    self.phase = if pending == [None; 2] {
                        Phase::Programs
                    } else {
                        Phase::Insert(pending)
                    };
                    return Ok((
                        Action::SlotIn {
                            side: Side::Right,
                            slot: entry.slot,
                            outcome: entry.outcome,
                        },
                        entry.draws,
                    ));
                }
                if manual != [None; 2] {
                    return self.insert(manual, gauges);
                }
                if self.turn.status() != Status::Complete {
                    let (action, res) = self
                        .turn
                        .mirror_program(gauges)
                        .map_err(|reason| match self.turn.status() {
                            Status::Ready(action) => Stop::Unverified { action, reason },
                            Status::KnockedOut(side) => Stop::KnockedOut(side),
                            Status::NeedsWord { pair } => Stop::MissingWord { pair },
                            _ => Stop::SelectionLimit,
                        })?;
                    self.turn = res.next;
                    self.spent[action.side as usize][action.slot] = true;
                    return Ok((Action::Program(action, res.impact), res.draws));
                }
                let spent = self.spent.map(|slots| slots[0]);
                if spent != [true; 2] {
                    // Pre-Navi Reactive AI Slot-In (`0x0802F0BC`).
                    let navi_tied = self
                        .turn
                        .navi_pair_is_tied(spent)
                        .map_err(Stop::Transition)?;
                    if let Some(entry) = self
                        .turn
                        .pre_navi_entry(gauges[1], &self.spent[1], navi_tied)
                        .map_err(Stop::Transition)?
                    {
                        self.turn = entry.next;
                        gauges[1] = 0;
                        self.phase = if entry.outcome == SlotOutcome::Insert {
                            Phase::Insert([None, Some(entry.slot)])
                        } else {
                            Phase::Programs
                        };
                        return Ok((
                            Action::SlotIn {
                                side: Side::Right,
                                slot: entry.slot,
                                outcome: entry.outcome,
                            },
                            entry.draws,
                        ));
                    }
                    let (next, side, impact, countered, draws) = self
                        .turn
                        .mirror_navi_with_gauges(spent, gauges)
                        .map_err(Stop::Transition)?;
                    self.turn = next;
                    self.spent[side as usize][0] = true;
                    let outcome = if countered {
                        NaviOutcome::Countered
                    } else {
                        match impact {
                            Impact::Paralyzed => NaviOutcome::Paralyzed,
                            Impact::Miss => NaviOutcome::Miss,
                            Impact::Absorbed | Impact::DefenseHit { .. } => NaviOutcome::Absorbed,
                            _ => NaviOutcome::Hit,
                        }
                    };
                    return Ok((Action::Navi { side, outcome }, draws));
                }
                // Slot-6 end-of-turn active defense triggers (`TimeBomb`, `Prism`, `Balloons`).
                if let Some((next, side, slot, chip, impact, draws)) =
                    self.turn.mirror_slot6(gauges).map_err(Stop::Transition)?
                {
                    self.turn = next;
                    return Ok((
                        Action::Defense {
                            side,
                            slot,
                            chip,
                            impact,
                        },
                        draws,
                    ));
                }
            }
            Phase::Decided(decision) => return Err(Stop::Decided(decision)),
            Phase::Restore => {}
            _ => return Err(Stop::SelectionLimit),
        }
        // Unused shields/defenses and active end-of-turn fields settle on a separate
        // field draw, even on turn ten. The later restore or verdict is separate.
        if self.phase != Phase::Restore && self.turn.has_separate_field_phase() {
            self.turn = self.turn.settle_field().map_err(Stop::Transition)?;
            self.phase = Phase::Restore;
            let draws = u8::from(self.turn.ai_slotin_enabled());
            return Ok((Action::Field, draws));
        }
        let (mut next, mut draws) = if self.phase == Phase::Restore {
            (self.turn.clone(), 0)
        } else {
            (
                self.turn.settle_field().map_err(Stop::Transition)?,
                u8::from(self.turn.ai_slotin_enabled()),
            )
        };
        next.restore_turn_records().map_err(Stop::Transition)?;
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
        // Manual Slot-In can register after a program, Navi, defense trigger,
        // reselection, completed inserted attack, or opponent short entry,
        // without interrupting a pending socket pair or queued turn-start AI Slot-In.
        if self.phase == Phase::Programs
            && matches!(
                action,
                Action::Program(..)
                    | Action::Navi { .. }
                    | Action::Defense { .. }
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
}
