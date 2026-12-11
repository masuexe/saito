//! Regression tests for destructive, gameplay, and visual glitch fixes across EXE4, EXE5, and EXE6.

use super::*;
use saito_battle::battle::battle_flags;
use saito_battle::dimming::DimmingState;
use saito_battle::input::{PlayerTick, keys};

/// Helper: start a live battle for `game` and advance to fighting mode, clearing random NaviCust supports.
fn start_fight(content: &Arc<Content>, game: &str) -> saito_battle::Battle {
    let mut m = crate::pick::live(content, game, 1, None).unwrap();
    let megaman = crate::ids::navi(content, game, "megaman").unwrap();
    for s in &mut m.sides {
        s.set_fact(content, "navi", &[Fact::Value(Value::Def(Registry::Navi, megaman.0))]).unwrap();
    }
    let mut setup = m.round(content, 0x1234);
    setup.custom_screen_limit = Some(1);
    let mut b = saito_battle::Battle::new(setup, content.clone());
    fight(&mut b);
    for side in 0..2 {
        b.stats[side].support = None;
        b.stats[side].bugs = Default::default();
    }
    b
}

/// Advance until no dimming is active (at least one tick).
fn wait_undimmed(b: &mut saito_battle::Battle) {
    for _ in 0..600 {
        b.tick(&Default::default(), Default::default());
        if !b.is_dimmed() && b.dimming.iter().all(|d| d.state == DimmingState::Idle) {
            break;
        }
    }
    assert!(!b.is_dimmed(), "dimming did not finish in 600 ticks");
}

/// Put a single chip into `side`'s hand at cursor 0 with explicit base damage and Atk+ bonus.
fn give_chip(b: &mut saito_battle::Battle, side: usize, chip: saito_content_api::ChipHandle, damage: u16, bonus: u16) {
    b.hands[side].cursor = 0;
    b.hands[side].ids[0] = Some(chip);
    b.hands[side].ids[1] = None;
    b.hands[side].damage[0] = damage;
    b.hands[side].attack_bonus[0] = bonus;
    b.hands[side].charge_bonus[0] = 0;
    b.hands[side].modifiers[0] = 0;
}

/// EXE4: Full Synchro (2x) Roll hitting opponent's AntiRecv must NOT deal 49,152+ instant-kill damage.
#[test]
fn exe4_roll_2x_anti_recovery_does_not_instant_kill() {
    let content = exe4_content();
    let mut m = crate::pick::live(&content, "exe4", 1, None).unwrap();
    let megaman = crate::ids::navi(&content, "exe4", "megaman").unwrap();
    for s in &mut m.sides {
        s.set_fact(&content, "navi", &[Fact::Value(Value::Def(Registry::Navi, megaman.0))]).unwrap();
        s.set_fact(&content, "karma", &number(500)).unwrap();
    }
    let mut setup = m.round(&content, 0x1234);
    setup.custom_screen_limit = Some(1);
    let mut b = saito_battle::Battle::new(setup, content.clone());
    fight(&mut b);
    for side in 0..2 {
        b.stats[side].support = None;
        b.stats[side].bugs = Default::default();
    }
    let roll = crate::ids::chip(&content, "exe4", "roll").unwrap();
    let antirecv = crate::ids::chip(&content, "exe4", "antirecv").unwrap();

    // Side 1 sets AntiRecv; Side 0 enters Full Synchro (mood 0xFF) and uses Roll (base 20).
    give_chip(&mut b, 1, antirecv, 0, 0);
    b.tick(&[Default::default(), PlayerTick { held: keys::A, ..Default::default() }], Default::default());
    wait_undimmed(&mut b);
    assert_eq!(b.linked[1].chip, Some(antirecv), "side 1 should have AntiRecv armed");

    let p0 = b.player(0).unwrap();
    let pos0 = b.objects.get(p0).panel;
    let normal = content.rules().panels.named("normal").unwrap();
    b.set_panel_type(pos0.x, pos0.y, normal);
    let start_hp = b.objects.get(p0).hp;
    assert!(start_hp >= 500);
    b.stats[0].mood = 0xFF; // Full Synchro -> 0x8000 bit set on Roll
    give_chip(&mut b, 0, roll, 20, 0);
    b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, Default::default()], Default::default());
    wait_undimmed(&mut b);

    let end_hp = b.objects.get(p0).hp;
    let taken = start_hp - end_hp;
    assert_eq!(taken, 60, "2x Roll1 vs AntiRecv should deal 60 damage (not 49,182 instant kill), got {taken}");
}

/// EXE4: MetlGer1 with Atk+10 must apply the +10 bonus to the spawned gear's damage.
#[test]
fn exe4_metalgear_applies_plus_chip_bonus() {
    let content = exe4_content();
    let mut b = start_fight(&content, "exe4");
    let metlger1 = crate::ids::chip(&content, "exe4", "metlger1").unwrap();

    give_chip(&mut b, 0, metlger1, 100, 10);
    b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, Default::default()], Default::default());

    let mut gear_damage = None;
    for _ in 0..200 {
        b.tick(&Default::default(), Default::default());
        for r in b.objects.in_order() {
            if b.local_kind_key(r) == "gear" {
                gear_damage = Some(b.objects.get(r).damage);
                break;
            }
        }
        if gear_damage.is_some() {
            break;
        }
    }
    assert_eq!(gear_damage, Some(110), "MetlGer1 (100) + Atk+10 should spawn a 110-damage gear");
}

/// EXE5: ResetBom (Uninstall) swallowed by AntiDmg must NOT strip NaviCust body programs.
#[test]
fn exe5_antidmg_blocks_resetbom_uninstall() {
    let content = exe5_content();
    let mut b = start_fight(&content, "exe5");
    let antidmg = crate::ids::chip(&content, "exe5", "antidmg").unwrap();
    let resetbom = crate::ids::chip(&content, "exe5", "resetbom").unwrap();

    // Give side 1 SuperArmor + AirShoes + FloatShoes and clear any barrier.
    b.stats[1].super_armor = true;
    b.stats[1].air_shoes = true;
    b.stats[1].float_shoes = true;

    // Position players 3 columns apart on the same row so ResetBom lands directly on side 1.
    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    for (p, x, y) in [(p0, 2, 2), (p1, 5, 2)] {
        b.objects.get_mut(p).panel = saito_battle::object::PanelPos { x, y };
        let (cx, cy) = saito_battle::kinds::player::panel_coordinates(x, y);
        b.objects.get_mut(p).pos = saito_battle::object::Vec3 { x: cx, y: cy, z: 0 };
        if let Some(c) = b.objects.get(p).collision {
            b.collision.get_mut(c).panel = saito_battle::object::PanelPos { x, y };
            b.collision.get_mut(c).barrier = 0;
        }
    }

    // Side 1 arms AntiDmg.
    give_chip(&mut b, 1, antidmg, 100, 0);
    b.tick(&[Default::default(), PlayerTick { held: keys::A, ..Default::default() }], Default::default());
    wait_undimmed(&mut b);
    assert_eq!(b.linked[1].chip, Some(antidmg));

    // Side 0 throws ResetBom (damage 100) at side 1.
    give_chip(&mut b, 0, resetbom, 100, 0);
    b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, Default::default()], Default::default());
    for _ in 0..120 {
        b.tick(&Default::default(), Default::default());
    }

    assert!(b.linked[1].chip.is_none(), "AntiDmg should have triggered on ResetBom");
    assert!(b.stats[1].super_armor, "AntiDmg-blocked ResetBom must not strip SuperArmor");
    assert!(b.stats[1].air_shoes, "AntiDmg-blocked ResetBom must not strip AirShoes");
}

/// EXE5: DarkInvis / DarkSoul auto-battle drive ignores manual B button presses (no Controllable Dark Soul).
#[test]
fn exe5_darkinvis_ignores_manual_buster_input() {
    let content = exe5_content();
    let mut b = start_fight(&content, "exe5");
    let p0 = b.player(0).unwrap();
    let aid = b.objects.get(p0).actor.unwrap();
    b.actors.get_mut(aid).status |= saito_battle::actor::status::NO_CHARGE;
    b.actors.get_mut(aid).no_charge_timer = 300;

    // Press and release B; no BUSTER request should be raised while NO_CHARGE is set.
    b.tick(&[PlayerTick { held: keys::B, ..Default::default() }, Default::default()], Default::default());
    b.tick(&[Default::default(), Default::default()], Default::default());
    let req = b.actors.get(aid).requests;
    assert_eq!(
        req & (saito_battle::actor::request::BUSTER | saito_battle::actor::request::CHARGED_SHOT),
        0,
        "manual B button must not fire buster during EXE5 NO_CHARGE drive"
    );
}

