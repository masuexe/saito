--!strict
-- Shared linear projectile spawner & buster rapid recovery (EXE2/EXE3).

local common = require("@exelib/projectile/projectile")

local linear = {}

-- Side 0 stops on `0x15800000` (enemy navis/obstacles/neutral obstacles), side 1 on `0x2A800000`.
local CLOSED_FOR: { [number]: number } = {
    [0] = 0x15800000,
    [1] = 0x2A800000,
}

function linear.make(shot_kind: Kind, recovery_rows: { { number } })
    local projectile = {}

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
        return common.spawn(shot_kind, owner, x, y, s)
    end

    function projectile.fire(navi: Object, s: ProjectileShot): number
        local x, y = navi.panel_x + navi.facing, navi.panel_y
        common.spawn(shot_kind, navi, x, y, s)
        return projectile.recovery(navi, x, y, battle.navi(navi.alliance).rapid)
    end

    return projectile
end

return linear
