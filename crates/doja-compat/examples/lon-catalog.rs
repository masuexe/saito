//! Inspect a local LoN ScratchPad without exporting the catalog.
use doja_compat::{
    ScratchPad,
    animation::AnimationBank,
    lon::{BattleData, Class},
};
use std::{error::Error, io::Read};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let usage = "usage: lon-catalog FILE.sp [internal-tip-id]";
    let path = args.next().ok_or(usage)?;
    let id = args
        .next()
        .map(|s| s.to_string_lossy().parse::<u16>())
        .transpose()?;
    if args.next().is_some() {
        return Err(usage.into());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(512_065)
        .read_to_end(&mut bytes)?;
    let sp = ScratchPad::open(&bytes)?;
    let data = BattleData::read(&sp)?;
    let entries = data.catalog.entries();
    let count = |class| {
        entries
            .iter()
            .filter(|t| t.folder_class() == Some(class))
            .count()
    };
    println!(
        "EXELoN: {} chips ({} Standard, {} Mega, {} Giga), {} chip/code pairs, {} PA recipes",
        entries.len(),
        count(Class::Standard),
        count(Class::Mega),
        count(Class::Giga),
        entries.iter().map(|t| t.codes.len()).sum::<usize>(),
        data.catalog.recipes().len()
    );
    println!(
        "{} attacks, {} patterns, {} trajectories",
        data.attacks().len(),
        data.patterns().len(),
        data.trajectories().len()
    );
    if let Some(id) = id {
        let tip = data.catalog.tip(id).ok_or("unknown LoN tip ID")?;
        let attack = data.attack_for(id).ok_or("missing LoN attack")?;
        let bank = AnimationBank::read(&sp)?;
        let codes: String = tip
            .codes
            .iter()
            .map(|&c| {
                if c == 100 {
                    '*'
                } else {
                    char::from(b'A' + c - 1)
                }
            })
            .collect();
        let ticks = attack
            .motion_ticks(&bank)
            .map_or_else(|| "loop".to_string(), |n| n.to_string());
        println!(
            "Tip {id} {} [{}] base power {} memory {} MB element {}",
            tip.name.as_deref().unwrap_or("-"),
            codes,
            tip.power,
            tip.memory,
            tip.element
        );
        println!(
            "Attack {} motion {} delay {} ticks {} pattern {} trajectory {}",
            tip.attack_id,
            attack.motion,
            attack.delay,
            ticks,
            attack.pattern_id,
            data.patterns()[usize::from(attack.pattern_id)].params[8]
        );
    }
    Ok(())
}
