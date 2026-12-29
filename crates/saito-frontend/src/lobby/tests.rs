use super::testing::{agree, load, pair, run, started};
use super::*;
use saito_match::ruleset::Name as RulesetName;
use crate::connection::Quality;
use saito_match::{Picks, TRIPLE_BATTLE};

fn side(content: &Arc<Content>, seed: u32) -> Side {
    Side::picked(content, content.game(), &mut Picks::new(seed)).unwrap()
}

/// A side of another navi than the game's own, with its own folder.
fn elecman(content: &Arc<Content>) -> Side {
    let elecman = saito_match::ids::navi(content, "exe6", "elecman").unwrap();
    let mut other = side(content, 5);
    other.set_navi(content, elecman).unwrap();
    other.set_level(content, Some(10)).unwrap();
    // (A link navi has no Crosses.)
    other.set_fact(content, "crosses", &[]).unwrap();
    assert_eq!(saito_match::check::check_side_alone(content, "exe6", &other), Vec::<String>::new());
    other
}

/// EXE6's settings of a set first to `wins`, under an open ruleset that
/// holds nothing back: the random sides and Link Navis these tests bring
/// may hold both versions' Crosses or non-MegaMan navis.
fn settings(wins: u8) -> Settings {
    Settings::new("exe6", wins, Ruleset::open(RulesetName::Theirs))
}

/// A new EXE6 build of `version`: one version's things alone, so it plays
/// under Standard.
fn built(content: &Arc<Content>, version: &str) -> Side {
    saito_match::build::Builds::of(content, "exe6").unwrap().new_build(content, version).unwrap()
}

/// EXE6's rulesets.
fn rulesets() -> Arc<Rulesets> {
    saito_match::testing::rulesets("exe6")
}

/// EXE6's Standard ruleset: everything allowed, one version per build.
fn standard() -> Ruleset {
    rulesets().first().clone()
}

/// `s` with its setups open.
fn open(s: Settings) -> Settings {
    Settings { open_setups: true, ..s }
}

/// Why a lobby failed.
fn failed(lobby: &mut Lobby, now: Instant) -> Failure {
    match lobby.poll(now) {
        Status::Failed(failure) => failure.clone(),
        _ => panic!("the lobby hasn't failed"),
    }
}

/// Peers whose content's hashes differ, each waiting on it, neither fail: each takes nothing of the other's
/// lobby and tells its host the other's hash, nothing on the wire but what each says always. The one that
/// takes the other's content agrees with it; a refusal ends both, as other content always did.
#[test]
fn peers_wait_on_each_others_content() {
    let content = saito_match::testing::exe6_content();
    let s = settings(TRIPLE_BATTLE);
    let now = Instant::now();
    let fresh = || {
        let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 1), side(&content, 2)]);
        for l in lobbies.iter_mut() {
            l.wait_on_content(true);
        }
        // (The joiner's content says another hash: another revision of the game's.)
        lobbies[1].compat.content = ContentHash(lobbies[1].compat.content.0 ^ 1);
        lobbies
    };
    let mut lobbies = fresh();
    run(&mut lobbies, now, 10, &mut |_, _| {});
    let [mine, theirs] = [lobbies[0].compat.content, lobbies[1].compat.content];
    assert!(matches!(lobbies[0].poll(now), Status::Pending) && matches!(lobbies[1].poll(now), Status::Pending), "nobody fails, nothing is agreed");
    assert_eq!((lobbies[0].their_content(), lobbies[1].their_content()), (Some(theirs), Some(mine)));
    assert!(!lobbies[0].their_present() && !lobbies[1].their_present(), "nothing of the other's lobby is taken");
    // The joiner takes the host's content (here, as it is): both agree once both are ready.
    let rulesets = saito_match::testing::rulesets("exe6");
    lobbies[1].replace_content(&content, rulesets, side(&content, 2));
    assert!(!lobbies[1].ready(), "a player isn't ready on content they weren't ready on");
    lobbies[1].set_ready(true);
    run(&mut lobbies, now, 20, &mut |_, _| {});
    assert_eq!((lobbies[0].their_content(), lobbies[1].their_content()), (None, None));
    assert!(matches!(lobbies[0].poll(now), Status::Loading(_)) && matches!(lobbies[1].poll(now), Status::Loading(_)), "agreed");
    // A refusal for the content: both fail, as with other content always.
    let mut lobbies = fresh();
    run(&mut lobbies, now, 4, &mut |_, _| {});
    lobbies[1].refuse_content("the other side's content can't be had");
    run(&mut lobbies, now, 4, &mut |_, _| {});
    let [h, j] = [0, 1].map(|i| failed(&mut lobbies[i], now));
    assert_eq!(j.reason, Reason::DifferentContent);
    assert!(h.reason == Reason::DifferentContent && h.detail.contains("can't be had"), "{h:?}");
}

/// Peers whose background pools differ (their content's hash the same), each waiting on content, neither
/// fail: each takes nothing of the other's lobby and tells its host the other's pool. A host that took every
/// game's newest content and changed nothing waits for the other, and isn't told that pool again; the other,
/// its game loaded again on the newest content, plays the same pool, and the two agree. A host that couldn't
/// have something refuses for it once the pools still differ, both sides told the content differs and why.
#[test]
fn peers_wait_on_each_others_backgrounds() {
    let content = saito_match::testing::exe6_content();
    let s = settings(TRIPLE_BATTLE);
    let now = Instant::now();
    let fresh = || {
        let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 1), side(&content, 2)]);
        for l in lobbies.iter_mut() {
            l.wait_on_content(true);
        }
        // (The joiner's pool is another: another game's revision of its content.)
        lobbies[1].compat.backgrounds ^= 1;
        lobbies
    };
    let mut lobbies = fresh();
    run(&mut lobbies, now, 10, &mut |_, _| {});
    let [mine, theirs] = [lobbies[0].compat.backgrounds, lobbies[1].compat.backgrounds];
    assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)), "nobody fails, nothing is agreed");
    assert_eq!((lobbies[0].their_backgrounds(), lobbies[1].their_backgrounds()), (Some(theirs), Some(mine)));
    assert_eq!((lobbies[0].their_content(), lobbies[1].their_content()), (None, None));
    assert!(!lobbies[0].their_present() && !lobbies[1].their_present(), "nothing of the other's lobby is taken");
    // The host has every game's newest content already: nothing changes, and it waits for the joiner.
    lobbies[0].updated_backgrounds(theirs, None);
    run(&mut lobbies, now, 10, &mut |_, _| {});
    assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)), "the host waits, refusing nobody");
    assert_eq!((lobbies[0].their_backgrounds(), lobbies[1].their_backgrounds()), (None, Some(mine)));
    // The joiner takes it: its game, loaded again on it, plays the host's pool; both agree once both are ready.
    lobbies[1].replace_content(&content, rulesets(), side(&content, 2));
    lobbies[1].updated_backgrounds(mine, None);
    assert!(!lobbies[1].ready(), "a player isn't ready on content they weren't ready on");
    lobbies[1].set_ready(true);
    run(&mut lobbies, now, 20, &mut |_, _| {});
    assert_eq!((lobbies[0].their_backgrounds(), lobbies[1].their_backgrounds()), (None, None));
    assert!(matches!(lobbies[0].poll(now), Status::Loading(_)) && matches!(lobbies[1].poll(now), Status::Loading(_)), "agreed");
    // A pool of theirs that changes, and still differs, is told again: their content was taken anew.
    let mut lobbies = fresh();
    run(&mut lobbies, now, 4, &mut |_, _| {});
    lobbies[0].updated_backgrounds(theirs, None);
    lobbies[1].compat.backgrounds ^= 2;
    lobbies[1].change(true);
    run(&mut lobbies, now, 4, &mut |_, _| {});
    assert_eq!(lobbies[0].their_backgrounds(), Some(lobbies[1].compat.backgrounds));
    // A host that couldn't have something: refused for it, both sides told.
    let mut lobbies = fresh();
    run(&mut lobbies, now, 4, &mut |_, _| {});
    lobbies[1].updated_backgrounds(mine, Some("exe5's newest content couldn't be downloaded (no connection)".into()));
    lobbies[0].change(true);
    run(&mut lobbies, now, 4, &mut |_, _| {});
    let [h, j] = [0, 1].map(|i| failed(&mut lobbies[i], now));
    assert!(j.reason == Reason::DifferentContent && j.detail.starts_with("can't play: the other side has other backgrounds"), "{j:?}");
    assert!(j.detail.ends_with("this side couldn't take every game's newest content: exe5's newest content couldn't be downloaded (no connection)"), "{j:?}");
    assert!(h.reason == Reason::DifferentContent && h.detail.starts_with("the other side refused: can't play:") && h.detail.contains("exe5's newest"), "{h:?}");
}

/// Each player's name goes to the other, cut to its length and without
/// control characters, and the agreement holds both by side; a name
/// changes nobody's readiness.
#[test]
fn names_go_to_the_other_player() {
    let content = saito_match::testing::exe6_content();
    let now = Instant::now();
    let s = settings(TRIPLE_BATTLE);
    let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 3), side(&content, 4)]);
    assert!(!lobbies[0].their_present());
    lobbies[0].set_name("  Lan\u{7}\u{1b}[31m ");
    lobbies[1].set_name("Chaud Blaze, of Officials");
    lobbies[1].set_ready(false);
    run(&mut lobbies, now, 3, &mut |_, _| {});
    assert!(lobbies[0].their_present() && lobbies[1].their_present());
    assert_eq!(lobbies[1].their_name(), Some("Lan[31m"));
    assert_eq!(lobbies[0].their_name(), Some("Chaud Blaze, of"));
    assert!(lobbies[0].ready(), "a name changes no readiness");
    lobbies[1].set_ready(true);
    run(&mut lobbies, now, 20, &mut |_, _| {});
    load(&mut lobbies, now);
    let names: Vec<[String; 2]> = lobbies.iter_mut().map(|l| started(l, now).names).collect();
    assert_eq!(names[0], ["Lan[31m".to_string(), "Chaud Blaze, of".to_string()]);
    assert_eq!(names[1], names[0]);
    assert_eq!(player_name("\u{0}\u{0}"), "");
}

/// Builds are private: until the Reveal, what a peer sends is the same
/// whatever build its player brings (its Hello but for the commitment),
/// and changing the build says nothing. The Reveal then brings the
/// side, and nothing sent at any point holds a build's name: a side has
/// none.
#[test]
fn nothing_of_a_build_crosses_before_the_reveal() {
    let content = saito_match::testing::exe6_content();
    let now = Instant::now();
    let s = settings(TRIPLE_BATTLE);
    // The host's datagrams by kind, with one build and with another (a
    // different navi, a different folder), everything else the same.
    let said = |host: Side| -> [Vec<Vec<u8>>; 6] {
        let mut lobbies = pair(&content, [s.clone(), s.clone()], [host, side(&content, 4)]);
        lobbies[0].set_name("Lan");
        let mut out: [Vec<Vec<u8>>; 6] = Default::default();
        run(&mut lobbies, now, 20, &mut |from, d| {
            if from == 0 {
                out[d[0] as usize].push(d.clone());
            }
        });
        assert!(matches!(lobbies[0].poll(now), Status::Loading(_)));
        out
    };
    let megaman = side(&content, 3);
    let (a, b) = (said(megaman.clone()), said(elecman(&content)));
    assert!(!a[Kind::Lobby as usize].is_empty() && !a[Kind::Hello as usize].is_empty() && !a[Kind::Reveal as usize].is_empty());
    assert_eq!(a[Kind::Lobby as usize], b[Kind::Lobby as usize], "the lobby's messages say nothing of the build");
    // (A Hello ends with its commitment, 32 bytes, which is of the
    // Reveal: of the nonce and the side.)
    let open = |hellos: &[Vec<u8>]| -> Vec<Vec<u8>> { hellos.iter().map(|h| h[..h.len() - 32].to_vec()).collect() };
    assert_eq!(open(&a[Kind::Hello as usize]), open(&b[Kind::Hello as usize]));
    assert_ne!(a[Kind::Hello as usize], b[Kind::Hello as usize]);
    assert_ne!(a[Kind::Reveal as usize], b[Kind::Reveal as usize], "the Reveal brings the side");
    // Nothing before the Reveal names a navi, in either.
    for d in a[Kind::Lobby as usize].iter().chain(&a[Kind::Hello as usize]).chain(&b[Kind::Lobby as usize]).chain(&b[Kind::Hello as usize]) {
        let text = String::from_utf8_lossy(d);
        assert!(!text.contains("megaman") && !text.contains("elecman"), "{text}");
    }
    // A player who isn't ready changes their build: nothing is said (the
    // same revision, the same message). One who is ready is no longer,
    // which is all the other sees; the other's own mark stays.
    let mut lobbies = pair(&content, [s.clone(), s.clone()], [megaman, side(&content, 4)]);
    lobbies[0].set_ready(false);
    run(&mut lobbies, now, 3, &mut |_, _| {});
    let before = lobbies[0].lobby_datagram(now);
    lobbies[0].set_side(elecman(&content));
    assert_eq!(lobbies[0].lobby_datagram(now), before);
    lobbies[0].set_ready(true);
    lobbies[0].set_side(side(&content, 9));
    run(&mut lobbies, now, 3, &mut |_, _| {});
    assert!(!lobbies[0].ready() && !lobbies[1].their_ready(), "a new build clears its player's ready");
    assert!(lobbies[1].ready() && lobbies[0].their_ready(), "and not the other's");
    // The side revealed is the one brought last.
    lobbies[0].set_side(elecman(&content));
    lobbies[0].set_ready(true);
    run(&mut lobbies, now, 20, &mut |_, _| {});
    load(&mut lobbies, now);
    for l in &mut lobbies {
        let a = started(l, now);
        assert_eq!(saito_match::ids::local(&content.defs.navi(a.m.sides[0].navi(&content)).key), "elecman");
    }
}

