--!strict
local scene = require("../../lib/scene")
local strike = require("../../lib/strike")
local visuals = require("./visuals")

local SS = asset.sprite("ssrockman")
local ROGUE = asset.sprite("rogue")
local START, READY = asset.sound("hero-charge"), asset.sound("hero-ready")
local SHOT, CUT = asset.sound("buster"), asset.sound("sword")
local SPARK = new.effect { id = "pa/star-shot", sprite = asset.sprite("sword-spark"), anim = 0, steps = 9 }
local BLADE = new.effect { id = "pa/rogue-cut", sprite = asset.sprite("rogue-slash"), anim = 0, steps = 12 }
local ORBS = {
    new.effect { id = "pa/partner-charge1", sprite = asset.sprite("charge-glow"), anim = 0, steps = 32 },
    new.effect { id = "pa/partner-charge2", sprite = asset.sprite("charge-glow"), anim = 1, steps = 32 },
    new.effect { id = "pa/partner-charge3", sprite = asset.sprite("charge-glow"), anim = 2, steps = 32 },
}

-- Both finishers use the scan at OV0 0x0205F894. The sweep starts
-- strictly ahead of the gunner and includes occupied obstacle panels.
local function hit_ahead(me: Object)
    for x = me.panel_x + me.facing, if me.facing > 0 then 6 else 1, me.facing do
        for y = 3, 1, -1 do
            if field.valid(x, y) and strike.occupied(x, y) then
                strike.panel(me, x, y, me.damage, 0, 2)
            end
        end
    end
end

local function offset(me: Object, sign: number)
    local pos = me.pos
    me.pos = Vec3.new(pos.x + sign * me.facing * 0xA_0000, pos.y + sign * 0x6_0000, pos.z)
end

local function companion(id: string, body: SpriteAsset, stars: boolean): Kind
    return new.kind {
        id = id, pool = "effect",
        update = function(me: Object)
            if me.lifecycle == "init" then
                me.sprite:load(body)
                me.sprite.shadow = "ground"
                me.sprite:set_flip(if stars then me.alliance else 1 - me.alliance)
                me.sprite:set_animation(if stars then 2 else 1)
                offset(me, -1)
                me.visible = true
                me.timer = 0
                me:set_lifecycle("update")
            end
            local t = me.timer
            if stars then
                if t == 4 or t == 185 then
                    me.sprite:set_animation(1)
                elseif t >= 34 and t < 184 and (t - 34) % 5 == 0 then
                    me.sprite:set_animation(4)
                elseif t == 190 then
                    me.sprite:set_animation(39)
                elseif t == 230 then
                    me.sprite:set_animation(6)
                elseif t == 252 then
                    me.sprite:set_animation(1)
                elseif t == 330 then
                    me.sprite:set_animation(3)
                elseif t == 334 then
                    me:free()
                    return
                end
            else
                if t == 5 or t == 346 then
                    me.sprite:set_animation(0)
                elseif t >= 156 and t < 346 then
                    local phase = (t - 156) % 19
                    if phase == 0 then
                        me.sprite:set_animation(3)
                        battle.play_sound(CUT)
                    elseif phase == 8 then
                        visuals.scatter(me, BLADE)
                    end
                elseif t == 376 then
                    me.sprite:set_animation(2)
                elseif t == 381 then
                    me:free()
                    return
                end
            end
            me.sprite:step()
            me.timer += 1
        end,
    }
end

local star = companion("pa/ss-partner", SS, true)
local rogue = companion("pa/rogue-partner", ROGUE, false)

local function pair(me: Object, partner: Kind)
    me.related2 = scene.spawn(partner, me, me.panel_x, me.panel_y)
    offset(me, 1)
    me.sprite:set_animation(2)
end

local function fire(me: Object, phase: number)
    if phase == 0 then
        me.sprite:set_animation(4)
        battle.play_sound(SHOT)
    elseif phase == 3 then
        visuals.scatter(me, SPARK)
    end
end

-- Act100 synchronizes Atk5E and Atk5F. They fire side by side for
-- 150 ticks, draw their swords, then deliver one charged hit per target.
local rock = scene.actor {
    id = "pa/dblrock", sprite = asset.sprite("megaman"), player = true, duration = 335, hold = 15,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t == 0 then
            pair(me, star)
        elseif t == 4 or t == 184 or t == 252 then
            me.sprite:set_animation(1)
        elseif t >= 34 and t < 184 then
            fire(me, (t - 34) % 5)
        elseif t == 189 then
            me.sprite:set_animation(39)
            battle.play_sound(START)
        elseif t == 229 then
            me.sprite:set_animation(6)
            battle.play_sound(CUT)
        elseif t == 235 then
            hit_ahead(me)
        elseif t == 329 then
            me.sprite:set_animation(3)
        end
    end,
}

-- Act78 carries the damage while Act79 slashes. The opening volley
-- resolves once, independently of the thirty-five individual shots.
local heroes = scene.actor {
    id = "pa/dblhero2", sprite = asset.sprite("megaman"), player = true, duration = 383, hold = 15,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t == 0 then
            pair(me, rogue)
        elseif t == 4 or t == 331 then
            me.sprite:set_animation(1)
        elseif t == 60 or t == 92 or t == 124 then
            local glow = ORBS[(t - 60) // 32 + 1]
            visuals.fx(me, glow, me.pos)
            local partner = me.related2
            if partner and partner.active then
                visuals.fx(me, glow, partner.pos)
            end
            if t == 60 then
                battle.play_sound(START)
            end
        elseif t > 96 and t < 156 and (t - 96) % 10 == 0 then
            battle.play_sound(READY)
        elseif t >= 156 and t < 331 then
            if t == 156 then
                hit_ahead(me)
            end
            fire(me, (t - 156) % 5)
        elseif t == 376 then
            me.sprite:set_animation(3)
        end
    end,
}

return { rock = scene.hook(rock, 1), heroes = scene.hook(heroes, 1) }
