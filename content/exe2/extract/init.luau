--!strict
-- EXE2's extraction recipe (docs/exe2/extract-map.md): how its pack's assets are extracted from Legacy Collection
-- Vol. 1's two ROMs (`AE2E` US `MEGAMAN_EXE2`, `AE2J` Japan `ROCKMAN_EXE2`). It reads the ROMs through the primitives
-- (content/saito/extract.d.luau) and returns the asset model.
--
-- Shared assets (battle sprites, battle backgrounds, sound, battle field, base HUD and Custom Screen) are read from
-- `AE2E` (slot 1); Japanese fonts, HUD lines, localized battle banners, waiting label, and Custom Screen pictures are
-- read from `AE2J` (slot 2, lettering.luau). EXE2 is single-version, so `versioned` is omitted.

local names = require("@self/names")
local sprites = require("@self/sprites")
local hud = require("@self/hud")
local custom = require("@self/custom")
local lettering = require("@self/lettering")
local stage = require("@self/stage")

local recipe: Recipe = {
    -- Both EXE2 ROMs of Legacy Collection Vol. 1, in slot order (1..=2):
    -- US (AE2E) and Japan (AE2J).
    roms = { "AE2E", "AE2J" },
    extract = function(set: Set): Extracted
        local n = names()
        local rom = set.AE2E
        local battle_sprites = sprites.sprites(rom, n)
        local h = hud.hud(set, n)
        h.languages = { { name = lettering.LANGUAGE, value = lettering.hud(set, h, n) } }
        h.language = "en"
        local c = custom.custom(set, n)
        c.languages = { { name = lettering.LANGUAGE, value = lettering.custom(set, c) } }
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
