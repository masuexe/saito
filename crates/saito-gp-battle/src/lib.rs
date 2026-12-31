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
    /// Full resolved Navi damage from the most recent action, before HP clamping.
    pub last_damage: [u16; 2],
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
    last_damage: [u16; 2],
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
            last_damage: [0; 2],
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
            last_damage: self.last_damage,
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
        self.last_damage = self.turn.last_navi_damage();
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
        self.last_damage = self.turn.last_navi_damage();
        Ok(FieldEvent {
            observed_after_navis: observed,
            after: self.state(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_catalog(chips: &[(usize, u16, u16, u16, u16, u8, u8)]) -> Catalog {
        let mut rom = vec![0; 0x800000];
        rom[0xac..0xb0].copy_from_slice(b"A89J");
        for id in 0..249 {
            let addr = 0x2a6248 + 4 * id;
            rom[addr..addr + 4].copy_from_slice(&0x08140000u32.to_le_bytes());
        }
        rom[0x140000..0x140004].copy_from_slice(&[11, 0, 1, 0x80]);
        for &(id, hp, sp, ap, effect, accuracy, defense) in chips {
            let base = 0x2a1ae0 + id * 16;
            for (i, value) in [hp, sp, ap, 10, effect].into_iter().enumerate() {
                let offset = base + 2 * i;
                rom[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
            }
            rom[base + 12] = accuracy;
            rom[base + 13] = defense;
        }
        Catalog::read(&rom).unwrap()
    }

    fn build_deck(catalog: &Catalog, entries: &[(usize, u8)]) -> Deck {
        entries.iter().fold(Deck::default(), |d, &(slot, id)| {
            d.replacing(catalog, slot, id).unwrap()
        })
    }

    fn fill_programs(navi: u8, chip: u8) -> Vec<(usize, u8)> {
        let mut entries = vec![(0, navi)];
        for slot in 1..10 {
            entries.push((slot, chip));
        }
        entries
    }

    fn advance_until<F>(battle: &mut Battle, mut pred: F) -> Event
    where
        F: FnMut(&Event) -> bool,
    {
        for _ in 0..32 {
            let ev = battle.advance().unwrap();
            if pred(&ev) {
                return ev;
            }
        }
        panic!("expected matching event");
    }

    #[test]
    fn overkill_program_and_multihit_preserve_hp_floor_and_full_damage() {
        let cat = test_catalog(&[
            (200, 500, 30, 50, 0x10, 100, 0),
            (239, 20, 50, 30, 0, 100, 0),
            (1, 60, 150, 250, 0, 100, 0),
            (52, 120, 160, 50, 0x0a, 100, 0),
        ]);

        // Single-hit program overkill: 250 vs 20 HP.
        let mut single = Battle::preview_pvp(
            &cat,
            [
                build_deck(&cat, &fill_programs(200, 1)),
                build_deck(&cat, &[(0, 239)]),
            ],
            0xe2ea,
            0,
        )
        .unwrap();
        let ev = single.advance().unwrap();
        assert!(matches!(ev.action, Action::Program(_, Impact::NaviOnly)));
        assert_eq!(ev.before.health.navis, [500, 20]);
        assert_eq!(ev.after.health.navis, [500, 0]);
        assert_eq!(ev.after.last_damage, [0, 250]);
        assert_eq!(single.state().last_damage, [0, 250]);

        // Multi-hit program overkill: 3 x 50 = 150 vs 20 HP.
        let mut multi = Battle::preview_pvp(
            &cat,
            [
                build_deck(&cat, &fill_programs(200, 52)),
                build_deck(&cat, &[(0, 239)]),
            ],
            0xe2ea,
            0,
        )
        .unwrap();
        let ev = multi.advance().unwrap();
        assert!(matches!(ev.action, Action::Program(_, Impact::Multi(3))));
        assert_eq!(ev.after.health.navis, [500, 0]);
        assert_eq!(ev.after.last_damage, [0, 150]);
    }

    #[test]
    fn overkill_navi_and_socket_attacks_report_full_damage() {
        let cat = test_catalog(&[
            (200, 500, 80, 250, 0x10, 100, 0),
            (239, 20, 30, 30, 0, 100, 0),
            (1, 60, 150, 250, 0, 100, 0),
            (130, 40, 100, 0, 0xd8, 100, 0), // FastGauge (+50)
        ]);

        // Direct Navi overkill: 250 vs 20 HP.
        let mut navi = Battle::preview_pvp(
            &cat,
            [build_deck(&cat, &[(0, 200)]), build_deck(&cat, &[(0, 239)])],
            0xe2ea,
            0,
        )
        .unwrap();
        let ev = navi.advance().unwrap();
        assert!(matches!(
            ev.action,
            Action::Navi {
                side: Side::Left,
                outcome: NaviOutcome::Hit
            }
        ));
        assert_eq!(ev.after.health.navis, [500, 0]);
        assert_eq!(ev.after.last_damage, [0, 250]);

        // Socket overkill: charge gauge with FastGauge, insert R (250 AP) against 20 HP.
        let mut left = fill_programs(200, 130);
        left.push((exegp_compat::R, 1));
        let mut socket = Battle::preview_pvp(
            &cat,
            [build_deck(&cat, &left), build_deck(&cat, &[(0, 239)])],
            0x0001,
            0,
        )
        .unwrap();
        // Advance FastGauge actions until gauge is 100 so Slot-In always succeeds.
        for _ in 0..2 {
            let ev = socket.advance().unwrap();
            assert_eq!(ev.after.last_damage, [0, 0]);
        }
        assert!(socket.state().gauges.unwrap()[0] >= 100);
        let slot_in = socket.press(Socket::R).unwrap();
        assert!(matches!(
            slot_in.action,
            Action::SlotIn {
                side: Side::Left,
                slot: Socket::R,
                outcome: SlotOutcome::Insert
            }
        ));
        assert_eq!(slot_in.after.last_damage, [0, 0]);
        let ev = socket.advance().unwrap();
        assert!(matches!(
            ev.action,
            Action::SlotAttack {
                side: Side::Left,
                slot: Socket::R,
                chip: 1,
                ..
            }
        ));
        assert_eq!(ev.after.health.navis, [500, 0]);
        assert_eq!(ev.after.last_damage, [0, 250]);
    }

    #[test]
    fn defenses_undershirt_break_counter_and_slot6_capture_post_defense_pre_cap_damage() {
        let cat = test_catalog(&[
            (200, 500, 30, 50, 0x10, 100, 0),
            (239, 20, 50, 30, 0, 100, 0),
            (240, 10, 50, 30, 0, 100, 0),
            (1, 60, 150, 250, 0, 100, 0),
            (85, 100, 150, 250, 0x805, 100, 0), // Break attack
            (128, 120, 200, 0, 0x270, 100, 0),  // RockCube (shattered by Break)
            (145, 120, 200, 0, 0x283, 100, 0),  // Barrier
            (129, 200, 200, 0, 0x282, 100, 0),  // StoneBody
            (126, 120, 200, 0, 0xd3, 100, 0),   // Undershirt
            (160, 300, 200, 250, 0x3a0, 100, 0), // Counter (survives 250 hit)
            (95, 120, 200, 250, 0x226, 100, 0), // TimeBomb (slot 6)
        ]);

        // Barrier absorbs: zero Navi damage.
        let mut barrier = Battle::preview_pvp(
            &cat,
            [
                build_deck(&cat, &fill_programs(200, 1)),
                build_deck(&cat, &fill_programs(239, 145)),
            ],
            0xe2ea,
            0,
        )
        .unwrap();
        let _set = barrier.advance().unwrap();
        let blocked = barrier.advance().unwrap();
        assert!(matches!(blocked.action, Action::Program(_, Impact::Absorbed)));
        assert_eq!(blocked.after.health.navis, [500, 20]);
        assert_eq!(blocked.after.last_damage, [0, 0]);

        // Break shatters RockCube and deals full post-defense overkill damage.
        let mut brk = Battle::preview_pvp(
            &cat,
            [
                build_deck(&cat, &fill_programs(200, 85)),
                build_deck(&cat, &fill_programs(239, 128)),
            ],
            0xe2ea,
            0,
        )
        .unwrap();
        let _set = brk.advance().unwrap();
        let hit = brk.advance().unwrap();
        assert_eq!(hit.after.health.navis, [500, 0]);
        assert_eq!(hit.after.last_damage, [0, 250]);

        // StoneBody absorbs onto defense chip: zero Navi damage.
        let mut stone = Battle::preview_pvp(
            &cat,
            [
                build_deck(&cat, &fill_programs(200, 1)),
                build_deck(&cat, &fill_programs(239, 129)),
            ],
            0xe2ea,
            0,
        )
        .unwrap();
        let _set = stone.advance().unwrap();
        let hit = stone.advance().unwrap();
        assert!(matches!(
            hit.action,
            Action::Program(_, Impact::DefenseHit { .. })
        ));
        assert_eq!(hit.after.health.navis, [500, 20]);
        assert_eq!(hit.after.last_damage, [0, 0]);

        // Undershirt from 20 HP -> 10 HP still reports 250 resolved damage.
        let mut shirt20 = Battle::preview_pvp(
            &cat,
            [
                build_deck(&cat, &fill_programs(200, 1)),
                build_deck(&cat, &fill_programs(239, 126)),
            ],
            0xe2ea,
            0,
        )
        .unwrap();
        let _set = shirt20.advance().unwrap();
        let hit = shirt20.advance().unwrap();
        assert_eq!(hit.after.health.navis, [500, 10]);
        assert_eq!(hit.after.last_damage, [0, 250]);

        // Undershirt already at 10 HP -> stays 10 HP, still reports 250 resolved damage.
        let mut shirt10 = Battle::preview_pvp(
            &cat,
            [
                build_deck(&cat, &fill_programs(200, 1)),
                build_deck(&cat, &fill_programs(240, 126)),
            ],
            0xe2ea,
            0,
        )
        .unwrap();
        let _set = shirt10.advance().unwrap();
        let hit = shirt10.advance().unwrap();
        assert_eq!(hit.after.health.navis, [500, 10]);
        assert_eq!(hit.after.last_damage, [0, 250]);

        // Counter lethal overkill: attacker (20 HP) takes 250 counter damage.
        let mut counter = Battle::preview_pvp(
            &cat,
            [
                build_deck(&cat, &fill_programs(239, 1)),
                build_deck(&cat, &fill_programs(200, 160)),
            ],
            0xe2ea,
            0,
        )
        .unwrap();
        let _set = counter.advance().unwrap();
        let hit = counter.advance().unwrap();
        assert!(matches!(hit.action, Action::Program(_, Impact::Countered)));
        assert_eq!(hit.after.health.navis, [0, 500]);
        assert_eq!(hit.after.last_damage, [250, 0]);

        // Slot-6 TimeBomb overkill: defender (20 HP) takes 250 damage.
        let cat_bomb = test_catalog(&[
            (200, 500, 30, 0, 0x10, 100, 0),
            (239, 20, 50, 0, 0, 100, 0),
            (95, 120, 200, 250, 0x226, 100, 0),
        ]);
        let mut bomb = Battle::preview_pvp(
            &cat_bomb,
            [
                build_deck(&cat_bomb, &fill_programs(200, 95)),
                build_deck(&cat_bomb, &[(0, 239)]),
            ],
            0xe2ea,
            0,
        )
        .unwrap();
        let hit = advance_until(&mut bomb, |ev| matches!(ev.action, Action::Defense { .. }));
        assert_eq!(hit.after.health.navis, [500, 0]);
        assert_eq!(hit.after.last_damage, [0, 250]);

        // Non-damaging Restore/Selection clear last_damage.
        let cat_survive = test_catalog(&[
            (200, 500, 30, 50, 0x10, 100, 0),
            (239, 500, 50, 30, 0, 100, 0),
            (1, 60, 150, 100, 0, 100, 0),
        ]);
        let mut clear_check = Battle::preview_pvp(
            &cat_survive,
            [
                build_deck(&cat_survive, &[(0, 200), (3, 1)]),
                build_deck(&cat_survive, &[(0, 239)]),
            ],
            0xe2ea,
            0,
        )
        .unwrap();
        let ev = advance_until(&mut clear_check, |e| matches!(e.action, Action::Restore));
        assert_eq!(ev.after.last_damage, [0, 0]);
        let ev = clear_check.advance().unwrap();
        assert_eq!(ev.action, Action::Selection);
        assert_eq!(ev.after.last_damage, [0, 0]);
    }
}
