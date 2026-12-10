--!strict
-- EXE4's NaviCust (docs/design/exe4-map.md §8): as the round is set up (`round_setup`, after the save's part and
-- before anything reads the stats), a player's NaviCust (the setup's `navicust_programs`: the programs placed on its
-- grid) is compiled into MegaMan's stats, as the PET's reload does (0x08035130). EXE4's own routines, which EXE5's
-- and EXE6's (@exelib/navicust/compile) grew from and differ from in most steps: the neighbors met by the shapes
-- uncompressed, a program on the line skipped by its part (not an exclusive group), the colors bringing two bugs, the
-- bugs run twice around the patch cards, BugStop's dropped counts, the HP left as it was. Its board and command line
-- are ./board's.
--
-- 1. The analysis (0x08047344): the bugs counted by the bug each program brings: a plus part on the command line
--    (0x080473D4, the line right to left, each program at its rightmost cell); a program off it (0x08047458); for each
--    program, each other one beside it (its shape, uncompressed whether or not it is compressed, moved a cell left,
--    right, up or down, meeting another on the grid: 0x080474CC) of its color (0x0804753C); HubBatc, once more
--    (0x08047614); more than four colors (0x08047644: five bring `move` and `custom` once, more twice).
-- 2. The stats reset (0x08036CC0: the navi's fresh stats keeping the mood, +0x20, +0x29 and the light/dark value):
--    the setup's are already that.
-- 3. The programs' effects (0x08041974): the programs on the command line, right to left, one in a part (program and
--    color) already run to the right skipped; the plus parts off it, in the list's order; on it, left to right. The
--    HP programs add up, and the maximum is the base and them (0x08042FD0).
-- 4. The bugs (0x08042A94): unless BugStop (+0x1D) is on, which drops the counts instead (0x080477DC), each bug at its
--    count's level, 1 to 3 (0x08047694), by the table 0x08042B18.
-- 5. The patch cards (0x08041E50, then each card from the last slot to the first: 0x08041E6A), which raise the stats,
--    the HP programs' sum (the maximum again with it) and the bugs' counts, or clear one (../patch_cards).
-- 6. The bugs again, all of them, whatever BugStop (0x08042A58).
--
-- The PET leaves the HP (+0x30) as it was, the save's: the HP programs raise the maximum alone.

local board = require("@self/board")
local patch_cards = require("./patch_cards")
local programs = require("@self/programs")

-- HubBatc (program 23), which bugs itself.
local HUBBATC = "hubbatc"

local SIZE: number = board.SIZE
local COMMAND_LINE: number = board.COMMAND_LINE
local COLOR_BAR: number = board.COLOR_BAR
local BOARD: { string } = board.boards[1]

-- What a program's handler and a bug's routine work on besides the stats: the HP programs' sum, BugStop.
export type Work = { hp: number, bug_stop: boolean }

-- What a side keeps of its NaviCust through the round: its bugs' counts by kind as the compile left them (the battle's
-- copy, 0x0203F6E0, side 1's 0x0203F6F0), which a hit's bug code 0xFF raises (`raise_bug`).
type State = { bug_counts: { [string]: number }, start_charge_shot: Weapon? }

local function filled(rows: { string }, x: number, y: number): boolean
    return string.sub(rows[y + 1], x + 1, x + 1) == "#"
end

-- A placed program's shape (compressed or not), turned `rotation` quarters clockwise (0x08047006's four ways): its
-- cells by row, on the engine's grid's size.
local function shape(def: NaviCustProgram, rotation: number, compressed: boolean): { { boolean } }
    local rows = if compressed and def.compressed ~= nil then def.compressed else def.shape
    local out: { { boolean } } = {}
    for y = 0, SIZE - 1 do
        out[y] = {}
        for x = 0, SIZE - 1 do
            out[y][x] = false
        end
    end
    local n = SIZE - 1
    for y = 0, n do
        for x = 0, n do
            if filled(rows, x, y) then
                local r = rotation % 4
                if r == 0 then
                    out[y][x] = true
                elseif r == 1 then
                    out[x][n - y] = true
                elseif r == 2 then
                    out[n - y][n - x] = true
                else
                    out[n - x][y] = true
                end
            end
        end
    end
    return out
end

-- The grid cells a shape covers with its center at (x, y), on the board: { x, y } each.
local function cells(s: { { boolean } }, x: number, y: number): { { number } }
    local center = SIZE // 2
    local out: { { number } } = {}
    for j = 0, SIZE - 1 do
        for i = 0, SIZE - 1 do
            if s[j][i] then
                local cx, cy = x - center + i, y - center + j
                if cx >= 0 and cx < SIZE and cy >= 0 and cy < SIZE and string.sub(BOARD[cy + 1], cx + 1, cx + 1) == "o" then
                    table.insert(out, { cx, cy })
                end
            end
        end
    end
    return out
