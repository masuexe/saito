//! Read-only LoN JP chip and battle tables. All indices are internal IDs.
//! See rockmanexe-reverse/docs/mobile/notes/lon-battle-tables.md.
use crate::{Game, ScratchPad, animation::AnimationBank, inflate};
use encoding_rs::SHIFT_JIS;

const TIPS: usize = 271;
const FIRST: usize = 2;
const FIRST_PA: usize = 228;
const ATTACKS: usize = 367;
const PATTERNS: usize = 325;
const TRAJECTORIES: usize = 185;
const MOTIONS: u16 = 331;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Standard,
    Mega,
    Giga,
}

#[derive(Debug)]
pub struct Tip {
    pub id: u16,
    /// Entry 22 ends one row before the stats table.
    pub name: Option<String>,
    pub codes: Vec<u8>,
    pub icon: u8,
    pub sp_id: u8,
    pub sp_up: u8,
    pub kind: u8,
    pub sort_key: u8,
    pub power: u16,
    pub element: u8,
    pub rarity: u8,
    pub description_id: u8,
    pub memory: u8,
    pub attack_id: u16,
    /// The original tip_class field also marks three advances as Giga.
    pub raw_class: u8,
}

impl Tip {
    /// Only records in the chip-code directory can go into a folder.
    pub fn folder_class(&self) -> Option<Class> {
        if self.codes.is_empty() {
            return None;
        }
        match self.raw_class {
            1 => Some(Class::Standard),
            2 => Some(Class::Mega),
            3 => Some(Class::Giga),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chip {
    pub id: u8,
    /// 1..=26 for A..Z, 100 for *.
    pub code: u8,
}

#[derive(Debug)]
pub struct Recipe {
    pub ingredients: Vec<Chip>,
    pub result: u16,
}

#[derive(Debug)]
pub struct Catalog {
    tips: Vec<Tip>,
    recipes: Vec<Recipe>,
}

fn archive(sp: &ScratchPad<'_>, entry: usize, len: usize) -> Result<Vec<u8>, &'static str> {
    sp.entry(entry)
        .and_then(|bytes| inflate(bytes, len))
        .filter(|data| data.len() == len)
        .ok_or("invalid LoN battle archive")
}

fn words<const N: usize>(row: &[u8]) -> [u32; N] {
    let (words, _) = row.as_chunks::<4>();
    std::array::from_fn(|i| u32::from_be_bytes(words[i]))
}

impl Catalog {
    pub fn read(sp: &ScratchPad<'_>) -> Result<Self, &'static str> {
        if sp.game() != Game::Lon {
            return Err("expected a LoN ScratchPad");
        }
        let names = archive(sp, 22, (TIPS - 1) * 16)?;
        let names = names.as_chunks::<16>().0;
        let stats = archive(sp, 23, TIPS * 12)?;
        let mut tips = Vec::with_capacity(TIPS);
        for (id, row) in stats.as_chunks::<12>().0.iter().enumerate() {
            let [a, b, c] = words(row);
            let name = names
                .get(id)
                .map(|bytes| {
                    let end = bytes.iter().position(|&ch| ch == 0).unwrap_or(bytes.len());
                    SHIFT_JIS
                        .decode_without_bom_handling_and_without_replacement(&bytes[..end])
                        .filter(|s| !s.trim().is_empty() && !s.chars().any(char::is_control))
                        .map(|s| s.into_owned())
                        .ok_or("invalid LoN chip name")
                })
                .transpose()?;
            let attack_id = ((c >> 18) & 511) as u16;
            if usize::from(attack_id) >= ATTACKS {
                return Err("invalid LoN attack ID");
            }
            tips.push(Tip {
                id: id as u16,
                name,
                codes: Vec::new(),
                icon: a as u8,
                sp_id: (a >> 8) as u8,
                sp_up: (a >> 16) as u8,
                raw_class: (b & 7) as u8,
                kind: ((b >> 3) & 7) as u8,
                sort_key: (b >> 6) as u8,
                power: ((b >> 14) & 1023) as u16,
                element: ((b >> 24) & 15) as u8,
                rarity: (c & 7) as u8,
                description_id: (c >> 3) as u8,
                memory: ((c >> 11) & 127) as u8,
                attack_id,
            });
        }

        // Entries 20 and 21 are raw. The first two pairs identify busters.
        let list = sp
            .entry(21)
            .filter(|v| v.len() == 586 * 2)
            .ok_or("invalid LoN code table")?;
        let pairs = list.as_chunks::<2>().0;
        if pairs[..2] != [[0, 100], [1, 100]] || pairs.last() != Some(&[0, 0]) {
            return Err("invalid LoN code directory");
        }
        for &[id, code] in &pairs[2..pairs.len() - 1] {
            let id = usize::from(id);
            if !(FIRST..FIRST_PA).contains(&id)
                || !matches!(code, 1..=26 | 100)
                || tips[id].codes.contains(&code)
            {
                return Err("invalid LoN chip or code");
            }
            tips[id].codes.push(code);
        }
        if tips[FIRST..FIRST_PA]
            .iter()
            .any(|t| t.folder_class().is_none())
        {
            return Err("missing LoN chip codes or class");
        }

        let pa = sp
            .entry(20)
            .filter(|v| v.len() == 41 * 12)
            .ok_or("invalid LoN PA table")?;
        let mut recipes = Vec::with_capacity(41);
        for row in pa.as_chunks::<12>().0 {
            let [ids, codes, result] = words(row);
            if !(228..=262).contains(&result) || (ids >> 24 == 0 && codes >> 24 != 0) {
                return Err("invalid LoN PA record");
            }
            let mut ingredients = Vec::new();
            for (id, code) in ids
                .to_le_bytes()
                .into_iter()
                .zip(codes.to_le_bytes())
                .take(if ids >> 24 == 0 { 3 } else { 4 })
            {
                if !tips[usize::from(id)].codes.contains(&code) {
                    return Err("invalid LoN PA ingredient");
                }
                ingredients.push(Chip { id, code });
            }
            recipes.push(Recipe {
                ingredients,
                result: result as u16,
            });
        }
        Ok(Self { tips, recipes })
    }

    pub fn entries(&self) -> &[Tip] {
        &self.tips[FIRST..FIRST_PA]
    }

    /// Includes both buster shots, Program Advances and other internal records.
    pub fn tip(&self, id: u16) -> Option<&Tip> {
        self.tips.get(usize::from(id))
    }

    pub fn lookup(&self, chip: Chip) -> Option<&Tip> {
        self.tip(chip.id.into())
            .filter(|t| t.codes.contains(&chip.code))
    }

    pub fn recipes(&self) -> &[Recipe] {
        &self.recipes
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Trajectory {
    pub speed: [u8; 2],
    pub follow_up: [u16; 2],
    pub hit: u8,
    pub params: [u16; 2],
}

#[derive(Debug, Clone, Copy)]
pub struct Pattern {
    /// Attack.KouSet's param[0..12]. Slot 8 indexes entry 39.
    pub params: [u16; 12],
}

#[derive(Debug)]
pub struct Attack {
    pub motion: u16,
    pub effect: u16,
    pub hit: u16,
    pub delay: u8,
    pub warning: u8,
    pub reaction: u8,
    pub kan: bool,
    pub ana: bool,
    pub bure: bool,
    pub pattern_id: u16,
    pub stop_time: u16,
}

impl Attack {
    /// Duration of a finite action, independent of pauses and impact timing.
    pub fn motion_ticks(&self, bank: &AnimationBank) -> Option<usize> {
        let motion = bank.motions().get(usize::from(self.motion))?;
        (bank.game() == Game::Lon && !motion.looping()).then(|| motion.ticks())
    }
}

#[derive(Debug)]
pub struct BattleData {
    pub catalog: Catalog,
    attacks: Vec<Attack>,
    patterns: Vec<Pattern>,
    trajectories: Vec<Trajectory>,
}

impl BattleData {
    pub fn read(sp: &ScratchPad<'_>) -> Result<Self, &'static str> {
        let catalog = Catalog::read(sp)?;
        let mut attacks = Vec::with_capacity(ATTACKS);
        for row in archive(sp, 24, ATTACKS * 8)?.as_chunks::<8>().0 {
            let [a, b] = words(row);
            let attack = Attack {
                motion: (a & 511) as u16,
                effect: ((a >> 9) & 511) as u16,
                hit: ((a >> 18) & 511) as u16,
                delay: (b & 31) as u8,
                warning: ((b >> 5) & 3) as u8,
                reaction: ((b >> 7) & 3) as u8,
                kan: b & (1 << 9) != 0,
                ana: b & (1 << 10) != 0,
                bure: b & (1 << 11) != 0,
                pattern_id: ((b >> 12) & 511) as u16,
                // The original Waza constructor masks with 0x2ff, not 0x3ff.
                stop_time: ((b >> 21) & 0x2ff) as u16,
            };
            if attack.motion >= MOTIONS
                || attack.effect >= MOTIONS
                || attack.hit >= MOTIONS
                || usize::from(attack.pattern_id) >= PATTERNS
            {
                return Err("invalid LoN attack reference");
            }
            attacks.push(attack);
        }
        let mut patterns = Vec::with_capacity(PATTERNS);
        for row in archive(sp, 25, PATTERNS * 12)?.as_chunks::<12>().0 {
            let [a, b, c] = words(row);
            let params = [
                a & 31,
                a >> 5 & 31,
                a >> 10 & 31,
                a >> 15 & 15,
                a >> 19 & 3,
                b & 255,
                b >> 8 & 255,
                b >> 16 & 63,
                c & 511,
                c >> 9 & 63,
                c >> 15 & 127,
                c >> 22 & 511,
            ]
            .map(|v| v as u16);
            if usize::from(params[8]) >= TRAJECTORIES {
                return Err("invalid LoN trajectory ID");
            }
            patterns.push(Pattern { params });
        }
        let mut trajectories = Vec::with_capacity(TRAJECTORIES);
        for row in archive(sp, 39, TRAJECTORIES * 8)?.as_chunks::<8>().0 {
            let [a, b] = words(row);
            let follow_up = [((a >> 12) & 511) as u16, ((a >> 21) & 511) as u16];
            if follow_up.iter().any(|&id| usize::from(id) >= ATTACKS) {
                return Err("invalid LoN follow-up attack");
            }
            trajectories.push(Trajectory {
                speed: [(a & 63) as u8, ((a >> 6) & 63) as u8],
                follow_up,
                hit: (b & 3) as u8,
                params: [((b >> 3) & 511) as u16, ((b >> 12) & 511) as u16],
            });
        }
        Ok(Self {
            catalog,
            attacks,
            patterns,
            trajectories,
        })
    }

    pub fn attacks(&self) -> &[Attack] {
        &self.attacks
    }
    pub fn patterns(&self) -> &[Pattern] {
        &self.patterns
    }
    pub fn trajectories(&self) -> &[Trajectory] {
        &self.trajectories
    }

    pub fn attack_for(&self, tip: u16) -> Option<&Attack> {
        self.attacks
            .get(usize::from(self.catalog.tip(tip)?.attack_id))
    }
}

/// Read-only inspection of a single LoN Save(0) folder. This is separate
/// from battle loading. Never use player progress to derive network rules.
#[derive(Debug, PartialEq, Eq)]
pub struct SavedFolder {
    pub slots: [Chip; 30],
    pub regular: Option<usize>,
}

impl SavedFolder {
    pub fn read(sp: &ScratchPad<'_>, index: usize) -> Option<Self> {
        if index >= 4 {
            return None;
        }
        let catalog = Catalog::read(sp).ok()?;
        let list = sp.entry(21)?.as_chunks::<2>().0;
        let words = sp.payload[400..400 + 548 * 4].as_chunks::<4>().0;
        let word = |i: usize| u32::from_be_bytes(words[i]);
        let mut slots = [Chip { id: 0, code: 0 }; 30];
        for (i, slot) in slots.iter_mut().enumerate() {
            let packed = word(30 + index * 15 + i / 2);
            let pair = (packed >> (16 * (i % 2))) & 65535;
            let &[id, code] = list.get(pair as usize)?;
            *slot = Chip { id, code };
            catalog.lookup(*slot)?;
        }
        let regular = if index < 3 && word(514) & (1 << index) != 0 {
            let slot = word(511 + index) as usize;
            if slot >= slots.len() {
                return None;
            }
            Some(slot)
        } else {
            None
        };
        Some(Self { slots, regular })
    }
}
