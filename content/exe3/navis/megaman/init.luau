--!strict
-- EXE3's MegaMan (Battle sprite 04-00, Normal + 7 Style Change forms).

local api = require("../rules/api")
local buster = require("@self/weapons/buster")
local charged_shot = require("@self/weapons/charged_shot")
local styles = require("@self/forms/styles")
local zeta = require("../lib/zeta")
local megaman_portrait_sprite = asset.sprite("portrait-megaman")
local megaman_sprite = asset.sprite("megaman")

-- MegaMan idle hook (A6BE 0x080B0C54..0x080B0C68 -> 0x080B46B4 -> 0x080B4750 / 0x080B4772):
-- - BustrMAX inherent bug (`auto_chip`, NaviStat 0x1E = 1) forces A-button chip use every
--   controllable idle tick when chips are enabled (post-intro, chip lockout == 0), feeding
--   either active Zeta PA rapid-fire or the top chip in hand.
local function idle(navi: Object)
    local stats = battle.navi(navi.alliance)
    local auto_chip = stats.auto_chip and navi:chips_enabled()
    local s = api.state(navi.alliance)
    if stats.pa_ticks > 0 then
        if navi:pressed("a") or auto_chip then
            zeta.fire_now(navi, s.zeta_chip, s.zeta_canon_tier, 0)
        end
        return
    end
    if auto_chip and navi:next_chip() ~= nil then
        navi:set_request("chip", true)
    end
end

local navi: NaviDef = {
    sprite = megaman_sprite,
    element = "null",
    buster_bonus = 0,
    move_lag = { 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4 },
    idle = idle,
    banners = { win = asset.banner("megaman-deleted"), lose = asset.banner("megaman-deleted") },
    run_message = {
        portrait = megaman_portrait_sprite,
    },
    weapons = { buster = buster.weapon, charge_shot = charged_shot.weapon },
    fresh = { hp = 100, mega_level = 5, giga_level = 1 },
    forms = {
        styles = {
            form_list = {
                styles.guts,
                styles.custom,
                styles.team,
                styles.shield,
                styles.ground,
                styles.shadow,
                styles.bug,
            },
        },
    },
    identity = new.identity {
        class = "player",
        version = 0,
        actor_type = "player",
        ai_index = 0,
        aura_anim = 0,
        chip_icons_at = { 0, -55 },
        status_mark = { 8, 50 },
    },
}

return { megaman = navi }
