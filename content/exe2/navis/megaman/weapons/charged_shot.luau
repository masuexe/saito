--!strict
-- MegaMan's authentic EXE2 Charge Shots, verified against `AE2E` (`0x08089254` & `0x08089380`) & `AE2J` + mGBA oracle:
--   - `Shadow` override (`0x08089266`): when `shadow_ticks > 0`, ANY Style's Charge Shot fires `StepSwrd` for `80` Null!
--   - Null (`Normal` & `HubStyle`, `0x08085A98`, `0x0808651C`, `0x080865B4`): `5x` uncharged Buster (`5..25` Normal, `10..50` HubStyle),
--     SFX `0x6E` (`buster-shot`), `10`f A-button chip lockout on natural recovery; disabled when `buster_charge == 1` (`stats.charge == 0`).
--   - `elec`: `ZapRing` (`0x08087244`, `Atk16` `0x080A7D14`) -> `10 / 20 / 30` Elec, `8` px/f (`sub=0`), `1`f startup, `90`f paralyze (`0x0808309C`), `0`f lockout.
--   - `heat`: Flamethrower (`0x08087058`, `Atk0C` `0x080A6D10`) -> `50 / 70 / 100` Fire (`3` panels ahead piercing, `6`f per-segment spawn delay, `30`f lock + `30`f A-lockout).
--   - `aqua`: `Bubbler` (`0x080866C0`) -> `30 / 40 / 50` Aqua (`regions.long` splashes `1` panel behind hit, no crack, `15`f recovery + `15`f A-lockout).
--   - `wood`: `Twister` (`0x08087D1A`, `Atk49` `0x080AE8D8`) -> `10 / 15 / 20` × `8` hits Wood (`2` panels ahead, every `4`f, `hit_mod = 1` flinch without mercy, `8`f A-lockout).

local anims = require("../../../lib/anims")
local api = require("../../../rules/api")
local attachment = require("../../../objects/attachment")
local bullet = require("../../../objects/bullet")
local collision = require("../../../rules/collision")
local element = require("@exelib/element")
local projectile = require("../../../lib/projectile")
local regions = require("@exelib/regions")
local shot = require("../../../objects/projectile")
local sparks = require("../../../lib/sparks")
local statuses = require("../../../rules/status")
local swords = require("../../../lib/swords")

local charged_shot = {}

local SHOOT, RECOVER = 0x0, 0x4
local SHOT_Z = 0x18_0000

-- Exact total charge frames (`10f` startup + `ceil(65535 / inc)`) from `AE2E` `ChargeSpeedTable` (`0x08089380`):
local NULL_CHARGE_TICKS: { number } = { 0, 171, 141, 111, 71, 71 }
local ELEC_CHARGE_TICKS: { number } = { 181, 151, 131, 111, 91, 91 }
local HEAT_CHARGE_TICKS: { number } = { 141, 121, 101, 81, 61, 61 }
local AQUA_CHARGE_TICKS: { number } = { 121, 101, 81, 61, 41, 41 }
local WOOD_CHARGE_TICKS: { number } = { 171, 141, 111, 81, 61, 61 }

-- Elemental Charge Shot damage tables strictly by `style_level` (`1..3` = V1..V3), ignoring `buster_attack`:
local ELEC_DAMAGE: { number } = { 10, 20, 30 }
local HEAT_DAMAGE: { number } = { 50, 70, 100 }
local AQUA_DAMAGE: { number } = { 30, 40, 50 }
local WOOD_DAMAGE: { number } = { 10, 15, 20 }

local CHARGE_SHOT_SOUND = asset.sound("buster-shot") -- AE2E `0x0808651C`: SFX `0x6E` (both uncharged & charged MegaBuster)
local BUBBLER_FIRE_SOUND = asset.sound("spreader") -- ROM 0x7D
local BUBBLER_SPLASH_SOUND = asset.sound("freeze") -- ROM 0xAE
local FLAME_SOUND = asset.sound("flamethrower") -- ROM 0x82
local ZAPRING_SOUND = asset.sound("zapring") -- ROM 0xB0
local TWISTER_SOUND = asset.sound("twister") -- ROM 0xC9

