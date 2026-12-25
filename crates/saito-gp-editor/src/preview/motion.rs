//! The battle already resolved the event. This module owns only visual time.
//! Frame offsets are relative to the first visible pose in R4-S01 episodes.
use crate::art::{Effect, Navi};
use saito_gp_battle::{Action, Impact, NaviOutcome};

pub(super) const TICKS: usize = 90;

#[derive(Default)]
pub(super) struct Motion {
    pub contact: usize,
    pub tracks: [Track; 2],
}

pub(super) struct Track {
    pub tokens: [u8; TICKS],
    // Only one OBJ snapshot is known per effect. Briefly hold it around
    // the sample time instead of inventing intervening tile uploads.
    pub flash: Option<(Effect, usize, usize)>,
}

impl Default for Track {
    fn default() -> Self {
        Self {
            tokens: [0; TICKS],
            flash: None,
        }
    }
}

impl Track {
    fn script(&mut self, navi: &Navi, index: usize, at: usize, hold: usize) -> usize {
        let frames = &navi.scripts[index];
        let end = (at + frames.len() + hold).min(TICKS);
        for (i, out) in self.tokens[at..end].iter_mut().enumerate() {
            *out = frames[i.min(frames.len() - 1)];
        }
        end
    }
}

impl Motion {
    pub fn new(action: Option<Action>, navis: [&Navi; 2], ids: [u8; 2]) -> Self {
        let (side, id, hit) = match action {
            Some(Action::Program(a, impact)) => match impact {
                Impact::Barrier | Impact::DefenseSet => {
                    let mut motion = Self::default();
                    motion.tracks[a.side as usize].script(navis[a.side as usize], 6, 0, 12);
                    return motion;
                }
                Impact::Field(_)
                | Impact::FieldFailed
                | Impact::Blocked
                | Impact::Recover
                | Impact::Buff { .. }
                | Impact::BuffFailed
                | Impact::Gauge { .. }
                | Impact::Evasion { .. }
                | Impact::Wind { .. }
                | Impact::Paralyzed => {
                    return Self::default();
                }
                _ => (
                    a.side,
                    a.chip,
                    !matches!(
                        impact,
                        Impact::Miss | Impact::Absorbed | Impact::DefenseHit { .. }
                    ),
                ),
            },
            Some(Action::Navi { side, outcome }) => match outcome {
                NaviOutcome::Paralyzed => return Self::default(),
                _ => (side, ids[side as usize], outcome == NaviOutcome::Hit),
            },
            Some(Action::SlotAttack {
                side, chip, impact, ..
            })
            | Some(Action::Defense {
                side, chip, impact, ..
            }) => match impact {
                Impact::Barrier | Impact::DefenseSet => {
                    let mut motion = Self::default();
                    motion.tracks[side as usize].script(navis[side as usize], 6, 0, 12);
                    return motion;
                }
                Impact::Field(_)
                | Impact::FieldFailed
                | Impact::Blocked
                | Impact::Recover
                | Impact::Buff { .. }
                | Impact::BuffFailed
                | Impact::Gauge { .. }
                | Impact::Evasion { .. }
                | Impact::Wind { .. }
                | Impact::Paralyzed => {
                    return Self::default();
                }
                _ => (
                    side,
                    chip,
                    !matches!(
                        impact,
                        Impact::Miss | Impact::Absorbed | Impact::DefenseHit { .. }
                    ),
                ),
            },
            _ => return Self::default(),
        };
        Self::attack(navis, side as usize, id, hit)
    }

