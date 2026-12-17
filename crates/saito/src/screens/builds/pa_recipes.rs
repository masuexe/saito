//! Program Advance (P.A.) recipe catalog, completion detection, and atomic import validation
//! for the Folder editor.
//!
//! Recipes come directly from each game's `content.program_advances()` table. By default,
//! expanded recipes preserve authentic letter codes and never substitute `*` for an ingredient
//! that legally owns the recipe's letter code; `*` is used only when an ingredient has no
//! matching letter code (such as `Atk+30 *` in EXE6 `Sun&Moon` or `Colonel *` in `TwinLdrs`),
//! or as a fallback when no shared letter exists at all.

use saito_battle::Content;
use saito_battle::content::{ChipClass, ChipCode, ChipFlags, Recipe};
use saito_battle::custom::FolderChip;
use saito_battle::setup::PaLimit;
use saito_content_api::ChipHandle;
use saito_match::folders::View;
use saito_match::ruleset::Limits;
use saito_match::{Folder, Wrong};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Effective per-round P.A. usage limit for the active game and build ruleset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectivePaLimit {
    /// P.A.s may form repeatedly in a round (EXE3 default, EXE4).
    Unlimited,
    /// Each distinct P.A. may form at most once per round (EXE5/EXE6 default, EXE3 JP).
    OnceEach,
    /// At most one P.A. total may form per round (EXE3 Official Tournament).
    OnceTotal,
}

/// How an import handles recipe chips already present in the folder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PaFillMode {
    /// Reuse matching chips already in the folder and insert only missing ingredients.
    /// Under `OnceEach` / `OnceTotal`, blocks re-importing an already-complete P.A.
    #[default]
    Missing,
    /// Always insert a full set of the selected recipe (allowed with warning under `OnceEach`
    /// / `OnceTotal` when players want extra copies for draw consistency).
    Full,
}

/// Whether a variant is a consecutive-code run or a same-code sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VariantKind {
    CodeRun,
    Sequence,
}

/// One concrete, legally pickable chip+code sequence that forms a Program Advance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaVariant {
    pub kind: VariantKind,
    pub items: Vec<FolderChip>,
}

/// A Program Advance grouped with all of its legally pickable recipe/code variants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaEntry {
    pub result: ChipHandle,
    pub variants: Vec<PaVariant>,
}

/// Hard constraint preventing a P.A. recipe import.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportBlock {
    /// In `Missing` mode under `OnceEach`/`OnceTotal`, this P.A. is already complete.
    AlreadyCompleteOnce,
    /// In `Missing` mode under `Unlimited`, every chip of this variant is already in the folder.
    AlreadyInFolder,
    /// An ingredient is banned by the build's ruleset.
    NotAllowed(ChipHandle),
    /// The folder does not have enough empty slots.
    NoEmptySlots { need: usize, free: usize },
    /// Adding these chips would exceed the folder's Mega chip limit.
    MegaLimit { need: u32, used: u32, limit: u32 },
    /// Adding these chips would exceed the folder's Giga chip limit.
    GigaLimit { need: u32, used: u32, limit: u32 },
    /// Adding these chips would exceed the folder's Dark chip limit.
    DarkLimit { need: u32, used: u32, limit: u32 },
    /// Adding these chips would exceed a chip's copy limit.
    CopyLimit { chip: ChipHandle, after: u32, limit: u32 },
    /// Refused by the game's folder rules (`View::refusal`).
    RuleRefusal(ChipHandle, Wrong),
}

/// Non-blocking warning shown while still permitting import (warning-allow policy).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportWarn {
    None,
    /// Under `OnceTotal`, the folder already holds a complete set of a different P.A.
    OnceTotalOtherExists,
    /// In `Full` mode under `OnceEach`/`OnceTotal`, importing an extra set only aids draw rate.
    ExtraSetUnderOnceLimit,
}

/// Full preview and validation plan for importing one P.A. variant into the current folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportPlan {
    pub items: Vec<(FolderChip, bool)>,
    pub to_add: Vec<FolderChip>,
    pub self_sets: usize,
    pub owned_count: usize,
    pub block: Option<ImportBlock>,
    pub warn: ImportWarn,
}

