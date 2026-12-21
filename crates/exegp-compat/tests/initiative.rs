use exegp_compat::battle::{
    Side::{Left, Right},
    initiative::{Order, Reason, Record, compare, opening_word},
    selection::Selection,
};

fn chip(element: u8, sp: u16) -> Record {
    Record {
        hp: 40,
        sp,
        element,
    }
}

#[test]
fn check_availability_before_attribute_or_speed() {
    let active = chip(0, 120);
    let destroyed = Record {
        hp: 0,
        ..chip(2, 180)
    };
    let spent = chip(3, 0);
    assert_eq!(compare(active, destroyed, None), Order::Only(Left));
    assert_eq!(compare(spent, active, None), Order::Only(Right));
    assert_eq!(compare(spent, destroyed, Some(0)), Order::Skip);
}

#[test]
fn five_by_five_matchups_with_both_speed_directions_and_ties() {
    // Rows and columns: neutral, fire, water, wood, electric.
    // Dots mark comparisons that reach SP.
    let matrix = [b".RRRR", b"L.RL.", b"LL..R", b"LR..L", b"L.LR."];
    for (a, row) in matrix.iter().enumerate() {
        for (b, &winner) in row.iter().enumerate() {
            for (left, right, sp_winner) in [(60, 180, Right), (180, 60, Left), (180, 180, Left)] {
                for (word, tie_winner) in [(0xb957, Left), (0x18ac, Right)] {
                    let expected = match winner {
                        b'L' => Order::First(Left, Reason::Element),
                        b'R' => Order::First(Right, Reason::Element),
                        _ if left != right => Order::First(sp_winner, Reason::Speed),
                        _ => Order::First(tie_winner, Reason::Tie),
                    };
                    assert_eq!(
                        compare(chip(a as u8, left), chip(b as u8, right), Some(word)),
                        expected,
                        "{a} vs {b}"
                    );
                }
            }
        }
    }
}

#[test]
fn fixed_paths_do_not_fix_the_opening_tie() {
    let first = chip(0, 180);
    let path = Selection::from_state(0xe2ea);
    // First 20 matching paths at stride 17, observed by the SP transition.
    for (seed, side) in [
        (0x01cb, Left),
        (0x0682, Left),
        (0x0e36, Left),
        (0x1430, Right),
        (0x14da, Left),
        (0x1bb1, Right),
        (0x1f69, Left),
        (0x2079, Right),
        (0x2288, Left),
        (0x2750, Left),
        (0x2c07, Right),
        (0x3289, Left),
        (0x33bb, Right),
        (0x3a92, Left),
        (0x3ba2, Right),
        (0x4037, Right),
        (0x4e07, Right),
        (0x4f5b, Right),
        (0x5159, Left),
        (0x51bf, Left),
    ] {
        assert_eq!(Selection::from_state(seed), path);
        assert_eq!(
            compare(first, first, Some(opening_word(seed))),
            Order::First(side, Reason::Tie),
            "{seed:04X}"
        );
    }
    assert_eq!(opening_word(0x0093), 0x18ac);
    assert_eq!(opening_word(0x01cb), 0xd634);
}

#[test]
fn later_tie_requires_the_actual_comparison_word() {
    let same = chip(0, 160);
    assert_eq!(compare(same, same, None), Order::NeedsState);
    for (state, side) in [
        (0x7ccd, Right),
        (0x0a7c, Left),
        (0x5932, Left),
        (0xbcdd, Right),
    ] {
        assert_eq!(
            compare(same, same, Some(state)),
            Order::First(side, Reason::Tie)
        );
    }
}

#[test]
#[ignore = "requires the local rockmanexe-reverse round 7 corpus"]
fn compare_with_observed_attempts_using_effective_record_states() {
    use std::{
        env, fs,
        path::{Path, PathBuf},
    };
    let kb = env::var_os("ROCKMANEXE_REVERSE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../rockmanexe-reverse")
        });
    let data: serde_json::Value = serde_json::from_slice(
        &fs::read(kb.join("docs/exegp/samples/round7/samples.json")).unwrap(),
    )
    .unwrap();
    let samples = data["samples"].as_array().unwrap();
    assert_eq!(samples.len(), 31);
    for s in samples {
        let id = s["id"].as_str().unwrap();
        let seed = u16::from_str_radix(
            s["selection"]["state_before"]
                .as_str()
                .unwrap()
                .trim_start_matches("0x"),
            16,
        )
        .unwrap();
        let path = Selection::from_state(seed);
        let record = |i: u8| {
            let r = &s["record_state"][i.to_string()];
            Record {
                hp: r["hp"].as_u64().unwrap().try_into().unwrap(),
                sp: r["sp"].as_u64().unwrap().try_into().unwrap(),
                element: (r["w6"].as_u64().unwrap() >> 12).try_into().unwrap(),
            }
        };
        let [root, a, b, c] = path.opponent_records;
        let mut order = Vec::new();
        for (i, (slot, r)) in path.player_slots.into_iter().zip([a, b, c]).enumerate() {
            let l = (slot - 1) as u8;
            // Independently observed immediately before the second pair.
            let live = match (i, s["turn"].as_u64().unwrap(), seed) {
                (0, _, _) => Some(opening_word(seed)),
                (1, 1, 0xe2ea) => Some(0x7ccd),
                (1, 2, 0x8b44) => Some(0x5932),
                (1, 2, 7) => Some(0xbcdd),
                _ => None,
            };
            match compare(record(l), record(r), live) {
                Order::Skip => {}
                Order::Only(Left) => order.push(l),
                Order::Only(Right) => order.push(r),
                Order::First(Left, _) => order.extend([l, r]),
                Order::First(Right, _) => order.extend([r, l]),
                Order::NeedsState => panic!("{id} missing live state"),
            }
        }
        if record(root).eligible() {
            order.push(root);
        }
        if id == "R7-B03" {
            assert_eq!(order, [1, 3, 7, 11]);
            order.truncate(2); // KO stops the turn after record 3.
        }
        assert_eq!(serde_json::json!(order), s["observed_order"], "{id}");
    }
}
