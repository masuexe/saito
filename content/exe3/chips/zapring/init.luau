--!strict
-- EXE3 ZapRing, Rope, Tornado & Burner chips (ROM-verified against A6BE `bn3.gba`):
--   - ZapRing1-3 (0x042..0x044): Fam 14 (`0x080B1C90`) -> Atk #0x0D (`10-03`, arm `0c-1b`, pose `0x36`, SFX `0xB0`):
--                                fires on Tick 1 (`z + 24px`, 20t recovery -> Tick 21 exit), smooth `10/14/18 px/t`,
--                                `hit_mod = 0`, Paralyze `90/140/190`t (`0x10..0x12`), stops on ANY collision.
--   - Rope1-3    (0x04E..0x050): Fam 50 (`0x080B3E10`, `lockout = 54`) -> Atk #0x62 (`0x080E2334`):
--                                scans ALL 8 surrounding solid panels on Tick 10 for enemy actors and spawns
--                                destructible 1-HP Wood vine pillars (`10-2e`, `hit_mod = 0`, Immobilize `120/180/240`t)!
--   - Tornado    (0x041):        Fam 15 (`0x080B1D6E`, `lockout = 8`) -> Atk #0x0E (`0c-1a` pal 1, arm `0c-19`, SFX `0xC9`):
--                                8 hits (`hit_mod = 1`, `sparks.heavy`); Sand Panel combo -> 16 hits Plus `+`, pal 2!
--   - Burner     (0x036):        Fam 36 (`0x080B3316`, `B/F/Q/S/W`, `15 MB`, `130 dmg`, `lockout = 48`) ->
--                                2-stage 5-panel PLUS (`+`) flame (`10-22` `with_sprite`, `21t`, SFX `0x80` x2).

local anims = require("../lib/anims")
local attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")

local ZAPRING_SPRITE = asset.sprite("zapring") -- A6BE `10-03`
local ZAPRING_ARM = attachment.look { sprite = asset.sprite("zapring-arm"), palette = 0 } -- A6BE `0c-1b`
local ROPE_VINE_SPRITE = asset.sprite("rope-vine") -- A6BE `10-2e`
local TORNADO_SPRITE = asset.sprite("tornado") -- A6BE `0c-1a`
local TWISTER_ARM = attachment.look { sprite = asset.sprite("twister-arm"), palette = 0 } -- A6BE `0c-19`
local FIRE_PILLAR_SPRITE = asset.sprite("fire-pillar") -- A6BE `10-22`
local ROPE_DESTROY_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 2, palette = 0, steps = 4 }

local ZAPRING_SOUND = asset.sound("zapring") -- A6BE 0xB0
local VINES_SOUND = asset.sound("vines") -- A6BE 0xFF
local TWISTER_SOUND = asset.sound("twister") -- A6BE 0xC9
local FLAME_SOUND = asset.sound("damage") -- A6BE 0x80
local HIT_SOUND = asset.sound("hit") -- A6BE 0x6F