/// Resolve the effective P.A. usage limit for `(content, game, ruleset.pa_limit)`.
pub fn effective_pa_limit(content: &Content, game: &str, pa_limit: PaLimit) -> EffectivePaLimit {
    let caps = saito_match::capabilities::for_game(game);
    let effective_override = if caps.pa_limit_toggle { pa_limit } else { PaLimit::Default };
    match effective_override {
        PaLimit::OnceTotal => EffectivePaLimit::OnceTotal,
        PaLimit::OnceEach => EffectivePaLimit::OnceEach,
        PaLimit::Default => {
            if content.rules().custom_screen.program_advances.once_a_round {
                EffectivePaLimit::OnceEach
            } else {
                EffectivePaLimit::Unlimited
            }
        }
    }
}

/// Build the full catalog of playable Program Advances for `game` in library order, expanding
/// each recipe into concrete non-`*`-by-default legal variants.
pub fn catalog(
    content: &Content,
    order_rank: &dyn Fn(&str) -> Option<(usize, usize)>,
    allow_code: &dyn Fn(ChipHandle, ChipCode) -> bool,
) -> Vec<PaEntry> {
    let mut order: Vec<ChipHandle> = Vec::new();
    let mut grouped: HashMap<ChipHandle, Vec<PaVariant>> = HashMap::new();
    let mut seen: HashMap<ChipHandle, HashSet<Vec<FolderChip>>> = HashMap::new();

    for pa in content.program_advances() {
        if pa.operation_battle_only {
            continue;
        }
        let expanded = expand_recipe(content, &pa.recipe, allow_code);
        if expanded.is_empty() {
            continue;
        }
        let bucket = grouped.entry(pa.result).or_insert_with(|| {
            order.push(pa.result);
            Vec::new()
        });
        let dedup = seen.entry(pa.result).or_default();
        for variant in expanded {
            if dedup.insert(variant.items.clone()) {
                bucket.push(variant);
            }
        }
    }

    let mut entries: Vec<(usize, PaEntry)> = order
        .into_iter()
        .enumerate()
        .filter_map(|(first_seen, result)| {
            let variants = grouped.remove(&result)?;
            if variants.is_empty() {
                return None;
            }
            Some((first_seen, PaEntry { result, variants }))
        })
        .collect();

    entries.sort_by_key(|(first_seen, entry)| {
        let local = saito_match::ids::local(&content.defs.chip(entry.result).key);
        let rank = order_rank(local);
        (rank.is_none(), rank.unwrap_or((usize::MAX, usize::MAX)), *first_seen)
    });

    entries.into_iter().map(|(_, entry)| entry).collect()
}