/// EXE5: Custom HP Bug (DarkCirc bug code 0x54, arg 50) must not wrap modulo 256 (300 -> 44).
#[test]
fn exe5_custom_hp_bug_does_not_wrap_at_256() {
    let content = exe5_content();
    let mut b = start_fight(&content, "exe5");
    for _ in 0..6 {
        saito_battle::kinds::player::take_navi_bug(&mut b, 0, (50u16 << 8) | 0x54);
    }
    assert_eq!(b.stats[0].bugs.custom_damage, 300, "6x 50 custom HP bug must be 300, not 44");
}

/// EXE6: Roll triggering AntiRecv must set `no_cut_in = true`, matching non-dimming recovery chips.
#[test]
fn exe6_roll_anti_recovery_sets_no_cut_in() {
    let content = exe6_content();
    let mut b = start_fight(&content, "exe6");
    let roll = crate::ids::chip(&content, "exe6", "roll").unwrap();
    let antirecv = crate::ids::chip(&content, "exe6", "antirecv").unwrap();

    give_chip(&mut b, 1, antirecv, 0, 0);
    b.tick(&[Default::default(), PlayerTick { held: keys::A, ..Default::default() }], Default::default());
    wait_undimmed(&mut b);
    assert_eq!(b.linked[1].chip, Some(antirecv));

    give_chip(&mut b, 0, roll, 20, 0);
    b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, Default::default()], Default::default());

    let mut saw_no_cut_in = false;
    for _ in 0..60 {
        b.tick(&Default::default(), Default::default());
        if b.dimming[0].state != DimmingState::Idle {
            assert!(b.dimming[0].no_cut_in, "Roll-triggered AntiRecv must set no_cut_in = true");
            saw_no_cut_in = true;
            break;
        }
    }
    assert!(saw_no_cut_in, "Roll should have triggered AntiRecv dimming");
}

/// EXE6: DoubleHero with 31/32 Actor slots occupied must abort cleanly instead of panicking.
#[test]
fn exe6_doublehero_full_actor_pool_does_not_crash() {
    let content = exe6_content();
    let mut b = start_fight(&content, "exe6");
    let dblhero = crate::ids::chip(&content, "exe6", "dblhero").unwrap();

    // Fill actor pool to 31/32 so MegaMan's clone takes the last slot (32/32) and ProtoMan fails to spawn.
    let mut filled = 0;
    let p0 = b.player(0).unwrap();
    let sprite = b.objects.sprite(p0).id.unwrap();
    while b.objects.in_order().filter(|r| matches!(r.pool, saito_battle::object::Pool::Actor)).count() < 31 {
        let Some(_) = saito_battle::kinds::idle_overlay::spawn(&mut b, p0, sprite) else { break };
        filled += 1;
    }
    assert!(filled > 0);

    give_chip(&mut b, 0, dblhero, 60, 0);
    b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, Default::default()], Default::default());
    for _ in 0..180 {
        b.tick(&Default::default(), Default::default());
    }
    assert!(!b.is_dimmed(), "DoubleHero should cleanly undim and exit when Actor pool is full");
}

/// EXE6: TomahawkMan and Puffy patch card BubbleSpread must clear `extra` so Atk+10 does not boost B-charge.
#[test]
fn exe6_tomahawkman_and_puffy_b_charge_clear_extra() {
    let content = exe6_content();
    // 1) TomahawkMan
    let mut m = crate::pick::live(&content, "exe6", 1, None).unwrap();
    let tmhk = crate::ids::navi(&content, "exe6", "tomahawkman").unwrap();
    m.sides[0].set_fact(&content, "navi", &[Fact::Value(Value::Def(Registry::Navi, tmhk.0))]).unwrap();
    let mut setup = m.round(&content, 0x1234);
    setup.custom_screen_limit = Some(1);
    let mut b = saito_battle::Battle::new(setup, content.clone());
    fight(&mut b);
    let p0 = b.player(0).unwrap();
    let aid = b.objects.get(p0).actor.unwrap();
    b.actors.get_mut(aid).attack.extra = 30;
    b.actors.get_mut(aid).requests |= saito_battle::actor::request::CHARGED_SHOT;
    b.tick(&Default::default(), Default::default());
    assert_eq!(b.actors.get(aid).attack.extra, 0, "TomahawkMan charge setup must clear extra");

    // 2) Puffy patch card (BubbleSpread)
    let mut m2 = crate::pick::live(&content, "exe6", 1, None).unwrap();
    let mm = crate::ids::navi(&content, "exe6", "megaman").unwrap();
    let puffy = crate::testing::patch_cards(&content, "exe6", "puffy");
    m2.sides[0].set_fact(&content, "navi", &[Fact::Value(Value::Def(Registry::Navi, mm.0))]).unwrap();
    m2.sides[0].set_fact(&content, "patch_cards", &puffy).unwrap();
    let mut setup2 = m2.round(&content, 0x1234);
    setup2.custom_screen_limit = Some(1);
    let mut b2 = saito_battle::Battle::new(setup2, content.clone());
    fight(&mut b2);
    let p0_2 = b2.player(0).unwrap();
    let aid2 = b2.objects.get(p0_2).actor.unwrap();
    b2.actors.get_mut(aid2).attack.extra = 30;
    b2.actors.get_mut(aid2).requests |= saito_battle::actor::request::CHARGED_SHOT;
    b2.tick(&Default::default(), Default::default());
    assert_eq!(b2.actors.get(aid2).attack.extra, 0, "Puffy BubbleSpread charge setup must clear extra");
}

/// EXE6: Cross break finishing while a dimming controller (e.g. ElementTrap) is active must NOT clear DIMMED.
#[test]
fn exe6_cross_break_preserves_dimmed_flag_when_dimming_active() {
    let content = exe6_content();
    let mut b = start_fight(&content, "exe6");
    let p0 = b.player(0).unwrap();
    let aid = b.objects.get(p0).actor.unwrap();
    let heat = crate::ids::form(&content, "exe6", "heatcross").unwrap();
    b.stats[0].form = heat;
    b.actors.get_mut(aid).requests |= saito_battle::actor::request::WEAKNESS_HIT;
    b.dimming[1].state = DimmingState::Running;
    b.set_flags(battle_flags::DIMMED);

    for _ in 0..40 {
        b.tick(&Default::default(), Default::default());
    }
    assert!(
        b.is_dimmed(),
        "break_form must not clear battle_flags::DIMMED while a dimming controller is active"
    );
}

/// EXE5: Dying VDoll (killed while dimmed) + Poltergeist must finish cleanly without softlocking.
#[test]
fn exe5_vdoll_poltergeist_does_not_softlock() {
    let content = exe5_content();
    let mut b = start_fight(&content, "exe5");
    let vdoll = crate::ids::chip(&content, "exe5", "vdoll").unwrap();
    let poltrgst = crate::ids::chip(&content, "exe5", "poltrgst").unwrap();

    // Place VDoll on field.
    give_chip(&mut b, 0, vdoll, 0, 0);
    b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, Default::default()], Default::default());
    for _ in 0..60 {
        b.tick(&Default::default(), Default::default());
    }
    let doll = b
        .objects
        .in_order()
        .find(|&r| b.local_kind_key(r) == "vdoll/doll")
        .expect("VDoll should be on field");
    // Simulate VDoll being killed during dimming (HP=0, DEAD flag, Action::Destroyed=2, waiting for undim).
    b.objects.get_mut(doll).hp = 0;
    b.objects.get_mut(doll).action = 2;
    if let Some(c) = b.objects.get(doll).collision {
        b.collision.get_mut(c).f1 |= saito_battle::collision::f1::DEAD;
    }

    // Now side 1 fires Poltergeist; it must NOT lock up waiting on the dead VDoll.
    give_chip(&mut b, 1, poltrgst, 200, 0);
    b.tick(&[Default::default(), PlayerTick { held: keys::A, ..Default::default() }], Default::default());
    wait_undimmed(&mut b);
}

