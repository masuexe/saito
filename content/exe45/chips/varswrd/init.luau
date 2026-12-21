--!strict
-- Real Operation selects the swing during positioning (sword_swing).

local action = require("@self/action")
local ftrsword = require("./ftrsword").ftrsword
local lifesrd = require("./lifesrd").lifesrd
local sonicbom = require("./sonicbom").sonicbom
local sword_family = require("./sword")

local varswrd: Chip = {
    action = action.action {
        id = "varswrd/action",
        -- The sequences (0x080ED6FC), as joypad words with A held: 0x81 A+down, 0x91 A+down+right, 0x11 A+right, 0xA1
        -- A+down+left, 0x21 A+left, 0x41 A+up, 0x03 A+B.
        sequences = {
            [0] = {
                { 0x81, 0x91, 0x11, 0 },
                { 0x21, 0xA1, 0x81, 0x91, 0x11, 0 },
                { 0x41, 0x11, 0x81, 0 },
                { 0x81, 0x21, 0x41, 0x11, 0x81, 0 },
                { 0x21, 0x03, 0x11, 0x03, 0 },
            },
        },
        -- LongSwrd, FtrSword, WideSwrd, LifeSrd, SonicBom (0x080ED7DC: chips 0x32, 0x172, 0x31, 0x158, 0x173); a
        -- Sword (chip 0x30).
        picks = { sword_family.longswrd, ftrsword, sword_family.wideswrd, lifesrd, sonicbom },
        sword = sword_family.sword,
    },
    codes = { "A" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 3,
    mb = 60,
    damage = 150,
    hit_param = 40,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
    auto_battle = { class = "sword_swing", swings = { "two_in_row", "three_in_row", "column_ahead", "two_columns_ahead", "ahead_within_a_row", "one_ahead" } },
}

return { varswrd = varswrd }
