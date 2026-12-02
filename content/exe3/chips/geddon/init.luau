--!strict
-- EXE3 Geddon1 (0x08A), Geddon2 (0x08B), and Geddon3 (0x08C).

local controller = require("@self/controller")

local quake = controller.quake

local SOLID_PANEL = 0x10
local OCCUPIED_PANEL = 0x3F880080

-- A6BE 0x0800B412 / Geddon1: crack any solid non-cracked panel (including Metal),
-- or break an already cracked panel only if unoccupied (`0x3F880080`).
local function geddon1_apply(x: number, y: number): boolean
    local p = field.panel(x, y)
    if not p or not field.solid(x, y) then
        return false
    end
    if p.kind == "cracked" then
        if field.check(x, y, SOLID_PANEL, OCCUPIED_PANEL) then
            field.set_type(x, y, "broken")
            return true
        end
        return false
    end
    field.set_type(x, y, "cracked")
    return true
end

-- A6BE Geddon2: break unoccupied non-Metal solid panels; crack occupied or Metal non-cracked solid panels.
local function geddon2_apply(x: number, y: number): boolean
    local p = field.panel(x, y)
    if not p or not field.solid(x, y) then
        return false
    end
    if p.kind ~= "metal" and field.check(x, y, SOLID_PANEL, OCCUPIED_PANEL) then
        field.set_type(x, y, "broken")
        return true
    end
    if p.kind ~= "cracked" then
        field.set_type(x, y, "cracked")
        return true
    end
    return false
end

local CRACK = quake.change {
    apply = geddon1_apply,
    show = quake.puff,
}

local BREAK = quake.change {
    apply = geddon2_apply,
    show = quake.puff,
}

local POISON = quake.change {
    -- A6BE 0x0800B73C: converts solid panel to poison silently; 0x080EF1A4 plays `0xB6` (`arrive`) in `bubbles`.
    apply = function(x: number, y: number): boolean
        return field.overwrite(x, y, "poison")
    end,
    show = quake.bubbles,
}

local geddon1: Chip = {
    codes = { "D", "J", "M", "O", "S", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 2,
    mb = 10,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = controller.hook(CRACK),
}

local geddon2: Chip = {
    codes = { "F", "H", "N", "O", "W" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 3,
    mb = 50,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = controller.hook(BREAK),
}

local geddon3: Chip = {
    codes = { "C", "M", "U", "W", "Y" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 3,
    mb = 90,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = controller.hook(POISON),
}

return {
    geddon1 = geddon1,
    geddon2 = geddon2,
    geddon3 = geddon3,
}
