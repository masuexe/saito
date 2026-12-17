--!strict
-- EXE4.5 Program Advance recipes from BR4J list 2 (0x08021DB0).
-- AirHoc's flick (@exelib/airhocky/flick: EXE4's action 0x27) of EXE4's puck (./airhoc/puck) in its row 9
-- (0x080D2768: its Param1; its Param2 1, down): 18 steps, leaving a trail (0x080D2ACC).

local airhocs = require("./airhoc")
local ball = require("./ball")
local flick = require("@exelib/airhocky/flick")
local puck = require("./airhoc/puck")

-- The navi's animation as it flicks (0x080ECED4).
local ANIM = 0x10

-- Row 9: 18 steps, 6 ticks each, a trail every fourth tick (an afterimage of the puck for 8 ticks, tinted 0x8318).
local PUCK = puck.variant { steps = 0x12, own_side = 1, ticks = 6, trail = 0x8318 }

local function action(id: string): Action
    return flick.action { id = id, kind = puck.kind, puck = PUCK, down = true, anim = ANIM }
end

local pithoky1: Chip = {
    action = action("pithoky1/action"),
    codes = { "A" },
    element = "null",
    family = "program_advance",
    class = "program_advance",
    rarity = 0,
    mb = 5,
    damage = 100,
    hit_param = 50,
    lockout = 0,
    flags = { "has_damage" },
    program_advances = { { order = 24, sequence = { airhocs.airhoc1, airhocs.airhoc1, ball.ball } } },
    auto_battle = { class = "to_front" },
}

local pithoky2: Chip = {
    action = action("pithoky2/action"),
    codes = { "A" },
    element = "null",
    family = "program_advance",
    class = "program_advance",
    rarity = 0,
    mb = 5,
    damage = 150,
    hit_param = 50,
    lockout = 0,
    flags = { "has_damage" },
    program_advances = { { order = 25, sequence = { airhocs.airhoc2, airhocs.airhoc2, ball.ball } } },
    auto_battle = { class = "to_front" },
}

local pithoky3: Chip = {
    action = action("pithoky3/action"),
    codes = { "A" },
    element = "null",
    family = "program_advance",
    class = "program_advance",
    rarity = 0,
    mb = 5,
    damage = 200,
    hit_param = 50,
    lockout = 0,
    flags = { "has_damage" },
    program_advances = { { order = 26, sequence = { airhocs.airhoc3, airhocs.airhoc3, ball.ball } } },
    auto_battle = { class = "to_front" },
}

return { pithoky1 = pithoky1, pithoky2 = pithoky2, pithoky3 = pithoky3 }
