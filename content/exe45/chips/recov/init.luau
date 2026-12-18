--!strict
-- Recov10, Recov30, Recov50, Recov80, Recov120, Recov150, Recov200 and Recov300 (EXE4 chips 0x06B to 0x072; their
-- records at 0x080197EC + n * 0x2C): the recoveries' action 0x1D (./recov), its variants 0 to 7, the side's mood
-- gaining each one's counter byte.
-- Their records are written by tools/exe4/gen_content.py (bn6battle-verify) from the EXE4 ROMs.

local recov = require("@self/recov")

local recov10: Chip = {
    real_op_direct = true,
    codes = { "A" },
    element = "null",
    family = "recovery",
    class = "standard",
    rarity = 0,
    mb = 8,
    damage = 40,
    hit_param = 30,
    lockout = 30,
    flags = { "standard_library", "library" },
    action = recov.action { id = "recov10/action", hp = 10, mood = 30 },
    auto_battle = { class = "when_hp_low" },
}

local recov30: Chip = {
    real_op_direct = true,
    codes = { "A" },
    element = "null",
    family = "recovery",
    class = "standard",
    rarity = 0,
    mb = 16,
    damage = 40,
    hit_param = 30,
    lockout = 30,
    flags = { "standard_library", "library" },
    action = recov.action { id = "recov30/action", hp = 30, mood = 30 },
    auto_battle = { class = "when_hp_low" },
}

local recov50: Chip = {
    real_op_direct = true,
    codes = { "A" },
    element = "null",
    family = "recovery",
    class = "standard",
    rarity = 0,
    mb = 24,
    damage = 40,
    hit_param = 40,
    lockout = 30,
    flags = { "standard_library", "library" },
    action = recov.action { id = "recov50/action", hp = 50, mood = 40 },
    auto_battle = { class = "when_hp_low" },
}

local recov80: Chip = {
    real_op_direct = true,
    codes = { "A" },
    element = "null",
    family = "recovery",
    class = "standard",
    rarity = 1,
    mb = 32,
    damage = 40,
    hit_param = 40,
    lockout = 30,
    flags = { "standard_library", "library" },
    action = recov.action { id = "recov80/action", hp = 80, mood = 40 },
    auto_battle = { class = "when_hp_low" },
}

local recov120: Chip = {
    real_op_direct = true,
    codes = { "A" },
    element = "null",
    family = "recovery",
    class = "standard",
    rarity = 1,
    mb = 40,
    damage = 40,
    hit_param = 50,
    lockout = 30,
    flags = { "standard_library", "library" },
    action = recov.action { id = "recov120/action", hp = 120, mood = 50 },
    auto_battle = { class = "when_hp_low" },
}

local recov150: Chip = {
    real_op_direct = true,
    codes = { "A" },
    element = "null",
    family = "recovery",
    class = "standard",
    rarity = 2,
    mb = 48,
    damage = 40,
    hit_param = 50,
    lockout = 30,
    flags = { "standard_library", "library" },
    action = recov.action { id = "recov150/action", hp = 150, mood = 50 },
    auto_battle = { class = "when_hp_low" },
}

local recov200: Chip = {
    real_op_direct = true,
    codes = { "A" },
    element = "null",
    family = "recovery",
    class = "standard",
    rarity = 2,
    mb = 56,
    damage = 40,
    hit_param = 50,
    lockout = 30,
    flags = { "standard_library", "library" },
    action = recov.action { id = "recov200/action", hp = 200, mood = 50 },
    auto_battle = { class = "when_hp_low" },
}

local recov300: Chip = {
    real_op_direct = true,
    codes = { "A" },
    element = "null",
    family = "recovery",
    class = "standard",
    rarity = 3,
    mb = 64,
    damage = 40,
    hit_param = 50,
    lockout = 30,
    flags = { "standard_library", "library" },
    action = recov.action { id = "recov300/action", hp = 300, mood = 50 },
    auto_battle = { class = "when_hp_low" },
}

return { recov10 = recov10, recov30 = recov30, recov50 = recov50, recov80 = recov80, recov120 = recov120, recov150 = recov150, recov200 = recov200, recov300 = recov300 }
