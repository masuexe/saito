--!strict
-- EXE1 Custom Screen layout: 3 rows x 5 cols (slots 0..=4 row 0, 5..=9 row 1, 10 OK, 11 ADD, 12..=16 row 2).
--   - TemporaryExpand ADD: +5 slots up to 15, 0 discard, resets on next turn with >= 1 chip.
--   - Program Advances: exact `(chip, code)` sequences, longest-first scan (5 -> 4 -> 3).

local CHIP_KEYS = { "a", "b", "r", "l", "start", "select", "up", "down", "right", "left" }

return {
    slots = {
        -- Row 0: 0..4
        { kind = "chip_position", keys = CHIP_KEYS, up = { 0 }, down = { 5, 12 }, right = { 1, 2, 3, 4, 10 }, left = { 10 } },
        { kind = "chip_position", keys = CHIP_KEYS, up = { 1, 0 }, down = { 6, 13, 5 }, right = { 2, 3, 4, 10 }, left = { 0, 10 } },
        { kind = "chip_position", keys = CHIP_KEYS, up = { 2, 1, 0 }, down = { 7, 14, 6, 5 }, right = { 3, 4, 10 }, left = { 1, 0, 10 } },
        { kind = "chip_position", keys = CHIP_KEYS, up = { 3, 2, 1, 0 }, down = { 8, 15, 7, 6, 5 }, right = { 4, 10 }, left = { 2, 1, 0, 10 } },
        { kind = "chip_position", keys = CHIP_KEYS, up = { 4, 3, 2, 1, 0 }, down = { 9, 16, 8, 7, 6, 5 }, right = { 10 }, left = { 3, 2, 1, 0, 10 } },
        -- Row 1: 5..9
        { kind = "chip_position", keys = CHIP_KEYS, up = { 0 }, down = { 12, 13, 14 }, right = { 6, 7, 8, 9, 10, 11 }, left = { 10, 11 } },
        { kind = "chip_position", keys = CHIP_KEYS, up = { 1, 0 }, down = { 13, 12, 14 }, right = { 7, 8, 9, 10, 11 }, left = { 5, 10 } },
        { kind = "chip_position", keys = CHIP_KEYS, up = { 2, 1, 0 }, down = { 14, 13, 12 }, right = { 8, 9, 10, 11 }, left = { 6, 5, 10 } },
        { kind = "chip_position", keys = CHIP_KEYS, up = { 3, 2, 1, 0 }, down = { 15, 14, 13, 12 }, right = { 9, 10, 11 }, left = { 7, 6, 5, 10 } },
        { kind = "chip_position", keys = CHIP_KEYS, up = { 4, 3, 2, 1, 0 }, down = { 16, 15, 14, 13, 12 }, right = { 10, 11 }, left = { 8, 7, 6, 5, 10 } },
        -- 10: OK
        { kind = "ok", keys = { "a", "b", "l", "select", "down", "right", "left" }, down = { 11 }, right = { 0, 5, 12 }, left = { 4, 9, 16, 3, 2, 1, 0 } },
        -- 11: ADD button (`rules/add.luau`)
        { kind = "hidden", keys = { "start", "b", "select", "l", "a", "up", "right", "left" }, up = { 10 }, right = { 5, 12, 0 }, left = { 9, 16, 8, 7, 6, 5 } },
        -- Row 2: 12..16
        { kind = "chip_position", keys = CHIP_KEYS, up = { 5, 0 }, down = { 12 }, right = { 13, 14, 15, 16, 11, 10 }, left = { 11, 10 } },
        { kind = "chip_position", keys = CHIP_KEYS, up = { 6, 1 }, down = { 13 }, right = { 14, 15, 16, 11, 10 }, left = { 12, 11, 10 } },
        { kind = "chip_position", keys = CHIP_KEYS, up = { 7, 2 }, down = { 14 }, right = { 15, 16, 11, 10 }, left = { 13, 12, 11, 10 } },
        { kind = "chip_position", keys = CHIP_KEYS, up = { 8, 3 }, down = { 15 }, right = { 16, 11, 10 }, left = { 14, 13, 12, 11, 10 } },
        { kind = "chip_position", keys = CHIP_KEYS, up = { 9, 4 }, down = { 16 }, right = { 11, 10 }, left = { 15, 14, 13, 12, 11, 10 } },
    },
    add_mode = { kind = "temporary_expand", step = 5, max_hand = 15 },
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
