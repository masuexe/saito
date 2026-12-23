--!strict
-- The BR4J command tables determine charge, power and gauge changes.
-- Attack phases use the available effects and collision primitives. The
-- custom trajectories, recovery and hit areas still need frame comparisons.
-- Controller-3 weapons are independent of hand slots and chip bonuses. The
-- attack timer lives in the action block so rollback restores each volley.
local collision = require("../rules/collision")
local panels = require("@exelib/panels")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local roster = require("./roster")
local dice = require("../objects/dice")
local flying = require("../objects/flying_shot")
local flame = require("../chips/fireman/navi").flame
local wind = require("../objects/wind")
local guards = require("./megaman/weapons/guards")
local charged = require("./megaman/weapons/charged_shot")
local buster = require("./megaman/weapons/buster")
local chips = require("../chips")

local statuses = require("../rules/status")
local warning = require("./warning")
local wood = require("./wood")
local skills = {}
local arrow = flying.variant {
    is = collision.chip_destruction, hit_mod = 3, element = 0, spark = sparks.chip_destruction,
    sprite = asset.sprite("roll-arrow"), range = 8, speed = 0xA_0000,
}
local throw = asset.sound("minibomb-throw")
local heavy = asset.sound("metal-punch")
local arrow_sound = asset.sound("roll-arrow")
local blast = new.effect { sprite = asset.sprite("burst"), anim = 0, palette = 0, steps = 17 }
local die_faces = { 1, 2, 2, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 6, 6, 6 }

local function target(me: Object): Object?
    local _, selected = battle.real_op_tactics(me.alliance)
    return selected or battle.player(1 - me.alliance)
end

local function explode(x: number, y: number)
    if field.valid(x, y) then
        local cx, cy = field.center(x, y)
        battle.effect(Vec3.new(cx, cy, 0), blast)
    end
end

type State = { tick: number, x: number, y: number }
type Launch = (Object, State, number) -> ()
local weapons: { [string]: Weapon } = { shot = charged.weapon, buster = buster.weapon, guard = guards.shield }

-- Actions driven by a chip or the wind registry have no conventional weapon.
function skills.weapon(move: string): Weapon?
    return weapons[move]
end

-- BR4J action handlers at 080B4550[action]. Keep wind-up and recovery
-- separate from the command's charge gate, which runs while approaching.
local function register(name: string, action: Action, element: number?)
    weapons[name] = new.weapon {
        id = "operator/" .. name,
        charge_ticks = { 0, 0, 0, 0, 0 },
        setup = function(me: Object): Action
            local stats = battle.navi(me.alliance)
            local row = roster[stats.navi.id]
            local spec = if row.charge.move == name then row.charge else row.shield
            me.attack_damage = spec.base + (stats.attack + 1) * spec.scale
            me.attack_element = element or 0
            me.attack_lockout, me.charged, me.extra, me.hit_param = 0, 0, 0, 0
            return action
        end,
    }
end

