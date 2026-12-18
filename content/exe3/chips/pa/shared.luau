--!strict
-- Shared assets, regions, and helpers for EXE3 Program Advances.

local anims = require("../../lib/anims")
local api = require("../../rules/api")
local attachment = require("../../objects/attachment")
local barriers = require("../../lib/barriers")
local bullet = require("../../objects/bullet")
local collision = require("../../rules/collision")
local dimming_chips = require("@exelib/dimming")
local hitbox = require("../../lib/hitbox")
local looks = require("@exelib/looks")
local navi_helpers = require("../navis/helpers")
local panels = require("@exelib/panels")
local poison_statue = require("../poison/statue")
local regions = require("@exelib/regions")
local shuriken = require("../../objects/shuriken")
local sparks = require("../../lib/sparks")
local spreader_lib = require("../spreader/spreader")
local swords = require("../../lib/swords")
local zeta = require("../../lib/zeta")

local STEP_REQUIRE, STEP_FORBID = 0x00010000, 0x38000000
local SWORD_HIT = { hits = collision.hits_navis, is = collision.slash }
local PA_CODES = { "A", "B", "C", "D", "E", "*" }

local SPR = {
    megaman = asset.sprite("megaman"), -- 00-00
    gutsman = asset.sprite("gutsman"), -- 08-08
    protoman = asset.sprite("protoman"), -- 08-09
    bowlman = asset.sprite("bowlman"), -- 08-0E
    bass = asset.sprite("bass"), -- 08-12
    shield = asset.sprite("reflector-shield"), -- 0c-03
    sword_slash = asset.sprite("sword-slash"), -- 0c-0c
    big_slash = asset.sprite("big-slash"), -- 0c-0d
    spreader_flash = asset.sprite("spreader-flash"), -- 0c-1c
    hyper_rat = asset.sprite("hyper-rat"), -- 0c-1f
    cross_slash = asset.sprite("nobeam"), -- 0c-35
    timebom_plus = asset.sprite("fan-alt"), -- 0c-39
    metagel = asset.sprite("metagel-obj"), -- 04-1c
    bowl_ball = asset.sprite("mistman"), -- 10-44
    bass_vanish = asset.sprite("bass-vanish"), -- 10-54
    bass_vanish_beam = asset.sprite("bass-vanish-beam"), -- 10-55
    shield_look = attachment.look { sprite = asset.sprite("reflector-shield"), palette = 0 },
}

local FX = {
    big_slash = new.effect { sprite = SPR.big_slash, anim = 0, palette = 0, steps = 15 },
    wide_slash = new.effect { sprite = SPR.sword_slash, anim = 0, palette = 0, steps = 15 },
    hero_slash = new.effect { sprite = SPR.sword_slash, anim = 4, palette = 2, steps = 15 },
    cross_slash = new.effect { sprite = SPR.cross_slash, anim = 0, palette = 0, steps = 15 },
    spreader_flash = new.effect { sprite = SPR.spreader_flash, anim = 1, palette = 0, steps = 7 },
    hburst_puff = new.effect { sprite = asset.sprite("puff"), anim = 1, palette = 0, steps = 8 },
    blast = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 27 },
    burst = new.effect { sprite = asset.sprite("burst"), anim = 0, palette = 0, steps = 19 },
    impact = new.effect { sprite = asset.sprite("impact"), anim = 0, palette = 0, steps = 18 },
    puff = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 },
    heat_blast = new.effect { sprite = asset.sprite("heat-blast"), anim = 0, palette = 0, steps = 36 },
    bubble_splash = new.effect { sprite = asset.sprite("bubble-splash"), anim = 0, palette = 0, steps = 26 },
    ground_crack = new.effect { sprite = asset.sprite("ground-crack"), anim = 0, palette = 0, steps = 22 },
    step_depart = new.effect { sprite = asset.sprite("immobilized"), anim = 2, palette = 0, steps = 4 },
    step_arrive = new.effect { sprite = asset.sprite("immobilized"), anim = 3, palette = 0, steps = 4 },
    vanish_flash = new.effect { sprite = asset.sprite("immobilized"), anim = 0, palette = 0, steps = 4 },
    shield_fade = new.effect { sprite = SPR.shield, anim = 7, palette = 0, steps = 7 },
    -- Simple effect rows 0x46..0x48. The high halfword is a lifetime, not altitude.
    charge_start = new.effect { sprite = asset.sprite("charge-glow"), anim = 0, palette = 0, steps = 20 },
    charge_mid = new.effect { sprite = asset.sprite("charge-glow"), anim = 1, palette = 0, steps = 20 },
    charge_full = new.effect { sprite = asset.sprite("charge-glow"), anim = 2, palette = 0, steps = 20 },
    master_charge = new.effect { sprite = asset.sprite("charge-glow"), anim = 2, palette = 0, steps = 60 },
}

