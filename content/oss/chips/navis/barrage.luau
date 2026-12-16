--!strict
local merge = require("@exelib/merge")
local strike = require("../../lib/strike")
local scene = require("../../lib/scene")

local CHARGE = asset.sound("tower-cast")
local CAST = asset.sound("magic-circle")
local ORB = new.effect { id = "navis/magic-orb", sprite = asset.sprite("magic-orb"), anim = 0, palette = 0, steps = 30 }
local CIRCLE = new.effect { id = "navis/circle", sprite = asset.sprite("magic-circle"), anim = 1, palette = 0, steps = 36 }

-- In a link battle Atk56 always takes the ordinary branch. In particular
-- there is no jackpot RNG draw. A new circle consumes tick 1 of its 15
-- on the same frame that the previous one launches it.
local magic = scene.actor {
    id = "navis/magicman", sprite = asset.sprite("magicman"), duration = 240,
    wait = 60, hold = 10, silent_exit = true,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t == 0 then
            me.sprite:set_animation(2)
        elseif t == 6 then
            me.sprite:set_animation(0)
        elseif t == 16 then
            me.sprite:set_animation(3)
        elseif t == 22 then
            scene.fx(me, ORB, me.panel_x, me.panel_y, 0, 1 - me.alliance)
            battle.play_sound(CHARGE)
        elseif t == 52 then
            battle.play_sound(CAST)
        elseif t == 62 then
            me.sprite:set_animation(5)
        end
        if t >= 52 and (t - 52) % 14 == 0 and me.state.count == 0 then
            local x, y = me.panel_x + me.facing * (1 + (t - 52) // 14), me.panel_y
            local valid = field.valid(x, y)
            if valid then
                scene.fx(me, CIRCLE, x, y, 0x10_0000, 1 - me.alliance)
                if scene.enemy_at(me, x, y) then
                    -- Atk56 0x021B30DA starts the shake when the circle
                    -- finds its target. 0x021B328E submits only damage.
                    strike.shake(me, x, y)
                    me.state.tx = x
                end
            end
            if not valid or me.state.tx ~= 0 or not field.valid(x + me.facing, y) then
                me.state.count = 1
                me.state.finish = t + 36 + 12 + 6 + 60
            end
        end
        local remaining = me.state.finish - t
        if remaining == 78 and me.state.tx ~= 0 then
            strike.settle(me, me.state.tx, me.panel_y, me.damage, 0, 2)
        elseif remaining == 66 then
            me.sprite:set_animation(1)
        elseif remaining == 60 then
            me.visible = false
        end
    end,
}

local BOMB, BLAST = asset.sprite("bombman-bomb"), asset.sprite("bombman-blast")
local THROW, BOOM = asset.sound("bombman-throw"), asset.sound("hit-bomb")
local DELTAS = { { 0, -1 }, { 0, 1 }, { -1, 0 }, { 1, 0 } }
local function enemy_floor(me: Object, x: number, y: number): boolean
    local panel = field.panel(x, y)
    return panel ~= nil and panel.alliance ~= me.alliance and field.solid(x, y)
end

local blast: Kind
blast = new.kind {
    id = "navis/bombman-blast",
    pool = "effect",
    state = { direction = "u8", spent = "bool" },
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(BLAST)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_animation(0)
            me.visible = true
            battle.play_sound(BOOM)
            me.timer = 0
            me:set_lifecycle("update")
        elseif me.timer == 12 then
            me:free()
            return
        end
        if not me.state.spent and scene.target_at(me, me.panel_x, me.panel_y) then
            strike.panel(me, me.panel_x, me.panel_y, me.damage, 1, 2)
            me.state.spent = true
        end
        if me.timer == 7 then
            for i, step in DELTAS do
                if me.state.direction == 0 or me.state.direction == i then
                    local x, y = me.panel_x + step[1], me.panel_y + step[2]
                    if enemy_floor(me, x, y) then
                        local o = scene.spawn(blast, me, x, y)
                        if o then
                            o.state.direction = i
                        end
                    end
                end
            end
        end
        me.sprite:step()
        me.timer += 1
    end,
}

local bomb = new.kind {
    id = "navis/bombman-bomb",
    pool = "effect",
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(BOMB)
            me.sprite.shadow = "ground"
            me.sprite:set_animation(0)
            me.sprite:set_flip(1 - me.alliance)
            me.visible = true
            me.timer = 0
            me:set_lifecycle("update")
        end
        local t = me.timer
        if t == 76 then
            battle.play_sound(THROW)
        end
        if t < 131 then
            -- Atk57 starts 18 px ahead of the user. ParabolicStep
            -- returns a flight of 54 ticks (2.5 / 0.09375, doubled).
            local f = math.max(0, t - 77)
            local cx, cy = field.center(me.panel_x, me.panel_y)
            local z = f * 0x28000 - f * (f + 1) * 0xC00
            local front = if t < 77 then 0x1_0000 else 0
            me.pos = Vec3.new(cx + me.facing * (0x12_0000 + f * (0x66_0000 // 54)), cy + front, math.max(0, z) + front)
        elseif t == 131 then
            local x, y = me.panel_x + 3 * me.facing, me.panel_y
            if not field.valid(x, y) or not field.solid(x, y) then
                me:free()
                return
            end
            scene.place(me, x, y)
            me.sprite:set_animation(3)
        elseif t == 191 then
            if enemy_floor(me, me.panel_x, me.panel_y) then
                scene.spawn(blast, me, me.panel_x, me.panel_y)
            end
            me:free()
            return
        end
        me.sprite:step()
        me.timer += 1
    end,
}

local bomber = scene.actor {
    id = "navis/bombman", sprite = asset.sprite("bombman"), duration = 224,
    wait = 60, hold = 10, silent_exit = true,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t == 0 then
            me.sprite:set_animation(3)
            scene.spawn(bomb, me, me.panel_x, me.panel_y)
        elseif t == 61 then
            me.sprite:set_animation(5)
        elseif t == 80 then
            me.sprite:set_animation(7)
        elseif t == 131 then
            local x = me.panel_x + 3 * me.facing
            if not field.valid(x, me.panel_y) or not field.solid(x, me.panel_y) then
                me.state.finish -= 60
            end
        end
    end,
}

local SHOT = asset.sprite("bass-shot")
local RAPID = asset.sound("machine-gun")
local AURA = new.effect { id = "navis/bass-aura", sprite = asset.sprite("bass-aura"), anim = 0, palette = 0, steps = 60 }

-- fifteen bytes of each are row numbers. Each wave fires in one row.
local ROWS = {
    { 1, 3, 2, 3, 2, 1, 1, 3, 2, 3, 1, 2, 3, 3, 3 },
    { 3, 1, 3, 1, 2, 2, 3, 2, 1, 1, 3, 1, 3, 2, 1 },
    { 1, 3, 2, 3, 2, 1, 1, 2, 1, 3, 1, 2, 3, 2, 3 },
    { 3, 1, 3, 1, 2, 2, 3, 2, 3, 1, 3, 3, 3, 2, 1 },
}

local shot: Kind
shot = new.kind {
    id = "navis/bass-shot",
    pool = "attack",
    state = { first = "bool", hit = "bool" },
    update = function(me: Object)
        local owner = me.related1
        if not owner or not owner.active then
            me:free()
            return
        end
        if me.lifecycle == "init" then
            me.sprite:load(SHOT)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(1 - me.alliance)
            me.sprite:set_animation(if me.state.first then 1 else 0)
            me.visible = true
            me.timer = 0
            me:set_lifecycle("update")
            battle.play_sound(RAPID)
        end
        if not me.state.hit and scene.target_at(me, me.panel_x, me.panel_y) then
            me.state.hit = true
            strike.shake(me, me.panel_x, me.panel_y)
            -- OSS Atk58 (OV9 0x021D1D4C): [0x08A0, 0x0850] marks opposing actors and obstacles.
            owner.state.hits = bit32.bor(owner.state.hits, bit32.lshift(1, (me.panel_y - 1) * 6 + (me.panel_x - 1)))
        end
        if me.timer == 6 then
            local x = me.panel_x + me.facing
            if field.valid(x, me.panel_y) then
                local next_shot = scene.spawn(shot, me, x, me.panel_y)
                if next_shot then
                    next_shot.related1 = owner
                end
            end
        elseif me.timer >= (if me.state.first then 12 else 9) then
            me:free()
            return
        end
        me.sprite:step()
        me.timer += 1
    end,
}

local bass = scene.actor {
    id = "navis/bass", sprite = asset.sprite("bass"), duration = 375,
    wait = 60, hold = 10, silent_exit = true,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t == 0 then
            me.sprite:set_animation(2)
        elseif t == 4 then
            me.sprite:set_animation(0)
        elseif t == 15 then
            me.sprite:set_animation(3)
        elseif t == 24 then
            scene.fx(me, AURA, me.panel_x, me.panel_y, 0, 1 - me.alliance)
        elseif t == 25 or t == 59 then
            battle.play_sound(CHARGE)
        elseif t == 84 then
            me.sprite:set_animation(5)
        elseif t == 100 then
            me.sprite:set_animation(6)
            me.state.count = 1 + bit32.band(battle.rng_positive(), 3)
        elseif t == 341 then
            me.sprite:set_animation(1)
        elseif t == 345 then
            me.visible = false
        end
        local elapsed = t - 100
        if elapsed > 0 and elapsed <= 180 then
            local f = elapsed % 36
            if f == 8 or f == 20 or f == 0 then
                local wave = ((elapsed - 1) // 36) * 3 + (if f == 8 then 1 elseif f == 20 then 2 else 3)
                local x, y = me.panel_x + me.facing, ROWS[me.state.count][wave]
                if field.valid(x, y) then
                    local o = scene.spawn(shot, me, x, y)
                    if o then
                        o.related1 = me
                        o.state.first = true
                    end
                end
            end
        end
        -- OV9 0x021CC4FE submits the recorded panels on launch 15,
        -- before the 60-tick hold and the exit animation.
        if elapsed == 180 then
            me.sprite:set_animation(0)
            if me.state.hits ~= 0 then
                for y = 1, 3 do
                    for x = 1, 6 do
                        if bit32.btest(me.state.hits, bit32.lshift(1, (y - 1) * 6 + (x - 1))) then
                            strike.settle(me, x, y, me.damage, 0, 2)
                        end
                    end
                end
            end
        end
    end,
}

return merge {
    scene.series("magicman", magic, "M", "null", { 100, 120, 140 }),
    scene.series("bombman", bomber, "B", "fire", { 120, 140, 160 }),
    scene.series("bass", bass, "F", "null", { 200 }, true),
}
