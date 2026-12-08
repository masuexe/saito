--!strict
-- EXE3's instant spawner action (used by Plus chips & invalid chip, A6BE Action 0x15 0x080B226E).

local anims = require("./anims")
local common = require("@exelib/spawners")

return common.make(anims.idle)
