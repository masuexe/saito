//! Live play's random match (docs/frontend.md §2): a link battle's field,
//! and for each side a legal random folder, a form list of its navi's forms
//! of every version, and one variant of each fact its rules require (a
//! version), on MegaMan at his fresh stats (100 HP, as a new match's:
//! `Side::fresh`) with no NaviCust programs, all picked from a seed. That is
//! a game whose rules take a form list (EXE6's Cross window); another
//! game's is a plain match ([`plain`]) of its own. The pick is the frontend's,
//! made before the battle; the battle is then a function of its setup and
//! the buttons, as rollback needs. The same seed gives the same match,
//! which can be written out as a match file (`crate::file`) and played
//! again or edited.

use crate::folders;
use crate::{BackgroundPick, Match, RoundSettings, Side, TRIPLE_BATTLE, ids};
use saito_battle::Battle;
use saito_battle::setup::Stage;
use std::sync::Arc;
use saito_battle::content::{BackgroundId, Content, PlayerFact};
use saito_battle::custom::{FolderChip, SavedFolder};
use saito_battle::rules::Fact;
use saito_content_api::{FormHandle, Registry, StageHandle, Value};

/// The frontend's own random picks for a setup (splitmix64): not the
/// game's RNG, which the battle keeps.
#[derive(Clone, Debug)]
pub struct Picks(u64);

impl Picks {
    pub fn new(seed: u32) -> Picks {
        Picks(seed as u64 ^ 0x6E65_7474_6169_0000)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number below `n` (n > 0).
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    /// `items` in a random order (the engine's shuffle, a draw an entry but
    /// one).
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        let draws = items.len().saturating_sub(1);
        saito_battle::custom::folder::shuffle(items, draws, || self.next());
    }
}


/// The backgrounds a round of the game picks from at random as `pick`
/// says: a link battle's (its `backgrounds.toml`'s `link_battle`: EXE6's
/// table, some there twice and so twice as likely; none, a link battle
/// shows the one its stages are drawn on), or the background pool's, every
/// game's or the match's game's alone, each once.
fn random_backgrounds(content: &Content, pick: BackgroundPick) -> Vec<BackgroundId> {
    match pick {
        BackgroundPick::Game => content.link_battle_backgrounds(),
        BackgroundPick::Pool => content.pool_backgrounds(),
        BackgroundPick::GamePool => content.game_pool_backgrounds(),
    }
}

/// Whether live play picks the game's match with a form list each side:
/// its rules take one (the rules' setup declares the engine's
/// `PlayerFact::FormList`: EXE6's rules/cross). A game whose rules take
/// none gets a plain match ([`plain`]).
fn picks_live(content: &Content) -> bool {
    content.defs.fact_field(PlayerFact::FormList).is_some()
}

/// Every round's place of a match of `game` that states `rounds`, a round
/// after another, where a round leaves a part unstated picked at random
/// from `picks` as the game picks a link battle's: its stage, then its
/// background. Both are drawn whether the round states them or not, so a
/// part a match states moves no other's pick (and a match that states
/// nothing has a random match's places: `live`). The stage is one of the
/// game's rules' `link_pick.stages`, the stage for each index of the
/// original's pick: a stage there twice is twice as likely, and a link
/// battle stage that isn't there is never picked (EXE5's records 76 to 87;
/// a match may still name one). The first round's is one of the first
/// `link_pick.first_round_stages` (EXE5's first 68: a practice's count).
/// A one-round match can override that count with `link_pick.single_battle_stages`.
/// The background is one of the game's link battle backgrounds (where it
/// states none, the one its stages are drawn on). Refused: a stage left to
/// rules that pick none, a background named that the game hasn't, a round
/// with no background to draw on.
pub fn places(content: &Content, game: &str, rounds: &[RoundSettings], picks: &mut Picks) -> Result<Vec<Stage>, String> {
    places_from(content, game, rounds, BackgroundPick::Game, picks)
}

/// [`places`], a background a round leaves picked as `backgrounds` says:
/// as the game picks a link battle's ([`places`]'), or one of the
/// background pool's, every game's, each as likely (saito's; docs/app.md
/// §1, "The battle's background"). Either draws one number for each
/// round's background, after its stage's, so the stages are the same
/// whichever it is. Refused besides: a background named that the pool
/// hasn't.
pub fn places_from(content: &Content, game: &str, rounds: &[RoundSettings], backgrounds: BackgroundPick, picks: &mut Picks) -> Result<Vec<Stage>, String> {
    places_from_limit(content, game, rounds, backgrounds, None, picks)
}

/// [`places_from`] with an optional cap on how many entries from `link_pick.stages`
/// are eligible (e.g. EXE6 Random Battle's 68 stages, `0x44`).
pub fn places_from_limit(
    content: &Content,
    game: &str,
    rounds: &[RoundSettings],
    backgrounds: BackgroundPick,
    stage_limit: Option<usize>,
    picks: &mut Picks,
) -> Result<Vec<Stage>, String> {
    places_with_weight(content, game, rounds, backgrounds, stage_limit, crate::StageWeightClass::TriBattle, picks)
}

