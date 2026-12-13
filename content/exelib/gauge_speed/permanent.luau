--!strict
-- Shared permanent Custom Gauge speed controller (EXE2/EXE3 SloGauge & FstGauge).

local dimming_chips = require("@exelib/dimming")

local permanent = {}

export type Config = {
    id: string,
    warning_sound: Sound?,
    wait_ticks: number?,
    strict_zero: boolean?,
}

type State = { fast: boolean }

local SLOW_RATE, FAST_RATE = 0x10, 0x40
local DEFAULT_WAIT = 0x46

function permanent.make(cfg: Config)
    local wait_ticks = cfg.wait_ticks or DEFAULT_WAIT
    local strict_zero = cfg.strict_zero == true
    local warning_sound = cfg.warning_sound

    local kind = new.kind {
        id = cfg.id,
        pool = "effect",
        state = { fast = "bool" },
        update = dimming_chips.phases {
            name = "GaugeSpeed",
            effect = function(me: Object)
                local fast = (me.state :: State).fast
                if me.phase_init == 0 then
                    battle.set_gauge_rate(if fast then FAST_RATE else SLOW_RATE)
                    me.timer = wait_ticks
                    me.phase_init = 4
                end
                battle.warn(warning_sound)
                local t = me.timer - 1
                me.timer = int.u16(t)
                if (strict_zero and t <= 0) or (not strict_zero and t < 0) then
                    dimming_chips.done(me)
                end
            end,
        },
    }

    local function hook(fast: boolean): (user: Object, spec: DimmingChipSpec) -> Object?
        return function(user: Object, spec: DimmingChipSpec): Object?
            local o = dimming_chips.spawn(kind, user, spec, true)
            if o then
                (o.state :: State).fast = fast
            end
            return o
        end
    end

    return {
        kind = kind,
        slow = hook(false),
        fast = hook(true),
    }
end

return permanent