    fn attack(navis: [&Navi; 2], actor: usize, chip: u8, hit: bool) -> Self {
        let mut motion = Self::default();
        let foe = 1 - actor;
        let source = navis[actor];
        let track = &mut motion.tracks[actor];
        motion.contact = match chip {
            // Shotgun and Normal Star share a six-frame stop on the last
            // token of script 12. Other cannon shots reuse this preview pose.
            1..=7 | 239 => {
                let t = track.script(source, 11, 0, 0);
                let t = track.script(source, 12, t, 6);
                track.script(source, 13, t, 0);
                if chip == 4 {
                    track.flash = Some((Effect::Shot, 4, 12));
                }
                t.saturating_sub(3)
            }
            52 => {
                let t = track.script(source, 11, 0, 0);
                track.script(source, 12, t, 61);
                track.flash = Some((Effect::Needles, 27, 39));
                39
            }
            200 => {
                let t = track.script(source, 8, 0, 39);
                let t = track.script(source, 9, t, 0);
                track.script(source, 10, t, 2);
                track.flash = Some((Effect::Charge, 21, 43));
                44
            }
            16 => {
                let t = track.script(source, 15, 0, 0);
                track.script(source, 16, t, 0);
                41
            }
            31 => {
                let mut t = 0;
                for (script, hold) in [(2, 0), (1, 0), (18, 0), (19, 1), (2, 0), (1, 0)] {
                    t = track.script(source, script, t, hold);
                }
                20
            }
            68 => {
                if hit {
                    // The opaque flash was sampled two frames into the
                    // reaction. Keep the initial hit pose visible on seek.
                    motion.tracks[foe].flash = Some((Effect::Satellite, 1, 5));
                }
                0
            }
            // Swords and blades (excluding 31 above).
            23..=38 | 175 | 177..=179 => {
                let mut t = 0;
                for (script, hold) in [(2, 0), (1, 0), (18, 0), (19, 1), (2, 0), (1, 0)] {
                    t = track.script(source, script, t, hold);
                }
                20
            }
            // Bombs, thrown arcs, balls, and time-bombs.
            17..=22 | 72..=74 | 95..=97 | 107..=109 => {
                let t = track.script(source, 15, 0, 0);
                track.script(source, 16, t, 0);
                28
            }
            // Other Navis (201..=238, 240..=248): use their signature attack scripts.
            201..=238 | 240..=248 => {
                let t = track.script(source, 8, 0, 12);
                let t = track.script(source, 9, t, 0);
                track.script(source, 10, t, 2);
                t.saturating_sub(4).min(36)
            }
            // Remaining offensive chips (shots, multi-hit, pierce, waves, break, counters).
            _ => {
                let t = track.script(source, 11, 0, 0);
                let t = track.script(source, 12, t, 6);
                track.script(source, 13, t, 0);
                t.saturating_sub(3)
            }
        };
        if hit {
            motion.tracks[foe].script(navis[foe], 3, motion.contact, 0);
        }
        motion
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "local GP ROM"]
    fn absorbed_slot_cannon_fires_without_a_hurt_pose() {
        use saito_gp_battle::{Side, Socket};
        let rom = std::fs::read(std::env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let navi = Navi::read(&rom, 200).unwrap();
        let action = Action::SlotAttack {
            side: Side::Left,
            slot: Socket::L,
            chip: 1,
            impact: Impact::Absorbed,
        };
        let motion = Motion::new(Some(action), [&navi; 2], [200; 2]);
        assert_ne!(motion.tracks[0].tokens, [0; TICKS]);
        assert_eq!(motion.tracks[1].tokens, [0; TICKS]);
        assert!(motion.tracks[1].flash.is_none());

        let blocked = Action::SlotAttack {
            side: Side::Left,
            slot: Socket::R,
            chip: 23,
            impact: Impact::Blocked,
        };
        let idle = Motion::new(Some(blocked), [&navi; 2], [200; 2]);
        assert_eq!(idle.tracks[0].tokens, [0; TICKS]);
        assert_eq!(idle.tracks[1].tokens, [0; TICKS]);
    }

    #[test]
    #[ignore = "local A89J"]
    fn matches_captured_token_changes_and_holds() {
        let rom = std::fs::read(std::env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let left = Navi::read(&rom, 200).unwrap();
        let right = Navi::read(&rom, 239).unwrap();
        // CRC of 90 interleaved token pairs from animation_episodes.json,
        // ep00..05, ep13+14 and ep15. The remaining frames are idle.
        for (side, chip, contact, crc) in [
            (0, 4, 6, 0xa61c5222),
            (1, 4, 8, 0x300fd990),
            (0, 52, 39, 0xd8071e6b),
            (0, 68, 0, 0xb9de278e),
            (1, 239, 8, 0x300fd990),
            (0, 200, 44, 0xceeb5115),
            (1, 16, 41, 0x996414ed),
            (0, 31, 20, 0x49da1c89),
        ] {
            let motion = Motion::attack([&left, &right], side, chip, true);
            assert_eq!(motion.contact, contact);
            let tokens: Vec<_> = (0..TICKS)
                .flat_map(|i| motion.tracks.each_ref().map(|t| t.tokens[i]))
                .collect();
            assert_eq!(crc32fast::hash(&tokens), crc, "actor {side}, chip {chip}");
            let miss = Motion::attack([&left, &right], side, chip, false);
            assert_eq!(miss.tracks[1 - side].tokens, [0; TICKS]);
            assert!(miss.tracks[1 - side].flash.is_none());
        }
    }
}
