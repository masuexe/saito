//! Read only the name and parameter tables documented in rockmanexe-reverse
//! docs/exegp/{chips.md,notes/names.md,notes/chip-field-semantics.md}.
use crate::{Error, NAVIS, PROGRAMS};

#[derive(Debug)]
pub struct Chip {
    pub id: u8,
    pub name: String,
    /// The separate native move label used for Navi attacks, e.g. ChgShot.
    pub attack_name: Option<String>,
    /// Program launch message ID selected by the cartridge's chip dispatch.
    pub launch_message: Option<u8>,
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
    /// Verified ROM battle animation dispatch record (`A89J` `0x081CCD04` / `A89E` `0x08173A08`):
    /// `[atk_action (0..=14), atk_sub, def_action, def_sub]`.
    pub anim: [u8; 4],
}

/// The host checks the complete image digest before opening a cartridge.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Region {
    Japan,
    Us,
}

impl Region {
    fn launch_message(self, rom: &[u8], id: u8) -> Option<u8> {
        if !PROGRAMS.contains(&id) {
            return None;
        }
        // Each of the 190 entries points to a Thumb MOVS r1, #message.
        let table = match self {
            Self::Japan => 0x2f340,
            Self::Us => 0x2f5e8,
        };
        let entry = table + usize::from(id - 1) * 4;
        let address = u32::from_le_bytes(rom.get(entry..entry + 4)?.try_into().ok()?);
        let off = address.checked_sub(0x0800_0000)? as usize;
        let [message, 0x21] = *rom.get(off..off + 2)? else {
            return None;
        };
        Some(message)
    }

    pub fn from_rom(rom: &[u8]) -> Result<Self, Error> {
        if rom.len() != 0x800000 {
            return Err(Error::Rom);
        }
        match &rom[0xac..0xb0] {
            b"A89J" => Ok(Self::Japan),
            b"A89E" => Ok(Self::Us),
            _ => Err(Error::Rom),
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Japan => "A89J",
            Self::Us => "A89E",
        }
    }

    pub fn chip_data_offset(self) -> usize {
        match self {
            Self::Japan => 0x2a1ae0,
            Self::Us => 0x22740c,
        }
    }

    pub fn chip_anim_offset(self) -> usize {
        match self {
            Self::Japan => 0x1ccd04,
            Self::Us => 0x173a08,
        }
    }
}

/// Immutable cartridge data shared by the editor and battle snapshots.
#[derive(Clone, Debug)]
pub struct Catalog {
    chips: std::sync::Arc<[Chip]>,
    region: Region,
}

impl Catalog {
    pub fn read(rom: &[u8]) -> Result<Self, Error> {
        let region = Region::from_rom(rom)?;
        let (names, moves, text) = match region {
            Region::Japan => (0x2a6248, 0x2a3efc, 0x08140000..0x08180000),
            Region::Us => (0x22bb8c, 0x229828, 0x08081f00..0x08106000),
        };
        let read_name = |ptr: usize| {
            let address = u32::from_le_bytes(rom[ptr..ptr + 4].try_into().unwrap());
            if !text.contains(&address) || address % 2 != 0 {
                return Err(Error::Rom);
            }
            name(region, &rom[address as usize - 0x08000000..])
        };
        let mut chips = Vec::new();
        for id in PROGRAMS.chain(NAVIS) {
            let offset = region.chip_data_offset() + usize::from(id) * 16;
            let word = |i: usize| u16::from_le_bytes([rom[offset + i], rom[offset + i + 1]]);
            let name = read_name(names + usize::from(id) * 4)?;
            let attack_name = id
                .checked_sub(200)
                .and_then(|i| read_name(moves + usize::from(i) * 4).ok());
            let element = (word(8) >> 12) as u8;
            if element > 4 {
                return Err(Error::Rom);
            }
            let anim_off = region.chip_anim_offset() + usize::from(id) * 4;
            let anim = [
                rom[anim_off],
                rom[anim_off + 1],
                rom[anim_off + 2],
                rom[anim_off + 3],
            ];
            chips.push(Chip {
                id,
                name,
                attack_name,
                launch_message: region.launch_message(rom, id),
                hp: word(0),
                sp: word(2),
                ap: word(4),
                mb: word(6),
                effect_word: word(8),
                element,
                accuracy: rom[offset + 12],
                defense: rom[offset + 13],
                anim,
            });
        }
        Ok(Self {
            chips: chips.into(),
            region,
        })
    }