local SFX = {
    buster = asset.sound("buster-shot"), -- 0x6E
    sword = asset.sound("sword-swing"), -- 0x75
    blast = asset.sound("hit-bomb"), -- 0x76
    spreader = asset.sound("spreader"), -- 0x7D
    timebomb_tick = asset.sound("timebomb-tick"), -- 0x8A
    timebomb_last = asset.sound("timebomb-last"), -- 0x8B
    shield = asset.sound("shield"), -- 0x8C
    appear = asset.sound("appear"), -- 0x92
    fade = asset.sound("fade"), -- 0x93
    burst = asset.sound("burst"), -- 0x94
    heat_blast = asset.sound("heat-blast"), -- 0xA9
    bubble = asset.sound("bubble"), -- 0xAC
    freeze = asset.sound("freeze"), -- 0xAE
    zapring = asset.sound("zapring"), -- 0xB0
    charge = asset.sound("buster-charge"), -- 0xB5
    flash = asset.sound("flashman-flash"), -- 0xC5
    vanish = asset.sound("vanish-beam"), -- 0xD3
    big_sword = asset.sound("big-sword-swing"), -- 0xD6
    quake = asset.sound("quake"), -- 0xD8
    metagel_fall = asset.sound("metagel-fall"), -- 0xDA
    bass_burst = asset.sound("bass-burst"), -- 0xE0
    mstrstyl_finish = asset.sound("mstrstyl-finish"), -- 0xE6
    bonus = asset.sound("damage-bonus"), -- 0xED
    antiswrd = asset.sound("antiswrd-counter"), -- 0x109
    bite = asset.sound("crsshld-bite"), -- 0x111
    guard = asset.sound("guard"), -- 0x112
}

local VANISHING_WORLD_OFFSETS: { { number } } = {
    { 1, 0 },
    { 2, -1 },
    { 2, 0 },
    { 2, 1 },
    { 3, -1 },
    { 3, 0 },
    { 3, 1 },
    { 4, 0 },
}

local VANISHING_WORLD_REGION = new.region {
    panels = VANISHING_WORLD_OFFSETS,
}

local function dim_hitbox(owner: Object, spec: HitboxSpec)
    hitbox.dim(owner, spec)
end

local function dim_spawn(kind: Kind, user: Object, spec: DimmingChipSpec, side_only: boolean?): Object?
    local o = dimming_chips.spawn(kind, user, spec, side_only)
    if o and spec.bonus ~= 0 then
        o:set_damage_word(dimming_chips.damage_plus(o, spec.bonus))
    end
    return o
end

local function enemy_target(side: number): (number, number)
    local opp = battle.player(bit32.bxor(side, 1))
    if opp and not opp:status("dead") then
        return opp.panel_x, opp.panel_y
    end
    local actors = battle.alive_actors(bit32.bxor(side, 1))
    if #actors > 0 then
        return actors[1].panel_x, actors[1].panel_y
    end
    return if side == 0 then 5 else 2, 2
end

local function random_enemy_free_panel(side: number): (number?, number?)
    local opp_side = bit32.bxor(side, 1)
    local list: { number } = {}
    for y = 1, 3 do
        for x = 1, 6 do
            local p = field.panel(x, y)
            if p and p.alliance == opp_side and field.check(x, y, panels.SOLID, panels.OCCUPIED) then
                table.insert(list, bit32.bor(x, bit32.lshift(y, 4)))
            end
        end
    end
    if #list == 0 then
        return nil, nil
    end
    local pick = list[(battle.rng_positive() % #list) + 1]
    return bit32.band(pick, 7), bit32.rshift(pick, 4)
end


return {
    anims = anims,
    api = api,
    attachment = attachment,
    barriers = barriers,
    bullet = bullet,
    collision = collision,
    dimming_chips = dimming_chips,
    hitbox = hitbox,
    looks = looks,
    navi_helpers = navi_helpers,
    panels = panels,
    poison_statue = poison_statue,
    regions = regions,
    shuriken = shuriken,
    sparks = sparks,
    spreader_lib = spreader_lib,
    swords = swords,
    zeta = zeta,
    STEP_REQUIRE = STEP_REQUIRE,
    STEP_FORBID = STEP_FORBID,
    SWORD_HIT = SWORD_HIT,
    PA_CODES = PA_CODES,
    SPR = SPR,
    FX = FX,
    SFX = SFX,
    VANISHING_WORLD_OFFSETS = VANISHING_WORLD_OFFSETS,
    VANISHING_WORLD_REGION = VANISHING_WORLD_REGION,
    dim_hitbox = dim_hitbox,
    dim_spawn = dim_spawn,
    enemy_target = enemy_target,
    random_enemy_free_panel = random_enemy_free_panel,
}
