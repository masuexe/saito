//! An EXE1 save file (`.sav`), verified against `AREE` (`0x0801FADC..0x0801FBC8`)
//! and `AREJ` (`0x0801F964..0x0801FA3C`):
//!
//! - Single-slot SRAM buffer size: **`0x2308` bytes** (`8,968` B, `0x02000000..=0x02002307` -> `0x0E000000`).
//! - `+0x01C0..+0x01FB`: Active chip folder (`30 × 2` B: `{ id: u8, code: u8 }`, codes `0..=25` = `'A'..'Z'`; no `'*'`).
//! - `+0x0224..+0x0226`: Buster upgrade levels (`0..=4` raw for `Attack`, `Rapid`, `Charge`).
//! - `+0x0227`: Equipped Armor byte (`0` = Normal, `2` = Heat, `3` = Aqua, `4` = Wood; `1` does not exist).
//! - `+0x022C`, `+0x022E`: Current HP & MaxHP (`100..=1000`).
//! - `+0x0310`: `HPMemory` count (`KeyItems[0x40]`, `max_hp = 100 + 20 * count`).
//! - `+0x03D5`: PET Battery (`0..=10`).
//! - `+0x03F0`: Checksum (`u32` LE) = sum of all `0x2308` bytes (with `+0x03F0..+0x03F4` zeroed) `+ 0x16`.
//! - `+0x03FC`: 20-byte ASCII signature:
//!   - `AREE` (US): `b"ROCKMAN EXE 20010727"`
//!   - `AREJ` (JP): `b"ROCKMAN EXE 20010120"`

use crate::Armor;

/// Size of an EXE1 save image in bytes (`0x02000000..0x02002308`).
pub const IMAGE_SIZE: usize = 0x2308;
const FOLDER_OFFSET: usize = 0x01C0;
pub const FOLDER_SIZE: usize = 30;
const FOLDER_ENTRY_BYTES: usize = 2;
const BUSTER: usize = 0x0224;
const ARMOR: usize = 0x0227;
const CUR_HP: usize = 0x022C;
const MAX_HP: usize = 0x022E;
const HP_MEMORY_ITEM: usize = 0x0310;
const BATTERY: usize = 0x03D5;
const CHECKSUM: usize = 0x03F0;
const GAME_NAME: usize = 0x03FC;

/// Exact 20-byte US (`AREE`) ASCII signature at `+0x03FC`.
pub const NAME_US: &[u8; 20] = b"ROCKMAN EXE 20010727";
/// Exact 20-byte JP (`AREJ`) ASCII signature at `+0x03FC`.
pub const NAME_JP: &[u8; 20] = b"ROCKMAN EXE 20010120";
/// Checksum addend (`SaveComputeChecksum`, `0x0801FB30` US / `0x0801F9A4` JP).
pub const CHECKSUM_ADDEND: u32 = 0x16;

/// Release region detected from the 20-byte save signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    Us,
    Jp,
}

/// An EXE1 active-folder entry (`id: u8`, `code: 0..=25` for `'A'..'Z'`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FolderChip {
    pub id: u8,
    pub code: u8,
}

/// Compute the EXE1 save checksum over a `0x2308`-byte image (`sum_bytes + 0x16`).
pub fn compute_checksum(image: &[u8]) -> u32 {
    let total: u32 = image[..IMAGE_SIZE].iter().map(|&b| b as u32).sum();
    let csum_bytes: u32 = image[CHECKSUM..CHECKSUM + 4].iter().map(|&b| b as u32).sum();
    total.wrapping_sub(csum_bytes).wrapping_add(CHECKSUM_ADDEND)
}

/// Trill's completed save already has the EXE1 battle defaults (1,000 HP
/// and level 5 Buster stats). Only the folder and armor vary between builds.
pub(crate) fn jp_sav(armor: Armor, folder: [FolderChip; FOLDER_SIZE]) -> Vec<u8> {
    const TEMPLATE: &[u8; IMAGE_SIZE] = include_bytes!("../templates/jp.raw");
    let mut file = vec![0; 65536];
    file[..IMAGE_SIZE].copy_from_slice(TEMPLATE);
    for (i, chip) in folder.iter().enumerate() {
        let at = FOLDER_OFFSET + FOLDER_ENTRY_BYTES * i;
        file[at..at + FOLDER_ENTRY_BYTES].copy_from_slice(&[chip.id, chip.code]);
    }
    file[ARMOR] = armor as u8;
    let sum = compute_checksum(&file);
    file[CHECKSUM..CHECKSUM + 4].copy_from_slice(&sum.to_le_bytes());
    file
}

fn detect_region(image: &[u8]) -> Option<Region> {
    let sig = image.get(GAME_NAME..GAME_NAME + 20)?;
    if sig == NAME_US {
        Some(Region::Us)
    } else if sig == NAME_JP {
        Some(Region::Jp)
    } else {
        None
    }
}

/// A verified EXE1 save image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Save {
    image: Vec<u8>,
    region: Region,
}

