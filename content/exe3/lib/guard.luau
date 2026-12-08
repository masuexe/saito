--!strict
-- EXE3's B+Left guard action (Shield Style, Shield, Reflect; A6BE Action 5 `0x080B1308`).

local anims = require("./anims")
local common = require("@exelib/guard/exe23")
local shield = require("../objects/shield")

return common.make {
    idle_anim = anims.idle,
    spawn_shield = shield.spawn,
}
