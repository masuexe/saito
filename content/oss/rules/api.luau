--!strict
-- OSS rules runtime API: exposes rule state and player setup without circular requires.

local api = {}

export type PaQueue = { chips: { Chip } }

export type BattleSideState = {
    steal_turns: number,
    gauge_speed: number,
    summon: Object?,
    stealth: number,
    drain_ticks: number,
    drain_aura: Object?,
    timed_chip: Chip?,
    pa_queue: PaQueue?,
    pa_pressed: boolean,
    lock_on: boolean,
    lock_cursor: Object?,
    warp_home: number,
    warp_dest: number,
    warp_row: number,
    warp_timer: number,
}

api.STATE = {
    steal_turns = "u8",
    gauge_speed = "u8",
    summon = "object",
    stealth = "u8",
    drain_ticks = "u16",
    drain_aura = "object",
    timed_chip = "chip",
    pa_queue = "record:pa-queue",
    pa_pressed = "bool",
    lock_on = "bool",
    lock_cursor = "object",
    warp_home = "u8",
    warp_dest = "u8",
    warp_row = "u8",
    warp_timer = "u8",
}

function api.state(side: number): BattleSideState
    return rules.state_of(side) :: BattleSideState
end

function api.setup(side: number): any
    return rules.setup_of(side)
end

return api