/// EXE6: Once AntiDmg triggers (e.g. during a dimming attack), overwriting or clearing
/// `linked[side]` before the counter starts must not override or zero the counter's damage.
#[test]
fn exe6_trap_damage_override_uses_triggered_snapshot() {
    let content = exe6_content();
    let mut b = start_fight(&content, "exe6");
    let antidmg = crate::ids::chip(&content, "exe6", "antidmg").unwrap();
    let protoman = crate::ids::chip(&content, "exe6", "protoman").unwrap();

    // Clear barriers on side 1.
    let p1 = b.player(1).unwrap();
    if let Some(c) = b.objects.get(p1).collision {
        b.collision.get_mut(c).barrier = 0;
    }

    give_chip(&mut b, 1, antidmg, 100, 0);
    b.tick(&[Default::default(), PlayerTick { held: keys::A, ..Default::default() }], Default::default());
    wait_undimmed(&mut b);
    assert_eq!(b.linked[1].chip, Some(antidmg));

    // Side 0 uses ProtoMan (dimming attack) so AntiDmg triggers while dimmed and snapshots
    // `linked[1]` before `reactive::counter` can run after undim.
    give_chip(&mut b, 0, protoman, 130, 0);
    b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, Default::default()], Default::default());

    let aid1 = b.objects.get(p1).actor.unwrap();
    let mut snapshot_tested = false;
    for _ in 0..240 {
        b.tick(&Default::default(), Default::default());
        if b.triggered_linked[1].is_some() {
            // Simulate Cursor breaking or a new trap overwriting `linked[1]` before counter runs.
            b.clear_linked(1);
            snapshot_tested = true;
            break;
        }
    }
    assert!(snapshot_tested, "AntiDmg should snapshot linked[1] on trigger");

    // Advance until dimming ends and the counter executes; verify it kept 100 damage rather than 0.
    let mut counter_dmg = None;
    for _ in 0..120 {
        b.tick(&Default::default(), Default::default());
        let a = b.actors.get(aid1);
        if a.attack.damage == 100 {
            counter_dmg = Some(a.attack.damage);
            break;
        }
    }
    assert_eq!(counter_dmg, Some(100), "triggered AntiDmg counter must keep 100 damage after linked[1] cleared");
}

/// EXE4: ColdMan's punched IceCube sliding across its own caster's panel must pass through
/// harmlessly (no friendly fire) and still damage the opponent.
#[test]
fn exe4_coldman_ice_cube_does_not_hit_caster() {
    let content = exe4_content();
    let mut m = crate::pick::live(&content, "exe4", 1, None).unwrap();
    let megaman = crate::ids::navi(&content, "exe4", "megaman").unwrap();
    for s in &mut m.sides {
        s.set_fact(&content, "navi", &[Fact::Value(Value::Def(Registry::Navi, megaman.0))]).unwrap();
        s.set_fact(&content, "karma", &number(500)).unwrap();
    }
    let mut setup = m.round(&content, 0x1234);
    setup.custom_screen_limit = Some(1);
    let mut b = saito_battle::Battle::new(setup, content.clone());
    fight(&mut b);
    for side in 0..2 {
        b.stats[side].support = None;
        b.stats[side].bugs = Default::default();
    }

    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    let normal = content.rules().panels.named("normal").unwrap();
    for x in 1..=6 {
        b.set_panel_type(x, 2, normal);
    }
    // Put P0 at (1, 2) to place RockCube at (2, 2), then move P0 ahead to (3, 2) and P1 to (5, 2).
    let set_pos = |b: &mut saito_battle::Battle, p: saito_battle::object::ObjectRef, x: u8, y: u8| {
        b.objects.get_mut(p).panel = saito_battle::object::PanelPos { x, y };
        let (cx, cy) = saito_battle::kinds::player::panel_coordinates(x, y);
        b.objects.get_mut(p).pos = saito_battle::object::Vec3 { x: cx, y: cy, z: 0 };
        if let Some(c) = b.objects.get(p).collision {
            b.collision.get_mut(c).panel = saito_battle::object::PanelPos { x, y };
            b.collision.get_mut(c).barrier = 0;
        }
    };
    set_pos(&mut b, p0, 1, 2);
    set_pos(&mut b, p1, 5, 2);

    let rockcube = crate::ids::chip(&content, "exe4", "rockcube").unwrap();
    let coldman = crate::ids::chip(&content, "exe4", "coldman").unwrap();
    give_chip(&mut b, 0, rockcube, 0, 0);
    b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, Default::default()], Default::default());
    wait_undimmed(&mut b);

    // Move P0 to (3, 2), right in front of the RockCube at (2, 2), leaving (1, 2) open for ColdMan.
    set_pos(&mut b, p0, 3, 2);
    let p0_hp_before = b.objects.get(p0).hp;
    let p1_hp_before = b.objects.get(p1).hp;

    give_chip(&mut b, 0, coldman, 100, 0);
    b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, Default::default()], Default::default());
    wait_undimmed(&mut b);
    // Let any post-dimming ticks settle damage if needed.
    for _ in 0..20 {
        b.tick(&Default::default(), Default::default());
    }

    assert_eq!(b.objects.get(p0).hp, p0_hp_before, "ColdMan IceCube must not deal friendly-fire damage to caster");
    assert!(
        b.objects.get(p1).hp < p1_hp_before,
        "ColdMan IceCube should pass past caster and hit opponent (p1 hp: {} -> {}, p1 panel: {:?})",
        p1_hp_before,
        b.objects.get(p1).hp,
        b.objects.get(p1).panel,
    );
}

/// EXE4: DeltaRay has the `navi` flag so it can be boosted by Navi+20 and turned by AntiNavi.
#[test]
fn exe4_deltaray_has_navi_flag_and_triggers_anti_navi() {
    let content = exe4_content();
    let deltaray = crate::ids::chip(&content, "exe4", "deltaray").unwrap();
    assert!(
        content.chip(deltaray).flags.has(saito_battle::content::ChipFlags::NAVI),
        "EXE4 DeltaRay must carry ChipFlags::NAVI (boostable by Navi+20)"
    );

    let mut m = crate::pick::live(&content, "exe4", 1, None).unwrap();
    let megaman = crate::ids::navi(&content, "exe4", "megaman").unwrap();
    for s in &mut m.sides {
        s.set_fact(&content, "navi", &[Fact::Value(Value::Def(Registry::Navi, megaman.0))]).unwrap();
        s.set_fact(&content, "karma", &number(500)).unwrap();
    }
    let mut setup = m.round(&content, 0x1234);
    setup.custom_screen_limit = Some(1);
    let mut b = saito_battle::Battle::new(setup, content.clone());
    fight(&mut b);
    for side in 0..2 {
        b.stats[side].support = None;
        b.stats[side].bugs = Default::default();
    }

    let antinavi = crate::ids::chip(&content, "exe4", "antinavi").unwrap();
    give_chip(&mut b, 1, antinavi, 0, 0);
    b.tick(&[Default::default(), PlayerTick { held: keys::A, ..Default::default() }], Default::default());
    wait_undimmed(&mut b);
    assert_eq!(b.linked[1].chip, Some(antinavi));

    let p0 = b.player(0).unwrap();
    let p0_hp_before = b.objects.get(p0).hp;
    give_chip(&mut b, 0, deltaray, 260, 0);
    b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, Default::default()], Default::default());
    wait_undimmed(&mut b);

    assert!(b.linked[1].chip.is_none(), "AntiNavi should have sprung and turned DeltaRay");
    assert!(b.objects.get(p0).hp < p0_hp_before, "Turned DeltaRay should strike its original caster");
}

/// EXE4: Standard Navi-summoning chips (RollAro1-3, GutPnch1-3, HawkCut1-3, NumbrBl1-3)
/// do NOT have ChipFlags::NAVI (not boostable by Navi+20), yet DO trigger opponent AntiNavi,
/// matching original GBA EXE4 (0x08008F61 / 0x08008F80).
#[test]
fn exe4_standard_navi_summons_trigger_anti_navi_without_navi_plus() {
    let content = exe4_content();
    let antinavi = crate::ids::chip(&content, "exe4", "antinavi").unwrap();

    for key in ["rollaro1", "gutpnch1", "hawkcut1", "numbrbl1"] {
        let chip = crate::ids::chip(&content, "exe4", key).unwrap();
        assert!(
            !content.chip(chip).flags.has(saito_battle::content::ChipFlags::NAVI),
            "EXE4 {key} must not have ChipFlags::NAVI (must not take Navi+20)"
        );

        let mut m = crate::pick::live(&content, "exe4", 1, None).unwrap();
        let megaman = crate::ids::navi(&content, "exe4", "megaman").unwrap();
        for s in &mut m.sides {
            s.set_fact(&content, "navi", &[Fact::Value(Value::Def(Registry::Navi, megaman.0))]).unwrap();
            s.set_fact(&content, "karma", &number(500)).unwrap();
        }
        let mut setup = m.round(&content, 0x1234);
        setup.custom_screen_limit = Some(1);
        let mut b = saito_battle::Battle::new(setup, content.clone());
        fight(&mut b);
        for side in 0..2 {
            b.stats[side].support = None;
            b.stats[side].bugs = Default::default();
        }

        give_chip(&mut b, 1, antinavi, 0, 0);
        b.tick(&[Default::default(), PlayerTick { held: keys::A, ..Default::default() }], Default::default());
        wait_undimmed(&mut b);
        assert_eq!(b.linked[1].chip, Some(antinavi));

        give_chip(&mut b, 0, chip, 50, 0);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, Default::default()], Default::default());
        wait_undimmed(&mut b);

        assert!(b.linked[1].chip.is_none(), "AntiNavi must spring on EXE4 Standard Navi summon {key}");
    }
}

