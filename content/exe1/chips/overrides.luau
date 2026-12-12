--!strict
-- BstrOverrideTable (AREE 080827DC / AREJ 08082538) = { 34, 13, 4, 28 }.
local dimming = require("@exelib/dimming")
local install = require("../lib/install")
local guard = require("./support").metguard
local bomb = require("./bomb").minibomb
local sword = require("./sword").sword
local punch = require("./impact").gutspnch

local function override(id: string, codes: { string }, rarity: number, chip: Chip): ChipSpec
    local weapon = new.weapon {
        id = id,
        charge_ticks = { 0, 0, 0, 0, 0, 0, 0, 0 },
        setup = function(user: Object): Chip
            user:load_chip_attack(chip)
            return chip
        end,
    }
    local kind = new.kind {
        id = "overrides/" .. id,
        pool = "effect",
        update = install(function(user: Object, _me: Object)
            -- Without a charge shot, the input routine dispatches B on press.
            user.charge_level, user.charge_source, user.charge_counter = 0, 0, 0
            local stats = battle.navi(user.alliance)
            stats.buster_weapon = weapon
            stats.charge_shot_weapon = nil
            user.charge_shot_weapon = nil
            user.buster_weapon = weapon
        end),
    }
    return {
        codes = codes, element = "null", family = "null", class = "standard",
        rarity = rarity, damage = 0, flags = { "dimming" },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dimming.spawn(kind, user, spec, true)
        end,
    }
end

return {
    bstrgard = override("bstrgard", { "A", "G", "K", "N", "R" }, 2, guard),
    bstrbomb = override("bstrbomb", { "D", "H", "J", "O", "T" }, 3, bomb),
    bstrswrd = override("bstrswrd", { "B", "E", "L", "P", "S" }, 3, sword),
    bstrpnch = override("bstrpnch", { "C", "F", "I", "M", "Q" }, 3, punch),
}
