--!strict
-- EXE3 Stealth chips: Mole1 (0x0A2), Mole2 (0x0A3), Mole3 (0x0A4), Shadow (0x0A5).
-- Mole dives underground; Shadow grants immunity to non-sword attacks.

local api = require("../rules/api")
local dimming_chips = require("@exelib/dimming")

local INVIS_SOUND = asset.sound("invisible")
-- A6BE 0x080F8DE6 & 0x080FA57C -> Effect 0x00 row 0x25 (`0c-14` `shadow-clone` anim 0, 12t), flipped by alliance.
local CLONE_FX = new.effect { sprite = asset.sprite("shadow-clone"), anim = 0, palette = 0, steps = 12 }

type StealthState = { ticks: number, mode: string }

local STEALTH_KIND = new.kind {
    id = "stealth/controller",
    pool = "effect",
    state = { ticks = "u16", mode = { "mole", "shadow" } },
    update = dimming_chips.phases {
        name = "Stealth",
        effect = function(me: Object)
            local s = me.state :: StealthState
            if me.phase_init == 0 then
                local user = me.related1 or battle.player(me.alliance)
                if s.mode == "mole" then
                    -- A6BE 0x080F8DD8..0x080F8E30: spawn `0c-14` + SFX `0x91`, clear Invis/Shadow (`0x080B5832`),
                    -- apply `submerged` (480/720/960t), and wait 60 ticks (`0x3C`) before undimming.
                    if user then
                        user:set_status_timer("flash", 0)
                        user:set_status("invisible", false)
                        api.set_shadow_ticks(user.alliance, 0)
                        user:set_status_timer("submerged", s.ticks)
                        user:set_status("submerged", true)
                        battle.effect(user.pos, CLONE_FX, user.alliance)
                    end
                    battle.play_sound(INVIS_SOUND)
                    me.timer = 60
                    me.phase_init = 8
                else
                    -- A6BE 0x080FA560..0x080FA5F0: spawn `0c-14` + SFX `0x91`, wait 10t (`0x0A`),
                    -- clear Invis/Mole (`0x080B5832`) + set `shadow` (360t), then wait 30t (`0x1E`).
                    if user then
                        battle.effect(user.pos, CLONE_FX, user.alliance)
                    end
                    battle.play_sound(INVIS_SOUND)
                    me.timer = 10
                    me.phase_init = 4
                end
                return
            end
            local t = me.timer - 1
            me.timer = t
            if t <= 0 then
                if me.phase_init == 4 then
                    local user = me.related1 or battle.player(me.alliance)
                    if user then
                        user:set_status_timer("flash", 0)
                        user:set_status("invisible", false)
                        user:set_status_timer("submerged", 0)
                        user:set_status("submerged", false)
                        api.set_shadow_ticks(user.alliance, s.ticks)
                    end
                    me.timer = 30
                    me.phase_init = 8
                else
                    dimming_chips.done(me)
                end
            end
        end,
    },
}

local function hook(mode: "mole" | "shadow", ticks: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(STEALTH_KIND, user, spec, true)
        if o then
            local s = o.state :: StealthState
            s.mode = mode
            s.ticks = ticks
        end
        return o
    end
end

local mole1: Chip = {
    codes = { "A", "D", "H", "J", "O", "*" },
    element = "null",
    family = "invisible",
    class = "standard",
    rarity = 0,
    mb = 28,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    extra_flags = { "rush_cancels" },
    dimming = hook("mole", 480),
}

local mole2: Chip = {
    codes = { "B", "G", "I", "K", "R", "*" },
    element = "null",
    family = "invisible",
    class = "standard",
    rarity = 1,
    mb = 35,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    extra_flags = { "rush_cancels" },
    dimming = hook("mole", 720),
}

local mole3: Chip = {
    codes = { "C", "E", "L", "M", "Q" },
    element = "null",
    family = "invisible",
    class = "standard",
    rarity = 2,
    mb = 42,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    extra_flags = { "rush_cancels" },
    dimming = hook("mole", 960),
}

local shadow: Chip = {
    codes = { "H", "J", "N", "Q", "U", "*" },
    element = "null",
    family = "invisible",
    class = "standard",
    rarity = 2,
    mb = 60,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    extra_flags = { "rush_cancels" },
    dimming = hook("shadow", 360),
}

return {
    mole1 = mole1,
    mole2 = mole2,
    mole3 = mole3,
    shadow = shadow,
}
