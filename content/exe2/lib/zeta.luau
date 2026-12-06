--!strict
-- EXE2 Zeta (300f = 5.0s) & Omega (600f = 10.0s) Program Advance runtime (`AE2E` `0x0808713C`, `0x080C34BC`, `0x08089254`):
--   - Non-dimming (`flags = 0x01`); grants `300`f (Zeta) or `600`f (Omega) of true Invis (`SFX 0x91`).
--   - Only pressing `A` fires the PA's internal chip (`B` still fires normal MegaBuster / Charge / Shield).
--   - Initial activation volley inherits `Atk+` bonus (`me.extra`); subsequent `A` presses reload base damage (`+0`).
--   - `Z/O-Canon1..3` (`tier = 1..3`, internal `267..269`): `15`f startup (`0c-01` + `anim 1` muzzle, `SFX 0x74`),
--     `Atk 0x15` (`0x080A7BAC`) **3-hit burst** (`hit_mod = 0, 0, 3` at `0`f, `+8`f, `+16`f with `14-04` sparks), `0`f lockout!
--   - `Z/O-Ball` (`tier = 4`, internal `314`): `300` Null `Break` (`0c-02` `anim 1`, `7`f throw `SFX 0x77`, `45`f arc),
--     breaks unoccupied solid panel or cracks occupied panel (`0x080085D0`), `14-02` `anim 1` + `SFX 0x7B`, `0`f lockout!
--   - `Z/O-Raton1..3` (`tier = 5..7`, internal `310..312`, `ChipAct43` `0x08088544`): **3-Ratton burst per `A`-press**
--     (`SFX 0xB0`), `52`f cooldown (`0x080885F4`), shootable `20/30/40` HP (`10-0d` `anim 0..2`, insta-killed by `Break`),
--     all 3 tiers moving smoothly at `4.0` px/f (`10`f/col, `6`f/row), `hit_mod = 2`!

local anims = require("./anims")
local api = require("../rules/api")
local attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local hitbox = require("./hitbox")
local regions = require("@exelib/regions")
local sparks = require("./sparks")

local zeta = {}

local CANNON_SPRITE = asset.sprite("cannon")
local BOMB_SPRITE = asset.sprite("bomb")
local IRON_BALL_SPRITE = asset.sprite("spreader-burst") -- AE2E `Atk05`: `"10-09"`
local RATTON_SPRITE = asset.sprite("ratton")

local CANNON_ARMS = {
    attachment.look { sprite = CANNON_SPRITE, palette = 0 },
    attachment.look { sprite = CANNON_SPRITE, palette = 1 },
    attachment.look { sprite = CANNON_SPRITE, palette = 2 },
}
local HELD_BOMB = attachment.look { sprite = BOMB_SPRITE, anim = 0, palette = 0 }

local CANNON_DAMAGES = { 40, 60, 80 }
local RATTON_DAMAGES = { 70, 80, 90 }
local RATTON_HPS = { 20, 30, 40 }

local CANNON_SOUND = asset.sound("cannon")
local THROW_SOUND = asset.sound("minibomb-throw")
local CRACK_SOUND = asset.sound("panel-crack")
local ZAPRING_SOUND = asset.sound("zapring")
local BLAST_SOUND = asset.sound("hit-bomb")
local INVIS_SOUND = asset.sound("invisible")

local MUZZLE_FX = new.effect { sprite = CANNON_SPRITE, anim = 1, palette = 0, steps = 28 }
local CANNON_SPARK_FX = new.effect { sprite = asset.sprite("cannon-spark"), anim = 0, palette = 0, steps = 26 }
local BALL_LAND_FX = new.effect { sprite = asset.sprite("hit-spark"), anim = 1, palette = 0, steps = 11 }
local BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 29 }

-- =============================================================================
-- 1. `Atk 0x15` (`0x080A7BAC`): Z-Canon1..3 / O-Canon1..3 3-Hit Burst Shot
-- =============================================================================
type ZCanonShotState = { stage: number, tick: number }

