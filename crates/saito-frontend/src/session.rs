//! A running battle: its driver, the engine state, and why it stopped.

use crate::driver::{Driver, Ran, Stop, StopReason, result_text};
use crate::replay::Recorder;
use saito_battle::cues::CueAction;
use saito_battle::{Battle, BattleResult};
use saito_match::After;

pub struct Session {
    pub driver: Box<dyn Driver>,
    pub battle: Battle,
    /// Why the battle stopped (engine panic, end of the trace), in words
    /// for a log: what a player is told is `stop_reason`.
    pub stopped: Option<String>,
    /// Why the battle stopped, as a host can say it to its player; some
    /// whenever `stopped` is.
    pub stop_reason: Option<StopReason>,
    /// The driver ran out of input (a trace's round is over) or the set
    /// was played to its end, as opposed to the engine stopping.
    pub finished: bool,
    /// The set's result for the local player, once it is over (a set
    /// played to its end).
    pub result: Option<BattleResult>,
    /// The first difference from the trace, once seen.
    pub diverged: Option<String>,
    /// Trace frame of the latest tick, if the driver has frame numbers.
    pub frame: Option<u32>,
    pub ticks: u64,
    /// The last step showed a new frame (a netplay frame can wait).
    pub fresh: bool,
    /// The last step started a new round (the presentation starts over).
    pub new_round: bool,
    /// The last step's sound as cue actions, from a driver that runs the
    /// battle itself (netplay), and of a step that ended a round (the
    /// ended round's last cues: `battle` is the next round's by then);
    /// none: the battle's own cues, as the console shown hears them
    /// ([`heard`]).
    pub sound: Option<Vec<CueAction>>,
    /// The round the last step ended, as its last tick left it (`battle`
    /// is the next round's by then): for whoever wants more of that tick
    /// than `sound` (the other console's cues).
    pub ended: Option<Box<Battle>>,
    /// The players who asked for the pause since the host last took the
    /// requests, by side (`Battle::pause_requests`, of a round whose host
    /// answers the pause; `Player::take_pause_requests`).
    pub pause_requests: [bool; 2],
    /// The replay being written of what is played, if one is.
    pub recorder: Option<Recorder>,
    /// An optional secondary replay stream (e.g., live spectator broadcast).
    pub spectate_recorder: Option<Recorder>,
    /// Round >= 2 checkpoints waiting to be published by the live spectator host.
    pub spectate_round_starts: Vec<crate::replay::RecordedRoundStart>,
    /// Settled per-round ABD Mega/Giga/Dark/PA chip usage summaries waiting to be drained.
    pub abd_rounds: Vec<crate::driver::RoundAbdUsage>,
}

impl Session {
    pub fn new(mut driver: Box<dyn Driver>) -> Session {
        let battle = driver.start();
        Session {
            driver,
            battle,
            stopped: None,
            stop_reason: None,
            finished: false,
            result: None,
            diverged: None,
            frame: None,
            ticks: 0,
            fresh: false,
            new_round: false,
            sound: None,
            ended: None,
            pause_requests: [false; 2],
            recorder: None,
            spectate_recorder: None,
            spectate_round_starts: Vec::new(),
            abd_rounds: Vec::new(),
        }
    }

    /// Record what is played from here as a replay: refused once a tick
    /// has run, or for a driver whose ticks can't be (`Driver::record`).
    pub fn record(&mut self, recorder: Recorder) -> Result<(), String> {
        if self.ticks > 0 {
            return Err("only a set played on buttons alone is recorded, from its start".into());
        }
        if self.spectate_recorder.is_none() && !self.driver.record() {
            return Err("only a set played on buttons alone is recorded, from its start".into());
        }
        self.recorder = Some(recorder);
        Ok(())
    }

    /// Attach a secondary recorder for live spectator streaming without interfering
    /// with local replay recording.
    pub fn record_spectate(&mut self, recorder: Recorder) -> Result<(), String> {
        if self.ticks > 0 {
            return Err("spectator recording must start at tick 0".into());
        }
        if self.recorder.is_none() && !self.driver.record() {
            return Err("driver does not support recording".into());
        }
        self.spectate_recorder = Some(recorder);
        Ok(())
    }

