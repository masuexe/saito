--!strict
-- EXE1 MegaMan Normal (base) form (`Armor = "normal"`): Null element, no armor halving trait.

local buster = require("../weapons/buster")
local charged_shot = require("../weapons/charged_shot")

local MEGAMAN = asset.sprite("megaman")

return {
    base = {
        base = true,
        sprite = MEGAMAN,
        element = "null",
        buster_bonus = 0,
        palette = 0,
        idle_anim = 1,
        weapons = {
            buster = buster.weapon,
            charge_shot = charged_shot.weapon,
        },
        traits = {},
    } :: FormDef,
}
