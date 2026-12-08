--!strict
-- Shared assets, helpers, and constants for EXE2 Program Advances.

local anims = require("../../lib/anims")
local api = require("../../rules/api")
local attachment = require("../../objects/attachment")
local collision = require("../../rules/collision")
local dimming_chips = require("@exelib/dimming")
local hitbox = require("../../lib/hitbox")
local looks = require("@exelib/looks")
local navi_helpers = require("../navis/helpers")
local panels = require("@exelib/panels")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")
local statuses = require("../../rules/status")
local styles = require("../../rules/styles")
local swords = require("../../lib/swords")
local zeta = require("../../lib/zeta")

local DRAIN_ELEMENT = 5
local DRAIN_DAMAGE = 1
local DRAIN_COUNTER = 0x81

local PA_CODES: { string } = {}
local SWORD_HIT = { hits = collision.hits_navis, is = collision.slash }

local SPR = {
    megaman = asset.sprite("megaman"),
    shadoman = asset.sprite("shadoman"),
    gospel = asset.sprite("gospel"),
    gospel_breath = asset.sprite("gospel-breath"),
    gutsman = asset.sprite("gutsman"),
    protoman = asset.sprite("protoman"),
    bass = asset.sprite("bass"),
    darkness_pillar = asset.sprite("darkness-pillar"),
    gateman = asset.sprite("gateman"),
    roll = asset.sprite("roll"),
    bigheart = asset.sprite("bigheart"),
    sword = asset.sprite("sword"),
    lifeswrd_slash = asset.sprite("lifeswrd-slash"),
    fist_arm = asset.sprite("ratton-arm"),
    arrows_bow = asset.sprite("arrows-bow"),
    hvystamp_boot = asset.sprite("hvystamp-boot"),
    spreader_muzzle = asset.sprite("spreader-muzzle"),
    spreader_burst_fx = asset.sprite("spreader-burst-fx"),
    treebom_seed = asset.sprite("ultrabmb"),
    pharaohman = asset.sprite("pharaohman"),
    timebomb_plus = asset.sprite("timebomb-plus"),
    crsshld = asset.sprite("crsshld"),
    explosion = asset.sprite("explosion"),
    napalm_explosion = asset.sprite("napalm-explosion"),
    puff = asset.sprite("small-puff"),
    charge_glow = asset.sprite("charge-glow"),
    hit_spark = asset.sprite("hit-spark"),
    shadow_shuriken = asset.sprite("shadow-shuriken"),
    gtsshoot_trail = asset.sprite("gtsshoot-trail"),
    heal = asset.sprite("heal"),
    dash = asset.sprite("dash"),
    gater_1 = asset.sprite("gater-1"),
    gater_2 = asset.sprite("gater-2"),
    gater_3 = asset.sprite("gater-3"),
    gater_4 = asset.sprite("gater-4"),
    gater_5 = asset.sprite("gater-5"),
    gater_6 = asset.sprite("gater-6"),
    gater_7 = asset.sprite("gater-7"),
}

local LOOKS = {
    punch_arm = attachment.look { sprite = SPR.fist_arm, anim = 0, palette = 0 },
    arrows_windup = attachment.look { sprite = SPR.arrows_bow, anim = 0, palette = 0 },
    arrows_fire = attachment.look { sprite = SPR.arrows_bow, anim = 1, palette = 0 },
    arrows_end = attachment.look { sprite = SPR.arrows_bow, anim = 2, palette = 0 },
    hvystamp_boot = attachment.look { sprite = SPR.hvystamp_boot, anim = 0, palette = 0 },
    crsshld = attachment.look { sprite = SPR.crsshld, anim = 0, palette = 0 },
    crsshld_end = attachment.look { sprite = SPR.crsshld, anim = 2, palette = 0 },
}

