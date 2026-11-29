--!strict
-- EXE3 Trap, Bomb, Chess, Guard, Snake, Hole & Repair chips (ROM-verified against A6BE `bn3.gba`):
--   TimeBomb (0x063), Mine (0x064), BlkBomb1-3 (0x01B..0x01D), Prism (0x08E),
--   Rook (0x099), Pawn (0x097), Knight (0x098), Guard (0x076), Snake (0x083),
--   Hole (0x0A1), Repair (0x09F).

local anims = require("../lib/anims")
local api = require("../rules/api")
local collision = require("../rules/collision")
local common_debris = require("@exelib/rock/debris")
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

local BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 20 }
local IMPACT_FX = new.effect { sprite = asset.sprite("impact"), anim = 0, palette = 0, steps = 16 }
local PUFF_FX = new.effect { sprite = SMALL_PUFF_SPRITE, anim = 1, palette = 0, steps = 12 }
local DUST_FX = new.effect { sprite = SMALL_PUFF_SPRITE, anim = 1, palette = 0, steps = 14 }
local SLASH_FX = new.effect { sprite = asset.sprite("sword-slash"), anim = 0, palette = 0, steps = 12 }
local WOOD_FX = new.effect { sprite = HIT_SPARKS, anim = 5, palette = 0, steps = 12 }
local HEAL_FX = new.effect { sprite = asset.sprite("heal"), anim = 0, palette = 0, steps = 14 }

local APPEAR_SOUND = asset.sound("appear")
local BLAST_SOUND = asset.sound("hit-bomb")
local BONUS_SOUND = asset.sound("damage-bonus")
local THROW_SOUND = asset.sound("minibomb-throw")
local THROW_HEAVY_SOUND = asset.sound("obstacle-throw")
local CRACK_SOUND = asset.sound("panel-crack")
local CRACK_SHOT_SOUND = asset.sound("crack-shot")
local SHOCKWAVE_SOUND = asset.sound("shockwave")
local GUARD_SOUND = asset.sound("guard")
local SWING_SOUND = asset.sound("sword-swing")
local TIMEBOMB_TICK_SOUND = asset.sound("timebomb-tick")
local TIMEBOMB_LAST_SOUND = asset.sound("timebomb-last")
local MINE_HOP_SOUND = asset.sound("mine-hop")
local SNAKE_SOUND = asset.sound("snake")
local DARKHOLE_SOUND = asset.sound("dark-hole")
local CRACK_START_SOUND = asset.sound("crack-start")
local PANEL_POISON_SOUND = asset.sound("panel-poison")

local BREAK_ELEM = element.byte("null", { "break" })
local SOLID_PANEL, OCCUPIED_PANEL = 0x10, 0x0F880080

-- =============================================================================
-- 1. TimeBomb (0x063): Dimming 18 (0x080F9A90) -> AtkObj 0x29 (0x080DADF8).
--    50 HP destructible obstacle on random solid unoccupied enemy panel;
--    210t countdown (3->2->1, SFX 0x8A/0x8B); explodes across ENTIRE enemy area (SFX 0xED).
-- =============================================================================
type TimeBombState = { ticks: number }

local function timebomb_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    local p = me.pos
    battle.effect(Vec3.new(p.x, p.y, p.z + 0x10_0000), PUFF_FX)
    if me.hp == 0 then
        battle.play_sound(BLAST_SOUND)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local TIMEBOMB_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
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
        if s.ticks == 150 or s.ticks == 90 then
            battle.play_sound(TIMEBOMB_TICK_SOUND)
        elseif s.ticks == 30 then
            me.anim, me.anim_loaded = 1, 0xFF
            battle.play_sound(TIMEBOMB_LAST_SOUND)
        elseif s.ticks <= 0 then
            local area = regions.other_area[me.alliance]
            hitbox.spawn(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = 0,
                z = 0x10_0000,
                region = area,
                hit_effect = sparks.blast,
                target = collision.hits_navis,
                self_type = collision.piercing,
                damage = me.damage,
                stamina = me.stamina,
                hit_mod = 3,
            })
            battle.region_effects(me.panel_x, me.panel_y, area, me.alliance, BLAST_FX, 0x10_0000)
            battle.play_sound(BONUS_SOUND)
            battle.shake_camera(3, 60)
            me:set_action(2)
        end
    end,
}

