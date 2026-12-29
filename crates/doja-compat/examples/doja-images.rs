//! Validate a local ScratchPad and report inventory without exporting assets.
use doja_compat::{ImageBank, ScratchPad, animation::AnimationBank};
use std::{error::Error, io::Read};
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next().ok_or("expected a ScratchPad (.sp) path")?;
    let frames = match args.next() {
        None => false,
        Some(arg) if arg == "--frames" && args.next().is_none() => true,
        _ => return Err("usage: doja-images FILE.sp [--frames]".into()),
    };
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(512_065)
        .read_to_end(&mut bytes)?;
    let pad = ScratchPad::open(&bytes)?;
    let bank = ImageBank::read(&pad)?;
    for entry in 1..=3 {
        let sheets = bank.group(entry).unwrap();
        println!(
            "{} [{entry}] {} sheets, {} indexed pixels, {} with transparency",
            bank.game().label(),
            sheets.len(),
            sheets.iter().map(|s| s.indices().len()).sum::<usize>(),
            sheets.iter().filter(|s| s.transparent().is_some()).count()
        );
    }
    if frames {
        let animations = AnimationBank::read(&pad)?;
        println!(
            "{} {} tables, {} cuts, {} sequences, {} steps, {} motions ({} looping)",
            animations.game().label(),
            animations.table_count(),
            animations.cut_count(),
            animations.sequence_count(),
            animations.step_count(),
            animations.motions().len(),
            animations.motions().iter().filter(|m| m.looping()).count()
        );
    }
    Ok(())
}
