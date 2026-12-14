--!strict
-- cubes and mines. The update list is already in allocation order.
local dim = require("../../lib/dim")
local panels = require("../../lib/panels")
local strike = require("../../lib/strike")
local collision = require("../../rules/collision")
local slide = require("./slide")

local ROCK, ICE, MINE = asset.sprite("rock"), asset.sprite("ice-cube"), asset.sprite("mine")
local RISE = asset.sound("fade")
local shatter = require("../../lib/shatter")
local ARM, BOOM = asset.sound("mine"), asset.sound("hit-bomb")
local BURST = new.effect { id = "field/mine-burst", sprite = asset.sprite("gaia-wave"), anim = 0, palette = 0, steps = 22 }
local LARGE = new.effect { id = "field/mine-large", sprite = asset.sprite("mine-blast"), anim = 0, palette = 0, steps = 12 }
local states = { tier = "u8", ice = "bool", direction = "i8", distance = "u8" }
type State = SlideState & { tier: number, ice: boolean }

local function cube(me: Object, s: State)
    if me.lifecycle == "init" then
        me:set_coordinates_from_panel()
        me.sprite:load(if s.ice then ICE else ROCK)
        me.sprite.shadow = "ground"
        me.sprite:set_animation(0)
        me.visible = true
        me:set_lifecycle("update")
        battle.play_sound(RISE)
    end
    me.sprite:step()
    if not me.has_collision then
        if me.sprite.steps < (if s.ice then 16 else 13) then
            return
        end
        if not me:create_collision() then
            me:free()
            return
        end
        -- B6XJ OV9 0x021AC26C: Atk25 obstacles set obj+0x26=1 so dimmed attacks shatter them live.
        me.run_while_dimmed = true
        me.hp, me.max_hp = 100, 100
        me.element = if s.ice then 2 else 0
        me.sprite:set_animation(1)
        me:setup_collision(collision.obstacle_self, collision.rock_target, 0)
        me.collision.self_damage = 0
        me.timer = 900
    else
        local c = me.collision
        c:remove()
        if battle.dimmed() then
            if bit32.btest(c.hit_flags, 2) or me:take_damage(2) < 0 then
                shatter(me, s.ice, nil, true)
                return
            end
            me.collision:present()
            return
        end
        me.timer -= 1
        slide.push(me, s)
        if me.timer == 0 or not field.solid(me.panel_x, me.panel_y)
            or bit32.btest(c.hit_flags, 2) or (s.distance == 0 and me:take_damage(2) < 0)
            or not slide.move(me, s, true, s.ice) then
            shatter(me, s.ice)
            return
        end
    end
    me.collision:present()
end

