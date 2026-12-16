//! The dummy that fights (its Action Fights, at a Level): saito-training's player on the network of the saito-ai
//! repository ([`super::weights`]: downloaded when Fights is first picked, or `SAITO_AI_WEIGHTS`'s file), plugged
//! into the practice battle's live play, with its chips' fingerprints made on threads of their own. The `ai`
//! feature's: a build without it has no Fights and no Level (`ACTIONS`, [`shown_rows`](super::shown_rows)).

use super::weights::Weights;
use super::{LEVEL_COUNT, Session};
use crate::screens::ScreenId;
use crate::shell::Shell;
use saito_battle::Battle;
use saito_battle::battle::mode;
use saito_battle::content::ChipClass;
use saito_battle::custom::Layer;
use saito_battle::input::keys;
use saito_content_api::ChipHandle;
use saito_frontend::driver::{Ai, InFight, LivePlayer, OnCustomScreen, Opponent};
use saito_match::Set;
use saito_training::ai::{Arriving, Fingerprinter, Level, Status, Stopped, WaitingAi};
use saito_ui::{GettingReady, PracticeView};
use slint::ComponentHandle;
use std::path::PathBuf;

/// How well the dummy fights (its Action Fights: the AI's), in the Level row's order; Normal at first.
pub(super) const LEVELS: [Level; LEVEL_COUNT] = [Level::Easy, Level::Normal, Level::Hard];

/// The network-backed part of [`Plugged`] for standard custom-screen EXE games.
pub(crate) struct NetPlugged {
    pub(crate) net: Arriving,
    pub(crate) fingerprints: Fingerprinter,
    chips: usize,
    pub(crate) stopped: Stopped,
}

/// The AI plugged into the dummy's live play ([`plug`]): its level (its place in [`LEVELS`]), its network
/// state when backed by `saito-training` (`None` for EXE4.5 Controller-3 [`RealOpAi`], which needs neither
/// weights nor chip fingerprints), and `out`, taken out since ([`watch`]: the dummy stands still).
pub(crate) struct Plugged {
    pub(crate) level: usize,
    pub(crate) net: Option<NetPlugged>,
    out: bool,
}

/// Lightweight Controller-3 Real Operation AI for EXE4.5 Practice (`Action: Fights`).
///
/// The `saito-training` neural network is trained on direct D-pad + custom-screen EXE
/// games and would hold `B` (spamming 50-frame deck shuffles) without ever toggling `R`.
/// `RealOpAi` instead operates EXE4.5's Controller-3 buttons directly: keeping the equipped
/// attack stance active, selecting and firing affordable chips from the 3-slot bar,
/// shuffling when stuck on unaffordable slots, and raising Shield when equipped against incoming
/// threats at Easy / Normal / Hard cadence.
struct RealOpAi {
    level: Level,
    seed: u64,
    rng: u64,
    guard_cooldown: u16,
    chip_cooldown: u16,
}

impl RealOpAi {
    fn new(level: Level, seed: u64) -> Self {
        let initial = seed ^ 0x9E37_79B9_7F4A_7C15;
        Self { level, seed, rng: initial, guard_cooldown: 0, chip_cooldown: 0 }
    }

    fn next_u32(&mut self) -> u32 {
        self.rng = self.rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 32) as u32
    }

    fn chip_cost(b: &Battle, chip: ChipHandle) -> u16 {
        match b.content.chip(chip).class {
            ChipClass::Giga => 0x4000,
            ChipClass::Mega => 0x2A00,
            _ => 0x1500,
        }
    }

    fn chip_score(b: &Battle, chip: ChipHandle) -> (u8, u16) {
        let def = b.content.chip(chip);
        let tier = match def.class {
            ChipClass::Giga => 3,
            ChipClass::Mega => 2,
            _ => 1,
        };
        (tier, def.damage)
    }

    fn under_threat(b: &Battle, side: usize) -> bool {
        let Some(r) = b.player(side as u8) else {
            return false;
        };
        let o = b.objects.get(r);
        let mask: u32 = if side == 0 { 0x5000_0000 } else { 0xA000_0000 };
        if (b.field.flags(o.panel.x, o.panel.y) & mask) != 0 {
            return true;
        }
        let fx = if side == 0 { o.panel.x.wrapping_add(1) } else { o.panel.x.wrapping_sub(1) };
        (1..=6).contains(&fx) && (b.field.flags(fx, o.panel.y) & mask) != 0
    }
}

