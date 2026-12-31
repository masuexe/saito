//! The main menu (docs/design/app-ui.md §6): PLAY, REPLAYS, SETTINGS, EXIT, and the demo reel.
//!
//! The reel is a battle of the selected game playing itself: the player's latest replays of the game, one after
//! another (`crate::replays::Reel`: found and read on a thread as the menu shows; one that doesn't play here
//! is passed over); with none, a set between new builds of the game's first two versions
//! (`saito_match::build`: each with the folder a new save starts with), each side pressing by itself. It is
//! silent (the title music plays over the menu) and takes no keys.

use crate::games::Ready;
use crate::screens::{Screen, ScreenId};
use crate::shell::Shell;
use crate::stage::Stage;
use saito_frontend::driver::{Driver, InFight, LivePlayer, OnCustomScreen, Opponent};
use saito_frontend::player::Player;
use saito_frontend::replay::ReplayPlayer;
use saito_render::vfont::TextRenderer;
use saito_ui::MenuView;
use slint::ComponentHandle;
use std::rc::Rc;
use web_time::Instant;

/// The tick the screenshot pass holds the reel at: in the first turn's fight.
const STILL_AT: u32 = 700;

/// What the reel shows.
struct Reel {
    stage: Stage,
    game: String,
    /// The ticks played, for the buttons the left side presses by itself.
    ticks: u32,
    /// Its left side is pressed by the reel (a set made for it); a replay's sides are its recording's.
    pressed: bool,
}

/// A reel whose cross-game background assets are still extracting asynchronously (`S-148`).
/// Held off-screen until its backgrounds are ready so the demo never starts on a fallback
/// background and abruptly switches mid-playback.
struct PreparingReel {
    reel: Reel,
    needed_backgrounds: Vec<saito_battle::content::BackgroundId>,
}

#[cfg(gp_editor)]
struct GpDemoReel {
    session: saito_gp_render::GpSession,
    frame: saito_gp_render::Frame,
    card_overlay: Option<saito_gp_render::CardOverlay>,
    last_hd: bool,
    last_hd_rev: u64,
    surface: crate::stage::Surface,
    last: Option<Instant>,
    accum: f64,
    end_hold: u32,
}

#[derive(Default)]
pub struct Menu {
    #[cfg(pon)]
    doja_preview: Option<super::pon::Preview>,
    reel: Option<Reel>,
    preparing: Option<PreparingReel>,
    #[cfg(gp_editor)]
    gp_reel: Option<GpDemoReel>,
    #[cfg(gp_editor)]
    gp_replays: Option<Vec<crate::gp_replay::GpReplayFile>>,
    #[cfg(gp_editor)]
    gp_round: usize,
    /// Where the reel's replays come from: the game they are of, and its latest.
    source: Option<(String, crate::replays::Reel)>,
    /// The reel's battles, counted for the UI.
    reels: i32,
    /// After a change of game, the next reel isn't made until then: making it (its match, its battle, its player)
    /// is 25 to 35 ms of the window's thread, which in the change's first frame held the sweep of the new game's
    /// ground (docs/app.md §10). It fades in once the sweep has crossed.
    hold: Option<Instant>,
    /// The game the menu was last shown with, while it is shown.
    shown_game: Option<String>,
}

/// How long after the sweep a change of game's reel is held for (the sweep is the theme's `settle`).
const HOLD_PAST_SWEEP: std::time::Duration = std::time::Duration::from_millis(60);

impl Screen for Menu {
    fn can_swipe_game(&self) -> bool {
        true
    }

