//! Building a player's hand from their selection (`sub_8029110`): the
//! invalid-chip rule, Program Advances, and the modifier chips that fold
//! into the chip before them. See docs/engine/custom-screen.md §5.

use super::folder::FolderChip;
use super::library::Library;
use crate::content::{ChipClass, ChipCode, ChipFlags, ChipModifier, Element, Recipe};
use crate::hand::ChipHand;
use saito_content_api::ChipHandle;

/// The marks the builder leaves in a hand entry (`ChipHand::modifiers`).
/// What a mark does at the chip's use is its game's to say (the chip-use
/// rules' `mark_damage` and `mark_heals`), and a game's screen may mark a
/// pick with others (`Pick::marks`: EXE5's capsules, EXE4's chip offered
/// again).
pub mod modifier_bits {
    /// The chip is the folder's Regular chip.
    pub const REGULAR: u8 = 0x01;
    /// A paralyzing modifier chip folded in (EXE6's WhiCapsl).
    pub const PARALYZE: u8 = 0x02;
    /// An uninstalling modifier chip folded in (EXE6's Uninstll).
    pub const UNINSTALL: u8 = 0x04;
}

/// Program Advances a player has formed this round (once each), by the
/// result's place among them (`Library::advance_index`; the original's bit
/// is the result's place in its chip table past the last Giga chip). The
/// content's Program Advances of every game have their own bits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ProgramAdvancesUsed(pub u64);

impl ProgramAdvancesUsed {
    /// `sub_8029652`: spend a Program Advance; false if it was spent.
    fn spend(&mut self, index: u8) -> bool {
        let bit = 1u64 << index;
        let fresh = self.0 & bit == 0;
        self.0 |= bit;
        fresh
    }
}

/// A picked chip as the builder takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Pick {
    /// The chip as it counts (after `screen::checked`).
    pub chip: FolderChip,
    pub regular: bool,
    /// The marks the pick carries into the hand: what a button mixed into
    /// it (the slot's `marks`: EXE5's capsules) and its offer's own (EXE4's
    /// chip offered again, 0x0801F0B8).
    pub marks: u8,
    /// Whether the hand's selection lists it: a chip dealt or offered, not
    /// one a picked button puts in the hand (EXE4's soul's, which
    /// 0x0801F11C leaves out, its chip of family 15) nor an offer that says
    /// it isn't (EXE4's chip offered again, 0x0801F118).
    pub listed: bool,
    /// Whether the Program Advance animation shows its code: a chip's, not
    /// one a picked button puts in the hand (EXE4's soul's, which
    /// 0x0801E710 shows without one, as every chip from 0x160 on).
    pub coded: bool,
}

/// One entry of the hand being built (the work area `dword_2033000`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Entry {
    id: Option<ChipHandle>,
    damage: u16,
    bonus: u16,
    modifiers: u8,
}

const EMPTY: Entry = Entry { id: None, damage: 0, bonus: 0, modifiers: 0 };

/// What the builder made.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Built {
    pub hand: ChipHand,
    /// The Program Advance that formed (its animation lists the picks).
    pub program_advance: Option<FormedAdvance>,
}

/// A Program Advance formed at OK: what its animation shows
/// (`sub_802B6F2`'s arguments).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FormedAdvance {
    pub chip: ChipHandle,
    /// Chips picked: every one the hand holds, those its selection doesn't
    /// list too (EXE4's soul's chip, a chip offered again).
    pub picks: u8,
    /// Where the recipe's chips start among them, and how many.
    pub start: u8,
    pub len: u8,
    /// What the animation lists, the picks in order (EXE4's 0x0801F390
    /// copies the whole hand to the screen's +0x34 for it, a unison's soul
    /// chip first: the recipe's rows are where `start` counts them).
    pub names: [Option<AdvanceName>; 6],
}

/// A name in the Program Advance animation: a pick's chip, and its code
/// where the animation shows one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AdvanceName {
    pub chip: ChipHandle,
    pub code: Option<crate::content::ChipCode>,
}

