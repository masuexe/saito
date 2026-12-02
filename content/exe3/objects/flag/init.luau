--!strict
-- EXE3 stage flag / target (AtkObj 0x2B, A6BE 0x080DB2F4, stage actor type 0x09 at 0x08005BF4):
--   - Sprite `10-33` (`flag`, `shadow = "with_sprite"`), flipped for side 0 (`side ^ 1` at `0x080DB34A`).
--   - HP = `(b0 & 0x7F) << 3` (1000 HP in NetBattle Heavy stages), displayed under it (`0x080103C4`).
--   - Damage halved rounding up on a Holy panel (`0x080ADC90`), plays `hit` (`0x6F`) on hit; on 0 HP plays
--     `deleted` (`0x70`) and ends the round as a loss for its owner (`0x080148E2` -> `battle.lose_round`).

local collision = require("../rules/collision")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")

local SPRITE = asset.sprite("flag") -- A6BE 10-33
local DAMAGE_SFX = asset.sound("hit") -- A6BE 0x6F
local BROKEN_SFX = asset.sound("deleted") -- A6BE 0x70
local HIT_MOD = 3

local function take_damage(me: Object): number
    local c = me.collision
    local total = 0
    for e = 0, 4 do
        total += c:element_damage(e)
    end
    local p = field.panel(me.panel_x, me.panel_y)
    if not battle.dimmed() and p and p.kind == "lava" then
        battle.spark(me, Vec3.new(me.pos.x, me.pos.y, 0), sparks.fire)
        total += 1
        field.set_type(me.panel_x, me.panel_y, "normal")
    end
    if p and p.kind == "holy" then
        total = (total + 1) // 2
    end
    local hp = me.hp - total
    if hp <= 0 then
        me.hp = 0
        return -1
    end
    me.hp = hp
    me.sprite.white = total ~= 0
    if total ~= 0 then
        battle.play_sound(DAMAGE_SFX)
    end
    return 0
end

local function tick(me: Object)
    if not battle.fighting() then
        return
    end
    me.run_while_paused = false
    me.visible = true
    me.collision:remove()
    me:hit_spark()
    if not battle.over() and not battle.time_up() and take_damage(me) < 0 then
        battle.play_sound(BROKEN_SFX)
        battle.lose_round(me.alliance)
        me.collision:set_region(nil)
        me:set_lifecycle("destroy")
        return
    end
    me:update_sprite()
    me.collision:present()
end

local function init(me: Object)
    local sprite = me.sprite
    sprite:load(SPRITE)
    sprite.shadow = "with_sprite"
    me.anim, me.anim_loaded = 0, 0
    sprite:set_animation(0)
    sprite:step()
    me:set_coordinates_from_panel()
    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
    me.visible = true
    me.element = 0
    -- ROM 0x080DB34A: `eor r0, #1` -> `sprite_setFlip(side ^ 1)`.
    sprite:set_flip(bit32.bxor(me.alliance, 1))
    battle.show_hp(me, {})
    if not me:create_collision() then
        me:free()
        return
    end
    me:setup_collision(collision.own_body, collision.hit_by_other_side, HIT_MOD)
    me.collision:set_region(regions.single)
    me.collision:present()
    me.lifecycle = "update"
    tick(me)
end

local flag = {}

flag.kind = new.kind {
    id = "flag",
    pool = "attack",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            init(me)
        elseif l == "update" then
            tick(me)
        else
            me:destroy()
        end
    end,
    place = function(spec: PlaceSpec): Object?
        local hp = spec.hp
        if hp == nil then
            error("a stage's flag needs its `hp`")
        end
        local o = battle.spawn(flag.kind, Vec3.new(spec.panel_x, spec.panel_y, hp))
        if not o then
            return nil
        end
        o.panel_x, o.panel_y = spec.panel_x, spec.panel_y
        o.hp, o.max_hp = hp, hp
        o.alliance = spec.side
        o.run_while_paused = true
        o.run_while_dimmed = true
        return o
    end,
}

return flag
