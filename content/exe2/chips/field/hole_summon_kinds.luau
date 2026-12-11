--!strict
-- EXE2 Hole Summon sub-object kinds (`LavaDrag`, `GodStone`, `OldWood` child effects & attacks).

local collision = require("../../rules/collision")
local hitbox = require("../../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")

local SUMMON_SEED_SPRITE = asset.sprite("summon-seed") -- `"0c-0e"`
local LAVADRAG_FLAME_SPRITE = asset.sprite("lavadrag-flame") -- `"10-62"` (`0x080A5046`)
local FIRE_TOWER_SPRITE = asset.sprite("fire-tower") -- `"10-19"` (`Atk97[3]` `0x080B97E8`)
local GODSTONE_PORTAL_SPRITE = asset.sprite("godstone-portal") -- `"0c-3a"`
local GODSTONE_ROCK_SPRITE = asset.sprite("godstone-rock") -- `"0c-3b"`
local OLDWOOD_TOWER_SPRITE = asset.sprite("oldwood-tower") -- `"0c-0d"`
local SHATTER_DEBRIS_SPRITE = asset.sprite("shatter-debris") -- `"14-05"`
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local SHATTER_DEBRIS_0_FX = new.effect { sprite = SHATTER_DEBRIS_SPRITE, anim = 0, palette = 0, steps = 16 }
local SHATTER_DEBRIS_1_FX = new.effect { sprite = SHATTER_DEBRIS_SPRITE, anim = 1, palette = 0, steps = 16 }
local STONE_BREAK_SOUND = asset.sound("stone-break") -- SFX `0x95`
local FROST_CHIME_SOUND = asset.sound("frost-chime") -- SFX `0x9C` (`OldWood` tower)
local HEAT_PILLAR_SOUND = asset.sound("heat-pillar") -- SFX `0x80`

local M = {}

function M.actor_on_panel(px: number, py: number): boolean
    for s = 0, 1 do
        for _, a in battle.alive_actors(s) do
            if a.panel_x == px and a.panel_y == py and not a:status("dead") then
                return true
            end
        end
    end
    return false
end

function M.opp_actor_on_panel(opp_side: number, px: number, py: number): boolean
    for _, a in battle.alive_actors(opp_side) do
        if a.panel_x == px and a.panel_y == py and not a:status("dead") then
            return true
        end
    end
    return false
end

function M.hole_unoccupied(tx: number, ty: number): boolean
    if not field.valid(tx, ty) or field.solid(tx, ty) then
        return false
    end
    if bit32.btest(field.flags(tx, ty), 0x0F80_0000) or M.actor_on_panel(tx, ty) then
        return false
    end
    return true
end

