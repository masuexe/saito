//! B6XJ revision 0, main game backup. The first 32 KiB of a cartridge
//! dump contain the volume header and two rotating banks. The second half
//! of the chip and any emulator footer are outside that volume.

const SIGNATURE: &[u8; 16] = b"exe1ds_v1001\0\0\0\0";
const VOLUME: usize = 0x8000;
const PAGE: usize = 0x80;
const BANK: usize = 0x3280;
const PAYLOAD: usize = 0x2860;
const FOLDER: usize = 0x11c;
const FORM_FLAGS: usize = 0x10d9;
pub const FOLDER_SIZE: usize = 30;

/// Raw DS card pair. Keep unknown IDs and codes in place until the pack
/// can check the pair together against the card's printed codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: u8,
    pub code: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Save {
    pub generation: u32,
    pub star: bool,
    pub max_hp: u16,
    /// Displayed levels, in attack, rapid, charge order.
    pub buster: [u8; 3],
    pub folder: [Entry; FOLDER_SIZE],
}

fn word(buf: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(buf[offset..offset + 4].try_into().unwrap())
}

// ARM9 0x020016E4 hashes 44 bytes with the checksum word blank.
fn valid_volume(v: &[u8]) -> bool {
    if &v[..16] != SIGNATURE
        || word(v, 0x10) != 0
        || word(v, 0x14) != VOLUME as u32
        || word(v, 0x1c) != 2
        || word(v, 0x20) != BANK as u32
        || word(v, 0x24) != PAGE as u32
    {
        return false;
    }
    let mut header = [0; 44];
    header.copy_from_slice(&v[..44]);
    header[24..28].fill(0);
    crc32fast::hash(&header) == word(v, 24)
}

// ARM9 0x02001778, 0x020017C0 and 0x02001D20. The bank CRC
// excludes both CRCs. The data CRC covers only the unpadded image.
fn valid_bank(volume: &[u8], index: usize) -> Option<(u32, &[u8])> {
    let offset = PAGE + index * BANK;
    let bank = &volume[offset..offset + BANK];
    let generation = word(bank, 8);
    if &bank[..4] != b"BANK"
        || word(bank, 4) != index as u32
        || generation == 0
        || word(bank, 20) != PAYLOAD as u32
        || word(bank, 24) != PAYLOAD as u32
    {
        return None;
    }
    let mut header = [0; 28];
    header.copy_from_slice(&bank[..28]);
    header[12..20].fill(0);
    let data = &bank[PAGE..PAGE + PAYLOAD];
    (crc32fast::hash(&header) == word(bank, 12) && crc32fast::hash(data) == word(bank, 16)).then_some((generation, data))
}

impl Save {
    /// Read a raw backup or a DeSmuME .dsv. A failed write to one bank
    /// leaves the other bank eligible. Equal generations prefer bank 0.
    pub fn read(file: &[u8]) -> Result<Self, String> {
        let v = file.get(..VOLUME).filter(|v| valid_volume(v)).ok_or("invalid OSS backup header")?;
        let (generation, data) = (0..2)
            .filter_map(|i| valid_bank(v, i))
            .min_by_key(|(sequence, _)| std::cmp::Reverse(*sequence))
            .ok_or("no complete OSS save bank")?;
        let max_hp = u16::from_le_bytes([data[0x20], data[0x21]]);
        let levels = [data[0x14], data[0x15], data[0x16]];
        if !(100..=1000).contains(&max_hp) || levels.iter().any(|&n| n > 4) {
            return Err("invalid OSS player stats".into());
        }
        // OV0 0x0205CE38 calls 0x0206714C (+0x400 event flags).
        // Flag 9 forces SS. Otherwise both 11 and 12 must be set.
        let flags = data[FORM_FLAGS];
        let star = flags & 0x40 != 0 || flags & 0x18 == 0x18;
        let folder = std::array::from_fn(|i| Entry {
            id: data[FOLDER + 2 * i],
            code: data[FOLDER + 2 * i + 1],
        });
        Ok(Self {
            generation,
            star,
            max_hp,
            buster: levels.map(|n| n + 1),
            folder,
        })
    }
}

