--!strict
-- Atk24 takes the target column and the user's row once on deployment.
-- The rain follows the cloud between the centers of the outside rows.
local collision = require("../../rules/collision")
local sparks = require("../../lib/sparks")
local dim = require("../../lib/dim")
local slot = require("./slot")
local CLOUD = asset.sprite("cloud")
local RAIN = new.effect { id = "field/rain", sprite = asset.sprite("rain"), anim = 0, palette = 0, steps = 15 }
local SPAWN, DROP = asset.sound("cloud"), asset.sound("rain")
local SPEED = { 0x4CCC, 0x8000, 0xB333 }
type State = { tier: number, tx: number, vy: number, hit: boolean }

local cloud = new.kind {
    id = "field/cloud",
    pool = "attack",
    state = { tier = "u8", tx = "u8", vy = "i32", hit = "bool" },
    update = function(me: Object)
        local s = me.state :: State
        if battle.over() then
            slot.release(me)
            return
        end
        if me.lifecycle == "init" then
            me.sprite:load(CLOUD)
            me.sprite:set_animation(0)
            me.sprite:set_flip(1 - me.alliance)
            me.visible = true
            me:set_lifecycle("update")
            me.timer = 23
            battle.play_sound(SPAWN)
        end
        me.sprite:step()
        if me.action == 0 then
            me.timer -= 1
            if me.timer == 0 then
                me:set_action(4)
                me.sprite:set_animation(1)
            end
        elseif me.action == 4 then
            local tx = field.center(s.tx, me.panel_y)
            local x = me.pos.x + math.clamp(tx - me.pos.x, -0x04_0000, 0x04_0000)
            me.pos = Vec3.new(x, me.pos.y, 0)
            if x == tx then
                me.panel_x = s.tx
                me:set_action(8)
                me.timer = 20
            end
        elseif me.action == 8 then
            me.timer -= 1
            if me.timer > 0 then
                return
            end
            if not me:create_collision() then
                slot.release(me)
                return
            end
            me.run_while_dimmed = false
            me.element = 2
            me:setup_collision(collision.attack, collision.ally_and_obstacle, 2)
            me.collision:set_hit_effect(sparks.aqua)
            me.collision:present()
            me.sprite:set_animation(2)
            s.vy = SPEED[s.tier] * (if battle.rng() % 2 == 0 then -1 else 1)
            me:set_action(12)
            me.timer = 255
        else
            local c = me.collision
            c:remove()
            if not s.hit and c.hit_flags ~= 0 then
                me:hit_spark()
                s.hit = true
            end
            if me.timer % 15 == 0 then
                battle.effect(me.pos, RAIN, me.alliance)
                battle.play_sound(DROP)
            end
            me.timer -= 1
            if me.timer == 0 then
                slot.release(me)
                return
            end
            local _, top = field.center(s.tx, 1)
            local _, bottom = field.center(s.tx, 3)
            local y = math.clamp(me.pos.y + s.vy, top, bottom)
            if y == top or y == bottom then
                s.vy = -s.vy
            end
            me.pos = Vec3.new(me.pos.x, y, 0)
            local _, row = field.panel_at(me.pos.x, y, me.alliance)
            if row ~= me.panel_y then
                me.panel_y, c.panel_y = row, row
                s.hit = false
            end
            if not s.hit then
                c:present()
            end
        end
    end,
}

return function(id: string, tier: number): DimHook
    return dim.sequence("field/" .. id, 21 + 48, function(me: Object, user: Object, t: number)
        if t == 0 then
            slot.clear(me.alliance)
        elseif t == 21 then
            local target = battle.player(1 - me.alliance)
            if target and target.active then
                local o = slot.spawn(cloud, me, user.panel_x, user.panel_y, tier)
                if o then
                    o.state.tx = target.panel_x
                end
            end
        end
    end)
end
