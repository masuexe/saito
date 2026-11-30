--!strict
-- EXE3 Trap, Bomb, Chess, Guard, Snake, Hole & Repair chips (ROM-verified against A6BE `bn3.gba`):
--   TimeBomb (0x063), Mine (0x064), BlkBomb1-3 (0x01B..0x01D), Prism (0x08E),
--   Rook (0x099), Pawn (0x097), Knight (0x098), Guard (0x076), Snake (0x083),
--   Hole (0x0A1), Repair (0x09F).

local anims = require("../lib/anims")
local api = require("../rules/api")
local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local element = require("@exelib/element")
local guard = require("../lib/guard")
local hitbox = require("../lib/hitbox")
local land_mine = require("@exelib/mine/land_mine")
local mine_ctrl = require("@exelib/mine/controller")
local panel_changer = require("@exelib/panel_changer")
local panel_chips = require("@exelib/panel_chips/controller")
local regions = require("@exelib/regions")
local shield = require("../objects/shield")
local sparks = require("../lib/sparks")

-- Verified A6BE sprite keys (`0c-23` is keyed "fan", `0c-2a` is keyed "ice" in compat/assets.toml).
local TIMEBOMB_SPRITE = asset.sprite("fan")
local MINE_SPRITE = asset.sprite("mine-obj")
local BLKBOMB_SPRITE = asset.sprite("black-bomb")
local PRISM_SPRITE = asset.sprite("ice")
local PRISM_THROW_SPRITE = asset.sprite("prism-throw")
local CHESS_SPRITE = asset.sprite("chess")
local SHOCKWAVE_SPRITE = asset.sprite("shockwave")
local SNAKE_SPRITE = asset.sprite("snake-obj")
local DARKHOLE_SPRITE = asset.sprite("dark-hole")
local HIT_SPARKS = asset.sprite("hit-sparks")
local SMALL_PUFF_SPRITE = asset.sprite("small-puff")

-- Verified A6BE Effect[0x00] (`0x080EDB88`) & sprite archive durations:
local BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 27 } -- 14-00 anim 0 (27t)
local MINE_BLAST_FX = new.effect { sprite = asset.sprite("ground-crack"), anim = 0, palette = 0, steps = 22 } -- 14-10 anim 0 (22t)
local PUFF_FX = new.effect { sprite = SMALL_PUFF_SPRITE, anim = 1, palette = 0, steps = 16 } -- 14-02 anim 1 (16t)
local APPEAR_FLASH_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 1, palette = 0, steps = 4 } -- 14-09 anim 1 (4t)
local VANISH_FLASH_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 0, palette = 0, steps = 4 } -- 14-09 anim 0 (4t)
local SLASH_FX = new.effect { sprite = asset.sprite("sword-slash"), anim = 1, palette = 0, steps = 15 } -- 0c-0c anim 1 (15t)
local WOOD_FX = new.effect { sprite = HIT_SPARKS, anim = 5, palette = 0, steps = 16 } -- 14-05 anim 5 (16t)

local APPEAR_SOUND = asset.sound("appear")
local FADE_SOUND = asset.sound("fade")
local BLAST_SOUND = asset.sound("hit-bomb")
local BONUS_SOUND = asset.sound("damage-bonus")
local THROW_SOUND = asset.sound("minibomb-throw")
local THROW_HEAVY_SOUND = asset.sound("obstacle-throw")
local CRACK_SOUND = asset.sound("panel-crack")
local CRACK_SHOT_SOUND = asset.sound("crack-shot")
local SHOCKWAVE_SOUND = asset.sound("shockwave")
local SWING_SOUND = asset.sound("sword-swing")
local TIMEBOMB_TICK_SOUND = asset.sound("timebomb-tick")
local TIMEBOMB_LAST_SOUND = asset.sound("timebomb-last")
local MINE_HOP_SOUND = asset.sound("mine-hop")
local SNAKE_SOUND = asset.sound("snake")
local ZAPRING_SOUND = asset.sound("zapring")
local DARKHOLE_SOUND = asset.sound("dark-hole")
local CRACK_START_SOUND = asset.sound("crack-start")
local PANEL_POISON_SOUND = asset.sound("panel-poison")

local BREAK_ELEM = element.byte("null", { "break" })
local SOLID_PANEL, OCCUPIED_PANEL = 0x10, 0x3F880080

-- =============================================================================
-- 1. TimeBomb (0x063): Dimming 18 (0x080F9A90) -> AtkObj 0x29 (0x080DADF8).
--    50 HP neutral destructible obstacle (`0c-23` `shadow = "ground"`, unflipped) on random solid
--    unoccupied enemy panel; 16t `anim 0` appear -> 210t `anim 1` countdown (`60+60+60+30`, `hidden_parts`
--    `0x38000000 -> 0x34000000 -> 0x2C000000 -> 0x1C000000`, SFX 0x8A/0x8B); explodes across ALL panels of
--    whichever side's area TimeBomb currently occupies (`0x080DAFD2..0x080DB024`, SFX 0xED, no shake).
-- =============================================================================
type TimeBombState = { sub: number, ticks: number }

local function timebomb_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    if me.hp == 0 then
        battle.play_sound(BLAST_SOUND)
        battle.effect(me.pos, BLAST_FX)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local TIMEBOMB_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if me.sprite.steps < 16 then
            return
        end
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
        local s = me.state :: TimeBombState
        s.sub = 0
        s.ticks = 60
        me.anim, me.anim_loaded = 1, 0xFF
        me.sprite.hidden_parts = 0x38000000
        battle.play_sound(TIMEBOMB_TICK_SOUND)
        me.collision:set_region(regions.single)
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = timebomb_destroy,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.slide,
    [6] = obstacle.frozen,
    [7] = obstacle.bubbled,
    [8] = function(me: Object)
        if battle.over() or not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
            return
        end
        local s = me.state :: TimeBombState
        s.ticks -= 1
        if s.ticks > 0 then
            return
        end
        if s.sub == 0 then
            s.sub = 4
            s.ticks = 60
            me.sprite.hidden_parts = 0x34000000
            battle.play_sound(TIMEBOMB_TICK_SOUND)
        elseif s.sub == 4 then
            s.sub = 8
            s.ticks = 60
            me.sprite.hidden_parts = 0x2C000000
            battle.play_sound(TIMEBOMB_TICK_SOUND)
        elseif s.sub == 8 then
            s.sub = 12
            s.ticks = 30
            me.sprite.hidden_parts = 0x1C000000
            battle.play_sound(TIMEBOMB_LAST_SOUND)
        else
            -- ROM 0x080DAFD2..0x080DB024: blast whichever side's area TimeBomb is currently standing on!
            local cur_panel = field.panel(me.panel_x, me.panel_y)
            local target_side = if cur_panel then cur_panel.alliance else bit32.bxor(me.alliance, 1)
            local attacker_side = bit32.bxor(target_side, 1)
            me.alliance, me.flip = attacker_side, 0
            local area = regions.other_area[attacker_side]
            hitbox.spawn(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = 0,
                z = 0,
                region = area,
                hit_effect = sparks.blast,
                target = collision.hits_navis,
                self_type = collision.attack,
                damage = me.damage,
                stamina = me.stamina,
                hit_mod = 3,
            })
            battle.region_effects(me.panel_x, me.panel_y, area, attacker_side, BLAST_FX, 0)
            battle.play_sound(BONUS_SOUND)
            me.hp = 1
            me:set_action(2)
        end
    end,
}