local FX = {
    blast = new.effect { sprite = SPR.explosion, anim = 0, palette = 0, steps = 29 },
    ultrabmb_ring = new.effect { sprite = SPR.explosion, anim = 1, palette = 0, steps = 8 },
    napalm_blast = new.effect { sprite = SPR.napalm_explosion, anim = 0, palette = 0, steps = 19 },
    puff = new.effect { sprite = SPR.puff, anim = 1, palette = 0, steps = 16 },
    warp = new.effect { sprite = SPR.puff, anim = 0, palette = 0, steps = 16 },
    spreader_muzzle = new.effect { sprite = SPR.spreader_muzzle, anim = 0, palette = 0, steps = 7 },
    burst_wave = new.effect { sprite = SPR.spreader_burst_fx, anim = 2, palette = 0, steps = 7 },
    burst_spark = new.effect { sprite = SPR.spreader_burst_fx, anim = 1, palette = 0, steps = 12 },
    break_spark = new.effect { sprite = SPR.hit_spark, anim = 8, palette = 0, steps = 5 },
    gater_blast = new.effect { sprite = SPR.hit_spark, anim = 8, palette = 0, steps = 5 },
    life_slash = new.effect { sprite = SPR.lifeswrd_slash, anim = 0, palette = 0, steps = 15 },
    hero_slash = new.effect { sprite = SPR.dash, anim = 0, palette = 0, steps = 15 },
    shuriken = new.effect { sprite = SPR.shadow_shuriken, anim = 0, palette = 0, steps = 15 },
    countdown_3 = new.effect { sprite = SPR.charge_glow, anim = 0, palette = 0, steps = 20 },
    countdown_2 = new.effect { sprite = SPR.charge_glow, anim = 1, palette = 0, steps = 20 },
    countdown_1 = new.effect { sprite = SPR.charge_glow, anim = 2, palette = 0, steps = 20 },
    countdown_bass_3 = new.effect { sprite = SPR.charge_glow, anim = 0, palette = 0, steps = 12 },
    countdown_bass_2 = new.effect { sprite = SPR.charge_glow, anim = 1, palette = 0, steps = 12 },
    countdown_bass_1 = new.effect { sprite = SPR.charge_glow, anim = 2, palette = 0, steps = 12 },
    darkness_pillar = new.effect { sprite = SPR.darkness_pillar, anim = 0, palette = 0, steps = 12 },
    heal = new.effect { sprite = SPR.heal, anim = 0, palette = 0, steps = 16 },
}

local SFX = {
    buster = asset.sound("buster-shot"), -- 0x6E
    recover = asset.sound("sfx-recover"), -- 0x72
    appear = asset.sound("appear"), -- 0x92
    navi_appear = asset.sound("navi-appear"), -- 0xDE
    cannon = asset.sound("cannon"), -- 0x74
    sword = asset.sound("sword-swing"), -- 0x75
    blast = asset.sound("hit-bomb"), -- 0x76
    throw = asset.sound("minibomb-throw"), -- 0x77
    crack = asset.sound("panel-crack"), -- 0x7B
    spreader = asset.sound("spreader"), -- 0x7D
    prism_land = asset.sound("prism-land"), -- 0x7E
    charge_shot = asset.sound("charge-shot"), -- 0x7F
    heat_pillar = asset.sound("heat-pillar"), -- 0x80
    flame = asset.sound("flamethrower"), -- 0x82
    tick = asset.sound("timebomb-tick"), -- 0x8A
    tick_last = asset.sound("timebomb-last"), -- 0x8B
    shield = asset.sound("shield"), -- 0x8C
    invisible = asset.sound("invisible"), -- 0x91
    fade = asset.sound("fade"), -- 0x93
    burst = asset.sound("burst"), -- 0x94
    warp = asset.sound("warp"), -- 0xA8
    buster_charge = asset.sound("buster-charge"), -- 0xB5
    shuriken_throw = asset.sound("shuriken-throw"), -- 0xB7
    pa_roll = asset.sound("pa-roll"), -- 0xCA
    big_sword = asset.sound("big-sword-swing"), -- 0xD6
    bass_swoop = asset.sound("bass-swoop"), -- 0xE1
    big_blast = asset.sound("big-explosion"), -- 0xED
    curse_bite = asset.sound("curse-bite"), -- 0x111
    gater_open = asset.sound("aura-strip"), -- 0x113 (`0x080A1D2A` GateMan chest gate open)
    bass_countdown = asset.sound("bass-countdown"), -- 0x12B
}

local function megaman_style_palette(side: number): number
    local p = battle.player(side)
    if p then
        return styles.navi_palette(side, p) or 0
    end
    return 0
end

local function dim_spawn(kind: Kind, user: Object, spec: DimmingChipSpec, side_only: boolean?): Object?
    local o = dimming_chips.spawn(kind, user, spec, side_only)
    if o and spec.bonus ~= 0 then
        o:set_damage_word(dimming_chips.damage_plus(o, spec.bonus))
    end
    return o
