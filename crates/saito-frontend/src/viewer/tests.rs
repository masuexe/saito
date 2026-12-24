use super::*;
use crate::Player;
use crate::game::Enhancements;
use crate::player::FRAME_RATE;
use crate::testing::{audio, graphics, recorded};

/// What playing a replay straight through shows and makes, tick by tick,
/// from one side: after `t` ticks (0: before any), the battle's digest,
/// the picture, the HUD's state and the sound the tick made. It is played
/// by a [`Player`], which has no seeking in it.
struct Straight {
    digests: Vec<u64>,
    pictures: Vec<Vec<u16>>,
    huds: Vec<String>,
    sounds: Vec<Vec<[f32; 2]>>,
    result: Option<BattleResult>,
}

fn straight(content: &Arc<Content>, replay: &Replay, view: u8) -> Straight {
    let driver = ReplayPlayer::new(content, replay, Some(view)).unwrap();
    let renderer = graphics(content, 0x001F).renderer(Enhancements::NONE, None);
    let mut p = Player::with(renderer, None, Some(audio(content)), Box::new(driver));
    let mut s = Straight { digests: Vec::new(), pictures: Vec::new(), huds: Vec::new(), sounds: Vec::new(), result: None };
    loop {
        let mut sound = Vec::new();
        p.take_samples(&mut sound);
        s.digests.push(p.battle().digest());
        s.pictures.push(p.frame().pixels);
        s.huds.push(format!("{:?}", p.renderer().hud_state));
        s.sounds.push(sound);
        if !p.tick(0) {
            break;
        }
    }
    assert_eq!(p.diverged(), None);
    s.result = p.result();
    s
}

fn viewer(content: &Arc<Content>, replay: &Replay, view: u8) -> Viewer {
    let renderer = graphics(content, 0x001F).renderer(Enhancements::NONE, None);
    Viewer::with(content, replay, Some(view), renderer, None, Some(audio(content))).unwrap()
}

/// That `v` is as playing straight to where it is leaves a player: the
/// battle, the picture and the HUD's state.
#[track_caller]
fn same(v: &mut Viewer, s: &Straight, at: u32, what: &str) {
    assert_eq!(v.position(), at, "{what}");
    let t = at as usize;
    assert_eq!(v.battle().digest(), s.digests[t], "{what}: the battle at tick {t}");
    assert!(v.frame().pixels == s.pictures[t], "{what}: the picture at tick {t}");
    assert_eq!(format!("{:?}", v.renderer().hud_state), s.huds[t], "{what}: the HUD at tick {t}");
}

/// Play `v` on `ticks` ticks (to the end at most), each as straight
/// playback has it, its sound sample for sample.
#[track_caller]
fn follow(v: &mut Viewer, s: &Straight, ticks: u32, what: &str) {
    let mut sound = Vec::new();
    v.take_samples(&mut sound);
    assert!(sound.is_empty(), "{what}: sound left over from before");
    for _ in 0..ticks {
        let before = v.position();
        if !v.step_forward() {
            assert!(v.at_end(), "{what}: stopped at tick {before}");
            break;
        }
        same(v, s, before + 1, what);
        sound.clear();
        v.take_samples(&mut sound);
        assert!(sound == s.sounds[before as usize + 1], "{what}: the sound of tick {before}");
    }
}

/// A seek lands in exactly the state playing straight there reaches, and
/// goes on from it as straight playback does: forward past what was
/// reached, backward, across a round's end both ways, onto a round's first
/// tick, to the end and back from it, and onto and beside a kept state.
/// The battle's digest, the picture, the HUD's state and every sample of
/// the sound that follows are straight playback's, from either console.
/// Both games.
#[test]
fn a_seek_lands_where_playing_straight_gets() {
    for (content, game, views) in
        [(saito_match::testing::exe6_content(), "exe6", &[0u8, 1][..]), (saito_match::testing::exe5_content(), "exe5", &[1u8][..])]
    {
        let (replay, ticks) = recorded(&content, game, 7);
        let length = ticks as u32;
        let second = replay.round_starts()[1];
        assert!(second > KEYFRAME_EVERY + 60 && length > second + KEYFRAME_EVERY, "{game}: rounds of {second} and {} ticks", length - second);
        for &view in views {
            let s = straight(&content, &replay, view);
            assert_eq!(s.digests.len() as u32, length + 1, "{game}");
            assert!(s.sounds.iter().flatten().any(|x| x[0] != 0.0), "{game}: the set makes no sound to tell by");
            let mut v = viewer(&content, &replay, view);
            same(&mut v, &s, 0, "at the start");
            let seeks = [
                (length / 3, "forward, past what was reached"),
                (7, "backward"),
                (second + 55, "forward, across a round's end"),
                (second - 3, "backward, across a round's end"),
                (second, "onto a round's first tick"),
                (second + 1, "a tick into a round"),
                (length, "to the end"),
                (length - 1, "back from the end"),
                (0, "to the start"),
                (KEYFRAME_EVERY + 1, "past a kept state"),
                (KEYFRAME_EVERY, "onto a kept state"),
                (KEYFRAME_EVERY - 1, "before a kept state"),
                (length + 500, "past the end"),
            ];
            for (to, what) in seeks {
                let what = format!("{game} side {view}, a seek {what}");
                v.seek(to);
                same(&mut v, &s, to.min(length), &what);
                follow(&mut v, &s, 40, &what);
            }
            assert_eq!(v.diverged(), None, "{game}");
            // A frame back, again and again, across a kept state and a
            // round's start; then a frame on.
            v.seek(second + 2);
            for back in 1..=5 {
                v.step_back();
                same(&mut v, &s, second + 2 - back, "a frame back");
            }
            follow(&mut v, &s, 8, "frames on after frames back");
            // The states kept: tick 0's, every KEYFRAME_EVERYth, each
            // round's first.
            let mut kept: Vec<u32> = (0..=length).filter(|t| t % KEYFRAME_EVERY == 0 || *t == second).collect();
            kept.dedup();
            assert_eq!(v.keyframes.iter().map(|k| k.tick).collect::<Vec<_>>(), kept, "{game}");
            assert_eq!((v.indexed(), v.index(1)), (length, true), "{game}");
            // Frames back through more than a whole stretch between two kept
            // states: each is straight playback's. The seek there and the
            // frame back into each earlier stretch play the stretch and
            // leave a state every NEAR_EVERYth tick of it; every other
            // frame back goes on from the nearest of those, fewer than
            // NEAR_EVERY ticks before. Those states are of one stretch at
            // a time.
            let from = length / KEYFRAME_EVERY * KEYFRAME_EVERY - 2;
            let frames = KEYFRAME_EVERY + 40;
            v.seek(from);
            let (mut long, mut all) = (0, 0);
            for back in 1..=frames {
                let before = v.sought();
                v.step_back();
                let played = (v.sought() - before) as u32;
                let to = from - back;
                same(&mut v, &s, to, "a frame back");
                assert!(played < KEYFRAME_EVERY, "{game}: a frame back to tick {to} played {played} ticks");
                long += (played >= NEAR_EVERY) as u32;
                all += played;
                let one_stretch = v.near.iter().all(|n| n.tick / KEYFRAME_EVERY == to / KEYFRAME_EVERY && n.tick % NEAR_EVERY == 0);
                assert!(one_stretch && v.near.len() as u32 <= KEYFRAME_EVERY / NEAR_EVERY, "{game}: at tick {to}");
            }
            // (Two stretches were stepped back into: at most two long ones.)
            assert!(long <= 2 && all < 2 * KEYFRAME_EVERY + frames * NEAR_EVERY, "{game}: {long} long frames back, {all} ticks played for {frames}");
            follow(&mut v, &s, 20, "frames on after many frames back");
        }
    }
}

