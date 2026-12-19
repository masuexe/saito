//! Rockman EXE 4.5 Real Operation (`BR4J`) SRAM save file reader.
//!
//! Verified against `BR4J`:
//! - Save image (`0x0804AA46` / `0x0804AAAC`): `0xC7A8` bytes copied between
//!   EWRAM `0x02000000` and SRAM `0x0E000000` (emulators commonly save 64 KiB
//!   SRAM or 64 KiB + 16-byte RTC footer; the image sits at offset 0).
//! - XOR mask (`0x08005C60` / `0x08005C78`): word at `0x3C84` stored plain;
//!   every other byte in `0..0xC7A8` is XORed with its low byte.
//! - Shift (`0x08005AB8` / `0x08005AF2`): word at `0x3C80`, multiple of 4 up
//!   to `0x3C`, shifting the `0x57B8`-byte region starting at `0x4AD0` and the
//!   `r10+0x40..0x9C` pointer table (`0x080059FC`).
//! - Verification (`0x0804AB4A` / `0x0804AB7C`): game name
//!   `"ROCKMANEXE4RO 040607"` at `[r10+0x44]+0x54` (`0x4BA8 + shift`), and
//!   checksum at `[r10+0x44]+0x34` (`0x4B88 + shift`) equal to the wrapping
//!   sum of all `0xC7A8` unmasked bytes (excluding the 4 checksum bytes) plus
//!   `0x38`.
//! - Unshifted layout (from `0x080059FC` added to `0x4AD0`):
//!   - Current navi ID (`0x08000CEC`): `[r10+0x40]+0x01` = `0x4AD1`
//!   - Per-navi inventory (`0x080302F8`): `[r10+0x54]+navi*0x30` = `0x61CC + navi*0x30`
//!     (`+0x21` HP Memory count, `+0x22` BusterUP count)
//!   - Per-navi folders (`0x0803F058`): `[r10+0x74]+navi*0x3C` = `0x7500 + navi*0x3C`
//!     (30 `u16` entries: low 9 bits chip ID, upper bits code; `0` = empty)
//!   - Per-navi `NaviStats` (`0x0800E334`): `[r10+0x78]+navi*0x40` = `0x8530 + navi*0x40`
//!     (`+0x05` attack, `+0x06` rapid, `+0x07` charge, `+0x30..+0x36` hp/max_hp/base_hp,
//!      `+0x38` R-button action slot, `+0x39` L-button action slot)

/// Number of bytes saved between `0x02000000` and `0x0E000000` (`0x0804AB18`).
pub const IMAGE_SIZE: usize = 0xC7A8;

/// Game signature stored at `[r10+0x44]+0x54` (`0x0804ABA0`, checked by `0x0804AB7C`).
pub const NAME: &[u8; 20] = b"ROCKMANEXE4RO 040607";

/// Number of navi slots in per-navi tables (`0..=22`; 13 and 14 are unused).
pub const NAVI_SLOTS: usize = 23;

/// Number of chips in each navi's folder (`0x3C` bytes = 30 halfwords).
pub const FOLDER_SIZE: usize = 30;

const SHIFT: usize = 0x3C80;
const MASK: usize = 0x3C84;
const SHIFTED_START: usize = 0x4AD0;
const SHIFTED_LEN: usize = 0x57B8;
const MAX_SHIFT: usize = 0x3C;

// Unshifted offsets derived from `0x080059FC` + `0x4AD0`:
const CURRENT_NAVI: usize = 0x4AD1; // [r10+0x40] + 0x01
const CHECKSUM: usize = 0x4B88; // [r10+0x44] + 0x34 (0x4B54 + 0x34)
const GAME_NAME: usize = 0x4BA8; // [r10+0x44] + 0x54 (0x4B54 + 0x54)
const INVENTORIES: usize = 0x61CC; // [r10+0x54]
const INVENTORY_STRIDE: usize = 0x30;
const ITEM_BUSTER_UP: usize = 0x22;
const FOLDERS: usize = 0x7500; // [r10+0x74]
const FOLDER_STRIDE: usize = 0x3C;
const NAVI_STATS: usize = 0x8530; // [r10+0x78]
const NAVI_STATS_STRIDE: usize = 0x40;