/// Settings go by name and read back, open setups and the ruleset with
/// them (a preset, a player's own with what it holds back by name, one
/// version per build or mixed), and what the set is first to (one
/// round's wins, a triple battle's, four's); ones this content can't
/// play are refused with why.
#[test]
fn settings_go_by_name() {
    let content = saito_match::testing::exe6_content();
    let r = rulesets();
    let read = |s: &Settings| Settings::from_bytes(&content, &r, &s.to_bytes(&content));
    let m = saito_match::pick::live(&content, "exe6", 9, None).unwrap();
    let s = Settings::of_match(&m, standard());
    assert_eq!(read(&s).unwrap(), s);
    let shown = open(s.clone());
    assert_eq!(read(&shown).unwrap(), shown);
    assert_ne!(shown.hash(&content), s.hash(&content), "what both commit to says whether setups are open");
    // Every preset reads back, and both commit to which.
    let mut hashes = std::collections::BTreeSet::new();
    for preset in &r.presets {
        let with = Settings { ruleset: preset.clone(), ..s.clone() };
        assert_eq!(read(&with).unwrap(), with);
        hashes.insert(with.hash(&content));
    }
    assert_eq!(hashes.len(), r.presets.len());
    // A player's own, holding back a chip and a card by their names: its
    // name stays with the player, and the other side holds it as theirs.
    let mut own = Ruleset::open(RulesetName::Own("Tournament".into()));
    own.one_per_build = true;
    own.set_allowed("folder", &saito_match::ruleset::Item::of(saito_match::ids::chip(&content, "exe6", "bass").unwrap().0), false);
    own.set_allowed("patch_cards", &saito_match::ruleset::Item::of(saito_match::ids::entry(&content, "exe6", saito_match::facts::PATCH_CARDS, "starman").unwrap().0), false);
    let owned = Settings { ruleset: own.clone(), ..s.clone() };
    let theirs = read(&owned).unwrap();
    assert_eq!(theirs.ruleset.name, RulesetName::Theirs);
    assert!(theirs.ruleset.same_rules(&own));
    assert_eq!(Settings { ruleset: own.clone(), ..theirs.clone() }, owned);
    assert_eq!(theirs.hash(&content), owned.hash(&content), "both commit to the same");
    let bytes = owned.to_bytes(&content);
    let text = String::from_utf8_lossy(&bytes);
    assert!(!text.contains("Tournament"), "the name doesn't travel: {text}");
    assert!(text.contains("bass") && text.contains("starman"), "by name: {text}");
    // (A player's own whose rules are a preset's is that preset there.)
    let mut like_standard = standard();
    like_standard.name = RulesetName::Own("Mine".into());
    assert_eq!(read(&Settings { ruleset: like_standard, ..s.clone() }).unwrap().ruleset, standard());
    let blank = settings(3);
    assert_eq!(read(&blank).unwrap(), blank);
    assert_eq!(settings(1).rounds, vec![RoundSettings::default()]);
    for (wins, rounds) in [(1, 1), (TRIPLE_BATTLE, 3), (4, 7), (saito_match::MAX_FIRST_TO, 19)] {
        let set = settings(wins);
        assert_eq!((set.first_to(), set.rounds.len()), (wins, rounds));
        let back = read(&set).unwrap();
        assert_eq!((back.first_to(), &back), (wins, &set));
    }
    let mut other = s.clone();
    other.game = "exe5".into();
    assert!(read(&other).unwrap_err().contains("no stage"));
    // (Open builds, no custom screen time limit, and the ruleset as
    // written: one per build, nothing held back, for all or by key.)
    let ruleset = |w: &mut Writer| {
        w.put(&false);
        w.put(&0u16);
        w.put(&true);
        w.uvarint(0);
        w.uvarint(0);
    };
    let mut bytes = Vec::new();
    let mut w = Writer(&mut bytes);
    w.put(&"exe6".to_string());
    ruleset(&mut w);
    w.put(&false);
    w.put(&1u8);
    w.put(&"no-such-stage".to_string());
    w.put(&String::new());
    assert_eq!(Settings::from_bytes(&content, &r, &bytes).unwrap_err(), "round 1: no stage no-such-stage in exe6");
    // A ruleset of a category or an item the game hasn't is refused.
    let mut bytes = Vec::new();
    let mut w = Writer(&mut bytes);
    w.put(&"exe6".to_string());
    w.put(&false);
    w.put(&0u16);
    w.put(&false);
    w.uvarint(1);
    w.put(&"folder".to_string());
    w.uvarint(1);
    w.put(&"no-such-chip".to_string());
    w.uvarint(0);
    w.put(&false);
    w.put(&1u8);
    w.put(&String::new());
    w.put(&String::new());
    assert!(Settings::from_bytes(&content, &r, &bytes).unwrap_err().contains("no-such-chip"));
    // (What the set is first to is the byte after the game, open
    // setups, the custom screen time limit, the ruleset and the pool's
    // switch.)
    let first_to = 1 + "exe6".len() + 1 + 1 + 1 + 1 + 1 + 1;
    assert_eq!(blank.to_bytes(&content)[first_to], 3);
    for wins in [0, saito_match::MAX_FIRST_TO + 1] {
        let mut none = blank.to_bytes(&content);
        none[first_to] = wins;
        assert_eq!(Settings::from_bytes(&content, &r, &none).unwrap_err(), format!("first to {wins}: a set is first to 1 to 10"));
    }
    // The custom screen's time limit: a new lobby's 60 seconds, each of
    // the others and none read back, and both commit to it; one a match
    // can't have is refused.
    assert_eq!(blank.custom_screen_time, Some(saito_match::DEFAULT_CUSTOM_SCREEN_TIME));
    assert_eq!(s.custom_screen_time, None, "a match that states none");
    for time in saito_match::CUSTOM_SCREEN_TIMES.map(Some).into_iter().chain([None]) {
        let timed = Settings { custom_screen_time: time, ..blank.clone() };
        assert_eq!(read(&timed).unwrap(), timed);
        assert_eq!(timed.hash(&content) == blank.hash(&content), time == blank.custom_screen_time, "{time:?}");
    }
    let mut odd = blank.to_bytes(&content);
    odd[1 + "exe6".len() + 1] = 50;
    assert_eq!(Settings::from_bytes(&content, &r, &odd).unwrap_err(), "custom screen time 50: a match's is 30, 45, 60, 90, 120 seconds, or none");
    // Backgrounds from the pool, one round on another game's: both read back, and both commit to the pick.
    let pool = Settings { backgrounds: BackgroundPick::Pool, ..blank.clone() };
    assert_eq!(read(&pool).unwrap(), pool);
    assert_ne!(pool.hash(&content), blank.hash(&content));
    let own = Settings { backgrounds: BackgroundPick::GamePool, ..blank.clone() };
    assert_eq!(read(&own).unwrap(), own);
    assert_ne!(own.hash(&content), pool.hash(&content));
    let mut foreign = pool.clone();
    foreign.rounds[1].background = Some("exe4:acdc-area".into());
    assert_eq!(read(&foreign).unwrap(), foreign);
    foreign.rounds[1].background = Some("exe4:nowhere".into());
    assert_eq!(read(&foreign).unwrap_err(), "round 2: no background exe4:nowhere in the background pool");
}

/// EXE5's partners' programs held back for one navi's partners go by the navi's name and the program's, and the
/// other side holds the same rules.
#[test]
fn bans_by_navi_go_by_name() {
    let content = saito_match::testing::exe5_content();
    let r = Rulesets::of(&content, "exe5").unwrap();
    let ids = saito_match::ids::entry(&content, "exe5", "partycust_programs", "p-btlpk2").unwrap().0;
    let protoman = saito_match::ids::navi(&content, "exe5", "protoman").unwrap().0;
    let mut own = r.preset("masters_5ds_mixed").unwrap().clone();
    own.name = RulesetName::Own("Masters".into());
    own.set_allowed_for(r.category("party.programs").unwrap(), protoman, &saito_match::ruleset::Item::of(ids), false);
    let m = saito_match::pick::live(&content, "exe5", 9, None).unwrap();
    let owned = Settings { ruleset: own.clone(), ..Settings::of_match(&m, r.presets[0].clone()) };
    let bytes = owned.to_bytes(&content);
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("protoman") && text.contains("p-btlpk2"), "by name: {text}");
    let theirs = Settings::from_bytes(&content, &r, &bytes).unwrap();
    assert!(theirs.ruleset.same_rules(&own) && theirs.hash(&content) == owned.hash(&content));
    assert!(!theirs.ruleset.allows_for("party.programs", protoman, &saito_match::ruleset::Item::of(ids)));
}

/// With the backgrounds from the pool, both peers draw each round's from it alike, by the seed from both
/// nonces: the same match, other games' backgrounds among its rounds', and the same set.
#[test]
fn peers_draw_the_same_pool_backgrounds() {
    let content = saito_match::testing::exe6_content();
    let mut games = std::collections::BTreeSet::new();
    for rounds in [5, 7] {
        let s = Settings { backgrounds: BackgroundPick::Pool, ..settings(rounds) };
        let [h, j] = agree(&content, &s, [side(&content, 3), side(&content, 4)]);
        assert_eq!((h.seed, &h.m), (j.seed, &j.m));
        assert_eq!(format!("{:?}", h.set.first()), format!("{:?}", j.set.first()));
        for p in h.m.places(&content, h.seed).unwrap() {
            assert!(content.pool_backgrounds().contains(&p.background));
            games.insert(content.background_of(p.background).unwrap().0.to_string());
        }
    }
    assert!(games.len() > 1, "other games' among them: {games:?}");
}

/// Two peers agree each kind of arena alike (every part from the seed;
/// a stage alone; a background alone; a random match's three, stated;
/// five of every kind; one round; a set first to 4's seven), each
/// player's side on their side,
/// every place stated as the seed picks those left, the seed from both
/// nonces; the set both start is the same.
#[test]
fn peers_agree_each_arena() {
    let content = saito_match::testing::exe6_content();
    let m = saito_match::pick::live(&content, "exe6", 9, None).unwrap();
    let stage = RoundSettings { stage: m.rounds[0].stage, background: None };
    let background = RoundSettings { stage: None, background: m.rounds[1].background.clone() };
    let five = vec![RoundSettings::default(), stage.clone(), background.clone(), m.rounds[2].clone(), RoundSettings::default()];
    let seven = vec![RoundSettings::default(); saito_match::rounds_for(4)];
    for rounds in [vec![RoundSettings::default(); saito_match::rounds_for(TRIPLE_BATTLE)], vec![stage], vec![background], m.rounds.clone(), five, seven] {
        let s = Settings { rounds: rounds.clone(), ..settings(1) };
        let sides = [side(&content, 3), side(&content, 4)];
        let [h, j] = agree(&content, &s, sides.clone());
        assert_eq!((h.side, j.side), (0, 1));
        assert_eq!(h.seed, j.seed);
        assert_eq!((&h.m, &h.sides), (&j.m, &j.sides));
        assert_eq!(h.sides, sides);
        assert_eq!((h.m.rounds.len(), h.m.first_to()), (rounds.len(), s.first_to()));
        for (stated, asked) in h.m.rounds.iter().zip(&rounds) {
            assert!(stated.stage.is_some() && stated.background.is_some());
            assert!(asked.stage.is_none() || asked.stage == stated.stage);
            assert!(asked.background.is_none() || asked.background == stated.background);
        }
        assert_eq!(format!("{:?}", h.set.first()), format!("{:?}", j.set.first()));
    }
}

/// The custom screen's time limit is the match's: the host's change is
/// both lobbies', and the match both agree, its replay's match and its
/// rounds have it (in ticks, the round's setup's).
#[test]
fn the_custom_screen_time_is_the_matchs() {
    let content = saito_match::testing::exe6_content();
    let now = Instant::now();
    let mut lobbies = pair(&content, [settings(1), settings(1)], [built(&content, "gregar"), built(&content, "falzar")]);
    assert!(lobbies[0].set_custom_screen_time(Some(90)));
    run(&mut lobbies, now, 4, &mut |_, _| {});
    assert_eq!([0, 1].map(|i| lobbies[i].settings().custom_screen_time), [Some(90); 2]);
    for time in [Some(90), None] {
        let s = Settings { custom_screen_time: time, ..settings(1) };
        for a in agree(&content, &s, [built(&content, "gregar"), built(&content, "falzar")]) {
            assert_eq!(a.m.custom_screen_time, time);
            assert_eq!(a.set.first().custom_screen_limit, time.map(|t| t * 60));
        }
    }
}

/// A host's lobby starts on the settings it is made with (what its
/// player set while waiting for the other: the user, "the host should be
/// able to change settings before the joiner joins"), and the joiner
/// takes them whole as it comes in.
#[test]
fn the_joiner_takes_what_the_host_set_before_it_came() {
    let content = saito_match::testing::exe6_content();
    let now = Instant::now();
    let set = Settings { open_setups: true, custom_screen_time: None, ruleset: standard(), ..settings(4) };
    let mut lobbies = pair(&content, [set.clone(), settings(1)], [built(&content, "gregar"), built(&content, "falzar")]);
    run(&mut lobbies, now, 4, &mut |_, _| {});
    assert_eq!([lobbies[0].settings().clone(), lobbies[1].settings().clone()], [set.clone(), set]);
}

/// The settings are the match's and the host's alone: a joiner coming
/// into the lobby takes the host's; the host changes First to, open
/// setups, the custom screen's time limit and the ruleset, and the
/// joiner's lobby shows the same, both ready marks cleared; the joiner
/// changes none of them, and settings a joiner's peer says it changed
/// anyway (a peer that breaks the protocol) are the host's to ignore,
/// the joiner taking the host's back; and what both then ready on is
/// what is agreed, the ruleset and open setups reaching both hosts
/// with the agreement.
#[test]
fn the_settings_are_the_hosts() {
    let content = saito_match::testing::exe6_content();
    let now = Instant::now();
    let both = |lobbies: &[Lobby; 2]| -> [Settings; 2] { [lobbies[0].settings().clone(), lobbies[1].settings().clone()] };
    let marks = |lobbies: &[Lobby; 2]| -> [bool; 4] { [lobbies[0].ready(), lobbies[1].ready(), lobbies[0].their_ready(), lobbies[1].their_ready()] };
    // The joiner last played single battles; the host's lobby is a
    // triple battle. The joiner's shows the host's once it hears it,
    // and its player isn't ready for settings they hadn't seen.
    let mut lobbies = pair(&content, [settings(TRIPLE_BATTLE), settings(1)], [built(&content, "gregar"), built(&content, "falzar")]);
    run(&mut lobbies, now, 4, &mut |_, _| {});
    assert_eq!(both(&lobbies), [settings(TRIPLE_BATTLE), settings(TRIPLE_BATTLE)]);
    assert_eq!(marks(&lobbies), [true, false, false, true], "the joiner readied on other settings");
    assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)));
    // The joiner readies; before the host has heard it, the host makes
    // it a single battle: both show that, and both marks are clear.
    lobbies[1].set_ready(true);
    assert!(lobbies[0].set_first_to(1));
    assert!(!marks(&lobbies)[0], "the player who changes them isn't ready for them yet");
    run(&mut lobbies, now, 4, &mut |_, _| {});
    assert_eq!(both(&lobbies), [settings(1), settings(1)]);
    assert_eq!(marks(&lobbies), [false; 4]);
    // The joiner changes nothing: not First to, open setups, the time
    // limit or the ruleset, nor all of them at once.
    lobbies[1].set_ready(true);
    assert!(!lobbies[1].set_first_to(TRIPLE_BATTLE));
    assert!(!lobbies[1].set_open_setups(true));
    assert!(!lobbies[1].set_custom_screen_time(None));
    assert!(!lobbies[1].set_ruleset(rulesets().preset("masters_mixed").unwrap().clone()));
    assert!(!lobbies[1].propose(open(settings(TRIPLE_BATTLE))));
    assert_eq!(both(&lobbies), [settings(1), settings(1)]);
    run(&mut lobbies, now, 4, &mut |_, _| {});
    assert_eq!(both(&lobbies), [settings(1), settings(1)]);
    assert_eq!(marks(&lobbies), [false, true, true, false], "the joiner's mark stands");
    // A joiner's peer that says it changed them anyway, of a stamp
    // above the host's: the host keeps its own and isn't taken for
    // ready on them, and the joiner takes the host's back.
    lobbies[1].put(open(settings(TRIPLE_BATTLE)));
    lobbies[1].set_ready(true);
    lobbies[0].set_ready(true);
    run(&mut lobbies, now, 6, &mut |_, _| {});
    assert_eq!(both(&lobbies), [settings(1), settings(1)]);
    assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)));
    assert_eq!(marks(&lobbies), [true, false, false, true], "the joiner isn't ready for the host's");
    // Both ready; the host opens the setups as the agreement is under
    // way: it is taken back, both show open setups, both marks are
    // clear again.
    lobbies[1].set_ready(true);
    for from in [0, 1, 0] {
        let _ = lobbies[from].poll(now);
        for d in lobbies[from].outgoing() {
            lobbies[1 - from].receive(now, &d);
        }
    }
    assert!(lobbies[0].set_open_setups(true));
    run(&mut lobbies, now, 6, &mut |_, _| {});
    let shown = open(settings(1));
    assert_eq!(both(&lobbies), [shown.clone(), shown.clone()]);
    assert_eq!(marks(&lobbies), [false; 4]);
    assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)));
    // The host picks the game's first preset, then each in turn: both
    // show it, and both marks are clear.
    assert!(lobbies[0].set_ruleset(standard()));
    run(&mut lobbies, now, 6, &mut |_, _| {});
    assert_eq!(both(&lobbies)[1].ruleset.name, RulesetName::Preset("masters".into()), "the host's ruleset");
    for preset in rulesets().presets.iter().rev() {
        // (Under one version's preset the other's build can't be ready.)
        lobbies[0].set_ready(true);
        lobbies[1].set_ready(true);
        assert!(lobbies[0].set_ruleset(preset.clone()));
        run(&mut lobbies, now, 6, &mut |_, _| {});
        let with = Settings { ruleset: preset.clone(), ..both(&lobbies)[0].clone() };
        assert_eq!(both(&lobbies), [with.clone(), with], "{:?}", preset.name);
        assert_eq!(marks(&lobbies), [false; 4], "{:?}", preset.name);
        assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)));
    }
    lobbies[0].set_ruleset(settings(1).ruleset);
    lobbies[0].set_first_to(TRIPLE_BATTLE);
    run(&mut lobbies, now, 6, &mut |_, _| {});
    let agreed = open(settings(TRIPLE_BATTLE));
    assert_eq!(both(&lobbies), [agreed.clone(), agreed.clone()]);
    // One ready isn't an agreement; both are, on what both show.
    lobbies[0].set_ready(true);
    run(&mut lobbies, now, 6, &mut |_, _| {});
    assert_eq!(marks(&lobbies), [true, false, false, true]);
    assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)));
    lobbies[1].set_ready(true);
    run(&mut lobbies, now, 20, &mut |_, _| {});
    load(&mut lobbies, now);
    for l in &mut lobbies {
        let a = started(l, now);
        assert_eq!(a.settings, agreed);
        assert!(a.open_setups() && a.m.first_to() == TRIPLE_BATTLE);
    }
}

