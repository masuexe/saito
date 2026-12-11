--!strict
-- EXE2 Shared Navi Summon Controller & Helpers (`content/exe2/chips/navis/helpers.luau`).
-- Verified against `AE2E` (`bn2.gba`) `0x08006BD0`, `0x08006BEC`, `0x080C8348`, `0x080844F0`.

local collision = require("../../rules/collision")
local common_visual = require("@exelib/barriers/visual")
local dimming_chips = require("@exelib/dimming")
local hitbox = require("../../lib/hitbox")
local looks = require("@exelib/looks")
local navi_ctrl = require("@exelib/navi_chips/controller")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")
local panels = require("@exelib/panels")

local helpers = {}

local DIM, ANTI_NAVI, NAME, PRE_WAIT, APPEAR, EFFECT, LEAVE, POST_WAIT, UNDIM = 0x0, 0x4, 0x8, 0xC, 0x10, 0x14, 0x18, 0x1C, 0x20

helpers.SOLID_PANEL = panels.SOLID
helpers.OCCUPIED_PANEL = panels.OCCUPIED
helpers.OBSTACLE_BITS = 0x30800080

helpers.SPR = {
    megaman = asset.sprite("megaman"),
    roll = asset.sprite("roll"),
    roll_heart = asset.sprite("roll-heart"),
    bigheart = asset.sprite("bigheart"),
    gutsman = asset.sprite("gutsman"),
    shockwave = asset.sprite("shockwave"),
    protoman = asset.sprite("protoman"),
    dash = asset.sprite("dash"),
    airman = asset.sprite("airman"),
    airman_tornado = asset.sprite("airman-tornado"),
    quickman = asset.sprite("quickman"),
    quick_boomerang = asset.sprite("quick-boomerang"),
    cutman = asset.sprite("cutman"),
    shadoman = asset.sprite("shadoman"),
    shadow_shuriken = asset.sprite("shadow-shuriken"),
    knightman = asset.sprite("knightman"),
    knight_ball = asset.sprite("gater-4"),
    magnetman = asset.sprite("magnetman"),
    freezeman = asset.sprite("freezeman"),
    freeze_icicle = asset.sprite("freeze-icicle"),
    freeze_aura = asset.sprite("freeze-aura"),
    heatman = asset.sprite("heatman"),
    heatman_back = asset.sprite("heatman-back"),
    heatman_pillar = asset.sprite("heatman-pillar"),
    toadman = asset.sprite("toadman"),
    toadman_lilypad = asset.sprite("toadman-lilypad"),
    toadman_note = asset.sprite("toadman-note"),
    thunderman = asset.sprite("thunderman"),
    thunderman_cloud = asset.sprite("thunderman-cloud"),
    thunderman_bolt = asset.sprite("thunderman-bolt"),
    snakeman = asset.sprite("snakeman"),
    snakeman_pot = asset.sprite("snakeman-pot"),
    snakeman_snake = asset.sprite("snakeman-snake"),
    gateman = asset.sprite("gateman"),
    gateman_soldier = asset.sprite("gater-1"),
    gateman_portal = asset.sprite("gateman-portal"),
    planetman = asset.sprite("planetman"),
    planetman_planet = asset.sprite("planetman-planet"),
    napalmman = asset.sprite("napalmman"),
    napalm_shell = asset.sprite("napalm-shell"),
    napalm_explosion = asset.sprite("napalm-explosion"),
    pharaohman = asset.sprite("pharaohman"),
    pharaoh_coffin = asset.sprite("pharaoh-coffin"),
    pharaoh_laser = asset.sprite("pharaoh-laser"),
    pharaoh_ratton = asset.sprite("pharaoh-ratton"),
    cube = asset.sprite("cube"),
    bass = asset.sprite("bass"),
    bass_cape = asset.sprite("bass-cape"),
    bass_charge = asset.sprite("bass-charge"),
    bass_explosion = asset.sprite("bass-explosion"),
    gospel = asset.sprite("gospel"),
    gospel_body_1 = asset.sprite("gospel-body-1"),
    gospel_body_2 = asset.sprite("gospel-body-2"),
    gospel_body_3 = asset.sprite("gospel-body-3"),
    gospel_breath = asset.sprite("gospel-breath"),
    warp_beam = asset.sprite("navi-warp-beam"),
    sword = asset.sprite("sword"),
    explosion = asset.sprite("explosion"),
    puff = asset.sprite("small-puff"),
    heal = asset.sprite("heal"),
    paralyze = asset.sprite("hit-spark"),
    tornado = asset.sprite("tornado"),
    flame = asset.sprite("flamethrower"),
    bubble = asset.sprite("bubble-status"),
    hit_spark = asset.sprite("hit-spark"),
}

