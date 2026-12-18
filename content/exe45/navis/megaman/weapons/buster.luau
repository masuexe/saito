--!strict
local operation = require("../../../rules/operation")
-- MegaMan's buster in EXE4 (`megaman/buster`): the original's weapon routine 0 (0x0800CC2E: Attack + 1 damage, every
-- attack variable 0) and the shot it starts (action 8, 0x080EB316), EXE4's own: no arm is raised (animation 0x12), and
-- on the shot's second tick a draw of the battle's RNG2 decides whether it fires: a draw of 1 to 16 no greater than
-- the navi's blank count (NaviStats +0x08, the NaviCust's and patch cards' bug) clicks (sound 0x1C0) and fires nothing;
-- else the shot (sound 0x6A), the projectile row its attack parameter names (the plain one, row 0) from the panel in
-- front, and the muzzle flash in the navi's first related slot (attachment row 0x10, its animation the navi's number).
-- After five ticks, the recovery the shot counted (a blank waits the last shot's), which a move may cut short. The
-- buster patches (./buster_patches) are the same action with another row (`buster.shot_action`).
--
-- Nearest the engine can say (docs/design/exe4-map.md §18): the attack's exit (0x0800CA28) and the move that cuts the
-- recovery short (0x0800AD2A, 0x0800B4B0, 0x0800C9BA) as the engine's.

local attachment = require("../../../objects/attachment")
local collision = require("../../../rules/collision")
local projectile = require("../../../lib/projectile")
local shot = require("../../../objects/projectile")
local sparks = require("../../../lib/sparks")

local buster = {}

-- The phases (the attack's step).
local SHOOT, RECOVER = 0x0, 0x4
-- The shot's height, 16.16.
local SHOT_Z = 0x18_0000
-- Its shot (projectile row 0: action 8, 0x080EB380, its attack parameter's 0).
local SHOT = shot.variant {
    id = "megaman/buster/shot",
    collision = { is = collision.attack, hits = collision.hits_navis },
    hit_mod = 0,
    element = "null",
    spark = sparks.plain,
}
-- The muzzle flash uses NaviStats +0x23, including the two unused slots.
-- Its sounds: the shot (0x6A) and a blank's click (0x1C0).
local SHOT_SOUND = asset.sound("buster-shot")
local BLANK_SOUND = asset.sound("buster-blank")

-- (The timer is a signed halfword: the recovery counts it down past 0, `bge`.)
type State = { timer: number }

-- 0x080EB334.
local function shoot(me: Object, s: State, variant: ProjectileVariant)
    if me.step_init == 0 then
        me:set_animation(0x12)
        me:set_status("using_action", true)
        me.step_init = 4
        s.timer = 0
    end
    if s.timer == 1 then
        local blanks = battle.navi(me.alliance).buster_blanks
        if bit32.band(battle.rng(), 0xF) + 1 > blanks then
            battle.play_sound(SHOT_SOUND)
            local damage = bit32.bor(me.attack_damage, bit32.lshift(me.hit_param, 16))
            me.attack_count = projectile.fire(me, { variant = variant, damage = damage, z = SHOT_Z })
            attachment.attach(me, attachment.muzzle_flash, "related", attachment.navi_index(me))
        else
            battle.play_sound(BLANK_SOUND)
        end
    end
    s.timer += 1
    if s.timer > 4 then
        me.step = RECOVER
        me.step_init = 0
    end
end

-- 0x080EB3B6: the recovery; a move may cut it short.
local function recover(me: Object, s: State)
    if me.step_init == 0 then
        s.timer = me.attack_count
        me.step_init = 4
    end
    s.timer -= 1
    if s.timer < 0 then
        me.related1 = nil
        -- 0x080EB3D2: the end that keeps the lockouts (0x0800CA28).
        me:exit_attack(true)
        return
    end
    if not me:can_move() then
        return
    end
    local dir = me:held_direction()
    if dir == 0 or me:step_target(dir) == nil then
        return
    end
    me.related1 = nil
    -- 0x080EB3EC: so does the move's.
    me:exit_attack(true)
    me:start_move(dir)
end

-- The buster's shot (action 8) as `id`, firing projectiles of `variant` (its attack parameter's row).
function buster.shot_action(id: string, variant: ProjectileVariant): Action
    return new.action {
        id = id,
        state = { timer = "i16" },
        update = function(me: Object, s: State)
            local step = me.step
            if step == SHOOT then
                shoot(me, s, variant)
            elseif step == RECOVER then
                recover(me, s)
            else
                error(string.format("buster shot phase %#x reads past its phase table", step))
            end
        end,
    }
end

buster.shot = buster.shot_action("megaman/buster/shot", SHOT)

-- BR4J 08023CE8 chooses row 16 at 080945DC: no flight sprite,
-- breaking collision and spark 0A. The muzzle still uses navi index 9.
local metal_shot = buster.shot_action("metalman/buster/shot", shot.variant {
    id = "metalman/buster/shot",
    collision = { is = collision.breaking, hits = collision.hits_navis },
    hit_mod = 0, element = "null", spark = sparks.breaking,
})

-- 0x0800CC2E.
function buster.setup(navi: Object): Action
    navi.attack_damage = if operation.of(navi.alliance).black_weapon then 8 else battle.navi(navi.alliance).attack + 1
    navi.attack_element = 0
    navi.charged = 0
    navi.extra = 0
    navi.hit_param = 0
    navi.attack_lockout = 0
    return if battle.navi(navi.alliance).navi.id == "metalman" then metal_shot else buster.shot
end

buster.weapon = new.weapon {
    id = "megaman/buster",
    -- The buster isn't charged (the charge table's row 0).
    charge_ticks = { 0, 0, 0, 0, 0 },
    setup = buster.setup,
}

return buster
