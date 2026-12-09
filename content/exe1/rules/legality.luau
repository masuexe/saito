--!strict
-- EXE1 chip legality rules (all slice chips and printed codes are legal; no unobtainable table).

local exelib_legality = require("@exelib/legality")

local legality = {}

local SPEC: LegalitySpec = {
    unobtainable = {},
}

legality.unobtainable = {
    chip_codes = {},
}

function legality.validate(_side: number, setup: any, problem: (p: SetupProblem) -> ())
    exelib_legality.build_check(SPEC, setup, problem)
end

return legality