local TIMEBOMB_KIND = new.kind {
    id = "trap/timebomb",
    pool = "attack",
    state = { sub = "u8", ticks = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(TIMEBOMB_SPRITE)
            sprite.shadow = "ground"
            sprite:set_flip(0)
            me.anim, me.anim_loaded = 0, 0
            sprite:set_animation(0)
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp, me.max_hp = 50, 50
            me.timer = 6000
            local s = me.state :: TimeBombState
            s.sub = 0
            s.ticks = 60
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.neutral_object, collision.everything, 3)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me)
            me:hit_spark()
            if not battle.time_up() then
                local a = obstacle.react(me, "destroys")
                if a then
                    local fn = TIMEBOMB_ACTIONS[a]
                    if fn then
                        fn(me)
                    end
                end
            else
                me.hp = 0
                timebomb_destroy(me)
                return
            end
            me:update_sprite()
            if me.has_collision then
                me.collision:present()
            end
        else
            me:destroy()
        end
    end,
}

local function random_enemy_free_panel(side: number): (number?, number?)
    local opp_side = bit32.bxor(side, 1)
    local candidates: { number } = {}
    for y = 1, 3 do
        for x = 1, 6 do
            local p = field.panel(x, y)
            if p and p.alliance == opp_side and field.check(x, y, SOLID_PANEL, OCCUPIED_PANEL) then
                table.insert(candidates, bit32.bor(x, bit32.lshift(y, 4)))
            end
        end
    end
    if #candidates == 0 then
        return nil, nil
    end
    local pick = candidates[battle.rng_positive() % #candidates + 1]
    return bit32.band(pick, 7), bit32.rshift(pick, 4)
end

local TIMEBOMB_CTRL = new.kind {
    id = "trap/timebomb-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "TimeBomb",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local rx, ry = random_enemy_free_panel(me.alliance)
                if rx and ry then
                    battle.play_sound(APPEAR_SOUND)
                    local cx, cy = field.center(rx, ry)
                    battle.effect(Vec3.new(cx, cy, 0x10_0000), APPEAR_FLASH_FX)
                    local o = battle.spawn(TIMEBOMB_KIND)
                    if o then
                        o.panel_x, o.panel_y = rx, ry
                        o.alliance, o.flip = me.alliance, 0
                        o:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        o.run_while_dimmed = true
                        obstacle.register(o, me.alliance, 1)
                    end
                end
                me.timer = 30
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t < 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

-- =============================================================================
-- 2. Mine (0x064): Dimming 19 (0x080F9C20) -> AtkObj 0x35 (0x080DC5B4).
--    Visible banner, 120t hopping animation on random enemy panels (SFX 0xB1),
--    6000t armed invisible mine (0c-24), 300 piercing/breaking dmg + `14-10` blast (22t) on step.
-- =============================================================================
local MINE_KIND = land_mine.make_kind {
    id = "trap/mine",
    sprite = MINE_SPRITE,
    hop_sound = MINE_HOP_SOUND,
    blast = MINE_BLAST_FX,
    blast_sound = BLAST_SOUND,
    self_type = collision.mine,
    target = collision.hits_both_sides,
}

local MINE_CTRL = mine_ctrl.make {
    id = "trap/mine-controller",
    mine = MINE_KIND,
}

-- =============================================================================
-- 3. BlkBomb1-3 (0x01B..0x01D): Family 39 (0x080B359E) -> AtkObj 0x42 (0x080DDFCC).
--    Parabolic throw 3 panels ahead -> 100 HP destructible obstacle (6000t life).
-- =============================================================================
-- 3. BlkBomb1-3 (0x01B..0x01D): Family 39 (`0x080B359E`) -> AtkObj 0x42 (`0x080DDFCC`).
--    45-tick parabolic throw (`pos.x - facing*4px, pos.z + 48px`, `vel.x = facing * 0x2C000`,
--    `vel.z = 0x272EF`, `grav = -0x2800`, `0c-22` `shadow = "ground"`) 3 panels ahead (NO off-grid clamp!)
--    -> 100 HP Null-body destructible obstacle (`5955t` remaining of `6000t` life).
--    Detonates ONLY when struck by Fire-element damage (`0x080DE214..0x080DE29A`), blasting
--    ALL panels of whichever side's area the BlkBomb is currently standing on (SFX `0xED`)!
-- =============================================================================
local BLKBOMB_SPEED_X = 0x02_C000
local BLKBOMB_INIT_VZ = 0x02_72EF
local BLKBOMB_GRAVITY = -0x2800
local BLKBOMB_FLIGHT_TICKS = 45

local function blkbomb_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    local p = me.pos
    if me.hp == 0 then
        battle.effect(Vec3.new(p.x, p.y, p.z), BLAST_FX)
        battle.play_sound(BLAST_SOUND)
    else
        battle.effect(Vec3.new(p.x, p.y, p.z + 0x10_0000), PUFF_FX)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local BLKBOMB_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
        me.collision:set_region(regions.single)
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = blkbomb_destroy,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.slide,
    [6] = obstacle.frozen,
    [7] = obstacle.bubbled,
    [8] = function(me: Object)
        if battle.over() or not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
        end
    end,
}

local BLKBOMB_KIND = new.kind {
    id = "trap/blkbomb",
    pool = "attack",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(BLKBOMB_SPRITE)
            -- ROM 0x080DE00C: `0c-22` part 0 is a 32x8 ground shadow (`shadow = "ground"`), unflipped, Null body (`0x080DE010`).
            sprite.shadow = "ground"
            sprite.palette = 0
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0 -- Null body (only detonates on Fire hit!)
            me.hp, me.max_hp = 100, 100
            me.timer = 6000 - BLKBOMB_FLIGHT_TICKS
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.neutral_object, collision.everything, 3)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            -- ROM 0x080DE214..0x080DE29A: resolve collision first, then check Fire-element damage (`[coll+0x1E]`)!
            if me.has_collision then
                me.collision:remove()
            end
            local fire_hit = me.has_collision and me.collision:element_damage(1) > 0
            if fire_hit then
                local cur_panel = field.panel(me.panel_x, me.panel_y)
                local target_side = if cur_panel then cur_panel.alliance else bit32.bxor(me.alliance, 1)
                local attacker_side = bit32.bxor(target_side, 1)
                me.alliance, me.flip = attacker_side, 0
                local blast_area = regions.other_area[attacker_side]
                hitbox.spawn(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 1, -- fire
                    z = 0,
                    region = blast_area,
                    hit_effect = sparks.fire,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.region_effects(me.panel_x, me.panel_y, blast_area, attacker_side, BLAST_FX, 0x10_0000)
                battle.play_sound(BONUS_SOUND)
                battle.shake_camera(1, 60)
                me.hp = 1
                blkbomb_destroy(me)
                return
            end
            obstacle.take_hits(me)
            me:hit_spark()
            if not battle.dimmed() then
                obstacle.tick_lifetime(me)
            end
            local a = obstacle.react(me, "destroys")
            if a then
                local fn = BLKBOMB_ACTIONS[a]
                if fn then
                    fn(me)
                end
            end
            me:update_sprite()
            if me.has_collision then
                me.collision:present()
            end
        else
            me:destroy()
        end
    end,
}

type ThrowArcState = {
    target_px: number,
    target_py: number,
    ticks_left: number,
    vz: number,
    hold_ticks: number,
}

local BLKBOMB_THROW_KIND = new.kind {
    id = "trap/blkbomb-throw",
    pool = "attack",
    state = {
        target_px = "i8",
        target_py = "i8",
        ticks_left = "u8",
        vz = "i32",
        hold_ticks = "u8",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: ThrowArcState
            me.visible = true
            local sprite = me.sprite
            sprite:load(BLKBOMB_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = 0
            me.anim, me.anim_loaded = 0, 0xFF
            s.ticks_left = BLKBOMB_FLIGHT_TICKS
            s.vz = BLKBOMB_INIT_VZ
            me.vel = Vec3.new(me.facing * BLKBOMB_SPEED_X, 0, BLKBOMB_INIT_VZ)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() or battle.dimmed() then
                if battle.over() then
                    me.visible = false
                    me:set_lifecycle("destroy")
                end
                return
            end
            local s = me.state :: ThrowArcState
            s.ticks_left -= 1
            if s.ticks_left > 0 then
                local vz = int.i32(s.vz + BLKBOMB_GRAVITY)
                s.vz = vz
                local p = me.pos
                local nz = int.i32(p.z + vz)
                if nz > 0 then
                    me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, nz)
                    me:update_sprite()
                    return
                end
            end
            local tx, ty = s.target_px, s.target_py
            local end_x = (40 * tx - 140) * 0x10000
            local end_y = (24 * ty - 20) * 0x10000
            me.pos = Vec3.new(end_x, end_y, 0)
            if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, OCCUPIED_PANEL) then
                local o = battle.spawn(BLKBOMB_KIND)
                if o then
                    o.panel_x, o.panel_y = tx, ty
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = 0
                    o:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    obstacle.register(o, me.alliance, 1)
                end
                battle.play_sound(CRACK_SHOT_SOUND)
                battle.shake_camera(1, 15)
            else
                battle.effect(Vec3.new(end_x, end_y, 0), PUFF_FX)
            end
            me.visible = false
            me:set_lifecycle("destroy")
        else
            me:destroy()
        end
    end,
}

type ActTimer = { timer: number }

local function make_blkbomb_action(id: string): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.BOMB_THROW)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 7 then
                battle.play_sound(THROW_SOUND)
                local p = me.pos
                local origin = Vec3.new(int.i32(p.x - me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
                local o = battle.spawn(BLKBOMB_THROW_KIND, origin)
                if o then
                    o.panel_x, o.panel_y = me.panel_x, me.panel_y
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = 0
                    local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                    o:set_damage_word(damage)
                    local st = o.state :: ThrowArcState
                    st.target_px, st.target_py = me.panel_x + me.facing * 3, me.panel_y
                end
            elseif s.timer >= 22 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 4. Prism (0x08E): Family 48 (0x080B3C2E) -> AtkObj 0x4F (throw 0c-2f) -> AtkObj 0x4E (0c-2a).
--    Parabolic throw 3 panels ahead -> 6t drop from z=48px -> indestructible (0xFFFF HP, 360t life)
--    neutral obstacle (`0c-2a` `shadow = "ground"`, unflipped) that refracts ALL received damage
--    onto the 8 surrounding panels (`regions.ring`, `hit_mod = 3`, `sparks.charged`)!
-- =============================================================================
type PrismState = { settled: boolean }

local function prism_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    local p = me.pos
    battle.play_sound(BLAST_SOUND)
    battle.effect(Vec3.new(p.x, p.y, p.z + 0x10_0000), BLAST_FX)
    me.visible = false
    me:set_lifecycle("destroy")
end

local PRISM_KIND = new.kind {
    id = "trap/prism",
    pool = "attack",
    state = { settled = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(PRISM_SPRITE)
            sprite.shadow = "ground"
            sprite:set_flip(0)
            me.anim, me.anim_loaded = 0, 0
            sprite:set_animation(0)
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x30_0000)
            me.vel = Vec3.new(0, 0, -0x08_0000)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp, me.max_hp = 0xFFFF, 0xFFFF
            me.timer = 360
            ;(me.state :: PrismState).settled = false
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.neutral_object, collision.everything, 3)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                prism_destroy(me)
                return
            end
            me.visible = true
            me.sprite.white = false
            local s = me.state :: PrismState
            if not s.settled then
                if not battle.dimmed() then
                    local p = me.pos
                    local nz = int.i32(p.z + me.vel.z)
                    if nz > 0 then
                        me.pos = Vec3.new(p.x, p.y, nz)
                        me:update_sprite()
                        if me.has_collision then
                            me.collision:present()
                        end
                        return
                    end
                    me.pos = Vec3.new(p.x, p.y, 0)
                    if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
                        prism_destroy(me)
                        return
                    end
                    s.settled = true
                    me.collision:set_region(regions.single)
                    battle.play_sound(CRACK_SHOT_SOUND)
                    battle.shake_camera(1, 15)
                end
                me:update_sprite()
                if me.has_collision then
                    me.collision:present()
                end
                return
            end
            if me.has_collision then
                local c = me.collision
                c:remove()
                local total = 0
                for e = 0, 4 do
                    total += c:element_damage(e)
                end
                if total == 0 then
                    total = c.final_damage
                end
                -- Always keep Prism indestructible; swallow damage accumulators and refract to 8 neighbors.
                me:take_damage(0)
                me.hp = 0xFFFF
                if total > 0 then
                    me.sprite.white = true
                    local splash_dmg = math.min(0xFFFF, total)
                    local box = hitbox.spawn(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0,
                        region = regions.ring,
                        hit_effect = sparks.charged,
                        target = collision.hits_navis,
                        self_type = if battle.dimmed() then collision.piercing else collision.attack,
                        damage = splash_dmg,
                        hit_mod = 3,
                    })
                    if box and battle.dimmed() then
                        box.run_while_dimmed = true
                    end
                end
                c:present()
            end
            if not battle.dimmed() then
                obstacle.tick_lifetime(me)
            end
            if me.timer == 0 or obstacle.current(me) == 2 then
                prism_destroy(me)
                return
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local PRISM_SPEED_X = 0x04_0000
local PRISM_INIT_VZ = 0x03_BA22
local PRISM_GRAVITY = -0x3C00
local PRISM_FLIGHT_TICKS = 29

local PRISM_THROW_KIND = new.kind {
    id = "trap/prism-throw",
    pool = "attack",
    state = {
        target_px = "i8",
        target_py = "i8",
        ticks_left = "u8",
        vz = "i32",
        hold_ticks = "u8",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: ThrowArcState
            me.visible = true
            local sprite = me.sprite
            sprite:load(PRISM_THROW_SPRITE)
            -- ROM 0x080DFDBC: `0c-2f` has 1 part (`16x16`), `shadow = "with_sprite"`, 29t arc from `pos.x + facing*4px, pos.z + 48px`.
            sprite.shadow = "with_sprite"
            me.anim, me.anim_loaded = 0, 0xFF
            s.ticks_left = PRISM_FLIGHT_TICKS
            s.vz = PRISM_INIT_VZ
            me.vel = Vec3.new(me.facing * PRISM_SPEED_X, 0, PRISM_INIT_VZ)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() or battle.dimmed() then
                if battle.over() then
                    me.visible = false
                    me:set_lifecycle("destroy")
                end
                return
            end
            local s = me.state :: ThrowArcState
            s.ticks_left -= 1
            if s.ticks_left > 0 then
                local vz = int.i32(s.vz + PRISM_GRAVITY)
                s.vz = vz
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, int.i32(p.z + vz))
                me:update_sprite()
                return
            end
            local tx, ty = s.target_px, s.target_py
            local end_x = (40 * tx - 140) * 0x10000
            local end_y = (24 * ty - 20) * 0x10000
            me.pos = Vec3.new(end_x, end_y, 0)
            if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, OCCUPIED_PANEL) then
                local o = battle.spawn(PRISM_KIND)
                if o then
                    o.panel_x, o.panel_y = tx, ty
                    o.alliance, o.flip = me.alliance, me.flip
                    obstacle.register(o, me.alliance, 1)
                end
            elseif field.valid(tx, ty) then
                battle.effect(Vec3.new(end_x, end_y, 0x08_0000), PUFF_FX)
            end
            me.visible = false
            me:set_lifecycle("destroy")
        else
            me:destroy()
        end
    end,
}

