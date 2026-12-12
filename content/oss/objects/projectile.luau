--!strict
-- OSS shared linear projectile object kind (buster shots and Cannon shells).

local projectile = require("@exelib/projectile/projectile")

return {
    kind = projectile.make_kind {
        id = "projectile",
    },
}
