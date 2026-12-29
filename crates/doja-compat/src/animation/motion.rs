use super::{Game, ScratchPad, Table, Words};

#[derive(Clone, Copy)]
pub(super) struct Layer {
    pub table: usize,
    pub sequence: usize,
    pub flip: u8,
}

pub struct Motion {
    pub(super) layers: Vec<Layer>,
    frames: usize,
    looping: bool,
    wait: Wait,
}

#[derive(Default)]
struct Wait {
    lead: usize,
    tail: usize,
    repeats: usize,
    first: usize,
    last: usize,
}

impl Motion {
    fn new(tables: &[Table], layers: Vec<Layer>, looping: bool, wait: Wait) -> Option<Self> {
        // LoN stops the complete motion when any layer reaches its end marker.
        let mut frames = usize::MAX;
        for l in &layers {
            frames = frames.min(tables.get(l.table)?.sequences.get(l.sequence)?.len());
        }
        if layers.is_empty()
            || frames == 0
            || (wait.repeats > 0 && (wait.first > wait.last || wait.last >= frames))
        {
            return None;
        }
        Some(Self {
            layers,
            frames,
            looping,
            wait,
        })
    }

    pub fn layers(&self) -> usize {
        self.layers.len()
    }
    pub fn looping(&self) -> bool {
        self.looping
    }
    /// Duration before completion or restart, including PoN waits.
    pub fn ticks(&self) -> usize {
        let w = &self.wait;
        self.frames + w.lead + w.tail + w.repeats * (w.last + 1 - w.first)
    }

    /// A sequence index shared by all layers. None signals completion.
    pub fn frame_at(&self, tick: usize) -> Option<usize> {
        let tick = if self.looping {
            tick % self.ticks()
        } else if tick >= self.ticks() {
            return None;
        } else {
            tick
        };
        let w = &self.wait;
        let mut frame = tick.saturating_sub(w.lead);
        if w.repeats != 0 && frame > w.last {
            let span = w.last + 1 - w.first;
            if frame <= w.last + w.repeats * span {
                return Some(w.first + (frame - w.first) % span);
            }
            frame -= w.repeats * span;
        }
        Some(frame.min(self.frames - 1))
    }
}

pub(super) fn read(sp: &ScratchPad<'_>, tables: &[Table]) -> Option<Vec<Motion>> {
    let mut out = vec![];
    match sp.game() {
        Game::Pon => {
            let moves = sp.entry(26)?;
            let waits = crate::inflate(sp.entry(36)?, 45 * 8)?;
            if moves.len() != 22 * 8 || waits.len() != 45 * 8 {
                return None;
            }
            for &[extra, seq, id, count, _, _, wait, second] in moves.as_chunks::<8>().0 {
                if !(1..=2).contains(&count) {
                    return None;
                }
                let mut layers = vec![Layer {
                    table: id.into(),
                    sequence: seq.into(),
                    flip: 0,
                }];
                if count == 2 {
                    layers.push(Layer {
                        table: extra as usize * 35,
                        sequence: second.into(),
                        flip: 0,
                    });
                }
                let &[lead, tail, repeats, first, last, _, _, _] =
                    waits.as_chunks::<8>().0.get(wait as usize)?;
                // The 22 player moves use only finite waits. A sentinel
                // needs an external release event, outside this timeline.
                if tail > 99 {
                    return None;
                }
                let timing = Wait {
                    lead: lead.into(),
                    tail: tail.into(),
                    repeats: repeats.into(),
                    first: if repeats == 0 { 0 } else { first.into() },
                    last: last.into(),
                };
                out.push(Motion::new(tables, layers, seq == 0, timing)?);
            }
        }
        Game::Lon => {
            let data = crate::inflate(sp.entry(41)?, 64 * 1024)?;
            let mut words = Words(&data);
            let count = words.count(12)?;
            for _ in 0..count {
                let flags = words.word()? as u32;
                let packed = [words.word()? as u32, words.word()? as u32];
                let n = flags & 7;
                if !(1..=4).contains(&n) {
                    return None;
                }
                let mut layers = Vec::new();
                for i in 0..n as usize {
                    let v = packed[i / 2] >> (15 * (i % 2));
                    let flip = ((v >> 13) & 3) as u8;
                    if flip == 3 {
                        return None;
                    }
                    layers.push(Layer {
                        table: (v & 63) as usize,
                        sequence: ((v >> 6) & 127) as usize,
                        flip,
                    });
                }
                out.push(Motion::new(
                    tables,
                    layers,
                    flags & 0x4000 != 0,
                    Wait::default(),
                )?);
            }
            if !words.0.is_empty() {
                return None;
            }
        }
    }
    Some(out)
}
