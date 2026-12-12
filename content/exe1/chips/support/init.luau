--!strict
-- EXE1 support chips: Recov10..300, Steal, Escape, SloGauge, FstGauge and shields.

local utility = require("@self/utility")
local metguard = require("@self/metguard")
local grab = require("../lib/grab")
local gauge_speed = require("../lib/gauge_speed")
local barriers = require("../lib/barriers")
local dimming_chips = require("@exelib/dimming")

local ESCAPE_SOUND = asset.sound("escape-vanish")
local RECOVERIES = 5
local RECOV_HOLD_TICKS = 60

type RecovState = { hp: number }

-- AREE `Dim00_Recov` (`0x0809832C`) / AREJ (`0x08098088`):
-- ALL 8 Recov chips (`Recov10..300`) dim via `dim[0]`: banner -> Eff00(14) + clamped heal + SFX 0x72 -> 60f hold.
local recov_controller = new.kind {
    id = "support/recov-controller",
    pool = "effect",
    state = { hp = "u16" },
    update = dimming_chips.phases {
        name = "Recov",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local user = me.related1
                local hp = (me.state :: RecovState).hp
                if user and user.active and user.hp > 0 then
                    user:heal(hp, false)
                    battle.bump_side_stat(me.alliance, RECOVERIES, 1)
                end
                me.timer = RECOV_HOLD_TICKS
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

local function recov_dimming(hp: number): (Object, DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(recov_controller, user, spec, true)
        if o then
            local st = o.state :: RecovState
            st.hp = hp
        end
        return o
    end
end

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

local function recovery(hp: number, rarity: number): ChipSpec
    return {
        codes = { "A", "C", "E", "G", "L" },
        element = "null",
        family = "recovery",
        class = "standard",
        rarity = rarity,
        mb = 0,
        damage = 0,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = { "dimming" },
        dimming = recov_dimming(hp),
    }
end

local function support(codes: { string }, rarity: number, elem: string, family: string, hook: (Object, DimmingChipSpec) -> Object?): ChipSpec
    return {
        codes = codes,
        element = elem,
        family = family,
        class = "standard",
        rarity = rarity,
        mb = 0,
        damage = 0,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = { "dimming" },
        dimming = hook,
    }
end

local function shield(b: Barrier, codes: { string }, rarity: number, elem: string): ChipSpec
    return support(codes, rarity, elem, "invisible", barriers.hook(b))
end

return {
    recov10 = recovery(10, 0),
    recov30 = recovery(30, 0),
    recov50 = recovery(50, 0),
    recov80 = recovery(80, 0),
    recov120 = recovery(120, 1),
    recov150 = recovery(150, 1),
    recov200 = recovery(200, 2),
    recov300 = recovery(300, 3),
    metguard = {
        codes = { "A", "C", "E", "G", "L" }, element = "null", family = "null",
        class = "standard", rarity = 0, mb = 0, damage = 0, hit_param = 0,
        lockout = 0, slot_in_limit = 0, flags = {}, action = metguard,
    } :: ChipSpec,
    steal = support({ "A", "E", "L", "P", "S" }, 2, "null", "null", grab.steal),
    repair = support({ "A", "G", "H", "K", "S" }, 0, "null", "null", utility.repair),
    invis1 = support({ "I", "J", "L", "O", "Q" }, 1, "null", "invisible", utility.invis1),
    invis2 = support({ "A", "C", "F", "J", "M" }, 2, "null", "invisible", utility.invis2),
    invis3 = support({ "B", "D", "H", "K", "N" }, 3, "null", "invisible", utility.invis3),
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
    slogauge = support({ "H", "K", "N", "O", "Q" }, 1, "null", "null", gauge_speed.slow),
    fstgauge = support({ "A", "C", "E", "L", "N" }, 1, "null", "null", gauge_speed.fast),
    barrier = shield(barriers.basic, { "D", "F", "M", "R", "S" }, 1, "null"),
    bblwrap1 = shield(barriers.bblwrap1, { "C", "E", "G", "I", "M" }, 1, "aqua"),
    bblwrap2 = shield(barriers.bblwrap2, { "D", "F", "H", "K", "N" }, 1, "aqua"),
    bblwrap3 = shield(barriers.bblwrap3, { "A", "B", "L", "Q", "R" }, 2, "aqua"),
    leafshld = shield(barriers.leafshld, { "C", "D", "F", "K", "Q" }, 2, "wood"),
    aquaaura = shield(barriers.aquaaura, { "D", "E", "L", "R", "S" }, 1, "aqua"),
    fireaura = shield(barriers.fireaura, { "B", "G", "I", "N", "T" }, 2, "fire"),
    woodaura = shield(barriers.woodaura, { "C", "F", "J", "O", "Q" }, 3, "wood"),
    lifeaura = shield(barriers.lifeaura, { "A", "H", "K", "M", "P" }, 4, "null"),
}
