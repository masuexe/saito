--!strict
--   - Stage 1 (ticks 11..half-1, `< 0x8000`): glow anim 0, release fires uncharged `1x` Buster (`Fx00[25]`).
--   - Stage 2 (ticks half..full-1, `0x8000..0xFFFE`): glow anim 1, release fires `8x` Null Charged Shot (`Fx00[7]`, `Spr 0xD9 a0`).
--   - Stage 3 (ticks full+, `0xFFFF`): glow anim 2, release fires `16x` Null Charged Shot (`Fx00[8]`, `Spr 0xD9 a1`).
--   - Disabled when `buster_charge == 1` (`stats.charge == 0`, `BusterChargeIncTable[0] == 0`).

local projectile = require("../../../lib/projectile")
local buster = require("./buster")

local charged_shot = {}

charged_shot.action = buster.make_action(
    "charged-shot",
    function(me: Object): ProjectileVariant
        return if me.charged == 1 then projectile.variants.charged_half else projectile.variants.charged_full
    end,
    function(me: Object): number
        local base = math.max(me:buster_damage(), 1)
        return base * if me.charged == 1 then 8 else 16
    end,
    false
)

-- indexed by 0-based `stats.charge` (`0..5`):
--   10f hold delay (`charge_start_tick = 11`) + `ceil(0x8000 / inc)` for half (8x),
--   10f hold delay + `ceil(0xFFFF / inc)` for full (16x).
charged_shot.weapon = new.weapon {
    id = "charged-shot",
    half_charge_ticks = { 0, 136, 111, 86, 61, 61 },
    charge_ticks = { 0, 261, 211, 161, 111, 111 },
    setup = function(navi: Object): Action
        navi.charged = if navi.charge_released == 2 then 1 else 2
        return charged_shot.action
    end,
}

return charged_shot
