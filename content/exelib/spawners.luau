--!strict
-- Shared instant spawner action (used by EXE2/EXE3 Plus chips & invalid chip).

local spawners = {}

export type Spawner = {
    id: string,
    spawn: (user: Object, element: number, damage: number) -> (),
    hold: number?,
    lockout: number?,
}

type State = { timer: number }

local SPAWN = 0x0

function spawners.make(idle_anim: (me: Object) -> number)
    local lib = {}

    function lib.action(spec: Spawner): Action
        local hold = spec.hold or 10
        local lockout = spec.lockout or 16
        return new.action {
            id = spec.id,
            state = { timer = "i16" },
            update = function(me: Object, s: State)
                if me.step == SPAWN then
                    me:set_status("using_action", true)
                    me:set_animation(idle_anim(me))
                    me.step = 4
                    local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + bit32.band(me.extra, 0xFF))
                    spec.spawn(me, me.attack_element, damage)
                    if hold <= 0 then
                        me.attack_lockout = lockout
                        me:exit_attack()
                        return
                    end
                    s.timer = hold
                    return
                end
                s.timer -= 1
                if s.timer <= 0 then
                    me.attack_lockout = lockout
                    me:exit_attack()
                end
            end,
        }
    end

    return lib
end

return spawners
