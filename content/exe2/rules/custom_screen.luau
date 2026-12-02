--!strict
-- EXE2's Custom Screen slot layout: 2 rows of 5 chip slots (0..9), OK (slot 10), and ADD (slot 11).

return {
    slots = {
        -- 0..4: top row
        {
            kind = "chip_position",
            keys = { "a", "b", "r", "l", "start", "select", "up", "down", "right", "left" },
            up = { 0 },
            down = { 5, 8 },
            right = { 1, 2, 3, 4, 8, 10 },
            left = { 10 },
        },
        {
            kind = "chip_position",
            keys = { "a", "b", "r", "l", "start", "select", "up", "down", "right", "left" },
            up = { 1, 0 },
            down = { 6, 5, 8 },
            right = { 2, 3, 4, 8, 10 },
            left = { 0, 10 },
        },
        {
            kind = "chip_position",
            keys = { "a", "b", "r", "l", "start", "select", "up", "down", "right", "left" },
            up = { 2, 1, 0 },
            down = { 7, 6, 8, 5 },
            right = { 3, 4, 8, 10 },
            left = { 1, 0, 10 },
        },
        {
            kind = "chip_position",
            keys = { "a", "b", "r", "l", "start", "select", "up", "down", "right", "left" },
            up = { 3, 2, 1, 0 },
            down = { 8, 7, 6, 5 },
            right = { 4, 10 },
            left = { 2, 1, 0, 10 },
        },
        {
            kind = "chip_position",
            keys = { "a", "b", "r", "l", "start", "select", "up", "down", "right", "left" },
            up = { 4, 3, 2, 1, 0 },
            down = { 9, 8, 7, 6, 5 },
            right = { 10 },
            left = { 3, 2, 1, 0, 10 },
        },
        -- 5..9: bottom row (slots 5..9 unlock via Custom Style, HubStyle, and ADD)
        {
            kind = "chip_position",
            keys = { "a", "b", "r", "l", "start", "select", "up", "down", "right", "left" },
            up = { 0 },
            down = { 5, 8 },
            right = { 6, 7, 8, 9, 10 },
            left = { 10 },
        },
        {
            kind = "chip_position",
            keys = { "a", "b", "r", "l", "start", "select", "up", "down", "right", "left" },
            up = { 1, 0 },
            down = { 6, 5, 8 },
            right = { 7, 8, 9, 10 },
            left = { 5, 10 },
        },
        {
            kind = "chip_position",
            keys = { "a", "b", "r", "l", "start", "select", "up", "down", "right", "left" },
            up = { 2, 1, 0 },
            down = { 7, 6, 8, 5 },
            right = { 8, 9, 10 },
            left = { 6, 5, 10 },
        },
        {
            kind = "chip_position",
            keys = { "a", "b", "r", "l", "start", "select", "up", "down", "right", "left" },
            up = { 3, 2, 1, 0 },
            down = { 8, 7, 6, 5 },
            right = { 9, 10 },
            left = { 7, 6, 5, 2, 1, 0, 10 },
        },
        {
            kind = "chip_position",
            keys = { "a", "b", "r", "l", "start", "select", "up", "down", "right", "left" },
            up = { 4, 3, 2, 1, 0 },
            down = { 9, 8, 7, 6, 5 },
            right = { 10 },
            left = { 8, 7, 6, 5, 3, 2, 1, 0, 10 },
        },
        -- 10: OK
        {
            kind = "ok",
            keys = { "a", "b", "l", "select", "down", "right", "left" },
            down = { 11 },
            right = { 0, 9 },
            left = { 4, 3, 2, 1, 0, 9 },
        },
        -- 11: ADD button (claimed by `rules/add.luau`)
        {
            kind = "hidden",
            keys = { "start", "b", "select", "l", "a", "up", "right", "left" },
            up = { 10 },
            right = { 5, 0 },
            left = { 9, 8, 7, 6, 5, 4, 3, 2, 1, 0 },
        },
    },
    emblem_at_window_return = false,
    chatbox_commands_wait_for_text = false,
    talking_characters = {
        only = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz"
            .. "アイウエオカキクケコサシスセソタチツテトナニヌネノハフヘホマミムメモヤユヨラリルレロワ熱斗ヲンガギグゲゴ",
    },
    first_choosing_tick_reads_keys = false,
    run_message_at_key = true,
    invalid_picks = "refused",
    special_codes = "unstarred",
    program_advances = { once_a_round = false, keeps_regular = false, clears_past_end = true, in_screen_state = true },
    modifier_passes_regular = true,
    -- AE2E `InitBattleDeck` (`0x0800E400..0x0800E430`): Gospel chips (`261..264`) are shuffled
    -- uniformly across all non-Regular deck slots (can appear in Turn 1 opening hands).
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
    gauge_empties_at_open = false,
    fades_clear_at_ok = true,
    cursor_after_leaving = false,
    frame_counts_first = true,
    states_in_choosing = true,
    chatbox_end_clears_tiles = true,
    chatbox_character_ends_tick = true,
    variable_damage_shows = "question_marks",
}