/// Build a hand from the picked chips, in pick order (`sub_8029110`),
/// with each chip's damage from `damage`. `turn`: the screen's number in
/// the round (1 = first). `own_gauges`: battle flag 0x40 (the
/// recipes only it tries count).
pub fn build(
    picks: &[Pick],
    turn: u8,
    pa_used: &mut ProgramAdvancesUsed,
    library: &dyn Library,
    own_gauges: bool,
    pa_limit: crate::setup::PaLimit,
    damage: impl Fn(ChipHandle) -> u16,
) -> Built {
    let mut entries = [EMPTY; 6];
    // (The selection: the picks it lists, closed up, 0x0801F110.)
    let mut raw = [None; 6];
    for (at, p) in raw.iter_mut().zip(picks.iter().filter(|p| p.listed)) {
        *at = Some(p.chip);
    }
    for (i, p) in picks.iter().enumerate() {
        entries[i] = Entry {
            id: Some(p.chip.id),
            damage: damage(p.chip.id),
            bonus: 0,
            modifiers: if p.regular { modifier_bits::REGULAR } else { 0 } | p.marks,
        };
    }
    let mut program_advance = None;
    let rules = library.layout().program_advances;
    if !picks.is_empty() {
        let chips: Vec<FolderChip> = picks.iter().map(|p| p.chip).collect();
        if let Some((result, start, len)) = find_program_advance(&chips, pa_used, library, own_gauges, pa_limit) {
            // sub_80292CC: the recipe's chips become the Program Advance;
            // it is the Regular chip if one of them was (EXE4's 0x0801F404
            // clears its flags: never).
            let modifiers = if rules.keeps_regular {
                let regular = entries[start..start + len].iter().fold(0, |m, e| m | (e.modifiers & modifier_bits::REGULAR));
                entries[start].modifiers | regular
            } else {
                0
            };
            entries[start] = Entry { id: Some(result), damage: damage(result), bonus: 0, modifiers };
            // The entries after the recipe move up behind it, up to and
            // with the end marker; what lay past it stays (EXE6's), or is
            // cleared to the selection's end (EXE4's 0x0801F41E).
            shift_up(&mut entries, start + 1, start + len);
            if rules.clears_past_end {
                let end = picks.len() - len + 1;
                for e in &mut entries[end..=picks.len().min(5)] {
                    *e = Entry { bonus: e.bonus, ..EMPTY };
                }
            }
            let names = std::array::from_fn(|i| picks.get(i).map(|p| AdvanceName { chip: p.chip.id, code: p.coded.then_some(p.chip.code) }));
            program_advance =
                Some(FormedAdvance { chip: result, picks: picks.len() as u8, start: start as u8, len: len as u8, names });
        }
        fold_modifiers(&mut entries, library);
        fold_absorbers(&mut entries, library);
    }
    let hand = ChipHand {
        cursor: 0,
        ids: entries.map(|e| e.id),
        damage: entries.map(|e| e.damage),
        attack_bonus: entries.map(|e| e.bonus),
        charge_bonus: [0; 6],
        selection: raw,
        turn: [turn.wrapping_sub(1); 6],
        modifiers: entries.map(|e| e.modifiers),
    };
    Built { hand, program_advance }
}

/// `sub_8029520`: the first Program Advance in the selection, trying each
/// start position in turn and the recipes in table order; one already
/// formed this round is passed over where each forms once a round (EXE4's
/// 0x0801F390 keeps no record), and one only battle flag 0x40 tries
/// without it (EXE5's 0x080251DC: its full table with the flag, the
/// netbattles' without). Returns (result, start, length).
fn find_program_advance(
    chips: &[FolderChip],
    used: &mut ProgramAdvancesUsed,
    library: &dyn Library,
    own_gauges: bool,
    pa_limit: crate::setup::PaLimit,
) -> Option<(ChipHandle, usize, usize)> {
    let once_total = pa_limit == crate::setup::PaLimit::OnceTotal;
    if once_total && used.0 != 0 {
        return None;
    }
    let once = once_total || pa_limit == crate::setup::PaLimit::OnceEach || library.layout().program_advances.once_a_round;
    if library.layout().program_advances.longest_first {
        for target_len in (3..=chips.len().min(5)).rev() {
            for start in 0..=chips.len() - target_len {
                let window = &chips[start..start + target_len];
                for pa in library.program_advances() {
                    if pa.operation_battle_only && !own_gauges {
                        continue;
                    }
                    if pa.recipe.len() != target_len || !recipe_matches(&pa.recipe, window) {
                        continue;
                    }
                    if !once || used.spend(library.advance_index(pa.result)) {
                        return Some((pa.result, start, target_len));
                    }
                }
            }
        }
        return None;
    }
    for start in 0..chips.len().saturating_sub(2) {
        let rest = &chips[start..];
        for pa in library.program_advances() {
            if pa.operation_battle_only && !own_gauges {
                continue;
            }
            let len = pa.recipe.len();
            if rest.len() < len || !recipe_matches(&pa.recipe, &rest[..len]) {
                continue;
            }
            if !once || used.spend(library.advance_index(pa.result)) {
                return Some((pa.result, start, len));
            }
        }
    }
    None
}

fn recipe_matches(recipe: &Recipe, chips: &[FolderChip]) -> bool {
    match *recipe {
        Recipe::Sequence(ref ids) => chips.iter().zip(ids).all(|(c, &id)| c.id == id),
        Recipe::CodeRun { chip, .. } => chips.iter().all(|c| c.id == chip) && codes_run(chips),
        Recipe::CodedSequence(ref items) => chips.len() == items.len() && chips.iter().zip(items).all(|(c, req)| c.id == req.id && c.code == req.code),
    }
}

