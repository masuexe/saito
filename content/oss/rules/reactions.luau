--!strict
-- OSS hit reactions, max-index hit modifiers, and Gen-1 intake dispatch.

local NO_SLIDE = { dx = 0, dy = 0, panels = 0 }

return {
    push = {
        NO_SLIDE,
        NO_SLIDE,
        NO_SLIDE,
        NO_SLIDE,
        NO_SLIDE,
        NO_SLIDE,
        NO_SLIDE,
        NO_SLIDE,
        NO_SLIDE,
        NO_SLIDE,
    },
    push_reading = {
        reads = "by_hitter_flip",
        bits = 4,
        drag_bit = 0x40,
        obstacle_rows = { NO_SLIDE },
        collision_pushes = {
            right = 0x0400,
            left = 0x0800,
        },
    },
    hit_modifier = {
        mode = "max_index_table",
        -- B6XJ OV0 0x0206EB72..0x0206EB88: final_damage < 10 skips both flinch and 78f mercy flash.
        flinch_min_damage = 10,
        -- B6XJ OV0 0x0206E92C: dimmed hits settle live and queue flinch/mercy while dimmed.
        dimmed_reactions = true,
        -- B6XJ OV0 0x0206EBB0: damaging hits break an existing freeze silently.
        damage_breaks_freeze = true,
        table = {
            {},
            { flinch = true },
            { flinch = true, flash = true },
            { flinch = true, flash = true },
            { flinch = true, ignores_super_armor = true },
        },
    },
    hit_test = {
        float_shoe_needs_self_bit = false,
        bubbled_as_submerged = false,
        elec_reaches_submerged = false,
        guard_breaks_to = 0x00,
        guard_before_untouchable = true,
        guard_marks_direction = false,
        element_5_bypasses_guard = true,
        filtered_barrier_channel = true,
        attacker_hits_invis_flash = true,
    },
    obstacle_slide_bounds = false,
    move_direction = "absolute",
    bubble_bob = {
        0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0,
    },
    slide_speed = { x = 0xA0000, y = 0x80000 },
    overlay_restart = "reload",
    stance_counter = "at_once",
    trap_counter = "at_once",
    idle_entry_counter = true,
    dead_player = "freed",
    attack_end_lockout = "max_chip_lockout",
    idle_action_priority = "charge_chip_guard_buster",
    request_clears = {
        attack = { "chip", "charged_chip" },
        paralysis = { "chip", "charged_chip", "anti_sword_triggered" },
        flinch = { "chip", "charged_chip", "anti_sword_triggered" },
        drag = { "chip", "charged_chip", "anti_sword_triggered" },
        cut_in = {},
    },
    status_end = {
        flags = { "paralyzed", "blind", "immobilized", "confused" },
        requests = 0x8068,
        timers = { "paralyze", "confuse", "blind", "immobilize" },
    },
}
