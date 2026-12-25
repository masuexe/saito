//! Headless GP trace. Only the host reads files. No emulator, save or window.
use saito_gp_battle::{Battle, Catalog, Deck, Health, Stop};
use std::{env, ffi::OsStr, fs};

const USAGE: &str = "SAITO_EXEGP_ROM=/path/to/gp.gba gp-trace (--r14 [HEX_SEED] | --r13 | --r12 | left.gp.toml right.gp.toml HEX_SEED STAGE)";

fn read_deck(path: &OsStr) -> Result<Deck, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{path:?} {e}"))?;
    toml::from_str(&text).map_err(|e| format!("{path:?} {e}"))
}

fn main() -> Result<(), String> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let continuous = matches!(&args[..], [arg] if arg == "--r13");
    let demo = matches!(&args[..], [arg] if arg == "--r12");
    if matches!(&args[..], [arg] if arg == "--help") {
        println!("{USAGE}");
        return Ok(());
    }
    let path = env::var_os("SAITO_EXEGP_ROM").ok_or(USAGE)?;
    let rom = fs::read(&path).map_err(|e| format!("{path:?} {e}"))?;
    let catalog = Catalog::read(&rom).map_err(|e| format!("GP (A89J/A89E) {e:?}"))?;
    let (mut battle, seed) = if args.first().is_some_and(|v| v == "--r14") && args.len() <= 2 {
        let seed = if let Some(s) = args.get(1) {
            u16::from_str_radix(s.to_str().ok_or(USAGE)?.trim_start_matches("0x"), 16)
                .map_err(|_| USAGE)?
        } else {
            0xe2ea
        };
        (
            Battle::mirror(&catalog, seed).map_err(|e| format!("{e:?}"))?,
            seed,
        )
    } else {
        let (decks, seed, stage) = match &args[..] {
            [_] if continuous => (
                saito_gp_battle::poison_decks(&catalog).map_err(|e| format!("{e:?}"))?,
                0xe2ea,
                0,
            ),
            [_] if demo => {
                let decks = [
                    include_str!("r12/left.toml"),
                    include_str!("r12/right.toml"),
                ]
                .map(|text| toml::from_str(text).expect("valid R12 deck"));
                (decks, 0xe2ea, 0)
            }
            [left, right, word, field] => {
                let hex = word.to_str().ok_or(USAGE)?;
                let seed = u16::from_str_radix(hex.strip_prefix("0x").unwrap_or(hex), 16)
                    .map_err(|_| USAGE)?;
                let stage = field.to_str().ok_or(USAGE)?.parse().map_err(|_| USAGE)?;
                ([read_deck(left)?, read_deck(right)?], seed, stage)
            }
            _ => return Err(USAGE.into()),
        };
        let battle = if continuous || demo {
            Battle::new(&catalog, decks, seed, stage)
        } else {
            Battle::preview(&catalog, decks, seed, stage)
        }
        .map_err(|e| format!("{e:?}"))?;
        (battle, seed)
    };
    let opening = battle.state();
    println!(
        "Selection {seed:04X}  {:?}  {:?}  stage {}  RNG {:04X}",
        battle.paths(),
        opening.health,
        opening.stage,
        opening.word.unwrap()
    );
    loop {
        match battle.advance() {
            Ok(e) => println!(
                "T{}  {:?}  {:?}  HP {:?}  stage {}  RNG {:04X} (+{})",
                e.after.turn,
                e.action,
                e.after.paths,
                e.after.health.navis,
                e.after.stage,
                e.after.word.unwrap(),
                e.draws,
            ),
            Err(Stop::KnockedOut(side)) => {
                println!(
                    "KO {side:?}  HP {:?}  RNG {:04X}",
                    battle.state().health.navis,
                    battle.state().word.unwrap()
                );
                return Ok(());
            }
            Err(Stop::SlotIn { chip }) => {
                println!(
                    "Stopped before unsupported opponent Slot-In chip {chip}  RNG {:04X}",
                    battle.state().word.unwrap()
                );
                return Ok(());
            }
            Err(Stop::Decided(decision)) => {
                println!(
                    "Time up  {:?} wins by {:?}",
                    decision.winner, decision.reason
                );
                return Ok(());
            }
            Err(Stop::SelectionLimit) => {
                println!("Reached verified selection limit");
                return Ok(());
            }
            Err(Stop::NaviActions) if !continuous => break,
            Err(reason) => return Err(format!("Stopped before {reason:?}")),
        }
    }
    println!("Stopped before Navi actions  {:?}", battle.state().health);
    if demo {
        let observed = Health {
            navis: [440, 350],
            programs: [[10, 130, 90], [0; 3]],
        };
        println!("External R12 observation after Navi actions  {observed:?}");
        let event = battle
            .field_after_navis(observed)
            .map_err(|e| format!("{e:?}"))?;
        println!("Calculated field tick  {:?}", event.after.health);
    }
    Ok(())
}
