//! Saito's symmetric DoJa duel rules. Both players move before either side
//! takes damage. A projectile keeps its launch row even after its owner moves.
use super::{
    Arena, Cell, Cube, Direction, Frame, Input, Player, Shot, State, Trance,
    data::{Line, Tables, Weapon},
    legend,
};
use crate::{ScratchPad, animation::AnimationBank, inflate};
use std::{collections::VecDeque, sync::Arc};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fighter {
    pub hp: u16,
    pub attack_level: u8,
    /// Selected chips in use order, identified by internal Tip IDs.
    pub chips: Vec<u16>,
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
    fn strike_cubes(self, cubes: &mut [Cube], arena: &Arena, owner: usize, target: &Player) {
        let [x, y] = self.from.coordinates();
        let [tx, ty] = target.cell.coordinates();
        for cube in cubes {
            let [cx, cy] = cube.cell.coordinates();
            if cx == x
                || (cx < x) != (owner == 1)
                || cx.abs_diff(x) > self.line.range
                || cy.abs_diff(y) > self.line.radius
            {
                continue;
            }
            if self.line.range == 5
                && ((ty == y && tx.abs_diff(x) < cx.abs_diff(x))
                    || (x.min(cx) + 1..x.max(cx)).any(|i| arena.occupied[y as usize][i as usize]))
            {
                continue;
            }
            let power = if arena.field.0[cy as usize][cx as usize].terrain() == Some(7) {
                self.line.power.div_ceil(2)
            } else {
                self.line.power
            };
            cube.hp = if matches!(self.source, Shot::Chip(73 | 74)) {
                0
            } else {
                cube.hp.saturating_sub(power)
            };
        }
    }
    fn back_wall(mut self, arena: &mut Arena, target: &Player, hp: u16) -> Option<Impact> {
        let [x, y] = self.from.coordinates();
        let [tx, ty] = target.cell.coordinates();
        let wall = if target.right { 5 } else { 0 };
        if ty == y || (x.min(wall)..=x.max(wall)).any(|i| arena.occupied[y as usize][i as usize]) {
            return None;
        }
        for row in y.saturating_sub(1)..=(y + 1).min(2) {
            let panel = &mut arena.field.0[row as usize][wall as usize];
            if panel.terrain() == Some(1) {
                *panel = super::Panel::new(panel.right(), 2).unwrap();
            }
        }
        self.line.radius = 1;
        if tx == wall {
            self.resolve(arena, target, hp)
        } else {
            None
        }
    }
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
            damage,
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
    chips: VecDeque<u16>,
    pending: Vec<Projectile>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Duel {
    pub arena: Arena,
    sides: [Side; 2],
    weapons: Arc<[Option<Weapon>]>,
    cubes: Vec<Cube>,
    outcome: Option<Outcome>,
}

impl Duel {
    pub fn read(
        sp: &ScratchPad<'_>,
        bank: &AnimationBank,
        fighters: [Fighter; 2],
    ) -> Result<Self, &'static str> {
        if sp.game() == crate::Game::Lon {
            return Self::lon(&crate::lon::BattleData::read(sp)?, bank, fighters);
        }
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
        Self::new(timing, weapons, fighters, false)
    }
    pub(super) fn lon(
        data: &crate::lon::BattleData,
        bank: &AnimationBank,
        fighters: [Fighter; 2],
    ) -> Result<Self, &'static str> {
        let timing = legend::timing(data, bank).ok_or("invalid LoN player timing")?;
        let weapons: Arc<[_]> = (0..=268).map(|id| legend::weapon(data, bank, id)).collect();
        if weapons[..5]
            .iter()
            .chain(&weapons[263..])
            .any(Option::is_none)
        {
            return Err("invalid LoN base weapons");
        }
        Self::new(timing, weapons, fighters, true)
    }
    fn new(
        timing: super::Timing,
        weapons: Arc<[Option<Weapon>]>,
        fighters: [Fighter; 2],
        lon: bool,
    ) -> Result<Self, &'static str> {
        for f in &fighters {
            if f.hp == 0
                || !(1..=5).contains(&f.attack_level)
                || !Self::compatible(&weapons, &f.chips)
            {
                return Err("invalid HP, attack level or unsupported chip");
            }
        }
        let mut sides = fighters.map(|f| Side {
            player: Player::new(timing),
            hp: f.hp,
            max_hp: f.hp,
            level: f.attack_level,
            chips: f.chips.into(),
            pending: vec![],
        });
        for side in &mut sides {
            side.player.lon = lon;
        }
        sides[1].player.right = true;
        sides[1].player.cell = Cell::new(4, 1).unwrap();
        Ok(Self {
            arena: Arena::default(),
            sides,
            weapons,
            cubes: vec![],
            outcome: None,
        })
    }

    fn compatible(weapons: &[Option<Weapon>], ids: &[u16]) -> bool {
        ids.iter().all(|&id| {
            (2..=262).contains(&id) && weapons.get(usize::from(id)).is_some_and(Option::is_some)
        })
    }

    pub fn supports(&self, id: u16) -> bool {
        Self::compatible(&self.weapons, &[id])
    }

    /// Replace both queues together at a Custom Screen boundary.
    pub fn load_chips(&mut self, queues: [Vec<u16>; 2]) -> Result<(), &'static str> {
        if self.outcome.is_some()
            || queues
                .iter()
                .any(|ids| ids.len() > 5 || !Self::compatible(&self.weapons, ids))
        {
            return Err("invalid selection");
        }
        for (side, chips) in self.sides.iter_mut().zip(queues) {
            if matches!(side.player.queued, Some((Shot::Chip(_), _))) {
                side.player.queued = None;
            }
            side.chips = chips.into();
        }
        Ok(())
    }

    pub(super) fn configure(
        &mut self,
        builds: &[super::session::Build; 2],
        effects: [super::navicust::Effects; 2],
    ) {
        for ((side, build), e) in self.sides.iter_mut().zip(builds).zip(effects) {
            side.hp = e.hp(build.hp);
            side.max_hp = side.hp;
            side.level = e.attack(build.attack_level);
            let p = &mut side.player;
            p.gear = super::Gear {
                air: e.air,
                float: e.float,
                armor: e.armor,
                shirt: e.shirt,
                barrier: if e.barrier { 10 } else { 0 },
            };
            p.form.arm_bonus = e.arm;
            p.form.custom_bonus = e.hand - 5;
            p.form.charge_bonus = e.charge - 1;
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
            if self.sides[0].player.lon {
                hash.update([(w.action.motion >> 8) as u8]);
            }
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

    pub fn cubes(&self) -> &[Cube] {
        &self.cubes
    }
    pub fn forms(&self) -> [Trance; 2] {
        self.sides.each_ref().map(|s| s.player.form)
    }
    pub(super) fn shuffle(&mut self, side: usize) {
        self.sides[side].player.form.shuffles -= 1;
    }
    pub(super) fn confirm(&mut self, targets: [u8; 2]) {
        for (s, e) in self.sides.iter_mut().zip(targets) {
            s.player.form.confirm(e);
        }
    }
    pub(super) fn transitioning(&mut self) -> bool {
        if !self.sides.iter().any(|s| s.player.form.frame != 0) {
            return false;
        }
        for side in &mut self.sides {
            let p = &mut side.player;
            p.form.advance();
            let index = if p.form.element == 0 {
                1
            } else {
                262 + usize::from(p.form.element)
            };
            p.timing.charged = self.weapons[index].unwrap().action;
        }
        true
    }
    fn place_cube(&mut self, owner: usize) {
        let [x, y] = self.sides[owner].player.cell.coordinates();
        let Some(target) = Cell::new(
            if owner == 0 {
                x + 1
            } else {
                x.saturating_sub(1)
            },
            y,
        ) else {
            return;
        };
        for s in &self.sides {
            let p = &s.player;
            if p.cell == target
                || matches!(p.state,State::Moving(dir) if self.arena.destination(p.cell,dir,p.right,p.gear.air)==Some(target))
            {
                return;
            }
        }
        Cube::place(&mut self.cubes, &mut self.arena, owner, target);
    }

    pub fn hp(&self) -> [u16; 2] {
        self.sides.each_ref().map(|s| s.hp)
    }
    pub fn next_chips(&self) -> [Option<u16>; 2] {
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
        Cube::tick(&mut self.cubes, &mut self.arena);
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
            if let State::Firing(Shot::Chip(id)) = side.player.state
                && side.player.elapsed == 0
            {
                side.chips.pop_front();
                if side.player.form.element == 2 && matches!(id, 15..=17 | 236) {
                    let heal = (u32::from(side.max_hp) * 5 / 100) as u16;
                    side.hp = side.hp.saturating_add(heal).min(side.max_hp);
                }
            }
        }
        for (i, &source) in fired.iter().enumerate() {
            if let Some(source) = source {
                let side = &mut self.sides[i];
                let id = match source {
                    Shot::Normal => 0,
                    Shot::Charged => 1,
                    Shot::Trance(element) => 262 + u16::from(element),
                    Shot::Chip(id) => id,
                };
                let mut line = self.weapons[usize::from(id)].unwrap().line;
                if side.player.lon && id == 120 {
                    self.place_cube(i);
                    continue;
                }
                if line.range == 0 {
                    side.hp = side.hp.saturating_add(line.power).min(side.max_hp);
                    continue;
                }
                if id < 2 {
                    line.power = line.power.saturating_mul(
                        u16::from(side.level) + u16::from(side.player.form.element == 1),
                    );
                }
                if let Shot::Trance(element) = source {
                    let bonus = [0, 20, 10, 20, 20, 20, 2][usize::from(element)];
                    line.power += u16::from(side.level) * bonus;
                } else if matches!(source, Shot::Chip(_)) && side.player.lon {
                    let form = side.player.form.element;
                    if line.element == form {
                        line.power += [0, 40, 20, 20, 10, 40, 30][usize::from(form)];
                    } else if form == 5 && line.element == 0 {
                        line.power += 10;
                    }
                }
                side.pending.push(Projectile {
                    from: side.player.cell,
                    source,
                    line,
                });
            }
        }

        let mut impacts: [Option<Impact>; 2] = [None; 2];
        for i in 0..2 {
            let (left, right) = self.sides.split_at_mut(1);
            let (side, other) = if i == 0 {
                (&mut left[0], &mut right[0])
            } else {
                (&mut right[0], &mut left[0])
            };
            let mut hp = other.hp;
            let mut barrier = other.player.gear.barrier;
            side.pending.retain_mut(|shot| {
                if shot.line.flight > 0 {
                    shot.line.flight -= 1;
                    return true;
                }
                let mut hit = shot.resolve(&self.arena, &other.player, hp);
                if side.player.lon {
                    shot.strike_cubes(&mut self.cubes, &self.arena, i, &other.player);
                    if hit.is_none() && matches!(shot.source, Shot::Chip(21..=23)) {
                        hit = shot.back_wall(&mut self.arena, &other.player, hp);
                    }
                }
                if let Some(mut damage) = hit {
                    // Barrier absorbs the whole strike. Resolve each hit before
                    // combining impacts so a second hit can finish UnderShirt.
                    if barrier > 0 {
                        barrier = barrier.saturating_sub(damage.damage.min(255) as u8);
                        damage.damage = 0;
                        damage.flinch = false;
                    } else if other.player.gear.shirt && hp > 1 && damage.damage >= hp {
                        damage.damage = hp - 1;
                        damage.flinch = shot.line.flinch;
                    } else {
                        damage.damage = damage.damage.min(hp);
                    }
                    hp -= damage.damage;
                    damage.deleted = hp == 0;
                    if let Some(prev) = impacts[1 - i] {
                        damage.damage += prev.damage;
                        damage.flinch |= prev.flinch;
                    }
                    damage.flinch &= hp != 0 && other.player.form.element != 4;
                    impacts[1 - i] = Some(damage);
                }
                shot.line.window -= 1;
                shot.line.window > 0 && (side.player.lon || hit.is_none())
            });
            other.player.gear.barrier = barrier;
        }
        Cube::sweep(&mut self.cubes, &mut self.arena);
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
                pending: vec![],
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
            cubes: vec![],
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
    #[test]
    fn protection_is_per_strike_and_armor_preserves_the_action() {
        let mut d = duel();
        d.sides[1].player.gear.barrier = 10;
        d.sides[1].player.gear.shirt = true;
        let fire = |d: &mut Duel, power| {
            let mut line = d.weapons[2].unwrap().line;
            line.flight = 0;
            line.power = power;
            d.sides[0].pending.push(Projectile {
                from: Cell::new(1, 1).unwrap(),
                source: Shot::Chip(2),
                line,
            });
        };
        fire(&mut d, 3);
        assert_eq!(d.step([WAIT; 2]).unwrap().hp, [100, 100]);
        assert_eq!(d.sides[1].player.gear.barrier, 7);
        fire(&mut d, 120);
        fire(&mut d, 120);
        let f = d.step([WAIT; 2]).unwrap();
        assert_eq!(f.hp, [100, 1]);
        assert!(!f.impacts[1].unwrap().deleted);
        d.sides[1].player.invulnerable = 0;
        fire(&mut d, 10);
        assert_eq!(d.step([WAIT; 2]).unwrap().outcome, Some(Outcome::Left));
        let mut d = duel();
        d.sides[1].player.gear.armor = true;
        fire(&mut d, 40);
        let f = d.step([WAIT, CHIP]).unwrap();
        assert_eq!(f.hp, [100, 60]);
        assert!(matches!(f.frames[1].state, State::Firing(_)));
        assert_eq!(f.frames[1].invulnerable, 30);
    }

    #[test]
    fn shoes_respect_ownership_and_blockers() {
        use crate::animation::Panel;
        let mut d = duel();
        let arena = &mut d.arena;
        let gear = super::super::Gear {
            air: true,
            float: true,
            ..Default::default()
        };
        let mut cell = Cell::new(1, 1).unwrap();
        arena.field.0[1][1] = Panel::new(false, 2).unwrap();
        arena.field.0[1][2] = Panel::new(false, 0).unwrap();
        arena.occupied[1][2] = true;
        assert!(arena.destination(cell, Right, false, true).is_none());
        arena.occupied[1][2] = false;
        assert!(arena.destination(cell, Right, false, false).is_none());
        arena.land(&mut cell, Right, false, gear);
        assert_eq!(cell, Cell::new(2, 1).unwrap());
        assert_eq!(arena.field.0[1][1].terrain(), Some(2));
        assert!(arena.destination(cell, Right, false, true).is_none());
        arena.field.0[1][1] = Panel::new(false, 5).unwrap();
        assert!(!arena.land(&mut cell, Left, false, gear));
    }
}