/// Either console is shown, and the view changes while the replay plays:
/// from the change on, the picture, the HUD's state and the sound are
/// those of a viewer shown from that side all along, and the battle is
/// the same one. At the end each console is told its own result.
#[test]
fn the_view_changes_to_the_other_consoles_exactly() {
    let content = saito_match::testing::exe6_content();
    let (replay, ticks) = recorded(&content, "exe6", 7);
    let length = ticks as u32;
    let sides = [straight(&content, &replay, 0), straight(&content, &replay, 1)];
    assert!(sides[0].sounds != sides[1].sounds, "the two consoles hear alike: nothing to tell a change by");
    assert!(sides[0].huds != sides[1].huds, "the two consoles' HUDs go alike");
    let mut v = viewer(&content, &replay, 0);
    assert_eq!(v.view(), 0);
    follow(&mut v, &sides[0], 300, "side 0 from the start");
    let mut view = 0;
    for at in [300, 340, length / 2, length - 100] {
        v.seek(at);
        view ^= 1;
        assert!(v.set_view(view) && v.view() == view);
        let what = format!("changed to side {view} at tick {at}");
        same(&mut v, &sides[view as usize], at, &what);
        follow(&mut v, &sides[view as usize], 40, &what);
        // A seek after the change is that side's too.
        v.seek(at - 20);
        follow(&mut v, &sides[view as usize], 30, &format!("{what}, then back"));
    }
    assert!(!v.set_view(2) && v.view() == view);
    // The end, and each console's result there.
    v.seek(length);
    assert!(v.at_end() && !v.step_forward() && v.stopped().is_none());
    for side in [0, 1, 0] {
        v.set_view(side);
        assert_eq!(v.result(), sides[side as usize].result);
        same(&mut v, &sides[side as usize], length, "at the end");
    }
    assert_eq!((sides[0].result, sides[1].result), (Some(BattleResult::Won), Some(BattleResult::Lost)));
    // Back from the end there is no result, and the replay plays again.
    v.seek(length - 10);
    assert_eq!(v.result(), None);
    follow(&mut v, &sides[0], 10, "the last ticks again");
    assert_eq!(v.result(), Some(BattleResult::Won));
}

/// The other console's picture, presented beside the one shown, is what a
/// viewer shown from that side presents at the same tick; and presenting it
/// changes nothing of the shown console's picture, its HUD or what follows.
/// (The test's graphics are flat and the same both ways, so the two
/// consoles' pictures are told apart by their HUDs' states here; on a
/// game's packs, by the pictures: docs/frontend.md §8, "Video".)
#[test]
fn the_other_console_is_presented_as_its_own_viewer_presents_it() {
    let content = saito_match::testing::exe6_content();
    let (replay, ticks) = recorded(&content, "exe6", 7);
    let length = ticks as u32;
    let s = straight(&content, &replay, 0);
    let (mut v, mut other) = (viewer(&content, &replay, 0), viewer(&content, &replay, 1));
    let (w, h) = (saito_render::compose::WIDTH * 2, saito_render::compose::HEIGHT * 2);
    let (mut inset, mut own) = (vec![0u32; w * h], vec![0u32; w * h]);
    let mut huds_differ = false;
    for at in [0, 1, 120, 300, length / 2, length - 30, length] {
        v.seek(at);
        other.seek(at);
        v.present_view(1, &mut inset, w, h);
        other.present(&mut own, w, h);
        assert!(inset == own, "side 1's picture beside side 0's at tick {at}");
        huds_differ |= format!("{:?}", v.renderer().hud_state) != format!("{:?}", other.renderer().hud_state);
        same(&mut v, &s, at, &format!("side 0 after side 1 was presented at tick {at}"));
        follow(&mut v, &s, 20, &format!("side 0 on from tick {at}"));
    }
    assert!(huds_differ, "the two consoles' HUDs are alike: nothing was told apart");
}

/// Each console's sound is had at once, sample for sample as straight
/// playback from that side makes it: the shown one's by `take_samples` or
/// `take_samples_of` alike, the other's by `take_samples_of`, from the
/// start and after a seek; and the two differ.
#[test]
fn each_consoles_sound_is_its_own_viewers() {
    let content = saito_match::testing::exe6_content();
    let (replay, ticks) = recorded(&content, "exe6", 7);
    let sides = [straight(&content, &replay, 0), straight(&content, &replay, 1)];
    let mut v = viewer(&content, &replay, 0);
    let mut differ = false;
    for (from, by) in [(0, 200), (ticks as u32 / 2, 120)] {
        v.seek(from);
        for t in from..from + by {
            assert!(v.step_forward());
            let (mut shown, mut own, mut other) = (Vec::new(), Vec::new(), Vec::new());
            v.take_samples_of(1, &mut other);
            v.take_samples_of(0, &mut own);
            v.take_samples(&mut shown);
            assert!(own == sides[0].sounds[t as usize + 1] && shown.is_empty(), "side 0's sound of tick {t}");
            assert!(other == sides[1].sounds[t as usize + 1], "side 1's sound of tick {t}");
            differ |= own != other;
        }
    }
    assert!(differ, "the two consoles' sounds are alike: nothing was told apart");
    // (A side a match hasn't gives nothing.)
    let mut none = Vec::new();
    v.take_samples_of(2, &mut none);
    assert!(none.is_empty());
}

