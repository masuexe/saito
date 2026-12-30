use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use saito_assets::Bundle;
use saito_battle::battle::{Battle, mode};
use saito_battle::content::{BannerRole, Content};
use saito_battle::input::{PlayerTick, ScreenChoice};
use saito_battle::object::flags;
use saito_battle::perspective::TelopName;
use saito_battle::{BattleResult, RoundEnd};
use saito_frontend::driver::{Driver, LivePlayer, Step};
use saito_frontend::netplay::{Channel, NetOptions, NetPlayer};
use saito_frontend::replay::{End, Info, MatchKind, Recorder, Replay, play_out};
use saito_frontend::session::Session;
use saito_frontend::viewer::Viewer;
use saito_match::{After, Match, Set};
use saito_render::Renderer;
use saito_render::strings::DisplayText;

#[derive(Clone, Default)]
struct MemSink(Arc<Mutex<Vec<u8>>>);

impl MemSink {
    fn bytes(&self) -> Vec<u8> {
        self.0.lock().unwrap().clone()
    }
}

impl Write for MemSink {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn all_games() -> [(&'static str, Arc<Content>); 8] {
    [
        ("exe1", saito_match::testing::exe1_content()),
        ("exe2", saito_match::testing::exe2_content()),
        ("exe3", saito_match::testing::exe3_content()),
        ("exe4", saito_match::testing::exe4_content()),
        ("exe45", saito_match::testing::exe45_content()),
        ("exe5", saito_match::testing::exe5_content()),
        ("exe6", saito_match::testing::exe6_content()),
        ("oss", saito_match::testing::oss_content()),
    ]
}

fn sample_match(content: &Arc<Content>, first_to: u8) -> Match {
    let mut m = saito_match::pick::live(content, content.game(), 0x5A17_0001, None).expect("valid live match");
    let rounds = saito_match::rounds_for(first_to);
    let r0 = m.rounds[0].clone();
    m.rounds.resize(rounds, r0);
    assert_eq!(saito_match::check_match(content, &m), Vec::<String>::new());
    m
}

/// Scripted driver: confirms custom screen until `in_custom` / fighting is reached, then
/// injects a one-shot `PlayerTick::escape_forfeit()` on `escaped_side`.
struct EscapeScript {
    set: Set,
    escaped_side: usize,
    in_custom: bool,
    injected: bool,
    wait_ticks: u32,
}

impl Driver for EscapeScript {
    fn start(&mut self) -> Battle {
        self.set.start()
    }

    fn next(&mut self, b: &Battle, _: PlayerTick) -> Option<Step> {
        let mut input = [PlayerTick::default(); 2];
        if !self.injected {
            let ready = if self.in_custom {
                b.round.mode == mode::CUSTOM && b.custom.sides.iter().all(|s| s.in_custom)
            } else {
                b.round.mode == mode::FIGHTING && self.wait_ticks >= 10
            };
            if ready {
                input[self.escaped_side] = PlayerTick::escape_forfeit();
                self.injected = true;
            } else if b.round.mode == mode::CUSTOM {
                for s in 0..2 {
                    if b.custom.sides[s].in_custom && b.custom.sides[s].sent.is_none() {
                        input[s] = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };
                    }
                }
            } else if b.round.mode == mode::FIGHTING {
                self.wait_ticks += 1;
            }
        }
        Some(Step { input, events: saito_battle::TickEvents { link_closed: true }, frame: None })
    }

    fn round_ended(&mut self, b: &Battle) -> Option<After> {
        self.set.after(b, 0)
    }

    fn position(&self) -> String {
        "escape-script".into()
    }

    fn record(&mut self) -> bool {
        true
    }
}

#[test]
fn all_eight_games_play_escape_forfeit_with_draw_banner_and_end_bo3_set() {
    for (name, content) in all_games() {
        // Test Bo3 (first to 2): disconnect escape on round 1 must end the entire set!
        let m = sample_match(&content, 2);
        let set = Set::of(&content, &m, m.seed.unwrap());
        let sink = MemSink::default();
        let info = Info { names: ["Host".into(), "Joiner".into()], ..Info::of(MatchKind::Online, 0) };
        let rec = Recorder::new(Box::new(sink.clone()), &content, &m, &info).unwrap();

        let driver = EscapeScript { set, escaped_side: 1, in_custom: false, injected: false, wait_ticks: 0 };
        let mut session = Session::new(Box::new(driver));
        session.record(rec).unwrap();

        let draw_banner = content.defs.roles().banner(BannerRole::Draw);
        let mut saw_escape_telop_p1_view = false;
        let mut saw_escape_telop_p2_view = false;
        let mut saw_escaped_navi_hidden = false;
        let mut reappeared_after_vanish = false;
        let mut saw_draw_banner = false;
        let uses_smoke = matches!(name, "exe4" | "exe45" | "exe5" | "exe6");
        let mut smoke_frames = 0;

        for _ in 0..1200 {
            if !session.step(PlayerTick::default()) {
                break;
            }
            if session.battle.telops_for(0).into_iter().flatten().any(|(telop, _)| telop.name == TelopName::Escape && telop.remote) {
                saw_escape_telop_p1_view = true;
            }
            if session.battle.telops_for(1).into_iter().flatten().any(|(telop, _)| telop.name == TelopName::Escape && !telop.remote) {
                saw_escape_telop_p2_view = true;
            }
            if session.battle.escaped_side() == Some(1)
                && let Some(navi) = session.battle.player(1)
            {
                let b = &session.battle;
                if let Some(ef) = b.escape_forfeit
                    && ef.phase == 2
                    && let Some(fx) = ef.visual.filter(|&r| b.objects.is_allocated(r))
                {
                    if let Some(look) = saito_battle::kinds::effect::look(b, fx) {
                        use saito_content_api::AssetKind;
                        let puff = content.effect(look);
                        assert_eq!(Some(puff.sprite.0), content.assets.handle(AssetKind::Sprite, "small-puff"), "{name}");
                        assert_eq!(puff.anim, 1);
                        let mut pos = b.objects.get(navi).pos;
                        pos.z += 16 << 16;
                        assert_eq!(b.objects.get(fx).pos, pos);
                        if b.visible_to(fx, 0) {
                            assert!(b.visible_to(fx, 1));
                            assert!(!b.visible_to(navi, 0) && !b.visible_to(navi, 1));
                            if smoke_frames == 0 {
                                let sound = content.assets.handle(AssetKind::Sound, "trap-vanish").unwrap();
                                assert!(b.sound_cues_for(0).iter().any(|cue| matches!(cue, saito_battle::SoundCue::Effect(id) if id.0 == sound)));
                            }
                            smoke_frames += 1;
                        }
                    } else {
                        assert!(!uses_smoke, "{name}: unexpected warp");
                    }
                }
                let visible = session.battle.objects.get(navi).flags & flags::VISIBLE != 0;
                if !visible {
                    saw_escaped_navi_hidden = true;
                } else if saw_escaped_navi_hidden {
                    reappeared_after_vanish = true;
                }
            }
            if session.battle.banner_for(0) == Some(draw_banner) {
                saw_draw_banner = true;
            }
        }

        assert_eq!(smoke_frames, if uses_smoke { 16 } else { 0 }, "{name}: smoke duration");
        assert!(saw_escape_telop_p1_view, "{name}: P1 should see remote Escape telop");
        assert!(saw_escape_telop_p2_view, "{name}: P2 should see own Escape telop");
        assert!(saw_escaped_navi_hidden, "{name}: escaping navi should vanish");
        assert!(!reappeared_after_vanish, "{name}: vanished navi must not reappear during fade-out");
        assert!(saw_draw_banner, "{name}: original Draw banner should appear");
        assert_eq!(session.result, Some(BattleResult::Won), "{name}: remaining side wins the set");
        assert_eq!(session.battle.escaped_side(), Some(1), "{name}: battle tracks escaped side");
        assert!(session.finished, "{name}: set should finish");

        // Replay must reproduce byte-for-byte with zero divergence and report escaped_side.
        let replay = Replay::read(&sink.bytes()).unwrap();
        assert_eq!(replay.end, End::Set, "{name}: replay must have set_ended marker");
        let out = play_out(&content, &replay).unwrap();
        assert_eq!(out.diverged, None, "{name}: replay diverged: {:?}", out.diverged);
        assert_eq!(out.stopped, None, "{name}: replay stopped: {:?}", out.stopped);
        assert_eq!(out.result, Some(BattleResult::Won), "{name}");
        assert_eq!(out.rounds, vec![Some(0)], "{name}: Bo3 should end on round 1 without round 2");
        assert_eq!(out.escaped_side, Some(1), "{name}: Outcome records escaped side");
    }
}

#[test]
fn escape_forfeit_during_custom_screen_closes_custom_and_finishes_cleanly() {
    for (name, content) in all_games() {
        if content.rules().flow.real_operation() {
            // EXE4.5 Real Operation has no Custom Screen pause.
            continue;
        }
        let m = sample_match(&content, 2);
        let set = Set::of(&content, &m, m.seed.unwrap());
        let sink = MemSink::default();
        let info = Info::of(MatchKind::Online, 0);
        let rec = Recorder::new(Box::new(sink.clone()), &content, &m, &info).unwrap();

        let driver = EscapeScript { set, escaped_side: 0, in_custom: true, injected: false, wait_ticks: 0 };
        let mut session = Session::new(Box::new(driver));
        session.record(rec).unwrap();

        let mut saw_escape_telop = false;
        for _ in 0..1200 {
            if !session.step(PlayerTick::default()) {
                break;
            }
            if session.battle.telops_for(0).into_iter().flatten().any(|(t, _)| t.name == TelopName::Escape) {
                saw_escape_telop = true;
                assert_ne!(session.battle.round.mode, mode::CUSTOM, "{name}: custom screen must close before escape sequence");
            }
        }
        assert!(saw_escape_telop, "{name}: escape telop must play after closing custom screen");
        assert_eq!(session.result, Some(BattleResult::Lost), "{name}: side 0 escaped -> side 0 loses");
        assert_eq!(session.battle.escaped_side(), Some(0), "{name}");

        let replay = Replay::read(&sink.bytes()).unwrap();
        let out = play_out(&content, &replay).unwrap();
        assert_eq!(out.diverged, None, "{name}: {:?}", out.diverged);
        assert_eq!(out.result, Some(BattleResult::Lost), "{name}");
        assert_eq!(out.escaped_side, Some(0), "{name}");
    }
}

/// Fault-injecting channel for testing `ConnectionLost` escape-forfeit in `NetPlayer`.
struct FailingChannel {
    fail: bool,
}

impl Channel for FailingChannel {
    fn send(&mut self, _: &[u8]) -> Result<(), String> {
        if self.fail { Err("link dropped".into()) } else { Ok(()) }
    }

