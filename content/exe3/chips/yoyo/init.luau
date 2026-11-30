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
local looks = require("@exelib/looks")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")

local YOYO_SPRITE = asset.sprite("yoyo-obj") -- A6BE `10-12` anim 4 pal 0/1/2
local BOOMER_SPRITE = asset.sprite("boomer-obj") -- A6BE `10-1d` anim 0
local LANCE_SPRITE = asset.sprite("lance") -- A6BE `0c-27` anim 0
local BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 27 }
local YOYO_SOUND = asset.sound("claw") -- A6BE 0xBD
local HIT_BOMB_SOUND = asset.sound("hit-bomb") -- A6BE 0x76
local BOOMER_SOUND = asset.sound("obstacle-lift") -- A6BE 0xB7
local SWING_SOUND = asset.sound("sword-swing") -- A6BE 0x75

local SOLID_PANEL = 0x10
local OCCUPIED_PANEL = 0x0F880080
local CLASH_HIT_FLAGS = 0x00000003 -- Guard (`0x1`) or Break (`0x2`)
local BODY_OR_OBJ_HIT = 0x3F800000
local YOYO_SPEED = 0x05_0000
local YOYO_ROUND = 8
local YOYO_PANELS = 2
local YOYO_ROUNDS = 2
local YOYO_HEIGHT = 0x08_0000
local OUT, SPIN, BACK = 0, 4, 8

