--!strict
-- EXE2's battle flow rules:
--   - 10-turn NetBattle limit (`final_turn = 10`, AE2E `0x0801122C`) + cumulative damage Judge (`0x08005F9C`).
--   - `fight_cycles = { 11, 2 }` (Wood-on-Grass heals 1 HP every 11 frames, AE2E `0x08005AA6`).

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
    fight_cycles = { 11, 2 },
    final_turn = 10,
    banner_updates_inputs = false,
    dimmed_updates_pad = false,
}
