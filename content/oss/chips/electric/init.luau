--!strict
-- Atk37 orbits the caster. Atk38 travels between panel centers, picking
-- a new direction after each step. Both inflict Drain on contact.
local collision = require("../rules/collision")
local strike = require("../lib/strike")
local sparks = require("../lib/sparks")
local drain = require("../lib/drain")

local ORB = asset.sprite("quake-capsule") -- Spr 107, animation 0
local SOUND = asset.sound("electric-orb")
local SPEED = { 0xAAAA, 0xCCCC, 0x10000 }
local RING = { { 1, 0 }, { 1, -1 }, { 0, -1 }, { -1, -1 }, { -1, 0 }, { -1, 1 }, { 0, 1 }, { 1, 1 } }

type Shot = { tier: number, orbit: boolean, steps: number, tx: number, ty: number }

local function advance_straight(me: Object, s: Shot): boolean
    local tx, ty = field.center(s.tx, s.ty)
    local speed = SPEED[s.tier]
    local dx = math.clamp(tx - me.pos.x, -speed, speed)
    me.pos = Vec3.new(me.pos.x + dx, me.pos.y, 0x0E_0000)
    me:set_panel_from_coordinates()
    if me.pos.x == tx then
        if not field.valid(me.panel_x, me.panel_y) then
            return false
        end
        s.steps -= 1
        if s.steps == 0 then
            return false
        end
        s.tx = me.panel_x + me.facing
    end
    if me.timer > 0 and me.timer % 15 == 0 then
        battle.play_sound(SOUND)
    end
    return true
end

local function orbit(me: Object, s: Shot): boolean
    local user = me.related1
    if not user or not user.active or user.related1 ~= me or me.timer >= 5 * (8 * s.tier + 1) then
        return false
    end
    if me.timer % 5 == 0 then
        local off = RING[1 + (me.timer // 5) % 8]
        local x, y = user.panel_x + off[1] * me.facing, user.panel_y + off[2]
        me.panel_x, me.panel_y = x, y
        me.visible = field.valid(x, y)
        if me.visible then
            me:set_coordinates_from_panel()
        end
        battle.play_sound(SOUND)
    end
    return true
end

local ball = new.kind {
    id = "electric/ball",
    pool = "attack",
    state = { tier = "u8", orbit = "bool", steps = "u8", tx = "u8", ty = "u8" },
    update = function(me: Object)
        if battle.over() then
            me:destroy()
            return
        end
        local s = me.state :: Shot
        if me.lifecycle == "init" then
            if not me:create_collision() then
                me:free()
                return
            end
            me:set_coordinates_from_panel()
            if not s.orbit then
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0x0E_0000)
            end
            me.sprite:load(ORB)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(1 - me.alliance)
            me.sprite:set_animation(0)
            me.visible = true
            me.element = 3
            me:setup_collision(collision.attack, collision.ally_and_obstacle, 2)
            me.collision:set_hit_effect(sparks.elec)
            me.timer = if s.orbit then 0 else 1
            me:set_lifecycle("update")
        else
            if me.visible then
                local c = me.collision
                c:remove()
                if c.hit_flags ~= 0 then
                    drain(me)
                    me:hit_spark()
                    me:destroy()
                    return
                end
            end
            me.timer += 1
            me.sprite:step()
        end
        local active = if s.orbit then orbit(me, s) else advance_straight(me, s)
        if not active then
            me:destroy()
            return
        end
        if me.visible then
            me.collision.panel_x, me.collision.panel_y = me.panel_x, me.panel_y
            me.collision:present()
            field.highlight(me.panel_x, me.panel_y)
        end
    end,
}

local function spawn(me: Object, tier: number, ring: boolean): Object?
    local x, y = me.panel_x + me.facing, me.panel_y
    if not field.valid(x, y) then
        return nil
    end
    local o = battle.spawn(ball, me.pos)
    if o then
        o.alliance, o.flip = me.alliance, me.flip
        o.panel_x, o.panel_y = x, y
        o:set_damage_word(strike.power(me))
        o.related1 = me
        local s = o.state :: Shot
        s.tier, s.orbit = tier, ring
        s.steps = if ring then 0 else tier + 1
        s.tx, s.ty = if ring then x else x + me.facing, y
    end
    return o
end

local function electric(id: string, codes: { string }, tier: number, ring: boolean): ChipSpec
    return {
        codes = codes, element = "elec", family = "elec", class = "standard",
        rarity = tier - 1, damage = if ring then 100 else 60 + tier * 30, flags = { "has_damage" },
        action = new.action {
            id = id,
            state = { timer = "u8" },
            update = function(me: Object, s: { timer: number })
                if me.step_init == 0 then
                    me:set_status("using_action", true)
                    me:set_animation(if ring then 1 else 4)
                    if ring then
                        me.related1 = spawn(me, tier, true)
                    end
                    s.timer = 0
                    me.step_init = 4
                    return
                end
                s.timer += 1
                if ring then
                    local o = me.related1
                    if not o or not o.active then
                        me.related1 = nil
                        me:exit_attack()
                    end
                elseif s.timer == 3 then
                    spawn(me, tier, false)
                elseif s.timer == 63 then
                    me:exit_attack()
                end
            end,
        },
    }
end

return {
    thunder1 = electric("thunder1", { "A", "G", "H", "S", "*" }, 1, false),
    thunder2 = electric("thunder2", { "C", "F", "I", "L", "*" }, 2, false),
    thunder3 = electric("thunder3", { "D", "F", "G", "K", "N" }, 3, false),
    ringzap1 = electric("ringzap1", { "G", "H", "N", "P", "*" }, 1, true),
    ringzap2 = electric("ringzap2", { "C", "E", "J", "L", "*" }, 2, true),
    ringzap3 = electric("ringzap3", { "A", "B", "O", "R", "T" }, 3, true),
}