/// In each of the three games, a ruleset that allows no patch cards (the
/// No patch cards preset) refuses a build that holds any, each card a
/// problem of its own at its entry, where before such a build was
/// played without them; the same builds play under Standard as they
/// are, cards and all; and without their cards they play under it.
#[test]
fn in_each_game_a_ruleset_allowing_no_patch_cards_refuses_a_build_with_cards() {
    use saito_battle::rules::Fact;
    use saito_content_api::{Registry, Value};
    use saito_match::Wrong;
    use saito_match::facts::PATCH_CARDS;
    use saito_match::testing::{exe4_content, exe5_content, exe6_content, patch_cards};
    for (content, game, versions, card) in [
        (exe4_content(), "exe4", ["redsun", "bluemoon"], "017-custom2"),
        (exe5_content(), "exe5", ["protoman", "colonel"], "quaker"),
        (exe6_content(), "exe6", ["gregar", "falzar"], "canodumb"),
    ] {
        let rulesets = saito_match::testing::rulesets(game);
        let builds = saito_match::build::Builds::of(&content, game).unwrap();
        let card = saito_match::ids::entry(&content, game, PATCH_CARDS, card).unwrap();
        let with = versions.map(|version| {
            let mut side = builds.new_build(&content, version).unwrap();
            // (EXE4's list holds a card with the slot it is in.)
            let cards = if game == "exe4" {
                vec![Fact::Record(vec![("card", Fact::Value(Value::Def(Registry::Entry, card.0))), ("slot", Fact::Value(Value::Int(0)))])]
            } else {
                patch_cards(&content, game, saito_match::ids::name_of(&content, Registry::Entry, card.0).unwrap())
            };
            side.set_fact(&content, PATCH_CARDS, &cards).unwrap();
            side
        });
        let bare = with.each_ref().map(|side| side.without_patch_cards(&content));
        let none = Settings::new(game, 1, rulesets.preset("senior").unwrap().clone());
        let standard = Settings::new(game, 1, rulesets.first().clone());
        for side in &with {
            let problems = none.checked(&content, &rulesets, side).problems;
            assert_eq!(problems.len(), 1, "{game}");
            assert_eq!((&problems[0].what, problems[0].field.as_deref(), problems[0].entry), (&Wrong::NotAllowed { registry: Registry::Entry, item: saito_match::ruleset::Item::of(card.0), entries: vec![0] }, Some(PATCH_CARDS), Some(0)), "{game}");
        }
        // In the lobby: neither can ready, and nothing is agreed.
        let now = Instant::now();
        let mut lobbies = pair(&content, [none.clone(), none.clone()], with.clone());
        assert!(lobbies.iter().all(|l| !l.ready() && l.problems().len() == 1), "{game}");
        run(&mut lobbies, now, 6, &mut |_, _| {});
        assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)), "{game}");
        // Under Standard they are played as they are; without their cards, under none too.
        let [as_they_are, _] = agree(&content, &standard, with.clone());
        assert_eq!((&as_they_are.sides, &as_they_are.m.sides), (&with, &with), "{game}");
        let [bare_none, _] = agree(&content, &none, bare.clone());
        assert_eq!(bare_none.sides, bare, "{game}");
    }
}

/// A build is checked under the agreed ruleset. One that holds a chip the
/// host's ruleset doesn't allow can be readied under Standard; when the
/// host picks that ruleset, the joiner's lobby adopts it and checks its
/// own build again: it has a problem, typed (the chip isn't allowed, at
/// its first entry), and its player can't be ready until the host picks
/// another; the check is a build's, the one a build screen asks. A build
/// of two versions' things is refused under one version per build and
/// played under Mixed. A program that readies and reveals a refused
/// build anyway is refused: the other is told their build breaks a rule,
/// and it is told its own does, each with the problem. And a ruleset
/// agreed reaches both with the match, the builds as they are.
#[test]
fn a_build_holding_what_the_ruleset_bans_cant_be_played() {
    use saito_content_api::Registry;
    use saito_match::Wrong;
    let content = saito_match::testing::exe6_content();
    let now = Instant::now();
    let r = rulesets();
    // The joiner's build holds a Spreader at its fourth entry, which the
    // host's (a new save's folder) doesn't; the host's own ruleset holds it
    // back.
    let mut joiner = built(&content, "falzar");
    let held = content.defs.chip_by_key("spreadr1").unwrap();
    let first = 3;
    let mut folder = joiner.folder(&content);
    folder.chips[first] = Some(saito_battle::custom::FolderChip::new(held, content.chip(held).codes[0]));
    joiner.set_folder(&content, &folder).unwrap();
    assert!(Checked::under(&content, "exe6", &joiner, &r, &standard()).ready());
    let mut no_chip = Ruleset::open(RulesetName::Own("No chip".into()));
    no_chip.one_per_build = true;
    no_chip.set_allowed("folder", &saito_match::ruleset::Item::of(held.0), false);
    let banned = Wrong::NotAllowed { registry: Registry::Chip, item: saito_match::ruleset::Item::of(held.0), entries: vec![first] };
    let whats = |problems: &[Problem]| -> Vec<Wrong> { problems.iter().map(|p| p.what.clone()).collect() };
    let under = Settings { ruleset: no_chip.clone(), ..settings(1) };
    assert_eq!(under.checked(&content, &r, &joiner).problems, Checked::under(&content, "exe6", &joiner, &r, &no_chip).problems);
    assert_eq!(whats(&under.checked(&content, &r, &joiner).problems), [banned.clone()]);
    assert_eq!(under.checked(&content, &r, &joiner).problems[0].entry, Some(first));

    // In the lobby: both ready under Standard; the host picks its own.
    let standard_one = Settings { ruleset: standard(), ..settings(1) };
    let mut lobbies = pair(&content, [standard_one.clone(), standard_one.clone()], [built(&content, "gregar"), joiner.clone()]);
    assert!(lobbies[1].problems().is_empty() && lobbies[1].ready());
    assert!(lobbies[0].set_ruleset(no_chip.clone()));
    run(&mut lobbies, now, 6, &mut |_, _| {});
    // (The joiner holds the host's ruleset without its name: theirs.)
    let held_there = under.clone();
    assert_eq!(lobbies[1].settings().ruleset.name, RulesetName::Theirs, "the host's name for it doesn't travel");
    assert!(lobbies[1].settings().ruleset.same_rules(&no_chip) && !lobbies[1].ready());
    assert_eq!(Settings { ruleset: no_chip.clone(), ..lobbies[1].settings().clone() }, held_there);
    assert_eq!(lobbies[0].settings().ruleset.name, no_chip.name, "the host keeps its own name for it");
    assert_eq!(whats(lobbies[1].problems()), [banned.clone()]);
    assert_eq!(lobbies[1].problems()[0].side, Some(0), "this player's own");
    assert_eq!(lobbies[1].side(), &joiner, "nothing is taken out of it");
    // It can't be ready so; the host can, and nothing is agreed.
    assert!(!lobbies[1].set_ready(true) && !lobbies[1].ready());
    assert!(lobbies[0].set_ready(true));
    run(&mut lobbies, now, 6, &mut |_, _| {});
    assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)) && !lobbies[0].their_ready());

    // A build of two versions' things: two of Falzar's Crosses with
    // three of Gregar's. Refused under Standard (one per build), played
    // under Mixed.
    let crosses = r.category("crosses").unwrap();
    let gregar = r.group_items(crosses, r.group("gregar").unwrap());
    let falzar = r.group_items(crosses, r.group("falzar").unwrap());
    let mut mixed = saito_match::build::Builds::of(&content, "exe6").unwrap().new_build(&content, "gregar").unwrap();
    let forms: Vec<saito_battle::rules::Fact> =
        gregar[..3].iter().chain(&falzar[..2]).map(|h| saito_battle::rules::Fact::Value(saito_content_api::Value::Def(Registry::Form, h.def))).collect();
    mixed.set_fact(&content, "crosses", &forms).unwrap();
    lobbies[1].set_side(mixed.clone());
    assert!(lobbies[0].set_ruleset(standard()));
    run(&mut lobbies, now, 6, &mut |_, _| {});
    // (Every thing it holds of either version: none is taken for the build's own.)
    let held: std::collections::BTreeSet<_> = match whats(lobbies[1].problems()).as_slice() {
        [Wrong::Mixed { groups, items }] if *groups == ["gregar", "falzar"] => items.iter().cloned().collect(),
        other => panic!("{other:?}"),
    };
    assert!(gregar[..3].iter().chain(&falzar[..2]).all(|h| held.contains(&(Registry::Form, h.clone()))), "{held:?}");
    assert!(lobbies[0].set_ruleset(r.preset("masters_mixed").unwrap().clone()));
    run(&mut lobbies, now, 6, &mut |_, _| {});
    assert!(lobbies[1].problems().is_empty());

    // The host picks Standard again and the joiner brings its first
    // build: both ready, and the ruleset is agreed with the match.
    assert!(lobbies[0].set_ruleset(standard()));
    assert!(lobbies[0].set_open_setups(true));
    lobbies[1].set_side(joiner.clone());
    run(&mut lobbies, now, 6, &mut |_, _| {});
    assert!(lobbies[0].set_ready(true) && lobbies[1].set_ready(true));
    run(&mut lobbies, now, 20, &mut |_, _| {});
    load(&mut lobbies, now);
    for l in &mut lobbies {
        let a = started(l, now);
        assert_eq!(a.settings, open(standard_one.clone()));
        assert!(a.open_setups() && a.sides[1] == joiner);
    }

    // A program that doesn't hold its own player to the check: under the
    // ruleset, the host's peer readies all the same with the build it
    // holds back.
    let mut lobbies = pair(&content, [under.clone(), under.clone()], [joiner.clone(), built(&content, "gregar")]);
    assert!(!lobbies[0].ready());
    (lobbies[0].ready, lobbies[0].changed) = (true, true);
    lobbies[0].revision += 1;
    run(&mut lobbies, now, 20, &mut |_, _| {});
    let [h, j] = [0, 1].map(|i| failed(&mut lobbies[i], now));
    let Reason::TheirBuild { problems } = &j.reason else { panic!("{j:?}") };
    assert_eq!(whats(problems), [banned.clone()]);
    assert!(j.detail.starts_with("can't play: the other player's side breaks the rules: "), "{j:?}");
    let Reason::YourBuild { problems } = &h.reason else { panic!("{h:?}") };
    assert_eq!(whats(problems), [banned]);
    assert!(h.detail.starts_with("the other side refused: can't play: the other player's side breaks the rules: "), "{h:?}");
}

/// A Reveal that isn't what its peer committed to is refused, a
/// tampered nonce or a tampered side alike: the other peer stops saying
/// so, and the tampered one hears it.
#[test]
fn a_tampered_reveal_is_refused() {
    let content = saito_match::testing::exe6_content();
    let s = settings(TRIPLE_BATTLE);
    // (The joiner's Reveal: its kind, the two revisions it is of, then
    // the nonce, then its side.)
    for (what, at) in [("nonce", 3usize), ("side", 14)] {
        let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 3), side(&content, 4)]);
        run(&mut lobbies, Instant::now(), 20, &mut |from, d| {
            if from == 1 && d[0] == Kind::Reveal as u8 {
                d[at] ^= 1;
            }
        });
        let host = failed(&mut lobbies[0], Instant::now());
        assert_eq!((host.reason, host.detail.as_str()), (Reason::Protocol, "can't play: the other side's Reveal doesn't match its commitment"), "{what}");
        let join = failed(&mut lobbies[1], Instant::now());
        assert_eq!((join.reason, join.detail.as_str()), (Reason::Protocol, "the other side refused: can't play: the other side's Reveal doesn't match its commitment"), "{what}");
    }
}

/// A Reveal of an agreement that was taken back, which comes late, is
/// not the next agreement's: it is left, and the two agree when the
/// next one's comes.
#[test]
fn a_reveal_of_an_agreement_taken_back_is_left() {
    let content = saito_match::testing::exe6_content();
    let now = Instant::now();
    let s = settings(TRIPLE_BATTLE);
    let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 3), side(&content, 4)]);
    // Both commit and reveal; no Reveal arrives (the joiner's first is
    // kept, on its way).
    let mut late = None;
    run(&mut lobbies, now, 6, &mut |from, d| {
        if d[0] == Kind::Reveal as u8 {
            if from == 1 && late.is_none() {
                late = Some(d.clone());
            }
            d.clear();
        }
    });
    let late = late.expect("the joiner revealed");
    assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)));
    // The host's player takes their ready back and gives it again; the
    // old Reveal comes then, and is what the host has of the joiner's
    // when the two have committed again (the joiner's new one is still
    // on its way): it is left, and nobody is refused.
    lobbies[0].set_ready(false);
    lobbies[0].set_ready(true);
    lobbies[0].receive(now, &late);
    run(&mut lobbies, now, 6, &mut |from, d| {
        if from == 1 && d[0] == Kind::Reveal as u8 {
            assert_ne!(*d, late, "a new agreement, a new Reveal");
            d.clear();
        }
    });
    assert!(matches!(lobbies[0].poll(now), Status::Pending), "the host hasn't the joiner's new Reveal");
    assert!(matches!(lobbies[1].poll(now), Status::Loading(_)), "the joiner has the host's");
    // The new one comes (the host says its part again, and the joiner
    // answers it).
    let now = now + RESEND;
    run(&mut lobbies, now, 20, &mut |_, _| {});
    load(&mut lobbies, now);
    let [h, j] = [started(&mut lobbies[0], now), started(&mut lobbies[1], now)];
    assert_eq!((h.seed, &h.m), (j.seed, &j.m));
}

