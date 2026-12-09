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
    -- AREE `Atk12_BusterCannonShot` (`0x080711E0`) uses identical `ColAttr[1]` for uncharged Buster, Charged Shot, and
    -- Cannon; `Act00_TickAndIntake` (`0x08056E3C`) / `Act00_Hurt` (`0x080566E6`) flinch + mercy-flash on any nonzero hit.
    buster = common.variant {
        id = "buster",
        collision = { is = collision.attack, hits = collision.ally_and_obstacle },
        hit_mod = 2,
        element = "null",
        spark = sparks.plain,
    },
    charged_null = common.variant {
        id = "charged-null",
        collision = { is = collision.attack, hits = collision.ally_and_obstacle },
        hit_mod = 2,
        element = "null",
        spark = sparks.charge,
    },
    charged_fire = common.variant {
        id = "charged-fire",
        collision = { is = collision.attack, hits = collision.ally_and_obstacle },
        hit_mod = 2,
        element = "fire",
        spark = sparks.fire,
    },
    charged_aqua = common.variant {
        id = "charged-aqua",
        collision = { is = collision.attack, hits = collision.ally_and_obstacle },
        hit_mod = 2,
        element = "aqua",
        spark = sparks.aqua,
    },
    charged_wood = common.variant {
        id = "charged-wood",
        collision = { is = collision.attack, hits = collision.ally_and_obstacle },
        hit_mod = 2,
        element = "wood",
        spark = sparks.wood,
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