local function mine(me: Object, s: State)
    if me.lifecycle == "init" then
        me:set_coordinates_from_panel()
        me.sprite:load(MINE)
        me.sprite.shadow = "with_sprite"
        me.sprite:set_flip(1 - me.alliance)
        me.sprite.palette = s.tier - 1
        me.sprite:set_animation(0)
        me.visible = true
        me.timer = 30
        me:set_lifecycle("update")
    end
    if me.action == 0 then
        me.timer -= 1
        if me.timer == 0 then
            me.visible = false
            me.run_while_dimmed = false
            me:set_action(4)
        end
    elseif me.action == 4 then
        if strike.occupied(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
            me.visible = true
            me.timer = 2
            me:set_action(8)
        end
    else
        me.timer -= 1
        if me.timer == 0 then
            strike.panel(me, me.panel_x, me.panel_y, me.damage, 0, 2)
            -- OV9 0x021AE468: normal detonation spawns Fx00[36] (gaia-wave) at z=0 for all 3 tiers.
            battle.effect(Vec3.new(me.pos.x, me.pos.y, 0), BURST, me.alliance)
            battle.play_sound(BOOM)
            me:free()
        end
    end
end

local placed = new.kind {
    id = "field/placed",
    pool = "attack",
    state = states,
    update = function(me: Object)
        local s = me.state :: State
        if battle.over() then
            me:destroy()
        elseif s.tier == 0 then
            cube(me, s)
        else
            mine(me, s)
        end
    end,
}

local function place(me: Object, x: number, y: number, ice: boolean, tier: number)
    local slots = battle.objects_of(placed)
    if #slots >= 4 then
        local oldest = slots[1]
        if oldest.has_collision then
            oldest.collision:remove()
            shatter(oldest, (oldest.state :: State).ice)
        else
            -- Evicting a placed mine spawns Fx00[37] (mine-blast).
            if (oldest.state :: State).tier > 0 then
                battle.effect(Vec3.new(oldest.pos.x, oldest.pos.y, 0), LARGE, oldest.alliance)
                battle.play_sound(BOOM)
            end
            oldest:free()
        end
    end
    local cx, cy = field.center(x, y)
    local o = battle.spawn_at_end(placed, Vec3.new(cx, cy, 0))
    if o then
        o.panel_x, o.panel_y = x, y
        o.alliance, o.flip = me.alliance, me.flip
        o.run_while_dimmed = true
        o:set_damage_word(me.damage)
        local s = o.state :: State
        s.ice, s.tier = ice, tier
    end
end

local function shuffle_mine(tier: number): DimHook
    return dim.sequence("field/mine" .. tier, 150, function(me: Object, user: Object, t: number)
        if t == 0 then
            me.sprite:load(MINE)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(1 - me.alliance)
            me.sprite.palette = tier - 1
            me.sprite:set_animation(0)
            -- OV9 Dim21_Mine (0x021B5B68): waits 60f hidden, then shuffles on enemy panels at z=0.
            me.visible = false
            me.pos = Vec3.new(user.pos.x, user.pos.y, 0)
        elseif t < 60 then
            -- hidden pre-shuffle wait
        elseif t < 120 then
            if t % 4 == 0 then
                local free = panels.candidates(me.alliance, true)
                if #free == 0 then
                    me.visible = false
                    return
                end
                local p = free[1 + battle.rng_positive() % #free]
                me.panel_x, me.panel_y = p.x, p.y
                local cx, cy = field.center(p.x, p.y)
                me.pos = Vec3.new(cx, cy, 0)
                battle.play_sound(ARM)
            end
            me.visible = (t % 4) < 2
        elseif t == 120 then
            local free = panels.candidates(me.alliance, true)
            if me.panel_x ~= 0 and #free > 0 then
                me.visible = false
                place(me, me.panel_x, me.panel_y, false, tier)
            else
                me.visible = false
            end
        end
    end)
end

return {
    -- Dim0B_Cube: RockCube scatters up to 3 cubes randomly;
    -- IceCube places 1 cube directly in front of the user.
    rock = dim.sequence("field/rock", 60, function(me: Object, _user: Object, t: number)
        if t ~= 0 then
            return
        end
        local free = panels.shuffle(panels.candidates(me.alliance, false))
        for i = 1, math.min(3, #free) do
            place(me, free[i].x, free[i].y, false, 0)
        end
    end),
    ice = dim.sequence("field/ice", 60, function(me: Object, user: Object, t: number)
        local x, y = user.panel_x + user.facing, user.panel_y
        if t == 0 and panels.open(x, y) then
            place(me, x, y, true, 0)
        end
    end),
    mine = shuffle_mine,
    -- B6XJ OV0 0x02068EAC: despawn all 4-slot field objects (RockCube, IceCube, Mine) on FINAL MATCH.
    clear_all = function()
        for _, o in battle.objects_of(placed) do
            if o.active then
                if o.has_collision then
                    o.collision:remove()
                end
                local s = o.state :: State
                if s.tier == 0 then
                    shatter(o, s.ice, nil, true)
                else
                    o:free()
                end
            end
        end
    end,
}