/// One player takes their ready back just as the match is agreed: the
/// other's peer, which has their Reveal and took the match for agreed,
/// was loading it, and goes back to the lobby with them, not ready.
/// Both ready again: a new agreement, which both load and start.
#[test]
fn a_match_only_one_peer_agreed_goes_back_to_the_lobby() {
    let content = saito_match::testing::exe6_content();
    let now = Instant::now();
    let s = settings(TRIPLE_BATTLE);
    let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 3), side(&content, 4)]);
    // The host's Reveal doesn't arrive: the host has the joiner's, and
    // is loading; the joiner still waits for the host's.
    run(&mut lobbies, now, 6, &mut |from, d| {
        if from == 0 && d[0] == Kind::Reveal as u8 {
            d.clear();
        }
    });
    let Status::Loading(first) = lobbies[0].poll(now) else { panic!("the host has the joiner's Reveal") };
    let first = first.seed;
    assert!(matches!(lobbies[1].poll(now), Status::Pending));
    lobbies[0].set_loading(0.5);
    // The joiner's player takes their ready back.
    lobbies[1].set_ready(false);
    run(&mut lobbies, now, 4, &mut |_, _| {});
    assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)), "both are back in the lobby");
    assert_eq!((lobbies[0].ready(), lobbies[1].their_ready(), lobbies[0].loading()), (false, false, 0.0));
    // Both ready again: agreed anew (another seed: the Reveals of the
    // first were spent), loaded, started.
    lobbies[0].set_ready(true);
    lobbies[1].set_ready(true);
    run(&mut lobbies, now, 20, &mut |_, _| {});
    load(&mut lobbies, now);
    let [h, j] = [started(&mut lobbies[0], now), started(&mut lobbies[1], now)];
    assert_eq!((h.seed, &h.m), (j.seed, &j.m));
    assert_ne!(h.seed, first);
}

/// Peers of the same minor version play whatever their patch numbers;
/// another minor or major version can't.
#[test]
fn patch_releases_play_together() {
    assert_eq!(netplay_line("0.7.3"), "0.7");
    assert_eq!(netplay_line("1.2.0-rc.1"), "1.2");
    assert_eq!(netplay_line("1.2"), "1.2");
    assert_eq!(netplay_line("0.19.0-canary.42"), "0.19-canary");
    assert!(is_canary_version("0.19.0-canary.42"));
    assert!(!is_canary_version("0.19.0"));
    assert!(!is_canary_version("0.19.0-rc.1"));
    let content = saito_match::testing::exe6_content();
    let at = |engine: &str, role| Compat { engine: engine.into(), ..Compat::new(&content, role) };
    assert_eq!(at("0.7.0", Role::Host).mismatch(&at("0.7.5", Role::Join)), None);
    assert_eq!(at("0.19.0-canary.1", Role::Host).mismatch(&at("0.19.0-canary.2", Role::Join)), None);
    assert_eq!(
        at("0.19.0", Role::Host).mismatch(&at("0.19.0-canary.1", Role::Join)).expect("stable vs canary").reason,
        Reason::DifferentVersion
    );
    for other in ["0.8.0", "1.7.0", "0.6.9"] {
        let failure = at("0.7.0", Role::Host).mismatch(&at(other, Role::Join)).expect(other);
        assert_eq!(failure.reason, Reason::DifferentVersion, "{other}");
    }
}

/// Peers that can't play together stop, each with a reason its host can
/// say: another protocol or engine (the program's version), another
/// game, other content, a build that breaks a rule; one nobody answers
/// gives up after the timeout, having said its part every RESEND.
#[test]
fn peers_that_cant_play_say_why() {
    let content = saito_match::testing::exe6_content();
    let s = settings(TRIPLE_BATTLE);
    let now = Instant::now();
    // (Each failed: the joiner, who hears the host first, refuses, and
    // the host hears it.)
    let cant = |change: &dyn Fn(&mut [Lobby; 2])| -> [Failure; 2] {
        let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 3), side(&content, 4)]);
        change(&mut lobbies);
        run(&mut lobbies, now, 4, &mut |_, _| {});
        [0, 1].map(|i| failed(&mut lobbies[i], now))
    };
    let v = protocol::VERSION;
    let [h, j] = cant(&|l| l[1].compat.protocol += 1);
    assert_eq!((j.reason, j.detail), (Reason::DifferentVersion, format!("can't play: the other side speaks netplay protocol {v}, this one {}", v + 1)));
    assert_eq!((h.reason, h.detail), (Reason::DifferentVersion, format!("the other side refused, speaking netplay protocol {} (this one speaks {v})", v + 1)));
    let [h, j] = cant(&|l| l[1].compat.engine = "0.0.0".into());
    assert_eq!((j.reason, j.detail), (Reason::DifferentVersion, format!("can't play: the other side runs saito {ENGINE}, this one 0.0.0: both must run 0.0.x")));
    assert_eq!((h.reason, h.detail), (Reason::DifferentVersion, format!("the other side refused: can't play: the other side runs saito {ENGINE}, this one 0.0.0: both must run 0.0.x")));
    // Another game: each is told the other's.
    let [h, j] = cant(&|l| l[1].compat.game = "exe5".into());
    assert_eq!((j.reason, j.detail.as_str()), (Reason::DifferentGame { theirs: "exe6".into() }, "can't play: the other side plays exe6, this one exe5: a match is of one game"));
    assert_eq!(h.reason, Reason::DifferentGame { theirs: "exe5".into() });
    let [h, j] = cant(&|l| l[1].compat.content = ContentHash(l[1].compat.content.0 ^ 1));
    assert!(j.reason == Reason::DifferentContent && j.detail.starts_with("can't play: the other side plays other content"), "{j:?}");
    assert!(h.reason == Reason::DifferentContent && h.detail.starts_with("the other side refused: can't play: the other side plays other content"), "{h:?}");
    // Another background pool (other content beside the game's: a round may be drawn on any game's).
    let [h, j] = cant(&|l| l[1].compat.backgrounds ^= 1);
    assert!(j.reason == Reason::DifferentContent && j.detail.starts_with("can't play: the other side has other backgrounds"), "{j:?}");
    assert!(h.reason == Reason::DifferentContent && h.detail.starts_with("the other side refused: can't play: the other side has other backgrounds"), "{h:?}");
    let [h, j] = cant(&|l| l[1].compat.role = Role::Host);
    assert_eq!((j.reason, j.detail.as_str()), (Reason::Protocol, "can't play: both sides host: one hosts and the other joins"));
    assert_eq!(h.reason, Reason::Protocol);
    // A build that breaks a rule (a side nothing was chosen for: its
    // folder is empty): its player can't be ready, and its peer says
    // what is wrong.
    let mut lobbies = pair(&content, [s.clone(), s.clone()], [Side::fresh(&content, "exe6").unwrap(), side(&content, 4)]);
    assert!(!lobbies[0].ready() && !lobbies[0].set_ready(true) && !lobbies[0].problems().is_empty());
    assert!(lobbies[1].ready() && lobbies[1].problems().is_empty());
    run(&mut lobbies, now, 6, &mut |_, _| {});
    assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)));
    // A program that readies it all the same makes no match of it: its
    // own peer stops, with what is wrong, and the other with it. (The
    // other's own refusal of such a build, typed on both sides:
    // `a_build_legal_only_by_its_cards_cant_be_played_without_them`.)
    (lobbies[0].ready, lobbies[0].changed) = (true, true);
    lobbies[0].revision += 1;
    run(&mut lobbies, now, 20, &mut |_, _| {});
    let [h, j] = [0, 1].map(|i| failed(&mut lobbies[i], now));
    assert!(matches!(&h.reason, Reason::YourBuild { problems } if !problems.is_empty()), "{h:?}");
    assert!(matches!(&j.reason, Reason::TheirBuild { .. } | Reason::Protocol), "{j:?}");
    // Nobody answers.
    let timeout = Duration::from_secs(10);
    let mut alone = Lobby::new(Role::Join, &content, rulesets(), s, side(&content, 3), 7, timeout);
    assert!(matches!(alone.poll(now), Status::Pending));
    assert!(matches!(alone.poll(now + RESEND / 2), Status::Pending));
    assert!(matches!(alone.poll(now + RESEND), Status::Pending));
    assert_eq!(alone.outgoing().len(), 2, "said at once, and again after RESEND");
    let none = failed(&mut alone, now + timeout);
    assert_eq!((none.reason, none.detail.as_str()), (Reason::NoAnswer, "no answer from the other side"));
    assert!(alone.outgoing().iter().all(|d| d[0] == Kind::Lobby as u8), "nobody is there to refuse");
}

/// A player who leaves says so: the other's lobby ends at once, told
/// they left, before the match is agreed, while it loads, while it is
/// played (or its result shown: the lobby carries the match) and back
/// in the lobby after it, alike.
#[test]
fn a_player_who_leaves_says_so() {
    let content = saito_match::testing::exe6_content();
    let now = Instant::now();
    let s = settings(TRIPLE_BATTLE);
    for stage in ["agreeing", "loading", "playing", "in the lobby again"] {
        let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 3), side(&content, 4)]);
        if stage == "agreeing" {
            lobbies[0].set_ready(false);
        }
        run(&mut lobbies, now, 20, &mut |_, _| {});
        assert_eq!(matches!(lobbies[1].poll(now), Status::Loading(_)), stage != "agreeing");
        if stage == "playing" || stage == "in the lobby again" {
            load(&mut lobbies, now);
            assert!(lobbies.iter_mut().all(|l| l.channel().is_some() && matches!(l.poll(now), Status::Playing)));
        }
        if stage == "in the lobby again" {
            assert!(lobbies[0].reopen() && lobbies[1].reopen());
            run(&mut lobbies, now, 2, &mut |_, _| {});
        }
        lobbies[1].leave();
        run(&mut lobbies, now, 1, &mut |_, _| {});
        assert_eq!(failed(&mut lobbies[1], now).reason, Reason::Left, "{stage}");
        let host = failed(&mut lobbies[0], now);
        assert_eq!((host.reason, host.detail.as_str()), (Reason::OpponentLeft, "the other side refused: this player left"), "{stage}");
    }
}

/// The two players of a match play another in the same lobby. Each
/// takes the started match's channel, once, and the lobby carries the
/// match's frames, each marked with the match's seed. Back in the lobby
/// after it (the match's channels cut off), the settings are as they
/// were and nobody is ready; what a peer said before the match, come
/// late, is older than what it says now. One brings another build; both
/// ready: a new match, of another seed, with that build, and a channel
/// of its own.
#[test]
fn a_lobby_goes_on_after_a_match() {
    let content = saito_match::testing::exe6_content();
    let now = Instant::now();
    let s = open(settings(1));
    let sides = [side(&content, 3), side(&content, 4)];
    let mut lobbies = pair(&content, [s.clone(), s.clone()], sides.clone());
    // (There is no lobby to go back to before a match, and no channel.)
    assert!(!lobbies[0].reopen() && lobbies[0].channel().is_none());
    // What the host's lobby says before the match: its last word is
    // kept, to come late.
    let mut before = None;
    run(&mut lobbies, now, 20, &mut |from, d| {
        if from == 0 && d[0] == Kind::Lobby as u8 {
            before = Some(d.clone());
        }
    });
    let before = before.expect("the host's lobby spoke");
    assert!(lobbies[0].channel().is_none() && !lobbies[0].reopen(), "not while it loads");
    load(&mut lobbies, now);
    let first = [0, 1].map(|i| started(&mut lobbies[i], now));
    assert_eq!(first[0].sides, sides);
    // The match's channel, once each; the lobby says it is played, and
    // carries its frames, which say whose match they are.
    let mut channels = lobbies.each_mut().map(|l| l.channel().expect("the match's channel"));
    assert!(lobbies.iter_mut().all(|l| l.channel().is_none() && matches!(l.poll(now), Status::Playing)));
    assert!(channels.iter().all(|c| c.outlives_match()));
    channels[0].send(b"a frame").unwrap();
    run(&mut lobbies, now, 1, &mut |from, d| {
        if d[0] == Kind::Frame as u8 {
            assert_eq!((from, match_frame(first[0].seed, d)), (0, Some(&b"a frame"[..])));
            assert_eq!(match_frame(first[0].seed ^ 1, d), None);
            assert_eq!(*d, frame_datagram(first[0].seed, b"a frame"));
        }
    });
    assert_eq!(channels[1].recv().unwrap(), Some(&b"a frame"[..]));
    assert_eq!(channels[1].recv().unwrap(), None);
    assert_eq!(channels[0].recv().unwrap(), None);
    // Back to the lobby, both: as it was, nobody ready.
    assert!(lobbies[0].reopen() && lobbies[1].reopen());
    assert!(!lobbies[0].reopen(), "once a match");
    // (What the host said before the match, ready, comes only now: it
    // is older than what it says now, and its mark isn't one.)
    lobbies[1].receive(now, &before);
    assert!(!lobbies[1].their_ready());
    // (A channel of the match before says nothing more, and hears
    // nothing.)
    channels[0].send(b"late").unwrap();
    lobbies[1].receive(now, &frame_datagram(first[0].seed, b"late"));
    run(&mut lobbies, now, 4, &mut |_, d| assert!(!d.ends_with(b"late"), "a channel of the match before says nothing more"));
    assert_eq!(channels[1].recv().unwrap(), None);
    assert!(lobbies.iter_mut().all(|l| matches!(l.poll(now), Status::Pending)));
    for l in &lobbies {
        assert_eq!((l.settings(), l.ready(), l.their_ready(), l.their_reopened()), (&s, false, false, false));
    }
    // The joiner brings another build; both ready: another match.
    let another = elecman(&content);
    lobbies[1].set_side(another.clone());
    for l in &mut lobbies {
        l.set_ready(true);
    }
    run(&mut lobbies, now, 20, &mut |_, _| {});
    load(&mut lobbies, now);
    let second = [0, 1].map(|i| started(&mut lobbies[i], now));
    assert_ne!(second[0].seed, first[0].seed, "another match, another seed");
    assert_eq!((second[0].seed, &second[0].m), (second[1].seed, &second[1].m));
    assert_eq!(second[0].sides, [sides[0].clone(), another]);
    assert!(second[0].open_setups() && second[0].settings == s);
    // Its channel is its own: the first match's hears none of it.
    let mut next = lobbies.each_mut().map(|l| l.channel().expect("the second match's channel"));
    next[1].send(b"a frame of the second").unwrap();
    run(&mut lobbies, now, 1, &mut |_, _| {});
    assert_eq!(next[0].recv().unwrap(), Some(&b"a frame of the second"[..]));
    assert_eq!(channels[0].recv().unwrap(), None);
}