/// Maps round `round_idx` (0-based) of a `total_rounds`-round set onto `pool_count`
/// progressive weight-class pools (Light → Middle → Heavy).
///
/// Distributes rounds evenly across the pools in ascending order, giving the
/// `total_rounds % pool_count` remainder rounds one each to the earlier pools:
/// - BO1 (1 round):  `[L]`
/// - BO3 (3 rounds): `[L, M, H]` (exact GBA Tri-Battle / Legacy Collection)
/// - BO5 (5 rounds): `[L, L, M, M, H]`
/// - BO7 (7 rounds): `[L, L, L, M, M, H, H]`
/// - BO9 (9 rounds): `[L, L, L, M, M, M, H, H, H]`
fn tri_battle_pool(round_idx: usize, total_rounds: usize, pool_count: usize) -> usize {
    let base = total_rounds / pool_count;
    let rem = total_rounds % pool_count;
    let mut start = 0;
    for p in 0..pool_count {
        let len = base + usize::from(p < rem);
        if round_idx < start + len {
            return p;
        }
        start += len;
    }
    pool_count - 1
}

/// [`places_from_limit`] with a game's weight-class terrain pool selection
/// (EXE3's 3 pools at `link_pick.pools`: Tri-Battle progresses Light → Middle → Heavy
/// across the set, Light/Middle/Heavy lock to one pool, and All mixes all pools).
pub fn places_with_weight(
    content: &Content,
    game: &str,
    rounds: &[RoundSettings],
    backgrounds: BackgroundPick,
    stage_limit: Option<usize>,
    weight_class: crate::StageWeightClass,
    picks: &mut Picks,
) -> Result<Vec<Stage>, String> {
    crate::playable(content, game)?;
    let pick = &content.rules().link_pick;
    let backgrounds = random_backgrounds(content, backgrounds);
    let mut out = Vec::with_capacity(rounds.len());
    for (i, round) in rounds.iter().enumerate() {
        let drawn = if !pick.pools.is_empty() && stage_limit.is_none() {
            let pool: &[StageHandle] = match weight_class {
                crate::StageWeightClass::TriBattle => &pick.pools[tri_battle_pool(i, rounds.len(), pick.pools.len())],
                crate::StageWeightClass::Light => pick.pools.first().map(Vec::as_slice).unwrap_or(&[]),
                crate::StageWeightClass::Middle => pick.pools.get(1).or_else(|| pick.pools.first()).map(Vec::as_slice).unwrap_or(&[]),
                crate::StageWeightClass::Heavy => pick.pools.get(2).or_else(|| pick.pools.last()).map(Vec::as_slice).unwrap_or(&[]),
                crate::StageWeightClass::All => &pick.stages,
            };
            (!pool.is_empty()).then(|| pool[picks.below(pool.len())])
        } else {
            let base_count = if i == 0 { pick.first_round_count(rounds.len()) } else { pick.stages.len() };
            let count = stage_limit.map_or(base_count, |cap| base_count.min(cap).min(pick.stages.len()));
            (!pick.stages.is_empty()).then(|| pick.stages[picks.below(count)])
        };
        let drawn_background = (!backgrounds.is_empty()).then(|| backgrounds[picks.below(backgrounds.len())]);
        let at = format!("round {}", i + 1);
        let stage = round.stage.or(drawn).ok_or_else(|| format!("{at}: {game}'s rules state no stage a link battle picks (link_pick.stages)"))?;
        let background = match (&round.background, drawn_background) {
            (Some(name), _) => crate::background(content, game, name).ok_or_else(|| crate::no_background(&at, game, name))?,
            (None, Some(drawn)) => drawn,
            (None, None) => content.stage_background().ok_or_else(|| format!("{at}: {game} states no background its link battles are drawn on"))?,
        };
        out.push(Stage { stage, background });
    }
    Ok(out)
}

/// The rounds of a random match of `game` from `picks`: a triple battle's,
/// each place picked (`places`) and stated; `stage` forces the first
/// round's stage.
fn random_rounds(content: &Content, game: &str, picks: &mut Picks, stage: Option<StageHandle>) -> Result<Vec<RoundSettings>, String> {
    let mut places = places(content, game, &vec![RoundSettings::default(); crate::rounds_for(TRIPLE_BATTLE)], picks)?;
    if let Some(s) = stage {
        places[0].stage = s;
    }
    Ok(places.into_iter().map(|p| RoundSettings::at(content, p)).collect())
}

/// A value a random side states of a fact its rules require: an enum's
/// variant, by its name, or a form (the version that is one: EXE6's
/// Cybeast).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Required {
    Variant(String),
    Form(FormHandle),
}

impl Required {
    /// As the facts' writer takes it.
    pub fn fact(&self) -> Fact<'_> {
        match self {
            Required::Variant(name) => Fact::Name(name),
            Required::Form(f) => Fact::Value(Value::Def(Registry::Form, f.0)),
        }
    }
}