end

local function clamp_add(v: number, n: number, most: number): number
    return math.min(v + n, most)
end

-- A program's handler (0x08041A50's).
local function apply(stats: Navi, e: NaviCustEffect, work: Work)
    local k = e.kind
    local n = e.amount or 0
    if k == "super_armor" then
        stats.super_armor = true
    elseif k == "custom" then
        stats.custom_level = clamp_add(stats.custom_level, n, 8)
    elseif k == "mega_folder" then
        stats.mega_level = clamp_add(stats.mega_level, n, 10)
    elseif k == "giga_folder" then
        stats.giga_level = clamp_add(stats.giga_level, n, 10)
    elseif k == "first_barrier" then
        stats.first_barrier = e.barrier
    elseif k == "back_special" then
        stats.back_special_weapon = e.weapon
    elseif k == "float_shoes" then
        stats.float_shoes = true
    elseif k == "air_shoes" then
        stats.air_shoes = true
    elseif k == "undershirt" then
        stats.undershirt = true
    elseif k == "attack" then
        stats.attack = clamp_add(stats.attack, n, 4)
    elseif k == "rapid" then
        stats.rapid = clamp_add(stats.rapid, n, 4)
    elseif k == "charge" then
        stats.charge = clamp_add(stats.charge, n, 4)
    elseif k == "attack_max" then
        stats.attack = 4
    elseif k == "rapid_max" then
        stats.rapid = 4
    elseif k == "charge_max" then
        stats.charge = 4
    elseif k == "weapon_level" then
        stats.weapon_level = clamp_add(stats.weapon_level, n, 2)
    elseif k == "bug_stop" then
        work.bug_stop = true
    elseif k == "rush" or k == "beat" or k == "tango" then
        -- (+0x18 holds one: the last placed.)
        stats.rush, stats.beat, stats.tango, stats.support_bug = k == "rush", k == "beat", k == "tango", false
    elseif k == "hp" then
        work.hp += n
    elseif k == "outside" then
        -- (A stat no netbattle reads.)
    else
        error(string.format("NaviCust effect %q is no kind of EXE4's", tostring(k)))
    end
end

-- The weapon bug's charged shots by its level (+0x0A = 0x1F, 0x20, 0x21: the rock cube, the bubble, the taunt).
local bug_shots = require("../navis/megaman/weapons/bug_shots")
local taunt = require("../navis/megaman/weapons/taunt").weapon
local BUG_WEAPONS: { Weapon } = { bug_shots.rock_cube, bug_shots.bubble, taunt }

