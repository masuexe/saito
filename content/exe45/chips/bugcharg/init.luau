--!strict
-- BR4J 08090D0C: BugCharg's stand-in raises the charger and fires down its row.

local attachment = require("../objects/attachment")
local common_actor = require("@exelib/bugcharg/actor")
local common_controller = require("@exelib/bugcharg/controller")
local flying_shot = require("../objects/flying_shot")
local layers = require("../objects/idle_layers")
local sparks = require("../lib/sparks")

local CHARGER_SPRITE = asset.sprite("bug-charger")
-- Attachment row 0x2E (0x080CD524): 0c-43 in palette 0, no lift.
local CHARGER = attachment.look { sprite = CHARGER_SPRITE, palette = 0 }
-- The charger's animation as it is raised (0x080CC80C: 1 and twice its navi's number, MegaMan's 0).
local CHARGER_ANIM = 1
-- The flying shot's row 14 (0x080CE690): an attack at navis, hit modifier 3, the heavy spark, the charger's sprite
-- (animation 0, drawn with its sprite), eight panel centers at 10 pixels a tick.
local SHOT = flying_shot.variant {
    hit_mod = 3,
    element = 0,
    spark = sparks.heavy,
    sprite = CHARGER_SPRITE,
    range = 8,
    speed = 0xA_0000,
}

local ACTOR = common_actor.make {
    id = "bugcharg/actor",
    -- (0x080CC90C gives it its user's side alone.)
    adopt = function(_me: Object, _user: Object) end,
    wear = function(me: Object, _user: Object)
        layers.equip_copy(me)
    end,
    unwear = function(me: Object, _user: Object)
        layers.remove_copy_layer(me)
    end,
    hides_from_blind = false,
    stand_anim = 10,
    raise_anim = 13,
    raise = function(me: Object)
        attachment.attach(me, CHARGER, "held", 2 * attachment.navi_index(me) + CHARGER_ANIM, true)
    end,
    raise_sound = asset.sound("tops"),
    shot_sound = asset.sound("wood-strike"),
    -- 08090E06: Real Operation always selects five shots.
    shots = function(_me: Object): number
        return 5
    end,
    launch = function(me: Object, pos: Vec3, damage: number): Object?
        return flying_shot.launch(me, pos, SHOT, damage)
    end,
}

local CONTROLLER = common_controller.make { id = "bugcharg/controller", actor = ACTOR.spawn }

local chip: Chip = {
    -- The version whose saves hold it (rules/folder; rules/builds' groups).
    real_op_direct = true,
    codes = { "A" },
    element = "null",
    family = "null",
    class = "giga",
    rarity = 4,
    mb = 77,
    damage = 80,
    hit_param = 138,
    lockout = 0,
    flags = { "dimming", "has_damage", "library" },
    dimming = CONTROLLER.hook,
    megaman = "dark",
    auto_battle = { class = "cannon_aim" },
}

return { bugcharg = chip }
