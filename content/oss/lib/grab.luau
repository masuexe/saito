--!strict
-- OSS Steal controller, falling pods and turn-end territory return.

local api = require("../rules/api")
local dimming_chips = require("@exelib/dimming")
local strike = require("./strike")
local hitbox = require("./hitbox")
local collision = require("../rules/collision")
local sparks = require("./sparks")
local panels = require("@exelib/panels")
local regions = require("@exelib/regions")

local grab = {}

local SPRITE = asset.sprite("steal-pod")
local LAND_SOUND = asset.sound("steal-land")
local FALL_SOUND = asset.sound("steal-fall")

local START_Z, FALL_SPEED = 0x100_0000, 0x8_0000
local HOLD_TICKS, WAIT = 20, 60
local OCCUPATION_DAMAGE = 10

type PodState = { timer: number, bonus: number }
type CtrlState = { bonus: number }

local pod_kind = new.kind {
    id = "steal-pod",
    pool = "attack",
    state = { timer = "u16", bonus = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: PodState
        if l == "init" then
            me.sprite:load(SPRITE)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(me.alliance)
            me.sprite:set_animation(0)
            me.visible = true
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, START_Z)
            me:set_lifecycle("update")
            battle.play_sound(FALL_SOUND)
            return
        elseif l == "destroy" then
            me:free()
            return
        end
        me.sprite:step()
        if me.action == 0 then
            local p = me.pos
            local z = int.i32(p.z - FALL_SPEED)
            if z > 0 then
                me.pos = Vec3.new(p.x, p.y, z)
                return
            end
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me:set_action(4)
            me.sprite:set_animation(1)
            s.timer = HOLD_TICKS
            battle.play_sound(LAND_SOUND)
            local x, y = me.panel_x, me.panel_y
            local pan = field.panel(x, y)
            if pan then
                local flags = field.flags(x, y)
                if bit32.btest(flags, panels.OCCUPIED) then
                    if pan.alliance == me.alliance then
                        return
                    end
                    strike.shake(me, x, y)
                    hitbox.spawn(me, {
                        panel_x = x,
                        panel_y = y,
                        element = 0,
                        z = 0,
                        region = regions.single,
                        hit_effect = sparks.plain,
                        target = collision.ally_and_obstacle,
                        self_type = collision.attack,
                        damage = OCCUPATION_DAMAGE + s.bonus,
                        hit_mod = 2,
                    })
                elseif x ~= 1 and x ~= 6 then
                    -- OV9 0x021AA374 writes solid ground on every free inner
                    -- panel in the column, even one we captured earlier.
                    field.set_alliance(x, y, me.alliance)
                    field.set_type(x, y, "normal")
                end
            end
        else
            if s.timer > 0 then
                s.timer -= 1
            else
                me:set_lifecycle("destroy")
            end
        end
    end,
}

local function target_column(side: number): number?
    local start_x = if side == 0 then 1 else 6
    local step_x = if side == 0 then 1 else -1
    local x = start_x
    for _ = 1, 6 do
        for y = 1, 3 do
            local p = field.panel(x, y)
            if p and p.alliance ~= side then
                return x
            end
        end
        x += step_x
    end
    return nil
end

grab.controller = new.kind {
    id = "steal-controller",
    pool = "effect",
    state = { bonus = "u16" },
    update = dimming_chips.phases {
        name = "Steal",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local col = target_column(me.alliance)
                local bonus = (me.state :: CtrlState).bonus
                if col then
                    for y = 1, 3 do
                        local pod = battle.spawn(pod_kind, Vec3.zero)
                        if pod then
                            pod.alliance = me.alliance
                            pod.flip = me.flip
                            pod.panel_x = col
                            pod.panel_y = y
                            pod.run_while_dimmed = true
                            ;(pod.state :: PodState).bonus = bonus
                        end
                    end
                end
                me.timer = WAIT
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = t
            if t < 0 then
                -- B6XJ OV9 0x021B4C06 resets one battle-wide counter even on a blocked cast.
                api.state(0).steal_turns = 3
                dimming_chips.done(me)
            end
        end,
    },
}

-- OV0 0x0206D290 checks each team's inner columns from the back toward
-- the center. An occupied stolen panel holds its column and the path home.
local function return_column(x: number): boolean
    for y = 1, 3 do
        local p = field.panel(x, y)
        if p and p.alliance ~= p.home and bit32.btest(field.flags(x, y), panels.OCCUPIED) then
            return false
        end
    end
    for y = 1, 3 do
        local p = field.panel(x, y)
        if p and p.alliance ~= p.home then
            field.set_alliance(x, y, p.home)
            field.set_type(x, y, "normal")
        end
    end
    return true
end

function grab.turn_end()
    -- OV0 0x0206CCDC: at zero, retry blocked columns on each later turn change.
    local s = api.state(0)
    if s.steal_turns > 0 then
        s.steal_turns -= 1
        if s.steal_turns > 0 then
            return
        end
    end
    if return_column(2) then
        return_column(3)
    end
    if return_column(5) then
        return_column(4)
    end
end

function grab.steal(user: Object, spec: DimmingChipSpec): Object?
    local o = dimming_chips.spawn(grab.controller, user, spec, true)
    if o then
        local bonus = bit32.band(spec.damage, 0xFFFF)
        ;(o.state :: CtrlState).bonus = bonus
    end
    return o
end

return grab
