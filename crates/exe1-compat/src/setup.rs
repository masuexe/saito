//! Translating EXE1's [`Armor`] (`Normal | Heat | Aqua | Wood`) into engine setup facts.

use crate::Armor;
use saito_battle::rules::Fact;

/// Convert an EXE1 [`Armor`] into the player setup fact for `"armor"` (`Fact::Name(armor.name())`).
pub fn armor_fact<'c>(armor: Armor) -> Fact<'c> {
    Fact::Name(armor.name())
}