/// One player is back in the lobby while the other still looks at the
/// result. The one in the lobby sees the other not ready, and isn't
/// disturbed by the match's frames the other's player goes on sending;
/// with its lobby's messages it says its own player's last frame again,
/// which the other's player has, until it hears the other's lobby. The
/// other's peer knows it is waited for, and takes nothing of the lobby
/// while its match is up; when it comes back it has the settings as
/// they were changed meanwhile and sees who is ready. A frame of the
/// match before, come late into the next match's loading, starts
/// nothing; one of the next match does.
#[test]
fn one_player_is_back_in_the_lobby_before_the_other() {
    let content = saito_match::testing::exe6_content();
    let mut now = Instant::now();
    let s = settings(TRIPLE_BATTLE);
    let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 3), side(&content, 4)]);
    run(&mut lobbies, now, 20, &mut |_, _| {});
    load(&mut lobbies, now);
    let first = started(&mut lobbies[0], now).seed;
    let [mut host, mut joiner] = lobbies.each_mut().map(|l| l.channel().expect("the match's channel"));
    // The match: frames each way. The host's player says its last, and
    // is dropped (its set is over); the host is back in the lobby.
    joiner.send(b"the joiner's frame").unwrap();
    host.send(b"the host's last frame").unwrap();
    run(&mut lobbies, now, 1, &mut |_, _| {});
    assert_eq!((host.recv().unwrap().map(<[u8]>::to_vec), joiner.recv().unwrap().map(<[u8]>::to_vec)), (Some(b"the joiner's frame".to_vec()), Some(b"the host's last frame".to_vec())));
    drop(host);
    assert!(lobbies[0].reopen());
    // The joiner's player goes on (its result is shown): its frames are
    // none of the host's lobby's. The host says its last frame again
    // with its lobby's messages, and the joiner's player has it.
    for _ in 0..3 {
        now += RESEND;
        joiner.send(b"the joiner's frame").unwrap();
        // (The joiner's peer says, with its player's frames, that it has
        // loaded, every RESEND through the match: it is heard on the
        // link even when its host ticks no player, its result shown.)
        let mut heard = 0;
        run(&mut lobbies, now, 1, &mut |from, d| heard += (from == 1 && d[0] == Kind::Loading as u8) as u32);
        assert_eq!(heard, 1);
        assert!(matches!(lobbies[0].poll(now), Status::Pending) && matches!(lobbies[1].poll(now), Status::Playing));
        assert!(!lobbies[0].their_ready() && !lobbies[0].their_reopened() && lobbies[1].their_reopened());
        let mut again = 0;
        while let Some(frame) = joiner.recv().unwrap() {
            assert_eq!(frame, b"the host's last frame");
            again += 1;
        }
        assert!(again >= 1, "the host's last frame, again");
    }
    // The host makes it first to 3 and readies, meanwhile: none of it
    // is the joiner's lobby's while its match is up.
    lobbies[0].set_first_to(3);
    lobbies[0].set_ready(true);
    run(&mut lobbies, now, 2, &mut |_, _| {});
    assert_eq!(lobbies[1].settings(), &s, "as the match was agreed");
    // The joiner comes back: the settings as they are now, the host
    // ready, itself not. The host, which hears its lobby, stops saying
    // the frame.
    drop(joiner);
    assert!(lobbies[1].reopen());
    assert!(!lobbies[1].their_ready(), "the host's mark was for the match that was played");
    run(&mut lobbies, now + RESEND, 4, &mut |_, _| {});
    assert_eq!((lobbies[1].settings(), lobbies[1].their_ready(), lobbies[1].ready(), lobbies[0].their_ready()), (&settings(3), true, false, false));
    now += 2 * RESEND;
    run(&mut lobbies, now, 2, &mut |from, d| assert!(!(from == 0 && d[0] == Kind::Frame as u8), "the joiner has ended the match: it needs no more of it"));
    // The next match is agreed; the host has loaded, and waits for the
    // joiner. A frame of the match before isn't the joiner starting.
    lobbies[1].set_ready(true);
    run(&mut lobbies, now, 20, &mut |_, _| {});
    let Status::Loading(a) = lobbies[0].poll(now) else { panic!("agreed again") };
    let second = a.seed;
    assert_ne!(second, first);
    lobbies[0].set_loaded();
    run(&mut lobbies, now, 2, &mut |_, _| {});
    lobbies[0].receive(now, &frame_datagram(first, b"late"));
    assert!(!lobbies[0].their_loaded() && matches!(lobbies[0].poll(now), Status::Loading(_)));
    // A frame of this match is: the joiner has started it. The match's
    // channel has that frame, and not the late one.
    lobbies[0].receive(now, &frame_datagram(second, b"first"));
    assert!(lobbies[0].their_loaded() && matches!(lobbies[0].poll(now), Status::Start(_)));
    let mut channel = lobbies[0].channel().expect("the second match's channel");
    assert_eq!(channel.recv().unwrap(), Some(&b"first"[..]));
    assert_eq!(channel.recv().unwrap(), None);
}

/// Once the match is agreed each host loads, and says how far it is:
/// the other sees it; the match starts on neither before both have
/// loaded, and on both once they have. A peer that never hears the
/// other say it has loaded starts on the other's first frame.
#[test]
fn the_match_starts_once_both_have_loaded() {
    let content = saito_match::testing::exe6_content();
    let now = Instant::now();
    let s = settings(TRIPLE_BATTLE);
    let loading = |lobbies: &mut [Lobby; 2]| -> [bool; 2] { [0, 1].map(|i| matches!(lobbies[i].poll(now), Status::Loading(_))) };
    let starts = |lobbies: &mut [Lobby; 2]| -> [bool; 2] { [0, 1].map(|i| matches!(lobbies[i].poll(now), Status::Start(_))) };
    let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 3), side(&content, 4)]);
    // (Before the match is agreed nothing is loaded, whatever is said.)
    lobbies[0].set_loaded();
    run(&mut lobbies, now, 20, &mut |_, _| {});
    assert_eq!(loading(&mut lobbies), [true, true]);
    assert_eq!((lobbies[0].loading(), lobbies[1].their_loading(), lobbies[1].their_loaded()), (0.0, 0.0, false));
    // Each says how far it is, and the other sees it.
    lobbies[0].set_loading(0.5);
    lobbies[1].set_loading(0.2);
    run(&mut lobbies, now, 2, &mut |_, _| {});
    assert!((lobbies[1].their_loading() - 0.5).abs() < 0.01 && (lobbies[0].their_loading() - 0.2).abs() < 0.01);
    assert!((lobbies[0].loading() - 0.5).abs() < 0.01);
    // The host has loaded; the joiner hasn't: neither starts.
    lobbies[0].set_loaded();
    run(&mut lobbies, now, 4, &mut |_, _| {});
    assert_eq!((lobbies[1].their_loading(), lobbies[1].their_loaded(), lobbies[0].their_loaded()), (1.0, true, false));
    assert_eq!((loading(&mut lobbies), starts(&mut lobbies)), ([true, true], [false, false]));
    // The joiner has: both start, on the same match.
    lobbies[1].set_loaded();
    run(&mut lobbies, now, 4, &mut |_, _| {});
    assert_eq!(starts(&mut lobbies), [true, true]);
    assert_eq!(started(&mut lobbies[0], now).m, started(&mut lobbies[1], now).m);

    // The same, but nothing the host says once it has loaded arrives:
    // the host starts on the joiner's word, the joiner on the host's
    // first frame.
    let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 3), side(&content, 4)]);
    run(&mut lobbies, now, 20, &mut |_, _| {});
    lobbies[0].set_loaded();
    lobbies[1].set_loaded();
    run(&mut lobbies, now, 4, &mut |from, d| {
        if from == 0 {
            d.clear();
        }
    });
    assert_eq!(starts(&mut lobbies), [true, false]);
    // (Not a frame of some other match's.)
    let seed = started(&mut lobbies[0], now).seed;
    lobbies[1].receive(now, &frame_datagram(seed ^ 1, &[0, 0, 0]));
    assert_eq!(starts(&mut lobbies), [true, false]);
    lobbies[1].receive(now, &frame_datagram(seed, &[0, 0, 0]));
    assert_eq!(starts(&mut lobbies), [true, true]);
    // (A frame before the match is agreed starts nothing.)
    let mut early = Lobby::new(Role::Join, &content, rulesets(), s, side(&content, 3), 7, Duration::from_secs(10));
    early.receive(now, &frame_datagram(seed, &[0, 0, 0]));
    assert!(matches!(early.poll(now), Status::Pending) && !early.their_loaded());
}

/// A peer of another protocol version (whose datagrams may be laid out
/// another way) is refused on its first field, whatever follows it: its
/// lobby message and its Hello alike. Nothing is agreed with it.
#[test]
fn a_peer_of_another_protocol_is_refused_at_once() {
    let content = saito_match::testing::exe6_content();
    let now = Instant::now();
    let other = protocol::VERSION + 1;
    for kind in [Kind::Lobby, Kind::Hello] {
        let mut said = vec![kind as u8];
        Writer(&mut said).put(&other);
        said.extend_from_slice(b"laid out as that version lays it");
        let mut lobby = Lobby::new(Role::Host, &content, rulesets(), settings(TRIPLE_BATTLE), side(&content, 3), 7, Duration::from_secs(10));
        lobby.set_ready(true);
        lobby.receive(now, &said);
        let failure = failed(&mut lobby, now);
        let detail = format!("can't play: the other side speaks netplay protocol {other}, this one {}", protocol::VERSION);
        assert_eq!((failure.reason, failure.detail), (Reason::DifferentVersion, detail));
        assert!(!lobby.their_present());
        // (It is told so, three times.)
        let refusals = lobby.outgoing();
        assert!(refusals.len() == 3 && refusals.iter().all(|d| d[0] == Kind::Refuse as u8));
    }
}

/// Two programs of one protocol whose engines set the agreed match up
/// differently would differ from the first tick (one without the host's
/// keys, say, which are in the setup and so in every digest).
/// Each says its start's digest as it loads: they are told apart before
/// any tick, as programs of different versions.
#[test]
fn programs_that_set_a_match_up_differently_dont_start_it() {
    let content = saito_match::testing::exe6_content();
    let now = Instant::now();
    let s = settings(TRIPLE_BATTLE);
    let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 3), side(&content, 4)]);
    run(&mut lobbies, now, 20, &mut |_, _| {});
    // What an engine without the host's keys makes of the agreed match:
    // the same first round but for them, another digest.
    let Status::Loading(a) = lobbies[0].poll(now) else { panic!("agreed") };
    let mut without = a.set.first().clone();
    assert_eq!(without.host_keys, saito_match::HOST_KEYS);
    without.host_keys = saito_battle::HostKeys::NONE;
    let (ours, theirs) = (a.set.start().digest(), saito_battle::Battle::new(without, content.clone()).digest());
    assert_ne!(ours, theirs);
    // Each hears the other say that digest where it has its own (as two
    // such programs would, each of the other): both have loaded, and
    // neither starts.
    for l in &mut lobbies {
        l.set_loaded();
    }
    run(&mut lobbies, now, 4, &mut |_, d| {
        if d[0] == Kind::Loading as u8 {
            let mut r = Reader::new(&d[1..]);
            let (seed, said, parts, loaded): (u32, u64, u8, bool) = (r.get().unwrap(), r.get().unwrap(), r.get().unwrap(), r.get().unwrap());
            assert_eq!(said, ours, "both engines here set it up alike");
            d.truncate(1);
            let mut w = Writer(d);
            w.put(&seed);
            w.put(&theirs);
            w.put(&parts);
            w.put(&loaded);
        }
    });
    // (The joiner, which hears the host's loading first, says so, and
    // the host hears it.)
    let why = format!("can't play: the two programs set the agreed match up differently (its start's digest {ours:016x} here, {theirs:016x} there): they aren't the same engine");
    let [host, join] = [0, 1].map(|i| failed(&mut lobbies[i], now));
    assert_eq!((join.reason, join.detail), (Reason::DifferentVersion, why.clone()));
    assert_eq!((host.reason, host.detail), (Reason::DifferentVersion, format!("the other side refused: {why}")));
    assert!(lobbies.iter_mut().all(|l| !matches!(l.poll(now), Status::Start(_))));
}

/// The lobby times the round trip by its own messages: over a link
/// that takes 30 ms each way, both peers measure about 60 ms, steady,
/// which is an excellent connection; over one that takes 120 ms each
/// way, about 240 ms, a poor one.
#[test]
fn the_lobby_times_the_round_trip() {
    let content = saito_match::testing::exe6_content();
    for (each_way, quality) in [(30u64, Quality::Excellent), (120, Quality::Poor)] {
        let s = settings(TRIPLE_BATTLE);
        let mut lobbies = pair(&content, [s.clone(), s.clone()], [side(&content, 3), side(&content, 4)]);
        lobbies[0].set_ready(false);
        assert_eq!(lobbies[0].ping(), None);
        let start = Instant::now();
        // What each said that is on its way, with when it arrives.
        let mut on_the_way: [Vec<(Duration, Vec<u8>)>; 2] = Default::default();
        // (Each peer polls every 5 ms, as a host polls every frame.)
        for step in 0..600u64 {
            let at = Duration::from_millis(5 * step);
            for to in 0..2 {
                let (due, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut on_the_way[1 - to]).into_iter().partition(|(arrives, _)| *arrives <= at);
                on_the_way[1 - to] = rest;
                for (_, d) in due {
                    lobbies[to].receive(start + at, &d);
                }
                assert!(matches!(lobbies[to].poll(start + at), Status::Pending));
                on_the_way[to].extend(lobbies[to].outgoing().into_iter().map(|d| (at + Duration::from_millis(each_way), d)));
            }
        }
        for l in &lobbies {
            let ping = l.ping().expect("timed");
            assert!((ping.ms - 2.0 * each_way as f64).abs() <= 5.0 && ping.jitter_ms <= 5.0, "{each_way} ms each way: {ping:?}");
            assert_eq!(ping.quality(), quality);
        }
    }
}

/// EXE6 Random Battle settings roundtrip cleanly (leaving normal settings
/// wire-identical), non-EXE6 games refuse it, and two peers in a Random
/// Battle lobby agree even with incomplete custom builds, generating the
/// exact same shared 30-chip folder and rank stats on both peers.
#[test]
fn random_battle_lobby_agrees_with_shared_folder_and_rank_stats() {
    use saito_match::RandomRank;
    let content = saito_match::testing::exe6_content();
    let now = Instant::now();
    let rules = rulesets();

    // Wire roundtrip: None vs Some(Rank1/2/3).
    let base = settings(TRIPLE_BATTLE);
    let base_bytes = base.to_bytes(&content);
    assert_eq!(Settings::from_bytes(&content, &rules, &base_bytes).unwrap(), base);
    for rank in RandomRank::ALL {
        let mut s = base.clone();
        s.random_battle = Some(rank);
        let bytes = s.to_bytes(&content);
        assert_eq!(bytes.len(), base_bytes.len() + 1, "one-byte trailer for {rank:?}");
        assert_eq!(Settings::from_bytes(&content, &rules, &bytes).unwrap(), s);
    }

    // Two peers with incomplete/empty folders can still ready and agree in Random Battle.
    let mut rb = base.clone();
    rb.random_battle = Some(RandomRank::Rank3);
    let empty_side = Side::fresh(&content, "exe6").unwrap();
    let mut lobbies = [
        Lobby::new(Role::Host, &content, rules.clone(), rb.clone(), empty_side.clone(), 11, Duration::from_secs(10)),
        Lobby::new(Role::Join, &content, rules.clone(), base.clone(), empty_side, 22, Duration::from_secs(10)),
    ];
    assert!(lobbies[0].problems().is_empty(), "host ignores own custom build in random battle");
    run(&mut lobbies, now, 4, &mut |_, _| {});
    assert_eq!(lobbies[1].settings().random_battle, Some(RandomRank::Rank3), "joiner adopts host random rank");
    assert!(lobbies[1].problems().is_empty(), "joiner ignores own custom build in random battle");
    lobbies[0].set_ready(true);
    lobbies[1].set_ready(true);
    run(&mut lobbies, now, 20, &mut |_, _| {});
    // Both peers enter Random Battle pre-battle prep with the exact same 30-chip folder.
    let p0 = lobbies[0].random_prep().expect("host in random prep");
    let p1 = lobbies[1].random_prep().expect("joiner in random prep");
    assert_eq!(p0.seed, p1.seed);
    assert_eq!(p0.folder, p1.folder);
    assert_eq!(p0.folder.chips().count(), 30);
    // Each player independently picks their own Regular (<= 30 MB) chip; opponent doesn't see it before ready.
    let reg0 = (0..30u8).find(|&i| p0.folder.chips[i as usize].is_some_and(|c| content.chip(c.id).mb <= 30));
    let reg1 = (0..30u8).rev().find(|&i| p1.folder.chips[i as usize].is_some_and(|c| content.chip(c.id).mb <= 30));
    lobbies[0].set_random_marks(saito_match::random_battle::RandomMarks { regular: reg0, tags: None }).unwrap();
    lobbies[1].set_random_marks(saito_match::random_battle::RandomMarks { regular: reg1, tags: None }).unwrap();
    lobbies[0].set_random_ready(true);
    lobbies[1].set_random_ready(true);
    run(&mut lobbies, now, 20, &mut |_, _| {});
    load(&mut lobbies, now);
    let agreed = [0, 1].map(|i| started(&mut lobbies[i], now));
    assert_eq!(agreed[0].seed, agreed[1].seed);
    assert_eq!(agreed[0].m.random_battle, Some(RandomRank::Rank3));
    assert_eq!(agreed[0].sides, agreed[1].sides);
    assert_eq!(agreed[0].sides[0].folder(&content).chips, agreed[0].sides[1].folder(&content).chips, "both sides share the generated 30-chip folder");
    assert_eq!(agreed[0].sides[0].folder(&content).regular, reg0);
    assert_eq!(agreed[0].sides[1].folder(&content).regular, reg1);
    assert_eq!(agreed[0].sides[0].folder(&content).chips().count(), 30);
    let start = agreed[0].set.start();
    assert_eq!(start.digest(), agreed[1].set.start().digest());
    assert_eq!(start.stats[0].hp, 1200);
    assert_eq!(start.stats[1].hp, 1200);
    assert_eq!(start.stats[0].custom_level, 7);
    assert_eq!(start.stats[0].weapons.back_special, content.defs.weapon_by_key("megaman/shield"));
}

