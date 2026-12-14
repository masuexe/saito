--!strict
-- OSS player navi deletion action (`roles.actions.deletion`, `B6XJ OV0 0x0206E120..0x0206E1BC`).

local navi_status = require("@exelib/navi_status")

local deletion = {}

local DELETED_SOUND = asset.sound("deleted")
local ORB_SPRITE = asset.sprite("deletion-orb")
local EXPLOSION = new.effect {
    id = "deletion-effect",
    sprite = asset.sprite("deletion"),
    anim = 0,
    palette = 0,
    steps = 22,
}

-- 8 radial directions (`OV0 0x0206E18C..0x0206E19E`: angles 0..0xE000 step 0x2000).
-- Radius grows by `0x240` (2.25 px/f in 8.8 fixed point, `OV9 0x021A5068`) with 1f blink.
local SIN8 = { 0, 181, 256, 181, 0, -181, -256, -181 }
local COS8 = { 256, 181, 0, -181, -256, -181, 0, 181 }

local burst_orb = new.kind {
    id = "deletion-orb",
    pool = "effect",
    state = { dir = "u8", radius = "i32", ox = "i32", oy = "i32", oz = "i32", ticks = "u8" },
    update = function(me: Object)
        local s = me.state :: { dir: number, radius: number, ox: number, oy: number, oz: number, ticks: number }
        if me.lifecycle == "init" then
            me.sprite:load(ORB_SPRITE)
            me.sprite:set_animation(0)
            me.sprite.shadow = "with_sprite"
            s.ox, s.oy, s.oz = me.pos.x, me.pos.y, me.pos.z
            s.radius = 0
            s.ticks = 0
            me.visible = true
            me:set_lifecycle("update")
        end
        s.ticks += 1
        s.radius += 0x240
        if s.ticks > 60 then
            me:free()
            return
        end
        local idx = (s.dir % 8) + 1
        local dx = (COS8[idx] * s.radius)
        local dz = (SIN8[idx] * s.radius)
        me.pos = Vec3.new(s.ox + dx, s.oy, s.oz + dz)
        me.visible = (s.ticks % 2) == 1
        me.sprite:step()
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
    -- OV0 0x0206E17E..0x0206E1A2: hide navi, spawn 8 radial Eff[0x0D] orbs, wait 60 ticks.
    me.visible = false
    for d = 0, 7 do
        local orb = battle.spawn(burst_orb, me.pos)
        if orb then
            orb.alliance = me.alliance
            local os = orb.state :: { dir: number }
            os.dir = d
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
