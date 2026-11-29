--!strict
-- EXE3 Yo-Yo, Boomerang & Lance chips (ROM-verified against A6BE `bn3.gba`):
--   - Yo-Yo1-3 (0x045..0x047): Fam 35 (`0x080B329A`) -> Atk #0x3A (`10-12` anim 4 pal 0/1/2, pose `0x36`, SFX `0xBD`):
--                              smooth 5 px/t forward 3 panels -> **3 hits at tip** (1 arrival + 2 spin hits at 8t) -> return;
--                              **`hit_mod = 1` on ALL hits** (NO mercy flash!), locks player until Yo-Yo returns/destroys!
--   - Boomer1-3 (0x054..0x056): Fam 30 (`0x080B2CB8`) -> Atk #0x2A (`10-1d` anim 0, idle pose, SFX `0xB7`):
--                               13-panel outer perimeter (skips `(1,2)`/`(6,2)`!), **`hit_mod = 1`**, non-piercing (resets per panel)!
--   - Lance (0x04B):            Fam 42 (`0x080B3934`) -> 3x Atk #0x45 (`0c-27` anim 0, idle pose, `z = 0x10_0000`):
--                               thrusts in from back column on rows 3,2,1, persists 20t, **`hit_mod = 0`**, non-piercing,
--                               pushes enemy forward 1 panel ONLY when collision actually connects!

local anims = require("../lib/anims")
local collision = require("../rules/collision")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")

local YOYO_SPRITE = asset.sprite("yoyo-obj") -- A6BE `10-12` anim 4 pal 0/1/2
local BOOMER_SPRITE = asset.sprite("boomer-obj") -- A6BE `10-1d` anim 0
local LANCE_SPRITE = asset.sprite("lance") -- A6BE `0c-27` anim 0
local YOYO_SOUND = asset.sound("claw") -- A6BE 0xBD
local BOOMER_SOUND = asset.sound("obstacle-lift") -- A6BE 0xB7
local SWING_SOUND = asset.sound("sword-swing") -- A6BE 0x75

local SOLID_PANEL = 0x10
local OCCUPIED_PANEL = 0x0F880080

-- =============================================================================
-- 1. Yo-Yo1 / Yo-Yo2 / Yo-Yo3 (Atk #0x3A: 5 px/t, 3 tip hits, hit_mod = 1 ALL)
-- =============================================================================
type YoYoState = {
    phase: number, -- 0=out, 1=spin at tip (2 extra hits), 2=return
    tick: number,
    origin_x: number,
    tip_x: number,
    last_x: number,
    spins_left: number,
    pal: number,
}

local YOYO_KIND = new.kind {
    id = "yoyo/spinner",
    pool = "attack",
    state = {
        phase = "u8",
        tick = "u8",
        origin_x = "u8",
        tip_x = "u8",
        last_x = "u8",
        spins_left = "u8",
        pal = "u8",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: YoYoState
            me.visible = true
            local sprite = me.sprite
            sprite:load(YOYO_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = s.pal
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 4, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            s.phase = 0
            s.tick = 0
            s.last_x = 0 -- triggers hit on initial panel immediately
            s.spins_left = 2 -- 1 arrival hit + 2 spin hits = 3 total tip hits!
            battle.play_sound(YOYO_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: YoYoState
            local function hit_now()
                battle.hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.plain,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 1, -- ROM 0x080DD190: hit_mod = 1 on ALL hits!
                })
            end
            if s.phase == 0 then
                if me.panel_x ~= s.last_x then
                    s.last_x = me.panel_x
                    hit_now()
                    -- Clash/break on solid obstacle if present on this panel.
                    for _, obj in field.all_objects() do
                        if obj.active and obj.panel_x == me.panel_x and obj.panel_y == me.panel_y and obstacle.present(obj) then
                            me:set_lifecycle("destroy")
                            return
                        end
                    end
                    if me.panel_x == s.tip_x then
                        s.phase = 1
                        s.tick = 0
                        me:update_sprite()
                        return
                    end
                end
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x + me.facing * 0x05_0000), p.y, p.z)
                me:set_panel_from_coordinates()
                if not field.valid(me.panel_x, me.panel_y) then
                    me.panel_x = s.tip_x
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
                    s.phase = 1
                    s.tick = 0
                end
            elseif s.phase == 1 then
                s.tick += 1
                if s.spins_left > 0 and s.tick % 8 == 0 then
                    s.spins_left -= 1
                    hit_now()
                end
                if s.spins_left == 0 and s.tick >= 20 then
                    s.phase = 2
                    s.tick = 0
                    s.last_x = me.panel_x
                end
            else
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x - me.facing * 0x05_0000), p.y, p.z)
                me:set_panel_from_coordinates()
                if not field.valid(me.panel_x, me.panel_y) or me.panel_x == s.origin_x then
                    me:set_lifecycle("destroy")
                    return
                end
                if me.panel_x ~= s.last_x then
                    s.last_x = me.panel_x
                    hit_now()
                end
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type YoYoActState = { timer: number, spawned: boolean }

