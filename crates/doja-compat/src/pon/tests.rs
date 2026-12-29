use super::*;
use Direction::*;

const WAIT: Input = Input {
    direction: None,
    buster_held: false,
    hit: false,
};
const HOLD: Input = Input {
    buster_held: true,
    ..WAIT
};
const HIT: Input = Input { hit: true, ..WAIT };

fn press(direction: Direction) -> Input {
    Input {
        direction: Some(direction),
        ..WAIT
    }
}

fn setup() -> (Player, Arena) {
    let shot = Attack {
        motion: 2,
        duration: 1,
        delay: 0,
    };
    let timing = Timing {
        idle: 1,
        hurt: 1,
        normal: shot,
        charged: shot,
    };
    (Player::new(timing), Arena::default())
}

#[test]
fn recheck_ground_and_occupants_at_landing() {
    let (mut p, mut a) = setup();
    let depart = p.step(&mut a, press(Right));
    assert_eq!(depart.cell.coordinates(), [1, 1]);
    assert_eq!(depart.destination.unwrap().coordinates(), [2, 1]);
    a.occupied[1][2] = true;
    assert_eq!(p.step(&mut a, press(Up)).cell, depart.cell);
    assert_eq!(p.step(&mut a, press(Right)).destination, None);
    a.occupied[1][2] = false;
    assert_eq!(p.step(&mut a, WAIT).cell.coordinates(), [2, 1]);
    for dir in [Right, Up, Down] {
        if dir != Right {
            let row = if dir == Up { 0 } else { 2 };
            a.field.0[row][2] = Panel::new(false, if row == 0 { 0 } else { -1 }).unwrap();
        }
        assert_eq!(p.step(&mut a, press(dir)).destination, None);
        assert_eq!(p.step(&mut a, WAIT).cell.coordinates(), [2, 1]);
    }
    p.step(&mut a, press(Left));
    a.field.0[1][1] = Panel::new(false, 0).unwrap();
    assert_eq!(p.step(&mut a, WAIT).cell.coordinates(), [2, 1]);
}

#[test]
fn cracked_panel_breaks_only_on_departure_and_ice_continues() {
    let (mut p, mut a) = setup();
    a.field.0[1][1] = Panel::new(false, 2).unwrap();
    a.field.0[1][2] = Panel::new(false, 5).unwrap();
    a.field.0[1][3] = Panel::new(false, 1).unwrap();
    p.step(&mut a, press(Right));
    assert_eq!(a.field.0[1][1].terrain(), Some(2));
    let slide = p.step(&mut a, WAIT);
    assert_eq!(a.field.0[1][1].terrain(), Some(0));
    assert_eq!(slide.cell.coordinates(), [2, 1]);
    assert_eq!(slide.destination.unwrap().coordinates(), [3, 1]);
    assert_eq!(p.step(&mut a, WAIT).cell.coordinates(), [3, 1]);
    assert_eq!(p.step(&mut a, WAIT).state, State::Idle);
}

#[test]
fn fire_after_landing_and_replay_from_pending_state() {
    let (mut p, mut a) = setup();
    p.step(
        &mut a,
        Input {
            direction: Some(Right),
            ..HOLD
        },
    );
    assert_eq!(p.step(&mut a, WAIT).fired, None);
    let (mut replay, mut field) = (p.clone(), a.clone());
    let fire = p.step(&mut a, WAIT);
    assert_eq!(fire.cell.coordinates(), [2, 1]);
    assert_eq!(fire.fired, Some(Shot::Normal));
    assert_eq!(fire, replay.step(&mut field, WAIT));
    for keys in [press(Up), press(Left), WAIT, HIT, WAIT] {
        assert_eq!(p.step(&mut a, keys), replay.step(&mut field, keys));
    }
    assert_eq!((p, a), (replay, field));
}

#[test]
fn release_threshold_and_rearm_delay() {
    for (held, expected) in [
        (37, Shot::Normal),
        (38, Shot::Charged),
        (200, Shot::Charged),
    ] {
        let (mut p, mut a) = setup();
        for _ in 0..held {
            assert_eq!(p.step(&mut a, HOLD).fired, None);
        }
        assert_eq!(p.step(&mut a, WAIT).fired, Some(expected));
        for _ in 0..4 {
            assert_eq!(p.step(&mut a, HOLD).fired, None);
        }
        assert_eq!(p.step(&mut a, WAIT).fired, None);
        p.step(&mut a, HOLD);
        assert_eq!(p.step(&mut a, WAIT).fired, Some(Shot::Normal));
    }
}

#[test]
fn normal_hit_interrupts_movement_then_recovers_before_grace_expires() {
    let (mut p, mut a) = setup();
    let hit = p.step(
        &mut a,
        Input {
            direction: Some(Up),
            ..HIT
        },
    );
    assert!(hit.hit && hit.destination.is_none());
    assert_eq!(hit.invulnerable, 30);
    for t in 1..=17 {
        let f = p.step(
            &mut a,
            Input {
                direction: Some(Right),
                ..HIT
            },
        );
        assert!(!f.hit);
        assert_eq!(f.cell, hit.cell);
        assert_eq!(f.state, if t == 17 { State::Idle } else { State::Hurt });
        assert_eq!(f.invulnerable, 30 - t);
    }
    p.step(&mut a, press(Down));
    assert_eq!(p.step(&mut a, WAIT).cell.coordinates(), [1, 2]);
    for _ in 20..30 {
        assert!(!p.step(&mut a, HIT).hit);
    }
    assert!(p.step(&mut a, HIT).hit);
}

#[test]
fn impact_cancels_pending_windup_but_cannot_retract_an_emitted_shot() {
    for delay in 0..=1 {
        let (mut p, mut a) = setup();
        p.timing.normal = Attack {
            motion: 3,
            duration: 3,
            delay,
        };
        p.step(&mut a, HOLD);
        let frame = p.step(&mut a, HIT);
        assert_eq!(frame.fired, (delay == 0).then_some(Shot::Normal));
        assert_eq!(frame.state, State::Hurt);
        for _ in 0..20 {
            assert_eq!(p.step(&mut a, WAIT).fired, None);
        }
    }
}

#[test]
fn contact_must_finish_before_normal_or_interrupted_recovery() {
    let action = Attack {
        duration: 30,
        delay: 0,
        motion: 2,
    };
    assert!(action.permits_contact(17, 1));
    assert!(!action.permits_contact(18, 1));
    assert!(!action.permits_contact(25, 1));
    assert!(
        !Attack {
            delay: 29,
            ..action
        }
        .permits_contact(2, 1)
    );
}

#[test]
fn flinch_preserves_a_move_queued_release_in_both_pon_builds() {
    let (mut p, mut a) = setup();
    p.step(&mut a, HOLD);
    let f = p.step(
        &mut a,
        Input {
            direction: Some(Right),
            ..HIT
        },
    );
    assert!(f.hit && f.fired.is_none());
    for _ in 1..=17 {
        assert_eq!(p.step(&mut a, WAIT).fired, None);
    }
    let f = p.step(&mut a, WAIT);
    assert_eq!(f.cell.coordinates(), [1, 1]);
    assert_eq!(f.fired, Some(Shot::Normal));
    assert_eq!(p.step(&mut a, WAIT).fired, None);
}