-- AE2E `Atk98` (`0x080B9A6C`): falling `"0c-0e"` summon seed (`with_sprite`, `z = 256 -> 0` at `8 px/f` for `32`f).
M.SUMMON_SEED_KIND = new.kind {
    id = "field/summon-seed",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.visible = true
            local sp = me.sprite
            sp:load(SUMMON_SEED_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0x100_0000)
            me.run_while_dimmed = true
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local p = me.pos
            local nz = int.i32(p.z - 0x08_0000)
            if nz <= 0 then
                me.pos = Vec3.new(p.x, p.y, 0)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me.pos = Vec3.new(p.x, p.y, nz)
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

-- AE2E `Act58_LavaDrag` (`0x080A5046`) attached flame breath (`10-62`, `anim 0` 8f loop, `SpriteNoShadow`, `flip = alliance ^ 1`).
M.LAVADRAG_FLAME_KIND = new.kind {
    id = "field/lavadrag-flame",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.visible = true
            local sp = me.sprite
            sp:load(LAVADRAG_FLAME_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me.run_while_dimmed = true
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local owner = me.related1
            if not owner or not owner.active or me.timer <= 0 then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me.timer -= 1
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

-- AE2E `Atk97_TowerEruption` (`0x080B9810`, `sub = 3`): `10-19` FireTower (`SpriteNoShadow`).
-- `30`f blinking telegraph (`Eff06[1]` `5f on / 5f off`) -> `anim 0` (`6`f) + `SFX 0x80` -> `anim 1` (`60`f active `200` Fire) -> `anim 0` (`6`f).
type LavaTowerState = { stage: number, hit_done: boolean }

M.LAVADRAG_TOWER_KIND = new.kind {
    id = "field/lavadrag-tower",
    pool = "attack",
    state = { stage = "u8", hit_done = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = false
            local sp = me.sprite
            sp:load(FIRE_TOWER_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.run_while_dimmed = true
            local s = me.state :: LavaTowerState
            s.stage = 0
            s.hit_done = false
            me.timer = 30
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.fire)
            me.collision:set_region(nil)
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            local s = me.state :: LavaTowerState
            if not s.hit_done and c.hit_flags ~= 0 then
                me:hit_spark()
                s.hit_done = true
                c:set_region(nil)
            end
            if s.stage == 0 then
                local elapsed = 30 - me.timer
                if (elapsed % 10) < 5 then
                    field.highlight(me.panel_x, me.panel_y)
                end
                me.timer -= 1
                if me.timer <= 0 then
                    me.visible = true
                    me.anim, me.anim_loaded = 0, 0xFF
                    battle.play_sound(HEAT_PILLAR_SOUND)
                    s.stage = 1
                    me.timer = 6
                end
            elseif s.stage == 1 then
                me.timer -= 1
                if me.timer <= 0 then
                    me.anim, me.anim_loaded = 1, 0xFF
                    if not s.hit_done then
                        c:set_region(regions.single)
                    end
                    s.stage = 2
                    me.timer = 60
                end
            elseif s.stage == 2 then
                if not s.hit_done then
                    field.highlight(me.panel_x, me.panel_y)
                end
                me.timer -= 1
                if me.timer <= 0 then
                    c:set_region(nil)
                    me.anim, me.anim_loaded = 0, 0xFF
                    s.stage = 3
                    me.timer = 6
                end
            else
                me.timer -= 1
                if me.timer <= 0 then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            if c.region ~= nil then
                c:present()
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
        else
            me:destroy()
        end
    end,
}

type GodStonePortalOwnerState = { wave_seq: number }
type GodStonePortalState = { last_wave: number, slam_ticks: number }

M.GODSTONE_PORTAL_KIND = new.kind {
    id = "field/godstone-portal",
    pool = "effect",
    state = { last_wave = "u8", slam_ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: GodStonePortalState
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(GODSTONE_PORTAL_SPRITE)
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            sp.mosaic = 15
            sp.alpha = 1
            me.anim, me.anim_loaded = 0, 0xFF
            -- Render even when neighbor row (`ty - 1` or `ty + 1`) is OOB (`0` or `4`).
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0)
            me.run_while_dimmed = true
            s.last_wave = 0
            s.slam_ticks = 0
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local owner = me.related1
            if not owner or not owner.active or owner.lifecycle == "destroy" or not owner.visible then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me.sprite.mosaic = owner.sprite.mosaic
            me.sprite.alpha = owner.sprite.alpha
            local os = owner.state :: GodStonePortalOwnerState
            if os.wave_seq ~= s.last_wave then
                s.last_wave = os.wave_seq
                me.anim, me.anim_loaded = 1, 0xFF
                s.slam_ticks = 35
            elseif s.slam_ticks > 0 then
                s.slam_ticks -= 1
                if s.slam_ticks == 0 then
                    me.anim, me.anim_loaded = 0, 0xFF
                end
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

-- AE2E `Atk9A` (`GODSTONE_BOULDER_KIND`): Dimming Null NON-Break (`collision.attack`, `self=0x09`), no fall highlight.
M.GODSTONE_ROCK_KIND = new.kind {
    id = "field/godstone-rock",
    pool = "attack",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(GODSTONE_ROCK_SPRITE)
            sp.shadow = "ground"
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x100_0000)
            me.run_while_dimmed = true
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local p = me.pos
            local nz = math.max(0, int.i32(p.z - 0x08_0000))
            me.pos = Vec3.new(p.x, p.y, nz)
            if nz == 0 then
                local occupied = bit32.btest(field.flags(me.panel_x, me.panel_y), 0x3F80_0000) or M.actor_on_panel(me.panel_x, me.panel_y)
                local hit_panel = field.solid(me.panel_x, me.panel_y) or occupied
                hitbox.dim(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.plain,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                if hit_panel then
                    local ox0 = ((battle.rng() % 17) - 8) * 0x1_0000
                    local oy0 = ((battle.rng() % 9) - 4) * 0x1_0000
                    local d0 = battle.effect(Vec3.new(int.i32(p.x + ox0), int.i32(p.y + oy0), 0x10_0000), SHATTER_DEBRIS_0_FX)
                    if d0 then
                        d0.run_while_dimmed = true
                    end
                    local ox1 = ((battle.rng() % 17) - 8) * 0x1_0000
                    local oy1 = ((battle.rng() % 9) - 4) * 0x1_0000
                    local d1 = battle.effect(Vec3.new(int.i32(p.x + ox1), int.i32(p.y + oy1), 0x10_0000), SHATTER_DEBRIS_1_FX)
                    if d1 then
                        d1.run_while_dimmed = true
                    end
                    local fx = battle.effect(Vec3.new(p.x, p.y, 0x10_0000), PUFF_FX)
                    if fx then
                        fx.run_while_dimmed = true
                    end
                    battle.play_sound(STONE_BREAK_SOUND)
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type OldWoodTowerState = { stage: number, hit_done: boolean }

M.OLDWOOD_TOWER_KIND = new.kind {
    id = "field/oldwood-tower",
    pool = "attack",
    state = { stage = "u8", hit_done = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: OldWoodTowerState
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = false
            local sp = me.sprite
            sp:load(OLDWOOD_TOWER_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.run_while_dimmed = true
            s.stage = 0
            s.hit_done = false
            me.timer = 30
            me:set_lifecycle("update")
        elseif l == "update" then
            if me.has_collision then
                local c = me.collision
                c:remove()
                if not s.hit_done and c.hit_flags ~= 0 then
                    me:hit_spark()
                    s.hit_done = true
                    c:set_region(nil)
                end
            end
            if s.stage == 0 then
                local elapsed = 30 - me.timer
                if (elapsed % 10) < 5 then
                    field.highlight(me.panel_x, me.panel_y)
                end
                me.timer -= 1
                if me.timer <= 0 then
                    s.stage = 1
                    me.visible = true
                    me.anim, me.anim_loaded = 0, 0xFF
                    battle.play_sound(FROST_CHIME_SOUND)
                    me.timer = 11
                    me:update_sprite_while_dimmed()
                end
                return
            elseif s.stage == 1 then
                me.timer -= 1
                if me.timer <= 0 then
                    s.stage = 2
                    me.anim, me.anim_loaded = 1, 0xFF
                    if me:create_collision() then
                        me:setup_collision(collision.attack, collision.hits_navis, 3)
                        me.collision:set_hit_effect(sparks.wood)
                        me.collision:set_region(regions.single)
                    end
                    me.timer = 8
                end
            elseif s.stage == 2 then
                if not s.hit_done then
                    field.highlight(me.panel_x, me.panel_y)
                end
                me.timer -= 1
                if me.timer <= 0 then
                    if me.has_collision then
                        me.collision:set_region(nil)
                    end
                    s.stage = 3
                    me.anim, me.anim_loaded = 2, 0xFF
                    me.timer = 10
                end
            else
                me.timer -= 1
                if me.timer <= 0 then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            if s.stage == 2 and not s.hit_done and me.has_collision then
                me.collision:present()
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

return M
