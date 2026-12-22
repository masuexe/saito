--!strict
local merge = require("@exelib/merge")
local scene = require("../../lib/scene")
local strike = require("../../lib/strike")

local CUT = asset.sound("sword")
local WARP = asset.sound("warp")
local CLOCK = asset.sprite("clock-face")
local FLASH = asset.sprite("clock-flash")
local CHIME_FX = new.effect { id = "clock/chime", sprite = asset.sprite("clock-chime"), anim = 1, steps = 30 }
local HIT_SPARK = new.effect { id = "navis/crossover-spark", sprite = asset.sprite("hit-spark"), anim = 0, palette = 0, steps = 10 }
local TICK, CHIME, BEAM = asset.sound("clock-tick"), asset.sound("clock-chime"), asset.sound("clock-beam")

-- B6XJ OV9 0x021D4770 / 0x021D4778: ClockMan actor spawn column indexed by target edge `tx`.
local CLOCK_COL_SIDE0 = { 1, 1, 1, 2, 2, 2 }
local CLOCK_COL_SIDE1 = { 5, 5, 5, 5, 6, 6 }

-- The first column containing even one enemy panel. The two-column
-- attack must remain on the grid even when the last column stands alone.
local function clock_edge(me: Object): number
    for i = 1, 5 do
        local x = if me.alliance == 0 then i else 7 - i
        for y = 1, 3 do
            local p = field.panel(x, y)
            if p and p.alliance ~= me.alliance then
                return x
            end
        end
    end
    return if me.alliance == 0 then 5 else 2
end

