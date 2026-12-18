--!strict
-- EXE4's attachments (the attack pool's kind 2, 0x08003C40's, which 0x080CD6E0 spawns after its owner in the update
-- order: init 0x080CD618, follow 0x080CD666): a sprite a navi holds during an attack, such as the buster's muzzle
-- flash. EXE4's own, not EXE5's and EXE6's
-- (@exelib/attachment): its row (0x080CD524, 4 bytes: the sprite's category and index, the palette, the lift) puts it
-- at its owner's position, raised by the lift, never at an attach point; it follows its owner's visibility, color
-- shader, white flash, blending and flip; it runs while dimmed (header flag 0x10) but not while paused. What it shows is a
-- look (`attachment.look { sprite, palette, lift }`, a row); `attachment.attach(owner, look, slot, anim)`.

local roster = require("../navis/roster")
local slot = require("@exelib/slot")
local muzzle_flash_sprite = asset.sprite("muzzle-flash")

local attachment = {}

-- BR4J uses the owner's NaviStats +0x23 to select the animation group
-- on each weapon sheet. Indices 13 and 14 are reserved in every group.
function attachment.navi_index(owner: Object): number
    return roster[battle.navi(owner.alliance).navi.id].index
end

type State = {
    slot: Slot,
    look: AttachmentLook,
    anim: number,
    -- Its param's third byte (+6): animates while dimmed too (Roll's ribbon, 0x080C17EA; the other callers pass 0).
    while_dimmed: boolean,
}

-- An attachment's look: a row of 0x080CD524.
function attachment.look(spec: AttachmentLook): AttachmentLook
    return new.record("attachment-look", spec)
end

-- 0x080CD666, each tick from its init's: at the owner's position less the lift (Y and Z, unsigned); its visibility,
-- color shader, white flash (the sprite's final palette, +0x15's high nibble: 0x08002E34, 0x08002E20), blending (+0x11's
-- bits 0x0C: 0x08002D4C, 0x08002CEA) and flip; gone once the slot is empty; animating unless dimmed (the engine's
-- follow: `Object:follow`).
local WORN = { "color_shader", "white", "alpha", "hflip", "vflip" }

-- 0x080CD618.
local function init(me: Object)
    local s = me.state :: State
    local k = s.look
    local sprite = me.sprite
    sprite:load(k.sprite)
    sprite.shadow = "with_sprite"
    me.anim = s.anim
    me.anim_loaded = s.anim
    me.visible = true
    sprite:set_animation(s.anim)
    sprite.palette = k.palette
    me:set_coordinates_from_panel()
    me:set_lifecycle("update")
    local lift = (k.lift or 0) * 0x10000
    slot.follow(me, me.related1 :: Object, s.slot, {
        offset = Vec3.new(0, -lift, -lift),
        looks = WORN,
        visibility = true,
        while_dimmed = s.while_dimmed,
    })
end

attachment.kind = new.kind {
    id = "attachment",
    pool = "attack",
    state = { slot = slot.TYPE, look = "record:attachment-look", anim = "u8", while_dimmed = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            init(me)
        else
            me:free()
        end
    end,
}

-- 0x080CD6E0: attach `look` to `owner` with animation `anim`, stored in `which` (nil if the actor pool is full),
-- animating while dimmed too with `while_dimmed`. It takes the owner's panel and side.
function attachment.attach(owner: Object, look: AttachmentLook, which: Slot, anim: number, while_dimmed: boolean?): Object?
    local o = battle.spawn(attachment.kind, Vec3.zero)
    if o then
        o.related1 = owner
        o.panel_x, o.panel_y = owner.panel_x, owner.panel_y
        o.alliance = owner.alliance
        o.run_while_dimmed = true
        local s = o.state :: State
        s.slot = which
        s.look = look
        s.anim = anim
        s.while_dimmed = while_dimmed == true
    end
    slot.fill(owner, which, o)
    return o
end

-- The buster's muzzle flash (row 0x10: 0c-06), which the buster and the charged shot show (0x080EB396, 0x080ECC96).
attachment.muzzle_flash = attachment.look { sprite = muzzle_flash_sprite, palette = 0 }

return attachment
