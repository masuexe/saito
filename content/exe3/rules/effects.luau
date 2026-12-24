--!strict
-- EXE3's shared battle effects rules (Gen-1: plain raw u16 damage, battle_rng shake at 0x08022AE4).

return {
    shake = "battle_rng",
    spark_steps_at_start = false,
    hit_marker_steps = { weakness = 18 },
    retype = "is_alone",
    -- Gen-1 (EXE1-3): raw u16 damage passes through unchanged (no bit-15 doubling, no bit-14 status encoding).
    damage_word = { plain = true },
    palette_flash = "pause_holds",
    palette_flash_order = "before_fades",
    -- EXE3 EffectObj 0x08 variant 0 (A6BE 0x080EE5C8 / A3XE 0x080EE6B8 / A3XJ 0x080EEFB0)
    -- runs in palette-transform slot 17 (after subtractive dimming slot 15, before
    -- full-screen fade slots 18–19) and alternates saturated RGB555 +16 (`0x4210`) /
    -- +24 (`0x6318`) on BG palettes 0..8 every 4 ticks.
    palette_flash_style = "pulse_add",
    afterimages_run_while_paused = false,
    form_overlay = {
        start = "at_once_in_fight",
        reloads_animation = false,
        palette_each_tick = false,
        facing_each_tick = false,
        waiting_steps = true,
        run_while_paused = true,
    },
    afterimages_wear_overlays = false,
    -- EXE3 applies part 0's palette nibble immediately on animation load (e.g. Bug Style `00-00` anims 7/19/27
    -- carry +15 to map Elec/Heat/Aqua/Wood palettes 3/6/9/12 -> 18/21/24/27 from frame 0, and `0c-04` anim 4
    -- Barriers carry +6 to map palettes 0..3 -> 6..9 on frame 0).
    load_sets_part_palette = true,
    dimmed_update_steps_on_load = false,
    immobilized_blinks = false,
    obstacle_actions = "own_from_6",
    full_synchro_aura = {
        follows_identity = false,
        steps_while_paused = true,
        stops_at_a_pause_in_the_fight = true,
        spawn_runs_while_paused = false,
    },
    charge_glow = "with_charge",
    charge = "per_button",
    -- A6BE 0x080B4AF2: 10 startup hold ticks return early; tick 11 spawns glow (`0x080EDFDE`) + SFX `0xB5`.
    charge_start_tick = 11,
    steps = {
        keys = { "right", "left", "up", "down" },
        confused = { up = "down", down = "up", left = "right", right = "left" },
        idle_checks_target = true,
        bug = { stat = "move_bug", confused = 0x7FFF },
    },
    fade_clear = "past_target",
    banner = { slide_in = 9, hold = 30, slide_out = 9, release = "slides_out", bounces = false },
    telops = "apart",
    -- A6BE 0x08010732: StartBattleBanner(>=13) renders only the 8-char chip name (no attack power / +bonus).
    telop_shows_damage = false,
    rng1_per_frame = false,
    chip_icons = "navi_offset",
    -- A6BE 0x080109C8 / 0x0801019C: remote non-dimming chip name stays up for 0x5A (90) ticks.
    used_chip_ticks = 90,
    used_chips_end_early = false,
    bug_flicker = false,
    panel_trail = "always",
    status_visual = { place = "status_mark" },
    draw_order = "slots",
    sprite_depth = "ground_and_priority",
    sprite_budget = { tiles = 0x2FF, palettes = 10 },
    player_anims = { flinch = 8, reaction = 9, move_arrive = 0x0A, move_depart = 0x0B },
}
