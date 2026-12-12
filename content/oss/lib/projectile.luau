--!strict
-- OSS shared linear projectile helper (`@exelib/projectile/linear`).

local projectile_obj = require("../objects/projectile")
local common = require("@exelib/projectile/projectile")
local linear = require("@exelib/projectile/linear")
local collision = require("../rules/collision")
local buster_rules = require("../rules/buster")
local sparks = require("./sparks")

local mod = linear.make(projectile_obj.kind, buster_rules.recovery)

-- OV0 0x02085946. Both busters share Atk12 and the same hit effects.
mod.star = linear.make(projectile_obj.kind, {
    { 11, 16, 22, 22, 22, 22 },
    { 9, 14, 18, 18, 18, 18 },
    { 7, 12, 16, 16, 16, 16 },
    { 6, 10, 14, 14, 14, 14 },
    { 5, 6, 10, 10, 10, 10 },
    { 5, 5, 5, 5, 5, 5 },
})

mod.variant = common.variant

mod.variants = {
    -- with identical `ColAttr[1]`; sparks come from `Atk12_Cfg[1..3]` -> `Fx00[25]` (`hit-spark`), `Fx00[7]` (`Spr 0xD9 a0`), `Fx00[8]` (`Spr 0xD9 a1`).
    buster = common.variant {
        id = "buster",
        collision = { is = collision.attack, hits = collision.ally_and_obstacle },
        hit_mod = 2,
        element = "null",
        spark = sparks.plain,
    },
    charged_half = common.variant {
        id = "charged-half",
        collision = { is = collision.attack, hits = collision.ally_and_obstacle },
        hit_mod = 2,
        element = "null",
        spark = sparks.charge,
    },
    charged_full = common.variant {
        id = "charged-full",
        collision = { is = collision.attack, hits = collision.ally_and_obstacle },
        hit_mod = 2,
        element = "null",
        spark = sparks.charge_full,
    },
    cannon = common.variant {
        id = "cannon-shot",
        collision = { is = collision.attack, hits = collision.ally_and_obstacle },
        hit_mod = 2,
        element = "null",
        spark = sparks.cannon,
    },
}

return mod
