--!strict
-- per side, separate from the four places for cubes and mines.
local dim = require("../../lib/dim")
local panels = require("../../lib/panels")
local api = require("../../rules/api")
local collision = require("../../rules/collision")
local effects = require("../../lib/effects")
local slot = {}

function slot.release(o: Object)
    local state = api.state(o.alliance)
    if state.summon == o then
        state.summon = nil
    end
    o.related1 = nil
    o:destroy()
end

function slot.clear(side: number, run_while_paused: boolean?)
    local old = api.state(side).summon
    if old and old.active then
        -- The replacement may arrive in the same frame. Unregister the
        -- old hitbox before testing whether that panel is still occupied.
        if old.has_collision then
            old.collision:remove()
        end
        local linked1, linked2 = old.related1, old.related2
        if run_while_paused then
            if linked1 and linked1.active then
                linked1:free()
            end
            if linked2 and linked2.active then
                linked2:free()
            end
        end
        local fx = battle.effect(old.pos, effects.deletion, side)
        if run_while_paused and fx then
            fx.run_while_paused = true
        end
        slot.release(old)
    end
end

function slot.spawn(kind: Kind, me: Object, x: number, y: number, tier: number): Object?
    local o = battle.spawn(kind, me.pos)
    if o then
        o.alliance, o.flip = me.alliance, me.flip
        o.panel_x, o.panel_y = x, y
        o:set_coordinates_from_panel()
        o:set_damage_word(me.damage)
        o.state.tier = tier
        o.run_while_dimmed = true
        api.state(me.alliance).summon = o
    end
    return o
end

function slot.arm(o: Object, hp: number, neutral: boolean?): boolean
    if not o:create_collision() then
        slot.release(o)
        return false
    end
    o.hp, o.max_hp = hp, hp
    o.run_while_dimmed = false
    if neutral then
        o:setup_collision(collision.obstacle_self, collision.rock_target, 0)
    else
        o:setup_collision(collision.summon_self, collision.summon_target, 0)
    end
    o.collision.self_damage = 0
    o.collision:present()
    return true
end

function slot.broken(o: Object): boolean
    o.collision:remove()
    return not field.solid(o.panel_x, o.panel_y) or bit32.btest(o.collision.hit_flags, 2) or o:take_damage(2) < 0
end

function slot.in_front(id: string, kind: Kind, tier: number, wait: number, hold: number): DimHook
    return dim.sequence("field/" .. id .. tier, wait + hold, function(me: Object, user: Object, t: number)
        if t == 0 then
            slot.clear(me.alliance)
        end
        if t == wait then
            local x, y = user.panel_x + user.facing, user.panel_y
            if panels.open(x, y) then
                slot.spawn(kind, me, x, y, tier)
            end
        end
    end)
end

return slot
