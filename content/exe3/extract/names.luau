--!strict
-- The names EXE3's pack's assets are written under, from compat/: assets.toml, chips.toml, and text.toml.
-- Mirrors exe3-compat's uniqueness and bounds checks.

local names = require("@exelib/extract/names")

local JAPANESE = "ja"

-- A background's numbers (assets.toml: one, or a list of the numbers that are one background), the first first.
local function numbers(v: any): { number }
    return if type(v) == "number" then { v } else v
end

return function(): AssetNames
    local assets = data("compat/assets.toml")
    local chips = data("compat/chips.toml")
    local text = data("compat/text.toml")
    names.unique("chips.toml", chips, function(c: any): number
        return c.id
    end, function(earlier: string, later: string, n: number): string
        return string.format("chips.toml: %s and %s are both chip 0x%03x", later, earlier, n)
    end)
    local sprites = names.sprites(assets.sprites or {})
    local sounds: { [string]: number } = assets.sounds or {}
    names.unique("assets.toml: sounds", sounds, nil, function(earlier: string, later: string, n: number): string
        return string.format("assets.toml: sounds %s and %s are both 0x%03x", later, earlier, n)
    end)
    local jp = text.jp or {}
    if #text.glyphs > text.first_control or #(jp.glyphs or {}) > text.first_control then
        error(
            string.format("text.toml: more glyphs than the bytes below first_control (0x%02x)", text.first_control),
            0
        )
    end
    local chip_keys: { [number]: string } = {}
    for _, key in names.sorted(chips) do
        chip_keys[chips[key].id] = key
    end
    local backgrounds = assets.backgrounds or {}
    local background_of: { [number]: string } = {}
    local first_bg: { [number]: string } = {}
    for _, name in names.sorted(backgrounds) do
        local all = numbers(backgrounds[name])
        if #all == 0 then
            error(string.format("assets.toml: background %s has no number", name), 0)
        end
        for _, n in all do
            local other = background_of[n]
            if other ~= nil then
                error(string.format("assets.toml: backgrounds %s and %s are both 0x%02x", name, other, n), 0)
            end
            background_of[n] = name
        end
        first_bg[all[1]] = name
    end
    return {
        sprites = sprites,
        songs = names.by_number(sounds),
        backgrounds = first_bg,
        banners = names.by_number(assets.banners or {}),
        chips = chip_keys,
        glyphs = text.glyphs,
        dialogue_glyphs = text.dialogue_glyphs or {},
        language_glyphs = { [JAPANESE] = { glyphs = jp.glyphs or {}, dialogue_glyphs = jp.dialogue_glyphs or {} } },
    }
end
