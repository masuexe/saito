--!strict
-- Asset names for EXE4.5 (`BR4J`), read from `compat/`.

local names = require("@exelib/extract/names")
local navis = require("./navis")

return function(): AssetNames
    local assets = data("compat/assets.toml")
    local chips = data("compat/chips.toml")
    local text = data("compat/text.toml")
    names.unique("chips.toml", chips, function(c: any): number
        return c.id
    end, function(earlier: string, later: string, n: number): string
        return string.format("chips.toml: %s and %s are both chip 0x%03x", later, earlier, n)
    end)
    names.unique("assets.toml: sprites", assets.sprites or {})
    local sprites = names.sprites(assets.sprites or {})
    local sounds: { [string]: number } = assets.sounds or {}
    names.unique("assets.toml: sounds", sounds, nil, function(earlier: string, later: string, n: number): string
        return string.format("assets.toml: sounds %s and %s are both 0x%03x", later, earlier, n)
    end)
    names.unique("assets.toml: backgrounds", assets.backgrounds or {})
    names.unique("assets.toml: banners", assets.banners or {})
    names.unique("assets.toml: mugshots", assets.mugshots or {})
    local jp = text.jp or {}
    local jp_glyphs: { string } = jp.glyphs or text.glyphs or {}
    local jp_dialogue: { string } = jp.dialogue_glyphs or text.dialogue_glyphs or {}
    if #jp_glyphs > text.first_control then
        error(
            string.format("text.toml: more glyphs than the bytes below first_control (0x%02x)", text.first_control),
            0
        )
    end
    local chip_keys: { [number]: string } = {}
    for _, key in names.sorted(chips) do
        chip_keys[chips[key].id] = key
    end
    return {
        sprites = sprites,
        songs = names.by_number(sounds),
        backgrounds = names.by_number(assets.backgrounds or {}),
        banners = names.by_number(assets.banners or {}),
        mugshots = names.by_number(assets.mugshots or {}),
        chips = chip_keys,
        navis = navis.keys(),
        glyphs = jp_glyphs,
        dialogue_glyphs = jp_dialogue,
    }
end