-- Eff55 (hour hand, anim 2) & Eff56 (minute hand, anim 1): follow Eff57 at (x, y+2, z+2)
-- with affine rotation from 9:00 -> 12:00 across the 120f descent, then hold at 12:00.
local clock_hand = new.kind {
    id = "navis/clock-hand",
    pool = "effect",
    state = { minute = "bool" },
    update = function(me: Object)
        local orb = me.related1
        if not orb or not orb.active then
            me:free()
            return
        end
        if me.lifecycle == "init" then
            me.sprite:load(CLOCK)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(0)
            me.sprite:set_animation(if me.state.minute then 1 else 2)
            me.visible = true
            me:set_lifecycle("update")
        end
        local p = orb.pos
        me.pos = Vec3.new(p.x, p.y + 0x2_0000, p.z + 0x2_0000)
        local e = orb.timer
        if e < 120 then
            if me.state.minute then
                me.sprite.rotation = ((e % 40) * 256 // 40) % 256
            else
                me.sprite.rotation = (192 + e * 64 // 120) % 256
            end
        else
            me.sprite.rotation = 0
        end
        me.sprite:step()
    end,
}

-- Eff53 (OV9 0x021A7BA4): spawns at Eff57 + (0, +56px, 0) = (mid_x, +11px, +3px), flip=0.
local clock_beam = new.kind {
    id = "navis/clock-beam",
    pool = "effect",
    state = { tx = "u8" },
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(FLASH)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(0)
            me.sprite:set_animation(0)
            me.visible = true
            me.timer = 0
            battle.play_sound(BEAM)
            me:set_lifecycle("update")
        end
        local t = me.timer
        if t == 6 then
            for i = 0, 1 do
                for y = 1, 3 do
                    strike.settle(me, me.state.tx + i * me.facing, y, me.damage, 0, 2)
                end
            end
        elseif t == 12 then
            me.sprite:set_animation(1)
        elseif t == 102 then
            me.sprite:set_animation(2)
        elseif t >= 114 then
            me:free()
            return
        end
        me.sprite:step()
        me.timer += 1
    end,
}

-- Eff57 (OV9 0x021A810C): spawns at (mid_x, -45px, +93px), descends 0xC000/f for 120f
-- to (mid_x, -45px, +3px), rings chime VFX (01-40 anim 1), then spawns Eff53 at +30f.
local clock_orb = new.kind {
    id = "navis/clock-orb",
    pool = "effect",
    state = { tx = "u8" },
    update = function(me: Object)
        if me.lifecycle == "init" then
            local cx, _ = field.center(me.state.tx, 2)
            me.pos = Vec3.new(cx + me.facing * 0x14_0000, -45 * 0x10000, 93 * 0x10000)
            me.sprite:load(CLOCK)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(0)
            me.sprite:set_animation(0)
            me.visible = true
            me.timer = 0
            me:set_lifecycle("update")
            for _, is_minute in { false, true } do
                local h = battle.spawn(clock_hand, Vec3.new(me.pos.x, me.pos.y + 0x2_0000, me.pos.z + 0x2_0000))
                if h then
                    h.alliance, h.flip = me.alliance, me.flip
                    h.related1 = me
                    h.run_while_dimmed = true
                    h.state.minute = is_minute
                end
            end
        end
        local t = me.timer
        if t < 120 then
            me.pos = Vec3.new(me.pos.x, me.pos.y, me.pos.z - 0xC000)
        end
        if t >= 1 and t < 120 and (t - 1) % 20 == 0 then
            battle.play_sound(TICK)
        elseif t == 120 then
            local fx = battle.effect(Vec3.new(me.pos.x, me.pos.y + 0x1_0000, me.pos.z + 0x1_0000), CHIME_FX, 0)
            if fx then
                fx.run_while_dimmed = true
            end
            battle.play_sound(CHIME)
        elseif t == 150 then
            local beam = battle.spawn(clock_beam, Vec3.new(me.pos.x, me.pos.y + 56 * 0x10000, me.pos.z))
            if beam then
                beam.alliance, beam.flip = me.alliance, me.flip
                beam:set_damage_word(me.damage)
                beam.run_while_dimmed = true
                beam.state.tx = me.state.tx
            end
        elseif t >= 329 then
            me:free()
            return
        end
        me.sprite:step()
        me.timer += 1
    end,
}

-- DimSetup[52] (wait=60, hold=10) + Act84 (OV9 0x021CE228).
local clock = scene.actor {
    id = "navis/clockman", sprite = asset.sprite("clockman"), wait = 60, hold = 10, duration = 408,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t == 0 then
            me.state.tx = clock_edge(me)
            local col = if me.alliance == 0 then CLOCK_COL_SIDE0[me.state.tx] else CLOCK_COL_SIDE1[me.state.tx]
            scene.place(me, col, 2)
            me.sprite:set_animation(2)
        elseif t == 5 then
            me.sprite:set_animation(0)
        elseif t == 35 then
            me.sprite:set_animation(7)
        elseif t == 59 then
            local orb = scene.spawn(clock_orb, me, me.state.tx, 2)
            if orb then
                orb.state.tx = me.state.tx
            end
        elseif t == 388 then
            me.sprite:set_animation(1)
        elseif t == 393 then
            me.visible = false
        end
    end,
}

local ROGUE_SLASH = asset.sprite("rogue-slash")

local function rogue_flinch(me: Object, x: number)
    for y = me.panel_y - 1, me.panel_y + 1 do
        if scene.target_at(me, x, y) then
            strike.shake(me, x, y)
            scene.fx(me, HIT_SPARK, x, y, 0x10_0000, 0)
        end
    end
end

local function rogue_strike(me: Object, x: number, multiplier: number)
    for y = me.panel_y - 1, me.panel_y + 1 do
        if field.valid(x, y) then
            strike.panel(me, x, y, me.damage * multiplier, 0, 2)
        end
    end
end

-- Atk61 (OV9 0x021B46C4): anim 1 (5f opening burst) -> anim 0 (2x15f flinch + 3x col hit)
-- -> glides smoothly forward at 8 px/f striking 1x damage per new column until OOB.
local rogue_wave = new.kind {
    id = "navis/rogue-wave",
    pool = "attack",
    state = { hit_col = "u8" },
    update = function(me: Object)
        if me.lifecycle == "init" then
            scene.height(me, 0)
            me.sprite:load(ROGUE_SLASH)
            me.sprite.shadow = "ground"
            me.sprite:set_flip(me.alliance)
            me.sprite:set_animation(1)
            me.visible = true
            me.timer = 0
            me:set_lifecycle("update")
        end
        local t = me.timer
        if t == 5 then
            me.sprite:set_animation(0)
            battle.play_sound(CUT)
            rogue_flinch(me, me.panel_x)
        elseif t == 20 then
            battle.play_sound(CUT)
            rogue_flinch(me, me.panel_x)
        elseif t == 35 then
            battle.play_sound(CUT)
            rogue_strike(me, me.panel_x, 3)
            me.state.hit_col = me.panel_x
        elseif t > 35 then
            me.pos = Vec3.new(me.pos.x + me.facing * 8 * 0x10000, me.pos.y, 0)
            local x = field.panel_at(me.pos.x, me.pos.y, me.alliance)
            if not field.valid(x, me.panel_y) then
                me:free()
                return
            end
            if x ~= me.state.hit_col then
                me.state.hit_col = x
                me.panel_x = x
                rogue_strike(me, x, 1)
            end
        end
        me.sprite:step()
        me.timer += 1
    end,
}

-- OV0 0206DA6C walks the living enemy actors, excluding attack objects
-- such as stage blocks. In a duel only the opposing player can match.
local function lock_target(me: Object): Object?
    local enemy = battle.player(1 - me.alliance)
    if enemy and enemy.active and enemy.hp > 0 and (enemy.panel_x - me.panel_x) * me.facing > 0 then
        return enemy
    end
    return nil
end

-- DimSetup[56] (wait=60, hold=10) + Act115 (OV9 0x021CFBB4): skips warp if already at (tx, ty).
local rogue = scene.actor {
    id = "navis/rogue", sprite = asset.sprite("rogue"), wait = 60, hold = 10, duration = 204,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t == 0 then
            me.sprite:set_animation(1)
            me.state.tx, me.state.ty = me.panel_x, me.panel_y
            local target = lock_target(me)
            if target then
                me.state.tx, me.state.ty = target.panel_x - me.facing, target.panel_y
            end
        elseif t == 5 then
            me.sprite:set_animation(0)
        elseif t == 35 then
            if me.state.tx == me.panel_x and me.state.ty == me.panel_y then
                me.state.count = 10
                me.state.finish = 194
            else
                me.state.count = 0
                battle.play_sound(WARP)
                me.sprite:set_animation(4)
            end
        elseif t == 40 and me.state.count == 0 then
            scene.place(me, me.state.tx, me.state.ty)
            me.sprite:set_animation(1)
        elseif t == 45 and me.state.count == 0 then
            me.sprite:set_animation(0)
        end
        local f = t + me.state.count
        if f == 75 then
            me.sprite:set_animation(3)
        elseif f == 83 then
            local x = me.panel_x + me.facing
            if field.valid(x, me.panel_y) then
                scene.spawn(rogue_wave, me, x, me.panel_y)
            end
        elseif f == 184 then
            me.sprite:set_animation(2)
        elseif f == 189 then
            me.visible = false
        end
    end,
}

local WAR_ROCK = asset.sprite("war-rock")
local WAR_ROCK_SLASH = new.effect { id = "ss/war-rock-slash", sprite = asset.sprite("war-rock-slash"), anim = 0, steps = 30 }
local SS_RETICLE = asset.sprite("ss-reticle")
local SS_SWORD = new.effect { id = "ss/sword", sprite = asset.sprite("sword"), anim = 0, steps = 22 }
local SS_WIDE = new.effect { id = "ss/wide-slash", sprite = asset.sprite("wide-slash"), anim = 3, palette = 0, steps = 15 }
local SS_SEARCH, SS_LOCK, STEP = asset.sound("ss-search"), asset.sound("ss-lock"), asset.sound("ss-step")

local function front_center(me: Object): number
    for i = 6, 1, -1 do
        local x = if me.alliance == 0 then i else 7 - i
        local p = field.panel(x, 2)
        if p and p.alliance == me.alliance then
            return x
        end
    end
    return me.panel_x
end

-- Atk5D (OV9 0x021B3E88): War-Rock / Omega-Xis companion hovering at z=+20px.
local war_rock_act = new.kind {
    id = "navis/ss-war-rock",
    -- Atk5D draws before the scene actor at equal ground depth.
    pool = "attack",
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(WAR_ROCK)
            me.sprite.shadow = "ground"
            me.sprite:set_flip(me.alliance)
            me.sprite:set_animation(1)
            scene.height(me, 20 * 0x10000)
            me.visible = true
            me.timer = 0
            me:set_lifecycle("update")
        end
        local t = me.timer
        if t == 5 then
            me.sprite:set_animation(0)
        elseif t == 35 then
            me.sprite:set_animation(3)
            battle.play_sound(CUT)
            local slash = battle.effect(Vec3.new(me.pos.x, me.pos.y, 0), WAR_ROCK_SLASH, me.alliance)
            if slash then
                slash.run_while_dimmed = true
            end
        elseif t == 65 then
            me.sprite:set_animation(0)
        elseif t == 95 then
            me.sprite:set_animation(2)
        elseif t >= 100 then
            me:free()
            return
        end
        me.sprite:step()
        me.timer += 1
    end,
}

-- Eff54 (OV9 0x021A7D3C): mode 0 = scan arrows (anim 0, 40f, SFX 252 / 19f),
-- mode 1 = target lock-on crosshair (anim 1, 40f, SFX 253).
local ss_reticle = new.kind {
    id = "navis/ss-reticle",
    pool = "effect",
    state = { mode = "u8" },
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(SS_RETICLE)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(me.alliance)
            me.sprite:set_animation(me.state.mode)
            me.visible = true
            me.timer = 0
            if me.state.mode == 0 then
                battle.play_sound(SS_SEARCH)
            else
                battle.play_sound(SS_LOCK)
            end
            me:set_lifecycle("update")
        end
        if me.state.mode == 0 and (me.timer == 19 or me.timer == 38) then
            battle.play_sound(SS_SEARCH)
        elseif me.timer >= 40 then
            me:free()
            return
        end
        me.sprite:step()
        me.timer += 1
    end,
}

-- Act86 (OV9 0x021CF898): accumulates War-Rock's 2x3 slash and SF MegaMan's 1x3 Lock-On
-- wide slash so a target caught by both takes 2x combined damage.
local function submit_ss(me: Object)
    for i = 1, 6 do
        local x = if me.alliance == 0 then i else 7 - i
        local cut = (x - me.state.count) * me.facing
        local wide = (x - me.panel_x) * me.facing
        for y = 1, 3 do
            local hits = if cut == 1 or cut == 2 then 1 else 0
            if wide == 1 and math.abs(y - me.panel_y) <= 1 then
                strike.shake(me, x, y)
                hits += 1
            end
            if hits > 0 then
                strike.settle(me, x, y, me.damage * hits, 0, 2)
            end
        end
    end
end

-- DimSetup[53] (wait=60, hold=10) + Act86 (OV9 0x021CF3A0).
local star = scene.actor {
    id = "navis/ssrockman", sprite = asset.sprite("ssrockman"), player = true, palette = 0,
    wait = 60, hold = 10, duration = 338,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t == 0 then
            me.state.count = front_center(me)
            scene.place(me, me.state.count, 2)
            me.sprite:set_animation(2)
        elseif t == 4 then
            me.sprite:set_animation(1)
        elseif t == 34 then
            scene.spawn(war_rock_act, me, me.panel_x, me.panel_y)
        elseif t == 79 then
            for d = 1, 2 do
                local x = me.panel_x + d * me.facing
                for y = 1, 3 do
                    if scene.target_at(me, x, y) then
                        strike.shake(me, x, y)
                        scene.fx(me, HIT_SPARK, x, y, 0x10_0000, 0)
                    end
                end
            end
        elseif t == 164 then
            local r = scene.spawn(ss_reticle, me, me.panel_x, me.panel_y)
            if r then
                r.state.mode = 0
            end
        elseif t == 204 then
            me.state.tx, me.state.ty = me.panel_x, me.panel_y
            local target = lock_target(me)
            if target then
                me.state.tx, me.state.ty = target.panel_x - me.facing, target.panel_y
                local r = scene.spawn(ss_reticle, me, target.panel_x, target.panel_y)
                if r then
                    local p = target.pos
                    r.pos = Vec3.new(p.x, p.y, p.z + 0xC_0000)
                    r.state.mode = 1
                end
            end
        end
        if t < 244 then
            return
        end
        -- Act86 021CF59C skips both four-frame warps when already in
        -- striking position or when the search found no opponent.
        if t == 244 then
            if me.panel_x == me.state.tx and me.panel_y == me.state.ty then
                me.state.finish -= 8
            else
                battle.play_sound(STEP)
                me.sprite:set_animation(3)
            end
        end
        local f = t + (338 - me.state.finish)
        if f == 248 then
            scene.place(me, me.state.tx, me.state.ty)
            me.sprite:set_animation(2)
        elseif f == 252 then
            me.sprite:set_animation(39)
        elseif f == 267 then
            battle.play_sound(CUT)
            me.sprite:set_animation(6)
            local p = me.pos
            local arm = battle.effect(Vec3.new(p.x, p.y + 0x1_0000, p.z + 0x1_0000), SS_SWORD, me.alliance)
            if arm then
                arm.run_while_dimmed = true
            end
        elseif f == 273 then
            local p = me.pos
            local slash = battle.effect(Vec3.new(p.x + me.facing * 40 * 0x10000, p.y, p.z + 8 * 0x10000), SS_WIDE, me.alliance)
            if slash then
                slash.run_while_dimmed = true
            end
            submit_ss(me)
            -- 021CF6B4 releases only the sword. Hold the final swing
            -- pose for 30 ticks until the exit animation.
        elseif f == 319 then
            me.sprite:set_animation(3)
        elseif f == 323 then
            me.visible = false
        end
    end,
}

return merge {
    scene.series("clockman", clock, "C", "null", { 120, 140, 160 }, true),
    scene.series("ssrockman", star, "S", "null", { 100 }, true),
    scene.series("rogue", rogue, "B", "null", { 60 }, true),
}
