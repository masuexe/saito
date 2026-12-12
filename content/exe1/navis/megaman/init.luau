--!strict
-- EXE1 MegaMan navi definition (changes form across Base, HeatArmor, AquaArmor, WoodArmor).

local buster = require("@self/weapons/buster")
local charged_shot = require("@self/weapons/charged_shot")
local pa = require("../lib/pa")

local MEGAMAN = asset.sprite("megaman")
local PORTRAIT_LAN = asset.sprite("portrait-lan")

local navi: NaviDef = {
    sprite = MEGAMAN,
    idle = pa.idle,
    element = "null",
    buster_bonus = 1,
    move_lag = { 4, 4, 4, 4 },
    banners = {
        win = asset.banner("enemy-deleted"),
        lose = asset.banner("megaman-deleted"),
    },
    merge_height = 0,
    run_message = {
        portrait = PORTRAIT_LAN,
    },
    weapons = {
        buster = buster.weapon,
        charge_shot = charged_shot.weapon,
    },
    fresh = {
        hp = 1000,
        mega_level = 5,
        giga_level = 0,
    },
    switch_hp = { 1000, 1000 },
    forms = {
        default = { form_list = {} },
    },
    identity = new.identity {
        class = "player",
        changes_form = true,
        held_offset = { 0, 0 },
        version = 0,
        actor_type = "player",
        ai_index = 0,
        aura_anim = 0,
        chip_icons_at = { 0, -55 },
        status_mark = { 0, 40 },
        ice = "medium",
        overlay_hooks = { "death", "refresh", "flinch", "drag" },
        attach_points = {
            { 0, 0 },
            { 0, 0 },
            { 0, 0 },
            { 0, 0 },
            { 0, 0 },
            { 0, 0 },
            { 0, 0 },
            { 0, 0 },
            { 0, 0 },
            { 0, 0 },
        },
    },
}

return {
    megaman = navi,
}
