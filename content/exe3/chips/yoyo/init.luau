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
-- 2. Boomer1 / Boomer2 / Boomer3 (Atk #0x2A `0x080B2CB8` -> `0x080DB0C4`):
--    - Instant spawn on tick 0 (`Chip.lockout = 50`, SFX `0xB7` once, no player lock!).
--    - `10-1d` anim 0 with `shadow = "ground"` (`0x08002C80`) + unflipped (`looks.by_console`).
--    - Continuous `16.16` perimeter velocity (`8 / 9 / 10 px/t`) starting off-screen at `(0,3)`/`(7,3)`
--      along row 3 -> up back col (`6`/`1`) to row 1 -> back along row 1 until off-screen (`0`/`7`),
--      NEVER visiting `(1,2)`/`(6,2)`, `hit_mod = 1`, non-piercing (re-arms on panel change)!
-- =============================================================================
type BoomerState = { speed: number, col_ticks: number, row_ticks: number }

local BOOMER_KIND = new.kind {
    id = "yoyo/boomerang",
    pool = "attack",
    state = { speed = "i32", col_ticks = "u8", row_ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: BoomerState
            me.visible = true
            local sprite = me.sprite
            sprite:load(BOOMER_SPRITE)
            -- ROM 0x080DB108: `10-1d` part 0 is a 32x8 floor shadow (`shadow = "ground"`), unflipped on console.
            sprite.shadow = "ground"
            looks.by_console(sprite, "hflip", false, true)
            me.anim, me.anim_loaded = 0, 0
            sprite:set_animation(0)
            sprite:step()
            me.panel_x = if me.alliance == 0 then 0 else 7
            me.panel_y = 3
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            local spd = s.speed
            local col_t = math.floor(0x28_0000 / spd)
            local row_t = math.floor(0x18_0000 / spd)
            s.col_ticks = col_t
            s.row_ticks = row_t
            me.vel = Vec3.new(me.facing * spd, 0, 0)
            me.timer = col_t
            me.phase = 0
            if not me:create_collision() then
                me:free()
                return
            end
            -- ROM 0x080DB152..0x080DB16A: non-piercing `collision.attack`, `hit_mod = 1`, `sparks.wood`.
            me:setup_collision(collision.attack, collision.hits_navis, 1)
            me.collision:set_hit_effect(sparks.wood)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if c.hit_flags ~= 0 then
                -- ROM 0x080DB182..0x080DB188: disarm collision on hit until entering the next panel!
                c:set_region(nil)
            end
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                c:present()
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: BoomerState
            if me.phase == 0 then
                local nx = int.i32(me.pos.x + me.vel.x)
                me.pos = Vec3.new(nx, me.pos.y, me.pos.z)
                local col = (field.panel_at(nx, 0, me.alliance))
                if col ~= me.panel_x then
                    me.panel_x = col
                    c.panel_x = col
                    c:set_region(regions.single)
                end
                local t = me.timer - 1
                me.timer = t
                if t == 0 then
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
                    local back_col = if me.alliance == 0 then 6 else 1
                    if me.panel_x == back_col then
                        me.vel = Vec3.new(me.vel.x, -s.speed, 0)
                        me.timer = s.row_ticks
                        me.phase = 4
                    else
                        me.timer = s.col_ticks
                    end
                end
            elseif me.phase == 4 then
                local ny = int.i32(me.pos.y + me.vel.y)
                me.pos = Vec3.new(me.pos.x, ny, me.pos.z)
                local _, row = field.panel_at(me.pos.x, ny, me.alliance)
                if row ~= me.panel_y then
                    me.panel_y = row
                    c.panel_y = row
                    c:set_region(regions.single)
                end
                local t = me.timer - 1
                me.timer = t
                if t == 0 then
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
                    if me.panel_y == 1 then
                        me.vel = Vec3.new(-me.vel.x, 0, 0)
                        me.timer = s.col_ticks
                        me.phase = 8
                    else
                        me.timer = s.row_ticks
                    end
                end
            else
                local nx = int.i32(me.pos.x + me.vel.x)
                me.pos = Vec3.new(nx, me.pos.y, me.pos.z)
                local col = (field.panel_at(nx, 0, me.alliance))
                if col ~= me.panel_x then
                    me.panel_x = col
                    c.panel_x = col
                    if field.valid(col, me.panel_y) then
                        c:set_region(regions.single)
                    else
                        c:set_region(nil)
                    end
                end
                local t = me.timer - 1
                me.timer = t
                if t == 0 then
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
                    if not field.valid(me.panel_x, me.panel_y) then
                        c:set_region(nil)
                        me.visible = false
                        c:present()
                        me:set_lifecycle("destroy")
                        return
                    end
                    me.timer = s.col_ticks
                end
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function make_boomer_action(id: string, speed: number): Action
    return new.action {
        id = id,
        update = function(me: Object)
            -- ROM 0x080B2CD8..0x080B2D12: spawns Boomer immediately on tick 0, plays SFX `0xB7` once,
            -- sets `lockout = 50`, and returns to idle immediately!
            local o = battle.spawn(BOOMER_KIND)
            if o then
                o.alliance, o.flip = me.alliance, me.flip
                o.element = 4
                o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                ;(o.state :: BoomerState).speed = speed
            end
            battle.play_sound(BOOMER_SOUND)
            me:exit_attack()
        end,
    }
end

-- =============================================================================
-- 3. Lance (0x04B, `0x080B3934` -> 3x Atk #0x45 `0x080DE54C`):
--    - Instant spawn on tick 0 (`Chip.lockout = 20`, SFX `0x75` once, no player lock!).
--    - Starts 64px behind back col (`6`/`1`), slides in over 8t at `8 px/t` with collision active,
--      holds 20t (`hit_mod = 0`, single-hit, panel highlight, pushes hit victim 1 panel forward)!
-- =============================================================================
type LanceState = { hit_done: boolean }

local LANCE_KIND = new.kind {
    id = "yoyo/lance",
    pool = "attack",
    state = { hit_done = "bool" },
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
            me.anim, me.anim_loaded = 0, 0
            sprite:set_animation(0)
            sprite:step()
            local cx, cy = field.center(me.panel_x, me.panel_y)
            -- Start 64px behind back column and thrust in over 8 ticks at 8 px/t (`0x080DE5B2..0x080DE5CC`).
            me.pos = Vec3.new(int.i32(cx + me.facing * 0x40_0000), cy, 0x10_0000)
            me.vel = Vec3.new(-me.facing * 0x08_0000, 0, 0)
            me.panel_x = (field.panel_at(me.pos.x, 0, me.alliance))
            me.timer = 8
            me.phase = 0
            s.hit_done = false
            if not me:create_collision() then
                me:free()
                return
            end
            -- ROM 0x080DE5DC..0x080DE5F4: non-piercing `collision.attack`, `hit_mod = 0`, armed immediately!
            me:setup_collision(collision.attack, collision.hits_navis, 0)
            me.collision:set_hit_effect(sparks.wood)
            me.collision.panel_x, me.collision.panel_y = me.panel_x, me.panel_y
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                c:present()
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: LanceState
            if c.hit_flags ~= 0 and not s.hit_done then
                s.hit_done = true
                c:set_region(nil)
                -- ROM ColRow 0x4B (`0x0800`/`0x1000`): push hit opponent 1 panel forward!
                local opp_side = bit32.bxor(me.alliance, 1)
                for _, opp in battle.alive_actors(opp_side) do
                    if opp.panel_x == me.panel_x and opp.panel_y == me.panel_y and not opp:status("dead") and not opp:status("super_armor") then
                        local nx = opp.panel_x - me.facing
                        if field.valid(nx, opp.panel_y) then
                            local p = field.panel(nx, opp.panel_y)
                            if p and p.alliance == opp.alliance and field.check(nx, opp.panel_y, SOLID_PANEL, OCCUPIED_PANEL) and opp:can_move() then
                                opp.panel_x = nx
                                opp.future_panel_x, opp.future_panel_y = nx, opp.panel_y
                                opp:set_coordinates_from_panel()
                                opp:update_collision_panels()
                            end
                        end
                    end
                end
            end
            if me.phase == 0 then
                local nx = int.i32(me.pos.x + me.vel.x)
                me.pos = Vec3.new(nx, me.pos.y, me.pos.z)
                local col = (field.panel_at(nx, 0, me.alliance))
                me.panel_x = col
                c.panel_x = col
                local t = me.timer - 1
                me.timer = t
                if t == 0 then
                    me.phase = 4
                    me.timer = 20
                end
            else
                local t = me.timer - 1
                me.timer = t
                if t == 0 then
                    c:set_region(nil)
                    me.visible = false
                    c:present()
                    me:set_lifecycle("destroy")
                    return
                end
            end
            if c.region ~= nil and field.valid(me.panel_x, me.panel_y) then
                field.highlight(me.panel_x, me.panel_y)
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local LANCE_ACTION = new.action {
    id = "lance/action",
    update = function(me: Object)
        -- ROM 0x080B3934..0x080B3968: plays SFX `0x75`, spawns 3 lances immediately, `lockout = 20`, exits!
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
        me:exit_attack()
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
    action = make_boomer_action("boomer1/action", 0x08_0000),
    codes = { "F", "H", "J", "M", "T", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 0,
    mb = 15,
    damage = 60,
    hit_param = 0,
    lockout = 50,
    flags = { "has_damage", "standard_library", "library" },
}

local boomer2: Chip = {
    action = make_boomer_action("boomer2/action", 0x09_0000),
    codes = { "E", "I", "K", "N", "V", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 1,
    mb = 22,
    damage = 80,
    hit_param = 0,
    lockout = 50,
    flags = { "has_damage", "standard_library", "library" },
}

local boomer3: Chip = {
    action = make_boomer_action("boomer3/action", 0x0A_0000),
    codes = { "L", "O", "P", "U", "Z" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 2,
    mb = 30,
    damage = 100,
    hit_param = 0,
    lockout = 50,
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
    lockout = 20,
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