local function make_yoyo_action(id: string, pal: number): Action
    return new.action {
        id = id,
        state = { timer = "u16", spawned = "bool" },
        update = function(me: Object, s: YoYoActState)
            if me.step_init == 0 then
                me:set_animation(anims.FLAMETHROWER)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                s.spawned = false
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 5 and not s.spawned then
                s.spawned = true
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    local o = battle.spawn(YOYO_KIND)
                    if o then
                        o.panel_x, o.panel_y = sx, me.panel_y
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = 0
                        o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        local ys = o.state :: YoYoState
                        ys.origin_x = me.panel_x
                        ys.tip_x = math.clamp(me.panel_x + me.facing * 3, 1, 6)
                        ys.pal = pal
                        me.related1 = o
                    end
                end
            end
            -- ROM 0x080B3308: player stays locked in pose `0x36` until Yo-Yo returns/destroys (or safety cap 90t)!
            if s.spawned then
                local yo = me.related1
                if yo == nil or not yo.active or s.timer >= 90 then
                    me.related1 = nil
                    me:exit_attack()
                end
            elseif s.timer >= 20 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 2. Boomer1 / Boomer2 / Boomer3 (Atk #0x2A: 13-panel outer perimeter, hit_mod=1)
--    ROM starts off-screen at (0,3)/(7,3) and exits at (0,1)/(7,1) — NEVER visits (1,2)/(6,2)!
-- =============================================================================
local PERIMETER_SIDE0: { { number } } = {
    { 1, 3 }, { 2, 3 }, { 3, 3 }, { 4, 3 }, { 5, 3 }, { 6, 3 },
    { 6, 2 }, { 6, 1 },
    { 5, 1 }, { 4, 1 }, { 3, 1 }, { 2, 1 }, { 1, 1 },
}

type BoomerState = { idx: number, tick: number, step_ticks: number, hit_this_panel: boolean }

local BOOMER_KIND = new.kind {
    id = "yoyo/boomerang",
    pool = "attack",
    state = { idx = "u8", tick = "u8", step_ticks = "u8", hit_this_panel = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(BOOMER_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            local s = me.state :: BoomerState
            s.idx = 1
            s.tick = 0
            s.hit_this_panel = false
            local pt = PERIMETER_SIDE0[1]
            me.panel_x = if me.alliance == 0 then pt[1] else (7 - pt[1])
            me.panel_y = pt[2]
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            if not me:create_collision() then
                me:free()
                return
            end
            -- ROM 0x080DB156: non-piercing `collision.attack`, `hit_mod = 1`!
            me:setup_collision(collision.attack, collision.hits_navis, 1)
            me.collision:set_hit_effect(sparks.wood)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(BOOMER_SOUND)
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
            local s = me.state :: BoomerState
            if c.hit_flags ~= 0 then
                -- ROM 0x080DB182: disable collision on hit until entering the next panel!
                s.hit_this_panel = true
                c:set_region(nil)
            end
            s.tick += 1
            if s.tick >= s.step_ticks then
                s.tick = 0
                s.idx += 1
                if s.idx > #PERIMETER_SIDE0 then
                    c:set_region(nil)
                    me:set_lifecycle("destroy")
                    return
                end
                local pt = PERIMETER_SIDE0[s.idx]
                me.panel_x = if me.alliance == 0 then pt[1] else (7 - pt[1])
                me.panel_y = pt[2]
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
                s.hit_this_panel = false
                c.panel_x, c.panel_y = me.panel_x, me.panel_y
                c:set_region(regions.single)
                if s.idx % 4 == 1 then
                    battle.play_sound(BOOMER_SOUND)
                end
            end
            if not s.hit_this_panel then
                c:present()
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type ActTimer = { timer: number }

local function make_boomer_action(id: string, step_ticks: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.idle(me))
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 5 then
                local o = battle.spawn(BOOMER_KIND)
                if o then
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = 4
                    o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    ;(o.state :: BoomerState).step_ticks = step_ticks
                end
            elseif s.timer >= 24 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 3. Lance (0x04B): 3x Atk #0x45 thrusting from back col, hit_mod=0, push on hit!
-- =============================================================================
type LanceState = { tick: number, hit_done: boolean, target_x: number }

local LANCE_KIND = new.kind {
    id = "yoyo/lance",
    pool = "attack",
    state = { tick = "u8", hit_done = "bool", target_x = "i32" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: LanceState
            me.visible = true
            local sprite = me.sprite
            sprite:load(LANCE_SPRITE)
            sprite.shadow = "hidden"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            s.target_x = cx
            -- Start 64px behind back column and thrust in over 8 ticks at 8 px/t (`0x080DE5CA`).
            me.pos = Vec3.new(int.i32(cx + me.facing * 0x40_0000), cy, 0x10_0000)
            s.tick = 0
            s.hit_done = false
            if not me:create_collision() then
                me:free()
                return
            end
            -- ROM 0x080DE5DC: non-piercing `collision.attack`, `hit_mod = 0`!
            me:setup_collision(collision.attack, collision.hits_navis, 0)
            me.collision:set_hit_effect(sparks.wood)
            me.collision:set_region(nil)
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
            local s = me.state :: LanceState
            s.tick += 1
            if s.tick <= 8 then
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x - me.facing * 0x08_0000), p.y, p.z)
                if s.tick == 8 then
                    me.pos = Vec3.new(s.target_x, p.y, 0x10_0000)
                    c.panel_x, c.panel_y = me.panel_x, me.panel_y
                    c:set_region(regions.single)
                    c:present()
                end
            else
                if c.hit_flags ~= 0 and not s.hit_done then
                    s.hit_done = true
                    c:set_region(nil)
                    -- Push hit opponent forward 1 panel ONLY when collision connected!
                    local opp_side = bit32.bxor(me.alliance, 1)
                    for _, opp in battle.alive_actors(opp_side) do
                        if opp.panel_x == me.panel_x and opp.panel_y == me.panel_y and not opp:status("dead") and not opp:status("super_armor") then
                            local nx = me.panel_x - me.facing
                            if field.valid(nx, me.panel_y) then
                                local p = field.panel(nx, me.panel_y)
                                if p and p.alliance == opp.alliance and field.check(nx, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) and opp:can_move() then
                                    opp.panel_x = nx
                                    opp:set_coordinates_from_panel()
                                    opp:update_collision_panels()
                                end
                            end
                        end
                    end
                elseif not s.hit_done then
                    c:present()
                end
                if s.tick >= 28 then
                    c:set_region(nil)
                    me:set_lifecycle("destroy")
                    return
                end
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local LANCE_ACTION = new.action {
    id = "lance/action",
    state = { timer = "u16" },
    update = function(me: Object, s: ActTimer)
        if me.step_init == 0 then
            me:set_animation(anims.idle(me))
            me:set_status("using_action", true)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 2 then
            local back_col = if me.alliance == 0 then 6 else 1
            local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            battle.play_sound(SWING_SOUND)
            for row = 3, 1, -1 do
                local l = battle.spawn(LANCE_KIND)
                if l then
                    l.panel_x, l.panel_y = back_col, row
                    l.alliance, l.flip = me.alliance, me.flip
                    l.element = 4 -- wood
                    l:set_damage_word(damage)
                end
            end
        elseif s.timer >= 20 then
            me:exit_attack()
        end
    end,
}

local yoyo1: Chip = {
    action = make_yoyo_action("yo-yo1/action", 0),
    codes = { "C", "D", "E", "F", "G", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 72,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local yoyo2: Chip = {
    action = make_yoyo_action("yo-yo2/action", 1),
    codes = { "H", "I", "J", "K", "L" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 80,
    damage = 50,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local yoyo3: Chip = {
    action = make_yoyo_action("yo-yo3/action", 2),
    codes = { "M", "N", "O", "P", "Q" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 88,
    damage = 60,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local boomer1: Chip = {
    action = make_boomer_action("boomer1/action", 5),
    codes = { "F", "H", "J", "M", "T", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 0,
    mb = 15,
    damage = 60,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local boomer2: Chip = {
    action = make_boomer_action("boomer2/action", 4),
    codes = { "E", "I", "K", "N", "V", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 1,
    mb = 22,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local boomer3: Chip = {
    action = make_boomer_action("boomer3/action", 3),
    codes = { "L", "O", "P", "U", "Z" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 2,
    mb = 30,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local lance: Chip = {
    action = LANCE_ACTION,
    codes = { "D", "E", "H", "R", "Z" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 2,
    mb = 46,
    damage = 130,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

return {
    ["yo-yo1"] = yoyo1,
    ["yo-yo2"] = yoyo2,
    ["yo-yo3"] = yoyo3,
    boomer1 = boomer1,
    boomer2 = boomer2,
    boomer3 = boomer3,
    lance = lance,
}
