//! Read-only access to PoN and LoN media. All offsets are payload-relative.
//! No header, scenario or player save data is copied into a decoded bank.
use std::io::Read;

pub mod animation;
mod images;
pub mod lon;
pub mod pon;
pub use images::{ImageBank, IndexedImage};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Game {
    Pon,
    Lon,
}

impl Game {
    pub fn id(self) -> &'static str {
        match self {
            Self::Pon => "exepon",
            Self::Lon => "exelon",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pon => "EXEPoN",
            Self::Lon => "EXELoN",
        }
    }

    pub fn payload_len(self) -> usize {
        match self {
            Self::Pon => 511_900,
            Self::Lon => 512_000,
        }
    }

    pub fn audio_count(self) -> usize {
        match self {
            Self::Pon => 30,
            Self::Lon => 28,
        }
    }

    pub fn image_counts(self) -> [usize; 3] {
        match self {
            Self::Pon => [42, 16, 22],
            Self::Lon => [56, 14, 24],
        }
    }
}

const AUDIO: usize = 420_624;

pub struct ScratchPad<'a> {
    game: Game,
    payload: &'a [u8],
}

impl<'a> ScratchPad<'a> {
    /// Recognise the two supported layouts. Validate each media directory
    /// independently, so a missing image never disables an intact music pack.
    pub fn open(bytes: &'a [u8]) -> Result<Self, &'static str> {
        for game in [Game::Pon, Game::Lon] {
            if let Some(header @ (0 | 64)) = bytes.len().checked_sub(game.payload_len()) {
                return Ok(Self {
                    game,
                    payload: &bytes[header..],
                });
            }
        }
        Err("unexpected ScratchPad size")
    }

    pub fn game(&self) -> Game {
        self.game
    }

    pub fn audio_bundle(&self) -> Result<Vec<u8>, &'static str> {
        inflate(&self.payload[AUDIO..], 128 * 1024).ok_or("invalid ScratchPad audio archive")
    }

    // Only the consecutive resource directory. Later header words can be
    // save or scenario offsets. Never search the save area for signatures.
    fn entry(&self, index: usize) -> Option<&'a [u8]> {
        let (base, count) = match self.game {
            Game::Pon => (3544, 37),
            Game::Lon => (3664, 42),
        };
        if index >= count {
            return None;
        }
        let mut rest = &self.payload[base..AUDIO];
        for (i, size) in self.payload[..count * 4]
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
        {
            let (data, tail) = rest.split_at_checked(u32::from_be_bytes(*size) as usize)?;
            if i == 0 && !data.starts_with(b"PK\x03\x04") {
                return None;
            }
            if i == index {
                return Some(data);
            }
            rest = tail;
        }
        None
    }

    /// Display-only program names and descriptions, in the game's own order.
    /// Keep optional text separate from the data required to start a battle.
    pub fn navicust_programs(&self) -> Option<Vec<(String, String)>> {
        let count = match self.game {
            Game::Pon => 29,
            Game::Lon => 31,
        };
        let names = inflate(self.entry(19)?, count * 16)?;
        let help = self.entry(13)?;
        // PoN omits the final empty second line.
        if names.len() != count * 16
            || help.len() != count * 60 - if self.game == Game::Pon { 30 } else { 0 }
        {
            return None;
        }
        let decode = |row: &[u8]| {
            let text = row.split(|&b| b == 0).next()?;
            encoding_rs::SHIFT_JIS
                .decode_without_bom_handling_and_without_replacement(text)
                .filter(|s| !s.chars().any(char::is_control))
                .map(|s| s.trim().to_owned())
        };
        names
            .chunks_exact(16)
            .zip(help.chunks(60))
            .map(|(n, d)| {
                let name = decode(n)?;
                let mut description = String::new();
                for line in d.chunks(30) {
                    let text = decode(line)?;
                    if description.ends_with(|c: char| c.is_ascii_alphanumeric())
                        && text.starts_with(|c: char| c.is_ascii_alphanumeric())
                    {
                        description.push(' ');
                    }
                    description.push_str(&text);
                }
                (!name.is_empty()).then_some((name, description))
            })
            .collect()
    }

    fn image_packs(&self) -> Option<[&'a [u8]; 3]> {
        Some([self.entry(1)?, self.entry(2)?, self.entry(3)?])
    }
}

// Single deflated ZIP member. JP archives carry the CRC and lengths in a
// data descriptor. The translated image archives use a populated local header.
fn inflate(zip: &[u8], limit: usize) -> Option<Vec<u8>> {
    let header = zip.get(..38)?;
    if &header[..4] != b"PK\x03\x04"
        || header[8..10] != [8, 0]
        || header[26..28] != [8, 0]
        || &header[30..] != b"data.dat"
    {
        return None;
    }
    let flags = u16::from_le_bytes(header[6..8].try_into().ok()?);
    if !matches!(flags, 0 | 8) {
        return None;
    }
    let offset = 38 + u16::from_le_bytes(header[28..30].try_into().ok()?) as usize;
    let raw = zip.get(offset..)?;
    let mut stream = flate2::bufread::DeflateDecoder::new(raw);
    let mut data = Vec::new();
    stream
        .by_ref()
        .take(limit as u64 + 1)
        .read_to_end(&mut data)
        .ok()?;
    if data.len() > limit {
        return None;
    }
    let n = stream.total_in() as usize;
    let fields = if flags == 8 {
        raw.get(n..)?.strip_prefix(b"PK\x07\x08")?.get(..12)?
    } else {
        &header[14..26]
    };
    if fields[..4] != crc32fast::hash(&data).to_le_bytes()
        || fields[4..8] != (n as u32).to_le_bytes()
        || fields[8..] != (data.len() as u32).to_le_bytes()
    {
        return None;
    }
    Some(data)
}
