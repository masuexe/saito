//! LoN-specific attack decoding and state. All counters advance in simulation
//! updates so replay, prediction and live play see the same transitions.
use super::{
    Arena, Attack, Cell, Timing,
    data::{Line, Weapon},
};
use crate::{animation::AnimationBank, lon::BattleData};

pub(super) fn timing(data: &BattleData, bank: &AnimationBank) -> Option<Timing> {
    let idle = bank.motions().first()?.ticks();
    let hurt = bank.motions().get(2)?;
    if idle == 0 || hurt.looping() || hurt.ticks() == 0 {
        return None;
    }
    Some(Timing {
        idle,
        hurt: hurt.ticks(),
        normal: weapon(data, bank, 0)?.action,
        charged: weapon(data, bank, 1)?.action,
    })
}

pub(super) fn weapon(data: &BattleData, bank: &AnimationBank, id: u16) -> Option<Weapon> {
    let tip = data.catalog.tip(id)?;
    let attack = data.attack_for(id)?;
    let p = data.patterns()[usize::from(attack.pattern_id)].params;
    // Mark Cannon uses a second attack for the actual discharge.
    let a = if matches!(id, 18..=20) {
        data.attack_for(269)?
    } else {
        attack
    };
    let action = Attack {
        motion: a.motion.into(),
        duration: a.motion_ticks(bank)?,
        delay: a.delay.into(),
    };
    if action.delay >= action.duration || (tip.power == 0 && id != 120) {
        return None;
    }
    let (range, radius, window) = match (id, p) {
        (
            0..=4 | 8..=17 | 21..=23 | 45..=47 | 167 | 228..=230 | 234..=236,
            [1, 0, 0, 0, 0, _, 1, ..],
        ) => (5, 0, 1),
        (5..=7 | 166 | 231..=233 | 268, [_, _, _, _, _, _, n @ 1..=20, ..]) => (5, 0, n as u8),
        (18..=20 | 36..=38 | 265, _) => (5, 0, 1),
        (263, _) => (3, 0, 1),
        (264, _) => (2, 0, 1),
        (68..=74 | 172, [1, n @ 1..=3, 0, 4, ..]) => (n as u8, 0, 1),
        (68..=74 | 267, [4, 3, 1, 4, ..]) => (1, 1, 1),
        (252 | 266, [4, 10, 3, 4, ..]) => (2, 1, 1),
        (120, [0, 1, 0, 2, 0, _, 0, 0, _, 1, 0, 1]) => (0, 0, 1),
        (135..=142, [_, _, _, _, _, _, _, 26, ..]) => (0, 0, 1),
        _ => return None,
    };
    let line = Line {
        range,
        radius,
        window,
        element: tip.element,
        power: tip.power,
        flight: if range == 0 {
            0
        } else {
            u8::try_from(p[5]).ok()?.checked_sub(1)?
        },
        flinch: a.reaction == 1,
    };
    Some(Weapon { action, line })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Trance {
    pub element: u8,
    pub turns: u8,
    pub frame: u8,
    pub target: u8,
    used: u8,
    pub shuffles: u8,
    pub(super) arm_bonus: u8,
    pub(super) custom_bonus: u8,
    pub(super) charge_bonus: u8,
}

impl Trance {
    pub fn available(self, element: u8) -> bool {
        self.element == 0 && (1..=6).contains(&element) && self.used & (1 << element) == 0
    }
    pub(super) fn confirm(&mut self, element: u8) {
        if self.available(element) {
            self.used |= 1 << element;
            self.target = element;
            self.frame = 1;
        } else if self.turns > 0 {
            self.turns -= 1;
            if self.turns == 0 {
                self.frame = 100;
                self.target = 0;
            }
        }
    }
    pub(super) fn advance(&mut self) {
        match self.frame {
            0 => return,
            55 | 120 => {
                self.frame = 0;
                return;
            }
            _ => self.frame += 1,
        }
        if matches!(self.frame, 44 | 114) {
            self.element = self.target;
            self.shuffles = if self.element == 6 { 3 } else { 0 };
            self.turns = if self.element == 0 {
                0
            } else {
                3 + self.arm_bonus
            };
        }
    }
    pub fn charge_ticks(self) -> u8 {
        super::FULL_CHARGE as u8 - 5 * self.charge_bonus
            + [0, 5, 0, 5, 20, 10, 10][usize::from(self.element)]
    }
    pub(super) fn hand_size(self) -> usize {
        (5 + usize::from(self.custom_bonus) + usize::from(self.element == 1)).min(8)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cube {
    pub owner: usize,
    pub cell: Cell,
    pub hp: u16,
    remaining: u16,
}

impl Cube {
    pub(super) fn tick(cubes: &mut Vec<Self>, arena: &mut Arena) {
        for cube in cubes.iter_mut() {
            cube.remaining -= 1;
        }
        Self::sweep(cubes, arena);
    }
    pub(super) fn sweep(cubes: &mut Vec<Self>, arena: &mut Arena) {
        cubes.retain(|cube| {
            let keep = cube.hp != 0 && cube.remaining > 1;
            let [x, y] = cube.cell.coordinates().map(usize::from);
            if !keep {
                arena.occupied[y][x] = false;
            }
            keep
        });
    }
    pub(super) fn place(cubes: &mut Vec<Self>, arena: &mut Arena, owner: usize, cell: Cell) {
        let [x, y] = cell.coordinates().map(usize::from);
        if !matches!(arena.field.0[y][x].terrain(), Some(1..)) || arena.occupied[y][x] {
            return;
        }
        if cubes.iter().filter(|cube| cube.owner == owner).count() == 2 {
            if let Some(first) = cubes.iter_mut().find(|cube| cube.owner == owner) {
                first.hp = 0;
            }
            Self::sweep(cubes, arena);
        }
        arena.occupied[y][x] = true;
        cubes.push(Self {
            owner,
            cell,
            hp: 200,
            remaining: 1500,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn occupied_holes_replacement_and_expiry_leave_consistent_panels() {
        let mut arena = Arena::default();
        let mut cubes = vec![];
        let at = |col| Cell::new(col, 1).unwrap();
        arena.field.0[1][0] = crate::animation::Panel::new(false, 0).unwrap();
        Cube::place(&mut cubes, &mut arena, 0, at(0));
        assert!(cubes.is_empty());
        for (owner, x) in [(0, 1), (1, 1), (1, 5), (0, 2), (0, 3)] {
            Cube::place(&mut cubes, &mut arena, owner, at(x));
        }
        assert_eq!(cubes.len(), 3);
        assert_eq!(arena.occupied[1], [false, false, true, true, false, true]);
        for _ in 0..1498 {
            Cube::tick(&mut cubes, &mut arena);
        }
        assert_eq!(cubes.len(), 3);
        Cube::tick(&mut cubes, &mut arena);
        assert!(cubes.is_empty());
        assert_eq!(arena.occupied, [[false; 6]; 3]);
    }

    #[test]
    fn each_form_can_only_be_selected_once() {
        let mut f = Trance::default();
        for element in 1..=6 {
            assert!(f.available(element));
            f.confirm(element);
            for _ in 0..55 {
                f.advance();
            }
            assert_eq!(f.element, element);
            assert_eq!(
                f.charge_ticks(),
                [43, 38, 43, 58, 48, 48][usize::from(element - 1)]
            );
            for _ in 0..3 {
                f.confirm(0);
            }
            for _ in 0..21 {
                f.advance();
            }
            assert_eq!(f.element, 0);
            assert!(!f.available(element));
        }
        assert!(!(0..=u8::MAX).any(|e| f.available(e)));
    }
}
