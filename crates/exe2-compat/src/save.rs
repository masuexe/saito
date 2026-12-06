//! An EXE2 save file (`.sav`), verified against `AE2E` (`0x08030C18` / `0x08030CBC`)
//! and `AE2J` (`0x08030A64` / `0x08030B08`):
//!
//! - Save buffer size: **`0x3A78` bytes** (`14,968` B, EWRAM `0x02000000..=0x02003A77`),
//!   mirrored to dual-slot SRAM at `0x0E000000` (`+0x0000`) and `0x0E004000` (`+0x4000`).
//! - `+0x0AB0`: 3 chip folders × `0x78` bytes (`30 × 4` B: `{ id: u16, code: u16 }`).
//! - `+0x0DC1`: Active Style byte `((level - 1) << 6) | (style_type << 3) | element`.
//! - `+0x0DC2`: Equipped folder index (`0..=2`).
//! - `+0x0DD4..+0x0DD6`: Effective Buster stats (`0..=4`; `attack = 1,3,5,7,9`, `rapid = 0` in Guts/Hub).
//! - `+0x0DD7`: Regular Memory (`4..=50` MB).
//! - `+0x0DDC`: Active folder's Regular chip slot (`0..=29` or `0xFF`).
//! - `+0x0DDD..=+0x0DDF`: Per-folder Regular chip slot indices (`u8[3]`, `0..=29` or `0xFF`).
//! - `+0x0DE0`, `+0x0DE2`: Current HP & effective MaxHP (`raw_max_hp >> 1` in HubStyle).
//! - `+0x0EE0`: `HPMemory` count (`0..=45`; `raw_max_hp = 100 + 20 * HPMemory`).
//! - `+0x0F00..=+0x0F19`: Owned Styles (`KeyItem[0x80..=0x99]`, value `1..=3` for Lv.1..3).
//! - `+0x1128..=+0x112A`: Raw Buster upgrade levels (`0..=4` for Attack, Rapid, Charge).
//! - `+0x1130`, `+0x1132`: Raw current HP & `raw_max_hp` (`100..=1000`).
//! - `+0x114C`: Checksum (`u32` LE) = sum of all `0x3A78` bytes (with `+0x114C..+0x1150` zeroed) `+ 0x16`.
//! - `+0x1198`: ASCII signature `b"ROCKMANEXE2 20011016"` (`20` bytes, identical in US & JP).

use crate::{Element, Style, StyleType};

/// Size of an EXE2 save image in bytes (`0x02000000..0x02003A78`).
pub const IMAGE_SIZE: usize = 0x3A78;
/// Second SRAM mirror slot offset (`0x0E004000`).
pub const MIRROR_OFFSET: usize = 0x4000;
const CHECKSUM: usize = 0x114C;
const GAME_NAME: usize = 0x1198;
/// Exact 20-byte ASCII signature at `+0x1198` in both `AE2E` and `AE2J`.
pub const NAME: &[u8; 20] = b"ROCKMANEXE2 20011016";
/// Checksum addend (`0x08030CBC` US / `0x08030B08` JP).
pub const CHECKSUM_ADDEND: u32 = 0x16;

const FOLDERS: usize = 0x0AB0;
pub const FOLDERS_COUNT: usize = 3;
pub const FOLDER_SIZE: usize = 30;
const FOLDER_ENTRY_BYTES: usize = 4;
const FOLDER_BYTES: usize = FOLDER_SIZE * FOLDER_ENTRY_BYTES; // 0x78
const STYLE: usize = 0x0DC1;
const EQUIPPED_FOLDER: usize = 0x0DC2;
const EFFECTIVE_BUSTER: usize = 0x0DD4;
const REGULAR_MEMORY: usize = 0x0DD7;
const REGULAR_CHIP: usize = 0x0DDC;
const REGULAR_CHIPS: usize = 0x0DDD;
const HP: usize = 0x0DE0;
const EFFECTIVE_MAX_HP: usize = 0x0DE2;
const HP_MEMORY_ITEM: usize = 0x0EE0;
const OWNED_STYLES: usize = 0x0F00;
const OWNED_STYLES_LEN: usize = 26; // 0x80..=0x99
const RAW_BUSTER: usize = 0x1128;
const RAW_CUR_HP: usize = 0x1130;
const RAW_MAX_HP: usize = 0x1132;

