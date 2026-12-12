--!strict
-- EXE1's extraction recipe (`AREE` US `MEGAMAN_BN`, `AREJ` JP `ROCKMAN_EXE`).

local names = require("@self/names")
local sprites = require("@self/sprites")
local hud = require("@self/hud")
local custom = require("@self/custom")
local lettering = require("@self/lettering")
local stage = require("@self/stage")

local recipe: Recipe = {
    roms = { "AREE", "AREJ" },
    extract = function(set: Set): Extracted
        local n = names()
        local rom = set.AREE
        local battle_sprites = sprites.sprites(rom, n)
        local h = hud.hud(set, n)
        h.languages = { { name = lettering.LANGUAGE, value = lettering.hud(set, h, n) } }
        h.language = "en"
        local c = custom.custom(set, n)
        c.languages = { { name = lettering.LANGUAGE, value = lettering.custom(set, c) } }
        local backgrounds = stage.backgrounds(rom)
        local field = stage.field(rom, 0)
        return {
            names = n,
            graphics = { sprites = battle_sprites, field = field, backgrounds = backgrounds, hud = h, custom = c },
            sound = { from = rom },
        }
    end,
}

return recipe
