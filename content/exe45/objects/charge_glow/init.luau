--!strict
-- BR4J effect 5 (080AB100). The navi tail creates it at 0800C6FC
-- when a charge becomes visible. Its link is shared with dimming.
local roster = require("../navis/roster")
local visibility = require("@exelib/visibility")

local glow = {}

-- 080AB220, signed (forward, height) pixel offsets in ROM navi order.
-- Keep the two unused entries so late navis retain their native indices.
local OFFSETS = {
    { 0, 0 }, { 0, 8 }, { 0, 0 }, { -4, 20 }, { 0, 0 }, { 0, 8 },
    { 0, 8 }, { 0, 0 }, { 0, 0 }, { 0, 16 }, { 0, 0 }, { 0, -10 },
    { -3, 10 }, { 0, 0 }, { 0, 0 }, { 0, 10 }, { 3, 24 }, { 4, 16 },
    { 0, 10 }, { 0, -8 }, { 3, 16 }, { 0, 13 }, { 8, 16 },
}

local B_GLOW = asset.sprite("charge-glow")
local A_GLOW = asset.sprite("charge-glow-a")
local CHARGING = asset.sound("buster-charge")
local CHARGED = asset.sound("buster-charged")

export type State = {
    -- The charge source it glows for (its +6: 1 A, 2 B).
    source: number,
    -- Shown with its navi (its +0x0C): dimming hides it.
    shown: boolean,
}

-- 0x080AB210: the navi forgets it (the link slot it was given, AIData+0x58), and it goes.
local function finish(me: Object, navi: Object)
    navi.charge_glow = nil
    me:free()
end

-- 0x080AB176: seen by whoever sees its navi's side, while shown; gone once its source isn't the navi's or the charge
-- has no level; else the level's animation, on its navi.
local function tick(me: Object)
    local navi = me.related1 :: Object
    local state = me.state :: State
    me.visible = true
    visibility.hide_from_blind(me)
    if not state.shown then
        me.visible = false
    end
    if navi.charge_source ~= state.source or navi.charge_level == 0 then
        return finish(me, navi)
    end
    local before = me.anim
    local anim = if navi.charge_level == 2 then 2 else 0
    me.anim = anim
    if anim ~= before and anim == 2 then
        battle.play_sound(CHARGED)
    end
    local offset = OFFSETS[roster[battle.navi(navi.alliance).navi.id].index + 1]
    local p = navi.pos
    local direction = 1 - 2 * navi.alliance -- 0800B3E4 ignores sprite flips
    me.pos = Vec3.new(p.x + direction * offset[1] * 0x10000, p.y, p.z + offset[2] * 0x10000)
    me:update_sprite()
end

-- 0x080AB120: the source charging now (none: it goes at once); its sprite by it (14-08 for B's, 14-15 for A's), its
-- first part drawn with the rest (`sprite_noShadow`), animation 0 from its first frame (`sprite_loadAnimationData`,
-- which steps nothing); the charging sound; its first update at once, whose sprite update is the animation's first
-- step.
local function init(me: Object)
    local navi = me.related1 :: Object
    local state = me.state :: State
    local source = navi.charge_source
    state.source = source
    if source == 0 then
        return finish(me, navi)
    end
    local sprite = me.sprite
    sprite:load(if source == 2 then B_GLOW else A_GLOW)
    sprite.shadow = "with_sprite"
    me.anim, me.anim_loaded = 0, 0
    sprite:set_animation(0)
    me.visible = true
    battle.play_sound(CHARGING)
    me:set_lifecycle("update")
    tick(me)
end

glow.kind = new.kind {
    id = "charge-glow",
    pool = "effect",
    state = { source = "u8", shown = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            init(me)
        elseif l == "update" then
            tick(me)
        else
            me:free()
        end
    end,
}

return glow
