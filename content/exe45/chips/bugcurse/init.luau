--!strict
-- BugCurse (EXE4 chip 0x12F, Blue Moon's): the dimming chips' variant 0x2A, a curse on the enemy navi's panel that
-- infects it with bugs: @exelib/bugcurse (its controller, effect object #0x56, 0x080E81C4; its curse, attack object
-- #0x80, 0x080DD39C) in EXE4's look: the curse's sheet and VDoll's curse's sound (0x141); what keeps it off the enemy
-- navi (0x080E8208: 0x206, invisible, submerged or flashing); its four bugs (0x080DD494: kinds 2, 3, 4 and 6, each as
-- the hit's byte 3 with 0xFF before it, 0x080DD516).
-- Its record is written by tools/exe4/gen_content.py (bn6battle-verify) from the EXE4 ROMs.

local collision = require("../rules/collision")
local common = require("@exelib/bugcurse")
local roster = require("../navis/roster")
local bug_curse_sprite = asset.sprite("bug-curse")

-- BR4J 0x080A427C: signed (forward, height) pixel offsets by the opposing navi's NaviStats +0x23.
local OFFSETS = {
    [0] = { 0, 0 }, { 0, 10 }, { 0, 0 }, { -4, 24 }, { 0, 8 }, { 0, 16 },
    { 0, 10 }, { 0, 4 }, { 0, 4 }, { 0, 18 }, { 0, 0 }, { 0, -8 },
    { -2, 13 }, { 0, 0 }, { 0, 0 }, { 0, 10 }, { 0, 18 }, { 0, 10 },
    { 0, 10 }, { 0, -5 }, { 0, 10 }, { 0, 13 }, { 0, 10 },
}

local chip: Chip = {
    -- The version whose saves hold it (rules/folder; rules/builds' groups).
    real_op_direct = true,
    codes = { "A" },
    element = "null",
    family = "null",
    class = "giga",
    rarity = 4,
    mb = 73,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "library" },
    dimming = common.make {
        controller_id = "bugcurse/controller",
        curse_id = "bugcurse/curse",
        sprite = bug_curse_sprite,
        sound = asset.sound("curse"),
        untouched = { "invisible", "submerged", "flashing" },
        bugs = { 0x02FF, 0x03FF, 0x04FF, 0x06FF },
        offset = function(me: Object): (number, number)
            local enemy_side = bit32.bxor(me.alliance, 1)
            local o = OFFSETS[roster[battle.navi(enemy_side).navi.id].index]
            return (1 - 2 * me.alliance) * o[1], o[2]
        end,
        is = collision.breaking,
        hits = collision.hits_navis,
    },
    damage = 0,
    megaman = "dark",
    auto_battle = { class = "at_once" },
}

return { bugcurse = chip }
