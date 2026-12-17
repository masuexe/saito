--!strict
-- EXE4.5 Program Advance recipes from BR4J list 2 (0x08021DB0).
-- TimeBomb's controller (./timebomb/bomb, the dimming chips' variant 0x11) with the bomb of its first
-- parameter, 1: animations 2 and 3, 300 HP, its blast shaking the camera a second time, harder (0x080D6E42).

local bomb = require("./timebomb/bomb")
local boys = require("./boybomb")
local countdown = require("@exelib/timebom/countdown")
local mini = require("./minibomb")
local timebombs = require("./timebomb")

local BIG_BOMB = countdown.variant {
    appear_anim = 2,
    idle_anim = 3,
    hp = 300,
    class = 1,
    collision = bomb.body,
    strong_shake = true,
}

local timebom: Chip = {
    codes = { "A" },
    element = "null",
    family = "program_advance",
    class = "program_advance",
    rarity = 0,
    mb = 5,
    damage = 600,
    hit_param = 168,
    lockout = 0,
    flags = { "dimming", "has_damage" },
    program_advances = {
        { order = 30, sequence = { mini.minibomb, boys.boybomb1, timebombs.timebomb } },
        { order = 31, sequence = { mini.minibomb, boys.boybomb2, timebombs.timebomb } },
        { order = 32, sequence = { mini.minibomb, boys.boybomb3, timebombs.timebomb } },
    },
    dimming = bomb.controller.hook(BIG_BOMB),
    auto_battle = { class = "when_far_front_free" },
}

return { timebom = timebom }
