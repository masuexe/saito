--!strict
local merge = require("@exelib/merge")
local strike = require("../../lib/strike")
local status = require("../../rules/status")
local scene = require("../../lib/scene")
local STOMP, SPIKE = asset.sound("gutsman-smash"), asset.sound("wood-tower")
local FLAME, ZAP = asset.sound("fire-beam"), asset.sound("remobit")
local BEAM = asset.sprite("fire-beam")
local WOOD = new.effect { id = "navis/wood-spike", sprite = asset.sprite("wood-spike"), anim = 1, palette = 0, steps = 30 }
local ICE = new.effect { id = "navis/ice-spike", sprite = asset.sprite("ice-spike"), anim = 1, palette = 0, steps = 30 }
local HAND = new.effect { id = "navis/ice-hand", sprite = asset.sprite("ice-cube"), anim = 4, palette = 0, steps = 120 }
local BOLT = new.effect { id = "navis/bolt", sprite = asset.sprite("lightning"), anim = 0, palette = 0, steps = 26 }

-- Act01. The six columns are visited in screen order. The summoned
-- wood spikes strike at the end of their lifetime, including on rocks.
local function wood_column(me: Object, n: number, hit: boolean)
    if n < 0 or n >= 6 then
        return
    end
    local x = if me.facing == 1 then 1 + n else 6 - n
    for y = 1, 3 do
        local p = field.panel(x, y)
        if p and p.alliance ~= me.alliance and field.solid(x, y) then
            if hit then
                if scene.target_at(me, x, y) then
                    strike.settle(me, x, y, me.damage, 4, 2)
                end
            else
                -- Atk02 shakes on emergence (0x021A88D4), then submits
                -- damage alone at 0x021A89BE when the spike expires.
                strike.shake(me, x, y)
                scene.fx(me, WOOD, x, y)
                battle.play_sound(SPIKE)
            end
        end
    end
end

local function jump(t: number): number
    return t * 0x10_0000 - t * (t - 1) * 0x6400
end

local wood = scene.actor {
    id = "navis/woodman", sprite = asset.sprite("woodman"), wait = 60, duration = 331, hold = 30, silent_entry = true,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t == 0 then
            me.sprite:set_animation(2)
        end
        if t < 19 then
            scene.height(me, 0x78_0000 - t * (t - 1) * 0x6400)
        elseif t == 19 or t == 155 then
            scene.height(me, 0)
            me.sprite:set_animation(if t == 19 then 3 else 8)
            battle.play_sound(STOMP)
            battle.shake_camera(2, 30)
        elseif t == 49 then
            me.sprite:set_animation(0)
        elseif t == 97 or t == 305 then
            me.sprite:set_animation(1)
        elseif t >= 113 and t < 155 then
            if t == 113 then
                me.sprite:set_animation(2)
            end
            scene.height(me, jump(t - 113))
        elseif t >= 160 and t <= 265 and (t - 160) % 15 == 0 then
            if t == 160 then
                me.sprite:set_animation(9)
            end
            local n = (t - 160) // 15
            wood_column(me, n, false)
            wood_column(me, n - 2, true)
        elseif t >= 321 then
            if t == 321 then
                me.sprite:set_animation(2)
            end
            scene.height(me, jump(t - 321))
        end
    end,
}

-- Atk11 hits once when each segment is created. The beam stays visible
-- through the stream even if the caster started right next to the target.
local segment = new.kind {
    id = "navis/beam",
    pool = "effect",
    state = { hold = "u8" },
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(BEAM)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(1 - me.alliance)
            me.sprite:set_animation(0)
            me.visible = true
            scene.height(me, 0x1E_0000)
            me.timer = 0
            me:set_lifecycle("update")
        end
        if me.timer == 3 then
            me.sprite:set_animation(1)
        elseif me.timer == me.state.hold then
            me.sprite:set_animation(2)
        elseif me.timer >= me.state.hold + 3 then
            me:free()
            return
        end
        me.sprite:step()
        me.timer += 1
    end,
}

