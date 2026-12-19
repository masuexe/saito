--!strict
-- BR4J action 09 (080B4AE2). Release on tick nine using the side sign
-- returned by 0800B3E4. The native branch at 080B4B70 keeps the sign
-- when it computes the four-pixel offset. 080B4BB8 dispatches the
-- thrower and 080B4BE0 supplies the held attachment and animation.

local attachment = require("../objects/attachment")
local bomb = require("@exelib/bombs/bomb")
local throw = require("@exelib/bombs/throw")

local bombs = {}

local SPRITE = asset.sprite("bomb")
local explosion_sprite = asset.sprite("explosion")
local puff_sprite = asset.sprite("puff")
local small_puff_sprite = asset.sprite("small-puff")

-- What a navi holds while throwing a bomb (attachment row 4, 0x080CD524: 0c-02 in palette 0).
bombs.held = attachment.look { sprite = SPRITE, palette = 0 }

-- A bomb variant (a row of 0x080CE088).
bombs.variant = bomb.variant

-- The bomb's look: the effect rows it shows (0x080E1698): a blast's explosion (row 0, unless its variant has its own:
-- 0x080CE277), the splash in a hole (row 1), the puff when the battle ends (row 0x15).
local made = bomb.make {
    id = "bomb",
    sprite = SPRITE,
    -- 0x080CE216.
    hit_sound = asset.sound("hit-bomb-1"),
    splash = new.effect { sprite = small_puff_sprite, anim = 0, palette = 0, steps = 16 },
    explosion = new.effect { sprite = explosion_sprite, anim = 0, palette = 0, steps = 27 },
    puff = new.effect { sprite = puff_sprite, anim = 2, palette = 0, steps = 4 },
}

bombs.thrower = made.thrower

-- The navis that throw with nothing in hand (NaviStats +0x23: 5 and 10).
local EMPTY_HANDED: { number } = { 5, 10 }

local LOOK: ThrowLook = {
    sound = asset.sound("minibomb-throw"),
    alliance_direction = true,
    attachment = attachment.kind,
    -- 080B4B1A skips the attachment for FireMan and JunkMan.
    hold = function(me: Object, held: AttachmentLook, anim: number)
        local index: number = attachment.navi_index(me)
        if not table.find(EMPTY_HANDED, index) then
            attachment.attach(me, held, "related", anim)
        end
    end,
}

-- A chip's throw.
function bombs.throw(spec: ThrowSpec): Action
    return throw.action(spec, LOOK)
end

return bombs
