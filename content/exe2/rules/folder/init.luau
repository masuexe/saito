--!strict
-- EXE2 folder rules (`AE2E` `0x08023AD0`):
--   - 30 chips, base 5 copies per chip (`standard = 5, mega = 5, giga = 5`).
--   - Combined Navi cap: `mega` (Navi chips `194..=250, 265`) and `giga` (Gospel chips `261..=264`)
--     share the single GBA Navi limit `stats.mega_level` (`5` normally, `8` in Team Style & HubStyle)!
--   - `counts.giga` is also checked against `stats.giga_level` (`stats.mega_level` by default).
--   - Regular chip: ANY chip in the folder (including `mega`/`giga`) with `mb <= stats.regular_memory` is legal!

local COPIES: { [string]: number } = { standard = 5, mega = 5, giga = 5 }
local FOLDER_SIZE = 30

local function has(list: any, x: any): boolean
    return list ~= nil and table.find(list, x) ~= nil
end

local function name(c: Chip): string
    return c.id :: string
end

local function mb(c: Chip): number
    return c.mb or 0
end

local function in_pack(c: Chip): boolean
    return COPIES[c.class or ""] ~= nil
        and c.codes ~= nil
        and #c.codes > 0
        and has(c.flags, "library")
end

local function max_copies(c: Chip): number
    return COPIES[c.class or ""] or 0
end

type Counts = { mega: number, giga: number, copies: { [Chip]: number }, order: { Chip } }

local function count(chips: { { chip: Chip, code: string } }): Counts
    local counts: Counts = { mega = 0, giga = 0, copies = {}, order = {} }
    for _, e in chips do
        local c = e.chip
        if counts.copies[c] == nil then
            table.insert(counts.order, c)
        end
        counts.copies[c] = (counts.copies[c] or 0) + 1
        if c.class == "mega" then
            counts.mega += 1
        elseif c.class == "giga" then
            counts.giga += 1
        end
    end
    return counts
end