local PRISM_ACTION = new.action {
    id = "prism/action",
    state = { timer = "u16" },
    update = function(me: Object, s: ActTimer)
        if me.step_init == 0 then
            me:set_animation(anims.BOMB_THROW)
            me:open_counter_window()
            me:set_status("using_action", true)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 7 then
            battle.play_sound(THROW_SOUND)
        elseif s.timer == 9 then
            local p = me.pos
            local origin = Vec3.new(int.i32(p.x + me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
            local o = battle.spawn(PRISM_THROW_KIND, origin)
            if o then
                o.panel_x, o.panel_y = me.panel_x, me.panel_y
                o.alliance, o.flip = me.alliance, me.flip
                local st = o.state :: ThrowArcState
                st.target_px, st.target_py = me.panel_x + me.facing * 3, me.panel_y
            end
        elseif s.timer >= 22 then
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 5. Chess pieces: Rook (500 HP, 1800t), Pawn (10 HP, 1200t, A-press LongSwrd),
--    Knight (300 HP, 6000t, continuous 50t 1-panel hops tracking enemy row for 150 Break dmg).
--    Verified against A6BE Dim 49 (`0x080FC4E8`) -> AtkObj 0x77 (`0x080E51D4`):
--    sprite `10-3d`, `shadow = "ground"`, `flip = alliance ^ 1`, `status("guard")` (tinks non-break!).
-- =============================================================================
local function chess_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    local p = me.pos
    if me.hp == 0 then
        battle.play_sound(BLAST_SOUND)
        battle.effect(Vec3.new(p.x, p.y, p.z + 0x10_0000), BLAST_FX)
    else
        battle.effect(Vec3.new(p.x, p.y, p.z + 0x10_0000), VANISH_FLASH_FX)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

type ChessCtrlState = { tx: number, ty: number }

local function make_chess_ctrl(id: string, name: string, piece_kind: Kind): Kind
    return new.kind {
        id = id,
        pool = "effect",
        state = { tx = "i8", ty = "i8" },
        update = dimming_chips.phases {
            name = name,
            effect = function(me: Object)
                local s = me.state :: ChessCtrlState
                if me.phase_init == 0 then
                    local user = me.related1
                    local px = if user then user.panel_x else me.panel_x
                    local py = if user then user.panel_y else me.panel_y
                    local dir = if user then user.facing else (if me.alliance == 0 then 1 else -1)
                    local tx, ty = px + dir, py
                    s.tx, s.ty = tx, ty
                    battle.play_sound(APPEAR_SOUND)
                    if field.valid(tx, ty) then
                        local cx, cy = field.center(tx, ty)
                        battle.effect(Vec3.new(cx, cy, 0x10_0000), APPEAR_FLASH_FX)
                    end
                    me.timer = 2
                    me.phase_init = 4
                    return
                elseif me.phase_init == 4 then
                    local t = me.timer - 1
                    me.timer = int.u16(t)
                    if t > 0 then
                        return
                    end
                    local tx, ty = s.tx, s.ty
                    if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, OCCUPIED_PANEL) then
                        local o = battle.spawn(piece_kind)
                        if o then
                            o.panel_x, o.panel_y = tx, ty
                            o.alliance, o.flip = me.alliance, 0
                            o:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                            o.run_while_dimmed = true
                            obstacle.register(o, me.alliance, 1)
                        end
                    elseif field.valid(tx, ty) then
                        local cx, cy = field.center(tx, ty)
                        battle.effect(Vec3.new(cx, cy, 0x10_0000), VANISH_FLASH_FX)
                    end
                    me.timer = 30
                    me.phase_init = 8
                    return
                end
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t <= 0 then
                    dimming_chips.done(me)
                end
            end,
        },
    }
end

local ROOK_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
        me.anim = 4
        me.collision:set_region(regions.single)
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = chess_destroy,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.slide,
    [6] = obstacle.frozen,
    [7] = obstacle.bubbled,
    [8] = function(me: Object)
        if battle.over() or not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
        end
    end,
}

local ROOK_KIND = new.kind {
    id = "trap/rook-obstacle",
    pool = "attack",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(CHESS_SPRITE)
            sprite.shadow = "ground"
            me.anim, me.anim_loaded = 4, 4
            sprite:set_animation(4)
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            sprite:step()
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp, me.max_hp = 500, 500
            me.timer = 1800
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me:set_status("guard", true)
            me.collision:set_hit_effect(sparks.guard)
            me.collision:set_region(nil)
            me.collision:present()
            me.lifecycle = "update"
            me:update_sprite()
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me)
            me:hit_spark()
            obstacle.tick_lifetime(me)
            local a = obstacle.react(me, "destroys")
            if a then
                local fn = ROOK_ACTIONS[a]
                if fn then
                    fn(me)
                end
            end
            me:update_sprite()
            if me.has_collision then
                me.collision:present()
            end
        else
            me:destroy()
        end
    end,
}