/// Both consoles on one screen are heard as the left console's sound with
/// the right side's own effects over it: not the left's alone where the
/// right side plays effects the left console doesn't (here the shooter's
/// charge, the shooter on the right), and the same whether shown so from
/// the start, from a change of view mid-replay or after a seek; and the
/// left's alone again once both are put away.
#[test]
fn both_consoles_are_heard_as_the_left_with_the_right_sides_own_effects() {
    let content = saito_match::testing::exe6_content();
    let (replay, ticks) = recorded(&content, "exe6", 7);
    let length = ticks as u32;
    let left = straight(&content, &replay, 1);
    let mut from_start = viewer(&content, &replay, 1);
    from_start.set_both(true);
    assert!(from_start.both() && from_start.renderer().consoles == saito_render::Consoles::Both);
    let mut heard = vec![Vec::new()];
    let mut differ = false;
    while from_start.step_forward() {
        let mut sound = Vec::new();
        from_start.take_samples(&mut sound);
        differ |= sound != left.sounds[heard.len()];
        heard.push(sound);
    }
    assert!(differ, "both consoles sound as the left alone: the right side's own effects aren't heard");
    let mut v = viewer(&content, &replay, 1);
    for at in [length / 3, 40, length - 60] {
        v.seek(at);
        v.set_both(true);
        for t in at..at + 40 {
            assert!(v.step_forward());
            let mut sound = Vec::new();
            v.take_samples(&mut sound);
            assert!(sound == heard[t as usize + 1], "both consoles' sound of tick {t}, shown so from tick {at}");
        }
        v.set_both(false);
        follow(&mut v, &left, 10, &format!("the left console alone again after tick {}", at + 40));
    }
}

/// The transport: the length and the rounds are known as the replay opens;
/// the clock runs the ticks due at each speed and none while paused or at
/// the end; five seconds on and back, a round on and back, a frame on and
/// back, and a time sought, each land on the tick they say.
#[test]
fn the_transport_goes_where_it_says() {
    let content = saito_match::testing::exe6_content();
    let (replay, ticks) = recorded(&content, "exe6", 7);
    let length = ticks as u32;
    let mut v = viewer(&content, &replay, 0);
    let second = replay.round_starts()[1];
    assert_eq!((v.length(), v.rounds(), v.end()), (length, &[0, second][..], End::Set));
    assert_eq!((v.info(), v.info().open_setups), (&replay.info, true));
    assert_eq!(v.duration(), time_of(ticks));
    assert!((v.duration().as_secs_f64() - ticks as f64 / FRAME_RATE).abs() < 1e-3);
    assert_eq!((v.position(), v.time(), v.round(), v.at_end(), v.paused(), v.speed()), (0, Duration::ZERO, 1, false, false, Speed::Normal));
    assert_eq!((v.round_at(second - 1), v.round_at(second), v.round_at(length)), (1, 2, 2));
    // The clock, at each speed.
    let time = |ticks: f64| Duration::from_secs_f64(ticks / FRAME_RATE);
    assert_eq!(v.advance(time(10.4)), 10);
    assert_eq!(v.advance(time(0.7)), 1, "the part of a tick left over counts");
    for (speed, ran) in [(Speed::Half, 5), (Speed::Double, 20), (Speed::Quadruple, 40), (Speed::Normal, 10)] {
        v.set_speed(speed);
        assert_eq!((v.speed(), v.advance(time(10.05))), (speed, ran), "{speed:?}");
    }
    assert_eq!(v.position(), 86);
    v.set_paused(true);
    assert_eq!((v.paused(), v.advance(time(30.0)), v.position()), (true, 0, 86));
    assert!(v.step_forward(), "a frame on while paused");
    v.step_back();
    v.step_back();
    assert_eq!(v.position(), 85);
    // Five seconds are 299 ticks (298.6); the start and the end stop it.
    v.skip(5);
    assert_eq!(v.position(), 384);
    v.skip(-5);
    v.skip(-5);
    assert_eq!(v.position(), 0);
    v.skip(100_000);
    assert_eq!((v.position(), v.at_end()), (length, true));
    v.set_paused(false);
    assert_eq!(v.advance(time(10.0)), 0, "nothing plays at the end");
    // A time sought: the tick nearest to it.
    let middle = length / 2 + 1;
    v.seek_time(time_of(middle as u64));
    assert_eq!((v.position(), v.time()), (middle, time_of(middle as u64)));
    v.seek_time(Duration::from_secs_f64(100.4 / FRAME_RATE));
    assert_eq!(v.position(), 100);
    v.seek_time(Duration::from_secs(100_000));
    assert_eq!(v.position(), length);
    // Rounds: paused, the round's start, and from it the round before's.
    v.set_paused(true);
    v.seek(second + 30);
    v.previous_round();
    assert_eq!((v.position(), v.round()), (second, 2));
    v.previous_round();
    assert_eq!((v.position(), v.round()), (0, 1));
    v.previous_round();
    assert_eq!(v.position(), 0);
    assert!(v.next_round());
    assert_eq!(v.position(), second);
    assert!(!v.next_round(), "the last round has none after it");
    assert_eq!(v.position(), second);
    // Playing, a round's first second counts as its start.
    v.set_paused(false);
    v.seek(second + ROUND_START_GRACE);
    v.previous_round();
    assert_eq!(v.position(), 0);
    v.seek(second + ROUND_START_GRACE + 1);
    v.previous_round();
    assert_eq!(v.position(), second);
    // A replay cut short plays to its cut and has no result; one of
    // another game isn't opened.
    let mut cut = replay.clone();
    cut.ticks.truncate(second as usize + 50);
    cut.end = End::Cut;
    let mut v = viewer(&content, &cut, 0);
    assert_eq!((v.length(), v.rounds(), v.end()), (second + 50, &[0, second][..], End::Cut));
    v.seek(u32::MAX);
    assert!(!v.step_forward());
    assert_eq!((v.position(), v.at_end(), v.result(), v.stopped()), (second + 50, true, None, None));
    let five = saito_match::testing::exe5_content();
    let renderer = graphics(&five, 0x001F).renderer(Enhancements::NONE, None);
    let refused = Viewer::with(&five, &replay, None, renderer, None, None).err().unwrap();
    assert_eq!(refused, Refused::OtherGame { replay: "exe6".into(), here: "exe5".into() });
}

