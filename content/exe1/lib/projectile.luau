--!strict
-- EXE1 shared linear projectile helper (`@exelib/projectile/linear`).

local projectile_obj = require("../objects/projectile")
local common = require("@exelib/projectile/projectile")
local linear = require("@exelib/projectile/linear")
local collision = require("../rules/collision")
local buster_rules = require("../rules/buster")
local sparks = require("./sparks")

local mod = linear.make(projectile_obj.kind, buster_rules.recovery)

mod.variant = common.variant

mod.variants = {
    -- AREE `Atk12_BusterCannonShot` (`0x080711DC`): Buster, 8x half-charge, 16x full-charge, and Cannon are all Null (`elem = 0`)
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