-- Each bug at its level, 1 to 3 (0x08042B18's routines).
local BUG_WORK: { [string]: (stats: Navi, level: number, work: Work) -> () } = {
    move = function(stats, level)
        stats.move_bug = ({ 0xFF, 0x10, 0x20 })[level]
    end,
    hp = function(stats, level)
        stats.hp_drain = ({ 10, 6, 3 })[level]
    end,
    custom = function(stats, level)
        stats.custom_drain = ({ 6, 4, 3 })[level]
    end,
    panel = function(stats, level)
        stats.panel_trail = ({ 3, 1, 4 })[level]
    end,
    encounter = function(stats, _level)
        stats.encounter_bug = true
    end,
    buster = function(stats, level)
        stats.buster_blanks = ({ 4, 8, 10 })[level]
    end,
    support = function(stats, _level)
        stats.rush, stats.beat, stats.tango, stats.support_bug = false, false, false, true
    end,
    weapon = function(stats, level)
        stats.charge_shot_weapon = BUG_WEAPONS[level]
    end,
    result = function(stats, _level)
        stats.result_bug = true
    end,
    hub = function(stats, _level, work)
        stats.max_hp = bit32.band(math.max(bit32.rshift(stats.max_base_hp, 1), 1) + work.hp, 0xFFFF)
    end,
}

-- The setup's programs as placed parts.
type Placed = { program: NaviCustProgram, color: string, x: number, y: number, rotation: number, compressed: boolean }

-- `side`'s NaviCust compiled into its stats, and its patch cards applied, if its navi is MegaMan (the navi that changes
-- form: the PET compiles its own navi's).
local function compile(side: number)
    local parts = rules.setup_of(side).navicust_programs :: { Placed }
    local stats = battle.navi(side)
    if stats.navi.forms == nil then
        return
    end
    local function at(grid: { [number]: number }, x: number, y: number): number?
        return grid[y * SIZE + x]
    end
    -- The grid (the save's 0x4540, which placing a program writes): each cell the program on it, by its place in the
    -- list; the shapes as placed, compressed or not.
    local grid: { [number]: number } = {}
    for i, p in parts do
        for _, c in cells(shape(p.program, p.rotation, p.compressed), p.x, p.y) do
            grid[c[2] * SIZE + c[1]] = i
        end
    end

    -- 1. The bugs counted (0x08047344), by the bug each brings.
    local counts: { [string]: number } = {}
    local function count(bug: string?, n: number?)
        if bug ~= nil then
            counts[bug] = (counts[bug] or 0) + (n or 1)
        end
    end
    -- The command line, right to left (0x080473D4): each program on it once, at its rightmost cell; a plus part is
    -- bugged there (and works).
    local line_programs: { [number]: number } = {}
    local line_plus: { [number]: number } = {}
    local on_line: { [number]: boolean } = {}
    for x = SIZE - 1, 0, -1 do
        local i = at(grid, x, COMMAND_LINE)
        if i ~= nil and not on_line[i] then
            on_line[i] = true
            local def = parts[i].program
            if def.plus then
                count(def.bug)
                line_plus[x] = i
            else
                line_programs[x] = i
            end
        end
    end
    -- Off the command line (0x08047458): a program is bugged there (and doesn't work); a plus part works.
    local off_plus: { [number]: boolean } = {}
    for i, p in parts do
        if not on_line[i] then
            if p.program.plus then
                off_plus[i] = true
            else
                count(p.program.bug)
            end
        end
    end
    -- Beside one of its color (0x080474CC): for each program, the programs its uncompressed shape moved a cell meets,
    -- each once; one of the same color counts for its own bug (0x0804753C).
    for i, p in parts do
        local met: { number } = {}
        local s = shape(p.program, p.rotation, false)
        for _, d in { { -1, 0 }, { 1, 0 }, { 0, -1 }, { 0, 1 } } do
            for _, c in cells(s, p.x + d[1], p.y + d[2]) do
                local q = at(grid, c[1], c[2])
                if q ~= nil and q ~= i and table.find(met, q) == nil then
                    table.insert(met, q)
                end
            end
        end
        for _, q in met do
            if parts[q].color == p.color then
                count(parts[q].program.bug)
            end
        end
    end
    -- HubBatc counts its own bug once more (0x08047614: part ids 0x5C to 0x5F, program 23).
    for _, p in parts do
        if p.program.id == HUBBATC then
            count(p.program.bug)
        end
    end
    -- The colors (0x08047644: the game state's +0x14, the color bar's count): one past the bar's slots brings `move`
    -- and `custom` once, more twice.
    local colors: { string } = {}
    for _, p in parts do
        if table.find(colors, p.color) == nil then
            table.insert(colors, p.color)
        end
    end
    if #colors == COLOR_BAR + 1 then
        count("move")
        count("custom")
    elseif #colors > COLOR_BAR + 1 then
        count("move", 2)
        count("custom", 2)
    end

    -- 3. The programs' effects (0x08041974).
    local work: Work = { hp = 0, bug_stop = false }
    local function run_program(def: NaviCustProgram)
        for _, e in def.effects or {} do
            apply(stats, e, work)
        end
    end
    -- The programs on the command line, right to left: a part (program and color) already run to its right isn't.
    local ran: { string } = {}
    for x = SIZE - 1, 0, -1 do
        local i = line_programs[x]
        if i ~= nil then
            local p = parts[i]
            local part = (p.program.id :: string) .. "/" .. p.color
            if table.find(ran, part) == nil then
                table.insert(ran, part)
                run_program(p.program)
            end
        end
    end
    -- The plus parts off it, in the list's order; on it, left to right.
    for i, p in parts do
        if off_plus[i] then
            run_program(p.program)
        end
    end
    for x = 0, SIZE - 1 do
        local i = line_plus[x]
        if i ~= nil then
            run_program(parts[i].program)
        end
    end
    stats.max_hp = bit32.band(stats.max_base_hp + work.hp, 0xFFFF)

    -- 4. The bugs, unless BugStop drops their counts (0x08042A94).
    local function bugs()
        for _, bug in programs.BUGS do
            local level = math.min(counts[bug] or 0, 3)
            if level > 0 then
                BUG_WORK[bug](stats, level, work)
            end
        end
    end
    if work.bug_stop then
        counts = {}
    else
        bugs()
    end

    -- 5. The patch cards, then 6. the bugs again.
    patch_cards.run(side, stats, work, {
        add = function(bug: string, n: number)
            count(bug, n)
        end,
        clear = function(bug: string)
            counts[bug] = nil
        end,
    })
    bugs()
    local kept = (rules.state() :: State).bug_counts
    for _, bug in programs.BUGS do
        kept[bug] = math.min(counts[bug] or 0, 0xFF)
    end
end

-- `round_setup`: the round's stats for side `side`: its NaviCust compiled (MegaMan's alone), then the battle's start
-- copy of them (0x0203BCC0 + 0x40 a side, written with the battle's at its init, 0x080087A8): of it the charged shot,
-- which BugFix's fix reads again (`fix_bugs`).
local function run(side: number)
    compile(side)
    local state = rules.state() :: State
    state.start_charge_shot = battle.navi(side).charge_shot_weapon
end

-- 0x0804770C, then 0x08042AE0: side `side`'s bug `bug` one count more, and every bug of the side's at its count's level
-- (1 to 3) again, on the battle's stats. (Their routines for the battle write its stats, but HubBatc's, which writes
-- the game state's maximum HP, which no battle reads.)
local function raise_bug(side: number, bug: string)
    local kept = (rules.state() :: State).bug_counts
    kept[bug] = int.u8(kept[bug] + 1)
    local stats = battle.navi(side)
    local work: Work = { hp = 0, bug_stop = false }
    for _, b in programs.BUGS do
        local level = math.min(kept[b], 3)
        if level > 0 and b ~= "hub" then
            BUG_WORK[b](stats, level, work)
        end
    end
end

-- 0x080E641E: BugFix's fix (EXE4's own, chips/bugfix) of side `side`'s stats: no move bug (+0x0D), no buster blanks
-- (+0x08), no HP or custom drain (+0x0E, +0x0F), no panel trail (+0x1B = 0xFF: a patch card's goes too), and the
-- charged shot the battle started with (+0x0A from the start copy, 0x0800D81E: a NaviCust weapon bug stays; what came
-- later, a raised bug's or DrkCanon's taunt, goes); then the navi's weapons are reloaded (0x0800BD48, which the
-- engine's intake does each tick). The bugs' counts stay: the next raised bug runs them all again (`raise_bug`).
local function fix_bugs(side: number)
    local s = battle.navi(side)
    s.move_bug = 0
    s.buster_blanks = 0
    s.hp_drain = 0
    s.custom_drain = 0
    s.panel_trail = 0xFF
    s.charge_shot_weapon = (rules.state_of(side) :: State).start_charge_shot
end

-- `validate`'s part: each program in one of its colors, turned 0 to 3 quarters, every cell it covers on the board, over
-- no other.
local function validate(side: number, problem: (p: SetupProblem) -> ())
    local parts = rules.setup_of(side).navicust_programs :: { Placed }
    if #parts > 0 and battle.navi(side).navi.forms == nil then
        problem({
            kind = "not_taken",
            field = "navicust_programs",
            text = "a NaviCust, but the navi's stats aren't a NaviCust's (only MegaMan's compiles)",
        })
        return
    end
    local grid: { [number]: number } = {}
    for i, p in parts do
        local def = p.program
        local what = string.format("navicust program %d (%s)", i, battle.name(def))
        if table.find(def.colors, p.color) == nil then
            problem({ kind = "invalid", field = "navicust_programs", entry = i, text = string.format("%s: a color it doesn't come in", what) })
        end
        if p.rotation > 3 then
            problem({
                kind = "range",
                field = "navicust_programs",
                entry = i,
                value = p.rotation,
                least = 0,
                most = 3,
                text = string.format("%s: turned %d quarters (0 to 3)", what, p.rotation),
            })
        end
        local s = shape(def, p.rotation, p.compressed)
        local center = SIZE // 2
        local covered = 0
        for j = 0, SIZE - 1 do
            for k = 0, SIZE - 1 do
                if s[j][k] then
                    covered += 1
                end
            end
        end
        local on = cells(s, p.x, p.y)
        if #on ~= covered then
            problem({
                kind = "off_board",
                field = "navicust_programs",
                entry = i,
                text = string.format("%s at (%d, %d): off the board", what, p.x - center + 2, p.y - center + 2),
            })
        end
        for _, c in on do
            local at = c[2] * SIZE + c[1]
            if grid[at] ~= nil then
                problem({
                    kind = "overlap",
                    field = "navicust_programs",
                    entry = i,
                    other = grid[at],
                    text = string.format("%s is over program %d", what, grid[at]),
                })
                break
            end
            grid[at] = i
        end
    end
end

-- The bytes of the navi's stats that hold a kind of bug, and the values that are one (0x08043070, 0x0804304C).
local MOVE_BUGS, HP_DRAINS, CUSTOM_DRAINS = { 0x20, 0x10, 0xFF }, { 0x0A, 6, 3 }, { 6, 4, 3 }
local PANEL_BUGS, BLANKS = { 3, 4 }, { 4, 8, 0x0A }

-- 0x08043014: how many kinds of bug side `side`'s navi has, of EXE4's nine (the move, HP and custom drains, the
-- panel trail, the encounter, the buster's blanks, the support, the charged weapon, the result), each by its byte's
-- value (Static's spread reads it).
local function bug_kinds(side: number): number
    local s = battle.navi(side)
    local function of(v: number, values: { number }): boolean
        return table.find(values, v) ~= nil
    end
    local charged = s.charge_shot_weapon
    local kinds = {
        of(s.move_bug, MOVE_BUGS),
        of(s.hp_drain, HP_DRAINS),
        of(s.custom_drain, CUSTOM_DRAINS),
        of(s.panel_trail, PANEL_BUGS),
        s.encounter_bug,
        of(s.buster_blanks, BLANKS),
        s.support_bug,
        charged ~= nil and table.find(BUG_WEAPONS, charged) ~= nil,
        s.result_bug,
    }
    local n = 0
    for _, k in kinds do
        if k then
            n += 1
        end
    end
    return n
end

-- The kinds of effect that change a number a tool shows beside the navi's others, and those no netbattle reads: a
-- program with any other kind of effect gives the navi an ability.
local NUMBERS: { [string]: boolean } = {
    hp = true,
    attack = true,
    rapid = true,
    charge = true,
    attack_max = true,
    rapid_max = true,
    charge_max = true,
    custom = true,
    mega_folder = true,
    giga_folder = true,
    outside = true,
}

-- `overview`'s part, into `out`: the programs at work that give the navi an ability, and the navi's bugs. A program is
-- at work as the compile's step 3 runs it: on the command line, the rightmost of its part (program and color); a plus
-- part, anywhere. The bugs are the side's counts as the compile left them, the patch cards' with them, each at its
-- count's level, 1 to 3.
local function overview(side: number, out: SetupOverview)
    if battle.navi(side).navi.forms == nil then
        return
    end
    local parts = rules.setup_of(side).navicust_programs :: { Placed }
    local grid: { [number]: number } = {}
    for i, p in parts do
        for _, c in cells(shape(p.program, p.rotation, p.compressed), p.x, p.y) do
            grid[c[2] * SIZE + c[1]] = i
        end
    end
    local on_line: { [number]: boolean } = {}
    local at_work: { [number]: boolean } = {}
    local ran: { string } = {}
    for x = SIZE - 1, 0, -1 do
        local i = grid[COMMAND_LINE * SIZE + x]
        if i ~= nil and not on_line[i] then
            on_line[i] = true
            local p = parts[i]
            local part = (p.program.id :: string) .. "/" .. p.color
            if p.program.plus then
                at_work[i] = true
            elseif table.find(ran, part) == nil then
                table.insert(ran, part)
                at_work[i] = true
            end
        end
    end
    for i, p in parts do
        if (at_work[i] or (not on_line[i] and p.program.plus)) then
            local added = false
            for _, e in p.program.effects or {} do
                if e.kind == "back_special" then
                    out.back_special = { entry = p.program }
                end
                if not added and not NUMBERS[e.kind] then
                    local source: SetupSource = { entry = p.program }
                    table.insert(out.abilities, source)
                    added = true
                end
            end
        end
    end
    local kept = (rules.state_of(side) :: State).bug_counts
    for _, bug in programs.BUGS do
        local level = math.min(kept[bug], 3)
        if level > 0 then
            local brought: SetupBug = { name = bug, level = level }
            table.insert(out.bugs, brought)
        end
    end
end

return {
    run = run,
    validate = validate,
    overview = overview,
    raise_bug = raise_bug,
    fix_bugs = fix_bugs,
    -- The side's state (./init.luau gathers it).
    state = {
        bug_counts = {
            move = "u8",
            hp = "u8",
            custom = "u8",
            panel = "u8",
            encounter = "u8",
            buster = "u8",
            support = "u8",
            weapon = "u8",
            result = "u8",
            hub = "u8",
        },
        start_charge_shot = "weapon",
    } :: StateSchema,
    bug_kinds = bug_kinds,
}
