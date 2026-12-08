--!strict
-- EXE2 hitbox spawner (`content/exe2/lib/hitbox.luau`).
-- Delegates defender-panel hit spark decomposition to `@exelib/hitbox`.

local collision = require("../rules/collision")
local common = require("@exelib/hitbox")

return common.make {
    nothing = collision.nothing,
    panel_convert_self_type = collision.nothing,
    mask_element = true,
}
