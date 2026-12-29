//! Mobile battles share Saito's GBA bindings. Only the resolved actions enter a match.
use crate::{nav::Direction, shell::Shell};
use saito_battle::input::keys;

pub fn held(shell: &Shell) -> u16 {
    shell.keys.held | shell.keys.mouse_held | shell.pad.held(&shell.bindings)
}

pub enum Custom {
    Move(Direction),
    Choose,
    Undo,
    JumpToOk,
}

pub fn custom(bit: u16, repeat: bool) -> Option<Custom> {
    Some(match bit {
        keys::UP => Custom::Move(Direction::Up),
        keys::DOWN => Custom::Move(Direction::Down),
        keys::LEFT => Custom::Move(Direction::Left),
        keys::RIGHT => Custom::Move(Direction::Right),
        keys::A if !repeat => Custom::Choose,
        keys::B if !repeat => Custom::Undo,
        keys::START if !repeat => Custom::JumpToOk,
        _ => return None,
    })
}
