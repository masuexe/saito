--!strict
-- EXE3 SloGauge (0x09D) and FstGauge (0x09E) dimming controller (ROM Dimming 30, A6BE 0x080FA608):
-- Permanently sets the custom gauge fill rate to 0x10 (SloGauge) or 0x40 (FstGauge) for the rest
-- of the battle (`0x080FA684`: no BN5/6 expiration timer!), and blinks the HUD gauge warning with
-- SFX `0xE3` (`program-advance-part`, `0x0800A0F8`) for 70 ticks (`0x46`, `0x080FA676`).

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
            if t <= 0 then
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
