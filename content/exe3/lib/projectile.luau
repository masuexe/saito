--!strict
-- Firing EXE3's projectiles and computing buster recovery.

local linear = require("@exelib/projectile/linear")
local recovery_rows = require("../rules/buster").recovery
local shot = require("../objects/projectile")

return linear.make(shot.kind, recovery_rows)
