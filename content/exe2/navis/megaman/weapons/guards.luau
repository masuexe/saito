--!strict
-- EXE2 Shield Style & HubStyle `B + Back` Guard (`AE2E` `0x08089230` & `0x080873FA`):
--   26 active guard frames (`0x1A`), then clears guard, spawns fade visual, and immediately unlocks
--   movement/action/charge (`0x08087520: action_gate |= 0x07`) — pure Guard (NO shockwave, NO heal).

local guard = require("../../../lib/guard")
local shield = require("../../../objects/shield")

local guards = {}

local TICKS = 26
local RECOVERY_TICKS = 0
local CHARGE = { 60, 60, 60, 60, 60, 60 }

local SHIELD = guard.action {
    id = "megaman/shield/action",
    ticks = TICKS,
    recovery_ticks = RECOVERY_TICKS,
    -- AE2E `0x08087438[2] = 0x0C030380` (`0c-03` anim 3), fade `0x08087544[2] = 0x36` -> `Effect00[0x36]` (`0c-03` anim 5, 8f).
    shield = shield.look { anim = 3, fade_anim = 5, fade_ticks = 8 },
    counter = nil,
}

guards.shield = new.weapon {
    id = "megaman/shield",
    charge_ticks = CHARGE,
    setup = function(navi: Object): Action
        navi.attack_element = 0
        navi.attack_variant = 2
        navi.charged = 0
        navi.attack_lockout = 0
        navi.extra = 0
        navi.hit_param = 0
        navi.attack_damage = 0
        return SHIELD
    end,
}

return guards
