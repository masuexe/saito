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
    optional_roms = { "AE2E", "AE2J", "B6XJ" },
    extract = function(set: Set): Extracted
        local n = names()
        local rom = set.AREE
        -- Use the same hit-marker and dim-chime as EXE2 when installed.
        local donor: Rom? = set.AE2E or set.AE2J
        local oss_rom: Rom? = set.B6XJ
        local battle_sprites = sprites.sprites(rom, n, donor)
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
            sound = {
                from = rom,
                extra_m4a = { from = donor, song = 0x127, fallback = 0xe3 },
                ds_voices = if oss_rom then { from = oss_rom, sdat = "sound_data.sdat", min_bank = 3 } else nil,
            },
        }
    end,
}

return recipe
