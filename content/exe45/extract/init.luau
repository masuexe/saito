--!strict
-- EXE4.5 Real Operation (`BR4J`) extraction recipe: single Japanese GBA ROM.

local names = require("@self/names")
local sprites = require("@self/sprites")
local hud = require("@self/hud")
local custom = require("@self/custom")
local stage = require("@self/stage")

local recipe: Recipe = {
    roms = { "BR4J" },
    extract = function(set: Set): Extracted
        local n = names()
        local rom = set.BR4J
        local battle_sprites = sprites.sprites(rom, n)
        local h = hud.hud(rom, n)
        local c = custom.custom(rom, n)
        local backgrounds = stage.backgrounds(rom)
        local field = stage.field(rom)
        return {
            names = n,
            graphics = { sprites = battle_sprites, field = field, backgrounds = backgrounds, hud = h, custom = c },
            sound = { from = rom },
        }
    end,
}

return recipe
