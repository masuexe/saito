--!strict
-- EXE2 Shared Navi Summon Controller & Helpers (`content/exe2/chips/navis/helpers.luau`).
-- Strictly uses sprites & sounds from `content/exe2/compat/assets.toml`.

local collision = require("../../rules/collision")
local common_visual = require("@exelib/barriers/visual")
local dimming_chips = require("@exelib/dimming")
local hitbox = require("../../lib/hitbox")
local looks = require("@exelib/looks")
local navi_ctrl = require("@exelib/navi_chips/controller")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")

local helpers = {}

local DIM, ANTI_NAVI, NAME, PRE_WAIT, APPEAR, EFFECT, LEAVE, POST_WAIT, UNDIM =
    0x0, 0x4, 0x8, 0xC, 0x10, 0x14, 0x18, 0x1C, 0x20

helpers.SOLID_PANEL = 0x10
helpers.OCCUPIED_PANEL = 0x3F880080

helpers.SPR = {
    megaman = asset.sprite("megaman"),
    roll = asset.sprite("roll"),
    gutsman = asset.sprite("gutsman"),
    protoman = asset.sprite("protoman"),
    airman = asset.sprite("airman"),
    quickman = asset.sprite("quickman"),
    cutman = asset.sprite("cutman"),
    shadoman = asset.sprite("shadoman"),
    knightman = asset.sprite("knightman"),
    magnetman = asset.sprite("magnetman"),
    freezeman = asset.sprite("freezeman"),
    heatman = asset.sprite("heatman"),
    toadman = asset.sprite("toadman"),
    thunderman = asset.sprite("thunderman"),
    snakeman = asset.sprite("snakeman"),
    gateman = asset.sprite("gateman"),
    gateman_portal = asset.sprite("gateman-portal"),
    planetman = asset.sprite("planetman"),
    napalmman = asset.sprite("napalmman"),
    pharaohman = asset.sprite("pharaohman"),
    bass = asset.sprite("bass"),
    gospel = asset.sprite("gospel"),
    sword = asset.sprite("sword"),
    explosion = asset.sprite("explosion"),
    puff = asset.sprite("small-puff"),
    heal = asset.sprite("heal"),
    paralyze = asset.sprite("paralyze-fx"),
    tornado = asset.sprite("tornado"),
    flame = asset.sprite("flamethrower"),
    bubble = asset.sprite("bubble-status"),
}

helpers.FX = {
    blast = new.effect { sprite = helpers.SPR.explosion, anim = 0, palette = 0, steps = 24 },
    puff = new.effect { sprite = helpers.SPR.puff, anim = 1, palette = 0, steps = 14 },
    warp = new.effect { sprite = helpers.SPR.puff, anim = 0, palette = 0, steps = 8 },
    heal = new.effect { sprite = helpers.SPR.heal, anim = 0, palette = 0, steps = 16 },
    slash = new.effect { sprite = helpers.SPR.sword, anim = 0, palette = 0, steps = 12 },
    elec = new.effect { sprite = helpers.SPR.paralyze, anim = 0, palette = 0, steps = 8 },
    aqua = new.effect { sprite = helpers.SPR.bubble, anim = 0, palette = 0, steps = 14 },
    wind = new.effect { sprite = helpers.SPR.tornado, anim = 0, palette = 0, steps = 16 },
    flame = new.effect { sprite = helpers.SPR.flame, anim = 0, palette = 0, steps = 16 },
}

helpers.SFX = {
    appear = asset.sound("appear"),
    fade = asset.sound("fade"),
    warp = asset.sound("warp"),
    sword = asset.sound("sword-swing"),
    big_sword = asset.sound("big-sword-swing"),
    blast = asset.sound("hit-bomb"),
    cannon = asset.sound("cannon"),
    quake = asset.sound("quake"),
    crack = asset.sound("panel-crack"),
    recover = asset.sound("sfx-recover"),
    pa_roll = asset.sound("pa-roll"),
    twister = asset.sound("twister"),
    flame = asset.sound("flamethrower"),
    freeze = asset.sound("freeze"),
    bubble = asset.sound("bubble"),
    lightning = asset.sound("lightning"),
    zapring = asset.sound("zapring"),
    aura_strip = asset.sound("aura-strip"),
    burst = asset.sound("burst"),
    throw = asset.sound("minibomb-throw"),
}