local TIMEBOMB_KIND = new.kind {
    id = "trap/timebomb",
    pool = "attack",
    state = { ticks = "u16" },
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
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 50, 50
            me.timer = 6000
            ;(me.state :: TimeBombState).ticks = 210
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision:set_region(nil)
            me.collision:present()
            battle.play_sound(APPEAR_SOUND)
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
                local fn = TIMEBOMB_ACTIONS[a]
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
                    local o = battle.spawn(TIMEBOMB_KIND)
                    if o then
                        o.panel_x, o.panel_y = rx, ry
                        o.alliance, o.flip = me.alliance, me.flip
                        o:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        o.run_while_dimmed = true
                        obstacle.register(o, me.alliance, 1)
                    end
                else
                    battle.effect(me.pos, PUFF_FX)
                end
                me.timer = 18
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
--    6000t armed invisible mine (0c-24), 300 piercing/breaking dmg on step.
-- =============================================================================
local MINE_KIND = land_mine.make_kind {
    id = "trap/mine",
    sprite = MINE_SPRITE,
    hop_sound = MINE_HOP_SOUND,
    blast = BLAST_FX,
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
--    Detonates into 3x3 Fire blast (SFX 0xED) ONLY when struck by Fire-element damage!
-- =============================================================================
local function blkbomb_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    local p = me.pos
    battle.effect(Vec3.new(p.x, p.y, p.z + 0x10_0000), PUFF_FX)
    if me.hp == 0 then
        battle.play_sound(BLAST_SOUND)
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
            sprite.shadow = "with_sprite"
            sprite.palette = 0
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 100, 100
            me.timer = 6000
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
            -- ROM 0x080DE214: resolve collision first, then check Fire-element damage ([coll+0x1E])!
            if me.has_collision then
                me.collision:remove()
            end
            local fire_hit = me.has_collision and me.collision:element_damage(1) > 0
            if fire_hit then
                hitbox.spawn(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 1, -- fire
                    z = 0x10_0000,
                    region = regions.square,
                    hit_effect = sparks.blast,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.region_effects(me.panel_x, me.panel_y, regions.square, me.alliance, BLAST_FX, 0x10_0000)
                battle.play_sound(BONUS_SOUND)
                battle.shake_camera(3, 60)
                me.hp = 1
                blkbomb_destroy(me)
                return
            end
            obstacle.take_hits(me)
            me:hit_spark()
            obstacle.tick_lifetime(me)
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

-- Parabolic throw projectile for BlkBomb1-3 (18 ticks to x + 3*facing).
type ThrowArcState = {
    start_x: number,
    start_y: number,
    target_px: number,
    target_py: number,
    elapsed: number,
    duration: number,
}

local BLKBOMB_THROW_KIND = new.kind {
    id = "trap/blkbomb-throw",
    pool = "attack",
    state = {
        start_x = "i32",
        start_y = "i32",
        target_px = "u8",
        target_py = "u8",
        elapsed = "u8",
        duration = "u8",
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
            local cx, cy = field.center(me.panel_x, me.panel_y)
            s.start_x, s.start_y = cx, cy
            s.elapsed = 0
            s.duration = 18
            me.pos = Vec3.new(cx, cy, 0x10_0000)
            battle.play_sound(THROW_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: ThrowArcState
            s.elapsed += 1
            local tx, ty = s.target_px, s.target_py
            local end_x, end_y = field.center(tx, ty)
            local frac = math.min(1, s.elapsed / s.duration)
            local px = int.i32(s.start_x + math.floor((end_x - s.start_x) * frac))
            local py = int.i32(s.start_y + math.floor((end_y - s.start_y) * frac))
            local arc_z = int.i32(math.floor(4 * frac * (1 - frac) * 0x48_0000))
            me.pos = Vec3.new(px, py, arc_z)
            if s.elapsed >= s.duration then
                if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, OCCUPIED_PANEL) then
                    local o = battle.spawn(BLKBOMB_KIND)
                    if o then
                        o.panel_x, o.panel_y = tx, ty
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = 1
                        o:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        obstacle.register(o, me.alliance, 1)
                    end
                    battle.play_sound(CRACK_SHOT_SOUND)
                else
                    battle.effect(Vec3.new(end_x, end_y, 0x08_0000), PUFF_FX)
                end
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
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
            end
            if s.timer == 7 then
                local tx = me.panel_x + me.facing * 3
                local ty = me.panel_y
                if field.valid(tx, ty) then
                    local o = battle.spawn(BLKBOMB_THROW_KIND)
                    if o then
                        o.panel_x, o.panel_y = me.panel_x, me.panel_y
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = 1
                        local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                        o:set_damage_word(damage)
                        local st = o.state :: ThrowArcState
                        st.target_px, st.target_py = tx, ty
                    end
                end
            end
            s.timer += 1
            if s.timer >= 20 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 4. Prism (0x08E): Family 48 (0x080B3C2E) -> AtkObj 0x4F (throw 0c-2f) -> AtkObj 0x4E (0c-2a).
--    Parabolic throw 3 panels ahead -> indestructible (0xFFFF HP, 360t life) neutral obstacle
--    that refracts ALL received damage onto the 8 surrounding panels (`regions.ring`, hit_mod=1)!
-- =============================================================================
local function prism_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    battle.effect(me.pos, PUFF_FX)
    battle.play_sound(BLAST_SOUND)
    me.visible = false
    me:set_lifecycle("destroy")
end

local PRISM_KIND = new.kind {
    id = "trap/prism",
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
            sprite:load(PRISM_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 0xFFFF, 0xFFFF
            me.timer = 360
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.neutral_object, collision.everything, 0)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(CRACK_SHOT_SOUND)
            battle.shake_camera(2, 15)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                prism_destroy(me)
                return
            end
            me.visible = true
            me.sprite.white = false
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
                    hitbox.spawn(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0x10_0000,
                        region = regions.ring,
                        hit_effect = sparks.charged,
                        target = collision.hits_navis,
                        self_type = collision.piercing,
                        damage = splash_dmg,
                        hit_mod = 1,
                    })
                    battle.region_effects(me.panel_x, me.panel_y, regions.ring, me.alliance, HEAL_FX, 0x10_0000)
                    battle.play_sound(GUARD_SOUND)
                end
                c:present()
            end
            obstacle.tick_lifetime(me)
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

local PRISM_THROW_KIND = new.kind {
    id = "trap/prism-throw",
    pool = "attack",
    state = {
        start_x = "i32",
        start_y = "i32",
        target_px = "u8",
        target_py = "u8",
        elapsed = "u8",
        duration = "u8",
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
            sprite.shadow = "ground"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            s.start_x, s.start_y = cx, cy
            s.elapsed = 0
            s.duration = 16
            me.pos = Vec3.new(cx, cy, 0x10_0000)
            battle.play_sound(THROW_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: ThrowArcState
            s.elapsed += 1
            local tx, ty = s.target_px, s.target_py
            local end_x, end_y = field.center(tx, ty)
            local frac = math.min(1, s.elapsed / s.duration)
            local px = int.i32(s.start_x + math.floor((end_x - s.start_x) * frac))
            local py = int.i32(s.start_y + math.floor((end_y - s.start_y) * frac))
            local arc_z = int.i32(math.floor(4 * frac * (1 - frac) * 0x48_0000))
            me.pos = Vec3.new(px, py, arc_z)
            if s.elapsed >= s.duration then
                if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, OCCUPIED_PANEL) then
                    local o = battle.spawn(PRISM_KIND)
                    if o then
                        o.panel_x, o.panel_y = tx, ty
                        o.alliance, o.flip = me.alliance, me.flip
                        obstacle.register(o, me.alliance, 1)
                    end
                else
                    battle.effect(Vec3.new(end_x, end_y, 0x08_0000), PUFF_FX)
                end
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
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
        end
        if s.timer == 7 then
            local tx = me.panel_x + me.facing * 3
            local ty = me.panel_y
            if field.valid(tx, ty) then
                local o = battle.spawn(PRISM_THROW_KIND)
                if o then
                    o.panel_x, o.panel_y = me.panel_x, me.panel_y
                    o.alliance, o.flip = me.alliance, me.flip
                    local st = o.state :: ThrowArcState
                    st.target_px, st.target_py = tx, ty
                end
            end
        end
        s.timer += 1
        if s.timer >= 20 then
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 5. Chess pieces: Rook (500 HP, 1800t), Pawn (10 HP, 1200t, A-press LongSwrd),
--    Knight (300 HP, 6000t, 50t parabolic arcs cracking panels for 150 Break dmg).
--    Verified against A6BE 0x080E51BC / 0x080E51D4: sprite 10-3d, flip = alliance ^ 1.
-- =============================================================================
local ROOK_DEBRIS = common_debris.make_kind("trap/rook-debris", asset.sprite("dust"), DUST_FX)

local function rook_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    local p = me.pos
    if me.hp == 0 then
        for _ = 1, 2 do
            common_debris.spawn(ROOK_DEBRIS, battle.jitter(0xF, p), 0)
        end
        battle.effect(Vec3.new(p.x, p.y, p.z + 0x10_0000), DUST_FX)
        battle.play_sound(BLAST_SOUND)
    else
        battle.effect(Vec3.new(p.x, p.y, p.z + 0xC_0000), PUFF_FX)
    end
    me.visible = false
    me:set_lifecycle("destroy")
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
    [2] = rook_destroy,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.slide,
    [6] = obstacle.frozen,
    [7] = obstacle.bubbled,
    [8] = function(_me: Object) end,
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
            me.anim = 4
            me.anim_loaded = 4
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
            me:setup_collision(collision.navi, collision.navi_target, 3)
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

local function spawn_rook(x: number, y: number, side: number): Object?
    local o = battle.spawn(ROOK_KIND, Vec3.new(y, side, 0))
    if not o then
        return nil
    end
    o.panel_x, o.panel_y = x, y
    o.alliance = side
    o.run_while_dimmed = true
    obstacle.register(o, side, 0)
    return o
end

local ROOK_CTRL = new.kind {
    id = "trap/rook-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "Rook",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local user = me.related1
                if user then
                    local tx = user.panel_x + user.facing
                    if field.valid(tx, user.panel_y) and field.check(tx, user.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
                        spawn_rook(tx, user.panel_y, user.alliance)
                        battle.play_sound(APPEAR_SOUND)
                    else
                        battle.effect(user.pos, PUFF_FX)
                    end
                end
                me.timer = 18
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

-- Pawn: 10 HP, 1200t life, attacks ONLY on owner A-press with 90t cooldown (LongSwrd 2x1, hit_mod=3).
type PawnState = { cd: number, anim_timer: number }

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
    [2] = rook_destroy,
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
        if s.anim_timer > 0 then
            s.anim_timer -= 1
            if s.anim_timer == 0 then
                me.anim, me.anim_loaded = 0, 0xFF
            end
        end
        if s.cd > 0 then
            s.cd -= 1
            return
        end
        local owner = battle.player(me.alliance)
        if owner and not owner:status("dead") and owner:pressed("a") then
            s.cd = 90
            s.anim_timer = 10
            me.anim, me.anim_loaded = 2, 0xFF
            local sx = me.panel_x + me.facing
            if field.valid(sx, me.panel_y) then
                hitbox.spawn(me, {
                    panel_x = sx,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.long,
                    hit_effect = sparks.plain,
                    target = collision.hits_navis,
                    self_type = collision.slash,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.region_effects(sx, me.panel_y, regions.long, me.alliance, SLASH_FX, 0x10_0000)
                battle.play_sound(SWING_SOUND)
            end
        end
    end,
}

local PAWN_KIND = new.kind {
    id = "trap/pawn",
    pool = "attack",
    state = { cd = "u8", anim_timer = "u8" },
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
            me.hp, me.max_hp = 10, 10
            me.timer = 1200
            local s = me.state :: PawnState
            s.cd = 0
            s.anim_timer = 0
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision:set_region(nil)
            me.collision:present()
            battle.play_sound(APPEAR_SOUND)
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

local PAWN_CTRL = new.kind {
    id = "trap/pawn-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "Pawn",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local user = me.related1
                if user then
                    local tx = user.panel_x + user.facing
                    if field.valid(tx, user.panel_y) and field.check(tx, user.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
                        local o = battle.spawn(PAWN_KIND)
                        if o then
                            o.panel_x, o.panel_y = tx, user.panel_y
                            o.alliance, o.flip = user.alliance, user.flip
                            o:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                            o.run_while_dimmed = true
                            obstacle.register(o, user.alliance, 1)
                        end
                    else
                        battle.effect(user.pos, PUFF_FX)
                    end
                end
                me.timer = 18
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

-- Knight: 300 HP, 6000t life, hops forward in 50t parabolic arcs tracking enemy row,
-- slamming landing panel for 150 Breaking damage + cracking the panel (ROM 0x080E53C2..0x080E54C2).
type KnightState = {
    mode: number, -- 0 = waiting on ground, 1 = hopping airborne
    wait: number,
    elapsed: number,
    start_x: number,
    start_y: number,
    target_px: number,
    target_py: number,
}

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
    [2] = rook_destroy,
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
        if s.mode == 0 then
            if not field.solid(me.panel_x, me.panel_y) then
                me:set_action(2)
                return
            end
            if s.wait > 0 then
                s.wait -= 1
                return
            end
            -- Pick next hop target: advance 2 panels (or 1 if at edge) and step 1 row toward opponent.
            local opp = battle.player(bit32.bxor(me.alliance, 1))
            local ny = me.panel_y
            if opp and not opp:status("dead") then
                if opp.panel_y > ny and ny < 3 then
                    ny += 1
                elseif opp.panel_y < ny and ny > 1 then
                    ny -= 1
                end
            end
            local nx = me.panel_x + me.facing * 2
            if not field.valid(nx, ny) then
                nx = me.panel_x + me.facing
            end
            if not field.valid(nx, ny) then
                me:set_action(2)
                return
            end
            local cx, cy = field.center(me.panel_x, me.panel_y)
            s.start_x, s.start_y = cx, cy
            s.target_px, s.target_py = nx, ny
            s.elapsed = 0
            s.mode = 1
            me.collision:set_region(nil)
        else
            s.elapsed += 1
            local dur = 50
            local end_x, end_y = field.center(s.target_px, s.target_py)
            local frac = math.min(1, s.elapsed / dur)
            local px = int.i32(s.start_x + math.floor((end_x - s.start_x) * frac))
            local py = int.i32(s.start_y + math.floor((end_y - s.start_y) * frac))
            local arc_z = int.i32(math.floor(4 * frac * (1 - frac) * 0x58_0000))
            me.pos = Vec3.new(px, py, arc_z)
            if s.elapsed >= dur then
                me.panel_x, me.panel_y = s.target_px, s.target_py
                me.future_panel_x, me.future_panel_y = s.target_px, s.target_py
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                me:update_collision_panels()
                -- Slam impact: 150 Breaking damage + crack landing panel!
                battle.hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = BREAK_ELEM,
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.breaking,
                    target = collision.hits_navis,
                    self_type = collision.breaking,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.effect(Vec3.new(end_x, end_y, 0x08_0000), IMPACT_FX)
                field.crack(me.panel_x, me.panel_y)
                battle.play_sound(CRACK_SOUND)
                battle.play_sound(THROW_HEAVY_SOUND)
                battle.shake_camera(2, 20)
                if not field.solid(me.panel_x, me.panel_y) then
                    me:set_action(2)
                    return
                end
                me.collision:set_region(regions.single)
                s.mode = 0
                s.wait = 40
            end
        end
    end,
}

local KNIGHT_KIND = new.kind {
    id = "trap/knight",
    pool = "attack",
    state = {
        mode = "u8",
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
            me.hp, me.max_hp = 300, 300
            me.timer = 6000
            local s = me.state :: KnightState
            s.mode = 0
            s.wait = 40
            s.elapsed = 0
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision:set_region(nil)
            me.collision:present()
            battle.play_sound(APPEAR_SOUND)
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

local KNIGHT_CTRL = new.kind {
    id = "trap/knight-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "Knight",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local user = me.related1
                if user then
                    local tx = user.panel_x + user.facing
                    if field.valid(tx, user.panel_y) and field.check(tx, user.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
                        local o = battle.spawn(KNIGHT_KIND)
                        if o then
                            o.panel_x, o.panel_y = tx, user.panel_y
                            o.alliance, o.flip = user.alliance, user.flip
                            o:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                            o.run_while_dimmed = true
                            obstacle.register(o, user.alliance, 1)
                        end
                    else
                        battle.effect(user.pos, PUFF_FX)
                    end
                end
                me.timer = 18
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
-- 6. Guard (0x076): Action 5 sub 0 (0x080B12D4, 26t window 0x1A, attached shield 0c-03 anim 0).
--    On block, fires ground-bound ShockWav (10-00 anim 2, 10t/panel, SFX 0x7A, stops at holes!).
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
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 2, 0xFF
            me:set_coordinates_from_panel()
            ;(me.state :: GuardWaveState).tick = 0
            battle.play_sound(SHOCKWAVE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: GuardWaveState
            if s.tick == 0 then
                battle.hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x0C_0000,
                    region = regions.single,
                    hit_effect = sparks.plain,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
            end
            s.tick += 1
            if s.tick >= 10 then
                s.tick = 0
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) or not field.solid(nx, me.panel_y) then
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x = nx
                me:set_coordinates_from_panel()
                battle.play_sound(SHOCKWAVE_SOUND)
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local GUARD_ACTION = guard.action {
    id = "guard/action",
    ticks = 26,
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
-- 7. Snake (0x083): Dimming 23 (0x080FA094) -> AtkObj 0x3F -> flying AtkObj 0x3E (10-24, SFX 0xD2).
--    0 holes on own side = 0 snakes (no free fallback hit!).
--    Each hole spawns a flying Wood snake projectile homing on opponent row.
-- =============================================================================
type SnakeProjState = {
    start_x: number,
    start_y: number,
    target_px: number,
    target_py: number,
    elapsed: number,
    duration: number,
    hit_mod: number,
}

local SNAKE_PROJ_KIND = new.kind {
    id = "trap/snake-proj",
    pool = "attack",
    state = {
        start_x = "i32",
        start_y = "i32",
        target_px = "u8",
        target_py = "u8",
        elapsed = "u8",
        duration = "u8",
        hit_mod = "u8",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: SnakeProjState
            me.visible = true
            local sprite = me.sprite
            sprite:load(SNAKE_SPRITE)
            sprite.shadow = "ground"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            s.start_x, s.start_y = cx, cy
            s.elapsed = 0
            s.duration = 12
            me.pos = Vec3.new(cx, cy, 0x10_0000)
            battle.play_sound(SNAKE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: SnakeProjState
            s.elapsed += 1
            local tx, ty = s.target_px, s.target_py
            local end_x, end_y = field.center(tx, ty)
            local frac = math.min(1, s.elapsed / s.duration)
            local px = int.i32(s.start_x + math.floor((end_x - s.start_x) * frac))
            local py = int.i32(s.start_y + math.floor((end_y - s.start_y) * frac))
            me.pos = Vec3.new(px, py, 0x10_0000)
            if s.elapsed >= s.duration then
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
                    hit_mod = s.hit_mod,
                })
                if box then
                    box.run_while_dimmed = true
                end
                battle.effect(Vec3.new(end_x, end_y, 0x10_0000), WOOD_FX)
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type SnakeCtrlState = { count: number, idx: number, tick: number, holes: { number } }

local SNAKE_CTRL = new.kind {
    id = "trap/snake-controller",
    pool = "effect",
    state = { count = "u8", idx = "u8", tick = "u8", holes = "u8[18]" },
    update = dimming_chips.phases {
        name = "Snake",
        effect = function(me: Object)
            local s = me.state :: SnakeCtrlState
            if me.phase_init == 0 then
                local n = 0
                for py = 1, 3 do
                    for px = 1, 6 do
                        local p = field.panel(px, py)
                        if p and p.alliance == me.alliance and (p.kind == "missing" or p.kind == "broken") then
                            n += 1
                            s.holes[n] = bit32.bor(px, bit32.lshift(py, 4))
                        end
                    end
                end
                s.count = n
                s.idx = 0
                s.tick = 0
                battle.play_sound(APPEAR_SOUND)
                me.phase_init = 4
            end
            if s.count == 0 then
                s.tick += 1
                if s.tick >= 16 then
                    dimming_chips.done(me)
                end
                return
            end
            if s.tick % 8 == 0 and s.idx < s.count then
                s.idx += 1
                local packed = s.holes[s.idx]
                local hx = bit32.band(packed, 0x0F)
                local hy = bit32.rshift(packed, 4)
                local opp = battle.player(bit32.bxor(me.alliance, 1))
                local tx = if opp and not opp:status("dead") then opp.panel_x else (if me.alliance == 0 then 5 else 2)
                local ty = if opp and not opp:status("dead") then opp.panel_y else hy
                local o = battle.spawn(SNAKE_PROJ_KIND)
                if o then
                    o.panel_x, o.panel_y = hx, hy
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = 4
                    o.run_while_dimmed = true
                    o:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    local ps = o.state :: SnakeProjState
                    ps.target_px, ps.target_py = tx, ty
                    ps.hit_mod = if s.idx == s.count then 3 else 1
                end
            end
            s.tick += 1
            if s.idx >= s.count and s.tick >= s.count * 8 + 16 then
                dimming_chips.done(me)
            end
        end,
    },
}

-- =============================================================================
-- 8. Hole (0x0A1): Dimming 44 (0x080FB72C) -> AtkObj 0x6C (0x080E37B0).
--    Places a 1 HP DarkHole obstacle (10-42) 1 panel ahead on solid unoccupied panel;
--    waits 300t (anim 0), then opens for 100t (anim 1, SFX 0x8F) setting `api.set_dark_hole`!
-- =============================================================================
type DarkHoleState = { phase: number, ticks: number }

local function darkhole_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    battle.effect(me.pos, PUFF_FX)
    me.visible = false
    me:set_lifecycle("destroy")
end

local DARKHOLE_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
        me.collision:set_region(regions.single)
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
        if s.phase == 0 and s.ticks <= 0 then
            -- Open DarkHole for 100 ticks!
            s.phase = 1
            s.ticks = 100
            me.anim, me.anim_loaded = 1, 0xFF
            api.set_dark_hole(me.alliance, 100)
            battle.play_sound(DARKHOLE_SOUND)
        elseif s.phase == 1 and s.ticks <= 0 then
            me.anim, me.anim_loaded = 2, 0xFF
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
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 1, 1
            me.timer = 600
            local s = me.state :: DarkHoleState
            s.phase = 0
            s.ticks = 300
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision:set_region(nil)
            me.collision:present()
            battle.play_sound(APPEAR_SOUND)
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
                local fn = DARKHOLE_ACTIONS[a]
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
                    if field.valid(tx, user.panel_y) and field.check(tx, user.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
                        local o = battle.spawn(DARKHOLE_KIND)
                        if o then
                            o.panel_x, o.panel_y = tx, user.panel_y
                            o.alliance, o.flip = user.alliance, user.flip
                            o.run_while_dimmed = true
                            obstacle.register(o, user.alliance, 1)
                        end
                    else
                        battle.effect(user.pos, PUFF_FX)
                    end
                end
                me.timer = 18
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
--    64-tick flicker resetting ALL non-missing own-side panels to Normal (SFX 0x10E / 0x10F).
-- =============================================================================
local REPAIR_CHANGER = panel_changer.make_kind("trap/repair-panel-changer")
local REPAIR_CTRL = panel_chips.make { id = "trap/repair-controller", changer = REPAIR_CHANGER, side_only = true }
local REPAIR_CHANGE = panel_changer.change {
    panels = "all",
    panel = "normal",
    ticks = 64,
    flicker = true,
    sides = panel_chips.OWN_AREA,
    tick_sound = CRACK_START_SOUND,
    change_sound = PANEL_POISON_SOUND,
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
    lockout = 0,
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
    lockout = 0,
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
    lockout = 0,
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
    lockout = 0,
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
    dimming = REPAIR_CTRL.hook(REPAIR_CHANGE),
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
