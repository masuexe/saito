--!strict

local S = require("./shared")
local anims = S.anims
local attachment = S.attachment
local collision = S.collision
local hitbox = S.hitbox
local regions = S.regions
local sparks = S.sparks
local statuses = S.statuses
local swords = S.swords
local SWORD_HIT = S.SWORD_HIT
local SPR = S.SPR
local LOOKS = S.LOOKS
local FX = S.FX
local SFX = S.SFX
local push_target_one_panel = S.push_target_one_panel

-- =============================================================================
-- 5. LifeSrd1..3 (`290..292`): `400 / 500 / 600` Null `2x3` (`regions.wide_long`),
--    hilt `0c-00`, slash arc `0c-2a` `anim 0` (`lifeswrd-slash`), `SFX 0xD6`!
-- =============================================================================
local function make_lifesrd_action(id: string): Action
    return swords.slash {
        id = id,
        blade = swords.blade,
        hit = { region = regions.wide_long, collision = SWORD_HIT, hit_mod = 3 },
        effect = FX.life_slash,
        sound = swords.big_swing,
    }
end

-- =============================================================================
-- 6. Punch (`293`): AE2E `ChipAct52_Punch` (`0x08088E52`) + `Atk 0x8D` (`0x080B848C` `sub = 3`):
--    `6` row-traveling rocket-fist projectiles (`0c-13` `anim 1`, `8.0` px/f, `10`f apart, `SFX 0x7F`),
--    `Break + Confuse (180f) + 1-panel Knockback`, `hit_mod = 1` on all 6, `20`f lockout!
-- =============================================================================
local PUNCH_ROCKET_KIND = new.kind {
    id = "pa/punch-rocket",
    pool = "attack",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.fist_arm)
            -- AE2E `Atk8D` (`0x080B84DC..0x080B84EE`): `SpriteHasShadow`, `SpriteSetFlip(alliance)` (NO XOR!), `z = 0`.
            sp.shadow = "ground"
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.pushing_break, collision.hits_navis, 1)
            me.collision.status_base = statuses.confuse
            me.collision:set_hit_effect(sparks.breaking)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if c.hit_flags ~= 0 then
                push_target_one_panel(me, me.panel_x, me.panel_y)
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x08_0000), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type PunchPaState = { timer: number, hits: number }

local PUNCH_PA_ACTION = new.action {
    id = "punch/action",
    state = { timer = "u16", hits = "u8" },
    update = function(me: Object, s: PunchPaState)
        if me.step_init == 0 then
            me:set_animation(anims.PUNCH_COMBO)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, LOOKS.punch_arm, "related", 0)
            battle.play_sound(SFX.charge_shot)
            s.timer = 0
            s.hits = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.hits < 6 and s.timer >= 4 and (s.timer - 4) % 10 == 0 then
            s.hits += 1
            if s.hits > 1 then
                battle.play_sound(SFX.charge_shot)
            end
            local sx = me.panel_x + me.facing
            if field.valid(sx, me.panel_y) then
                local o = battle.spawn(PUNCH_ROCKET_KIND)
                if o then
                    o.panel_x, o.panel_y = sx, me.panel_y
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = 0
                    o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                end
            end
            if s.hits == 6 then
                me.related1 = nil
                me:set_animation(anims.PANLOUT_END)
            end
        end
        if s.hits >= 6 and s.timer >= 59 then
            me.related1 = nil
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 7. Curse (`294`): AE2E `ChipAct19_CurseShield` (`0x080873CA` `sub = 6`) + `Atk 0x4F` (`0x080AF1F0`):
--    `26`f guard (`0c-2f` `anim 0`, `SFX 0x8C`) + `6`f put-away (`anim 2`), `20`f lockout;
--    when struck, fires **3 simultaneous `500`-damage skulls across ALL 3 ROWS (`y = 1, 2, 3`)**
--    at `12.0` px/f (`anim 3` -> chomp `anim 4` + `SFX 0x111` on impact)!
-- =============================================================================
type CurseBiteState = { chomp_ticks: number }

local CURSE_BITE_KIND = new.kind {
    id = "pa/curse-bite",
    pool = "attack",
    state = { chomp_ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.crsshld)
            sp.shadow = "with_sprite"
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 3, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            ;(me.state :: CurseBiteState).chomp_ticks = 0
            if not me:create_collision() then
                me:free()
                return
            end
            -- AE2E `Atk4F` (`0x080AF268`): 0-damage probe while flying; deals `500` at `anim 4` keyframe (`tick 9`).
            me:setup_collision(collision.nothing, collision.hits_navis, 0)
            me.collision:set_hit_effect(nil)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            local s = me.state :: CurseBiteState
            if s.chomp_ticks > 0 then
                if not battle.dimmed() then
                    s.chomp_ticks -= 1
                    -- AE2E `0x080AF304..0x080AF328`: `0c-2f anim 4` keyframe (`flags & 0x01`) is at tick 9 (`1+7+1`).
                    if s.chomp_ticks == 3 then
                        hitbox.spawn(me, {
                            panel_x = me.panel_x,
                            panel_y = me.panel_y,
                            element = 0,
                            z = 0,
                            region = regions.single,
                            hit_effect = sparks.breaking,
                            target = collision.hits_navis,
                            self_type = collision.attack,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                        battle.play_sound(SFX.curse_bite)
                    end
                    me:update_sprite()
                end
                if s.chomp_ticks == 0 then
                    me.visible = false
                    me:set_lifecycle("destroy")
                end
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                me.anim, me.anim_loaded = 4, 0xFF
                s.chomp_ticks = 12
                me:update_sprite()
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x0C_0000), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type CurseActState = { timer: number, bit: boolean }

local CURSE_ACTION = new.action {
    id = "curse/action",
    state = { timer = "u16", bit = "bool" },
    update = function(me: Object, s: CurseActState)
        if me.step_init == 0 then
            me:set_animation(anims.idle(me))
            me:set_status("guard", true)
            me:set_status("using_action", true)
            attachment.attach(me, LOOKS.crsshld, "related", 0)
            battle.play_sound(SFX.shield)
            s.timer = 0
            s.bit = false
            me.step_init = 4
            return
        end
        s.timer += 1
        if not s.bit and s.timer <= 26 and me.collision.guard_dirs ~= 0 then
            s.bit = true
            me.related1 = nil
            me:set_status("guard", false)
            local sx = me.panel_x + me.facing
            local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            for ry = 1, 3 do
                if field.valid(sx, ry) then
                    local b = battle.spawn(CURSE_BITE_KIND)
                    if b then
                        b.panel_x, b.panel_y = sx, ry
                        b.alliance, b.flip = me.alliance, me.flip
                        b.element = 0
                        b:set_damage_word(word)
                    end
                end
            end
            s.timer = 26
        elseif not s.bit and s.timer == 26 then
            me:set_status("guard", false)
            attachment.attach(me, LOOKS.crsshld_end, "related", 0)
        end
        if s.timer >= 32 then
            me.related1 = nil
            me:set_status("guard", false)
            me:exit_attack()
        end
    end,
}


return {
    make_lifesrd_action = make_lifesrd_action,
    PUNCH_PA_ACTION = PUNCH_PA_ACTION,
    CURSE_ACTION = CURSE_ACTION,
}
