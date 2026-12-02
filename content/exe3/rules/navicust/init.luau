--!strict
-- EXE3 NaviCust compiler: compiles placed programs on the 5x5 grid into MegaMan's NaviStats,
-- enforces command-line / plus-part / adjacency / color-bar / style-color bug rules, and validates placement.

local api = require("./api")
local board = require("@self/board")
local programs = require("@self/programs")
local styles = require("./styles")

-- A6BE 0x0803B740 (`NaviCustInherentBugs`): programs 0x2F..0x32 that always add +1 to their own bug type
-- (cancelled by BugStop at 0x0803C392).
local INHERENT_BUGS: { [string]: boolean } = {
    bustrmax = true,
    gigfldr1 = true,
    hubbatc = true,
    darklcns = true,
}

-- A6BE 0x08039420 byte +0x00 (`b0`) & 0x0803B4C0: mutual-exclusion conflict groups. Placing any two programs
-- sharing the same non-zero group anywhere on the grid adds +1 bug per directed pair (e.g. Rush+Beat -> support
-- bug Lv 2 disabling both unless BugStop is installed; Block+Shield -> move bug; Set*+Set* -> stage panel bug).
local CONFLICT_GROUP: { [string]: number } = {
    sprarmor = 1,
    brakbust = 2,
    brakchrg = 3,
    setgreen = 4,
    setice = 4,
    setlava = 4,
    setsand = 4,
    setmetal = 4,
    setholy = 4,
    block = 5,
    shield = 5,
    reflect = 5,
    antidmg = 5,
    shdwshoe = 6,
    flotshoe = 6,
    press = 7,
    engychng = 8,
    alpha = 9,
    sneakrun = 10,
    oilbody = 11,
    fish = 11,
    battery = 11,
    jungle = 11,
    collect = 12,
    airshoes = 13,
    undersht = 14,
    fstgauge = 15,
    rush = 16,
    beat = 16,
    tango = 16,
    bustrmax = 17,
    hubbatc = 18,
    darklcns = 19,
}

local SIZE: number = board.SIZE
local COMMAND_LINE: number = board.COMMAND_LINE
local COLOR_BAR: number = board.COLOR_BAR
local BOARD: { string } = board.boards[1]

export type Work = { hp: number, bug_stop: boolean, support: string? }
type State = { bug_counts: { [string]: number } }
type Placed = { program: NaviCustProgram, color: string, x: number, y: number, rotation: number, compressed: boolean }

local function filled(rows: { string }, x: number, y: number): boolean
    return string.sub(rows[y + 1], x + 1, x + 1) == "#"
end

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

local function apply(stats: Navi, e: NaviCustEffect, work: Work)
    local k = e.kind
    local n = e.amount or 0
    if k == "super_armor" then
        stats.super_armor = true
    elseif k == "custom" then
        stats.custom_level = clamp_add(stats.custom_level, n, 10)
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
    elseif k == "fast_gauge" then
        stats.gauge = "fast"
    elseif k == "reg_up" then
        stats.regular_memory = clamp_add(stats.regular_memory, n, 50)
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
    elseif k == "bug_stop" then
        work.bug_stop = true
    elseif k == "rush" or k == "beat" or k == "tango" then
        -- Tracked in EXE3 rules.state so our Luau support hooks execute directly without requiring roles.kinds.support.
        work.support = k
        stats.rush, stats.beat, stats.tango, stats.support_bug = false, false, false, false
    elseif k == "hp" then
        work.hp += n
    elseif k == "set_stage" then
        stats.stage_panel = n
    elseif k == "brake_buster" then
        stats.brake_buster = true
    elseif k == "brake_charge" then
        stats.brake_charge = true
    elseif k == "weapon_level" then
        -- A6BE 0x0803CB5A: WeapLV+1 increments ability 0x0D and clamps to max 3.
        local cur: number = stats.weapon_level or 0
        stats.weapon_level = math.min(cur + n, 3)
    elseif k == "shadow_shoes" then
        stats.shadow_shoes = true
    elseif k == "dark_license" then
        stats.dark_license = true
    elseif k == "outside" then
        -- Non-battle effect
    else
        error(string.format("unknown EXE3 NaviCust effect kind %q", tostring(k)))
    end
