--!strict
-- EXE4.5 MegaMan's base form (`base`): Controller-3 Real Operation navi (AI-controlled).

local buster = require("../weapons/buster")
local charged_shot = require("../weapons/charged_shot")
local megaman_sprite = asset.sprite("megaman")

local form: FormDef = {
    base = true,
    sprite = megaman_sprite,
    element = "null",
    buster_bonus = 0,
    traits = { "controlled" },
    weapons = { buster = buster.weapon, charge_shot = charged_shot.weapon },
    palette = 0,
    mugshot = {
        normal = asset.mugshot("megaman"),
        angry = asset.mugshot("megaman-angry"),
        worried = asset.mugshot("megaman-worried"),
        full_synchro = asset.mugshot("megaman-full-synchro"),
        evil = asset.mugshot("megaman-dark"),
    },
}

return { base = form }