-- =============================================================================
-- 1. Yo-Yo1 / Yo-Yo2 / Yo-Yo3 (Atk #0x3A: +8px z, ground shadow, 3 tip hits)
-- =============================================================================
type YoYoState = {
    left: number,
    pal: number,
}

local function yoyo_roll(me: Object)
    local p = me.pos
    local x = int.i32(p.x + me.vel.x)
    me.pos = Vec3.new(x, p.y, p.z)
    local col = (field.panel_at(x, 0, me.alliance))
    if col ~= me.panel_x then
        me.panel_x = col
        me.collision.panel_x = col
        me.collision:set_region(regions.single)
    end
end

local YOYO_KIND = new.kind {
    id = "yoyo/spinner",
    pool = "attack",
    state = {
        left = "i32",
        pal = "u8",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: YoYoState
            me.visible = true
            local sprite = me.sprite
            sprite:load(YOYO_SPRITE)
            -- ROM 0x080DD03C + 0x080DD040: ground shadow (`part 0` on floor) + unflipped on both consoles.
            sprite.shadow = "ground"
            sprite.palette = s.pal
            looks.by_console(sprite, "hflip", false, true)
            me.anim, me.anim_loaded = 4, 4
            sprite:set_animation(4)
            sprite:step()
            me:set_coordinates_from_panel()
            me.vel = Vec3.new(me.facing * YOYO_SPEED, 0, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            -- ROM 0x080DD060: ColRow 0x4F (`thrown + own_object`) vs 0x50 (`hit_by_other_side`), `hit_mod = 1`.
            me:setup_collision(collision.thrown_object, collision.hit_by_other_side, 1)
            me.collision:set_hit_effect(sparks.plain)
            me.collision.panel_x, me.collision.panel_y = me.panel_x, me.panel_y
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                me.visible = false
                c:set_region(nil)
                c:present()
                me:set_lifecycle("destroy")
                return
            end
            -- ROM 0x080DD274 & 0x080DD096..0x080DD0E2:
            --   - Guard (`0x1`) or Break (`0x2`) clash OR owner interrupted -> explode (`14-00` + `0x76`) and destroy!
            --   - Normal body/object hit -> disarm region until entering next panel or next spin round.
            local clashed = bit32.btest(c.hit_flags, CLASH_HIT_FLAGS)
            if not clashed and bit32.btest(c.hit_flags, BODY_OR_OBJ_HIT) then
                c:set_region(nil)
            end
            local owner = me.related1
            local interrupted = not owner or not owner.active or owner:status("dead") or not owner:status("using_action")
            if clashed or interrupted then
                battle.effect(me.pos, BLAST_FX)
                battle.play_sound(HIT_BOMB_SOUND)
                if owner and owner.related1 == me then
                    owner.related1 = nil
                end
                c:set_region(nil)
                c:present()
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local dimmed = battle.dimmed()
            if not dimmed then
                local s = me.state :: YoYoState
                local a = me.action
                if a == OUT then
                    if me.phase == 0 then
                        me.timer = YOYO_ROUND
                        s.left = YOYO_PANELS
                        me.phase, me.phase_init = 4, 0
                    else
                        local t = me.timer - 1
                        me.timer = t
                        if t ~= 0 then
                            yoyo_roll(me)
                        else
                            me:set_coordinates_from_panel()
                            local left = s.left - 1
                            s.left = left
                            if left <= 0 then
                                me.action, me.phase, me.phase_init = SPIN, 0, 0
                            else
                                me.timer = YOYO_ROUND
                            end
                        end
                    end
                elseif a == SPIN then
                    if me.phase == 0 then
                        me.timer = YOYO_ROUND
                        s.left = YOYO_ROUNDS
                        me.phase, me.phase_init = 4, 0
                    else
                        local t = me.timer - 1
                        me.timer = t
                        if t == 0 then
                            c:set_region(regions.single)
                            local left = s.left - 1
                            s.left = left
                            if left ~= 0 then
                                me.timer = YOYO_ROUND
                            else
                                me.action, me.phase, me.phase_init = BACK, 0, 0
                                local v = me.vel
                                me.vel = Vec3.new(-v.x, v.y, v.z)
                            end
                        end
                    end
                else -- BACK
                    if me.phase == 0 then
                        me.timer = YOYO_ROUND
                        s.left = YOYO_PANELS
                        me.phase, me.phase_init = 4, 0
                    else
                        local t = me.timer - 1
                        me.timer = t
                        if t ~= 0 then
                            yoyo_roll(me)
                        else
                            me:set_coordinates_from_panel()
                            local left = s.left - 1
                            s.left = left
                            if left <= 0 then
                                if owner and owner.related1 == me then
                                    owner.related1 = nil
                                end
                                c:set_region(nil)
                                me.lifecycle = "destroy"
                            else
                                me.timer = YOYO_ROUND
                            end
                        end
                    end
                end
            end
            -- ROM 0x080DD0EE: highlight current panel whenever collision region is armed.
            if c.region ~= nil then
                field.highlight(me.panel_x, me.panel_y)
            end
            if not dimmed then
                me:update_sprite()
            end
            c:present()
        else
            local owner = me.related1
            if owner and owner.related1 == me then
                owner.related1 = nil
            end
            me:destroy()
        end
    end,
}

local function make_yoyo_action(id: string, pal: number): Action
    return new.action {
        id = id,
        update = function(me: Object)
            local step = me.step
            if step == 0 then
                -- ROM 0x080B32C0: open counter window, hold pose `0x36` (no `0c-xx` gun attachment in BN3!).
                me:open_counter_window()
                me:set_animation(anims.FLAMETHROWER)
                me:set_status("using_action", true)
                me.step, me.step_init = 4, 0
            elseif step == 4 then
                -- ROM 0x080B32D2 (tick 1): spawn Yo-Yo at `(panel_x + facing, panel_y, z + 8px)` unconditionally!
                local sx = int.u8(me.panel_x + me.facing)
                local z = int.i32(me.pos.z + YOYO_HEIGHT)
                local o = battle.spawn(YOYO_KIND, Vec3.new(0, 0, z))
                if o then
                    o.panel_x, o.panel_y = sx, me.panel_y
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = me.attack_element
                    o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    o.related1 = me
                    o.run_while_dimmed = true
                    ;(o.state :: YoYoState).pal = pal
                    me.related1 = o
                end
                battle.play_sound(YOYO_SOUND)
                me.step, me.step_init = 8, 0
            else
                -- ROM 0x080B3308: stay locked in `0x36` until Yo-Yo returns or explodes (`related1 == nil`).
                local yo = me.related1
                if yo == nil or not yo.active then
                    me.related1 = nil
                    me:exit_attack()
                end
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
            c:present()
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
            sprite.shadow = "ground"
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
                end
                c:present()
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