-- Attacks that open their window in a later phase handle it themselves.
local custom_counter = { bomb = true, napalm = true, dice = true, scope = true, flame = true, press = true }
local function attack(name: string, anim: number, first: number, count: number, spacing: number, recovery: number, launch: Launch)
    local id = "operator/" .. name
    local last = first + (count - 1) * spacing + recovery
    local action = new.action {
        id = id .. "/action",
        state = { tick = "u16", x = "i8", y = "i8" },
        update = function(me: Object, s: State)
            if me.step_init == 0 then
                me:set_animation(anim)
                me:set_status("using_action", true)
                if not custom_counter[name] then
                    me:open_counter_window()
                end
                local enemy = target(me)
                s.x = if enemy then enemy.panel_x else me.panel_x + 3 * panels.side_direction(me.alliance)
                s.y = if enemy then enemy.panel_y else me.panel_y
                s.tick = 0
                me.step_init = 4
            end
            local t = s.tick - first
            if t >= 0 and t % spacing == 0 and t < count * spacing then
                launch(me, s, t // spacing)
            end
            if s.tick >= last then
                -- BR4J: IceMan Action 0x88 calls 0x0800D5BC (clearing pending L/R);
                -- all other operator weapon actions call 0x0800D5EC (preserving pending L/R).
                me:exit_attack(name ~= "ice")
            else
                s.tick += 1
            end
        end,
    }
    register(name, action)
end

-- 2D, 44, 46. The arrow breaks chips. GutsMan's two weapons use
-- separate attack types, damage multipliers and recovery.
attack("arrow", 7, 10, 1, 1, 37, function(me)
    local p = me.pos
    flying.launch(me, Vec3.new(p.x + me.facing * 0x8_0000, p.y - 0x1_0000, 0x24_0000), arrow, me.attack_damage)
    battle.play_sound(arrow_sound)
end)
local quake = require("../chips/gutsman/quake")
attack("hammer", 10, 20, 1, 1, 50, function(me)
    local x, y = me.panel_x + me.facing, me.panel_y
    if not field.valid(x, y) then return end
    quake.spawn(me, x, y, false, me.attack_damage)
    -- BR4J Action 0x44 (0x080B9A26 / 0x080B9A38): r4 = 0x04050601 (self_type 4 = attack, target 5, spark 6 = heavy, region 1).
    battle.hitbox(me, {
        panel_x = x, panel_y = y, element = 0, z = 0x10_0000, region = regions.single,
        target = collision.hits_navis, self_type = collision.attack, hit_effect = sparks.heavy,
        damage = me.attack_damage, stamina = 0, hit_mod = 3,
    })
end)

-- 080B9C14 uses B6 (080AA4AC) at the center of the square ahead.
local rounds = asset.sprite("machine-round")
local machine = flying.variant {
    hit_mod = 0, element = 0, spark = sparks.plain,
    sprite = rounds, range = 2, speed = 0x13_0000, highlight = true,
    end_effect = new.effect { sprite = rounds, anim = 1, palette = 0, steps = 5 },
}
local gun = asset.sound("machine-gun")
attack("machine", 7, 20, 5, 11, 18, function(me)
    battle.play_sound(gun)
    local x, y = me.panel_x + me.facing, me.panel_y
    if field.valid(x, y) then
        local cx, cy = field.center(x, y)
        flying.launch(me, Vec3.new(cx, cy, 0x1C_0000), machine, me.attack_damage)
    end
end)

-- BR4J's 66/68/6F all start with a four-tick departure and four-tick
-- arrival. For Controller 3 the destination is the user's own square.
local metal = require("./metal")
local knuckle = asset.sound("metal-fist")
local compress = asset.sound("junk-compress")
local pierce = asset.sound("boomerang")
local impact = new.effect { sprite = asset.sprite("strike-flash"), anim = 0, palette = 0, steps = 22 }
local function sequence(name: string, anim: number, last: number, advance: Launch)
    attack(name, anim, 0, last + 1, 1, 0, advance)
end

-- 080BA8DE locks once at the end of the step. Effect 31 variant 0
-- (080AEA4C) changes from searching to locked after twenty updates.
local scope = asset.sprite("scope-mark")
local scan = asset.sound("scope-move")
local lock = asset.sound("mark")
local fire = asset.sound("vulcan")
local shot = require("../chips/serchman/shot")
local sight = new.kind {
    id = "operator/scope-mark",
    pool = "effect",
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(scope)
            me.sprite.shadow = "with_sprite"
            me.anim, me.anim_loaded, me.visible = 0, 0xFF, true
            me:set_lifecycle("update")
            me.timer = 20
            battle.play_sound(scan)
        end
        if not battle.dimmed() then
            me.timer -= 1
            if me.timer == 0 then
                if me.anim == 1 then
                    me:free()
                    return
                end
                me.anim, me.timer = 1, 30
                battle.play_sound(lock)
            end
        end
        me:update_sprite()
    end,
}

-- 080BA7FE. Each ten-tick firing cycle restarts animation 10.
-- The actual hit is attack 57, four ticks after the sound.
sequence("scope", 4, 110, function(me, s, t)
    if t == 0 then
        me:set_status("moving", true)
    elseif t == 4 then
        me:set_animation(3)
    elseif t == 7 then
        me:set_status("moving", false)
    elseif t == 8 then
        me:set_animation(15)
        me:open_counter_window(20)
        local enemy = target(me)
        if enemy then
            s.x, s.y = enemy.panel_x, enemy.panel_y
            warning.panel(me, s.x, s.y, 70)
        end
        local x, y = field.center(s.x, s.y)
        battle.spawn(sight, Vec3.new(x, y, 0xA_0000))
    elseif t >= 29 and t < 79 then
        local phase = (t - 29) % 10
        if phase == 0 then
            me:set_animation(10)
            battle.play_sound(fire)
        elseif phase == 4 then
            local o = shot.spawn(me, s.x, s.y, false, 3)
            if o then o:set_damage_word(me.attack_damage) end
        end
    end
end)

-- 080BAE54. The 60-count includes zero. Sound A8 repeats whenever
-- the low nibble is C, including the first tick of the flame.
local roar = asset.sound("roar")
sequence("flame", 15, 72, function(me, _, t)
    if t == 0 then
        me:open_counter_window(20)
    elseif t == 11 then
        me:set_animation(10)
        local first = flame.spawn(me, me.panel_x + panels.side_direction(me.alliance), me.panel_y, 1, 0x22_0000, {
            count = 3, spread = false, ticks = 60, offset = -16, paralyzes = false, attack_480 = false,
            while_dimmed = false, leaves = nil, palette = 0, hit = false, sent = false,
        }, me.attack_damage)
        if first then first.flip = 0 end -- Each subsequent flame inherits this direction.
    end
    if t >= 11 and (t - 11) % 16 == 0 then battle.play_sound(roar) end
end)

-- 080BC8A6. The die leaves ten ticks after the throwing sound.
sequence("dice", 6, 51, function(me, _, t)
    if t == 0 then
        battle.play_sound(throw)
        me:open_counter_window(20)
    end
    if t ~= 10 then return end
    local p = me.pos
    local x = me.panel_x + 3 * panels.side_direction(me.alliance)
    if x < 0 or x > 7 then return end
    dice.made.spawn(me, Vec3.new(p.x, p.y, p.z + 0x18_0000), {
        face = die_faces[bit32.band(battle.rng(), 15) + 1],
        target_x = x, target_y = me.panel_y,
        dimmed = false, hp = dice.own.hp, status = dice.own.status, hit_mod = dice.own.hit_mod,
        damage = me.attack_damage, holder = nil,
    })
end)

-- BR4J 080BB724. Each of the three bolts samples the selected
-- target again. Unlike the navi chip they leave the panel intact.
local lightning = require("../chips/thunman/thunder")
sequence("thunder", 4, 150, function(me, _, t)
    if t == 4 then me:set_animation(3)
    elseif t == 8 or t == 130 then me:set_animation(0)
    elseif t == 39 or t == 69 or t == 99 then
        if t == 39 then me:set_animation(10) end
        local enemy = target(me)
        if enemy then
            lightning.spawn(me, enemy.panel_x, enemy.panel_y, me.attack_damage, false)
        end
    end
end)

sequence("blade", 4, 94, function(me, _, t)
    if t == 4 then me:set_animation(3)
    elseif t == 8 then me:set_animation(7)
    elseif t == 34 then me:set_animation(16)
    elseif t == 44 then
        battle.play_sound(pierce)
        metal.launch(me, false)
    end
end)
sequence("fist", 4, 109, function(me, _, t)
    local x, y = me.panel_x + me.facing, me.panel_y
    if t == 4 then me:set_animation(3)
    elseif t == 8 then
        me:set_animation(15)
        battle.play_sound(knuckle)
    elseif t > 8 and t <= 40 and (t - 9) % 8 < 4 and field.valid(x, y) then
        field.highlight(x, y)
    elseif t == 41 then
        me:set_animation(10)
    elseif t == 46 and field.valid(x, y) then
        battle.hitbox(me, {
            panel_x = x, panel_y = y, element = 0, z = 0, region = regions.single,
            target = collision.hits_navis, self_type = collision.thrown_break, hit_effect = sparks.breaking,
            damage = me.attack_damage, stamina = 0, hit_mod = 3,
        })
        if field.solid(x, y) then
            field.break_panel(x, y)
            local cx, cy = field.center(x, y)
            battle.effect(Vec3.new(cx, cy, 0), impact, me.alliance)
            battle.shake_camera(1, 40)
            battle.play_sound(heavy)
        end
    elseif t == 102 then me:set_animation(4)
    elseif t == 106 then me:set_animation(3)
    end
end)
sequence("press", 4, 105, function(me, _, t)
    if t == 4 then me:set_animation(3)
    elseif t == 8 then me:set_animation(7)
    elseif t == 49 then
        me:set_animation(10)
        battle.play_sound(compress)
    elseif t == 55 then
        me:set_animation(15)
        me:open_counter_window(16)
        metal.launch(me, true)
        warning.panel(me, me.panel_x, me.panel_y, 50, 8)
    elseif t == 78 then
        battle.shake_camera(1, 40)
        battle.play_sound(heavy)
    end
end)

-- 080BDBA6. The projectile continues through the recovery animation.
local aqua = require("./aqua")
sequence("aqua", 15, 48, function(me, _, t)
    if t == 17 then
        me:set_animation(7)
        aqua.launch(me)
    elseif t == 28 then
        me:set_animation(0)
    end
end)
register("forest", wood.forest, 4)
register("leaves", wood.leaves)

-- 080BEE86 acquires the target only at launch. Attack A5 waits
-- eight ticks, then covers 128 horizontal and 160 vertical pixels.
local star_sprite = asset.sprite("falling-star")
local star_sound = asset.sound("falling-star")
local star = new.kind {
    id = "operator/star",
    pool = "attack",
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(star_sprite)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me.visible = true
            me.timer = 40
            local x, y = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(x - me.facing * 0x80_0000, y, 0xA0_0000)
            battle.play_sound(star_sound)
            me:set_lifecycle("update")
        elseif me.lifecycle == "update" then
            me.timer -= 1
            if bit32.band(40 - me.timer, 4) == 0 then field.highlight(me.panel_x, me.panel_y) end
            if me.timer < 32 then
                -- 080A8248 snapshots the position before this tick's move.
                if (32 - me.timer) % 3 == 0 then
                    battle.afterimage(me, me.pos, {
                        sprite = star_sprite, anim = 0, flip = me.alliance, lifetime = 12,
                        color_shader = 0xC1, shadow = "with_sprite",
                    })
                end
                local p = me.pos
                me.pos = Vec3.new(p.x + me.facing * 0x4_0000, p.y, p.z - 0x5_0000)
            end
            if me.timer == 0 then
                battle.hitbox(me, {
                    panel_x = me.panel_x, panel_y = me.panel_y, z = 0, element = 0, region = regions.single,
                    self_type = collision.thrown, target = collision.hits_navis, hit_effect = sparks.plain,
                    damage = me.damage, stamina = 0, hit_mod = 3,
                })
                explode(me.panel_x, me.panel_y)
                me:set_lifecycle("destroy")
            end
        else
            me:destroy()
            return
        end
        me:update_sprite()
    end,
}
attack("star", 16, 5, 1, 1, 16, function(me)
    local enemy = target(me)
    if not enemy then return end
    local o = battle.spawn(star)
    if o then
        o.alliance = me.alliance
        o.panel_x, o.panel_y = enemy.panel_x, enemy.panel_y
        o:set_damage_word(me.attack_damage)
    end
end)

-- 080BF068, variant 1. Reserve the original square during the jump.
-- Only sample the selected panel when the 5C shuriken leaves his hand.
local counter = require("../chips/anti/counter")
local vanish = asset.sound("trap-vanish")
local invisible = asset.sound("invisible")
local puff = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
sequence("shuriken", 0, 106, function(me, _, t)
    if t == 0 then
        battle.play_sound(vanish)
        battle.effect(me.pos, puff)
        me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
        me:reserve_panel(me.panel_x, me.panel_y)
        me:set_status("moving", true)
        me.collision:set_region(nil)
    end
    if t < 15 then
        me.visible = false
    elseif t == 15 then
        me.visible = true
        me:set_animation(3)
        me.pos = Vec3.new(me.pos.x, me.pos.y, 0x30_0000)
    elseif t == 19 then
        me:set_animation(16)
        battle.play_sound(pierce)
        local enemy = target(me)
        if enemy then
            counter.throw(me, enemy.panel_x, enemy.panel_y, me.attack_damage)
        end
    elseif t == 56 then
        me:set_animation(0)
        me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
        me.collision:set_region(regions.single)
        me:unreserve_panel(me.panel_x, me.panel_y)
        me:set_status("moving", false)
    end
end)

-- BR4J 080BF74E / 080BF826. Variant 1 skips the boss wind-up.
-- The second slot throws the ball. The stronger third slot swings it.
local knight = require("./knight")
sequence("ball", 0, 92, function(me, _, t)
    if t == 1 then knight.launch(me, false)
    elseif t == 86 then knight.restore(me)
    end
end)
sequence("spin", 0, 59, function(me, _, t)
    if t == 1 then knight.launch(me, true)
    elseif t == 59 then knight.restore(me)
    end
end)

local throws = require("./throws")
local attachment = require("../objects/attachment")
local held = require("../lib/bombs").held

-- 080BFD42. The first light bomb samples the target upon firing.
-- The second picks another panel relative to that first landing.
sequence("bomb", 0, 49, function(me, s, t)
    if t == 1 or t == 18 then
        me:set_animation(10)
    elseif t == 3 then
        local enemy = target(me)
        if enemy then s.x, s.y = enemy.panel_x, enemy.panel_y end
        throws.launch(me, throws.bomb, s.x, s.y)
    elseif t == 20 then
        throws.second(me, s.x, s.y)
    end
end)

-- 080BFCDC. The heavy shell locks the selected square on entry.
sequence("napalm", 0, 54, function(me, s, t)
    if t == 1 then
        me:set_animation(7)
        me:open_counter_window()
    elseif t == 20 then
        warning.panel(me, s.x, s.y, 2)
    elseif t == 22 then
        throws.launch(me, throws.napalm, s.x, s.y)
    end
end)

-- 080C01E0. IceMan holds attachment 4 until the tenth tick.
sequence("ice", 6, 26, function(me, s, t)
    if t == 0 then
        s.x, s.y = me.panel_x + 3 * panels.side_direction(me.alliance), me.panel_y
        attachment.attach(me, held, "related", 0)
        battle.play_sound(throw)
        warning.panel(me, s.x, s.y, 70, 4)
    elseif t == 9 then
        throws.launch(me, throws.ice, s.x, s.y)
        me.related1 = nil
    end
end)
-- 080C02B8: one 2A homing ball, with a three-panel travel limit
-- and status 10. The actor recovers independently of its projectile.
local thunder = require("../chips/thunder/ball")
local ball = require("@exelib/thunder/ball")
attack("electric", 16, 0, 1, 1, 20, function(me)
    local x, y = me.panel_x + me.facing, me.panel_y
    if not field.valid(x, y) then return end
    local orb = ball.spawn(thunder.kind, me, x, y, 3, me.attack_damage, {
        panels = 3, status = statuses.paralyze_90,
    })
    if orb then
        orb.pos = Vec3.new(orb.pos.x, orb.pos.y, 0x14_0000)
    end
end)
-- 080C0808. Animation 15 lasts 2 + 6 + 3 + 2 steps. Hold animation
-- 10 for a ten-count before locking the panel, then warn for twenty.
local plant = require("./plant")
sequence("plant", 15, 56, function(me, s, t)
    if t == 14 then
        me:set_animation(10)
    elseif t == 25 then
        local x, y = plant.aim(me, target(me))
        if not x or not y then
            s.tick = 56
            return
        end
        s.x, s.y = x, y
    elseif t >= 26 and t <= 45 then
        if (t - 26) % 11 < 6 then field.highlight(s.x, s.y) end
        if t == 36 then warning.panel(me, s.x, s.y, 10) end
        if t == 45 then plant.spawn(me, s.x, s.y) end
    end
end)

-- 080C0C6C and 080C0CB8. The first shot usually tracks the target;
-- a miss samples its four neighbors. The other shot uses all eight.
local volley = require("../chips/bass/shot")
local offsets = { {0,-1}, {0,1}, {1,0}, {-1,0}, {1,-1}, {-1,1}, {1,1}, {-1,-1} }
local muzzle = new.effect { sprite = asset.sprite("hit-sparks"), anim = 8, palette = 0, steps = 5 }
local function aim(me: Object, enemy: Object, count: number)
    local x, y = enemy.panel_x, enemy.panel_y
    if (x - me.panel_x) * me.facing <= 0 then
        local col = battle.rng_positive() % 9
        x, y = (if me.alliance == 0 then 4 else 3) + me.facing * (col % 3), 1 + col // 3
    elseif count == 8 or battle.rng_positive() % 16 >= 12 then
        local choices = {}
        for i = 1, count do
            local d = offsets[i]
            local px, py = x + d[1] * me.facing, y + d[2]
            if field.valid(px, py) and bit32.btest(field.flags(px, py), 0x10000) then
                table.insert(choices, i)
            end
        end
        if #choices == 0 then return end
        local d = offsets[choices[1 + battle.rng_positive() % #choices]]
        x, y = x + d[1] * me.facing, y + d[2]
    end
    volley.spawn(me, x, y, me.attack_damage, true)
end
sequence("rapid", 17, 84, function(me, _, t)
    if t < 64 and t % 8 == 1 then
        local enemy = target(me)
        if enemy then
            aim(me, enemy, 4)
            aim(me, enemy, 8)
        end
        local p = me.pos
        -- 080C0D38 draws effect 6D at the end of the barrel in animation 17.
        local tip = Vec3.new(p.x + me.facing * 0x1A_0000, p.y, p.z + 0x28_0000)
        battle.effect(battle.jitter(0x1F, tip), muzzle, me.alliance)
    elseif t == 65 then
        me:set_animation(0)
    end
end)

-- 080C0D64. Dash to the opposing front center. Only 080C0F5E's
-- two columns beyond the landing panel take damage.
local attachment = require("../objects/attachment")
local aura = attachment.look { sprite = asset.sprite("bass"), palette = 0 }
local beam = new.effect { sprite = asset.sprite("bass"), anim = 35, palette = 0, steps = 60 }
local rush = asset.sound("panel-hole")
local blast_sound = asset.sound("bass-blast")
sequence("burst", 10, 112, function(me, s, t)
    local x = 4 - me.alliance
    if t == 0 then
        attachment.attach(me, aura, "related", 32)
        battle.play_sound(rush)
    elseif t >= 21 and t <= 28 then
        if t == 21 then
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me:reserve_panel(me.panel_x, me.panel_y)
            me:set_status("moving", true)
            me.collision:set_region(nil)
        end
        local from_x, from_y = field.center(me.panel_x, me.panel_y)
        local to_x, to_y = field.center(x, 2)
        me.pos = Vec3.new(from_x + (to_x - from_x) // 8 * (t - 20), from_y + (to_y - from_y) // 8 * (t - 20), 0)
        if t == 28 then
            me.related1 = nil
            if bit32.btest(field.flags(x, 2), 0x0F80_0000) then
                s.tick = 88
            else
                me.panel_x, me.panel_y = x, 2
                me:update_collision_panels()
                me.collision:set_region(regions.single)
            end
        end
    elseif t == 29 then
        me:set_animation(15)
        battle.play_sound(blast_sound)
        battle.effect(Vec3.new(0, 0x24_0000, 0x1_0000), beam, me.alliance)
        for i = 1, 2 do
            local px = x + i * me.facing
            for y = 1, 3 do
                local box = battle.hitbox(me, {
                    panel_x = px, panel_y = y, element = 0, z = 0x10_0000,
                    region = regions.single, target = collision.hits_navis,
                    self_type = collision.thrown_piercing_break, damage = me.attack_damage, stamina = 0, hit_mod = 3,
                })
                -- BR4J 0x080C0FBC: each of the 6 blast hitboxes stays armed for 10 ticks.
                if box then
                    box.timer = 10
                end
                if not bit32.btest(field.flags(px, y), 0x40) then
                    field.crack(px, y)
                end
            end
        end
    elseif t == 89 then
        me:set_animation(4)
    elseif t == 92 then
        me.panel_x, me.panel_y = me.future_panel_x, me.future_panel_y
        me:unreserve_panel(me.panel_x, me.panel_y)
        me:set_status("moving", false)
        me:set_coordinates_from_panel()
        me:update_collision_panels()
        me.collision:set_region(regions.single)
        me:set_animation(3)
    elseif t == 93 then
        me:set_animation(0)
    end
end)

local basic = { move = "buster", ticks = 0, gain = 0x100, scale = 1, base = 0 }
local rock = { move = "buster", ticks = 0, gain = 0x200, scale = 1, base = 0 }
function skills.command(side: number, action: string): typeof(roster.megaman.charge)
    local row = roster[battle.navi(side).navi.id]
    if action == "charge" then return row.charge end
    if action == "shield" then return row.shield end
    return if row.index == 0 then rock else basic
end

function skills.fire(me: Object, spec: typeof(roster.megaman.charge)): boolean
    local move = spec.move
    if move == "fan" or move == "suction" then
        return battle.side_gauge(me.alliance) >= -spec.gain and wind.navi(me, move == "suction") ~= nil
    elseif move == "shadow" then
        battle.play_sound(invisible)
        me:set_status_timer("flash", 120)
        me:set_status("invisible", true)
    elseif move == "barrier" or move == "polter" or move == "sword" then
        -- 08023A00 and 08023DDA supply the chip numbers directly. Do
        -- not prepare a hand chip, spend its gauge or consume Attack+.
        local chip = if move == "barrier" then chips.barrier elseif move == "polter" then chips.poltrgst else chips.longswrd
        me:load_chip_attack(chip)
        me.attack_damage = spec.base + (battle.navi(me.alliance).attack + 1) * spec.scale
        me:start_chip_attack(chip, 2)
    else
        me:start_weapon(weapons[move], 1)
    end
    return true
end

return skills
