--!strict
-- EXE3 ZapRing, Rope, Tornado & Burner chips (ROM-verified against A6BE `bn3.gba`):
--   - ZapRing1-3 (0x042..0x044): Fam 14 (`0x080B1C90`) -> Atk #0x0D (`10-03`, arm `0c-1b`, pose `0x36`, SFX `0xB0`):
--                                smooth velocity `10/14/18 px/t`, `hit_mod = 0` (NO mercy flash!), escalating Paralyze,
--                                stops on ANY collision (obstacles/shields/actors).
--   - Rope1-3    (0x04E..0x050): Fam 50 (`0x080B3E10`) -> scans ALL 8 surrounding solid panels for enemy actors and
--                                spawns 60-tick destructible Wood vine pillars (`10-2e`, `hit_mod = 0`, Paralyze, SFX `0xFF`)!
--   - Tornado    (0x041):        Fam 15 (`0x080B1D6E`) -> Atk #0x0E (`0c-1a` pal 1, arm `0c-19`, SFX `0xC9`):
--                                8 hits ALL `hit_mod = 1` (NO mercy flash!), normal `collision.attack`;
--                                **Sand Panel combo (`0x080D7468`)**: 16 hits, Plus `+` region, pal 2, Null element!
--   - Burner     (0x036):        Fam 36 (`0x080B3316`) -> 2-stage 5-panel PLUS (`+`) flame (`10-22`, SFX `0x80` x2):
--                                checks user solid panel -> user's own panel `(x, y)` first (15t), then 10t later
--                                4 cardinal neighbors `(0,-1),(0,1),(1,0),(-1,0)` (NO diagonals!), non-piercing `hit_mod=3`!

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

local ZAPRING_SOUND = asset.sound("zapring") -- A6BE 0xB0
local VINES_SOUND = asset.sound("vines") -- A6BE 0xFF
local TWISTER_SOUND = asset.sound("twister") -- A6BE 0xC9
local FLAME_SOUND = asset.sound("damage") -- A6BE 0x80

