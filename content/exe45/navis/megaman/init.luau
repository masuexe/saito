--!strict
-- EXE4.5 MegaMan (RockMan, navi 0 in BR4J): battle sprite 00-00, base HP 800 (0x320),
-- move lag 4, Controller-3 weapons (Buster, Charged Shot, Guard).

local buster = require("@self/weapons/buster")
local charged_shot = require("@self/weapons/charged_shot")
local megaman_portrait_sprite = asset.sprite("megaman-portrait")
local megaman_sprite = asset.sprite("megaman")

local navi: NaviDef = {
    sprite = megaman_sprite,
    element = "null",
    buster_bonus = 0,
    move_lag = { 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4 },
    banners = { win = asset.banner("megaman-deleted"), lose = asset.banner("megaman-deleted") },
    run_message = {
        portrait = megaman_portrait_sprite,
    },
    weapons = { buster = buster.weapon, charge_shot = charged_shot.weapon },
    mugshot = asset.mugshot("megaman"),
    fresh = { hp = 800, mega_level = 5, giga_level = 1 },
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
