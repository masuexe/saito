--!strict
-- EXE2 Waves & Quakes (7 chips):
--   shockwav, sonicwav, dynawave, bgredwav, quake1, quake2, quake3.

local anims = require("../lib/anims")
local attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")

local SHOCKWAVE_SPRITE = asset.sprite("shockwave")
local CUBE_SPRITE = asset.sprite("cube")
local PANLOUT_TOOL = attachment.look { sprite = asset.sprite("guts-punch"), palette = 0 }
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }

local SHOCKWAVE_SOUND = asset.sound("shockwave")
local THROW_SOUND = asset.sound("minibomb-throw")
local QUAKE_SOUND = asset.sound("quake")

-- =============================================================================
-- 1. ShockWav / SonicWav / DynaWave / BgRedWav (traveling ground wave cells)
-- =============================================================================
type ShockCellState = {
    step_ticks: number,
    life: number,
    tick: number,
    anim_id: number,
    pal: number,
    spawned_next: boolean,
}

local SHOCK_CELL_KIND: Kind
SHOCK_CELL_KIND = new.kind {
    id = "wave/shockwave-cell",
    pool = "attack",
    state = {
        step_ticks = "u8",
        life = "u8",
        tick = "u8",
        anim_id = "u8",
        pal = "u8",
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
            sprite.palette = s.pal
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = s.anim_id, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            s.tick = 0
            s.spawned_next = false
            if not me:create_collision() then
                me:free()
                return
            end
            local spark = if me.element == 1 then sparks.fire else sparks.shock
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(spark)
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
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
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
                        next_cell.element = me.element
                        next_cell:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        local ns = next_cell.state :: ShockCellState
                        ns.step_ticks = s.step_ticks
                        ns.life = s.life
                        ns.anim_id = s.anim_id
                        ns.pal = s.pal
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

type WaveActState = { timer: number }

local function make_shockwave_action(id: string, step_ticks: number, life: number, anim_id: number, all_rows: boolean, elem: number, pal: number): Action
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
            if s.timer == 16 then
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                local sx = me.panel_x + me.facing
                local y0 = if all_rows then 1 else me.panel_y
                local y1 = if all_rows then 3 else me.panel_y
                for py = y0, y1 do
                    if field.valid(sx, py) and field.solid(sx, py) then
                        local cell = battle.spawn(SHOCK_CELL_KIND)
                        if cell then
                            cell.panel_x, cell.panel_y = sx, py
                            cell.alliance, cell.flip = me.alliance, me.flip
                            cell.element = elem
                            cell:set_damage_word(damage)
                            local cs = cell.state :: ShockCellState
                            cs.step_ticks = step_ticks
                            cs.life = life
                            cs.anim_id = anim_id
                            cs.pal = pal
                        end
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

-- =============================================================================
-- 2. Quake1..3 (Chips 42..44): Drops heavy weight 3 panels ahead!
--    Quake1 = 90 Break, Quake2 = 110 Break + crack, Quake3 = 130 Break + break_panel!
-- =============================================================================
type QuakeState = {
    tier: number,
    z_px: number,
    hold: number,
}

local QUAKE_KIND = new.kind {
    id = "wave/quake-weight",
    pool = "attack",
    state = { tier = "u8", z_px = "i16", hold = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: QuakeState
            me.visible = true
            local sprite = me.sprite
            sprite:load(CUBE_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = 0
            me.anim, me.anim_loaded = 0, 0xFF
            s.z_px = 144
            s.hold = 0
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 144 * 0x10000)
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
            local s = me.state :: QuakeState
            if s.z_px > 0 then
                field.highlight(me.panel_x, me.panel_y)
                s.z_px = math.max(0, s.z_px - 12)
                me.pos = Vec3.new(me.pos.x, me.pos.y, s.z_px * 0x10000)
                if s.z_px == 0 then
                    if field.solid(me.panel_x, me.panel_y) then
                        battle.hitbox(me, {
                            panel_x = me.panel_x,
                            panel_y = me.panel_y,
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
                        if s.tier == 2 then
                            field.crack(me.panel_x, me.panel_y)
                        elseif s.tier >= 3 then
                            field.break_panel(me.panel_x, me.panel_y, nil)
                        end
                        battle.play_sound(QUAKE_SOUND)
                        battle.shake_camera(1, 12)
                    end
                    battle.effect(me.pos, PUFF_FX)
                    s.hold = 12
                end
                me:update_sprite()
                return
            end
            s.hold -= 1
            if s.hold == 0 then
                me.visible = false
                me:set_lifecycle("destroy")
            end
        else
            me:destroy()
        end
    end,
}

local function make_quake_action(id: string, tier: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: WaveActState)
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
                local tx = me.panel_x + me.facing * 3
                if field.valid(tx, me.panel_y) then
                    local q = battle.spawn(QUAKE_KIND)
                    if q then
                        q.panel_x, q.panel_y = tx, me.panel_y
                        q.alliance, q.flip = me.alliance, me.flip
                        q.element = 0
                        q:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        ;(q.state :: QuakeState).tier = tier
                    end
                end
            elseif s.timer >= 22 then
                me:exit_attack()
            end
        end,
    }
end

local shockwav: Chip = {
    action = make_shockwave_action("shockwav/action", 15, 28, 0, false, 0, 0),
    codes = { "H", "J", "L", "R", "U", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 10,
    damage = 40,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local sonicwav: Chip = {
    action = make_shockwave_action("sonicwav/action", 10, 21, 0, false, 0, 1),
    codes = { "E", "I", "M", "S", "W", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 30,
    damage = 60,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local dynawave: Chip = {
    action = make_shockwave_action("dynawave/action", 6, 14, 0, false, 0, 2),
    codes = { "G", "N", "Q", "T", "V", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 50,
    damage = 90,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local bgredwav: Chip = {
    action = make_shockwave_action("bgredwav/action", 8, 18, 0, true, 1, 1),
    codes = { "F", "H", "P", "R", "S", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 4,
    mb = 64,
    damage = 220,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local quake1: Chip = {
    action = make_quake_action("quake1/action", 1),
    codes = { "A", "M", "P", "Q", "W", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 0,
    mb = 16,
    damage = 90,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local quake2: Chip = {
    action = make_quake_action("quake2/action", 2),
    codes = { "B", "G", "N", "Q", "W", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 1,
    mb = 32,
    damage = 110,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

local quake3: Chip = {
    action = make_quake_action("quake3/action", 3),
    codes = { "C", "E", "O", "Q", "W", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 2,
    mb = 64,
    damage = 130,
    hit_param = 0,
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
}

return {
    shockwav = shockwav,
    sonicwav = sonicwav,
    dynawave = dynawave,
    bgredwav = bgredwav,
    quake1 = quake1,
    quake2 = quake2,
    quake3 = quake3,
}