export type NaviCourseSpec = {
    name: string,
    no_anti_navi: boolean?,
    user_stays: boolean?,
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

function helpers.dim_effect(pos: Vec3, effect: Effect, flip: number?): Object?
    local fx = battle.effect(pos, effect, flip)
    if fx then
        fx.run_while_dimmed = true
    end
    return fx
end

function helpers.dim_hitbox(owner: Object, spec: HitboxSpec)
    hitbox.dim(owner, spec)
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

function helpers.begin_navi(me: Object, sprite: SpriteAsset, keep_user_shown: boolean?)
    local user = me.related1 or battle.player(me.alliance)
    if user then
        if not keep_user_shown then
            dimming.hide_user(user)
        end
        me.panel_x, me.panel_y = user.panel_x, user.panel_y
    end
    local s = me.sprite
    s:load(sprite)
    s.shadow = "with_sprite"
    s.palette = 0
    s.white = false
    s.alpha = nil
    s.color_shader = 0
    s:set_flip(bit32.bxor(me.alliance, 1))
    me:set_coordinates_from_panel()
    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
    me.visible = true
    me.anim, me.anim_loaded = 0, 0xFF
    battle.play_sound(helpers.SFX.appear)
end

function helpers.move_navi(me: Object, px: number, py: number, z: number?)
    if field.valid(px, py) then
        me.panel_x, me.panel_y = px, py
        me:set_coordinates_from_panel()
        me.pos = Vec3.new(me.pos.x, me.pos.y, z or 0)
    end
end

function helpers.appear_standard(sprite: SpriteAsset, keep_user_shown: boolean?): (me: Object) -> boolean
    return function(me: Object): boolean
        if me.phase_init == 0 then
            helpers.begin_navi(me, sprite, keep_user_shown)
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

function helpers.leave_standard(): (me: Object) -> boolean
    return function(me: Object): boolean
        if me.phase_init == 0 then
            battle.play_sound(helpers.SFX.fade)
            me.timer = 0
            me.phase_init = 4
        end
        local t = me.timer
        if t < 6 then
            me.sprite.alpha = math.max(1, 16 - t * 3)
        else
            me.visible = false
            me.sprite.alpha = nil
        end
        if me.visible then
            me:update_sprite_while_dimmed()
        end
        me.timer = t + 1
        return me.timer >= 10
    end
end

function helpers.end_navi(me: Object)
    me:set_action(LEAVE)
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

function helpers.navi_phases(spec: NaviCourseSpec): (me: Object) -> ()
    local in_block = not spec.no_anti_navi
    local pre_wait = spec.pre_wait or 16
    local post_wait = spec.post_wait or 16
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
                    me.sprite.color_shader = 0
                    if me.action == LEAVE then
                        me:set_action(POST_WAIT)
                    end
                end
            elseif a == POST_WAIT then
                if me.phase_init == 0 then
                    me.visible = false
                    me.timer = post_wait
                    me.phase_init = 4
                    return
                end
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t <= 0 then
                    local user = me.related1 or battle.player(me.alliance)
                    if user then
                        warp_user(user, false)
                    end
                    me:set_action(UNDIM)
                end
            elseif a == UNDIM then
                dimming.undim_screen(me)
            else
                error(string.format("%s's controller: action %#x out of range", spec.name, a))
            end
        else
            me.visible = false
            local user = me.related1 or battle.player(me.alliance)
            if user then
                dimming.show_user(user)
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
