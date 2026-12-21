//! HP settlement for already selected, successful A89J actions.
//!
//! The caller supplies the actor, source and frame. Neither deck wiring nor
//! SP determines an action here. See rockmanexe-reverse docs/exegp/notes/
//! {ap-quantize,ap-quantize-predict,navi-ap,heal-raw,heal-ceiling}.md.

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
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Deck(Side, crate::Error),
    MissingDeck(Side),
    InvalidSlot(usize),
    EmptySlot(usize),
    UnsupportedChip(u8),
    UnverifiedAp { chip_id: u8, ap: u16 },
    InvalidHp(Side),
    OutOfOrder,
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

fn effect(id: u8, ap: u16) -> Result<Effect, Error> {
    // Quantize before multiplying. All three hits of 52 settle together.
    let tens = u32::from(ap / 10);
    match id {
        4 | 68 => Ok(Effect::Damage(10 * tens)),
        52 => Ok(Effect::Damage(30 * tens)),
        119 => Ok(Effect::Recover(ap)),
        // The slot 2/4 swap in round4-blind.md verifies both amounts.
        // Rounding for other AP values on these chips is still unknown.
        6 if ap == 60 => Ok(Effect::Damage(u32::from(ap))),
        31 if ap == 90 => Ok(Effect::Damage(u32::from(ap))),
        // Keep Navi damage within the measured AP values (navi-ap and turn1-actions).
        200 if matches!(ap, 0 | 50 | 100) => Ok(Effect::Damage(u32::from(ap))),
        239 if matches!(ap, 0 | 30) => Ok(Effect::Damage(u32::from(ap))),
        6 | 31 | 200 | 239 => Err(Error::UnverifiedAp { chip_id: id, ap }),
        _ => Err(Error::UnsupportedChip(id)),
    }
}

/// One encounter. Keep the catalog borrowed and the selected decks frozen.
/// The research trace identifies only one deck. Never invent the other one.
#[derive(Clone, Debug)]
pub struct Battle<'a> {
    catalog: &'a Catalog,
    decks: [Option<Deck>; 2],
    maximum: [u16; 2],
    hp: [u16; 2],
    last_frame: u32,
}

impl<'a> Battle<'a> {
    /// HP ceilings come from the encounter, independently of the Navi record.
    pub fn new(
        catalog: &'a Catalog,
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
        Ok(Self {
            catalog,
            decks,
            maximum,
            hp: maximum,
            last_frame: 0,
        })
    }

    pub fn hp(&self) -> [u16; 2] {
        self.hp
    }

    /// Synchronize with an external observation after an unmodelled action.
    /// This produces no simulated event and is never called by resolve().
    pub fn observe(&mut self, frame: u32, hp: [u16; 2]) -> Result<(), Error> {
        if frame < self.last_frame {
            return Err(Error::OutOfOrder);
        }
        for side in [Side::Left, Side::Right] {
            if hp[side as usize] > self.maximum[side as usize] {
                return Err(Error::InvalidHp(side));
            }
        }
        self.hp = hp;
        self.last_frame = frame;
        Ok(())
    }

    /// Resolve one successful action in caller order, including same-frame ties.
    /// Failed requests leave the HP and clock unchanged.
    pub fn resolve(&mut self, frame: u32, actor: Side, source: Source) -> Result<Event, Error> {
        if frame < self.last_frame {
            return Err(Error::OutOfOrder);
        }
        for side in [actor, actor.other()] {
            if self.hp[side as usize] == 0 {
                return Err(Error::KnockedOut(side));
            }
        }
        let chip_id = match source {
            Source::Slot(slot) => {
                let deck = self.decks[actor as usize]
                    .as_ref()
                    .ok_or(Error::MissingDeck(actor))?;
                let id = *deck.slots().get(slot).ok_or(Error::InvalidSlot(slot))?;
                if id == 0 {
                    return Err(Error::EmptySlot(slot));
                }
                id
            }
            Source::Chip(id) => id,
        };
        let chip = self
            .catalog
            .get(chip_id)
            .ok_or(Error::UnsupportedChip(chip_id))?;
        let before = self.hp;
        let target = match effect(chip_id, chip.ap)? {
            Effect::Damage(amount) => {
                let target = actor.other();
                let hp = &mut self.hp[target as usize];
                *hp = u32::from(*hp).saturating_sub(amount) as u16;
                target
            }
            Effect::Recover(amount) => {
                let index = actor as usize;
                self.hp[index] = self.hp[index]
                    .saturating_add(amount)
                    .min(self.maximum[index]);
                actor
            }
        };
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
