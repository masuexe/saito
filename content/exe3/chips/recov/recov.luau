--!strict
-- EXE3 Recovery action (ROM Action 0x0B, A6BE 0x080B1A4C):
-- Heals `spec.hp` via `me:heal(spec.hp, true)` (triggering opponent AntiRecv if armed,
-- else `0c-06` anim 0 16t + SFX `0x72`), bumps recovery side-stat, and holds MegaMan's
-- Style idle pose for 15 ticks (`0x0F`) with 0 post-action lockout (`0x080B4692`).

local anims = require("../../lib/anims")

local recov = {}

local RECOVERIES = 5
local HOLD_TICKS = 15

type State = { timer: number }

function recov.action(spec: { id: string, hp: number }): Action
    return new.action {
        id = spec.id,
        state = { timer = "u8" },
        update = function(me: Object, s: State)
            if me.step == 0 then
                me:set_status("using_action", true)
                me:set_animation(anims.idle(me))
                me:heal(spec.hp, true)
                battle.bump_side_stat(me.alliance, RECOVERIES, 1)
                s.timer = HOLD_TICKS
                me.step, me.step_init = 4, 0
                return
            end
            s.timer -= 1
            if s.timer <= 0 then
                me:exit_attack()
            end
        end,
    }
end

return recov
