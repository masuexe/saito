--!strict
-- EXE3 Navi Chips: JapanMan V1-V5 (`0x129..0x12D`), ROM-verified against A6BE `bn3.gba`.

local collision = require("../../rules/collision")
local h = require("./helpers")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")

-- =============================================================================
-- 16. JapanMan (V1-V5, 0x129..0x12D): A6BE Actor 0x61 (`0x080D391C..0x080D3CE6`).
--     Stays on USER's panel (`with_sprite`, aborts to `LEAVE` if hole!).
--     3-thrust base flurry (`48t`, every `16t`, `regions.wide` at `(x+2*dir, y)`,
--     `collision.piercing_slash` `0x2B`, `sparks.heavy` `0x09`, `hit_mod = 1`, SFX `0x132`);
--     alternating `A`/`B` mashing (`0x080D3C4E`) extends flurry in 2 stages (`>=6` -> `+1`,
--     `>=8` -> `+2`, then `>=3` during bonus -> `+1`, up to `6` flurry hits total!),
--     followed by `20t` `anim 0` pause -> `12t` 3-tile forward finisher (`x+1..3*dir`
--     every `4t`, `collision.piercing_slash`, `sparks.heavy` `0x09`, `hit_mod = 3`, SFX `0x131`)
--     -> `30t` `anim 0` post-wait -> `LEAVE`!
-- =============================================================================
type JapanState = {
    stage: number, -- 0=wait(31t), 1=base(48t), 2=bonus1(16/32t), 3=bonus2(16t), 4=pause(20t), 5=finisher(12t), 6=post(30t)
    timer: number,
    step_cd: number,
    mash_count: number,
    expect_b: boolean,
    fin_step: number,
}

type JapanFinHitState = { ticks: number }

local JAPAN_FINISHER_HIT_KIND = new.kind {
    id = "navis/japanman-finisher-hit",
    pool = "attack",
    state = { ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x16_0000)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.slash, collision.hits_navis, 3)
            local c = me.collision
            c.hits_while_dimmed = true
            c.element = 0
            c:set_hit_effect(sparks.heavy)
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:set_region(regions.single)
            c:present()
            ;(me.state :: JapanFinHitState).ticks = 5
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            local s = me.state :: JapanFinHitState
            s.ticks -= 1
            if battle.over() or c.hit_flags ~= 0 or s.ticks == 0 then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            c:present()
        else
            me:destroy()
        end
    end,
}

local function poll_japan_mash(me: Object, s: JapanState)
    local owner = battle.player(me.alliance)
    if not owner then
        return
    end
    if not s.expect_b and owner:dimmed_held("a") then
        s.expect_b = true
        s.mash_count += 1
    elseif s.expect_b and owner:dimmed_held("b") then
        s.expect_b = false
        s.mash_count += 1
    end
end

local function tick_japan_flurry(me: Object, s: JapanState): boolean
    s.timer -= 1
    if s.timer == 0 then
        return false
    end
    s.step_cd -= 1
    if s.step_cd == 0 then
        s.step_cd = 16
        battle.play_sound(h.SPEAR_FLURRY_SOUND)
        local fx = me.panel_x + me.facing * 2
        if field.valid(fx, me.panel_y) then
            -- ROM 0x080D3CA6: `0x2B2C0904` -> `regions.wide`, `sparks.heavy` (`0x09`), `collision.piercing_slash`, `hit_mod = 1`!
            h.dim_hitbox(me, {
                panel_x = fx,
                panel_y = me.panel_y,
                element = 0,
                z = 0x16_0000,
                region = regions.wide,
                hit_effect = sparks.heavy,
                target = collision.hits_navis,
                self_type = collision.slash,
                damage = me.damage,
                stamina = me.stamina,
                hit_mod = 1,
            })
        end
    end
    return true
end