local fire = scene.actor {
    id = "navis/fireman", sprite = asset.sprite("fireman"), duration = 294,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t == 0 then
            me.sprite:set_animation(2)
        elseif t == 10 then
            me.sprite:set_animation(0)
        elseif t == 55 then
            me.sprite:set_animation(7)
        elseif t == 85 then
            me.sprite:set_animation(8)
        elseif t == 97 then
            me.sprite:set_animation(9)
        elseif t == 217 then
            me.sprite:set_animation(10)
        elseif t == 229 then
            me.sprite:set_animation(1)
        elseif t == 234 then
            me.visible = false
        end
        local f = t - 97
        if f >= 0 and f <= 120 and f % 15 == 0 then
            battle.play_sound(FLAME)
        end
        if f >= 0 and f <= 12 and f % 3 == 0 then
            local x, y = me.panel_x + me.facing * (1 + f // 3), me.panel_y
            if field.valid(x, y) then
                local o = scene.spawn(segment, me, x, y)
                if o then
                    o.state.hold = 120 - f
                end
                if scene.target_at(me, x, y) then
                    strike.panel(me, x, y, me.damage, 1, 2)
                end
            end
        end
    end,
}

local ice = scene.actor {
    id = "navis/iceman", sprite = asset.sprite("iceman"), duration = 308,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t == 0 then
            me.sprite:set_animation(2)
        elseif t == 6 then
            me.sprite:set_animation(0)
        elseif t == 51 then
            me.sprite:set_animation(3)
        elseif t == 58 then
            me.sprite:set_animation(4)
            scene.fx(me, HAND, me.panel_x, me.panel_y, 0, 1 - me.alliance)
        elseif t == 178 then
            me.sprite:set_animation(5)
        elseif t == 242 then
            me.sprite:set_animation(1)
        elseif t == 248 then
            me.visible = false
        end
        -- Each row keeps its cadence through holes and stolen panels.
        local f = t - 58
        if f >= 0 and f <= 120 and f % 30 == 0 then
            local x = me.panel_x + (1 + f // 30) * me.facing
            for y = 1, 3 do
                local p = field.panel(x, y)
                if p and field.solid(x, y) then
                    scene.fx(me, ICE, x, y)
                    battle.play_sound(SPIKE)
                    -- B6XJ OV9 0x021D150C = [0x8A0, 0x850]: hits opposing actors/obstacles regardless of panel ownership.
                    if scene.target_at(me, x, y) then
                        strike.panel(me, x, y, me.damage, 2, 2, nil, nil, status.freeze)
                    end
                end
            end
        end
    end,
}

local elec = scene.actor {
    id = "navis/elecman", sprite = asset.sprite("elecman"), duration = 206,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t == 0 then
            me.sprite:set_animation(2)
        elseif t == 4 then
            me.sprite:set_animation(0)
        elseif t == 34 then
            me.sprite:set_animation(3)
        elseif t == 50 then
            me.sprite:set_animation(4)
            local target = battle.player(1 - me.alliance)
            if target and target.active then
                me.state.tx, me.state.ty = target.panel_x, target.panel_y
            end
        elseif t == 80 and me.state.tx ~= 0 then
            scene.fx(me, BOLT, me.state.tx, me.state.ty, 0x14_0000)
            battle.play_sound(ZAP)
        elseif t == 89 and me.state.tx ~= 0 then
            strike.panel(me, me.state.tx, me.state.ty, me.damage, 3, 2)
        elseif t == 110 then
            me.sprite:set_animation(6)
        elseif t == 112 then
            me.sprite:set_animation(0)
        elseif t == 172 then
            me.sprite:set_animation(1)
        elseif t == 176 then
            me.visible = false
        end
    end,
}

return merge {
    scene.series("woodman", wood, "W", "wood", { 70, 100, 130 }),
    scene.series("fireman", fire, "F", "fire", { 110, 140, 180 }),
    scene.series("iceman", ice, "I", "aqua", { 80, 100, 120 }),
    scene.series("elecman", elec, "E", "elec", { 90, 120, 150 }),
}
