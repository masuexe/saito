--!strict
-- EXE2's shared battle effects rules:
--   - Plain raw u16 damage (`damage_word = { plain = true }`)
--   - `00-00` player_anims: `flinch = 1, reaction = 2, move_arrive = 4, move_depart = 5` (`AE2E` `0x080856F0..0x080858A8`)

return {
    shake = "battle_rng",
    spark_steps_at_start = false,
    hit_marker_steps = { weakness = 18 },
    retype = "is_alone",
    damage_word = { plain = true },
    palette_flash = "pause_holds",
    palette_flash_order = "before_fades",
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
    -- AE2E `SpriteStep` (`0x0800212C`) applies part 0's palette nibble immediately when animations initialize
    -- (e.g. `14-02` elemental hit sparks, `14-08` charge glow, `10-0e` cubes, `10-4c` planets, `0c-03` guard shield).
    load_sets_part_palette = true,
    dimmed_update_steps_on_load = true,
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
    -- AE2E `BusterChargeAndFireCheck` (`0x08085A02`): 10f startup (`0..9`), glow & charge start on frame 11.
    charge_start_tick = 11,
    steps = {
        keys = { "right", "left", "up", "down" },
        confused = { up = "down", down = "up", left = "right", right = "left" },
        confused_random = true,
        idle_checks_target = true,
        bug = { stat = "move_bug", confused = 180 },
    },
    fade_clear = "past_target",
    banner = { slide_in = 9, hold = 30, slide_out = 9, release = "slides_out", bounces = false },
    telops = "apart",
    -- AE2E 0x0800DED2: StartBattleBanner(>=12) renders only the 8-char chip name (no attack power / +bonus).
    telop_shows_damage = false,
    rng1_per_frame = false,
    chip_icons = "navi_offset",
    -- AE2E 0x0800E13C / 0x0800D32C: remote non-dimming chip name stays up for 0x5A (90) ticks.
    used_chip_ticks = 90,
    used_chips_end_early = false,
    bug_flicker = false,
    panel_trail = "always",
    -- AE2E `gStatusVisualTable` (`0x080BB698`): Blind (`14-0b`) sits at `(0, 0)` over the body,
    -- while Confuse (`14-15`) sits at `z = 40` (`0x28`) above the head (`status_mark`).
    status_visual = { place = "status_mark", blind_at_origin = true },
    -- AE2E `gStatusVisualTable[0]` + `0x080855E4`: `10-0e anim 4` ice block encases MegaMan at `(0, 0, 0)` with 20f alternating blink.
    ice_visual = { encase_anim = 4, blink_ticks = 20 },
    draw_order = "slots",
    sprite_depth = "ground_and_priority",
    sprite_budget = { tiles = 0x2FF, palettes = 10 },
    player_anims = { flinch = 1, reaction = 2, move_arrive = 4, move_depart = 5 },
}
