--!strict
local names = require("@exelib/extract/names")

return function(): AssetNames
    local assets = data("compat/assets.toml")
    local chips = data("compat/chips.toml")
    local text = data("compat/text.toml")
    names.unique("chips.toml", chips, function(c: any): number
        return c.id
    end, function(earlier: string, later: string, n: number): string
        return string.format("%s and %s share chip ID %d", earlier, later, n)
    end)
    local keys: { [number]: string } = {}
    for _, key in names.sorted(chips) do
        local index = chips[key].id
        keys[index] = key
    end
    -- The fallback has no ChipTable record. Slot 239 is a playable PA.
    keys[255] = "invalid"
    return {
        sprites = names.sprites(assets.sprites),
        songs = names.by_number(assets.sounds),
        backgrounds = names.by_number(assets.backgrounds),
        banners = names.by_number(assets.banners),
        chips = keys,
        glyphs = text.glyphs,
        dialogue_glyphs = text.dialogue_glyphs or {},
    }
end
