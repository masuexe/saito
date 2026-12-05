--!strict
-- EXE3's battle flow rules: Turn 15 Final Turn & Hit Damage Judge (0x08014CDC, 0x08006D70), no transformation
-- sequencers, joypad custom request.

return {
    result_words = 37,
    sequencer_before_custom = false,
    escape_check = false,
    result_wait = { normal = 102, special = 65 },
    low_hp_music = false,
    low_hp_sound = "hud_mod42",
    navi_win_banner = "never",
    intro_steps_on_init = true,
    sequencer_at_turn_start = false,
    custom_request = "joypads",
    fight_cycles = { 10, 2 },
    -- A6BE 0x08006A00..0x08006A8A: `0x0800703C` (actor pad update) does NOT run during the
    -- turn-start banner; only once fighting unpauses, preserving B release across Custom Screen.
    banner_updates_inputs = false,
    -- A6BE 0x08006BBE: Fight state 0xC (TimeFreeze/dimmed) only calls `0x080070A4` (dimmed pad),
    -- never `0x0800703C`, so releasing B during opponent dimming fires the held charge on undim.
    dimmed_updates_pad = false,
}
