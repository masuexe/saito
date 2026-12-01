--!strict
-- EXE2's B+Back Guard action (Shield Style & HubStyle, AE2E `em00atk[17]` `0x08087424..0x0808753C`):
--   26 active guard frames (`0x1A`) + 6 recovery frames (`0x06`), pure Guard (no shockwave, no heal).

local anims = require("./anims")
local shield = require("../objects/shield")

local guard = {}

export type Counter = (me: Object, x: number, y: number, damage: number) -> ()

export type Spec = {
    id: string,
    ticks: number,
    shield: ReflectorShieldLook,
    counter: Counter?,
    counter_lockout: number?,
    recovery_ticks: number?,
}

export type State = {
    timer: number,
}

local SHIELD_X, SHIELD_Z = 0, 0
local DROPS = 0x2
local DEFAULT_RECOVERY_TICKS = 6

local function drop_shield(me: Object)
    me.related1 = nil
    me:set_status("guard", false)
end

function guard.action(spec: Spec): Action
    local counter = spec.counter
    local counter_lockout = spec.counter_lockout
    local recovery_ticks = if spec.recovery_ticks ~= nil then spec.recovery_ticks else DEFAULT_RECOVERY_TICKS

    local function guarding(me: Object, s: State)
        if me.step_init == 0 then
            shield.spawn(me, Vec3.px(SHIELD_X * me.facing, 0, SHIELD_Z), spec.shield)
            me:set_status("guard", true)
            me:set_status("using_action", true)
            me.anim = anims.idle(me)
            me.marker = 0
            me.step_init = 4
            s.timer = 0
            return
        end
        local guarded = me.collision.guard_dirs
        if counter and guarded ~= 0 then
            if bit32.btest(guarded, DROPS) then
                drop_shield(me)
            elseif me.marker == 0 then
                me.marker = 1
                if counter_lockout then
                    me.attack_lockout = counter_lockout
                end
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                counter(me, me.panel_x + me.facing, me.panel_y, damage)
            end
        end
        local t = s.timer + 1
        s.timer = t
        if t >= spec.ticks then
            drop_shield(me)
            if recovery_ticks <= 0 then
                me:exit_attack()
                return
            end
            s.timer = recovery_ticks
            me.step, me.step_init = 4, 0
        end
    end

    local function recovering(me: Object, s: State)
        s.timer -= 1
        if s.timer <= 0 then
            me:exit_attack()
        end
    end

    return new.action {
        id = spec.id,
        state = { timer = "u16" },
        args = spec,
        update = function(me: Object, s: State)
            if me.step == 0 then
                guarding(me, s)
            elseif me.step == 4 then
                recovering(me, s)
            else
                error(string.format("guard phase %#x out of range", me.step))
            end
        end,
    }
end

return guard
