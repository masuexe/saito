--!strict
-- MegaMan's uncharged MegaBuster in EXE2 (`AE2E` `ChipAct01_MegaBuster` `0x080864CE..0x080865D2`):
--   - Damage: `(stats.attack + 1) * stats.buster_mult` (`1..5` normally; `2,4,6,8,10` in Guts & HubStyle).
--   - Startup: 2 frames -> spawns shot on frame 3 (`s.timer == 2`) and unlocks D-pad movement immediately while
--     counting down `BusterRapidDelayTable` (`0x080893D4`) recovery (`RECOVER`), then enters `10`f arm-raised `HOLD`
--     applying `chip_lockout = max(chip_lockout, 10)` (`0x080865B4`) while allowing rapid chains or B-charging.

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

local SHOT_SOUND = asset.sound("buster-shot")

type State = { timer: number }

-- AE2E `0x08086128(0x0F)`: clears buster, charged_shot, chip, charged_chip requests without touching back_special.
function buster.clear_attack_requests(me: Object)
    me:set_request("buster", false)
    me:set_request("charged_shot", false)
    me:set_request("chip", false)
    me:set_request("charged_chip", false)
end

function buster.exit_preserving_charge(me: Object)
    local cc, cl, cs = me.charge_counter, me.charge_level, me.charge_source
    me.related1 = nil
    me:exit_attack(true)
    me.charge_counter, me.charge_level, me.charge_source = cc, cl, cs
end

local function shoot(me: Object, s: State, variant: ProjectileVariant, chain_buster: boolean)
    if me.step_init == 0 then
        if chain_buster then
            local stats = battle.navi(me.alliance)
            local mult = math.max(stats.buster_mult or 1, 1)
            me.attack_damage = (stats.attack + 1) * mult
        end
        me:set_animation(anims.buster_shoot(me))
        me:set_status("using_action", true)
        me:set_navi_state("controllable", false)
        me.charge_counter, me.charge_level, me.charge_source = 0, 0, 0
        buster.clear_attack_requests(me)
        me.step_init = 4
        s.timer = 0
        return
    end
    buster.clear_attack_requests(me)
    s.timer += 1
    if s.timer >= 2 then
        battle.play_sound(SHOT_SOUND)
        me.attack_count = projectile.fire(me, { variant = variant, damage = me.attack_damage, z = SHOT_Z })
        me.step = RECOVER
        me.step_init = 0
    end
end

local function recover(me: Object, s: State)
    if me.step_init == 0 then
        s.timer = me.attack_count
        me.step_init = 4
    end
    buster.clear_attack_requests(me)
    -- AE2E `0x0808656C`: movement (`action_gate |= 0x01`) unlocks immediately on shot frame!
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
        -- AE2E `ChipAct01_MegaBuster` (`0x080865B4`): entering `0x0C` HOLD sets `MegaManSetMinChipLockout(10)`!
        me.chip_lockout = math.max(me.chip_lockout, 10)
        me.step = HOLD
        me.step_init = 0
        me:set_navi_state("controllable", true)
        return
    end
end

local function hold(me: Object, s: State, variant: ProjectileVariant, chain_buster: boolean)
    if me.step_init == 0 then
        s.timer = HOLD_TICKS
        me.step_init = 4
    end
    me:set_navi_state("controllable", true)
    me:set_request("chip", false)
    me:set_request("charged_chip", false)
    if me:request("buster") then
        if chain_buster then
            me:set_request("buster", false)
            me.step = SHOOT
            me.step_init = 0
            shoot(me, s, variant, true)
        else
            me.related1 = nil
            me:exit_attack(true)
            me:set_request("buster", true)
        end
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
            buster.exit_preserving_charge(me)
            me:start_move(dir)
            return
        end
    end
    s.timer -= 1
    if s.timer <= 0 then
        buster.exit_preserving_charge(me)
    end
end

function buster.shot_action(id: string, variant: ProjectileVariant, chain_buster: boolean?): Action
    local chain = if chain_buster == nil then true else chain_buster
    return new.action {
        id = id,
        state = { timer = "i16" },
        update = function(me: Object, s: State)
            local step = me.step
            if step == SHOOT then
                shoot(me, s, variant, chain)
            elseif step == RECOVER then
                recover(me, s)
            elseif step == HOLD then
                hold(me, s, variant, chain)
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