helpers.FX = {
    blast = new.effect { sprite = helpers.SPR.explosion, anim = 0, palette = 0, steps = 29 },
    napalm_blast = new.effect { sprite = helpers.SPR.napalm_explosion, anim = 0, palette = 0, steps = 19 },
    puff = new.effect { sprite = helpers.SPR.puff, anim = 1, palette = 0, steps = 16 },
    small_puff = new.effect { sprite = helpers.SPR.puff, anim = 0, palette = 0, steps = 16 },
    warp = new.effect { sprite = helpers.SPR.warp_beam, anim = 0, palette = 0, steps = 4 },
    warp_out = new.effect { sprite = helpers.SPR.warp_beam, anim = 1, palette = 0, steps = 8 },
    splash = new.effect { sprite = helpers.SPR.warp_beam, anim = 4, palette = 0, steps = 4 },
    planet_in = new.effect { sprite = helpers.SPR.warp_beam, anim = 5, palette = 0, steps = 4 },
    heal = new.effect { sprite = helpers.SPR.heal, anim = 0, palette = 0, steps = 16 },
    slash = new.effect { sprite = helpers.SPR.dash, anim = 0, palette = 0, steps = 15 },
    elec = new.effect { sprite = helpers.SPR.paralyze, anim = 6, palette = 0, steps = 17 },
    aqua = new.effect { sprite = helpers.SPR.bubble, anim = 0, palette = 0, steps = 16 },
    wind = new.effect { sprite = helpers.SPR.tornado, anim = 0, palette = 0, steps = 16 },
    flame = new.effect { sprite = helpers.SPR.flame, anim = 0, palette = 0, steps = 16 },
    guts_wave = new.effect { sprite = helpers.SPR.shockwave, anim = 1, palette = 0, steps = 21 },
    thunder_bolt = new.effect { sprite = helpers.SPR.thunderman_bolt, anim = 0, palette = 0, steps = 8 },
    freeze_aura = new.effect { sprite = helpers.SPR.freeze_aura, anim = 0, palette = 0, steps = 16 },
    lock_on = new.effect { sprite = helpers.SPR.hit_spark, anim = 6, palette = 0, steps = 17 },
}

helpers.SFX = {
    navi_appear = asset.sound("navi-appear"), -- 0xDE
    appear = asset.sound("appear"), -- 0x92
    fade = asset.sound("fade"), -- 0x93
    warp = asset.sound("warp"), -- 0xA8
    deleted = asset.sound("deleted"), -- 0x70
    sword = asset.sound("sword-swing"), -- 0x75
    big_sword = asset.sound("big-sword-swing"), -- 0xD6
    blast = asset.sound("hit-bomb"), -- 0x76
    cannon = asset.sound("cannon"), -- 0x74
    shockwave = asset.sound("shockwave"), -- 0x7A
    crack = asset.sound("panel-crack"), -- 0x7B
    prism_land = asset.sound("prism-land"), -- 0x7E
    charge_shot = asset.sound("charge-shot"), -- 0x7F
    heat_pillar = asset.sound("heat-pillar"), -- 0x80
    soldier_spawn = asset.sound("soldier-spawn"), -- 0x81
    flame = asset.sound("flamethrower"), -- 0x82
    snake_shot = asset.sound("snake-shot"), -- 0x89
    barrier = asset.sound("barrier"), -- 0x8F
    invisible = asset.sound("invisible"), -- 0x91
    style_transform = asset.sound("appear"), -- 0x92
    burst = asset.sound("burst"), -- 0x94
    stone_break = asset.sound("stone-break"), -- 0x95
    pharaoh_laser = asset.sound("pharaoh-laser"), -- 0x97
    planet_lock = asset.sound("planet-lock"), -- 0x98
    recover = asset.sound("sfx-recover"), -- 0x72
    freeze = asset.sound("freeze"), -- 0xAE
    mummy_ratton = asset.sound("mummy-ratton"), -- 0xAF
    zapring = asset.sound("zapring"), -- 0xB0
    shuriken_throw = asset.sound("shuriken-throw"), -- 0xB7
    lightning = asset.sound("lightning"), -- 0xBB
    twister = asset.sound("twister"), -- 0xC9
    pa_roll = asset.sound("pa-roll"), -- 0xCA
    planet_spawn = asset.sound("planet-spawn"), -- 0xD2
    quake = asset.sound("quake"), -- 0xD8
    magnet_clash = asset.sound("magnet-clash"), -- 0xDD
    bass_shot = asset.sound("bass-shot"), -- 0xE0
    air_tornado = asset.sound("air-tornado"), -- 0xEE
    scissor_snip = asset.sound("scissor-snip"), -- 0xF2
    icicle_shatter = asset.sound("icicle-shatter"), -- 0xF4
    toad_melody = asset.sound("toad-melody"), -- 0xF6
    aura_strip = asset.sound("aura-strip"), -- 0x113
    ice_encase = asset.sound("ice-encase"), -- 0x124
    throw = asset.sound("minibomb-throw"), -- 0x77
    bubble = asset.sound("bubble"), -- 0xAC
}