#[test]
fn abd_mode_wire_roundtrip_validation_and_lobby_sync() {
    use saito_match::AbdMode;
    let exe4 = saito_match::testing::exe4_content();
    let exe5 = saito_match::testing::exe5_content();
    let exe6 = saito_match::testing::exe6_content();
    let rules4 = Rulesets::of(&exe4, "exe4").unwrap();
    let rules5 = Rulesets::of(&exe5, "exe5").unwrap();
    let rules6 = Rulesets::of(&exe6, "exe6").unwrap();

    // EXE4 and EXE5 battle rooms default to Legacy Collection; EXE6 defaults to Original.
    let base5 = Settings::new("exe5", TRIPLE_BATTLE, rules5.presets[0].clone());
    assert_eq!(base5.abd_mode, AbdMode::LegacyCollection);
    let base5_bytes = base5.to_bytes(&exe5);
    assert_eq!(Settings::from_bytes(&exe5, &rules5, &base5_bytes).unwrap(), base5);

    let mut orig5 = base5.clone();
    orig5.abd_mode = AbdMode::Original;
    let orig5_bytes = orig5.to_bytes(&exe5);
    assert_eq!(Settings::from_bytes(&exe5, &rules5, &orig5_bytes).unwrap(), orig5);
    for mode in [AbdMode::LegacyCollection, AbdMode::DoubleTeamDs] {
        let mut s = orig5.clone();
        s.abd_mode = mode;
        let bytes = s.to_bytes(&exe5);
        assert_eq!(bytes.len(), orig5_bytes.len() + 1, "one-byte trailer for {mode:?}");
        assert_eq!(Settings::from_bytes(&exe5, &rules5, &bytes).unwrap(), s);
    }

    // EXE4 defaults to LegacyCollection, allows Original, rejects DoubleTeamDs.
    let base4 = Settings::new("exe4", TRIPLE_BATTLE, rules4.presets[0].clone());
    assert_eq!(base4.abd_mode, AbdMode::LegacyCollection);
    assert_eq!(Settings::from_bytes(&exe4, &rules4, &base4.to_bytes(&exe4)).unwrap(), base4);
    let mut s4 = base4.clone();
    s4.abd_mode = AbdMode::Original;
    assert_eq!(Settings::from_bytes(&exe4, &rules4, &s4.to_bytes(&exe4)).unwrap(), s4);
    let mut bad4 = base4.clone();
    bad4.abd_mode = AbdMode::DoubleTeamDs;
    assert!(Settings::from_bytes(&exe4, &rules4, &bad4.to_bytes(&exe4)).is_err());

    // EXE6 defaults to Original and rejects any non-Original ABD mode.
    let mut bad6 = Settings::new("exe6", TRIPLE_BATTLE, rules6.presets[0].clone());
    assert_eq!(bad6.abd_mode, AbdMode::Original);
    bad6.abd_mode = AbdMode::LegacyCollection;
    assert!(Settings::from_bytes(&exe6, &rules6, &bad6.to_bytes(&exe6)).is_err());

    // Host syncs DoubleTeamDs to joiner in EXE5 lobby and sets effects::ABD_DS in the battle.
    let now = Instant::now();
    let rules5 = Arc::new(rules5);
    let builds5 = saito_match::build::Builds::of(&exe5, "exe5").unwrap();
    let side5 = builds5.new_build(&exe5, &builds5.groups[0].id).unwrap();
    let mut host_settings = base5.clone();
    host_settings.abd_mode = AbdMode::DoubleTeamDs;
    host_settings.abd_chip_cap = Some(5);
    let mut lobbies = [
        Lobby::new(Role::Host, &exe5, rules5.clone(), host_settings, side5.clone(), 101, Duration::from_secs(10)),
        Lobby::new(Role::Join, &exe5, rules5.clone(), base5, side5, 202, Duration::from_secs(10)),
    ];
    assert!(lobbies[0].problems().is_empty(), "host build usable: {:?}", lobbies[0].problems());
    run(&mut lobbies, now, 4, &mut |_, _| {});
    assert_eq!(lobbies[1].settings().abd_mode, AbdMode::DoubleTeamDs, "joiner adopts host abd_mode");
    assert_eq!(lobbies[1].settings().abd_chip_cap, Some(5), "joiner adopts host abd_chip_cap");
    assert!(!lobbies[1].set_abd_mode(AbdMode::Original), "joiner cannot change abd_mode");
    assert!(!lobbies[1].set_abd_chip_cap(None), "joiner cannot change abd_chip_cap");
    assert!(lobbies[0].set_ready(true));
    assert!(lobbies[1].set_ready(true));
    run(&mut lobbies, now, 20, &mut |_, _| {});
    load(&mut lobbies, now);
    let agreed = [0, 1].map(|i| started(&mut lobbies[i], now));
    assert_eq!(agreed[0].m.abd_mode, AbdMode::DoubleTeamDs);
    assert_eq!(agreed[0].m.abd_chip_cap, Some(5));
    assert_eq!(agreed[1].m.abd_chip_cap, Some(5));
    assert_eq!(agreed[1].m.abd_mode, AbdMode::DoubleTeamDs);
    let start0 = agreed[0].set.start();
    let start1 = agreed[1].set.start();
    assert_eq!(start0.digest(), start1.digest());
    assert_ne!(start0.setup.settings.effects & saito_battle::setup::effects::ABD_DS, 0);
}

#[test]
fn cs_prob_fix_wire_roundtrip_validation_and_lobby_sync() {
    use saito_match::CsProbFix;
    let exe4 = saito_match::testing::exe4_content();
    let exe5 = saito_match::testing::exe5_content();
    let exe6 = saito_match::testing::exe6_content();
    let rules4 = Rulesets::of(&exe4, "exe4").unwrap();
    let rules5 = Rulesets::of(&exe5, "exe5").unwrap();
    let rules6 = Rulesets::of(&exe6, "exe6").unwrap();

    // EXE6 supports 13-bit mask (0x1FFF).
    let base6 = Settings::new("exe6", TRIPLE_BATTLE, rules6.presets[0].clone());
    let base6_bytes = base6.to_bytes(&exe6);
    assert_eq!(Settings::from_bytes(&exe6, &rules6, &base6_bytes).unwrap(), base6);
    for fix in [CsProbFix::from_bits(0x1040), CsProbFix::all("exe6")] {
        let mut s = base6.clone();
        s.cs_prob_fix = fix;
        let bytes = s.to_bytes(&exe6);
        assert_eq!(bytes.len(), base6_bytes.len() + 3, "three-byte trailer for {fix:?}");
        assert_eq!(Settings::from_bytes(&exe6, &rules6, &bytes).unwrap(), s);
    }

    // EXE5 rejects EXE6-only bits; EXE4 rejects any non-zero bit.
    let mut bad5 = Settings::new("exe5", TRIPLE_BATTLE, rules5.presets[0].clone());
    bad5.cs_prob_fix = CsProbFix::all("exe6");
    assert!(Settings::from_bytes(&exe5, &rules5, &bad5.to_bytes(&exe5)).is_err());
    let mut bad4 = Settings::new("exe4", TRIPLE_BATTLE, rules4.presets[0].clone());
    bad4.cs_prob_fix = CsProbFix::from_bits(1);
    assert!(Settings::from_bytes(&exe4, &rules4, &bad4.to_bytes(&exe4)).is_err());

    // Host syncs custom cs_prob_fix to joiner in EXE6 lobby and propagates it to RoundSetup.
    let now = Instant::now();
    let rules6 = Arc::new(rules6);
    let builds6 = saito_match::build::Builds::of(&exe6, "exe6").unwrap();
    let side6 = builds6.new_build(&exe6, &builds6.groups[0].id).unwrap();
    let custom = CsProbFix::from_bits(0x1040); // CS即死 + CS芯片破坏
    let mut host_settings = base6.clone();
    host_settings.cs_prob_fix = custom;
    let mut lobbies = [
        Lobby::new(Role::Host, &exe6, rules6.clone(), host_settings, side6.clone(), 101, Duration::from_secs(10)),
        Lobby::new(Role::Join, &exe6, rules6.clone(), base6, side6, 202, Duration::from_secs(10)),
    ];
    run(&mut lobbies, now, 4, &mut |_, _| {});
    assert_eq!(lobbies[1].settings().cs_prob_fix, custom, "joiner adopts host cs_prob_fix");
    assert!(!lobbies[1].set_cs_prob_fix(CsProbFix::NONE), "joiner cannot change cs_prob_fix");
    assert!(lobbies[0].set_ready(true));
    assert!(lobbies[1].set_ready(true));
    run(&mut lobbies, now, 20, &mut |_, _| {});
    load(&mut lobbies, now);
    let agreed = [0, 1].map(|i| started(&mut lobbies[i], now));
    assert_eq!(agreed[0].m.cs_prob_fix, custom);
    assert_eq!(agreed[1].m.cs_prob_fix, custom);
    let start0 = agreed[0].set.start();
    let start1 = agreed[1].set.start();
    assert_eq!(start0.digest(), start1.digest());
    assert_eq!(start0.setup.cs_prob_fix, custom.bits() as u32);
}

#[test]
fn exe5ds_sun_and_shout_wire_roundtrip_and_lobby_sync() {
    let exe5 = saito_match::testing::exe5_content();
    let exe6 = saito_match::testing::exe6_content();
    let rules5 = Rulesets::of(&exe5, "exe5").unwrap();
    let rules6 = Rulesets::of(&exe6, "exe6").unwrap();

    let senior_5ds = rules5.preset("senior_5ds").unwrap().clone();
    let senior_gba = rules5.preset("senior").unwrap().clone();
    let base5 = Settings::new("exe5", TRIPLE_BATTLE, senior_5ds);
    let base5_bytes = base5.to_bytes(&exe5);
    assert_eq!(Settings::from_bytes(&exe5, &rules5, &base5_bytes).unwrap(), base5);

    let mut indoor_max = base5.clone();
    indoor_max.sun_enabled = false;
    indoor_max.ds_shout_max_only = true;
    let bytes = indoor_max.to_bytes(&exe5);
    assert_eq!(bytes.len(), base5_bytes.len() + 2, "0x43 + 0x44 trailers");
    assert_eq!(Settings::from_bytes(&exe5, &rules5, &bytes).unwrap(), indoor_max);

    // EXE6 rejects raw 0x43 and 0x44 tags.
    let base6_bytes = Settings::new("exe6", TRIPLE_BATTLE, rules6.presets[0].clone()).to_bytes(&exe6);
    for tag in [0x43u8, 0x44u8] {
        let mut tampered = base6_bytes.clone();
        tampered.push(tag);
        assert!(Settings::from_bytes(&exe6, &rules6, &tampered).is_err(), "exe6 must reject tag {tag:#04x}");
    }

    // Host syncs Indoor + Always-Max Shout under senior_5ds to joiner and propagates effects bits.
    let now = Instant::now();
    let rules5 = Arc::new(rules5);
    let builds5 = saito_match::build::Builds::of(&exe5, "exe5").unwrap();
    let side5 = builds5.new_build(&exe5, &builds5.groups[0].id).unwrap();
    let mut lobbies = [
        Lobby::new(Role::Host, &exe5, rules5.clone(), indoor_max.clone(), side5.clone(), 101, Duration::from_secs(10)),
        Lobby::new(Role::Join, &exe5, rules5.clone(), base5, side5.clone(), 202, Duration::from_secs(10)),
    ];
    run(&mut lobbies, now, 4, &mut |_, _| {});
    assert!(!lobbies[1].settings().sun_enabled, "joiner adopts sun_enabled=false");
    assert!(lobbies[1].settings().ds_shout_max_only, "joiner adopts ds_shout_max_only=true");
    assert!(!lobbies[1].set_sun_enabled(true), "joiner cannot change sun_enabled");
    assert!(!lobbies[1].set_ds_shout_max_only(false), "joiner cannot change ds_shout_max_only");
    assert!(lobbies[0].set_ready(true));
    assert!(lobbies[1].set_ready(true));
    run(&mut lobbies, now, 20, &mut |_, _| {});
    load(&mut lobbies, now);
    let agreed = [0, 1].map(|i| started(&mut lobbies[i], now));
    assert!(!agreed[0].m.sun_enabled && !agreed[1].m.sun_enabled);
    assert!(agreed[0].m.ds_shout_enabled && agreed[1].m.ds_shout_enabled);
    assert!(agreed[0].m.ds_shout_max_only && agreed[1].m.ds_shout_max_only);
    let start0 = agreed[0].set.start();
    let start1 = agreed[1].set.start();
    assert_eq!(start0.digest(), start1.digest());
    let fx = start0.setup.settings.effects;
    assert_ne!(fx & saito_battle::setup::effects::NO_SUN, 0);
    assert_ne!(fx & saito_battle::setup::effects::DS_SHOUT, 0);
    assert_ne!(fx & saito_battle::setup::effects::DS_SHOUT_MAX_ONLY, 0);

    // Under pure GBA ruleset (allow_ds = false), DS_SHOUT stays disabled even if ds_shout_max_only is set.
    let mut gba_settings = Settings::new("exe5", TRIPLE_BATTLE, senior_gba);
    gba_settings.ds_shout_max_only = true;
    let (set_gba, m_gba) = crate::netplay::netplay_setup(&exe5, 42, &gba_settings, [side5.clone(), side5]).unwrap();
    assert!(!m_gba.ds_shout_enabled);
    assert!(!m_gba.ds_shout_max_only);
    let gba_fx = set_gba.start().setup.settings.effects;
    assert_eq!(gba_fx & saito_battle::setup::effects::DS_SHOUT, 0);
    assert_eq!(gba_fx & saito_battle::setup::effects::DS_SHOUT_MAX_ONLY, 0);
}

