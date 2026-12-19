--!strict
-- BR4J 08094E14 / 08094F46. Native battles keep the die off the
-- collision map even when it descends below 25 pixels. Only the final
-- burst can hit. Its warning still follows the flight and bounce.

local collision = require("../rules/collision")
local dice_sprite = asset.sprite("dice")
local explosion_sprite = asset.sprite("explosion")
local puff_sprite = asset.sprite("puff")
local small_puff_sprite = asset.sprite("small-puff")

local warning = require("../navis/warning")
local dice = {}

dice.made = require("@exelib/numbrman/dice").make {
    id = "dice",
    sprite = dice_sprite,
    explosion = new.effect { sprite = explosion_sprite, anim = 0, palette = 0, steps = 27 },
    puff = new.effect { sprite = small_puff_sprite, anim = 1, palette = 0, steps = 16 },
    gone = new.effect { sprite = puff_sprite, anim = 2, palette = 0, steps = 4 },
    blow_up = asset.sound("damage"),
    bounce = asset.sound("top-spin"),
    burst = asset.sound("heat-burst"),
    -- NumberMan's: an attack at navis (rows 4 and 5); the others': their own body, which the other side or a blocker
    -- hits (rows 12 and 13).
    attack = collision.attack,
    hits_navis = collision.hits_navis,
    body = collision.own_object,
    hit_by = collision.hit_by_other_side_or_blockers,
    places_itself = true,
    burst_only = true,
    -- BR4J 08094F1A, 08094FD8 and 08095024. The opponent can dodge
    -- the die in flight, on the bounce, and during its final count.
    marker = function(me: Object, x: number, y: number, ticks: number, region: number, _flip: boolean): Object?
        warning.panel(me, x, y, ticks, region)
        return nil
    end,
}

-- What the die states of itself, whoever throws it.
dice.own = { hp = 40, status = nil :: Status?, hit_mod = 3 }

return dice
