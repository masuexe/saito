--!strict
-- EXE2's B+Back Guard action (Shield Style & HubStyle, AE2E `em00atk[17]` `0x08087424..0x0808753C`).

local anims = require("./anims")
local common = require("@exelib/guard/exe23")
local shield = require("../objects/shield")

return common.make {
    idle_anim = anims.idle,
    spawn_shield = shield.spawn,
}