local FLAME_ARM = attachment.look { sprite = asset.sprite("flamethrower-arm"), palette = 0 } -- AE2E `0x0808708E`: `0c-24` (anim 0 windup, anim 1 hold)
local FLAME_SPRITE = asset.sprite("flamethrower") -- `0c-25` (1 anim: `0:6L`)
local ZAPRING_ARM = attachment.look { sprite = asset.sprite("yoyo-arm"), palette = 0 } -- AE2E `0x08087284`: `0c-2b` shared ZapRing/Yo-Yo arm
local ZAPRING_SPRITE = asset.sprite("zapring-ring") -- AE2E `0x080A7D40`: `10-06` ZapRing projectile
local TWISTER_ARM = attachment.look { sprite = asset.sprite("twister"), palette = 0 } -- AE2E `0x08087D5C`: `0c-18` (anims 0..3)
local TORNADO_SPRITE = asset.sprite("tornado") -- AE2E `0x080AE91C`: `0c-2e` (anim 0, pal 3 = Wood green)

local MUZZLE_FLASH = new.effect { sprite = asset.sprite("spreader-muzzle"), anim = 0, palette = 0, steps = 7 }
local AQUA_SPLASH_FX = new.effect { sprite = asset.sprite("bubbler-burst"), anim = 0, palette = 0, steps = 26 }
local WIDE_SLASH_FX = new.effect { sprite = asset.sprite("dash"), anim = 0, palette = 0, steps = 15 }

local SWORD_NULL_BYTE = element.byte("null", { "sword" })

-- `Shadow` Charge Shot Override (`AE2E` `0x08089266`): `StepSwrd` (`Chip 32`) for `80` Null Sword damage!
local SHADOW_STEPSWRD_ACTION = swords.step_slash {
    id = "megaman/charged-shot/shadow-stepswrd",
    blade = swords.blade,
    sound = swords.swing,
    hit = {
        region = regions.tall,
        collision = { is = collision.slash, hits = collision.hits_navis },
        hit_mod = 3,
    },
    effect = WIDE_SLASH_FX,
}

local function check_shadow_override(navi: Object): Action?
    if api.state(navi.alliance).shadow_ticks > 0 then
        navi.attack_damage = 80
        navi.attack_element = SWORD_NULL_BYTE
        navi.charged = 1
        navi.extra = 0
        navi.hit_param = 0
        navi.attack_lockout = 0
        return SHADOW_STEPSWRD_ACTION
    end
    return nil
end

