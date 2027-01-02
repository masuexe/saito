//! DoJa folder and Custom Screen. Persist IDs and codes, never imported names.
use crate::{Game, ScratchPad, inflate};
use encoding_rs::SHIFT_JIS;

pub const SLOTS: usize = 30;
const LAST: u8 = 180;

/// Tip index and original code byte (A..Z = 1..26, * = 100).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Chip {
    pub id: u8,
    pub code: u8,
}

impl Chip {
    pub fn letter(self) -> Option<char> {
        match self.code {
            1..=26 => Some(char::from(b'A' + self.code - 1)),
            100 => Some('*'),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Standard,
    Mega,
    Giga,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    class: Class,
    pub id: u8,
    pub name: String,
    pub power: u16,
    pub memory: u8,
    pub element: u8,
    pub codes: Vec<u8>,
}

impl Info {
    pub fn class(&self) -> Class {
        self.class
    }

    fn pon_class(id: u8) -> Class {
        match id {
            ..=124 => Class::Standard,
            125..=176 => Class::Mega,
            _ => Class::Giga,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Catalog(Vec<Info>, Game);

impl Catalog {
    pub(super) fn from_lon(catalog: &crate::lon::Catalog) -> Self {
        Self(
            catalog
                .entries()
                .iter()
                .map(|tip| Info {
                    id: tip.id.try_into().expect("folder IDs fit in a byte"),
                    class: match tip.folder_class().expect("validated folder chip") {
                        crate::lon::Class::Standard => Class::Standard,
                        crate::lon::Class::Mega => Class::Mega,
                        crate::lon::Class::Giga => Class::Giga,
                    },
                    name: tip.name.clone().expect("validated chip name"),
                    power: tip.power,
                    element: tip.element,
                    memory: tip.memory,
                    codes: tip.codes.clone(),
                })
                .collect(),
            Game::Lon,
        )
    }

    pub fn read(sp: &ScratchPad<'_>) -> Result<Self, &'static str> {
        if sp.game() != Game::Pon {
            return Err("expected a PoN ScratchPad");
        }
        let read = |entry, len| {
            sp.entry(entry)
                .and_then(|raw| inflate(raw, len))
                .filter(|bytes| bytes.len() == len)
                .ok_or("invalid PoN chip archive")
        };
        let list = read(21, 510 * 2)?;
        let names = read(22, 212 * 16)?;
        let tips = read(23, 213 * 8)?;
        let mut chips = Vec::with_capacity(usize::from(LAST - 1));
        for id in 2..=LAST {
            let bytes = &names.as_chunks::<16>().0[usize::from(id)];
            let end = bytes.iter().position(|&c| c == 0).unwrap_or(bytes.len());
            let name = SHIFT_JIS
                .decode_without_bom_handling_and_without_replacement(&bytes[..end])
                .filter(|name| !name.trim().is_empty() && !name.chars().any(char::is_control))
                .ok_or("invalid PoN chip name")?;
            let row = tips.as_chunks::<8>().0[usize::from(id)];
            chips.push(Info {
                class: Info::pon_class(id),
                id,
                name: name.into_owned(),
                power: u16::from_be_bytes([row[2], row[3]]),
                memory: row[6],
                element: row[4] >> 4,
                codes: vec![],
            });
        }
        // Exclude the two buster records and final padding pair.
        let pairs = list.as_chunks::<2>().0;
        if pairs[..2] != [[0, 100], [1, 100]] || pairs[509] != [0, 0] {
            return Err("unexpected PoN code directory");
        }
        for &[id, code] in &pairs[2..509] {
            let Some(info) = id
                .checked_sub(2)
                .and_then(|i| chips.get_mut(usize::from(i)))
            else {
                return Err("invalid PoN chip ID");
            };
            if (Chip { id, code }).letter().is_none() || info.codes.contains(&code) {
                return Err("invalid PoN chip code");
            }
            info.codes.push(code);
        }
        if chips.iter().any(|c| c.codes.is_empty()) {
            return Err("missing PoN chip codes");
        }
        Ok(Self(chips, Game::Pon))
    }
    /// A Saito practice folder, using compatible codes present in the
    /// selected import. It does not modify or require a saved folder.
    pub fn starter(&self) -> Result<Folder, FolderError> {
        let mut slots = [Chip { id: 0, code: 0 }; SLOTS];
        let ids = if self.1 == Game::Lon {
            [2, 3, 5, 8, 11, 12, 15, 18, 21, 36, 45, 68, 70, 120, 139]
        } else {
            [2, 3, 4, 8, 9, 10, 11, 12, 15, 39, 40, 41, 42, 43, 94]
        };
        for (i, id) in ids.into_iter().enumerate() {
            let info = self.info(id).ok_or(FolderError::Unknown(2 * i))?;
            for copy in 0..2 {
                let code = [5, 2, 3, 19, 100]
                    .into_iter()
                    .filter(|code| info.codes.contains(code))
                    .nth(copy)
                    .unwrap_or(info.codes[0]);
                slots[i * 2 + copy] = Chip { id, code };
            }
        }
        Folder::new(self, slots, None, Limits::default())
    }

    pub fn entries(&self) -> &[Info] {
        &self.0
    }
    pub fn info(&self, id: u8) -> Option<&Info> {
        self.0.get(usize::from(id.checked_sub(2)?))
    }
    pub fn lookup(&self, chip: Chip) -> Option<&Info> {
        self.info(chip.id).filter(|c| c.codes.contains(&chip.code))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub mega: u8,
    pub giga: u8,
    pub memory: u8,
}

impl Limits {
    /// Saito battle builds use the full regular-chip memory allowance.
    pub const BATTLE: Self = Self {
        mega: 5,
        giga: 1,
        memory: 99,
    };
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            memory: 4,
            ..Self::BATTLE
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderError {
    Unknown(usize),
    Copies(usize),
    ClassLimit(Class),
    RegularSlot,
    Memory { required: u8 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    slots: [Chip; SLOTS],
    regular: Option<usize>,
}

impl Folder {
    pub fn new(
        catalog: &Catalog,
        slots: [Chip; SLOTS],
        regular: Option<usize>,
        limits: Limits,
    ) -> Result<Self, FolderError> {
        Self::validate_draft(catalog, &slots.map(Some), regular, limits)?;
        Ok(Self { slots, regular })
    }

    /// Apply the same copy, class and regular-chip limits during editing.
    /// Empty slots are allowed only in a draft. A battle still needs Folder::new.
    pub fn validate_draft(
        catalog: &Catalog,
        slots: &[Option<Chip>; SLOTS],
        regular: Option<usize>,
        limits: Limits,
    ) -> Result<(), FolderError> {
        let mut copies = [0u8; 256];
        let (mut mega, mut giga) = (0, 0);
        for (i, &slot) in slots.iter().enumerate() {
            let Some(chip) = slot else { continue };
            let info = catalog.lookup(chip).ok_or(FolderError::Unknown(i))?;
            let count = &mut copies[chip.id as usize];
            *count += 1;
            let class = info.class();
            if *count > if class == Class::Standard { 4 } else { 1 } {
                return Err(FolderError::Copies(i));
            }
            match class {
                Class::Standard => {}
                Class::Mega => mega += 1,
                Class::Giga => giga += 1,
            }
            if mega > limits.mega || giga > limits.giga {
                return Err(FolderError::ClassLimit(class));
            }
        }
        if let Some(i) = regular {
            let chip = slots
                .get(i)
                .copied()
                .flatten()
                .ok_or(FolderError::RegularSlot)?;
            let required = catalog.lookup(chip).ok_or(FolderError::Unknown(i))?.memory;
            if required > limits.memory {
                return Err(FolderError::Memory { required });
            }
        }
        Ok(())
    }
    pub fn slots(&self) -> &[Chip; SLOTS] {
        &self.slots
    }
    pub fn regular(&self) -> Option<usize> {
        self.regular
    }
    pub fn hand(&self, seed: u64) -> Hand {
        let mut hand = Hand {
            folder: self.clone(),
            used: 0,
            origins: [0; 10],
            slots: [None; 10],
            size: 5,
            random: (seed ^ MULTIPLIER) & MASK,
        };
        if let Some(index) = self.regular {
            hand.draw(0, index);
        }
        hand.refill();
        hand
    }
}

const MULTIPLIER: u64 = 0x5deece66d;
const MASK: u64 = (1 << 48) - 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hand {
    folder: Folder,
    used: u32,
    origins: [usize; 10],
    slots: [Option<Chip>; 10],
    size: usize,
    random: u64,
}

impl Hand {
    pub fn slots(&self) -> &[Option<Chip>] {
        &self.slots[..self.size]
    }
    pub fn remaining(&self) -> usize {
        SLOTS - self.used.count_ones() as usize
    }
    fn draw(&mut self, slot: usize, index: usize) {
        self.origins[slot] = index;
        self.used |= 1 << index;
        self.slots[slot] = Some(self.folder.slots[index]);
    }
    /// java.util.Random.nextInt() >>> 1, followed by Folder.RandSet's
    /// modulo and retry on already-used folder positions.
    pub fn refill(&mut self) {
        for slot in 0..self.size {
            if self.remaining() == 0 {
                break;
            }
            if self.slots[slot].is_some() {
                continue;
            }
            loop {
                self.random = self.random.wrapping_mul(MULTIPLIER).wrapping_add(11) & MASK;
                let index = ((self.random >> 17) % SLOTS as u64) as usize;
                if self.used & (1 << index) == 0 {
                    self.draw(slot, index);
                    break;
                }
            }
        }
    }
    /// Match the entire selection by ID or by one shared non-wildcard code.
    /// A wildcard cannot bridge two different non-wildcard codes.
    pub fn selection(&self, order: &[usize]) -> Option<Vec<Chip>> {
        if order.len() > 5 {
            return None;
        }
        let mut picked = Vec::with_capacity(order.len());
        let mut seen = 0u16;
        let mut code = None;
        let mut same_code = true;
        for &slot in order {
            let chip = (*self.slots().get(slot)?)?;
            if seen & (1 << slot) != 0 {
                return None;
            }
            seen |= 1 << slot;
            if chip.code != 100 && *code.get_or_insert(chip.code) != chip.code {
                same_code = false;
            }
            picked.push(chip);
        }
        (same_code || picked.windows(2).all(|pair| pair[0].id == pair[1].id)).then_some(picked)
    }
    pub(super) fn compact(&mut self) {
        let mut next = 0;
        for i in 0..self.size {
            if self.slots[i].is_some() {
                self.slots.swap(next, i);
                self.origins.swap(next, i);
                next += 1;
            }
        }
    }
    fn return_slot(&mut self, i: usize) {
        if self.slots[i].take().is_some() {
            self.used &= !(1 << self.origins[i]);
        }
    }
    pub(super) fn resize(&mut self, size: usize) {
        for i in size..self.size {
            self.return_slot(i);
        }
        self.size = size;
    }
    pub(super) fn shuffle(&mut self, selected: &[usize]) {
        for i in 0..self.size {
            if !selected.contains(&i) {
                self.return_slot(i);
            }
        }
        self.refill();
    }

    pub(super) fn add(&mut self, order: &[usize]) -> Option<()> {
        if order.is_empty() || self.size == 10 {
            return None;
        }
        self.confirm(order)?;
        self.size = (self.size + order.len()).min(10);
        self.compact();
        Some(())
    }

    pub fn confirm(&mut self, order: &[usize]) -> Option<Vec<Chip>> {
        let picked = self.selection(order)?;
        self.remove(order);
        Some(picked)
    }
    pub(super) fn remove(&mut self, order: &[usize]) {
        for &slot in order {
            self.slots[slot] = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> Catalog {
        Catalog(
            (2..=LAST)
                .map(|id| Info {
                    class: Info::pon_class(id),
                    id,
                    name: id.to_string(),
                    power: 0,
                    memory: 5,
                    element: 0,
                    codes: vec![1, 2, 3, 4, 100],
                })
                .collect(),
            Game::Pon,
        )
    }
    fn slots() -> [Chip; SLOTS] {
        std::array::from_fn(|i| Chip {
            id: i as u8 + 2,
            code: 1,
        })
    }

    #[test]
    fn draft_checks_nonempty_slots_and_regular_target() {
        let c = catalog();
        let mut slots = [None; SLOTS];
        let check = |slots: &[Option<Chip>; SLOTS], reg| {
            Folder::validate_draft(&c, slots, reg, Limits::default())
        };
        assert_eq!(check(&slots, None), Ok(()));
        assert_eq!(check(&slots, Some(0)), Err(FolderError::RegularSlot));
        for (i, code) in [1, 2, 3, 4, 100].into_iter().enumerate() {
            slots[2 * i] = Some(Chip { id: 2, code });
        }
        assert_eq!(check(&slots, None), Err(FolderError::Copies(8)));
    }

    #[test]
    fn folder_caps_count_ids_across_codes() {
        let c = catalog();
        let check = |s| Folder::new(&c, s, None, Limits::default());
        let mut s = slots();
        for (i, code) in [1, 2, 3, 4, 100].into_iter().enumerate() {
            s[i] = Chip { id: 2, code };
            if i < 4 {
                assert!(check(s).is_ok());
            }
        }
        assert_eq!(check(s), Err(FolderError::Copies(4)));
        for (id, limit, class) in [(125, 5, Class::Mega), (177, 1, Class::Giga)] {
            let mut s = slots();
            s[0].id = id;
            s[1].id = id;
            assert_eq!(check(s), Err(FolderError::Copies(1)));
            for (i, slot) in s.iter_mut().enumerate().take(limit + 1) {
                slot.id = id + i as u8;
            }
            assert_eq!(check(s), Err(FolderError::ClassLimit(class)));
        }
        for bad in [
            Chip { id: 0, code: 100 },
            Chip { id: 181, code: 1 },
            Chip { id: 5, code: 0 },
        ] {
            let mut s = slots();
            s[9] = bad;
            assert_eq!(check(s), Err(FolderError::Unknown(9)));
        }
    }

    #[test]
    fn java_draw_matches_both_jars_and_exhausts_once() {
        let c = catalog();
        assert_eq!(
            Folder::new(&c, slots(), Some(3), Limits::default()),
            Err(FolderError::Memory { required: 5 })
        );
        let folder = Folder::new(
            &c,
            slots(),
            Some(3),
            Limits {
                memory: 5,
                ..Limits::default()
            },
        )
        .unwrap();
        let mut hand = folder.hand(721);
        let indices = |h: &Hand| {
            h.slots()
                .iter()
                .map(|c| c.unwrap().id - 2)
                .collect::<Vec<_>>()
        };
        assert_eq!(indices(&hand), [3, 13, 27, 26, 22]);
        let mut all = hand.confirm(&[2, 0]).unwrap();
        hand.refill();
        assert_eq!(indices(&hand), [14, 13, 11, 26, 22]);
        while hand.slots().iter().any(Option::is_some) {
            let order: Vec<_> = hand
                .slots()
                .iter()
                .enumerate()
                .filter_map(|(i, c)| c.map(|_| i))
                .collect();
            all.extend(hand.confirm(&order).unwrap());
            hand.refill();
        }
        all.sort_by_key(|c| c.id);
        assert_eq!(all, slots());
        assert_eq!(hand.remaining(), 0);
    }

    #[test]
    fn mixed_codes_require_one_id_and_rejection_is_atomic() {
        let mut hand = Folder::new(&catalog(), slots(), None, Limits::default())
            .unwrap()
            .hand(42);
        for (i, (id, code)) in [(2, 1), (2, 2), (3, 1), (4, 100), (2, 100)]
            .into_iter()
            .enumerate()
        {
            hand.slots[i] = Some(Chip { id, code });
        }
        for order in [
            &[0, 1, 3][..],
            &[3, 0, 1],
            &[0, 4, 2, 1],
            &[0, 0],
            &[5],
            &[usize::MAX],
        ] {
            let before = hand.clone();
            assert!(hand.confirm(order).is_none());
            assert_eq!(hand, before);
        }
        for order in [&[0, 1, 4][..], &[3, 2, 0], &[0, 2, 4, 3], &[3, 4, 1]] {
            assert!(hand.selection(order).is_some());
        }
        let picked = hand.confirm(&[3, 2, 0]).unwrap();
        assert_eq!(picked.iter().map(|c| c.id).collect::<Vec<_>>(), [4, 3, 2]);
        assert!(hand.confirm(&[3]).is_none());
    }
}
