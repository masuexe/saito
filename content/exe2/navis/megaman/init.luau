--!strict
-- EXE2's MegaMan (`00-00` `megaman`, Normal + 5 Style Change forms including HubStyle):
--   - Warp movement: 4f warp-out (`anim 5`) + 4f warp-in (`anim 4`) + `0f` post-move lag (`move_lag = 0`)!
--   - Base folder Navi limit: `mega_level = 5, giga_level = 5` (`8` in Team Style & HubStyle).

local buster = require("@self/weapons/buster")
local charged_shot = require("@self/weapons/charged_shot")
local styles = require("@self/forms/styles")
local zeta = require("../lib/zeta")

local megaman_portrait_sprite = asset.sprite("portrait-megaman")
local megaman_sprite = asset.sprite("megaman")

local navi: NaviDef = {
    sprite = megaman_sprite,
    element = "null",
    buster_bonus = 0,
    move_lag = { 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 },
    idle = zeta.idle,
    banners = { win = asset.banner("megaman-deleted"), lose = asset.banner("megaman-deleted") },
    run_message = {
        portrait = megaman_portrait_sprite,
    },
    weapons = { buster = buster.weapon, charge_shot = charged_shot.weapon },
    fresh = { hp = 100, mega_level = 5, giga_level = 5 },
    forms = {
        styles = {
            form_list = {
                styles.guts,
                styles.custom,
                styles.team,
                styles.shield,
                styles.hub,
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
        status_mark = { 0, 40 },
    },
}

return { megaman = navi }
