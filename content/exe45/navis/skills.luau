--!strict
-- The BR4J command tables determine charge, power and gauge changes.
-- Attack phases use the available effects and collision primitives. The
-- custom trajectories, recovery and hit areas still need frame comparisons.
-- Controller-3 weapons are independent of hand slots and chip bonuses. The
-- attack timer lives in the action block so rollback restores each volley.
local collision = require("../rules/collision")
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
local tower = require("../chips/woodman/tower")
local skills = {}
local arrow = flying.variant {
    is = collision.chip_destruction, hit_mod = 3, element = 0, spark = sparks.chip_destruction,
    sprite = asset.sprite("roll-arrow"), range = 8, speed = 0xA_0000,
}
local shoot = asset.sound("buster-shot")
local throw = asset.sound("minibomb-throw")
local heavy = asset.sound("metal-punch")
local arrow_sound = asset.sound("roll-arrow")
local blast = new.effect { sprite = asset.sprite("burst"), anim = 0, palette = 0, steps = 17 }
local die_faces = { 1, 2, 2, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 6, 6, 6 }

local function target(me: Object): Object?
    local _, selected = battle.real_op_tactics(me.alliance)
    return selected or battle.player(1 - me.alliance)
end

local function strike(me: Object, x: number, y: number, element: number, breaking: boolean?, mod: number?, status: Status?)
    if not field.valid(x, y) then
        return
    end
    battle.hitbox(me, {
        panel_x = x, panel_y = y, element = element, z = 0x14_0000,
        region = regions.single, hit_effect = if breaking then sparks.heavy else sparks.of_element(element),
        target = collision.hits_navis, self_type = if breaking then collision.breaking else collision.attack,
        damage = me.attack_damage, stamina = 0, hit_mod = mod or 3, status = status,
    })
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
local function attack(name: string, anim: number, first: number, count: number, spacing: number, recovery: number, launch: Launch)
    local id = "operator/" .. name
    local action = new.action {
        id = id .. "/action",
        state = { tick = "u16", x = "i8", y = "i8" },
        update = function(me: Object, s: State)
            if me.step_init == 0 then
                me:set_animation(anim)
                me:set_status("using_action", true)
                me:open_counter_window()
                local enemy = target(me)
                s.x = if enemy then enemy.panel_x else me.panel_x + 3 * me.facing
                s.y = if enemy then enemy.panel_y else me.panel_y
                s.tick = 0
                me.step_init = 4
            end
            local t = s.tick - first
            if t >= 0 and t % spacing == 0 and t < count * spacing then
                launch(me, s, t // spacing)
            end
            s.tick += 1
            if t >= (count - 1) * spacing + recovery then
                me:exit_attack()
            end
        end,
    }
    weapons[name] = new.weapon {
        id = id,
        charge_ticks = { 0, 0, 0, 0, 0 },
        setup = function(me: Object): Action
            local stats = battle.navi(me.alliance)
            local row = roster[stats.navi.id]
            local spec = if row.charge.move == name then row.charge else row.shield
            me.attack_damage = spec.base + (stats.attack + 1) * spec.scale
            me.attack_element, me.attack_lockout, me.charged, me.extra, me.hit_param = 0, 0, 0, 0, 0
            return action
        end,
    }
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
    battle.hitbox(me, {
        panel_x = x, panel_y = y, element = 0, z = 0x10_0000, region = regions.single,
        target = collision.hits_navis, self_type = collision.attack, hit_effect = sparks.heavy,
        damage = me.attack_damage, stamina = 0, hit_mod = 3,
    })
end)

local function fire_row(me: Object)
    battle.play_sound(shoot)
    for i = 1, 5 do
        local x = me.panel_x + i * me.facing
        if not field.valid(x, me.panel_y) then
            break
        end
        if bit32.btest(field.flags(x, me.panel_y), if me.alliance == 0 then 0x15800000 else 0x2A800000) then
            strike(me, x, me.panel_y, 0, false, 0)
            break
        end
    end
end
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

-- 3C, 4B, 56. Scope Gun holds its lock through the five rounds.
attack("scope", 15, 20, 5, 4, 16, function(me, s)
    strike(me, s.x, s.y, 0, false, 0)
    battle.play_sound(shoot)
end)
attack("flame", 15, 11, 1, 1, 60, function(me)
    me:set_animation(10)
    flame.spawn(me, me.panel_x + me.facing, me.panel_y, 1, 0x22_0000, {
        count = 3, spread = false, ticks = 60, offset = -16, paralyzes = false, attack_480 = false,
        while_dimmed = false, leaves = nil, palette = 0, hit = false, sent = false,
    }, me.attack_damage)
end)
-- 50, 68, 66, 6F. The die owns its own landing, HP and damage multiplier.
attack("dice", 6, 10, 1, 1, 30, function(me)
    local p = me.pos
    dice.made.spawn(me, Vec3.new(p.x, p.y, p.z + 0x18_0000), {
        face = die_faces[bit32.band(battle.rng(), 15) + 1],
        target_x = me.panel_x + 3 * me.facing, target_y = me.panel_y,
        dimmed = false, hp = dice.own.hp, status = dice.own.status, hit_mod = dice.own.hit_mod,
        damage = me.attack_damage, holder = nil,
    })
    battle.play_sound(throw)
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
        metal.launch(me, true)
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
attack("forest", 15, 20, 3, 12, 20, function(me, s, i)
    local y = (s.y - 1 + i) % 3 + 1
    if field.valid(s.x, y) then tower.spawn(me, s.x, y, 4, i == 2, me.attack_damage) end
end)
attack("leaves", 18, 3, 4, 10, 15, fire_row)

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

-- 7F and 80. The rotating ball excludes the user. The forward
-- ball can hit through an intervening breakable object.
attack("spin", 10, 16, 1, 1, 26, function(me)
    for dx = -1, 1 do
        for dy = -1, 1 do
            if dx ~= 0 or dy ~= 0 then
                strike(me, me.panel_x + dx, me.panel_y + dy, 0, true)
            end
        end
    end
    battle.play_sound(heavy)
end)
attack("ball", 15, 16, 3, 4, 34, function(me, _, i)
    local x = me.panel_x + (i + 1) * me.facing
    strike(me, x, me.panel_y, 0, true)
    explode(x, me.panel_y)
end)

local function detonate(me: Object, x: number, y: number)
    strike(me, x, y, 1)
    explode(x, y)
end
attack("bomb", 15, 13, 1, 1, 20, function(me, s)
    detonate(me, s.x, s.y)
end)
attack("napalm", 15, 36, 1, 1, 20, function(me, s)
    detonate(me, s.x, s.y)
    for d = -1, 1, 2 do
        detonate(me, s.x + d, s.y)
        detonate(me, s.x, s.y + d)
    end
    battle.shake_camera(2, 10)
end)
attack("ice", 6, 9, 1, 1, 20, function(me)
    local x = me.panel_x + 3 * me.facing
    for y = 1, 3 do
        strike(me, x, y, 2)
    end
    battle.play_sound(throw)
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
attack("plant", 15, 10, 1, 1, 20, function(me, s)
    strike(me, s.x, s.y, 4, false, 1, statuses.immobilize_60_past_paralyze)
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
                battle.hitbox(me, {
                    panel_x = px, panel_y = y, element = 0, z = 0x10_0000,
                    region = regions.single, target = collision.hits_navis,
                    self_type = collision.thrown_piercing_break, damage = me.attack_damage, stamina = 0, hit_mod = 3,
                })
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