impl Save {
    /// Read and verify an EXE1 `.sav` file (single SRAM slot at offset `0`).
    pub fn read(file: &[u8]) -> Result<Save, String> {
        if file.len() < IMAGE_SIZE {
            return Err(format!(
                "{} bytes: no EXE1 save image (expected at least {IMAGE_SIZE:#x})",
                file.len()
            ));
        }
        let image = file[..IMAGE_SIZE].to_vec();
        let region = detect_region(&image).ok_or_else(|| {
            "not an EXE1 save (signature isn't ROCKMAN EXE 20010727 or ROCKMAN EXE 20010120)".to_string()
        })?;
        let stored = u32::from_le_bytes(image[CHECKSUM..CHECKSUM + 4].try_into().unwrap());
        let expected = compute_checksum(&image);
        if stored != expected {
            return Err(format!("EXE1 save checksum {stored:#x} != expected {expected:#x}"));
        }
        Ok(Save { image, region })
    }

    /// Construct a [`Save`] from an already-extracted `0x2308`-byte image (skips checksum).
    pub fn from_image(file: &[u8]) -> Result<Save, String> {
        if file.len() < IMAGE_SIZE {
            return Err(format!(
                "{} bytes: no EXE1 save image (expected at least {IMAGE_SIZE:#x})",
                file.len()
            ));
        }
        let image = file[..IMAGE_SIZE].to_vec();
        let region = detect_region(&image).ok_or_else(|| {
            "not an EXE1 save image (signature isn't ROCKMAN EXE 20010727 or ROCKMAN EXE 20010120)".to_string()
        })?;
        Ok(Save { image, region })
    }

    pub fn region(&self) -> Region {
        self.region
    }

    pub fn image(&self) -> &[u8] {
        &self.image
    }

    fn u16(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.image[at], self.image[at + 1]])
    }

    /// Active folder's 30 chips (`+0x01C0`, `2` bytes/entry `{ id: u8, code: 0..=25 }`; no `'*'`).
    pub fn folder(&self) -> [Option<FolderChip>; FOLDER_SIZE] {
        std::array::from_fn(|i| {
            let at = FOLDER_OFFSET + FOLDER_ENTRY_BYTES * i;
            let id = self.image[at];
            let code = self.image[at + 1];
            (id != 0 && code < 26).then_some(FolderChip { id, code })
        })
    }

    /// Equipped Armor (`+0x0227`: `0` Normal, `2` Heat, `3` Aqua, `4` Wood).
    pub fn armor(&self) -> Option<Armor> {
        Armor::from_u8(self.image[ARMOR])
    }

    /// Current HP (`+0x022C`) and MaxHP (`+0x022E`).
    pub fn hp(&self) -> u16 {
        self.u16(CUR_HP)
    }

    pub fn max_hp(&self) -> u16 {
        let raw = self.u16(MAX_HP);
        if (100..=1000).contains(&raw) {
            raw
        } else {
            (100 + 20 * self.hp_memory_count().min(45) as u16).clamp(100, 1000)
        }
    }

    /// Number of `HPMemory` upgrades (`+0x0310`, `0..=45`).
    pub fn hp_memory_count(&self) -> u8 {
        self.image[HP_MEMORY_ITEM]
    }

    /// Buster upgrade levels (`1..=5` each) stored at `+0x0224..=+0x0226` (`0..=4` raw).
    pub fn buster_levels(&self) -> (u8, u8, u8) {
        let lv = |off: usize| (self.image[off].min(4)) + 1;
        (lv(BUSTER), lv(BUSTER + 1), lv(BUSTER + 2))
    }

    /// PET Battery bars (`+0x03D5`, `0..=10`).
    pub fn battery(&self) -> u8 {
        self.image[BATTERY].min(10)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_image(sig: &[u8; 20]) -> Vec<u8> {
        let mut img = vec![0u8; IMAGE_SIZE];
        img[GAME_NAME..GAME_NAME + 20].copy_from_slice(sig);
        img[ARMOR] = Armor::Wood as u8;
        img[BUSTER..BUSTER + 3].copy_from_slice(&[4, 4, 4]);
        img[CUR_HP..CUR_HP + 2].copy_from_slice(&1000u16.to_le_bytes());
        img[MAX_HP..MAX_HP + 2].copy_from_slice(&1000u16.to_le_bytes());
        img[HP_MEMORY_ITEM] = 45;
        img[BATTERY] = 8;
        // Cannon A in slot 0, invalid '*'/26 entry rejected in slot 1.
        img[FOLDER_OFFSET..FOLDER_OFFSET + 4].copy_from_slice(&[1, 0, 4, 26]);
        let sum = compute_checksum(&img);
        img[CHECKSUM..CHECKSUM + 4].copy_from_slice(&sum.to_le_bytes());
        img
    }

    #[test]
    fn reads_us_and_jp_saves_and_verifies_checksum_and_folder() {
        let us = Save::read(&sample_image(NAME_US)).expect("valid US save");
        assert_eq!(us.region(), Region::Us);
        assert_eq!(us.armor(), Some(Armor::Wood));
        assert_eq!(us.buster_levels(), (5, 5, 5));
        assert_eq!((us.hp(), us.max_hp(), us.battery()), (1000, 1000, 8));
        assert_eq!(us.folder()[0], Some(FolderChip { id: 1, code: 0 }));
        assert_eq!(us.folder()[1], None, "code 26 (*) is invalid in EXE1");

        let jp = Save::read(&sample_image(NAME_JP)).expect("valid JP save");
        assert_eq!(jp.region(), Region::Jp);

        let mut bad = sample_image(NAME_US);
        bad[CHECKSUM] ^= 0xFF;
        assert!(Save::read(&bad).unwrap_err().contains("checksum"));
    }
}
