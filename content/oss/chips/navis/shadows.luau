--!strict
local merge = require("@exelib/merge")
local strike = require("../../lib/strike")
local panels = require("../../lib/panels")
local scene = require("../../lib/scene")
local COFFIN, BEAM = asset.sprite("pharo-coffin"), asset.sprite("pharo-beam")
local LAND, FIRE = asset.sound("gutsman-smash"), asset.sound("pharo-beam")

local laser = new.kind {
    id = "navis/pharo-beam",
    pool = "effect",
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(BEAM)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(1 - me.alliance)
            me.sprite:set_animation(10)
            me.sprite.palette = 1
            me.pos = Vec3.new(me.pos.x + me.facing * 0x60_0000, me.pos.y, 0)
            me.visible = true
            me.timer = 0
            me:set_lifecycle("update")
        elseif me.timer == 50 then
            me.sprite:set_animation(12)
        elseif me.timer == 59 then
            me:free()
            return
        end
        me.sprite:step()
        me.timer += 1
    end,
}

local coffin = new.kind {
    id = "navis/pharo-coffin",
    pool = "attack",
    state = { delay = "u8" },
    update = function(me: Object)
        if me.state.delay > 0 then
            me.state.delay -= 1
            return
        end
        if me.lifecycle == "init" then
            me.sprite:load(COFFIN)
            me.sprite.shadow = "ground"
            me.sprite:set_flip(1 - me.alliance)
            me.sprite:set_animation(0)
            me.visible = true
            me.timer = 0
            me:set_lifecycle("update")
        end
        local t = me.timer
        if t <= 20 then
            scene.height(me, (20 - t) * 0x8_0000)
            if t == 20 then
                battle.play_sound(LAND)
                battle.shake_camera(1, 30)
            end
        elseif t == 80 then
            me.sprite:set_animation(1)
        elseif t == 111 then
            scene.spawn(laser, me, me.panel_x, me.panel_y)
            for x = me.panel_x + me.facing, if me.facing > 0 then 6 else 1, me.facing do
                if scene.target_at(me, x, me.panel_y) then
                    strike.panel(me, x, me.panel_y, me.damage, 0, 2)
                end
            end
        elseif t == 127 then
            battle.play_sound(FIRE)
        elseif t == 202 then
            me.sprite:set_animation(2)
        elseif t >= 264 then
            me:free()
            return
        elseif t > 202 then
            me.visible = bit32.btest(t, 2)
        end
        me.sprite:step()
        me.timer += 1
    end,
}

