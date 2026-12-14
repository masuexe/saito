--!strict
-- Dim28 / Atk4E. The egg avoids occupied tiles on placement. Once it
-- hatches, the enemy's tile is also a valid destination for a hop.
local dim = require("../../lib/dim")
local panels = require("../../lib/panels")
local slot = require("./slot")
local collision = require("../../rules/collision")
local drain = require("../../lib/drain")
local sparks = require("../../lib/sparks")
local effects = require("../../lib/effects")

local EGG, SNAKE, FIRE = asset.sprite("snake-egg"), asset.sprite("snake"), asset.sprite("snake-fire")
local HATCH = asset.sound("snake")
local ELEMENT = { 4, 3, 1 }
local SPARK = { sparks.wood, sparks.elec, sparks.fire }
local STEPS = { { -1, 0 }, { 1, 0 }, { 0, -1 }, { 0, 1 } }
type State = { tier: number, hops: number, tx: number, ty: number }

local fire_puddle = new.kind {
    id = "field/snake-fire",
    pool = "effect",
    state = { timer = "u16", hit = "bool" },
    update = function(me: Object)
        local s = me.state :: { timer: number, hit: boolean }
        if me.lifecycle == "destroy" or battle.over() then
            me:destroy()
            return
        end
        if me.lifecycle == "init" then
            if not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            if not me:create_collision() then
                me:free()
                return
            end
            me:set_coordinates_from_panel()
            me.sprite:load(FIRE)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(1 - me.alliance)
            me.sprite:set_animation(4)
            me.visible = true
            me.element = 1
            me:set_damage_word(100)
            me:setup_collision(collision.attack, collision.ally_and_obstacle, 2)
            me.collision:set_hit_effect(sparks.fire)
            s.timer = 200
            s.hit = false
            me:set_lifecycle("update")
            me.collision:present()
            return
        end
        me.sprite:step()
        if not s.hit then
            me.collision:remove()
            if me.collision.hit_flags ~= 0 then
                me:hit_spark()
                s.hit = true
            end
        end
        s.timer -= 1
        if s.timer == 0 or not field.solid(me.panel_x, me.panel_y) then
            me:destroy()
            return
        end
        if not s.hit then
            me.collision:present()
        end
    end,
}

local function spawn_fire_puddle(me: Object)
    local o = battle.spawn(fire_puddle, Vec3.zero)
    if o then
        o.alliance, o.flip = me.alliance, me.flip
        o.panel_x, o.panel_y = me.panel_x, me.panel_y
    end
end

local function choose(me: Object, s: State): boolean
    local tiles: { { x: number, y: number } } = {}
    for _, step in STEPS do
        local x, y = me.panel_x + step[1] * me.facing, me.panel_y + step[2]
        local p = field.panel(x, y)
        if p and p.alliance ~= me.alliance and field.solid(x, y) and not bit32.btest(field.flags(x, y), 0x0080_0000) then
            table.insert(tiles, { x = x, y = y })
        end
    end
    if #tiles == 0 then
        return false
    end
    local tile = tiles[1 + battle.rng_positive() % #tiles]
    s.tx, s.ty = tile.x, tile.y
    if s.tx ~= me.panel_x then
        me.sprite:set_flip(if s.tx > me.panel_x then 1 else 0)
    end
    local dx, dy = s.tx - me.panel_x, s.ty - me.panel_y
    me.vel = Vec3.new(dx * 0x19999, dy * 0xF5C2, 0)
    me.timer = 25
    return true
end

local function vanish(me: Object)
    battle.effect(me.pos, effects.small_puff, me.alliance)
    slot.release(me)
end

local function hatch(me: Object, s: State)
    if not me:create_collision() then
        slot.release(me)
        return
    end
    me.run_while_dimmed = false
    me.sprite:load(SNAKE)
    me.sprite:set_flip(1 - me.alliance)
    me.sprite:set_animation(1)
    me.sprite.palette = s.tier - 1
    me.sprite.shadow = "ground"
    me.element = ELEMENT[s.tier]
    me:setup_collision(collision.attack_object, collision.player_target, 2)
    me.collision:set_hit_effect(SPARK[s.tier])
    if s.tier == 3 then
        spawn_fire_puddle(me)
    end
    me.collision:present()
    battle.play_sound(HATCH)
    me.timer, s.hops = 0, 16
end

local snake = new.kind {
    id = "field/snake",
    pool = "attack",
    state = { tier = "u8", hops = "u8", tx = "u8", ty = "u8" },
    update = function(me: Object)
        local s = me.state :: State
        if battle.over() then
            slot.release(me)
            return
        end
        if me.lifecycle == "init" then
            me.sprite:load(EGG)
            me.sprite:set_flip(1 - me.alliance)
            me.sprite:set_animation(0)
            me.sprite.palette = s.tier - 1
            me.sprite.shadow = "with_sprite"
            me.visible = true
            me.hp, me.max_hp = 30, 30
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0xA0_0000)
            -- B6XJ OV9 0x021B203A: OSS Atk4E clears run_while_dimmed on init so the egg drops AFTER dimming ends.
            me.run_while_dimmed = false
            me:set_lifecycle("update")
            return
        end
        me.sprite:step()
        if not me.has_collision then
            me.pos = Vec3.new(me.pos.x, me.pos.y, me.pos.z - 0x08_0000)
            if me.pos.z == 0 then
                hatch(me, s)
            end
            return
        end
        local c = me.collision
        c:remove()
        if bit32.btest(c.hit_flags, 0x3F80_0001) then
            if s.tier == 2 then
                drain(me)
            end
            me:hit_spark()
            vanish(me)
            return
        end
        if me:take_damage(2) < 0 or not field.solid(me.panel_x, me.panel_y)
            or (me.timer == 0 and (s.hops == 0 or not choose(me, s))) then
            vanish(me)
            return
        end
        me.timer -= 1
        if me.timer == 0 then
            me.panel_x, me.panel_y = s.tx, s.ty
            me:set_coordinates_from_panel()
            s.hops -= 1
        else
            me.pos = Vec3.new(me.pos.x + me.vel.x, me.pos.y + me.vel.y, 0)
            me.panel_x, me.panel_y = field.panel_at(me.pos.x, me.pos.y, me.alliance)
        end
        c.panel_x, c.panel_y = me.panel_x, me.panel_y
        c:present()
    end,
}

return function(tier: number): DimHook
    return dim.sequence("field/snakegg" .. tier, 48 + 60, function(me: Object, _user: Object, t: number)
        if t == 0 then
            slot.clear(me.alliance)
        elseif t == 48 then
            local free = panels.candidates(me.alliance, true)
            if #free == 0 then
                local target = battle.player(1 - me.alliance)
                if target and target.active and field.solid(target.panel_x, target.panel_y) then
                    slot.spawn(snake, me, target.panel_x, target.panel_y, tier)
                end
            else
                local tile = free[1 + battle.rng_positive() % #free]
                slot.spawn(snake, me, tile.x, tile.y, tier)
            end
        end
    end)
end