    /// Start over (a recording stops: the replay holds what was played
    /// before).
    pub fn restart(&mut self) {
        if !self.finished {
            let abd = crate::driver::RoundAbdUsage::from_battle(&self.battle);
            if abd.has_any() {
                self.abd_rounds.push(abd);
            }
        }
        self.recorder = None;
        self.spectate_recorder = None;
        self.spectate_round_starts.clear();
        self.battle = self.driver.start();
        self.stopped = None;
        self.stop_reason = None;
        self.finished = false;
        self.result = None;
        self.diverged = None;
        self.frame = None;
        self.ticks = 0;
        self.pause_requests = [false; 2];
    }

    /// Go on from another place in what the driver plays: `battle` as it
    /// stood after `ticks` ticks, and how the session stood there (why it
    /// had stopped, if it had, and with what result). The driver is told
    /// where it is by its own `go_to`; a difference from the recording seen
    /// before stays seen. For a viewer that keeps such states to come back
    /// to (`crate::viewer`).
    pub(crate) fn resume(&mut self, battle: &Battle, ticks: u64, stopped: Option<String>, finished: bool, result: Option<BattleResult>) {
        self.battle.clone_from(battle);
        self.ticks = ticks;
        self.frame = (ticks > 0).then_some(ticks as u32);
        (self.stopped, self.finished, self.result) = (stopped, finished, result);
        (self.fresh, self.new_round) = (false, false);
        self.sound = None;
        self.ended = None;
        self.pause_requests = [false; 2];
    }

