--!strict
-- EXE1's Japanese lettering from `AREJ` (`ROCKMAN_EXE`).

local hud = require("./hud")
local custom = require("./custom")

local lettering = {}

lettering.LANGUAGE = "ja"

local function same_banner(a: BannerLayout, b: BannerLayout): boolean
    return a.x == b.x and a.y == b.y and a.kind == b.kind and a.glyphs == b.glyphs
end

function lettering.hud(set: Set, base: Hud, names: AssetNames): HudLettering
    local rom = set.AREJ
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
    local rom = set.AREJ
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
