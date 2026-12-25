//! GP artwork layout from Trill's BCC dataview (see README).
//! Images stay in memory and are optional, independent of deck validation.
mod sprites;
use slint::{Image, Rgb8Pixel, Rgba8Pixel, SharedPixelBuffer};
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

/// Decode one of the 7 battle stage floor strips (`0..=6`: Normal, Lava, Ice,
/// Grass, Aluminum, Hole, Poison) as a 240x32 RGBA image (index 0 transparent).
pub fn stage_floor(rom: &[u8], stage: u8) -> Option<Image> {
    if stage > 6 {
        return None;
    }
    let (desc_tbl, map_tbl) = match exegp_compat::Region::from_rom(rom).ok()? {
        exegp_compat::Region::Japan => (0x32bb80, 0x333b80),
        exegp_compat::Region::Us => (0x329430, 0x32afdc),
    };
    let idx = usize::from(stage);
    let desc = desc_tbl + idx * 20;
    let t_off = word(rom, desc)?;
    let t_len = word(rom, desc + 4)?;
    let p_off = word(rom, desc + 12)?;
    let p_len = word(rom, desc + 16)?;
    if t_len == 0 || !t_len.is_multiple_of(32) || p_len < 32 {
        return None;
    }
    let tiles = rom.get(desc.checked_add(t_off)?..)?.get(..t_len)?;
    let colors = palette(rom.get(desc.checked_add(12)?.checked_add(p_off)?..)?)?;
    let map_slot = map_tbl + idx * 4;
    let map_base = map_slot.checked_add(word(rom, map_slot)?)?;
    let hdr = rom.get(map_base..map_base + 8)?;
    let cols = usize::from(u16::from_le_bytes([hdr[4], hdr[5]]));
    let rows = usize::from(u16::from_le_bytes([hdr[6], hdr[7]]));
    if cols != 30 || rows != 4 {
        return None;
    }
    let entries = rom.get(map_base + 8..map_base + 8 + cols * rows * 2)?;
    let width = cols * 8;
    let height = rows * 8;
    let mut pixels = SharedPixelBuffer::<Rgba8Pixel>::new(width as u32, height as u32);
    let out = pixels.make_mut_slice();
    for (i, pair) in entries.as_chunks::<2>().0.iter().enumerate() {
        let entry = u16::from_le_bytes(*pair);
        let tile_idx = usize::from(entry & 0x3ff);
        let hflip = (entry & 0x400) != 0;
        let vflip = (entry & 0x800) != 0;
        let Some(tile) = tiles.get(tile_idx * 32..tile_idx * 32 + 32) else {
            continue;
        };
        let tx = (i % cols) * 8;
        let ty = (i / cols) * 8;
        for y in 0..8 {
            let sy = if vflip { 7 - y } else { y };
            for x in 0..8 {
                let sx = if hflip { 7 - x } else { x };
                let byte = tile[sy * 4 + sx / 2];
                let ci = usize::from((byte >> ((sx % 2) * 4)) & 15);
                if ci == 0 {
                    continue;
                }
                let c = colors[ci];
                out[(ty + y) * width + (tx + x)] = Rgba8Pixel::new(c.r, c.g, c.b, 255);
            }
        }
    }
    Some(Image::from_rgba8(pixels))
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

    #[test]
    #[ignore = "local GP ROM"]
    fn all_seven_stage_floors_decode_on_both_regions() {
        for var in ["SAITO_EXEGP_ROM", "SAITO_EXEGP_US_ROM"] {
            let Some(path) = std::env::var_os(var) else {
                continue;
            };
            let rom = std::fs::read(path).unwrap();
            for stage in 0..=6 {
                let img = stage_floor(&rom, stage).expect("valid stage floor strip");
                assert_eq!(img.size().to_tuple(), (240, 32), "{var} stage {stage}");
            }
            assert!(stage_floor(&rom, 7).is_none());
        }
    }
}
