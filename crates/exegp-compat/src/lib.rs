//! Independent Program Deck model. Positions follow the cartridge:
//! 0 = Navi, 1..=9 = wired, 10 = R, 11 = L. Zero chip id means empty.
#![forbid(unsafe_code)]

pub mod battle;
mod catalog;
mod save;
mod text;
pub use text::ZhHans;

pub use catalog::{Catalog, Chip, Region};
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

pub const PROGRAMS: RangeInclusive<u8> = 1..=190;
pub const NAVIS: RangeInclusive<u8> = 200..=248;
pub const R: usize = 10;
pub const L: usize = 11;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Error {
    Rom,
    Save,
    Slot,
    MissingNavi,
    InvalidChip,
    Capacity { used: u32, max: u32 },
    SlotIn { used: u32, max: u32 },
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Deck {
    slots: [u8; 12],
    bonus_mb: u16,
    slot_in_mb: u32,
}

impl Default for Deck {
    fn default() -> Self {
        let mut slots = [0; 12];
        slots[0] = 200;
        // The upgrade levels of the research fixture, not a netplay ruleset.
        Self {
            slots,
            bonus_mb: 160,
            slot_in_mb: 80,
        }
    }
}

impl Deck {
    pub fn slots(&self) -> &[u8; 12] {
        &self.slots
    }
    pub fn bonus(&self) -> u16 {
        self.bonus_mb
    }
    pub fn limit(&self) -> u32 {
        self.slot_in_mb
    }

    pub fn used(&self, catalog: &Catalog) -> u32 {
        self.slots[1..R]
            .iter()
            .filter_map(|&id| catalog.get(id))
            .map(|c| u32::from(c.mb))
            .sum()
    }

    pub fn capacity(&self, catalog: &Catalog) -> u32 {
        u32::from(self.bonus_mb) + catalog.get(self.slots[0]).map_or(0, |c| u32::from(c.mb))
    }

    pub fn validate(&self, catalog: &Catalog) -> Result<(), Error> {
        if !NAVIS.contains(&self.slots[0]) {
            return Err(Error::MissingNavi);
        }
        for (slot, &id) in self.slots.iter().enumerate().skip(1) {
            if id == 0 {
                continue;
            }
            if !PROGRAMS.contains(&id) {
                return Err(Error::InvalidChip);
            }
            if slot >= R {
                let used = u32::from(catalog.get(id).ok_or(Error::InvalidChip)?.mb);
                if used > self.limit() {
                    return Err(Error::SlotIn {
                        used,
                        max: self.limit(),
                    });
                }
            }
        }
        let used = self.used(catalog);
        let max = self.capacity(catalog);
        if used > max {
            return Err(Error::Capacity { used, max });
        }
        Ok(())
    }

    pub fn clear_chips(mut self) -> Self {
        self.slots[1..].fill(0);
        self
    }

    /// Move into an empty socket or exchange two chips. Only the final layout
    /// has to fit, even when the wired sockets are already at capacity.
    pub fn swapping(mut self, catalog: &Catalog, from: usize, to: usize) -> Result<Self, Error> {
        if !(1..=L).contains(&from) || !(1..=L).contains(&to) {
            return Err(Error::Slot);
        }
        self.slots.swap(from, to);
        self.validate(catalog)?;
        Ok(self)
    }

    /// The same operation drives previews, placement, clearing and Navi changes.
    pub fn replacing(mut self, catalog: &Catalog, slot: usize, id: u8) -> Result<Self, Error> {
        *self.slots.get_mut(slot).ok_or(Error::Slot)? = id;
        self.validate(catalog)?;
        Ok(self)
    }
}
