--!strict
-- EXE1 MegaMan 3-stage Charged Shot (`AREE` `Act00_ChargeTick` `0x08056C84`, `Act00_ChargeMultiplier` `0x08056D1C`,
-- `Act00_Chip01_Buster` `0x08057712`, `Atk12_BusterCannonShot` `0x08071198`):
--   - Stage 1 (ticks 11..half-1, `< 0x8000`): glow anim 0, release fires uncharged `1x` Buster (`Fx00[25]`).
--   - Stage 2 (ticks half..full-1, `0x8000..0xFFFE`): glow anim 1, release fires `8x` Null Charged Shot (`Fx00[7]`, `Spr 0xD9 a0`).
--   - Stage 3 (ticks full+, `0xFFFF`): glow anim 2, release fires `16x` Null Charged Shot (`Fx00[8]`, `Spr 0xD9 a1`).
--   - Always Null element regardless of equipped Armor (`0x080711DC`).
--   - Disabled when `buster_charge == 1` (`stats.charge == 0`, `BusterChargeIncTable[0] == 0`).

local projectile = require("../../../lib/projectile")
local anims = require("../../../lib/anims")

local charged_shot = {}

local CHARGE_SHOT_SOUND = asset.sound("buster")

type State = { timer: number, total: number }

charged_shot.action = new.action {
    id = "charged-shot",
    state = { timer = "u16", total = "u16" },
    update = function(me: Object, s: State)
        if me.step_init == 0 then
            me:set_animation(anims.buster_shoot(me))
            me:set_status("using_action", true)
            battle.play_sound(CHARGE_SHOT_SOUND)
            local base = math.max(me:buster_damage(), 1)
            local is_half = me.charged == 1
            local dmg = base * if is_half then 8 else 16
            local var = if is_half then projectile.variants.charged_half else projectile.variants.charged_full
            local recov = projectile.fire(me, {
                variant = var,
                damage = dmg,
                z = 0x18_0000,
            })
            s.timer = 0
            s.total = math.max(recov, 12)
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer >= s.total then
            me:exit_attack()
        end
    end,
}

-- Exact total hold ticks from AREE `BusterChargeIncTable` (`0x08058BDE` = `{0, 262, 327, 436, 655, 655}`),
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