end

local BUG_WORK: { [string]: (stats: Navi, level: number, work: Work) -> () } = {
    move = function(stats, level)
        stats.move_bug = ({ 0xFF, 0x10, 0x20 })[level]
    end,
    hp = function(stats, level)
        -- A6BE 0x0803C504..0x0803C526 & 0x080B4CA6: masks 0x1F / 0x0F / 0x07 -> 1 HP every 32 / 16 / 8 ticks.
        stats.hp_drain = ({ 32, 16, 8 })[level]
    end,
    custom = function(stats, level)
        -- A6BE 0x0803C52C..0x0803C54E & 0x08006C4A: masks 0x1F / 0x0F / 0x07 -> 1 HP every 32 / 16 / 8 ticks.
        stats.custom_drain = ({ 32, 16, 8 })[level]
    end,
    panel = function(stats, level)
        -- A6BE 0x0803C554..0x0803C576 (bug #4, Set* programs): writes NaviStat 0x17 = 0x13 (Lv1: own panels start
        -- Cracked) or 0x14 (Lv2/Lv3: own panels start Poison).
        stats.stage_panel = if level == 1 then 7 else 8
    end,
    gauge = function(stats, _level)
        -- A6BE 0x0803C57C..0x0803C59E (bug #5, FstGauge): all levels set NaviStat 0x18 = 2 (SlowGauge).
        stats.gauge = "slow"
    end,
    encounter = function(_stats, _level)
        -- A6BE 0x0803C5A4..0x0803C5C6 (bug #6, SneakRun/OilBody/Fish/Battery/Jungle): overworld encounter bug only.
    end,
    buster = function(stats, level)
        stats.buster_blanks = ({ 4, 8, 10 })[level]
    end,
    support = function(stats, _level)
        -- A6BE 0x0803C5FC..0x0803C61E (bug #8, Rush/Beat/Tango): clears NaviStat 0x1C = 0 (disables all supports).
        stats.rush, stats.beat, stats.tango, stats.support_bug = false, false, false, true
    end,
    weapon = function(stats, level)
        -- A6BE 0x0803C624..0x0803C646 (bug #9, BrakChrg/WeapLV+1): writes NaviStat 0x0C = 1/2/3 (RockCube/Bubble/Taunt).
        stats.weapon_bug = level
    end,
    result = function(_stats, _level)
        -- A6BE 0x0803C64C..0x0803C66E (bug #10, Collect): overworld battle-result bug only.
    end,
    auto_chip = function(stats, _level)
        -- A6BE 0x0803C674..0x0803C696 (bug #11, BustrMAX): all levels set NaviStat 0x1E = 1.
        stats.auto_chip = true
    end,
    panel_trail = function(stats, _level)
        -- A6BE 0x0803C69C..0x0803C6BE (bug #12, GigFldr1) & 0x080B0CBC -> 0x0800B758: sets NaviStat 0x1F = 1
        -- (panels stepped off become Poison, panel type 4).
        stats.panel_trail = 4
    end,
    hub = function(stats, _level, work)
        -- A6BE 0x0803C6C4..0x0803C710 (bug #13, HubBatc): halves base max HP (+ HP+ parts).
        stats.max_hp = bit32.band(math.max(bit32.rshift(stats.max_base_hp, 1), 1) + work.hp, 0xFFFF)
        stats.hp = math.min(stats.hp, stats.max_hp)
    end,
    custom_down = function(stats, _level)
        -- A6BE 0x0803C716..0x0803C750 (bug #14, DarkLcns): decrements NaviStat 0x13 (Custom -1).
        stats.custom_level = math.max(stats.custom_level - 1, 1)
    end,
}

local function compile(side: number)
    local setup = rules.setup_of(side)
    local parts = setup.navicust_programs :: { Placed }
    local style_type: string = setup.style_type or "normal"
    local stats = battle.navi(side)
    if stats.navi.forms == nil then
        return
    end
    local function at(grid: { [number]: number }, x: number, y: number): number?
        return grid[y * SIZE + x]
    end
    local grid: { [number]: number } = {}
    for i, p in parts do
        for _, c in cells(shape(p.program, p.rotation, p.compressed), p.x, p.y) do
            grid[c[2] * SIZE + c[1]] = i
        end
    end

    local counts: { [string]: number } = {}
    local function count(bug: string?, n: number?)
        if bug ~= nil then
            counts[bug] = (counts[bug] or 0) + (n or 1)
        end
    end

    -- A6BE 0x0803B4C0: mutual-exclusion conflict groups (`b0 != 0`, e.g. multiple supports Rush/Beat/Tango,
    -- multiple B+Left guards, multiple Set* stage setters, ShdwShoe+FlotShoe, or duplicate non-stackable abilities).
    for i, p in parts do
        local gi = CONFLICT_GROUP[p.program.id or ""]
        if gi ~= nil then
            for j, q in parts do
                if j ~= i and CONFLICT_GROUP[q.program.id or ""] == gi then
                    count(q.program.bug)
                end
            end
        end
    end

    -- A6BE 0x0803B514: scan Command Line left-to-right (x = 0..4), deduplicating by placed slot.
    local line_programs: { [number]: number } = {}
    local line_plus: { [number]: number } = {}
    local on_line: { [number]: boolean } = {}
    for x = 0, SIZE - 1 do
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

    -- Same-color adjacency bug check.
    for i, p in parts do
        local met: { number } = {}
        local s = shape(p.program, p.rotation, p.compressed)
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

    -- Inherent self-bugs (A6BE 0x0803B740): BustrMAX (0x2F -> auto_chip), GigFldr1 (0x30 -> panel_trail),
    -- HubBatc (0x31 -> hub HP halve), and DarkLcns (0x32 -> custom_down). All four enter `counts` so
    -- BugStop (0x0803C392) cancels them cleanly. Style color mismatches are handled as ModTools Error Codes
    -- in `validate`, not as regular NaviCust bugs.
    for _, p in parts do
        if INHERENT_BUGS[p.program.id or ""] then
            count(p.program.bug)
        end
    end

    -- 4-color bar check.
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

    local work: Work = { hp = 0, bug_stop = false, support = nil }
    local function run_program(def: NaviCustProgram)
        for _, e in def.effects or {} do
            apply(stats, e, work)
        end
    end

    -- A6BE 0x0803B514 / 0x0803C754: runs Command Line left-to-right (x = 0..4), deduplicating by placed slot
    -- (`on_line`), so the rightmost single-slot program (support / back_special / set_stage) writes last and wins.
    for x = 0, SIZE - 1 do
        local i = line_programs[x]
        if i ~= nil then
            run_program(parts[i].program)
        end
    end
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
    stats.hp = stats.max_hp

    if work.bug_stop then
        counts = {}
    else
        for _, bug in programs.BUGS do
            local level = math.min(counts[bug] or 0, 3)
            if level > 0 then
                BUG_WORK[bug](stats, level, work)
            end
        end
    end

    local kept = (rules.state() :: State).bug_counts
    for _, bug in programs.BUGS do
        kept[bug] = math.min(counts[bug] or 0, 0xFF)
    end

    -- ModTools EX Code: applied after BugStop so EX side-effect bugs (`custom_1`, `custom_2`, `poison_trail`)
    -- cannot be suppressed by BugStop.
    local ex = setup.navicust_ex_code :: NaviCustExCode?
    if ex ~= nil then
        local ex_work: Work = { hp = 0, bug_stop = false, support = nil }
        for _, e in ex.effects or {} do
            apply(stats, e, ex_work)
        end
        if ex_work.hp ~= 0 then
            stats.max_hp = bit32.band(stats.max_hp + ex_work.hp, 0xFFFF)
            stats.hp = stats.max_hp
        end
        local eb = ex.ex_bug
        if eb == "custom_1" then
            stats.custom_level = math.max(stats.custom_level - 1, 1)
        elseif eb == "custom_2" then
            stats.custom_level = math.max(stats.custom_level - 2, 1)
        elseif eb == "poison_trail" then
            stats.panel_trail = 4
        end
    end

    local st = api.state(side)
    local has_support_bug = stats.support_bug
    st.rush_armed = (not has_support_bug) and (work.support == "rush")
    st.beat_armed = (not has_support_bug) and (work.support == "beat")
    st.tango_armed = (not has_support_bug) and (work.support == "tango")
end

local STAGE_PANEL_NAME: { [number]: PanelType } = {
    [1] = "grass",
    [2] = "ice",
    [3] = "lava",
    [4] = "sand",
    [5] = "metal",
    [6] = "holy",
    [7] = "cracked",
    [8] = "poison",
}

local OWN_SIDE_STAGE: { [number]: boolean } = {
    [6] = true, -- SetHoly (0x19)
    [7] = true, -- Panel bug Lv1 (0x13: own side cracked)
    [8] = true, -- Panel bug Lv2/Lv3 (0x14: own side poison)
}

-- Applies SetGreen / SetIce / SetLava / SetSand / SetMetal / SetHoly or Panel Bug (0x13/0x14) at round start
-- (A6BE 0x08006C62..0x08006D04 & 0x0800B7AA):
--   - SetHoly (0x19) and Panel Bug (0x13/0x14) only affect the owner's side (mode 0x1).
--   - SetGreen..SetMetal affect the whole field (mode 0x3) UNLESS both sides have a stage setter / panel bug,
--     in which case `0x08006C96..0x08006CA0` clears bit 1 on both sides so each only affects its own area.
--   - `0x0800B7B8` (`cmp r3, #2`) only converts `normal` panels; pre-existing special/cracked/hole panels are preserved.
local function round_start(side: number)
    local stats = battle.navi(side)
    local sp: number = stats.stage_panel or 0
    local kind: PanelType? = STAGE_PANEL_NAME[sp]
    if kind == nil then
        return
    end
    local opp_sp: number = battle.navi(bit32.bxor(side, 1)).stage_panel or 0
    local own_only = (OWN_SIDE_STAGE[sp] == true) or (STAGE_PANEL_NAME[opp_sp] ~= nil)
    for y = 1, 3 do
        for x = 1, 6 do
            local p = field.panel(x, y)
            if p and p.kind == "normal" then
                if (not own_only) or p.alliance == side then
                    field.set_type(x, y, kind)
                end
            end
        end
    end
end

local function validate(side: number, problem: (p: SetupProblem) -> ())
    local setup = rules.setup_of(side)
    local parts = setup.navicust_programs :: { Placed }
    local ex = setup.navicust_ex_code :: NaviCustExCode?
    if battle.navi(side).navi.forms == nil then
        if #parts > 0 then
            problem({
                kind = "not_taken",
                field = "navicust_programs",
                text = "a NaviCust, but only MegaMan compiles NaviCust programs",
            })
        end
        if ex ~= nil then
            problem({
                kind = "not_taken",
                field = "navicust_ex_code",
                text = "a ModTools EX code, but only MegaMan compiles NaviCust",
            })
        end
        return
    end
    local style_type: string = setup.style_type or "normal"
    local bypass_limit: number = board.ERROR_BYPASS_LIMIT or 1
    local off_color: { number } = {}
    local grid: { [number]: number } = {}
    for i, p in parts do
        local def = p.program
        local what = string.format("navicust program %d (%s)", i, battle.name(def))
        if table.find(def.colors, p.color) == nil then
            problem({ kind = "invalid", field = "navicust_programs", entry = i, text = string.format("%s: invalid color %s", what, p.color) })
        elseif not styles.allowed_color(style_type, p.color) then
            table.insert(off_color, i)
        end
        if p.rotation > 3 then
            problem({
                kind = "range",
                field = "navicust_programs",
                entry = i,
                value = p.rotation,
                least = 0,
                most = 3,
                text = string.format("%s: rotation %d out of 0..3", what, p.rotation),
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
                    text = string.format("%s overlaps program %d", what, grid[at]),
                })
                break
            end
            grid[at] = i
        end
    end
    if #off_color > bypass_limit then
        for _, idx in off_color do
            problem({
                kind = "color_bypass_limit",
                field = "navicust_programs",
                entry = idx,
                used = #off_color,
                limit = bypass_limit,
                text = string.format("%d off-color NaviCust programs for %s style, ModTools limit %d", #off_color, style_type, bypass_limit),
            })
        end
        if ex ~= nil then
            problem({
                kind = "mod_tools_conflict",
                field = "navicust_ex_code",
                text = "EX code cannot be combined with off-color NaviCust programs",
            })
        end
    elseif #off_color > 0 and ex ~= nil then
        for _, idx in off_color do
            problem({
                kind = "mod_tools_conflict",
                field = "navicust_programs",
                entry = idx,
                text = "off-color NaviCust program conflicts with active ModTools EX code",
            })
        end
        problem({
            kind = "mod_tools_conflict",
            field = "navicust_ex_code",
            text = "EX code cannot be combined with an off-color NaviCust program",
        })
    end
end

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
    reg_up = true,
    outside = true,
}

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
    local kept = (rules.state_of(side) :: State).bug_counts
    local on_line: { [number]: boolean } = {}
    local at_work: { [number]: boolean } = {}
    local last_support: number? = nil
    local last_stage: number? = nil
    local last_back_special: number? = nil
    for x = 0, SIZE - 1 do
        local i = grid[COMMAND_LINE * SIZE + x]
        if i ~= nil and not on_line[i] then
            on_line[i] = true
            at_work[i] = true
            for _, e in parts[i].program.effects or {} do
                if e.kind == "rush" or e.kind == "beat" or e.kind == "tango" then
                    last_support = i
                elseif e.kind == "set_stage" then
                    last_stage = i
                elseif e.kind == "back_special" then
                    last_back_special = i
                end
            end
        end
    end
    local support_disabled = (kept.support or 0) > 0
    local stage_overridden = (kept.panel or 0) > 0
    local gauge_overridden = (kept.gauge or 0) > 0
    for i, p in parts do
        if at_work[i] or (not on_line[i] and p.program.plus) then
            local show = false
            for _, e in p.program.effects or {} do
                if e.kind == "rush" or e.kind == "beat" or e.kind == "tango" then
                    if (not support_disabled) and last_support == i then
                        show = true
                        break
                    end
                elseif e.kind == "set_stage" then
                    if (not stage_overridden) and last_stage == i then
                        show = true
                        break
                    end
                elseif e.kind == "back_special" then
                    if last_back_special == i then
                        show = true
                        break
                    end
                elseif e.kind == "fast_gauge" then
                    if not gauge_overridden then
                        show = true
                        break
                    end
                elseif not NUMBERS[e.kind] then
                    show = true
                    break
                end
            end
            if show then
                local source: SetupSource = { entry = p.program }
                table.insert(out.abilities, source)
            end
        end
    end
    for _, bug in programs.BUGS do
        local level = math.min(kept[bug], 3)
        if level > 0 then
            local brought: SetupBug = { name = bug, level = level }
            table.insert(out.bugs, brought)
        end
    end
    local ex = rules.setup_of(side).navicust_ex_code :: NaviCustExCode?
    if ex ~= nil then
        for _, e in ex.effects or {} do
            if e.kind == "outside" or not NUMBERS[e.kind] then
                local source: SetupSource = { entry = ex }
                table.insert(out.abilities, source)
                break
            end
        end
        if ex.ex_bug ~= nil then
            local brought: SetupBug = { name = "ex_" .. ex.ex_bug, level = 1 }
            table.insert(out.bugs, brought)
        end
    end
end

return {
    run = compile,
    round_start = round_start,
    validate = validate,
    overview = overview,
    state = {
        bug_counts = {
            move = "u8",
            hp = "u8",
            custom = "u8",
            panel = "u8",
            gauge = "u8",
            encounter = "u8",
            buster = "u8",
            support = "u8",
            weapon = "u8",
            result = "u8",
            auto_chip = "u8",
            panel_trail = "u8",
            hub = "u8",
            custom_down = "u8",
        },
    } :: StateSchema,
}