export type NaviCourseSpec = {
    name: string,
    no_anti_navi: boolean?,
    user_stays: boolean?,
    gospel_spawn: boolean?,
    pre_wait: number?,
    post_wait: number?,
    appear: ((me: Object) -> boolean)?,
    effect: (me: Object) -> (),
    leave: ((me: Object) -> boolean)?,
}

local function warp_user(user: Object, out: boolean)
    local is_player = looks.actor_type(user.identity) == "player"
    if out then
        if is_player then
            dimming.hide_user(user)
        else
            dimming.hide_actor(user)
        end
    else
        if is_player then
            dimming.show_user(user)
        else
            dimming.show_actor(user)
        end
    end
end

function helpers.enemy_at(side: number, x: number, y: number): boolean
    local opp_side = bit32.bxor(side, 1)
    for _, opp in battle.alive_actors(opp_side) do
        if opp.panel_x == x and opp.panel_y == y then
            return true
        end
    end
    return false
end

-- AE2E `0x08094488` / `0x1E100000` (`0x2E100000` side 1):
-- Checks `(x, y)` is in-bounds, (optionally) solid, has no obstacle, and has no living actor
-- EXCEPT the warped-out summoner (`user`), whose collision bit stays on their panel while hidden.
-- Pass `allow_reserved = true` for checks (like ProtoMan `0x1E100000`) that do NOT reject `0x80` RESERVED.
function helpers.panel_free_for_navi(
    me: Object,
    x: number,
    y: number,
    require_solid: boolean,
    allow_reserved: boolean?
): boolean
    if not field.valid(x, y) then
        return false
    end
    local p = field.panel(x, y)
    if not p or p.kind == "missing" then
        return false
    end
    if require_solid and not field.solid(x, y) then
        return false
    end
    local user = me.related1 or battle.player(me.alliance)
    local on_user = user ~= nil and user.panel_x == x and user.panel_y == y
    local flag_mask = if allow_reserved
        then (if on_user then 0x30800000 else 0x30900000)
        else helpers.OBSTACLE_BITS
    if bit32.btest(field.flags(x, y), flag_mask) then
        return false
    end
    for s = 0, 1 do
        for _, act in battle.alive_actors(s) do
            if act ~= user and act.panel_x == x and act.panel_y == y then
                return false
            end
        end
    end
    return true
end

-- AE2E `forbid = 0x3E100080` (SnakeMan Phase 1 holes & Phase 2 pot teleport):
-- Allows Broken & Missing panels (no `field.solid` / `p.kind ~= "missing"` check) and makes no
-- alliance check; rejects any obstacle, floating, reserved (`0x30900080`), or living actor.
function helpers.panel_unoccupied_any_kind(x: number, y: number): boolean
    if not field.valid(x, y) then
        return false
    end
    if bit32.btest(field.flags(x, y), 0x30900080) then
        return false
    end
    for s = 0, 1 do
        for _, act in battle.alive_actors(s) do
            if act.panel_x == x and act.panel_y == y then
                return false
            end
        end
    end
    return true
end

