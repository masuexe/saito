--!strict
-- EXE1 vertical-slice Navi chips: Roll (`0x0A0`, code R, 60 damage + 60 heal) and GutsMan (`0x0A3`, code G, 40 damage + cracks enemy panels).

local dimming_chips = require("@exelib/dimming")
local collision = require("../rules/collision")
local hitbox = require("../lib/hitbox")
local sparks = require("../lib/sparks")
local regions = require("@exelib/regions")

local ROLL_SPRITE = asset.sprite("roll")
local HEART_SPRITE = asset.sprite("heal")
local GUTSMAN_SPRITE = asset.sprite("gutsman")
local GUTSWAVE_SPRITE = asset.sprite("guts-wave")

local APPEAR_SOUND = asset.sound("navi-appear")
local HEAL_SOUND = asset.sound("sfx-recover")
local SMASH_SOUND = asset.sound("gutsman-smash")
local WAVE_SOUND = asset.sound("shockwave")
local HIT_SOUND = asset.sound("hit")
local WARP_SOUND = asset.sound("warp")

type CtrlState = { user: Object?, damage: number }

local function find_opponent(side: number): Object?
    return battle.player(1 - side)
end

local guts_wave_fx = new.effect {
    id = "guts-wave-fx",
    sprite = GUTSWAVE_SPRITE,
    anim = 0,
    palette = 0,
    steps = 20,
}

-- Roll controller: dims, spawns Roll 1 panel in front of opponent facing them (`flip = side ^ 1`), strikes, and heals user 60 HP.
local roll_ctrl = new.kind {
    id = "navis/roll-controller",
    pool = "effect",
    state = { user = "object", damage = "u16" },
    update = dimming_chips.phases {
        name = "Roll",
        effect = function(me: Object)
            local st = me.state :: CtrlState
            if me.phase_init == 0 then
                me.sprite:load(ROLL_SPRITE)
                me.sprite.shadow = "ground"
                me.flip = bit32.bxor(me.alliance, 1)
                me.sprite:set_animation(2)
                me.visible = true
                local facing = if me.alliance == 0 then 1 else -1
                local target = find_opponent(me.alliance)
                local ex = if target then target.panel_x else (if me.alliance == 0 then 5 else 2)
                local ey = if target then target.panel_y else 2
                local sx = math.clamp(ex - facing, 1, 6)
                local cx, cy = field.center(sx, ey)
                me.pos = Vec3.new(cx, cy, 0)
                me.panel_x, me.panel_y = ex, ey
                battle.play_sound(APPEAR_SOUND)
                me.timer = 0
                me.phase_init = 4
            end
            me.sprite:step()
            me.timer += 1
            if me.timer == 10 then
                me.sprite:set_animation(3)
                battle.play_sound(HIT_SOUND)
                hitbox.spawn(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.plain,
                    target = collision.ally_and_obstacle,
                    self_type = collision.attack,
                    damage = st.damage,
                    hit_mod = 2,
                }, true)
            elseif me.timer == 24 then
                local user = st.user
                if user and user.active then
                    battle.play_sound(WARP_SOUND)
                    me.sprite:load(HEART_SPRITE)
                    me.sprite.shadow = "with_sprite"
                    me.flip = 0
                    me.sprite:set_animation(0)
                    me.pos = user.pos
                    battle.play_sound(HEAL_SOUND)
                    user:heal(60, true)
                end
            elseif me.timer >= 42 then
                me.visible = false
                dimming_chips.done(me)
            end
        end,
    },
}

-- GutsMan controller: dims, faces opponent (`flip = side ^ 1`), smashes to crack all opposing panels and hits for 40 + bonus.
local guts_ctrl = new.kind {
    id = "navis/gutsman-controller",
    pool = "effect",
    state = { user = "object", damage = "u16" },
    update = dimming_chips.phases {
        name = "GutsMan",
        effect = function(me: Object)
            local st = me.state :: CtrlState
            if me.phase_init == 0 then
                me.sprite:load(GUTSMAN_SPRITE)
                me.sprite.shadow = "ground"
                me.flip = bit32.bxor(me.alliance, 1)
                me.sprite:set_animation(2)
                me.visible = true
                local hx = if me.alliance == 0 then 2 else 5
                local cx, cy = field.center(hx, 2)
                me.pos = Vec3.new(cx, cy, 0)
                me.panel_x, me.panel_y = hx, 2
                battle.play_sound(APPEAR_SOUND)
                me.timer = 0
                me.phase_init = 4
            end
            me.sprite:step()
            me.timer += 1
            if me.timer == 14 then
                me.sprite:set_animation(3)
                battle.shake_camera(2, 18)
                battle.play_sound(SMASH_SOUND)
                battle.play_sound(WAVE_SOUND)
                local wave_x = if me.alliance == 0 then 4 else 3
                for y = 1, 3 do
                    local wx, wy = field.center(wave_x, y)
                    battle.effect(Vec3.new(wx, wy, 0), guts_wave_fx, me.alliance)
                    for x = 1, 6 do
                        local p = field.panel(x, y)
                        if p and p.alliance ~= me.alliance then
                            field.crack(x, y)
                            hitbox.spawn(me, {
                                panel_x = x,
                                panel_y = y,
                                element = 0,
                                z = 0,
                                region = regions.single,
                                hit_effect = sparks.plain,
                                target = collision.ally_and_obstacle,
                                self_type = collision.breaking,
                                damage = st.damage,
                                hit_mod = 2,
                            }, true)
                        end
                    end
                end
            elseif me.timer >= 42 then
                me.visible = false
                dimming_chips.done(me)
            end
        end,
    },
}

local function make_navi_hook(kind: Kind): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(kind, user, spec, true)
        if o then
            local st = o.state :: CtrlState
            st.user = user
            st.damage = bit32.band(spec.damage, 0xFFFF)
        end
        return o
    end
end

return {
    roll = {
        codes = { "R" },
        element = "null",
        family = "summon",
        class = "mega",
        rarity = 2,
        mb = 0,
        damage = 60,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = { "dimming", "has_damage", "navi" },
        navi = make_navi_hook(roll_ctrl),
    } :: ChipSpec,
    gutsman = {
        codes = { "G" },
        element = "null",
        family = "summon",
        class = "mega",
        rarity = 2,
        mb = 0,
        damage = 40,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = { "dimming", "has_damage", "navi" },
        navi = make_navi_hook(guts_ctrl),
    } :: ChipSpec,
}
