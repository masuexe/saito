--!strict
local merge = require("@exelib/merge")
local wave = require("../../lib/bomb_wave")
local strike = require("../../lib/strike")
local panels = require("../../lib/panels")
local scene = require("../../lib/scene")

local DICE = asset.sprite("die")
local CHARGE = new.effect { id = "navis/die-charge", sprite = asset.sprite("dice-charge"), anim = 0, palette = 0, steps = 32 }
local CAST = asset.sound("tower-cast")
-- six entries out of sixteen, and the roll is drawn after the windup.
local FACES = { 6, 6, 5, 5, 5, 5, 4, 4, 4, 4, 3, 3, 3, 2, 2, 1 }

type Die = { tier: number, face: number, rebounds: number, vz: number }
local die = new.kind {
    id = "navis/die",
    pool = "attack",
    state = { tier = "u8", face = "u8", rebounds = "u8", vz = "i32" },
    update = function(me: Object)
        local s = me.state :: Die
        if me.lifecycle == "init" then
            me.sprite:load(DICE)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_animation(0)
            me.visible = true
            scene.height(me, 0x40_0000)
            me.timer = 30
            me:set_lifecycle("update")
        end
        me.sprite:step()
        if me.action == 4 then
            s.vz -= 0x2800
            scene.height(me, me.pos.z + s.vz)
            if me.pos.z == 0 then
                if s.rebounds == 3 then
                    me.sprite:set_animation(s.face)
                    me:set_action(8)
                    me.timer = 90
                    battle.show_die_bomb(me.alliance, 10 * s.tier, s.face)
                else
                    s.rebounds += 1
                    s.vz = -s.vz // 2
                end
            end
            return
        end
        me.timer -= 1
        if me.timer ~= 0 then
            return
        end
        if me.action == 0 then
            s.face = FACES[bit32.band(battle.rng(), 15) + 1]
            me.sprite:set_animation(7)
            me:set_action(4)
        elseif me.action == 8 then
            battle.hide_die_bomb(me.alliance)
            me.sprite:set_animation(8)
            me.timer = 36
            me:set_action(12)
        else
            wave(me, me.panel_x, 10 * s.tier * s.face)
            me:free()
        end
    end,
}

local number = scene.actor {
    id = "navis/numbrman", sprite = asset.sprite("numberman"), duration = 435,
    tick = function(me: Object, _user: Object, t: number, tier: number)
        if t == 0 then
            me.sprite:set_animation(2)
        elseif t == 9 or t == 112 then
            me.sprite:set_animation(0)
        elseif t == 55 then
            me.sprite:set_animation(3)
            scene.fx(me, CHARGE, me.panel_x, me.panel_y, 0, 1 - me.alliance)
            battle.play_sound(CAST)
        elseif t == 60 then
            local target = panels.front(me.alliance)
            if target then
                local o = scene.spawn(die, me, target.x, target.y)
                if o then
                    o.state.tier = tier
                end
            end
        elseif t == 367 then
            me.sprite:set_animation(1)
        elseif t == 375 then
            me.visible = false
        end
    end,
}

local BOULDER = asset.sprite("boulder")
local BREAK, SLAM = asset.sound("rock-break"), asset.sound("gutsman-smash")
local DEBRIS = { { 0x8000, 0x28000 }, { -0x8000, 0x30000 }, { 0x10000, 0x28000 }, { -0x8000, 0x18000 } }

local fragment = new.kind {
    id = "navis/fragment",
    pool = "effect",
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(BOULDER)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_animation(1 + bit32.band(battle.rng(), 3))
            me.visible = true
            me:set_lifecycle("update")
        end
        me.vel = Vec3.new(me.vel.x, 0, me.vel.z - 0x2400)
        if me.pos.z + me.vel.z <= 0 then
            me:free()
            return
        end
        me.pos = Vec3.new(me.pos.x + me.vel.x, me.pos.y, me.pos.z + me.vel.z)
        me.sprite:step()
    end,
}

-- Atk26 starts at 0x50 pixels, with zero velocity. The threshold is
-- 0x12 pixels. With -0x2400 acceleration it shatters on tick 30.
local boulder = new.kind {
    id = "navis/boulder",
    pool = "effect",
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(BOULDER)
            me.sprite:set_animation(0)
            me.sprite.shadow = "ground"
            scene.height(me, 0x50_0000)
            me.visible = true
            me.timer = 0
            me:set_lifecycle("update")
        end
        me.timer += 1
        local z = 0x50_0000 - me.timer * (me.timer + 1) * 0x1200
        if z > 0x12_0000 then
            scene.height(me, z)
            me.sprite:step()
            return
        end
        strike.shake(me, me.panel_x, me.panel_y)
        for _, v in DEBRIS do
            local o = scene.spawn(fragment, me, me.panel_x, me.panel_y)
            if o then
                o.vel = Vec3.new(v[1] * me.facing, 0, v[2])
            end
        end
        battle.play_sound(BREAK)
        me:free()
    end,
}