-- AE2E `0x0800854C` `PanelApplyGeddon1`:
-- Uncracked solid -> Cracked; unoccupied already-Cracked -> Broken (occupied Cracked stays Cracked).
function helpers.geddon1_panel(x: number, y: number)
    local p = field.panel(x, y)
    if not p or not field.solid(x, y) then
        return
    end
    if p.kind == "cracked" then
        field.break_empty(x, y)
    else
        field.crack(x, y)
    end
end

function helpers.dim_effect(pos: Vec3, effect: Effect, flip: number?): Object?
    local fx = battle.effect(pos, effect, flip)
    if fx then
        fx.run_while_dimmed = true
    end
    return fx
end

function helpers.dim_hitbox(owner: Object, spec: HitboxSpec): Object?
    return hitbox.dim(owner, spec)
end

function helpers.enemy_target(side: number): (number, number)
    local opp_side = bit32.bxor(side, 1)
    local opp = battle.player(opp_side)
    if opp and not opp:status("dead") then
        return opp.panel_x, opp.panel_y
    end
    local actors = battle.alive_actors(opp_side)
    if #actors > 0 then
        return actors[1].panel_x, actors[1].panel_y
    end
    return if side == 0 then 5 else 2, 2
end

function helpers.strip_enemy_barriers(side: number)
    local opp_side = bit32.bxor(side, 1)
    local stripped = false
    for _, opp in battle.alive_actors(opp_side) do
        if opp.has_collision and opp.collision.barrier ~= "none" then
            opp.collision.barrier = "none"
            opp.collision.barrier_hp = 0
            stripped = true
        end
        local vis = opp.barrier_visual
        if vis then
            common_visual.finish(vis)
            opp.barrier_visual = nil
            stripped = true
        end
    end
    if stripped then
        battle.play_sound(helpers.SFX.aura_strip)
    end
end

function helpers.begin_navi(
    me: Object,
    sprite: SpriteAsset,
    keep_user_shown: boolean?,
    shadow_mode: ("with_sprite" | "ground" | "hidden")?,
    appear_sfx: Sound?,
    silent: boolean?
)
    local user = me.related1 or battle.player(me.alliance)
    if user then
        if not keep_user_shown then
            dimming.hide_user(user)
        end
        me.panel_x, me.panel_y = user.panel_x, user.panel_y
    end
    local s = me.sprite
    s:load(sprite)
    s.shadow = shadow_mode or "ground"
    s.palette = 0
    s.white = false
    s.alpha = nil
    s.mosaic = nil
    s.color_shader = 0
    -- AE2E `SpriteSetFlip`: `08-*` boss Navis face left (`alliance ^ 1`), while `10-2d` Roll (`0x080AC97E`)
    -- and `00-00` MegaMan (`0x08085024`, `0x080A1F3A`, `0x080B833C`) face right (`alliance`).
    local faces_right = sprite == helpers.SPR.roll or sprite == helpers.SPR.megaman
    s:set_flip(if faces_right then me.alliance else bit32.bxor(me.alliance, 1))
    me:set_coordinates_from_panel()
    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
    me.visible = true
    me.anim, me.anim_loaded = 0, 0xFF
    if not silent then
        battle.play_sound(appear_sfx or helpers.SFX.navi_appear)
    end
end

function helpers.move_navi(me: Object, px: number, py: number, z: number?)
    if field.valid(px, py) then
        me.panel_x, me.panel_y = px, py
        me:set_coordinates_from_panel()
        me.pos = Vec3.new(me.pos.x, me.pos.y, z or 0)
    end
end

function helpers.appear_standard(
    sprite: SpriteAsset,
    keep_user_shown: boolean?,
    shadow_mode: ("with_sprite" | "ground" | "hidden")?
): (me: Object) -> boolean
    return function(me: Object): boolean
        if me.phase_init == 0 then
            helpers.begin_navi(me, sprite, keep_user_shown, shadow_mode, helpers.SFX.navi_appear)
            local p = me.pos
            helpers.dim_effect(Vec3.new(p.x, p.y, 0x10_0000), helpers.FX.warp, me.alliance)
            me.sprite.alpha = 0
            me.timer = 0
            me.phase_init = 4
        end
        local t = me.timer
        if t < 6 then
            me.sprite.alpha = t * 3
        elseif t == 6 then
            me.sprite.alpha = nil
        end
        me:update_sprite_while_dimmed()
        me.timer = t + 1
        if me.timer >= 20 then
            me.sprite.alpha = nil
            return true
        end
        return false
    end