/// Every absorbable field object in EXE5 and EXE6 must define a `look` (even
/// `{ anim = 0, palette = 0, shadow = false }` for a `none` row of
/// `0x0801D6B0` / `byte_8021220`), or CosmoMan / DustMan stops the battle when
/// dropping it back.
#[test]
fn absorbable_field_objects_have_a_look() {
    use saito_battle::content::IdentityClass;
    for (name, content) in [("exe5", exe5_content()), ("exe6", exe6_content())] {
        let missing: Vec<&str> = content
            .defs
            .identities
            .iter()
            .filter(|id| id.class == IdentityClass::FieldObject && id.scrap && id.look.is_none())
            .map(|id| id.key.as_str())
            .collect();
        assert!(missing.is_empty(), "{name}: absorbable field objects missing `look`: {missing:?}");
    }
}

/// EXE5: BoyBomb (NameID 0xD4) absorbed by CosmoMan must fall back to CosmoMan's
/// own meteor look cleanly instead of stopping the battle.
#[test]
fn exe5_cosmoman_absorbs_boybomb_without_stopping() {
    let content = exe5_content();
    let mut b = start_fight(&content, "exe5");
    let boybomb1 = crate::ids::chip(&content, "exe5", "boybomb1").unwrap();
    let cosmoman = crate::ids::chip(&content, "exe5", "cosmoman").unwrap();

    b.hands[0].cursor = 0;
    b.hands[0].ids = [Some(boybomb1), Some(cosmoman), None, None, None, None];
    b.hands[0].damage = [content.chip(boybomb1).damage, content.chip(cosmoman).damage, 0, 0, 0, 0];
    b.hands[0].attack_bonus = [0; 6];
    b.hands[0].charge_bonus = [0; 6];

    for _ in 0..10 {
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, Default::default()], Default::default());
        assert!(!b.is_stopped(), "engine stopped after BoyBomb1: {:?}", b.round_end());
        if b.hands[0].cursor == 1 {
            break;
        }
    }
    assert_eq!(b.hands[0].cursor, 1, "BoyBomb1 should have been used");

    for _ in 0..200 {
        b.tick(&Default::default(), Default::default());
        assert!(!b.is_stopped(), "engine stopped waiting for BoyBomb1: {:?}", b.round_end());
        if !b.is_dimmed() && b.hands[0].cursor == 1 {
            b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, Default::default()], Default::default());
            assert!(!b.is_stopped(), "engine stopped triggering CosmoMan: {:?}", b.round_end());
            if b.hands[0].cursor == 2 {
                break;
            }
        }
    }
    assert_eq!(b.hands[0].cursor, 2, "CosmoMan should have been used");

    let hp_before = b.objects.get(b.player(1).unwrap()).hp;
    for _ in 0..420 {
        b.tick(&Default::default(), Default::default());
        assert!(!b.is_stopped(), "engine stopped during CosmoMan meteors: {:?}", b.round_end());
    }
    let hp_after = b.objects.get(b.player(1).unwrap()).hp;
    assert!(hp_after < hp_before, "CosmoMan's meteors should have hit side 1 ({hp_before} -> {hp_after})");
}

/// EXE4: DarkSoul auto-battle targets `field.object_slot(other, 3)` first; BodyGuard's
/// striker occupies slot 3 with no collision data, so placement checks must guard
/// `has_collision` instead of stopping the battle.
#[test]
fn exe4_dark_soul_handles_bodyguard_striker_without_collision() {
    let content = exe4_content();
    let mut m = crate::pick::live(&content, "exe4", 3, None).unwrap();
    let cannon = crate::ids::chip(&content, "exe4", "cannon").unwrap();
    let thunder1 = crate::ids::chip(&content, "exe4", "thunder1").unwrap();
    let bodygrd = crate::ids::chip(&content, "exe4", "bodygrd").unwrap();
    let place = Fact::Record(vec![("chip", Fact::Value(Value::Def(Registry::Chip, thunder1.0)))]);
    m.sides[0].set_fact(&content, "karma", &number(0)).unwrap();
    m.sides[0].set_fact(&content, "auto_battle_places", &[place.clone(), place.clone(), place.clone(), place]).unwrap();
    let mut setup = m.round(&content, 0x5EED);
    setup.custom_screen_limit = Some(1);
    let mut b = saito_battle::Battle::new(setup, content.clone());
    fight(&mut b);

    let p0 = b.player(0).unwrap();
    let base_form = b.stats[0].form;
    b.objects.get_mut(p0).hp = 1;
    b.hands[1].cursor = 0;
    b.hands[1].ids = [Some(cannon), Some(bodygrd), None, None, None, None];
    b.hands[1].damage = [content.chip(cannon).damage, content.chip(bodygrd).damage, 0, 0, 0, 0];
    b.hands[1].attack_bonus = [0; 6];
    b.hands[1].charge_bonus = [0; 6];

    for _ in 0..10 {
        b.tick(&[Default::default(), PlayerTick { held: keys::A, ..Default::default() }], Default::default());
        assert!(!b.is_stopped(), "engine stopped firing Cannon: {:?}", b.round_end());
        if b.hands[1].cursor == 1 {
            break;
        }
    }
    assert_eq!(b.hands[1].cursor, 1, "side 1 should have fired Cannon");

    for _ in 0..240 {
        b.tick(&Default::default(), Default::default());
        assert!(!b.is_stopped(), "engine stopped during DarkSoul entry: {:?}", b.round_end());
        if !b.is_dimmed() && b.hands[1].cursor == 1 && b.stats[0].form != base_form {
            b.tick(&[Default::default(), PlayerTick { held: keys::A, ..Default::default() }], Default::default());
            assert!(!b.is_stopped(), "engine stopped firing BodyGuard: {:?}", b.round_end());
            if b.hands[1].cursor == 2 {
                break;
            }
        }
    }
    assert_eq!(b.hands[1].cursor, 2, "side 1 should have fired BodyGuard while side 0 is in DarkSoul");

    for _ in 0..300 {
        b.tick(&Default::default(), Default::default());
        assert!(!b.is_stopped(), "engine stopped during DarkSoul vs BodyGuard: {:?}", b.round_end());
    }
}

/// EXE4: `sent_chips` wraps cleanly at 64 entries (0x08007EC2) instead of overflowing a
/// 60-entry schema list when dark chip offers push total sent picks past 60.
#[test]
fn exe4_sent_chips_wraps_at_64_entries() {
    use saito_battle::battle::{fight as fight_state, mode};
    use saito_battle::content::ChipCode;
    use saito_battle::custom::{BattleFolder, FolderChip, Phase};
    use saito_battle::hud::CustomGauge;
    let content = exe4_content();
    let mut m = crate::pick::live(&content, "exe4", 1, None).unwrap();
    let megaman = crate::ids::navi(&content, "exe4", "megaman").unwrap();
    let cannon = crate::ids::chip(&content, "exe4", "cannon").unwrap();
    for s in &mut m.sides {
        s.set_fact(&content, "navi", &[Fact::Value(Value::Def(Registry::Navi, megaman.0))]).unwrap();
        s.set_fact(&content, "karma", &number(0)).unwrap();
    }
    let setup = m.round(&content, 0x1234);
    let mut b = saito_battle::Battle::new(setup, content.clone());
    let full_folder = BattleFolder {
        chips: [Some(FolderChip::new(cannon, ChipCode(0))); 30],
        regular_pending: false,
    };
    for side in 0..2 {
        b.custom.sides[side].folder = full_folder;
    }

    let mut hands_installed = 0usize;
    let mut ticks = 0usize;
    while hands_installed < 14 && ticks < 20_000 {
        let choosing = b.round.mode == mode::CUSTOM
            && b.custom.sides.iter().all(|s| s.screen.is_some_and(|sc| sc.phase == Phase::Choosing));
        if choosing {
            // Pick 5 listed chips per side via ScreenChoice::Pick, then confirm with Ok.
            for slot in 0..5u8 {
                let pick = PlayerTick::default().with_choice(Some(saito_battle::ScreenChoice::Pick(slot)));
                b.step(&saito_battle::TickInput { players: [pick, pick], events: Default::default() });
                assert!(!b.is_stopped(), "engine stopped picking slot {slot}: {:?}", b.round_end());
            }
            let ok = PlayerTick::default().with_choice(Some(saito_battle::ScreenChoice::Ok));
            b.step(&saito_battle::TickInput { players: [ok, ok], events: Default::default() });
            assert!(!b.is_stopped(), "engine stopped confirming hand: {:?}", b.round_end());
            hands_installed += 1;
        } else if b.round.mode == mode::FIGHTING && b.fight.state == fight_state::FIGHTING {
            for side in 0..2 {
                b.custom.sides[side].folder = full_folder;
            }
            b.gauge.value = CustomGauge::FULL;
            let hold = if ticks % 2 == 0 { keys::L } else { Default::default() };
            b.tick(&[PlayerTick { held: hold, ..Default::default() }, Default::default()], Default::default());
            assert!(!b.is_stopped(), "engine stopped opening custom screen: {:?}", b.round_end());
        } else {
            b.tick(&Default::default(), Default::default());
            assert!(!b.is_stopped(), "engine stopped: {:?}", b.round_end());
        }
        ticks += 1;
    }
    assert_eq!(hands_installed, 14, "should have installed 14 turns (140 sent picks, wrapping past 64 twice)");
}