    /// Run one tick (one wall-clock frame of a driver that runs the battle
    /// itself) with the local player's input (`input`: their buttons, a
    /// switch asked, a custom screen choice of their own; their keys reach
    /// their custom screen through their layer, the driver's). Returns false
    /// (and records why) when the battle can't go on. (The tick that ends a
    /// set runs and is shown as any other; it is the step after it that
    /// returns false.)
    pub fn step(&mut self, input: saito_battle::PlayerTick) -> bool {
        if self.stopped.is_some() {
            return false;
        }
        self.ended = None;
        IN_ENGINE.with(|f| f.set(true));
        let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.driver.run_frame(input, &mut self.battle)));
        IN_ENGINE.with(|f| f.set(false));
        self.driver.take_abd_rounds(&mut self.abd_rounds);
        if self.recorder.is_some() || self.spectate_recorder.is_some() {
            let mut settled = Vec::new();
            self.driver.take_recorded(&mut settled);
            for t in &settled {
                if let Some(r) = &mut self.recorder {
                    r.tick(t);
                }
                if let Some(r) = &mut self.spectate_recorder {
                    r.tick(t);
                }
            }
            if self.spectate_recorder.is_some() {
                self.driver.take_round_starts(&mut self.spectate_round_starts);
            }
        }
        match ran {
            Ok(None) => {}
            Ok(Some(Ok(Ran { advanced, new_round, sound, pause_requests }))) => {
                self.fresh = advanced;
                self.new_round = new_round;
                self.sound = Some(sound);
                self.ask_pause(pause_requests);
                if advanced {
                    self.ticks += 1;
                }
                return true;
            }
            Ok(Some(Err(Stop { reason, detail }))) => {
                self.stop(reason, detail);
                return false;
            }
            Err(e) => {
                self.stop(StopReason::Internal, format!("engine stopped at {}: {}", self.driver.position(), panic_message(e.as_ref())));
                return false;
            }
        }
        self.fresh = true;
        self.new_round = false;
        self.sound = None;
        // (A training session's options, on the battle the last tick left: nothing from a driver without any.)
        self.driver.prepare(&mut self.battle);
        let Some(step) = self.driver.next(&self.battle, input) else {
            self.stop(StopReason::Finished, format!("end of input at {}", self.driver.position()));
            self.finished = true;
            return false;
        };
        let battle = &mut self.battle;
        IN_ENGINE.with(|f| f.set(true));
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| battle.tick(&step.input, step.events)));
        IN_ENGINE.with(|f| f.set(false));
        self.frame = step.frame;
        self.ticks += 1;
        if let Err(e) = result {
            self.stop(StopReason::Internal, format!("engine stopped at {}: {}", self.driver.position(), panic_message(e.as_ref())));
            return false;
        }
        // (The players' layers draw what the tick did, on the round it was of.)
        self.driver.follow(&self.battle);
        self.ask_pause(self.battle.pause_requests());
        if self.diverged.is_none() {
            let diffs = self.driver.check(&self.battle);
            if !diffs.is_empty() {
                self.diverged = Some(format!("differs from the trace at {}:\n  {}", self.driver.position(), diffs.join("\n  ")));
            }
        }
        // A set's round ended on this tick: on with the next one, or the
        // set is over.
        let after = self.driver.round_ended(&self.battle);
        if self.recorder.is_some() || self.spectate_recorder.is_some() {
            let (round_ended, set_ended) = match &after {
                Some(After::Round(_)) => (true, false),
                Some(After::Over(_)) => (true, true),
                _ => (false, false),
            };
            let due = self.recorder.as_ref().is_some_and(|r| r.digest_due())
                || self.spectate_recorder.as_ref().is_some_and(|r| r.digest_due());
            let digest = (round_ended || due).then(|| self.battle.digest());
            let tick = saito_replay::Tick { inputs: step.input.map(|p| p.word()), delays: self.driver.delays(), digest, round_ended, set_ended };
            if let Some(r) = &mut self.recorder {
                r.tick(&tick);
            }
            if let Some(r) = &mut self.spectate_recorder {
                r.tick(&tick);
            }
        }
        match after {
            None => {}
            Some(After::Round(next)) => {
                // (The ended round's last tick is still heard; what is
                // shown is the next round, at its start, as a netplay
                // peer shows it.)
                let abd = crate::driver::RoundAbdUsage::from_battle(&self.battle);
                if abd.has_any() {
                    self.abd_rounds.push(abd);
                }
                self.sound = Some(heard(&self.battle, self.driver.layers()).into_iter().map(CueAction::Play).collect());
                self.ended = Some(Box::new(std::mem::replace(&mut self.battle, *next)));
                self.new_round = true;
            }
            Some(After::Over(result)) => {
                let abd = crate::driver::RoundAbdUsage::from_battle(&self.battle);
                if abd.has_any() {
                    self.abd_rounds.push(abd);
                }
                self.result = Some(result);
                self.stop(StopReason::Finished, format!("the match is over: {}", result_text(result)));
                self.finished = true;
            }
            Some(After::Stopped(why)) => {
                self.stop(StopReason::Internal, format!("engine stopped at {}: {why}", self.driver.position()));
            }
        }
        true
    }

    /// The battle stops: why, for the player and for a log.
    fn stop(&mut self, reason: StopReason, detail: String) {
        self.stop_reason = Some(reason);
        self.stopped = Some(detail);
    }
}

impl Session {
    /// Keep a tick's pause requests until the host takes them.
    fn ask_pause(&mut self, asked: [bool; 2]) {
        for (kept, asked) in self.pause_requests.iter_mut().zip(asked) {
            *kept |= asked;
        }
    }
}

/// Global presentation toggle controlled by the host's Settings (`exe4_cut_in_sfx`, S-180).
/// When enabled, silent cut-ins in games whose `SoundRole::CutIn` is unfilled (EXE4) play
/// `SoundRole::TrapMark` (`dimming-sparkle`, SFX `0x10D`).
static EXE4_CUT_IN_SFX: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Whether the optional EXE4 cut-in SFX is currently enabled.
pub fn exe4_cut_in_sfx() -> bool {
    EXE4_CUT_IN_SFX.load(std::sync::atomic::Ordering::Relaxed)
}

