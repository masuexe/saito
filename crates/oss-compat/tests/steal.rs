use saito_battle::battle::{Battle, TickEvents, battle_flags, fight, mode};
use saito_battle::input::{PlayerTick, ScreenChoice, keys};
use saito_battle::sound::SoundId;
use saito_match::testing::oss_content;

fn empty_input() -> [PlayerTick; 2] {
    [PlayerTick::default(), PlayerTick::default()]
}

fn press_l() -> [PlayerTick; 2] {
    let mut inp = empty_input();
    inp[0].held = keys::L;
    inp
}

/// Advance until the battle enters active `fight::FIGHTING` on turn 1.
fn advance_to_fighting(b: &mut Battle) {
    for _ in 0..600 {
        let mut inp = empty_input();
        if b.round.mode == mode::CUSTOM {
            // Confirm empty hand immediately.
            inp[0].choice = Some(ScreenChoice::Ok);
            inp[1].choice = Some(ScreenChoice::Ok);
        }
        b.tick(&inp, TickEvents::default());
        if b.round.mode == mode::FIGHTING && b.fight.state == fight::FIGHTING {
            return;
        }
    }
    panic!("battle never reached fight::FIGHTING (mode={}, fight={})", b.round.mode, b.fight.state);
}

#[test]
fn oss_stolen_panels_flash_64_ticks_and_hold_30_ticks_before_custom() {
    let content = oss_content();
    let m = saito_match::pick::live(&content, "oss", 11, None).unwrap();
    let mut b = Battle::new(m.round(&content, 0x5EED), content.clone());
    advance_to_fighting(&mut b);

    // Move side 1 off column 4 if needed so column 4 is unoccupied and eligible to return.
    if let Some(p1) = b.player(1) {
        b.objects.get_mut(p1).panel.x = 5;
        b.objects.get_mut(p1).panel.y = 2;
    }
    // Simulate column 4 stolen by side 0, with the 3-turn counter already elapsed (0).
    for y in 1..=3 {
        b.field.panels[y][4].alliance = 0;
        b.field.panels[y][4].display_alliance = 0;
    }

    // Fill gauge and press L to request Custom Screen.
    b.gauge.value = saito_battle::hud::CustomGauge::FULL;
    b.round.flags |= battle_flags::GAUGE_FULL;

    let gauge_warn = content
        .assets
        .sounds
        .iter()
        .position(|s| s.ends_with("/gauge-warn") || s == "gauge-warn")
        .map(|i| SoundId(i as u16))
        .expect("oss has gauge-warn sound");

    let mut blink_sides = Vec::new();
    let mut sfx_ticks = Vec::new();
    let mut returned_at = None;
    let mut custom_at = None;

    for tick in 0..120 {
        let inp = if tick == 0 { press_l() } else { empty_input() };
        b.tick(&inp, TickEvents::default());

        if b.sound_cues_for(0)
            .iter()
            .any(|c| matches!(c, saito_battle::sound::SoundCue::Effect(id) if *id == gauge_warn))
        {
            sfx_ticks.push(tick);
        }

        let p = &b.field.panels[2][4];
        if let Some((_, side)) = p.blink {
            blink_sides.push((tick, side));
        }
        if returned_at.is_none() && p.alliance == 1 {
            returned_at = Some(tick);
        }
        if b.round.mode == mode::CUSTOM {
            custom_at = Some(tick);
            break;
        }
    }

    // 63 blinking ticks (timer 63..=1) toggling every 8 ticks, commit on tick 63 (timer 0),
    // then 30 post-return hold ticks before entering Custom on tick 93.
    assert_eq!(blink_sides.len(), 63, "63 blinking frames before commit");
    assert_eq!(blink_sides[0], (0, 1));
    assert_eq!(blink_sides[7], (7, 1));
    assert_eq!(blink_sides[8], (8, 0));
    assert_eq!(blink_sides[15], (15, 0));
    assert_eq!(blink_sides[16], (16, 1));
    assert_eq!(blink_sides[62], (62, 0));

    assert_eq!(sfx_ticks, vec![0, 16, 32, 48], "SFX 102 plays 4 times every 16 ticks");
    assert_eq!(returned_at, Some(63), "panels commit to home on the 64th tick (timer == 0)");
    assert_eq!(custom_at, Some(93), "Custom opens 30 ticks after commit");
    for y in 1..=3 {
        assert_eq!(b.field.panels[y][4].alliance, 1);
    }
}
