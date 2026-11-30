--!strict
-- EXE3 hitbox spawner (`content/exe3/lib/hitbox.luau`).
--
-- In GBA BN3 (`bn3.gba`, `ResolveCollisionPair` at IWRAM `0x03007098`), a hit
-- region's `hit_effect` (`Spark`) is copied into each hit defender's collision
-- struct (`+0x0E..0x0F`) and spawned at the defender's own `(pos.x, pos.y)`
-- during defender intake (`0x080AF36C` -> `0x080EDE98`).
--
-- Saito's shared engine `Hitbox` (`crates/saito-battle/src/kinds/hitbox.rs`)
-- follows BN4/5/6, spawning `hit_effect` at the `Hitbox`'s anchor panel
-- `(spec.panel_x, spec.panel_y)`. For single-panel hitboxes (`regions.single`)
-- or sparkless hitboxes (`hit_effect == nil`), the two are identical. For
-- multi-panel / field-wide hitboxes that carry a `hit_effect` (e.g. FlashMan,
-- PlantMan, Alpha, ZeusHamr, TimeBomb, 2xHero, Punk, JapanMan, Needler),
-- decomposing onto occupied panels (`0x3F800000`: bodies + field objects)
-- places each unguarded hit spark at the exact target panel while preserving
-- all engine collision, guard, invulnerability, status, and panel-conversion rules.

local collision = require("../rules/collision")
local regions = require("@exelib/regions")

local hitbox = {}

-- Matches `spark.rs` (`0x3F80_0000`): any body (`0x0F80_0000`) or field object (`0x3000_0000`).
local TARGETABLE_PANEL_MASK = 0x3F800000

local function spawn_one(owner: Object, spec: HitboxSpec, while_dimmed: boolean?): Object?
    local box = battle.hitbox(owner, spec)
    if box and while_dimmed then
        box.run_while_dimmed = true
    end
    return box
end

local function is_single_anchor(r: Region): boolean
    if r == regions.single then
        return true
    end
    local panels = r.panels
    if panels and #panels == 1 then
        local p = panels[1]
        return p[1] == 0 and p[2] == 0
    end
    return false
end

local function has_occupant(owner: Object, x: number, y: number): boolean
    if bit32.btest(field.flags(x, y), TARGETABLE_PANEL_MASK) then
        return true
    end
    -- If `owner` is an actor/obstacle mid-tick, its intake temporarily removed
    -- its own collision until the end of `owner`'s tick (before spawned hitboxes run).
    return owner.has_collision and owner.panel_x == x and owner.panel_y == y
end

function hitbox.spawn(owner: Object, spec: HitboxSpec, while_dimmed: boolean?): Object?
    local region = spec.region
    if spec.hit_effect == nil or region == nil or is_single_anchor(region) then
        if spec.panel_x < 1 or spec.panel_x > 6 or spec.panel_y < 1 or spec.panel_y > 3 then
            return nil
        end
        return spawn_one(owner, spec, while_dimmed)
    end
    if spec.panel_y < 1 or spec.panel_y > 3 then
        return nil
    end

    -- Preserve Fire-on-Grass (`element == 1`) and Aqua-on-Lava (`element == 2`)
    -- panel conversion across empty panels in the region without touching actors.
    if (spec.element == 1 or spec.element == 2) and spec.panel_x >= 1 and spec.panel_x <= 6 then
        spawn_one(owner, {
            panel_x = spec.panel_x,
            panel_y = spec.panel_y,
            element = spec.element,
            z = spec.z,
            region = region,
            hit_effect = nil,
            target = collision.nothing,
            self_type = collision.nothing,
            damage = 0,
        }, while_dimmed)
    end

    local xs: { number } = {}
    local ys: { number } = {}
    local seen = 0

    local cond = region.field
    if cond then
        for py = 1, 3 do
            for px = 1, 6 do
                if field.check(px, py, cond.require, cond.forbid) and has_occupant(owner, px, py) then
                    local bit = bit32.lshift(1, py * 8 + px)
                    if not bit32.btest(seen, bit) then
                        seen = bit32.bor(seen, bit)
                        table.insert(xs, px)
                        table.insert(ys, py)
                    end
                end
            end
        end
    else
        local dir = if bit32.bxor(owner.alliance, owner.flip) == 0 then 1 else -1
        local panels: { { number } } = region.panels or {}
        for _, off in panels do
            local px: number = spec.panel_x + off[1] * dir
            local py: number = spec.panel_y + off[2]
            if px >= 1 and px <= 6 and py >= 1 and py <= 3 and has_occupant(owner, px, py) then
                local bit = bit32.lshift(1, py * 8 + px)
                if not bit32.btest(seen, bit) then
                    seen = bit32.bor(seen, bit)
                    table.insert(xs, px)
                    table.insert(ys, py)
                end
            end
        end
    end

    -- `battle.hitbox` inserts immediately after the currently updating object,
    -- so spawning in reverse keeps execution (and spark RNG jitter) in region order.
    local last: Object? = nil
    for i = #xs, 1, -1 do
        last = spawn_one(owner, {
            panel_x = xs[i],
            panel_y = ys[i],
            element = spec.element,
            z = spec.z,
            region = regions.single,
            hit_effect = spec.hit_effect,
            target = spec.target,
            self_type = spec.self_type,
            damage = spec.damage,
            stamina = spec.stamina,
            hit_mod = spec.hit_mod,
            status = spec.status,
            status2 = spec.status2,
            bug = spec.bug,
            bug_arg = spec.bug_arg,
        }, while_dimmed)
    end
    return last
end

function hitbox.dim(owner: Object, spec: HitboxSpec): Object?
    return hitbox.spawn(owner, spec, true)
end

return hitbox
