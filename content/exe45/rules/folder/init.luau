--!strict
-- EXE4.5 folder rules (`BR4J` FolderCanPlace 0x0803EEE0):
--   - Exact 30 chips, all coded chips use code "A" (no Regular / Tag chips).
--   - Class 0 (Standard): max 3 copies per chip, no total cap.
--   - Class 1 (Mega): max 1 copy per chip, max 5 Mega chips total.
--   - Class 2 (Giga): max 1 copy per chip, max 1 Giga chip total.

local folder_rules = require("@exelib/folder_rules")

local folder = {}

local COPIES_STANDARD = 3
local COPIES_HIGH = 1

folder.RULES = {
    size = 30,
    copies = function(c: Chip): number
        return if c.class == "standard" then COPIES_STANDARD else COPIES_HIGH
    end,
    in_pack = function(c: Chip): boolean
        -- The eight battle-only dark records still carry Standard/Mega
        -- class bytes. BR4J gives them no library entry.
        if c.flags == nil or table.find(c.flags, "library") == nil then
            return false
        end
        return c.class == "standard" or c.class == "mega" or c.class == "giga"
    end,
    regular_memory = nil,
    tag_memory = nil,
    dark = nil,
} :: FolderRules

local function append_exe45_problems(problems: { SetupProblem }, f: CheckedFolder)
    if f.regular ~= nil then
        local p: SetupProblem = {
            kind = "regular_entry",
            entry = f.regular,
            field = "folder",
            text = "folder: EXE4.5 does not support Regular chips",
        }
        table.insert(problems, p)
    end
    if f.tags ~= nil then
        local p: SetupProblem = {
            kind = "no_tags",
            field = "folder",
            text = "folder: EXE4.5 does not support tag chips",
        }
        table.insert(problems, p)
    end
end

function folder.check(side: number): { SetupProblem }?
    local f = battle.checked_folder()
    if f == nil or f.side ~= side then
        return nil
    end
    local problems = folder_rules.problems(folder.RULES, battle.navi(side), rules.setup_of(side), f)
    append_exe45_problems(problems, f)
    return problems
end

function folder.view(side: number): FolderView?
    return folder_rules.checked_view(folder.RULES, side, rules.setup_of(side))
end

function folder.validate(side: number, problem: (p: SetupProblem) -> ())
    local setup = rules.setup_of(side)
    folder_rules.validate(folder.RULES, side, setup, problem)
    if setup.regular_chip ~= nil then
        problem({
            kind = "regular_entry",
            field = "folder",
            text = "folder: EXE4.5 does not support Regular chips",
        })
    end
end

return folder
