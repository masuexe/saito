//! A89J OBJ layers. See rockmanexe-reverse notes/battle-assets-animation.md.
//! The ROM supplies the tiles, palettes, animation scripts and Navi part lists.
use super::{palette, table, word};
use slint::{Image, Rgb8Pixel, Rgba8Pixel, SharedPixelBuffer};

mod effects;
pub(crate) use effects::{Effect, Effects};

// Screen crops (28,28) and (117,28). Fixed origins keep the feet aligned
// when a wider pose or an effect extends beyond the idle bounding box.
const WIDTH: usize = 96;
const HEIGHT: usize = 68;
type Pixels = SharedPixelBuffer<Rgba8Pixel>;
type Facings = [Image; 2];

fn canvas() -> Pixels {
    Pixels::new(WIDTH as u32, HEIGHT as u32)
}

fn facings(mut pixels: Pixels) -> Facings {
    let left = Image::from_rgba8(pixels.clone());
    for row in pixels.make_mut_slice().as_chunks_mut::<WIDTH>().0 {
        row.reverse();
    }
    [left, Image::from_rgba8(pixels)]
}

struct Bank<'a> {
    tiles: &'a [u8],
    chunk: usize,
    colors: [Rgb8Pixel; 16],
}

struct Part {
    x: i32,
    y: i32,
    shape: u8,
    size: u8,
    tile: usize,
    flip_x: bool,
    flip_y: bool,
}

impl<'a> Bank<'a> {
    // The 20-byte descriptor stores offsets relative to itself. The raw
    // upload puts a chunk at the start of each 32-tile OBJ row.
    fn read(record: &'a [u8], colors: Option<&[u8]>) -> Option<Self> {
        let copy = word(record, 8)?;
        let chunk = copy & 0xffff;
        let bytes = word(record, 4)?;
        if copy >> 16 != 0x21
            || !(32..=1024).contains(&chunk)
            || !chunk.is_multiple_of(32)
            || !(32..=0x4000).contains(&bytes)
            || !bytes.is_multiple_of(chunk)
        {
            return None;
        }
        let tiles = record.get(word(record, 0)?..)?.get(..bytes)?;
        let colors = match colors {
            Some(colors) => palette(colors)?,
            None => {
                let block = record.get(word(record, 12)?..)?.get(..word(record, 16)?)?;
                palette(block.get(12..)?)?
            }
        };
        Some(Self {
            tiles,
            chunk,
            colors,
        })
    }

    fn paint(&self, target: &mut Pixels, part: Part) -> Option<()> {
        const SIZES: [[(usize, usize); 4]; 3] = [
            [(8, 8), (16, 16), (32, 32), (64, 64)],
            [(16, 8), (32, 8), (32, 16), (64, 32)],
            [(8, 16), (8, 32), (16, 32), (32, 64)],
        ];
        let &(width, height) = SIZES.get(part.shape as usize)?.get(part.size as usize)?;
        let output = target.make_mut_slice();
        for y in 0..height {
            for x in 0..width {
                let tile = part.tile + y / 8 * 32 + x / 8;
                let column = tile % 32 * 32;
                if column >= self.chunk {
                    continue;
                }
                let offset = tile / 32 * self.chunk + column + y % 8 * 4 + x % 8 / 2;
                let Some(pair) = self.tiles.get(offset) else {
                    continue;
                };
                let index = (pair >> (4 * (x % 2))) & 15;
                if index == 0 {
                    continue;
                }
                let u = part.x + (if part.flip_x { width - x - 1 } else { x }) as i32;
                let v = part.y + (if part.flip_y { height - y - 1 } else { y }) as i32;
                if !(0..WIDTH as i32).contains(&u) || !(0..HEIGHT as i32).contains(&v) {
                    return None;
                }
                let c = self.colors[index as usize];
                output[v as usize * WIDTH + u as usize] = Rgba8Pixel::new(c.r, c.g, c.b, 255);
            }
        }
        Some(())
    }
}

struct Layout {
    scripts: usize,
    tokens: usize,
    token_count: usize,
    records: usize,
    record_count: usize,
}

impl Layout {
    fn token(&self, rom: &[u8], token: usize) -> Option<Facings> {
        let entry = self.tokens + token * 8;
        let parts = table(rom, entry)?;
        let count = *rom.get(entry + 4)? as usize;
        let index = *rom.get(entry + 5)? as usize;
        if !(1..=8).contains(&count) || index >= self.record_count {
            return None;
        }
        let bank = Bank::read(rom.get(self.records + index * 20..)?, None)?;
        let mut image = canvas();
        // Lower OAM indices win on overlap. Both Navis use the same
        // unmirrored origin (60,80), with signed 8.8 offsets.
        for p in parts.get(..count * 12)?.as_chunks::<12>().0.iter().rev() {
            bank.paint(
                &mut image,
                Part {
                    x: 32 + (i16::from_le_bytes([p[0], p[1]]) >> 8) as i32,
                    y: 52 + (i16::from_le_bytes([p[2], p[3]]) >> 8) as i32,
                    shape: p[4],
                    size: p[5],
                    tile: u16::from_le_bytes([p[6], p[7]]) as usize,
                    flip_x: false,
                    flip_y: false,
                },
            )?;
        }
        Some(facings(image))
    }
}

