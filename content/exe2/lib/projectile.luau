--!strict
-- Firing EXE2's projectiles and computing buster rapid recovery (AE2E 0x080893D4).

local common = require("@exelib/projectile/projectile")
local recovery_rows = require("../rules/buster").recovery
local shot = require("../objects/projectile")

local projectile = {}

-- AE2E `0x080859C8`: side 0 stops on `0x15800000` (enemy navis/obstacles/neutral obstacles), side 1 on `0x2A800000`.
local CLOSED_FOR: { [number]: number } = {
    [0] = 0x15800000,
    [1] = 0x2A800000,
}

function projectile.recovery(navi: Object, x: number, y: number, rapid: number): number
    local closed = CLOSED_FOR[navi.alliance] or CLOSED_FOR[0]
    local open = 0
    while true do
        local f = field.flags(x, y)
        if f == 0 or bit32.btest(f, closed) then
            break
        end
        open += 1
        x += navi.facing
    end
    local row = recovery_rows[math.min(rapid, #recovery_rows - 1) + 1]
    return row[math.min(open, 5) + 1]
end

function projectile.spawn(owner: Object, x: number, y: number, s: ProjectileShot): Object?
    return common.spawn(shot.kind, owner, x, y, s)
end

function projectile.fire(navi: Object, s: ProjectileShot): number
    local x, y = navi.panel_x + navi.facing, navi.panel_y
    common.spawn(shot.kind, navi, x, y, s)
    return projectile.recovery(navi, x, y, battle.navi(navi.alliance).rapid)
end

return projectile
