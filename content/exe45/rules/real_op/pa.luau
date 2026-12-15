--!strict
-- EXE4.5 Program Advance list 2 (BR4J 0x08021DB0): all 34 code-independent 3-chip sequences
-- generated directly from BR4J ROM and verified against compat/chips.toml.

local chips = require("../../chips")

export type Recipe = {
    result: Chip,
    seq: { Chip },
}

local RECIPES: { Recipe } = {
    { result = chips.lifesrd, seq = { chips.sword, chips.wideswrd, chips.longswrd } },
    { result = chips.lifesrd, seq = { chips.sword, chips.wideblde, chips.longblde } },
    { result = chips.darkneo, seq = { chips.drkline, chips.bugchain, chips.bass } },
    { result = chips.darkneo, seq = { chips.drkline, chips.bugchain, chips.bassanly } },
    { result = chips.heatsprd, seq = { chips.heatshot, chips["heat-v"], chips.heatside } },
    { result = chips.bubsprd, seq = { chips.bubbler, chips["bub-v"], chips.bublside } },
    { result = chips.pdriver, seq = { chips.gunsol1, chips.gunsol2, chips.gunsol3 } },
    { result = chips.poisphar, seq = { chips.hole, chips.drkline, chips.anubis } },
    { result = chips.bodygrd, seq = { chips.antidmg, chips.antinavi, chips.muramasa } },
    { result = chips.gigacan1, seq = { chips["atk-10"], chips.cannon, chips.cannon } },
    { result = chips.gigacan2, seq = { chips["atk-10"], chips.hicannon, chips.hicannon } },
    { result = chips.gigacan3, seq = { chips["atk-10"], chips["m-cannon"], chips["m-cannon"] } },
    { result = chips.suprspr1, seq = { chips.wideswrd, chips.wideblde, chips.widesht1 } },
    { result = chips.suprspr2, seq = { chips.wideswrd, chips.wideblde, chips.widesht2 } },
    { result = chips.suprspr3, seq = { chips.wideswrd, chips.wideblde, chips.widesht3 } },
    { result = chips.flmcros1, seq = { chips.heatbrth, chips.heatbrth, chips.flmline1 } },
    { result = chips.flmcros2, seq = { chips.heatbrth, chips.heatbrth, chips.flmline2 } },
    { result = chips.flmcros3, seq = { chips.heatbrth, chips.heatbrth, chips.flmline3 } },
    { result = chips.bstfang1, seq = { chips.vulcan1, chips.vulcan1, chips.twnfng1 } },
    { result = chips.bstfang2, seq = { chips.vulcan2, chips.vulcan2, chips.twnfng2 } },
    { result = chips.bstfang3, seq = { chips.vulcan3, chips.vulcan3, chips.twnfng3 } },
    { result = chips.magshok1, seq = { chips.elecshok, chips.elecshok, chips.magbolt1 } },
    { result = chips.magshok2, seq = { chips.elecshok, chips.elecshok, chips.magbolt2 } },
    { result = chips.magshok3, seq = { chips.elecshok, chips.elecshok, chips.magbolt3 } },
    { result = chips.pithoky1, seq = { chips.airhoc1, chips.airhoc1, chips.ball } },
    { result = chips.pithoky2, seq = { chips.airhoc2, chips.airhoc2, chips.ball } },
    { result = chips.pithoky3, seq = { chips.airhoc3, chips.airhoc3, chips.ball } },
    { result = chips.pitrng1, seq = { chips.whitweb1, chips.whitweb1, chips.boomer1 } },
    { result = chips.pitrng2, seq = { chips.whitweb2, chips.whitweb2, chips.boomer2 } },
    { result = chips.pitrng3, seq = { chips.whitweb3, chips.whitweb3, chips.boomer3 } },
    { result = chips.timebom, seq = { chips.minibomb, chips.boybomb1, chips.timebomb } },
    { result = chips.timebom, seq = { chips.minibomb, chips.boybomb2, chips.timebomb } },
    { result = chips.timebom, seq = { chips.minibomb, chips.boybomb3, chips.timebomb } },
    { result = chips["h-burst"], seq = { chips.energbom, chips.megenbom, chips.spreader } },
}

local pa = {}

--- Try matching a contiguous 3-chip sequence inside `seq` (`1..count`).
--- Mirrors `BR4J CheckProgramAdvance` (`0x0801F7F8`, flag `0x1E30` clear -> list 2).
function pa.match(seq: { Chip? }, count: number): Chip?
    if count < 3 then
        return nil
    end
    for start = 1, count - 2 do
        local c1, c2, c3 = seq[start], seq[start + 1], seq[start + 2]
        if c1 ~= nil and c2 ~= nil and c3 ~= nil then
            for _, r in RECIPES do
                if r.seq[1] == c1 and r.seq[2] == c2 and r.seq[3] == c3 then
                    return r.result
                end
            end
        end
    end
    return nil
end

return pa
