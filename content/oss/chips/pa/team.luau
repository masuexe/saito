--!strict
local scene = require("../../lib/scene")
local strike = require("../../lib/strike")
local stealth = require("../../lib/stealth")
local visuals = require("./visuals")
local BODY = asset.sprite("megaman")
local SS_BODY = asset.sprite("ssrockman")
local BEAM = asset.sprite("warp-beam")
local OUT = new.effect { id = "pa/out", sprite = BEAM, anim = 0, steps = 4 }
local IN = new.effect { id = "pa/in", sprite = BEAM, anim = 1, steps = 4 }

local function offset(me: Object, front: number, y: number, z: number): Vec3
    local p = me.pos
    return Vec3.new(p.x + front * me.facing * 0x10000, p.y + y * 0x10000, p.z + z * 0x10000)
end

local TOSS = asset.sound("burst")
local IMPACT = asset.sound("hit-bomb")
local TRAIL = new.effect { id = "pa/toss", sprite = asset.sprite("guts-toss"), anim = 0, steps = 48 }
local BLAST = new.effect { id = "pa/toss-blast", sprite = asset.sprite("heater-burst"), anim = 0, steps = 36 }

local function finish_toss(me: Object)
    local trail = me.related2
    if trail and trail.active then
        trail:free()
    end
    me:free()
end

local ball = new.kind {
    id = "pa/tossed",
    pool = "attack",
    update = function(me: Object)
        if me.lifecycle == "init" then
            -- B6XJ OV9 0x021C6834 -> OV0 0x0206F3C0: swap EXE vs SS MegaMan sprite by active form.
            local is_exe = battle.navi(me.alliance).form.base
            me.sprite:load(if is_exe then BODY else SS_BODY)
            me.sprite.shadow = "ground"
            me.sprite.palette = if is_exe then me.alliance * 4 else 0
            me.sprite:set_flip(me.alliance)
            me.sprite:set_animation(1)
            me.visible = true
            me.timer = 0
            me:set_lifecycle("update")
        elseif me.timer == 59 then
            me.sprite:set_animation(36)
        elseif me.timer == 73 then
            me.sprite:set_animation(37)
            me.related2 = visuals.arm(me, TRAIL)
            battle.play_sound(TOSS)
        elseif me.timer > 73 then
            if scene.target_at(me, me.panel_x, me.panel_y) then
                strike.panel(me, me.panel_x, me.panel_y, me.damage, 0, 2)
                visuals.fx(me, BLAST, offset(me, 0, 0, 24))
                battle.play_sound(IMPACT)
                finish_toss(me)
                return
            end
            me.pos = offset(me, 6, 0, 0)
            local x = field.panel_at(me.pos.x, me.pos.y, me.alliance)
            if not field.valid(x, me.panel_y) then
                finish_toss(me)
                return
            end
            me.panel_x = x
            local trail = me.related2
            if trail and trail.active then
                trail.pos = visuals.front(me.pos)
            end
        end
        me.sprite:step()
        me.timer += 1
    end,
}

local toss = scene.actor {
    id = "pa/gtsshoot", sprite = asset.sprite("gutsman"), duration = 192, wait = 0,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t == 0 then
            me.pos = offset(me, 0, -1, -1)
            me.sprite:set_animation(2)
            visuals.fx(me, IN, offset(me, 0, 0, 16))
            scene.spawn(ball, me, me.panel_x, me.panel_y)
        elseif t == 59 then
            me.sprite:set_animation(5)
        elseif t == 96 then
            me.sprite:set_animation(0)
        elseif t == 116 then
            me.sprite:set_animation(1)
            visuals.fx(me, OUT, offset(me, 0, 0, 16))
        elseif t == 117 then
            me.visible = false
        end
    end,
}

local LOVE = asset.sprite("life-saver")
local HEART = new.effect { id = "pa/life-heart", sprite = LOVE, anim = 0, steps = 14 }
local GLOW = new.effect { id = "pa/life-glow", sprite = LOVE, anim = 1, steps = 100 }
local RECOVER = new.effect { id = "pa/heal", sprite = asset.sprite("heal"), anim = 0, steps = 16 }
local HEAL = asset.sound("sfx-recover")

