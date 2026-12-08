--!strict
-- EXE3 Wave & Shockwave chips (ROM-verified against A6BE `bn3.gba`):
--   - ShockWav / SonicWav / DynaWave / BigWave (0x02C..0x02E, 0x071):
--     Fam 10 (`0x080B1968`) -> AttackObj #8 (`0x080D68E4`, sprite `10-00` anims 0/1/2/3, SFX `0x7A`):
--     Steps every `15 / 10 / 6 / 4` ticks, keeping each panel's hitbox active across `28 / 21 / 14 / 8` ticks!
--     BigWave is **1 SINGLE ROW** (`me.panel_y`, 4t/panel) that **cracks/breaks every panel crossed**!
--   - Wave / RedWave / MudWave (0x03D..0x03F):
--     Fam 51 (`0x080B3F14`) -> 3x AttackObj #0x6B (`0x080E35DA`, sprite `10-3b` anim 0 pal 0/1/3, SFX `0xB0` + `0xB3`):
--     Steps every 20t with 25t persistent hitbox, STOPS ON FIRST HIT (non-piercing), NO lava/break panel changes!
--     MudWave uses `hit_mod = 1` (flinch without mercy flash).

local anims = require("../lib/anims")
local attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local panels = require("@exelib/panels")

local SHOCKWAVE_SPRITE = asset.sprite("shockwave") -- A6BE `10-00` anims 0/1/2/3
local ELEM_WAVE_SPRITE = asset.sprite("element-wave") -- A6BE `10-3b` anim 0 pal 0/1/3
local PANLOUT_TOOL = attachment.look { sprite = asset.sprite("panlout-tool"), palette = 0 }
local SHOCKWAVE_SOUND = asset.sound("shockwave") -- A6BE 0x7A
local WAVE_CAST_SOUND = asset.sound("zapring") -- A6BE 0xB0
local WAVE_STEP_SOUND = asset.sound("wave-step") -- A6BE 0xB3

