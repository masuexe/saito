--!strict
-- EXE1 MegaMan Armor selection (`normal`, `heat`, `aqua`, `wood`):
-- Writes `stats.form`, `stats.starting_form`, and `stats.element` during `round_setup`.

local forms = require("../navis/megaman/forms")

local armors = {}

armors.schema = {
    armor = { "normal", "heat", "aqua", "wood" },
}

armors.defaults = {
    armor = "normal",
}

local FORM_BY_ARMOR = {
    normal = forms.base,
    heat = forms.heat,
    aqua = forms.aqua,
    wood = forms.wood,
}

local ELEM_BY_ARMOR = {
    normal = 0,
    heat = 1,
    aqua = 2,
    wood = 4,
}

function armors.round_setup(side: number)
    local s = rules.setup_of(side)
    local choice: string = s.armor or "normal"
    local form = FORM_BY_ARMOR[choice] or forms.base
    local stats = battle.navi(side)
    stats.form = form
    stats.starting_form = form
    stats.element = ELEM_BY_ARMOR[choice] or 0
end

function armors.overview(side: number, out: SetupOverview)
    local choice: string = rules.setup_of(side).armor or "normal"
    if choice == "heat" or choice == "aqua" or choice == "wood" then
        local src: SetupSource = { name = "armor." .. choice }
        table.insert(out.abilities, src)
    end
end

return armors
