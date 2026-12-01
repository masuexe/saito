--!strict
-- EXE2's Japanese lettering from `AE2J` (`ROCKMAN_EXE2`).
-- Extracts the Japanese 8x16 HUD font, 8x16 tiled dialogue font (including 0xE5/0xE6 kanji), HUD text lines, battle
-- banners that differ from English, Japanese "選択中…" waiting label, and Japanese Custom Screen OK / OK_PICKED / ADD
-- preview pictures (`ChipTable[0x130..0x132]`).

local hud = require("./hud")
local custom = require("./custom")

local lettering = {}

lettering.LANGUAGE = "ja"

local function same_number_at(a: { number }?, b: { number }?): boolean
    if a == nil and b == nil then
        return true
    end
    return a ~= nil and b ~= nil and a[1] == b[1] and a[2] == b[2]
end

local function same_banner(a: BannerLayout, b: BannerLayout): boolean
    return a.x == b.x and a.y == b.y and a.kind == b.kind and a.glyphs == b.glyphs and same_number_at(a.number_at, b.number_at)
end

function lettering.hud(set: Set, base: Hud, names: AssetNames): HudLettering
    local rom = set.AE2J
    local languages: { [string]: { glyphs: { string }?, dialogue_glyphs: { string }? } } = names.language_glyphs or {}
    local glyphs = languages[lettering.LANGUAGE]
    local cell: { string } = if glyphs and glyphs.glyphs then glyphs.glyphs else {}
    local dialogue: { string } = if glyphs and glyphs.dialogue_glyphs then glyphs.dialogue_glyphs else {}
    local font, font_chars = hud.font(rom, cell, dialogue)
    local dialogue_font = hud.dialogue_font(rom, cell, dialogue)
    local texts = hud.texts(font_chars)
    local waiting, waiting_palette = hud.waiting(rom)
    local own_banners = base.banners or {}
    local banners: { [number]: BannerLayout, n: number } = { n = #own_banners }
    for i, own in own_banners do
        local b = hud.banner(rom, i - 1)
        if not same_banner(b, own) then
            banners[i - 1] = b
        end
    end
    return {
        font = font,
        font_chars = font_chars,
        dialogue_font = dialogue_font,
        texts = texts,
        banners = banners,
        banner_palette = base.banner_palette,
        waiting = waiting,
        waiting_palette = waiting_palette,
        gauge_tiles = base.gauge_tiles,
    }
end

function lettering.custom(set: Set, _base: CustomScreen): CustomLettering
    -- EXE2's OK / OK_PICKED / ADD chip-window pictures contain localized English/Japanese text (`ChipTable[0x130..0x132]`).
    local rom = set.AE2J
    local ok = custom.picture(rom, custom.OK)
    local ok_picked = custom.picture(rom, custom.OK_PICKED)
    local add_pic = custom.picture(rom, custom.ADD_PICTURE)
    return {
        pictures = { ok = ok, ok_picked = ok_picked },
        buttons = {
            { name = custom.ADD_BUTTON, value = { picture = add_pic } },
        },
    }
end

return lettering
