--!strict
-- Single-tick panel strikes (Atk18 and Atk19). The caller controls the
-- cadence. Multi-hit attacks use modifier 0 so the next hit can connect.
local regions = require("@exelib/regions")
local collision = require("../rules/collision")
local hitbox = require("./hitbox")
local sparks = require("./sparks")

local elements = { sparks.plain, sparks.fire, sparks.aqua, sparks.elec, sparks.wood }
local strike = {}

-- B6XJ OV0 0x0206D9B0 checks the opposing actor's panel independently of
-- HP loss. Multi-hit scenes call this per contact, then settle once.
function strike.shake(owner: Object, x: number, y: number)
    if not battle.dimmed() or owner.alliance > 1 then
        return
    end
    local target = battle.player(1 - owner.alliance)
    if target and target.active and target.panel_x == x and target.panel_y == y then
        target.hit_shake_ticks = 40
    end
end

-- OV0 0x0205F21E submits damage without starting a new shake.
function strike.settle(owner: Object, x: number, y: number, damage: number, element: number, modifier: number, kind: CollisionType?, spark: Spark?, status: Status?)
    if not field.valid(x, y) then
        return
    end
    -- B6XJ OV0 0x0205F208 / OV9 0x021AA5D6 (`SpawnAtk19_PanelHitbox_Dimmed`):
    -- Dimming panel hitboxes carry `obj+0x26 = 1` / `col+0x08 = 1` and resolve
    -- live during dimming (before undim fade), unlike EXE1's post-fade settlement.
    local spec = {
        panel_x = x, panel_y = y, z = 0, region = regions.single,
        element = element, hit_effect = spark or elements[element + 1],
        target = collision.ally_and_obstacle, self_type = kind or collision.attack,
        damage = damage, hit_mod = modifier, status = status,
    }
    if owner.run_while_dimmed or battle.dimmed() then
        hitbox.dim(owner, spec)
    else
        hitbox.spawn(owner, spec)
    end
end

-- OV0 0x0205F208 combines the two operations for a direct hit.
function strike.panel(owner: Object, x: number, y: number, damage: number, element: number, modifier: number, kind: CollisionType?, spark: Spark?, status: Status?)
    strike.shake(owner, x, y)
    strike.settle(owner, x, y, damage, element, modifier, kind, spark, status)
end

function strike.occupied(x: number, y: number): boolean
    return bit32.btest(field.flags(x, y), 0x3F80_0000)
end

function strike.effect(x: number, y: number, effect: Effect, side: number)
    local cx, cy = field.center(x, y)
    battle.effect(Vec3.new(cx, cy, 0), effect, side)
end

function strike.power(me: Object): number
    return int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
end

return strike