/// Indexing ahead plays the replay on in slices without moving the viewer:
/// after each slice it is where and as it was, and what it goes on to play
/// is straight playback's, sound and all. Once the whole replay is indexed
/// a seek anywhere plays fewer ticks than lie between two kept states.
#[test]
fn indexing_ahead_leaves_the_viewer_as_it_was() {
    let content = saito_match::testing::exe6_content();
    let (replay, ticks) = recorded(&content, "exe6", 7);
    let length = ticks as u32;
    let s = straight(&content, &replay, 0);
    let mut v = viewer(&content, &replay, 0);
    follow(&mut v, &s, 100, "before indexing");
    let mut slices = 0;
    // (A slice shorter than the kept states are apart still gets on.)
    while !v.index(97) {
        slices += 1;
        assert!(slices < 1000, "indexing doesn't end (at {})", v.indexed());
        assert_eq!(v.indexed(), (97 * slices).max(100).min(length));
        same(&mut v, &s, 100 + slices - 1, "after a slice");
        follow(&mut v, &s, 1, "between slices");
    }
    assert!(slices > 5 && v.indexed() == length && v.frontier.is_none());
    let at = v.position();
    follow(&mut v, &s, 50, "after indexing");
    assert_eq!(v.position(), at + 50);
    // Every kept state is there, and a seek goes on from the nearest.
    let mut kept: Vec<u32> = (0..=length).filter(|t| t % KEYFRAME_EVERY == 0 || replay.round_starts().contains(t)).collect();
    kept.dedup();
    assert_eq!(v.keyframes.iter().map(|k| k.tick).collect::<Vec<_>>(), kept);
    assert_eq!(v.kept(), kept.len());
    for to in [length - 5, 3, length / 2] {
        v.seek(to);
        same(&mut v, &s, to, "a seek in an indexed replay");
        follow(&mut v, &s, 20, "a seek in an indexed replay");
    }
    assert_eq!(v.diverged(), None);
    // Without sound a viewer seeks the same, and gives none.
    let renderer = graphics(&content, 0x001F).renderer(Enhancements::NONE, None);
    let mut silent = Viewer::with(&content, &replay, Some(0), renderer, None, None).unwrap();
    silent.seek(length / 2);
    same(&mut silent, &s, length / 2, "a silent viewer");
    assert!(silent.step_forward());
    let mut sound = Vec::new();
    silent.take_samples(&mut sound);
    assert!(sound.is_empty());
}

/// A kept state's battle, seen from side 0: states made by viewers shown
/// from either side are each the same battle but for the side seen from,
/// which a state put back takes from the viewer (`setup.local_side`).
fn seen_from_0(state: &State) -> (u64, String) {
    let mut battle = state.battle.battle().clone();
    battle.setup.local_side = 0;
    (battle.digest(), format!("{battle:?}"))
}

/// An index made by another viewer of the replay, on a thread of its own
/// and from the other side, is the viewer's own once taken in: the viewer
/// stays where and as it was, its index reaches the end with the states a
/// viewer that indexed itself keeps (none twice, those its own playing
/// kept among them), each the same battle and HUDs, and a seek from one
/// lands where playing straight gets, the battle's digest, the picture,
/// the HUD's state and the sound after it, from either console. The viewer
/// that made the parts keeps none of their states.
#[test]
fn an_index_made_elsewhere_is_the_viewers_own() {
    let content = saito_match::testing::exe6_content();
    let (replay, ticks) = recorded(&content, "exe6", 7);
    let length = ticks as u32;
    let s = [straight(&content, &replay, 0), straight(&content, &replay, 1)];
    let mut own = viewer(&content, &replay, 0);
    while !own.index(500) {}
    let mut v = viewer(&content, &replay, 0);
    follow(&mut v, &s[0], 300, "before taking any in");
    assert_eq!(v.kept(), 2, "its own playing kept tick 240's");
    let (send, parts) = std::sync::mpsc::channel();
    let other = {
        let (content, replay) = (content.clone(), replay.clone());
        std::thread::spawn(move || {
            let mut other = viewer(&content, &replay, 1);
            let began = std::time::Instant::now();
            loop {
                let part = other.index_part(2 * KEYFRAME_EVERY + 7);
                let whole = part.whole();
                send.send(part).unwrap();
                if whole {
                    let took = began.elapsed();
                    eprintln!("indexed {length} ticks on a thread in {took:.2?}: {:.0} ticks/s", length as f64 / took.as_secs_f64());
                    break (other.kept(), other.position());
                }
            }
        })
    };
    let mut reached = v.indexed();
    for part in parts {
        assert!(part.reached() > reached || part.whole(), "each part reaches further");
        reached = part.reached();
        v.take_index(part);
        assert_eq!(v.indexed(), reached.max(300));
    }
    assert_eq!(other.join().unwrap(), (1, length), "the other viewer played to the end and kept only its start");
    assert_eq!(v.indexed(), length);
    assert!(v.index(1), "nothing is left to index");
    let ticks = |of: &Viewer| of.keyframes.iter().map(|k| k.tick).collect::<Vec<_>>();
    assert_eq!(ticks(&v), ticks(&own));
    assert_eq!(v.kept(), own.kept());
    for (taken, made) in v.keyframes.iter().zip(&own.keyframes) {
        assert!(seen_from_0(taken) == seen_from_0(made), "the battle at tick {}", taken.tick);
        assert_eq!(format!("{:?}", taken.huds), format!("{:?}", made.huds), "the HUDs at tick {}", taken.tick);
        assert_eq!(taken.audio.is_some(), made.audio.is_some());
    }
    // Still where it was; then seeks from the states taken in, from either side.
    same(&mut v, &s[0], 300, "after taking it in");
    follow(&mut v, &s[0], 20, "after taking it in");
    for (to, side) in [(length - 5, 0u8), (3, 0), (length / 2, 1), (2 * KEYFRAME_EVERY + 1, 1), (replay.round_starts()[1] + 9, 0)] {
        let what = format!("a seek to tick {to} from a state taken in, side {side}");
        v.set_view(side);
        let sought = v.sought();
        v.seek(to);
        assert!(v.sought() - sought < KEYFRAME_EVERY as u64, "{what}: it played {} ticks", v.sought() - sought);
        same(&mut v, &s[side as usize], to, &what);
        follow(&mut v, &s[side as usize], 40, &what);
    }
    assert_eq!(v.diverged(), None);
}

