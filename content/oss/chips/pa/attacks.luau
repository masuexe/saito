--!strict
local scene = require("../../lib/scene")
local strike = require("../../lib/strike")
local visuals = require("./visuals")
local BODY = asset.sprite("megaman")

local function cast(id: string, duration: number, tick: (Object, Object, number, number) -> ()): DimHook
    return scene.hook(scene.actor {
        id = "pa/" .. id, sprite = BODY, player = true, follow_form = true,
        wait = 0, duration = duration, silent_entry = true, silent_exit = true,
        tick = tick,
    }, 1)
end

local STAMP = asset.sprite("stamp-arm")
local RAISE = new.effect { id = "pa/raise", sprite = STAMP, anim = 0, steps = 3 }
local HOVER = new.effect { id = "pa/hover", sprite = STAMP, anim = 1, steps = 28 }
local DROP = new.effect { id = "pa/drop", sprite = STAMP, anim = 2, steps = 89 }
local RETRACT = new.effect { id = "pa/retract", sprite = STAMP, anim = 3, steps = 3 }
local RING = new.effect { id = "pa/stamp-ring", sprite = asset.sprite("gaia-wave"), anim = 0, steps = 22 }
local SLAM = asset.sound("gutsman-smash")

local stamp = cast("hvystamp", 160, function(me: Object, _user: Object, t: number, _tier: number)
    if t == 0 then
        me.sprite:set_animation(1)
    elseif t == 31 then
        me.sprite:set_animation(3)
    elseif t == 35 then
        local victim = battle.player(1 - me.alliance)
        if victim and victim.active then
            scene.place(me, victim.panel_x, victim.panel_y)
        end
        scene.height(me, 0x40_0000)
        me.sprite:set_animation(27)
        visuals.arm(me, RAISE)
    elseif t == 38 then
        me.sprite:set_animation(28)
        me.related2 = visuals.arm(me, HOVER)
    elseif t > 58 and t < 66 then
        scene.height(me, (66 - t) * 0x8_0000)
        local arm = me.related2
        if arm and arm.active then
            arm.pos = visuals.front(me.pos)
        end
    elseif t == 66 then
        scene.height(me, 0)
        battle.shake_camera(2, 45)
        battle.play_sound(SLAM)
        me.sprite:set_animation(29)
        visuals.arm(me, DROP)
        visuals.fx(me, RING, me.pos)
    elseif t == 155 then
        me.sprite:set_animation(30)
        visuals.arm(me, RETRACT)
    elseif t == 158 then
        strike.panel(me, me.panel_x, me.panel_y, me.damage, 0, 2)
        me.visible = false
    end
end)

local FIST = asset.sprite("punch")
local PUNCH = new.effect { id = "pa/punch", sprite = FIST, anim = 0, steps = 23 }
local EXTEND = new.effect { id = "pa/extend", sprite = FIST, anim = 1, steps = 18 }
local SWING = asset.sound("big-straight")

