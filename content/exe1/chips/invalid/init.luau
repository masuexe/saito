--!strict
-- EXE1 invalid selection fallback chip.

local lib = require("../lib/spawners")

local act = lib.spawners.action {
    id = "invalid",
    hold = 8,
    lockout = 16,
    spawn = function(_user: Object, _element: number, _damage: number) end,
}

return {
    invalid = {
        codes = {},
        element = "null",
        family = "null",
        class = "standard",
        rarity = 0,
        mb = 0,
        damage = 0,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        action = act,
    } :: ChipSpec,
}