/// An index made on threads, the battle's on one (a silent viewer,
/// `Viewer::index_battle`) and each of the viewer's sounds on one of its
/// own (`ConsoleSound::play`), wired as a host wires them, is the one a
/// viewer that makes its own sound makes (`Viewer::index_part`), state for
/// state: the same ticks, battle, HUDs and how the session stood, and each
/// sound the same (the samples it makes over the two seconds
/// after, sample for sample, sounding in most). Taken in, a seek from one of
/// its states lands where playing straight gets, the picture and the sound
/// after it included, from either console.
#[test]
fn an_index_made_on_threads_is_the_one_made_on_one() {
    let content = saito_match::testing::exe6_content();
    let (replay, ticks) = recorded(&content, "exe6", 7);
    let length = ticks as u32;
    let mut one = viewer(&content, &replay, 0);
    let mut made = Vec::new();
    loop {
        let part = one.index_part(KEYFRAME_EVERY);
        let whole = part.whole();
        made.push(part);
        if whole {
            break;
        }
    }
    let (send, parts) = std::sync::mpsc::channel();
    let sounds = ConsoleSound::all(audio(&content));
    let (on, of) = (&content, &replay);
    std::thread::scope(|scope| {
        // (Each sound's thread hands its parts to the next's; the last sends them on whole.)
        let (to_left, mut gets) = std::sync::mpsc::sync_channel::<BattlePart>(2);
        for (k, mut sound) in sounds.into_iter().enumerate() {
            let (to_next, next_gets) = std::sync::mpsc::sync_channel::<BattlePart>(2);
            let from = std::mem::replace(&mut gets, next_gets);
            let send = send.clone();
            scope.spawn(move || {
                for mut part in from {
                    sound.play(&mut part);
                    if k + 1 == SOUNDS {
                        send.send(part.into_part()).unwrap();
                    } else {
                        to_next.send(part).unwrap();
                    }
                }
            });
        }
        drop((send, gets));
        scope.spawn(move || {
            let renderer = graphics(on, 0x001F).renderer(Enhancements::NONE, None);
            let mut silent = Viewer::with(on, of, Some(1), renderer, None, None).unwrap();
            // (Parts of another length than the other's, from the other side: the states are the same.)
            loop {
                let part = silent.index_battle(KEYFRAME_EVERY / 2 + 7);
                let whole = part.whole();
                to_left.send(part).unwrap();
                if whole {
                    break;
                }
            }
        });
    });
    let threaded: Vec<IndexPart> = parts.into_iter().collect();
    assert_eq!(threaded.last().map(|p| (p.reached, p.whole)), Some((length, true)));
    fn states(parts: &[IndexPart]) -> Vec<(u32, &State)> {
        parts.iter().flat_map(|p| &p.states).map(|s| (s.tick, s)).collect()
    }
    let (by_three, by_one) = (states(&threaded), states(&made));
    assert_eq!(by_three.iter().map(|s| s.0).collect::<Vec<_>>(), by_one.iter().map(|s| s.0).collect::<Vec<_>>());
    let after = |sound: &BattleAudio| {
        let (mut sound, mut out) = (sound.clone(), Vec::new());
        for _ in 0..2 * FRAME_RATE as usize {
            sound.tick(&mut out);
        }
        out
    };
    let mut sounding = 0;
    for (&(tick, t), &(_, m)) in by_three.iter().zip(&by_one) {
        assert!(seen_from_0(t) == seen_from_0(m), "the battle at tick {tick}");
        assert_eq!(format!("{:?}", t.huds), format!("{:?}", m.huds), "the HUDs at tick {tick}");
        assert_eq!((&t.stopped, t.finished, t.result), (&m.stopped, m.finished, m.result), "the session at tick {tick}");
        let (ts, ms) = (t.audio.as_ref().expect("a sound"), m.audio.as_ref().expect("a sound"));
        for side in 0..SOUNDS {
            let heard = after(&ts[side]);
            assert!(heard == after(&ms[side]), "sound {side} at tick {tick}");
            sounding += heard.iter().any(|s| s[0] != 0.0) as usize;
        }
    }
    assert!(sounding > by_three.len(), "the sound sounds in most states ({sounding} of {})", SOUNDS * by_three.len());
    // Taken in: seeks from its states.
    let s = [straight(&content, &replay, 0), straight(&content, &replay, 1)];
    let mut v = viewer(&content, &replay, 0);
    for part in threaded {
        v.take_index(part);
    }
    assert_eq!((v.indexed(), v.kept()), (length, by_one.len() + 1));
    for (to, side) in [(length - 5, 0u8), (KEYFRAME_EVERY + 3, 1), (replay.round_starts()[1] + 9, 0), (length / 2, 1)] {
        let what = format!("a seek to tick {to} from a state made on threads, side {side}");
        v.set_view(side);
        let sought = v.sought();
        v.seek(to);
        assert!(v.sought() - sought < KEYFRAME_EVERY as u64, "{what}: it played {} ticks", v.sought() - sought);
        same(&mut v, &s[side as usize], to, &what);
        follow(&mut v, &s[side as usize], 40, &what);
    }
    assert_eq!(v.diverged(), None);
}

/// The sound follows the speed as a tape's does: at half speed every
/// sample comes twice, at double and four times every two and four come as
/// their mean, so the host gets as much sound a second at any speed; and a
/// seek leaves none of what was made before it.
#[test]
fn the_sound_follows_the_speed() {
    let content = saito_match::testing::exe6_content();
    let (replay, _) = recorded(&content, "exe6", 7);
    let s = straight(&content, &replay, 0);
    // (Somewhere the set sounds, for 20 ticks: at half speed they are under
    // the second of sound a viewer keeps for its host.)
    let from = (1..s.sounds.len() - 20).find(|&t| s.sounds[t..t + 20].iter().flatten().filter(|x| x[0] != 0.0).count() > 2000).expect("20 ticks of sound") as u32;
    let made: Vec<[f32; 2]> = s.sounds[from as usize + 1..from as usize + 21].concat();
    for speed in Speed::ALL {
        let mut v = viewer(&content, &replay, 0);
        v.seek(from);
        v.set_speed(speed);
        let mut heard = Vec::new();
        for _ in 0..20 {
            assert!(v.step_forward());
        }
        v.take_samples(&mut heard);
        let want: Vec<[f32; 2]> = match speed {
            Speed::Normal => made.clone(),
            Speed::Half => made.iter().flat_map(|&x| [x, x]).collect(),
            Speed::Double | Speed::Quadruple => {
                let n = if speed == Speed::Double { 2 } else { 4 };
                made.chunks_exact(n).map(|g| [g.iter().map(|x| x[0]).sum::<f32>() / n as f32, g.iter().map(|x| x[1]).sum::<f32>() / n as f32]).collect()
            }
        };
        assert!(heard == want, "{speed:?}: {} samples for {}", heard.len(), want.len());
        // (As much sound a second: 20 ticks' at the speed.)
        let a_second = heard.len() as f64 * speed.factor() / made.len() as f64;
        assert!((a_second - 1.0).abs() < 0.01, "{speed:?}: {a_second}");
        // A seek drops what the host hasn't taken.
        assert!(v.step_forward());
        v.seek(from);
        heard.clear();
        v.take_samples(&mut heard);
        assert!(heard.is_empty(), "{speed:?}");
    }
}

