--!strict
-- Shared Cannon family action for EXE2/EXE3.

local common = require("@exelib/cannon")

local cannon_action = {}

export type Config = {
    raise_anim: number,
    lower_anim: number,
    attach: (owner: Object, look: any, slot: string, anim: number) -> any,
    spawn_shot: (owner: Object, x: number, y: number, shot: ProjectileShot) -> Object?,
    fire_sound: Sound,
    muzzle_flash: Effect,
    drop_arm_early: boolean?,
}

type CannonActionState = {
    phase: number,
    timer: number,
}

function cannon_action.make(cfg: Config)
    local cannon = {}
    cannon.STATE = common.STATE
    local drop_arm_early = cfg.drop_arm_early == true

    function cannon.action(spec: CannonSpec): Action
        return new.action {
            id = spec.id,
            state = {
                phase = "u8",
                timer = "u16",
            },
            update = function(me: Object, s: CannonActionState)
                if me.step_init == 0 then
                    me:set_animation(cfg.raise_anim)
                    me:open_counter_window()
                    me:set_status("using_action", true)
                    cfg.attach(me, spec.arm, "related", 0)
                    battle.effect(me.pos, cfg.muzzle_flash, me.alliance)
                    s.phase = 0
                    s.timer = 15
                    me.step_init = 4
                    return
                end

                if s.phase == 0 then
                    s.timer -= 1
                    if s.timer == 0 then
                        local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                        local tx = me.panel_x + me.facing
                        cfg.spawn_shot(me, tx, me.panel_y, {
                            variant = spec.shot,
                            damage = word,
                            z = int.i32(me.pos.z + 0x18_0000),
                        })
                        battle.play_sound(cfg.fire_sound)
                        s.phase = 1
                    end
                elseif s.phase == 1 then
                    if me.sprite.steps >= 27 then
                        me:set_animation(cfg.lower_anim)
                        s.phase = 2
                        s.timer = 0
                    end
                else
                    s.timer += 1
                    if drop_arm_early and s.timer == 2 then
                        me.related1 = nil
                    end
                    if me.sprite.steps >= 5 then
                        me.related1 = nil
                        me.overlay = nil
                        me:exit_attack()
                    end
                end
            end,
        }
    end

    return cannon
end

return cannon_action