/// `sub_80295C8`'s code test: the codes go up by one in pick order, and
/// at most one `*` stands in for the code it needs.
fn codes_run(chips: &[FolderChip]) -> bool {
    let codes: Vec<i32> = chips.iter().map(|c| c.code.0 as i32).collect();
    let star = ChipCode::ASTERISK.0 as i32;
    let last = codes.len() - 1;
    // Walk back from the last chip, which a `*` makes the one after its
    // predecessor.
    let mut expected = if codes[last] == star && last > 0 { codes[last - 1] + 1 } else { codes[last] };
    let mut stars = 0;
    for i in (0..=last).rev() {
        if codes[i] == star {
            stars += 1;
        } else if codes[i] != expected {
            return false;
        }
        if i > 0 {
            expected -= 1;
        }
    }
    stars <= 1 && expected >= 0
}

/// Whether modifier `m` applies to a chip of `flags` and `element` right before it
/// (`sub_8029224` / EXE3 `0x0800F9E0`'s test).
fn applies(m: ChipModifier, flags: ChipFlags, traits: crate::content::ChipTraits, element: Element) -> bool {
    if traits.has(crate::content::ChipTraits::NO_PLUS_MODIFIER) {
        return false;
    }
    match m {
        ChipModifier::AttackPlus => flags.has(ChipFlags::HAS_DAMAGE),
        ChipModifier::FirePlus => flags.has(ChipFlags::HAS_DAMAGE) && element == Element::Fire,
        ChipModifier::AquaPlus => flags.has(ChipFlags::HAS_DAMAGE) && element == Element::Aqua,
        ChipModifier::ElecPlus => flags.has(ChipFlags::HAS_DAMAGE) && element == Element::Elec,
        ChipModifier::WoodPlus => flags.has(ChipFlags::HAS_DAMAGE) && element == Element::Wood,
        ChipModifier::NaviPlus => flags.has(ChipFlags::NAVI),
        ChipModifier::Paralyze => flags.has(ChipFlags::HAS_DAMAGE),
        ChipModifier::Uninstall => flags.has(ChipFlags::HAS_DAMAGE) && !flags.has(ChipFlags::DIMMING),
    }
}

/// Whether chip `chip`, picked right after `prev` (none: picked first),
/// stays in the hand as an entry of its own as OK builds it: it is a
/// modifier ([`crate::content::ChipData::modifier`]) and doesn't apply to
/// `prev` ([`fold_modifiers`]'s test; a Program Advance the picks form
/// aside). A chip that isn't a modifier never does.
pub fn stays_unfolded(library: &dyn Library, prev: Option<ChipHandle>, chip: ChipHandle) -> bool {
    let (flags, traits, element) = prev.map_or((ChipFlags(0), crate::content::ChipTraits(0), Element::Null), |p| {
        let d = library.chip(p);
        (d.flags, d.traits, d.element)
    });
    library.chip(chip).modifier.is_some_and(|m| !applies(m, flags, traits, element))
}

/// `sub_8029224`: a modifier right after a chip it applies to folds into
/// it and leaves the hand. Chained modifiers stack; the first chip never
/// folds.
fn fold_modifiers(entries: &mut [Entry; 6], library: &dyn Library) {
    let mut i = 1;
    while i < entries.len()
        && let Some(id) = entries[i].id
    {
        let Some(m) = library.chip(id).modifier else {
            i += 1;
            continue;
        };
        let (prev_flags, prev_traits, prev_element) =
            entries[i - 1].id.map_or((ChipFlags(0), crate::content::ChipTraits(0), Element::Null), |p| {
                let d = library.chip(p);
                (d.flags, d.traits, d.element)
            });
        if !applies(m, prev_flags, prev_traits, prev_element) {
            i += 1;
            continue;
        }
        match m {
            ChipModifier::AttackPlus
            | ChipModifier::FirePlus
            | ChipModifier::AquaPlus
            | ChipModifier::ElecPlus
            | ChipModifier::WoodPlus
            | ChipModifier::NaviPlus => entries[i - 1].bonus += entries[i].damage,
            ChipModifier::Paralyze => entries[i - 1].modifiers |= modifier_bits::PARALYZE,
            ChipModifier::Uninstall => entries[i - 1].modifiers |= modifier_bits::UNINSTALL,
        }
        // (EXE4's 0x0801F17E: the modifier's Regular chip mark stays, on the
        // chip it folded into.)
        if library.layout().modifier_passes_regular {
            entries[i - 1].modifiers |= entries[i].modifiers & modifier_bits::REGULAR;
        }
        shift_up(entries, i, i + 1);
    }
}

