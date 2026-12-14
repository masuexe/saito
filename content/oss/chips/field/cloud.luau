--!strict
-- Atk24 takes the target column and the user's row once on deployment.
-- The rain follows the cloud between the centers of the outside rows.
local collision = require("../../rules/collision")
local sparks = require("../../lib/sparks")
local dim = require("../../lib/dim")
local slot = require("./slot")
local CLOUD = asset.sprite("cloud")
local RAIN_SPR = asset.sprite("rain")
local SPAWN, DROP = asset.sound("cloud"), asset.sound("rain")
local SPEED = { 0x4CCC, 0x8000, 0xB333 }
local CLOUD_Z = 0x42_0000
local RAIN_Z_DROP = 0x1E_0000
local SPAWN_X_OFF = 0x1C_0000
type State = { tier: number, tx: number, vy: number, hit: boolean }

local rain_child = new.kind {
    id = "field/rain",
    pool = "effect",
    update = function(me: Object)
        local parent = me.related1
        if not parent or not parent.active or battle.over() then
            me:free()
            return
        end
        if me.lifecycle == "init" then
            me.sprite:load(RAIN_SPR)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_animation(0)
            me.visible = true
            me.timer = 1
            me:set_lifecycle("update")
        end
        me.sprite:step()
        me.timer -= 1
        if me.timer == 0 then
            battle.play_sound(DROP)
            me.timer = 15
        end
        me.pos = Vec3.new(parent.pos.x, parent.pos.y, parent.pos.z - RAIN_Z_DROP)
    end,
}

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
            me.sprite.shadow = "ground"
            me.sprite:set_animation(0)
            me.sprite:set_flip(1 - me.alliance)
            me.pos = Vec3.new(me.pos.x + me.facing * SPAWN_X_OFF, me.pos.y, CLOUD_Z)
            me.visible = true
            -- Atk24_Cloud (`OV9 0x021ABF2E`): clears run_while_dimmed immediately on Phase 0.
            me.run_while_dimmed = false
            me:set_lifecycle("update")
            me.timer = 23
            battle.play_sound(SPAWN)
            return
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
            me.pos = Vec3.new(x, me.pos.y, CLOUD_Z)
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
            local r = battle.spawn(rain_child, Vec3.new(me.pos.x, me.pos.y, CLOUD_Z - RAIN_Z_DROP))
            if r then
                r.related1 = me
                me.related1 = r
            end
            s.vy = SPEED[s.tier] * (if battle.rng() % 2 == 0 then -1 else 1)
            me:set_action(12)
            me.timer = 255
        else
            local c = me.collision
            c:remove()
            if not s.hit and c.hit_flags ~= 0 then
                -- OV9 0x021ABECE: hit spark spawns at target body height (z = 16px), not CLOUD_Z.
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
                me:hit_spark()
                me.pos = Vec3.new(me.pos.x, me.pos.y, CLOUD_Z)
                s.hit = true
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
            me.pos = Vec3.new(me.pos.x, y, CLOUD_Z)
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
