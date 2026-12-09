--!strict
-- EXE1 shared spawner and healing helpers (`@exelib/spawners`, `@exelib/recov/heal`).

local spawners = require("@exelib/spawners")
local heal = require("@exelib/recov/heal")
local anims = require("./anims")

return {
    spawners = spawners.make(anims.idle),
    heal = heal,
}