    fn main(&self) -> &'static str {
        "play"
    }

    fn show(&mut self, shell: &mut Shell) {
        // Another game: its reel, once its ground has swept in (with motion off, at once). A change while the menu
        // is shown holds it from that change, the second of two from the second.
        if self.reel.as_ref().is_some_and(|r| Some(r.game.as_str()) != shell.game()) {
            self.reel = None;
        }
        if self.preparing.as_ref().is_some_and(|p| Some(p.reel.game.as_str()) != shell.game()) {
            self.preparing = None;
        }
        #[cfg(gp_editor)]
        if !shell.gp_section() {
            self.gp_reel = None;
        }
        if self.shown_game.is_some() && self.shown_game.as_deref() != shell.game() {
            let sweep = shell.ui().global::<saito_ui::Theme>().get_settle();
            self.hold = (sweep > 0).then(|| Instant::now() + std::time::Duration::from_millis(sweep as u64) + HOLD_PAST_SWEEP);
        }
        self.shown_game = shell.game().map(str::to_string);
        #[cfg(pon)]
        { self.doja_preview = None; }
        #[cfg(pon)]
        if shell.pon_section() {
            shell.ui().global::<MenuView>().set_playing(false);
            self.doja_preview = super::pon::Preview::open(shell);
            return;
        }
        #[cfg(gp_editor)]
        if shell.gp_section() {
            shell.gp_sync_hd_art();
            if let Some(gp_reel) = &mut self.gp_reel {
                gp_reel.session.set_lang(crate::gp_runtime::GpRuntime::render_lang(shell.i18n.code));
                gp_reel.surface.stale = true;
                shell.ui().global::<MenuView>().set_playing(true);
            } else {
                shell.ui().global::<MenuView>().set_playing(false);
            }
            return;
        }
        match (&mut self.reel, shell.ready()) {
            // The language may have changed under it: its own drawing.
            (Some(reel), Some((_, ready))) => {
                reel.stage.player.set_language(&ready.graphics(shell.i18n.code));
                reel.stage.surface.stale = true;
                shell.ui().global::<MenuView>().set_playing(true);
            }
            _ => shell.ui().global::<MenuView>().set_playing(false),
        }
    }

    fn hide(&mut self, _shell: &mut Shell) {
        #[cfg(pon)]
        { self.doja_preview = None; }
        self.reel = None;
        self.preparing = None;
        #[cfg(gp_editor)]
        {
            self.gp_reel = None;
            self.gp_replays = None;
        }
        // (Shown again, it makes its reel as it arrives, whatever game was chosen meanwhile.)
        self.shown_game = None;
        self.hold = None;
        // (The replays are found again when the menu next shows: a match played since is among them.)
        self.source = None;
    }

    fn activate(&mut self, shell: &mut Shell, id: &str, _index: i32) {
        match id {
            #[cfg(gp_editor)]
            "play" if shell.gp_section() => shell.gp_activate(),
            "play" | "replays" if shell.pon_section() => {
                shell.tell(ScreenId::Pon, id, 0);
                shell.go(ScreenId::Pon);
            }
            "play" => shell.go(ScreenId::Play),
            #[cfg(gp_editor)]
            "replays" if shell.gp_section() => shell.gp_activate_screen(ScreenId::Replays),
            "replays" => shell.go(ScreenId::Replays),
            "settings" => shell.go(ScreenId::Settings),
            "exit" => shell.quit(),
            _ => {}
        }
    }

    fn frame(&mut self, shell: &mut Shell, now: Instant, shown: bool) {
        if !shown || shell.battle.is_some() || shell.loading_battle() {
            return;
        }
        // (A game's newer content that arrived while it was loaded is played from here on: `contents.rs`.)
        if !shell.still {
            shell.content_at_menu();
        }
        #[cfg(pon)]
        if shell.pon_section() {
            if let Some(preview) = &mut self.doja_preview {
                preview.frame(shell, now);
            }
            return;
        }
        #[cfg(gp_editor)]
        if shell.gp_section() {
            self.frame_gp_reel(shell, now);
            return;
        }
        let Some((game, ready)) = shell.ready() else { return };
        if self.hold.is_some_and(|until| now < until) {
            return;
        }
        self.hold = None;
        if !shell.still && let Some(kit) = crate::builds::kit_of(&game, &ready) {
            kit.warm_step();
        }
        // Wait for any preparing reel's cross-game backgrounds to finish extracting before showing it (`S-148`).
        if let Some(mut prep) = self.preparing.take() {
            if prep.reel.stage.player.renderer().graphics().backgrounds_ready(ready.content(), prep.needed_backgrounds.iter().copied()) {
                self.reel = Some(prep.reel);
                self.reels += 1;
                shell.ui().global::<MenuView>().set_playing(true);
                shell.ui().global::<MenuView>().set_reel_seq(self.reels);
            } else {
                self.preparing = Some(prep);
                return;
            }
        }
        // The next battle, when there is none or the last one is over: it fades in once its backgrounds are ready.
        if self.reel.as_ref().is_none_or(|r| r.stage.player.stopped().is_some())
            && let Some(mut prep) = self.next_reel(shell, &game, &ready)
        {
            if shell.still {
                #[cfg(not(target_arch = "wasm32"))]
                prep.reel.stage.player.renderer().graphics().wait_backgrounds(ready.content(), prep.needed_backgrounds.iter().copied());
            }
            if prep.reel.stage.player.renderer().graphics().backgrounds_ready(ready.content(), prep.needed_backgrounds.iter().copied()) {
                self.reel = Some(prep.reel);
                self.reels += 1;
                shell.ui().global::<MenuView>().set_playing(true);
                shell.ui().global::<MenuView>().set_reel_seq(self.reels);
            } else {
                self.reel = None;
                shell.ui().global::<MenuView>().set_playing(false);
                self.preparing = Some(prep);
                return;
            }
        }
        let Some(reel) = &mut self.reel else { return };
        if shell.still {
            // The screenshot pass: the reel played to one tick and held there, so two shots of the menu differ
            // only where the menu does.
            while reel.ticks < STILL_AT && {
                let input = demo_input(reel.stage.player.battle(), reel.ticks);
                if let Some(choice) = input.choice {
                    reel.stage.player.choose(choice);
                }
                reel.stage.player.tick(input.held)
            } {
                reel.ticks += 1;
            }
            reel.stage.surface.stale |= reel.ticks <= STILL_AT;
            reel.ticks = STILL_AT + 1;
        } else {
            let input = if reel.pressed { demo_input(reel.stage.player.battle(), reel.ticks) } else { Default::default() };
            if let Some(choice) = input.choice {
                reel.stage.player.choose(choice);
            }
            reel.ticks += reel.stage.advance(now, input.held, &mut Vec::new());
        }
        reel.stage.samples.clear();
        // (START in a reel's fight opens nothing.)
        reel.stage.player.take_pause_requests();
        shell.show(&mut reel.stage);
        // (`SAITO_PLAY_STATS`: the menu's frames a second, with everything on it moving.)
        reel.stage.report(now);
    }
}

