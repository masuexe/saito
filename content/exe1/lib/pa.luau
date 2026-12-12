--!strict
-- ChipPA_Zeta (AREE 0x0808268C) lends a chip for a timed window.
-- ChipPA_Omega (0x08082760) installs a finite queue instead. Neither fires on activation.

local dimming_chips = require("@exelib/dimming")
local api = require("../rules/api")

local pa = {}
local INVIS = asset.sound("invisible")
-- Dim04 waits 12 + 8 ticks after the name clears. Effect 0, variant 44
-- uses the same sprite as MAX MODE (AREE 0x0807B594 / AREJ 0x0807B2F0).
local PRE_FLASH = 12 + 8
local FLASH_TICKS = 40
local FLASH = asset.sprite("max-mode")

local function next_chip(stats: Navi, s: typeof(api.state(0))): Chip?
    local queue = s.pa_queue
    if queue then
        return queue.chips[#queue.chips - stats.pa_uses + 1]
    end
    return s.timed_chip
end

type Activation = { chip: Chip?, ticks: number, queue: typeof(api.state(0).pa_queue) }

local controller = new.kind {
    id = "pa/activate",
    pool = "effect",
    state = { chip = "chip", ticks = "u16", queue = "record:pa-queue" },
    update = dimming_chips.phases {
        name = "PA",
        effect = function(me: Object)
            local user = me.related1
            if not user or not user.active or user.hp == 0 then
                dimming_chips.done(me)
                return
            end
            if me.phase_init == 0 then
                me.timer = 0
                me.phase_init = 4
            end
            me.timer += 1
            if me.timer == PRE_FLASH then
                me.sprite:load(FLASH)
                me.sprite:set_flip(me.alliance)
                me.sprite:set_animation(0)
                me.pos = user.pos
                me.visible = true
            elseif me.timer > PRE_FLASH then
                me.sprite:step()
            end
            if me.timer == PRE_FLASH + FLASH_TICKS then
                me.visible = false
                local activation = me.state :: Activation
                local s = api.state(me.alliance)
                local stats = battle.navi(me.alliance)
                local queue = activation.queue
                if queue then
                    s.pa_queue = queue
                    stats.pa_uses = #queue.chips
                else
                    s.timed_chip = activation.chip
                    stats.pa_ticks = activation.ticks
                    stats.pa_duration = activation.ticks
                    user:set_status_timer("flash", activation.ticks)
                    user:set_status("invisible", true)
                    battle.play_sound(INVIS)
                end
                stats.pa_chip = next_chip(stats, s)
                user.ticked = true
                dimming_chips.done(me)
            end
        end,
    },
}

local function activate(chip: Chip?, ticks: number, queue: typeof(api.state(0).pa_queue)): (Object, DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(controller, user, spec, true)
        if o then
            local activation = o.state :: Activation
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
        end
        stats.pa_chip = next_chip(stats, s)
    end
    if chip then
        navi:set_navi_state("controllable", false)
        battle.set_hud("chip_window", false, navi.alliance)
        navi:load_chip_attack(chip)
        navi:start_chip_attack(chip, 2)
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
        end
    end
    if stats.pa_ticks == 0 and stats.pa_uses == 0 then
        s.pa_pressed = false
        navi.ticked = false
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

return pa
