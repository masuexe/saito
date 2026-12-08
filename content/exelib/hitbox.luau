--!strict
-- Shared EXE2/EXE3 defender-panel hitbox spawner (`@exelib/hitbox`).
--
-- Decomposes multi-panel hitboxes that carry a `hit_effect` onto occupied panels
-- (`0x3F800000`: bodies + field objects) so each unguarded hit spark spawns on
-- the struck defender's panel while preserving Fire-on-Grass and Aqua-on-Lava
-- panel conversions across empty panels in the region.

local regions = require("@exelib/regions")

local common = {}

export type Config = {
    nothing: CollisionType,
    panel_convert_self_type: CollisionType,
    mask_element: boolean?,
}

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

function common.make(cfg: Config)
    local hitbox = {}
    local mask_element = cfg.mask_element == true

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
        local elem_primary = if mask_element then bit32.band(spec.element, 0x07) else spec.element
        if (elem_primary == 1 or elem_primary == 2) and spec.panel_x >= 1 and spec.panel_x <= 6 then
            spawn_one(owner, {
                panel_x = spec.panel_x,
                panel_y = spec.panel_y,
                element = elem_primary,
                z = spec.z,
                region = region,
                hit_effect = nil,
                target = cfg.nothing,
                self_type = cfg.panel_convert_self_type,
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
end

return common
