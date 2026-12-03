--!strict
-- MegaMan's buster in EXE3: Attack + 1 damage (x2 in Guts Style via `stats.buster_mult`),
-- plus BrakBust breaking-guard support.

local anims = require("../../../lib/anims")
local collision = require("../../../rules/collision")
local projectile = require("../../../lib/projectile")
local shot = require("../../../objects/projectile")
local sparks = require("../../../lib/sparks")

local buster = {}

local SHOOT, RECOVER, HOLD = 0x0, 0x4, 0x8
local HOLD_TICKS = 10
local SHOT_Z = 0x18_0000

local SHOT = shot.variant {
    id = "megaman/buster/shot",
    collision = { is = collision.attack, hits = collision.hits_navis },
    hit_mod = 0,
    element = "null",
    spark = sparks.plain,
}

-- A6BE `0x080D5CF0` (`AtkObj01_ShotParamTable[3]`): `00 01 00 1B` (breaking collision, plain hit spark `0x01`).
local BREAK_SHOT = shot.variant {
    id = "megaman/buster/break-shot",
    collision = { is = collision.breaking, hits = collision.hits_navis },
    hit_mod = 0,
    element = "null",
    spark = sparks.plain,
}

local SHOT_SOUND = asset.sound("buster-shot")
local BLANK_SOUND = asset.sound("buster-blank")

type State = { timer: number, blank: boolean }

-- A6BE 0x080B5678(0xF): clears buster, charged_shot, chip, charged_chip without touching forced_charged_shot or back_special.
local function clear_attack_requests(me: Object)
    me:set_request("buster", false)
    me:set_request("charged_shot", false)
    me:set_request("chip", false)
    me:set_request("charged_chip", false)
end

local function exit_preserving_charge(me: Object)
    local cc, cl, cs = me.charge_counter, me.charge_level, me.charge_source
    me.related1 = nil
    me:exit_attack(true)
    me.charge_counter, me.charge_level, me.charge_source = cc, cl, cs
end

local function shoot(me: Object, s: State, variant: ProjectileVariant)
    if me.step_init == 0 then
        local stats = battle.navi(me.alliance)
        local mult = math.max(stats.buster_mult or 1, 1)
        me.attack_damage = (stats.attack + 1) * mult
        local blanks = stats.buster_blanks
        local blank = bit32.band(battle.rng(), 0xF) + 1 <= blanks
        s.blank = blank
        -- EXE3 Battle MegaMan 00-00: 0x0C+style has built-in muzzle flash; 0x14+style is blank/no-flash (0x080B0EF8..0x080B0F14).
        me:set_animation(if blank then anims.buster_blank(me) else anims.buster_shoot(me))
        me:set_status("using_action", true)
        me:set_navi_state("controllable", false)
        me.charge_counter, me.charge_level, me.charge_source = 0, 0, 0
        clear_attack_requests(me)
        me.step_init = 4
        s.timer = 0
        return
    end
    clear_attack_requests(me)
    s.timer += 1
    if s.timer >= 2 then
        local stats = battle.navi(me.alliance)
        if not s.blank then
            battle.play_sound(SHOT_SOUND)
            local used = if stats.brake_buster then BREAK_SHOT else variant
            me.attack_count = projectile.fire(me, { variant = used, damage = me.attack_damage, z = SHOT_Z })
        else
            battle.play_sound(BLANK_SOUND)
            me.attack_count = projectile.recovery(me, me.panel_x + me.facing, me.panel_y, stats.rapid)
        end
        me.step = RECOVER
        me.step_init = 0
    end
end

local function recover(me: Object, s: State)
    if me.step_init == 0 then
        s.timer = me.attack_count
        me.step_init = 4
    end
    clear_attack_requests(me)
    if me:can_move() then
        local dir = me:held_direction()
        if dir ~= 0 and me:step_target(dir) ~= nil then
            me.related1 = nil
            me:exit_attack(true)
            me:start_move(dir)
            return
        end
    end
    s.timer -= 1
    if s.timer <= 0 then
        me.step = HOLD
        me.step_init = 0
        me:set_navi_state("controllable", true)
        return
    end
end

local function hold(me: Object, s: State, variant: ProjectileVariant)
    if me.step_init == 0 then
        s.timer = HOLD_TICKS
        me.step_init = 4
    end
    me:set_navi_state("controllable", true)
    me:set_request("chip", false)
    me:set_request("charged_chip", false)
    if me:request("forced_charged_shot") then
        me.related1 = nil
        me:exit_attack(true)
        me:set_request("forced_charged_shot", true)
        return
    end
    if me:request("buster") then
        me:set_request("buster", false)
        me.step = SHOOT
        me.step_init = 0
        shoot(me, s, variant)
        return
    end
    if me:request("charged_shot") then
        me.related1 = nil
        me:exit_attack(true)
        me:set_request("charged_shot", true)
        return
    end
    if me:request("back_special") then
        me.related1 = nil
        me:exit_attack(true)
        me:set_request("back_special", true)
        return
    end
    if me:can_move() then
        local dir = me:held_direction()
        if dir ~= 0 and me:step_target(dir) ~= nil then
            exit_preserving_charge(me)
            me:start_move(dir)
            return
        end
    end
    s.timer -= 1
    if s.timer <= 0 then
        exit_preserving_charge(me)
    end
end

function buster.shot_action(id: string, variant: ProjectileVariant): Action
    return new.action {
        id = id,
        state = { timer = "i16", blank = "bool" },
        update = function(me: Object, s: State)
            local step = me.step
            if step == SHOOT then
                shoot(me, s, variant)
            elseif step == RECOVER then
                recover(me, s)
            elseif step == HOLD then
                hold(me, s, variant)
            else
                error(string.format("buster shot phase %#x out of range", step))
            end
        end,
    }
end

buster.shot = buster.shot_action("megaman/buster/shot", SHOT)

function buster.setup(navi: Object): Action
    local stats = battle.navi(navi.alliance)
    local mult: number = stats.buster_mult or 1
    if mult < 1 then
        mult = 1
    end
    navi.attack_damage = (stats.attack + 1) * mult
    navi.attack_element = 0
    navi.charged = 0
    navi.extra = 0
    navi.hit_param = 0
    navi.attack_lockout = 0
    return buster.shot
end

buster.weapon = new.weapon {
    id = "megaman/buster",
    charge_ticks = { 0, 0, 0, 0, 0 },
    setup = buster.setup,
}

return buster
