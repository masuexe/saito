--!strict
-- EXE1 MegaMan Armor forms (`heat`, `aqua`, `wood`):
-- All three carry `armor_halve_non_weak` so incoming non-weak hits (including Null) halve `(d + 1) >> 1`,
-- and `stats_charge_shot` with `charge_shot = nil` so Charge Lv.1 (`stats.charge == 0`) disables charging.

local buster = require("../weapons/buster")

local MEGAMAN = asset.sprite("megaman")

local armor_change = new.action {
    id = "armor-change",
    update = function(me: Object, _s: any)
        me:exit_attack()
    end,
}

local function armor_form(element: ElementName): FormDef
    return {
        sprite = MEGAMAN,
        element = element,
        buster_bonus = 0,
        palette = 0,
        idle_anim = 1,
        -- AREE `0x080566FE..0x08056706`: elemental Armors (`obj[+0x1A] != 0`) use `Sprite[0] anim 14` (`19`f) on non-knockback flinch.
        flinch_anim = 14,
        flinch_ticks = 19,
        change = armor_change,
        weapons = {
            buster = buster.weapon,
            charge_shot = nil,
        },
        traits = { "armor_halve_non_weak", "stats_charge_shot" },
    }
end

return {
    heat = armor_form("fire"),
    aqua = armor_form("aqua"),
    wood = armor_form("wood"),
}
