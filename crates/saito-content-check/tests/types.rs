//! The content (content/) type-checks, each pack against its
//! declarations; its requires name only modules that are there, each
//! require one its pack may make; and misuse of the API is a type error.

use std::path::Path;

fn pack() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content")
}

#[test]
fn the_content_type_checks_against_the_core_api() {
    let (checked, problems) = saito_content_check::check_content(&pack()).unwrap();
    assert!(checked >= 1000, "found the content's modules ({checked})");
    assert!(problems.is_empty(), "type errors:\n{}", problems.join("\n"));
}

/// docs/design/content-model-v2.md §4.0: a game without its top module, a
/// require of no module, a folder that is no pack, a require of another
/// game's module (game to game, support to game), a support pack reaching
/// for the game's context by itself and a cycle of support packs fail the
/// check with their paths.
#[test]
fn what_the_packs_refuse() {
    let dir = std::env::temp_dir().join(format!("saito-check-{}", std::process::id()));
    let write = |path: &str, text: &str| {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    write("g/manifest.toml", "id = \"g\"\nkind = \"game\"\ndepends = [\"lib\"]\n");
    write("g/init.luau", "require(\"@self/there\")\nrequire(\"@self/gone\")\nrequire(\"./there\")\nrequire(\"@self/chips\")\n");
    // (A folder's name is its init; a commented require is none.)
    write("g/chips/init.luau", "require(\"@self/sword\")\n-- require(\"@self/later\")  -- no use yet\n");
    write("g/chips/sword/init.luau", "return { sword = {} }\n");
    write("g/there.luau", "local y = require(\"./nowhere\")\nlocal z = require(\"@h/x\")\nlocal w = require(\"@lib/x\")\nreturn {}\n");
    write("h/manifest.toml", "id = \"h\"\nkind = \"game\"\n");
    write("h/x.luau", "return {}\n");
    write("lib/manifest.toml", "id = \"lib\"\nkind = \"support\"\ndepends = [\"base\"]\n");
    write(
        "lib/x.luau",
        "local g = require(\"@g/there\")\nlocal _ = asset.sprite(\"x\")\nlocal s = rules.state\nreturn new.kind { id = \"x\" }\n",
    );
    write("base/manifest.toml", "id = \"base\"\nkind = \"support\"\ndepends = [\"lib\"]\n");
    write("stray/x.luau", "return {}\n");
    let problems = saito_content_check::reach(&dir).unwrap();
    let has = |want: &str| assert!(problems.iter().any(|p| p.contains(want)), "{want}: {problems:#?}");
    has("g/init.luau: require(\"@self/gone\"): no module g/gone.luau");
    has("g/init.luau: require(\"./there\") from g:init: leaves pack g");
    has("h/init.luau: game pack h has no top module: its init.luau requires what the game has");
    has("g/there.luau: require(\"./nowhere\"): no module g/nowhere.luau");
    has("g/there.luau: require(\"@h/x\"): h is a game pack, which no other pack requires");
    has("lib/x.luau: require(\"@g/there\"): g is a game pack, which no other pack requires");
    has("lib/x.luau:2: support pack lib reaches for the game's context by itself, `asset`");
    has("lib/x.luau:3: support pack lib reaches for the game's context by itself, `rules`");
    has("lib/x.luau:4: support pack lib reaches for the game's context by itself, `id = \"x\"`");
    has("its `depends` make a cycle: base depends on lib depends on base");
    has("stray/: no manifest.toml; a folder of content/ is a pack");
    assert!(!problems.iter().any(|p| p.starts_with("g/chips/")), "the folder's init and its requires are found: {problems:#?}");
    std::fs::remove_dir_all(&dir).ok();
}

/// The engine's test pack and test content (crates/saito-battle/testdata)
/// type-check against the same definitions, and pass the lints.
#[test]
fn the_test_pack_and_test_content_type_check() {
    let mut checker = saito_content_check::PackChecker::new(&saito_content_check::definitions(&pack(), "exe6").unwrap()).unwrap();
    let mut problems = Vec::new();
    for (name, at_least) in [("pack", 5), ("content", 5)] {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../saito-battle/testdata").join(name);
        let modules = saito_content_check::modules(&dir).unwrap();
        assert!(modules.len() >= at_least, "testdata/{name}: {} modules", modules.len());
        for (path, source) in &modules {
            let full = format!("testdata/{name}/{path}");
            problems.extend(checker.check(&full, source).unwrap());
            // (The lints read a module's path in its root: rules/ holds a
            // game's rules.)
            problems.extend(saito_content_check::lints::lints(path, source).into_iter().map(|p| format!("testdata/{name}/{p}")));
        }
    }
    assert!(problems.is_empty(), "problems:\n{}", problems.join("\n"));
}

/// Small rules for a test: the sections every game states (each any
/// table, to the type), then `more` (its fields, each ending in a comma).
fn rules(more: &str) -> String {
    format!(
        "local _: Rules = {{ chip_use = {{}}, effects = {{}}, flow = {{}}, fresh_stats = {{}}, link_pick = {{}}, panels = {{}}, pools = {{}}, reactions = {{}}, status = {{}}, {more} }}"
    )
}

/// docs/design/content-model-v2.md §3.8: the rules state `chip_use`,
/// `effects`, `flow`, `fresh_stats`, `link_pick`, `panels`, `pools`, `reactions` and
/// `status`, and the type says so: rules without any of them don't type-check, whatever else
/// it states (the load says which field of one is missing).
#[test]
fn rules_without_a_required_section_are_a_type_error() {
    let mut checker = saito_content_check::PackChecker::new(&saito_content_check::definitions(&pack(), "exe6").unwrap()).unwrap();
    let mut check = |source: &str| checker.check("rules/init.luau", &format!("--!strict\n{source}\n")).unwrap();
    let whole = rules("math = { sine = {} },");
    assert_eq!(check(&whole), Vec::<String>::new(), "every required section stated");
    for section in ["chip_use", "effects", "flow", "fresh_stats", "link_pick", "panels", "pools", "reactions", "status"] {
        let without = whole.replace(&format!("{section} = {{}}, "), "");
        assert_ne!(without, whole);
        let problems = check(&without);
        assert!(problems.iter().any(|p| p.contains(section)), "without `{section}`: {problems:?}");
    }
    // A section a game may leave out is no problem, nor are no parts.
    assert_eq!(check(&rules("")), Vec::<String>::new());
}

#[test]
fn misuse_of_the_v2_api_is_a_type_error() {
    let mut checker = saito_content_check::PackChecker::new(&saito_content_check::definitions(&pack(), "exe6").unwrap()).unwrap();
    for (bad, why) in [
        ("local _ = new.kind { id = 'x', pool = 'water', update = function(me: Object) end }", "not a pool"),
        ("local _ = new.kind { id = 'x', pool = 'attack' }", "a kind without its update"),
        ("local _ = asset.sprite(3)", "an asset by number"),
        ("local _ = new.effect { sprite = 'bomb' }", "a sprite by string"),
        ("local function f(me: Object) me:set_attack('shot', 1) end", "an action by name"),
        ("local function f(me: Object) local _ = battle.spawn(me, me.pos) end", "an object for a kind"),
        ("local _ = new.region { panels = { 'front' } }", "a panel that isn't { dx, dy }"),
    ] {
        let problems = checker.check(why, &format!("--!strict\n{bad}\n")).unwrap();
        assert!(!problems.is_empty(), "{why}: `{bad}` should not type-check");
    }
    // (Rules with its sections, so the role is what is wrong.)
    let bad = rules("roles = { actions = { anti_damage_counter = 3 } },");
    let problems = checker.check("a role that isn't an action", &format!("--!strict\n{bad}\n")).unwrap();
    assert!(problems.len() == 1 && problems[0].contains("Action"), "`{bad}`: {problems:?}");
}

#[test]
fn the_numeric_api_that_is_gone_is_a_type_error() {
    let mut checker = saito_content_check::PackChecker::new(&saito_content_check::definitions(&pack(), "exe6").unwrap()).unwrap();
    for (bad, why) in [
        ("local _ = battle.spawn(\"attack\", 8)", "a spawn by pool and index"),
        ("local _ = battle.spawn_kind(\"rock\")", "a spawn by name"),
        ("local function f(me: Object) local _ = me:param(1) end", "a spawn parameter"),
        ("local function f(me: Object) local _ = me:attack_param(1) end", "an attack parameter"),
        ("local function f(me: Object) local _ = me.index end", "a kind by index"),
        ("local function f(me: Object) local _ = me.variant end", "the attack's variant"),
        ("local function f(me: Object) local _: number = me.chip end", "the attack's chip by number"),
        ("local function f(me: Object) me:set_attack(0x12, 2) end", "an action by number"),
        ("local function f(me: Object) me.sprite:load(\"0c-01\") end", "a sprite by number"),
        // (`battle.hand_chip(side, i)` is a hand's chip by handle, a `Chip`: the number it gave is what is gone.)
        ("local _: number = battle.hand_chip(0, 0)", "a hand's chip by number"),
        ("local function f(me: Object) dimming.show_navi_telop(me, 0x123) end", "a telop's chip by number"),
        ("battle.set_linked(0, { chip = 0x123, bonus = 0, damage = 0 })", "a linked record's chip by number"),
        ("local _ = data.rules.sine[1]", "a rule table by number"),
        ("local function f(me: Object) local _ = battle.effect(me.pos, 3) end", "an effect by number"),
        ("battle.play_sound(0x10)", "a sound by number"),
        ("local function f(me: Object) local _ = me.name_id end", "an object's NameID"),
        ("local _ = battle.navi_record(0x1A0)", "an actor record by NameID"),
        ("local function f(me: Object) me:death_hook(0x1A0) end", "a death hook by NameID"),
        ("local _ = battle.attach_point(0x1A0, 3, 0, 0)", "an attach point by NameID"),
        ("local function f(me: Object) me:setup_collision(4, 5, 0) end", "collision types by number"),
    ] {
        let problems = checker.check(why, &format!("--!strict\n{bad}\n")).unwrap();
        assert!(!problems.is_empty(), "{why}: `{bad}` should not type-check");
    }
    // (Rules with their sections, so the role is what is wrong.)
    for (roles, why) in [
        ("roles = { actions = { turn = { legacy = { action = 0x3B } } } },", "a role by action number"),
        ("roles = { kinds = { support = { legacy = { kind = \"support\" } } } },", "a role by kind key"),
    ] {
        let bad = rules(roles);
        let problems = checker.check(why, &format!("--!strict\n{bad}\n")).unwrap();
        assert!(problems.len() == 1 && !problems[0].contains("chip_use"), "{why}: `{bad}`: {problems:?}");
    }
}

#[test]
fn misuse_of_the_core_api_is_a_type_error() {
    let mut checker = saito_content_check::PackChecker::new(&saito_content_check::definitions(&pack(), "exe6").unwrap()).unwrap();
    let ds = r#"local function both(me: Object) return me:held("x") and me:held("y") end"#;
    assert!(checker.check("extra buttons", &format!("--!strict\n{ds}\n")).unwrap().is_empty());
    for (bad, why) in [
        ("local function f(me: Object) me.anmi = 3 end", "misspelled field"),
        ("local function f(me: Object) me:set_lifecycle(\"running\") end", "not a lifecycle state"),
        ("local function f(me: Object) me.sprite.shadow = \"soft\" end", "not a shadow"),
        ("local function f(me: Object) local _ = me.pos + 1 end", "Vec3 plus a number"),
        ("local _ = battle.spawn(\"projectile\", 3)", "not a pool"),
        ("local function f(me: Object) me:set_status(\"usingaction\", true) end", "not a status flag"),
        ("local function f(me: Object) local _ = me:held(\"z\") end", "not a button"),
        // (A panel type is named, by its game's rules, so to the core a name is a string; one none of the game's
        // types has is refused as the battle runs. Its number is no name.)
        ("field.set_type(1, 1, 3)", "a panel type by number"),
        ("local function f(me: Object) me:set_status_timer(\"stun\", 3) end", "not a status timer"),
        ("local _ = data.chips[1]", "not a data field"),
        ("local function f(me: Object) me.drag_step = \"sliding\" end", "not a drag step"),
        (
            "local function f(me: Object) battle.afterimage(me, me.pos, { anim = 0, flip = 0, color_shader = 0, lifetime = 1, shadow = \"soft\" }) end",
            "an afterimage's shadow that isn't one",
        ),
        ("local function f(me: Object) local _ = obstacle.react(me, \"shatters\") end", "not an obstacle crush"),
        ("local function f(me: Object) local _: \"gone\" = obstacle.removal(me) end", "not an obstacle removal"),
        ("local _: ProjectileShot = { kind = 0, damage = 1 }", "a shot without its height"),
        ("local function f(): SideSpecial return \"beast\" end", "not a side special"),
        (
            "local function f(me: Object) battle.form_overlay(me, { sprite = asset.sprite(\"x\"), stepping = \"dimmed\" }) end",
            "not a form overlay stepping",
        ),
        // Subtypes 8, 17, 18 (Wind, Anubis, Otenko) and the obstacle framework.
        ("local function f(me: Object) obstacle.take_hits(me, \"shoved\") end", "not an obstacle push"),
        ("local function f(me: Object) local _ = obstacle.react(me, \"breaks\", \"never\") end", "not a dimming hold"),
        // Dimming chip subtypes 2, 3, 5, 15 and 27.
        ("field.blink(1, 1, 3, 0)", "a blink to a panel type by number"),
        // The Gregar and Falzar chips.
        ("battle.set_hud(\"chips\", false)", "not a HUD field"),
        ("battle.set_hud({ \"gauge\" }, false)", "a list of HUD fields, not one"),
    ] {
        let problems = checker.check(why, &format!("--!strict\n{bad}\n")).unwrap();
        assert!(!problems.is_empty(), "{why}: `{bad}` should not type-check");
    }
}

/// A check of some packs (a game and its support packs, as
/// `saito-content publish` makes) answers for them alone: their type
/// errors and requires, and not another game's problems or a stray folder.
#[test]
fn a_check_of_some_packs_answers_for_them_alone() {
    let dir = std::env::temp_dir().join(format!("saito-check-some-{}", std::process::id()));
    let write = |path: &str, text: &str| {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    write("saito/core.d.luau", "declare level: number\n");
    write("g/manifest.toml", "id = \"g\"\nkind = \"game\"\ndepends = [\"lib\"]\n");
    write("g/init.luau", "local lib = require(\"@lib/x\")\nlocal n: number = level\nlocal s: string = level\nreturn {}\n");
    write("g/there.luau", "require(\"@self/gone\")\nreturn {}\n");
    write("lib/manifest.toml", "id = \"lib\"\nkind = \"support\"\n");
    write("lib/x.luau", "return {}\n");
    write("h/manifest.toml", "id = \"h\"\nkind = \"game\"\n");
    write("h/x.luau", "local s: string = 1\nreturn {}\n");
    write("stray/x.luau", "return {}\n");
    let (checked, problems) = saito_content_check::check_packs(&dir, &["g", "lib"]).unwrap();
    assert_eq!(checked, 3, "g's two modules and lib's: {problems:#?}");
    assert!(problems.iter().any(|p| p.starts_with("g/init.luau:3:")), "g's type error: {problems:#?}");
    assert!(problems.iter().any(|p| p.contains("require(\"@self/gone\")")), "g's require of no module: {problems:#?}");
    assert!(!problems.iter().any(|p| p.contains("h/") || p.contains("stray")), "only g's and lib's: {problems:#?}");
    let (_, problems) = saito_content_check::check_packs(&dir, &["k"]).unwrap();
    assert!(problems.iter().any(|p| p.contains("no pack k")), "{problems:#?}");
    // The whole content's check still answers for all of it.
    let (_, problems) = saito_content_check::check_content(&dir).unwrap();
    assert!(problems.iter().any(|p| p.starts_with("h/")) && problems.iter().any(|p| p.contains("stray")), "{problems:#?}");
    std::fs::remove_dir_all(&dir).ok();
}

/// Each game's lock (depends.lock) names the commits its support packs'
/// submodules are at: a game goes with the exelib it was checked against.
/// (Where the support packs are no git checkouts, there's nothing to see.)
#[test]
fn the_games_go_with_the_support_packs_checked_out() {
    let (problems, notes) = saito_content_check::locks(&pack(), None).unwrap();
    assert!(problems.is_empty(), "locks:\n{}", problems.join("\n"));
    if notes.is_empty() {
        assert!(saito_content_api::packs::read_lock(&pack(), "exe6").unwrap().contains_key("exelib"), "exe6 locks exelib");
    }
}

/// A lock that names another commit than the support pack's checkout is
/// refused with both commits; a support pack that is no git checkout (a
/// bundle's folder) is a note, and its locks aren't judged.
#[test]
fn a_lock_on_another_commit_is_refused() {
    let dir = std::env::temp_dir().join(format!("saito-check-lock-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let write = |path: &str, text: &str| {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    write("g/manifest.toml", "id = \"g\"\nkind = \"game\"\ndepends = [\"lib\"]\n");
    write("lib/manifest.toml", "id = \"lib\"\nkind = \"support\"\n");
    write("g/depends.lock", &format!("lib = \"{}\"\n", "a".repeat(40)));
    let (problems, notes) = saito_content_check::locks(&dir, None).unwrap();
    assert!(problems.is_empty() && notes.len() == 1 && notes[0].starts_with("lib/: no git checkout"), "{problems:?} {notes:?}");
    let git = |args: &[&str]| assert!(std::process::Command::new("git").arg("-C").arg(dir.join("lib")).args(args).status().unwrap().success());
    git(&["init", "-q"]);
    git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "x"]);
    let head = String::from_utf8(std::process::Command::new("git").arg("-C").arg(dir.join("lib")).args(["rev-parse", "HEAD"]).output().unwrap().stdout).unwrap();
    let (problems, notes) = saito_content_check::locks(&dir, None).unwrap();
    assert!(notes.is_empty(), "{notes:?}");
    assert!(
        problems.len() == 1 && problems[0].contains(&format!("locks lib at {}, and lib is at {}", "a".repeat(40), head.trim())),
        "{problems:?}"
    );
    write("g/depends.lock", &format!("lib = \"{}\"\n", head.trim()));
    assert_eq!(saito_content_check::locks(&dir, None).unwrap(), (Vec::new(), Vec::new()));
    std::fs::remove_dir_all(&dir).ok();
}

/// Modules not reachable from a game pack's `init.luau` (and support pack
/// modules not reached by any game pack on a full check) are reported as
/// unreachable so refactors cannot leave dead files behind.
#[test]
fn unreachable_modules_are_reported() {
    let dir = std::env::temp_dir().join(format!("saito-check-orphan-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let write = |path: &str, text: &str| {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    write("saito/core.d.luau", "");
    write("g/manifest.toml", "id = \"g\"\nkind = \"game\"\ndepends = [\"lib\"]\n");
    write("g/init.luau", "local _ = require(\"@self/used\")\nreturn {}\n");
    write("g/used.luau", "local _ = require(\"@lib/used\")\nreturn {}\n");
    write("g/orphan.luau", "return {}\n");
    write("lib/manifest.toml", "id = \"lib\"\nkind = \"support\"\n");
    write("lib/used.luau", "local _ = require(\"./helper\")\nreturn {}\n");
    write("lib/helper.luau", "return {}\n");
    write("lib/orphan.luau", "return {}\n");

    let problems = saito_content_check::reach(&dir).unwrap();
    assert!(problems.iter().any(|p| p.contains("g/orphan.luau: unreachable module")), "{problems:#?}");
    assert!(problems.iter().any(|p| p.contains("lib/orphan.luau: unreachable support module")), "{problems:#?}");
    assert!(
        !problems.iter().any(|p| p.contains("g/used.luau") || p.contains("lib/used.luau") || p.contains("lib/helper.luau")),
        "reachable modules must not be flagged: {problems:#?}"
    );

    // A partial check (`check_packs`) still flags game-pack orphans, without
    // flagging support-pack modules that another game might require.
    let (_, partial) = saito_content_check::check_packs(&dir, &["g", "lib"]).unwrap();
    assert!(partial.iter().any(|p| p.contains("g/orphan.luau: unreachable module")), "{partial:#?}");
    assert!(!partial.iter().any(|p| p.contains("lib/orphan.luau")), "{partial:#?}");

    std::fs::remove_dir_all(&dir).ok();
}
