--!strict
-- EXE3 Vine Bind overlay (`EffectObj 0x16` `0x080EF5BC`, table `0x080EF624` row 0):
--   - Sprite `14-17` (`wood-vines`), `anim = 1` (wrapped vines loop), `shadow = "with_sprite"`, `flip = 0`.
--   - Spawned immediately on Vine Bind intake (`0x080B4F18 -> 0x080ADAC2`), runs while dimmed
--     (pausing sprite animation during `IsTimeFreeze`, `0x080EF6B6`).
--   - Tracks `owner.pos` (`z_ofs = 0`), mirrors `owner.sprite.white` (`0x080EF654`), and on release
--     spawns `SimpleFx[0x36]` (`14-17` `anim = 2`, 19t snap burst, `0x080EF6EC`) unless replaced.

local vine_visual = {}

local WOOD_VINES_SPRITE = asset.sprite("wood-vines") -- A6BE 14-17
local VINE_BREAK_FX = new.effect { sprite = WOOD_VINES_SPRITE, anim = 2, palette = 0, steps = 19 }

local function is_bound(owner: Object?): boolean
    return owner ~= nil
        and owner.active
        and owner.has_collision
        and owner:status("vine_bound")
        and not owner:status("dead")
end

local function release(me: Object)
    -- `phase_init == 4` marks replacement by a fresh Vine Bind (`0x080ADAE2`), which skips the burst.
    if me.phase_init == 0 and not battle.over() then
        battle.effect(me.pos, VINE_BREAK_FX, 0)
    end
    me.visible = false
    me:free()
end

local function init(me: Object)
    local owner = me.related1
    if battle.over() or not is_bound(owner) then
        me:free()
        return
    end
    local target = owner :: Object
    local sp = me.sprite
    sp:load(WOOD_VINES_SPRITE)
    sp.shadow = "with_sprite"
    sp:set_flip(0)
    me.anim, me.anim_loaded = 1, 1
    sp:set_animation(1)
    sp:step()
    me.pos = target.pos
    sp.white = target.sprite.white
    me.visible = true
    me:set_lifecycle("update")
end

local function tick(me: Object)
    local owner = me.related1
    if battle.over() or not is_bound(owner) then
        release(me)
        return
    end
    local target = owner :: Object
    me.pos = target.pos
    me.sprite.white = target.sprite.white
    me.visible = true
    -- A6BE 0x080EF6B6: freeze vine animation while dimmed, advance normally when undimmed.
    if not battle.dimmed() then
        me:update_sprite()
    end
end

vine_visual.kind = new.kind {
    id = "vine-visual",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            init(me)
        elseif l == "update" then
            tick(me)
        else
            release(me)
        end
    end,
}

return vine_visual