    pub fn region(&self) -> Region {
        self.region
    }

    pub fn get(&self, id: u8) -> Option<&Chip> {
        self.chips
            .binary_search_by_key(&id, |c| c.id)
            .ok()
            .map(|i| &self.chips[i])
    }

    pub fn entries(&self) -> impl Iterator<Item = &Chip> {
        self.chips.iter()
    }
}

const KANA: &str = concat!(
    "アイウエオカキクケコサシスセソタチツテトナニヌネノ",
    "ハヒフヘホマミムメモヤユヨラリルレロワ",
    "＊＊ヲンガギグゲゴザジズゼゾダヂヅデドバビブベボ",
    "パピプペポァィゥェォッャュョヴ"
);

impl Region {
    /// Code for an 8x16 glyph in the cartridge battle font.
    pub fn battle_glyph(self, ch: char) -> Option<u16> {
        match ch {
            ' ' => Some(0),
            '0'..='9' => Some(1 + ch as u16 - '0' as u16),
            'A'..='Z' => Some(0x5e + ch as u16 - 'A' as u16),
            'a'..='z' if self == Self::Us => Some(0xeb + ch as u16 - 'a' as u16),
            'ー' => Some(0x78),
            ':' => Some(0x7b),
            '?' | '？' => Some(0x7c),
            '+' => Some(0x7d),
            '!' | '！' => Some(0x81),
            '%' => Some(0x83),
            ',' => Some(0x85),
            '.' => Some(0x87),
            '\'' => Some(0x8a),
            '-' if self == Self::Us => Some(0x109),
            _ if self == Self::Us => None,
            '上' => Some(0x147),
            '出' => Some(0x154),
            '大' => Some(0x16d),
            '炎' => Some(0x1d6),
            '地' => Some(0x1f0),
            '攻' => Some(0x1b5),
            '撃' => Some(0x1b6),
            '発' => Some(0x1bb),
            '射' => Some(0x1d1),
            '組' => Some(0x1c3),
            '回' => Some(0x1a0),
            'ぁ'..='ん' => {
                let kana = char::from_u32(ch as u32 + 0x60)?;
                KANA.chars()
                    .position(|c| c == kana)
                    .map(|i| 0x99 + i as u16)
            }
            _ => KANA.chars().position(|c| c == ch).map(|i| 11 + i as u16),
        }
    }
}

// Japanese version glyphs use two display characters but
// count once towards the length stored by the terminator.
fn name(region: Region, bytes: &[u8]) -> Result<String, Error> {
    let mut out = String::new();
    for (i, pair) in bytes.as_chunks::<2>().0.iter().take(33).enumerate() {
        let code = u16::from_le_bytes(*pair);
        match code {
            0x8000..=0x80ff if i > 0 && usize::from(code & 255) == i => return Ok(out),
            0 => out.push(' '),
            1..=10 => out.push((b'0' + code as u8 - 1) as char),
            0x5e..=0x77 => out.push((b'A' + code as u8 - 0x5e) as char),
            0x7d => out.push('+'),
            0x87 => out.push('.'),
            0xeb..=0x104 if region == Region::Us => out.push((b'a' + (code - 0xeb) as u8) as char),
            0x109 if region == Region::Us => out.push('-'),
            _ if region == Region::Us => return Err(Error::Rom),
            0x37 => out.push_str("V2"),
            0x38 => out.push_str("V3"),
            0x10c => out.push_str("V4"),
            0x10d => out.push_str("V5"),
            11..=0x5d => out.push(KANA.chars().nth(usize::from(code - 11)).ok_or(Error::Rom)?),
            0x78 => out.push('ー'),
            _ => return Err(Error::Rom),
        }
    }
    Err(Error::Rom)
}