const CHECKSUM_ADD: u32 = 0x38;

/// One folder chip entry unpacked from a 16-bit folder slot (`SplitPackedChip`, `0x0801A908`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FolderChip {
    pub id: u16,
    pub code: u8,
}

/// Controller-3 R/L action slot byte (`NaviStats +0x38` / `+0x39`, `0x08023814`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionSlot {
    /// Slot 0: table `0x08023820` (Buster).
    Buster,
    /// Slot 1: table `0x0802387C` (Shield / secondary navi skill).
    Shield,
    /// Slot 2: table `0x080238D8` (Charged / primary navi skill).
    Charge,
}

impl ActionSlot {
    pub fn from_raw(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Buster),
            1 => Some(Self::Shield),
            2 => Some(Self::Charge),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Buster => "buster",
            Self::Shield => "shield",
            Self::Charge => "charge",
        }
    }
}

/// Compute the BR4J save checksum over an unmasked `IMAGE_SIZE` buffer at `shift` (`0x0804AB1C`).
pub fn compute_checksum(unmasked: &[u8], shift: usize) -> u32 {
    debug_assert!(unmasked.len() >= IMAGE_SIZE);
    let csum_at = CHECKSUM + shift;
    let sum: u32 = unmasked[..IMAGE_SIZE]
        .iter()
        .enumerate()
        .filter(|(i, _)| !(csum_at..csum_at + 4).contains(i))
        .map(|(_, &b)| u32::from(b))
        .sum();
    sum.wrapping_add(CHECKSUM_ADD)
}

/// A verified, unmasked, unshifted EXE4.5 save image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Save {
    image: Vec<u8>,
}

impl Save {
    /// Read and verify an EXE4.5 `.sav` file (raw `0xC7A8`, 64 KiB SRAM, or 64 KiB + 16-byte RTC).
    pub fn read(file: &[u8]) -> Result<Self, String> {
        let mut image = file
            .get(..IMAGE_SIZE)
            .ok_or_else(|| format!("{} bytes: no EXE4.5 save image", file.len()))?
            .to_vec();

        // Unmask (`0x08005C78`): XOR all bytes with low byte of word at 0x3C84, keeping the word plain.
        let mask_word = u32::from_le_bytes(image[MASK..MASK + 4].try_into().unwrap());
        let mask = mask_word as u8;
        for b in &mut image {
            *b ^= mask;
        }
        image[MASK..MASK + 4].copy_from_slice(&mask_word.to_le_bytes());

        let shift = u32::from_le_bytes(image[SHIFT..SHIFT + 4].try_into().unwrap()) as usize;
        if shift > MAX_SHIFT || shift % 4 != 0 {
            return Err(format!("shift {shift:#x}: not an EXE4.5 save"));
        }

        let name_at = GAME_NAME + shift;
        if &image[name_at..name_at + NAME.len()] != NAME {
            return Err("not an EXE4.5 save (game signature mismatch)".into());
        }

        let csum_at = CHECKSUM + shift;
        let stored = u32::from_le_bytes(image[csum_at..csum_at + 4].try_into().unwrap());
        let expected = compute_checksum(&image, shift);
        if stored != expected {
            return Err(format!("EXE4.5 checksum {stored:#x} does not match {expected:#x}"));
        }

        if shift != 0 {
            image.copy_within(SHIFTED_START + shift..SHIFTED_START + SHIFTED_LEN + shift, SHIFTED_START);
            image[SHIFTED_START + SHIFTED_LEN..SHIFTED_START + SHIFTED_LEN + shift].fill(0);
            image[SHIFT..SHIFT + 4].fill(0);
        }

        Ok(Self { image })
    }

