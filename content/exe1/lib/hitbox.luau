--!strict
-- EXE1 multi-panel hitbox helper (`@exelib/hitbox`).

local common = require("@exelib/hitbox")
local collision = require("../rules/collision")

return common.make {
    nothing = collision.nothing,
    panel_convert_self_type = collision.panel_convert,
    mask_element = true,
}