impl Menu {
    #[cfg(gp_editor)]
    fn frame_gp_reel(&mut self, shell: &mut Shell, now: Instant) {
        const DEMO_BGS: &[u8] = &[17, 0, 5, 11, 22, 31];
        shell.gp_ensure_runtime();
        if self.hold.is_some_and(|until| now < until) {
            return;
        }
        self.hold = None;
        let lang = crate::gp_runtime::GpRuntime::render_lang(shell.i18n.code);
        let still = shell.still;

        let need_new = match &self.gp_reel {
            None => true,
            Some(r) => r.session.outro_done() && r.end_hold >= 60,
        };
        if need_new {
            if !still && self.gp_replays.is_none() {
                let saved: Vec<crate::gp_replay::GpReplayFile> =
                    crate::gp_replay::list_replays_in(&crate::paths::replays())
                        .into_iter()
                        .filter_map(|e| e.data.ok())
                        .take(8)
                        .collect();
                self.gp_replays = Some(saved);
            }
            let round = self.gp_round;
            let saved_pick = self
                .gp_replays
                .as_ref()
                .filter(|list| !list.is_empty())
                .map(|list| list[round % list.len()].clone());

            let created = shell.gp_runtime_mut().and_then(|rt| {
                if let Some(rep) = saved_pick {
                    let inputs = rep.replay_inputs();
                    if let Ok(sess) = saito_gp_render::GpSession::replay(
                        rt.catalog.clone(),
                        rep.decks,
                        rep.seed,
                        rep.stage,
                        rep.bg_id,
                        rep.pvp,
                        lang,
                        inputs,
                    ) {
                        return Some(sess.with_rom_vfx(rt.assets.rom_vfx.clone()));
                    }
                }
                let seed = if still {
                    0xe2ea
                } else {
                    (clock_seed() as u16) ^ (round as u16).wrapping_mul(0x9e37)
                };
                let bg = DEMO_BGS[round % DEMO_BGS.len()];
                let stage = if still { 0 } else { (round % 7) as u8 };
                let decks = crate::gp_runtime::demo_match_decks(&rt.catalog, round);
                saito_gp_render::GpSession::new(rt.catalog.clone(), decks, seed, stage, bg, false, lang)
                    .ok()
                    .map(|sess| sess.with_rom_vfx(rt.assets.rom_vfx.clone()))
            });
            if let Some(mut session) = created {
                if still {
                    for _ in 0..320 {
                        session.tick();
                    }
                    session.take_cues();
                }
                self.gp_round = self.gp_round.wrapping_add(1);
                let hd_rev = shell.gp_runtime_mut().map_or(0, crate::gp_runtime::GpRuntime::poll_hd_art);
                self.gp_reel = Some(GpDemoReel {
                    session,
                    frame: saito_gp_render::Frame::new(),
                    card_overlay: None,
                    last_hd: shell.settings.hd_chip_art,
                    last_hd_rev: hd_rev,
                    surface: crate::stage::Surface::new(),
                    last: Some(now),
                    accum: 0.0,
                    end_hold: 0,
                });
                self.reels += 1;
                shell.ui().global::<MenuView>().set_playing(true);
                shell.ui().global::<MenuView>().set_reel_seq(self.reels);
            } else {
                shell.ui().global::<MenuView>().set_playing(false);
                return;
            }
        }

        let Some(reel) = &mut self.gp_reel else { return };
        reel.session.set_lang(lang);
        let mut stepped = false;
        if !still {
            let dt = reel
                .last
                .map_or(0.0, |prev| now.saturating_duration_since(prev).as_secs_f64().min(0.1));
            reel.last = Some(now);
            reel.accum += dt * 60.0;
            let ticks = (reel.accum.floor() as u32).min(4);
            reel.accum -= f64::from(ticks);
            for _ in 0..ticks {
                if reel.session.outro_done() {
                    reel.end_hold = reel.end_hold.saturating_add(1);
                } else {
                    // Demo reel triggers occasional R/L Slot-In presses on generated battles (replays play their own recorded script).
                    if !reel.session.is_replay() && reel.session.finished().is_none() {
                        let b = reel.session.battle();
                        if b.can_press(saito_gp_battle::Socket::R) {
                            let _ = reel.session.press(saito_gp_battle::Side::Left, saito_gp_battle::Socket::R);
                        } else if b.can_press(saito_gp_battle::Socket::L) {
                            let _ = reel.session.press(saito_gp_battle::Side::Left, saito_gp_battle::Socket::L);
                        }
                    }
                    reel.session.tick();
                    reel.session.take_cues();
                }
                stepped = true;
            }
        }

        let hd = shell.settings.hd_chip_art;
        let hd_rev = shell.gp_runtime_mut().map_or(reel.last_hd_rev, |rt| {
            if !hd && reel.last_hd {
                rt.clear_hd_cache();
            }
            rt.poll_hd_art()
        });
        if reel.last_hd != hd || reel.last_hd_rev != hd_rev {
            reel.last_hd = hd;
            reel.last_hd_rev = hd_rev;
            reel.surface.stale = true;
        }
        if (stepped || reel.surface.stale)
            && let Some(rt) = shell.gp_runtime_mut()
        {
            let scene = reel.session.scene(&mut rt.assets);
            saito_gp_render::render_scene(&mut rt.assets, &mut rt.font, &scene, &mut reel.frame);
            reel.card_overlay = saito_gp_render::card_overlay(&scene);
            reel.surface.stale = true;
        }
        let hd_card = hd
            .then_some(reel.card_overlay)
            .flatten()
            .and_then(|ov| shell.gp_runtime_mut()?.hd_card_pixels(ov.chip_id).map(|img| (ov, img)));
        let frame = &reel.frame;
        shell.show_surface(&mut reel.surface, false, |_, out, w, h| {
            crate::gp_runtime::blit_gp_frame(frame, hd_card.as_ref().map(|(ov, img)| (*ov, img.as_ref())), out, w, h);
        });
    }