-- =============================================================================
-- 1. ZapRing1 / ZapRing2 / ZapRing3 (Atk #0x0D: `10-03`, `hit_mod=0`, 10/14/18 px/t)
-- =============================================================================
local ZAPRING_PARA = { statuses.paralyze_90, statuses.paralyze, statuses.paralyze_140 }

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
            me.visible = true
            local sprite = me.sprite
            sprite:load(ZAPRING_SPRITE)
            sprite.shadow = "hidden"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 0)
            me.collision:set_hit_effect(sparks.elec)
            me.collision.status_base = ZAPRING_PARA[s.tier] or statuses.paralyze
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
            if s.timer == 5 then
                battle.play_sound(ZAPRING_SOUND)
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    local o = battle.spawn(RING_KIND)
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
            elseif s.timer >= 18 then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 2. Rope1 / Rope2 / Rope3 (Fam 50 `0x080B3E10` -> Atk #0x62 `0x080E2334`):
--    Scans ALL 8 surrounding solid panels for enemy actors and spawns 60-tick
--    destructible Wood vine pillars (`10-2e`, `hit_mod = 0`, Bind/Paralyze)!
-- =============================================================================
local ROPE_OFFSETS: { { number } } = {
    { -1, -1 }, { 0, -1 }, { 1, -1 },
    { -1, 0 },             { 1, 0 },
    { -1, 1 },  { 0, 1 },  { 1, 1 },
}

local ROPE_PARA = { statuses.paralyze_90, statuses.paralyze, statuses.paralyze_140 }

type RopeVineState = { tick: number, tier: number, hit_done: boolean }

local ROPE_VINE_KIND = new.kind {
    id = "zapring/rope-vine",
    pool = "attack",
    state = { tick = "u8", tier = "u8", hit_done = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: RopeVineState
            me.visible = true
            local sprite = me.sprite
            sprite:load(ROPE_VINE_SPRITE)
            sprite.shadow = "hidden"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            s.tick = 0
            s.hit_done = false
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 0)
            me.collision:set_hit_effect(sparks.wood)
            me.collision.status_base = ROPE_PARA[s.tier] or statuses.paralyze
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(VINES_SOUND)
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
            local s = me.state :: RopeVineState
            if c.hit_flags ~= 0 then
                s.hit_done = true
                c:set_region(nil)
            end
            s.tick += 1
            if s.tick == 8 then
                me.anim, me.anim_loaded = 1, 0xFF
            elseif s.tick == 52 then
                me.anim, me.anim_loaded = 2, 0xFF
            elseif s.tick >= 60 then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if not s.hit_done then
                c:present()
            end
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
            if s.timer == 6 then
                me:set_animation(anims.ROPE_HOLD)
                local opp_side = bit32.bxor(me.alliance, 1)
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                for _, off in ROPE_OFFSETS do
                    local px, py = me.panel_x + off[1], me.panel_y + off[2]
                    if field.valid(px, py) and field.solid(px, py) then
                        local has_enemy = false
                        for _, opp in battle.alive_actors(opp_side) do
                            if opp.panel_x == px and opp.panel_y == py and not opp:status("dead") then
                                has_enemy = true
                                break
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
            elseif s.timer == 56 then
                me:set_animation(anims.ROPE_END)
            elseif s.timer >= 64 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 3. Tornado (0x041): 8 hits `hit_mod=1`, Sand Panel combo -> 16 hits Plus `+`!
-- =============================================================================
type TornadoState = { hits: number, max_hits: number, interval: number, tick: number, sand_boost: boolean }

local TORNADO_KIND = new.kind {
    id = "zapring/tornado",
    pool = "attack",
    state = { hits = "u8", max_hits = "u8", interval = "u8", tick = "u8", sand_boost = "bool" },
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
            s.hits = 0
            s.tick = 0
            me.visible = true
            local sprite = me.sprite
            sprite:load(TORNADO_SPRITE)
            sprite.shadow = "with_sprite"
            -- ROM 0x080D7394[0]=1 (normal), 0x080D7468 -> pal 2 on Sand!
            sprite.palette = if s.sand_boost then 2 else 1
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            battle.play_sound(TWISTER_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: TornadoState
            if s.tick % s.interval == 0 and s.hits < s.max_hits then
                s.hits += 1
                -- ROM 0x080D7450: hit_mod = 1 on ALL hits (never grants mercy flash!), normal collision.attack!
                battle.hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = if s.sand_boost then regions.plus else regions.single,
                    hit_effect = sparks.plain,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 1,
                })
                if s.hits % 4 == 1 then
                    battle.play_sound(TWISTER_SOUND)
                end
            end
            s.tick += 1
            if s.hits >= s.max_hits and s.tick >= s.max_hits * s.interval + 4 then
                me:set_lifecycle("destroy")
                return
            end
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
        if s.timer == 5 then
            me:set_animation(anims.TWISTER_OPEN)
            if me.related1 then
                me.related1.anim = 1
            end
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
        elseif s.timer == 14 then
            me:set_animation(anims.TWISTER_CLOSE)
            if me.related1 then
                me.related1.anim = 3
            end
        elseif s.timer >= 24 then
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
            sprite.shadow = "hidden"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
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
            if battle.over() then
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
            if s.tick == 5 then
                me.anim, me.anim_loaded = 1, 0xFF
            elseif s.tick == 12 then
                me.anim, me.anim_loaded = 2, 0xFF
            elseif s.tick >= 15 then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if not s.hit_done then
                c:present()
            end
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

local BURNER_ACTION = new.action {
    id = "burner/action",
    state = { timer = "u16" },
    update = function(me: Object, s: ActTimer)
        if me.step_init == 0 then
            me:set_animation(anims.THROW_LOW)
            me:open_counter_window()
            me:set_status("using_action", true)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
        if s.timer == 6 then
            -- Stage 1: user's own panel (requires solid!).
            if field.solid(me.panel_x, me.panel_y) then
                spawn_burner_flame(me, me.panel_x, me.panel_y, damage)
                battle.play_sound(FLAME_SOUND)
            end
        elseif s.timer == 16 then
            -- Stage 2 (10t later): 4 cardinal neighbors ONLY (NO diagonals!).
            local cardinals = { { 0, -1 }, { 0, 1 }, { 1, 0 }, { -1, 0 } }
            for _, off in cardinals do
                spawn_burner_flame(me, me.panel_x + off[1], me.panel_y + off[2], damage)
            end
            battle.play_sound(FLAME_SOUND)
        elseif s.timer >= 28 then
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
    lockout = 0,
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
    lockout = 0,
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
    lockout = 0,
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
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local burner: Chip = {
    action = BURNER_ACTION,
    codes = { "A", "B", "F", "Q", "S" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 2,
    mb = 28,
    damage = 150,
    hit_param = 0,
    lockout = 0,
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
