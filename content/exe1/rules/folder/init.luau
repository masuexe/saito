--!strict
-- EXE1 folder rules (`@exelib/folder_rules` + EXE1 checks):
--   - Exact 30 chips, no `*` codes, no Regular chip, no tag chips.
--   - Max 10 copies per Standard chip, max 5 copies per Navi chip (`class = "mega"`), max 5 Navi chips total.

local folder_rules = require("@exelib/folder_rules")
local chips = require("../chips")

local folder = {}

local COPIES_STANDARD = 10
local COPIES_NAVI = 5

folder.RULES = {
    size = 30,
    copies = function(c: Chip): number
        return if c.class == "mega" then COPIES_NAVI else COPIES_STANDARD
    end,
    in_pack = function(c: Chip): boolean
        if c == chips.zeroed or c == chips.invalid then
            return false
        end
        return c.class == "standard" or c.class == "mega"
    end,
    regular_memory = nil,
    tag_memory = nil,
    dark = nil,
} :: FolderRules

local function append_exe1_problems(problems: { SetupProblem }, f: CheckedFolder)
    if f.regular ~= nil then
        local problem: SetupProblem = {
            kind = "regular_entry",
            entry = f.regular,
            field = "folder",
            text = "folder: EXE1 does not support Regular chips",
        }
        table.insert(problems, problem)
    end
    if f.tags ~= nil then
        local problem: SetupProblem = {
            kind = "no_tags",
            field = "folder",
            text = "folder: EXE1 does not support tag chips",
        }
        table.insert(problems, problem)
    end
end

function folder.check(side: number): { SetupProblem }?
    local f = battle.checked_folder()
    if f == nil or f.side ~= side then
        return nil
    end
    local problems = folder_rules.problems(folder.RULES, battle.navi(side), rules.setup_of(side), f)
    append_exe1_problems(problems, f)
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
            text = "folder: EXE1 does not support Regular chips",
        })
    end
end

return folder