/// A separate, battle-oriented backup. Both banks contain the same build so
/// recovery never restores an unrelated folder. No story save is read or patched.
pub fn export_sav(compat: &crate::Compat, content: &saito_battle::Content, side: &saito_match::Side) -> Result<Vec<u8>, String> {
    use saito_battle::content::ChipCode;
    use saito_match::{facts::Stated, ids};

    let folder = side.folder(content).saved().ok_or("incomplete OSS folder")?;
    let mut data = [0u8; PAYLOAD];
    // A new game in Lan's room after receiving the PET. Initialize only
    // persistent fields, leaving runtime pointers and play time blank.
    data[0] = 0x1c;
    data[4..8].copy_from_slice(&[1, 3, 0, 3]);
    data[12..14].copy_from_slice(&[1, 3]);
    data[0x13] = 0x10;
    data[0x14..0x17].fill(4);
    data[0x19] = 3;
    data[0x1e..0x20].copy_from_slice(&1000u16.to_le_bytes());
    data[0x20..0x22].copy_from_slice(&1000u16.to_le_bytes());
    data[0x3c..0x40].copy_from_slice(&(126i32 << 13).to_le_bytes());
    data[0x42] = 81;
    data[0x48] = 4;
    data[0x4e] = 8;
    data[0x52..0x54].copy_from_slice(&(-4i16).to_le_bytes());
    data[0x58] = 7;
    data[0x5c] = 6;
    data[0x88] = 1;
    data[0xbc] = 1;
    data[0xfe] = 1;
    data[0x106a] = 0x80;
    data[0x10d8] = 0x88;
    data[FORM_FLAGS] = match side.facts.get(content, "character") {
        Some(Stated::Variant(Some(s))) if s == "star" => 0x38,
        Some(Stated::Variant(Some(s))) if s == "exe" => 0,
        _ => return Err("unknown OSS character".into()),
    };
    // Terminate unused shop lists and initialize the acquisition order.
    for offset in (0x10f0..0x1840).step_by(200) {
        data[offset] = 0xff;
    }
    data[0x2685] = 0x80;
    data[0x2688] = 0xe7;
    const STOCK: usize = FOLDER + FOLDER_SIZE * 2;
    const FLAGS: usize = 0x1058 + 0x100 / 8;
    for item in data[STOCK..0x1058].chunks_exact_mut(16) {
        item[6..].fill(0xff);
    }
    // OV0 0x0206BC82 adds each equipped card to stock too. Its count
    // uses the code's position in the printed table, not its letter.
    for (i, card) in folder.chips.iter().enumerate() {
        let key = ids::local(&content.defs.chip(card.id).key);
        let chip = compat.chips.get(key).ok_or_else(|| format!("unknown OSS chip {key}"))?;
        let id = usize::from(chip.id);
        let code = if card.code == ChipCode::ASTERISK { 0x1b } else { card.code.0 };
        let slot = chip.codes.iter().position(|&c| c == card.code);
        let Some(slot @ 0..=4) = slot.filter(|_| id < 240 && compat.card(chip.id, code) == Some((key, card.code))) else {
            return Err(format!("invalid OSS card in slot {}", i + 1));
        };
        data[FOLDER + 2 * i..FOLDER + 2 * i + 2].copy_from_slice(&[chip.id, code]);
        data[STOCK + 16 * id + slot] += 1;
        data[FLAGS + id / 8] |= 0x80 >> (id % 8);
    }

    let mut file = vec![0xff; 0x10000];
    file[..44].fill(0);
    file[..16].copy_from_slice(SIGNATURE);
    for (offset, value) in [(20, VOLUME), (28, 2), (32, BANK), (36, PAGE)] {
        file[offset..offset + 4].copy_from_slice(&(value as u32).to_le_bytes());
    }
    let crc = crc32fast::hash(&file[..44]);
    file[24..28].copy_from_slice(&crc.to_le_bytes());
    for index in 0..2 {
        let start = PAGE + index * BANK;
        let bank = &mut file[start..start + BANK];
        bank[..28].fill(0);
        bank[..4].copy_from_slice(b"BANK");
        bank[4] = index as u8;
        bank[8] = index as u8 + 1;
        for offset in [20, 24] {
            bank[offset..offset + 4].copy_from_slice(&(PAYLOAD as u32).to_le_bytes());
        }
        let header = crc32fast::hash(&bank[..28]);
        bank[12..16].copy_from_slice(&header.to_le_bytes());
        bank[16..20].copy_from_slice(&crc32fast::hash(&data).to_le_bytes());
        bank[PAGE..PAGE + PAYLOAD].copy_from_slice(&data);
    }
    Ok(file)
}