/// Enable or disable the optional EXE4 cut-in SFX globally.
pub fn set_exe4_cut_in_sfx(on: bool) {
    EXE4_CUT_IN_SFX.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Extra cut-in SFX cue for a tick where a silent cut-in occurred and the host enabled
/// [`set_exe4_cut_in_sfx`].
pub(crate) fn extra_cut_in_cue(b: &Battle) -> Option<saito_battle::sound::SoundCue> {
    if b.silent_cut_in() && exe4_cut_in_sfx() {
        b.roles().try_sound(saito_battle::content::SoundRole::TrapMark).map(saito_battle::sound::SoundCue::Effect)
    } else {
        None
    }
}

/// The last tick's sound cues as the console `b` is shown from hears
/// them: the viewer's (`setup.local_side`, which a replay shown from the
/// other side sets), not the simulation's own side's; with that side's
/// layer's (its cursor's, its sub-screens', the dark chip hover's) where its
/// screen's own end (`Battle::screen_cues_at`).
pub fn heard(b: &Battle, layers: [Option<&saito_battle::custom::Layer>; 2]) -> Vec<saito_battle::sound::SoundCue> {
    let side = b.setup.local_side;
    let mut cues = match layers[side as usize & 1] {
        Some(layer) => layer.heard(b),
        None => b.sound_cues_for(side).to_vec(),
    };
    if let Some(extra) = extra_cut_in_cue(b) {
        cues.push(extra);
    }
    cues
}

/// What a panic said (an engine's stop: [`in_engine`]).
pub fn panic_message(e: &(dyn std::any::Any + Send)) -> String {
    e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "unknown panic".into())
}

