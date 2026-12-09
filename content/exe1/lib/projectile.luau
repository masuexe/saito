--!strict
-- EXE1 shared linear projectile helper (`@exelib/projectile/linear`).

local projectile_obj = require("../objects/projectile")
local common = require("@exelib/projectile/projectile")
local linear = require("@exelib/projectile/linear")
local collision = require("../rules/collision")
local buster_rules = require("../rules/buster")
local sparks = require("./sparks")

local mod = linear.make(projectile_obj.kind, buster_rules.recovery)

local CANNON_SPRITE = asset.sprite("cannon")
local PUFF_SPRITE = asset.sprite("small-puff")

mod.variant = common.variant

mod.variants = {
    buster = common.variant {
        id = "buster",
        collision = { is = collision.attack, hits = collision.ally_and_obstacle },
        hit_mod = 0,
        element = "null",
        spark = sparks.plain,
    },
    charged_null = common.variant {
        id = "charged-null",
        collision = { is = collision.attack, hits = collision.ally_and_obstacle },
        hit_mod = 2,
        element = "null",
        spark = sparks.plain,
        sprite = PUFF_SPRITE,
        anim = 0,
    },
    charged_fire = common.variant {
        id = "charged-fire",
        collision = { is = collision.attack, hits = collision.ally_and_obstacle },
        hit_mod = 2,
        element = "fire",
        spark = sparks.fire,
        sprite = PUFF_SPRITE,
        anim = 1,
    },
    charged_aqua = common.variant {
        id = "charged-aqua",
        collision = { is = collision.attack, hits = collision.ally_and_obstacle },
        hit_mod = 2,
        element = "aqua",
        spark = sparks.aqua,
        sprite = PUFF_SPRITE,
        anim = 2,
    },
    charged_wood = common.variant {
        id = "charged-wood",
        collision = { is = collision.attack, hits = collision.ally_and_obstacle },
        hit_mod = 2,
        element = "wood",
        spark = sparks.wood,
        sprite = PUFF_SPRITE,
        anim = 3,
    },
    cannon = common.variant {
        id = "cannon-shot",
        collision = { is = collision.attack, hits = collision.ally_and_obstacle },
        hit_mod = 2,
        element = "null",
        spark = sparks.plain,
        sprite = CANNON_SPRITE,
        anim = 1,
    },
}

return mod