local ROOK_CTRL = make_chess_ctrl("trap/rook-controller", "Rook", ROOK_KIND)

-- Pawn (`0x080E5340..0x080E53C0`): 10 HP, 1200t life, guard status; on owner A-press plays 8t `anim 1` windup
-- -> 90t `anim 2` LongSwrd (`regions.long`, `z = 8px`, `hit_mod = 3`) + single `0c-0c` anim 1 slash FX!
type PawnState = { sub: number, timer: number }

local PAWN_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
        me.anim = 0
        me.collision:set_region(regions.single)
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = chess_destroy,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.slide,
    [6] = obstacle.frozen,
    [7] = obstacle.bubbled,
    [8] = function(me: Object)
        if battle.over() or not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
            return
        end
        local s = me.state :: PawnState
        if s.sub == 0 then
            local owner = battle.player(me.alliance)
            if owner and not owner:status("dead") and owner:pressed("a") then
                s.sub = 4
                s.timer = 8
                me.anim, me.anim_loaded = 1, 0xFF
            end
        elseif s.sub == 4 then
            s.timer -= 1
            if s.timer <= 0 then
                s.sub = 8
                s.timer = 90
                me.anim, me.anim_loaded = 2, 0xFF
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    hitbox.spawn(me, {
                        panel_x = sx,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0x08_0000,
                        region = regions.long,
                        hit_effect = sparks.plain,
                        target = collision.hits_navis,
                        self_type = collision.slash,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    local p = me.pos
                    local fx = battle.effect(Vec3.new(int.i32(p.x + me.facing * 0x28_0000), p.y, 0x08_0000), SLASH_FX)
                    if fx then
                        fx.sprite:set_flip(bit32.bxor(me.alliance, 1))
                    end
                    battle.play_sound(SWING_SOUND)
                end
            end
        else
            s.timer -= 1
            if s.timer <= 0 then
                s.sub = 0
                me.anim, me.anim_loaded = 0, 0xFF
            end
        end
    end,
}

local PAWN_KIND = new.kind {
    id = "trap/pawn",
    pool = "attack",
    state = { sub = "u8", timer = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(CHESS_SPRITE)
            sprite.shadow = "ground"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp, me.max_hp = 10, 10
            me.timer = 1200
            local s = me.state :: PawnState
            s.sub = 0
            s.timer = 0
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me:set_status("guard", true)
            me.collision:set_hit_effect(sparks.guard)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me)
            me:hit_spark()
            obstacle.tick_lifetime(me)
            local a = obstacle.react(me, "destroys")
            if a then
                local fn = PAWN_ACTIONS[a]
                if fn then
                    fn(me)
                end
            end
            me:update_sprite()
            if me.has_collision then
                me.collision:present()
            end
        else
            me:destroy()
        end
    end,
}

local PAWN_CTRL = make_chess_ctrl("trap/pawn-controller", "Pawn", PAWN_KIND)

-- Knight (`0x080E53C2..0x080E54C2`): 300 HP, 6000t life, guard status; 40t initial ground wait (`0x080E5304`),
-- then continuous 50t 1-panel hops (`vel.x = facing * 0xCCCC`) tracking opponent `panel_y` (`±1` row) with
-- `64px` half-sine Z arc (`0x40_0000`), slamming each landing panel for 150 Breaking dmg + `field.crack`!
type KnightState = {
    hopping: boolean,
    wait: number,
    elapsed: number,
    start_x: number,
    start_y: number,
    target_px: number,
    target_py: number,
}

local function start_knight_hop(me: Object, s: KnightState): boolean
    local opp = battle.player(bit32.bxor(me.alliance, 1))
    local ny = me.panel_y
    if opp and not opp:status("dead") then
        if opp.panel_y > ny and ny < 3 then
            ny += 1
        elseif opp.panel_y < ny and ny > 1 then
            ny -= 1
        end
    end
    local nx = me.panel_x + me.facing
    if not field.valid(nx, ny) then
        return false
    end
    local cx, cy = field.center(me.panel_x, me.panel_y)
    s.start_x, s.start_y = cx, cy
    s.target_px, s.target_py = nx, ny
    s.elapsed = 0
    s.hopping = true
    return true
end

local KNIGHT_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
        me.anim = 6
        me.collision:set_region(regions.single)
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = chess_destroy,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.slide,
    [6] = obstacle.frozen,
    [7] = obstacle.bubbled,
    [8] = function(me: Object)
        if battle.over() then
            me:set_action(2)
            return
        end
        local s = me.state :: KnightState
        if not s.hopping then
            if not field.solid(me.panel_x, me.panel_y) then
                me:set_action(2)
                return
            end
            if s.wait > 0 then
                s.wait -= 1
                return
            end
            me.collision:set_region(nil)
            if not start_knight_hop(me, s) then
                me:set_action(2)
            end
        else
            s.elapsed += 1
            local dur = 50
            local end_x, end_y = field.center(s.target_px, s.target_py)
            local frac = math.min(1, s.elapsed / dur)
            local px = int.i32(s.start_x + math.floor((end_x - s.start_x) * frac))
            local py = int.i32(s.start_y + math.floor((end_y - s.start_y) * frac))
            local arc_z = int.i32(math.floor(math.sin(frac * math.pi) * 0x40_0000))
            me.pos = Vec3.new(px, py, arc_z)
            me:set_panel_from_coordinates()
            me:update_collision_panels()
            if s.elapsed >= dur then
                me.panel_x, me.panel_y = s.target_px, s.target_py
                me.future_panel_x, me.future_panel_y = s.target_px, s.target_py
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                me:update_collision_panels()
                -- Slam impact (`0x080E546A..0x080E54AC`): 150 Breaking damage (`z = 0`, `sparks.heavy`) + crack landing panel!
                battle.hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = BREAK_ELEM,
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.heavy,
                    target = collision.hits_navis,
                    self_type = collision.breaking,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                if not field.solid(me.panel_x, me.panel_y) then
                    me:set_action(2)
                    return
                end
                field.crack(me.panel_x, me.panel_y)
                battle.play_sound(CRACK_SOUND)
                battle.play_sound(THROW_HEAVY_SOUND)
                battle.shake_camera(0, 20)
                if not field.solid(me.panel_x, me.panel_y) or not start_knight_hop(me, s) then
                    me:set_action(2)
                    return
                end
            end
        end
    end,
}

