--!strict
-- EXE3 Bug Style battle-start positive/negative bug rolls (deterministic via battle.rng_positive).
-- Authentic EXE3 (A6BE 0x08007558 / BNLC) behavior:
--   - Rolled once at battle start (`round_start`), never re-rolled per turn and never suppressed by BugStop.
--   - Clears any existing NaviCust buster_blanks, move_bug, hp_drain, and custom_drain (0x08007578..0x08007586)
--     before applying Bug Style's own negative bug.
--   - Grants 2 distinct positive bugs from the weighted pool (0x08007664):
--       FirstBarrier 100 (5/16), 10-second Invincible (5/16), Buster MAX 5/5/5 (5/16), Custom 10 (1/16).
--   - Inflicts 1 negative bug from the weighted pool (0x0800767C):
--       Forced Movement Up/Down (6/16), Buster Blank 3/8 (4/16, BNLC fix for GBA r3 typo at 0x080075A2),
--       Custom HP Drain 1 HP / 32t (4/16, mask 0x1F at 0x080075BC), Battle HP Drain 1 HP / 32t (2/16, mask 0x1F at 0x080075B6).
--   - Never modifies the Custom Gauge speed.

local api = require("../api")
local barriers = require("../../lib/barriers")

local bug_style = {}

local INVINCIBLE_TICKS = 600
local MOVE_UP = 0x40
local MOVE_DOWN = 0x80
local DRAIN_PERIOD_LV1 = 32 -- A6BE 0x080075B6 / 0x080075BC: mask 0x1F -> 1 HP every 32 ticks

type PositivePerk = "barrier100" | "invincible" | "buster_max" | "custom10"

local POSITIVE_POOL: { { kind: PositivePerk, weight: number } } = {
    { kind = "barrier100", weight = 5 },
    { kind = "invincible", weight = 5 },
    { kind = "buster_max", weight = 5 },
    { kind = "custom10", weight = 1 },
}

local function pick_positive(exclude: PositivePerk?): PositivePerk
    local total = 0
    for _, entry in POSITIVE_POOL do
        if entry.kind ~= exclude then
            total += entry.weight
        end
    end
    local roll = battle.rng_positive() % total
    local acc = 0
    for _, entry in POSITIVE_POOL do
        if entry.kind ~= exclude then
            acc += entry.weight
            if roll < acc then
                return entry.kind
            end
        end
    end
    return "barrier100"
end

type BugStyleState = {
    bug_invuln_pending: boolean,
    bug_custom_10: boolean,
}

local function apply_positive(stats: Navi, s: BugStyleState, perk: PositivePerk)
    if perk == "barrier100" then
        if stats.first_barrier == nil then
            stats.first_barrier = barriers.first_barrier
        end
    elseif perk == "invincible" then
        s.bug_invuln_pending = true
    elseif perk == "buster_max" then
        stats.attack = 4
        stats.rapid = 4
        stats.charge = 4
    elseif perk == "custom10" then
        s.bug_custom_10 = true
    end
end

-- Roll authentic EXE3 Bug Style positive (2 distinct) + negative (1) effects once at round start.
function bug_style.roll_battle(side: number)
    local stats = battle.navi(side)
    local s = api.state(side)
    s.bug_custom_10 = false
    s.bug_invuln_pending = false
    if not stats.bug_style then
        return
    end

    -- A6BE 0x08007578..0x08007586: Bug Style clears any existing NaviCust buster/move/hp/custom-drain
    -- bugs before writing its own single rolled negative bug.
    stats.buster_blanks = 0
    stats.move_bug = 0
    stats.hp_drain = 0
    stats.custom_drain = 0

    -- 2 distinct positive bugs (5/16 Barrier100, 5/16 10s Invincible, 5/16 Buster MAX, 1/16 Custom 10).
    local first = pick_positive(nil)
    local second = pick_positive(first)
    apply_positive(stats, s, first)
    apply_positive(stats, s, second)

    -- 1 negative bug (3/16 Forced Up, 3/16 Forced Down, 4/16 Buster Blank 3/8, 4/16 Custom HP Drain, 2/16 Battle HP Drain).
    -- Not negated by BugStop (in EXE3, BugStop only suppresses NaviCust errors).
    local neg = battle.rng_positive() % 16
    if neg < 3 then
        stats.move_bug = MOVE_UP
    elseif neg < 6 then
        stats.move_bug = MOVE_DOWN
    elseif neg < 10 then
        stats.buster_blanks = 6
    elseif neg < 14 then
        stats.custom_drain = DRAIN_PERIOD_LV1
    else
        stats.hp_drain = DRAIN_PERIOD_LV1
    end
end

-- Arm the 10-second (600-tick) opening invincibility as soon as combat starts so intro/custom time doesn't eat into it.
function bug_style.fight_tick(side: number)
    local s = api.state(side)
    if not s.bug_invuln_pending then
        return
    end
    local navi = battle.player(side)
    if navi and navi.lifecycle ~= "init" then
        navi:set_status_timer("invulnerable", INVINCIBLE_TICKS)
        navi:set_status("invulnerable", true)
        s.bug_invuln_pending = false
    end
end

function bug_style.has_custom_10(side: number): boolean
    local stats = battle.navi(side)
    return stats.bug_style == true and api.state(side).bug_custom_10 == true
end

return bug_style
