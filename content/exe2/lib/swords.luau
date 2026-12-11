--!strict
-- EXE2's sword actions (AE2E `em00atk[4]` `0x080868CA` & `StepSwrd` `em00atk[34]` `0x08087FDC`):
--   - `swords.slash`: anim `7` (`22t`, strikes on Tick 8) -> anim `8` (`7t`) -> exit on Tick 29!
--   - `swords.step_slash`: checks `(x + 2*facing, y)` (`0x10000` solid, `0x38000000` unoccupied);
--     if blocked/hole/off-grid, plays warp-out `5` (`4t`) -> warp-in `4` (`4t`) in place;
--     else teleports 2 panels ahead, slashes (`22t` + `7t`), and warps back (`4t` + `4t`)!

local anims = require("./anims")
local api = require("../rules/api")
local attachment = require("../objects/attachment")
local hitbox = require("./hitbox")
local sparks = require("./sparks")

local sword_sprite = asset.sprite("sword")
local WARP_BEAM_SPRITE = asset.sprite("navi-warp-beam") -- AE2E `Eff00[0x16/0x17]`: `"14-0e"` `anim 2/3`

local swords = {}

swords.blade = attachment.look { sprite = sword_sprite, palette = 0 }
swords.fire_blade = attachment.look { sprite = asset.sprite("fire-sword"), palette = 0 }
swords.aqua_blade = attachment.look { sprite = asset.sprite("aqua-sword"), palette = 0 }
swords.elec_blade = attachment.look { sprite = asset.sprite("elec-sword"), palette = 0 }
swords.wood_blade = attachment.look { sprite = sword_sprite, palette = 0 }
swords.life_blade = attachment.look { sprite = sword_sprite, palette = 0 }
swords.swing = asset.sound("sword-swing")
swords.big_swing = asset.sound("big-sword-swing")

local STEP_DEPART_FX = new.effect { sprite = WARP_BEAM_SPRITE, anim = 2, palette = 0, steps = 4 }
local STEP_ARRIVE_FX = new.effect { sprite = WARP_BEAM_SPRITE, anim = 3, palette = 0, steps = 4 }

local STEP_REQUIRE = 0x00010000
local STEP_FORBID = 0x3F800000

local function spawn_sword_hit(me: Object, x: number, y: number, z: number, h: SwordHit, word: number)
    local elem = bit32.band(me.attack_element, 0x07)
    local spark = if elem == 0 then sparks.shock else sparks.of_element(elem)
    hitbox.spawn(me, {
        panel_x = x,
        panel_y = y,
        element = me.attack_element,
        z = z,
        region = h.region,
        hit_effect = spark,
        target = h.collision.hits,
        self_type = h.collision.is,
        damage = bit32.band(word, 0xFFFF),
        stamina = bit32.rshift(word, 16),
        hit_mod = h.hit_mod,
        status = h.status,
        bug = h.bug or 0,
        bug_arg = h.bug_arg or 0,
    })
end

local function execute_strike(me: Object, spec: SlashSpec)
    local x, y = me.panel_x + me.facing, me.panel_y
    local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
    local z = int.i32(me.pos.z + 0x08_0000)
    spawn_sword_hit(me, x, y, z, spec.hit, word)
    if spec.second_hit then
        local second = spec.second_hit
        spawn_sword_hit(me, x, y, z, {
            region = second.region,
            collision = second.collision,
            hit_mod = spec.hit.hit_mod,
            status = spec.hit.status,
            bug = spec.hit.bug,
            bug_arg = spec.hit.bug_arg,
        }, word)
    end
    if spec.effect then
        local cx, cy = field.center(me.panel_x, y)
        local fx_x = int.i32(cx + me.facing * 0x28_0000)
        battle.effect(Vec3.new(fx_x, cy, z), spec.effect, bit32.bxor(me.alliance, me.flip), spec.effect_palette or 0)
    end
end

type SlashState = { timer: number, swings_left: number, stage: number, fizzle: boolean }

