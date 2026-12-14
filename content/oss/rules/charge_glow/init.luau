--!strict
-- OSS charge glow effect (`00-7f`, anims 0..5) over a charging navi.

local visibility = require("@exelib/visibility")

local glow = {}

local B_GLOW = asset.sprite("charge-glow")
local CHARGING = asset.sound("buster-charge")

export type State = {
    source: number,
    shown: boolean,
}

local function finish(me: Object, navi: Object)
    navi.charge_glow = nil
    me:free()
end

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
    me.anim = math.clamp(navi.charge_level - 1, 0, 2)
    me.pos = navi.pos
    me.sprite:set_flip(bit32.bxor(navi.alliance, navi.flip))
    me:update_sprite()
end

local function init(me: Object)
    local navi = me.related1 :: Object
    local state = me.state :: State
    local source = navi.charge_source
    state.source = source
    if source == 0 then
        return finish(me, navi)
    end
    local sprite = me.sprite
    sprite:load(B_GLOW)
    sprite.shadow = "with_sprite"
    sprite:set_flip(bit32.bxor(navi.alliance, navi.flip))
    me.anim, me.anim_loaded = 0, 0
    sprite:set_animation(0)
    me.visible = true
    -- Only MegaMan.EXE plays the cue at the start of a charge.
    if battle.navi(navi.alliance).form.base then
        battle.play_sound(CHARGING)
    end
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
