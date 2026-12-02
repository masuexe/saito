--!strict
-- EXE3 Rush, Beat, and Tango telop chips (compat/chips.toml IDs 0x177..0x179, Special class, not in Library).

local supports = require("../lib/supports/controller")

local function make(name: "rush" | "beat" | "tango"): Chip
    return {
        codes = {},
        element = "null",
        family = "null",
        class = "special",
        rarity = 0,
        mb = 99,
        damage = 0,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming" },
        traits = { "no_cut_in" },
        dimming = supports.dimming(name),
    }
end

return {
    rush = make("rush"),
    beat = make("beat"),
    tango = make("tango"),
}
