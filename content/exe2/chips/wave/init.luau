--!strict
-- EXE2 Waves & Quakes (7 chips, verified against AE2E `bn2.gba`):
--   shockwav, sonicwav, dynawave, bgredwav, quake1, quake2, quake3.

local anims = require("../lib/anims")
local api = require("../rules/api")
local attachment = require("../objects/attachment")
local bombs = require("../lib/bombs")
local collision = require("../rules/collision")
local hitbox = require("../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")

local SHOCKWAVE_SPRITE = asset.sprite("shockwave") -- `"10-00"` (`anim 0/1/2`)
local BGREDWAV_SPRITE = asset.sprite("bgredwav") -- `"0c-35"` (`anim 0`)
local BOMB_SPRITE = asset.sprite("bomb") -- `"0c-02"` (`anim 0`)
local KETTLE_SPRITE = asset.sprite("quake-kettle") -- `"04-11"` (`anim 4`, `pal 0/1/2`)
local PICKAXE_TOOL = attachment.look { sprite = asset.sprite("life-sword"), palette = 0 } -- `"0c-06"` (`anim 0/1`)
local EXPLOSION_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 29 }
local DESPAWN_BEAM_FX = new.effect { sprite = asset.sprite("navi-warp-beam"), anim = 0, palette = 0, steps = 4 }
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }

local SHOCKWAVE_SOUND = asset.sound("shockwave") -- SFX `0x7A`
local ZAPRING_SOUND = asset.sound("zapring") -- SFX `0xB0` (`BgRedWav` initial)
local BGREDWAV_STEP_SOUND = asset.sound("bgredwav-step") -- SFX `0xB3` (`BgRedWav` per-step)
local THROW_SOUND = asset.sound("minibomb-throw") -- SFX `0x77`
local PRISM_LAND_SOUND = asset.sound("prism-land") -- SFX `0x7E` (`Quake1..3` impact)

