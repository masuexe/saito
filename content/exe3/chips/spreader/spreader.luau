--!strict
-- EXE3 Spreader family action & AttackObj #2 probing bullet (`0x080B14D2`, `0x080D5E50`):
--   - Tick 0: MegaMan style buster shoot anim (`0x0C + style`: `[1t, 1t, 1t[0x01], 1t, 1t]`), no gun attachment.
--   - Tick 3 (`me.sprite.steps == 3`, when frame 2 `[0x01]` starts): play SFX `0x7D` (`spreader`),
--     spawn muzzle flash EffectObj #0 entry `0x1F` (`0c-1c` anim 0, 7t, flip = alliance),
--     spawn AttackObj #2 prober at `(panel_x + facing, panel_y)`, set recovery `timer = 15`.
--   - Tick 18 (`15` ticks after firing): exit attack with `lockout = 15` (`0x080B15AE`).
--   - AttackObj #2 (`0x080D5E70..0x080D5FE8`): probes 1 panel/tick with `self = nothing, hits = hits_navis`;
--     on hit, switches to `self = attack, hits = hits_navis, hit_mod = 0`, sets burst region, spawns
--     `region_effects` (`flip = alliance`) + optional burst SFX, and leaves `[col + 0x0C] = 0` (NO `sparks.plain`!).

local anims = require("../../lib/anims")
local collision = require("../../rules/collision")
local regions = require("@exelib/regions")

local spreader = {}

local FIRE_SOUND = asset.sound("spreader")
local MUZZLE_FLASH = new.effect { sprite = asset.sprite("spreader-flash"), anim = 0, palette = 0, steps = 7 }

type BulletState = { variant: BulletVariant, elem: number }

local PROBER_KIND = new.kind {
    id = "spreader/prober",
    pool = "attack",
    state = { variant = "record:bullet-variant", elem = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.element = 0 -- Prober must carry Null element so it doesn't prematurely trigger elem panel effects
            me.visible = false
            me:set_coordinates_from_panel()
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.nothing, collision.hits_navis, 0)
            me.collision:set_hit_effect(nil)
            me.collision:set_region(regions.single)
            me.collision:present()
            me.phase_init = 0
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: BulletState
            if me.phase_init == 0 then
                if c.hit_flags ~= 0 then
                    local v = s.variant
                    me.element = s.elem
                    me:setup_collision(collision.attack, collision.hits_navis, v.hit_mod)
                    c:set_hit_effect(nil)
                    c:set_region(v.region)
                    if v.effect then
                        battle.region_effects(me.panel_x, me.panel_y, v.region, me.alliance, v.effect, me.pos.z)
                    end
                    if v.sound then
                        battle.play_sound(v.sound)
                    end
                    me.phase_init = 4
                    c:present()
                    return
                end
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) then
                    c:set_region(nil)
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x = nx
                c.panel_x = nx
                me:set_coordinates_from_panel()
                c:present()
            else
                c:set_region(nil)
                me:set_lifecycle("destroy")
            end
        else
            me:destroy()
        end
    end,
}

type SpreaderState = {
    phase: number,
    timer: number,
}

function spreader.action(spec: { id: string, delay: number, z: number, shot: BulletVariant }): Action
    local shot = spec.shot
    local z_fixed = spec.z * 0x10000
    return new.action {
        id = spec.id,
        state = {
            phase = "u8",
            timer = "u16",
        },
        update = function(me: Object, s: SpreaderState)
            if me.step_init == 0 then
                me:set_animation(anims.buster_shoot(me))
                me:open_counter_window()
                me:set_status("using_action", true)
                local pos = me.pos
                battle.effect(Vec3.new(pos.x, pos.y, int.i32(pos.z + z_fixed)), MUZZLE_FLASH, me.alliance)
                s.phase = 0
                s.timer = 0
                me.step_init = 4
                return
            end

            if s.phase == 0 then
                if me.sprite.steps >= 3 then
                    battle.play_sound(FIRE_SOUND)
                    local tx = me.panel_x + me.facing
                    if field.valid(tx, me.panel_y) then
                        local b = battle.spawn(PROBER_KIND)
                        if b then
                            b.alliance, b.flip = me.alliance, me.flip
                            b.panel_x, b.panel_y = tx, me.panel_y
                            b.element = 0
                            b:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                            local bs = b.state :: BulletState
                            bs.variant = shot
                            bs.elem = me.attack_element
                        end
                    end
                    s.phase = 1
                    s.timer = 15
                end
            else
                s.timer -= 1
                if s.timer == 0 then
                    me.related1 = nil
                    me.overlay = nil
                    me:exit_attack()
                end
            end
        end,
    }
end

return spreader