/// Expand one `Recipe` into concrete legal chip+code variants without substituting `*` where a
/// legal letter code exists.
fn expand_recipe(
    content: &Content,
    recipe: &Recipe,
    allow_code: &dyn Fn(ChipHandle, ChipCode) -> bool,
) -> Vec<PaVariant> {
    match recipe {
        Recipe::CodeRun { chip, count } => {
            let count = *count as usize;
            if count == 0 {
                return Vec::new();
            }
            let record = content.chip(*chip);
            let mut letters: Vec<ChipCode> = record
                .codes
                .iter()
                .copied()
                .filter(|&c| c != ChipCode::ASTERISK && allow_code(*chip, c))
                .collect();
            letters.sort_by_key(|c| c.0);
            letters.dedup();
            let mut out = Vec::new();
            if letters.len() >= count {
                for start in 0..=(letters.len() - count) {
                    let base = letters[start].0;
                    if (0..count).all(|k| letters[start + k].0 == base + k as u8) {
                        let items = (0..count).map(|k| FolderChip::new(*chip, letters[start + k])).collect();
                        out.push(PaVariant { kind: VariantKind::CodeRun, items });
                    }
                }
            }
            out
        }
        Recipe::Sequence(ids) => {
            if ids.is_empty() {
                return Vec::new();
            }
            let legal_codes: Vec<Vec<ChipCode>> = ids
                .iter()
                .map(|&id| {
                    let mut cs: Vec<ChipCode> = content
                        .chip(id)
                        .codes
                        .iter()
                        .copied()
                        .filter(|&c| allow_code(id, c))
                        .collect();
                    cs.sort_by_key(|c| c.0);
                    cs.dedup();
                    cs
                })
                .collect();
            let mut letters: BTreeSet<u8> = BTreeSet::new();
            for cs in &legal_codes {
                for &c in cs {
                    if c != ChipCode::ASTERISK {
                        letters.insert(c.0);
                    }
                }
            }
            let mut out = Vec::new();
            for raw in letters {
                let letter = ChipCode(raw);
                let mut items = Vec::with_capacity(ids.len());
                let mut ok = true;
                let mut uses_letter = false;
                for (i, &id) in ids.iter().enumerate() {
                    if legal_codes[i].contains(&letter) {
                        items.push(FolderChip::new(id, letter));
                        uses_letter = true;
                    } else if legal_codes[i].contains(&ChipCode::ASTERISK) {
                        items.push(FolderChip::new(id, ChipCode::ASTERISK));
                    } else {
                        ok = false;
                        break;
                    }
                }
                if ok && uses_letter {
                    out.push(PaVariant { kind: VariantKind::Sequence, items });
                }
            }
            if out.is_empty() && legal_codes.iter().all(|cs| cs.contains(&ChipCode::ASTERISK)) {
                let items = ids.iter().map(|&id| FolderChip::new(id, ChipCode::ASTERISK)).collect();
                out.push(PaVariant { kind: VariantKind::Sequence, items });
            }
            out
        }
        Recipe::CodedSequence(items) => {
            if items.is_empty() || !items.iter().all(|fc| allow_code(fc.id, fc.code)) {
                Vec::new()
            } else {
                vec![PaVariant { kind: VariantKind::Sequence, items: items.clone() }]
            }
        }
    }
}

/// Match one variant against `folder`, returning each required chip and whether it is already
/// satisfied in `folder` (preferring exact code matches, then `*` respecting `CodeRun`'s max 1 `*`).
pub fn resolve_missing(folder: &Folder, variant: &PaVariant) -> Vec<(FolderChip, bool)> {
    let mut pool: Vec<(FolderChip, bool)> = folder.chips().map(|c| (c, false)).collect();
    let mut stars_used = 0usize;
    variant
        .items
        .iter()
        .map(|&need| {
            let exact = pool.iter().position(|&(c, used)| !used && c == need);
            let matched = exact.or_else(|| {
                if need.code == ChipCode::ASTERISK {
                    return None;
                }
                if variant.kind == VariantKind::CodeRun && stars_used >= 1 {
                    return None;
                }
                let star_idx = pool.iter().position(|&(c, used)| !used && c.id == need.id && c.code == ChipCode::ASTERISK);
                if star_idx.is_some() && variant.kind == VariantKind::CodeRun {
                    stars_used += 1;
                }
                star_idx
            });
            if let Some(idx) = matched {
                pool[idx].1 = true;
                (need, true)
            } else {
                (need, false)
            }
        })
        .collect()
}

/// Count how many disjoint complete sets of `variant` can be formed from `folder`.
pub fn count_variant_sets(folder: &Folder, variant: &PaVariant) -> usize {
    let mut pool: Vec<(FolderChip, bool)> = folder.chips().map(|c| (c, false)).collect();
    let mut sets = 0usize;
    loop {
        let mut picked = Vec::with_capacity(variant.items.len());
        let mut stars_used = 0usize;
        let mut ok = true;
        for &need in &variant.items {
            let exact = pool.iter().position(|&(c, used)| !used && c == need);
            let matched = exact.or_else(|| {
                if need.code == ChipCode::ASTERISK {
                    return None;
                }
                if variant.kind == VariantKind::CodeRun && stars_used >= 1 {
                    return None;
                }
                let star_idx = pool.iter().position(|&(c, used)| !used && c.id == need.id && c.code == ChipCode::ASTERISK);
                if star_idx.is_some() && variant.kind == VariantKind::CodeRun {
                    stars_used += 1;
                }
                star_idx
            });
            if let Some(idx) = matched {
                pool[idx].1 = true;
                picked.push(idx);
            } else {
                ok = false;
                break;
            }
        }
        if !ok {
            for idx in picked {
                pool[idx].1 = false;
            }
            break;
        }
        sets += 1;
    }
    sets
}