end

function helpers.leave_anim(anim_steps: number?): (me: Object) -> boolean
    local steps = anim_steps or 4
    return function(me: Object): boolean
        if me.phase_init == 0 then
            me.anim, me.anim_loaded = 3, 0xFF
            me.timer = 0
            me.phase_init = 4
        end
        local t = me.timer
        if t >= steps then
            me.visible = false
        end
        if me.visible then
            me:update_sprite_while_dimmed()
        end
        me.timer = t + 1
        return me.timer >= steps + 15
    end
end

function helpers.leave_standard(): (me: Object) -> boolean
    return helpers.leave_anim(4)
end

function helpers.appear_warp(
    sprite: SpriteAsset,
    keep_user_shown: boolean?,
    shadow_mode: ("with_sprite" | "ground" | "hidden")?
): (me: Object) -> boolean
    return function(me: Object): boolean
        if me.phase_init == 0 then
            helpers.begin_navi(me, sprite, keep_user_shown, shadow_mode, helpers.SFX.navi_appear)
            me.visible = false
            local p = me.pos
            helpers.dim_effect(Vec3.new(p.x, p.y, int.i32(p.z + 0x10_0000)), helpers.FX.warp, me.alliance)
            me.timer = 0
            me.phase_init = 4
        end
        local t = me.timer
        if t == 3 then
            me.visible = true
            me.anim, me.anim_loaded = 0, 0xFF
        end
        if me.visible then
            me:update_sprite_while_dimmed()
        end
        me.timer = t + 1
        return me.timer >= 33
    end
end

function helpers.leave_warp(): (me: Object) -> boolean
    return function(me: Object): boolean
        if me.phase_init == 0 then
            local p = me.pos
            helpers.dim_effect(Vec3.new(p.x, p.y, int.i32(p.z + 0x10_0000)), helpers.FX.warp_out, me.alliance)
            me.visible = false
            me.timer = 0
            me.phase_init = 4
        end
        me.timer += 1
        return me.timer >= 33
    end
end

function helpers.end_navi(me: Object)
    me:set_action(LEAVE)
end

-- Unified synced companion sprite for multi-part Navis (HeatMan `10-17`, ToadMan `10-28`,
-- SnakeMan `10-21`, ThunderMan `10-44`, Bass `10-46`, Gospel `10-58..5a`).
helpers.COMPANION = {
    HEATMAN_BACK = 1,
    TOADMAN_LILYPAD = 2,
    SNAKEMAN_POT = 3,
    THUNDERMAN_CLOUD = 4,
    BASS_CAPE = 5,
    GOSPEL_BODY_1 = 6,
    GOSPEL_BODY_2 = 7,
    GOSPEL_BODY_3 = 8,
}

type CompanionSpec = {
    sprite: SpriteAsset,
    shadow: "ground" | "with_sprite",
    faces_right: boolean,
    dy: number,
    dz: number,
    sync_anim: boolean,
    sync_shader: boolean,
}

local COMPANION_SPECS: { [number]: CompanionSpec } = {
    [1] = { sprite = helpers.SPR.heatman_back, shadow = "with_sprite", faces_right = false, dy = 0, dz = 0, sync_anim = true, sync_shader = false },
    [2] = { sprite = helpers.SPR.toadman_lilypad, shadow = "with_sprite", faces_right = true, dy = -1, dz = -1, sync_anim = false, sync_shader = false },
    [3] = { sprite = helpers.SPR.snakeman_pot, shadow = "ground", faces_right = false, dy = -1, dz = -1, sync_anim = false, sync_shader = false },
    [4] = { sprite = helpers.SPR.thunderman_cloud, shadow = "with_sprite", faces_right = false, dy = -1, dz = -1, sync_anim = true, sync_shader = false },
    [5] = { sprite = helpers.SPR.bass_cape, shadow = "with_sprite", faces_right = false, dy = 0, dz = 0, sync_anim = true, sync_shader = false },
    [6] = { sprite = helpers.SPR.gospel_body_1, shadow = "ground", faces_right = false, dy = -2, dz = -2, sync_anim = true, sync_shader = true },
    [7] = { sprite = helpers.SPR.gospel_body_2, shadow = "with_sprite", faces_right = false, dy = -2, dz = -2, sync_anim = true, sync_shader = true },
    [8] = { sprite = helpers.SPR.gospel_body_3, shadow = "with_sprite", faces_right = false, dy = -2, dz = -2, sync_anim = true, sync_shader = true },
}