local function style_damage(table_dmg: { number }, side: number): number
    local lv = api.style_level(side)
    return table_dmg[math.clamp(lv, 1, #table_dmg)]
end

local NULL_SHOT = shot.variant {
    id = "megaman/charged-shot/null",
    collision = { is = collision.attack, hits = collision.hits_navis },
    hit_mod = 0,
    element = "null",
    spark = sparks.charged,
}

local BUBBLER_BULLET = bullet.variant {
    region = regions.long,
    hit_mod = 3,
    effect = AQUA_SPLASH_FX,
    sound = BUBBLER_SPLASH_SOUND,
}

local function hit_spark_at_torso(me: Object)
    local saved = me.pos
    me.pos = Vec3.new(saved.x, saved.y, SHOT_Z)
    me:hit_spark()
    me.pos = saved
end

-- =============================================================================
-- Heat Style: Flamethrower (`AE2E` `0x08087058`: 50 / 70 / 100 Fire, 3 panels ahead piercing, 30f lock)
-- =============================================================================
type FlameState = {
    ticks: number,
    duration: number,
    remain: number,
    chained: boolean,
}

local FLAME_X_SHIFT: { [number]: number } = { [1] = 16, [2] = 8, [3] = 0 }

local FLAME_KIND: Kind

local function spawn_flame_segment(owner: Object, x: number, y: number, damage: number, remain: number, duration: number)
    if not field.valid(x, y) or duration <= 0 then
        return
    end
    local o = battle.spawn(FLAME_KIND)
    if not o then
        return
    end
    o.panel_x, o.panel_y = x, y
    o.alliance, o.flip = owner.alliance, owner.flip
    o.element = 1 -- fire
    o:set_damage_word(damage)
    local fs = o.state :: FlameState
    fs.remain = remain
    fs.duration = duration
end

FLAME_KIND = new.kind {
    id = "megaman/charged-shot/flamethrower",
    pool = "attack",
    state = {
        ticks = "u16",
        duration = "u16",
        remain = "u8",
        chained = "bool",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: FlameState
            me.visible = true
            local sprite = me.sprite
            sprite:load(FLAME_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            local shift = (FLAME_X_SHIFT[s.remain] or 0) * me.facing * 0x1_0000
            local p = me.pos
            me.pos = Vec3.new(p.x - shift, p.y, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.piercing, collision.hits_navis, 3)
            local c = me.collision
            c.element = 1 -- fire
            c:set_hit_effect(sparks.fire)
            -- AE2E `Atk0C_Flamethrower` (`0x080A6D96` -> `0x080A6E1C..30`): hitbox starts DISABLED until 6f spawn anim finishes!
            c:set_region(nil)
            c:present()
            s.ticks = 0
            s.chained = false
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            hit_spark_at_torso(me)
            local s = me.state :: FlameState
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            if battle.over() or s.duration <= 0 then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if not s.chained and s.ticks >= 6 then
                s.chained = true
                c:set_region(regions.single)
                if s.remain > 1 then
                    spawn_flame_segment(me, me.panel_x + me.facing, me.panel_y, me.damage, s.remain - 1, s.duration)
                end
            end
            s.ticks += 1
            s.duration -= 1
            me:update_sprite()
            c:present()
        else
            me:destroy()
        end
    end,
}

-- =============================================================================
-- Elec Style: ZapRing (`AE2E` `0x08087244`, `Atk16` `0x080A7D14`: 10/20/30 Elec, `sub=0` = 8 px/f, 90f paralyze)
-- =============================================================================
type ZapState = { vx: number }

local ZAPRING_SPEED = 8 * 0x1_0000

local ZAPRING_KIND = new.kind {
    id = "megaman/charged-shot/zapring",
    pool = "attack",
    state = { vx = "i32" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: ZapState
            me.visible = true
            local sprite = me.sprite
            sprite:load(ZAPRING_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = 0
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            local p = me.pos
            me.pos = Vec3.new(p.x, p.y, SHOT_Z)
            s.vx = ZAPRING_SPEED * me.facing
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 0)
            local c = me.collision
            c.element = 3 -- elec
            c:set_hit_effect(sparks.elec)
            c.status_base = statuses.paralyze -- AE2E `Atk16` `0x080A7D82` -> `0x0808309C`: 90f paralyze!
            c:set_region(regions.single)
            c:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            local s = me.state :: ZapState
            if battle.over() or c.hit_flags ~= 0 then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local p = me.pos
            me.pos = Vec3.new(p.x + s.vx, p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_collision_panels()
            me:update_sprite()
            c:present()
        else
            me:destroy()
        end
    end,
}

local function spawn_zapring(owner: Object, damage: number)
    local x = owner.panel_x + owner.facing
    if not field.valid(x, owner.panel_y) then
        return
    end
    local o = battle.spawn(ZAPRING_KIND)
    if not o then
        return
    end
    o.panel_x, o.panel_y = x, owner.panel_y
    o.alliance, o.flip = owner.alliance, owner.flip
    o.element = 3
    o:set_damage_word(damage)
end

-- =============================================================================
-- Wood Style: Twister (`AE2E` `0x08087D1A` + `0x080AE8D8`: 10 / 15 / 20 × 8 non-flinching Wood hits 2 panels ahead)
-- =============================================================================
type TwisterState = { tick: number, hits_done: number }

local TWISTER_KIND = new.kind {
    id = "megaman/charged-shot/twister",
    pool = "attack",
    state = { tick = "u16", hits_done = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: TwisterState
            me.visible = true
            local sprite = me.sprite
            sprite:load(TORNADO_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = 3 -- Wood green tornado (`0x080AE97C[1]`)
            me.anim, me.anim_loaded = 0, 0xFF -- AE2E `0x080AE930`: `0c-2e` anim 0
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me:set_coordinates_from_panel()
            local p = me.pos
            me.pos = Vec3.new(p.x, p.y, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            -- AE2E `Atk49_TornadoVortex` (`0x080AE956`): `hit_mod = 1` (flinch without mercy invincibility, 8 hits over 32f)!
            me:setup_collision(collision.attack, collision.hits_navis, 1)
            me.collision.element = 4 -- wood
            me.collision:set_hit_effect(sparks.wood)
            me.collision:set_region(nil)
            me.collision:present()
            s.tick = 0
            s.hits_done = 0
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            hit_spark_at_torso(me)
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: TwisterState
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            if s.tick % 4 == 0 and s.hits_done < 8 then
                s.hits_done += 1
                me:reset_collision_types(collision.attack, collision.hits_navis, 1)
                c.element = 4
                c:set_hit_effect(sparks.wood)
                c:set_region(regions.single)
            elseif s.tick % 4 == 1 then
                c:set_region(nil)
            end
            s.tick += 1
            if s.tick >= 32 then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
            c:present()
        else
            me:destroy()
        end
    end,
}

local function spawn_twister(owner: Object, per_hit_damage: number)
    local x = owner.panel_x + owner.facing * 2
    if not field.valid(x, owner.panel_y) then
        return
    end
    local o = battle.spawn(TWISTER_KIND)
    if not o then
        return
    end
    o.panel_x, o.panel_y = x, owner.panel_y
    o.alliance, o.flip = owner.alliance, owner.flip
    o.element = 4
    o:set_damage_word(per_hit_damage)
end

-- =============================================================================
-- Actions for Null, Heat, Aqua, Elec, and Wood Charge Shots
-- =============================================================================
type TimerState = { timer: number }

local NULL_ACTION = new.action {
    id = "megaman/charged-shot/action",
    state = { timer = "i16" },
    update = function(me: Object, s: TimerState)
        local step = me.step
        if step == SHOOT then
            if me.step_init == 0 then
                me:set_animation(anims.buster_shoot(me))
                me.step_init = 4
                me:set_status("using_action", true)
                s.timer = 0
            end
            if s.timer == 2 then
                battle.play_sound(CHARGE_SHOT_SOUND)
                me.attack_count = projectile.fire(me, { variant = NULL_SHOT, damage = me.attack_damage, z = SHOT_Z })
                me.step = RECOVER
                me.step_init = 0
                return
            end
            s.timer += 1
        elseif step == RECOVER then
            if me.step_init == 0 then
                s.timer = me.attack_count
                me.step_init = 4
            end
            if me:can_move() then
                local dir = me:held_direction()
                if dir ~= 0 and me:step_target(dir) ~= nil then
                    me.related1 = nil
                    me:exit_attack(true)
                    me:start_move(dir)
                    return
                end
            end
            s.timer -= 1
            if s.timer <= 0 then
                me.related1 = nil
                -- AE2E `ChipAct01_MegaBuster` (`0x080865B4`): natural recovery end sets `MegaManSetMinChipLockout(10)`!
                me.attack_lockout = 10
                me:exit_attack()
            end
        else
            error(string.format("charged shot phase %#x out of range", step))
        end
    end,
}

local HEAT_ACTION = new.action {
    id = "megaman/charged-shot/heat-action",
    state = { timer = "i16" },
    update = function(me: Object, s: TimerState)
        local step = me.step
        if step == 0x0 then
            if me.step_init == 0 then
                me:set_animation(anims.FLAMETHROWER)
                me.anim_loaded = 0xFF
                attachment.attach(me, FLAME_ARM, "related", 0)
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
            end
            s.timer += 1
            if s.timer >= 15 then
                me.step, me.step_init = 0x4, 0
            end
        elseif step == 0x4 then
            if me.step_init == 0 then
                me:set_animation(anims.FLAMETHROWER_HOLD)
                me.anim_loaded = 0xFF
                attachment.attach(me, FLAME_ARM, "related", 1)
                spawn_flame_segment(me, me.panel_x + me.facing, me.panel_y, me.attack_damage, 3, 30)
                s.timer = 0
                me.step_init = 4
            end
            if s.timer == 0 or s.timer == 15 then
                battle.play_sound(FLAME_SOUND)
            end
            s.timer += 1
            if s.timer >= 30 then
                me.related1 = nil
                -- AE2E `Action_Flamethrower` (`0x08087130`): `MegaManSetMinChipLockout(30)`!
                me.attack_lockout = 30
                me:exit_attack()
            end
        else
            error(string.format("Heat Flamethrower phase %#x out of range", step))
        end
    end,
}

local AQUA_ACTION = new.action {
    id = "megaman/charged-shot/aqua-action",
    state = { timer = "i16" },
    update = function(me: Object, s: TimerState)
        local step = me.step
        if step == SHOOT then
            if me.step_init == 0 then
                me:set_animation(anims.buster_shoot(me))
                me.anim_loaded = 0xFF
                battle.effect(me.pos, MUZZLE_FLASH, me.alliance)
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
            end
            if s.timer == 2 then
                battle.play_sound(BUBBLER_FIRE_SOUND)
                bullet.fire(me, me.panel_x + me.facing, me.panel_y, 0, BUBBLER_BULLET, 2, me.attack_damage)
                me.step, me.step_init = RECOVER, 0
                return
            end
            s.timer += 1
        elseif step == RECOVER then
            if me.step_init == 0 then
                s.timer = 15
                me.step_init = 4
            end
            s.timer -= 1
            if s.timer <= 0 then
                me.related1 = nil
                -- AE2E `ChipAct03_Spreader` (`0x0808677A`): `MegaManSetMinChipLockout(15)`!
                me.attack_lockout = 15
                me:exit_attack()
            end
        else
            error(string.format("Aqua Bubbler phase %#x out of range", step))
        end
    end,
}

local ELEC_ACTION = new.action {
    id = "megaman/charged-shot/elec-action",
    state = { timer = "i16" },
    update = function(me: Object, s: TimerState)
        local step = me.step
        if step == SHOOT then
            if me.step_init == 0 then
                me:set_animation(anims.ZAPRING)
                me.anim_loaded = 0xFF
                attachment.attach(me, ZAPRING_ARM, "related", 0)
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
            end
            -- AE2E `ChipAct17_ZapRing` (`0x0808726C` -> `0x080872BA`): fires immediately on frame 1 (next tick after init)!
            if s.timer == 1 then
                spawn_zapring(me, me.attack_damage)
                battle.play_sound(ZAPRING_SOUND)
                me.step, me.step_init = RECOVER, 0
                return
            end
            s.timer += 1
        elseif step == RECOVER then
            if me.step_init == 0 then
                s.timer = 20
                me.step_init = 4
            end
            s.timer -= 1
            if s.timer <= 0 then
                me.related1 = nil
                me:exit_attack()
            end
        else
            error(string.format("Elec ZapRing phase %#x out of range", step))
        end
    end,
}

local WOOD_ACTION = new.action {
    id = "megaman/charged-shot/wood-action",
    state = { timer = "i16" },
    update = function(me: Object, s: TimerState)
        local step = me.step
        if step == 0x0 then
            if me.step_init == 0 then
                me:set_animation(anims.TWISTER_WINDUP)
                me.anim_loaded = 0xFF
                attachment.attach(me, TWISTER_ARM, "related", 0)
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
            end
            s.timer += 1
            if s.timer >= 11 then
                me.step, me.step_init = 0x4, 0
            end
        elseif step == 0x4 then
            if me.step_init == 0 then
                me:set_animation(anims.TWISTER_OPEN)
                me.anim_loaded = 0xFF
                attachment.attach(me, TWISTER_ARM, "related", 1)
                s.timer = 0
                me.step_init = 4
            end
            s.timer += 1
            if s.timer >= 1 then
                me.step, me.step_init = 0x8, 0
            end
        elseif step == 0x8 then
            if me.step_init == 0 then
                me:set_animation(anims.TWISTER_HOLD)
                me.anim_loaded = 0xFF
                attachment.attach(me, TWISTER_ARM, "related", 2)
                spawn_twister(me, me.attack_damage)
                battle.play_sound(TWISTER_SOUND)
                s.timer = 0
                me.step_init = 4
            end
            s.timer += 1
            if s.timer >= 32 then
                me.step, me.step_init = 0xC, 0
            end
        elseif step == 0xC then
            if me.step_init == 0 then
                me:set_animation(anims.TWISTER_CLOSE)
                me.anim_loaded = 0xFF
                attachment.attach(me, TWISTER_ARM, "related", 3)
                s.timer = 0
                me.step_init = 4
            end
            s.timer += 1
            if s.timer >= 5 then
                me.related1 = nil
                -- AE2E `ChipAct30_Tornado` (`0x08087E54`): `MegaManSetMinChipLockout(8)`!
                me.attack_lockout = 8
                me:exit_attack()
            end
        else
            error(string.format("Wood Twister phase %#x out of range", step))
        end
    end,
}

-- =============================================================================
-- Weapon Definitions
-- =============================================================================
function charged_shot.setup(navi: Object): Action
    local shadow = check_shadow_override(navi)
    if shadow ~= nil then
        return shadow
    end
    local stats = battle.navi(navi.alliance)
    local mult: number = stats.buster_mult or 1
    if mult < 1 then
        mult = 1
    end
    -- AE2E `0x08085A98`: 5x multiplier (`5..25` in Normal, `10..50` in HubStyle — NOT 10x!).
    navi.attack_damage = (stats.attack + 1) * mult * 5
    navi.attack_element = 0
    navi.charged = 1
    navi.extra = 0
    navi.hit_param = 0
    navi.attack_lockout = 0
    return NULL_ACTION
end

charged_shot.weapon = new.weapon {
    id = "megaman/charged-shot",
    charge_ticks = NULL_CHARGE_TICKS,
    setup = charged_shot.setup,
}

charged_shot.elec = new.weapon {
    id = "megaman/charged-shot/elec",
    charge_ticks = ELEC_CHARGE_TICKS,
    setup = function(navi: Object): Action
        local shadow = check_shadow_override(navi)
        if shadow ~= nil then
            return shadow
        end
        navi.attack_damage = style_damage(ELEC_DAMAGE, navi.alliance)
        navi.attack_element = 3
        navi.charged = 1
        navi.extra = 0
        navi.hit_param = 0
        navi.attack_lockout = 0
        return ELEC_ACTION
    end,
}

charged_shot.heat = new.weapon {
    id = "megaman/charged-shot/heat",
    charge_ticks = HEAT_CHARGE_TICKS,
    setup = function(navi: Object): Action
        local shadow = check_shadow_override(navi)
        if shadow ~= nil then
            return shadow
        end
        navi.attack_damage = style_damage(HEAT_DAMAGE, navi.alliance)
        navi.attack_element = 1
        navi.charged = 1
        navi.extra = 0
        navi.hit_param = 0
        navi.attack_lockout = 0
        return HEAT_ACTION
    end,
}

charged_shot.aqua = new.weapon {
    id = "megaman/charged-shot/aqua",
    charge_ticks = AQUA_CHARGE_TICKS,
    setup = function(navi: Object): Action
        local shadow = check_shadow_override(navi)
        if shadow ~= nil then
            return shadow
        end
        navi.attack_damage = style_damage(AQUA_DAMAGE, navi.alliance)
        navi.attack_element = 2
        navi.charged = 1
        navi.extra = 0
        navi.hit_param = 0
        navi.attack_lockout = 0
        return AQUA_ACTION
    end,
}

charged_shot.wood = new.weapon {
    id = "megaman/charged-shot/wood",
    charge_ticks = WOOD_CHARGE_TICKS,
    setup = function(navi: Object): Action
        local shadow = check_shadow_override(navi)
        if shadow ~= nil then
            return shadow
        end
        navi.attack_damage = style_damage(WOOD_DAMAGE, navi.alliance)
        navi.attack_element = 4
        navi.charged = 1
        navi.extra = 0
        navi.hit_param = 0
        navi.attack_lockout = 0
        return WOOD_ACTION
    end,
}

return charged_shot
