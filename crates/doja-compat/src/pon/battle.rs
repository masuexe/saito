//! Saito's symmetric PoN duel rules. Both players move before either side
//! takes damage. A projectile keeps its launch row even after its owner moves.
use super::{
    Arena, Cell, Direction, Frame, Input, Player, Shot, State,
    data::{Line, Tables, Weapon},
};
use crate::{ScratchPad, animation::AnimationBank, inflate};
use std::{collections::VecDeque, sync::Arc};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fighter {
    pub hp: u16,
    pub attack_level: u8,
    /// Selected chips in use order, identified by internal Tip IDs.
    pub chips: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Command {
    /// Absolute board coordinates on both sides.
    pub direction: Option<Direction>,
    pub buster_held: bool,
    pub use_chip: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Logical slot 0, independent of camera orientation.
    Left,
    /// Logical slot 1.
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Impact {
    pub source: Shot,
    pub damage: u16,
    pub flinch: bool,
    pub deleted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Update {
    pub frames: [Frame; 2],
    /// Indexed by the side taking damage.
    pub impacts: [Option<Impact>; 2],
    pub hp: [u16; 2],
    pub outcome: Option<Outcome>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Projectile {
    from: Cell,
    source: Shot,
    line: Line,
}

impl Projectile {
    fn resolve(self, arena: &Arena, target: &Player, hp: u16) -> Option<Impact> {
        let [x, y] = self.from.coordinates();
        let [tx, ty] = target.cell.coordinates();
        if target.invulnerable > 0
            || ty.abs_diff(y) > self.line.radius
            || x.abs_diff(tx) > self.line.range
            || x == tx
            || (tx > x) != target.right
        {
            return None;
        }
        // Holes and ownership do not stop these neutral line shots.
        if self.line.range == 5
            && (x.min(tx) + 1..x.max(tx)).any(|i| arena.occupied[y as usize][i as usize])
        {
            return None;
        }
        let terrain = arena.field.0[ty as usize][tx as usize].terrain();
        let damage = match (self.line.element, terrain) {
            (_, Some(7)) => self.line.power.div_ceil(2),
            (1, Some(4)) | (3, Some(5)) => self.line.power.saturating_mul(2),
            _ => self.line.power,
        };
        Some(Impact {
            source: self.source,
            damage: damage.min(hp),
            flinch: self.line.flinch && damage < hp,
            deleted: damage >= hp,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Side {
    player: Player,
    hp: u16,
    max_hp: u16,
    level: u8,
    chips: VecDeque<u8>,
    pending: Option<Projectile>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Duel {
    pub arena: Arena,
    sides: [Side; 2],
    weapons: Arc<[Option<Weapon>]>,
    outcome: Option<Outcome>,
}

impl Duel {
    pub fn read(
        sp: &ScratchPad<'_>,
        bank: &AnimationBank,
        fighters: [Fighter; 2],
    ) -> Result<Self, &'static str> {
        let tables = Tables::read(sp).ok_or("invalid PoN attack tables")?;
        let timing = tables.timing(bank).ok_or("invalid PoN player timing")?;
        let patterns = sp
            .entry(25)
            .and_then(|bytes| inflate(bytes, 227 * 12))
            .filter(|p| p.len() == 227 * 12)
            .ok_or("invalid PoN hit patterns")?;
        let weapons: Arc<[_]> = (0..=208)
            .map(|id| tables.weapon(id, bank, &patterns))
            .collect();
        if weapons[..5].iter().any(Option::is_none) {
            return Err("invalid PoN base weapons");
        }
        for f in &fighters {
            if f.hp == 0
                || !(1..=5).contains(&f.attack_level)
                || !Self::compatible(&weapons, &f.chips)
            {
                return Err("invalid HP, attack level or unsupported PoN chip");
            }
        }
        let mut sides = fighters.map(|f| Side {
            player: Player::new(timing),
            hp: f.hp,
            max_hp: f.hp,
            level: f.attack_level,
            chips: f.chips.into(),
            pending: None,
        });
        sides[1].player.right = true;
        sides[1].player.cell = Cell::new(4, 1).unwrap();
        Ok(Self {
            arena: Arena::default(),
            sides,
            weapons,
            outcome: None,
        })
    }

    fn compatible(weapons: &[Option<Weapon>], ids: &[u8]) -> bool {
        ids.iter()
            .all(|&id| id >= 2 && weapons.get(usize::from(id)).is_some_and(Option::is_some))
    }

    pub fn supports(&self, id: u8) -> bool {
        Self::compatible(&self.weapons, &[id])
    }

    /// Replace both queues together at a Custom Screen boundary.
    pub fn load_chips(&mut self, queues: [Vec<u8>; 2]) -> Result<(), &'static str> {
        if self.outcome.is_some()
            || queues
                .iter()
                .any(|ids| ids.len() > 5 || !Self::compatible(&self.weapons, ids))
        {
            return Err("invalid PoN selection");
        }
        for (side, chips) in self.sides.iter_mut().zip(queues) {
            if matches!(side.player.queued, Some((Shot::Chip(_), _))) {
                side.player.queued = None;
            }
            side.chips = chips.into();
        }
        Ok(())
    }

    pub(super) fn configure(&mut self, builds: &[super::session::Build; 2]) {
        for (side, build) in self.sides.iter_mut().zip(builds) {
            side.hp = build.hp;
            side.max_hp = build.hp;
            side.level = build.attack_level;
        }
    }

    pub(super) fn hash_rules(&self, hash: &mut sha2::Sha256) {
        use sha2::Digest;
        let timing = self.sides[0].player.timing;
        hash.update((timing.idle as u32).to_le_bytes());
        hash.update((timing.hurt as u32).to_le_bytes());
        for w in self.weapons.iter() {
            let Some(w) = w else {
                hash.update([0]);
                continue;
            };
            hash.update([1, w.action.motion as u8, w.action.delay as u8]);
            hash.update((w.action.duration as u32).to_le_bytes());
            let p = w.line;
            hash.update(p.power.to_le_bytes());
            hash.update([
                p.flinch as u8,
                p.flight,
                p.range,
                p.radius,
                p.window,
                p.element,
            ]);
        }
    }

    /// Current held charge and the release threshold for the HUD.
    pub fn charges(&self) -> ([u8; 2], u8) {
        (
            self.sides.each_ref().map(|s| s.player.charge.max(0) as u8),
            super::FULL_CHARGE as u8,
        )
    }

    pub fn hp(&self) -> [u16; 2] {
        self.sides.each_ref().map(|s| s.hp)
    }
    pub fn next_chips(&self) -> [Option<u8>; 2] {
        self.sides.each_ref().map(|s| s.chips.front().copied())
    }
    pub fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }

    /// One input pair per update. A finished duel is immutable.
    pub fn step(&mut self, commands: [Command; 2]) -> Option<Update> {
        if self.outcome.is_some() {
            return None;
        }
        let mut fired = [None; 2];
        for (i, side) in self.sides.iter_mut().enumerate() {
            let cmd = commands[i];
            let chip = if cmd.use_chip {
                side.chips
                    .front()
                    .map(|&id| (id, self.weapons[usize::from(id)].unwrap().action))
            } else {
                None
            };
            let input = Input {
                direction: cmd.direction,
                buster_held: cmd.buster_held,
                hit: false,
            };
            fired[i] = side.player.advance(&mut self.arena, input, chip);
            if matches!(side.player.state, State::Firing(Shot::Chip(_))) && side.player.elapsed == 0
            {
                side.chips.pop_front();
            }
            if let Some(source) = fired[i] {
                let id = match source {
                    Shot::Normal => 0,
                    Shot::Charged => 1,
                    Shot::Chip(id) => id,
                };
                let mut line = self.weapons[usize::from(id)].unwrap().line;
                if line.range == 0 {
                    side.hp = side.hp.saturating_add(line.power).min(side.max_hp);
                    continue;
                }
                if id < 2 {
                    line.power = line.power.saturating_mul(u16::from(side.level));
                }
                debug_assert!(side.pending.is_none());
                side.pending = Some(Projectile {
                    from: side.player.cell,
                    source,
                    line,
                });
            }
        }

        let mut impacts = [None; 2];
        for i in 0..2 {
            if let Some(shot) = self.sides[i].pending.as_mut() {
                if shot.line.flight > 0 {
                    shot.line.flight -= 1;
                    continue;
                }
                let projectile = *shot;
                let other = &self.sides[1 - i];
                impacts[1 - i] = projectile.resolve(&self.arena, &other.player, other.hp);
                self.sides[i].pending = if projectile.line.window > 1 && impacts[1 - i].is_none() {
                    let mut retry = projectile;
                    retry.line.window -= 1;
                    Some(retry)
                } else {
                    None
                };
            }
        }
        let frames = std::array::from_fn(|i| {
            let side = &mut self.sides[i];
            let impact = impacts[i];
            if let Some(hit) = impact {
                side.hp -= hit.damage;
            }
            side.player
                .finish(&self.arena, fired[i], impact.is_some_and(|hit| hit.flinch))
        });
        let hp = self.hp();
        self.outcome = match hp {
            // EXE5/6 check slot 0's elimination first. Both damage
            // events stand, so [0, 0] awards the round to slot 1.
            [0, _] => Some(Outcome::Right),
            [_, 0] => Some(Outcome::Left),
            _ => None,
        };
        Some(Update {
            frames,
            impacts,
            hp,
            outcome: self.outcome,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pon::{Attack, Timing};
    use Direction::*;

    const WAIT: Command = Command {
        direction: None,
        buster_held: false,
        use_chip: false,
    };
    const HOLD: Command = Command {
        buster_held: true,
        ..WAIT
    };
    const CHIP: Command = Command {
        use_chip: true,
        ..WAIT
    };

    fn duel() -> Duel {
        let action = Attack {
            motion: 2,
            duration: 1,
            delay: 0,
        };
        let timing = Timing {
            idle: 1,
            hurt: 1,
            normal: action,
            charged: action,
        };
        let sides = std::array::from_fn(|i| {
            let mut player = Player::new(timing);
            player.right = i == 1;
            player.cell = Cell::new(if i == 0 { 1 } else { 4 }, 1).unwrap();
            Side {
                player,
                hp: 100,
                max_hp: 100,
                level: 1,
                chips: VecDeque::from([2, 3]),
                pending: None,
            }
        });
        let weapons = (0..5)
            .map(|i| {
                Some(Weapon {
                    action: if i < 2 {
                        action
                    } else {
                        Attack {
                            motion: 5,
                            duration: 8,
                            delay: 4,
                        }
                    },
                    line: Line {
                        power: [1, 10, 40, 80, 120][i],
                        flight: if i < 2 { 1 } else { 3 },
                        flinch: i >= 2,
                        window: 1,
                        element: 0,
                        range: 5,
                        radius: 0,
                    },
                })
            })
            .collect();
        Duel {
            arena: Arena::default(),
            sides,
            weapons,
            outcome: None,
        }
    }

    #[test]
    fn landing_can_dodge_in_both_directions() {
        for attacker in 0..2 {
            let mut d = duel();
            let mut input = [WAIT; 2];
            input[attacker] = HOLD;
            d.step(input).unwrap();
            let mut input = [WAIT; 2];
            input[1 - attacker].direction = Some(Up);
            d.step(input).unwrap();
            let f = d.step([WAIT; 2]).unwrap();
            assert_eq!(f.frames[1 - attacker].cell.coordinates()[1], 0);
            assert_eq!(f.hp, [100; 2]);
            assert_eq!(f.impacts, [None; 2]);
        }
    }

    #[test]
    fn shots_cross_holes_but_not_blockers() {
        for blocked in [false, true] {
            let mut d = duel();
            d.arena.field.0[1][2] = crate::animation::Panel::new(false, 0).unwrap();
            d.arena.occupied[1][3] = blocked;
            d.step([HOLD; 2]).unwrap();
            d.step([WAIT; 2]).unwrap();
            assert_eq!(
                d.step([WAIT; 2]).unwrap().hp,
                [if blocked { 100 } else { 99 }; 2]
            );
        }
    }

    #[test]
    fn simultaneous_deletion_awards_slot_one_and_freezes_state() {
        let mut d = duel();
        for side in &mut d.sides {
            side.hp = 1;
        }
        d.step([HOLD; 2]).unwrap();
        d.step([WAIT; 2]).unwrap();
        let f = d.step([WAIT; 2]).unwrap();
        assert_eq!(f.hp, [0, 0]);
        assert_eq!(f.outcome, Some(Outcome::Right));
        assert!(f.impacts.iter().all(|i| i.unwrap().deleted));
        let finished = d.clone();
        assert!(d.step([CHIP; 2]).is_none());
        assert_eq!(d, finished);
    }

    #[test]
    fn cannon_interrupts_windup_and_protects_during_grace() {
        let mut d = duel();
        d.step([CHIP, WAIT]).unwrap();
        for _ in 1..=4 {
            d.step([WAIT; 2]).unwrap();
        }
        let mut replay = d.clone();
        for tick in 5..=37 {
            let input = [
                if tick == 9 || tick == 30 { CHIP } else { WAIT },
                if tick == 5 { CHIP } else { WAIT },
            ];
            let f = d.step(input).unwrap();
            assert_eq!(replay.step(input).unwrap(), f);
            assert_eq!(f.frames[1].fired, None);
            assert_eq!(f.hp, [100, if tick < 7 { 100 } else { 60 }]);
            if tick == 7 {
                assert_eq!(f.frames[1].state, State::Hurt);
            }
            if tick == 16 {
                assert_eq!(f.impacts[1], None);
            }
        }
        assert_eq!(d.next_chips(), [None, Some(3)]);
        assert_eq!(d, replay);
    }

    #[test]
    fn leaving_an_attack_row_does_not_redirect_the_shot() {
        let mut d = duel();
        d.step([HOLD, WAIT]).unwrap();
        d.step([WAIT; 2]).unwrap();
        d.sides[0].player.cell = Cell::new(1, 2).unwrap();
        let result = d.step([WAIT; 2]).unwrap();
        assert_eq!(result.hp, [100, 99]);
    }
}