-- =============================================================================
-- 1. Shockwav / Sonicwav / Dynawave (`Atk08`) & BgRedWav (`Atk89`)
-- =============================================================================
type ShockCellState = {
    step_ticks: number,
    life: number,
    tick: number,
    anim_id: number,
    is_bgredwav: boolean,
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
        is_bgredwav = "bool",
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
            sprite:load(if s.is_bgredwav then BGREDWAV_SPRITE else SHOCKWAVE_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = 0
            sprite:set_flip(if s.is_bgredwav then me.alliance else bit32.bxor(me.alliance, 1))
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
            battle.play_sound(if s.is_bgredwav then BGREDWAV_STEP_SOUND else SHOCKWAVE_SOUND)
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
                -- AE2E `Atk89` (`0x080B7CFA`, `0x080B7D5A`): BgRedWav stops advancing in any row that hits!
                -- (`Atk08` Shockwav/Sonicwav/Dynawave pierces actors and obstacles!)
                if s.is_bgredwav then
                    s.spawned_next = true
                end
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
                        ns.is_bgredwav = s.is_bgredwav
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

type WaveActState = { timer: number, fizzle: boolean }

local function make_shockwave_action(id: string, step_ticks: number, life: number, anim_id: number): Action
    return new.action {
        id = id,
        state = { timer = "u16", fizzle = "bool" },
        update = function(me: Object, s: WaveActState)
            if me.step_init == 0 then
                me:set_animation(anims.PANLOUT)
                attachment.attach(me, PICKAXE_TOOL, "related", 0)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                s.fizzle = false
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 16 then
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
                        cs.is_bgredwav = false
                    end
                end
            elseif s.timer == 32 then
                me:set_animation(anims.PANLOUT_END)
                attachment.attach(me, PICKAXE_TOOL, "related", 1)
            elseif s.timer >= 37 then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

local BGREDWAV_ACTION = new.action {
    id = "bgredwav/action",
    state = { timer = "u16", fizzle = "bool" },
    update = function(me: Object, s: WaveActState)
        if me.step_init == 0 then
            -- AE2E `ChipAct46_BgRedWav` (`0x08088786`): requires Heat Style!
            if api.style_element(me.alliance) ~= "heat" then
                api.start_fizzle(me)
                s.timer = 0
                s.fizzle = true
                me.step_init = 4
                return
            end
            me:set_animation(anims.THROW_ARM)
            me:open_counter_window()
            me:set_status("using_action", true)
            battle.play_sound(ZAPRING_SOUND)
            s.timer = 0
            s.fizzle = false
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.fizzle then
            if s.timer >= 10 then
                me:exit_attack()
            end
            return
        end
        if s.timer == 10 then
            local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            local sx = me.panel_x + me.facing
            for py = 1, 3 do
                if field.valid(sx, py) and field.solid(sx, py) then
                    local cell = battle.spawn(SHOCK_CELL_KIND)
                    if cell then
                        cell.panel_x, cell.panel_y = sx, py
                        cell.alliance, cell.flip = me.alliance, me.flip
                        cell.element = 1
                        cell:set_damage_word(damage)
                        local cs = cell.state :: ShockCellState
                        cs.step_ticks = 20
                        cs.life = 24
                        cs.anim_id = 0
                        cs.is_bgredwav = true
                    end
                end
            end
        elseif s.timer >= 32 then
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 2. Quake1..3 (Chips 42..44, AE2E `ChipAct04` `0x080867EA` & `Atk04` `0x080A6008`):
--    - Throws `"0c-02"` `anim 1` (`7`f hold, SFX `0x77`, `lockout = 60`), arcing `29`f (`vx = 4 px/f`,
--      `g = -0x3C00`, `vz0 = 0x03_6600`) from `(mm.x + 4*facing, mm.y, z=48)` to `(x + 3*facing, y, z=48)`.
--    - Transforms into `"04-11"` `anim 4` (`28`f) `pal 0/1/2` kettle (`0x080A61BC..0x080A61FA`), waits for
--      `anim 4` to finish, then drops `-8 px/f` (`6`f) to `z = 0`.
--    - Blast regions: `Quake1` = `1x1`, `Quake2` = `1x3` wide, `Quake3` = `+` 5-panel cross!
--    - Non-Break (`collision.attack`), `hit_mod = 0` (no mercy iframes!), `Geddon1` center panel crack,
--      followed next tick by `Eff00[0x14]` despawn beam (`0x080A6260`).
-- =============================================================================
local QUAKE_ARC_TICKS = 29
local QUAKE_GRAVITY = -0x3C00
local QUAKE_INIT_VZ = 0x03_6600
local QUAKE_KETTLE_WAIT_TICKS = 28

type QuakeState = {
    tier: number,
    land_px: number,
    land_py: number,
    arc_ticks: number,
    kettle_wait: number,
    vz: number,
    dropping: boolean,
    hold: number,
}

local QUAKE_REGIONS: { [number]: Region } = {
    [1] = regions.single,
    [2] = regions.wide,
    [3] = regions.plus,
}

local QUAKE_KIND = new.kind {
    id = "wave/quake-weight",
    pool = "attack",
    state = {
        tier = "u8",
        land_px = "i8",
        land_py = "i8",
        arc_ticks = "u8",
        kettle_wait = "u8",
        vz = "i32",
        dropping = "bool",
        hold = "u8",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: QuakeState
            me.visible = true
            local sprite = me.sprite
            sprite:load(BOMB_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = 0
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 1, 0xFF
            s.arc_ticks = QUAKE_ARC_TICKS
            s.kettle_wait = 0
            s.vz = QUAKE_INIT_VZ
            s.dropping = false
            s.hold = 0
            me.vel = Vec3.new(me.facing * 0x04_0000, 0, QUAKE_INIT_VZ)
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
            if s.hold > 0 then
                s.hold -= 1
                if s.hold == 0 then
                    battle.effect(me.pos, DESPAWN_BEAM_FX)
                    me.visible = false
                    me:set_lifecycle("destroy")
                end
                return
            end
            if not s.dropping then
                if s.kettle_wait > 0 then
                    s.kettle_wait -= 1
                    me:update_sprite()
                    if s.kettle_wait == 0 then
                        s.dropping = true
                    end
                    return
                end
                s.arc_ticks -= 1
                if s.arc_ticks > 0 then
                    local vz = int.i32(s.vz + QUAKE_GRAVITY)
                    s.vz = vz
                    local p = me.pos
                    me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, math.max(0, int.i32(p.z + vz)))
                    me:update_sprite()
                    return
                end
                local lx, ly = s.land_px, s.land_py
                if not field.valid(lx, ly) then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x, me.panel_y = lx, ly
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0x30_0000)
                local sp = me.sprite
                sp:load(KETTLE_SPRITE)
                sp.shadow = "ground"
                sp:set_flip(bit32.bxor(me.alliance, 1))
                sp.palette = math.clamp(s.tier - 1, 0, 2)
                me.anim, me.anim_loaded = 4, 0xFF
                -- AE2E `0x080A61E6..0x080A61FA`: hold at `z = 48` until `04-11 anim 4` (`28`f) finishes, then drop!
                s.kettle_wait = QUAKE_KETTLE_WAIT_TICKS
                me:update_sprite()
                return
            end

            local nz = math.max(0, int.i32(me.pos.z - 0x08_0000))
            me.pos = Vec3.new(me.pos.x, me.pos.y, nz)
            if nz > 0 then
                me:update_sprite()
                return
            end

            local lx, ly = s.land_px, s.land_py
            if field.valid(lx, ly) and field.solid(lx, ly) then
                local reg = QUAKE_REGIONS[s.tier] or regions.single
                hitbox.spawn(me, {
                    panel_x = lx,
                    panel_y = ly,
                    element = 0,
                    z = 0,
                    region = reg,
                    hit_effect = sparks.plain,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 0,
                })
                -- `PanelApplyGeddon1` (`0x0800854C`) on center `(lx, ly)`:
                local pnl = field.panel(lx, ly)
                if pnl and pnl.kind == "cracked" then
                    field.break_empty(lx, ly)
                else
                    field.crack(lx, ly)
                end
                battle.region_effects(lx, ly, reg, me.alliance, EXPLOSION_FX, 0)
                battle.play_sound(PRISM_LAND_SOUND)
                battle.shake_camera(2, 35)
                -- AE2E `0x080A6260`: despawn on the very next frame with `Eff00[0x14]`!
                s.hold = 1
                me:update_sprite()
            else
                battle.effect(me.pos, PUFF_FX)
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
        state = { timer = "u16", fizzle = "bool" },
        update = function(me: Object, s: WaveActState)
            if me.step_init == 0 then
                me:set_animation(anims.BOMB_THROW)
                attachment.attach(me, bombs.held, "related", 0)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                s.fizzle = false
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 7 then
                me.related1 = nil
                battle.play_sound(THROW_SOUND)
                local p = me.pos
                local origin = Vec3.new(int.i32(p.x + me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
                local q = battle.spawn(QUAKE_KIND, origin)
                if q then
                    q.panel_x, q.panel_y = me.panel_x, me.panel_y
                    q.alliance, q.flip = me.alliance, me.flip
                    q.element = 0
                    q:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    local qs = q.state :: QuakeState
                    qs.tier = tier
                    qs.land_px = me.panel_x + me.facing * 3
                    qs.land_py = me.panel_y
                end
            elseif s.timer >= 22 then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

local shockwav: Chip = {
    action = make_shockwave_action("shockwav/action", 15, 28, 0),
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
    action = make_shockwave_action("sonicwav/action", 10, 21, 1),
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
    action = make_shockwave_action("dynawave/action", 6, 14, 2),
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
    action = BGREDWAV_ACTION,
    codes = { "F", "H", "P", "R", "S", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 4,
    mb = 64,
    damage = 220,
    hit_param = 0,
    lockout = 80,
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
