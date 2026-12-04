--!strict
-- EXE3 rolling stage gear (AtkObj 0x38, A6BE 0x080DCB88, stage actor type 0x0B at 0x08005C10):
--   - Sprite `10-26` (`gear`, `shadow = "with_sprite"`), 80 HP (`b0 * 2`), 20 contact damage.
--   - Rolls horizontally at `±0x8000` (0.5 px/tick) across its starting panel's side, reversing at field edge,
--     holes, neutral obstacles (`0x0080_0000`, GBA `0x0800_0000`), or enemy-owned panels; faces its travel direction (`vel.x > 0 -> flip 1`).
--   - Guarded (`0x080DCC4C`: `StatusFlag::Guard`), blocking non-breaking hits with clang FX + SFX `0x112`;
--     takes breaking damage (`0x080ADC0C`), flashes white + plays `hit` (`0x6F`); on 0 HP plays `deleted` (`0x70`) and goes (no explosion).

local collision = require("../rules/collision")
local regions = require("@exelib/regions")

local SPRITE = asset.sprite("gear") -- A6BE 10-26
local DAMAGE_SFX = asset.sound("hit") -- A6BE 0x6F
local BROKEN_SFX = asset.sound("deleted") -- A6BE 0x70
local GUARD_SFX = asset.sound("guard") -- A6BE 0x112
local GUARD_FX = new.effect { sprite = asset.sprite("hit"), anim = 0, palette = 0, steps = 10 }
local DEFAULT_HP = 80
local DAMAGE = 20
local SPEED = 0x8000 -- 0.5 px/tick (16.16 fixed point)
local HIT_MOD = 3
local SIDE_1 = 0x20
-- GBA neutral obstacle bit `0x0800_0000` maps to Saito `0x0080_0000` (`0x0800_0000` in Saito is `BODY_SIDE0`).
local SOLID, OBSTACLE_BIT = 0x10, 0x00800000

type GearState = {
    travel: number,
}

local function state(me: Object): GearState
    return me.state :: GearState
end

local function take_damage(me: Object): number
    local c = me.collision
    local total = 0
    for e = 0, 4 do
        total += c:element_damage(e)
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

local function leave(me: Object)
    me.visible = false
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:set_lifecycle("destroy")
end

local function step_roll(me: Object)
    local cx = field.center(me.panel_x, me.panel_y)
    local p, v = me.pos, me.vel
    local nx, ny
    if field.passed(p.x + v.x, p.x, cx, me.alliance) then
        nx, ny = me.panel_x + (if v.x >= 0 then 1 else -1), me.panel_y
    else
        nx, ny = field.panel_at(p.x + v.x, p.y, me.alliance)
    end
    local side = if bit32.btest(field.flags(nx, ny), SIDE_1) then 1 else 0
    if field.valid(nx, ny) and field.check(nx, ny, SOLID, OBSTACLE_BIT) and side == state(me).travel then
        me.pos = Vec3.new(int.i32(p.x + v.x), p.y, p.z)
        me:set_panel_from_coordinates()
        me:set_collision_panel()
    else
        me.vel = Vec3.new(-v.x, v.y, v.z)
    end
end

local function tick(me: Object)
    me.collision:remove()
    if battle.over() then
        return leave(me)
    end
    if battle.fighting() then
        me.run_while_paused = false
        if me.collision.guard_dirs ~= 0 then
            battle.play_sound(GUARD_SFX)
            battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x18_0000), GUARD_FX)
        end
        me:hit_spark()
        if take_damage(me) < 0 then
            battle.play_sound(BROKEN_SFX)
            return leave(me)
        end
        if not battle.dimmed() and not battle.paused() then
            step_roll(me)
            me:update_sprite()
            field.highlight(me.panel_x, me.panel_y)
        end
    end
    me.sprite:set_flip(if me.vel.x > 0 then 1 else 0)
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
    local panel_side = if bit32.btest(field.flags(me.panel_x, me.panel_y), SIDE_1) then 1 else 0
    state(me).travel = panel_side
    -- ROM 0x080DCBF4 (NetBattle mode == 2): alliance = travel ^ 1.
    me.alliance = bit32.bxor(panel_side, 1)
    me.vel = Vec3.new(if panel_side ~= 0 then SPEED else -SPEED, 0, 0)
    me.element = 0
    me:set_damage_word(DAMAGE)
    if not me:create_collision() then
        me:free()
        return
    end
    me:setup_collision(collision.neutral_object, collision.everything, HIT_MOD)
    -- ROM 0x080DCC4C: Gear sets Guard status bit (`0x04`), clanging off non-breaking attacks.
    me:set_status("guard", true)
    me.collision:set_region(regions.single)
    me.collision:present()
    me.lifecycle = "update"
    tick(me)
end

local gear = {}

gear.kind = new.kind {
    id = "gear",
    pool = "attack",
    state = { travel = "u8" },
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
        local x, y = spec.panel_x, spec.panel_y
        if not field.valid(x, y) then
            return nil
        end
        local hp = spec.hp or DEFAULT_HP
        local o = battle.spawn(gear.kind)
        if not o then
            return nil
        end
        o.panel_x, o.panel_y = x, y
        o.hp, o.max_hp = hp, hp
        o:set_damage_word(DAMAGE)
        o.run_while_paused = true
        return o
    end,
}

return gear