/// Maximum number of complete sets of `pa` formable in `folder` across its legal variants.
pub fn pa_sets_in_folder(folder: &Folder, pa: &PaEntry) -> usize {
    pa.variants.iter().map(|v| count_variant_sets(folder, v)).max().unwrap_or(0)
}

/// Scan `folder` for all complete P.A.s in `catalog`, returning `(sets_by_result, distinct_count)`.
pub fn completed_pas(folder: &Folder, entries: &[PaEntry]) -> (HashMap<ChipHandle, usize>, usize) {
    let mut by_result = HashMap::new();
    let mut distinct = 0usize;
    for entry in entries {
        let sets = pa_sets_in_folder(folder, entry);
        if sets > 0 {
            by_result.insert(entry.result, sets);
            distinct += 1;
        }
    }
    (by_result, distinct)
}

/// Default per-chip copy limit for `record` in `game`, applying any custom ruleset `limits`.
fn copy_limit_of(game: &str, content: &Content, chip: ChipHandle, limits: Option<&Limits>) -> u32 {
    let record = content.chip(chip);
    if let Some(overridden) = limits.and_then(|l| l.effective_copies(game, content, chip)) {
        return overridden;
    }
    if record.flags.has(ChipFlags::DARK) {
        return 1;
    }
    let caps = saito_match::capabilities::for_game(game);
    match record.class {
        ChipClass::Standard => {
            if caps.mb_tier_copy_limits {
                match Limits::mb_tier(record.mb) {
                    0 => 5,
                    1 => 4,
                    2 => 3,
                    3 => 2,
                    _ => 1,
                }
            } else {
                caps.default_standard_copies
            }
        }
        ChipClass::Mega => caps.default_mega_copies,
        ChipClass::Giga => caps.default_giga_copies,
        _ => 1,
    }
}