    /// Read an unmasked, unshifted EXE4.5 EWRAM image (`0xC7A8` bytes).
    pub fn from_image(image: &[u8]) -> Result<Self, String> {
        let image = image
            .get(..IMAGE_SIZE)
            .ok_or_else(|| format!("{} bytes: no EXE4.5 save image", image.len()))?
            .to_vec();
        if image[SHIFT..SHIFT + 4] != [0; 4] {
            return Err("a shifted image: read the save file instead".into());
        }
        if &image[GAME_NAME..GAME_NAME + NAME.len()] != NAME {
            return Err("not an EXE4.5 save image (game signature mismatch)".into());
        }
        Ok(Self { image })
    }

    /// The unshifted save image (`0xC7A8` bytes).
    pub fn image(&self) -> &[u8] {
        &self.image
    }

    /// Currently operated navi index (`[r10+0x40]+1`, `0..=22`).
    pub fn current_navi(&self) -> u8 {
        self.image[CURRENT_NAVI]
    }

    /// Folder of navi `navi` (30 slots at `[r10+0x74] + navi * 0x3C`).
    pub fn folder(&self, navi: u8) -> Option<[Option<FolderChip>; FOLDER_SIZE]> {
        let idx = usize::from(navi);
        if idx >= NAVI_SLOTS {
            return None;
        }
        let base = FOLDERS + idx * FOLDER_STRIDE;
        Some(std::array::from_fn(|i| {
            let v = u16::from_le_bytes([self.image[base + 2 * i], self.image[base + 2 * i + 1]]);
            let id = v & 0x1FF;
            let code = (v >> 9) as u8;
            (id != 0).then_some(FolderChip { id, code })
        }))
    }

    /// Saved 0x40-byte `NaviStats` block for `navi` (`[r10+0x78] + navi * 0x40`).
    pub fn navi_stats(&self, navi: u8) -> Option<&[u8]> {
        let idx = usize::from(navi);
        if idx >= NAVI_SLOTS {
            return None;
        }
        let base = NAVI_STATS + idx * NAVI_STATS_STRIDE;
        Some(&self.image[base..base + NAVI_STATS_STRIDE])
    }

    /// Controller-3 R-button action slot (`NaviStats +0x38`).
    pub fn action_r(&self, navi: u8) -> Option<ActionSlot> {
        ActionSlot::from_raw(self.navi_stats(navi)?[0x38])
    }

    /// Controller-3 L-button action slot (`NaviStats +0x39`).
    pub fn action_l(&self, navi: u8) -> Option<ActionSlot> {
        ActionSlot::from_raw(self.navi_stats(navi)?[0x39])
    }

    /// Saved maximum HP for `navi` (`NaviStats +0x32`).
    pub fn max_hp(&self, navi: u8) -> Option<u16> {
        let stats = self.navi_stats(navi)?;
        Some(u16::from_le_bytes([stats[0x32], stats[0x33]]))
    }

    /// Saved BusterUP inventory count for `navi` (`[r10+0x54] + navi * 0x30 + 0x22`),
    /// which `RefreshBusterAttack` (`0x080305C0`) copies into `NaviStats +0x05`.
    pub fn buster_ups(&self, navi: u8) -> Option<u8> {
        let idx = usize::from(navi);
        if idx >= NAVI_SLOTS {
            return None;
        }
        Some(self.image[INVENTORIES + idx * INVENTORY_STRIDE + ITEM_BUSTER_UP])
    }