/// What a random side states of the facts its rules require (those no
/// default states: EXE6's Cybeast, Gregar's or Falzar's): one of each,
/// picked at random (an enum's variants, a form fact's forms in the groups'
/// order), in the facts' order. (A list its rules require is stated with
/// the side: the form list picked, or the navi's own.)
fn required(content: &Content, picks: &mut Picks) -> Vec<(String, Required)> {
    let groups = crate::build::group_ids(content);
    crate::facts::required(content)
        .into_iter()
        .filter_map(|f| match f.ty {
            saito_content_api::FieldType::Enum(variants) => Some((f.name.to_string(), Required::Variant(variants[picks.below(variants.len())].clone()))),
            _ => {
                let mut forms = crate::facts::offered_forms(content, &f).filter(|forms| !forms.is_empty())?;
                let place = |h: &FormHandle| content.defs.forms[h.index()].record.version.as_ref().and_then(|v| groups.iter().position(|g| g == v));
                forms.sort_by_key(|h| place(h).unwrap_or(usize::MAX));
                Some((f.name.to_string(), Required::Form(forms[picks.below(forms.len())])))
            }
        })
        .collect()
}

/// What live play's players' required facts are picked from, with the
/// seed: a stream of their own, picked before the folders (the rules a
/// folder is picked by are its player's).
const VERSION_SALT: u32 = 0x5645_5253;

/// A form list of `game`: as many as a list holds (EXE6's five) of its
/// form-changing navi's listed forms of every version, picked at random, in
/// the versions' order (Gregar's, then Falzar's).
fn form_list(content: &Content, game: &str, picks: &mut Picks) -> Result<Vec<FormHandle>, String> {
    let all = crate::listed_forms(content, game)?;
    let mut picked: Vec<usize> = (0..all.len()).collect();
    picks.shuffle(&mut picked);
    picked.truncate(crate::facts::form_list_capacity(content));
    picked.sort();
    Ok(picked.iter().map(|&i| all[i]).collect())
}

impl Side {
    /// A live player of `game`: a new match's side (`Side::fresh`:
    /// MegaMan at his fresh stats, a NaviCust with no programs) that states
    /// `stated` (its rules' required facts), with this folder and form list.
    pub fn live(content: &Content, game: &str, folder: SavedFolder, forms: &[FormHandle], stated: &[(String, Required)]) -> Result<Side, String> {
        let mut side = Side::fresh(content, game)?;
        for (field, value) in stated {
            side.set_fact(content, field, &[value.fact()])?;
        }
        side.set_folder(content, &folder.into())?;
        let list: Vec<Fact> = forms.iter().map(|f| Fact::Value(Value::Def(Registry::Form, f.0))).collect();
        side.set_fact(content, content.defs.fact_name(PlayerFact::FormList).ok_or("the rules take no form list")?, &list)?;
        Ok(side)
    }

    /// A player of a match of `game` picked from `picks` as netplay picks
    /// one. Where the game's rules take a form list (EXE6's): what they
    /// require (a version), a random folder the rules accept, a form list,
    /// no patch cards. Else a plain side ([`plain_side`]).
    pub fn picked(content: &Arc<Content>, game: &str, picks: &mut Picks) -> Result<Side, String> {
        let stage = *crate::link_battle_stages(content, game).first().ok_or_else(|| format!("{game} has no link battle stage"))?;
        crate::playable(content, game)?;
        // (Its folder is picked on a round on the game's first link battle
        // stage, with the background its stages are drawn on.)
        let rounds = [RoundSettings::at(content, Stage { stage, background: content.stage_background().unwrap_or_default() })];
        if !picks_live(content) {
            return plain_side(content, game, &rounds, picks);
        }
        let stated = required(content, picks);
        let mut rules = rules_battle(content, game, &rounds, [&stated, &stated])?;
        let folder = folders::random_folder(content, game, &mut rules, 0, picks);
        let forms = form_list(content, game, picks)?;
        Side::live(content, game, folder, &forms, &stated)
    }
}

