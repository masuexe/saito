--!strict
-- EXE1 vertical-slice support chips: Recov10, Steal, Escape, SloGauge, FstGauge, Barrier.

local spawner_lib = require("../lib/spawners")
local grab = require("../lib/grab")
local gauge_speed = require("../lib/gauge_speed")
local barriers = require("../lib/barriers")
local dimming_chips = require("@exelib/dimming")

local ESCAPE_SOUND = asset.sound("escape-vanish")

local escape_controller = new.kind {
    id = "support/escape-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "Escape",
        effect = function(me: Object)
            if me.phase_init == 0 then
                battle.play_sound(ESCAPE_SOUND)
                me.timer = 20
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = t
            if t < 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

return {
    recov10 = {
        codes = { "A", "C", "E", "G", "L" },
        element = "null",
        family = "recovery",
        class = "standard",
        rarity = 0,
        mb = 0,
        damage = 0,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = {},
        action = spawner_lib.heal.action { id = "recov10", hp = 10 },
    } :: ChipSpec,
    steal = {
        codes = { "A", "E", "L", "P", "S" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 2,
        mb = 0,
        damage = 0,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = { "dimming" },
        dimming = grab.steal,
    } :: ChipSpec,
    escape = {
        codes = { "F", "H", "J", "L", "N" },
        element = "null",
        family = "special",
        class = "standard",
        rarity = 2,
        mb = 0,
        damage = 0,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = { "dimming" },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dimming_chips.spawn(escape_controller, user, spec, true)
        end,
    } :: ChipSpec,
    slogauge = {
        codes = { "H", "K", "N", "O", "Q" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 1,
        mb = 0,
        damage = 0,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = { "dimming" },
        dimming = gauge_speed.slow,
    } :: ChipSpec,
    fstgauge = {
        codes = { "A", "C", "E", "L", "N" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 1,
        mb = 0,
        damage = 0,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = { "dimming" },
        dimming = gauge_speed.fast,
    } :: ChipSpec,
    barrier = {
        codes = { "D", "F", "M", "R", "S" },
        element = "null",
        family = "invisible",
        class = "standard",
        rarity = 1,
        mb = 0,
        damage = 0,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = { "dimming" },
        dimming = barriers.hook(barriers.basic),
    } :: ChipSpec,
}
