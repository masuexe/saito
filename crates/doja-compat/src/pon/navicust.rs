//! Mobile NaviCust allocations. One byte per installed copy, independent
//! of its slot cost. Zero pads the unused tail, other bytes are ID + 1.
use super::folder::Limits;
use crate::Game;

pub const CAPACITY: usize = 12;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Loadout(pub(super) [u8; CAPACITY]);

impl Loadout {
    pub fn count(self, id: usize) -> usize {
        self.0
            .iter()
            .filter(|&&v| v != 0 && usize::from(v - 1) == id)
            .count()
    }

    /// Program IDs in allocation order, including repeated copies.
    pub fn programs(self) -> impl Iterator<Item = usize> {
        self.0
            .into_iter()
            .take_while(|&byte| byte != 0)
            .map(|byte| usize::from(byte - 1))
    }

    pub fn without(self, id: usize) -> Option<Self> {
        let i = self
            .0
            .iter()
            .rposition(|&v| v != 0 && usize::from(v - 1) == id)?;
        self.remove_at(i)
    }

    pub fn remove_at(mut self, i: usize) -> Option<Self> {
        if *self.0.get(i)? == 0 {
            return None;
        }
        self.0[i..].rotate_left(1);
        self.0[CAPACITY - 1] = 0;
        Some(self)
    }
}

pub struct Programs {
    game: Game,
    rows: Vec<[u8; 4]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effects {
    pub used: u8,
    pub limits: Limits,
    pub hand: u8,
    pub charge: u8,
    pub(super) arm: u8,
    pub(super) redraw: bool,
    pub(super) barrier: bool,
    pub(super) armor: bool,
    pub(super) air: bool,
    pub(super) float: bool,
    pub(super) shirt: bool,
    badge: bool,
    hp_bonus: u16,
    attack_bonus: u8,
}

impl Effects {
    pub fn hp(self, base: u16) -> u16 {
        let hp = if self.badge { base / 2 } else { base };
        hp.saturating_add(self.hp_bonus).max(1)
    }

    pub fn attack(self, base: u8) -> u8 {
        base.saturating_add(self.attack_bonus).min(5)
    }
}

impl Programs {
    pub(super) fn read(game: Game, data: &[u8]) -> Option<Self> {
        let count = if game == Game::Pon { 29 } else { 31 };
        if data.len() != count * 4 {
            return None;
        }
        let rows = data.as_chunks::<4>().0;
        if rows.iter().any(|r| !(1..=CAPACITY as u8).contains(&r[3])) {
            return None;
        }
        Some(Self {
            game,
            rows: rows.to_vec(),
        })
    }

    pub fn cost(&self, id: usize) -> Option<u8> {
        // Overworld and post-battle effects have no target in a duel.
        let supported = match self.game {
            Game::Pon => matches!(id, 0..=9 | 15..=20 | 22..=28),
            Game::Lon => matches!(id, 0..=10 | 18..=30),
        };
        supported.then_some(self.rows.get(id)?[3])
    }

    pub fn equip(&self, mut loadout: Loadout, id: usize) -> Option<Loadout> {
        self.cost(id)?;
        *loadout.0.iter_mut().find(|b| **b == 0)? = id as u8 + 1;
        self.effects(loadout)?;
        Some(loadout)
    }

    pub fn effects(&self, loadout: Loadout) -> Option<Effects> {
        let mut counts = [0u8; 31];
        let mut used = 0;
        let mut hp_bonus = 0u16;
        let lon = self.game == Game::Lon;
        let hp_start = if lon { 25 } else { 23 };
        let mut padding = false;
        for byte in loadout.0 {
            if byte == 0 {
                padding = true;
                continue;
            }
            let id = usize::from(byte - 1);
            used += self.cost(id)?;
            if padding || used > CAPACITY as u8 {
                return None;
            }
            counts[id] += 1;
            if id >= hp_start {
                let [a, b, ..] = self.rows[id];
                hp_bonus = hp_bonus.checked_add(u16::from_be_bytes([a, b]))?;
            }
        }
        let badge = counts[if lon { 18 } else { 22 }] != 0;
        let body = badge || counts[if lon { 10 } else { 9 }] != 0;
        let atk = if lon { 19 } else { 16 };
        let pack = 3 * u8::from(counts[atk + 4] != 0);
        let bonus = |i: usize| {
            if counts[i + 2] != 0 {
                4
            } else {
                counts[i] + pack
            }
        };
        Some(Effects {
            used,
            limits: Limits {
                mega: Limits::BATTLE.mega + counts[2] + 2 * counts[3] + u8::from(badge),
                giga: Limits::BATTLE.giga + counts[4],
                ..Limits::BATTLE
            },
            hand: (5 + counts[0] + 2 * counts[1] + u8::from(badge)).min(if lon { 8 } else { 10 }),
            charge: (1 + bonus(atk + 1)).min(5),
            arm: if lon {
                (counts[24] + u8::from(badge)).min(2)
            } else {
                0
            },
            redraw: !lon && counts[15] != 0,
            barrier: badge || counts[6] != 0,
            armor: body || counts[5] != 0,
            air: body || counts[7] != 0,
            float: lon && (body || counts[8] != 0),
            shirt: body || counts[if lon { 9 } else { 8 }] != 0,
            badge,
            hp_bonus,
            attack_bonus: bonus(atk),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocations_fill_the_last_cell_and_reject_invalid_tails() {
        let mut data = [0, 1, 0, 1].repeat(29);
        assert!(Programs::read(Game::Pon, &data[1..]).is_none());
        let table = Programs::read(Game::Pon, &data).unwrap();
        let mut gear = Loadout::default();
        for _ in 0..CAPACITY {
            gear = table.equip(gear, 17).unwrap();
        }
        assert_eq!(gear.count(17), CAPACITY);
        assert_eq!(table.effects(gear).unwrap().charge, 5);
        assert!(table.equip(gear, 17).is_none());
        let smaller = gear.without(17).unwrap();
        assert_eq!(table.equip(smaller, 17), Some(gear));
        gear.0[1] = 0;
        assert!(table.effects(gear).is_none());
        gear.0[1] = 255;
        assert!(table.effects(gear).is_none());
        for cost in [0, 13] {
            data[3] = cost;
            assert!(Programs::read(Game::Pon, &data).is_none());
        }
    }

    #[test]
    fn identical_ids_have_title_specific_effects_and_caps() {
        for (game, size, max_hand) in [(Game::Pon, 29, 10), (Game::Lon, 31, 8)] {
            let table = Programs::read(game, &[0, 1, 0, 1].repeat(size)).unwrap();
            let mut gear = Loadout::default();
            for id in [1, 1, 1, 8, 18] {
                gear = table.equip(gear, id).unwrap();
            }
            let e = table.effects(gear).unwrap();
            assert_eq!(e.hand, max_hand);
            assert!(e.shirt);
            assert_eq!(e.float, game == Game::Lon);
            if game == Game::Pon {
                assert_eq!((e.attack(1), e.hp(501), e.arm), (5, 501, 0));
                assert!(!e.armor && !e.air && !e.barrier);
            } else {
                assert_eq!((e.attack(1), e.hp(501), e.arm), (1, 250, 1));
                assert!(e.armor && e.air && e.barrier);
            }
        }
    }
}