/// A folder's chip entry: its table ID (`u16`) and code (`0`='A'..`25`='Z', `26`='*').
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FolderChip {
    pub id: u16,
    pub code: u8,
}

/// Compute the EXE2 save checksum over a `0x3A78`-byte image (`sum_bytes + 0x16`).
pub fn compute_checksum(image: &[u8]) -> u32 {
    let total: u32 = image[..IMAGE_SIZE].iter().map(|&b| b as u32).sum();
    let csum_bytes: u32 = image[CHECKSUM..CHECKSUM + 4].iter().map(|&b| b as u32).sum();
    total.wrapping_sub(csum_bytes).wrapping_add(CHECKSUM_ADDEND)
}

/// A verified EXE2 save image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Save {
    image: Vec<u8>,
}

impl Save {
    /// Read and verify an EXE2 `.sav` file: checks slot 0 (`0x0000..0x3A78`) and,
    /// if slot 0 fails and a second SRAM slot is present (`>= 0x7A78`), falls back
    /// to slot 1 (`0x4000..0x7A78`).
    pub fn read(file: &[u8]) -> Result<Save, String> {
        if file.len() < IMAGE_SIZE {
            return Err(format!(
                "{} bytes: no EXE2 save image (expected at least {IMAGE_SIZE:#x})",
                file.len()
            ));
        }
        match Self::read_slot(&file[..IMAGE_SIZE]) {
            Ok(s) => Ok(s),
            Err(first_err) => {
                if let Some(mirror) = file.get(MIRROR_OFFSET..MIRROR_OFFSET + IMAGE_SIZE)
                    && let Ok(s) = Self::read_slot(mirror)
                {
                    return Ok(s);
                }
                Err(first_err)
            }
        }
    }

    fn read_slot(slice: &[u8]) -> Result<Save, String> {
        let image = slice[..IMAGE_SIZE].to_vec();
        if &image[GAME_NAME..GAME_NAME + NAME.len()] != NAME {
            return Err("not an EXE2 save (its game's name isn't ROCKMANEXE2 20011016)".into());
        }
        let stored = u32::from_le_bytes(image[CHECKSUM..CHECKSUM + 4].try_into().unwrap());
        let expected = compute_checksum(&image);
        if stored != expected {
            return Err(format!("EXE2 save checksum {stored:#x} != expected {expected:#x}"));
        }
        Ok(Save { image })
    }

    /// Construct a [`Save`] from an already-extracted `0x3A78`-byte image
    /// (checks length and `"ROCKMANEXE2 20011016"` signature, skips checksum).
    pub fn from_image(file: &[u8]) -> Result<Save, String> {
        let check = |slice: &[u8]| -> Option<Save> {
            let image = slice.get(..IMAGE_SIZE)?.to_vec();
            (&image[GAME_NAME..GAME_NAME + NAME.len()] == NAME).then_some(Save { image })
        };
        if let Some(s) = check(file) {
            return Ok(s);
        }
        if let Some(mirror) = file.get(MIRROR_OFFSET..)
            && let Some(s) = check(mirror)
        {
            return Ok(s);
        }
        if file.len() < IMAGE_SIZE {
            return Err(format!(
                "{} bytes: no EXE2 save image (expected at least {IMAGE_SIZE:#x})",
                file.len()
            ));
        }
        Err("not an EXE2 save image (its game's name isn't ROCKMANEXE2 20011016)".into())
    }

    /// Raw `0x3A78`-byte save image.
    pub fn image(&self) -> &[u8] {
        &self.image
    }

