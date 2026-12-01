--!strict
-- EXE3 ModTools EX Codes (36 entries): passive abilities / stat boosts granted directly via ModTools when the
-- NaviCust board has zero color-mismatch errors. Side-effect bugs (`custom_1`, `custom_2`, `poison_trail`) are
-- applied after BugStop and cannot be suppressed by BugStop.

local guards = require("../navis/megaman/weapons/guards")
local programs = require("../rules/navicust/programs")

local function ex(code: string, effects: { NaviCustEffect }, ex_bug: ("custom_1" | "custom_2" | "poison_trail")?): NaviCustExCode
    return {
        code = code,
        effects = effects,
        ex_bug = ex_bug,
    }
end

return {
    -- No side effect (15)
    ["hp-100"] = ex("JIEU1AWT", { programs.hp(100) }),
    ["hp-150"] = ex("U2IEOSKW", { programs.hp(150) }),
    ["hp-200"] = ex("ASK3IETN", { programs.hp(200) }),
    ["hp-250"] = ex("SIE1TMSD", { programs.hp(250) }),
    ["hp-300"] = ex("SEIUT1NG", { programs.hp(300) }),
    ["hp-350"] = ex("GJHURIE2", { programs.hp(350) }),
    sprarmor = ex("KTEIUE2D", { programs.super_armor() }),
    shdwshoe = ex("GKHU1KHI", { programs.shadow_shoes() }),
    flotshoe = ex("PEOTIR2G", { programs.float_shoes() }),
    undersht = ex("SKJGURN2", { programs.undershirt() }),
    block = ex("ZBKD1UEW", { programs.back_special(guards.block) }),
    shield = ex("EIR3BM3I", { programs.back_special(guards.shield) }),
    megfldr1 = ex("JDKGJ1U2", { programs.mega_folder(1) }),
    sneakrun = ex("UIEU2NGO", { programs.outside("sneak-run") }),
    humor = ex("SJH1UEKA", { programs.outside("humor") }),

    -- Custom -1 (9)
    ["hp-400"] = ex("AWE3ETSW", { programs.hp(400) }, "custom_1"),
    ["hp-450"] = ex("3MZNBXH1", { programs.hp(450) }, "custom_1"),
    ["hp-500"] = ex("2YTIWOAM", { programs.hp(500) }, "custom_1"),
    ["hp-550"] = ex("O3IUTNWQ", { programs.hp(550) }, "custom_1"),
    brakchrg = ex("SKDSHUEO", { programs.brake_charge() }, "custom_1"),
    airshoes = ex("ZN3UDOIQ", { programs.air_shoes() }, "custom_1"),
    reflect = ex("SK13EO1M", { programs.back_special(guards.reflect) }, "custom_1"),
    antidmg = ex("L3KJGUEO", { programs.back_special(guards.anti_dmg) }, "custom_1"),
    megfldr2 = ex("3DIVNEIQ", { programs.mega_folder(2) }, "custom_1"),

    -- Custom -2 (5)
    ["hp-600"] = ex("ZMJ1IGIE", { programs.hp(600) }, "custom_2"),
    ["hp-650"] = ex("SRUEIT3A", { programs.hp(650) }, "custom_2"),
    ["hp-700"] = ex("AKZ21UMW", { programs.hp(700) }, "custom_2"),
    brakbust = ex("SI1IEMGO", { programs.brake_buster() }, "custom_2"),
    fstgauge = ex("XBCJF2RI", { programs.fast_gauge() }, "custom_2"),

    -- Poison panel trail (7)
    ["hp-800"] = ex("DMGEIO3W", { programs.hp(800) }, "poison_trail"),
    ["hp-900"] = ex("SM2UIROA", { programs.hp(900) }, "poison_trail"),
    ["hp-1000"] = ex("CNJDU2EM", { programs.hp(1000) }, "poison_trail"),
    megfldr3 = ex("URY33RRO", { programs.mega_folder(3) }, "poison_trail"),
    megfldr4 = ex("FFIM1OWE", { programs.mega_folder(4) }, "poison_trail"),
    megfldr5 = ex("SKFBM3UW", { programs.mega_folder(5) }, "poison_trail"),
    gigfldr1 = ex("KSIK1EIG", { programs.giga_folder(1) }, "poison_trail"),
}
