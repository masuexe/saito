--!strict
-- EXE1 MegaMan standard Buster weapon (`AREE Act00_Chip01_Buster` `0x08057712..0x08057802`):
--   - Startup: 2 frames (`0x0805773A`), then fires `Atk[0x12]` and unlocks D-pad movement immediately while
--     counting down `BusterRapidTable[rapid][dist]` (`0x08058B96`), then enters `10`f arm-raised `HOLD`
--     applying `chip_lockout = max(chip_lockout, 10)` (`0x080577E2`) while allowing rapid chains or B-charging.

local projectile = require("../../../lib/projectile")
local anims = require("../../../lib/anims")

local buster = {}

local SHOOT, RECOVER, HOLD = 0x0, 0x4, 0x8
local HOLD_TICKS = 10
local SHOT_Z = 0x18_0000
local BUSTER_SOUND = asset.sound("buster")

type State = { timer: number }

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

local function shoot(me: Object, s: State, variant: ProjectileVariant, compute_damage: (Object) -> number)
    if me.step_init == 0 then
        me.attack_damage = compute_damage(me)
        me:set_animation(anims.buster_shoot(me))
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
        battle.play_sound(BUSTER_SOUND)
        me.attack_count = projectile.fire(me, {
            variant = variant,
            damage = me.attack_damage,
            z = SHOT_Z,
        })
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
        me.chip_lockout = math.max(me.chip_lockout, 10)
        me.step = HOLD
        me.step_init = 0
        me:set_navi_state("controllable", true)
    end
end

local function hold(me: Object, s: State, variant: ProjectileVariant, compute_damage: (Object) -> number, chain_buster: boolean)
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
            shoot(me, s, variant, compute_damage)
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

function buster.make_action(
    id: string,
    variant_for: (Object) -> ProjectileVariant,
    compute_damage: (Object) -> number,
    chain_buster: boolean
): Action
    return new.action {
        id = id,
        state = { timer = "i16" },
        update = function(me: Object, s: State)
            local step = me.step
            if step == SHOOT then
                shoot(me, s, variant_for(me), compute_damage)
            elseif step == RECOVER then
                recover(me, s)
            elseif step == HOLD then
                hold(me, s, variant_for(me), compute_damage, chain_buster)
            else
                error(string.format("buster shot phase %#x out of range", step))
            end
        end,
    }
end

buster.action = buster.make_action(
    "buster",
    function(_me: Object): ProjectileVariant
        return projectile.variants.buster
    end,
    function(me: Object): number
        return me:buster_damage()
    end,
    true
)

buster.weapon = new.weapon {
    id = "buster",
    charge_ticks = { 10, 10, 10, 10, 10, 10, 10, 10 },
    held = false,
    setup = function(_navi: Object): Action
        return buster.action
    end,
}

return buster
