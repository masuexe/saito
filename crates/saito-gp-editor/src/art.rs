//! GP artwork layout from Trill's BCC dataview (see README).
//! Images stay in memory and are optional, independent of deck validation.
mod sprites;
use slint::{Image, Rgb8Pixel, SharedPixelBuffer};
pub(crate) use sprites::{Effect, Effects, Navi};

fn word(bytes: &[u8], at: usize) -> Option<usize> {
    let data = bytes.get(at..)?.first_chunk::<4>()?;
    Some(u32::from_le_bytes(*data) as usize)
}

fn table(rom: &[u8], pointer: usize) -> Option<&[u8]> {
    rom.get(word(rom, pointer)?.checked_sub(0x0800_0000)?..)
}

fn palette(palette: &[u8]) -> Option<[Rgb8Pixel; 16]> {
    let colors = palette.first_chunk::<32>()?;
    let palette: [Rgb8Pixel; 16] = std::array::from_fn(|i| {
        let value = u16::from_le_bytes([colors[i * 2], colors[i * 2 + 1]]);
        let channel = |v: u16| {
            let v = (v & 31) as u8;
            (v << 3) | (v >> 2)
        };
        Rgb8Pixel::new(channel(value), channel(value >> 5), channel(value >> 10))
    });
    Some(palette)
}

// Tiles are 8x8, low nibble first. Both the framed icons and the artwork
// use the entire 16-colour palette.
fn draw(palette_bytes: &[u8], tiles: &[u8], columns: usize) -> Option<Image> {
    let palette = palette(palette_bytes)?;
    let width = columns * 8;
    let mut pixels =
        SharedPixelBuffer::<Rgb8Pixel>::new(width as u32, (tiles.len() * 2 / width) as u32);
    for (i, pixel) in pixels.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (i % width, i / width);
        let tile = (y / 8) * columns + x / 8;
        let pair = tiles[tile * 32 + (y % 8) * 4 + (x % 8) / 2];
        *pixel = palette[usize::from((pair >> ((x % 2) * 4)) & 15)];
    }
    Some(Image::from_rgb8(pixels))
}

pub fn icon(rom: &[u8], id: u8) -> Option<Image> {
    let (map_ptr, sheet_ptr) = match exegp_compat::Region::from_rom(rom).ok()? {
        exegp_compat::Region::Japan => (0x1ca764, 0x1cb3b8),
        exegp_compat::Region::Us => (0x170edc, 0x1720bc),
    };
    let map = table(rom, map_ptr)?
        .get(usize::from(id) * 8..)?
        .first_chunk::<8>()?;
    let start = word(rom, sheet_ptr)?.checked_sub(0x0800_0000)?;
    let palette = rom.get(start.checked_sub(160)?..start)?;
    let sheet = rom.get(start..)?;
    let mut tiles = [0; 128];
    for (pair, tile) in map
        .as_chunks::<2>()
        .0
        .iter()
        .zip(tiles.as_chunks_mut::<32>().0)
    {
        let index = u16::from_le_bytes(*pair);
        if index > 1023 {
            return None;
        }
        let at = usize::from(index) * 32;
        tile.copy_from_slice(sheet.get(at..at + 32)?);
    }
    draw(palette, &tiles, 2)
}

pub fn artwork(rom: &[u8], id: u8) -> Option<Image> {
    let region = exegp_compat::Region::from_rom(rom).ok()?;
    let artwork_ptr = match region {
        exegp_compat::Region::Japan => 0x2321c,
        exegp_compat::Region::Us => 0x7c88,
    };
    let stats = rom
        .get(region.chip_data_offset() + usize::from(id) * 16..)?
        .first_chunk::<16>()?;
    let record = table(rom, artwork_ptr)?.get(usize::from(stats[14]) * 20..)?;
    let variant = usize::from(stats[15]) * 32;
    if word(record, 4)? != 56 * 32 || word(record, 16)? < variant + 32 {
        return None;
    }
    // The two offsets are relative to the respective fields.
    let tiles = record.get(word(record, 0)?..)?.first_chunk::<1792>()?;
    let field = record.get(12..)?;
    let palette = field.get(word(field, 0)?..)?.get(variant..)?;
    draw(palette, tiles, 8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_missing_tables_and_out_of_range_offsets() {
        for rom in [vec![], vec![0xff; 0x800000]] {
            assert!(icon(&rom, 200).is_none());
            assert!(artwork(&rom, 200).is_none());
        }
    }

    #[test]
    fn tile_order_and_rgb555() {
        let mut palette = [0; 32];
        palette[2..6].copy_from_slice(&[31, 0, 0, 124]);
        let mut tiles = [0; 128];
        tiles[0] = 0x21;
        tiles[32] = 0x12;
        tiles[64] = 0x11;
        let image = draw(&palette, &tiles, 2).unwrap().to_rgb8().unwrap();
        let pixels = image.as_slice();
        assert_eq!(pixels[0], Rgb8Pixel::new(255, 0, 0));
        assert_eq!(pixels[1], Rgb8Pixel::new(0, 0, 255));
        assert_eq!(pixels[8], pixels[1]);
        assert_eq!(pixels[8 * 16], pixels[0]);
    }

    #[test]
    #[ignore = "local A89J"]
    fn all_catalog_images() {
        let rom = std::fs::read(std::env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        for chip in exegp_compat::Catalog::read(&rom).unwrap().entries() {
            assert_eq!(icon(&rom, chip.id).unwrap().size().to_tuple(), (16, 16));
            assert_eq!(artwork(&rom, chip.id).unwrap().size().to_tuple(), (64, 56));
        }
    }
}