local punch = cast("bgstrait", 96, function(me: Object, user: Object, t: number, _tier: number)
    if t == 0 then
        me.sprite:set_animation(38)
        visuals.arm(me, PUNCH)
    elseif t == 10 then
        battle.play_sound(SWING)
        local x = me.panel_x + me.facing
        if scene.target_at(me, x, me.panel_y) then
            strike.panel(me, x, me.panel_y, me.damage, 0, 2)
        end
    elseif t == 31 then
        me.visible = false
        dimming.show_user(user)
    end
    -- Atk[0x41] (OV9 0x021AFE92): timer=5 ticks immediately on init -> spawns every 4f (t=10,14,18,22).
    if t >= 10 and (t - 10) % 4 == 0 then
        local x = me.panel_x + (2 + (t - 10) // 4) * me.facing
        if field.valid(x, me.panel_y) then
            scene.fx(me, EXTEND, x, me.panel_y)
            if scene.target_at(me, x, me.panel_y) then
                strike.panel(me, x, me.panel_y, me.damage, 0, 2)
            end
        end
    end
end)

local RAIN = asset.sprite("drain-rain")
local CLOUD = new.effect { id = "pa/rain", sprite = RAIN, anim = 0, steps = 46 }
local BURST = asset.sound("burst")

-- Contact sets the drain latch before the victim processes damage.
local curtain = new.kind {
    id = "pa/rain-curtain",
    pool = "attack",
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(RAIN)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(me.alliance)
            me.sprite:set_animation(1)
            me.visible = true
            me.timer = 0
            me:set_lifecycle("update")
        end
        if me.action == 4 then
            me.timer -= 1
            if me.timer == 0 then
                me:free()
                return
            end
            me.visible = bit32.btest(me.timer, 2)
        elseif scene.enemy_at(me, me.panel_x, me.panel_y) then
            local owner = me.related1
            if owner and owner.active then
                owner.state.count = 1
            end
            strike.panel(me, me.panel_x, me.panel_y, me.damage, 0, 2)
            me:set_action(4)
            me.timer = 30
        else
            me.pos = Vec3.new(me.pos.x + me.facing * 0x4_0000, me.pos.y, 0)
            local x = field.panel_at(me.pos.x, me.pos.y, me.alliance)
            if not field.valid(x, me.panel_y) then
                me:free()
                return
            end
            me.panel_x = x
        end
        me.sprite:step()
    end,
}

local rain = cast("bloodsuk", 168, function(me: Object, user: Object, t: number, _tier: number)
    if t == 0 or t == 84 then
        me.sprite:set_animation(1)
    elseif t == 31 then
        me.sprite:set_animation(15)
        visuals.arm(me, CLOUD)
    elseif t == 64 then
        battle.play_sound(BURST)
        local x = me.panel_x + me.facing
        if field.valid(x, 2) then
            for y = 3, 1, -1 do
                local o = scene.spawn(curtain, me, x, y)
                if o then
                    o.related1 = me
                end
            end
        end
    elseif t == 167 and me.state.count ~= 0 then
        user:heal(200, true)
    end
end)

local ARM = asset.sprite("wind-arm")
local GATHER = new.effect { id = "pa/gather", sprite = ARM, anim = 4, steps = 24 }
local SPIN = new.effect { id = "pa/spin", sprite = ARM, anim = 6, steps = 120 }
local LOWER = new.effect { id = "pa/lower", sprite = ARM, anim = 7, steps = 12 }
local WIND = new.effect { id = "pa/wind", sprite = asset.sprite("vortex"), anim = 0, steps = 5 }
local GUST = asset.sound("vortex")

local storm = cast("storm", 192, function(me: Object, user: Object, t: number, _tier: number)
    if t == 0 then
        me.sprite:set_animation(31)
        visuals.arm(me, GATHER)
    elseif t == 24 then
        me.sprite:set_animation(33)
        visuals.arm(me, SPIN)
    elseif t == 144 then
        me.sprite:set_animation(34)
        visuals.arm(me, LOWER)
    elseif t == 156 then
        -- B6XJ OV9 0x021C725A -> OV0 0x0205F894 (`ListOccupiedPanelsAhead`): strictly ahead of user.
        for x = me.panel_x + me.facing, if me.facing > 0 then 6 else 1, me.facing do
            for y = 1, 3 do
                if field.valid(x, y) and scene.target_at(me, x, y) then
                    strike.panel(me, x, y, me.damage, 0, 2)
                end
            end
        end
        me.visible = false
        dimming.show_user(user)
    end
    if t >= 25 and t <= 144 then
        if (t - 24) % 2 == 0 then
            visuals.scatter(me, WIND)
        end
        if (t - 25) % 20 == 0 then
            battle.play_sound(GUST)
        end
    end
end)

return { stamp = stamp, punch = punch, rain = rain, storm = storm }
