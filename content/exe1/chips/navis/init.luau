--!strict
-- EXE1 vertical-slice Navi chips: Roll (`0x0A0`, code R, 60 damage + 60 heal) and GutsMan (`0x0A3`, code G, 40 damage + cracks enemy panels).

local dimming_chips = require("@exelib/dimming")
local collision = require("../rules/collision")
local hitbox = require("../lib/hitbox")
local sparks = require("../lib/sparks")
local regions = require("@exelib/regions")

local ROLL_SPRITE = asset.sprite("roll")
local HEART_SPRITE = asset.sprite("roll-heart")
local GUTSMAN_SPRITE = asset.sprite("gutsman")

local APPEAR_SOUND = asset.sound("navi-appear")
local HEAL_SOUND = asset.sound("sfx-recover")
local CRACK_SOUND = asset.sound("panel-crack")
local HIT_SOUND = asset.sound("damage")

type CtrlState = { user: Object?, damage: number }

local function find_opponent(side: number): Object?
    return battle.player(1 - side)
end

-- Roll controller: dims, spawns Roll briefly, strikes opponent's current panel, and heals user 60 HP.
local roll_ctrl = new.kind {
    id = "roll-controller",
    pool = "effect",
    state = { user = "object", damage = "u16" },
    update = dimming_chips.phases {
        name = "Roll",
        effect = function(me: Object)
            local st = me.state :: CtrlState
            if me.phase_init == 0 then
                me.sprite:load(ROLL_SPRITE)
                me.sprite:set_animation(0)
                me.visible = true
                local target = find_opponent(me.alliance)
                local tx = if target then target.panel_x else (if me.alliance == 0 then 5 else 2)
                local ty = if target then target.panel_y else 2
                local cx, cy = field.center(tx, ty)
                me.pos = Vec3.new(cx, cy, 0)
                me.panel_x, me.panel_y = tx, ty
                battle.play_sound(APPEAR_SOUND)
                me.timer = 0
                me.phase_init = 4
            end
            me.sprite:step()
            me.timer += 1
            if me.timer == 10 then
                me.sprite:set_animation(1)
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
                    me.sprite:load(HEART_SPRITE)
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

-- GutsMan controller: dims, cracks all opposing panels, and hits opposing field panels for 40 + bonus.
local guts_ctrl = new.kind {
    id = "gutsman-controller",
    pool = "effect",
    state = { user = "object", damage = "u16" },
    update = dimming_chips.phases {
        name = "GutsMan",
        effect = function(me: Object)
            local st = me.state :: CtrlState
            if me.phase_init == 0 then
                me.sprite:load(GUTSMAN_SPRITE)
                me.sprite:set_animation(0)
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
                me.sprite:set_animation(2)
                battle.shake_camera(2, 18)
                battle.play_sound(CRACK_SOUND)
                for y = 1, 3 do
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
            elseif me.timer >= 38 then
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
