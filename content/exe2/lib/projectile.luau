--!strict
-- Firing EXE2's projectiles and computing buster rapid recovery (AE2E 0x080893D4).

local linear = require("@exelib/projectile/linear")
local recovery_rows = require("../rules/buster").recovery
local shot = require("../objects/projectile")

return linear.make(shot.kind, recovery_rows)
