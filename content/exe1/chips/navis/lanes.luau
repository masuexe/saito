--!strict
local merge = require("@exelib/merge")
local strike = require("../../lib/strike")
local scene = require("../../lib/scene")
local WARP, SLASH = asset.sound("warp"), asset.sound("sword")
local BEAM = asset.sprite("warp-beam")
local OUT = new.effect { id = "navis/out", sprite = BEAM, anim = 0, palette = 0, steps = 4 }
local IN = new.effect { id = "navis/in", sprite = BEAM, anim = 1, palette = 0, steps = 4 }
local CUT = new.effect { id = "navis/wide-slash", sprite = asset.sprite("wide-slash"), anim = 0, palette = 1, steps = 15 }

-- ProtoMan_FindFrontTarget stores the column before the victim and
-- always stores row 2. Even a target in an outside row is in range.
local function proto_tick(me: Object, _user: Object, t: number, _tier: number)
    if t == 0 then
        me.sprite:set_animation(2)
    elseif t == 3 then
        me.sprite:set_animation(0)
    elseif t == 43 then
        local target = battle.player(1 - me.alliance)
        if not target or not target.active then
            me.state.finish = t + 1
            return
        end
        local x = target.panel_x - me.facing
        if not field.valid(x, 2) then
            me.sprite:set_animation(1)
            me.state.finish = t + 23
            return
        end
        me.state.tx = x
        local steps = math.max(math.abs(x - me.panel_x), if me.panel_y ~= 2 then 1 else 0)
        me.state.count = steps
        me.state.finish = 43 + steps * 8 + 129
    end
    if t < 43 then
        return
    end
    local f = t - 43 - 8 * me.state.count
    if f < 0 then
        if f % 8 == 0 then
            me.sprite:set_animation(1)
            scene.fx(me, OUT, me.panel_x, me.panel_y, 0x18_0000)
            battle.play_sound(WARP)
        elseif f % 8 == 3 then
            local x = me.panel_x + math.sign(me.state.tx - me.panel_x)
            scene.place(me, x, if x == me.state.tx then 2 else me.panel_y)
            me.sprite:set_animation(2)
            scene.fx(me, IN, me.panel_x, me.panel_y, 0x18_0000)
        elseif f % 8 == 6 then
            me.sprite:set_animation(0)
        end
    elseif f == 1 then
        me.sprite:set_animation(3)
        battle.play_sound(SLASH)
    elseif f == 5 then
        local x = me.panel_x + me.facing
        scene.fx(me, CUT, x, me.panel_y, 0x10_0000)
        for row = 1, 3 do
            strike.panel(me, x, row, me.damage, 0, 2)
        end
    elseif f == 65 then
        me.sprite:set_animation(4)
    elseif f == 105 then
        me.sprite:set_animation(1)
    elseif f == 108 then
        me.visible = false
    end
end

local proto = scene.actor {
    id = "navis/protoman", sprite = asset.sprite("protoman"), duration = 220, tick = proto_tick,
}

local BALL = asset.sprite("color-ball")
local FIRE, AQUA = asset.sprite("fire-tower"), asset.sprite("aqua-tower")
local BURN, SURGE = asset.sound("fire-tower"), asset.sound("aqua-tower")

local pillar = new.kind {
    id = "navis/color-pillar",
    pool = "effect",
    update = function(me: Object)
        local fire = me.panel_y == 1
        local entry = if fire then 3 else 20
        if me.lifecycle == "init" then
            me.sprite:load(if fire then FIRE else AQUA)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_animation(0)
            me.sprite:set_flip(1 - me.alliance)
            me.visible = true
            me.timer = 0
            me:set_lifecycle("update")
            battle.play_sound(if fire then BURN else SURGE)
            if scene.enemy_at(me, me.panel_x, me.panel_y) then
                strike.panel(me, me.panel_x, me.panel_y, me.damage, if fire then 1 else 2, 2)
            end
        elseif me.timer == entry then
            me.sprite:set_animation(1)
        elseif me.timer == entry + 30 then
            me.sprite:set_animation(2)
        elseif me.timer >= 2 * entry + 30 then
            me:free()
            return
        end
        me.sprite:step()
        me.timer += 1
    end,
}

