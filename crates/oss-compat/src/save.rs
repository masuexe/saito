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