local KNIGHT_KIND = new.kind {
    id = "trap/knight",
    pool = "attack",
    state = {
        hopping = "bool",
        wait = "u8",
        elapsed = "u8",
        start_x = "i32",
        start_y = "i32",
        target_px = "u8",
        target_py = "u8",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(CHESS_SPRITE)
            sprite.shadow = "ground"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 6, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp, me.max_hp = 300, 300
            me.timer = 6000
            local s = me.state :: KnightState
            s.hopping = false
            s.wait = 40
            s.elapsed = 0
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me:set_status("guard", true)
            me.collision:set_hit_effect(sparks.guard)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me)
            me:hit_spark()
            obstacle.tick_lifetime(me)
            local a = obstacle.react(me, "destroys")
            if a then
                local fn = KNIGHT_ACTIONS[a]
                if fn then
                    fn(me)
                end
            end
            me:update_sprite()
            if me.has_collision then
                me.collision:present()
            end
        else
            me:destroy()
        end
    end,
}

local KNIGHT_CTRL = make_chess_ctrl("trap/knight-controller", "Knight", KNIGHT_KIND)

-- =============================================================================
-- 6. Guard (0x076): Action 5 sub 0 (0x080B12D4, 26t window 0x1A + 6t recover, attached shield 0c-03 anim 0).
--    On block, sets `counter_lockout = 60` (`0x080B1446`) and fires ground-bound ShockWav (`10-00` anim 2,
--    `flip = alliance ^ 1`, persistent `Pool::Attack` collision, 10t/panel, SFX 0x7A, stops at holes!).
-- =============================================================================
type GuardWaveState = { tick: number }

