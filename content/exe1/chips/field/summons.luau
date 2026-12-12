--!strict
-- One navi+0x50 field summon per side. The relay, idol, candle and
-- countdown bomb replace one another, without consuming a cube slot.
local dim = require("../../lib/dim")
local panels = require("../../lib/panels")
local collision = require("../../rules/collision")
local strike = require("../../lib/strike")
local slide = require("./slide")
local deploy = require("./drone")
local effects = require("../../lib/effects")

local BOMB, CANDLE, IDOL, RELAY = 1, 2, 3, 4
local SHEETS = { asset.sprite("time-bomb"), asset.sprite("candle"), asset.sprite("anubis"), asset.sprite("remobit") }
local HP = { { 10, 10, 10 }, { 20, 50, 10 }, { 100 }, { 10, 10, 10 } }
local PERIOD = { 30, 12, 8 }
local LAND = asset.sound("gutsman-smash")
local BOOM = asset.sound("hit-bomb")
local COUNT = asset.sound("bomb-count")
local ALARM = asset.sound("bomb-alarm")
local SMALL = new.effect { id = "field/bomb-pop", sprite = asset.sprite("bomb-blast"), anim = 0, palette = 0, steps = 29 }

-- Eff11. One front per row, advancing a panel every eight live ticks.
local blast = new.kind {
    id = "field/bomb-wave",
    pool = "attack",
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.timer = 0
            me:set_lifecycle("update")
        end
        if me.timer == 0 then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            strike.effect(me.panel_x, me.panel_y, effects.deletion, me.alliance)
            strike.panel(me, me.panel_x, me.panel_y, me.damage, 0, 2)
            battle.play_sound(BOOM)
            me.panel_x += me.facing
            me.timer = 8
        end
        me.timer -= 1
    end,
}

local function explode(me: Object)
    for y = 1, 3 do
        local row = battle.spawn(blast, me.pos)
        if row then
            row.panel_x, row.panel_y = me.panel_x, y
            row.alliance, row.flip = me.alliance, me.flip
            row:set_damage_word(me.damage)
        end
    end
    me:destroy()
end

local function remove(me: Object)
    local s = me.state
    if s.which == RELAY then
        me.related1 = nil
    end
    battle.effect(me.pos, if s.which == BOMB then SMALL else effects.deletion, me.alliance)
    battle.play_sound(BOOM)
    me:destroy()
end

local PUFF = asset.sprite("small-puff")
local fumes = new.kind {
    id = "field/poison",
    pool = "effect",
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(PUFF)
            me.sprite:set_animation(0)
            me.visible = true
            me.timer = 16
            me:set_lifecycle("update")
        end
        me.pos = Vec3.new(me.pos.x, me.pos.y, me.pos.z + 0x02_0000)
        me.sprite:step()
        me.timer -= 1
        if me.timer == 0 then
            me:free()
        end
    end,
}

local function poison(me: Object, t: number)
    local enemy = battle.player(1 - me.alliance)
    if enemy and enemy.active and enemy.hp > 0 then
        if t % 2 == 1 then
            enemy:subtract_hp(1)
        end
        if t % 16 == 0 then
            battle.spawn(fumes, enemy.pos)
        end
    end
end

type State = SlideState & { which: number, tier: number }
local function land(me: Object, s: State)
    if not me:create_collision() then
        me:free()
        return
    end
    me:setup_collision(collision.obstacle_self, collision.rock_target, 0)
    me.collision.self_damage = 0
    me.collision:present()
    me.run_while_dimmed = false
    me.timer = 0
    if s.which == BOMB then
        me.sprite:set_animation(1)
        battle.play_sound(COUNT)
    elseif s.which == RELAY or s.which == IDOL then
        battle.play_sound(LAND)
        battle.shake_camera(2, 30)
        if s.which == RELAY then
            deploy(me, s.tier)
        end
    end
end

local summon = new.kind {
    id = "field/summon",
    pool = "attack",
    state = { which = "u8", tier = "u8", direction = "i8", distance = "u8" },
    update = function(me: Object)
        local s = me.state :: State
        if battle.over() then
            me:destroy()
            return
        end
        if me.lifecycle == "init" then
            me:set_coordinates_from_panel()
            me.sprite:load(SHEETS[s.which])
            me.sprite:set_flip(me.alliance)
            me.sprite:set_animation(if s.which == RELAY then 4 else 0)
            me.visible = true
            me.hp = HP[s.which][s.tier]
            me.max_hp = me.hp
            if s.which == RELAY or s.which == IDOL then
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0xA0_0000)
                me.sprite.shadow = "ground"
            elseif s.which == CANDLE then
                me.sprite.palette = s.tier - 1
            end
            me:set_lifecycle("update")
        end
        me.sprite:step()
        if not me.has_collision then
            if me.pos.z > 0 then
                me.pos = Vec3.new(me.pos.x, me.pos.y, me.pos.z - 0x08_0000)
                if me.pos.z > 0 then
                    return
                end
            end
            if s.which ~= BOMB or me.sprite.steps >= 28 then
                land(me, s)
            end
            return
        end
        me.collision:remove()
        me.timer += 1
        local t = me.timer
        if s.which == BOMB then
            slide.push(me, s)
        end
        if t > 3000 or not field.solid(me.panel_x, me.panel_y)
            or bit32.btest(me.collision.hit_flags, 2)
            or (s.distance == 0 and me:take_damage(2) < 0)
            or not slide.move(me, s, false, false) then
            remove(me)
            return
        end
        if s.which == CANDLE then
            local user = battle.player(me.alliance)
            if user and user.active and user.hp > 0 and user.hp < user.max_hp and t % PERIOD[s.tier] == 0 then
                user:heal(1, true)
            end
        elseif s.which == IDOL then
            poison(me, t)
        elseif s.which == BOMB then
            if t >= 190 then
                explode(me)
                return
            elseif t % 60 == 0 then
                me.sprite:set_animation(t // 60 + 1)
                battle.play_sound(if t == 180 then ALARM else COUNT)
            end
        end
        me.collision:present()
    end,
}

local function cast(id: string, which: number, tier: number): DimHook
    local delay = if which == CANDLE then 0 else 21
    local hold = if which == CANDLE or which == BOMB then 60 else 96
    return dim.sequence("field/" .. id, delay + hold, function(me: Object, user: Object, t: number)
        if t == 0 then
            for _, old in battle.objects_of(summon) do
                if old.alliance == me.alliance then
                    if old.has_collision then
                        old.collision:remove()
                    end
                    remove(old)
                end
            end
        end
        if t ~= delay then
            return
        end
        local x, y = user.panel_x + user.facing, user.panel_y
        if which == BOMB then
            local free = panels.candidates(me.alliance, true, true)
            if #free == 0 then
                return
            end
            local p = free[1 + battle.rng_positive() % #free]
            x, y = p.x, p.y
        elseif not panels.open(x, y) then
            return
        end
        local o = battle.spawn(summon, user.pos)
        if o then
            o.alliance, o.flip = user.alliance, user.flip
            o.panel_x, o.panel_y = x, y
            o:set_damage_word(me.damage)
            local s = o.state :: State
            s.which, s.tier = which, tier
            o.run_while_dimmed = true
        end
    end)
end

return {
    bomb = function(tier: number): DimHook return cast("timebom" .. tier, BOMB, tier) end,
    candle = function(tier: number): DimHook return cast("candle" .. tier, CANDLE, tier) end,
    relay = function(tier: number): DimHook return cast("remobit" .. tier, RELAY, tier) end,
    anubis = cast("anubis", IDOL, 1),
}
