//! Nintendo DS ARM9 overlays. Different overlay IDs can share a load
//! address, so a recipe gets the bytes and base of each image separately.

use super::NitroFs;

/// Each decoded image must fit into the DS's main memory.
const MAX_IMAGE: usize = 4 * 1024 * 1024;

fn word(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(offset..)?.get(..4)?.try_into().ok()?))
}

impl NitroFs<'_> {
    /// Decompress one ARM9 overlay and return its bytes and RAM load address.
    pub fn overlay(&self, id: u32) -> Option<(Vec<u8>, u32)> {
        let offset = word(self.rom, 0x50)? as usize;
        let len = word(self.rom, 0x54)? as usize;
        let table = self.rom.get(offset..)?.get(..len)?;
        let entry = table.get((id as usize).checked_mul(32)?..)?.get(..32)?;
        if word(entry, 0)? != id {
            return None;
        }
        let base = word(entry, 4)?;
        let size = word(entry, 8)? as usize;
        if size > MAX_IMAGE || base.checked_add(size as u32).is_none() {
            return None;
        }
        let file = self.read_fat_entry(word(entry, 24)? as usize)?;
        let flags = word(entry, 28)?;
        let data = if flags & 0x0100_0000 != 0 {
            let compressed = (flags & 0x00ff_ffff) as usize;
            blz(file.get(..compressed)?)?
        } else {
            file.get(..size)?.to_vec()
        };
        (data.len() == size).then_some((data, base))
    }
}

/// Nitro SDK backward LZ. The last two words give the encoded extent,
/// footer length (including padding), and how many bytes the image grows.
/// The uncompressed prefix is common in the ARM9 executable.
pub(crate) fn blz(data: &[u8]) -> Option<Vec<u8>> {
    let info = word(data, data.len().checked_sub(8)?)?;
    let footer = (info >> 24) as usize;
    let start = data.len().checked_sub((info & 0x00ff_ffff) as usize)?;
    let size = data.len().checked_add(word(data, data.len() - 4)? as usize)?;
    if footer < 8 || size > MAX_IMAGE {
        return None;
    }
    let mut input = data.get(start..data.len().checked_sub(footer)?)?.iter().rev().copied();
    let mut out = vec![0; size];
    out[..start].copy_from_slice(&data[..start]);
    let mut dest = size;
    while dest > start {
        let flags = input.next()?;
        for bit in 0..8 {
            if dest == start {
                break;
            }
            if flags & (0x80 >> bit) == 0 {
                dest -= 1;
                out[dest] = input.next()?;
            } else {
                let token = u16::from_be_bytes([input.next()?, input.next()?]) as usize;
                let len = (token >> 12) + 3;
                let distance = (token & 0x0fff) + 3;
                if len > dest - start || distance > size - dest {
                    return None;
                }
                for _ in 0..len {
                    dest -= 1;
                    out[dest] = out[dest + distance];
                }
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Three literals followed by a 15-byte reference at distance three.
    const BLOCK: &[u8] = &[0, 0xC0, b'a', b'b', b'c', 0x10, 14, 0, 0, 8, 4, 0, 0, 0];

    #[test]
    fn decode_from_the_end_preserving_the_prefix_and_overlapping_copies() {
        let data = [b"xyz".as_slice(), BLOCK].concat();
        assert_eq!(blz(&data).unwrap(), b"xyzabcabcabcabcabcabc");
        for n in 0..BLOCK.len() {
            assert!(blz(&BLOCK[..n]).is_none());
        }
        for (at, wrong) in [(0, 1), (1, 0xF0), (5, 0x80), (6, 20), (9, 7), (9, 15), (13, 255)] {
            let mut block = BLOCK.to_vec();
            block[at] = wrong;
            assert!(blz(&block).is_none(), "byte {at}");
        }
    }

    #[test]
    fn overlay_id_selects_the_fat_entry_even_for_shared_addresses() {
        let mut rom = vec![0; 0x400];
        rom[12..16].copy_from_slice(b"TEST");
        let put = |r: &mut [u8], offset: usize, n: u32| r[offset..offset + 4].copy_from_slice(&n.to_le_bytes());
        for (offset, n) in [
            (0x20, 0x200), (0x2c, 0x10), (0x40, 0x220), (0x44, 8), (0x48, 0x230), (0x4c, 16), (0x50, 0x240), (0x54, 64),
            (0x230, 0x300), (0x234, 0x30e), (0x238, 0x310), (0x23c, 0x314),
            (0x244, 0x0200_0000), (0x248, 4), (0x258, 1),
            (0x260, 1), (0x264, 0x0200_0000), (0x268, 18), (0x278, 0), (0x27c, 0x0100_000e),
        ] {
            put(&mut rom, offset, n);
        }
        rom[0x300..0x30e].copy_from_slice(BLOCK);
        rom[0x310..0x314].copy_from_slice(b"test");
        let fs = NitroFs::for_recipe(&rom).unwrap();
        assert_eq!(fs.overlay(0).unwrap(), (b"test".to_vec(), 0x0200_0000));
        assert_eq!(fs.overlay(1).unwrap(), (b"abc".repeat(6), 0x0200_0000));
        assert!(fs.overlay(2).is_none());
        assert!(fs.overlay(u32::MAX).is_none());
        for (at, n) in [(0x234, 0x1000), (0x268, 7), (0x278, 2), (0x260, 0), (0x50, u32::MAX), (0x27c, 0x01ff_ffff)] {
            let mut damaged = rom.clone();
            put(&mut damaged, at, n);
            assert!(NitroFs::for_recipe(&damaged).unwrap().overlay(1).is_none(), "{at:x}");
        }
    }
}