local Z_CANON_SHOT_KIND = new.kind {
    id = "zeta/z-canon-shot",
    pool = "attack",
    state = { stage = "u8", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = false
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            local s = me.state :: ZCanonShotState
            s.stage = 0
            s.tick = 0
            if not me:create_collision() then
                me:free()
                return
            end
            -- Hit 1 (`t = 0`f): `hit_mod = 0` (no mercy iframes so Hits 2 & 3 connect!)
            me:setup_collision(collision.attack, collision.hits_navis, 0)
            me.collision:set_hit_effect(nil)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: ZCanonShotState
            if s.stage == 0 then
                if c.hit_flags ~= 0 then
                    c:set_region(nil)
                    s.stage = 1
                    s.tick = 0
                    battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x18_0000), CANNON_SPARK_FX)
                    return
                end
                if battle.dimmed() then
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
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
                c.panel_x, c.panel_y = nx, me.panel_y
                c:present()
            else
                if battle.dimmed() then
                    return
                end
                s.tick += 1
                if s.tick == 8 or s.tick == 16 then
                    local hm = if s.tick == 16 then 3 else 0
                    hitbox.spawn(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0x16_0000,
                        region = regions.single,
                        hit_effect = nil,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = hm,
                    })
                    local dx = ((battle.rng_positive() % 31) - 15) * 0x01_0000
                    local dy = ((battle.rng_positive() % 31) - 15) * 0x01_0000
                    battle.effect(Vec3.new(int.i32(me.pos.x + dx), int.i32(me.pos.y + dy), 0x16_0000), CANNON_SPARK_FX)
                    if s.tick >= 16 then
                        me:set_lifecycle("destroy")
                    end
                end
            end
        else
            me:destroy()
        end
    end,
}

type ZCanonActState = { timer: number }