/// Compute the import plan, blocking constraints, and non-blocking rule warnings for `variant`.
#[allow(clippy::too_many_arguments)]
pub fn plan_import(
    content: &Content,
    game: &str,
    folder: &Folder,
    held: Option<&View>,
    limits: Option<&Limits>,
    pa: &PaEntry,
    variant: &PaVariant,
    fill_mode: PaFillMode,
    pa_limit: EffectivePaLimit,
    completed_by_pa: &HashMap<ChipHandle, usize>,
    completed_distinct: usize,
    allows_chip: &dyn Fn(ChipHandle) -> bool,
) -> ImportPlan {
    let items = resolve_missing(folder, variant);
    let owned_count = items.iter().filter(|(_, owned)| *owned).count();
    let self_sets = completed_by_pa.get(&pa.result).copied().unwrap_or(0);
    let other_exists = completed_distinct > usize::from(self_sets > 0);

    let to_add: Vec<FolderChip> = match fill_mode {
        PaFillMode::Missing => items.iter().filter(|(_, owned)| !*owned).map(|(c, _)| *c).collect(),
        PaFillMode::Full => variant.items.clone(),
    };

    let warn = if fill_mode == PaFillMode::Full && ((pa_limit == EffectivePaLimit::OnceEach && self_sets > 0) || (pa_limit == EffectivePaLimit::OnceTotal && completed_distinct > 0)) {
        ImportWarn::ExtraSetUnderOnceLimit
    } else if pa_limit == EffectivePaLimit::OnceTotal && other_exists && self_sets == 0 {
        ImportWarn::OnceTotalOtherExists
    } else {
        ImportWarn::None
    };

    // 1. Missing-mode block under OnceEach / OnceTotal when this P.A. is already complete.
    if fill_mode == PaFillMode::Missing && self_sets > 0 && pa_limit != EffectivePaLimit::Unlimited {
        return ImportPlan {
            items,
            to_add,
            self_sets,
            owned_count,
            block: Some(ImportBlock::AlreadyCompleteOnce),
            warn: ImportWarn::None,
        };
    }

    if to_add.is_empty() {
        return ImportPlan {
            items,
            to_add,
            self_sets,
            owned_count,
            block: Some(ImportBlock::AlreadyInFolder),
            warn: ImportWarn::None,
        };
    }

    // 2. Ruleset bans on any ingredient to insert.
    if let Some(banned_id) = to_add.iter().map(|c| c.id).find(|&id| !allows_chip(id)) {
        return ImportPlan {
            items,
            to_add,
            self_sets,
            owned_count,
            block: Some(ImportBlock::NotAllowed(banned_id)),
            warn,
        };
    }

    // 3. Empty slot count.
    let free = folder.chips.iter().filter(|s| s.is_none()).count();
    let need = to_add.len();
    if need > free {
        return ImportPlan {
            items,
            to_add,
            self_sets,
            owned_count,
            block: Some(ImportBlock::NoEmptySlots { need, free }),
            warn,
        };
    }

    // 4. Folder rules: Mega / Giga / Dark totals, per-chip copy limits, and existing View refusals.
    let mut existing_copies: HashMap<ChipHandle, u32> = HashMap::new();
    for chip in folder.chips() {
        *existing_copies.entry(chip.id).or_default() += 1;
    }
    let mut add_copies: HashMap<ChipHandle, u32> = HashMap::new();
    let (mut add_mega, mut add_giga, mut add_dark) = (0u32, 0u32, 0u32);
    for chip in &to_add {
        *add_copies.entry(chip.id).or_default() += 1;
        let rec = content.chip(chip.id);
        if rec.flags.has(ChipFlags::DARK) {
            add_dark += 1;
        } else {
            match rec.class {
                ChipClass::Mega => add_mega += 1,
                ChipClass::Giga => add_giga += 1,
                _ => {}
            }
        }
    }

    if let Some(view) = held {
        if add_mega > 0 && view.mega.used + add_mega > view.mega.limit {
            return ImportPlan {
                items,
                to_add,
                self_sets,
                owned_count,
                block: Some(ImportBlock::MegaLimit { need: add_mega, used: view.mega.used, limit: view.mega.limit }),
                warn,
            };
        }
        if add_giga > 0 && view.giga.used + add_giga > view.giga.limit {
            return ImportPlan {
                items,
                to_add,
                self_sets,
                owned_count,
                block: Some(ImportBlock::GigaLimit { need: add_giga, used: view.giga.used, limit: view.giga.limit }),
                warn,
            };
        }
        if add_dark > 0
            && let Some(dark) = view.dark
            && dark.used + add_dark > dark.limit
        {
            return ImportPlan {
                items,
                to_add,
                self_sets,
                owned_count,
                block: Some(ImportBlock::DarkLimit { need: add_dark, used: dark.used, limit: dark.limit }),
                warn,
            };
        }
        if let Some((chip_id, wrong)) = to_add.iter().find_map(|chip| view.refusal(chip.id).map(|w| (chip.id, w.clone()))) {
            return ImportPlan {
                items,
                to_add,
                self_sets,
                owned_count,
                block: Some(ImportBlock::RuleRefusal(chip_id, wrong)),
                warn,
            };
        }
    }

    if let Some((chip_id, after, limit)) = to_add.iter().find_map(|chip| {
        let added = add_copies[&chip.id];
        let existing = existing_copies.get(&chip.id).copied().unwrap_or(0);
        let limit = copy_limit_of(game, content, chip.id, limits);
        (existing + added > limit).then_some((chip.id, existing + added, limit))
    }) {
        return ImportPlan {
            items,
            to_add,
            self_sets,
            owned_count,
            block: Some(ImportBlock::CopyLimit { chip: chip_id, after, limit }),
            warn,
        };
    }

    ImportPlan { items, to_add, self_sets, owned_count, block: None, warn }
}

