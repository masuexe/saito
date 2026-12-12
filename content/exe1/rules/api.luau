--!strict
-- EXE1 rules runtime API: exposes rule state and player setup without circular requires.

local api = {}

export type PaQueue = { chips: { Chip } }

export type BattleSideState = {
    gauge_speed: number,
    summon: Object?,
    stealth: number,
    drain_ticks: number,
    timed_chip: Chip?,
    pa_queue: PaQueue?,
    pa_pressed: boolean,
}

api.STATE = {
    gauge_speed = "u8",
    summon = "object",
    stealth = "u8",
    drain_ticks = "u16",
    timed_chip = "chip",
    pa_queue = "record:pa-queue",
    pa_pressed = "bool",
}

function api.state(side: number): BattleSideState
    return rules.state_of(side) :: BattleSideState
end

function api.setup(side: number): any
    return rules.setup_of(side)
end

return api