thread_local! {
    static IN_ENGINE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run `f`, which may stop as the engine does (a panic), as the session
/// runs a tick: the stop is the result, and the host's quiet hook
/// ([`quiet_engine_panics`]) keeps it off stderr. (For whoever steps a
/// battle of their own besides the session's: an AI trying plans in
/// copies of it.)
pub fn in_engine<R>(f: impl FnOnce() -> R) -> std::thread::Result<R> {
    IN_ENGINE.with(|flag| flag.set(true));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    IN_ENGINE.with(|flag| flag.set(false));
    result
}

/// Whether the current thread is executing inside [`in_engine`].
pub fn is_in_engine() -> bool {
    IN_ENGINE.with(|flag| flag.get())
}

/// Keep engine panics off stderr (the session reports them); other panics
/// print as usual.
pub fn quiet_engine_panics() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if !is_in_engine() {
            default(info);
        }
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::{LivePlayer, short_set};
    use saito_match::Set;

    /// What a session of a short set showed, played by the shooter to its
    /// end: the session, and at each new round's start its frame number,
    /// the score it starts with (rounds played, wins, losses), its stage and
    /// whether the ended round's last tick was still heard.
    fn played(game: &str) -> (Session, Vec<(u32, (u8, u8, u8), saito_content_api::StageHandle, bool)>, saito_match::Match) {
        let content = if game == "exe5" { saito_match::testing::exe5_content() } else { saito_match::testing::exe6_content() };
        let m = short_set::of(&content, game, 7);
        let mut s = Session::new(Box::new(LivePlayer::new(Set::of(&content, &m, 7))));
        let mut rounds = Vec::new();
        while s.step(short_set::shooter(&s.battle, 0, s.ticks as u32)) {
            assert!(s.ticks < 30_000, "{game}: the set doesn't end ({})", s.driver.position());
            if s.new_round {
                let r = &s.battle.round;
                assert_eq!(r.ticks, 0, "{game}: the next round is shown at its start");
                rounds.push((s.frame.unwrap(), (r.round, r.wins, r.losses), s.battle.setup.settings.stage, s.sound.is_some()));
            }
        }
        (s, rounds, m)
    }

    /// Offline play goes on after a round: the next one starts with the
    /// score carried, on the match's next round's stage, the presentation told to
    /// start over (`new_round`), and the frames numbered on from the round
    /// before. Both games.
    #[test]
    fn a_live_set_goes_on_to_its_next_round() {
        for game in ["exe6", "exe5"] {
            let (s, rounds, m) = played(game);
            let (frame, score, stage, heard) = rounds[0];
            assert_eq!(score, (1, 1, 0), "{game}: one round played, won");
            assert_eq!(Some(stage), m.rounds[1].stage, "{game}");
            assert!(heard && frame > 100, "{game}: frame {frame}");
            assert!(s.driver.position().starts_with("live round 2 tick "), "{game}: {}", s.driver.position());
        }
    }

    /// And to the set's end: two rounds won decide it, and the session is
    /// finished with the result; no tick runs after it. Starting over
    /// plays the set again from its first round.
    #[test]
    fn a_live_set_ends_with_its_result() {
        for game in ["exe6", "exe5"] {
            let (mut s, rounds, _) = played(game);
            assert_eq!(rounds.len(), 1, "{game}: two rounds decide a set won 2-0");
            assert_eq!((s.finished, s.result), (true, Some(BattleResult::Won)), "{game}");
            assert_eq!(s.stopped.as_deref(), Some("the match is over: you won"), "{game}");
            let ticks = s.ticks;
            assert!(!s.step(saito_battle::PlayerTick::default()) && s.ticks == ticks, "{game}");
            s.restart();
            assert_eq!((s.finished, s.result, s.stopped.as_deref()), (false, None, None), "{game}");
            assert_eq!(s.driver.position(), "live round 1 tick 0", "{game}");
            assert_eq!((s.battle.round.round, s.battle.round.wins), (0, 0), "{game}");
            assert!(s.step(saito_battle::PlayerTick::default()), "{game}");
        }
    }

    /// Starting a `ReplayPlayer` directly from round 2's `RoundStart` checkpoint
    /// reproduces round 2 bit-for-bit without replaying round 1.
    #[test]
    fn round_checkpoint_reproduces_round_two_without_replaying_round_one() {
        let content = saito_match::testing::exe6_content();
        let m = short_set::of(&content, "exe6", 7);
        let mut raw = Vec::new();
        let mut s = Session::new(Box::new(LivePlayer::new(Set::of(&content, &m, 7))));
        let info = crate::replay::Info {
            when: 0,
            side: 0,
            kind: crate::replay::MatchKind::Offline,
            open_setups: true,
            names: ["A".into(), "B".into()],
            presentation: String::new(),
            ruleset: String::new(),
            modern_players: [false, false],
        };
        let buf = std::sync::Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
        struct SharedBuf(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
        impl std::io::Write for SharedBuf {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(b);
                Ok(b.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        s.record(Recorder::new(Box::new(SharedBuf(buf.clone())), &content, &m, &info).unwrap()).unwrap();
        let mut r2_start = None;
        let mut r2_tick_idx = None;
        let mut r2_end_digest = None;
        while s.step(short_set::shooter(&s.battle, 0, s.ticks as u32)) {
            if s.new_round && r2_start.is_none() {
                let ended = s.ended.as_deref().expect("ended R1 battle");
                r2_start = saito_match::RoundStart::from_ended(ended);
                r2_tick_idx = Some(s.ticks as usize);
            }
            if r2_start.is_some() {
                r2_end_digest = Some(s.battle.digest());
            }
        }
        raw.extend_from_slice(&buf.lock().unwrap());
        let full = saito_replay::Replay::read(&raw).unwrap();
        let r2_from = r2_tick_idx.expect("entered round 2");
        let r2_only = saito_replay::Replay {
            ticks: full.ticks[r2_from..].to_vec(),
            ..full.clone()
        };
        let driver = crate::replay::ReplayPlayer::new_from_round(&content, &r2_only, Some(0), crate::replay::Compat::Exact, r2_start).unwrap();
        let mut r2_session = Session::new(Box::new(driver));
        assert_eq!(r2_session.battle.round.round, 1, "starts directly in round 2 (0-indexed 1)");
        while r2_session.step(saito_battle::PlayerTick::default()) {}
        assert_eq!(r2_session.diverged, None, "must not diverge from recorded digests");
        assert!(r2_session.finished, "set finishes cleanly from round 2");
        assert_eq!(Some(r2_session.battle.digest()), r2_end_digest);
    }

    #[test]
    fn exe3_has_builtin_cut_in_sfx_and_exe4_optional_sfx_follows_toggle() {
        use saito_battle::battle::{Battle, fight, mode};
        use saito_battle::content::SoundRole;
        use saito_battle::input::{PlayerTick, keys};
        use saito_battle::sound::SoundCue;

        let trigger_cut_in = |content: &std::sync::Arc<saito_battle::content::Content>, game: &str, dimming_mode: saito_match::DimmingCounterMode| -> Battle {
            let mut m = saito_match::pick::live(content, game, 0xBEEF, None).unwrap();
            m.dimming_counter = dimming_mode;
            let mut b = Battle::new(m.round(content, 0xBEEF), content.clone());
            let mut last = [None; 2];
            for _ in 0..3000 {
                if b.round.mode == mode::FIGHTING && b.fight.state == fight::FIGHTING {
                    break;
                }
                let input = [0, 1].map(|side| {
                    last[side] = saito_battle::scenario::custom_choice(&b, side, last[side]);
                    PlayerTick::buttons(0).with_choice(last[side])
                });
                b.tick(&input, Default::default());
            }
            let grab = saito_match::ids::chip(content, game, "areagrab").unwrap();
            for side in 0..2 {
                b.hands[side].ids = [Some(grab), None, None, None, None, None];
                b.hands[side].cursor = 0;
            }
            // Side 0 opens with AreaGrab, then side 1 presses A once dimming enters ShowingName.
            let mut tried = false;
            for t in 0..80 {
                let p0 = if t == 2 { keys::A } else { 0 };
                let p1 = if !tried && b.dimming[0].state == saito_battle::dimming::DimmingState::ShowingName {
                    tried = true;
                    keys::A
                } else {
                    0
                };
                b.tick(&[PlayerTick::buttons(p0), PlayerTick::buttons(p1)], Default::default());
                if b.hands[1].cursor == 1 {
                    return b;
                }
            }
            panic!("{game}: side 1 failed to cut in (tried={tried})");
        };

        // 1. EXE3's Saito-added cut-in fills SoundRole::CutIn directly with trap-mark (0x127).
        let exe3 = saito_match::testing::exe3_content();
        let exe3_cut_in = exe3.defs.roles.try_sound(SoundRole::CutIn).expect("EXE3 defines CutIn SFX");
        assert_eq!(Some(exe3_cut_in), exe3.defs.roles.try_sound(SoundRole::TrapMark));
        let b3 = trigger_cut_in(&exe3, "exe3", saito_match::DimmingCounterMode::CutIn);
        assert!(!b3.silent_cut_in(), "EXE3 cut-in plays SoundRole::CutIn natively");
        assert!(b3.sound_cues_for(0).contains(&SoundCue::Effect(exe3_cut_in)));
        assert!(b3.sound_cues_for(1).contains(&SoundCue::Effect(exe3_cut_in)));

        // 2. EXE4 leaves SoundRole::CutIn unfilled (GBA faithful) and injects TrapMark (dimming-sparkle 0x10D)
        //    in the frontend cue stream only when exe4_cut_in_sfx is enabled.
        let exe4 = saito_match::testing::exe4_content();
        assert_eq!(exe4.defs.roles.try_sound(SoundRole::CutIn), None);
        let exe4_sparkle = exe4.defs.roles.try_sound(SoundRole::TrapMark).expect("EXE4 defines TrapMark SFX");
        let b4 = trigger_cut_in(&exe4, "exe4", saito_match::DimmingCounterMode::TimingGuard);
        assert!(b4.silent_cut_in(), "EXE4 cut-in reports silent_cut_in");
        assert!(!b4.sound_cues_for(0).contains(&SoundCue::Effect(exe4_sparkle)), "engine cues stay GBA-authentic");

        let prev = exe4_cut_in_sfx();
        set_exe4_cut_in_sfx(true);
        assert_eq!(extra_cut_in_cue(&b4), Some(SoundCue::Effect(exe4_sparkle)));
        assert!(heard(&b4, [None, None]).contains(&SoundCue::Effect(exe4_sparkle)));

        set_exe4_cut_in_sfx(false);
        assert_eq!(extra_cut_in_cue(&b4), None);
        assert!(!heard(&b4, [None, None]).contains(&SoundCue::Effect(exe4_sparkle)));

        set_exe4_cut_in_sfx(prev);
    }

    #[test]
    fn exe2_cut_in_toggle_flash_sfx_and_request_clears() {
        use saito_battle::actor::request;
        use saito_battle::battle::{Battle, fight, mode};
        use saito_battle::content::{EffectRole, SoundRole};
        use saito_battle::input::{PlayerTick, keys};
        use saito_battle::sound::SoundCue;

        let exe2 = saito_match::testing::exe2_content();
        let exe3 = saito_match::testing::exe3_content();
        let exe4 = saito_match::testing::exe4_content();

        // EXE2 & EXE3 use EXE5/6-style cut-in request clears; EXE4 stays unchanged.
        let want_clears = request::CHIP | request::CHARGED_CHIP;
        assert_eq!(exe2.rules().request_clears.cut_in.0, want_clears, "EXE2 clears chip/charged_chip on cut-in");
        assert_eq!(exe3.rules().request_clears.cut_in.0, want_clears, "EXE3 clears chip/charged_chip on cut-in");
        assert_eq!(exe4.rules().request_clears.cut_in.0, 0, "EXE4 keeps GBA request_clears.cut_in = {{}}");

        // EXE2 binds SoundRole::CutIn directly to dim-chime (SFX 0x127, matching TrapMark) and EffectRole::CutInFlash (`!!`).
        let exe2_cut_in = exe2.defs.roles.try_sound(SoundRole::CutIn).expect("EXE2 defines CutIn SFX");
        assert_eq!(Some(exe2_cut_in), exe2.defs.roles.try_sound(SoundRole::TrapMark));
        let flash_look = exe2.defs.roles.effect(EffectRole::CutInFlash);

        let run_exe2 = |cut_in_enabled: bool| -> (Battle, bool) {
            let mut m = saito_match::pick::live(&exe2, "exe2", 0xCAFE, None).unwrap();
            m.cut_in_enabled = cut_in_enabled;
            let mut b = Battle::new(m.round(&exe2, 0xCAFE), exe2.clone());
            let mut last = [None; 2];
            for _ in 0..3000 {
                if b.round.mode == mode::FIGHTING && b.fight.state == fight::FIGHTING {
                    break;
                }
                let input = [0, 1].map(|side| {
                    last[side] = saito_battle::scenario::custom_choice(&b, side, last[side]);
                    PlayerTick::buttons(0).with_choice(last[side])
                });
                b.tick(&input, Default::default());
            }
            let grab = saito_match::ids::chip(&exe2, "exe2", "areagrab").unwrap();
            for side in 0..2 {
                b.hands[side].ids = [Some(grab), None, None, None, None, None];
                b.hands[side].cursor = 0;
            }
            let mut tried = false;
            for t in 0..80 {
                let p0 = if t == 2 { keys::A } else { 0 };
                let p1 = if !tried && b.dimming[0].state == saito_battle::dimming::DimmingState::ShowingName {
                    tried = true;
                    keys::A
                } else {
                    0
                };
                b.tick(&[PlayerTick::buttons(p0), PlayerTick::buttons(p1)], Default::default());
                if b.hands[1].cursor == 1 {
                    return (b, true);
                }
            }
            assert!(tried, "side 0 dimming never entered ShowingName");
            (b, false)
        };

        // Original (default off): cut-in is blocked by NO_CUT_IN.
        let (b_off, cut_off) = run_exe2(false);
        assert!(!cut_off, "EXE2 Original must block cut-in");
        assert_eq!(b_off.hands[1].cursor, 0);

        // Cut-In enabled: side 1 cuts in, spawns `!!` CutInFlash effect, and plays native SoundRole::CutIn SFX.
        let (b_on, cut_on) = run_exe2(true);
        assert!(cut_on, "EXE2 Cut-In must allow opponent cut-in");
        assert!(!b_on.silent_cut_in(), "EXE2 cut-in plays SoundRole::CutIn natively");
        assert!(b_on.sound_cues_for(0).contains(&SoundCue::Effect(exe2_cut_in)));
        assert!(b_on.sound_cues_for(1).contains(&SoundCue::Effect(exe2_cut_in)));
        let has_flash = b_on.objects.in_order().any(|r| {
            matches!(&b_on.objects.get(r).vars, saito_battle::kinds::Vars::Effect(v) if v.look == Some(flash_look))
        });
        assert!(has_flash, "EXE2 cut-in must spawn the !! CutInFlash effect");
    }
}
