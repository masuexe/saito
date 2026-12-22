//! Compare the public event stream with the cartridge captures. Only the
//! opening decks, selection word and starting field go into the simulation.
use saito_gp_battle::{Battle, Catalog, Deck, Impact, Side, Stop};
use serde_json::{Value, json};
use std::{env, fs, path::PathBuf};

fn check_route(mut battle: Battle, round: u8, row: &Value) -> usize {
    let record = |side, slot| {
        if side == Side::Left {
            slot - 1
        } else {
            slot + 11
        }
    };
    let mut events = vec![];
    let mut last = battle.state();
    loop {
        let e = match battle.step() {
            Ok(event) => event,
            Err(Stop::NaviActions) => break,
            Err(reason) => panic!("premature stop {reason:?}"),
        };
        assert_eq!(e.before, last);
        assert_eq!(e.after, battle.state());
        last = e.after;
        let a = e.action;
        assert_eq!(battle.decks()[a.side as usize].slots()[a.slot], a.chip);
        let change = match e.impact {
            Impact::Hit {
                slot,
                before,
                after,
            } if before != after => {
                let foe = if a.side == Side::Left {
                    Side::Right
                } else {
                    Side::Left
                };
                json!([record(foe, slot), before, after])
            }
            _ => json!([]),
        };
        let [left, right] = e.after.health.navis;
        let stage = e.after.stage;
        let mut event = vec![
            json!(record(a.side, a.slot)),
            json!(e.draws),
            json!(e.after.word),
            json!(left),
            json!(right),
        ];
        if round == 10 {
            assert_eq!(row[1][events.len()][1], stage);
        } else {
            event.push(json!(stage));
        }
        event.push(change);
        events.push(Value::Array(event));
        assert!(events.len() <= 6);
    }
    assert_eq!(events.as_slice(), row[0].as_array().unwrap());
    events.len()
}

#[test]
#[ignore = "requires local A89J and the rockmanexe-reverse R10 and R11 fixtures"]
fn a89j_program_events_match_both_stage_corpora() {
    let cat = Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
    let root = env::var_os("ROCKMANEXE_REVERSE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../rockmanexe-reverse")
        });
    let deck = |slots: &[(usize, u8)]| {
        slots.iter().fold(Deck::default(), |deck, &(slot, id)| {
            deck.replacing(&cat, slot, id).unwrap()
        })
    };
    let right = deck(&[(0, 239), (1, 4), (3, 119)]);
    for round in [10, 11] {
        let path = root.join(format!("docs/exegp/samples/round{round}/samples.json"));
        let data: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        let routes = data["routes"].as_array().unwrap();
        let mut count = 0;
        for (i, row) in routes.iter().enumerate() {
            let (left, seed, stage) = if round == 10 {
                let navi = [200, 208, 210, 239][i / 10];
                let blade = [31, 30][i / 5 % 2];
                let seed = [0xe2ea, 0x0293, 0x0a92, 0xe4db][i % 4];
                (
                    deck(&[(0, navi), (1, blade), (3, 4), (6, 68)]),
                    seed,
                    (i % 5) as u8,
                )
            } else {
                let setter = 184 + (i / 4) as u8;
                let blade = [30, 31][i / 2 % 2];
                let seed = [0x42d6, 0x0293][i % 2];
                (deck(&[(1, setter), (3, blade), (6, 68)]), seed, 0)
            };
            let battle = Battle::new(&cat, [left, right], seed, stage).unwrap();
            count += check_route(battle, round, row);
        }
        assert_eq!(
            (routes.len(), count),
            if round == 10 { (40, 180) } else { (28, 116) }
        );
    }
}
