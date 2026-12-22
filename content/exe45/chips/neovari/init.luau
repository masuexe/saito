--!strict
-- Real Operation selects the swing during positioning (sword_swing).

local action = require("./varswrd/action")
local crosswrd = require("./crosswrd").crosswrd
local dbldream = require("./dbldream").dbldream
local sprsonic = require("./sprsonic").sprsonic
local sword = require("./sword").sword

local neovari: Chip = {
    action = action.action {
        id = "neovari/action",
        -- The sequences (0x080EE1E0), as joypad words with A held: 0x81 A+down, 0x11 A+right, 0x21 A+left, 0x41 A+up,
        -- 0x03 A+B.
        sequences = {
            [0] = {
                { 0x81, 0x11, 0x41, 0 },
                { 0x21, 0x11, 0x21, 0x03, 0 },
                { 0x41, 0x03, 0x81, 0x03, 0x41, 0x03, 0 },
            },
        },
        -- CrosSwrd, SprSonic, DblDream (0x080EE2A8: chips 0x176 to 0x178); a Sword (chip 0x30).
        picks = { crosswrd, sprsonic, dbldream },
        sword = sword,
    },
    codes = { "A" },
    element = "null",
    family = "sword",
    class = "mega",
    rarity = 4,
    mb = 74,
    damage = 240,
    hit_param = 30,
    lockout = 0,
    flags = { "has_damage", "library" },
    auto_battle = { class = "sword_swing", swings = { "x_one_ahead", "ahead_within_a_row", "two_columns_ahead", "one_ahead" } },
}

return { neovari = neovari }