/// `A6BE 0x0800F878` (`GaiaSwrd` / `GaiaBlad`): at Custom Screen commit,
/// the first chip with [`ChipTraits::ABSORBS_FOLLOWING`] consumes every
/// following non-PA chip in the hand, adding `(damage + bonus)` of
/// fixed-damage / Navi chips (excluding variable-damage and
/// [`ChipTraits::NO_PLUS_MODIFIER`] chips) into its own damage, while
/// Program Advances stay (clearing their bonus) and scanning continues
/// past them.
fn fold_absorbers(entries: &mut [Entry; 6], library: &dyn Library) {
    let Some(i) = entries.iter().position(|e| {
        e.id.is_some_and(|id| library.chip(id).traits.has(crate::content::ChipTraits::ABSORBS_FOLLOWING))
    }) else {
        return;
    };
    let mut j = i + 1;
    while j < entries.len() {
        let Some(cid) = entries[j].id else {
            break;
        };
        let d = library.chip(cid);
        if d.class == ChipClass::ProgramAdvance {
            entries[j].bonus = 0;
            j += 1;
            continue;
        }
        if (d.flags.has(ChipFlags::HAS_DAMAGE) || d.flags.has(ChipFlags::NAVI))
            && !d.flags.has(ChipFlags::DAMAGE_SHOWN_VARIABLE)
            && !d.traits.has(crate::content::ChipTraits::NO_PLUS_MODIFIER)
        {
            let add = entries[j].damage.saturating_add(entries[j].bonus);
            entries[i].damage = entries[i].damage.saturating_add(add);
        }
        entries.copy_within(j + 1.., j);
        entries[entries.len() - 1] = EMPTY;
    }
}

/// The game's way of taking entries out: entries from `from` move to
/// `to` onward, one by one, up to and with the end marker; entries past
/// the end marker keep what they held, and each entry keeps its bonus
/// (only the chip, damage and modifiers move).
fn shift_up(entries: &mut [Entry; 6], to: usize, from: usize) {
    let (mut dst, mut src) = (to, from);
    loop {
        let e = entries.get(src).copied().unwrap_or(EMPTY);
        let bonus = entries[dst].bonus;
        entries[dst] = Entry { bonus, ..e };
        if e.id.is_none() {
            return;
        }
        dst += 1;
        src += 1;
    }
}

/// Chips a player sent in a round, by class (`dword_20367E0`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ClassCounts {
    pub standard: u8,
    pub mega: u8,
    pub giga: u8,
}

