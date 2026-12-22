//! Read only the name and parameter tables documented in rockmanexe-reverse
//! docs/exegp/{chips.md,notes/names.md,notes/chip-field-semantics.md}.
use crate::{Error, NAVIS, PROGRAMS};

#[derive(Debug)]
pub struct Chip {
    pub id: u8,
    pub name: String,
    pub hp: u16,
    pub sp: u16,
    pub ap: u16,
    pub mb: u16,
    /// Full +8 record tag. The element alone cannot determine hole blocking.
    pub effect_word: u16,
    pub element: u8,
    /// High byte of the battle record tag on the measured A89J route.
    pub accuracy: u8,
    /// Defending byte for Navi records.
    pub defense: u8,
}

/// Immutable cartridge data shared by the editor and battle snapshots.
#[derive(Clone, Debug)]
pub struct Catalog(std::sync::Arc<[Chip]>);

impl Catalog {
    pub fn read(rom: &[u8]) -> Result<Self, Error> {
        if rom.get(0xac..0xb0) != Some(b"A89J") || rom.len() != 0x800000 {
            return Err(Error::Rom);
        }
        let mut chips = Vec::new();
        for id in PROGRAMS.chain(NAVIS) {
            let offset = 0x2a1ae0 + usize::from(id) * 16;
            let word = |i: usize| u16::from_le_bytes([rom[offset + i], rom[offset + i + 1]]);
            let ptr = 0x2a6248 + usize::from(id) * 4;
            let address = u32::from_le_bytes(rom[ptr..ptr + 4].try_into().unwrap());
            if !(0x08140000..0x08180000).contains(&address) || address % 2 != 0 {
                return Err(Error::Rom);
            }
            let name = name(&rom[address as usize - 0x08000000..])?;
            let element = (word(8) >> 12) as u8;
            if element > 4 {
                return Err(Error::Rom);
            }
            chips.push(Chip {
                id,
                name,
                hp: word(0),
                sp: word(2),
                ap: word(4),
                mb: word(6),
                effect_word: word(8),
                element,
                accuracy: rom[offset + 12],
                defense: rom[offset + 13],
            });
        }
        Ok(Self(chips.into()))
    }

    pub fn get(&self, id: u8) -> Option<&Chip> {
        self.0
            .binary_search_by_key(&id, |c| c.id)
            .ok()
            .map(|i| &self.0[i])
    }

    pub fn entries(&self) -> impl Iterator<Item = &Chip> {
        self.0.iter()
    }
}

// A89J name glyphs only. Version glyphs use two display characters but
// count once towards the length stored by the terminator.
fn name(bytes: &[u8]) -> Result<String, Error> {
    const KANA: &str = concat!(
        "アイウエオカキクケコサシスセソタチツテトナニヌネノ",
        "ハヒフヘホマミムメモヤユヨラリルレロワ",
        "＊＊ヲンガギグゲゴザジズゼゾダヂヅデドバビブベボ",
        "パピプペポァィゥェォッャュョヴ"
    );
    let mut out = String::new();
    for (i, pair) in bytes.as_chunks::<2>().0.iter().take(33).enumerate() {
        let code = u16::from_le_bytes(*pair);
        match code {
            0x8000..=0x80ff if i > 0 && usize::from(code & 255) == i => return Ok(out),
            0 => out.push(' '),
            1..=10 => out.push((b'0' + code as u8 - 1) as char),
            0x37 => out.push_str("V2"),
            0x38 => out.push_str("V3"),
            0x10c => out.push_str("V4"),
            0x10d => out.push_str("V5"),
            11..=0x5d => out.push(KANA.chars().nth(usize::from(code - 11)).ok_or(Error::Rom)?),
            0x5e..=0x77 => out.push((b'A' + code as u8 - 0x5e) as char),
            0x78 => out.push('ー'),
            0x7d => out.push('+'),
            _ => return Err(Error::Rom),
        }
    }
    Err(Error::Rom)
}