/// A replay of a match whose host answered the pause holds the START a
/// player pressed in a fight, and playing it back reports the press again
/// (a player says so: `Player::take_pause_requests`). A viewer asks nobody:
/// it plays on through the press and keeps no request, playing, seeking
/// over it or indexing through it; its pause is its host's alone.
#[test]
fn a_recorded_start_asks_a_viewer_for_nothing() {
    use saito_battle::battle::{fight, mode};
    use saito_battle::input::keys;
    let content = saito_match::testing::exe6_content();
    // START held through the first three ticks of each round's fight.
    let (mut fought, mut pressed) = (0, Vec::new());
    let (replay, ticks) = crate::testing::recorded_with(&content, "exe6", 7, |b, tick| {
        let fighting = b.round.mode == mode::FIGHTING && b.fight.state == fight::FIGHTING;
        fought = if fighting { fought + 1 } else { 0 };
        if !(1..=3).contains(&fought) {
            return 0;
        }
        pressed.push(tick);
        keys::START
    });
    let length = ticks as u32;
    assert!(pressed.len() >= 6 && pressed.iter().all(|&t| replay.ticks[t as usize].inputs[0] & u32::from(keys::START) != 0), "{pressed:?}");
    // A player playing it straight is asked again, once a press.
    let driver = ReplayPlayer::new(&content, &replay, Some(0)).unwrap();
    let mut p = Player::with(graphics(&content, 0x001F).renderer(Enhancements::NONE, None), None, None, Box::new(driver));
    let mut asked = Vec::new();
    while p.tick(0) {
        match p.take_pause_requests() {
            [true, false] => asked.push(p.ticks() as u32 - 1),
            other => assert_eq!(other, [false; 2]),
        }
    }
    assert!(asked.len() >= 2 && asked.iter().all(|t| pressed.contains(t)), "asked on {asked:?} of the presses on {pressed:?}");
    // A viewer isn't: played through, sought over, indexed through.
    let s = straight(&content, &replay, 0);
    let mut v = viewer(&content, &replay, 0);
    while v.step_forward() {
        assert_eq!((v.session.pause_requests, v.paused()), ([false; 2], false), "tick {}", v.position());
    }
    same(&mut v, &s, length, "played through a recorded START");
    v.seek(asked[0] - 5);
    follow(&mut v, &s, 20, "through a recorded START");
    v.seek(0);
    v.seek(asked[1] + 10);
    assert_eq!(v.session.pause_requests, [false; 2]);
    same(&mut v, &s, asked[1] + 10, "sought over a recorded START");
    let mut v = viewer(&content, &replay, 0);
    while !v.index(100) {
        assert_eq!(v.session.pause_requests, [false; 2]);
    }
    // The clock plays through one too.
    v.seek(asked[0] - 2);
    let ran = v.advance(Duration::from_secs_f64(10.2 / FRAME_RATE));
    assert_eq!((ran, v.position(), v.paused(), v.session.pause_requests), (10, asked[0] + 8, false, [false; 2]));
}

/// A replay is made ready as any match is: its set (`replay::set_of`) is
/// preloaded, and the viewer the preload gives is the one opened outright,
/// at its start and wherever it is sought to.
#[test]
fn a_preloaded_viewer_is_the_viewer() {
    let content = saito_match::testing::exe6_content();
    let (replay, ticks) = recorded(&content, "exe6", 7);
    let set = crate::replay::set_of(&content, &replay).unwrap();
    let renderer = graphics(&content, 0x001F).renderer(Enhancements::NONE, None);
    let mut preload = crate::preload::Preload::with(renderer, None, None, &set, 1, (240, 160));
    while preload.step() {}
    assert_eq!(preload.stopped(), None);
    let mut v = preload.viewer(&replay, Some(1)).unwrap();
    let s = straight(&content, &replay, 1);
    assert_eq!((v.view(), v.length(), v.has_sound()), (1, ticks as u32, false));
    same(&mut v, &s, 0, "a preloaded viewer");
    v.seek(ticks as u32 / 2);
    for tick in ticks as u32 / 2..ticks as u32 / 2 + 30 {
        same(&mut v, &s, tick, "a preloaded viewer, sought");
        assert!(v.step_forward());
    }
    // (A replay of another game has no set on this content.)
    let five = saito_match::testing::exe5_content();
    assert!(matches!(crate::replay::set_of(&five, &replay), Err(Refused::OtherGame { .. })));
}

/// A legacy replay opened in lenient mode plays, seeks, and propagates divergence discovered
/// by an indexing viewer into the watched viewer via `IndexPart`.
#[test]
fn a_lenient_viewer_plays_legacy_replay_and_propagates_divergence() {
    let content = saito_match::testing::exe5_content();
    let (mut replay, ticks) = recorded(&content, "exe5", 7);
    replay.head.engine = "0.1.2".into();
    // Mutate a digest mid-replay so the background indexer hits a divergence.
    let mid = replay.ticks.iter().position(|t| t.digest.is_some()).unwrap();
    replay.ticks[mid].digest = replay.ticks[mid].digest.map(|d| d ^ 1);

    let renderer = || graphics(&content, 0x001F).renderer(Enhancements::NONE, None);
    let mut main_v = Viewer::with_compat(&content, &replay, Some(0), renderer(), None, None, Compat::Lenient).unwrap();
    assert_eq!((main_v.compat(), main_v.engine(), main_v.diverged()), (Compat::Lenient, "0.1.2", None));

    let mut indexer = Viewer::with_compat(&content, &replay, Some(0), renderer(), None, None, Compat::Lenient).unwrap();
    loop {
        let part = indexer.index_part(KEYFRAME_EVERY);
        let whole = part.whole();
        main_v.take_index(part);
        if whole {
            break;
        }
    }
    assert!(main_v.diverged().is_some(), "divergence discovered during indexing must propagate to main viewer");
    main_v.seek(ticks as u32 / 2);
    assert_eq!(main_v.position(), ticks as u32 / 2);
}

#[test]
fn viewer_updates_language_and_enhancements() {
    let content = saito_match::testing::exe6_content();
    let (replay, _) = recorded(&content, "exe6", 7);
    let g = graphics(&content, 0x001F);
    let mut v = Viewer::with(&content, &replay, Some(0), g.renderer(Enhancements::NONE, None), None, None).unwrap();
    assert_eq!(v.renderer().enhancements(), Enhancements::NONE);
    let font = saito_render::vfont::bundled_font(saito_render::vfont::Cut::of("zh-Hans")).clone();
    v.set_enhancements(Enhancements::ALL, Some(font));
    assert_eq!(v.renderer().enhancements(), Enhancements::ALL);
    v.set_language(&g);
    let mut buf = vec![0u32; 240 * 160];
    v.present(&mut buf, 240, 160);
}

fn live_viewer(content: &Arc<Content>, replay: &Replay) -> Viewer {
    let empty = Replay { ticks: Vec::new(), end: End::Open, ..replay.clone() };
    let renderer = graphics(content, 0x001F).renderer(Enhancements::NONE, None);
    let mut v = Viewer::with(content, &empty, Some(0), renderer, None, None).unwrap();
    v.set_live_mode(true);
    v
}