    /// The reel's next battle: the next of the game's latest replays that plays on this content, else a set
    /// made for it. None while the replays are still being found.
    fn next_reel(&mut self, shell: &mut Shell, game: &str, ready: &Rc<Ready>) -> Option<PreparingReel> {
        use crate::replays::Next;
        if self.source.as_ref().is_none_or(|(of, _)| of != game) {
            // (The screenshot pass plays no replay: its pictures don't depend on what the player has recorded.)
            let source = if shell.still { crate::replays::Reel::empty() } else { crate::replays::Reel::of(game, crate::replays::folder()) };
            self.source = Some((game.to_string(), source));
        }
        let (_, source) = self.source.as_mut().expect("made above");
        let content = ready.content();
        loop {
            let replay = match source.next() {
                Next::Wait => return None,
                Next::Nothing => break,
                Next::Replay(replay) => replay,
            };
            // (One that isn't played here is passed over, and not given again.)
            let Ok(driver) = ReplayPlayer::new(content, &replay, Some(replay.info.side)) else {
                source.skip();
                continue;
            };
            // (The console shown has its side at the left.)
            let mut p = player(shell, ready, Box::new(driver));
            let pres = crate::screens::play::stage::replay_presentation(&shell.games, ready, &replay);
            let needed = reel_needed_backgrounds(&p, pres.as_ref());
            p.renderer().graphics().want_backgrounds(content, needed.iter().copied());
            if let Some(pres) = pres {
                p.renderer().set_background_override(pres.first_background);
                p.set_round_presentation(Some(pres.resolver));
            }
            return Some(PreparingReel {
                reel: Reel { stage: Stage::new(p), game: game.to_string(), ticks: 0, pressed: false },
                needed_backgrounds: needed,
            });
        }
        // No replay: a new build of each of the game's first two versions, on a picked match's arenas.
        let seed = if shell.still { 7 } else { clock_seed() };
        let m = starter_match(content, game, seed).map_err(|why| crate::errors::log("making the reel's match", &why)).ok()?;
        let set = saito_match::Set::of(content, &m, seed);
        let opponent = Opponent { in_fight: InFight::AttacksAtRandom, on_custom_screen: OnCustomScreen::PicksFirst };
        let driver = LivePlayer::against(set, opponent, seed as u64);
        let mut p = player(shell, ready, Box::new(driver));
        let needed = reel_needed_backgrounds(&p, None);
        p.renderer().graphics().want_backgrounds(content, needed.iter().copied());
        Some(PreparingReel {
            reel: Reel { stage: Stage::new(p), game: game.to_string(), ticks: 0, pressed: true },
            needed_backgrounds: needed,
        })
    }
}

