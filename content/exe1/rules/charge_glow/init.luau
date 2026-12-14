--!strict
-- EXE1 charge glow effect (`00-72`, anims 0..5) over a charging navi.
-- AREE `Act00_ChargeTick` (`0x08056CA0`): plays SFX 0xB5 once on charge start; reaching full charge plays no sound.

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
    -- AREE `Act00_ChargeTick` (`0x08056CEE`): `Atk0B->anim` = tier (`0` charging `<0x8000`, `1` half `8x`, `2` full `16x`).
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