/// A plain side of a match of `game` on `rounds`: the navi a new side operates (`first_navi`:
/// MegaMan), its fresh stats, what its rules require picked from `picks`
/// (a version, where they take one) or its navi's own (its form list: the
/// version's five), the rest of its facts their defaults,
/// and a folder of the rules' pool picked from `picks` (else
/// the game's first chip with a code, thirty times).
fn plain_side(content: &Arc<Content>, game: &str, rounds: &[RoundSettings], picks: &mut Picks) -> Result<Side, String> {
    let navi = crate::first_navi(content, game).ok_or_else(|| format!("{game} has no navi with fresh stats"))?;
    let chip = (0..content.defs.chips.len() as u16)
        .map(saito_content_api::ChipHandle)
        .find(|&c| !content.chip(c).codes.is_empty() && ids::in_game(content, game, &content.defs.chip(c).key))
        .ok_or_else(|| format!("{game} has no chip with a code"))?;
    let folder = SavedFolder { chips: [FolderChip::new(chip, content.chip(chip).codes[0]); 30], regular: None, tags: None };
    let mut facts = crate::Facts::defaults(content);
    for (field, value) in required(content, picks) {
        facts.set(content, &field, &[value.fact()])?;
    }
    // (A list its rules require besides, where it isn't the form list: none
    // of them. No game has one.)
    for f in crate::facts::required(content) {
        if matches!(f.ty, saito_content_api::FieldType::Array(..)) {
            facts.set(content, f.name, &[])?;
        }
    }
    let mut side = Side { facts };
    side.set_navi(content, navi)?;
    side.set_folder(content, &folder.into())?;
    // (Its form list, where the rules take one: its version's own. Its
    // navi's level is every side's, its highest: `set_navi`.)
    side.state_own_forms(content);
    let m = Match { game: game.to_string(), seed: None, rounds: rounds.to_vec(), sides: [side.clone(), side.clone()], backgrounds: BackgroundPick::Game, custom_screen_time: None, random_battle: None, abd_mode: crate::AbdMode::Original, abd_chip_cap: None, cs_prob_fix: crate::CsProbFix::NONE, all_guard_disabled: false, dark_cut_in_fix: false, elcpuls2_lc: false, cut_in_enabled: false, prism_flash: false, balloon_999: false, real_op_auto_charge: [false, false], dimming_counter: crate::DimmingCounterMode::TimingGuard, stage_weight_class: crate::StageWeightClass::TriBattle, foldrbak_once: false, pa_limit: saito_battle::setup::PaLimit::Default, sun_enabled: true, ds_shout_enabled: false, ds_shout_max_only: false, tournament_intro: saito_battle::setup::TournamentIntroMode::Off };
    if let Ok(mut b) = crate::check::set_up(content, &m)
        && !folders::pool(content, game, &mut b, 0).is_empty()
    {
        side.set_folder(content, &folders::random_folder(content, game, &mut b, 0, picks).into())?;
    }
    Ok(side)
}

/// A plain match of `game`, for a game live play picks none of (EXE5's):
/// a triple battle's rounds, each place picked from `seed` and stated
/// (`stage` forces the first round's stage), and on both sides a plain
/// side (`plain_side`), each its own folder.
pub fn plain(content: &Arc<Content>, game: &str, seed: u32, stage: Option<StageHandle>) -> Result<Match, String> {
    let mut picks = Picks::new(seed);
    let rounds = random_rounds(content, game, &mut picks, stage)?;
    let sides = [plain_side(content, game, &rounds, &mut picks)?, plain_side(content, game, &rounds, &mut picks)?];
    Ok(Match { game: game.to_string(), seed: Some(seed), rounds, sides, backgrounds: BackgroundPick::Game, custom_screen_time: None, random_battle: None, abd_mode: crate::AbdMode::Original, abd_chip_cap: None, cs_prob_fix: crate::CsProbFix::NONE, all_guard_disabled: false, dark_cut_in_fix: false, elcpuls2_lc: false, cut_in_enabled: false, prism_flash: false, balloon_999: false, real_op_auto_charge: [false, false], dimming_counter: crate::DimmingCounterMode::TimingGuard, stage_weight_class: crate::StageWeightClass::TriBattle, foldrbak_once: false, pa_limit: saito_battle::setup::PaLimit::Default, sun_enabled: true, ds_shout_enabled: false, ds_shout_max_only: false, tournament_intro: saito_battle::setup::TournamentIntroMode::Off })
}

/// The battle live players' folders are picked against: two live players
/// of a match on `rounds` who state these (their folders anything: the
/// rules read the stats).
fn rules_battle(content: &Arc<Content>, game: &str, rounds: &[RoundSettings], stated: [&[(String, Required)]; 2]) -> Result<Battle, String> {
    let anything = SavedFolder { chips: [FolderChip::new(Default::default(), saito_battle::content::ChipCode(0)); 30], regular: None, tags: None };
    let side = |stated| Side::live(content, game, anything, &[], stated);
    let m = Match { game: game.to_string(), seed: None, rounds: rounds.to_vec(), sides: [side(stated[0])?, side(stated[1])?], backgrounds: BackgroundPick::Game, custom_screen_time: None, random_battle: None, abd_mode: crate::AbdMode::Original, abd_chip_cap: None, cs_prob_fix: crate::CsProbFix::NONE, all_guard_disabled: false, dark_cut_in_fix: false, elcpuls2_lc: false, cut_in_enabled: false, prism_flash: false, balloon_999: false, real_op_auto_charge: [false, false], dimming_counter: crate::DimmingCounterMode::TimingGuard, stage_weight_class: crate::StageWeightClass::TriBattle, foldrbak_once: false, pa_limit: saito_battle::setup::PaLimit::Default, sun_enabled: true, ds_shout_enabled: false, ds_shout_max_only: false, tournament_intro: saito_battle::setup::TournamentIntroMode::Off };
    crate::check::set_up(content, &m)
}