#[test]
fn exe3_dimming_counter_syncs_in_lobby_and_propagates_effects() {
    use saito_battle::setup::effects;
    use saito_match::DimmingCounterMode;

    let exe3 = saito_match::testing::exe3_content();
    let exe6 = saito_match::testing::exe6_content();
    let rules3 = Rulesets::of(&exe3, "exe3").unwrap();
    let rules6 = Rulesets::of(&exe6, "exe6").unwrap();

    let base3 = Settings::new("exe3", TRIPLE_BATTLE, rules3.presets[0].clone());
    assert_eq!(base3.dimming_counter, DimmingCounterMode::TimingGuard);
    let base3_bytes = base3.to_bytes(&exe3);
    assert_eq!(Settings::from_bytes(&exe3, &rules3, &base3_bytes).unwrap(), base3);

    for mode in [DimmingCounterMode::CutIn, DimmingCounterMode::Both] {
        let mut s = base3.clone();
        s.dimming_counter = mode;
        let bytes = s.to_bytes(&exe3);
        assert_eq!(bytes.len(), base3_bytes.len() + 2, "0x45 + mode trailer");
        assert_eq!(Settings::from_bytes(&exe3, &rules3, &bytes).unwrap(), s);
    }

    // EXE6 rejects raw 0x45 tag.
    let mut tampered6 = Settings::new("exe6", TRIPLE_BATTLE, rules6.presets[0].clone()).to_bytes(&exe6);
    tampered6.extend_from_slice(&[0x45, 1]);
    assert!(Settings::from_bytes(&exe6, &rules6, &tampered6).is_err(), "exe6 must reject tag 0x45");

    // Host proposes Both -> joiner adopts Both -> joiner cannot change -> agreed match sets TIMING_GUARD without NO_CUT_IN.
    let now = Instant::now();
    let rules3 = Arc::new(rules3);
    let builds3 = saito_match::build::Builds::of(&exe3, "exe3").unwrap();
    let side3 = builds3.new_build(&exe3, &builds3.groups[0].id).unwrap();
    let mut host_settings = base3.clone();
    host_settings.dimming_counter = DimmingCounterMode::Both;
    let mut lobbies = [
        Lobby::new(Role::Host, &exe3, rules3.clone(), host_settings, side3.clone(), 111, Duration::from_secs(10)),
        Lobby::new(Role::Join, &exe3, rules3.clone(), base3, side3, 222, Duration::from_secs(10)),
    ];
    run(&mut lobbies, now, 4, &mut |_, _| {});
    assert_eq!(lobbies[1].settings().dimming_counter, DimmingCounterMode::Both, "joiner adopts Both");
    assert!(!lobbies[1].set_dimming_counter(DimmingCounterMode::CutIn), "joiner cannot change dimming_counter");
    assert!(lobbies[0].set_ready(true));
    assert!(lobbies[1].set_ready(true));
    run(&mut lobbies, now, 20, &mut |_, _| {});
    load(&mut lobbies, now);
    let agreed = [0, 1].map(|i| started(&mut lobbies[i], now));
    assert_eq!(agreed[0].m.dimming_counter, DimmingCounterMode::Both);
    assert_eq!(agreed[1].m.dimming_counter, DimmingCounterMode::Both);
    let start0 = agreed[0].set.start();
    let start1 = agreed[1].set.start();
    assert_eq!(start0.digest(), start1.digest());
    let fx = start0.setup.settings.effects;
    assert_ne!(fx & effects::TIMING_GUARD, 0);
    assert_eq!(fx & effects::NO_CUT_IN, 0);
}

#[test]
fn exe1_cut_in_syncs_in_lobby_and_propagates_effects() {
    let c = saito_match::testing::exe1_content();
    let rules = Arc::new(Rulesets::of(&c, "exe1").unwrap());
    let base = Settings::new("exe1", TRIPLE_BATTLE, rules.presets[0].clone());
    assert!(!base.cut_in_enabled);
    let side = saito_match::build::Builds::of(&c, "exe1").unwrap().new_build(&c, "").unwrap();
    let mut lobbies = [
        Lobby::new(Role::Host, &c, rules.clone(), base.clone(), side.clone(), 111, Duration::from_secs(10)),
        Lobby::new(Role::Join, &c, rules, base, side, 222, Duration::from_secs(10)),
    ];
    let off = lobbies[0].settings().to_bytes(&c);
    let legacy = off.strip_suffix(&[0x60]).unwrap();
    let now = Instant::now();
    for lobby in &mut lobbies {
        lobby.wait_on_content(true);
    }
    lobbies[1].compat.backgrounds ^= 1;
    run(&mut lobbies, now, 10, &mut |_, _| {});
    assert_eq!(lobbies[0].their_backgrounds(), Some(lobbies[1].compat.backgrounds));
    assert_eq!(lobbies[1].their_backgrounds(), Some(lobbies[0].compat.backgrounds));
    lobbies[1].compat.backgrounds ^= 1;
    run(&mut lobbies, now, 10, &mut |_, _| {});
    assert!(!lobbies[1].settings().cut_in_enabled);
    for enabled in [true, false, true] {
        assert!(!lobbies[1].set_cut_in_enabled(enabled));
        assert!(lobbies[0].set_cut_in_enabled(enabled));
        run(&mut lobbies, now, 4, &mut |_, _| {});
        assert_eq!(lobbies[1].settings().cut_in_enabled, enabled);
        if enabled {
            assert_eq!(lobbies[1].settings().to_bytes(&c), legacy);
        }
    }
    for lobby in &mut lobbies {
        assert!(lobby.set_ready(true));
    }
    run(&mut lobbies, now, 20, &mut |_, _| {});
    load(&mut lobbies, now);
    for lobby in &mut lobbies {
        let agreed = started(lobby, now);
        assert_eq!(agreed.set.start().setup.settings.effects & saito_battle::setup::effects::NO_CUT_IN, 0);
    }
}

#[test]
fn exe2_cut_in_syncs_in_lobby_and_propagates_effects() {
    use saito_battle::setup::effects;

    let exe2 = saito_match::testing::exe2_content();
    let exe6 = saito_match::testing::exe6_content();
    let rules2 = Rulesets::of(&exe2, "exe2").unwrap();
    let rules6 = Rulesets::of(&exe6, "exe6").unwrap();

    let base2 = Settings::new("exe2", TRIPLE_BATTLE, rules2.presets[0].clone());
    assert!(!base2.cut_in_enabled, "EXE2 defaults to Original (Cut-In off)");
    let base2_bytes = base2.to_bytes(&exe2);
    assert_eq!(Settings::from_bytes(&exe2, &rules2, &base2_bytes).unwrap(), base2);

    let mut enabled2 = base2.clone();
    enabled2.cut_in_enabled = true;
    let on_bytes = enabled2.to_bytes(&exe2);
    assert_eq!(on_bytes.len(), base2_bytes.len() + 1, "0x4B trailer");
    assert_eq!(Settings::from_bytes(&exe2, &rules2, &on_bytes).unwrap(), enabled2);

    // EXE6 rejects raw 0x4B tag.
    let mut tampered6 = Settings::new("exe6", TRIPLE_BATTLE, rules6.presets[0].clone()).to_bytes(&exe6);
    tampered6.push(0x4B);
    assert!(Settings::from_bytes(&exe6, &rules6, &tampered6).is_err(), "exe6 must reject tag 0x4B");

    // Host proposes Cut-In on -> joiner adopts -> joiner cannot change -> agreed match clears NO_CUT_IN.
    let now = Instant::now();
    let rules2 = Arc::new(rules2);
    let builds2 = saito_match::build::Builds::of(&exe2, "exe2").unwrap();
    let side2 = builds2.new_build(&exe2, "").unwrap();
    let mut lobbies = [
        Lobby::new(Role::Host, &exe2, rules2.clone(), enabled2, side2.clone(), 111, Duration::from_secs(10)),
        Lobby::new(Role::Join, &exe2, rules2.clone(), base2.clone(), side2.clone(), 222, Duration::from_secs(10)),
    ];
    run(&mut lobbies, now, 4, &mut |_, _| {});
    assert!(lobbies[1].settings().cut_in_enabled, "joiner adopts cut_in_enabled");
    assert!(!lobbies[1].set_cut_in_enabled(false), "joiner cannot change cut_in_enabled");
    assert!(lobbies[0].set_ready(true));
    assert!(lobbies[1].set_ready(true));
    run(&mut lobbies, now, 20, &mut |_, _| {});
    load(&mut lobbies, now);
    let agreed = [0, 1].map(|i| started(&mut lobbies[i], now));
    assert!(agreed[0].m.cut_in_enabled && agreed[1].m.cut_in_enabled);
    let fx_on = agreed[0].set.start().setup.settings.effects;
    assert_eq!(fx_on & effects::NO_CUT_IN, 0);

    // Default (Original) sets NO_CUT_IN.
    let (set_off, m_off) = crate::netplay::netplay_setup(&exe2, 42, &base2, [side2.clone(), side2]).unwrap();
    assert!(!m_off.cut_in_enabled);
    assert_ne!(set_off.start().setup.settings.effects & effects::NO_CUT_IN, 0);
}

#[test]
fn exe3_stage_weight_class_syncs_in_lobby_and_selects_pools() {
    use saito_match::StageWeightClass;

    let exe3 = saito_match::testing::exe3_content();
    let exe6 = saito_match::testing::exe6_content();
    let rules3 = Rulesets::of(&exe3, "exe3").unwrap();
    let rules6 = Rulesets::of(&exe6, "exe6").unwrap();

    let base3 = Settings::new("exe3", TRIPLE_BATTLE, rules3.presets[0].clone());
    assert_eq!(base3.stage_weight_class, StageWeightClass::TriBattle);
    let base3_bytes = base3.to_bytes(&exe3);
    assert_eq!(Settings::from_bytes(&exe3, &rules3, &base3_bytes).unwrap(), base3);

    for mode in [StageWeightClass::Light, StageWeightClass::Middle, StageWeightClass::Heavy, StageWeightClass::All] {
        let mut s = base3.clone();
        s.stage_weight_class = mode;
        let bytes = s.to_bytes(&exe3);
        assert_eq!(bytes.len(), base3_bytes.len() + 2, "0x49 + mode trailer");
        assert_eq!(Settings::from_bytes(&exe3, &rules3, &bytes).unwrap(), s);
    }

    // EXE6 rejects raw 0x49 tag.
    let mut tampered6 = Settings::new("exe6", TRIPLE_BATTLE, rules6.presets[0].clone()).to_bytes(&exe6);
    tampered6.extend_from_slice(&[0x49, 2]);
    assert!(Settings::from_bytes(&exe6, &rules6, &tampered6).is_err(), "exe6 must reject tag 0x49");

    // Host proposes Heavy -> joiner adopts Heavy -> joiner cannot change -> all agreed rounds come from heavy-*.
    let now = Instant::now();
    let rules3 = Arc::new(rules3);
    let builds3 = saito_match::build::Builds::of(&exe3, "exe3").unwrap();
    let side3 = builds3.new_build(&exe3, &builds3.groups[0].id).unwrap();
    let mut host_settings = base3.clone();
    host_settings.stage_weight_class = StageWeightClass::Heavy;
    let mut lobbies = [
        Lobby::new(Role::Host, &exe3, rules3.clone(), host_settings, side3.clone(), 111, Duration::from_secs(10)),
        Lobby::new(Role::Join, &exe3, rules3.clone(), base3, side3, 222, Duration::from_secs(10)),
    ];
    run(&mut lobbies, now, 4, &mut |_, _| {});
    assert_eq!(lobbies[1].settings().stage_weight_class, StageWeightClass::Heavy, "joiner adopts Heavy");
    assert!(!lobbies[1].set_stage_weight_class(StageWeightClass::Light), "joiner cannot change stage_weight_class");
    assert!(lobbies[0].set_ready(true));
    assert!(lobbies[1].set_ready(true));
    run(&mut lobbies, now, 20, &mut |_, _| {});
    load(&mut lobbies, now);
    let agreed = [0, 1].map(|i| started(&mut lobbies[i], now));
    assert_eq!(agreed[0].m.stage_weight_class, StageWeightClass::Heavy);
    assert_eq!(agreed[1].m.stage_weight_class, StageWeightClass::Heavy);
    for r in &agreed[0].m.rounds {
        let key = saito_match::ids::local(&exe3.defs.stage(r.stage.unwrap()).key);
        assert!(key.starts_with("heavy-"), "agreed round stage must be heavy-*, got {key}");
    }
}

#[test]
fn exe1_presets_wire_roundtrip() {
    let c = saito_match::testing::exe1_content();
    let rules = Rulesets::of(&c, "exe1").unwrap();
    for id in ["unrestricted", "jp", "cn"] {
        let settings = Settings::new("exe1", TRIPLE_BATTLE, rules.preset(id).unwrap().clone());
        let bytes = settings.to_bytes(&c);
        let decoded = Settings::from_bytes(&c, &rules, &bytes).unwrap();
        assert_eq!(decoded, settings);
        assert_eq!(decoded.to_bytes(&c), bytes);
        if id == "jp" {
            assert!(Settings::from_bytes(&c, &rules, &bytes[..bytes.len() - 1]).is_err());
        }
    }
}

#[test]
fn exe3_presets_wire_roundtrip_and_match_effects() {
    use saito_battle::setup::{PaLimit, effects};

    let exe3 = saito_match::testing::exe3_content();
    let rules3 = Arc::new(Rulesets::of(&exe3, "exe3").unwrap());
    let builds3 = saito_match::build::Builds::of(&exe3, "exe3").unwrap();
    let side3 = builds3.new_build(&exe3, "white").unwrap();

    for (preset_id, want_fb, want_pa) in [
        ("unrestricted", false, PaLimit::Default),
        ("foldrbak_once", true, PaLimit::Default),
        ("official", true, PaLimit::OnceTotal),
        ("jp", true, PaLimit::OnceEach),
    ] {
        let preset = rules3.preset(preset_id).unwrap().clone();
        let s = Settings::new("exe3", TRIPLE_BATTLE, preset);
        let bytes = s.to_bytes(&exe3);
        let decoded = Settings::from_bytes(&exe3, &rules3, &bytes).unwrap();
        assert_eq!(decoded.ruleset.name, RulesetName::Preset(preset_id.to_string()), "{preset_id} must match preset name via named_here");
        assert_eq!(decoded, s, "{preset_id}");
        let (set, m) = crate::netplay::netplay_setup(&exe3, 42, &decoded, [side3.clone(), side3.clone()]).unwrap();
        assert_eq!((m.foldrbak_once, m.pa_limit), (want_fb, want_pa), "{preset_id}");
        let fx = set.start().setup.settings.effects;
        assert_eq!(fx & effects::FOLDRBAK_ONCE != 0, want_fb, "{preset_id}");
        assert_eq!(effects::pa_limit(fx), want_pa, "{preset_id}");
    }
}

#[test]
fn tournament_intro_syncs_in_lobby_and_binary_across_all_games() {
    use saito_battle::setup::{TournamentIntroMode, effects};

    let exe3 = saito_match::testing::exe3_content();
    let exe4 = saito_match::testing::exe4_content();
    let exe5 = saito_match::testing::exe5_content();
    let exe6 = saito_match::testing::exe6_content();

    for (game, content) in [("exe3", &exe3), ("exe4", &exe4), ("exe5", &exe5), ("exe6", &exe6)] {
        let rules = Arc::new(Rulesets::of(content, game).unwrap());
        let builds = saito_match::build::Builds::of(content, game).unwrap();
        let side = builds.new_build(content, &builds.groups[0].id).unwrap();
        let base = Settings::new(game, TRIPLE_BATTLE, rules.presets[0].clone());
        let base_bytes = base.to_bytes(content);

        for mode in [TournamentIntroMode::Off, TournamentIntroMode::Auto, TournamentIntroMode::On] {
            let mut s = base.clone();
            s.tournament_intro = mode;
            let bytes = s.to_bytes(content);
            if mode == TournamentIntroMode::Off {
                assert_eq!(bytes.len(), base_bytes.len(), "{game}: Off omits 0x4A trailer");
            } else {
                assert_eq!(bytes.len(), base_bytes.len() + 2, "{game}: {mode:?} appends 0x4A + mode");
            }
            let decoded = Settings::from_bytes(content, &rules, &bytes).unwrap();
            assert_eq!(decoded, s, "{game}: lobby roundtrip for {mode:?}");

            let (set, m) = crate::netplay::netplay_setup(content, 42, &decoded, [side.clone(), side.clone()]).unwrap();
            assert_eq!(m.tournament_intro, mode, "{game}: Match::tournament_intro");
            let fx = set.start().setup.settings.effects;
            assert_eq!(effects::tournament_intro(fx), mode, "{game}: BattleSettings effects");

            let m_bytes = saito_match::binary::match_bytes(content, &m).unwrap();
            let m_back = saito_match::binary::read_match(content, &m_bytes).unwrap();
            assert_eq!(m_back.tournament_intro, mode, "{game}: binary match roundtrip");
        }
    }

    // Full Host -> Joiner lobby handshake syncs TournamentIntroMode::On on EXE6 and blocks joiner override.
    let now = Instant::now();
    let rules6 = Arc::new(Rulesets::of(&exe6, "exe6").unwrap());
    let builds6 = saito_match::build::Builds::of(&exe6, "exe6").unwrap();
    let side6 = builds6.new_build(&exe6, &builds6.groups[0].id).unwrap();
    let base6 = Settings::new("exe6", TRIPLE_BATTLE, rules6.presets[0].clone());
    let mut host6 = base6.clone();
    host6.tournament_intro = TournamentIntroMode::On;
    let mut lobbies = [
        Lobby::new(Role::Host, &exe6, rules6.clone(), host6, side6.clone(), 101, Duration::from_secs(10)),
        Lobby::new(Role::Join, &exe6, rules6.clone(), base6, side6, 202, Duration::from_secs(10)),
    ];
    run(&mut lobbies, now, 4, &mut |_, _| {});
    assert_eq!(lobbies[1].settings().tournament_intro, TournamentIntroMode::On);
    assert!(!lobbies[1].set_tournament_intro(TournamentIntroMode::Off), "joiner cannot change tournament_intro");
    assert!(lobbies[0].set_ready(true));
    assert!(lobbies[1].set_ready(true));
    run(&mut lobbies, now, 20, &mut |_, _| {});
    load(&mut lobbies, now);
    let agreed = [0, 1].map(|i| started(&mut lobbies[i], now));
    assert_eq!(agreed[0].m.tournament_intro, TournamentIntroMode::On);
    assert_eq!(agreed[1].m.tournament_intro, TournamentIntroMode::On);
}