local function place_coffins(me: Object): number
    local rows: { number } = {}
    for y = 1, 3 do
        -- The caller's tile remains eligible during Dim_HideMegaMan.
        if (y == me.panel_y and field.solid(me.panel_x, y)) or panels.open(me.panel_x, y) then
            table.insert(rows, y)
        end
    end
    if #rows == 0 then
        return 0
    end
    for i, row in battle.shuffle_order(#rows, 10) do
        local o = scene.spawn(coffin, me, me.panel_x, rows[row])
        if o then
            o.state.delay = 2 + (i - 1) * 60
        end
    end
    return 2 + (#rows - 1) * 60 + 264 + 1
end

local pharo = scene.actor {
    id = "navis/pharoman", sprite = asset.sprite("pharoman"), wait = 60, hold = 30, duration = 700,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t == 0 then
            me.sprite:set_animation(0)
        elseif t >= 32 and me.visible then
            -- clear the viewport before the first coffin can drop.
            local px = me.pos.x // 0x10000
            if px >= -135 and px < 135 then
                me.pos = Vec3.new(me.pos.x - me.facing * 0x10000, me.pos.y, 0)
            else
                me.visible = false
                me.state.finish = t + place_coffins(me) + 30
            end
        end
    end,
}

local SHADOW, STAR = asset.sprite("shadoman"), asset.sprite("shuriken")
local APPEAR = asset.sound("navi-appear")
local THROW, HIT = asset.sound("shuriken"), asset.sound("panel-crack")
local HIT_SPARK = new.effect { id = "navis/shuriken-spark", sprite = asset.sprite("hit-spark"), anim = 0, palette = 0, steps = 10 }
local shuriken = new.kind {
    id = "navis/shuriken",
    pool = "attack",
    state = { index = "u8" },
    update = function(me: Object)
        if me.lifecycle == "init" then
            scene.height(me, 0)
            me.sprite:load(STAR)
            me.sprite.shadow = "ground"
            me.sprite:set_flip(1 - me.alliance)
            me.sprite:set_animation(0)
            me.visible = true
            me.timer = 0
            me:set_lifecycle("update")
        elseif me.timer == 8 then
            -- B6XJ OV9 0x021B2F1A..0x021B2FE2: 8f timer; shurikens 1..2 record hits & visual
            -- reaction, shuriken 3 submits combined `damage * count` live during dimming.
            battle.play_sound(HIT)
            strike.shake(me, me.panel_x, me.panel_y)
            local owner = me.related1
            if scene.target_at(me, me.panel_x, me.panel_y) then
                if owner and owner.active then
                    owner.state.count += 1
                end
                if me.state.index < 2 then
                    scene.fx(me, HIT_SPARK, me.panel_x, me.panel_y, 0x10_0000, 0)
                end
            end
            if me.state.index == 2 then
                local hits = if owner and owner.active then owner.state.count else 1
                if hits > 0 then
                    strike.settle(me, me.panel_x, me.panel_y, me.damage * hits, 0, 2)
                end
            end
        elseif me.timer >= 98 then
            me:free()
            return
        elseif me.timer >= 38 then
            me.visible = bit32.btest(me.timer, 2)
        end
        me.sprite:step()
        me.timer += 1
    end,
}

local clone = new.kind {
    id = "navis/shadow",
    pool = "effect",
    state = { tx = "u8", ty = "u8", index = "u8" },
    update = function(me: Object)
        local fire = 6 + (me.panel_y + 1) * 10
        if me.lifecycle == "init" then
            scene.height(me, 0x18_0000)
            me.sprite:load(SHADOW)
            me.sprite.shadow = "ground"
            me.sprite:set_flip(1 - me.alliance)
            me.sprite:set_animation(2)
            me.visible = true
            battle.play_sound(APPEAR)
            me.timer = 0
            me:set_lifecycle("update")
        elseif me.timer == 6 then
            me.sprite:set_animation(0)
        elseif me.timer == fire then
            me.sprite:set_animation(3)
            battle.play_sound(THROW)
            local s = scene.spawn(shuriken, me, me.state.tx, me.state.ty)
            if s then
                s.related1 = me.related1
                s.state.index = me.state.index
            end
        elseif me.timer == fire + 20 then
            me.sprite:set_animation(1)
        elseif me.timer == fire + 26 then
            me:free()
            return
        end
        me.sprite:step()
        me.timer += 1
    end,
}

local shadow = scene.actor {
    id = "navis/shadoman", sprite = SHADOW, wait = 60, hold = 30, silent_entry = true,
    -- The first clone signals completion after it has been gone for 60 ticks.
    duration = 6 + 20 + 20 + 6 + 60,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t ~= 0 then
            return
        end
        me.visible = false
        me.state.count = 0
        local victim = battle.player(1 - me.alliance)
        if victim and victim.active then
            for y = 1, 3 do
                local o = scene.spawn(clone, me, if me.facing == 1 then 1 else 6, y)
                if o then
                    o.related1 = me
                    o.state.tx, o.state.ty = victim.panel_x, victim.panel_y
                    o.state.index = y - 1
                end
            end
        end
    end,
}

return merge {
    scene.series("pharoman", pharo, "P", "null", { 120, 140, 160 }, true),
    scene.series("shadoman", shadow, "T", "null", { 60, 70, 80 }, true),
}
