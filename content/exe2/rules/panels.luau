--!strict
-- EXE2's 10 panel types (`compat/panels.toml`, AE2E IWRAM `0x081E67E0` -> `0x030072E0`):
--   0 missing, 1 broken (1800f = 30.0s mend!), 2 normal, 3 cracked, 4 poison,
--   5 magnet (pulls grounded non-floating bodies toward the magnet panel's row),
--   6 grass (2x Fire & resets to normal, heals Wood 1 HP / 11f),
--   7 ice (2x Elec & does NOT break ice, slides),
--   8 lava (50 Fire damage & resets to normal, cleared by Aqua, never expires by time),
--   9 holy (damage_shift = 1 halving rounded up).

local panel_types = require("@exelib/panel_types")
local sparks = require("../lib/sparks")
local panels = require("@exelib/panels")

local BURN = panel_types.burn {
    damage = 50,
    spared_by = { "invisible", "submerged", "flashing" },
    mood = 0,
    players_while_dimmed = false,
    spark = sparks.fire,
}

-- EXE2's Ice panels (`AE2E` `0x0808311C` / `AE2J` `0x08082F54`):
-- Aqua Style does NOT resist Ice sliding in EXE2 (Aqua Ice-slide immunity was introduced in EXE3).
local function exe2_ice_slides(me: Object)
    if not me:status("float_shoe") and not me:status("submerged") and me:status("affected_by_ice") then
        me:set_request("slide", true)
        me.slide_type = "rows"
    end
end

local function exe2_ice_slide(_me: Object, _how: SlideHow): SlideAnswer?
    return "on"
end

return {
    types = {
        missing = { flags = 0x00018000 },
        broken = { flags = 0x00014000 },
        normal = { flags = 0x00010010 },
        cracked = { flags = 0x00010050 },
        poison = { flags = 0x00010110, trail_sound = asset.sound("poison-cloud"), stand = panel_types.poison },
        magnet = {
            flags = 0x00010210,
            trail_sound = asset.sound("zapring"),
        },
        grass = { flags = 0x00010410, doubles = "fire", stand = panel_types.grass(nil), cleared_by = "fire" },
        ice = {
            flags = 0x00010810,
            doubles = "elec",
            move_end = exe2_ice_slides,
            slide = exe2_ice_slide,
        },
        lava = { flags = 0x00011010, burn = BURN, cleared_by = "aqua" },
        holy = { flags = 0x00012010, damage_shift = 1 },
    },
    numbers = {
        "missing",
        "broken",
        "normal",
        "cracked",
        "poison",
        "magnet",
        "grass",
        "ice",
        "lava",
        "holy",
    },
    roles = { missing = "missing", broken = "broken", cracked = "cracked", normal = "normal" },
    start_visible = {
        { true, true, true, true, true, true, true, true },
        { true, true, true, true, true, true, true, true },
        { true, true, true, true, true, true, true, true },
        { true, true, true, true, true, true, true, true },
        { true, true, true, true, true, true, true, true },
    },
    front_edges = {
        { false, false, false, false, false, false, false, false },
        { false, false, false, false, false, false, false, false },
        { false, false, false, false, false, false, false, false },
        { false, true, true, true, true, true, true, false },
        { false, false, false, false, false, false, false, false },
    },
    step = {
        grounded = {
            { require = 0x00000010, forbid = 0x3b8800a0 },
            { require = 0x00000030, forbid = 0x37880080 },
        },
        floor_free = {
            { require = 0x00000000, forbid = 0x3b8800a0 },
            { require = 0x00000020, forbid = 0x37880080 },
        },
    },
    dash_step = {
        grounded = {
            { require = 0x00000010, forbid = 0x3f8800a0 },
            { require = 0x00000030, forbid = 0x3f880080 },
        },
        floor_free = {
            { require = 0x00000000, forbid = 0x3f8800a0 },
            { require = 0x00000020, forbid = 0x3f880080 },
        },
    },
    any_side_step = {
        grounded = {
            { require = 0x00000010, forbid = 0x07800000 },
            { require = 0x00000010, forbid = 0x0B800000 },
        },
        floor_free = {
            { require = 0x00000000, forbid = 0x07800000 },
            { require = 0x00000000, forbid = 0x0B800000 },
        },
    },
    -- AE2E 0x080086D8 / AE2J 0x08008598: Broken panels mend after 1800 frames (30.0s)!
    mend = { normal = 1800, battle_mode_1 = 1800 },
    reservations = "unmarked",
    type_mask = 0x00023F5F,
    occupied_mask = panels.OCCUPIED,
    drawn = "own_tables",
}
