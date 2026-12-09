--!strict
-- EXE1 chip 0 (`zeroed`: empty selection slot / cleared attack chip).

local lib = require("../lib/spawners")

local act = lib.spawners.action {
    id = "zeroed",
    hold = 0,
    lockout = 0,
    spawn = function(_user: Object, _element: number, _damage: number) end,
}

return {
    zeroed = {
        codes = {},
        element = "null",
        family = "null",
        class = "standard",
        rarity = 0,
        mb = 0,
        damage = 0,
        hit_param = 0,
        lockout = 0,
        slot_in_limit = 0,
        action = act,
    } :: ChipSpec,
}
