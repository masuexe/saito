--!strict
local scene = require("../../lib/scene")
local strike = require("../../lib/strike")
local visuals = require("./visuals")

local BODY = asset.sprite("megaman")
local SS = asset.sprite("ssrockman")
local ROGUE = asset.sprite("rogue")
local WAR_ROCK = asset.sprite("war-rock")
local WAVE_SPR = asset.sprite("double-rock-wave")

local START, READY = asset.sound("hero-charge"), asset.sound("hero-ready")
local SHOT, SS_SHOT = asset.sound("buster"), asset.sound("ss-buster")
local CUT, SS_SLASH = asset.sound("sword"), asset.sound("ss-slash")

local SWORD_ARM = new.effect { id = "pa/dblrock-sword", sprite = asset.sprite("sword"), anim = 0, steps = 22 }
local STAR_SHOT = new.effect { id = "pa/star-shot", sprite = asset.sprite("star-shot"), anim = 0, steps = 13 }
local WAR_SLASH = new.effect { id = "pa/war-rock-slash", sprite = asset.sprite("war-rock-slash"), anim = 0, steps = 30 }
local HERO_SHOT = new.effect { id = "pa/hero2-shot", sprite = asset.sprite("sword-spark"), anim = 0, steps = 9 }
local BLADE = new.effect { id = "pa/rogue-cut", sprite = asset.sprite("rogue-hero-slash"), anim = 0, steps = 12 }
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

-- B6XJ OV9 0x021CFA70: scan row 2 from col 2 (side 0) or col 5 (side 1) stepping backward
-- for the first friendly panel; fallback to the user's current panel.
local function dblrock_panel(me: Object): (number, number)
    local x = if me.alliance == 0 then 2 else 5
    while x >= 1 and x <= 6 do
        local p = field.panel(x, 2)
        if p and p.alliance == me.alliance then
            return x, 2
        end
        x -= me.facing
    end
    return me.panel_x, me.panel_y
end

-- Effect 0x5B (OV9 0x021A8460): forward-moving Double Rockman sword wave (01-42), vx = 8 px/f.
local dblrock_wave = new.kind {
    id = "pa/dblrock-wave",
    pool = "effect",
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(WAVE_SPR)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(me.alliance)
            me.sprite:set_animation(0)
            me.visible = true
            me:set_lifecycle("update")
        end
        me.pos = Vec3.new(me.pos.x + me.facing * 8 * 0x10000, me.pos.y, me.pos.z)
        local x = field.panel_at(me.pos.x, me.pos.y, me.alliance)
        if not field.valid(x, 2) then
            me:free()
            return
        end
        me.sprite:step()
    end,
}

-- Atk 0x60 (OV9 0x021B4418): War-Rock companion during Double Rockman.
-- Teleports ahead every 15f during the volley spawning 01-3e + SFX 117, then returns to SS
-- MegaMan and performs anim 3 + SFX 260 on the final synchronized slash.
local dblrock_war = new.kind {
    id = "pa/dblrock-war-rock",
    pool = "effect",
    state = { home_x = "u8", home_y = "u8" },
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(WAR_ROCK)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(me.alliance)
            me.sprite:set_animation(1)
            local partner = me.related1
            if partner and partner.active then
                me.pos = Vec3.new(partner.pos.x, partner.pos.y, 20 * 0x10000)
            else
                scene.height(me, 20 * 0x10000)
            end
            me.visible = true
            me.timer = 0
            me:set_lifecycle("update")
        end
        local t = me.timer
        if t == 5 or t == 189 or t == 259 then
            me.sprite:set_animation(0)
        elseif t >= 34 and t < 184 and (t - 34) % 15 == 0 then
            local width = if me.facing == 1 then 6 - me.state.home_x else me.state.home_x - 1
            if width > 0 then
                local r = battle.rng()
                local x = (if me.facing == 1 then me.state.home_x + 1 else 1) + bit32.rshift(r, 16) % width
                local y = 1 + bit32.band(r, 0xFFFF) % 3
                local cx, cy = field.center(x, y)
                me.pos = Vec3.new(cx, cy, 20 * 0x10000)
                me.sprite:set_animation(3)
                visuals.fx(me, WAR_SLASH, Vec3.new(cx, cy, 0))
                battle.play_sound(CUT)
            end
        elseif t == 184 then
            local partner = me.related1
            if partner and partner.active then
                me.pos = Vec3.new(partner.pos.x, partner.pos.y, 20 * 0x10000)
            else
                scene.place(me, me.state.home_x, me.state.home_y)
                scene.height(me, 20 * 0x10000)
            end
            me.sprite:set_animation(1)
        elseif t == 229 then
            me.sprite:set_animation(3)
            battle.play_sound(SS_SLASH)
        elseif t == 329 then
            me.sprite:set_animation(2)
        elseif t >= 334 then
            me:free()
            return
        end
        me.sprite:step()
        me.timer += 1
    end,
}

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
                    visuals.arm(me, SWORD_ARM)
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
                        if t > 156 then
                            battle.play_sound(CUT)
                        end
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

local function fire(me: Object, phase: number, sound: Sound, spark: Effect, play_sound: boolean)
    if phase == 0 then
        me.sprite:set_animation(4)
        if play_sound then
            battle.play_sound(sound)
        end
    elseif phase == 3 then
        visuals.scatter(me, spark)
    end
end

-- Act100 synchronizes Atk5E (EXE MegaMan), Atk5F (SS MegaMan), and Atk60 (War-Rock).
-- They fire side by side for 150 ticks, draw their swords, launch Effect 0x5B, and deliver 500 dmg.
local rock = scene.actor {
    id = "pa/dblrock", sprite = BODY, player = true, duration = 335, hold = 15,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t == 0 then
            local sx, sy = dblrock_panel(me)
            scene.place(me, sx, sy)
            pair(me, star)
            local wr = scene.spawn(dblrock_war, me, sx, sy)
            if wr then
                wr.related1 = me.related2
                wr.state.home_x, wr.state.home_y = sx, sy
            end
        elseif t == 4 or t == 184 or t == 252 then
            me.sprite:set_animation(1)
        elseif t >= 34 and t < 184 then
            fire(me, (t - 34) % 5, SHOT, STAR_SHOT, true)
        elseif t == 189 then
            me.sprite:set_animation(39)
        elseif t == 229 then
            me.sprite:set_animation(6)
            visuals.arm(me, SWORD_ARM)
        elseif t == 235 then
            hit_ahead(me)
            local p = me.pos
            local w = battle.spawn(dblrock_wave, Vec3.new(p.x + me.facing * 20 * 0x10000, p.y, p.z + 20 * 0x10000))
            if w then
                w.alliance, w.flip = me.alliance, me.flip
                w.run_while_dimmed = true
            end
        elseif t == 329 then
            me.sprite:set_animation(3)
        end
    end,
}

-- DimSetup[55]: Act78 (r4=1 -> SS MegaMan + SFX 250) + Act79 (r4=1 -> Rogue + Fx00[0x38] 01-44).
local heroes = scene.actor {
    id = "pa/dblhero2", sprite = SS, player = true, palette = 0, duration = 383, hold = 15,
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
            fire(me, (t - 156) % 5, SS_SHOT, HERO_SHOT, t > 156)
        elseif t == 376 then
            me.sprite:set_animation(3)
        end
    end,
}

return { rock = scene.hook(rock, 1), heroes = scene.hook(heroes, 1) }
