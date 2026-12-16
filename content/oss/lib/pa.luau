--!strict

local dimming_chips = require("@exelib/dimming")
local api = require("../rules/api")
local lock = require("./ss_lock")

local pa = {}
local install = require("./install")
local stealth = require("./stealth")

local function next_chip(stats: Navi, s: typeof(api.state(0))): Chip?
    local queue = s.pa_queue
    if queue then
        return queue.chips[#queue.chips - stats.pa_uses + 1]
    end
    return s.timed_chip
end

type Activation = { pa: Chip?, chip: Chip?, ticks: number, queue: typeof(api.state(0).pa_queue) }

local controller = new.kind {
    id = "pa/activate",
    pool = "effect",
    state = { pa = "chip", chip = "chip", ticks = "u16", queue = "record:pa-queue" },
    update = install(function(user: Object, me: Object)
        local activation = me.state :: Activation
        local s = api.state(me.alliance)
        local stats = battle.navi(me.alliance)
        local queue = activation.queue
        if queue then
            s.pa_queue = queue
            stats.pa_uses = #queue.chips
        end
        stats.pa_countdown = activation.pa
        stats.pa_chip = next_chip(stats, s)
        user.ticked = true
    end, function(user: Object, me: Object)
        -- OV9 0x021B4D42..0x021B4D74 sets the timer and plays SFX 145
        -- once, on the same tick as the flash. The countdown waits for undim.
        local activation = me.state :: Activation
        if activation.chip then
            local stats = battle.navi(me.alliance)
            api.state(me.alliance).timed_chip = activation.chip
            stats.pa_ticks = activation.ticks
            stats.pa_duration = activation.ticks
            stealth.invis(user, activation.ticks)
        end
    end),
}

local function activate(chip: Chip?, ticks: number, queue: typeof(api.state(0).pa_queue)): (Object, DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(controller, user, spec, true)
        if o then
            local activation = o.state :: Activation
            activation.pa = spec.chip
            activation.chip = chip
            activation.ticks = ticks
            activation.queue = queue
        end
        return o
    end
end

function pa.timed(chip: Chip, ticks: number): (Object, DimmingChipSpec) -> Object?
    return activate(chip, ticks, nil)
end

-- Beta and Sigma lend each tier twice or three times. The immutable queue
-- is shared. Only its reference and the remaining uses belong to the side.
function pa.queued(tiers: { Chip }, repeats: number): (Object, DimmingChipSpec) -> Object?
    local chips = {}
    for _, chip in tiers do
        for _ = 1, repeats do
            table.insert(chips, chip)
        end
    end
    return activate(nil, 0, new.record("pa-queue", { chips = chips }))
end

-- Act00_ChipLaunch checks the finite queue, the timed chip, then the hand.
function pa.idle(navi: Object)
    if not navi.ticked then
        return
    end
    local s = api.state(navi.alliance)
    if not s.pa_pressed or not navi:chips_enabled() then
        return
    end
    s.pa_pressed = false
    local stats = battle.navi(navi.alliance)
    local chip = stats.pa_chip
    if stats.pa_uses > 0 then
        stats.pa_uses -= 1
        if stats.pa_uses == 0 then
            s.pa_queue = nil
            if stats.pa_ticks == 0 then
                stats.pa_countdown = nil
            end
        end
        stats.pa_chip = next_chip(stats, s)
    end
    if chip then
        navi:set_navi_state("controllable", false)
        battle.set_hud("chip_window", false, navi.alliance)
        stealth.chip_used(navi.alliance, navi)
        navi:load_chip_attack(chip)
        navi:start_chip_attack(chip, 2)
        lock.used(navi, chip)
    end
end

-- The normal hand's A request requires a chip in the hand and is cleared
-- when an attack ends. Latch one fresh press even while a sub-chip is running.
function pa.tick(side: number, navi: Object)
    if battle.dimmed() then
        return
    end
    local s = api.state(side)
    local stats = battle.navi(side)
    if stats.pa_ticks > 0 then
        stats.pa_ticks -= 1
        if stats.pa_ticks == 0 then
            s.timed_chip = nil
            stats.pa_chip = next_chip(stats, s)
            stats.pa_duration = 0
            if stats.pa_uses == 0 then
                stats.pa_countdown = nil
            end
        end
    end
    if stats.pa_ticks == 0 and stats.pa_uses == 0 then
        s.pa_pressed = false
        return
    end
    local buffered = s.pa_pressed
    if navi:pressed("a") then
        s.pa_pressed = true
    end
    navi:set_request("chip", false)
    -- A queued shot starts as soon as the last recovery frame has played.
    -- Going through a separate exit tick and idle tick would add two frames.
    if s.pa_pressed and navi:chips_enabled() then
        -- Spread shots and throws return to idle during lockout. A press already
        -- in the buffer can start on the first unlocked frame.
        if buffered and navi:navi_action() == "idle" then
            pa.idle(navi)
            return
        end
        local chip = navi.attack_chip
        if chip and chip.action == navi:navi_action() then
            local steps = navi.sprite.steps
            if (navi.anim == 9 and steps >= 5) or (navi.anim == 7 and steps >= 7) then
                navi:exit_attack()
                pa.idle(navi)
            end
        end
    end
end

function pa.clear(side: number)
    local s = api.state(side)
    local stats = battle.navi(side)
    s.pa_queue = nil
    s.timed_chip = nil
    s.pa_pressed = false
    stats.pa_chip = nil
    stats.pa_countdown = nil
    stats.pa_ticks = 0
    stats.pa_duration = 0
    stats.pa_uses = 0
end

return pa