impl Ai for RealOpAi {
    fn fight(&mut self, b: &Battle, side: u8, _theirs: u16) -> u16 {
        self.guard_cooldown = self.guard_cooldown.saturating_sub(1);
        self.chip_cooldown = self.chip_cooldown.saturating_sub(1);

        let s = side as usize & 1;
        if b.round.mode == mode::FIGHTING && b.fight.state == saito_battle::battle::fight::TACTICS {
            return b.tactics_auto_dismiss_keys(side).unwrap_or(0);
        }
        if b.round.mode != mode::FIGHTING
            || b.fight.state != saito_battle::battle::fight::FIGHTING
            || b.is_dimmed()
            || (b.inputs[s].held & keys::GBA) != 0
        {
            return 0;
        }
        let Some(hud) = b.real_op_hud[s] else {
            return 0;
        };
        if hud.shuffling || hud.pa_mode {
            return 0;
        }

        let gauge = b.gauge_for(side);
        let (guard_pct, guard_cd, chip_cd) = match self.level {
            Level::Easy => (20u32, 120u16, 45u16),
            Level::Normal => (45, 75, 20),
            Level::Hard => (75, 45, 6),
        };

        let (attack, shield) = saito_frontend::driver::real_op_practice_buttons(b, side, hud.stance);
        // 1. React to incoming threats with the equipped shield.
        if self.guard_cooldown == 0
            && let Some(key) = shield
            && gauge >= 0x0B00
            && Self::under_threat(b, s)
            && (self.next_u32() % 100) < guard_pct
        {
            self.guard_cooldown = guard_cd;
            return key;
        }

        // 2. Keep the attack stance active so Controller-3 RockMan stays engaged.
        if hud.stance == 0 {
            return attack;
        }

        // 3. Pick and fire the strongest affordable chip from the 3-slot bar.
        if self.chip_cooldown == 0 && b.hands[s].remaining() < 5 {
            let cur = (hud.cursor as usize).min(2);
            let mut best: Option<(usize, (u8, u16))> = None;
            for (idx, slot) in hud.slots.iter().enumerate() {
                let Some(chip) = *slot else { continue };
                if gauge >= Self::chip_cost(b, chip) {
                    let score = Self::chip_score(b, chip);
                    if best.is_none_or(|(_, prev)| score > prev) {
                        best = Some((idx, score));
                    }
                }
            }
            if let Some((target, _)) = best {
                if target == cur {
                    self.chip_cooldown = chip_cd;
                    return keys::A;
                }
                return if (cur + 1) % 3 == target { keys::RIGHT } else { keys::LEFT };
            }
            if gauge >= 0x1500 && hud.deck_remaining > 3 && hud.slots.iter().any(Option::is_some) {
                self.chip_cooldown = 60;
                return keys::B;
            }
        }

        0
    }

    fn custom_screen(&mut self, _b: &Battle, _side: u8, _layer: &Layer) -> u16 {
        0
    }

    fn reset(&mut self) {
        self.rng = self.seed ^ 0x9E37_79B9_7F4A_7C15;
        self.guard_cooldown = 0;
        self.chip_cooldown = 0;
    }
}

/// The dummy's AI as its Action needs it: while it fights, saito-training's `WaitingAi` at `level` (a new one for
/// another level) on the network `net` gives (asked for then: the app's [`Weights::wanted`]; till it arrives the
/// dummy waits, its custom screen held), its draws from `seed`, the fingerprints of its game's chips made on threads
/// of their own and kept in `cache` (the app's: [`fingerprints_folder`]), both builds' folders' chips asked for at
/// once, so they are made while the round opens; none otherwise. For EXE4.5 Real Operation (`real_operation()`),
/// plugs [`RealOpAi`] directly without loading weights or fingerprinting chips.
pub(crate) fn plug(live: &mut LivePlayer, opponent: Opponent, level: usize, seed: u32, plugged: Option<Plugged>, cache: Option<PathBuf>, net: impl FnOnce() -> Arriving) -> Option<Plugged> {
    let wanted = (opponent.in_fight == InFight::Ai || opponent.on_custom_screen == OnCustomScreen::Ai).then_some(level);
    let content = live.set().content().clone();
    let real_op = content.rules().flow.real_operation();
    if wanted == plugged.as_ref().map(|p| p.level) && plugged.as_ref().is_none_or(|p| p.net.is_none() == real_op) {
        return plugged;
    }
    let Some(level) = wanted else {
        live.set_ai(None);
        return None;
    };
    if real_op {
        live.set_ai(Some(Box::new(RealOpAi::new(LEVELS[level], seed as u64))));
        return Some(Plugged { level, net: None, out: false });
    }
    let fingerprints = Fingerprinter::start(&content, fingerprint_threads(), cache);
    fingerprints.want(saito_training::ai::setup_chips(&content, live.set().first()));
    let net = net();
    let ai = WaitingAi::new(net.clone(), LEVELS[level], seed as u64, fingerprints.clone());
    let plugged = Plugged { level, net: Some(NetPlugged { net, fingerprints, chips: 0, stopped: ai.stopped() }), out: false };
    live.set_ai(Some(Box::new(ai)));
    Some(plugged)
}

