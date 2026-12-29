//! ScratchPad entries 23–25. Keep these independent of animation and music
//! loading so that a bad attack table cannot disable either library.
use super::{Attack, Timing};
use crate::{Game, ScratchPad, animation::AnimationBank, inflate};

pub(super) struct Tables {
    tips: Vec<u8>,
    attacks: Vec<u8>,
}

impl Tables {
    pub fn read(sp: &ScratchPad<'_>) -> Option<Self> {
        if sp.game() != Game::Pon {
            return None;
        }
        let tips = inflate(sp.entry(23)?, 213 * 8)?;
        let attacks = inflate(sp.entry(24)?, 265 * 8)?;
        (tips.len() == 213 * 8 && attacks.len() == 265 * 8).then_some(Self { tips, attacks })
    }
    fn rows(&self, id: u8) -> Option<(&[u8; 8], &[u8; 8])> {
        let tip = self.tips.as_chunks::<8>().0.get(usize::from(id))?;
        let attack = self.attacks.as_chunks::<8>().0.get(usize::from(tip[7]))?;
        Some((tip, attack))
    }
    pub fn action(&self, id: u8, bank: &AnimationBank) -> Option<Attack> {
        let (_, row) = self.rows(id)?;
        let motion = usize::from(row[3]);
        let delay = usize::from(row[0] & 63);
        let action = bank.motions().get(motion)?;
        let duration = action.ticks();
        (!action.looping() && delay < duration).then_some(Attack {
            motion,
            duration,
            delay,
        })
    }
    pub fn timing(&self, bank: &AnimationBank) -> Option<Timing> {
        if bank.game() != Game::Pon {
            return None;
        }
        let moves = bank.motions();
        if !moves[0].looping() || moves[1].looping() {
            return None;
        }
        Some(Timing {
            idle: moves[0].ticks(),
            hurt: moves[1].ticks(),
            normal: self.action(0, bank)?,
            charged: self.action(1, bank)?,
        })
    }
    pub fn line(&self, id: u8, patterns: &[u8]) -> Option<Line> {
        let (tip, row) = self.rows(id)?;
        let raw = patterns.as_chunks::<12>().0.get(usize::from(row[6]))?;
        // KouSet unpacks three big-endian words, low byte first per word.
        let p: [u8; 12] = std::array::from_fn(|i| raw[i ^ 3]);
        let [1, 0, 0, 0, 0, start, 0 | 1, 0, 0, 0, 0, 0] = p else {
            return None;
        };
        let reaction = (row[7] >> 3) & 3;
        if reaction > 1 || row[7] & 7 != 0 || row[5] != 0 || tip[4] >> 4 != 0 {
            return None;
        }
        Some(Line {
            power: u16::from_be_bytes([tip[2], tip[3]]),
            flinch: reaction == 1,
            // Move increments the counter before the second HitGo pass.
            flight: start.saturating_sub(1),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Line {
    pub power: u16,
    pub flinch: bool,
    pub flight: u8,
}