local function rain(me: Object, tier: number)
    local tiles: { { x: number, y: number } } = {}
    for i = 1, 6 do
        local x = if me.facing == 1 then i else 7 - i
        for y = 3, 1, -1 do
            local p = field.panel(x, y)
            if p and p.alliance ~= me.alliance and field.solid(x, y) and not bit32.btest(field.flags(x, y), 0x0080_0000) then
                table.insert(tiles, { x = x, y = y })
            end
        end
    end
    if #tiles == 0 then
        return
    end
    -- A link match has one enemy actor, frozen on the same panel
    -- throughout the three volleys. Count hits on it and settle once.
    local order = battle.shuffle_order(#tiles, 20)
    for i = 1, math.min(#tiles, 2 + tier) do
        local tile = tiles[order[i]]
        scene.spawn(boulder, me, tile.x, tile.y)
        if tile.x == me.state.tx and tile.y == me.state.ty then
            me.state.count += 1
        end
    end
end

local stone = scene.actor {
    id = "navis/stoneman", sprite = asset.sprite("stoneman"), wait = 60, hold = 30, duration = 544,
    tick = function(me: Object, _user: Object, t: number, tier: number)
        if t == 0 then
            me.sprite:set_animation(0)
            local target = battle.player(1 - me.alliance)
            if target and target.active then
                me.state.tx, me.state.ty = target.panel_x, target.panel_y
            end
            return
        end
        -- OV9 0x021C04EE exits the loop at 484. 0x021C0610 then
        -- initializes a 29-tick wait before 0x021C0626 submits the hits.
        if t == 514 and me.state.count > 0 then
            strike.settle(me, me.state.tx, me.state.ty, me.damage * me.state.count, 0, 2)
        end
        if t >= 484 then
            return
        end
        -- The counter starts at four and decrements before each cycle.
        local f = t % 161
        if f == 1 and t > 1 then
            me.sprite:set_animation(0)
        elseif f == 31 then
            me.sprite:set_animation(1)
        elseif f == 91 then
            me.sprite:set_animation(3)
        elseif f == 101 then
            battle.shake_camera(2, 30)
            battle.play_sound(SLAM)
        elseif f == 0 then
            rain(me, tier)
        end
    end,
}

local HEAD, LAUNCH = asset.sprite("skull"), asset.sound("skull")
local FLASH = new.effect { id = "navis/skull-flash", sprite = asset.sprite("warp-beam"), anim = 0, palette = 0, steps = 4 }
local head = new.kind {
    id = "navis/skull",
    pool = "attack",
    state = { tx = "u8", ty = "u8" },
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(HEAD)
            me.sprite:set_flip(1 - me.alliance)
            me.sprite:set_animation(0)
            me.sprite.shadow = "ground"
            me.visible = true
            me.timer = 0
            me:set_lifecycle("update")
            battle.play_sound(LAUNCH)
        end
        local t = me.timer
        if t < 21 then
            scene.height(me, (50 + 10 * t) * 0x10000)
        elseif t == 21 then
            scene.place(me, me.state.tx, me.state.ty)
            scene.height(me, 0x100_0000)
            me.sprite:set_animation(1)
        elseif t >= 69 and t < 95 then
            scene.height(me, (256 - 10 * (t - 69)) * 0x10000)
        elseif t == 95 then
            scene.height(me, 0)
            me.sprite:set_animation(2)
            scene.fx(me, FLASH, me.panel_x, me.panel_y, 0x10_0000)
            battle.play_sound(SLAM)
            battle.shake_camera(2, 30)
            strike.panel(me, me.panel_x, me.panel_y, me.damage, 0, 2)
        elseif t == 155 then
            me:free()
            return
        end
        me.sprite:step()
        me.timer += 1
    end,
}

local skull = scene.actor {
    id = "navis/skullman", sprite = asset.sprite("skullman"), duration = 388,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t == 0 then
            me.sprite:set_animation(2)
        elseif t == 7 or t == 225 then
            me.sprite:set_animation(0)
        elseif t == 52 then
            me.sprite:set_animation(7)
        elseif t == 57 then
            me.sprite:set_animation(8)
        elseif t == 65 then
            local target = battle.player(1 - me.alliance)
            if target and target.active then
                local o = scene.spawn(head, me, me.panel_x, me.panel_y)
                if o then
                    o.state.tx, o.state.ty = target.panel_x, target.panel_y
                end
            end
        elseif t == 220 then
            me.sprite:set_animation(9)
        elseif t == 325 then
            me.sprite:set_animation(1)
        elseif t == 328 then
            me.visible = false
        end
    end,
}

return merge {
    scene.series("numbrman", number, "N", "null", { 0, 0, 0 }),
    scene.series("stoneman", stone, "S", "null", { 100, 100, 100 }),
    scene.series("skullman", skull, "D", "null", { 150, 180, 210 }),
}