/// The session's dummy's AI as its Action and Level now have it, on `live` (the session's battle's), its network
/// the process's (`weights`).
pub(super) fn replug(live: &mut LivePlayer, session: &mut Session, weights: &mut Weights) {
    session.ai = plug(live, session.opponent, session.level, session.seed, session.ai.take(), Some(fingerprints_folder()), || weights.wanted());
}

/// A new set (another arena, or the dummy's build): the dummy's AI, if one is plugged in, has its chips'
/// fingerprints asked for at once (a build it hasn't met: made while the round opens).
pub(super) fn want_chips(session: &Session, set: &Set) {
    if let Some(net) = session.ai.as_ref().and_then(|ai| ai.net.as_ref()) {
        net.fingerprints.want(saito_training::ai::setup_chips(set.content(), set.first()));
    }
}

/// Where the dummy's AI keeps its chips' fingerprints (by content: `fingerprints-<game>-<hash>.json`), so a chip
/// is made once: the data folder's `fingerprints` (in the browser, the page's kept folder).
fn fingerprints_folder() -> PathBuf {
    crate::paths::data().join("fingerprints")
}

/// The threads the dummy's chips' fingerprints are made on: a core left to the battle, and four at most (EXE5's
/// first wait about 3 s on four: docs/design/training-ai.md §10.3); four where the system doesn't say (a browser,
/// whose are its workers).
fn fingerprint_threads() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get().saturating_sub(1)).clamp(1, 4)
}

/// The dummy's AI as it goes, after the frame's ticks: one that stopped (its network couldn't be had or played,
/// its fingerprints couldn't be made, or it had nothing it could do) is said in the log and taken out, the dummy
/// standing still; and while its network is on its way or its chips' fingerprints are being made, the corner over
/// the battle says it is getting ready, with how many of those are done (the network one of them:
/// `PracticeView.getting-ready`, told as it changes).
pub(super) fn watch(shell: &mut Shell) {
    let Some(session) = shell.practice.session.as_mut() else { return };
    let mut ready = GettingReady::default();
    let mut take_out = false;
    if let Some(ai) = session.ai.as_mut().filter(|ai| !ai.out)
        && let Some(net) = ai.net.as_mut()
    {
        let failed = match net.net.get() {
            Some(Err(why)) => Some(why.clone()),
            _ => net.stopped.why(),
        };
        if let Some(why) = failed {
            crate::errors::log("the dummy's AI", &why);
            ai.out = true;
            take_out = true;
        } else {
            let (done, of) = match net.fingerprints.status() {
                Status::Making { done, of } => {
                    net.chips = net.chips.max(of);
                    (done, of)
                }
                _ => (net.chips, net.chips),
            };
            let arrived = net.net.get().is_some();
            if done < of || !arrived {
                ready = GettingReady { shown: true, made: (done + arrived as usize) as i32, asked: (of + 1) as i32 };
            }
        }
    }
    let told = (session.getting_ready != ready).then(|| {
        session.getting_ready = ready.clone();
        ready
    });
    if take_out
        && let Some(b) = shell.battle.as_mut().filter(|b| b.owner == ScreenId::Practice)
        && let Some(live) = b.stage.player.live_mut()
    {
        live.set_ai(None);
    }
    if let Some(ready) = told {
        shell.ui().global::<PracticeView>().set_getting_ready(ready);
    }
}

#[cfg(test)]
mod tests {
    use super::super::NORMAL;
    use super::*;

    /// saito-training's fixture network (small, its parameters random), arrived.
    pub(crate) fn fixture() -> Arriving {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../saito-training/tests/fixtures/net.safetensors");
        Arriving::arrived(saito_training::net::Net::from_safetensors(&std::fs::read(path).unwrap()).map(std::sync::Arc::new))
    }

    /// The Level row's values, in its order.
    #[test]
    fn the_levels_are_easy_normal_and_hard() {
        assert_eq!(LEVELS, [Level::Easy, Level::Normal, Level::Hard]);
        assert_eq!(LEVELS[NORMAL], Level::Normal, "Normal at first");
    }

