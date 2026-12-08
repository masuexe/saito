--!strict
-- EXE2's instant spawner action (used by Plus chips & invalid chip).

local anims = require("./anims")
local common = require("@exelib/spawners")

return common.make(anims.idle)