/// S-242: EXE3 PlantMnV2 (base 30) with +80 bonus must deal 3 × (30 + 80) = 330 damage (no double-added
/// bonus), keep `TelopChip.damage == Some(30)`, and display no attack numbers on EXE3 dimming telops
/// (`A6BE 0x08010732`).
#[test]
fn exe3_navi_bonus_not_double_counted_and_dim_telop_hides_damage() {
    let content = crate::testing::exe3_content();
    let mut b = start_fight(&content, "exe3");
    let plantv2 = crate::ids::chip(&content, "exe3", "plantmnv2").unwrap();
    let p1 = b.player(1).unwrap();
    let normal = content.rules().panels.named("normal").unwrap();
    for y in 1..=3 {
        for x in 1..=6 {
            b.set_panel_type(x, y, normal);
        }
    }
    b.objects.get_mut(p1).hp = 1500;
    b.objects.get_mut(p1).max_hp = 1500;

    give_chip(&mut b, 0, plantv2, 30, 80);
    let mut saw_telop = false;
    for t in 0..300 {
        let held0 = if t == 0 { keys::A } else { 0 };
        b.tick(&[PlayerTick { held: held0, ..Default::default() }, Default::default()], Default::default());
        for (telop, _) in b.telops_for(0).into_iter().flatten() {
            if telop.name == saito_battle::perspective::TelopName::Chip(plantv2) {
                saw_telop = true;
                assert_eq!(
                    (telop.damage, telop.bonus, telop.doubled),
                    (0, 0, false),
                    "EXE3 dimming telop must not show damage/bonus numbers"
                );
            }
        }
        if saw_telop && !b.is_dimmed() && b.dimming.iter().all(|d| d.state == DimmingState::Idle) {
            break;
        }
    }
    assert!(saw_telop, "PlantMnV2 dimming telop should have appeared");
    let dealt = 1500 - b.objects.get(p1).hp;
    assert_eq!(dealt, 330, "PlantMnV2 (30 + 80) × 3 hits should deal 330 damage, got {dealt}");
}

