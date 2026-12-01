--!strict
-- EXE2's top module: exposes chips, navis, forms, stages, rules, and extract.
-- EXE2 predates NaviCust (introduced in EXE3) and e-Reader Patch Cards (introduced in EXE4).

return {
    chips = require("@self/chips"),
    navis = require("@self/navis"),
    forms = require("@self/navis/megaman/forms"),
    stages = require("@self/stages"),
    rules = require("@self/rules"),
    extract = require("@self/extract"),
}
