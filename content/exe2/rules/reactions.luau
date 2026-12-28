--!strict
-- EXE2's reactions and Gen-1 max-index hit modifier table (`AE2E` `0x08084388` & `0x08085BE8`: indices `0..=5`).

return {
    hit_modifier = {
        mode = "max_index_table",
        read_pushes = false,
        table = {
            -- 0: no flinch, no mercy flash (buster, ZapRing)
            { flinch = false, flash = false },
            -- 1: flinch without mercy flash (Twister / Tornado multi-hit, AE2E `0x0808438E[1] = 0x01`)
            { flinch = true, flash = false },
            -- 2: Cannon / Ratton flinch and flash players only (AE2E `0x08084388[2] = 0x00`, `0x0808438E[2] = 0x03`)
            { flinch = true, flash = true },
            -- 3: standard flinch + mercy flash (Sword, CannBall, Heat Charge Shot)
            { flinch = true, flash = true },
            -- 4: heavy stagger / knockback without mercy flash (SuperArmor resists in EXE2, `0x08085C20`)
            { flinch = true, flash = false, knockback = true },
            -- 5: heavy stagger / knockback + mercy flash (SuperArmor resists in EXE2, `0x08085C20`)
            { flinch = true, flash = true, knockback = true },
        },
    },
    push_reading = {
        reads = "final",
        bits = 6,
        drag_bit = 0x01,
        obstacle_rows = {
            { dx = -1, dy = 0, panels = 6 },
            { dx = 1, dy = 0, panels = 6 },
            { dx = -1, dy = 0, panels = 1 },
            { dx = 1, dy = 0, panels = 1 },
            { dx = 0, dy = -1, panels = 1 },
            { dx = 0, dy = 1, panels = 1 },
            { dx = 0, dy = 0, panels = 0 },
        },
        obstacle_move_end = true,
        collision_pushes = { right = 0x0400, left = 0x0800, actor_right = 0, actor_left = 0, obstacles_only = true },
    },
    hit_test = {
        float_shoe_needs_self_bit = false,
        bubbled_as_submerged = false,
        elec_reaches_submerged = false,
        guard_breaks_to = 0x1002,
        guard_before_untouchable = true,
        guard_marks_direction = false,
        element_5_bypasses_guard = true,
        filtered_barrier_channel = true,
    },
    move_direction = "by_side",
    obstacle_slide_bounds = false,
    obstacle_slide_enters_bodies = true,
    request_clears = {
        attack = {},
        paralysis = { "anti_sword_triggered" },
        flinch = { "anti_sword_triggered" },
        drag = { "anti_sword_triggered" },
        cut_in = { "chip", "charged_chip" },
    },
    status_end = {
        flags = { "paralyzed", "blind", "immobilized", "confused" },
        requests = 0x8068,
        timers = { "paralyze", "confuse", "blind", "immobilize" },
    },
    push = {
        { dx = 1, dy = 0, panels = 6 },
        { dx = -1, dy = 0, panels = 6 },
        { dx = 1, dy = 0, panels = 1 },
        { dx = -1, dy = 0, panels = 1 },
        { dx = 0, dy = -1, panels = 1 },
        { dx = 0, dy = 1, panels = 1 },
        { dx = 0, dy = 0, panels = 0 },
        { dx = 0, dy = 0, panels = 0 },
        { dx = 0, dy = 0, panels = 0 },
        { dx = 0, dy = 0, panels = 0 },
    },
    slide_rows = {
        { dx = 0, dy = 0, panels = 0 },
        { dx = 0, dy = -1, panels = 1 },
        { dx = 0, dy = 1, panels = 1 },
        { dx = -1, dy = 0, panels = 1 },
        { dx = 1, dy = 0, panels = 1 },
        { dx = 0, dy = 0, panels = 0 },
    },
    bubble_bob = { 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 },
    -- AE2E `0x08085394`: 8 frames/panel forced slide (10 px/f X, 6 px/f Y).
    slide_speed = { x = 0xA_0000, y = 0x6_0000 },
    overlay_restart = "reload",
    stance_counter = "next_tick",
    trap_counter = "next_tick",
    idle_entry_counter = false,
    dead_player = "freed",
    -- AE2E `MegaManSetMinChipLockout` (`0x0808626C`): `lockout = max(lockout, attack.lockout)`.
    attack_end_lockout = "max_chip_lockout",
    -- AE2E `MegaManFireWeaponDispatch` (`0x08089254`): Charge > Chip > B+Back Guard > Buster.
    idle_action_priority = "charge_chip_guard_buster",
}