/// S-241: EXE2 & EXE3 AntiDmg must trigger before Barrier/Aura absorbs hits (even 1-dmg Buster),
/// leaving the Barrier intact; in EXE3, AntiDmg + Barrier + Invis/Shadow/Mole against FlashMan/
/// ProtoMan/PlantMan triggers only AntiDmg while preserving Barrier and stealth; and NrthWind is
/// blocked by Mole/Shadow/Invis and triggers AntiDmg without blowing away Barrier, while element-5
/// drain (Anubis) still never triggers AntiDmg.
#[test]
fn exe2_and_exe3_antidmg_triggers_before_barrier_and_nrthwind_respects_stealth_and_antidmg() {
    use saito_battle::collision::{f1, timer};

    let use_chip = |b: &mut saito_battle::Battle, side: usize, chip: saito_content_api::ChipHandle, dmg: u16| {
        give_chip(b, side, chip, dmg, 0);
        let mut ticks = [PlayerTick::default(); 2];
        ticks[side].held = keys::A;
        b.tick(&ticks, Default::default());
        for _ in 0..450 {
            b.tick(&Default::default(), Default::default());
            if !b.is_dimmed() && b.dimming.iter().all(|d| d.state == DimmingState::Idle) {
                // Give instant actions a moment to finish.
                let r = b.player(side as u8).unwrap();
                if b.objects.get(r).action == 0 {
                    break;
                }
            }
        }
    };

    // 1. EXE3: Barrier + AntiDmg vs 1-dmg Buster -> AntiDmg triggers, Barrier stays full 10 HP!
    {
        let content = crate::testing::exe3_content();
        let mut b = start_fight(&content, "exe3");
        let barrier_chip = crate::ids::chip(&content, "exe3", "barrier").unwrap();
        let antidmg_chip = crate::ids::chip(&content, "exe3", "antidmg").unwrap();
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let p1_hp0 = b.objects.get(p1).hp;

        use_chip(&mut b, 0, barrier_chip, 0);
        use_chip(&mut b, 0, antidmg_chip, 100);
        assert_ne!(b.collision.get(b.objects.get(p0).collision.unwrap()).barrier, 0);
        assert_eq!(b.linked[0].chip, Some(antidmg_chip));

        // Side 1 fires a 1-dmg Buster shot.
        for t in 0..160 {
            let held1 = if t == 0 { keys::B } else { 0 };
            b.tick(&[Default::default(), PlayerTick { held: held1, ..Default::default() }], Default::default());
        }
        let c0 = b.collision.get(b.objects.get(p0).collision.unwrap());
        assert_ne!(c0.barrier, 0, "EXE3 Barrier must stay intact when AntiDmg catches Buster");
        assert_eq!(c0.barrier_hp, 10, "EXE3 Barrier HP must remain untouched (10)");
        assert_eq!(b.linked[0].chip, None, "EXE3 AntiDmg must have triggered and consumed trap");
        assert!(b.objects.get(p1).hp < p1_hp0, "EXE3 AntiDmg counter must damage opponent");
    }

    // 2. EXE2: Barrier + AntiDmg vs 1-dmg Buster -> AntiDmg triggers, Barrier stays intact!
    {
        let content = crate::testing::exe2_content();
        let mut b = start_fight(&content, "exe2");
        let barrier_chip = crate::ids::chip(&content, "exe2", "barrier").unwrap();
        let antidmg_chip = crate::ids::chip(&content, "exe2", "antidmg").unwrap();
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let p1_hp0 = b.objects.get(p1).hp;

        use_chip(&mut b, 0, barrier_chip, 0);
        use_chip(&mut b, 0, antidmg_chip, 100);
        assert_ne!(b.collision.get(b.objects.get(p0).collision.unwrap()).barrier, 0);
        assert_eq!(b.linked[0].chip, Some(antidmg_chip));

        for t in 0..160 {
            let held1 = if t == 0 { keys::B } else { 0 };
            b.tick(&[Default::default(), PlayerTick { held: held1, ..Default::default() }], Default::default());
        }
        let c0 = b.collision.get(b.objects.get(p0).collision.unwrap());
        assert_ne!(c0.barrier, 0, "EXE2 Barrier must stay intact when AntiDmg catches Buster");
        assert_eq!(b.linked[0].chip, None, "EXE2 AntiDmg must have triggered and consumed trap");
        assert!(b.objects.get(p1).hp < p1_hp0, "EXE2 AntiDmg counter must damage opponent");
    }

    // 3. EXE3: AntiDmg + Barrier + Invis vs FlashMan -> only AntiDmg triggers; Barrier & Invis stay!
    {
        let content = crate::testing::exe3_content();
        let mut b = start_fight(&content, "exe3");
        let barrier_chip = crate::ids::chip(&content, "exe3", "barrier").unwrap();
        let antidmg_chip = crate::ids::chip(&content, "exe3", "antidmg").unwrap();
        let invis_chip = crate::ids::chip(&content, "exe3", "invis").unwrap();
        let flashman_chip = crate::ids::chip(&content, "exe3", "flashman").unwrap();
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let p1_hp0 = b.objects.get(p1).hp;

        use_chip(&mut b, 0, barrier_chip, 0);
        use_chip(&mut b, 0, antidmg_chip, 100);
        use_chip(&mut b, 0, invis_chip, 0);
        use_chip(&mut b, 1, flashman_chip, 50);
        for _ in 0..120 {
            b.tick(&Default::default(), Default::default());
        }
        let c0 = b.collision.get(b.objects.get(p0).collision.unwrap());
        assert_eq!(b.linked[0].chip, None, "FlashMan must trigger AntiDmg through Invis");
        assert_ne!(c0.barrier, 0, "Barrier must survive FlashMan when AntiDmg triggers");
        assert_eq!(c0.barrier_hp, 10, "Barrier HP must remain untouched");
        assert_ne!(c0.f1 & f1::INVISIBLE, 0, "Invis must survive FlashMan when AntiDmg triggers");
        assert_eq!(c0.status_timers[timer::PARALYZE], 0, "FlashMan paralyze must be negated by AntiDmg");
        assert!(b.objects.get(p1).hp < p1_hp0, "AntiDmg counter must hit opponent after FlashMan");
    }

    // 4. EXE3: AntiDmg + Barrier + Shadow vs ProtoMan -> only AntiDmg triggers; Barrier & Shadow stay!
    {
        let content = crate::testing::exe3_content();
        let mut b = start_fight(&content, "exe3");
        let barrier_chip = crate::ids::chip(&content, "exe3", "barrier").unwrap();
        let antidmg_chip = crate::ids::chip(&content, "exe3", "antidmg").unwrap();
        let shadow_chip = crate::ids::chip(&content, "exe3", "shadow").unwrap();
        let protoman_chip = crate::ids::chip(&content, "exe3", "protoman").unwrap();
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let p1_hp0 = b.objects.get(p1).hp;

        use_chip(&mut b, 0, barrier_chip, 0);
        use_chip(&mut b, 0, antidmg_chip, 100);
        use_chip(&mut b, 0, shadow_chip, 0);
        use_chip(&mut b, 1, protoman_chip, 160);
        for _ in 0..120 {
            b.tick(&Default::default(), Default::default());
        }
        let c0 = b.collision.get(b.objects.get(p0).collision.unwrap());
        assert_eq!(b.linked[0].chip, None, "ProtoMan must trigger AntiDmg through Shadow");
        assert_ne!(c0.barrier, 0, "Barrier must survive ProtoMan when AntiDmg triggers");
        assert_ne!(c0.f1 & f1::SHADOW, 0, "Shadow must survive ProtoMan when AntiDmg triggers");
        assert!(b.objects.get(p1).hp < p1_hp0, "AntiDmg counter must hit opponent after ProtoMan");
    }

    // 5. EXE3: AntiDmg + Barrier + Mole1 vs PlantMan -> only AntiDmg triggers; Barrier & Mole1 stay!
    {
        let content = crate::testing::exe3_content();
        let mut b = start_fight(&content, "exe3");
        let barrier_chip = crate::ids::chip(&content, "exe3", "barrier").unwrap();
        let antidmg_chip = crate::ids::chip(&content, "exe3", "antidmg").unwrap();
        let mole_chip = crate::ids::chip(&content, "exe3", "mole1").unwrap();
        let plantman_chip = crate::ids::chip(&content, "exe3", "plantman").unwrap();
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let p1_hp0 = b.objects.get(p1).hp;

        use_chip(&mut b, 0, barrier_chip, 0);
        use_chip(&mut b, 0, antidmg_chip, 100);
        use_chip(&mut b, 0, mole_chip, 0);
        use_chip(&mut b, 1, plantman_chip, 20);
        for _ in 0..140 {
            b.tick(&Default::default(), Default::default());
        }
        let c0 = b.collision.get(b.objects.get(p0).collision.unwrap());
        assert_eq!(b.linked[0].chip, None, "PlantMan must trigger AntiDmg through Mole");
        assert_ne!(c0.barrier, 0, "Barrier must survive PlantMan when AntiDmg triggers");
        assert!(c0.status_timers[timer::SUBMERGED] > 0, "Mole must survive PlantMan when AntiDmg triggers");
        assert_eq!(c0.status_timers[timer::PARALYZE], 0, "PlantMan Vine Bind must be negated by AntiDmg");
        assert!(b.objects.get(p1).hp < p1_hp0, "AntiDmg counter must hit opponent after PlantMan");
    }

    // 6. EXE3: NrthWind vs Mole / Shadow / Invis + Barrier (cannot blow away Barrier),
    //    and NrthWind vs AntiDmg + Barrier (triggers AntiDmg, cannot blow away Barrier).
    for stealth_key in ["mole1", "shadow", "invis"] {
        let content = crate::testing::exe3_content();
        let mut b = start_fight(&content, "exe3");
        let barrier_chip = crate::ids::chip(&content, "exe3", "barrier").unwrap();
        let stealth_chip = crate::ids::chip(&content, "exe3", stealth_key).unwrap();
        let nrthwind_chip = crate::ids::chip(&content, "exe3", "nrthwind").unwrap();
        let p0 = b.player(0).unwrap();

        use_chip(&mut b, 0, barrier_chip, 0);
        use_chip(&mut b, 0, stealth_chip, 0);
        use_chip(&mut b, 1, nrthwind_chip, 0);
        let c0 = b.collision.get(b.objects.get(p0).collision.unwrap());
        assert_ne!(c0.barrier, 0, "EXE3 NrthWind must NOT blow away Barrier under {stealth_key}");
    }
    {
        let content = crate::testing::exe3_content();
        let mut b = start_fight(&content, "exe3");
        let barrier_chip = crate::ids::chip(&content, "exe3", "barrier").unwrap();
        let antidmg_chip = crate::ids::chip(&content, "exe3", "antidmg").unwrap();
        let nrthwind_chip = crate::ids::chip(&content, "exe3", "nrthwind").unwrap();
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let p1_hp0 = b.objects.get(p1).hp;

        use_chip(&mut b, 0, barrier_chip, 0);
        use_chip(&mut b, 0, antidmg_chip, 100);
        use_chip(&mut b, 1, nrthwind_chip, 0);
        for _ in 0..140 {
            b.tick(&Default::default(), Default::default());
        }
        let c0 = b.collision.get(b.objects.get(p0).collision.unwrap());
        assert_eq!(b.linked[0].chip, None, "EXE3 NrthWind must trigger AntiDmg");
        assert_ne!(c0.barrier, 0, "EXE3 NrthWind triggering AntiDmg must NOT blow away Barrier");
        assert!(b.objects.get(p1).hp < p1_hp0, "AntiDmg counter must hit opponent after NrthWind");
    }

    // 7. Regression check: EXE3 element-5 drain (Anubis) must NOT trigger AntiDmg even with damage_min = 0!
    {
        let content = crate::testing::exe3_content();
        let mut b = start_fight(&content, "exe3");
        let antidmg_chip = crate::ids::chip(&content, "exe3", "antidmg").unwrap();
        let anubis_chip = crate::ids::chip(&content, "exe3", "anubis").unwrap();
        let p0 = b.player(0).unwrap();
        let p0_hp0 = b.objects.get(p0).hp;

        use_chip(&mut b, 0, antidmg_chip, 100);
        use_chip(&mut b, 1, anubis_chip, 0);
        for _ in 0..60 {
            b.tick(&Default::default(), Default::default());
        }
        assert!(b.objects.get(p0).hp < p0_hp0, "Anubis must drain HP");
        assert_eq!(b.linked[0].chip, Some(antidmg_chip), "Anubis (element 5) must NOT trigger AntiDmg");
    }
}

