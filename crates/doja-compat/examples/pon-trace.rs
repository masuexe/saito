//! Advance the PoN action driver without opening a window or loading a save.
use doja_compat::{
    ScratchPad,
    animation::AnimationBank,
    pon::{Arena, Direction, Input, Player},
};
use std::{error::Error, io::Read};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let path = args
        .next()
        .ok_or("usage: pon-trace FILE.sp 'RB . . . ! .'")?;
    let commands = args
        .next()
        .and_then(|s| s.into_string().ok())
        .ok_or("missing input trace")?;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(512_065)
        .read_to_end(&mut bytes)?;
    let pad = ScratchPad::open(&bytes)?;
    let bank = AnimationBank::read(&pad)?;
    let mut player = Player::read(&pad, &bank)?;
    let mut arena = Arena::default();
    for (tick, keys) in commands.split_whitespace().enumerate() {
        let mut input = Input::default();
        for key in keys.chars() {
            match key {
                '.' if keys == "." => {}
                'B' => input.buster_held = true,
                '!' => input.hit = true,
                _ if input.direction.is_none() => {
                    input.direction = Some(match key {
                        'L' => Direction::Left,
                        'U' => Direction::Up,
                        'R' => Direction::Right,
                        'D' => Direction::Down,
                        _ => return Err(format!("invalid input at tick {tick}: {keys}").into()),
                    })
                }
                _ => return Err(format!("invalid input at tick {tick}: {keys}").into()),
            }
        }
        let frame = player.step(&mut arena, input);
        let [x, y] = frame.cell.coordinates();
        let layers = bank
            .pose(frame.motion, frame.tick, frame.cell, true)
            .ok_or("invalid player pose")?
            .count();
        println!(
            "{tick:03} ({x},{y}) {:?} pose={}/{} layers={layers} fired={:?} hit={} invulnerable={}",
            frame.state, frame.motion, frame.tick, frame.fired, frame.hit, frame.invulnerable
        );
    }
    Ok(())
}