fn script(bytes: &[u8], tokens: usize) -> Option<Vec<u8>> {
    let mut frames = Vec::new();
    for pair in bytes.as_chunks::<2>().0.iter().take(256) {
        let (token, count) = (pair[0], pair[1]);
        if (token, count) == (0, 0xff) {
            return (!frames.is_empty()).then_some(frames);
        }
        if token as usize >= tokens || count == 0 || frames.len() + count as usize > 1024 {
            return None;
        }
        frames.extend(std::iter::repeat_n(token, count as usize));
    }
    None
}

pub(crate) struct Navi {
    poses: Vec<Facings>,
    pub(crate) scripts: Vec<Vec<u8>>,
}

impl Navi {
    pub(crate) fn read(rom: &[u8], id: u8) -> Option<Self> {
        use exegp_compat::Region;
        let layout = match (Region::from_rom(rom).ok()?, id) {
            (Region::Us, 200) => Layout {
                scripts: 0x42f06c,
                tokens: 0x431c9c,
                token_count: 37,
                records: 0x444c10,
                record_count: 32,
            },
            (Region::Us, 239) => Layout {
                scripts: 0x431af0,
                tokens: 0x4443c0,
                token_count: 30,
                records: 0x551360,
                record_count: 23,
            },
            (Region::Japan, 200) => Layout {
                scripts: 0x4406e4,
                tokens: 0x4436e4,
                token_count: 37,
                records: 0x4576e4,
                record_count: 32,
            },
            (Region::Japan, 239) => Layout {
                scripts: 0x443168,
                tokens: 0x455e08,
                token_count: 30,
                records: 0x563e34,
                record_count: 23,
            },
            _ => return None,
        };
        let poses = (0..layout.token_count)
            .map(|t| layout.token(rom, t))
            .collect::<Option<_>>()?;
        let scripts = (0..23)
            .map(|i| script(table(rom, layout.scripts + 4 * i)?, layout.token_count))
            .collect::<Option<_>>()?;
        Some(Self { poses, scripts })
    }

    pub(crate) fn pose(&self, token: u8, side: usize) -> Image {
        self.poses[token as usize][side].clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_scripts_and_descriptors_are_rejected() {
        for bytes in [&[1, 1][..], &[0, 0xff], &[1, 0, 0, 0xff], &[2, 1, 0, 0xff]] {
            assert!(script(bytes, 2).is_none());
        }
        assert_eq!(script(&[1, 2, 0, 1, 0, 255], 2).unwrap(), [1, 1, 0]);
        assert!(Navi::read(&[], 200).is_none());
        assert!(Navi::read(&vec![0xff; 0x800000], 239).is_none());
        assert!(Bank::read(&[0xff; 20], None).is_none());
    }

    #[test]
    #[ignore = "local A89J"]
    fn every_token_matches_the_independent_rom_decoder() {
        let rom = std::fs::read(std::env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        // CRC over the concatenated RGBA crops in token order, from
        // exegp_battle_assets_anim.py token_pixels. Includes the idle pose.
        for (id, side, count, expected) in [(200, 0, 37, 0x9a9fb69e), (239, 1, 30, 0xdd94496f)] {
            let navi = Navi::read(&rom, id).unwrap();
            assert_eq!(navi.poses.len(), count);
            let mut hash = crc32fast::Hasher::new();
            for pair in navi.poses {
                let pixels = pair[side].to_rgba8().unwrap();
                let mirror = pair[1 - side].to_rgba8().unwrap();
                for (a, b) in pixels
                    .as_slice()
                    .as_chunks::<WIDTH>()
                    .0
                    .iter()
                    .zip(mirror.as_slice().as_chunks::<WIDTH>().0.iter())
                {
                    assert!(a.iter().eq(b.iter().rev()));
                }
                hash.update(pixels.as_bytes());
            }
            assert_eq!(hash.finalize(), expected);
        }
        let mut bad = rom;
        let token = if &bad[0xac..0xb0] == b"A89E" {
            0x431c9c
        } else {
            0x4436e4
        };
        bad[token..token + 4].fill(0xff);
        assert!(Navi::read(&bad, 200).is_none());
        assert!(Navi::read(&bad, 239).is_some());
    }
}