#[test]
fn exe45_real_op_auto_charge_syncs_in_lobby_and_rejects_other_games() {
    use saito_battle::setup::effects;

    let exe45 = saito_match::testing::exe45_content();
    let rules45 = Arc::new(Rulesets::of(&exe45, "exe45").unwrap());
    let builds45 = saito_match::build::Builds::of(&exe45, "exe45").unwrap();
    let side45 = builds45.new_build(&exe45, "").unwrap();
    let base = Settings::new("exe45", TRIPLE_BATTLE, rules45.presets[0].clone());
    assert!(!base.real_op_auto_charge);
    let base_bytes = base.to_bytes(&exe45);

    let mut host = base.clone();
    host.real_op_auto_charge = true;
    let bytes = host.to_bytes(&exe45);
    assert_eq!(bytes.len(), base_bytes.len() + 1, "Auto Charge Allowed appends 0x61 tag");
    let decoded = Settings::from_bytes(&exe45, &rules45, &bytes).unwrap();
    assert!(decoded.real_op_auto_charge);
    assert_eq!(decoded, host);

    // Asymmetric per-player choice: room allows Auto Charge, only P1 enables it while P2 keeps it off,
    // then P2-only, then both, and when room disallows it neither gets it.
    let now = Instant::now();
    for (allow, p1, p2) in [(true, true, false), (true, false, true), (true, true, true), (false, true, true)] {
        let mut host_s = base.clone();
        host_s.real_op_auto_charge = allow;
        let mut lobbies = [
            Lobby::new(Role::Host, &exe45, rules45.clone(), host_s, side45.clone(), 101, Duration::from_secs(10)),
            Lobby::new(Role::Join, &exe45, rules45.clone(), base.clone(), side45.clone(), 202, Duration::from_secs(10)),
        ];
        lobbies[0].set_auto_charge_active(p1);
        lobbies[1].set_auto_charge_active(p2);
        run(&mut lobbies, now, 6, &mut |_, _| {});
        assert_eq!(lobbies[1].settings().real_op_auto_charge, allow);
        assert!(!lobbies[1].set_real_op_auto_charge(!allow), "joiner cannot toggle room auto charge permission");
        assert_eq!(lobbies[0].my_auto_charge_active(), allow && p1);
        assert_eq!(lobbies[0].their_auto_charge_active(), allow && p2);
        assert_eq!(lobbies[1].my_auto_charge_active(), allow && p2);
        assert_eq!(lobbies[1].their_auto_charge_active(), allow && p1);
        assert!(lobbies[0].set_ready(true));
        assert!(lobbies[1].set_ready(true));
        run(&mut lobbies, now, 20, &mut |_, _| {});
        load(&mut lobbies, now);
        let agreed = [0, 1].map(|i| started(&mut lobbies[i], now));
        let expected = [allow && p1, allow && p2];
        for a in &agreed {
            assert_eq!(a.m.real_op_auto_charge, expected);
            let fx = a.set.start().setup.settings.effects;
            assert_eq!(fx & effects::REAL_OP_AUTO_CHARGE_P1 != 0, expected[0]);
            assert_eq!(fx & effects::REAL_OP_AUTO_CHARGE_P2 != 0, expected[1]);
        }
    }

    // Joiner with locally remembered `real_op_auto_charge = true` must probe without 0x61 or
    // trailing auto-charge byte before hearing the host (so older hosts do not reject it), and
    // must still cleanly adopt both a legacy host (Off) and a new host (Allowed).
    for host_allow in [false, true] {
        let mut host_s = base.clone();
        host_s.real_op_auto_charge = host_allow;
        let mut join_s = base.clone();
        join_s.real_op_auto_charge = true;
        let mut host = Lobby::new(Role::Host, &exe45, rules45.clone(), host_s, side45.clone(), 31, Duration::from_secs(10));
        let mut join = Lobby::new(Role::Join, &exe45, rules45.clone(), join_s, side45.clone(), 32, Duration::from_secs(10));
        join.set_auto_charge_active(true);
        assert!(matches!(join.poll(now), Status::Pending));
        let probe = join.outgoing().into_iter().next().expect("joiner emits initial probe");
        // Verify the probe's embedded settings blob matches untagged `base_bytes` (no 0x61) and
        // has no trailing auto-charge byte.
        let mut r = Reader::new(&probe[1..]);
        let _compat = Compat::new(&exe45, Role::Join).read(&mut r).unwrap();
        let _rev: u32 = r.get().unwrap();
        let probe_ready: bool = r.get().unwrap();
        let _stamp: u32 = r.get().unwrap();
        let probe_settings = r.bytes().unwrap();
        let _name: String = r.get().unwrap();
        let _clock: u32 = r.get().unwrap();
        let has_their_clock: bool = r.get().unwrap();
        assert!(!probe_ready, "probe must never declare ready");
        assert_eq!(probe_settings, base_bytes.as_slice(), "probe must omit 0x61 before hearing host");
        assert!(!has_their_clock);
        r.finish().expect("probe must omit trailing modern/auto-charge bytes before hearing host");

        // Feed probe to host, then run full handshake to completion.
        host.receive(now, &probe);
        let mut lobbies = [host, join];
        run(&mut lobbies, now, 10, &mut |_, _| {});
        assert_eq!(lobbies[1].settings().real_op_auto_charge, host_allow);
        assert_eq!(lobbies[1].my_auto_charge_active(), host_allow);
        assert_eq!(lobbies[0].their_auto_charge_active(), host_allow);
        assert!(lobbies[0].set_ready(true) && lobbies[1].set_ready(true));
        run(&mut lobbies, now, 20, &mut |_, _| {});
        load(&mut lobbies, now);
        let agreed = [0, 1].map(|i| started(&mut lobbies[i], now));
        for a in &agreed {
            assert_eq!(a.m.real_op_auto_charge, [false, host_allow]);
        }
    }

    // Non-EXE4.5 rejects 0x61 tag.
    let exe6 = saito_match::testing::exe6_content();
    let rules6 = Arc::new(Rulesets::of(&exe6, "exe6").unwrap());
    let base6 = Settings::new("exe6", TRIPLE_BATTLE, rules6.presets[0].clone());
    let mut bad6 = base6.to_bytes(&exe6);
    bad6.push(0x61);
    assert!(Settings::from_bytes(&exe6, &rules6, &bad6).is_err(), "EXE6 must reject 0x61 tag");
}

/// S-213 & S-222: lobby wire codec round-trips custom Regular MB, EXE6 Tag MB, and EXE5 Dark chip limits.
#[test]
fn custom_limits_regular_tag_and_dark_roundtrip_over_wire() {
    let exe5 = saito_match::testing::exe5_content();
    let rules5 = Rulesets::of(&exe5, "exe5").unwrap();
    let mut s5 = Settings::new("exe5", TRIPLE_BATTLE, rules5.presets[0].clone());
    s5.ruleset.name = saito_match::ruleset::Name::Theirs;
    s5.ruleset.limits.regular_mb = Some(32);
    s5.ruleset.limits.dark_copies = Some(2);
    s5.ruleset.limits.dark_total = Some(5);
    let bytes5 = s5.to_bytes(&exe5);
    let decoded5 = Settings::from_bytes(&exe5, &rules5, &bytes5).unwrap();
    assert_eq!(decoded5.ruleset.limits, s5.ruleset.limits);

    let exe6 = saito_match::testing::exe6_content();
    let rules6 = Rulesets::of(&exe6, "exe6").unwrap();
    let mut s6 = Settings::new("exe6", TRIPLE_BATTLE, rules6.presets[0].clone());
    s6.ruleset.name = saito_match::ruleset::Name::Theirs;
    s6.ruleset.limits.regular_mb = Some(99);
    s6.ruleset.limits.tag_mb = Some(120);
    let bytes6 = s6.to_bytes(&exe6);
    let decoded6 = Settings::from_bytes(&exe6, &rules6, &bytes6).unwrap();
    assert_eq!(decoded6.ruleset.limits, s6.ruleset.limits);
}

#[test]
fn modern_mode_syncs_and_never_leaks_presets_over_wire() {
    let exe6 = saito_match::testing::exe6_content();
    let rules6 = Arc::new(Rulesets::of(&exe6, "exe6").unwrap());
    let builds6 = saito_match::build::Builds::of(&exe6, "exe6").unwrap();
    let side6 = builds6.new_build(&exe6, &builds6.groups[0].id).unwrap();

    let base = Settings::new("exe6", TRIPLE_BATTLE, rules6.presets[0].clone());
    assert!(!base.modern_mode, "new lobbies must always default to Classic Only");
    let base_bytes = base.to_bytes(&exe6);
    let mut enabled = base.clone();
    enabled.modern_mode = true;
    let on_bytes = enabled.to_bytes(&exe6);
    assert_eq!(on_bytes.len(), base_bytes.len() + 1, "0x4C trailer");
    assert_eq!(Settings::from_bytes(&exe6, &rules6, &on_bytes).unwrap(), enabled);
    assert!(!Settings::from_bytes(&exe6, &rules6, &base_bytes).unwrap().modern_mode);

    // Classic room forces modern_players = [false, false] even if a peer sets my_modern = true.
    let now = Instant::now();
    let mut classic = [
        Lobby::new(Role::Host, &exe6, rules6.clone(), base.clone(), side6.clone(), 1, Duration::from_secs(10)),
        Lobby::new(Role::Join, &exe6, rules6.clone(), base.clone(), side6.clone(), 2, Duration::from_secs(10)),
    ];
    classic[0].set_modern_active(true);
    classic[1].set_modern_active(true);
    assert!(!classic[0].my_modern_active());
    assert!(!classic[1].their_modern_active());
    assert!(classic[0].set_ready(true) && classic[1].set_ready(true));
    run(&mut classic, now, 20, &mut |_, _| {});
    load(&mut classic, now);
    let agreed_classic = [0, 1].map(|i| started(&mut classic[i], now));
    assert_eq!(agreed_classic[0].modern_players, [false, false]);
    assert_eq!(agreed_classic[1].modern_players, [false, false]);

    // Host enables modern_mode: joiner sees host's toggle, joiner cannot override it, and per-peer M flags sync cleanly.
    let mut modern = [
        Lobby::new(Role::Host, &exe6, rules6.clone(), base.clone(), side6.clone(), 3, Duration::from_secs(10)),
        Lobby::new(Role::Join, &exe6, rules6.clone(), base, side6, 4, Duration::from_secs(10)),
    ];
    assert!(!modern[1].set_modern_mode(true), "joiner cannot toggle modern_mode");
    assert!(modern[0].set_modern_mode(true));
    modern[1].set_modern_active(true);
    let mut wire_dump = Vec::new();
    run(&mut modern, now, 8, &mut |_, d| wire_dump.extend_from_slice(d));
    assert!(modern[1].settings().modern_mode);
    assert!(!modern[0].my_modern_active());
    assert!(modern[0].their_modern_active());
    assert!(modern[1].my_modern_active());
    assert!(!modern[1].their_modern_active());
    let text = String::from_utf8_lossy(&wire_dump);
    assert!(!text.contains("varswrd") && !text.contains("sonicbom") && !text.contains("neovari"));

    assert!(modern[0].set_ready(true) && modern[1].set_ready(true));
    run(&mut modern, now, 20, &mut |_, _| {});
    load(&mut modern, now);
    let agreed_modern = [0, 1].map(|i| started(&mut modern[i], now));
    assert_eq!(agreed_modern[0].modern_players, [false, true]);
    assert_eq!(agreed_modern[1].modern_players, [false, true]);
}

#[test]
fn exe6_elcpuls2_lc_syncs_over_wire_and_rejects_other_games() {
    let exe6 = saito_match::testing::exe6_content();
    let rules6 = Arc::new(Rulesets::of(&exe6, "exe6").unwrap());
    let builds6 = saito_match::build::Builds::of(&exe6, "exe6").unwrap();
    let side6 = builds6.new_build(&exe6, &builds6.groups[0].id).unwrap();

    let base = Settings::new("exe6", TRIPLE_BATTLE, rules6.presets[0].clone());
    assert!(!base.elcpuls2_lc, "EXE6 lobbies default to Original GBA ElcPuls2");
    let base_bytes = base.to_bytes(&exe6);
    let mut lc = base.clone();
    lc.elcpuls2_lc = true;
    let lc_bytes = lc.to_bytes(&exe6);
    assert_eq!(lc_bytes.len(), base_bytes.len() + 1, "0x62 trailer");
    assert_eq!(Settings::from_bytes(&exe6, &rules6, &lc_bytes).unwrap(), lc);
    assert!(!Settings::from_bytes(&exe6, &rules6, &base_bytes).unwrap().elcpuls2_lc);

    // Non-EXE6 rejects the 0x62 wire tag.
    let exe5 = saito_match::testing::exe5_content();
    let rules5 = Arc::new(Rulesets::of(&exe5, "exe5").unwrap());
    let base5 = Settings::new("exe5", TRIPLE_BATTLE, rules5.presets[0].clone());
    let mut bad5 = base5.to_bytes(&exe5);
    bad5.push(0x62);
    assert!(Settings::from_bytes(&exe5, &rules5, &bad5).is_err());

    // Host toggles elcpuls2_lc in lobby; joiner sees it and agreed Match carries it.
    let now = Instant::now();
    let mut lobbies = [
        Lobby::new(Role::Host, &exe6, rules6.clone(), base.clone(), side6.clone(), 1, Duration::from_secs(10)),
        Lobby::new(Role::Join, &exe6, rules6, base, side6, 2, Duration::from_secs(10)),
    ];
    assert!(!lobbies[1].set_elcpuls2_lc(true), "joiner cannot toggle elcpuls2_lc");
    assert!(lobbies[0].set_elcpuls2_lc(true));
    run(&mut lobbies, now, 8, &mut |_, _| {});
    assert!(lobbies[1].settings().elcpuls2_lc);
    assert!(lobbies[0].set_ready(true) && lobbies[1].set_ready(true));
    run(&mut lobbies, now, 20, &mut |_, _| {});
    load(&mut lobbies, now);
    let agreed = [0, 1].map(|i| started(&mut lobbies[i], now));
    assert!(agreed[0].m.elcpuls2_lc);
    assert!(agreed[1].m.elcpuls2_lc);
}
