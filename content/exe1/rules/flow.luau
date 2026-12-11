--!strict
-- EXE1 battle flow rules (`AREE` 0x080061AC / `AREJ` 0x0800619C):
--   - NO Damage Judge (`final_turn = false`) and NO Turn-16 Draw.
--   - Turn-16 activates `MAX MODE` (`max_mode_turn = 16`): forces Attack/Rapid/Charge = 5 + no-flinch and continues fighting.

return {
    result_words = 37,
    sequencer_before_custom = false,
    escape_check = false,
    result_wait = { normal = 102, special = 65 },
    low_hp_music = false,
    navi_win_banner = "never",
    intro_steps_on_init = true,
    sequencer_at_turn_start = false,
    custom_request = "joypads",
    fight_cycles = { 10, 2 },
    final_turn = false,
    max_mode_turn = 16,
    banner_updates_inputs = false,
    dimmed_updates_pad = false,
}
