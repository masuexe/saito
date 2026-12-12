--!strict
-- A banner followed by a frame-counted effect. The controller owns the
-- chip damage and placement. Its child objects may outlast the time stop.
local dimming = require("@exelib/dimming")
local dim = {}
export type Tick = (Object, Object, number) -> ()

function dim.sequence(id: string, duration: number, tick: Tick): DimHook
    local kind = new.kind {
        id = id,
        pool = "effect",
        update = dimming.phases {
            name = id,
            effect = function(me: Object)
                local user = me.related1
                if not user or not user.active or user.hp == 0 then
                    dimming.done(me)
                    return
                end
                if me.phase_init == 0 then
                    me.timer = 0
                    me.phase_init = 4
                end
                tick(me, user, me.timer)
                me.timer += 1
                if me.timer >= duration then
                    dimming.done(me)
                end
            end,
        },
    }
    return function(user: Object, spec: DimmingChipSpec): Object?
        return dimming.spawn(kind, user, spec)
    end
end

function dim.standard(codes: { string }, rarity: number, elem: string, power: number, hook: DimHook): ChipSpec
    return {
        codes = codes, element = elem, family = if elem == "null" then "null" else elem,
        class = "standard", rarity = rarity, damage = power, lockout = 16,
        flags = if power > 0 then { "dimming", "has_damage" } else { "dimming" },
        dimming = hook,
    }
end

return dim
