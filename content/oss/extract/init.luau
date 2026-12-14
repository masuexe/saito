--!strict
local image = require("@self/image")
local names = require("@self/names")
local sprites = require("@self/sprites")
local hud = require("@self/hud")
local custom = require("@self/custom")
local stage = require("@self/stage")

local recipe: Recipe = {
    roms = { "B6XJ" },
    extract = function(set: Set): Extracted
        local memory = image.open(set.B6XJ)
        local n = names()
        return {
            names = n,
            graphics = {
                sprites = sprites(memory, n),
                hud = hud.hud(memory, n),
                custom = custom(memory, n),
                field = stage.field(memory, 0),
                backgrounds = stage.backgrounds(memory),
            },
            sound = {
                from = memory.rom,
                sdat = "sound_data.sdat",
                extra_sdat = { path = "com/sound_data_dl.sdat", first = 60 },
                ds_voices = { sdat = "sound_data.sdat", min_bank = 3 },
                ssar_from = 100,
            },
        }
    end,
}

return recipe
