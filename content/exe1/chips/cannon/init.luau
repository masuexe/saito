--!strict
-- EXE1 Cannon chip (`0x001`: codes A/B/C/D/E, 40 Null damage).

local cannon = require("../lib/cannon")
local projectile = require("../lib/projectile")

local cannon_action = cannon.action {
    id = "cannon",
    arm = cannon.arm_look,
    shot = projectile.variants.cannon,
}

return {
    cannon = {
        codes = { "A", "B", "C", "D", "E" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 0,
        mb = 0,
        damage = 40,
        hit_param = 0,
        lockout = 30,
        slot_in_limit = 0,
        flags = { "has_damage" },
        action = cannon_action,
    } :: ChipSpec,
}