    fn recv(&mut self) -> Result<Option<&[u8]>, String> {
        if self.fail { Err("link dropped".into()) } else { Ok(None) }
    }
}

#[test]
fn netplayer_connection_loss_plays_escape_tail_and_records_complete_replay() {
    let content = saito_match::testing::exe6_content();
    let m = sample_match(&content, 2);
    let set = Set::of(&content, &m, m.seed.unwrap());
    let sink = MemSink::default();
    let info = Info::of(MatchKind::Online, 0);
    let rec = Recorder::new(Box::new(sink.clone()), &content, &m, &info).unwrap();

    let driver = NetPlayer::new(FailingChannel { fail: true }, 0, set, NetOptions::default());
    let mut session = Session::new(Box::new(driver));
    session.record(rec).unwrap();

    for _ in 0..400 {
        assert!(session.step(PlayerTick::default()), "unexpected stop: {:?}", session.stopped);
        if session.driver.result().is_some() {
            break;
        }
    }
    assert_eq!(session.driver.result(), Some(BattleResult::Won));
    assert_eq!(session.battle.escaped_side(), Some(1));

    let replay = Replay::read(&sink.bytes()).unwrap();
    assert_eq!(replay.end, End::Set);
    let out = play_out(&content, &replay).unwrap();
    assert_eq!(out.diverged, None, "{:?}", out.diverged);
    assert_eq!(out.result, Some(BattleResult::Won));
    assert_eq!(out.escaped_side, Some(1));
}

#[test]
fn spectator_viewer_synthesizes_host_escape_tail_on_host_disconnect() {
    let content = saito_match::testing::exe6_content();
    let m = sample_match(&content, 2);
    let set = Set::of(&content, &m, m.seed.unwrap());

    // Produce a short in-progress replay stream (cut mid-battle).
    let sink = MemSink::default();
    let info = Info::of(MatchKind::Online, 0);
    let rec = Recorder::new(Box::new(sink.clone()), &content, &m, &info).unwrap();
    let mut live = Session::new(Box::new(LivePlayer::new(set)));
    live.record(rec).unwrap();
    for _ in 0..90 {
        assert!(live.step(PlayerTick::default()));
    }
    drop(live);

    let partial = Replay::read(&sink.bytes()).unwrap();
    assert_eq!(partial.end, End::Open);
    let header_bytes_len = sink.bytes().len();

    // Open spectator viewer with the first 40 ticks, advance 20 ticks, push remaining 50 ticks,
    // then simulate host disconnect (side 0 escapes).
    let mut header_only = partial.clone();
    header_only.ticks.clear();
    let mut viewer = Viewer::with(
        &content,
        &header_only,
        None,
        Renderer::new(Arc::new(Bundle::default())),
        None,
        None,
    )
    .unwrap();
    viewer.set_live_mode(true);
    viewer.push_ticks(&partial.ticks[..40]);
    for _ in 0..20 {
        viewer.advance(Duration::from_millis(20));
    }
    viewer.push_ticks(&partial.ticks[40..]);

    let tail = viewer.append_escape_forfeit(0, partial.ticks.len() as u64);
    assert!(!tail.is_empty(), "should synthesize host escape tail ticks");
    assert!(tail.last().unwrap().set_ended, "tail must end with set_ended");

    // Silent catch-up must stop before the synthesized escape tail so spectators
    // watch the escape sequence audibly at 1.0x instead of skipping over it.
    let escape_start = partial.ticks.len() as u32;
    while viewer.catch_up_step(30, 0) {}
    assert_eq!(viewer.position(), escape_start, "catch-up must stop right before the escape sequence");
    assert_eq!(viewer.battle().escaped_side(), None, "escape sequence must not have been silently skipped");

    // Step viewer to the end of the synthesized escape sequence at 1.0x.
    for _ in 0..600 {
        viewer.advance(Duration::from_millis(20));
        if viewer.result().is_some() {
            break;
        }
    }
    assert_eq!(viewer.diverged(), None, "{:?}", viewer.diverged());
    assert_eq!(viewer.battle().escaped_side(), Some(0));
    // From side 0 (host) view, side 0 escaped -> Lost; from side 1 view -> Won.
    assert_eq!(viewer.result(), Some(BattleResult::Lost));
    assert_eq!(viewer.battle().round_end_for(1), Some(RoundEnd::Over(BattleResult::Won)));

    // Verify `encode_ticks_from` produces a valid saved replay when appended to the partial stream.
    let last = partial.ticks.last().unwrap();
    let encoded_tail = saito_replay::encode_ticks_from(last.inputs, last.delays, &tail);
    let mut combined = sink.bytes();
    assert_eq!(combined.len(), header_bytes_len);
    combined.extend_from_slice(&encoded_tail);
    let full = Replay::read(&combined).unwrap();
    assert_eq!(full.end, End::Set);
    let out = play_out(&content, &full).unwrap();
    assert_eq!(out.diverged, None, "{:?}", out.diverged);
    assert_eq!(out.result, Some(BattleResult::Lost));
    assert_eq!(out.escaped_side, Some(0));
}

#[test]
fn netplayer_self_escape_ends_set_as_loss_and_records_complete_replay() {
    let content = saito_match::testing::exe6_content();
    let m = sample_match(&content, 2);
    let set = Set::of(&content, &m, m.seed.unwrap());
    let sink = MemSink::default();
    let info = Info::of(MatchKind::Online, 0);
    let rec = Recorder::new(Box::new(sink.clone()), &content, &m, &info).unwrap();

    let driver = NetPlayer::new(FailingChannel { fail: false }, 0, set, NetOptions::default());
    let mut session = Session::new(Box::new(driver));
    session.record(rec).unwrap();

    assert!(session.driver.trigger_self_escape());
    for _ in 0..400 {
        assert!(session.step(PlayerTick::default()), "unexpected stop: {:?}", session.stopped);
        if session.driver.result().is_some() {
            break;
        }
    }
    assert_eq!(session.driver.result(), Some(BattleResult::Lost));
    assert_eq!(session.battle.escaped_side(), Some(0));

    let replay = Replay::read(&sink.bytes()).unwrap();
    assert_eq!(replay.end, End::Set);
    let out = play_out(&content, &replay).unwrap();
    assert_eq!(out.diverged, None, "{:?}", out.diverged);
    assert_eq!(out.result, Some(BattleResult::Lost));
    assert_eq!(out.escaped_side, Some(0));
}

#[test]
fn escape_during_round_one_fadeout_chains_to_round_two_without_panic() {
    let content = saito_match::testing::exe6_content();
    let mut m = sample_match(&content, 2);
    let base_hp = saito_battle::content::PlayerFact::BaseHp.name();
    m.sides[1]
        .set_fact(&content, base_hp, &[saito_battle::rules::Fact::Value(saito_content_api::Value::Int(1))])
        .unwrap();
    let set = Set::of(&content, &m, m.seed.unwrap());

    // Play round 1 until it enters fight::WIN / mode::FADE_OUT, then stop.
    let sink = MemSink::default();
    let info = Info::of(MatchKind::Online, 0);
    let rec = Recorder::new(Box::new(sink.clone()), &content, &m, &info).unwrap();
    let mut live = Session::new(Box::new(LivePlayer::new(set)));
    live.record(rec).unwrap();
    let mut tick = 0u32;
    let mut reached_win = false;
    while tick < 2000 {
        let input = if live.battle.round.mode == mode::CUSTOM {
            if live.battle.custom.sides[0].in_custom && live.battle.custom.sides[0].sent.is_none() {
                PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() }
            } else {
                PlayerTick::default()
            }
        } else if tick % 8 < 2 {
            PlayerTick::buttons(saito_battle::input::keys::B)
        } else {
            PlayerTick::default()
        };
        assert!(live.step(input));
        tick += 1;
        if live.battle.round.mode == mode::FADE_OUT || live.battle.fight.state == saito_battle::battle::fight::WIN {
            reached_win = true;
            break;
        }
    }
    assert!(reached_win, "should reach round 1 win/fadeout");
    drop(live);