/// Every background ID a demo reel may render across its rounds (both the match's native `SMTC`
/// backgrounds and any recorded `SINF` presentation overrides), deduplicated (`S-148`).
fn reel_needed_backgrounds(
    player: &Player,
    pres: Option<&crate::battle::BattlePresentation>,
) -> Vec<saito_battle::content::BackgroundId> {
    let mut ids = saito_render::graphics::set_backgrounds(&player.battle().setup);
    if let Some(pres) = pres {
        if let Some(bg) = pres.first_background {
            ids.push(bg);
        }
        ids.extend(pres.extra_backgrounds.iter().copied());
    }
    ids.sort_unstable_by_key(|id| id.0);
    ids.dedup();
    ids
}

/// A match between new builds of `game`'s first two versions (of its one version twice, where it has one), its
/// arenas picked from `seed`.
pub fn starter_match(content: &std::sync::Arc<saito_battle::Content>, game: &str, seed: u32) -> Result<saito_match::Match, String> {
    let builds = saito_match::build::Builds::of(content, game)?;
    let mut m = saito_match::pick::live(content, game, seed, None)?;
    for (i, side) in m.sides.iter_mut().enumerate() {
        let group = if builds.groups.is_empty() { "" } else { builds.groups[i % builds.groups.len()].id.as_str() };
        *side = builds.new_build(content, group)?;
    }
    Ok(m)
}

/// A silent player of `driver`, drawn as the settings say.
fn player(shell: &Shell, ready: &Ready, driver: Box<dyn Driver>) -> Player {
    let enhancements = shell.effective_enhancements();
    let graphics = ready.graphics(shell.i18n.code);
    let font = ready.loaded.font_in(shell.i18n.code).filter(|_| enhancements.wants_font());
    Player::with(graphics.renderer(enhancements, font.clone()), font.map(TextRenderer::new), None, driver)
}

/// A seed from the clock.
pub fn clock_seed() -> u32 {
    web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map(|d| d.subsec_nanos() ^ d.as_secs() as u32).unwrap_or(1)
}

