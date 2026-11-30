--!strict
-- EXE3 Cannon family action (A6BE Fam 4 `0x080B11E4..0x080B12D2`):
--   - Tick 0: MegaMan anim `0x20` (`CANNON_RAISE`, 27t [END]), attach `0c-01` anim 0 (29t [END]),
--     spawn EffectObj #0 entry `0x08` (`0c-01` anim 1 muzzle flash, 28t [END], palette 0, flip = alliance),
--     `timer = 15`.
--   - Tick 15: fire AttackObj #1 var 0 (`z = me.pos.z + 0x18_0000`) + play SFX `0x74` (`cannon`).
--   - Tick 27: switch MegaMan anim to `0x21` (`CANNON_LOWER`, 5t [END]); weapon attachment `0c-01`
--     finishes its 29t anim on Tick 29 (`0x080D5C8C`).
--   - Tick 32: exit attack (`lockout = 0`).

local anims = require("./anims")
local attachment = require("../objects/attachment")
local common = require("@exelib/cannon")
local projectile = require("./projectile")

local cannon = {}

cannon.STATE = common.STATE

local FIRE_SOUND = asset.sound("cannon")
local MUZZLE_FLASH = new.effect { sprite = asset.sprite("cannon"), anim = 1, palette = 0, steps = 28 }

type CannonActionState = {
    phase: number,
    timer: number,
}

function cannon.action(spec: CannonSpec): Action
    return new.action {
        id = spec.id,
        state = {
            phase = "u8",
            timer = "u16",
        },
        update = function(me: Object, s: CannonActionState)
            if me.step_init == 0 then
                me:set_animation(anims.CANNON_RAISE)
                me:open_counter_window()
                me:set_status("using_action", true)
                attachment.attach(me, spec.arm, "related", 0)
                battle.effect(me.pos, MUZZLE_FLASH, me.alliance)
                s.phase = 0
                s.timer = 15
                me.step_init = 4
                return
            end

            if s.phase == 0 then
                s.timer -= 1
                if s.timer == 0 then
                    local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                    local tx = me.panel_x + me.facing
                    projectile.spawn(me, tx, me.panel_y, {
                        variant = spec.shot,
                        damage = word,
                        z = int.i32(me.pos.z + 0x18_0000),
                    })
                    battle.play_sound(FIRE_SOUND)
                    s.phase = 1
                end
            elseif s.phase == 1 then
                if me.sprite.steps >= 27 then
                    me:set_animation(anims.CANNON_LOWER)
                    s.phase = 2
                    s.timer = 0
                end
            else
                s.timer += 1
                if s.timer == 2 then
                    me.related1 = nil
                end
                if me.sprite.steps >= 5 then
                    me.related1 = nil
                    me.overlay = nil
                    me:exit_attack()
                end
            end
        end,
    }
end

return cannon