zeta.canon_action = new.action {
    id = "zeta/z-canon-fire",
    state = { timer = "u8" },
    update = function(me: Object, s: ZCanonActState)
        if me.step_init == 0 then
            local tier = math.clamp(me.attack_variant, 1, 3)
            me:set_animation(anims.CANNON_RAISE)
            me:open_counter_window()
            me:set_status("using_action", true)
            me.attack_lockout = 0
            attachment.attach(me, CANNON_ARMS[tier], "related", 0)
            battle.effect(me.pos, MUZZLE_FX, bit32.bxor(me.alliance, me.flip))
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 15 then
            local sx = me.panel_x + me.facing
            battle.play_sound(CANNON_SOUND)
            if field.valid(sx, me.panel_y) then
                local o = battle.spawn(Z_CANON_SHOT_KIND)
                if o then
                    o.panel_x, o.panel_y = sx, me.panel_y
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = 0
                    o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                end
            end
        elseif s.timer == 27 then
            me:set_animation(anims.CANNON_LOWER)
        elseif s.timer >= 32 then
            me.related1 = nil
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 2. `Atk 0x05` `sub = 5` (`0x080A6294`): Z-Ball / O-Ball 300-Damage Break Ball
-- =============================================================================
type ZBallState = { land_px: number, land_py: number, vx: number, vy: number, vz: number, ticks: number }

local Z_BALL_KIND = new.kind {
    id = "zeta/z-ball-shot",
    pool = "attack",
    state = { land_px = "i8", land_py = "i8", vx = "i32", vy = "i32", vz = "i32", ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(IRON_BALL_SPRITE)
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            local s = me.state :: ZBallState
            local end_x = (40 * s.land_px - 140) * 0x10000
            local end_y = (24 * s.land_py - 20) * 0x10000
            local flight = 45
            s.ticks = flight
            s.vx = math.floor((end_x - me.pos.x) / flight)
            s.vy = math.floor((end_y - me.pos.y) / flight)
            s.vz = 0x03_9800
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                return
            end
            local s = me.state :: ZBallState
            if s.ticks > 0 then
                local p = me.pos
                local nz = math.max(0, int.i32(p.z + s.vz))
                me.pos = Vec3.new(int.i32(p.x + s.vx), int.i32(p.y + s.vy), nz)
                s.vz = int.i32(s.vz - 0x2800)
                s.ticks -= 1
                me:update_sprite()
                return
            end
            local lx, ly = s.land_px, s.land_py
            local end_x = (40 * lx - 140) * 0x10000
            local end_y = (24 * ly - 20) * 0x10000
            me.pos = Vec3.new(end_x, end_y, 0)
            if field.valid(lx, ly) and field.solid(lx, ly) then
                battle.hitbox(me, {
                    panel_x = lx,
                    panel_y = ly,
                    element = 0,
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.breaking,
                    target = collision.hits_navis,
                    self_type = collision.thrown_break,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                if not field.break_empty(lx, ly) then
                    field.crack(lx, ly)
                end
                battle.play_sound(CRACK_SOUND)
                battle.effect(Vec3.new(end_x, end_y, 0), BALL_LAND_FX)
            end
            me.visible = false
            me:set_lifecycle("destroy")
        else
            me:destroy()
        end
    end,
}

zeta.ball_action = new.action {
    id = "zeta/z-ball-fire",
    state = { timer = "u8" },
    update = function(me: Object, s: ZCanonActState)
        if me.step_init == 0 then
            me:set_animation(anims.BOMB_THROW)
            me:open_counter_window()
            me:set_status("using_action", true)
            me.attack_lockout = 0
            attachment.attach(me, HELD_BOMB, "related", 0)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 7 then
            me.related1 = nil
            battle.play_sound(THROW_SOUND)
            local p = me.pos
            local origin = Vec3.new(int.i32(p.x - me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
            local cb = battle.spawn(Z_BALL_KIND, origin)
            if cb then
                cb.panel_x, cb.panel_y = me.panel_x, me.panel_y
                cb.alliance, cb.flip = me.alliance, me.flip
                cb.element = 0
                cb:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                local cbs = cb.state :: ZBallState
                cbs.land_px = me.panel_x + me.facing * 3
                cbs.land_py = me.panel_y
            end
        elseif s.timer >= 22 then
            me.related1 = nil
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 3. `ChipAct43` (`0x08088544`) + `Atk 0x55` (`0x080AFE80` `sub = 3..5`):
--    Z-Raton1..3 / O-Raton1..3 — 3-Ratton Burst per `A`-Press (`52`f Cooldown, `4.0` px/f)
-- =============================================================================
type ZRatonState = { tier: number, turned: boolean, dy: number }

local Z_RATON_KIND = new.kind {
    id = "zeta/z-raton-shot",
    pool = "attack",
    state = { tier = "u8", turned = "bool", dy = "i8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: ZRatonState
            local tier = math.clamp(s.tier, 1, 3)
            me.visible = true
            local sp = me.sprite
            sp:load(RATTON_SPRITE)
            sp.shadow = "with_sprite"
            -- AE2E `Atk55` (`0x080AFE50`, `0x080AFED4`): `10-0d` has 1 anim (`anim 0`) and 3 palettes (`0..2`).
            sp.palette = tier - 1
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            local hp = RATTON_HPS[tier]
            me.hp, me.max_hp = hp, hp
            s.turned = false
            s.dy = 0
            if not me:create_collision() then
                me:free()
                return
            end
            -- `Atk 0x55`: shootable Class-2 obstacle (`20/30/40` HP, insta-killed by Break) + `hit_mod = 2`!
            me:setup_collision(collision.attack_object, collision.hit_by_other_side, 2)
            me.collision:set_hit_effect(sparks.blast)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            me:hit_spark()
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            -- Contact with enemy body/obstacle or guarded (`0x3F800001`) detonates immediately!
            if bit32.band(c.hit_flags, 0x3F800001) ~= 0 then
                c:set_region(nil)
                battle.effect(me.pos, BLAST_FX)
                battle.play_sound(BLAST_SOUND)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            -- Incoming enemy attack (`0xC0000000`): Break (`0x02`) insta-kills (`0x080B00DA`), else subtracts HP!
            if bit32.band(c.hit_flags, 2) ~= 0 then
                me.hp = 0
            elseif c.final_damage > 0 then
                if me:take_damage(0) < 0 then
                    me.hp = 0
                end
                me.sprite.white = true
            end
            if me.hp <= 0 then
                c:set_region(nil)
                battle.effect(me.pos, BLAST_FX)
                battle.play_sound(BLAST_SOUND)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local s = me.state :: ZRatonState
            if not s.turned then
                local opp_side = bit32.bxor(me.alliance, 1)
                for _, opp in battle.alive_actors(opp_side) do
                    if opp.panel_x == me.panel_x and opp.panel_y ~= me.panel_y then
                        s.turned = true
                        s.dy = if opp.panel_y > me.panel_y then 1 else -1
                        me:set_coordinates_from_panel()
                        break
                    end
                end
            end
            local p = me.pos
            if s.turned then
                me.pos = Vec3.new(p.x, int.i32(p.y + s.dy * 0x04_0000), 0)
            else
                me.pos = Vec3.new(int.i32(p.x + me.facing * 0x04_0000), p.y, 0)
            end
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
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

type ZRatonActState = { timer: number, spawned: number }

zeta.raton_action = new.action {
    id = "zeta/z-raton-fire",
    state = { timer = "u8", spawned = "u8" },
    update = function(me: Object, s: ZRatonActState)
        if me.step_init == 0 then
            me:set_animation(anims.THROW_ARM)
            me:open_counter_window()
            me:set_status("using_action", true)
            -- AE2E `0x080885F4`: `52`f rapid cooldown after the 3-Ratton volley!
            me.attack_lockout = 52
            s.timer = 0
            s.spawned = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.spawned < 3 and (s.timer == 4 or s.timer == 14 or s.timer == 24) then
            s.spawned += 1
            if s.spawned > 1 then
                me:set_animation(anims.THROW_ARM)
            end
            battle.play_sound(ZAPRING_SOUND)
            local sx = me.panel_x + me.facing
            if field.valid(sx, me.panel_y) and field.solid(sx, me.panel_y) then
                local r = battle.spawn(Z_RATON_KIND)
                if r then
                    r.panel_x, r.panel_y = sx, me.panel_y
                    r.alliance, r.flip = me.alliance, me.flip
                    r.element = 0
                    r:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    ;(r.state :: ZRatonState).tier = math.clamp(me.attack_variant, 1, 3)
                end
            end
        elseif s.timer >= 30 then
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 4. Zeta / Omega Activation & Idle `A`-Trigger Dispatch
-- =============================================================================
function zeta.fire_now(me: Object, chip: Chip?, mode_tier: number, extra: number)
    me:set_request("chip", false)
    me:set_request("charged_chip", false)
    if mode_tier >= 1 and mode_tier <= 3 then
        me.attack_damage = CANNON_DAMAGES[mode_tier]
        me.hit_param = 0
        me.extra = extra
        me.attack_variant = mode_tier
        me:set_attack(zeta.canon_action, 2)
    elseif mode_tier == 4 then
        me.attack_damage = 300
        me.hit_param = 0
        me.extra = extra
        me.attack_variant = 1
        me:set_attack(zeta.ball_action, 2)
    elseif mode_tier >= 5 and mode_tier <= 7 then
        local rtier = mode_tier - 4
        me.attack_damage = RATTON_DAMAGES[rtier]
        me.hit_param = 0
        me.extra = extra
        me.attack_variant = rtier
        me:set_attack(zeta.raton_action, 2)
    elseif chip ~= nil then
        me:load_chip_attack(chip)
        me.extra = extra
        me:start_chip_attack(chip, 2)
    end
end

function zeta.activate(me: Object, chip: Chip?, mode_tier: number?, ticks: number?)
    local dur = ticks or 300
    local tier = mode_tier or 0
    local extra = me.extra
    me:set_status_timer("submerged", 0)
    me:set_status("submerged", false)
    api.set_drop_down(me.alliance, 0)
    api.set_pop_up(me.alliance, 0)
    api.set_shadow(me.alliance, 0)
    me:set_status_timer("flash", dur)
    me:set_status("invisible", true)
    battle.play_sound(INVIS_SOUND)
    api.start_zeta(me.alliance, chip, dur, tier, 0)
    zeta.fire_now(me, chip, tier, extra)
end

function zeta.omega(me: Object, chip: Chip?, mode_tier: number?)
    zeta.activate(me, chip, mode_tier, 600)
end

function zeta.idle(navi: Object)
    local s = api.state(navi.alliance)
    if s.zeta_ticks <= 0 then
        return
    end
    if navi.chip_lockout > 0 then
        navi:set_request("chip", false)
        return
    end
    if navi:pressed("a") or navi:request("chip") then
        zeta.fire_now(navi, s.zeta_chip, s.zeta_canon_tier, s.zeta_extra)
    end
end

return zeta