end

local function random_enemy_panel(side: number): (number?, number?)
    local opp_side = bit32.bxor(side, 1)
    local list: { number } = {}
    for y = 1, 3 do
        for x = 1, 6 do
            local p = field.panel(x, y)
            if p and p.alliance == opp_side then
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

-- AE2E `0x08008B8C` (`FindFrontmostEnemyFreeColumnPanels`): front-to-back scan of opponent columns.
local function frontmost_enemy_free_panel(side: number): (number?, number?)
    local opp_side = bit32.bxor(side, 1)
    local start_x, end_x, step_x = if side == 0 then 1 else 6, if side == 0 then 6 else 1, if side == 0 then 1 else -1
    local x = start_x
    while (step_x > 0 and x <= end_x) or (step_x < 0 and x >= end_x) do
        local rows: { number } = {}
        for y = 1, 3 do
            local p = field.panel(x, y)
            if p and p.alliance == opp_side and field.check(x, y, panels.SOLID, panels.OCCUPIED) then
                table.insert(rows, y)
            end
        end
        if #rows > 0 then
            return x, rows[(battle.rng_positive() % #rows) + 1]
        end
        x += step_x
    end
    return nil, nil
end

-- AE2E `0x080BBE7C`: rising `"14-01"` `anim 1` puff (`pal 0` smoke / `pal 1` poison mist, `vz = +2 px/f`, `16`f).
type RisingPuffState = { pal: number }

local RISING_PUFF_KIND = new.kind {
    id = "pa/rising-puff",
    pool = "effect",
    state = { pal = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.puff)
            sp.shadow = "with_sprite"
            sp.palette = (me.state :: RisingPuffState).pal
            me.anim, me.anim_loaded = 1, 0xFF
            me.timer = 16
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.dimmed() then
                return
            end
            local p = me.pos
            me.pos = Vec3.new(p.x, p.y, int.i32(p.z + 0x02_0000))
            me.timer -= 1
            if me.timer <= 0 then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function spawn_rising_puff(pos: Vec3, pal: number)
    local o = battle.spawn(RISING_PUFF_KIND, pos)
    if o then
        local os = o.state :: RisingPuffState
        os.pal = pal
    end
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

local function push_target_one_panel(attacker: Object, tx: number, ty: number)
    local opp_side = bit32.bxor(attacker.alliance, 1)
    for _, opp in battle.alive_actors(opp_side) do
        if
            opp.panel_x == tx
            and opp.panel_y == ty
            and not opp:status("dead")
            and not opp:status("super_armor")
            and opp:can_move()
        then
            local nx = opp.panel_x + attacker.facing
            if field.valid(nx, ty) then
                local p = field.panel(nx, ty)
                if p and p.alliance == opp.alliance and field.check(nx, ty, panels.SOLID, panels.OCCUPIED) then
                    opp.panel_x = nx
                    opp.future_panel_x, opp.future_panel_y = nx, ty
                    opp:set_coordinates_from_panel()
                    if opp.has_collision then
                        opp.collision.panel_x, opp.collision.panel_y = nx, ty
                    end
                end
            end
        end
    end
end


return {
    anims = anims,
    api = api,
    attachment = attachment,
    collision = collision,
    dimming_chips = dimming_chips,
    hitbox = hitbox,
    looks = looks,
    navi_helpers = navi_helpers,
    panels = panels,
    regions = regions,
    sparks = sparks,
    statuses = statuses,
    styles = styles,
    swords = swords,
    zeta = zeta,
    DRAIN_ELEMENT = DRAIN_ELEMENT,
    DRAIN_DAMAGE = DRAIN_DAMAGE,
    DRAIN_COUNTER = DRAIN_COUNTER,
    PA_CODES = PA_CODES,
    SWORD_HIT = SWORD_HIT,
    SPR = SPR,
    LOOKS = LOOKS,
    FX = FX,
    SFX = SFX,
    megaman_style_palette = megaman_style_palette,
    dim_spawn = dim_spawn,
    random_enemy_panel = random_enemy_panel,
    frontmost_enemy_free_panel = frontmost_enemy_free_panel,
    spawn_rising_puff = spawn_rising_puff,
    random_enemy_free_panel = random_enemy_free_panel,
    push_target_one_panel = push_target_one_panel,
}