-- ColorBall sends a null target pointer to Atk10, so the two
-- elemental towers advance straight ahead in their respective rows.
local ball = new.kind {
    id = "navis/color-ball",
    pool = "effect",
    state = { blocked = "bool" },
    update = function(me: Object)
        local fire = me.panel_y == 1
        if me.lifecycle == "init" then
            me.sprite:load(BALL)
            me.sprite.shadow = "ground"
            me.sprite:set_flip(1 - me.alliance)
            me.sprite:set_animation(0)
            me.sprite.palette = if fire then 1 else 0
            me.visible = true
            me.timer = 0
            me:set_lifecycle("update")
            scene.fx(me, IN, me.panel_x, me.panel_y, 0x18_0000)
        end
        if me.timer == 391 then
            scene.fx(me, OUT, me.panel_x, me.panel_y, 0x18_0000)
            me:free()
            return
        end
        local t = me.timer - (if fire then 31 else 151)
        local interval = if fire then 11 else 28
        if not me.state.blocked and t >= 0 and t % interval == 0 then
            local x = me.panel_x + me.facing * (1 + t // interval)
            if field.valid(x, me.panel_y) and field.solid(x, me.panel_y) then
                scene.spawn(pillar, me, x, me.panel_y)
            else
                me.state.blocked = true
            end
        end
        me.sprite:step()
        me.timer += 1
    end,
}

local color = scene.actor {
    id = "navis/colorman", sprite = asset.sprite("colorman"), duration = 393,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t == 0 then
            scene.place(me, if me.facing == 1 then 1 else 6, 2)
            me.sprite:set_animation(1)
            scene.fx(me, IN, me.panel_x, 2, 0x18_0000)
            scene.spawn(ball, me, me.panel_x, 3)
            scene.spawn(ball, me, me.panel_x, 1)
        elseif t == 392 then
            scene.fx(me, OUT, me.panel_x, 2, 0x18_0000)
        end
    end,
}

local FIN = asset.sprite("sharkman")
local DIVE = asset.sound("burst")
local SPLASH = new.effect { id = "navis/splash", sprite = asset.sprite("splash"), anim = 0, palette = 0, steps = 10 }
local SPEED = { 5, 7, 9 }

local function fin_blocked(x: number, y: number): boolean
    return not field.valid(x, y) or not field.solid(x, y) or bit32.btest(field.flags(x, y), 0x0080_0000)
end

local fin = new.kind {
    id = "navis/fin",
    pool = "attack",
    update = function(me: Object)
        local group = me.related1
        if not group or not group.active then
            me:free()
            return
        end
        local primary = group.panel_y == me.panel_y
        if me.lifecycle == "init" then
            me.sprite:load(FIN)
            me.sprite.shadow = "ground"
            me.sprite:set_flip(1 - me.alliance)
            me.sprite:set_animation(if primary then 4 else 0)
            -- Act3D_SharkMan (AREJ 0x0806A0A0..0x0806A350): secondary fins stay hidden until emerge at t=71.
            me.visible = primary
            me:set_lifecycle("update")
            me.timer = 0
            if primary then
                scene.fx(me, SPLASH, me.panel_x, me.panel_y)
            end
            if fin_blocked(me.panel_x, me.panel_y) then
                me.sprite:set_animation(7)
                scene.fx(me, SPLASH, me.panel_x, me.panel_y)
                me:set_action(4)
                me.timer = 8
            elseif scene.enemy_at(me, me.panel_x, me.panel_y) then
                strike.panel(me, me.panel_x, me.panel_y, me.damage, 2, 2)
            end
        end
        if me.action == 4 then
            me.timer -= 1
            if me.timer == 0 then
                group.state.count -= 1
                me:free()
                return
            end
        else
            if me.timer == 65 and primary then
                me.sprite:set_animation(6)
                scene.fx(me, SPLASH, me.panel_x, me.panel_y)
            elseif me.timer == 71 then
                me.visible = true
                me.sprite:set_animation(9)
            elseif me.timer == 83 then
                me.sprite:set_animation(3)
                battle.play_sound(DIVE)
            end
            if me.timer >= 83 then
                local vx = SPEED[group.state.tier] * me.facing * 0x10000
                me.pos = Vec3.new(me.pos.x + vx, me.pos.y, 0)
                local x = field.panel_at(me.pos.x, me.pos.y, me.alliance)
                if x ~= me.panel_x then
                    if fin_blocked(x, me.panel_y) then
                        me.sprite:set_animation(7)
                        scene.fx(me, SPLASH, me.panel_x, me.panel_y)
                        me:set_action(4)
                        me.timer = 8
                    else
                        me.panel_x = x
                        if scene.enemy_at(me, x, me.panel_y) then
                            strike.panel(me, x, me.panel_y, me.damage, 2, 2)
                        end
                    end
                end
            end
            if me.action ~= 4 then
                me.timer += 1
            end
        end
        me.sprite:step()
    end,
}

local shark = scene.actor {
    id = "navis/sharkman", sprite = FIN, duration = 200,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t == 0 then
            me.visible = false
            for y = 3, 1, -1 do
                if y == me.panel_y or not fin_blocked(me.panel_x, y) then
                    local o = scene.spawn(fin, me, me.panel_x, y)
                    if o then
                        o.related1 = me
                        me.state.count += 1
                    end
                end
            end
        elseif me.state.count == 0 then
            me.state.finish = t + 1
        end
    end,
}

return merge {
    scene.series("protoman", proto, "B", "null", { 140, 160, 180 }),
    scene.series("colorman", color, "C", "null", { 90, 110, 130 }),
    scene.series("sharkman", shark, "S", "aqua", { 90, 110, 130 }),
}
