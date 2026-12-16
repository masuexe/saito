--!strict
-- Two rows of five and a temporary 5-card ADD.

local CHIP_KEYS = { "r", "select", "l", "a", "b", "start", "up", "down", "right", "left" }

return {
    slots = {
        -- Row 0: 0..4
        { kind = "chip_position", keys = CHIP_KEYS, up = { 0 }, down = { 5 }, right = { 1, 2, 3, 4, 10 }, left = { 10 } },
        { kind = "chip_position", keys = CHIP_KEYS, up = { 1, 0 }, down = { 6, 5 }, right = { 2, 3, 4, 10 }, left = { 0, 10 } },
        { kind = "chip_position", keys = CHIP_KEYS, up = { 2, 1, 0 }, down = { 7, 6, 5 }, right = { 3, 4, 10 }, left = { 1, 0, 10 } },
        { kind = "chip_position", keys = CHIP_KEYS, up = { 3, 2, 1, 0 }, down = { 8, 7, 6, 5 }, right = { 4, 10 }, left = { 2, 1, 0, 10 } },
        { kind = "chip_position", keys = CHIP_KEYS, up = { 4, 3, 2, 1, 0 }, down = { 9, 8, 7, 6, 5 }, right = { 10 }, left = { 3, 2, 1, 0, 10 } },
        -- Row 1: 5..9
        { kind = "chip_position", keys = CHIP_KEYS, up = { 0 }, right = { 6, 7, 8, 9, 10, 11 }, left = { 10, 11 } },
        { kind = "chip_position", keys = CHIP_KEYS, up = { 1, 0 }, right = { 7, 8, 9, 10, 11 }, left = { 5, 10 } },
        { kind = "chip_position", keys = CHIP_KEYS, up = { 2, 1, 0 }, right = { 8, 9, 10, 11 }, left = { 6, 5, 10 } },
        { kind = "chip_position", keys = CHIP_KEYS, up = { 3, 2, 1, 0 }, right = { 9, 10, 11 }, left = { 7, 6, 5, 10 } },
        { kind = "chip_position", keys = CHIP_KEYS, up = { 4, 3, 2, 1, 0 }, right = { 10, 11 }, left = { 8, 7, 6, 5, 10 } },
        -- 10: OK
        { kind = "ok", keys = { "a", "b", "l", "select", "down", "right", "left" }, down = { 11 }, right = { 0, 5 }, left = { 4, 9, 3, 2, 1, 0 } },
        -- 11: ADD button (`rules/add.luau`)
        { kind = "hidden", keys = { "start", "b", "select", "l", "a", "up", "right", "left" }, up = { 10 }, right = { 5, 0 }, left = { 9, 8, 7, 6, 5 } },
    },
    add_mode = { kind = "temporary_expand", step = 5, max_hand = 10 },
    -- OV0 0x020674C0 checks the pick count before moving from OK to ADD.
    ok_down_requires_empty_selection = true,
    redeal_kept = { 0, 0, 0, 0, 0 },
    emblem_at_window_return = false,
    chatbox_commands_wait_for_text = false,
    talking_characters = {
        all_but = " \n",
    },
    first_choosing_tick_reads_keys = true,
    run_message_at_key = false,
    invalid_picks = "refused",
    special_codes = "unstarred",
    program_advances = {
        once_a_round = false,
        keeps_regular = false,
        clears_past_end = false,
        in_screen_state = false,
        longest_first = true,
    },
    modifier_passes_regular = false,
    giga_holdback = false,
    status_until = "sending",
    hover = {
        runs = "while_choosing",
        to_dark = { {} },
        to_clear = { {} },
        players = { 31, 9 },
        sound = { counts = "while_dark", every = 61 },
    },
    restore_players = { 9, 31 },
    gauge_empties_at_open = true,
    fades_clear_at_ok = false,
    cursor_after_leaving = true,
    frame_counts_first = false,
    states_in_choosing = false,
    chatbox_end_clears_tiles = false,
    chatbox_character_ends_tick = false,
    variable_damage_shows = "damage",
}
