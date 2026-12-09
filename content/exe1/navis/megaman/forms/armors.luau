--!strict
-- EXE1 MegaMan Armor forms (`heat`, `aqua`, `wood`):
-- All three carry `armor_halve_non_weak` so incoming non-weak hits (including Null) halve `(d + 1) >> 1`.

local buster = require("../weapons/buster")
local charged_shot = require("../weapons/charged_shot")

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
        change = armor_change,
        weapons = {
            buster = buster.weapon,
            charge_shot = charged_shot.weapon,
        },
        traits = { "armor_halve_non_weak" },
    }
end

return {
    heat = armor_form("fire"),
    aqua = armor_form("aqua"),
    wood = armor_form("wood"),
}