/// Live spectating pre-buffers up to `LIVE_BUFFER_BASE_TARGET`, absorbs network jitter
/// via low-water soft slowdown and proactive jitter floor growth, resumes at half-fill
/// after an underrun, skips periodic keyframes, and drains completely on `mark_live_ended`.
#[test]
fn live_jitter_buffer_prebuffers_adapts_and_drains_on_end() {
    let content = saito_match::testing::exe6_content();
    let (replay, _) = recorded(&content, "exe6", 7);
    let stream: Vec<saito_replay::Tick> = replay
        .ticks
        .iter()
        .take(400)
        .map(|t| saito_replay::Tick { set_ended: false, ..*t })
        .collect();
    let one_tick = time_of(1) + Duration::from_nanos(1);

    let mut v = live_viewer(&content, &replay);
    assert!(v.live_buffering());
    assert_eq!(v.live_target_ticks(), LIVE_BUFFER_BASE_TARGET);
    assert_eq!(v.live_catchup_margin(), LIVE_LOOKAHEAD_MARGIN + LIVE_BUFFER_BASE_TARGET);

    // Push less than lookahead + target: stays in pre-buffer and does not advance.
    let mut cursor = 0usize;
    let partial = (LIVE_LOOKAHEAD_MARGIN + LIVE_BUFFER_BASE_TARGET - 6) as usize;
    v.push_ticks(&stream[cursor..cursor + partial]);
    cursor += partial;
    assert_eq!(v.advance_live(one_tick), 0);
    assert!(v.live_buffering());
    assert_eq!(v.position(), 0);

    // Reaching lookahead + target exits pre-buffer and plays smoothly at 1.0x.
    v.push_ticks(&stream[cursor..cursor + 6]);
    cursor += 6;
    assert_eq!(v.advance_live(one_tick), 1);
    assert!(!v.live_buffering());
    assert_eq!(v.position(), 1);
    assert!((v.live_stats().rate - 1.0).abs() < 1e-6);

    // Sustained gap with zero new ticks engages low-water soft slowdown (< 1.0x)
    // and proactively raises target before hitting an underrun.
    let mut slowed = false;
    for _ in 0..45 {
        v.advance_live(one_tick);
        if v.live_stats().rate < 0.99 {
            slowed = true;
        }
    }
    assert!(slowed, "expected soft slowdown when buffer dips below cruise deadband");
    assert!(!v.live_buffering(), "still playing smoothly without stalling");
    assert!(
        v.live_target_ticks() > LIVE_BUFFER_BASE_TARGET,
        "expected proactive target bump from arrival gap, got {}",
        v.live_target_ticks()
    );

    // Drain remaining playable ticks until hitting underrun: re-buffers and bumps target.
    while !v.live_buffering() {
        v.advance_live(one_tick);
    }
    let stats = v.live_stats();
    assert_eq!(stats.underruns, 1);
    let bumped = stats.target;
    assert!(bumped >= LIVE_BUFFER_BASE_TARGET + LIVE_BUFFER_ADAPT_STEP);
    let resume_at = (bumped / 2).max(LIVE_BUFFER_MIN_RESUME);

    // Less than half-fill stays re-buffering so it doesn't micro-stutter.
    let small = (resume_at - 6) as usize;
    v.push_ticks(&stream[cursor..cursor + small]);
    cursor += small;
    assert_eq!(v.advance_live(one_tick), 0);
    assert!(v.live_buffering());

    // Reaching half-fill resumes promptly while soft slowdown rebuilds toward full target.
    v.push_ticks(&stream[cursor..cursor + 6]);
    cursor += 6;
    let first_resume = v.advance_live(one_tick) + v.advance_live(one_tick);
    assert!(first_resume >= 1, "expected immediate playback after half-fill resume");
    assert!(!v.live_buffering());
    assert!(v.live_stats().rate < 1.0, "expected soft slowdown after half-fill resume");

    // Marking the remote stream ended drains every remaining tick including lookahead.
    v.push_ticks(&stream[cursor..cursor + 10]);
    v.mark_live_ended();
    assert!(!v.live_buffering());
    while v.lag_ticks() > 0 {
        let ran = v.advance_live(one_tick);
        assert!(ran > 0, "must drain remaining ticks after mark_live_ended");
    }
    assert_eq!(v.lag_ticks(), 0);
}

/// Live catch-up lands at `live_catchup_margin()` (lookahead + target buffer), excess
/// lag engages gentle proportional speedup with hysteresis, and live mode skips
/// periodic seek keyframes to avoid unbounded memory/clone overhead.
#[test]
fn live_catchup_and_speedup_hysteresis_preserve_buffer() {
    let content = saito_match::testing::exe6_content();
    let (replay, _) = recorded(&content, "exe6", 7);
    let stream: Vec<saito_replay::Tick> = replay
        .ticks
        .iter()
        .take(500)
        .map(|t| saito_replay::Tick { set_ended: false, ..*t })
        .collect();
    let one_tick = time_of(1) + Duration::from_nanos(1);

    let mut v = live_viewer(&content, &replay);
    let mut cursor = 260usize;
    v.push_ticks(&stream[..cursor]);

    // Catch up silently toward `live_catchup_margin()` — must stop with full target cushion intact.
    let margin = v.live_catchup_margin();
    while v.catch_up_step(60, margin) {}
    assert_eq!(v.lag_ticks(), margin);
    assert_eq!(v.advance_live(one_tick), 1);
    assert!(!v.live_buffering());

    // Push a burst of excess ticks past `target + LIVE_SPEEDUP_ENTER_SLACK`, then keep a
    // normal 6-tick/100ms live stream arriving while gentle speedup drains the excess.
    v.push_ticks(&stream[cursor..cursor + 80]);
    cursor += 80;
    let pos_before = v.position();
    let mut ran_total = 0;
    for i in 0..80 {
        if i > 0 && i % 6 == 0 && cursor + 6 <= stream.len() {
            v.push_ticks(&stream[cursor..cursor + 6]);
            cursor += 6;
        }
        ran_total += v.advance_live(one_tick);
    }
    assert!(ran_total > 80 && v.position() == pos_before + ran_total, "expected gentle speedup > 80 ticks, got {ran_total}");
    assert!(v.live.speeding_up, "should still be draining until back within exit slack");

    // Once back inside `target + LIVE_SPEEDUP_EXIT_SLACK`, speedup turns off cleanly.
    while v.live.speeding_up {
        assert!(v.advance_live(one_tick) > 0);
    }
    let playable_ahead = v.length.saturating_sub(LIVE_LOOKAHEAD_MARGIN).saturating_sub(v.position());
    assert!(playable_ahead <= v.live_target_ticks() + LIVE_SPEEDUP_EXIT_SLACK);
    assert!(playable_ahead >= v.live_target_ticks());

    // Live mode passed KEYFRAME_EVERY (240) without allocating extra seek keyframes.
    assert!(v.position() > KEYFRAME_EVERY);
    assert_eq!(v.keyframes.len(), 1, "live spectate viewer must not keep periodic seek keyframes");
}

