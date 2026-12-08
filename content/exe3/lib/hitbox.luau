--!strict
-- EXE3 hitbox spawner (`content/exe3/lib/hitbox.luau`).
-- Delegates defender-panel hit spark decomposition to `@exelib/hitbox` (A6BE `0x03007098` -> `0x080AF36C`).

local collision = require("../rules/collision")
local common = require("@exelib/hitbox")

return common.make {
    nothing = collision.nothing,
    panel_convert_self_type = collision.attack,
    mask_element = false,
}
