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
attack("arrow", 7, 10, 1, 1, 20, function(me)
    local p = me.pos
    flying.launch(me, Vec3.new(p.x + me.facing * 0x8_0000, p.y - 0x1_0000, 0x24_0000), arrow, me.attack_damage)
    battle.play_sound(arrow_sound)
end)
attack("hammer", 10, 20, 1, 1, 20, function(me)
    local x, y = me.panel_x + me.facing, me.panel_y
    strike(me, x, y, 0, true, 0x23)
    explode(x, y)
    battle.shake_camera(2, 10)
    battle.play_sound(heavy)
end)

local function fire_row(me: Object)
    battle.play_sound(shoot)
    for i = 1, 5 do
        local x = me.panel_x + i * me.facing
        if not field.valid(x, me.panel_y) then
            break
        end
        if bit32.band(field.flags(x, me.panel_y), 0x0C000000) ~= 0 then
            strike(me, x, me.panel_y, 0, false, 0)
            break
        end
    end
end
attack("machine", 7, 20, 5, 11, 17, fire_row)

-- 3C, 4B, 56. Scope Gun holds its lock through the five rounds.
attack("scope", 15, 20, 5, 4, 16, function(me, s)
    strike(me, s.x, s.y, 0, false, 0)
    battle.play_sound(shoot)
end)
attack("flame", 15, 10, 1, 1, 60, function(me)
    me:set_animation(10)
    flame.spawn(me, me.panel_x + me.facing, me.panel_y, 1, 0x22_0000, {
        count = 5, spread = false, ticks = 60, offset = -16, paralyzes = false, attack_480 = false,
        while_dimmed = false, leaves = nil, palette = 0, hit = false, sent = false,
    }, me.attack_damage)
end)
attack("thunder", 10, 30, 1, 1, 30, function(me)
    for i = 1, 5 do
        strike(me, me.panel_x + me.facing * i, me.panel_y, 3, false, 3, statuses.paralyze_90)
    end
    battle.play_sound(shoot)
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
attack("fist", 15, 12, 1, 1, 25, function(me)
    local x, y = me.panel_x + me.facing, me.panel_y
    strike(me, x, y, 0, true, 0x23)
    explode(x, y)
    battle.play_sound(heavy)
end)
attack("blade", 16, 25, 5, 3, 25, function(me, _, i)
    strike(me, me.panel_x + me.facing * (i + 1), me.panel_y, 0, true)
end)
attack("press", 10, 40, 1, 1, 15, function(me, s)
    for dy = -1, 1 do
        strike(me, s.x, s.y + dy, 0, true)
        explode(s.x, s.y + dy)
    end
    battle.play_sound(heavy)
end)

-- 52, 6B, 6C. The water jet also hits the cell behind the first body.
attack("aqua", 15, 4, 1, 1, 16, function(me)
    for i = 1, 5 do
        local x = me.panel_x + i * me.facing
        if not field.valid(x, me.panel_y) then break end
        if bit32.band(field.flags(x, me.panel_y), 0x0C000000) ~= 0 then
            strike(me, x, me.panel_y, 2)
            strike(me, x + me.facing, me.panel_y, 2)
            break
        end
    end
    battle.play_sound(shoot)
end)
attack("forest", 15, 20, 3, 12, 20, function(me, s, i)
    local y = (s.y - 1 + i) % 3 + 1
    tower.spawn(me, s.x, y, 4, true, me.attack_damage)
end)
attack("leaves", 18, 3, 4, 10, 15, fire_row)

-- 8B and 76 target the selected panel, including an obstacle selected
-- on the tactics screen. Never keep an untracked actor pointer across ticks.
attack("star", 16, 4, 1, 1, 16, function(me, s)
    strike(me, s.x, s.y, 0)
    explode(s.x, s.y)
end)
attack("shuriken", 16, 15, 1, 1, 15, function(me, s)
    strike(me, s.x, s.y, 0)
    battle.play_sound(throw)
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
attack("electric", 16, 1, 3, 16, 20, function(me)
    for i = 1, 5 do
        strike(me, me.panel_x + me.facing * i, me.panel_y, 3, false, 0)
    end
    battle.play_sound(shoot)
end)
attack("plant", 15, 10, 1, 1, 20, function(me, s)
    strike(me, s.x, s.y, 4, false, 1, statuses.immobilize_60_past_paralyze)
end)

-- 8D (080C0BB4) issues two shots every eight ticks for eight volleys.
attack("rapid", 17, 1, 8, 8, 20, function(me, s)
    local enemy = target(me)
    if enemy then
        s.x, s.y = enemy.panel_x, enemy.panel_y
    end
    strike(me, s.x, s.y, 0, false, 0)
    local y = (s.y + bit32.band(battle.rng_positive(), 1)) % 3 + 1
    strike(me, s.x, y, 0, false, 0)
    battle.play_sound(shoot)
end)
attack("burst", 10, 32, 1, 1, 20, function(me)
    for i = 1, 5 do
        for y = 1, 3 do
            if i > 1 or y == me.panel_y then
                local x = me.panel_x + me.facing * i
                strike(me, x, y, 0, true)
                explode(x, y)
            end
        end
    end
    battle.shake_camera(2, 10)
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
