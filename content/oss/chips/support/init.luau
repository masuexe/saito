--!strict
-- OSS support chips: Recov10..300, Steal, Escape, SloGauge, FstGauge and shields.

local terrain = require("@self/field")
local utility = require("@self/utility")
local metguard = require("@self/metguard")
local iron_shield = require("@self/iron_shield")
local grab = require("../lib/grab")
local gauge_speed = require("../lib/gauge_speed")
local barriers = require("../lib/barriers")
local dimming_chips = require("@exelib/dimming")

local ESCAPE_SOUND = asset.sound("escape-vanish")
local MEGAMAN = asset.sprite("megaman")
local SS_MEGAMAN = asset.sprite("ssrockman")
local WARP_OUT = new.effect { id = "support/escape-out", sprite = MEGAMAN, anim = 3, palette = 0, steps = 4 }
local WARP_IN = new.effect { id = "support/escape-in", sprite = MEGAMAN, anim = 2, palette = 0, steps = 4 }
local SS_WARP_OUT = new.effect { id = "support/ss-escape-out", sprite = SS_MEGAMAN, anim = 3, palette = 0, steps = 4 }
local SS_WARP_IN = new.effect { id = "support/ss-escape-in", sprite = SS_MEGAMAN, anim = 2, palette = 0, steps = 4 }
local RECOVERIES = 5
local RECOV_HOLD_TICKS = 60

type RecovState = { hp: number }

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
            local user = me.related1
            if me.phase_init == 0 then
                if user and user.active then
                    dimming.hide_user(user)
                    -- B6XJ OV9 0x021B48A8: Eff00[0x16] for EXE MegaMan, Eff00[0x33] for SS MegaMan.
                    local is_exe = battle.navi(me.alliance).form.base
                    local fx = battle.effect(user.pos, if is_exe then WARP_OUT else SS_WARP_OUT, me.alliance, if is_exe then 4 * me.alliance else 0)
                    if fx then
                        fx.run_while_dimmed = true
                    end
                end
                battle.play_sound(ESCAPE_SOUND)
                me.timer = 60
                me.phase_init = 4
                return
            end
            local t = me.timer - 1
            me.timer = t
            if t == 0 then
                if user and user.active then
                    dimming.show_user(user)
                    -- B6XJ OV9 0x021B48C6: Eff00[0x17] for EXE MegaMan, Eff00[0x34] for SS MegaMan.
                    local is_exe = battle.navi(me.alliance).form.base
                    local fx = battle.effect(user.pos, if is_exe then WARP_IN else SS_WARP_IN, me.alliance, if is_exe then 4 * me.alliance else 0)
                    if fx then
                        fx.run_while_dimmed = true
                    end
                end
                dimming_chips.done(me)
            end
        end,
    },
}

local function recovery(hp: number, rarity: number, codes: { string }): ChipSpec
    return {
        codes = codes,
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
    ["x-panel1"] = terrain.single,
    ["x-panel3"] = terrain.wide,
    geddon1 = support({ "H", "J", "L", "N", "*" }, 2, "null", "null", terrain.crack),
    geddon2 = support({ "A", "B", "E", "K", "Q" }, 3, "null", "null", terrain.break_all),
    interupt = support({ "F", "H", "J", "L", "N" }, 2, "null", "null", utility.interupt),
    ironbody = support({ "C", "D", "L", "Q", "R" }, 1, "null", "null", utility.ironbody),
    dropdown = support({ "A", "B", "O", "R", "T" }, 4, "null", "invisible", utility.dropdown),
    popup = support({ "C", "D", "H", "K", "N" }, 4, "null", "invisible", utility.popup),
    recov10 = recovery(10, 0, { "A", "C", "E", "L", "*" }),
    recov30 = recovery(30, 0, { "B", "C", "D", "L", "*" }),
    recov50 = recovery(50, 0, { "C", "M", "L", "S", "*" }),
    recov80 = recovery(80, 0, { "C", "E", "N", "L", "*" }),
    recov120 = recovery(120, 1, { "F", "H", "R", "L", "*" }),
    recov150 = recovery(150, 1, { "D", "K", "O", "L", "M" }),
    recov200 = recovery(200, 2, { "I", "J", "L", "N", "Q" }),
    recov300 = recovery(300, 3, { "G", "L", "O", "P", "T" }),
    ironshld = {
        codes = { "A", "B", "O", "R", "T" }, element = "null", family = "null",
        class = "standard", rarity = 1, damage = 0, flags = {}, action = iron_shield,
    } :: ChipSpec,
    metguard = {
        codes = { "A", "C", "E", "G", "L" }, element = "null", family = "null",
        class = "standard", rarity = 0, mb = 0, damage = 0, hit_param = 0,
        lockout = 0, slot_in_limit = 0, flags = {}, action = metguard,
    } :: ChipSpec,
    steal = support({ "A", "E", "L", "S", "*" }, 2, "null", "null", grab.steal),
    repair = support({ "A", "G", "H", "S", "*" }, 1, "null", "null", utility.repair),
    invis1 = support({ "I", "J", "L", "Q", "*" }, 1, "null", "invisible", utility.invis1),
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
        traits = { "no_cut_in" },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dimming_chips.spawn(escape_controller, user, spec, true)
        end,
    } :: ChipSpec,
    slogauge = support({ "Q", "*" }, 2, "null", "null", gauge_speed.slow),
    fstgauge = support({ "A", "*" }, 3, "null", "null", gauge_speed.fast),
    barrier = shield(barriers.basic, { "*" }, 1, "null"),
    bblwrap1 = shield(barriers.bblwrap1, { "C", "E", "G", "I", "M" }, 1, "aqua"),
    bblwrap2 = shield(barriers.bblwrap2, { "D", "F", "H", "K", "N" }, 1, "aqua"),
    bblwrap3 = shield(barriers.bblwrap3, { "A", "B", "L", "Q", "R" }, 2, "aqua"),
    leafshld = shield(barriers.leafshld, { "C", "D", "F", "K", "Q" }, 2, "wood"),
    aquaaura = shield(barriers.aquaaura, { "D", "E", "L", "R", "S" }, 1, "aqua"),
    fireaura = shield(barriers.fireaura, { "B", "G", "I", "N", "T" }, 2, "fire"),
    woodaura = shield(barriers.woodaura, { "C", "F", "J", "O", "Q" }, 3, "wood"),
    lifeaura = shield(barriers.lifeaura, { "A", "H", "K", "M", "P" }, 4, "null"),
}