/// S-243: EXE3 `helpers.warp_user(user, true)` must run MegaMan's warp-out
/// animation and hide the user at the start of `PRE_WAIT` even when `Invis`
/// makes `flags::VISIBLE` false for `local_side` (e.g. side 1 has Invis so
/// `Sight::ByViewer([false, true])`, or side 0 is on an Invis blink-off frame).
#[test]
fn exe3_navi_warp_out_runs_when_user_has_invis() {
    use saito_battle::object::flags as obj_flags;

    let content = crate::testing::exe3_content();
    let find_obj = |b: &saito_battle::Battle, local_kind: &str| -> Option<saito_battle::object::ObjectRef> {
        b.objects
            .in_order()
            .into_iter()
            .find(|&r| crate::ids::local(&content.defs.kind(b.objects.get(r).kind).key) == local_kind)
    };

    for caster_side in [1usize, 0usize] {
        let mut b = start_fight(&content, "exe3");
        let invis_chip = crate::ids::chip(&content, "exe3", "invis").unwrap();
        let flashman_chip = crate::ids::chip(&content, "exe3", "flashmnv4").unwrap();
        let caster = b.player(caster_side as u8).unwrap();

        // Activate Invis on the caster and wait for its lockout to expire.
        give_chip(&mut b, caster_side, invis_chip, 0, 0);
        let mut press = [PlayerTick::default(); 2];
        press[caster_side].held = keys::A;
        b.tick(&press, Default::default());
        for _ in 0..20 {
            b.tick(&Default::default(), Default::default());
        }
        // Step until the caster is in the target Invis visibility state:
        // - side 1: visible to self (1), invisible to local_side (0) -> Sight::ByViewer([false, true])
        // - side 0: blink-off frame -> flags::VISIBLE == 0
        for _ in 0..8 {
            if caster_side == 1 && b.visible_to(caster, 1) && !b.visible_to(caster, 0) {
                break;
            }
            if caster_side == 0 && b.objects.get(caster).flags & obj_flags::VISIBLE == 0 {
                break;
            }
            b.tick(&Default::default(), Default::default());
        }
        assert_eq!(
            b.objects.get(caster).flags & obj_flags::VISIBLE,
            0,
            "precondition: side {caster_side} flags::VISIBLE must be 0 when summoning"
        );

        // Summon FlashMnV4 while Invis is active.
        give_chip(&mut b, caster_side, flashman_chip, 120, 0);
        b.tick(&press, Default::default());

        let mut warp_frames = 0u32;
        let mut first_hidden_for_self: Option<u32> = None;
        let mut first_flashman_visible: Option<u32> = None;
        for t in 0..220u32 {
            b.tick(&Default::default(), Default::default());
            if let Some(wr) = find_obj(&b, "navis/megaman-warp") {
                let wo = b.objects.get(wr);
                if wo.flags & obj_flags::VISIBLE != 0 && wo.anim == 0x0A {
                    warp_frames += 1;
                }
                if !b.visible_to(caster, caster_side as u8) && first_hidden_for_self.is_none() {
                    first_hidden_for_self = Some(t);
                }
            }
            if let Some(nr) = find_obj(&b, "navis/flashman-controller")
                && b.objects.get(nr).flags & obj_flags::VISIBLE != 0
                && first_flashman_visible.is_none()
            {
                first_flashman_visible = Some(t);
            }
        }
        assert_eq!(
            warp_frames, 3,
            "side {caster_side}: FlashMnV4 under Invis must play 3 frames of navis/megaman-warp (anim 0x0A)"
        );
        let t_hide = first_hidden_for_self.expect("caster must be hidden when megaman-warp spawns");
        let t_vis = first_flashman_visible.expect("FlashMan must appear");
        assert!(
            t_vis >= t_hide + 30,
            "side {caster_side}: caster must warp out 30f before FlashMan appears (hide={t_hide}, vis={t_vis})"
        );
    }
}

