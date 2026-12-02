--!strict
-- EXE3's thrown bombs (MiniBomb, SnglBomb, DublBomb, TrplBomb, CannBall).

local anims = require("../lib/anims")
local attachment = require("../objects/attachment")
local bomb = require("@exelib/bombs/bomb")
local rising_bubble = require("../objects/rising_bubble")
local throw = require("@exelib/bombs/throw")

local bombs = {}

local SPRITE = asset.sprite("bomb")
local explosion_sprite = asset.sprite("explosion")
local puff_sprite = asset.sprite("puff")
local small_puff_sprite = asset.sprite("small-puff")

bombs.held = attachment.look { sprite = SPRITE, palette = 0 }
bombs.variant = bomb.variant

local made = bomb.make {
    id = "bomb",
    sprite = SPRITE,
    hit_sound = asset.sound("hit-bomb"),
    splash = new.effect { sprite = small_puff_sprite, anim = 1, palette = 0, steps = 16 },
    splash_kind = rising_bubble.kind,
    explosion = new.effect { sprite = explosion_sprite, anim = 0, palette = 0, steps = 27 },
    puff = new.effect { sprite = puff_sprite, anim = 1, palette = 0, steps = 4 },
    -- EXE3 `0c-02` anim 1 has only 1 part (no ground-shadow part 0) and calls `sprite_noShadow` (`0x080D66B4`).
    no_shadow = true,
    steps_on_init = false,
    flight_delay = 2,
}

bombs.thrower = made.thrower

local LOOK: ThrowLook = {
    sound = asset.sound("minibomb-throw"),
    attachment = attachment.kind,
    hold = function(me: Object, held: AttachmentLook, anim: number)
        attachment.attach(me, held, "related", anim)
    end,
    -- A6BE `0x080D6100`: BN3 releases at `pos.x + me.facing * 4px` on both sides (`+4px` on Side 0, `-4px` on Side 1).
    releases_by_side = false,
    anim = anims.BOMB_THROW,
}

function bombs.throw(spec: ThrowSpec): Action
    return throw.action(spec, LOOK)
end

return bombs