/// Place `to_add` into the earliest available empty slots of `folder`, returning the new folder
/// and the indices of slots filled. Returns `None` if there are not enough empty slots.
pub fn apply_import(folder: &Folder, to_add: &[FolderChip]) -> Option<(Folder, Vec<usize>)> {
    if to_add.is_empty() {
        return None;
    }
    let mut after = *folder;
    let mut placed = Vec::with_capacity(to_add.len());
    let mut cursor = 0usize;
    for &chip in to_add {
        let idx = (cursor..after.chips.len()).find(|&i| after.chips[i].is_none())?;
        after.chips[idx] = Some(chip);
        placed.push(idx);
        cursor = idx + 1;
    }
    Some((after, placed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_match::legality::Legality;

    #[test]
    fn exe45_catalog_preserves_repeated_ingredients_and_native_order() {
        let content = saito_match::testing::exe45_content();
        let legality = Legality::of(&content, "exe45");
        let entries = catalog(&content, &|_| None, &|id, code| legality.chip_code_allowed(id, code, false));
        assert_eq!(entries.len(), 30);
        assert_eq!(entries.iter().map(|pa| pa.variants.len()).sum::<usize>(), 34);
        let id = |key| saito_match::ids::chip(&content, "exe45", key).unwrap();
        let giga = entries.iter().find(|pa| pa.result == id("gigacan1")).unwrap();
        assert_eq!(giga.variants.len(), 1);
        let items = ["atk-10", "cannon", "cannon"].map(|key| FolderChip::new(id(key), ChipCode(0)));
        assert_eq!(giga.variants[0].items, items);
    }

    #[test]
    fn exe6_and_exe3_catalogs_expand_without_default_asterisk_substitution() {
        let exe6 = saito_match::testing::exe6_content();
        let leg6 = Legality::of(&exe6, "exe6");
        let cat6 = catalog(&exe6, &|_| None, &|id, code| leg6.chip_code_allowed(id, code, false));
        assert!(!cat6.is_empty());

        // LifeSwrd in EXE6: H/L/S on Sword+WideSwrd+LongSwrd (never substituting `*`), plus
        // `Sword * + WideBlde B + LongBlde B` (only `Sword` uses `*` because `Sword` has no `B`).
        let lifesrd_id = saito_match::ids::chip(&exe6, "exe6", "lifesrd").unwrap();
        let lifesrd = cat6.iter().find(|p| p.result == lifesrd_id).expect("EXE6 LifeSwrd");
        let ls_codes: Vec<Vec<char>> = lifesrd.variants.iter().map(|v| v.items.iter().map(|c| c.code.letter()).collect()).collect();
        assert_eq!(ls_codes, vec![vec!['H', 'H', 'H'], vec!['L', 'L', 'L'], vec!['S', 'S', 'S'], vec!['*', 'B', 'B']]);

        // Across all EXE6 PAs, `*` is never substituted for an ingredient that legally has the variant's letter code.
        for entry in &cat6 {
            for v in &entry.variants {
                if let Some(letter) = v.items.iter().map(|c| c.code).find(|&c| c != ChipCode::ASTERISK) {
                    for fc in &v.items {
                        if fc.code == ChipCode::ASTERISK {
                            assert!(
                                !exe6.chip(fc.id).codes.contains(&letter) || !leg6.chip_code_allowed(fc.id, letter, false),
                                "unexpected `*` substitution on {:?} in variant {v:?}",
                                fc.id
                            );
                        }
                    }
                }
            }
        }

        // GigaCan1 (Cannon A/B/C/*) must use A-B-C, NOT `*`.
        let gigacan1_id = saito_match::ids::chip(&exe6, "exe6", "gigacan1").unwrap();
        let gigacan1 = cat6.iter().find(|p| p.result == gigacan1_id).expect("EXE6 GigaCan1");
        assert_eq!(gigacan1.variants.len(), 1);
        let codes: Vec<char> = gigacan1.variants[0].items.iter().map(|c| c.code.letter()).collect();
        assert_eq!(codes, vec!['A', 'B', 'C']);

        // Sun&Moon (Meteors R + Atk+30 * + Uninstll R): keeps R on Meteors/Uninstll and uses `*` only where required.
        let sunmoon_id = saito_match::ids::chip(&exe6, "exe6", "sunmoon").unwrap();
        let sunmoon = cat6.iter().find(|p| p.result == sunmoon_id).expect("EXE6 Sun&Moon");
        assert_eq!(sunmoon.variants.len(), 1);
        let sm_codes: Vec<char> = sunmoon.variants[0].items.iter().map(|c| c.code.letter()).collect();
        assert_eq!(sm_codes, vec!['R', '*', 'R']);

        // EXE3 Z-Canon1 (Cannon A/B/C/D/E/*) expands to 3 non-`*` consecutive runs: A-B-C, B-C-D, C-D-E.
        let exe3 = saito_match::testing::exe3_content();
        let leg3 = Legality::of(&exe3, "exe3");
        let cat3 = catalog(&exe3, &|_| None, &|id, code| leg3.chip_code_allowed(id, code, false));
        let zcanon1_id = saito_match::ids::chip(&exe3, "exe3", "z-canon1").unwrap();
        let zcanon1 = cat3.iter().find(|p| p.result == zcanon1_id).expect("EXE3 Z-Canon1");
        let runs: Vec<Vec<char>> = zcanon1.variants.iter().map(|v| v.items.iter().map(|c| c.code.letter()).collect()).collect();
        assert_eq!(runs, vec![vec!['A', 'B', 'C'], vec!['B', 'C', 'D'], vec!['C', 'D', 'E']]);
    }

    #[test]
    fn effective_pa_limit_matches_game_defaults_and_exe3_overrides() {
        let exe6 = saito_match::testing::exe6_content();
        let exe5 = saito_match::testing::exe5_content();
        let exe4 = saito_match::testing::exe4_content();
        let exe3 = saito_match::testing::exe3_content();

        assert_eq!(effective_pa_limit(&exe6, "exe6", PaLimit::Default), EffectivePaLimit::OnceEach);
        assert_eq!(effective_pa_limit(&exe5, "exe5", PaLimit::Default), EffectivePaLimit::OnceEach);
        assert_eq!(effective_pa_limit(&exe4, "exe4", PaLimit::Default), EffectivePaLimit::Unlimited);
        assert_eq!(effective_pa_limit(&exe3, "exe3", PaLimit::Default), EffectivePaLimit::Unlimited);
        assert_eq!(effective_pa_limit(&exe3, "exe3", PaLimit::OnceEach), EffectivePaLimit::OnceEach);
        assert_eq!(effective_pa_limit(&exe3, "exe3", PaLimit::OnceTotal), EffectivePaLimit::OnceTotal);
    }

    #[test]
    fn missing_blocks_completed_pa_under_once_limit_while_full_warns_and_allows() {
        let exe6 = saito_match::testing::exe6_content();
        let leg6 = Legality::of(&exe6, "exe6");
        let cat6 = catalog(&exe6, &|_| None, &|id, code| leg6.chip_code_allowed(id, code, false));
        let gigacan1_id = saito_match::ids::chip(&exe6, "exe6", "gigacan1").unwrap();
        let gigacan1 = cat6.iter().find(|p| p.result == gigacan1_id).unwrap();
        let lifesrd_id = saito_match::ids::chip(&exe6, "exe6", "lifesrd").unwrap();
        let lifesrd = cat6.iter().find(|p| p.result == lifesrd_id).unwrap();
        let variant = &gigacan1.variants[0];

        // Start with 1 of 3 chips already in folder: Missing mode adds only the 2 missing chips.
        let mut folder = Folder::EMPTY;
        folder.chips[0] = Some(variant.items[0]);
        let (comp, dist) = completed_pas(&folder, &cat6);
        assert_eq!(dist, 0);
        let plan = plan_import(&exe6, "exe6", &folder, None, None, gigacan1, variant, PaFillMode::Missing, EffectivePaLimit::OnceEach, &comp, dist, &|_| true);
        assert!(plan.block.is_none());
        assert_eq!(plan.owned_count, 1);
        assert_eq!(plan.to_add.len(), 2);

        // Apply import: folder now holds a complete GigaCan1 set.
        let (after, placed) = apply_import(&folder, &plan.to_add).unwrap();
        assert_eq!(placed, vec![1, 2]);
        let (comp2, dist2) = completed_pas(&after, &cat6);
        assert_eq!(comp2.get(&gigacan1_id), Some(&1));
        assert_eq!(dist2, 1);

        // Missing mode under OnceEach blocks re-importing the completed PA.
        let blocked = plan_import(&exe6, "exe6", &after, None, None, gigacan1, variant, PaFillMode::Missing, EffectivePaLimit::OnceEach, &comp2, dist2, &|_| true);
        assert_eq!(blocked.block, Some(ImportBlock::AlreadyCompleteOnce));

        // Full mode on GigaCan1 (3 existing + 3 new = 6 > limit 5) is blocked by CopyLimit.
        let copy_blocked = plan_import(&exe6, "exe6", &after, None, None, gigacan1, variant, PaFillMode::Full, EffectivePaLimit::OnceEach, &comp2, dist2, &|_| true);
        assert!(matches!(copy_blocked.block, Some(ImportBlock::CopyLimit { after: 6, limit: 5, .. })));

        // Complete LifeSwrd once: Missing mode blocks under OnceEach, while Full mode warns and allows (2 copies <= limit 4).
        let ls_var = &lifesrd.variants[0];
        let (ls_folder, _) = apply_import(&Folder::EMPTY, &ls_var.items).unwrap();
        let (ls_comp, ls_dist) = completed_pas(&ls_folder, &cat6);
        assert_eq!(ls_comp.get(&lifesrd_id), Some(&1));
        let ls_blocked = plan_import(&exe6, "exe6", &ls_folder, None, None, lifesrd, ls_var, PaFillMode::Missing, EffectivePaLimit::OnceEach, &ls_comp, ls_dist, &|_| true);
        assert_eq!(ls_blocked.block, Some(ImportBlock::AlreadyCompleteOnce));
        let ls_warn_full = plan_import(&exe6, "exe6", &ls_folder, None, None, lifesrd, ls_var, PaFillMode::Full, EffectivePaLimit::OnceEach, &ls_comp, ls_dist, &|_| true);
        assert!(ls_warn_full.block.is_none());
        assert_eq!(ls_warn_full.warn, ImportWarn::ExtraSetUnderOnceLimit);
        assert_eq!(ls_warn_full.to_add.len(), 3);

        // Under OnceTotal, importing a *different* PA (LifeSwrd) warns but still allows.
        let other_warn = plan_import(&exe6, "exe6", &after, None, None, lifesrd, ls_var, PaFillMode::Missing, EffectivePaLimit::OnceTotal, &comp2, dist2, &|_| true);
        assert!(other_warn.block.is_none());
        assert_eq!(other_warn.warn, ImportWarn::OnceTotalOtherExists);
    }

    #[test]
    fn exe2_omega_five_card_and_gater_pa_imports_respect_exe2_limits() {
        let exe2 = saito_match::testing::exe2_content();
        let leg2 = Legality::of(&exe2, "exe2");
        let cat2 = catalog(&exe2, &|_| None, &|id, code| leg2.chip_code_allowed(id, code, false));
        assert_eq!(effective_pa_limit(&exe2, "exe2", PaLimit::Default), EffectivePaLimit::Unlimited);

        // O-Canon1 requires 5 copies of Cannon (A..E), which is legal under EXE2's 5-copy standard limit.
        let ocanon1_id = saito_match::ids::chip(&exe2, "exe2", "o-canon1").unwrap();
        let ocanon1 = cat2.iter().find(|p| p.result == ocanon1_id).expect("EXE2 O-Canon1");
        assert_eq!(ocanon1.variants.len(), 1);
        let codes: Vec<char> = ocanon1.variants[0].items.iter().map(|c| c.code.letter()).collect();
        assert_eq!(codes, vec!['A', 'B', 'C', 'D', 'E']);
        let (comp, dist) = completed_pas(&Folder::EMPTY, &cat2);
        let plan = plan_import(
            &exe2,
            "exe2",
            &Folder::EMPTY,
            None,
            None,
            ocanon1,
            &ocanon1.variants[0],
            PaFillMode::Missing,
            EffectivePaLimit::Unlimited,
            &comp,
            dist,
            &|_| true,
        );
        assert_eq!(plan.block, None, "EXE2 O-Canon1 (5x Cannon) must not be blocked by CopyLimit(4)");
        assert_eq!(plan.to_add.len(), 5);
    }
}
