--!strict
-- JunkMan, JunkMnSP and JunkMnDS (EXE4 chips 0x0F8 to 0x0FA): navi chips, the dimming chips' action 0x0C, its variant
-- 0x40: their controller (./navi) brings JunkMan, who throws every obstacle on the field at the nearest of the other
-- side's navis in front of him (the poltergeist, @exelib/poltergeist); each chip states his palette (0x0800B950 by its
-- first parameter, its level 0, 3 or 4: two palettes a variant, times 0, 2 or 3). JunkMnSP's damage goes by how fast
-- its user deleted JunkMan SP (rules/sp_chips: formula 10, the table's row 9), JunkMnDS's by the field's holes (formula
-- 32).
-- Their records are written by tools/exe4/gen_content.py (bn6battle-verify) from the EXE4 ROMs.

local navi = require("@self/navi")
local navi_chips = require("../lib/navi_chips")
local sp_chips = require("../rules/sp_chips")

-- JunkMan's row of the navi chips' damage (0x08018B48's row 9), by step.
local ROW: { number } = { 200, 190, 180, 170, 160, 150, 140, 130, 120, 110, 100 }

local junkman: Chip = {
    real_op_direct = true,
    codes = { "A" },
    element = "null",
    family = "summon",
    class = "mega",
    rarity = 3,
    mb = 80,
    damage = 100,
    hit_param = 148,
    lockout = 0,
    flags = { "dimming", "has_damage", "navi", "library" },
    dimming = navi.controller { id = "junkman/controller", palette = 0 }.hook,
    megaman = "light",
    auto_battle = { class = "when_any_obstacle" },
}

local junkmn_sp: Chip = {
    real_op_direct = true,
    codes = { "A" },
    element = "null",
    family = "summon",
    class = "mega",
    rarity = 4,
    mb = 80,
    sp = ROW,
    damage = sp_chips.damage,
    hit_param = 148,
    lockout = 0,
    flags = { "dimming", "has_damage", "navi", "library" },
    dimming = navi.controller { id = "junkmn-sp/controller", palette = 4 }.hook,
    megaman = "light",
    auto_battle = { class = "when_any_obstacle" },
}

local junkmn_ds: Chip = {
    real_op_direct = true,
    codes = { "A" },
    element = "null",
    family = "summon",
    class = "mega",
    rarity = 4,
    mb = 80,
    damage = { formula = "count", of = { panels = "hole" }, by_count = navi_chips.by_holes(ROW) },
    hit_param = 148,
    lockout = 0,
    flags = { "dimming", "has_damage", "navi", "library", "variable_damage" },
    dimming = navi.controller { id = "junkmn-ds/controller", palette = 6 }.hook,
    megaman = "dark",
    auto_battle = { class = "when_any_obstacle" },
}

return { junkman = junkman, ["junkmn-sp"] = junkmn_sp, ["junkmn-ds"] = junkmn_ds }