local GUARD_WAVE = new.kind {
    id = "trap/guard-wave",
    pool = "attack",
    state = { tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(SHOCKWAVE_SPRITE)
            sprite.shadow = "with_sprite"
            -- ROM 0x080D6940: `10-00` raw art faces LEFT; `alliance ^ 1` flips Side 0 right and Side 1 left.
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 2, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.element = 0
            ;(me.state :: GuardWaveState).tick = 0
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.plain)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(SHOCKWAVE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if c.hit_flags ~= 0 then
                me:hit_spark()
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if not battle.dimmed() then
                local s = me.state :: GuardWaveState
                s.tick += 1
                if s.tick >= 10 then
                    s.tick = 0
                    local nx = me.panel_x + me.facing
                    if not field.valid(nx, me.panel_y) or not field.solid(nx, me.panel_y) then
                        c:set_region(nil)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                    me.panel_x = nx
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                    me:update_collision_panels()
                    battle.play_sound(SHOCKWAVE_SOUND)
                end
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local GUARD_ACTION = guard.action {
    id = "guard/action",
    ticks = 26,
    counter_lockout = 60,
    shield = shield.look { anim = 0, fade_anim = 1 },
    counter = function(me: Object, x: number, y: number, damage: number)
        if field.valid(x, y) and field.solid(x, y) then
            local o = battle.spawn(GUARD_WAVE)
            if o then
                o.panel_x, o.panel_y = x, y
                o.alliance, o.flip = me.alliance, me.flip
                o:set_damage_word(damage)
            end
        end
    end,
}

-- =============================================================================
-- 7. Snake (0x083): Dimming 23 (0x080FA094) -> AtkObj 0x3F (`0x080DD978`) -> AtkObj 0x3E (`0x080DD75C`).
--    0 holes on own side = 0 snakes (30t wait, NO sound!).
--    Each unoccupied own-side hole spawns a rising/flying Wood snake (`10-24`, `shadow = "with_sprite"`,
--    `flip = alliance`, SFX `0xD2` emerge -> 5t rise + 48t hold + 9t `anim 1` + SFX `0xB0` -> 16 px/t flight, `hit_mod = 1`).
-- =============================================================================
type SnakeProjState = {
    phase: number,
    timer: number,
    vx: number,
    vy: number,
    target_px: number,
    target_py: number,
    flight_ticks: number,
    holder: Object?,
    slot: number,
}

local function snake_gone(me: Object)
    local s = me.state :: SnakeProjState
    local h = s.holder
    if h and h.active then
        local hs = h.state :: { active_mask: number }
        hs.active_mask = bit32.band(hs.active_mask, bit32.bnot(bit32.lshift(1, s.slot)))
    end
end

local SNAKE_PROJ_KIND = new.kind {
    id = "trap/snake-proj",
    pool = "attack",
    state = {
        phase = "u8",
        timer = "u8",
        vx = "i32",
        vy = "i32",
        target_px = "u8",
        target_py = "u8",
        flight_ticks = "u8",
        holder = "object",
        slot = "u8",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                snake_gone(me)
                me:free()
                return
            end
            local s = me.state :: SnakeProjState
            me.visible = true
            local sprite = me.sprite
            sprite:load(SNAKE_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0
            sprite:set_animation(0)
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, -0x14_0000)
            s.phase = 0
            s.timer = 5
            battle.play_sound(SNAKE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                snake_gone(me)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: SnakeProjState
            if s.phase == 0 then
                -- Rise 5 ticks from z = -20px to z = 0 at +4 px/tick (`0x080DD9E8`).
                local p = me.pos
                local nz = int.i32(p.z + 0x04_0000)
                me.pos = Vec3.new(p.x, p.y, math.min(0, nz))
                s.timer -= 1
                if s.timer <= 0 then
                    me.pos = Vec3.new(p.x, p.y, 0)
                    s.phase = 1
                    s.timer = 48
                end
            elseif s.phase == 1 then
                -- Hold 48 ticks in hole (`0x080DDA08`), then launch `anim = 1` (9t)!
                s.timer -= 1
                if s.timer <= 0 then
                    me.anim, me.anim_loaded = 1, 0xFF
                    s.phase = 2
                    s.timer = 9
                end
            elseif s.phase == 2 then
                s.timer -= 1
                if s.timer <= 0 then
                    battle.play_sound(ZAPRING_SOUND)
                    local opp = battle.player(bit32.bxor(me.alliance, 1))
                    local tx = if opp and not opp:status("dead")
                        then opp.panel_x
                        else (if me.alliance == 0 then 5 else 2)
                    local ty = if opp and not opp:status("dead") then opp.panel_y else me.panel_y
                    s.target_px, s.target_py = tx, ty
                    local end_x, end_y = field.center(tx, ty)
                    local p = me.pos
                    local dx_px = (end_x - p.x) / 0x10000
                    local dy_px = (end_y - p.y) / 0x10000
                    local dist = math.sqrt(dx_px * dx_px + dy_px * dy_px)
                    local dur = math.max(1, math.ceil(dist / 16))
                    s.flight_ticks = dur
                    s.vx = int.i32(math.floor((end_x - p.x) / dur))
                    s.vy = int.i32(math.floor((end_y - p.y) / dur))
                    me.pos = Vec3.new(p.x, p.y, 0x10_0000)
                    s.phase = 3
                end
            else
                local p = me.pos
                s.flight_ticks -= 1
                if s.flight_ticks > 0 then
                    me.pos = Vec3.new(int.i32(p.x + s.vx), int.i32(p.y + s.vy), 0x10_0000)
                else
                    local tx, ty = s.target_px, s.target_py
                    local end_x, end_y = field.center(tx, ty)
                    local box = battle.hitbox(me, {
                        panel_x = tx,
                        panel_y = ty,
                        element = 4, -- wood
                        z = 0x10_0000,
                        region = regions.single,
                        hit_effect = sparks.wood,
                        target = collision.hits_navis,
                        self_type = collision.piercing,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 1,
                    })
                    if box then
                        box.run_while_dimmed = true
                    end
                    battle.effect(Vec3.new(end_x, end_y, 0x10_0000), WOOD_FX)
                    snake_gone(me)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type SnakeCtrlState = {
    count: number,
    idx: number,
    wait: number,
    active_mask: number,
    holes: { number },
}

local SNAKE_CTRL = new.kind {
    id = "trap/snake-controller",
    pool = "effect",
    state = { count = "u8", idx = "u8", wait = "u8", active_mask = "u32", holes = "u8[18]" },
    update = dimming_chips.phases {
        name = "Snake",
        effect = function(me: Object)
            local s = me.state :: SnakeCtrlState
            if me.phase_init == 0 then
                -- ROM 0x080FA0E8: scan unoccupied own-side holes front-to-back!
                local n = 0
                local start_x = if me.alliance == 0 then 6 else 1
                local step_x = if me.alliance == 0 then -1 else 1
                local px = start_x
                for _ = 1, 6 do
                    for py = 1, 3 do
                        local p = field.panel(px, py)
                        if
                            p
                            and p.alliance == me.alliance
                            and (p.kind == "missing" or p.kind == "broken")
                            and not bit32.btest(field.flags(px, py), OCCUPIED_PANEL)
                        then
                            n += 1
                            s.holes[n] = bit32.bor(px, bit32.lshift(py, 4))
                        end
                    end
                    px += step_x
                end
                s.count = n
                s.idx = 0
                s.active_mask = 0
                if n == 0 then
                    s.wait = 30
                    me.phase_init = 8
                    return
                end
                me.phase_init = 4
            end
            if me.phase_init == 4 then
                local spawned = 0
                while s.idx < s.count and spawned < 3 do
                    local slot_idx = s.idx
                    s.idx += 1
                    spawned += 1
                    local packed = s.holes[s.idx]
                    local hx = bit32.band(packed, 0x0F)
                    local hy = bit32.rshift(packed, 4)
                    local o = battle.spawn(SNAKE_PROJ_KIND)
                    if o then
                        o.panel_x, o.panel_y = hx, hy
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = 4
                        o.run_while_dimmed = true
                        o:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        local ps = o.state :: SnakeProjState
                        ps.holder = me
                        ps.slot = slot_idx
                        s.active_mask = bit32.bor(s.active_mask, bit32.lshift(1, slot_idx))
                    end
                end
                if s.idx >= s.count and s.active_mask == 0 then
                    s.wait = 30
                    me.phase_init = 8
                end
                return
            end
            if s.wait > 0 then
                s.wait -= 1
                return
            end
            dimming_chips.done(me)
        end,
    },
}

-- =============================================================================
-- 8. Hole (0x0A1): Dimming 44 (0x080FB72C) -> AtkObj 0x6C (0x080E37B0).
--    Places an indestructible DarkHole floor portal (`10-42` unflipped, `max_hp = 1`, no collision,
--    no lifetime blink) 1 panel ahead on solid unoccupied panel (`SFX 0x93` `fade`, 90t ctrl wait);
--    23t `anim 0` appear -> 300t wait -> 100t `anim 1` open (`SFX 0x8F` + `api.set_dark_hole`) -> 18t `anim 2` close!
-- =============================================================================
type DarkHoleState = { phase: number, ticks: number }

local function darkhole_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    me.visible = false
    me:set_lifecycle("destroy")
end

local DARKHOLE_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
        if me.sprite.steps < 23 then
            return
        end
        local s = me.state :: DarkHoleState
        s.phase = 0
        s.ticks = 300
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = darkhole_destroy,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.slide,
    [6] = obstacle.frozen,
    [7] = obstacle.bubbled,
    [8] = function(me: Object)
        if battle.over() or not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
            return
        end
        local s = me.state :: DarkHoleState
        s.ticks -= 1
        if s.ticks > 0 then
            return
        end
        if s.phase == 0 then
            s.phase = 1
            s.ticks = 100
            me.anim, me.anim_loaded = 1, 0xFF
            api.set_dark_hole(me.alliance, 100)
            battle.play_sound(DARKHOLE_SOUND)
        elseif s.phase == 1 then
            s.phase = 2
            s.ticks = 18
            me.anim, me.anim_loaded = 2, 0xFF
        else
            me:set_action(2)
        end
    end,
}

local DARKHOLE_KIND = new.kind {
    id = "trap/dark-hole",
    pool = "attack",
    state = { phase = "u8", ticks = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(DARKHOLE_SPRITE)
            sprite.shadow = "ground"
            sprite.under_objects = true
            sprite:set_flip(0)
            me.anim, me.anim_loaded = 0, 0
            sprite:set_animation(0)
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 1, 1
            me.timer = 6000
            local s = me.state :: DarkHoleState
            s.phase = 0
            s.ticks = 300
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.nothing, collision.nothing, 0)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            local a = obstacle.current(me)
            local fn = DARKHOLE_ACTIONS[a]
            if fn then
                fn(me)
            end
            me:update_sprite()
            if me.has_collision then
                me.collision:present()
            end
        else
            me:destroy()
        end
    end,
}

local HOLE_CTRL = new.kind {
    id = "trap/hole-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "Hole",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local user = me.related1
                if user then
                    local tx = user.panel_x + user.facing
                    battle.play_sound(FADE_SOUND)
                    if field.valid(tx, user.panel_y) and field.check(tx, user.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
                        local o = battle.spawn(DARKHOLE_KIND)
                        if o then
                            o.panel_x, o.panel_y = tx, user.panel_y
                            o.alliance, o.flip = user.alliance, 0
                            o.run_while_dimmed = true
                            obstacle.register(o, user.alliance, 1)
                        end
                    end
                end
                me.timer = 90
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t < 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

-- =============================================================================
-- 9. Repair (0x09F): Dimming 4 (0x080F8E48) -> EffObj 0x07 row 0 (0x080EE34C).
--    64-tick flicker resetting ALL non-missing own-side panels to Normal (SFX 0x10E / 0x10F),
--    followed by 30-tick post-flicker wait (`0x080F8EFC`, matching `stage/init.luau`).
-- =============================================================================
local REPAIR_CHANGER = panel_changer.make_kind("trap/repair-panel-changer")
local REPAIR_CHANGE = panel_changer.change {
    panels = "all",
    panel = "normal",
    ticks = 64,
    flicker = true,
    sides = panel_chips.OWN_AREA,
    tick_sound = CRACK_START_SOUND,
    change_sound = PANEL_POISON_SOUND,
}

type RepairCtrlState = { busy: boolean, wait: number }

local REPAIR_CTRL = new.kind {
    id = "trap/repair-controller",
    pool = "effect",
    state = { busy = "bool", wait = "u8" },
    update = dimming_chips.phases {
        name = "Repair",
        effect = function(me: Object)
            local s = me.state :: RepairCtrlState
            if me.phase_init == 0 then
                s.busy = true
                if not panel_changer.spawn(REPAIR_CHANGER, me, me.panel_x, me.panel_y, REPAIR_CHANGE, me) then
                    s.busy = false
                end
                me.phase_init = 4
                return
            elseif me.phase_init == 4 then
                if not s.busy then
                    s.wait = 30
                    me.phase_init = 8
                end
                return
            end
            if s.wait > 0 then
                s.wait -= 1
                return
            end
            dimming_chips.done(me)
        end,
    },
}

-- =============================================================================
-- Chip Definitions
-- =============================================================================
local timebomb: Chip = {
    codes = { "J", "K", "L", "M", "N" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 2,
    mb = 32,
    damage = 150,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = function(user: Object, spec: DimmingChipSpec): Object?
        return dimming_chips.spawn(TIMEBOMB_CTRL, user, spec)
    end,
}

local mine: Chip = {
    codes = { "A", "D", "L", "R", "S", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 16,
    damage = 300,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = MINE_CTRL.hook,
}

local blkbomb1: Chip = {
    action = make_blkbomb_action("blkbomb1/action"),
    codes = { "F", "L", "N", "P", "Z" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 1,
    mb = 60,
    damage = 120,
    hit_param = 0,
    lockout = 40,
    flags = { "has_damage", "standard_library", "library" },
}

local blkbomb2: Chip = {
    action = make_blkbomb_action("blkbomb2/action"),
    codes = { "D", "I", "K", "Q", "S" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 2,
    mb = 70,
    damage = 170,
    hit_param = 0,
    lockout = 40,
    flags = { "has_damage", "standard_library", "library" },
}

local blkbomb3: Chip = {
    action = make_blkbomb_action("blkbomb3/action"),
    codes = { "C", "G", "L", "U", "Y" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 3,
    mb = 80,
    damage = 220,
    hit_param = 0,
    lockout = 40,
    flags = { "has_damage", "standard_library", "library" },
}

local prism: Chip = {
    action = PRISM_ACTION,
    codes = { "H", "J", "K", "Q", "W" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 2,
    mb = 60,
    damage = 0,
    hit_param = 0,
    lockout = 60,
    flags = { "standard_library", "library" },
}

local rook: Chip = {
    codes = { "D", "F", "N", "Q", "U", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 2,
    mb = 30,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = function(user: Object, spec: DimmingChipSpec): Object?
        return dimming_chips.spawn(ROOK_CTRL, user, spec)
    end,
}

local pawn: Chip = {
    codes = { "B", "E", "N", "R", "Y" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 2,
    mb = 44,
    damage = 90,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = function(user: Object, spec: DimmingChipSpec): Object?
        return dimming_chips.spawn(PAWN_CTRL, user, spec)
    end,
}

local knight: Chip = {
    codes = { "C", "H", "M", "U", "V" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 2,
    mb = 64,
    damage = 150,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = function(user: Object, spec: DimmingChipSpec): Object?
        return dimming_chips.spawn(KNIGHT_CTRL, user, spec)
    end,
}

local guard_chip: Chip = {
    action = GUARD_ACTION,
    codes = { "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 5,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local snake: Chip = {
    codes = { "D", "E", "I", "R", "Y" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 2,
    mb = 20,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = function(user: Object, spec: DimmingChipSpec): Object?
        return dimming_chips.spawn(SNAKE_CTRL, user, spec)
    end,
}

local hole: Chip = {
    codes = { "A", "B", "S", "T", "Z", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 3,
    mb = 55,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = function(user: Object, spec: DimmingChipSpec): Object?
        return dimming_chips.spawn(HOLE_CTRL, user, spec)
    end,
}

local repair: Chip = {
    codes = { "A", "C", "D", "F", "S", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 8,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = function(user: Object, spec: DimmingChipSpec): Object?
        return dimming_chips.spawn(REPAIR_CTRL, user, spec, true)
    end,
}

return {
    timebomb = timebomb,
    mine = mine,
    blkbomb1 = blkbomb1,
    blkbomb2 = blkbomb2,
    blkbomb3 = blkbomb3,
    prism = prism,
    rook = rook,
    pawn = pawn,
    knight = knight,
    guard = guard_chip,
    snake = snake,
    hole = hole,
    repair = repair,
}