-- =============================================================================
-- 1. ShockWav / SonicWav / DynaWave / BigWave (AttackObj #8)
-- =============================================================================
type ShockCellState = {
    step_ticks: number,
    life: number,
    tick: number,
    anim_id: number,
    cracks: boolean,
    spawned_next: boolean,
}


local function crack_silent(x: number, y: number)
    local p = field.panel(x, y)
    if p and p.kind ~= "metal" and field.solid(x, y) then
        if p.kind == "cracked" then
            if field.check(x, y, 0, panels.OCCUPIED) then
                field.set_type(x, y, "broken")
            end
        else
            field.set_type(x, y, "cracked")
        end
    end
end

local SHOCK_CELL_KIND: Kind
SHOCK_CELL_KIND = new.kind {
    id = "wave/shockwave-cell",
    pool = "attack",
    state = {
        step_ticks = "u8",
        life = "u8",
        tick = "u8",
        anim_id = "u8",
        cracks = "bool",
        spawned_next = "bool",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: ShockCellState
            me.visible = true
            local sprite = me.sprite
            sprite:load(SHOCKWAVE_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = s.anim_id, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            s.tick = 0
            s.spawned_next = false
            if s.cracks then
                crack_silent(me.panel_x, me.panel_y)
            end
            if not me:create_collision() then
                me:free()
                return
            end
            local self_type = if s.cracks then collision.thrown else collision.attack
            me:setup_collision(self_type, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.shock)
            me.collision:set_region(regions.single)
            me.collision:present()
            field.highlight(me.panel_x, me.panel_y)
            battle.play_sound(SHOCKWAVE_SOUND)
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
            local s = me.state :: ShockCellState
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            s.tick += 1
            if not s.spawned_next and s.tick >= s.step_ticks then
                s.spawned_next = true
                local nx = me.panel_x + me.facing
                if field.valid(nx, me.panel_y) and field.solid(nx, me.panel_y) then
                    local next_cell = battle.spawn(SHOCK_CELL_KIND)
                    if next_cell then
                        next_cell.panel_x, next_cell.panel_y = nx, me.panel_y
                        next_cell.alliance, next_cell.flip = me.alliance, me.flip
                        next_cell.element = 0
                        next_cell:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        local ns = next_cell.state :: ShockCellState
                        ns.step_ticks = s.step_ticks
                        ns.life = s.life
                        ns.anim_id = s.anim_id
                        ns.cracks = s.cracks
                    end
                end
            end
            if s.tick >= s.life then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            c:present()
            if c.region ~= nil then
                field.highlight(me.panel_x, me.panel_y)
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

-- =============================================================================
-- 2. Wave / RedWave / MudWave (AttackObj #0x6B): 20t step, 25t hitbox, stops on hit!
-- =============================================================================
type ElemWaveState = {
    tick: number,
    pal: number,
    hit_mod: number,
    hit_stopped: boolean,
    spawned_next: boolean,
}

local ELEM_WAVE_KIND: Kind
ELEM_WAVE_KIND = new.kind {
    id = "wave/elemental-cell",
    pool = "attack",
    state = {
        tick = "u8",
        pal = "u8",
        hit_mod = "u8",
        hit_stopped = "bool",
        spawned_next = "bool",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: ElemWaveState
            me.visible = true
            local sprite = me.sprite
            sprite:load(ELEM_WAVE_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = s.pal
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            s.tick = 0
            s.hit_stopped = false
            s.spawned_next = false
            if not me:create_collision() then
                me:free()
                return
            end
            local spark = if me.element == 1
                then sparks.fire
                elseif me.element == 2 then sparks.aqua
                else sparks.wood
            me:setup_collision(collision.attack, collision.hits_both_sides, s.hit_mod)
            me.collision:set_hit_effect(spark)
            me.collision:set_region(regions.single)
            me.collision:present()
            field.highlight(me.panel_x, me.panel_y)
            battle.play_sound(WAVE_STEP_SOUND)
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
            local s = me.state :: ElemWaveState
            if c.hit_flags ~= 0 then
                -- ROM 0x080E36DA / 0x080E373C: stops propagating on first hit!
                s.hit_stopped = true
                c:set_region(nil)
            end
            s.tick += 1
            if not s.spawned_next and not s.hit_stopped and s.tick >= 20 then
                s.spawned_next = true
                local nx = me.panel_x + me.facing
                if field.valid(nx, me.panel_y) and field.solid(nx, me.panel_y) then
                    local next_cell = battle.spawn(ELEM_WAVE_KIND)
                    if next_cell then
                        next_cell.panel_x, next_cell.panel_y = nx, me.panel_y
                        next_cell.alliance, next_cell.flip = me.alliance, me.flip
                        next_cell.element = me.element
                        next_cell:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        local ns = next_cell.state :: ElemWaveState
                        ns.pal = s.pal
                        ns.hit_mod = s.hit_mod
                    end
                end
            end
            if s.tick >= 25 then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            c:present()
            if c.region ~= nil then
                field.highlight(me.panel_x, me.panel_y)
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type WaveActState = { timer: number }

local function make_shockwave_action(id: string, step_ticks: number, life: number, anim_id: number, cracks: boolean): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: WaveActState)
            if me.step_init == 0 then
                me:set_animation(anims.PANLOUT)
                attachment.attach(me, PANLOUT_TOOL, "related", 0)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 17 then
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) and field.solid(sx, me.panel_y) then
                    local cell = battle.spawn(SHOCK_CELL_KIND)
                    if cell then
                        cell.panel_x, cell.panel_y = sx, me.panel_y
                        cell.alliance, cell.flip = me.alliance, me.flip
                        cell.element = 0
                        cell:set_damage_word(damage)
                        local cs = cell.state :: ShockCellState
                        cs.step_ticks = step_ticks
                        cs.life = life
                        cs.anim_id = anim_id
                        cs.cracks = cracks
                    end
                end
            elseif s.timer == 32 then
                me:set_animation(anims.PANLOUT_END)
                attachment.attach(me, PANLOUT_TOOL, "related", 1)
            elseif s.timer >= 37 then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

local function make_elem_wave_action(id: string, elem: number, pal: number, hit_mod: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: WaveActState)
            if me.step_init == 0 then
                me:set_animation(anims.THROW_LOW)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 12 then
                battle.play_sound(WAVE_CAST_SOUND)
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                local sx = me.panel_x + me.facing
                for row = 1, 3 do
                    if field.valid(sx, row) and field.solid(sx, row) then
                        local cell = battle.spawn(ELEM_WAVE_KIND)
                        if cell then
                            cell.panel_x, cell.panel_y = sx, row
                            cell.alliance, cell.flip = me.alliance, me.flip
                            cell.element = elem
                            cell:set_damage_word(damage)
                            local cs = cell.state :: ElemWaveState
                            cs.pal = pal
                            cs.hit_mod = hit_mod
                        end
                    end
                end
            elseif s.timer >= 34 then
                me:exit_attack()
            end
        end,
    }
end

local shockwav: Chip = {
    action = make_shockwave_action("shockwav/action", 15, 28, 0, false),
    codes = { "D", "H", "J", "L", "R" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 10,
    damage = 60,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local sonicwav: Chip = {
    action = make_shockwave_action("sonicwav/action", 10, 21, 1, false),
    codes = { "G", "I", "M", "S", "W" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 26,
    damage = 80,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local dynawave: Chip = {
    action = make_shockwave_action("dynawave/action", 6, 14, 2, false),
    codes = { "E", "N", "Q", "T", "V" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 42,
    damage = 100,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

-- ROM A6BE 0x080B1968 sub 3: 1 single row, 4t/panel, 8t anim, cracks every panel!
local bigwave: Chip = {
    action = make_shockwave_action("bigwave/action", 4, 8, 3, true),
    codes = { "E", "J", "M", "P", "Y" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 3,
    mb = 82,
    damage = 190,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

-- ROM A6BE 0x080B3F14: NO lava on RedWave, NO break on MudWave, MudWave hit_mod = 1!
local wave: Chip = {
    action = make_elem_wave_action("wave/action", 2, 0, 3),
    codes = { "E", "I", "L", "S", "T" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 2,
    mb = 60,
    damage = 80,
    hit_param = 0,
    lockout = 80,
    flags = { "has_damage", "standard_library", "library" },
}

local redwave: Chip = {
    action = make_elem_wave_action("redwave/action", 1, 1, 3),
    codes = { "B", "F", "J", "R", "U" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 2,
    mb = 72,
    damage = 90,
    hit_param = 0,
    lockout = 80,
    flags = { "has_damage", "standard_library", "library" },
}

local mudwave: Chip = {
    action = make_elem_wave_action("mudwave/action", 4, 3, 1),
    codes = { "D", "G", "M", "V", "Z" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 2,
    mb = 84,
    damage = 100,
    hit_param = 0,
    lockout = 80,
    flags = { "has_damage", "standard_library", "library" },
}

return {
    shockwav = shockwav,
    sonicwav = sonicwav,
    dynawave = dynawave,
    bigwave = bigwave,
    wave = wave,
    redwave = redwave,
    mudwave = mudwave,
}