type CompanionState = { comp_id: number, owner_tag: number }

local function sync_companion_from_owner(me: Object, owner: Object, spec: CompanionSpec, comp_id: number)
    local p = owner.pos
    me.pos = Vec3.new(p.x, int.i32(p.y + spec.dy * 0x10000), int.i32(p.z + spec.dz * 0x10000))
    me.visible = if comp_id == 3 and owner.action <= LEAVE then true else owner.visible
    me.sprite.alpha = owner.sprite.alpha
    me.sprite.mosaic = owner.sprite.mosaic
    if spec.sync_shader then
        me.sprite.palette = owner.sprite.palette
        me.sprite.color_shader = owner.sprite.color_shader
    end
    if spec.sync_anim and me.anim ~= owner.anim then
        me.anim, me.anim_loaded = owner.anim, 0xFF
    end
end

local NAVI_COMPANION_KIND = new.kind {
    id = "navis/companion",
    pool = "effect",
    state = { comp_id = "u8", owner_tag = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: CompanionState
        local spec = COMPANION_SPECS[s.comp_id]
        if l == "init" then
            local owner = me.related1
            if not owner or not spec then
                me:free()
                return
            end
            local sp = me.sprite
            sp:load(spec.sprite)
            sp.shadow = spec.shadow
            sp.palette = 0
            sp:set_flip(if spec.faces_right then owner.alliance else bit32.bxor(owner.alliance, 1))
            me.anim, me.anim_loaded = if spec.sync_anim then owner.anim else 0, 0xFF
            sync_companion_from_owner(me, owner, spec, s.comp_id)
            me.run_while_dimmed = true
            me:set_lifecycle("update")
            if me.visible then
                me:update_sprite_while_dimmed()
            end
        elseif l == "update" then
            local owner = me.related1
            if
                not owner
                or not spec
                or owner.lifecycle == "destroy"
                or owner.action >= POST_WAIT
                or (s.owner_tag ~= 0 and owner.element ~= s.owner_tag)
            then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            sync_companion_from_owner(me, owner, spec, s.comp_id)
            if me.visible then
                me:update_sprite_while_dimmed()
            end
        else
            me:destroy()
        end
    end,
}

function helpers.spawn_companion(owner: Object, comp_id: number, owner_tag: number?): Object?
    local comp = battle.spawn(NAVI_COMPANION_KIND)
    if comp then
        comp.related1 = owner
        comp.panel_x, comp.panel_y = owner.panel_x, owner.panel_y
        comp.alliance = owner.alliance
        comp.run_while_dimmed = true
        local cs = comp.state :: CompanionState
        cs.comp_id = comp_id
        cs.owner_tag = owner_tag or 0
        if owner.related2 == nil then
            owner.related2 = comp
        end
    end
    return comp
end

function helpers.spawn_gospel_bodies(owner: Object, owner_tag: number?)
    helpers.spawn_companion(owner, helpers.COMPANION.GOSPEL_BODY_2, owner_tag)
    helpers.spawn_companion(owner, helpers.COMPANION.GOSPEL_BODY_1, owner_tag)
    helpers.spawn_companion(owner, helpers.COMPANION.GOSPEL_BODY_3, owner_tag)
end

-- AE2E `Atk96_GospelBreath` (`0x080B9564`, spawner `0x080B97B6`):
-- Shared by `FireGspl..WoodGspl` (`Act57` `sub=0..3`) and `Darkness` PA (`Act57` `sub=4`).
-- Spawns 3 cascading columns (`col = 0, 1, 2`, `3`f apart):
--   - `col == 0`: single panel `(gx + dir, 2)`, `z = 0`, `anim 0` (`6`f) -> `anim 1` (`180`f) -> `anim 2` (`8`f)
--   - `col == 1..2`: `1x3` column `(gx + (col + 1)*dir, 1..3)`, `z = -10`, `anim 3` (`180`f) -> `anim 4` (`8`f)
-- Palette on `10-60` (`0x080B9618`): `0` Fire, `1` Aqua, `2` Elec, `3` Wood, `4` Darkness.
-- Collision (`0x080B95E2`, `byte5 = 1`): `collision.breaking` (`Mask 0x0A`), `hit_mod = 3`, hits once per column.
type GospelBreathState = {
    col: number,
    pal: number,
    spread_timer: number,
    life: number,
    stage: number,
    hit_once: boolean,
}

local GOSPEL_BREATH_KIND: Kind

local function spawn_gospel_breath_seg(
    owner: Object,
    col: number,
    px: number,
    py: number,
    elem: number,
    pal: number,
    damage_word: number
): Object?
    if not field.valid(px, py) then
        return nil
    end
    local seg = battle.spawn(GOSPEL_BREATH_KIND)
    if not seg then
        return nil
    end
    seg.panel_x, seg.panel_y = px, py
    seg.alliance, seg.flip = owner.alliance, owner.flip
    seg.element = elem
    seg.run_while_dimmed = true
    seg:set_damage_word(damage_word)
    local s = seg.state :: GospelBreathState
    s.col = col
    s.pal = pal
    return seg
end

GOSPEL_BREATH_KIND = new.kind {
    id = "navis/gospel-breath",
    pool = "attack",
    state = { col = "u8", pal = "u8", spread_timer = "u8", life = "u8", stage = "u8", hit_once = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: GospelBreathState
        if l == "init" then
            if not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(helpers.SPR.gospel_breath)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            sp.palette = s.pal
            me:set_coordinates_from_panel()
            if s.col == 0 then
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                me.anim, me.anim_loaded = 0, 0xFF
                s.stage = 0
                me.timer = 0
            else
                me.pos = Vec3.new(me.pos.x, me.pos.y, -0x0A_0000)
                me.anim, me.anim_loaded = 3, 0xFF
                s.stage = 1
                me.timer = 0
            end
            s.spread_timer = 3
            s.life = 180
            s.hit_once = false
            me.run_while_dimmed = true
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.breaking, collision.hits_navis, 3)
            me.collision:set_hit_effect(if me.element == 0 then sparks.breaking else sparks.of_element(me.element))
            me.collision:set_region(if s.col == 0 then regions.single else regions.wide)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if not s.hit_once and c.hit_flags ~= 0 then
                me:hit_spark()
                s.hit_once = true
                c:set_region(nil)
            end

            -- AE2E `0x080B9790`: highlight covered panel(s) while active (`stage < 2`).
            if s.stage < 2 then
                field.highlight(me.panel_x, me.panel_y)
                if s.col > 0 then
                    if field.valid(me.panel_x, me.panel_y - 1) then
                        field.highlight(me.panel_x, me.panel_y - 1)
                    end
                    if field.valid(me.panel_x, me.panel_y + 1) then
                        field.highlight(me.panel_x, me.panel_y + 1)
                    end
                end
            end

            if s.stage == 0 then
                -- `col == 0` startup `anim 0` (`6E`, 3 frames) -> `anim 1` (`8L`).
                me.timer += 1
                if me.timer >= 6 then
                    me.anim, me.anim_loaded = 1, 0xFF
                    s.stage = 1
                end
            elseif s.stage == 1 then
                if s.spread_timer > 0 then
                    s.spread_timer -= 1
                    if s.spread_timer == 0 and s.col < 2 then
                        local dir = if me.alliance == 0 then 1 else -1
                        local word = int.u32(me.damage + me.stamina * 0x10000)
                        spawn_gospel_breath_seg(me, s.col + 1, me.panel_x + dir, me.panel_y, me.element, s.pal, word)
                    end
                end
                s.life -= 1
                if s.life <= 0 then
                    c:set_region(nil)
                    me.anim, me.anim_loaded = if s.col == 0 then 2 else 4, 0xFF
                    me.timer = 8
                    s.stage = 2
                end
            else
                me.timer -= 1
                if me.timer <= 0 then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end

            if not s.hit_once and s.stage < 2 then
                c:present()
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

function helpers.spawn_gospel_breath(owner: Object, px: number, py: number, elem: number, pal: number, damage_word: number): Object?
    return spawn_gospel_breath_seg(owner, 0, px, py, elem, pal, damage_word)
end

local function anti_navi_waits(side: number): boolean
    local trap = battle.linked(bit32.bxor(side, 1)).chip
    return trap ~= nil and trap.trap == "anti_navi"
end

local function show_navi_name(me: Object, in_block: boolean)
    if not dimming.telop_running(me, nil) then
        return
    end
    local user = dimming.user(me.alliance)
    if user and user.hp == 0 then
        me:set_action(UNDIM)
        return
    end
    if in_block and anti_navi_waits(me.alliance) then
        me:set_action(ANTI_NAVI)
        return
    end
    me:set_action(PRE_WAIT)
end

-- AE2E `0x08006BD0` (`DimCanSpawnAtUserPanel`) & `0x08006BEC` (`DimCanSpawnGospel`):
local function can_spawn_navi(me: Object, spec: NaviCourseSpec): boolean
    if spec.user_stays then
        return true
    end
    local side = me.alliance
    if spec.gospel_spawn then
        local x0 = if side == 0 then 2 else 5
        local x1 = if side == 0 then 1 else 6
        return not helpers.enemy_at(side, x0, 2) and not helpers.enemy_at(side, x1, 2)
    end
    local user = me.related1 or battle.player(side)
    if not user then
        return false
    end
    return not helpers.enemy_at(side, user.panel_x, user.panel_y)
end

function helpers.navi_phases(spec: NaviCourseSpec): (me: Object) -> ()
    local in_block = not spec.no_anti_navi
    local pre_wait = spec.pre_wait or 30
    local post_wait = spec.post_wait or 15
    return function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            dimming.begin(me)
        elseif l == "update" then
            local a = me.action
            if a == DIM then
                dimming.dim_screen(me)
            elseif a == ANTI_NAVI then
                if in_block then
                    navi_ctrl.anti_navi(me, true)
                else
                    me:set_action(NAME)
                end
            elseif a == NAME then
                show_navi_name(me, in_block)
            elseif a == PRE_WAIT then
                if me.phase_init == 0 then
                    me.visible = false
                    if not can_spawn_navi(me, spec) then
                        me:set_action(UNDIM)
                        return
                    end
                    local user = me.related1 or battle.player(me.alliance)
                    if user then
                        me.panel_x, me.panel_y = user.panel_x, user.panel_y
                        if not spec.user_stays then
                            warp_user(user, true)
                        end
                    end
                    me.timer = pre_wait
                    me.phase_init = 4
                    return
                end
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t <= 0 then
                    me:set_action(if spec.appear then APPEAR else EFFECT)
                end
            elseif a == APPEAR then
                local appear_fn = spec.appear
                if not appear_fn or appear_fn(me) then
                    if me.action == APPEAR then
                        me:set_action(EFFECT)
                    end
                end
            elseif a == EFFECT then
                spec.effect(me)
            elseif a == LEAVE then
                local leave_fn = spec.leave
                if not leave_fn or leave_fn(me) then
                    me.visible = false
                    me.sprite.white = false
                    me.sprite.alpha = nil
                    me.sprite.mosaic = nil
                    me.sprite.color_shader = 0
                    if me.action == LEAVE then
                        me:set_action(POST_WAIT)
                    end
                end
            elseif a == POST_WAIT then
                if me.phase_init == 0 then
                    me.visible = false
                    if not spec.user_stays then
                        local user = me.related1 or battle.player(me.alliance)
                        if user then
                            warp_user(user, false)
                        end
                    end
                    me.timer = post_wait
                    me.phase_init = 4
                    return
                end
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t <= 0 then
                    me:set_action(UNDIM)
                end
            elseif a == UNDIM then
                dimming.undim_screen(me)
            else
                error(string.format("%s's controller: action %#x out of range", spec.name, a))
            end
        else
            me.visible = false
            if not spec.user_stays then
                local user = me.related1 or battle.player(me.alliance)
                if user then
                    dimming.show_user(user)
                end
            end
            dimming.finish(me)
        end
    end
end

function helpers.spawn_navi_ctrl(kind: Kind, user: Object, spec: DimmingChipSpec): Object?
    local o = dimming_chips.spawn(kind, user, spec)
    if o and spec.bonus ~= 0 then
        o:set_damage_word(dimming_chips.damage_plus(o, spec.bonus))
    end
    return o
end

helpers.NAVI_FLAGS = { "dimming", "has_damage", "navi", "library" }
helpers.sparks = sparks
helpers.regions = regions
helpers.collision = collision

return helpers