local JAPANMAN_KIND = new.kind {
    id = "navis/japanman-controller",
    pool = "effect",
    state = {
        stage = "u8",
        timer = "u8",
        step_cd = "u8",
        mash_count = "u8",
        expect_b = "bool",
        fin_step = "u8",
    },
    update = h.navi_phases {
        name = "JapanMan",
        appear = h.appear_alpha(h.JAPANMAN_SPRITE, false, function(me: Object, t: number)
            if t == 0 then
                h.spawn_synced_overlay(me, h.JAPANMAN_SPRITE, 7, { flip = bit32.bxor(me.alliance, 1) })
            end
        end),
        effect = function(me: Object)
            local s = me.state :: JapanState
            if me.phase_init == 0 then
                if not h.user_panel_solid(me) then
                    h.end_navi(me)
                    return
                end
                s.stage = 0
                s.timer = 30
                s.step_cd = 1
                s.mash_count = 0
                s.expect_b = false
                s.fin_step = 0
                me.phase_init = 4
            end
            if s.stage == 0 then
                if s.timer > 0 then
                    s.timer -= 1
                else
                    h.set_navi_anim(me, 6)
                    s.stage = 1
                    s.timer = 48
                    s.step_cd = 1
                end
            elseif s.stage == 1 then
                poll_japan_mash(me, s)
                if not tick_japan_flurry(me, s) then
                    if s.mash_count >= 8 then
                        s.timer = 32
                        s.step_cd = 1
                        s.mash_count = 0
                        s.stage = 2
                    elseif s.mash_count >= 6 then
                        s.timer = 16
                        s.step_cd = 1
                        s.mash_count = 0
                        s.stage = 2
                    else
                        h.set_navi_anim(me, 0)
                        s.timer = 20
                        s.stage = 4
                    end
                end
            elseif s.stage == 2 then
                poll_japan_mash(me, s)
                if not tick_japan_flurry(me, s) then
                    if s.mash_count >= 3 then
                        s.timer = 16
                        s.step_cd = 1
                        s.mash_count = 0
                        s.stage = 3
                    else
                        h.set_navi_anim(me, 0)
                        s.timer = 20
                        s.stage = 4
                    end
                end
            elseif s.stage == 3 then
                if not tick_japan_flurry(me, s) then
                    h.set_navi_anim(me, 0)
                    s.timer = 20
                    s.stage = 4
                end
            elseif s.stage == 4 then
                s.timer -= 1
                if s.timer == 0 then
                    h.set_navi_anim(me, 5)
                    battle.play_sound(h.SPEAR_FINISH_SOUND)
                    s.timer = 12
                    s.step_cd = 1
                    s.fin_step = 0
                    s.stage = 5
                end
            elseif s.stage == 5 then
                -- ROM 0x080D3B48..0x080D3B98: 3 sequential forward tiles every 4t (`0x2B2C0901`, `hit_mod = 3`)!
                s.timer -= 1
                if s.timer == 0 then
                    h.set_navi_anim(me, 0)
                    s.timer = 30
                    s.stage = 6
                else
                    s.step_cd -= 1
                    if s.step_cd == 0 then
                        s.step_cd = 4
                        s.fin_step += 1
                        if s.fin_step <= 3 then
                            local fx = me.panel_x + me.facing * s.fin_step
                            if field.valid(fx, me.panel_y) then
                                local fh = battle.spawn(JAPAN_FINISHER_HIT_KIND)
                                if fh then
                                    fh.panel_x, fh.panel_y = fx, me.panel_y
                                    fh.alliance, fh.flip = me.alliance, me.flip
                                    fh.run_while_dimmed = true
                                    fh:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                                end
                            end
                        end
                    end
                end
            else
                s.timer -= 1
                if s.timer == 0 then
                    h.end_navi(me)
                    return
                end
            end
            me:update_sprite_while_dimmed()
        end,
        leave = h.leave_alpha(31, 0),
    },
}

local japanman_hook = h.simple_hook(JAPANMAN_KIND)

return {
    -- JapanMan V1-V5 (0x129..0x12D; 3-6 A/B mash flurry + 1 finisher across all tiers!)
    japanman = h.navi_chip({ "Y" }, "null", "sword", 40, 82, 2, japanman_hook),
    japanmnv2 = h.navi_chip({ "Y" }, "null", "sword", 45, 85, 3, japanman_hook),
    japanmnv3 = h.navi_chip({ "Y" }, "null", "sword", 50, 88, 4, japanman_hook),
    japanmnv4 = h.navi_chip({ "Y" }, "null", "sword", 55, 91, 4, japanman_hook),
    japanmnv5 = h.navi_chip({ "Y" }, "null", "sword", 60, 94, 4, japanman_hook, "giga"),
}
