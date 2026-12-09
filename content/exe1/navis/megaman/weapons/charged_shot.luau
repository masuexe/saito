--!strict
-- EXE1 MegaMan Charged Shot (`10 * Attack`, elemental variant follows equipped Armor).

local projectile = require("../../../lib/projectile")
local anims = require("../../../lib/anims")

local charged_shot = {}

local CHARGE_SHOT_SOUND = asset.sound("charge-shot")

type State = { timer: number, total: number }

local VARIANT_BY_ELEM = {
    [0] = projectile.variants.charged_null,
    [1] = projectile.variants.charged_fire,
    [2] = projectile.variants.charged_aqua,
    [4] = projectile.variants.charged_wood,
}

charged_shot.action = new.action {
    id = "charged-shot",
    state = { timer = "u16", total = "u16" },
    update = function(me: Object, s: State)
        if me.step_init == 0 then
            me:set_animation(anims.buster_shoot(me))
            me:set_status("using_action", true)
            battle.play_sound(CHARGE_SHOT_SOUND)
            local stats = battle.navi(me.alliance)
            local dmg = 10 * math.max(stats.attack, 1)
            local var = VARIANT_BY_ELEM[stats.element] or projectile.variants.charged_null
            local recov = projectile.fire(me, {
                variant = var,
                damage = dmg,
                z = 0x18_0000,
            })
            s.timer = 0
            s.total = math.max(recov, 12)
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer >= s.total then
            me:exit_attack()
        end
    end,
}

-- EXE1 ChargeStat 0..5 -> 130, 120, 110, 100, 90, 80 frames (Charge 1 = 130f .. Charge 5 = 90f).
charged_shot.weapon = new.weapon {
    id = "charged-shot",
    charge_ticks = { 130, 120, 110, 100, 90, 80, 70, 60 },
    setup = function(_navi: Object): Action
        return charged_shot.action
    end,
}

return charged_shot
