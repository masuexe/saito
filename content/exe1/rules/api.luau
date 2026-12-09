--!strict
-- EXE1 rules runtime API: exposes rule state and player setup without circular requires.

local api = {}

export type BattleSideState = {
    gauge_speed: number,
}

api.STATE = {
    gauge_speed = "u8",
}

function api.state(side: number): BattleSideState
    return rules.state_of(side) :: BattleSideState
end

function api.setup(side: number): any
    return rules.setup_of(side)
end

return api