    /// The dummy's AI is plugged in while its Action or its custom screen is the AI's, at the level chosen (a
    /// new one for another level), and taken out otherwise; its network is asked for only as one is plugged in.
    #[test]
    fn the_dummys_ai_is_plugged_in_while_its_choices_are_the_ais() {
        let content = saito_match::testing::exe6_content();
        let m = saito_match::pick::live(&content, "exe6", 3, None).unwrap();
        let mut live = LivePlayer::new(Set::of(&content, &m, 3));
        let still = Opponent::default();
        let fights = Opponent { in_fight: InFight::Ai, ..still };
        let picks = Opponent { on_custom_screen: OnCustomScreen::Ai, ..still };
        let level = |p: &Option<Plugged>| p.as_ref().map(|p| p.level);
        let unasked = || -> Arriving { panic!("a network asked for with no AI") };
        let plugged = plug(&mut live, still, NORMAL, 3, None, None, unasked);
        assert_eq!(level(&plugged), None);
        let plugged = plug(&mut live, fights, NORMAL, 3, plugged, None, fixture);
        assert_eq!(level(&plugged), Some(NORMAL));
        // (Both builds' folders' chips asked for as it is plugged in.)
        let asked = |p: &Option<Plugged>| match p.as_ref().unwrap().net.as_ref().unwrap().fingerprints.status() {
            Status::Making { of, .. } => of,
            Status::Ready => saito_training::ai::setup_chips(&content, live.set().first()).len(),
            other => panic!("{other:?}"),
        };
        assert!(asked(&plugged) > 10, "{}", asked(&plugged));
        let plugged = plug(&mut live, fights, 2, 3, plugged, None, fixture);
        assert_eq!(level(&plugged), Some(2), "another level: another AI");
        let plugged = plug(&mut live, picks, 2, 3, plugged, None, unasked);
        assert_eq!(level(&plugged), Some(2), "the custom screen alone");
        let plugged = plug(&mut live, still, 2, 3, plugged, None, unasked);
        assert_eq!(level(&plugged), None, "taken out");
    }

    /// EXE4.5 `InFight::Ai` plugs [`RealOpAi`] directly without requesting EXE6 network weights,
    /// attacks with L when R is Shield, gets both Navis moving, and plays Battle Chips from the 3-slot bar.
    #[test]
    fn exe45_real_op_ai_plugs_immediately_and_plays_controller3() {
        use saito_battle::PlayerTick;
        use saito_frontend::driver::Driver;

        let content = saito_match::testing::exe45_content();
        let mut m = saito_match::pick::live(&content, "exe45", 5, None).unwrap();
        let builds = saito_match::build::Builds::of(&content, &m.game).unwrap();
        builds.take_preset(&content, &mut m.sides[1], "action_r", "shield").unwrap();
        let fights = Opponent { in_fight: InFight::Ai, on_custom_screen: OnCustomScreen::Ai };
        let mut live = LivePlayer::against(Set::of(&content, &m, 5), fights, 5);
        let unasked = || -> Arriving { panic!("EXE4.5 RealOpAi must not ask for EXE6 network weights") };
        let plugged = plug(&mut live, fights, NORMAL, 5, None, None, unasked);
        assert_eq!(plugged.as_ref().map(|p| (p.level, p.net.is_none())), Some((NORMAL, true)));

        let mut b = live.start();
        let mut l_seen = false;
        let mut p1_moved = false;
        let mut min_deck = 30u8;
        let mut init_p1 = None;
        for _ in 0..700 {
            let Some(step) = live.next(&b, PlayerTick::buttons(b.tactics_auto_dismiss_keys(0).unwrap_or(0))) else { break };
            b.tick(&step.input, step.events);
            live.follow(&b);
            if b.round.mode != mode::FIGHTING {
                continue;
            }
            if let Some(r1) = b.player(1) {
                let o1 = b.objects.get(r1);
                let pos = (o1.panel.x, o1.panel.y);
                p1_moved |= pos != *init_p1.get_or_insert(pos);
            }
            if let Some(hud) = b.real_op_hud[1] {
                l_seen |= hud.stance == 2;
                min_deck = min_deck.min(hud.deck_remaining);
            }
        }
        assert!(l_seen && p1_moved && min_deck < 30, "RealOpAi should engage L stance, move, and play chips: ({l_seen}, {p1_moved}, {min_deck})");
    }
}