/// A held note and a short effect must produce the exact same samples as
/// standalone drivers, even when live playback adds or skips battle ticks.
#[test]
fn live_audio_follows_real_time_through_soft_pacing() {
    use saito_battle::sound::SoundId;
    let content = saito_match::testing::exe6_content();
    let (replay, _) = recorded(&content, "exe6", 7);
    let dt = time_of(1) + Duration::from_nanos(1);
    for fast in [false, true] {
        let mut v = live_viewer(&content, &replay);
        v.push_ticks(&replay.ticks[..if fast { 260 } else { 75 }]);
        // Skip the opening music, low-HP and intro cues, then play known test sounds.
        v.catch_up_step(20, 0);
        v.live.buffering = false;
        v.live.target = if fast { LIVE_BUFFER_BASE_TARGET } else { LIVE_BUFFER_MAX_TARGET };
        let mut reference = audio(&content);
        reference.handle(&[SoundCue::Music(SoundId(4)), SoundCue::Effect(SoundId(3))]);
        v.set_both(fast);
        // The other side's effects-only track stays silent in this interval.
        v.audio = Some(std::array::from_fn(|i| if i < 2 { reference.clone() } else { audio(&content) }));
        let mut ticks = 0;
        for frame in 0..42 {
            let (ran, played) = v.advance_live_frame(dt);
            ticks += ran;
            assert_eq!(played, 1);
            let mut expected = Vec::new();
            reference.tick(&mut expected);
            let mut actual = Vec::new();
            v.take_samples(&mut actual);
            assert!(actual == expected, "fast={fast}, frame={frame}");
            if frame == 10 || frame == 41 {
                assert!(actual.iter().any(|s| s[0] != 0.0));
            }
        }
        assert!(if fast { ticks > 42 } else { ticks < 42 }, "fast={fast} ticks={ticks}");
        v.set_paused(true);
        assert_eq!(v.advance_live_frame(dt), (0, 0));
        v.set_paused(false);
        assert_eq!(v.advance_live_frame(Duration::ZERO), (0, 0));
    }
}

/// Under dual-view audio mixing (`own_effects` / `sound_cues`), when both players are at low HP
/// their independent alarm timers fire on different ticks. The secondary console's low-HP beep
/// must be suppressed while the primary console is also at low HP, while still playing when only
/// the secondary player is at low HP (S-341).
#[test]
fn dual_view_suppresses_second_low_hp_alarm_only_when_both_sides_low() {
    use saito_battle::content::SoundRole;
    use saito_battle::sound::SoundId;

    let low_hp = SoundCue::Effect(SoundId(42));
    let other = SoundCue::Effect(SoundId(99));

    // When `suppress` is set (other side is also low HP), `mine`'s low-HP beep is dropped
    // even if `theirs` did not fire on the same tick, while unrelated effects still pass through.
    let mut out = Vec::new();
    own_effects(&[low_hp, other], &[], Some(low_hp), &mut out);
    assert_eq!(out, vec![other]);

    // When `suppress` is None (only this side is low HP), `mine`'s low-HP beep still plays.
    out.clear();
    own_effects(&[low_hp, other], &[], None, &mut out);
    assert_eq!(out, vec![low_hp, other]);

    // Verify `sound_cues` wires `player_low_hp` into `own_effects` against a live Battle.
    let content = saito_match::testing::exe6_content();
    let (replay, _) = recorded(&content, "exe6", 7);
    let mut v = viewer(&content, &replay, 0);
    assert!(v.step_forward());
    assert!(v.step_forward());
    let b = &mut v.session.battle;
    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    let alarm = SoundCue::from(b.roles().sound(SoundRole::LowHp));

    // Both players low HP, staggered counters so side 1 fires alone on this tick.
    b.objects.get_mut(p0).hp = 100;
    b.objects.get_mut(p1).hp = 100;
    b.consoles[0].low_hp_ticks = 0;
    b.consoles[1].low_hp_ticks = 44;
    b.paused = false;
    b.sound_for(1, SoundRole::LowHp);
    let mut cues = Vec::new();
    sound_cues(b, [None, None], 3, &mut cues);
    assert!(!cues.contains(&alarm), "side 1's low-HP beep must be suppressed while side 0 is also low HP");

    // Once side 0 recovers above 1/4 max HP, side 1's low-HP beep passes through again.
    b.objects.get_mut(p0).hp = b.objects.get(p0).max_hp;
    cues.clear();
    sound_cues(b, [None, None], 3, &mut cues);
    assert!(cues.contains(&alarm), "side 1's low-HP beep must play when side 0 is not low HP");
}

#[test]
fn oss_viewer_rewind_keeps_later_round_openings_silent() {
    crate::ds_voices::set_oss_enabled(true);
    let content = saito_match::testing::oss_content();
    // OSS requires at least 100 HP, so the one-HP short set is invalid.
    let mut m = saito_match::pick::live(&content, "oss", 11, None).unwrap();
    let stage = saito_match::link_stage(&content, "oss", "comp").unwrap();
    for round in &mut m.rounds {
        round.stage = Some(stage);
    }
    let hp = saito_battle::content::PlayerFact::BaseHp.name();
    m.sides[1].set_fact(&content, hp, &[saito_battle::rules::Fact::Value(saito_content_api::Value::Int(100))]).unwrap();
    let sink = crate::testing::Shared::default();
    let mut session = Session::new(Box::new(crate::driver::LivePlayer::new(saito_match::Set::of(&content, &m, 11))));
    let info = Info::of(crate::replay::MatchKind::Offline, 0);
    session.record(crate::replay::Recorder::new(Box::new(sink.clone()), &content, &m, &info).unwrap()).unwrap();
    while session.step(crate::testing::short_set::shooter(&session.battle, 0, session.ticks as u32)) {
        assert!(session.ticks < 10000);
    }
    let replay = Replay::read(&sink.bytes()).unwrap();
    let second = replay.round_starts()[1];
    // Only the two Navis' opening clips make a sound in this mix.
    let mut bank = crate::testing::bank(&content);
    Arc::make_mut(&mut bank).songs.clear();
    let mut sound = BattleAudio::new(bank, saito_audio::Songs::numbers(content.assets.sounds.len()));
    let wave = sdat::Wave { samples: vec![14000; 1024], sample_rate: 12000, looped: false, loop_start: 0, loop_end: 1024 };
    let clips = (0x1C8..=0x1CB).chain(0x1FE..=0x201)
        .map(|id| (id, sdat::VoiceClip { volume: 127, steps: vec![sdat::VoiceStep { wave: 0, delay_samples: 0 }] }))
        .collect();
    sound.set_voice_bank(Some(Arc::new(sdat::VoiceBank { waves: vec![wave], clips })));
    let renderer = graphics(&content, 0x001F).renderer(Enhancements::NONE, None);
    let mut v = Viewer::with(&content, &replay, Some(0), renderer, None, Some(sound)).unwrap();
    for (from, live) in [(0, false), (second, false), (second, false), (0, false), (second, true)] {
        v.seek(from);
        v.set_live_mode(live);
        let mut samples = [Vec::new(), Vec::new()];
        for _ in 0..350 {
            assert!(v.step_forward());
            for (side, out) in samples.iter_mut().enumerate() {
                v.take_samples_of(side as u8, out);
            }
        }
        for (side, out) in samples.iter().enumerate() {
            assert!(!out.is_empty());
            assert_eq!(out.iter().flatten().any(|v| v.abs() > 0.01), from == 0 || live, "from {from}, side {side}, live={live}");
        }
    }
}
