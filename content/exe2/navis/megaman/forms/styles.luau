--!strict
-- EXE2's 5 Style Change forms (`AE2E` save byte `0x0DC1` = `(level << 6) | (style_type << 3) | element`):
--   1. `guts`   : chosen element, 2x Buster, forced Rapid Lv.1, innate SuperArmor (NO rapid-mash machinegun!)
--   2. `custom` : chosen element, `custom_level = 7`
--   3. `team`   : chosen element, `mega_level = 8, giga_level = 8`
--   4. `shield` : chosen element, `FirstBarrier` (`barriers.barrier`) + `B + Back` `26f` pure Guard
--   5. `hub`    : Null element, `50%` MaxHP, 2x Buster + forced Rapid Lv.1 + SuperArmor + `custom_level = 10`
--                 + `mega_level = 8, giga_level = 8` + `FirstBarrier` + `B + Back` `26f` pure Guard!
-- Note: `weapons.charge_shot` is intentionally `nil` on `style_form` so `"stats_charge_shot"` reads
-- `stats.charge_shot_weapon` without overriding `nil` when `HubStyle` has `buster_charge == 1`!

local buster = require("../weapons/buster")
local guards = require("../weapons/guards")

local STYLE_CHANGE = new.action {
    id = "styles/noop-change",
    update = function(me: Object)
        me:exit_attack()
    end,
}

local megaman_sprite = asset.sprite("megaman")

local function style_form(spec: {
    palette: number,
    idle_anim: number,
    back_special: Weapon?,
    status_reset: { FormEffect }?,
}): FormDef
    return {
        sprite = megaman_sprite,
        element = "null",
        buster_bonus = 0,
        change = STYLE_CHANGE,
        weapons = {
            buster = buster.weapon,
            charge_shot = nil,
            back_special = spec.back_special,
        },
        palette = spec.palette,
        idle_anim = spec.idle_anim,
        move_lag = 0,
        status_reset = spec.status_reset,
        traits = { "stats_element", "stats_charge_shot" },
    }
end

return {
    guts = style_form {
        palette = 3,
        idle_anim = 44,
        status_reset = { "super_armor" },
    },
    custom = style_form {
        palette = 15,
        idle_anim = 45,
    },
    team = style_form {
        palette = 27,
        idle_anim = 46,
    },
    shield = style_form {
        palette = 39,
        idle_anim = 47,
        back_special = guards.shield,
    },
    hub = style_form {
        palette = 51,
        idle_anim = 0,
        back_special = guards.shield,
        status_reset = { "super_armor" },
    },
}
