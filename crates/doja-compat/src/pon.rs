//! Shared PoN and LoN player timing and battle inputs.
//! One step is one battle update. Input, movement, incoming hits and the
//! animation end marker are processed in that order.
use crate::{
    ScratchPad,
    animation::{AnimationBank, Cell, Field, Panel},
};

mod battle;
mod data;
mod legend;
pub use legend::{Cube, Trance};
pub mod folder;
#[cfg(test)]
mod jar;
pub mod navicust;
pub mod programs;
pub mod session;
pub mod wire;
pub use battle::{Command, Duel, Fighter, Impact, Outcome, Update};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Up,
    Right,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shot {
    Normal,
    Charged,
    Chip(u16),
    Trance(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    /// A pending direction. A blocked approach still gets a landing check.
    Moving(Direction),
    Firing(Shot),
    Hurt,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Input {
    /// A directional press, not a held key.
    pub direction: Option<Direction>,
    pub buster_held: bool,
    /// A normal nonlethal flinch hit, already checked for contact.
    pub hit: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub cell: Cell,
    pub state: State,
    /// Use these with AnimationBank::pose. Movement uses the idle pose.
    pub motion: usize,
    pub tick: usize,
    /// Emitted once, even if a hit interrupts the pose later this step.
    pub fired: Option<Shot>,
    /// First movement check succeeded. The landing is rechecked next tick.
    pub destination: Option<Cell>,
    pub hit: bool,
    pub invulnerable: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Arena {
    pub field: Field,
    /// Other blocking occupants, indexed by row then column.
    pub occupied: [[bool; 6]; 3],
}

impl Arena {
    fn destination(
        &self,
        cell: Cell,
        direction: Direction,
        right: bool,
        air: bool,
    ) -> Option<Cell> {
        let [x, y] = cell.coordinates();
        let (x, y) = match direction {
            Direction::Left => (x.checked_sub(1)?, y),
            Direction::Right => (x + 1, y),
            Direction::Up => (x, y.checked_sub(1)?),
            Direction::Down => (x, y + 1),
        };
        let target = Cell::new(x, y)?;
        let panel = self.field.0[y as usize][x as usize];
        (panel.right() == right
            && (matches!(panel.terrain(), Some(1..)) || air && panel.terrain() == Some(0))
            && !self.occupied[y as usize][x as usize])
            .then_some(target)
    }

    fn land(&mut self, cell: &mut Cell, direction: Direction, right: bool, gear: Gear) -> bool {
        let Some(target) = self.destination(*cell, direction, right, gear.air) else {
            return false;
        };
        let [x, y] = cell.coordinates();
        let old = &mut self.field.0[y as usize][x as usize];
        if !gear.float && old.terrain() == Some(2) {
            *old = Panel::new(old.right(), 0).unwrap();
        }
        *cell = target;
        let [x, y] = target.coordinates();
        // Ice re-arms the same direction without another key press.
        !gear.float
            && self.field.0[y as usize][x as usize].terrain() == Some(5)
            && self
                .destination(target, direction, right, gear.air)
                .is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Attack {
    motion: usize,
    duration: usize,
    delay: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Timing {
    idle: usize,
    hurt: usize,
    normal: Attack,
    charged: Attack,
}

impl Attack {
    /// A flinch can cut a long firing motion short without cancelling
    /// its projectile. The slot must be free when either recovery ends.
    fn permits_contact(self, last: usize, hurt: usize) -> bool {
        last <= (self.duration - self.delay).min(HIT_PAUSE + 1 + hurt)
    }
}

// At charge level one the counter must exceed 42 - 5 * level.
const FULL_CHARGE: i8 = 38;
const HIT_PAUSE: usize = 15;
const INVULNERABILITY: u8 = 30;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Gear {
    air: bool,
    float: bool,
    shirt: bool,
    armor: bool,
    barrier: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Player {
    gear: Gear,
    timing: Timing,
    lon: bool,
    form: Trance,
    cell: Cell,
    state: State,
    elapsed: usize,
    charge: i8,
    right: bool,
    queued: Option<(Shot, Attack)>,
    active: Attack,
    invulnerable: u8,
}

impl Player {
    pub fn read(sp: &ScratchPad<'_>, bank: &AnimationBank) -> Result<Self, &'static str> {
        if sp.game() == crate::Game::Lon {
            let data = crate::lon::BattleData::read(sp)?;
            let mut player = Self::new(legend::timing(&data, bank).ok_or("invalid LoN timing")?);
            player.lon = true;
            return Ok(player);
        }
        let timing = data::Tables::read(sp)
            .and_then(|tables| tables.timing(bank))
            .ok_or("invalid PoN player timing or attack directory")?;
        Ok(Self::new(timing))
    }

    fn new(timing: Timing) -> Self {
        Self {
            timing,
            gear: Gear::default(),
            lon: false,
            form: Trance::default(),
            cell: Cell::new(1, 1).unwrap(),
            state: State::Idle,
            elapsed: 0,
            charge: 0,
            right: false,
            queued: None,
            active: timing.normal,
            invulnerable: 0,
        }
    }

    fn buster(&mut self, held: bool) {
        if self.charge < 0 {
            self.charge += 1;
        } else if held {
            if matches!(self.state, State::Idle | State::Moving(_)) {
                self.charge = (self.charge + 1).min(self.form.charge_ticks() as i8);
            }
        } else if self.charge > 0 {
            if self.queued.is_none() && matches!(self.state, State::Idle | State::Moving(_)) {
                self.queued = Some(if self.charge >= self.form.charge_ticks() as i8 {
                    (
                        if self.form.element == 0 {
                            Shot::Charged
                        } else {
                            Shot::Trance(self.form.element)
                        },
                        self.timing.charged,
                    )
                } else {
                    (Shot::Normal, self.timing.normal)
                });
            }
            self.charge = -4;
        }
    }

    fn advance(
        &mut self,
        arena: &mut Arena,
        input: Input,
        chip: Option<(u16, Attack)>,
    ) -> Option<Shot> {
        // A fresh direction starts the first check. Even a blocked attempt
        // occupies the pending slot through next update's second check.
        let previous = self.state;
        if self.state == State::Idle
            && let Some(dir) = input.direction
        {
            self.state = State::Moving(dir);
        }
        if let Some((id, action)) = chip
            && self.queued.is_none()
            && matches!(self.state, State::Idle | State::Moving(_))
        {
            self.queued = Some((Shot::Chip(id), action));
            self.charge = 0;
        } else {
            self.buster(input.buster_held);
        }
        if self.state == State::Idle
            && let Some((shot, action)) = self.queued.take()
        {
            self.active = action;
            self.state = State::Firing(shot);
            self.elapsed = 0;
        }
        if let State::Moving(dir) = previous
            && (!arena.land(&mut self.cell, dir, self.right, self.gear) || self.form.element == 2)
        {
            self.state = State::Idle;
        }
        let fired = match self.state {
            State::Firing(shot) if self.elapsed == self.active.delay => Some(shot),
            _ => None,
        };
        self.invulnerable = self.invulnerable.saturating_sub(1);
        fired
    }

    /// Advance a standalone player without a chip queue or opposing player.
    pub fn step(&mut self, arena: &mut Arena, input: Input) -> Frame {
        let fired = self.advance(arena, input, None);
        self.finish(arena, fired, input.hit)
    }

    fn finish(&mut self, arena: &Arena, fired: Option<Shot>, flinch: bool) -> Frame {
        let hit = flinch && self.invulnerable == 0;
        if hit {
            self.invulnerable = INVULNERABILITY;
        }
        if hit && !self.gear.armor {
            self.state = State::Hurt;
            self.elapsed = 0;
            // An active charging effect begins on the fifth held update.
            if self.charge >= 5 {
                self.charge = 0;
            }
        }

        // Completion happens after input. The idle frame is visible now
        // but a new command can only start on the next update.
        let (motion, tick, duration) = match self.state {
            State::Idle | State::Moving(_) => (0, self.elapsed, self.timing.idle),
            State::Firing(_) => {
                let attack = self.active;
                (attack.motion, self.elapsed, attack.duration)
            }
            // Draw advances using the previous update's pause counter.
            State::Hurt => (
                if self.lon { 2 } else { 1 },
                self.elapsed.saturating_sub(HIT_PAUSE + 1),
                self.timing.hurt,
            ),
        };
        let (motion, tick) = if tick >= duration {
            self.state = State::Idle;
            self.elapsed = 0;
            (0, 0)
        } else {
            (motion, tick)
        };
        self.elapsed += 1;
        if motion == 0 {
            if matches!(self.state, State::Firing(_)) {
                self.state = State::Idle;
            }
            self.elapsed %= self.timing.idle;
        }
        let destination = match self.state {
            State::Moving(dir) => arena.destination(self.cell, dir, self.right, self.gear.air),
            _ => None,
        };
        Frame {
            cell: self.cell,
            state: self.state,
            motion,
            tick,
            fired,
            destination,
            hit,
            invulnerable: self.invulnerable,
        }
    }
}

#[cfg(test)]
mod tests;
