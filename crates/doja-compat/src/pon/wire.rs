//! Stable DoJa controller and folder encoding for matches and recordings.
//! No ScratchPad contents or localized names are included.
use super::{
    Command, Direction,
    folder::{Chip, Folder, Limits},
    session::{Build, Control, Rules},
};

pub const BUILD_LEN: usize = 64;
pub const VERSION: u8 = 1;

impl Control {
    pub fn encode(self) -> u32 {
        match self {
            Self::Wait => 0,
            Self::Pick(slot) if slot < 10 => 1 + u32::from(slot),
            Self::Pick(_) => 0,
            Self::Undo => 11,
            Self::Confirm => 12,
            Self::Add => 13,
            Self::Custom => 14,
            Self::Trance => 15,
            Self::Shuffle => 16,
            Self::Play(cmd) => {
                let d = match cmd.direction {
                    None => 0,
                    Some(Direction::Left) => 1,
                    Some(Direction::Up) => 2,
                    Some(Direction::Right) => 3,
                    Some(Direction::Down) => 4,
                };
                32 | d | (u32::from(cmd.buster_held) << 3) | (u32::from(cmd.use_chip) << 4)
            }
        }
    }
    pub fn decode(value: u32) -> Option<Self> {
        Some(match value {
            0 => Self::Wait,
            1..=10 => Self::Pick(value as u8 - 1),
            11 => Self::Undo,
            12 => Self::Confirm,
            13 => Self::Add,
            14 => Self::Custom,
            15 => Self::Trance,
            16 => Self::Shuffle,
            32..=63 => {
                let direction = match value & 7 {
                    0 => None,
                    1 => Some(Direction::Left),
                    2 => Some(Direction::Up),
                    3 => Some(Direction::Right),
                    4 => Some(Direction::Down),
                    _ => return None,
                };
                Self::Play(Command {
                    direction,
                    buster_held: value & 8 != 0,
                    use_chip: value & 16 != 0,
                })
            }
            _ => return None,
        })
    }
    /// Only held fire survives prediction. Movement and menus use edges.
    pub fn predict(self) -> Self {
        match self {
            Self::Play(Command {
                buster_held: true, ..
            }) => Self::Play(Command {
                buster_held: true,
                ..Command::default()
            }),
            _ => Self::Wait,
        }
    }
}

impl Build {
    pub fn encode(&self) -> [u8; BUILD_LEN] {
        let mut data = [0; BUILD_LEN];
        data[..2].copy_from_slice(&self.hp.to_le_bytes());
        data[2] = self.attack_level;
        data[3] = self.folder.regular().map_or(255, |v| v as u8);
        for (pair, c) in data[4..]
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(self.folder.slots())
        {
            pair.copy_from_slice(&[c.id, c.code]);
        }
        data
    }

    pub fn decode(rules: &Rules, data: &[u8]) -> Option<Self> {
        if data.len() != BUILD_LEN {
            return None;
        }
        let slots = std::array::from_fn(|i| Chip {
            id: data[4 + 2 * i],
            code: data[5 + 2 * i],
        });
        let regular = (data[3] != 255).then_some(usize::from(data[3]));
        let folder = Folder::new(
            rules.catalog(),
            slots,
            regular,
            Limits {
                memory: 99,
                ..Limits::default()
            },
        )
        .ok()?;
        let build = Self {
            hp: u16::from_le_bytes([data[0], data[1]]),
            attack_level: data[2],
            folder,
        };
        rules.valid(&build).then_some(build)
    }
}

#[test]
fn controls_have_canonical_encodings() {
    for v in 0..=512 {
        if let Some(key) = Control::decode(v) {
            assert_eq!(v, key.encode());
        }
    }
    assert!(Control::decode(u32::MAX).is_none());
    assert_eq!(Control::decode(59).unwrap().predict().encode(), 40);
    assert_eq!(Control::Pick(0).predict(), Control::Wait);
}