/// S-323: In both EXE3 (`A6BE 0x080B4FFA` / `0x080B50C8`) and EXE2 (`AE2E 0x08085D32` /
/// `0x08085E00`), when an armed AntiDmg or AntiSwrd trap catches a hit during a non-dimming
/// chip action (e.g. VarSwrd, DashAtk windup, StepSwrd), it immediately interrupts the
/// current action, runs interrupt cleanup (dropping weapon attachments and snapping StepSwrd
/// back to its origin panel), and starts the counter on the same tick instead of waiting
/// until the chip finishes.
#[test]
fn exe3_and_exe2_antidmg_and_antiswrd_interrupt_non_dimming_actions() {
    use saito_battle::kinds::player::{NaviAction, navi_action, running_content_action};

    let use_dimming_chip = |b: &mut saito_battle::Battle, side: usize, chip: saito_content_api::ChipHandle, dmg: u16| {
        give_chip(b, side, chip, dmg, 0);
        let mut ticks = [PlayerTick::default(); 2];
        ticks[side].held = keys::A;
        b.tick(&ticks, Default::default());
        for _ in 0..450 {
            b.tick(&Default::default(), Default::default());
            let r = b.player(side as u8).unwrap();
            if !b.is_dimmed()
                && b.dimming.iter().all(|d| d.state == DimmingState::Idle)
                && navi_action(b, r) == NaviAction::Idle
            {
                break;
            }
        }
    };

    let action_key = |b: &saito_battle::Battle, r: saito_battle::object::ObjectRef| -> Option<String> {
        running_content_action(b, r).map(|h| crate::ids::local(&b.content.defs.action(h).key).to_owned())
    };

    // 1. EXE3: AntiDmg interrupts DashAtk mid-windup (30t windup); DashAtk never dashes, shurikens hit P1.
    {
        let content = crate::testing::exe3_content();
        let mut b = start_fight(&content, "exe3");
        let antidmg = crate::ids::chip(&content, "exe3", "antidmg").unwrap();
        let dashatk = crate::ids::chip(&content, "exe3", "dashatk").unwrap();
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let p1_hp0 = b.objects.get(p1).hp;

        use_dimming_chip(&mut b, 0, antidmg, 100);
        assert_eq!(b.linked[0].chip, Some(antidmg));

        give_chip(&mut b, 0, dashatk, 90, 0);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, Default::default()], Default::default());
        for _ in 0..4 {
            b.tick(&Default::default(), Default::default());
        }
        assert_eq!(action_key(&b, p0).as_deref(), Some("dashatk/action"), "P0 must be mid-DashAtk windup");
        assert!(b.objects.get(p0).related[0].is_some(), "DashAtk windup holds its attachment");

        // P1 fires a 1-dmg Buster while P0 still has ~25 ticks of DashAtk windup left.
        let mut interrupted_at: Option<u32> = None;
        for t in 0..140u32 {
            let held1 = if t == 0 { keys::B } else { 0 };
            b.tick(&[Default::default(), PlayerTick { held: held1, ..Default::default() }], Default::default());
            if interrupted_at.is_none() && action_key(&b, p0).as_deref() == Some("anti/anti-damage-counter") {
                interrupted_at = Some(t);
                assert!(b.objects.get(p0).related[0].is_none(), "DashAtk attachment must be dropped on interrupt");
            }
        }
        let t = interrupted_at.expect("EXE3 AntiDmg must interrupt DashAtk");
        assert!(t < 10, "EXE3 AntiDmg must interrupt DashAtk immediately on hit tick, not wait for windup (t={t})");
        assert_eq!(b.linked[0].chip, None, "AntiDmg trap must be consumed");
        assert_eq!(b.objects.get(p1).hp, p1_hp0 - 300, "Only 3x100 AntiDmg shurikens must hit P1 (DashAtk never fired)");
    }

    // 2. EXE3: AntiDmg interrupts VarSwrd while holding A in its 48t command window (matching S-323 video).
    {
        let content = crate::testing::exe3_content();
        let mut b = start_fight(&content, "exe3");
        let antidmg = crate::ids::chip(&content, "exe3", "antidmg").unwrap();
        let varswrd = crate::ids::chip(&content, "exe3", "varswrd").unwrap();
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let p1_hp0 = b.objects.get(p1).hp;

        use_dimming_chip(&mut b, 0, antidmg, 100);
        give_chip(&mut b, 0, varswrd, 160, 0);
        // Hold A to stay in VarSwrd's 48-tick command window.
        for _ in 0..5 {
            b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, Default::default()], Default::default());
        }
        assert_eq!(action_key(&b, p0).as_deref(), Some("varswrd/action"), "P0 must be inside VarSwrd command window");

        let mut interrupted_at: Option<u32> = None;
        for t in 0..140u32 {
            let held1 = if t == 0 { keys::B } else { 0 };
            b.tick(
                &[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick { held: held1, ..Default::default() }],
                Default::default(),
            );
            if interrupted_at.is_none() && action_key(&b, p0).as_deref() == Some("anti/anti-damage-counter") {
                interrupted_at = Some(t);
            }
        }
        let t = interrupted_at.expect("EXE3 AntiDmg must interrupt VarSwrd");
        assert!(t < 10, "EXE3 AntiDmg must interrupt VarSwrd immediately (t={t})");
        assert_eq!(b.objects.get(p1).hp, p1_hp0 - 300, "EXE3 AntiDmg counter must hit P1 for 300");
    }

    // 3. EXE3: AntiDmg interrupts StepSwrd while stepped onto enemy side -> snaps back to origin panel, slash never hits.
    {
        let content = crate::testing::exe3_content();
        let mut b = start_fight(&content, "exe3");
        let antidmg = crate::ids::chip(&content, "exe3", "antidmg").unwrap();
        let stepswrd = crate::ids::chip(&content, "exe3", "stepswrd").unwrap();
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let orig = b.objects.get(p0).panel;
        let p1_hp0 = b.objects.get(p1).hp;

        use_dimming_chip(&mut b, 0, antidmg, 100);
        give_chip(&mut b, 0, stepswrd, 130, 0);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, Default::default()], Default::default());
        b.tick(&Default::default(), Default::default());
        assert_eq!(action_key(&b, p0).as_deref(), Some("stepswrd/action"));
        assert_eq!(b.objects.get(p0).panel.x, orig.x + 2, "P0 must have stepped 2 panels forward");

        // P1 shoots Buster on tick 0 (well before StepSwrd's tick-8 strike).
        let mut interrupted_at: Option<u32> = None;
        for t in 0..140u32 {
            let held1 = if t == 0 { keys::B } else { 0 };
            b.tick(&[Default::default(), PlayerTick { held: held1, ..Default::default() }], Default::default());
            if interrupted_at.is_none() && action_key(&b, p0).as_deref() == Some("anti/anti-damage-counter") {
                interrupted_at = Some(t);
                assert_eq!(
                    b.objects.get(p0).panel, orig,
                    "EXE3 StepSwrd interrupted by AntiDmg must snap back to origin panel"
                );
            }
        }
        let t = interrupted_at.expect("EXE3 AntiDmg must interrupt StepSwrd");
        assert!(t < 6, "EXE3 AntiDmg must interrupt StepSwrd before strike tick (t={t})");
        assert_eq!(b.objects.get(p0).panel, orig, "P0 must finish AntiDmg on origin panel");
        assert_eq!(b.objects.get(p1).hp, p1_hp0 - 300, "StepSwrd 130 slash must NOT land; only 3x100 shurikens");
    }

    // 4. EXE3: AntiSwrd interrupts DashAtk windup when hit by opponent Sword.
    {
        let content = crate::testing::exe3_content();
        let mut b = start_fight(&content, "exe3");
        let antiswrd = crate::ids::chip(&content, "exe3", "antiswrd").unwrap();
        let dashatk = crate::ids::chip(&content, "exe3", "dashatk").unwrap();
        let sword = crate::ids::chip(&content, "exe3", "sword").unwrap();
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        // Place adjacent across the boundary: P0 at (3,2), P1 at (4,2).
        for (r, x) in [(p0, 3u8), (p1, 4u8)] {
            b.objects.get_mut(r).panel.x = x;
            b.objects.get_mut(r).future_panel.x = x;
            let (px, py) = saito_battle::kinds::player::panel_coordinates(x, 2);
            b.objects.get_mut(r).pos.x = px;
            b.objects.get_mut(r).pos.y = py;
            b.update_collision_panels(r);
        }
        let p1_hp0 = b.objects.get(p1).hp;

        use_dimming_chip(&mut b, 0, antiswrd, 100);
        give_chip(&mut b, 0, dashatk, 90, 0);
        give_chip(&mut b, 1, sword, 80, 0);
        b.tick(
            &[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick { held: keys::A, ..Default::default() }],
            Default::default(),
        );
        let mut interrupted_at: Option<u32> = None;
        for t in 0..140u32 {
            b.tick(&Default::default(), Default::default());
            if interrupted_at.is_none() && action_key(&b, p0).as_deref() == Some("anti/anti-sword-counter") {
                interrupted_at = Some(t);
            }
        }
        let t = interrupted_at.expect("EXE3 AntiSwrd must interrupt DashAtk");
        assert!(t < 15, "EXE3 AntiSwrd must interrupt DashAtk on Sword hit tick, not after 37t windup (t={t})");
        assert!(b.objects.get(p1).hp <= p1_hp0 - 100, "EXE3 AntiSwrd SonicBooms must hit P1");
    }

    // 5. EXE2: AntiDmg interrupts DashAtk mid-windup (30t windup); DashAtk never dashes, shuriken hits P1 for 100.
    {
        let content = crate::testing::exe2_content();
        let mut b = start_fight(&content, "exe2");
        let antidmg = crate::ids::chip(&content, "exe2", "antidmg").unwrap();
        let dashatk = crate::ids::chip(&content, "exe2", "dashatk").unwrap();
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let p1_hp0 = b.objects.get(p1).hp;

        use_dimming_chip(&mut b, 0, antidmg, 100);
        assert_eq!(b.linked[0].chip, Some(antidmg));

        give_chip(&mut b, 0, dashatk, 90, 0);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, Default::default()], Default::default());
        for _ in 0..4 {
            b.tick(&Default::default(), Default::default());
        }
        assert_eq!(action_key(&b, p0).as_deref(), Some("dashatk/action"), "EXE2 P0 must be mid-DashAtk windup");

        let mut interrupted_at: Option<u32> = None;
        for t in 0..140u32 {
            let held1 = if t == 0 { keys::B } else { 0 };
            b.tick(&[Default::default(), PlayerTick { held: held1, ..Default::default() }], Default::default());
            if interrupted_at.is_none() && action_key(&b, p0).as_deref() == Some("anti/anti-damage-counter") {
                interrupted_at = Some(t);
            }
        }
        let t = interrupted_at.expect("EXE2 AntiDmg must interrupt DashAtk");
        assert!(t < 10, "EXE2 AntiDmg must interrupt DashAtk immediately on hit tick (t={t})");
        assert_eq!(b.linked[0].chip, None, "EXE2 AntiDmg trap must be consumed");
        assert_eq!(b.objects.get(p1).hp, p1_hp0 - 100, "EXE2 AntiDmg must hit P1 for 100 (DashAtk never fired)");
    }

    // 6. EXE2: AntiDmg interrupts StepSwrd while stepped forward -> snaps back to origin panel, slash never hits.
    {
        let content = crate::testing::exe2_content();
        let mut b = start_fight(&content, "exe2");
        let antidmg = crate::ids::chip(&content, "exe2", "antidmg").unwrap();
        let stepswrd = crate::ids::chip(&content, "exe2", "stepswrd").unwrap();
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let orig = b.objects.get(p0).panel;
        let p1_hp0 = b.objects.get(p1).hp;

        use_dimming_chip(&mut b, 0, antidmg, 100);
        give_chip(&mut b, 0, stepswrd, 150, 0);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, Default::default()], Default::default());
        b.tick(&Default::default(), Default::default());
        assert_eq!(action_key(&b, p0).as_deref(), Some("stepswrd/action"));
        assert_eq!(b.objects.get(p0).panel.x, orig.x + 2, "EXE2 P0 must have stepped 2 panels forward");

        let mut interrupted_at: Option<u32> = None;
        for t in 0..140u32 {
            let held1 = if t == 0 { keys::B } else { 0 };
            b.tick(&[Default::default(), PlayerTick { held: held1, ..Default::default() }], Default::default());
            if interrupted_at.is_none() && action_key(&b, p0).as_deref() == Some("anti/anti-damage-counter") {
                interrupted_at = Some(t);
                assert_eq!(
                    b.objects.get(p0).panel, orig,
                    "EXE2 StepSwrd interrupted by AntiDmg must snap back to origin panel"
                );
            }
        }
        let t = interrupted_at.expect("EXE2 AntiDmg must interrupt StepSwrd");
        assert!(t < 6, "EXE2 AntiDmg must interrupt StepSwrd before strike tick (t={t})");
        assert_eq!(b.objects.get(p0).panel, orig, "EXE2 P0 must finish AntiDmg on origin panel");
        assert_eq!(b.objects.get(p1).hp, p1_hp0 - 100, "EXE2 StepSwrd 150 slash must NOT land; only 100 shuriken");
    }

    // 7. EXE2: AntiSwrd interrupts DashAtk windup when hit by opponent Sword.
    {
        let content = crate::testing::exe2_content();
        let mut b = start_fight(&content, "exe2");
        let antiswrd = crate::ids::chip(&content, "exe2", "antiswrd").unwrap();
        let dashatk = crate::ids::chip(&content, "exe2", "dashatk").unwrap();
        let sword = crate::ids::chip(&content, "exe2", "sword").unwrap();
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        for (r, x) in [(p0, 3u8), (p1, 4u8)] {
            b.objects.get_mut(r).panel.x = x;
            b.objects.get_mut(r).future_panel.x = x;
            let (px, py) = saito_battle::kinds::player::panel_coordinates(x, 2);
            b.objects.get_mut(r).pos.x = px;
            b.objects.get_mut(r).pos.y = py;
            b.update_collision_panels(r);
        }
        let p1_hp0 = b.objects.get(p1).hp;

        use_dimming_chip(&mut b, 0, antiswrd, 100);
        give_chip(&mut b, 0, dashatk, 90, 0);
        give_chip(&mut b, 1, sword, 80, 0);
        b.tick(
            &[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick { held: keys::A, ..Default::default() }],
            Default::default(),
        );
        let mut interrupted_at: Option<u32> = None;
        for t in 0..140u32 {
            b.tick(&Default::default(), Default::default());
            if interrupted_at.is_none() && action_key(&b, p0).as_deref() == Some("anti/anti-sword-counter") {
                interrupted_at = Some(t);
            }
        }
        let t = interrupted_at.expect("EXE2 AntiSwrd must interrupt DashAtk");
        assert!(t < 15, "EXE2 AntiSwrd must interrupt DashAtk on Sword hit tick (t={t})");
        assert!(b.objects.get(p1).hp <= p1_hp0 - 100, "EXE2 AntiSwrd SonicBooms must hit P1");
    }
}