/// Live play's match of `game`, picked from `seed`.
/// Where the game's rules take a form list (EXE6's): a triple battle's
/// rounds, each a link battle's stage (`stage` forces the first round's)
/// and background, stated, a random folder each
/// player's rules accept (`crate::folders`), as many of the listed forms of
/// the navi that changes form as a list holds (five of MegaMan's ten
/// Crosses, of both versions) for each side's form list
/// (docs/engine/custom-screen.md §4.1), and what each player's rules
/// require picked too (a version, from a stream of its own from the seed:
/// none is assumed); both players are that navi at its fresh stats
/// (100 HP). Else it is [`plain`].
pub fn live(content: &Arc<Content>, game: &str, seed: u32, stage: Option<StageHandle>) -> Result<Match, String> {
    if !picks_live(content) {
        return plain(content, game, seed, stage);
    }
    let mut picks = Picks::new(seed);
    let rounds = random_rounds(content, game, &mut picks, stage)?;
    let mut own = Picks::new(seed ^ VERSION_SALT);
    let stated = [required(content, &mut own), required(content, &mut own)];
    let mut rules = rules_battle(content, game, &rounds, [&stated[0], &stated[1]])?;
    let folders =
        [folders::random_folder(content, game, &mut rules, 0, &mut picks), folders::random_folder(content, game, &mut rules, 1, &mut picks)];
    let forms = [form_list(content, game, &mut picks)?, form_list(content, game, &mut picks)?];
    let side = |side: usize| Side::live(content, game, folders[side], &forms[side], &stated[side]);
    let sides = [side(0)?, side(1)?];
    Ok(Match { game: game.to_string(), seed: Some(seed), rounds, sides, backgrounds: BackgroundPick::Game, custom_screen_time: None, random_battle: None, abd_mode: crate::AbdMode::Original, abd_chip_cap: None, cs_prob_fix: crate::CsProbFix::NONE, all_guard_disabled: false, dark_cut_in_fix: false, elcpuls2_lc: false, cut_in_enabled: false, prism_flash: false, balloon_999: false, real_op_auto_charge: [false, false], dimming_counter: crate::DimmingCounterMode::TimingGuard, stage_weight_class: crate::StageWeightClass::TriBattle, foldrbak_once: false, pa_limit: saito_battle::setup::PaLimit::Default, sun_enabled: true, ds_shout_enabled: false, ds_shout_max_only: false, tournament_intro: saito_battle::setup::TournamentIntroMode::Off })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The backgrounds a link battle of the game picks from, by name (the
    /// rules' `link_pick.backgrounds`).
    fn link_backgrounds(content: &Content) -> Vec<&str> {
        random_backgrounds(content, BackgroundPick::Game).into_iter().filter_map(|b| ids::background_name(content, b)).collect()
    }

    /// The pool pick draws each round's background from every game's, each as likely, and the stages as the
    /// game's pick draws them (one number a round's background either way); the same seed, the same places, so
    /// the two peers of a match agree.
    #[test]
    fn the_pool_pick_draws_from_every_game() {
        for (content, game) in [(crate::testing::exe6_content(), "exe6"), (crate::testing::exe5_content(), "exe5"), (crate::testing::exe4_content(), "exe4")] {
            let pool = content.pool_backgrounds();
            assert_eq!(pool.len(), content.background_pool.len(), "{game}: every one has a handle");
            let mut seen = std::collections::BTreeSet::new();
            for seed in 0..400 {
                let rounds = vec![RoundSettings::default(); 3];
                let by_game = places_from(&content, game, &rounds, BackgroundPick::Game, &mut Picks::new(seed)).unwrap();
                let by_pool = places_from(&content, game, &rounds, BackgroundPick::Pool, &mut Picks::new(seed)).unwrap();
                assert_eq!(by_pool, places_from(&content, game, &rounds, BackgroundPick::Pool, &mut Picks::new(seed)).unwrap(), "{game} {seed}");
                for (a, b) in by_game.iter().zip(&by_pool) {
                    assert_eq!(a.stage, b.stage, "{game} {seed}: the same stages");
                    assert!(pool.contains(&b.background), "{game} {seed}");
                    seen.insert(content.background_of(b.background).unwrap().0.to_string());
                }
            }
            assert_eq!(seen.into_iter().collect::<Vec<_>>(), ["exe1", "exe2", "exe3", "exe4", "exe45", "exe5", "exe6", "exegp", "oss"], "{game}: every game's");
        }
    }

    /// The game's pool pick draws each round's background from the match's game's part of the pool alone, every
    /// one of it in time, and the stages as the game's pick draws them.
    #[test]
    fn the_game_pool_pick_draws_from_the_game_alone() {
        for (content, game) in [(crate::testing::exe6_content(), "exe6"), (crate::testing::exe5_content(), "exe5"), (crate::testing::exe4_content(), "exe4")] {
            let own = content.game_pool_backgrounds();
            assert!(!own.is_empty(), "{game}: the pool has the game's own");
            assert!(own.iter().all(|&b| content.background_of(b).unwrap().0 == game), "{game}");
            let mut seen = std::collections::BTreeSet::new();
            for seed in 0..400 {
                let rounds = vec![RoundSettings::default(); 3];
                let by_game = places_from(&content, game, &rounds, BackgroundPick::Game, &mut Picks::new(seed)).unwrap();
                let by_own = places_from(&content, game, &rounds, BackgroundPick::GamePool, &mut Picks::new(seed)).unwrap();
                for (a, b) in by_game.iter().zip(&by_own) {
                    assert_eq!(a.stage, b.stage, "{game} {seed}: the same stages");
                    assert!(own.contains(&b.background), "{game} {seed}");
                    seen.insert(b.background.0);
                }
            }
            assert_eq!(seen.len(), own.len(), "{game}: every one of the game's drawn");
        }
    }
    use saito_battle::setup::effects;

    /// A random match's arena is picked as the game picks a link battle's
    /// (the rules' `link_pick`). EXE6's: its 96 link battle stages each
    /// once, in the original's record order, and 21 backgrounds, three of
    /// them twice. EXE5's: 96 indices over 82 stages, the first twelve
    /// records' twice (the original takes 76 off an index from 76 to 87)
    /// and the twelve those indices would have reached never, and 27
    /// backgrounds each once. A stage the pick never reaches is still a
    /// link battle stage a match may name.
    #[test]
    fn the_arena_is_picked_as_the_game_picks_it() {
        let name = |c: &Content, s: StageHandle| ids::local(&c.defs.stage(s).key).to_string();
        let six = crate::testing::exe6_content();
        let pick = &six.rules().link_pick;
        let names: Vec<String> = pick.stages.iter().map(|&s| name(&six, s)).collect();
        assert_eq!(names, (1..=96).map(|n| format!("netbattle-{n}")).collect::<Vec<_>>());
        let mut pool = crate::link_battle_stages(&six, "exe6");
        let mut listed = pick.stages.clone();
        (pool.sort(), listed.sort());
        assert_eq!(pool, listed, "every link battle stage, once");
        let backgrounds = link_backgrounds(&six);
        assert_eq!((backgrounds.len(), backgrounds[0], backgrounds[1], backgrounds[2]), (21, "lans-hp", "acdc-hp", "acdc-hp"));
        assert_eq!(backgrounds.iter().collect::<std::collections::BTreeSet<_>>().len(), 18);

        let five = crate::testing::exe5_content();
        let pick = &five.rules().link_pick;
        let names: Vec<String> = pick.stages.iter().map(|&s| name(&five, s)).collect();
        assert_eq!(names.len(), 96);
        assert_eq!(names[76..88], names[..12], "an index from 76 to 87 is the record 76 before it");
        assert_eq!((names[0].as_str(), names[75].as_str(), names[88].as_str(), names[95].as_str()), ("netbattle-1", "netbattle-74", "netbattle-87", "netbattle-94"));
        let reached: std::collections::BTreeSet<&String> = names.iter().collect();
        assert_eq!(reached.len(), 82);
        let never: Vec<String> = crate::link_battle_stages(&five, "exe5").into_iter().map(|s| name(&five, s)).filter(|n| !reached.contains(n)).collect();
        assert_eq!(never, (75..=86).map(|n| format!("netbattle-{n}")).collect::<Vec<_>>(), "records 76 to 87");
        assert!(crate::link_stage(&five, "exe5", "netbattle-80").is_ok(), "a match may name one all the same");
        // (Its 27 numbers, 21 backgrounds: a liberation map's number is its
        // area's background, acdc-area's 0x08 and 0x0C.)
        let backgrounds = link_backgrounds(&five);
        assert_eq!((backgrounds.len(), backgrounds.iter().collect::<std::collections::BTreeSet<_>>().len()), (27, 21));
        assert_eq!((backgrounds[8], backgrounds[12]), ("acdc-area", "acdc-area"));
        // The places a match leaves to its seed are of the pick's stages and
        // backgrounds, the first round's of the first round's count: EXE6's
        // all 96, EXE5's the first 68 (a practice's 0x44: netbattle-1 to
        // netbattle-66, the fold past them). (Five rounds: a set of any
        // number picks its rounds after the first alike.)
        assert_eq!((six.rules().link_pick.first_round_stages, five.rules().link_pick.first_round_stages), (96, 68));
        assert_eq!(names[67], "netbattle-66");
        let mut past = 0;
        for (content, game) in [(&six, "exe6"), (&five, "exe5")] {
            let pick = &content.rules().link_pick;
            let first_round = &pick.stages[..pick.first_round_stages];
            let backgrounds = link_backgrounds(content);
            for seed in 0..200 {
                let a = places(content, game, &vec![RoundSettings::default(); 5], &mut Picks::new(seed)).unwrap();
                assert!(first_round.contains(&a[0].stage), "{game} seed {seed}: the first round's stage");
                for place in &a {
                    assert!(pick.stages.contains(&place.stage), "{game} seed {seed}");
                    let background = ids::background_name(content, place.background);
                    assert!(background.is_some_and(|b| backgrounds.contains(&b)), "{game} seed {seed}: {background:?}");
                }
                past += a[1..].iter().filter(|p| !first_round.contains(&p.stage)).count();
            }
        }
        assert!(past > 0, "a later round picks past the first round's");
    }

    #[test]
    fn exe45_single_and_longer_sets_use_their_original_draw_counts() {
        let c = crate::testing::exe45_content();
        let mut m = Match::empty(&c, "exe45").unwrap();
        let stages: Vec<_> = (1..=96)
            .map(|n| {
                let record = if (77..=88).contains(&n) { n - 76 } else { n };
                crate::link_stage(&c, "exe45", &format!("netbattle-{record}")).unwrap()
            })
            .collect();
        assert_eq!(c.rules().link_pick.stages, stages);
        assert_eq!(crate::link_battle_stages(&c, "exe45").len(), 84);
        let backgrounds = c.link_battle_backgrounds();
        for wins in 1..=crate::MAX_FIRST_TO {
            m.rounds.resize(crate::rounds_for(wins), RoundSettings::default());
            let count = if wins == 1 { 68 } else { 96 };
            let mut seen = std::collections::BTreeSet::new();
            for seed in 0..1024 {
                let mut rng = Picks::new(seed);
                let places = m.places(&c, seed).unwrap();
                seen.insert(places[0].stage);
                for place in places {
                    assert_eq!(place.stage, stages[rng.below(count)], "first to {wins}, seed {seed}");
                    assert_eq!(place.background, backgrounds[rng.below(backgrounds.len())]);
                }
            }
            assert_eq!(seen.len(), if wins == 1 { 68 } else { 84 });
        }
        // An explicitly chosen practice or replay stage still wins over a BO1 draw.
        m.rounds.truncate(1);
        m.rounds[0].stage = Some(stages[95]);
        assert_eq!(m.places(&c, 42).unwrap()[0].stage, stages[95]);
    }

    /// A round's part a match states is that, and moves no other part's
    /// pick: every round's stage and background are drawn whether stated or
    /// not. A match that states nothing has a random match's places of its
    /// seed; one that names a background its game hasn't, or leaves a stage
    /// to rules that pick none, has none.
    #[test]
    fn a_stated_part_moves_no_other_pick() {
        let content = crate::testing::exe6_content();
        let none = vec![RoundSettings::default(); 5];
        let picked = places(&content, "exe6", &none, &mut Picks::new(9)).unwrap();
        let stage = crate::link_stage(&content, "exe6", "netbattle-12").unwrap();
        let mut stated = none.clone();
        stated[1].stage = Some(stage);
        stated[3].background = Some("undernet".into());
        let with = places(&content, "exe6", &stated, &mut Picks::new(9)).unwrap();
        let undernet = crate::background(&content, "exe6", "undernet").unwrap();
        for (i, (a, b)) in picked.iter().zip(&with).enumerate() {
            let want = match i {
                1 => Stage { stage, ..*a },
                3 => Stage { background: undernet, ..*a },
                _ => *a,
            };
            assert_eq!(*b, want, "round {}", i + 1);
        }
        let live = live(&content, "exe6", 9, None).unwrap();
        assert_eq!(live.first_to(), crate::TRIPLE_BATTLE);
        assert_eq!(live.places(&content, 9).unwrap(), picked[..3], "a random match's places, stated");
        let bad = [RoundSettings { stage: None, background: Some("nowhere".into()) }];
        assert_eq!(places(&content, "exe6", &bad, &mut Picks::new(9)), Err("round 1: no background \"nowhere\" in exe6".to_string()));
    }

    /// Live play's match from a seed: a link battle's stage (the 96 the
    /// original picks from), legal folders, a form list of five Crosses of
    /// both games per side; the same seed, the same match; a forced stage.
    #[test]
    fn the_live_match_is_picked_from_the_seed() {
        let content = crate::testing::exe6_content();
        // The navi: MegaMan at what every side's save brings (1000 HP), as
        // a new match's, with no NaviCust programs (road panels carry him).
        let m = live(&content, "exe6", 0, None).unwrap();
        let fresh = &crate::Match::empty(&content, "exe6").unwrap().sides[0];
        let started = crate::check::round_stats(&content, &m).unwrap();
        for (side, s) in m.sides.iter().zip(&started) {
            let navicust = |s: &Side| (crate::testing::navicust_expansions(&content, s), s.facts.get(&content, "navicust_programs"));
            assert_eq!((side.navi(&content), navicust(side), side.level(&content)), (fresh.navi(&content), navicust(fresh), fresh.level(&content)));
            assert!(side.version(&content).is_some(), "a picked EXE6 side states its version");
            // (The sun, ChpShufl and NumbrOpn: EXE6's own stats.)
            let stat = |name: &str| s.game_stat(&content, name);
            let flag = |on: bool| Some(saito_content_api::FieldValue::Bool(on));
            assert_eq!((s.max_base_hp, s.hp, s.max_hp, s.reg_up, stat("sun")), (1000, 1000, 1000, 50, flag(true)));
            assert!(!s.float_shoes && !s.air_shoes && !s.undershirt && !s.super_armor);
            assert_eq!((stat("chip_shuffle"), stat("number_open")), (flag(false), flag(false)));
        }
        let stages = crate::link_battle_stages(&content, "exe6");
        assert_eq!(stages.len(), 96);
        let mut seen = std::collections::BTreeSet::new();
        let navi = content.form_changing_navi().unwrap();
        for seed in 0..12 {
            let m = live(&content, "exe6", seed, None).unwrap();
            let setup = m.round(&content, seed);
            assert!(stages.contains(&setup.settings.stage));
            assert_eq!(setup.settings.effects & effects::RANDOM, 0);
            seen.insert(setup.settings.stage);
            let mut b = crate::check::start(&content, &m).unwrap();
            for side in 0..2 {
                assert!(folders::problems(&mut b, side as u8, &m.sides[side].folder(&content)).is_empty());
                // (What the round's player brought, as the engine reads
                // it back: the side's list and version.)
                use saito_battle::content::PlayerFact;
                let brought = b.fact(side as u8, PlayerFact::FormList).unwrap();
                let list: Vec<_> = (0..crate::facts::form_list_capacity(&content)).filter_map(|k| brought.form(k)).collect();
                assert_eq!(list, m.sides[side].facts.form_list(&content));
                assert_eq!(list.len(), 5);
                let forms = content.navi(navi).forms.as_ref().unwrap();
                for f in &list {
                    assert!(forms.listed("gregar").contains(f) || forms.listed("falzar").contains(f));
                }
                assert_eq!(b.version(side as u8), m.sides[side].version(&content));
                assert_eq!(m.sides[side].facts.get(&content, "beast_out"), Some(crate::facts::Stated::Flag(true)));
                // (A picked side states its Cybeast and its form list, and
                // nothing else: the rest is its rules' defaults.)
                // (Besides its navi and its folder.)
                let side_parts = ["navi", "folder", "regular_chip", "tag_chips"];
                let stated: Vec<&str> = crate::facts::fields(&content)
                    .iter()
                    .map(|f| f.name)
                    .filter(|n| !side_parts.contains(n) && !m.sides[side].facts.is_default(&content, n))
                    .collect();
                assert_eq!(stated, ["crosses", "cybeast"]);
            }
            assert_eq!(live(&content, "exe6", seed, None).unwrap(), m);
            assert!(crate::check_match(&content, &m).is_empty(), "{:?}", crate::check_match(&content, &m));
        }
        assert!(seen.len() > 6, "{seen:?}");
        // Both games come up, and some seed offers both games' Crosses.
        let games: std::collections::BTreeSet<String> =
            (0..12).flat_map(|seed| live(&content, "exe6", seed, None).unwrap().sides.map(|s| format!("{:?}", s.version(&content)))).collect();
        assert_eq!(games.len(), 2);
        let mixed = (0..12).any(|seed| {
            let list = live(&content, "exe6", seed, None).unwrap().sides[0].facts.form_list(&content);
            let gregar = list.iter().filter(|&&f| content.form(f).version.as_deref() == Some("gregar")).count();
            gregar > 0 && gregar < 5
        });
        assert!(mixed);
        let forced = live(&content, "exe6", 3, Some(crate::link_stage(&content, "exe6", "netbattle-43").unwrap())).unwrap();
        assert_eq!(ids::local(&content.defs.stage(forced.rounds[0].stage.unwrap()).key), "netbattle-43");
        assert_eq!(forced.sides, live(&content, "exe6", 3, None).unwrap().sides);
        assert!(crate::link_stage(&content, "exe6", "netbattle-100").is_err());
        // Another game's name is none of this game's.
        assert!(crate::link_stage(&content, "exe6", "exe6:netbattle-43").is_err()); // (written in full)
    }

    /// A plain match is one the checks accept (its folder the rules' pick),
    /// and live play of EXE5 is one, of EXE5's alone.
    #[test]
    fn a_plain_match_is_legal() {
        let content = crate::testing::exe6_content();
        let m = plain(&content, "exe6", 4, None).unwrap();
        assert_eq!(crate::check_match(&content, &m), Vec::<String>::new());
        assert_ne!(m.sides[0].folder(&content).chips[0], m.sides[0].folder(&content).chips[1], "a picked folder");
        // (Its sides' versions picked: EXE6's rules take one, the Cybeast.)
        assert!(m.sides.iter().all(|s| s.version(&content).is_some()));
        let content = crate::testing::exe5_content();
        let m = live(&content, "exe5", 4, None).unwrap();
        assert_eq!(crate::check_match(&content, &m), Vec::<String>::new());
        assert_eq!(m.game, "exe5");
        // (EXE5's rules take no version.)
        assert!(m.sides.iter().all(|s| s.version(&content).is_none()));
        // (Nothing else: EXE5's rules require no other fact, and a random
        // side's are their defaults, but its navi and its folder: its auto
        // battle data the rules' default, nothing learned.)
        let defaults = crate::Facts::defaults(&content);
        for s in &m.sides {
            let own = ["navi", "folder", "regular_chip", "tag_chips"];
            for f in crate::facts::fields(&content).into_iter().filter(|f| !own.contains(&f.name)) {
                assert_eq!(s.facts.get(&content, f.name), defaults.get(&content, f.name), "{}", f.name);
            }
        }
        assert!(m.sides.iter().flat_map(|s| s.folder(&content).chips().collect::<Vec<_>>()).all(|c| ids::in_game(&content, "exe5", &content.defs.chip(c.id).key)));
        // (A random match states no auto battle data: its file has none.)
        assert!(!crate::write(&content, &m).contains("auto_battle"));
        assert_eq!(crate::parse(&content, &crate::write(&content, &m)).unwrap(), m);
    }
}