function swords.slash(spec: SlashSpec & { normal_only: boolean? }): Action
    return new.action {
        id = spec.id,
        state = { timer = "u16", swings_left = "u8", stage = "u8", fizzle = "bool" },
        args = spec,
        update = function(me: Object, s: SlashState)
            if me.step_init == 0 then
                -- AE2E `0x080868AE..0x080868C8`: FtrSword/KngtSwrd/HeroSwrd require Normal Style!
                if spec.normal_only and api.style_type(me.alliance) ~= "normal" then
                    api.start_fizzle(me)
                    s.timer = 0
                    s.fizzle = true
                    me.step_init = 4
                    return
                end
                s.fizzle = false
                s.swings_left = spec.swings or 1
                s.stage = 0
                s.timer = 0
                me:set_animation(anims.SWORD_SWING)
                me:open_counter_window()
                me:set_status("using_action", true)
                local b_anim = if spec.blade_anim then spec.blade_anim(me) else 0
                attachment.attach(me, spec.blade, "related", b_anim)
                battle.play_sound(spec.sound)
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.fizzle then
                if s.timer >= 10 then
                    me:exit_attack()
                end
                return
            end
            if s.stage == 0 then
                if s.timer == 8 then
                    execute_strike(me, spec)
                elseif s.timer >= 22 then
                    s.swings_left -= 1
                    if s.swings_left > 0 then
                        s.timer = 0
                        me.related1 = nil
                        me:set_animation(anims.SWORD_SWING)
                        local b_anim = if spec.blade_anim then spec.blade_anim(me) else 0
                        attachment.attach(me, spec.blade, "related", b_anim)
                        battle.play_sound(spec.sound)
                    else
                        s.stage = 1
                        s.timer = 0
                        me.related1 = nil
                        me:set_animation(anims.SWORD_RECOVER)
                    end
                end
            else
                if s.timer >= 7 then
                    me.related1 = nil
                    me.overlay = nil
                    me:exit_attack()
                end
            end
        end,
    }
end

type StepSlashState = {
    timer: number,
    swings_left: number,
    stage: number,
    orig_x: number,
    orig_y: number,
    stepped: boolean,
}

function swords.step_slash(spec: SlashSpec): Action
    return new.action {
        id = spec.id,
        state = { timer = "u16", swings_left = "u8", stage = "u8", orig_x = "u8", orig_y = "u8", stepped = "bool" },
        args = spec,
        update = function(me: Object, s: StepSlashState)
            if me.step_init == 0 then
                me:open_counter_window()
                me:set_status("using_action", true)
                s.orig_x, s.orig_y = me.panel_x, me.panel_y
                s.timer = 0
                local tx, ty = me.panel_x + 2 * me.facing, me.panel_y
                if me:can_move() and field.valid(tx, ty) and field.check(tx, ty, STEP_REQUIRE, STEP_FORBID) then
                    s.stepped = true
                    s.swings_left = spec.swings or 1
                    s.stage = 0
                    me:reserve_panel(s.orig_x, s.orig_y)
                    me.future_panel_x, me.future_panel_y = s.orig_x, s.orig_y
                    battle.effect(Vec3.new(me.pos.x, me.pos.y, int.i32(me.pos.z + 0x10_0000)), STEP_DEPART_FX)
                    me.panel_x, me.panel_y = tx, ty
                    me:set_coordinates_from_panel()
                    me:update_collision_panels()
                    battle.effect(Vec3.new(me.pos.x, me.pos.y, int.i32(me.pos.z + 0x10_0000)), STEP_ARRIVE_FX)
                    me:set_animation(anims.SWORD_SWING)
                    local b_anim = if spec.blade_anim then spec.blade_anim(me) else 0
                    attachment.attach(me, spec.blade, "related", b_anim)
                    battle.play_sound(spec.sound)
                else
                    s.stepped = false
                    s.stage = 2
                    me:set_animation(anims.MOVE_DEPART)
                end
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.stage == 0 then
                if s.timer == 8 then
                    execute_strike(me, spec)
                elseif s.timer >= 22 then
                    s.swings_left -= 1
                    if s.swings_left > 0 then
                        s.timer = 0
                        me.related1 = nil
                        me:set_animation(anims.SWORD_SWING)
                        local b_anim = if spec.blade_anim then spec.blade_anim(me) else 0
                        attachment.attach(me, spec.blade, "related", b_anim)
                        battle.play_sound(spec.sound)
                    else
                        s.stage = 1
                        s.timer = 0
                        me.related1 = nil
                        me:set_animation(anims.SWORD_RECOVER)
                    end
                end
            elseif s.stage == 1 then
                if s.timer >= 7 then
                    s.stage = 2
                    s.timer = 0
                    me.related1 = nil
                    me:set_animation(anims.MOVE_DEPART)
                end
            elseif s.stage == 2 then
                if s.timer >= 4 then
                    s.stage = 3
                    s.timer = 0
                    if s.stepped then
                        me:unreserve_panel(s.orig_x, s.orig_y)
                        me.panel_x, me.panel_y = s.orig_x, s.orig_y
                        me:set_coordinates_from_panel()
                        me:update_collision_panels()
                    end
                    me:set_animation(anims.MOVE_ARRIVE)
                end
            else
                if s.timer >= 4 then
                    me.related1 = nil
                    me.overlay = nil
                    me:exit_attack()
                end
            end
        end,
    }
end

return swords
