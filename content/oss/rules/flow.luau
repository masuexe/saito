--!strict
-- OV0 0x0206CE90 selects state 0x1C on turn 16. Flag 0x32 freezes the Custom Gauge and enables MAX MODE.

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
    max_mode_skips_custom = true,
    max_mode_freezes_gauge = true,
    max_mode_reset_hp = 400,
    max_mode_start_banner = true,
    -- B6XJ OV0 0x0206A820 counts the entrance in the 60 ticks, then draws 8 exit frames.
    max_mode_ds_banners = true,
    banner_updates_inputs = false,
    dimmed_updates_pad = false,
}