-- =============================================================================
-- 1. ZapRing1 / ZapRing2 / ZapRing3 (Atk #0x0D: `10-03`, `hit_mod=0`, 10/14/18 px/t)
-- =============================================================================
-- ROM `0x080D7190` (`0x10, 0x11, 0x12`) -> `0x080B5A0C`: Paralyze `90 / 140 / 190` ticks!
local ZAPRING_PARA = { statuses.paralyze_90, statuses.paralyze_140, statuses.paralyze_190 }

type RingState = { speed_px: number, tier: number }

local RING_KIND = new.kind {
    id = "zapring/ring",
    pool = "attack",
    state = { speed_px = "u8", tier = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: RingState
            local z = me.pos.z
            me.visible = true
            local sprite = me.sprite
            sprite:load(ZAPRING_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(0) -- ROM 0x080D71D8: `10-03` ring sprite is unflipped
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, z)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 0)
            me.collision:set_hit_effect(sparks.elec)
            me.collision.status_base = ZAPRING_PARA[s.tier] or statuses.paralyze_90
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: RingState
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * s.speed_px * 0x01_0000), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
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

type ActTimer = { timer: number }

local function make_zapring_action(id: string, speed_px: number, tier: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.FLAMETHROWER)
                me:open_counter_window()
                me:set_status("using_action", true)
                attachment.attach(me, ZAPRING_ARM, "related", 0)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            -- ROM 0x080B1CF6..0x080B1D6C: spawns ring on Tick 1 (`z = me.pos.z + 0x18_0000`), recovers 20t -> exits Tick 21!
            if s.timer == 1 then
                battle.play_sound(ZAPRING_SOUND)
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    local z = int.i32(me.pos.z + 0x18_0000)
                    local o = battle.spawn(RING_KIND, Vec3.new(0, 0, z))
                    if o then
                        o.panel_x, o.panel_y = sx, me.panel_y
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = 3 -- elec
                        o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        local rs = o.state :: RingState
                        rs.speed_px = speed_px
                        rs.tier = tier
                    end
                end
            elseif s.timer >= 21 then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 2. Rope1 / Rope2 / Rope3 (Fam 50 `0x080B3E10` -> Atk #0x62 `0x080E2334`):
--    Scans ALL 8 surrounding solid panels for enemy actors and spawns destructible
--    1-HP Wood vine pillars (`10-2e`, `hit_mod = 0`, Immobilize `120 / 180 / 240`t)!
-- =============================================================================
local ROPE_OFFSETS: { { number } } = {
    { -1, -1 }, { 0, -1 }, { 1, -1 },
    { -1, 0 },             { 1, 0 },
    { -1, 1 },  { 0, 1 },  { 1, 1 },
}

-- ROM `0x080E23BC` (`0x30, 0x31, 0x32`) -> `0x080B4EF8` + `0x080B5A1A`: Immobilize `120 / 180 / 240` ticks!
local ROPE_IMMOB_180 = new.status {
    id = "rope/immobilize-180",
    requests = 0x00000040,
    duration = 180,
    timer = "immobilize",
}
local ROPE_IMMOB_240 = new.status {
    id = "rope/immobilize-240",
    requests = 0x00000040,
    duration = 240,
    timer = "immobilize",
}
local ROPE_STATUS = { statuses.immobilize, ROPE_IMMOB_180, ROPE_IMMOB_240 }

type RopeVineState = { tick: number, tier: number, armed: boolean, hit_done: boolean }

local ROPE_VINE_KIND = new.kind {
    id = "zapring/rope-vine",
    pool = "attack",
    state = { tick = "u8", tier = "u8", armed = "bool", hit_done = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: RopeVineState
            me.visible = true
            me.hp, me.max_hp = 1, 1
            local sprite = me.sprite
            sprite:load(ROPE_VINE_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            s.tick = 0
            s.armed = false
            s.hit_done = false
            if not me:create_collision() then
                me:free()
                return
            end
            -- ROM 0x080E23A6..0x080E23C0: `thrown_break_object` (`0x35`) vs `hit_by_other_side` (`hit_mod = 0`),
            -- initialized with `c:set_region(nil)` until `anim 0` `[0x01]` at Tick 27!
            me:setup_collision(collision.thrown_break_object, collision.hit_by_other_side, 0)
            me.collision:set_hit_effect(sparks.wood)
            me.collision.status_base = ROPE_STATUS[s.tier] or statuses.immobilize
            me.collision:set_region(nil)
            me.collision:present()
            battle.play_sound(VINES_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            me.sprite.white = false
            local c = me.collision
            c:remove()
            me:hit_spark()
            -- ROM 0x080E250C..0x080E2548 + 0x080E242E: no HP; destroys ONLY on Fire damage, Breaking hit,
            -- body/obstacle hit (`0x3F800000`), or non-solid panel; other hits flash white + SFX `0x6F`.
            local fatal_hit = c:element_damage(1) > 0
                or bit32.btest(c.hit_flags, 2)
                or bit32.btest(c.hit_flags, 0x3F800000)
                or not field.solid(me.panel_x, me.panel_y)
            if battle.over() or fatal_hit then
                if fatal_hit then
                    battle.effect(me.pos, ROPE_DESTROY_FX)
                end
                me.visible = false
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                me.sprite.white = true
                battle.play_sound(HIT_SOUND)
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local s = me.state :: RopeVineState
            s.tick += 1
            if s.tick < 27 then
                -- ROM 0x080E246C..0x080E2474: blinks panel highlight (`lsr #3` -> 4t on / 4t off) before erupting!
                if bit32.band(s.tick, 4) == 0 then
                    field.highlight(me.panel_x, me.panel_y)
                end
            elseif s.tick == 27 then
                s.armed = true
                c:set_region(regions.single)
            elseif s.tick == 34 then
                me.anim, me.anim_loaded = 1, 0xFF
            elseif s.tick == 94 then
                s.armed = false
                c:set_region(nil)
                me.anim, me.anim_loaded = 2, 0xFF
            elseif s.tick >= 116 then
                me.visible = false
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if s.armed then
                field.highlight(me.panel_x, me.panel_y)
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function make_rope_action(id: string, tier: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.ROPE_WINDUP)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            -- ROM 0x080B3E3E..0x080B3F0E: `0x3A` (10t) -> Tick 10 `0x3B` (60t) + spawn vines -> Tick 70 `0x3C` (10t) -> Tick 80 exit!
            if s.timer == 10 then
                me:set_animation(anims.ROPE_HOLD)
                local opp_side = bit32.bxor(me.alliance, 1)
                local enemy_mask = if me.alliance == 0 then 0x15800000 else 0x2A800000
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                for _, off in ROPE_OFFSETS do
                    local px, py = me.panel_x + off[1], me.panel_y + off[2]
                    if field.valid(px, py) and field.solid(px, py) then
                        -- ROM 0x080B3ECC: tests `0x1A000000`/`0x2C000000` (enemy actors + obstacles).
                        local has_enemy = bit32.btest(field.flags(px, py), enemy_mask)
                        if not has_enemy then
                            for _, opp in battle.alive_actors(opp_side) do
                                if opp.panel_x == px and opp.panel_y == py and not opp:status("dead") then
                                    has_enemy = true
                                    break
                                end
                            end
                        end
                        if has_enemy then
                            local v = battle.spawn(ROPE_VINE_KIND)
                            if v then
                                v.panel_x, v.panel_y = px, py
                                v.alliance, v.flip = me.alliance, me.flip
                                v.element = 4 -- wood
                                v:set_damage_word(damage)
                                ;(v.state :: RopeVineState).tier = tier
                            end
                        end
                    end
                end
            elseif s.timer == 70 then
                me:set_animation(anims.ROPE_END)
            elseif s.timer >= 80 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 3. Tornado (0x041): 8 hits `hit_mod=1` (`regions.single`), Sand Panel -> 16 hits `regions.single`, pal 2!
-- =============================================================================
type TornadoState = { hits: number, max_hits: number, interval: number, step_cd: number, tick: number, sand_boost: boolean }

local TORNADO_KIND = new.kind {
    id = "zapring/tornado",
    pool = "attack",
    state = { hits = "u8", max_hits = "u8", interval = "u8", step_cd = "u8", tick = "u8", sand_boost = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: TornadoState
            local p = field.panel(me.panel_x, me.panel_y)
            s.sand_boost = p ~= nil and p.kind == "sand"
            s.max_hits = if s.sand_boost then 16 else 8
            s.interval = if s.sand_boost then 2 else 4
            s.step_cd = s.interval
            s.hits = 1
            s.tick = 0
            me.visible = true
            local sprite = me.sprite
            sprite:load(TORNADO_SPRITE)
            sprite.shadow = "with_sprite"
            -- ROM 0x080D7394[0]=1 (normal), 0x080D7468 -> pal 2 on Sand!
            sprite.palette = if s.sand_boost then 2 else 1
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            -- ROM 0x080D7368 / 0x080D7482: persistent `regions.single` re-armed every 4t (2t Sand), `sparks.heavy`, `hit_mod = 1`.
            me:setup_collision(collision.attack, collision.hits_navis, 1)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(TWISTER_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                c:present()
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local s = me.state :: TornadoState
            s.tick += 1
            if s.tick >= 32 then
                c:set_region(nil)
                c:present()
                me:set_lifecycle("destroy")
                return
            end
            s.step_cd -= 1
            if s.step_cd <= 0 then
                s.step_cd = s.interval
                if s.hits < s.max_hits then
                    s.hits += 1
                    c:set_region(regions.single)
                end
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local TORNADO_ACTION = new.action {
    id = "tornado/action",
    state = { timer = "u16" },
    update = function(me: Object, s: ActTimer)
        if me.step_init == 0 then
            me:set_animation(anims.TWISTER_WINDUP)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, TWISTER_ARM, "related", 0)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        -- ROM 0x080B1D9A..0x080B1ED4: `0x2D`+a0 (11t) -> Tick 11 `0x2E`+a1 (1t) -> Tick 12 `0x2F`+a2 (32t) + spawn -> Tick 44 `0x30`+a3 (5t) -> Tick 49 exit!
        if s.timer == 11 then
            me:set_animation(anims.TWISTER_OPEN)
            attachment.attach(me, TWISTER_ARM, "related", 1)
        elseif s.timer == 12 then
            me:set_animation(anims.TWISTER_HOLD)
            attachment.attach(me, TWISTER_ARM, "related", 2)
            battle.play_sound(TWISTER_SOUND)
            local tx = me.panel_x + me.facing * 2
            if field.valid(tx, me.panel_y) then
                local o = battle.spawn(TORNADO_KIND)
                if o then
                    o.panel_x, o.panel_y = tx, me.panel_y
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = 0
                    o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                end
            end
        elseif s.timer == 44 then
            me:set_animation(anims.TWISTER_CLOSE)
            attachment.attach(me, TWISTER_ARM, "related", 3)
        elseif s.timer >= 49 then
            me.related1 = nil
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 4. Burner (0x036): 2-stage 5-panel PLUS (`+`) flame centered on user's panel!
-- =============================================================================
type BurnerFlameState = { tick: number, hit_done: boolean }

local BURNER_FLAME_KIND = new.kind {
    id = "zapring/burner-flame",
    pool = "attack",
    state = { tick = "u8", hit_done = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(FIRE_PILLAR_SPRITE)
            -- ROM 0x080DD328: `0x08002DB8` -> `with_sprite` (`part 0` is base of fire pillar, NOT floor shadow)!
            sprite.shadow = "with_sprite"
            sprite:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            local s = me.state :: BurnerFlameState
            s.tick = 0
            s.hit_done = false
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.fire)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: BurnerFlameState
            if c.hit_flags ~= 0 then
                s.hit_done = true
                c:set_region(nil)
            end
            s.tick += 1
            -- ROM 0x080DD3D8..0x080DD420: anim 0 (`3t`) -> anim 1 (`15t`) -> anim 2 (`3t`) = 21t armed through anim 2!
            if s.tick == 3 then
                me.anim, me.anim_loaded = 1, 0xFF
            elseif s.tick == 18 then
                me.anim, me.anim_loaded = 2, 0xFF
            elseif s.tick >= 21 then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function spawn_burner_flame(me: Object, px: number, py: number, damage: number)
    if not field.valid(px, py) or not field.solid(px, py) then
        return
    end
    local f = battle.spawn(BURNER_FLAME_KIND)
    if f then
        f.panel_x, f.panel_y = px, py
        f.alliance, f.flip = me.alliance, me.flip
        f.element = 1 -- fire
        f:set_damage_word(damage)
    end
end

type BurnerActState = { timer: number, ignited: boolean, orig_x: number, orig_y: number }

local BURNER_ACTION = new.action {
    id = "burner/action",
    state = { timer = "u16", ignited = "bool", orig_x = "u8", orig_y = "u8" },
    update = function(me: Object, s: BurnerActState)
        if me.step_init == 0 then
            me:set_animation(anims.THROW_LOW)
            me:open_counter_window()
            me:set_status("using_action", true)
            s.timer = 0
            s.ignited = false
            s.orig_x, s.orig_y = me.panel_x, me.panel_y
            me.step_init = 4
            return
        end
        s.timer += 1
        local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
        -- ROM 0x080B3352..0x080B3460: anim `0x23` (`34t`, `[0x01]` at Tick 12) + `10t` hold = 44t total!
        -- If user's panel is non-solid at Tick 12, BOTH Stage 1 and Stage 2 are skipped (`0x080B3368`)!
        if s.timer == 12 then
            if field.solid(me.panel_x, me.panel_y) then
                s.ignited = true
                s.orig_x, s.orig_y = me.panel_x, me.panel_y
                me:reserve_panel(s.orig_x, s.orig_y)
                if me.has_collision then
                    me.collision:set_region(nil)
                end
                spawn_burner_flame(me, me.panel_x, me.panel_y, damage)
                battle.play_sound(FLAME_SOUND)
            end
        elseif s.timer == 22 then
            if s.ignited then
                local cardinals = { { 0, -1 }, { 0, 1 }, { 1, 0 }, { -1, 0 } }
                for _, off in cardinals do
                    spawn_burner_flame(me, s.orig_x + off[1], s.orig_y + off[2], damage)
                end
                battle.play_sound(FLAME_SOUND)
            end
        elseif s.timer >= 44 then
            if s.ignited then
                me:unreserve_panel(s.orig_x, s.orig_y)
                if me.has_collision then
                    me.collision:set_region(regions.single)
                    me:update_collision_panels()
                end
            end
            me:exit_attack()
        end
    end,
}

local zapring1: Chip = {
    action = make_zapring_action("zapring1/action", 10, 1),
    codes = { "A", "M", "P", "Q", "S", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 0,
    mb = 8,
    damage = 20,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local zapring2: Chip = {
    action = make_zapring_action("zapring2/action", 14, 2),
    codes = { "B", "G", "N", "R", "W" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 1,
    mb = 18,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local zapring3: Chip = {
    action = make_zapring_action("zapring3/action", 18, 3),
    codes = { "C", "E", "O", "T", "Z" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 28,
    damage = 60,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local rope1: Chip = {
    action = make_rope_action("rope1/action", 1),
    codes = { "D", "G", "J", "M", "O", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 0,
    mb = 45,
    damage = 50,
    hit_param = 0,
    lockout = 54,
    flags = { "has_damage", "standard_library", "library" },
}

local rope2: Chip = {
    action = make_rope_action("rope2/action", 2),
    codes = { "E", "G", "O", "T", "U" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 1,
    mb = 55,
    damage = 70,
    hit_param = 0,
    lockout = 54,
    flags = { "has_damage", "standard_library", "library" },
}

local rope3: Chip = {
    action = make_rope_action("rope3/action", 3),
    codes = { "H", "I", "T", "U", "V" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 2,
    mb = 65,
    damage = 90,
    hit_param = 0,
    lockout = 54,
    flags = { "has_damage", "standard_library", "library" },
}

local tornado: Chip = {
    action = TORNADO_ACTION,
    codes = { "C", "L", "R", "T", "U" },
    element = "null",
    family = "wind",
    class = "standard",
    rarity = 1,
    mb = 18,
    damage = 20,
    hit_param = 0,
    lockout = 8,
    flags = { "has_damage", "standard_library", "library" },
}

local burner: Chip = {
    action = BURNER_ACTION,
    codes = { "B", "F", "Q", "S", "W" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 2,
    mb = 15,
    damage = 130,
    hit_param = 0,
    lockout = 48,
    flags = { "has_damage", "standard_library", "library" },
}

return {
    zapring1 = zapring1,
    zapring2 = zapring2,
    zapring3 = zapring3,
    rope1 = rope1,
    rope2 = rope2,
    rope3 = rope3,
    tornado = tornado,
    burner = burner,
}