/// What the reel does for its left side: the custom screen as the library's own opponent chooses on it; in the
/// fight, the buster, a chip now and then, a step up or down (through every row in turn).
fn demo_input(b: &saito_battle::Battle, tick: u32) -> saito_battle::PlayerTick {
    use saito_battle::battle::mode;
    use saito_battle::input::keys;
    // The reel's periodic B press would keep backing out of Distance.
    if let Some(keys) = b.tactics_auto_dismiss_keys(0) {
        return saito_battle::PlayerTick::buttons(keys);
    }
    if b.round.mode == mode::CUSTOM {
        return saito_frontend::driver::bot_tick(b, 0, tick);
    }
    let mut k = 0;
    if tick % 9 < 2 {
        k |= keys::B;
    }
    if tick % 83 == 40 {
        k |= keys::A;
    }
    // (Up, up, down, down: each row a while; a direction is held a few ticks, as it acts on a hold's second.)
    if (45..48).contains(&(tick % 90)) {
        k |= if (tick / 90) % 4 < 2 { keys::UP } else { keys::DOWN };
    }
    saito_battle::PlayerTick::buttons(k)
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_frontend::game::Enhancements;
    use saito_render::graphics::{OtherBackgrounds, OtherGame};
    use std::collections::BTreeMap;
    use std::sync::{Arc, Barrier};

    #[test]
    fn exe45_demo_confirms_the_opening_tactics() {
        let content = saito_match::testing::exe45_content();
        let m = starter_match(&content, "exe45", 7).unwrap();
        let set = saito_match::Set::of(&content, &m, 7);
        let opponent = Opponent { in_fight: InFight::AttacksAtRandom, on_custom_screen: OnCustomScreen::PicksFirst };
        let mut live = LivePlayer::against(set, opponent, 7);
        let mut b = live.start();
        for tick in 0..STILL_AT {
            let step = live.next(&b, demo_input(&b, tick)).unwrap();
            b.tick(&step.input, step.events);
            live.follow(&b);
            if b.round.battle_time > 0 {
                return;
            }
        }
        panic!("EXE4.5 demo never reached combat");
    }

    /// Demo reel preparation collects both native match backgrounds and recorded presentation
    /// overrides and gates readiness until cross-game backgrounds finish extracting (`S-148`).
    #[test]
    fn demo_reel_waits_for_cross_game_presentation_backgrounds() {
        let content = saito_match::testing::exe6_content();
        let m = starter_match(&content, "exe6", 7).expect("starter match");
        let set = saito_match::Set::of(&content, &m, 7);
        let driver = LivePlayer::against(set, Opponent::default(), 7);

        let barrier = Arc::new(Barrier::new(2));
        let b2 = barrier.clone();
        let mut others = OtherBackgrounds::default();
        others.insert(
            "exe5",
            OtherGame::new(Box::new(move || {
                b2.wait();
                Ok(BTreeMap::new())
            })),
        );
        let base = saito_frontend::testing::graphics(&content, 0x7FFF);
        let graphics = saito_frontend::game::Graphics { others: Arc::new(others), ..base };
        let renderer = graphics.renderer(Enhancements::NONE, None);
        let mut p = Player::with(renderer, None, None, Box::new(driver));

        let nebula = content.background_handle("exe5", "nebula-area").expect("exe5:nebula-area in exe6 pool");
        let pres = crate::battle::BattlePresentation {
            extra_backgrounds: vec![nebula],
            first_background: Some(nebula),
            resolver: Box::new(move |_| saito_frontend::player::RoundLook { background: Some(nebula), sound: None }),
        };
        let needed = reel_needed_backgrounds(&p, Some(&pres));
        assert!(needed.contains(&nebula), "presentation background must be included in needed list");
        assert!(needed.contains(&p.battle().setup.settings.background), "native background included");

        p.renderer().graphics().want_backgrounds(&content, needed.iter().copied());
        assert!(
            !p.renderer().graphics().backgrounds_ready(&content, needed.iter().copied()),
            "cross-game presentation background is not ready while extraction is in flight"
        );

        // Release the extraction worker and wait for completion.
        barrier.wait();
        p.renderer().graphics().wait_backgrounds(&content, needed.iter().copied());
        assert!(
            p.renderer().graphics().backgrounds_ready(&content, needed.iter().copied()),
            "demo reel becomes ready once cross-game background extraction finishes"
        );
    }
}
