--!strict
-- EXE3 NetBattle stage pools (A6BE 0x080078C8 -> 0x08021594; identical in A3XE / A6BJ / A3XJ).
--
-- In GBA Single NetBattle, modes 0x0B/0x0C pick from Pool 0 (Lightweight), 0x0D/0x0E from Pool 1
-- (Middleweight), and 0x0F/0x10 from Pool 2 (Heavyweight). In GBA Tri-Battle and Legacy Collection
-- (modes 0x11/0x12), round 1 draws from Pool 0, round 2 from Pool 1, and round 3 from Pool 2.
-- Every pool entry has weight 4 or 8 (GCD = 4), so each pool list repeats weight-8 entries twice
-- and weight-4 entries once to reproduce the ROM's exact weighted draw with uniform indexing.

local stages = require("../stages")

local light_pool: { StageDef } = {
    stages["light-1"], stages["light-1"], stages["light-2"], stages["light-2"], stages["light-3"], stages["light-4"],
    stages["light-5"], stages["light-6"], stages["light-7"], stages["light-7"], stages["light-8"], stages["light-8"],
}

local middle_pool: { StageDef } = {
    stages["middle-1"], stages["middle-1"], stages["middle-2"], stages["middle-2"], stages["middle-3"], stages["middle-3"],
    stages["middle-4"], stages["middle-4"], stages["middle-5"], stages["middle-5"], stages["middle-6"], stages["middle-6"],
    stages["middle-7"], stages["middle-7"], stages["middle-8"], stages["middle-8"], stages["middle-9"], stages["middle-9"],
    stages["middle-10"], stages["middle-10"], stages["middle-11"], stages["middle-11"], stages["middle-12"], stages["middle-12"],
    stages["middle-13"], stages["middle-13"], stages["middle-14"], stages["middle-14"], stages["middle-15"], stages["middle-15"],
    stages["middle-16"], stages["middle-16"], stages["middle-17"], stages["middle-17"], stages["middle-18"], stages["middle-18"],
    stages["middle-19"], stages["middle-19"], stages["middle-20"], stages["middle-20"], stages["middle-21"], stages["middle-21"],
    stages["middle-22"], stages["middle-22"], stages["middle-23"], stages["middle-23"], stages["middle-24"], stages["middle-24"],
    stages["middle-25"], stages["middle-26"], stages["middle-27"], stages["middle-28"], stages["middle-29"], stages["middle-30"],
    stages["middle-31"], stages["middle-32"], stages["middle-33"], stages["middle-34"], stages["middle-35"], stages["middle-35"],
    stages["middle-36"], stages["middle-36"], stages["middle-37"], stages["middle-38"], stages["middle-39"], stages["middle-39"],
    stages["middle-40"], stages["middle-40"], stages["middle-41"], stages["middle-41"], stages["middle-42"], stages["middle-42"],
    stages["middle-43"], stages["middle-43"], stages["middle-44"], stages["middle-44"], stages["middle-45"], stages["middle-45"],
    stages["middle-46"], stages["middle-46"], stages["middle-47"], stages["middle-47"], stages["middle-48"], stages["middle-48"],
    stages["middle-49"], stages["middle-49"], stages["middle-50"], stages["middle-50"], stages["middle-51"], stages["middle-51"],
    stages["middle-52"], stages["middle-52"], stages["middle-53"], stages["middle-53"], stages["middle-54"], stages["middle-54"],
    stages["middle-55"], stages["middle-55"], stages["middle-56"], stages["middle-56"], stages["middle-57"], stages["middle-57"],
    stages["middle-58"], stages["middle-58"], stages["middle-59"], stages["middle-59"], stages["middle-60"], stages["middle-60"],
    stages["middle-61"], stages["middle-62"], stages["middle-63"], stages["middle-64"],
}

