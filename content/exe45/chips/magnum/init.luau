--!strict
-- BR4J 0809F010 copies the gunner's body alone. Keep the matching
-- layer visible here too, including Forte's cape while the sight moves.
local layers = require("../objects/idle_layers")
local collision = require("../rules/collision")
local common_controller = require("@exelib/magnum/controller")
local common_gunner = require("@exelib/magnum/gunner")
local sparks = require("../lib/sparks")
local explosion_sprite = asset.sprite("explosion")
local search_scope_sprite = asset.sprite("search-scope")

local GUNNER = common_gunner.make {
    id = "magnum/gunner",
    pool = "attack",
    wear = function(me: Object, _user: Object)
        -- The gunner switches from aiming to firing during the freeze.
        layers.equip_copy(me, "while_dimmed")
    end,
    unwear = layers.remove_copy_layer,
    step_sound = asset.sound("scope-move"),
    shot = asset.sound("hockey-puck"),
    blast = asset.sound("heat-burst"),
    crack = asset.sound("panel-crack"),
    fire_anim = 0x10,
    sight = new.effect { sprite = search_scope_sprite, anim = 0, palette = 0, steps = 21 },
    explosion = new.effect { sprite = explosion_sprite, anim = 0, palette = 0, steps = 27 },
    spark = sparks.heavy,
    is = collision.thrown,
    hits = collision.hits_navis,
    step = common_gunner.next_or_wrap,
}

local CONTROLLER = common_controller.make { id = "magnum/controller", gunner = GUNNER.spawn }

local chip: Chip = {
    real_op_direct = true,
    codes = { "A" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 2,
    mb = 52,
    damage = 130,
    hit_param = 178,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = CONTROLLER.hook,
    auto_battle = { class = "into_reach", range = "ahead_then_column" },
}

return { magnum = chip }
