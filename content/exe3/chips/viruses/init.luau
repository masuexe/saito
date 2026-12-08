--!strict
-- EXE3 Virus-Breeder Standard Chips (9 chips).

local controller = require("@self/controller")
local virus_hook = controller.hook

local chips: { [string]: Chip } = {
    mettaur = {
        codes = { "E", "L", "M", "O", "T" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 4,
        mb = 30,
        damage = 90, -- A6BE `0x0800D764[0]` (40) + max BugFrag feed (+50 at `0x0800D78A`)
        hit_param = 0,
        lockout = 2, -- A6BE `0x0804751E` (`EndPlayerChipAction_Lockout(2)`)
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        traits = { "no_plus_modifier" },
        dimming = virus_hook(1),
    },
    bunny = {
        codes = { "A", "B", "I", "R", "L" },
        element = "elec",
        family = "elec",
        class = "standard",
        rarity = 4,
        mb = 32,
        damage = 110, -- A6BE `0x0800D764[4]` (60) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        traits = { "no_plus_modifier" },
        dimming = virus_hook(2),
    },
    spikey = {
        codes = { "A", "E", "G", "R", "U" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 4,
        mb = 34,
        damage = 100, -- A6BE `0x0800D764[12]` (50) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        traits = { "no_plus_modifier" },
        dimming = virus_hook(3),
    },
    swordy = {
        codes = { "D", "I", "O", "S", "W" },
        element = "null",
        family = "sword",
        class = "standard",
        rarity = 4,
        mb = 30,
        damage = 170, -- A6BE `0x0800D764[8]` (120) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        traits = { "no_plus_modifier" },
        dimming = virus_hook(4),
    },
    jelly = {
        codes = { "E", "J", "L", "R", "Y" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 4,
        mb = 46,
        damage = 100, -- A6BE `0x0800D764[20]` (50) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        traits = { "no_plus_modifier" },
        dimming = virus_hook(5),
    },
    mushy = {
        codes = { "C", "H", "M", "S", "Y" },
        element = "wood",
        family = "wood",
        class = "standard",
        rarity = 4,
        mb = 38,
        damage = 110, -- A6BE `0x0800D764[16]` (60) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        traits = { "no_plus_modifier" },
        dimming = virus_hook(6),
    },
    momogra = {
        codes = { "G", "M", "O", "R", "U" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 4,
        mb = 38,
        damage = 140, -- A6BE `0x0800D764[28]` (90) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        traits = { "no_plus_modifier" },
        dimming = virus_hook(7),
    },
    killreye = {
        codes = { "E", "I", "K", "L", "R" },
        element = "elec",
        family = "elec",
        class = "standard",
        rarity = 4,
        mb = 50,
        damage = 150, -- A6BE `0x0800D764[24]` (100) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        traits = { "no_plus_modifier" },
        dimming = virus_hook(8),
    },
    scuttlst = {
        codes = { "A", "D", "E", "M", "R" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 4,
        mb = 52,
        damage = 150, -- A6BE `0x0800D764[32]` (100) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        traits = { "no_plus_modifier" },
        dimming = virus_hook(9),
    },
}

return chips
