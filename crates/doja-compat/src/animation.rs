//! Read-only DoJa scene data. Time is an integer update index, starting
//! at zero. A blank step consumes one update just like a visible step.
use crate::{Game, ImageBank, ScratchPad, inflate};

mod motion;
mod scene;
pub use motion::Motion;
pub use scene::{Blit, Cell, Field, Panel, Surface};

#[derive(Clone, Copy, Debug)]
struct Cut {
    x: u16,
    y: u16,
    width: u16,
    height: u16,
    dx: i16,
    dy: i16,
}

#[derive(Clone, Copy, Debug)]
struct Step {
    cut: Option<usize>,
    dx: i16,
    dy: i16,
}

struct Table {
    cuts: Vec<Cut>,
    sequences: Vec<Vec<Step>>,
}

// The byte count for each sprite table is independent of its image size.
// Bound every repetition by its minimum record size before allocating.
struct Words<'a>(&'a [u8]);
impl<'a> Words<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (data, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(data)
    }
    fn word(&mut self) -> Option<i32> {
        Some(i32::from_be_bytes(self.take(4)?.try_into().ok()?))
    }
    fn count(&mut self, stride: usize) -> Option<usize> {
        let n = usize::try_from(self.word()?).ok()?;
        (n > 0 && n <= self.0.len() / stride).then_some(n)
    }
    fn signed(&mut self) -> Option<i16> {
        self.word()?.try_into().ok()
    }
    fn dimension(&mut self) -> Option<u16> {
        let n = u16::try_from(self.word()?).ok()?;
        (n <= 256).then_some(n)
    }
}

fn parse_table(data: &[u8], animated: bool) -> Option<Table> {
    let mut words = Words(data);
    let n = words.count(24)?;
    let mut cuts = Vec::with_capacity(n);
    for _ in 0..n {
        cuts.push(Cut {
            x: words.dimension()?,
            y: words.dimension()?,
            width: words.dimension()?,
            height: words.dimension()?,
            dx: words.signed()?,
            dy: words.signed()?,
        });
    }
    let mut sequences = Vec::new();
    if animated {
        let count = words.count(16)?;
        for _ in 0..count {
            let len = words.count(12)?;
            let mut steps = Vec::with_capacity(len);
            for _ in 0..len {
                let cut = match words.word()? {
                    -1 => None,
                    id if id >= 0 && (id as usize) < n => Some(id as usize),
                    _ => return None,
                };
                steps.push(Step {
                    cut,
                    dx: words.signed()?,
                    dy: words.signed()?,
                });
            }
            sequences.push(steps);
        }
    }
    words.0.is_empty().then_some(Table { cuts, sequences })
}

pub struct AnimationBank {
    game: Game,
    tables: Vec<Table>,
    motions: Vec<Motion>,
}

impl AnimationBank {
    pub fn read(sp: &ScratchPad<'_>) -> Result<Self, String> {
        let game = sp.game();
        let animated = game.image_counts()[0];
        // Only entries 1 and 2 are persistent sheets. Entry 3 is a
        // separately selected scene image and has no table here.
        // PoN has two more sheets in entry 2 without sprite tables.
        let count = animated + 14;
        let bytes = sp
            .entry(0)
            .and_then(|e| inflate(e, 256 * 1024))
            .ok_or("invalid animation archive")?;
        let mut words = Words(&bytes);
        let mut sizes = Words(words.take(count * 4).ok_or("short animation directory")?);
        let mut tables = Vec::with_capacity(count);
        for index in 0..count {
            let size = sizes.word().ok_or("missing table size")? as usize;
            let table = words
                .take(size)
                .and_then(|data| parse_table(data, index < animated))
                .ok_or_else(|| format!("invalid sprite table {index}"))?;
            tables.push(table);
        }
        if !words.0.is_empty() {
            return Err("trailing sprite tables".into());
        }
        if tables[animated].cuts.len() < 15 {
            return Err("incomplete panel table".into());
        }
        let motions =
            motion::read(sp, &tables).ok_or("invalid motion directory or sequence reference")?;
        Ok(Self {
            game,
            tables,
            motions,
        })
    }

    pub fn game(&self) -> Game {
        self.game
    }
    pub fn table_count(&self) -> usize {
        self.tables.len()
    }
    pub fn cut_count(&self) -> usize {
        self.tables.iter().map(|t| t.cuts.len()).sum()
    }
    pub fn sequence_count(&self) -> usize {
        self.tables.iter().map(|t| t.sequences.len()).sum()
    }
    pub fn step_count(&self) -> usize {
        self.tables
            .iter()
            .flat_map(|t| &t.sequences)
            .map(Vec::len)
            .sum()
    }
    pub fn motions(&self) -> &[Motion] {
        &self.motions
    }
}