-- Act4D heals to max. OSS Dim_LifeSavr (OV9 0x021B76B8) grants 480 ticks (8s) of Invis + SFX 145
-- (stealth.invis plays SFX 145).
local life = scene.actor {
    id = "pa/lifesavr", sprite = asset.sprite("roll"), duration = 253,
    wait = 0, keep_user = true, silent_exit = true,
    tick = function(me: Object, user: Object, t: number, _tier: number)
        if t == 0 then
            me.pos = offset(me, -20, -1, -1)
            me.sprite:set_flip(me.alliance)
            me.sprite:set_animation(2)
            visuals.fx(me, IN, offset(me, 0, 0, 32))
        elseif t == 3 then
            me.sprite:set_animation(0)
        elseif t == 44 then
            me.sprite:set_animation(5)
        elseif t == 74 then
            visuals.fx(me, HEART, me.pos)
        elseif t == 88 then
            visuals.fx(me, GLOW, me.pos)
            visuals.fx(me, RECOVER, user.pos)
            user:heal(user.max_hp, true)
            battle.play_sound(HEAL)
        elseif t == 188 then
            me.sprite:set_animation(6)
        elseif t == 228 then
            me.sprite:set_animation(1)
        elseif t == 231 then
            me.visible = false
        elseif t == 252 then
            stealth.invis(user, 480)
        end
    end,
}

local PROTO = asset.sprite("protoman")
local CHARGE = asset.sprite("charge-glow")
local ORBS = {
    new.effect { id = "pa/charge-1", sprite = CHARGE, anim = 0, steps = 33 },
    new.effect { id = "pa/charge-2", sprite = CHARGE, anim = 1, steps = 32 },
    new.effect { id = "pa/charge-3", sprite = CHARGE, anim = 2, steps = 31 },
}
local SHOT = new.effect { id = "pa/hero-shot", sprite = asset.sprite("sword-spark"), anim = 0, steps = 9 }
local SLASH = new.effect { id = "pa/hero-cut", sprite = asset.sprite("wide-slash"), anim = 0, steps = 15 }
local START, READY = asset.sound("hero-charge"), asset.sound("hero-ready")
local FIRE, CUT = asset.sound("buster"), asset.sound("sword")

-- Act4E repeats the five-frame shot 35 times while Act4F repeats the
-- seventeen-frame slash ten times. Effects use RNG. Only the final
-- sweep after both actors leave creates a damaging panel hitbox.
local partner = new.kind {
    id = "pa/partner",
    pool = "effect",
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(PROTO)
            me.sprite.shadow = "ground"
            me.sprite:set_flip(1 - me.alliance)
            me.sprite:set_animation(2)
            me.pos = offset(me, -10, -6, 0)
            me.visible = true
            me.timer = 0
            me:set_lifecycle("update")
        end
        local t = me.timer
        if t == 326 then
            me.sprite:set_animation(4)
        elseif t == 357 then
            me.sprite:set_animation(1)
        elseif t == 361 then
            me:free()
            return
        elseif t >= 156 and t < 326 then
            local f = (t - 156) % 17
            if f == 0 then
                me.sprite:set_animation(3)
                if t > 156 then
                    battle.play_sound(CUT)
                end
            elseif f == 5 then
                visuals.scatter(me, SLASH)
            end
        end
        me.sprite:step()
        me.timer += 1
    end,
}

local heroes = scene.actor {
    id = "pa/2xhero", sprite = BODY, player = true, duration = 368, wait = 30,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t == 0 then
            me.pos = offset(me, 10, 6, 0)
            me.sprite:set_animation(2)
            me.related2 = scene.spawn(partner, me, me.panel_x, me.panel_y)
        elseif t == 60 or t == 93 or t == 125 then
            local fx = ORBS[if t == 60 then 1 elseif t == 93 then 2 else 3]
            visuals.fx(me, fx, me.pos)
            local other = me.related2
            if other and other.active then
                visuals.fx(me, fx, other.pos)
            end
            if t == 60 then
                battle.play_sound(START)
            end
        elseif t >= 101 and t < 156 and (t - 101) % 10 == 0 then
            battle.play_sound(READY)
        elseif t >= 156 and t < 331 then
            local f = (t - 156) % 5
            if f == 0 then
                me.sprite:set_animation(4)
                if t > 156 then
                    battle.play_sound(FIRE)
                end
            elseif f == 3 then
                visuals.scatter(me, SHOT)
            end
        elseif t == 331 then
            me.sprite:set_animation(1)
        elseif t == 362 then
            me.sprite:set_animation(3)
        elseif t == 367 then
            -- B6XJ OV9 0x021CCB2A -> OV0 0x0205F894 (`ListOccupiedPanelsAhead`): strictly ahead of user.
            for x = me.panel_x + me.facing, if me.facing > 0 then 6 else 1, me.facing do
                for y = 1, 3 do
                    if field.valid(x, y) and scene.target_at(me, x, y) then
                        strike.panel(me, x, y, me.damage, 0, 2)
                    end
                end
            end
        end
    end,
}

return { toss = scene.hook(toss, 1), life = scene.hook(life, 1), heroes = scene.hook(heroes, 1) }
