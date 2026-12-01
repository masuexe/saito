--!strict
-- EXE2 SloGauge (Chip 150) and FstGauge (Chip 151) dimming controller (AE2E `0x080C610C`):
-- Permanently sets Custom Gauge fill speed to `0x10` (1024f) or `0x40` (256f) for the round.

local dimming_chips = require("@exelib/dimming")

local WARNING_SOUND = asset.sound("program-advance-part")
local SLOW_RATE, FAST_RATE = 0x10, 0x40
local WAIT = 0x46

type State = { fast: boolean }

local kind = new.kind {
    id = "gauge-speed",
    pool = "effect",
    state = { fast = "bool" },
    update = dimming_chips.phases {
        name = "GaugeSpeed",
        effect = function(me: Object)
            local fast = (me.state :: State).fast
            if me.phase_init == 0 then
                battle.set_gauge_rate(if fast then FAST_RATE else SLOW_RATE)
                me.timer = WAIT
                me.phase_init = 4
            end
            battle.warn(WARNING_SOUND)
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t < 0 then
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
