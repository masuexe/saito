--!strict
-- EXE3 Tango heal projectile (A6BE AttackObj[0x41] = 0x080DDE50, sprite 10-27).

local barriers = require("../barriers")
local trajectory = require("../trajectory")

local HEAL_PROJ_SPRITE = asset.sprite("tango-heal") -- 10-27
local RECOVER_SOUND = asset.sound("sfx-recover") -- 0x72
local SPARKLE = new.effect { sprite = asset.sprite("heal"), anim = 0, palette = 0, steps = 16 } -- SimpleFx[0x0D]

local FLIGHT_TICKS = 20
local GRAVITY = -0x8888
local HEAL_AMOUNT = 300
local THROWN_STEPS, SPIN_STEPS = 5, 18

export type State = { target_x: number, target_y: number }

local function init(me: Object)
    me.visible = true
    local sprite = me.sprite
    sprite:load(HEAL_PROJ_SPRITE)
    sprite.shadow = "with_sprite"
    me.anim, me.anim_loaded = 0, 0
    sprite:set_animation(0)
    sprite:step()
    sprite:set_flip(bit32.bxor(me.alliance, me.flip))
    local s = me.state :: State
    local x, y = field.center(s.target_x, s.target_y)
    me.vel = trajectory.in_ticks(me.pos, x, y, 0, FLIGHT_TICKS, GRAVITY, me.alliance)
    me.timer = FLIGHT_TICKS
    me.lifecycle = "update"
end

local function tick(me: Object)
    if me.sprite.steps >= (if me.sprite.animation == 0 then THROWN_STEPS else SPIN_STEPS) then
        me.anim, me.anim_loaded = 1, 0
    end
    local t = me.timer - 1
    me.timer = int.u16(t)
    if t >= 0 then
        local p, v = me.pos, me.vel
        me.pos = Vec3.new(int.i32(p.x + v.x), int.i32(p.y + v.y), int.i32(p.z + v.z))
        me.vel = Vec3.new(v.x, v.y, int.i32(v.z + GRAVITY))
        me:set_panel_from_coordinates()
        return
    end
    local tango = me.related1 :: Object
    local her = tango.state :: { healing: boolean }
    her.healing = false
    me:set_lifecycle("destroy")
    local fx = battle.effect(me.pos, SPARKLE)
    if fx then
        fx.run_while_dimmed = true
    end
    local navi = battle.player(me.alliance)
    if not navi then
        return
    end
    navi.hp = math.min(navi.hp + HEAL_AMOUNT, navi.max_hp)
    battle.play_sound(RECOVER_SOUND)
    -- A6BE 0x080DDF96: only raise Barrier 100 if the navi has no existing barrier/aura (`[ai+0x40] == 0`).
    if navi.has_collision and navi.collision.barrier == "none" then
        barriers.raise(navi, barriers.barrier_100)
    end
end

local kind = new.kind {
    id = "tango/heal",
    pool = "attack",
    state = { target_x = "u8", target_y = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            init(me)
        elseif l == "update" then
            tick(me)
        else
            me:destroy()
        end
        me:update_sprite()
    end,
}

local function spawn(tango: Object, pos: Vec3, x: number, y: number): Object?
    local o = battle.spawn(kind, pos)
    if not o then
        return nil
    end
    local s = o.state :: State
    s.target_x, s.target_y = x, y
    o.alliance = tango.alliance
    o.related1 = tango
    local her = tango.state :: { healing: boolean }
    her.healing = true
    o.run_while_dimmed = true
    return o
end

return { kind = kind, spawn = spawn } :: TangoHeal
