--!strict
-- EXE1 status effects (`paralyze`, `confuse`, `blind`, `immobilize`, `freeze`, `bubble`) and status intake rules.

local barriers = require("../lib/barriers")
local status = {}

-- These requests use the battle engine’s reaction bits, independent of the ROM hit masks.
status.paralyze = new.status {
    id = "paralyze",
    requests = 0x0008,
    duration = 120,
    timer = "paralyze",
}

status.confuse = new.status {
    id = "confuse",
    requests = 0x0080,
    duration = 300,
    timer = "confuse",
}

status.blind = new.status {
    id = "blind",
    requests = 0x0020,
    duration = 300,
    timer = "blind",
}

status.immobilize = new.status {
    id = "immobilize",
    requests = 0x0040,
    duration = 120,
    timer = "immobilize",
}

status.freeze = new.status {
    id = "freeze",
    requests = 0x10000,
    duration = 610,
    timer = "freeze",
    cancels_flinch = true,
}

status.bubble = new.status {
    id = "bubble",
    requests = 0x20000,
    duration = 120,
    timer = "bubble",
    survives_counter = true,
}

status.rules = {
    hp_drain = { periods = "stat", stops_while_paused = false },
    custom_drain = { periods = "stat", status = 1 },
    form_tick = false,
    form_keeps_back_special = false,
    flash_hides_on_clear = false,
    invis_hides_from_opponent = true,
    -- AREE `0x080566E8` (`navi[+0x00] = 0x4E` = 78f) & `0x08056DDA` (`lsr #2` = 2-on/2-off visibility blink throughout).
    mercy_flash_ticks = 78,
    mercy_white_flash_ticks = 0,
    flinch_restarts = false,
    missing_collision_status = 0xE55EC002,
    reactions = "flash_timer_first",
    reaction_actions = "plain",
    drag = { poses = { otherwise = 5 }, ending = "keeps_pose" },
    bugs_before_drain = false,
    no_charge_drive = false,
    hp_loss = "hp_alone",
    hit_sound = "by_navi",
    barrier = {
        stops_while_paused = true,
        ticks_while_dimmed = false,
        wind = "takes_away",
        types = barriers.types,
    },
    anti_traps = {
        damage_min = 0,
        armed_swallows_below = false,
        sword_spares = 0x10000,
        drops_requests = 0,
        before_barrier = true,
    },
    chip_destruction = "hand",
    pierce_ends_flash = true,
    paralyze_clears_flash = true,
    -- Act00_LockMash, AREE 080568C6 / AREJ 08056686. After 10 blink ticks
    -- each newly pressed face or direction button removes ten extra ticks.
    freeze_mash = { buttons = 0xF3, ticks_per_press = 10, active_ticks = 600 },
    hit_ends_submerged = false,
    direct_damage_judged = true,
    emotion = { enabled = false },
    counter_hits = false,
    form_break = "any_form",
    weakness_hit_breaks_form = false,
    weakness_mark = "weak_element_damage",
    paused_navi = "stops_at_control",
    timers_while_paused = false,
    idle_stands = true,
    idle_asks_controller = false,
    link_body_damage = nil,
    link_body_hit_mod = 0,
}

return status
