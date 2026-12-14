--!strict
-- OSS player navi deletion action (`roles.actions.deletion`, `B6XJ OV0 0x0206E120..0x0206E1BC`).

local math_tbl = require("./math")
local navi_status = require("@exelib/navi_status")

local deletion = {}

local SINE = math_tbl.sine
-- OV0 0x0206DF92 -> 0x0206E526: MegaMan deletion plays SFX 0x73 (115), not virus deletion 0x70 (112).
local DELETED_SOUND = asset.sound("navi-deleted")
local ORB_SPRITE = asset.sprite("deletion-orb")
-- OV0 0x0206E156..0x0206E160: Eff00[0x15] (`00-f3`) with r4 = 0x000F_0015 (15-tick duration).
local EXPLOSION = new.effect {
    id = "deletion-effect",
    sprite = asset.sprite("player-deletion"),
    anim = 0,
    palette = 0,
    steps = 15,
}

local CLASSIC_SIN8 = { 0, 181, 256, 181, 0, -181, -256, -181 }
local CLASSIC_NEG_COS8 = { -256, -181, 0, 181, 256, 181, 0, -181 }

-- Eff[0x0D] (`OV9 0x021A5018..0x021A50B0`):
-- 8 orbs spawned at angles 0x00, 0x20, ..., 0xE0 (step 32 = 45 deg).
-- Radius grows by `0x240` (2.25 px/f in 8.8 fixed point), angle increments by +1/tick
-- (counter-clockwise spiral via PolarToXY `OV0 0x0205EDF8`), with alternating checkerboard
-- blink between even/odd directions, hidden once IsSpriteInViewX(64) fails (`-184..183`).
-- Spawn origin is kept in `me.vel`, initial direction (0..7) in `me.action`, and 1-based
-- tick count in `me.timer` so the renderer can optionally present Classic straight-radial mode;
-- the effect stays allocated (invisible in Original mode) until Classic's straight trajectory
-- also leaves the viewport cull box so Classic orbs never pop out mid-screen.
local burst_orb = new.kind {
    id = "deletion-orb",
    pool = "effect",
    state = { angle = "u8", radius = "i32", spiral_done = "bool" },
    update = function(me: Object)
        local s = me.state :: { angle: number, radius: number, spiral_done: boolean }
        if me.lifecycle == "init" then
            me.sprite:load(ORB_SPRITE)
            me.sprite:set_animation(0)
            me.sprite.shadow = "with_sprite"
            me.vel = me.pos
            me.timer = 0
            s.angle = (me.action % 8) * 32
            s.radius = 0
            s.spiral_done = false
            -- Lifecycle-only transition preserves `me.action` (direction 0..7).
            me.lifecycle = "update"
        end
        me.timer += 1
        me.sprite:step()
        if not s.spiral_done then
            local px = math.floor(me.pos.x / 65536)
            if px < -184 or px > 183 then
                s.spiral_done = true
                me.visible = false
            else
                -- Match ROM Eff[0x0D] checkerboard blink (`lsr r1, #6` then `eor #2`):
                -- odd directions visible on odd ticks, even directions visible on even ticks.
                me.visible = ((me.timer + me.action) % 2) == 0
                local sin_v = SINE[s.angle + 1]
                local cos_v = SINE[s.angle + 65]
                local dx = math.floor((sin_v * s.radius) / 256) * 256
                local dz = math.floor((-cos_v * s.radius) / 256) * 256
                me.pos = Vec3.new(me.vel.x + dx, me.vel.y, me.vel.z + dz)
                s.radius += 0x240
                s.angle = (s.angle + 1) % 256
            end
        else
            me.visible = false
        end
        if s.spiral_done then
            local dir = (me.action % 8) + 1
            local c_radius = (me.timer - 1) * 0x240
            local c_dx = math.floor((CLASSIC_SIN8[dir] * c_radius) / 256) * 256
            local c_dz = math.floor((CLASSIC_NEG_COS8[dir] * c_radius) / 256) * 256
            local c_px = math.floor((me.vel.x + c_dx) / 65536)
            local c_py = math.floor(me.vel.y / 65536) - math.floor((me.vel.z + c_dz) / 65536)
            if c_px < -184 or c_px > 184 or c_py < -112 or c_py > 112 or me.timer > 140 then
                me:free()
            end
        end
    end,
}

local START, EXPLODE, FLASH, WAIT_HIDDEN = 0x0, 0x4, 0x8, 0xC

local function go(me: Object, phase: number)
    me.phase, me.phase_init = phase, 0
end

local function start(me: Object)
    battle.set_alive_count(me.alliance, battle.alive_count(me.alliance) - 1)
    me.collision:set_region(nil)
    me.collision.confusion_visual = nil
    me.collision.blindness_visual = nil
    me:set_status_timer("submerged", 0)
    me:set_status("submerged", false)
    navi_status.reset_charge(me)
    me.chip = nil
    -- OV0 0x0206E148: static anim 0 during deletion (never anim 5 which snaps back upright).
    me.anim = 0
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    me.barrier_visual = nil
    me.collision.barrier = "none"
    go(me, EXPLODE)
end

local function explode(me: Object)
    if battle.dimmed() then
        return
    end
    me.related1 = nil
    me.prevent_anim = 0
    me.full_synchro_aura = nil
    battle.play_sound(DELETED_SOUND)
    battle.effect(me.pos, EXPLOSION)
    -- OV0 0x0206E166: 22-tick white flash while Eff00[0x15] (`00-f3`) plays.
    me.timer = 22
    go(me, FLASH)
end

local function flash(me: Object)
    me.sprite.white = true
    local t = me.timer - 1
    me.timer = t
    if t > 0 then
        return
    end
    -- OV0 0x0206E17E..0x0206E1A2: hide navi, spawn 8 spiraling Eff[0x0D] orbs, wait 60 ticks.
    me.visible = false
    for d = 0, 7 do
        local orb = battle.spawn(burst_orb, me.pos)
        if orb then
            orb.alliance = me.alliance
            orb:set_action(d)
        end
    end
    me.timer = 60
    go(me, WAIT_HIDDEN)
end

local function wait_hidden(me: Object)
    me.visible = false
    local t = me.timer - 1
    me.timer = t
    if t > 0 then
        return
    end
    local side = me.alliance
    local carry = battle.damage_carry(side)
    if carry.target == me then
        carry.target = nil
        battle.set_damage_carry(side, carry)
    end
    me:set_lifecycle("destroy")
end

deletion.effect = EXPLOSION

deletion.action = new.action {
    id = "deletion",
    update = function(me: Object)
        local phase = me.phase
        if phase == START then
            me.sprite.white = true
            start(me)
        elseif phase == EXPLODE then
            me.sprite.white = true
            explode(me)
        elseif phase == FLASH then
            flash(me)
        elseif phase == WAIT_HIDDEN then
            wait_hidden(me)
        else
            error(string.format("deletion phase %#x out of range", phase))
        end
    end,
}

return deletion
