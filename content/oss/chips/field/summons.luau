--!strict
-- One navi+0x50 field summon per side. The relay, idol, candle and
-- countdown bomb replace one another, without consuming a cube slot.
local dim = require("../../lib/dim")
local panels = require("../../lib/panels")
local wave = require("../../lib/bomb_wave")
local slot = require("./slot")
local slide = require("./slide")
local deploy = require("./drone")
local effects = require("../../lib/effects")
local strike = require("../../lib/strike")
local collision = require("../../rules/collision")

local BOMB, CANDLE, IDOL, RELAY = 1, 2, 3, 4
local SHEETS = { asset.sprite("time-bomb"), asset.sprite("candle"), asset.sprite("anubis"), asset.sprite("remobit") }
-- B6XJ OV9 0x021D203C: OSS TimeBom1..3 HP buffed to 40/75/150.
local HP = { { 40, 75, 150 }, { 20, 50, 10 }, { 100 }, { 10, 10, 10 } }
local PERIOD = { 30, 12, 8 }
local LAND = asset.sound("gutsman-smash")
local BOOM = asset.sound("hit-bomb")
local COUNT = asset.sound("bomb-count")
local ALARM = asset.sound("bomb-alarm")
local SMALL = new.effect { id = "field/bomb-pop", sprite = asset.sprite("bomb-blast"), anim = 0, palette = 0, steps = 29 }
-- Eff00[40] loops until the tower releases it (AREE 08077174,
-- B6XJ 021AFB64). The effect owns the repeated 12-frame animation.
local relay_signal = new.kind {
    id = "field/relay-spark",
    pool = "effect",
    update = function(me: Object)
        local tower = me.related1
        if not tower or not tower.active or tower.related2 ~= me then
            me:free()
            return
        end
        if me.lifecycle == "init" then
            me.sprite:load(SHEETS[RELAY])
            me.sprite:set_flip(1 - tower.alliance)
            me.sprite:set_animation(5)
            me.sprite.shadow = "with_sprite"
            me.visible = true
            me:set_lifecycle("update")
        end
        me.sprite:step()
    end,
}

local function explode(me: Object)
    wave(me, me.panel_x, me.damage)
    slot.release(me)
end

local function remove(me: Object)
    local s = me.state
    battle.effect(me.pos, if s.which == BOMB then SMALL else effects.deletion, me.alliance)
    battle.play_sound(BOOM)
    slot.release(me)
end

local PUFF = asset.sprite("small-puff")
local fumes = new.kind {
    id = "field/poison",
    pool = "effect",
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(PUFF)
            me.sprite.shadow = "with_sprite"
            -- Eff2C_AnubisMist (`OV9 0x021A655C`): palette 1 (purple) + anim 1 (16f).
            me.sprite.palette = 1
            me.sprite:set_animation(1)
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
    -- B6XJ 021B8090 signals poison on counter values 7 and 15.
    if enemy and enemy.active and enemy.hp > 0 and t % 8 == 7 then
        enemy:subtract_hp(1)
    end
    if t % 16 == 0 then
        local pick = panels.enemy_shuffle(me.alliance, false, nil)[1]
        if pick then
            local cx, cy = field.center(pick.x, pick.y)
            battle.spawn(fumes, Vec3.new(cx, cy, 0))
        end
    end
end

local function overlaps_actor_at(x: number, y: number): boolean
    for side = 0, 1 do
        local p = battle.player(side)
        if p and p.active and p.hp > 0 and p.panel_x == x and p.panel_y == y then
            return true
        end
    end
    return false
end

local function overlaps_actor(me: Object): boolean
    return overlaps_actor_at(me.panel_x, me.panel_y)
end

type State = SlideState & { which: number, tier: number, healing: boolean }
local function land(me: Object, s: State)
    if not slot.arm(me, HP[s.which][s.tier], s.which == BOMB) then
        return
    end
    me.timer = 0
    if s.which == BOMB then
        me.sprite:set_animation(1)
        if overlaps_actor(me) then
            -- Wait for the first live tick so SMALL blast and punch fire together after dimming.
            return
        end
        battle.play_sound(COUNT)
    elseif s.which == RELAY or s.which == IDOL then
        battle.play_sound(LAND)
        battle.shake_camera(2, 30)
        if s.which == RELAY then
            local signal = battle.spawn(relay_signal, me.pos)
            if signal then
                signal.related1, me.related2 = me, signal
            end
            deploy(me, s.tier)
        end
    end
end

local summon = new.kind {
    id = "field/summon",
    pool = "attack",
    state = { which = "u8", tier = "u8", direction = "i8", distance = "u8", healing = "bool" },
    update = function(me: Object)
        local s = me.state :: State
        if battle.over() then
            slot.release(me)
            return
        end
        if me.lifecycle == "init" then
            me:set_coordinates_from_panel()
            me.sprite:load(SHEETS[s.which])
            me.sprite.shadow = "ground"
            -- Atk1E_TimeBom never sets HFlip (keeps warp-in and 3/2/1/0 digits upright for both sides).
            me.sprite:set_flip(if s.which == RELAY or s.which == IDOL then 1 - me.alliance else 0)
            me.sprite:set_animation(if s.which == RELAY then 4 else 0)
            me.visible = true
            if s.which == RELAY or s.which == IDOL then
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0xA0_0000)
                if s.which == RELAY then
                    me.sprite.palette = 2 * (s.tier - 1)
                end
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
            if overlaps_actor(me) then
                strike.panel(me, me.panel_x, me.panel_y, 0, 0, 0, collision.punch)
                remove(me)
                return
            end
            slide.push(me, s)
        end
        if t > 3000 or not field.solid(me.panel_x, me.panel_y)
            or bit32.btest(me.collision.hit_flags, 2)
            or (s.distance == 0 and me:take_damage(2) < 0) then
            remove(me)
            return
        end
        if not slide.move(me, s, false, false) then
            if s.which == BOMB and s.direction ~= 0 then
                local nx, ny = me.panel_x + s.direction, me.panel_y
                if field.valid(nx, ny) and overlaps_actor_at(nx, ny) then
                    local owner_alliance = me.alliance
                    me.alliance = if s.direction == 1 then 0 else 1
                    strike.panel(me, nx, ny, 0, 0, 0, collision.punch)
                    me.alliance = owner_alliance
                end
            end
            remove(me)
            return
        end
        if s.which == CANDLE then
            local user = battle.player(me.alliance)
            local can_heal = user ~= nil and user.active and user.hp > 0 and user.hp < user.max_hp
            if can_heal ~= s.healing then
                s.healing = can_heal
                me.sprite:set_animation(if can_heal then 1 else 0)
            end
            if can_heal and user and t % PERIOD[s.tier] == 0 then
                user.hp = math.min(user.max_hp, user.hp + 1)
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
            slot.clear(me.alliance)
        end
        if t ~= delay then
            return
        end
        local x, y = user.panel_x + user.facing, user.panel_y
        if which == BOMB then
            local p = panels.front(me.alliance)
            if not p then
                return
            end
            x, y = p.x, p.y
        elseif not panels.open(x, y) then
            return
        end
        local o = slot.spawn(summon, me, x, y, tier)
        if o then
            o.state.which = which
        end
    end)
end

return {
    bomb = function(tier: number): DimHook return cast("timebom" .. tier, BOMB, tier) end,
    candle = function(tier: number): DimHook return cast("candle" .. tier, CANDLE, tier) end,
    relay = function(tier: number): DimHook return cast("remobit" .. tier, RELAY, tier) end,
    anubis = cast("anubis", IDOL, 1),
}
