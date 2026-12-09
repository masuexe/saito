--!strict
-- EXE1 MegaMan standard Buster weapon and firing action.

local projectile = require("../../../lib/projectile")
local anims = require("../../../lib/anims")

local buster = {}

local BUSTER_SOUND = asset.sound("buster")

type State = { timer: number, total: number }

buster.action = new.action {
    id = "buster",
    state = { timer = "u16", total = "u16" },
    update = function(me: Object, s: State)
        if me.step_init == 0 then
            me:set_animation(anims.buster_shoot(me))
            me:set_status("using_action", true)
            battle.play_sound(BUSTER_SOUND)
            local dmg = me:buster_damage()
            local recov = projectile.fire(me, {
                variant = projectile.variants.buster,
                damage = dmg,
                z = 0x18_0000,
            })
            s.timer = 0
            s.total = math.max(recov, 6)
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer >= s.total then
            me:exit_attack()
        end
    end,
}

buster.weapon = new.weapon {
    id = "buster",
    charge_ticks = { 10, 10, 10, 10, 10, 10, 10, 10 },
    held = false,
    setup = function(_navi: Object): Action
        return buster.action
    end,
}

return buster