    fn u16(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.image[at], self.image[at + 1]])
    }

    /// Raw active Style byte at `+0x0DC1`.
    pub fn style_byte(&self) -> u8 {
        self.image[STYLE]
    }

    /// Active Style unpacked into [`Style`].
    pub fn style(&self) -> Option<Style> {
        Style::unpack(self.style_byte())
    }

    /// All owned Styles recorded in `KeyItem[0x80..=0x99]` (`+0x0F00..=+0x0F19`).
    pub fn owned_styles(&self) -> Vec<Style> {
        let mut out = Vec::new();
        for idx in 0..OWNED_STYLES_LEN {
            let lvl = self.image[OWNED_STYLES + idx];
            if lvl == 0 {
                continue;
            }
            let raw_type = (idx / 5) as u8;
            let raw_elem = (idx % 5) as u8;
            let Some(kind) = StyleType::from_u8(raw_type) else { continue };
            let Some(element) = Element::from_u8(raw_elem) else { continue };
            let level = lvl.clamp(1, 3);
            out.push(Style { kind, element, level });
        }
        out
    }

    /// Equipped folder index (`0..=2`).
    pub fn equipped_folder(&self) -> usize {
        self.image[EQUIPPED_FOLDER] as usize
    }

    /// Folder `f`'s 30 chips (`+0x0AB0 + 0x78 * f`, 4 bytes per entry: `id: u16`, `code: u16`).
    pub fn folder(&self, f: usize) -> [Option<FolderChip>; FOLDER_SIZE] {
        assert!(f < FOLDERS_COUNT, "EXE2 has {FOLDERS_COUNT} folders, got {f}");
        let base = FOLDERS + FOLDER_BYTES * f;
        std::array::from_fn(|i| {
            let at = base + FOLDER_ENTRY_BYTES * i;
            let id = self.u16(at);
            let code = self.u16(at + 2);
            (id != 0 && code <= 26).then_some(FolderChip { id, code: code as u8 })
        })
    }

    /// Folder `f`'s Regular chip index (`+0x0DDD + f`, `0..=29`), or `None` if `0xFF`.
    pub fn folder_regular_chip(&self, f: usize) -> Option<usize> {
        if f >= FOLDERS_COUNT {
            return None;
        }
        let i = self.image[REGULAR_CHIPS + f] as usize;
        (i < FOLDER_SIZE).then_some(i)
    }

    /// Active folder's Regular chip index (`+0x0DDC`), or `None` if unset.
    pub fn regular_chip(&self) -> Option<usize> {
        let i = self.image[REGULAR_CHIP] as usize;
        (i < FOLDER_SIZE).then_some(i)
    }

    /// Regular memory capacity in MB (`+0x0DD7`, `4..=50`).
    pub fn regular_memory(&self) -> u8 {
        self.image[REGULAR_MEMORY].clamp(4, 50)
    }

    /// Current HP (`+0x0DE0`).
    pub fn hp(&self) -> u16 {
        self.u16(HP)
    }

    /// Effective MaxHP (`+0x0DE2`, halved when HubStyle is active).
    pub fn effective_max_hp(&self) -> u16 {
        self.u16(EFFECTIVE_MAX_HP)
    }

    /// Effective Buster levels stored at `+0x0DD4..=+0x0DD6` (`0..=9` attack, `0..=4` rapid/charge).
    pub fn effective_buster(&self) -> (u8, u8, u8) {
        (
            self.image[EFFECTIVE_BUSTER],
            self.image[EFFECTIVE_BUSTER + 1],
            self.image[EFFECTIVE_BUSTER + 2],
        )
    }

    /// Raw current HP before HubStyle halving (`+0x1130`).
    pub fn raw_hp(&self) -> u16 {
        self.u16(RAW_CUR_HP)
    }

    /// Raw MaxHP before HubStyle halving (`+0x1132`, falling back to `100 + 20 * HPMemory`).
    pub fn base_max_hp(&self) -> u16 {
        let raw = self.u16(RAW_MAX_HP);
        if (100..=1000).contains(&raw) {
            raw
        } else {
            (100 + 20 * self.hp_memory_count().min(45) as u16).clamp(100, 1000)
        }
    }

    /// Number of `HPMemory` items collected (`+0x0EE0`, `0..=45`).
    pub fn hp_memory_count(&self) -> u8 {
        self.image[HP_MEMORY_ITEM]
    }

    /// Raw Buster upgrade levels (`1..=5` each) from `+0x1128..=+0x112A` (`0..=4` stored).
    pub fn buster_levels(&self) -> (u8, u8, u8) {
        let lv = |off: usize| (self.image[off].min(4)) + 1;
        (lv(RAW_BUSTER), lv(RAW_BUSTER + 1), lv(RAW_BUSTER + 2))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_image() -> Vec<u8> {
        let mut img = vec![0u8; IMAGE_SIZE];
        img[0] = 0x3C;
        img[GAME_NAME..GAME_NAME + NAME.len()].copy_from_slice(NAME);
        let style = Style { kind: StyleType::Custom, element: Element::Aqua, level: 3 };
        img[STYLE] = style.pack();
        img[EQUIPPED_FOLDER] = 1;
        img[REGULAR_MEMORY] = 50;
        img[REGULAR_CHIP] = 1;
        img[REGULAR_CHIPS..REGULAR_CHIPS + 3].copy_from_slice(&[0xFF, 1, 0]);
        img[HP..HP + 2].copy_from_slice(&1000u16.to_le_bytes());
        img[EFFECTIVE_MAX_HP..EFFECTIVE_MAX_HP + 2].copy_from_slice(&1000u16.to_le_bytes());
        img[HP_MEMORY_ITEM] = 45;
        img[EFFECTIVE_BUSTER..EFFECTIVE_BUSTER + 3].copy_from_slice(&[4, 4, 4]);
        img[RAW_CUR_HP..RAW_CUR_HP + 2].copy_from_slice(&1000u16.to_le_bytes());
        img[RAW_MAX_HP..RAW_MAX_HP + 2].copy_from_slice(&1000u16.to_le_bytes());
        img[RAW_BUSTER..RAW_BUSTER + 3].copy_from_slice(&[4, 4, 4]); // 5/5/5
        img[OWNED_STYLES] = 1; // Normal
        img[OWNED_STYLES + 5 * 2 + 3] = 3; // AquaCustom V3
        img[OWNED_STYLES + 25] = 1; // HubStyle

        let f1 = FOLDERS + FOLDER_BYTES;
        img[f1..f1 + 4].copy_from_slice(&[1, 0, 0, 0]); // Cannon A
        img[f1 + 4..f1 + 8].copy_from_slice(&[144, 0, 26, 0]); // AreaGrab *
        img
    }

    fn signed(mut img: Vec<u8>) -> Vec<u8> {
        let csum = compute_checksum(&img);
        img[CHECKSUM..CHECKSUM + 4].copy_from_slice(&csum.to_le_bytes());
        img
    }

    #[test]
    fn save_reads_checksum_mirror_slot_and_all_fields() {
        let raw = signed(sample_image());
        let s = Save::read(&raw).unwrap();
        assert_eq!(s.style(), Some(Style { kind: StyleType::Custom, element: Element::Aqua, level: 3 }));
        assert_eq!(s.equipped_folder(), 1);
        assert_eq!((s.regular_chip(), s.folder_regular_chip(1)), (Some(1), Some(1)));
        assert_eq!((s.regular_memory(), s.raw_hp(), s.base_max_hp(), s.buster_levels()), (50, 1000, 1000, (5, 5, 5)));
        assert_eq!(s.owned_styles().len(), 3);
        assert_eq!(s.folder(1)[0], Some(FolderChip { id: 1, code: 0 }));
        assert_eq!(s.folder(1)[1], Some(FolderChip { id: 144, code: 26 }));

        // Corrupt slot 0 in a 64KB SRAM image, valid slot 1 at +0x4000: must recover from slot 1!
        let mut sram = vec![0xFFu8; 0x10000];
        sram[MIRROR_OFFSET..MIRROR_OFFSET + IMAGE_SIZE].copy_from_slice(&raw);
        let recovered = Save::read(&sram).unwrap();
        assert_eq!(recovered, s);
    }

    #[test]
    fn save_rejects_bad_checksum_name_or_size() {
        let mut bad = signed(sample_image());
        bad[0] ^= 1;
        assert!(Save::read(&bad).unwrap_err().contains("checksum"));

        let mut bad_name = sample_image();
        bad_name[GAME_NAME] = b'X';
        assert!(Save::read(&signed(bad_name)).unwrap_err().contains("name"));
        assert!(Save::read(&[0u8; 32]).is_err());
    }
}