/// `sub_802A4FC`: the classes of the chips a sent hand was picked from
/// (Program Advance parts and modifiers each count; invalid chips don't),
/// added to the round's counts. The Mega and Giga counts are what the
/// invalid-chip rule checks next time.
pub fn count_classes(hand: &ChipHand, uses: &mut ClassCounts, library: &dyn Library) {
    for c in hand.selection.iter().map_while(|c| *c) {
        let count = match library.chip(c.id).class {
            ChipClass::Standard => &mut uses.standard,
            ChipClass::Mega => &mut uses.mega,
            ChipClass::Giga => &mut uses.giga,
            _ => continue,
        };
        *count = count.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use crate::custom::library::testing::ChipId;
    use super::*;
    use crate::custom::library::testing::{EVERY_CODE, TestLibrary, chip};
    use crate::content::{ChipData, ProgramAdvance};

    const NONE: u16 = 0xFFFF;

    /// Hand ids from made-up numbers (the test library's handles), NONE
    /// for an empty entry.
    fn ids<const N: usize>(v: [u16; N]) -> [Option<ChipHandle>; N] {
        v.map(|id| (id != NONE).then_some(ChipHandle(id)))
    }

    // Made-up chips: 1 a damaging chip, 2 one without damage, 3 a dimming
    // chip, 4 a navi chip, and the modifiers; the Program Advance 0x140
    // is three of chip 1 in a code run, 0x141 the sequence 2, 1, 2.
    const CANNON: ChipId = 1;
    const QUIET: ChipId = 2;
    const DIMMING: ChipId = 3;
    const NAVI: ChipId = 4;
    const FIRE_HIT: ChipId = 5;
    const AQUA_HIT: ChipId = 6;
    const NO_PLUS: ChipId = 7;
    const GAIA: ChipId = 8;
    const VAR_DMG: ChipId = 9;

    fn library() -> TestLibrary {
        let damaging = chip(ChipClass::Standard, EVERY_CODE, ChipFlags::HAS_DAMAGE, 40);
        TestLibrary::new(
            vec![
                (CANNON, damaging),
                (QUIET, chip(ChipClass::Standard, EVERY_CODE, 0, 0)),
                (DIMMING, chip(ChipClass::Standard, EVERY_CODE, ChipFlags::HAS_DAMAGE | ChipFlags::DIMMING, 30)),
                (NAVI, chip(ChipClass::Mega, EVERY_CODE, ChipFlags::NAVI, 100)),
                (FIRE_HIT, ChipData { element: Element::Fire, ..chip(ChipClass::Standard, EVERY_CODE, ChipFlags::HAS_DAMAGE, 80) }),
                (AQUA_HIT, ChipData { element: Element::Aqua, ..chip(ChipClass::Standard, EVERY_CODE, ChipFlags::HAS_DAMAGE, 60) }),
                (
                    NO_PLUS,
                    ChipData {
                        element: Element::Fire,
                        traits: crate::content::ChipTraits(crate::content::ChipTraits::NO_PLUS_MODIFIER),
                        ..chip(ChipClass::Mega, EVERY_CODE, ChipFlags::HAS_DAMAGE | ChipFlags::VARIABLE_DAMAGE, 0)
                    },
                ),
                (
                    GAIA,
                    ChipData {
                        element: Element::Wood,
                        traits: crate::content::ChipTraits(crate::content::ChipTraits::ABSORBS_FOLLOWING),
                        ..chip(ChipClass::Mega, EVERY_CODE, ChipFlags::HAS_DAMAGE, 100)
                    },
                ),
                (VAR_DMG, chip(ChipClass::Standard, EVERY_CODE, ChipFlags::HAS_DAMAGE | ChipFlags::DAMAGE_SHOWN_VARIABLE | ChipFlags::VARIABLE_DAMAGE, 0)),
                (0xC0, modifier(ChipModifier::AttackPlus, 10)),
                (0xC1, modifier(ChipModifier::NaviPlus, 20)),
                (0xC4, modifier(ChipModifier::FirePlus, 30)),
                (0xC5, modifier(ChipModifier::AquaPlus, 30)),
                (0xB8, modifier(ChipModifier::Paralyze, 0)),
                (0xB9, modifier(ChipModifier::Uninstall, 0)),
                (0x140, chip(ChipClass::ProgramAdvance, EVERY_CODE, ChipFlags::HAS_DAMAGE, 300)),
                (0x141, chip(ChipClass::ProgramAdvance, EVERY_CODE, ChipFlags::HAS_DAMAGE, 200)),
            ],
            vec![
                ProgramAdvance {
                    result: ChipHandle(0x141),
                    recipe: Recipe::Sequence(vec![ChipHandle(QUIET), ChipHandle(CANNON), ChipHandle(QUIET)]),
                    operation_battle_only: false,
                },
                ProgramAdvance {
                    result: ChipHandle(0x140),
                    recipe: Recipe::CodeRun { chip: ChipHandle(CANNON), count: 3 },
                    operation_battle_only: false,
                },
            ],
        )
    }

    /// A modifier chip (the ids are made up too).
    fn modifier(m: ChipModifier, damage: u16) -> ChipData {
        ChipData { modifier: Some(m), ..chip(ChipClass::Standard, EVERY_CODE, 0, damage) }
    }

    fn pick(id: ChipId, code: u8) -> Pick {
        Pick { chip: FolderChip::new(ChipHandle(id), ChipCode(code)), regular: false, marks: 0, listed: true, coded: true }
    }

    fn built(picks: &[Pick]) -> Built {
        let lib = library();
        build(picks, 1, &mut ProgramAdvancesUsed::default(), &lib, false, crate::setup::PaLimit::Default, |id| lib.chip(id).damage)
    }

    #[test]
    fn code_runs() {
        let run =
            |codes: &[u8]| codes_run(&codes.iter().map(|&c| FolderChip::new(ChipHandle(1), ChipCode(c))).collect::<Vec<_>>());
        const STAR: u8 = 26;
        assert!(run(&[0, 1, 2]));
        assert!(run(&[0, STAR, 2]));
        assert!(run(&[STAR, 1, 2]));
        assert!(run(&[0, 1, STAR]));
        assert!(!run(&[STAR, 0, 1]));
        assert!(!run(&[0, 0, 0]));
        assert!(!run(&[1, 0, 2]));
        assert!(!run(&[0, STAR, STAR]));
    }

    #[test]
    fn program_advance_once_a_round() {
        // Chip 1 in codes A, B, C forms 0x140; the Regular chip among the
        // parts makes it the Regular chip.
        let mut picks = [pick(CANNON, 0), pick(CANNON, 1), pick(CANNON, 2)];
        picks[1].regular = true;
        let lib = library();
        let mut used = ProgramAdvancesUsed::default();
        let b = build(&picks, 2, &mut used, &lib, false, crate::setup::PaLimit::Default, |id| lib.chip(id).damage);
        assert_eq!(b.program_advance.map(|p| (p.chip, p.picks)), Some((ChipHandle(0x140), 3)));
        // The end marker moves up behind the Program Advance; the third
        // part stays past it, as in the game.
        assert_eq!(b.hand.ids, ids([0x140, NONE, CANNON, NONE, NONE, NONE]));
        assert_eq!(b.hand.damage[0], 300);
        assert_eq!(b.hand.modifiers[0], modifier_bits::REGULAR);
        let picked = |code: u8| Some(FolderChip::new(ChipHandle(CANNON), ChipCode(code)));
        assert_eq!(b.hand.selection[..4], [picked(0), picked(1), picked(2), None]);
        assert_eq!(b.hand.turn, [1; 6]);
        let again = build(&picks, 3, &mut used, &lib, false, crate::setup::PaLimit::Default, |id| lib.chip(id).damage);
        assert_eq!(again.program_advance, None);
        assert_eq!(again.hand.ids[..3], ids([CANNON; 3]));
    }

    #[test]
    fn program_advance_later_in_the_selection() {
        // The sequence 2, 1, 2 starting at the second pick; the chips
        // around it stay.
        let b = built(&[pick(CANNON, 5), pick(QUIET, 0), pick(CANNON, 9), pick(QUIET, 3), pick(CANNON, 1)]);
        assert_eq!(b.program_advance.map(|p| (p.chip, p.picks, p.start, p.len)), Some((ChipHandle(0x141), 5, 1, 3)));
        assert_eq!(b.hand.ids[..4], ids([CANNON, 0x141, CANNON, NONE]));
    }

    #[test]
    fn the_animation_lists_a_unisons_soul_chip_where_the_recipe_counts_it() {
        // EXE4's unison: the soul's chip first in the hand, which the
        // selection leaves out; then a code run and a chip after it. The
        // recipe starts at the second pick, and the animation's names are
        // every pick (0x0801F390's copy of the hand), the soul's without
        // its code: its rows and the recipe's start agree.
        let soul = Pick { listed: false, coded: false, ..pick(0x160, 0) };
        let b = built(&[soul, pick(CANNON, 0), pick(CANNON, 1), pick(CANNON, 2), pick(QUIET, 3)]);
        let pa = b.program_advance.expect("a Program Advance");
        assert_eq!((pa.chip, pa.picks, pa.start, pa.len), (ChipHandle(0x140), 5, 1, 3));
        let name = |id: ChipId, code: Option<u8>| Some(AdvanceName { chip: ChipHandle(id), code: code.map(ChipCode) });
        assert_eq!(pa.names, [name(0x160, None), name(CANNON, Some(0)), name(CANNON, Some(1)), name(CANNON, Some(2)), name(QUIET, Some(3)), None]);
        // (The selection, which the sent list reads, lists the chips alone.)
        assert_eq!(b.hand.selection.iter().flatten().count(), 4);
    }

    #[test]
    fn attack_plus_folds_into_a_damaging_chip() {
        // Atk+10 twice after a damaging chip stacks; after a chip without
        // damage it stays in the hand.
        let b = built(&[pick(CANNON, 0), pick(0xC0, 26), pick(0xC0, 26), pick(QUIET, 13), pick(0xC0, 26)]);
        assert_eq!(b.hand.ids, ids([CANNON, QUIET, 0xC0, NONE, NONE, NONE]));
        assert_eq!(b.hand.attack_bonus, [20, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn navi_plus_needs_a_navi_chip() {
        let b = built(&[pick(CANNON, 0), pick(0xC1, 26), pick(NAVI, 0), pick(0xC1, 26)]);
        assert_eq!(b.hand.ids[..4], ids([CANNON, 0xC1, NAVI, NONE]));
        assert_eq!(b.hand.attack_bonus[..3], [0, 0, 20]);
    }

    #[test]
    fn elemental_plus_requires_matching_element() {
        // Fire+30 folds into Fire chips, stays unfolded after Null or Aqua chips (max 5 picks).
        let b = built(&[pick(CANNON, 0), pick(0xC4, 26), pick(FIRE_HIT, 0), pick(0xC4, 26), pick(AQUA_HIT, 0)]);
        assert_eq!(b.hand.ids[..5], ids([CANNON, 0xC4, FIRE_HIT, AQUA_HIT, NONE]));
        assert_eq!(b.hand.attack_bonus[..4], [0, 0, 30, 0]);
        // Aqua+30 folds into Aqua chips, not Fire chips.
        let b = built(&[pick(FIRE_HIT, 0), pick(0xC5, 26), pick(AQUA_HIT, 0), pick(0xC5, 26)]);
        assert_eq!(b.hand.ids[..4], ids([FIRE_HIT, 0xC5, AQUA_HIT, NONE]));
        assert_eq!(b.hand.attack_bonus[..3], [0, 0, 30]);
    }

    #[test]
    fn white_capsule_and_uninstall() {
        let b = built(&[pick(CANNON, 0), pick(0xB8, 26), pick(CANNON, 1), pick(0xB9, 6), pick(DIMMING, 0)]);
        assert_eq!(b.hand.ids[..4], ids([CANNON, CANNON, DIMMING, NONE]));
        assert_eq!(b.hand.modifiers[..2], [modifier_bits::PARALYZE, modifier_bits::UNINSTALL]);
        // Uninstll doesn't fold into a dimming.
        let b = built(&[pick(DIMMING, 0), pick(0xB9, 6)]);
        assert_eq!(b.hand.ids[..3], ids([DIMMING, 0xB9, NONE]));
    }

    /// A pick a button gave is in the hand and not in its selection, which
    /// closes up over it.
    #[test]
    fn a_buttons_chip_is_not_in_the_selection() {
        let mut picks = [pick(QUIET, 0), pick(CANNON, 3), pick(CANNON, 4)];
        picks[1].listed = false;
        let b = built(&picks);
        assert_eq!(b.hand.ids[..4], ids([QUIET, CANNON, CANNON, NONE]));
        let picked = |id: ChipId, code: u8| Some(FolderChip::new(ChipHandle(id), ChipCode(code)));
        assert_eq!(b.hand.selection[..3], [picked(QUIET, 0), picked(CANNON, 4), None]);
    }

    #[test]
    fn classes_are_counted_from_the_picks() {
        let lib = library();
        let b = built(&[pick(CANNON, 0), pick(CANNON, 1), pick(CANNON, 2), pick(NAVI, 0)]);
        let mut uses = ClassCounts::default();
        count_classes(&b.hand, &mut uses, &lib);
        assert_eq!(uses, ClassCounts { standard: 3, mega: 1, giga: 0 });
    }

    #[test]
    fn pa_limit_once_each_and_once_total() {
        let mut lib = library();
        lib.layout.program_advances.once_a_round = false;
        let pa1 = [pick(CANNON, 0), pick(CANNON, 1), pick(CANNON, 2)];
        let pa2 = [pick(QUIET, 0), pick(CANNON, 0), pick(QUIET, 0)];

        // Default with once_a_round = false: unlimited PAs.
        let mut used = ProgramAdvancesUsed::default();
        assert_eq!(build(&pa1, 1, &mut used, &lib, false, crate::setup::PaLimit::Default, |id| lib.chip(id).damage).program_advance.map(|p| p.chip), Some(ChipHandle(0x140)));
        assert_eq!(build(&pa1, 2, &mut used, &lib, false, crate::setup::PaLimit::Default, |id| lib.chip(id).damage).program_advance.map(|p| p.chip), Some(ChipHandle(0x140)));

        // OnceEach (JP rules): each distinct PA once per round.
        let mut used = ProgramAdvancesUsed::default();
        assert_eq!(build(&pa1, 1, &mut used, &lib, false, crate::setup::PaLimit::OnceEach, |id| lib.chip(id).damage).program_advance.map(|p| p.chip), Some(ChipHandle(0x140)));
        assert_eq!(build(&pa1, 2, &mut used, &lib, false, crate::setup::PaLimit::OnceEach, |id| lib.chip(id).damage).program_advance, None);
        assert_eq!(build(&pa2, 3, &mut used, &lib, false, crate::setup::PaLimit::OnceEach, |id| lib.chip(id).damage).program_advance.map(|p| p.chip), Some(ChipHandle(0x141)));
        assert_eq!(build(&pa2, 4, &mut used, &lib, false, crate::setup::PaLimit::OnceEach, |id| lib.chip(id).damage).program_advance, None);

        // OnceTotal (Capcom Official Tournament rules): at most one PA total per round.
        let mut used = ProgramAdvancesUsed::default();
        assert_eq!(build(&pa1, 1, &mut used, &lib, false, crate::setup::PaLimit::OnceTotal, |id| lib.chip(id).damage).program_advance.map(|p| p.chip), Some(ChipHandle(0x140)));
        assert_eq!(build(&pa1, 2, &mut used, &lib, false, crate::setup::PaLimit::OnceTotal, |id| lib.chip(id).damage).program_advance, None);
        assert_eq!(build(&pa2, 3, &mut used, &lib, false, crate::setup::PaLimit::OnceTotal, |id| lib.chip(id).damage).program_advance, None);
    }

    #[test]
    fn no_plus_modifier_rejects_atk_and_elem_plus() {
        let b = built(&[pick(NO_PLUS, 0), pick(0xC0, 26), pick(0xC4, 26)]);
        assert_eq!(b.hand.ids[..4], ids([NO_PLUS, 0xC0, 0xC4, NONE]));
        assert_eq!(b.hand.attack_bonus[..3], [0, 0, 0]);
    }

    #[test]
    fn absorbs_following_folds_damage_and_keeps_program_advances() {
        // Full 6-entry hand: Gaia absorbs Cannon (40), Navi (100), FireHit (80),
        // strips Quiet (0) & VarDmg (0), and leaves the hand with Gaia=320.
        let full = built(&[pick(GAIA, 0), pick(CANNON, 0), pick(NAVI, 0), pick(QUIET, 0), pick(VAR_DMG, 0), pick(FIRE_HIT, 0)]);
        assert_eq!(full.hand.ids, ids([GAIA, NONE, NONE, NONE, NONE, NONE]));
        assert_eq!(full.hand.damage[0], 320);

        // With Program Advance + Atk+10: PA stays (bonus cleared), chips after PA are still absorbed with their bonus.
        let with_pa = built(&[pick(GAIA, 0), pick(CANNON, 0), pick(CANNON, 1), pick(CANNON, 2), pick(FIRE_HIT, 0), pick(0xC0, 26)]);
        assert_eq!(with_pa.hand.ids[..3], ids([GAIA, 0x140, NONE]));
        assert_eq!(with_pa.hand.damage[..2], [190, 300]);
        assert_eq!(with_pa.hand.attack_bonus[..2], [0, 0]);

        // Bonus on an absorbed PA doesn't survive and NO_PLUS_MODIFIER isn't added.
        let cleared_pa_bonus = built(&[pick(GAIA, 0), pick(CANNON, 0), pick(CANNON, 1), pick(CANNON, 2), pick(0xC0, 26), pick(NO_PLUS, 0)]);
        assert_eq!(cleared_pa_bonus.hand.ids[..3], ids([GAIA, 0x140, NONE]));
        assert_eq!(cleared_pa_bonus.hand.damage[0], 100);
        assert_eq!(cleared_pa_bonus.hand.attack_bonus[..2], [0, 0]);
    }

    #[test]
    fn coded_sequence_and_longest_first_scan_5_then_4_then_3() {
        let mut lib = library();
        lib.layout.program_advances.longest_first = true;
        lib.chips.push((0x142, chip(ChipClass::ProgramAdvance, EVERY_CODE, ChipFlags::HAS_DAMAGE, 500)));
        lib.chips.push((0x143, chip(ChipClass::ProgramAdvance, EVERY_CODE, ChipFlags::HAS_DAMAGE, 400)));
        lib.program_advances = vec![
            ProgramAdvance {
                result: ChipHandle(0x141),
                recipe: Recipe::CodedSequence(vec![
                    FolderChip::new(ChipHandle(CANNON), ChipCode(0)),
                    FolderChip::new(ChipHandle(CANNON), ChipCode(1)),
                    FolderChip::new(ChipHandle(CANNON), ChipCode(2)),
                ]),
                operation_battle_only: false,
            },
            ProgramAdvance {
                result: ChipHandle(0x143),
                recipe: Recipe::CodedSequence(vec![
                    FolderChip::new(ChipHandle(CANNON), ChipCode(0)),
                    FolderChip::new(ChipHandle(CANNON), ChipCode(1)),
                    FolderChip::new(ChipHandle(CANNON), ChipCode(2)),
                    FolderChip::new(ChipHandle(CANNON), ChipCode(3)),
                ]),
                operation_battle_only: false,
            },
            ProgramAdvance {
                result: ChipHandle(0x142),
                recipe: Recipe::CodedSequence(vec![
                    FolderChip::new(ChipHandle(CANNON), ChipCode(0)),
                    FolderChip::new(ChipHandle(CANNON), ChipCode(1)),
                    FolderChip::new(ChipHandle(CANNON), ChipCode(2)),
                    FolderChip::new(ChipHandle(CANNON), ChipCode(3)),
                    FolderChip::new(ChipHandle(CANNON), ChipCode(4)),
                ]),
                operation_battle_only: false,
            },
        ];

        // 5 chips (A,B,C,D,E): longest_first prefers 5-chip PA 0x142 over 3-chip 0x141 & 4-chip 0x143
        // even though 3-chip appears earlier in table order.
        let five = build(
            &[pick(CANNON, 0), pick(CANNON, 1), pick(CANNON, 2), pick(CANNON, 3), pick(CANNON, 4)],
            1,
            &mut ProgramAdvancesUsed::default(),
            &lib,
            false,
            crate::setup::PaLimit::Default,
            |id| lib.chip(id).damage,
        );
        assert_eq!(five.program_advance.map(|p| p.chip), Some(ChipHandle(0x142)));
        assert_eq!(five.hand.ids[..2], ids([0x142, NONE]));

        // 4 chips with leading unrelated pick: matches 4-chip PA 0x143 over 3-chip.
        let four = build(
            &[pick(QUIET, 0), pick(CANNON, 0), pick(CANNON, 1), pick(CANNON, 2), pick(CANNON, 3)],
            1,
            &mut ProgramAdvancesUsed::default(),
            &lib,
            false,
            crate::setup::PaLimit::Default,
            |id| lib.chip(id).damage,
        );
        assert_eq!(four.program_advance.map(|p| p.chip), Some(ChipHandle(0x143)));

        // Reversed code order (C,B,A) must NOT match CodedSequence.
        let reversed = build(
            &[pick(CANNON, 2), pick(CANNON, 1), pick(CANNON, 0)],
            1,
            &mut ProgramAdvancesUsed::default(),
            &lib,
            false,
            crate::setup::PaLimit::Default,
            |id| lib.chip(id).damage,
        );
        assert_eq!(reversed.program_advance, None);
    }
}
