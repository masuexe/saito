--!strict
-- EXE1 shared spawner helper (`@exelib/spawners`).

local spawners = require("@exelib/spawners")
local anims = require("./anims")

return {
    spawners = spawners.make(anims.idle),
}