local heavy_pool: { StageDef } = {
    stages["heavy-1"], stages["heavy-1"], stages["heavy-2"], stages["heavy-2"], stages["heavy-3"], stages["heavy-3"],
    stages["heavy-4"], stages["heavy-4"], stages["heavy-5"], stages["heavy-5"], stages["heavy-6"], stages["heavy-6"],
    stages["heavy-7"], stages["heavy-7"], stages["heavy-8"], stages["heavy-8"], stages["heavy-9"], stages["heavy-9"],
    stages["heavy-10"], stages["heavy-10"], stages["heavy-11"], stages["heavy-11"], stages["heavy-12"], stages["heavy-12"],
    stages["heavy-13"], stages["heavy-13"], stages["heavy-14"], stages["heavy-14"], stages["heavy-15"], stages["heavy-16"],
    stages["heavy-17"], stages["heavy-18"], stages["heavy-19"], stages["heavy-19"], stages["heavy-20"], stages["heavy-20"],
    stages["heavy-21"], stages["heavy-22"], stages["heavy-23"], stages["heavy-24"], stages["heavy-25"], stages["heavy-25"],
    stages["heavy-26"], stages["heavy-26"], stages["heavy-27"], stages["heavy-27"], stages["heavy-28"], stages["heavy-28"],
    stages["heavy-29"], stages["heavy-29"], stages["heavy-30"], stages["heavy-30"], stages["heavy-31"], stages["heavy-31"],
    stages["heavy-32"], stages["heavy-32"], stages["heavy-33"], stages["heavy-33"], stages["heavy-34"], stages["heavy-34"],
}

local all_weighted: { StageDef } = {}
for _, pool in { light_pool, middle_pool, heavy_pool } do
    for _, s in pool do
        table.insert(all_weighted, s)
    end
end

local match_stages: { StageDef } = {
    stages["light-1"], stages["light-2"], stages["light-3"], stages["light-4"], stages["light-5"], stages["light-6"],
    stages["light-7"], stages["light-8"], stages["middle-1"], stages["middle-2"], stages["middle-3"], stages["middle-4"],
    stages["middle-5"], stages["middle-6"], stages["middle-7"], stages["middle-8"], stages["middle-9"], stages["middle-10"],
    stages["middle-11"], stages["middle-12"], stages["middle-13"], stages["middle-14"], stages["middle-15"], stages["middle-16"],
    stages["middle-17"], stages["middle-18"], stages["middle-19"], stages["middle-20"], stages["middle-21"], stages["middle-22"],
    stages["middle-23"], stages["middle-24"], stages["middle-25"], stages["middle-26"], stages["middle-27"], stages["middle-28"],
    stages["middle-29"], stages["middle-30"], stages["middle-31"], stages["middle-32"], stages["middle-33"], stages["middle-34"],
    stages["middle-35"], stages["middle-36"], stages["middle-37"], stages["middle-38"], stages["middle-39"], stages["middle-40"],
    stages["middle-41"], stages["middle-42"], stages["middle-43"], stages["middle-44"], stages["middle-45"], stages["middle-46"],
    stages["middle-47"], stages["middle-48"], stages["middle-49"], stages["middle-50"], stages["middle-51"], stages["middle-52"],
    stages["middle-53"], stages["middle-54"], stages["middle-55"], stages["middle-56"], stages["middle-57"], stages["middle-58"],
    stages["middle-59"], stages["middle-60"], stages["middle-61"], stages["middle-62"], stages["middle-63"], stages["middle-64"],
    stages["heavy-1"], stages["heavy-2"], stages["heavy-3"], stages["heavy-4"], stages["heavy-5"], stages["heavy-6"],
    stages["heavy-7"], stages["heavy-8"], stages["heavy-9"], stages["heavy-10"], stages["heavy-11"], stages["heavy-12"],
    stages["heavy-13"], stages["heavy-14"], stages["heavy-15"], stages["heavy-16"], stages["heavy-17"], stages["heavy-18"],
    stages["heavy-19"], stages["heavy-20"], stages["heavy-21"], stages["heavy-22"], stages["heavy-23"], stages["heavy-24"],
    stages["heavy-25"], stages["heavy-26"], stages["heavy-27"], stages["heavy-28"], stages["heavy-29"], stages["heavy-30"],
    stages["heavy-31"], stages["heavy-32"], stages["heavy-33"], stages["heavy-34"],
}

return {
    stages = all_weighted,
    first_round_stages = #light_pool,
    match_stages = match_stages,
    pools = { light_pool, middle_pool, heavy_pool },
}