local function problems(stats: Navi, f: CheckedFolder): { SetupProblem }
    local out: { SetupProblem } = {}
    local function say(p: SetupProblem)
        table.insert(out, p)
    end
    local chips = f.chips
    if f.complete and #chips ~= FOLDER_SIZE then
        say({
            kind = "folder_size",
            used = #chips,
            limit = FOLDER_SIZE,
            text = string.format("the folder has %d chips; a folder is %d", #chips, FOLDER_SIZE),
        })
    end
    for i, e in chips do
        local c = e.chip
        if not in_pack(c) then
            say({
                kind = "chip_not_allowed",
                entry = i,
                chip = c,
                text = string.format("entry %d: %s is no chip a folder can hold", i - 1, name(c)),
            })
        end
        if not has(c.codes, e.code) then
            say({
                kind = "chip_code",
                entry = i,
                chip = c,
                code = e.code,
                text = string.format("entry %d: %s doesn't come in code %s", i - 1, name(c), e.code),
            })
        end
    end
    local counts = count(chips)
    for _, c in counts.order do
        local n, allowed = counts.copies[c], max_copies(c)
        if n > allowed and in_pack(c) then
            say({
                kind = "copies",
                chip = c,
                used = n,
                limit = allowed,
                text = string.format("%d copies of %s, past %d", n, name(c), allowed),
            })
        end
    end
    local navi_used = counts.mega + counts.giga
    if navi_used > stats.mega_level then
        say({
            kind = "mega",
            used = navi_used,
            limit = stats.mega_level,
            text = string.format("%d Navi chips, past the navi's %d", navi_used, stats.mega_level),
        })
    end
    if counts.giga > stats.giga_level then
        say({
            kind = "giga",
            used = counts.giga,
            limit = stats.giga_level,
            text = string.format("%d Giga chips, past the navi's %d", counts.giga, stats.giga_level),
        })
    end
    if f.regular ~= nil then
        local e = chips[f.regular]
        if e == nil then
            say({
                kind = "regular_entry",
                text = string.format("the Regular chip is entry %d, past the folder", f.regular - 1),
            })
        elseif mb(e.chip) > stats.regular_memory then
            say({
                kind = "regular_memory",
                entry = f.regular,
                chip = e.chip,
                used = mb(e.chip),
                limit = stats.regular_memory,
                text = string.format(
                    "the Regular chip %s is %d MB, past the navi's %d",
                    name(e.chip),
                    mb(e.chip),
                    stats.regular_memory
                ),
            })
        end
    end
    if f.tags ~= nil then
        say({ kind = "no_tags", text = "tag chips, but the game's folders have none" })
    end
    return out
end

local function build_view(stats: Navi, f: CheckedFolder): FolderView
    local counts = count(f.chips)
    local navi_used = counts.mega + counts.giga
    local full = #f.chips >= FOLDER_SIZE

    local function refusal(c: Chip): SetupProblem?
        local held = counts.copies[c] or 0
        if not in_pack(c) then
            return { kind = "chip_not_allowed", chip = c, text = string.format("%s is no chip a folder can hold", name(c)) }
        elseif full then
            return {
                kind = "folder_size",
                chip = c,
                used = #f.chips,
                limit = FOLDER_SIZE,
                text = string.format("the folder has its %d chips", FOLDER_SIZE),
            }
        elseif held >= max_copies(c) then
            return {
                kind = "copies",
                chip = c,
                used = held,
                limit = max_copies(c),
                text = string.format("%d copies of %s already, of %d", held, name(c), max_copies(c)),
            }
        elseif c.class == "mega" and navi_used >= stats.mega_level then
            return {
                kind = "mega",
                chip = c,
                used = navi_used,
                limit = stats.mega_level,
                text = string.format("%d Navi chips already, of the navi's %d", navi_used, stats.mega_level),
            }
        elseif c.class == "giga" then
            if navi_used >= stats.mega_level then
                return {
                    kind = "mega",
                    chip = c,
                    used = navi_used,
                    limit = stats.mega_level,
                    text = string.format("%d Navi chips already, of the navi's %d", navi_used, stats.mega_level),
                }
            elseif counts.giga >= stats.giga_level then
                return {
                    kind = "giga",
                    chip = c,
                    used = counts.giga,
                    limit = stats.giga_level,
                    text = string.format("%d Giga chips already, of the navi's %d", counts.giga, stats.giga_level),
                }
            end
        end
        return nil
    end

    local refused: { SetupProblem } = {}
    local offered: { Chip } = f.offered or {}
    for _, c in offered do
        local p = refusal(c)
        if p ~= nil then
            table.insert(refused, p)
        end
    end

    return {
        size = FOLDER_SIZE,
        chips = #f.chips,
        mega = { used = navi_used, limit = stats.mega_level },
        giga = { used = counts.giga, limit = stats.giga_level },
        dark = nil,
        regular_memory = stats.regular_memory,
        tag_memory = nil,
        refused = refused,
    }
end

return {
    check = function(side: number): { SetupProblem }?
        local f = battle.checked_folder()
        if f == nil or f.side ~= side then
            return nil
        end
        return problems(battle.navi(side), f)
    end,
    view = function(side: number): FolderView?
        local f = battle.checked_folder()
        if f == nil or f.side ~= side then
            return nil
        end
        return build_view(battle.navi(side), f)
    end,
    validate = function(side: number, problem: (p: SetupProblem) -> ())
        local setup = rules.setup_of(side)
        local chips: { { chip: Chip, code: string } } = {}
        local place: { [number]: number } = {}
        local entry: { [number]: number } = {}
        for i, e in setup.folder do
            local chip: Chip?, code: string? = e.chip, e.code
            if chip ~= nil and code ~= nil then
                table.insert(chips, { chip = chip, code = code })
                place[i - 1] = #chips
                entry[#chips] = i
            end
        end
        local regular: number? = nil
        if setup.regular_chip ~= nil then
            regular = place[setup.regular_chip]
            if regular == nil then
                problem({ kind = "regular_entry", field = "folder", text = "folder: the Regular chip isn't a chip of the folder" })
            end
        end
        local f: CheckedFolder = { side = side, chips = chips, regular = regular, tags = nil, complete = true }
        for _, p in problems(battle.navi(side), f) do
            p.field = "folder"
            p.text = "folder: " .. p.text
            if p.entry ~= nil then
                p.entry = entry[p.entry]
            end
            problem(p)
        end
    end,
}
