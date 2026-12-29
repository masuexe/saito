use crate::{Game, ScratchPad, inflate};
use std::num::NonZeroU64;

/// A static sprite sheet. Pixel values address the original palette so
/// battle effects can change colours without mutating the index plane.
#[derive(Debug)]
pub struct IndexedImage {
    width: u16,
    height: u16,
    indices: Vec<u8>,
    palette: Vec<[u8; 4]>,
    transparent: Option<u8>,
}

impl IndexedImage {
    pub fn dimensions(&self) -> (u16, u16) {
        (self.width, self.height)
    }
    pub fn indices(&self) -> &[u8] {
        &self.indices
    }
    pub fn palette(&self) -> &[[u8; 4]] {
        &self.palette
    }
    pub fn transparent(&self) -> Option<u8> {
        self.transparent
    }

    pub fn pixels(&self) -> impl ExactSizeIterator<Item = [u8; 4]> + '_ {
        self.indices.iter().map(|&id| self.palette[id as usize])
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.last() != Some(&0x3b) {
            return None;
        }
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::Indexed);
        options.check_frame_consistency(true);
        // LoN 3/16 decodes to a full raster but fails strict LZW end-code
        // checking. Keep the decoder default and check dimensions and indices.
        options.set_memory_limit(gif::MemoryLimit::Bytes(NonZeroU64::new(256 * 256)?));
        let mut reader = options.read_info(bytes).ok()?;
        let (width, height) = (reader.width(), reader.height());
        if !(1..=256).contains(&width) || !(1..=256).contains(&height) {
            return None;
        }
        let frame = reader.read_next_frame().ok()??;
        if frame.left != 0 || frame.top != 0 || frame.width != width || frame.height != height {
            return None;
        }
        let transparent = frame.transparent;
        let indices = frame.buffer.to_vec();
        let mut palette: Vec<_> = reader
            .palette()
            .ok()?
            .as_chunks::<3>()
            .0
            .iter()
            .map(|c| [c[0], c[1], c[2], 255])
            .collect();
        if let Some(key) = transparent {
            palette.get_mut(key as usize)?[3] = 0;
        }
        if indices.len() != width as usize * height as usize
            || indices.iter().any(|&v| v as usize >= palette.len())
            || reader.next_frame_info().ok()?.is_some()
        {
            return None;
        }
        Some(Self {
            width,
            height,
            indices,
            palette,
            transparent,
        })
    }
}

pub struct ImageBank {
    game: Game,
    groups: [Vec<IndexedImage>; 3],
    pub(crate) forms: Option<[[[u8; 3]; 16]; 7]>,
}

impl ImageBank {
    pub fn read(sp: &ScratchPad<'_>) -> Result<Self, String> {
        let packs = sp
            .image_packs()
            .ok_or("invalid ScratchPad image directory")?;
        let mut groups = std::array::from_fn(|_| Vec::new());
        for (i, (&pack, count)) in packs.iter().zip(sp.game().image_counts()).enumerate() {
            let group = i + 1;
            let unpacked;
            let data = if pack.starts_with(b"PK\x03\x04") {
                unpacked = inflate(pack, 256 * 1024)
                    .ok_or_else(|| format!("invalid image archive {group}"))?;
                unpacked.as_slice()
            } else {
                pack
            };
            let (table, mut rest) = data
                .split_at_checked(count * 4)
                .ok_or_else(|| format!("short image table {group}"))?;
            for (slot, size) in table.as_chunks::<4>().0.iter().enumerate() {
                let n = u32::from_be_bytes(*size) as usize;
                let (gif, tail) = rest
                    .split_at_checked(n)
                    .ok_or_else(|| format!("truncated image {group}/{slot}"))?;
                groups[i].push(
                    IndexedImage::decode(gif)
                        .ok_or_else(|| format!("invalid image {group}/{slot}"))?,
                );
                rest = tail;
            }
            if !rest.is_empty() {
                return Err(format!("trailing data in image pack {group}"));
            }
        }
        Ok(Self {
            game: sp.game(),
            groups,
            forms: Self::form_palettes(sp),
        })
    }

    // LoN PalSet(0, zoku) replaces only sheet zero's RGB values.
    // A missing optional palette must not disable the original GIFs.
    fn form_palettes(sp: &ScratchPad<'_>) -> Option<[[[u8; 3]; 16]; 7]> {
        if sp.game() != Game::Lon {
            return None;
        }
        let bytes = inflate(sp.entry(4)?, 128 * 1024)?;
        let (sizes, mut data) = bytes.split_at_checked(91 * 4)?;
        let mut forms = [[[0; 3]; 16]; 7];
        for (form, size) in forms.iter_mut().zip(sizes.as_chunks::<4>().0) {
            if u32::from_be_bytes(*size) != 48 {
                return None;
            }
            let (rgb, rest) = data.split_at_checked(48)?;
            form.copy_from_slice(rgb.as_chunks::<3>().0);
            data = rest;
        }
        Some(forms)
    }

    pub fn game(&self) -> Game {
        self.game
    }

    /// Original ScratchPad TOC index (1–3), then zero-based slot.
    pub fn group(&self, entry: usize) -> Option<&[IndexedImage]> {
        self.groups.get(entry.checked_sub(1)?).map(Vec::as_slice)
    }
}
