//! Read-only SRAM import. Never edit or serialize a cartridge save.
use crate::{Catalog, Deck, Error, NAVIS};

const BLOCK: usize = 0x2000;
const PAYLOAD: usize = 0x1734;
const DECKS: usize = 0x36c;
const STRIDE: usize = 0x90;

fn word(bytes: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap())
}

fn payload(block: &[u8], file: u8) -> Option<&[u8]> {
    let data = &block[16..16 + PAYLOAD];
    (block.starts_with(b"INTI")
        && word(block, 8) == PAYLOAD as u32
        && block[12..16] == [0, 2, file, 1]
        && word(block, 4) == data.iter().map(|&v| u32::from(v)).sum::<u32>())
    .then_some(data)
}

impl Deck {
    /// Import the equipped deck of one of the two files (zero-based).
    pub fn import_sram(catalog: &Catalog, sram: &[u8], file: u8) -> Result<Self, Error> {
        Self::import_sram_deck(catalog, sram, file, None)
    }

    /// File and optional deck index are zero-based. None selects the equipped deck.
    pub fn import_sram_deck(
        catalog: &Catalog,
        sram: &[u8],
        file: u8,
        deck: Option<u8>,
    ) -> Result<Self, Error> {
        if sram.len() != BLOCK * 4 || file > 1 {
            return Err(Error::Save);
        }
        let data = [0, 2]
            .into_iter()
            .find_map(|copy| {
                let start = (copy + usize::from(file)) * BLOCK;
                payload(&sram[start..start + BLOCK], file)
            })
            .ok_or(Error::Save)?;
        let index = usize::from(deck.unwrap_or(data[DECKS + 3 * STRIDE]));
        if index >= 3 {
            return Err(Error::Save);
        }
        let start = DECKS + index * STRIDE;
        let record = &data[start..start + STRIDE];
        let mut slots = [0; 12];
        slots[0] = record[1];
        for (pos, &entry) in record[2..14].iter().enumerate() {
            if entry == 0xff {
                continue;
            }
            if entry >= 30 {
                return Err(Error::Save);
            }
            let offset = 20 + 4 * usize::from(entry);
            let chip = record[offset];
            if chip == 0 || record[offset + 1] != pos as u8 || (pos == 0 && !NAVIS.contains(&chip))
            {
                return Err(Error::Save);
            }
            slots[pos] = chip;
        }
        let deck = Self {
            slots,
            bonus_mb: u16::from_le_bytes([record[14], record[15]]),
            slot_in_mb: word(record, 16),
        };
        deck.validate(catalog)?;
        Ok(deck)
    }
}