    /// Saved buster attack level (`NaviStats +0x05`).
    pub fn buster_attack(&self, navi: u8) -> Option<u8> {
        Some(self.navi_stats(navi)?[0x05])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_image() -> Vec<u8> {
        let mut img = vec![0u8; IMAGE_SIZE];
        img[GAME_NAME..GAME_NAME + NAME.len()].copy_from_slice(NAME);
        img[CURRENT_NAVI] = 7; // ProtoMan
        let folder = FOLDERS + 7 * FOLDER_STRIDE;
        img[folder..folder + 2].copy_from_slice(&55u16.to_le_bytes()); // VarSwrd A
        img[folder + 2..folder + 4].copy_from_slice(&302u16.to_le_bytes()); // DeltaRay A
        let stats = NAVI_STATS + 7 * NAVI_STATS_STRIDE;
        img[stats + 0x05] = 2;
        img[stats + 0x23] = 7;
        img[stats + 0x30..stats + 0x32].copy_from_slice(&1000u16.to_le_bytes());
        img[stats + 0x32..stats + 0x34].copy_from_slice(&1000u16.to_le_bytes());
        img[stats + 0x34..stats + 0x36].copy_from_slice(&1000u16.to_le_bytes());
        img[stats + 0x38] = 1; // Shield
        img[stats + 0x39] = 2; // Charge
        img[INVENTORIES + 7 * INVENTORY_STRIDE + ITEM_BUSTER_UP] = 2;
        img
    }

    fn encode_save(mut img: Vec<u8>, shift: usize, mask: u8, total_len: usize) -> Vec<u8> {
        if shift != 0 {
            img.copy_within(SHIFTED_START..SHIFTED_START + SHIFTED_LEN, SHIFTED_START + shift);
            img[SHIFTED_START..SHIFTED_START + shift].fill(0);
        }
        img[SHIFT..SHIFT + 4].copy_from_slice(&(shift as u32).to_le_bytes());
        let mask_word = [mask, 0x7C, 0xB2, 0x5F];
        img[MASK..MASK + 4].copy_from_slice(&mask_word);
        let csum_at = CHECKSUM + shift;
        img[csum_at..csum_at + 4].fill(0);
        let csum = compute_checksum(&img, shift);
        img[csum_at..csum_at + 4].copy_from_slice(&csum.to_le_bytes());
        for b in &mut img {
            *b ^= mask;
        }
        img[MASK..MASK + 4].copy_from_slice(&mask_word);
        img.resize(total_len, 0xFF);
        img
    }

    #[test]
    fn reads_masked_shifted_and_rtc_padded_saves() {
        for (shift, mask, total_len) in [
            (0x00, 0x4D, IMAGE_SIZE),
            (0x00, 0x4D, 0x10000),
            (0x00, 0x4D, 0x10010),
            (0x1C, 0xA5, 0x10010),
            (0x3C, 0x00, 0x10000),
        ] {
            let raw = encode_save(sample_image(), shift, mask, total_len);
            let save = Save::read(&raw).unwrap();
            assert_eq!(save.current_navi(), 7);
            assert_eq!(save.action_r(7), Some(ActionSlot::Shield));
            assert_eq!(save.action_l(7), Some(ActionSlot::Charge));
            assert_eq!(save.max_hp(7), Some(1000));
            assert_eq!(save.buster_ups(7), Some(2));
            assert_eq!(save.buster_attack(7), Some(2));
            let folder = save.folder(7).unwrap();
            assert_eq!(folder[0], Some(FolderChip { id: 55, code: 0 }));
            assert_eq!(folder[1], Some(FolderChip { id: 302, code: 0 }));
            assert!(folder[2..].iter().all(Option::is_none));
        }
    }

    #[test]
    fn rejects_bad_checksum_signature_shift_and_short_files() {
        assert!(Save::read(&[0u8; IMAGE_SIZE - 1]).is_err());

        let mut bad_csum = encode_save(sample_image(), 0, 0x4D, 0x10000);
        bad_csum[0] ^= 1;
        assert!(Save::read(&bad_csum).unwrap_err().contains("checksum"));

        let mut bad_name_img = sample_image();
        bad_name_img[GAME_NAME] = b'X';
        let bad_name = encode_save(bad_name_img, 0, 0x4D, 0x10000);
        assert!(Save::read(&bad_name).unwrap_err().contains("signature"));

        let mut bad_shift = encode_save(sample_image(), 0, 0x00, 0x10000);
        bad_shift[SHIFT..SHIFT + 4].copy_from_slice(&0x40u32.to_le_bytes());
        assert!(Save::read(&bad_shift).unwrap_err().contains("shift"));
    }
}
