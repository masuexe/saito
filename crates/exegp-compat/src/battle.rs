//! HP settlement for already selected, successful A89J actions.
//!
//! The caller supplies the actor, source and frame. Neither deck wiring nor
//! SP determines an action here. See rockmanexe-reverse docs/exegp/notes/
//! {ap-quantize,ap-quantize-predict,navi-ap,heal-raw,heal-ceiling}.md.

pub mod effects;
pub mod initiative;
pub mod sample;
pub mod selection;
pub mod turn;

use crate::{Catalog, Deck, L};

impl Deck {
    /// Chip IDs of the player's setup records 0..=10 in table order.
    /// Exclude the Navi and preserve empty slots, duplicates, R and L.
    /// These indices say nothing about action order.
    pub fn battle_record_ids(&self) -> [u8; L] {
        let [_, records @ ..] = *self.slots();
        records
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source {
    /// Physical deck position. Zero is the Navi, 10 and 11 are R and L.
    Slot(usize),
    /// A catalog chip ID with no confirmed slot, e.g. the opponent's recovery.
    Chip(u8),
    /// Recorded table index plus its decoded catalog ID. The index is provenance,
    /// not a physical slot on the actor's deck.
    Record { index: u8, chip_id: u8 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Deck(Side, crate::Error),
    MissingDeck(Side),
    InvalidSlot(usize),
    EmptySlot(usize),
    UnsupportedChip(u8),
    UnsupportedStage(u8),
    UnverifiedSeed(u16),
    UnverifiedAp { chip_id: u8, ap: u16 },
    InvalidHp(Side),
    OutOfOrder,
    TurnOverflow,
    InvalidChipHp(usize),
    KnockedOut(Side),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event {
    pub frame: u32,
    pub actor: Side,
    pub source: Source,
    pub chip_id: u8,
    pub target: Side,
    /// HP pairs are always in [left, right] order.
    pub before: [u16; 2],
    pub after: [u16; 2],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Effect {
    Damage(u32),
    Recover(u16),
}

// Ordinary program targets verified in notes/{neutral-programs,elemental-programs}.md.
// A shared effect word alone is insufficient evidence for other IDs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Program {
    Navi,
    Multi(u8),
    Rear,
    All,
    Random,
    Recover,
}

impl crate::Chip {
    fn program(&self) -> Option<Program> {
        match (self.id, self.ap, self.accuracy, self.effect_word) {
            (1, 60, 85, 0x0000)
            | (2, 80, 81, 0x0000)
            | (3, 120, 73, 0x0000)
            | (40, 50, 82, 0x0040)
            | (41, 70, 84, 0x0040)
            | (42, 130, 87, 0x0040)
            | (48, 80, 95, 0x0041) => Some(Program::Navi),
            (4, 30, 112, 0x0010)
            | (5, 50, 115, 0x0010)
            | (6, 60, 120, 0x0010)
            | (7, 70, 130, 0x0010)
            | (8, 20, 112, 0x2010)
            | (9, 30, 115, 0x2010)
            | (10, 40, 120, 0x2010)
            | (11, 50, 130, 0x2010)
            | (12, 20, 112, 0x1010)
            | (13, 30, 115, 0x1010)
            | (14, 40, 120, 0x1010)
            | (15, 50, 130, 0x1010)
            | (55, 40, 110, 0x0011)
            | (56, 50, 110, 0x0011)
            | (57, 60, 110, 0x0011)
            | (66, 40, 85, 0x4010)
            | (67, 50, 85, 0x4010)
            | (68, 60, 85, 0x4010) => Some(Program::Rear),
            (16, 10, 89, 0x0020)
            | (17, 20, 88, 0x0020)
            | (18, 30, 87, 0x0020)
            | (19, 40, 86, 0x0020)
            | (20, 20, 91, 0x3020)
            | (21, 30, 92, 0x3020)
            | (22, 40, 93, 0x3020)
            | (43, 30, 75, 0x0020)
            | (44, 40, 74, 0x0020)
            | (45, 50, 73, 0x0020)
            | (98, 10, 82, 0x2020)
            | (99, 20, 83, 0x2020)
            | (100, 30, 86, 0x2020) => Some(Program::All),
            (23, 70, 65, 0x0031)
            | (24, 80, 72, 0x0031)
            | (25, 90, 72, 0x0031)
            | (26, 80, 79, 0x1030)
            | (27, 80, 79, 0x2030)
            | (28, 80, 78, 0x4030)
            | (29, 90, 69, 0x1030)
            | (30, 90, 69, 0x2030)
            | (31, 90, 68, 0x4030)
            | (32, 70, 75, 0x0030) => Some(Program::Random),
            (51, 20, 89, 0x0009) => Some(Program::Multi(2)),
            (52, 20, 89, 0x000a)
            | (54, 30, 89, 0x000a)
            | (75, 30, 78, 0x000a)
            | (76, 40, 78, 0x000a)
            | (77, 50, 78, 0x000a) => Some(Program::Multi(3)),
            (53, 20, 89, 0x000b) => Some(Program::Multi(4)),
            (117, 10, 100, 0x00d0)
            | (118, 30, 100, 0x00d0)
            | (119, 50, 100, 0x00d0)
            | (120, 80, 100, 0x00d0)
            | (121, 120, 100, 0x00d0)
            | (122, 150, 100, 0x00d0)
            | (123, 200, 100, 0x00d0)
            | (124, 300, 100, 0x00d0) => Some(Program::Recover),
            _ => None,
        }
    }

    /// Whether the HP effect is known for a caller-confirmed hit.
    pub fn has_verified_effect(&self) -> bool {
        effect(self).is_ok()
    }
}

/// A89J element IDs that grant bonus damage. An elemental attack can
/// have initiative over neutral without receiving this bonus.
pub fn hits_weakness(attack: u8, defender: u8) -> bool {
    matches!((attack, defender), (1, 3) | (2, 1) | (3, 4) | (4, 2))
}

fn scaled_damage(amount: u32, scale: u32) -> u32 {
    if scale == 10 {
        amount
    } else {
        (amount / 10 * scale).div_ceil(10) * 10
    }
}

fn effect(chip: &crate::Chip) -> Result<Effect, Error> {
    let (id, ap) = (chip.id, chip.ap);
    if let Some(program) = chip.program() {
        return Ok(match program {
            Program::Recover => Effect::Recover(ap),
            Program::Multi(hits) => Effect::Damage(u32::from(ap) * u32::from(hits)),
            _ => Effect::Damage(u32::from(ap)),
        });
    }
    // Additional AP values verified separately for caller-confirmed hits.
    // Quantize before multiplying. All three hits of 52 settle together.
    let tens = u32::from(ap / 10);
    match id {
        4 | 68 => Ok(Effect::Damage(10 * tens)),
        // Round five isolated record AP changes. Limit these to tested values.
        5 if matches!(ap, 39 | 44 | 50 | 67) => Ok(Effect::Damage(10 * tens)),
        16 if matches!(ap, 10 | 19 | 37 | 42 | 58) => Ok(Effect::Damage(10 * tens)),
        52 => Ok(Effect::Damage(30 * tens)),
        119 => Ok(Effect::Recover(ap)),
        // The slot 2/4 swap in round4-blind.md verifies both amounts.
        // Rounding for other AP values on these chips is still unknown.
        6 if ap == 60 => Ok(Effect::Damage(u32::from(ap))),
        // Round 9 confirms the same stage-zero hit for chip 30.
        30 | 31 if ap == 90 => Ok(Effect::Damage(u32::from(ap))),
        // Keep Navi damage within the measured AP values (navi-ap and turn1-actions).
        200 if matches!(ap, 0 | 50 | 100) => Ok(Effect::Damage(u32::from(ap))),
        239 if matches!(ap, 0 | 28 | 30 | 44 | 57) => Ok(Effect::Damage(10 * tens)),
        5 | 6 | 16 | 30 | 31 | 200 | 239 => Err(Error::UnverifiedAp { chip_id: id, ap }),
        _ => Err(Error::UnsupportedChip(id)),
    }
}

/// Mutable state of a physical socket. Usage never implies automatic consumption.
#[derive(Default, Clone, Copy, Debug, Eq, PartialEq)]
pub struct SlotState {
    pub id: u8,
    pub hp: u16,
    pub uses: u32,
    pub last_turn: Option<u32>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Input {
    Action(Side, Source),
    Observe([u16; 2]),
    ObserveChip(Side, usize, u16),
    NextTurn,
}

/// A replayable transition. Turns start at one and are advanced by explicit input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Step {
    pub frame: u32,
    pub turn: u32,
    pub input: Input,
    pub before: [u16; 2],
    pub after: [u16; 2],
}

/// Cloning captures the entire encounter, including its clock, turn and slots.
/// Only the read-only cartridge catalog is shared between snapshots.
#[derive(Clone, Debug)]
pub struct Battle {
    catalog: Catalog,
    slots: [Option<[SlotState; 12]>; 2],
    maximum: [u16; 2],
    hp: [u16; 2],
    last_frame: u32,
    turn: u32,
}

impl Battle {
    /// HP ceilings come from the encounter, independently of the Navi record.
    pub fn new(
        catalog: &Catalog,
        decks: [Option<Deck>; 2],
        maximum: [u16; 2],
    ) -> Result<Self, Error> {
        for side in [Side::Left, Side::Right] {
            if maximum[side as usize] == 0 {
                return Err(Error::InvalidHp(side));
            }
            if let Some(deck) = decks[side as usize] {
                deck.validate(catalog)
                    .map_err(|err| Error::Deck(side, err))?;
            }
        }
        let slots = std::array::from_fn(|side| {
            decks[side].map(|deck| {
                let mut slots = deck.slots().map(|id| SlotState {
                    id,
                    hp: catalog.get(id).map_or(0, |chip| chip.hp),
                    ..SlotState::default()
                });
                slots[0].hp = maximum[side];
                slots
            })
        });
        Ok(Self {
            catalog: catalog.clone(),
            slots,
            turn: 1,
            maximum,
            hp: maximum,
            last_frame: 0,
        })
    }

    pub fn hp(&self) -> [u16; 2] {
        self.hp
    }

    pub fn turn(&self) -> u32 {
        self.turn
    }

    pub fn frame(&self) -> u32 {
        self.last_frame
    }

    pub fn slots(&self, side: Side) -> Option<&[SlotState; 12]> {
        self.slots[side as usize].as_ref()
    }

    fn slot(&self, side: Side, index: usize) -> Result<&SlotState, Error> {
        let slot = self
            .slots(side)
            .ok_or(Error::MissingDeck(side))?
            .get(index)
            .ok_or(Error::InvalidSlot(index))?;
        if slot.id == 0 {
            return Err(Error::EmptySlot(index));
        }
        Ok(slot)
    }

    fn check_frame(&self, frame: u32) -> Result<(), Error> {
        if frame < self.last_frame {
            return Err(Error::OutOfOrder);
        }
        for side in [Side::Left, Side::Right] {
            if self.hp[side as usize] == 0 {
                return Err(Error::KnockedOut(side));
            }
        }
        Ok(())
    }

    fn set_hp(&mut self, side: Side, hp: u16) {
        self.hp[side as usize] = hp;
        if let Some(slots) = &mut self.slots[side as usize] {
            slots[0].hp = hp;
        }
    }

    pub(super) fn set_chip_hp(&mut self, side: Side, index: usize, hp: u16) {
        if let Some(slots) = &mut self.slots[side as usize]
            && let Some(slot) = slots.get_mut(index)
            && index != 0
            && slot.id != 0
        {
            slot.hp = hp;
        }
    }

    /// Apply one external input in caller order. An error leaves the state intact.
    pub fn apply(&mut self, frame: u32, input: Input) -> Result<Step, Error> {
        let before = self.hp;
        match input {
            Input::Action(actor, source) => {
                self.resolve(frame, actor, source)?;
            }
            Input::Observe(hp) => self.observe(frame, hp)?,
            Input::NextTurn => {
                self.check_frame(frame)?;
                self.turn = self.turn.checked_add(1).ok_or(Error::TurnOverflow)?;
            }
            Input::ObserveChip(side, index, hp) => {
                self.check_frame(frame)?;
                let slot = self.slot(side, index)?;
                if index == 0 || hp > self.catalog.get(slot.id).unwrap().hp {
                    return Err(Error::InvalidChipHp(index));
                }
                self.slots[side as usize].as_mut().unwrap()[index].hp = hp;
            }
        }
        self.last_frame = frame;
        Ok(Step {
            frame,
            turn: self.turn,
            input,
            before,
            after: self.hp,
        })
    }

    /// Synchronize with an external observation after an unmodelled action.
    /// This produces no simulated event and is never called by resolve().
    pub fn observe(&mut self, frame: u32, hp: [u16; 2]) -> Result<(), Error> {
        self.check_frame(frame)?;
        for side in [Side::Left, Side::Right] {
            if hp[side as usize] > self.maximum[side as usize] {
                return Err(Error::InvalidHp(side));
            }
        }
        self.set_hp(Side::Left, hp[0]);
        self.set_hp(Side::Right, hp[1]);
        self.last_frame = frame;
        Ok(())
    }

    /// Resolve one successful action in caller order, including same-frame ties.
    /// Failed requests leave the HP and clock unchanged.
    pub fn resolve(&mut self, frame: u32, actor: Side, source: Source) -> Result<Event, Error> {
        self.resolve_scaled(frame, actor, source, 10)
    }

    // R10 bonuses are additive tenths applied after AP quantization.
    fn resolve_scaled(
        &mut self,
        frame: u32,
        actor: Side,
        source: Source,
        scale: u32,
    ) -> Result<Event, Error> {
        self.check_frame(frame)?;
        let chip_id = match source {
            Source::Slot(index) => self.slot(actor, index)?.id,
            Source::Chip(id) | Source::Record { chip_id: id, .. } => id,
        };
        let chip = self
            .catalog
            .get(chip_id)
            .ok_or(Error::UnsupportedChip(chip_id))?;
        let before = self.hp;
        let target = match effect(chip)? {
            Effect::Damage(amount) => {
                let amount = scaled_damage(amount, scale);
                let target = actor.other();
                self.set_hp(
                    target,
                    u32::from(self.hp[target as usize]).saturating_sub(amount) as u16,
                );
                target
            }
            Effect::Recover(amount) => {
                let index = actor as usize;
                self.set_hp(
                    actor,
                    self.hp[index]
                        .saturating_add(amount)
                        .min(self.maximum[index]),
                );
                actor
            }
        };
        if let Source::Slot(index) = source {
            let slot = &mut self.slots[actor as usize].as_mut().unwrap()[index];
            slot.uses = slot.uses.saturating_add(1);
            slot.last_turn = Some(self.turn);
        }
        self.last_frame = frame;
        Ok(Event {
            frame,
            actor,
            source,
            chip_id,
            target,
            before,
            after: self.hp,
        })
    }
}
