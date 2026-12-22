//! R4-S01 idle OBJ layer, record 0. See rockmanexe-reverse
//! docs/exegp/notes/battle-assets.md. Screen origins are (37,36) and (164,36).
use super::{palette, word};
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

// Local x, y, width, height, tile relative to this actor's OBJ bank.
// Equal priority: smaller OAM indices win.
type Piece = (usize, usize, usize, usize, usize);
const LEFT: [Piece; 5] = [
    (16, 8, 8, 8, 0xc3),
    (0, 40, 8, 8, 0xc2),
    (24, 0, 16, 16, 0xc0),
    (8, 16, 32, 32, 0),
    (5, 36, 32, 16, 0x80),
];
const RIGHT: [Piece; 5] = [
    (3, 33, 32, 16, 0x44),
    (32, 40, 8, 8, 0x84),
    (0, 32, 32, 16, 4),
    (0, 0, 32, 32, 0),
    (1, 34, 32, 16, 0x80),
];

/// Display both facings in the editor. The mirrored facing is a UI transform.
pub(crate) fn idle(rom: &[u8], id: u8) -> Option<[Image; 2]> {
    let (at, bytes, chunk, pieces, flip) = match id {
        200 => (0x4576e4, 0x400, 0x80, LEFT, false),
        239 => (0x563e34, 0x600, 0x100, RIGHT, true),
        _ => return None,
    };
    let record = rom.get(at..)?;
    // Only raw, direct copies with a 32-tile destination stride are verified.
    if word(record, 4)? != bytes
        || word(record, 8)? != (0x21 << 16 | chunk)
        || word(record, 16)? < 12 + 32
    {
        return None;
    }
    let tiles = record.get(word(record, 0)?..)?.get(..bytes)?;
    let block = record.get(word(record, 12)?..)?.get(..word(record, 16)?)?;
    let colors = palette(block.get(12..)?)?;
    let mut image = SharedPixelBuffer::<Rgba8Pixel>::new(40, 56);
    let pixels = image.make_mut_slice();
    for (x, y, w, h, base) in pieces.into_iter().rev() {
        for v in 0..h {
            for u in 0..w {
                let sx = if flip { w - 1 - u } else { u };
                let tile = base + sx / 8 + v / 8 * 32;
                let offset = tile / 32 * chunk + tile % 32 * 32;
                let pair = tiles.get(offset + v % 8 * 4 + sx % 8 / 2)?;
                let index = (pair >> (4 * (sx % 2))) & 15;
                if index != 0 {
                    let c = colors[usize::from(index)];
                    pixels[(y + v) * 40 + x + u] = Rgba8Pixel::new(c.r, c.g, c.b, 255);
                }
            }
        }
    }
    let original = Image::from_rgba8(image.clone());
    for row in image.make_mut_slice().as_chunks_mut::<40>().0 {
        row.reverse();
    }
    let mirror = Image::from_rgba8(image);
    Some(if flip {
        [mirror, original]
    } else {
        [original, mirror]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_bad_idle_descriptor() {
        assert!(idle(&[], 200).is_none());
        assert!(idle(&vec![0xff; 0x800000], 239).is_none());
        let mut rom = vec![0; 0x4576e4 + 20];
        let table = &mut rom[0x4576e4..];
        for (i, field) in [u32::MAX, 0x400, 0x210080, 0x674, 0x100].iter().enumerate() {
            table[i * 4..i * 4 + 4].copy_from_slice(&field.to_le_bytes());
        }
        assert!(idle(&rom, 200).is_none());
    }

    #[test]
    #[ignore = "local A89J"]
    fn matches_reference_rgba_crops() {
        let rom = std::fs::read(std::env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        // CRCs of 40x56 crops of exegp_battle_assets_decode.py draw(id, 0, rom).
        for (id, opaque, crc) in [(200, 737, 0x6cad8bcc), (239, 769, 0x88e5768e)] {
            let pair = idle(&rom, id).unwrap();
            let pixels = pair[usize::from(id == 239)].to_rgba8().unwrap();
            let mirrored = pair[usize::from(id == 200)].to_rgba8().unwrap();
            for (a, b) in pixels
                .as_slice()
                .as_chunks::<40>()
                .0
                .iter()
                .zip(mirrored.as_slice().as_chunks::<40>().0.iter())
            {
                assert!(a.iter().eq(b.iter().rev()));
            }
            assert_eq!(
                pixels.as_slice().iter().filter(|p| p.a == 255).count(),
                opaque
            );
            assert_eq!(crc32fast::hash(pixels.as_bytes()), crc);
        }
        assert!(idle(&rom, 201).is_none());
    }
}