    let partial = Replay::read(&sink.bytes()).unwrap();
    let mut header_only = partial.clone();
    header_only.ticks.clear();
    let mut viewer = Viewer::with(
        &content,
        &header_only,
        None,
        Renderer::new(Arc::new(Bundle::default())),
        None,
        None,
    )
    .unwrap();
    viewer.set_live_mode(true);
    viewer.push_ticks(&partial.ticks);

    // Synthesizing host escape during round 1 win/fadeout must finish round 1,
    // chain cleanly into round 2, and trigger escape on round 2 without panicking
    // or marking round 1 as set_ended.
    let tail = viewer.append_escape_forfeit(0, partial.ticks.len() as u64);
    assert!(!tail.is_empty());
    assert!(tail.iter().filter(|t| t.round_ended).count() >= 2, "must finish round 1 and round 2");
    assert!(tail.last().unwrap().set_ended);

    let last = partial.ticks.last().unwrap();
    let encoded_tail = saito_replay::encode_ticks_from(last.inputs, last.delays, &tail);
    let mut combined = sink.bytes();
    combined.extend_from_slice(&encoded_tail);
    let full = Replay::read(&combined).unwrap();
    let out = play_out(&content, &full).unwrap();
    assert_eq!(out.diverged, None, "{:?}", out.diverged);
    assert_eq!(out.rounds, vec![Some(0), Some(1)]);
    assert_eq!(out.result, Some(BattleResult::Lost));
    assert_eq!(out.escaped_side, Some(0));
}

#[test]
fn escape_telop_name_resolves_across_all_games() {
    for (name, content) in all_games() {
        let dt = DisplayText::new(None);
        let label = dt.escape_name(&content);
        assert!(!label.is_empty(), "{name}: escape label must not be empty");
    }
}
