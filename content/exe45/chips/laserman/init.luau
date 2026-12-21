--!strict
-- LaserMan, LasrMnSP and LasrMnDS fire a piercing laser along the row.

local navi = require("@self/navi")
local navi_chips = require("../lib/navi_chips")
local sp_chips = require("../rules/sp_chips")

-- LaserMan's row of the navi chips' damage (0x08018B48's row 17), by step.
local ROW: { number } = { 220, 210, 200, 190, 180, 170, 160, 150, 140, 130, 120 }

local laserman: Chip = {
    real_op_direct = true,
    codes = { "A" },
    real_op_free = true,
    element = "null",
    family = "null",
    class = "mega",
    rarity = 3,
    mb = 60,
    damage = 100,
    hit_param = 148,
    lockout = 0,
    flags = { "dimming", "has_damage", "navi", "library" },
    dimming = navi.controller { id = "laserman/controller", palette = 0 }.hook,
    auto_battle = { class = "into_reach", range = "ahead_in_row" },
}

local lasrmn_sp: Chip = {
    real_op_direct = true,
    codes = { "A" },
    element = "null",
    family = "null",
    class = "mega",
    rarity = 4,
    mb = 80,
    sp = ROW,
    damage = sp_chips.damage,
    hit_param = 148,
    lockout = 0,
    flags = { "dimming", "has_damage", "navi", "library" },
    dimming = navi.controller { id = "lasrmn-sp/controller", palette = 10 }.hook,
    megaman = "light",
    auto_battle = { class = "into_reach", range = "ahead_in_row" },
}

local lasrmn_ds: Chip = {
    real_op_direct = true,
    codes = { "A" },
    element = "null",
    family = "null",
    class = "mega",
    rarity = 4,
    mb = 80,
    damage = { formula = "count", of = { panels = "hole" }, by_count = navi_chips.by_holes(ROW) },
    hit_param = 148,
    lockout = 0,
    flags = { "dimming", "has_damage", "navi", "library", "variable_damage" },
    dimming = navi.controller { id = "lasrmn-ds/controller", palette = 11 }.hook,
    megaman = "dark",
    auto_battle = { class = "into_reach", range = "ahead_in_row" },
}

return { laserman = laserman, ["lasrmn-sp"] = lasrmn_sp, ["lasrmn-ds"] = lasrmn_ds }
