--!strict

local collision = require("../../rules/collision")
local dimming_chips = require("@exelib/dimming")
local hitbox = require("../../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")
local panels = require("@exelib/panels")
local SUMMON_SEED_SPRITE = asset.sprite("summon-seed") -- `"0c-0e"`
local LAVADRAG_SPRITE = asset.sprite("lavadrag") -- `"04-27"` (`Act[0x58]` `0x080A4F24`)
local LAVADRAG_FLAME_SPRITE = asset.sprite("lavadrag-flame") -- `"10-62"` (`0x080A5046`)
local FIRE_TOWER_SPRITE = asset.sprite("fire-tower") -- `"10-19"` (`Atk97[3]` `0x080B97E8`)
local GODSTONE_SPRITE = asset.sprite("godstone") -- `"0c-39"`
local GODSTONE_PORTAL_SPRITE = asset.sprite("godstone-portal") -- `"0c-3a"`
local GODSTONE_ROCK_SPRITE = asset.sprite("godstone-rock") -- `"0c-3b"`
local OLDWOOD_SPRITE = asset.sprite("oldwood") -- `"0c-3c"`
local OLDWOOD_TOWER_SPRITE = asset.sprite("oldwood-tower") -- `"0c-0d"`
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local LAVADRAG_SPLASH_FX = new.effect { sprite = asset.sprite("lavadrag-splash"), anim = 0, palette = 0, steps = 16 } -- Eff00[0x4C] `10-61`
local SUMMON_SEED_FX = new.effect { sprite = SUMMON_SEED_SPRITE, anim = 0, palette = 0, steps = 16 }
local STONE_BREAK_SOUND = asset.sound("stone-break") -- SFX `0x95`
local TRANSFORM_SOUND = asset.sound("appear") -- SFX `0x92`
local FADE_SOUND = asset.sound("fade") -- SFX `0x93`
local FROST_CHIME_SOUND = asset.sound("frost-chime") -- SFX `0x9C` (`OldWood` tower)
local SUMMON_SEED_SOUND = asset.sound("summon-seed") -- SFX `0x78`
local GUARD_CLANG_SOUND = asset.sound("guard-clang") -- SFX `0x112` (summon hole fizzle)
local HEAT_PILLAR_SOUND = asset.sound("heat-pillar") -- SFX `0x80`
local FLAME_SOUND = asset.sound("flamethrower") -- AE2E Act58_LavaDrag: SFX `0x82`
local function actor_on_panel(px: number, py: number): boolean
    for s = 0, 1 do
        for _, a in battle.alive_actors(s) do
            if a.panel_x == px and a.panel_y == py and not a:status("dead") then
                return true
            end
        end
    end
    return false
end
local function random_enemy_panel(side: number, free_only: boolean): (number?, number?)
    local opp_side = bit32.bxor(side, 1)
    local list: { number } = {}
    for y = 1, 3 do
        for x = 1, 6 do
            local p = field.panel(x, y)
            if p and p.alliance == opp_side and p.kind ~= "missing" then
                if not free_only or field.check(x, y, panels.SOLID, panels.OCCUPIED) then
                    table.insert(list, bit32.bor(x, bit32.lshift(y, 4)))
                end
            end
        end
    end
    if #list == 0 then
        if free_only then
            return nil, nil
        end
        local opp = battle.player(opp_side)
        if opp then
            return opp.panel_x, opp.panel_y
        end
        return if side == 0 then 5 else 2, 2
    end
    local pick = list[(battle.rng_positive() % #list) + 1]
    return bit32.band(pick, 7), bit32.rshift(pick, 4)
end

-- AE2E `Act58_LavaDrag` (`0x080A5046`) attached flame breath (`10-62`, `anim 0` 8f loop, `SpriteNoShadow`, `flip = alliance ^ 1`).
local LAVADRAG_FLAME_KIND = new.kind {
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
            if battle.dimmed() then
                return
            end
            local owner = me.related1
            if battle.over() or not owner or not owner.active or me.timer <= 0 then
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
-- `30`f hidden telegraph highlighting panel -> `anim 0` (`6`f) + `SFX 0x80` -> `anim 1` (`60`f active `200` Fire) -> `anim 0` (`6`f).
type LavaTowerState = { stage: number, hit_done: boolean }

local LAVADRAG_TOWER_KIND = new.kind {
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
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: LavaTowerState
            if not s.hit_done and c.hit_flags ~= 0 then
                me:hit_spark()
                s.hit_done = true
                c:set_region(nil)
            end
            if s.stage == 0 then
                field.highlight(me.panel_x, me.panel_y)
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

type GodStonePortalState = { ticks: number }

local GODSTONE_PORTAL_KIND = new.kind {
    id = "field/godstone-portal",
    pool = "effect",
    state = { ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: GodStonePortalState
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(GODSTONE_PORTAL_SPRITE)
            sp.shadow = "ground"
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.run_while_dimmed = true
            s.ticks = 30
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local owner = me.related1
            if battle.over() or not owner or not owner.active or owner.lifecycle == "destroy" then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if s.ticks > 0 then
                s.ticks -= 1
                if s.ticks == 0 then
                    me.anim, me.anim_loaded = 1, 0xFF
                end
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

local GODSTONE_ROCK_KIND = new.kind {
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
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            field.highlight(me.panel_x, me.panel_y)
            local p = me.pos
            local nz = math.max(0, int.i32(p.z - 0x08_0000))
            me.pos = Vec3.new(p.x, p.y, nz)
            if nz == 0 then
                hitbox.dim(me, {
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
                local fx = battle.effect(Vec3.new(p.x, p.y, 0x10_0000), PUFF_FX)
                if fx then
                    fx.run_while_dimmed = true
                end
                battle.play_sound(STONE_BREAK_SOUND)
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

local OLDWOOD_TOWER_KIND = new.kind {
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
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                if me.has_collision then
                    me.collision:remove()
                    me.collision:set_region(nil)
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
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
                field.highlight(me.panel_x, me.panel_y)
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

type HoleSummonState = {
    bonus: number,
    mode: number,
    stage: number,
    tx: number,
    ty: number,
    shots_left: number,
    sfx_t: number,
    panel_count: number,
    panel_idx: number,
    targets: { number },
}

local HOLE_SUMMON_CTRL = new.kind {
    id = "field/hole-summon-controller",
    pool = "effect",
    state = {
        bonus = "u16",
        mode = "u8",
        stage = "u8",
        tx = "i8",
        ty = "i8",
        shots_left = "u8",
        sfx_t = "u8",
        panel_count = "u8",
        panel_idx = "u8",
        targets = "u8[18]",
    },
    update = dimming_chips.phases {
        name = "HoleSummon",
        effect = function(me: Object)
            local s = me.state :: HoleSummonState
            if me.phase_init == 0 then
                local user = me.related1 or battle.player(me.alliance)
                local dir = if me.alliance == 0 then 1 else -1
                s.tx = (if user then user.panel_x else me.panel_x) + dir
                s.ty = if user then user.panel_y else me.panel_y
                s.stage = 0
                s.sfx_t = 0
                s.panel_count = 0
                s.panel_idx = 0
                battle.play_sound(SUMMON_SEED_SOUND)
                if field.valid(s.tx, s.ty) then
                    local cx, cy = field.center(s.tx, s.ty)
                    local fx = battle.effect(Vec3.new(cx, cy, 0x20_0000), SUMMON_SEED_FX)
                    if fx then
                        fx.run_while_dimmed = true
                    end
                end
                me.timer = 16
                me.phase_init = 4
                return
            end
            -- Tick LavaDrag repeated flame SFX every 15f during the 90f breath (`0x080A506E..0x080A507C`).
            if s.mode == 1 and s.stage == 3 then
                s.sfx_t += 1
                if s.sfx_t >= 15 then
                    s.sfx_t = 0
                    battle.play_sound(FLAME_SOUND)
                end
            elseif (s.mode == 2 or s.mode == 3) and s.stage == 1 and me.visible then
                -- AE2E `Act5A` (`0x080A573A`) / `Act5B` (`0x080A590A`): 32f mosaic + alpha fade-in (`31..0`).
                local m = math.floor(math.max(0, me.timer - 1) / 2)
                me.sprite.mosaic = if m > 0 then m else nil
                me.sprite.alpha = if m > 0 then (16 - m) else nil
            elseif (s.mode == 2 or s.mode == 3) and s.stage == 5 and me.visible then
                -- AE2E `Act5A` / `Act5B` (`0x080A59C0`): 32f mosaic + alpha fade-out (`0..31`).
                local elapsed = 32 - me.timer
                local m = math.floor(math.max(0, elapsed) / 2)
                me.sprite.mosaic = if m > 0 then m else nil
                me.sprite.alpha = math.max(1, 16 - m)
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
            me.timer -= 1
            if me.timer > 0 then
                return
            end
            local word = dimming_chips.damage_plus(me, s.bonus)
            local dmg = bit32.band(word, 0xFFFF)
            local stam = bit32.rshift(word, 16)
            if s.stage == 0 then
                -- AE2E `Atk98` (`0x080B9B14`): MUST be a valid, UNOCCUPIED HOLE (`not field.solid(tx, ty)`)!
                if not field.valid(s.tx, s.ty) or field.solid(s.tx, s.ty) or actor_on_panel(s.tx, s.ty) then
                    battle.play_sound(GUARD_CLANG_SOUND)
                    if field.valid(s.tx, s.ty) then
                        local cx, cy = field.center(s.tx, s.ty)
                        local fx = battle.effect(Vec3.new(cx, cy, 0), PUFF_FX)
                        if fx then
                            fx.run_while_dimmed = true
                        end
                    end
                    s.stage = 9
                    me.timer = 14
                    return
                end
                -- Summon actor directly on `(tx, ty)`!
                me.panel_x, me.panel_y = s.tx, s.ty
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                me.visible = true
                local sp = me.sprite
                if s.mode == 1 then
                    -- AE2E `Act58_LavaDrag` (`0x080A4F4A..0x080A4FF4`): `04-27` (`SpriteNoShadow`), `anim 1` (`19`f emerge),
                    -- `Eff00[0x4C]` (`10-61` lava splash), `SFX 0x92`, hold `40`f (`0x28`).
                    sp:load(LAVADRAG_SPRITE)
                    sp.shadow = "with_sprite"
                    sp:set_flip(bit32.bxor(me.alliance, 1))
                    me.anim, me.anim_loaded = 1, 0xFF
                    local fx = battle.effect(me.pos, LAVADRAG_SPLASH_FX)
                    if fx then
                        fx.run_while_dimmed = true
                    end
                    battle.play_sound(TRANSFORM_SOUND)
                    s.stage = 1
                    me.timer = 40
                elseif s.mode == 2 then
                    sp:load(GODSTONE_SPRITE)
                    sp.shadow = "ground"
                    sp:set_flip(bit32.bxor(me.alliance, 1))
                    me.anim, me.anim_loaded = 0, 0xFF
                    sp.mosaic = 15
                    sp.alpha = 1
                    battle.play_sound(FADE_SOUND)
                    s.shots_left = 3 + (battle.rng_positive() % 3)
                    s.stage = 1
                    me.timer = 32
                else
                    sp:load(OLDWOOD_SPRITE)
                    sp.shadow = "ground"
                    sp:set_flip(bit32.bxor(me.alliance, 1))
                    me.anim, me.anim_loaded = 0, 0xFF
                    sp.mosaic = 15
                    sp.alpha = 1
                    battle.play_sound(FADE_SOUND)
                    local opp_side = bit32.bxor(me.alliance, 1)
                    local list: { number } = {}
                    for py = 1, 3 do
                        for px = 1, 6 do
                            local p = field.panel(px, py)
                            if p and p.alliance == opp_side and field.solid(px, py) then
                                table.insert(list, bit32.bor(px, bit32.lshift(py, 4)))
                            end
                        end
                    end
                    for i = #list, 2, -1 do
                        local j = (battle.rng_positive() % i) + 1
                        list[i], list[j] = list[j], list[i]
                    end
                    s.panel_count = math.min(#list, 18)
                    for i = 1, s.panel_count do
                        s.targets[i] = list[i]
                    end
                    s.panel_idx = 0
                    s.stage = 1
                    me.timer = 32
                end
                me:update_sprite_while_dimmed()
                return
            elseif s.mode == 1 then
                -- LavaDrag (`Act58_LavaDrag` `0x080A5004..0x080A5158`):
                if s.stage == 1 then
                    -- Open mouth `anim 2` (`7`f)
                    me.anim, me.anim_loaded = 2, 0xFF
                    s.stage = 2
                    me.timer = 7
                elseif s.stage == 2 then
                    -- Roaring mouth `anim 3` (`2`f) -> `SFX 0x82` + `10-62` flame jet + `Atk97(sub=3)` FireTowers
                    -- across ALL solid enemy-owned panels in columns ahead of `(tx, ty)` (`0x080A510A..0x080A5150`)!
                    me.anim, me.anim_loaded = 3, 0xFF
                    battle.play_sound(FLAME_SOUND)
                    s.sfx_t = 0
                    local flame = battle.spawn(LAVADRAG_FLAME_KIND, me.pos)
                    if flame then
                        flame.related1 = me
                        flame.alliance, flame.flip = me.alliance, me.flip
                        flame.timer = 90
                        flame.run_while_dimmed = true
                    end
                    local opp_side = bit32.bxor(me.alliance, 1)
                    local dir = if me.alliance == 0 then 1 else -1
                    local col = s.tx + dir
                    while col >= 1 and col <= 6 do
                        for py = 3, 1, -1 do
                            local p = field.panel(col, py)
                            if p and p.alliance == opp_side and field.solid(col, py) then
                                local tw = battle.spawn(LAVADRAG_TOWER_KIND)
                                if tw then
                                    tw.panel_x, tw.panel_y = col, py
                                    tw.alliance, tw.flip = me.alliance, me.flip
                                    tw.element = 1 -- Fire
                                    tw:set_damage_word(word)
                                    tw.run_while_dimmed = true
                                end
                            end
                        end
                        col += dir
                    end
                    s.stage = 3
                    me.timer = 90
                elseif s.stage == 3 then
                    -- Close mouth `anim 4` (`6`f) -> hold `40`f (`0x080A508C..0x080A50A4`)
                    me.anim, me.anim_loaded = 4, 0xFF
                    s.stage = 4
                    me.timer = 46
                elseif s.stage == 4 then
                    -- Submerge into lava `anim 5` (`12`f, `0x080A50B6`)
                    me.anim, me.anim_loaded = 5, 0xFF
                    s.stage = 5
                    me.timer = 12
                else
                    me.visible = false
                    dimming_chips.done(me)
                    return
                end
                me:update_sprite_while_dimmed()
                return
            elseif s.stage == 1 then
                -- GodStone / OldWood finish mosaic fade-in -> hold `40`f (`0x080A5760` / `0x080A5930`)
                me.sprite.mosaic = nil
                me.sprite.alpha = nil
                s.stage = 2
                me.timer = 40
                return
            elseif s.stage == 2 then
                if s.mode == 2 then
                    if s.sfx_t == 0 then
                        s.sfx_t = 1
                        for _, py_off in { -1, 1 } do
                            local py = s.ty + py_off
                            if field.valid(s.tx, py) then
                                local pt = battle.spawn(GODSTONE_PORTAL_KIND)
                                if pt then
                                    pt.panel_x, pt.panel_y = s.tx, py
                                    pt.alliance, pt.flip = me.alliance, me.flip
                                    pt.related1 = me
                                end
                            end
                        end
                    end
                    -- GodStone (`Act5A` `0x080A566C`): drops `3..5` `150` Null Break boulders (`0c-3b`) from `z=256`!
                    s.shots_left -= 1
                    local rx, ry = random_enemy_panel(me.alliance, false)
                    local opp = battle.player(bit32.bxor(me.alliance, 1))
                    if opp and not opp:status("dead") and s.shots_left == 0 then
                        rx, ry = opp.panel_x, opp.panel_y
                    end
                    if rx and ry then
                        local rk = battle.spawn(GODSTONE_ROCK_KIND)
                        if rk then
                            rk.panel_x, rk.panel_y = rx, ry
                            rk.alliance, rk.flip = me.alliance, me.flip
                            rk.element = 0
                            rk:set_damage_word(word)
                        end
                    end
                    if s.shots_left == 0 then
                        s.stage = 4
                        me.timer = 40
                    else
                        me.timer = 20
                    end
                else
                    -- OldWood (`Act5B` `0x080A5858`): staggered `0c-0d` WoodTowers every `15`f -> `120`f hold!
                    if s.panel_idx < s.panel_count then
                        s.panel_idx += 1
                        local packed = s.targets[s.panel_idx]
                        local px, py = bit32.band(packed, 7), bit32.rshift(packed, 4)
                        local tw = battle.spawn(OLDWOOD_TOWER_KIND)
                        if tw then
                            tw.panel_x, tw.panel_y = px, py
                            tw.alliance, tw.flip = me.alliance, me.flip
                            tw.element = 4
                            tw:set_damage_word(int.u32(bit32.bor(dmg, bit32.lshift(stam, 16))))
                        end
                    end
                    if s.panel_idx < s.panel_count then
                        me.timer = 15
                    else
                        s.stage = 4
                        me.timer = 120
                    end
                end
                return
            elseif s.stage == 4 then
                s.stage = 5
                me.timer = 32
                return
            elseif s.stage == 5 then
                me.sprite.mosaic = nil
                me.sprite.alpha = nil
            end
            me.visible = false
            dimming_chips.done(me)
        end,
    },
}

local function hole_summon_hook(mode: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(HOLE_SUMMON_CTRL, user, spec, true)
        if o then
            local s = o.state :: HoleSummonState
            s.bonus = spec.bonus
            s.mode = mode
        end
        return o
    end
end

local lavadrag: Chip = {
    codes = { "F", "G", "O", "R", "Y", "*" },
    element = "fire",
    family = "summon",
    class = "standard",
    rarity = 4,
    mb = 60,
    damage = 200,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = hole_summon_hook(1),
}
local godstone: Chip = {
    codes = { "E", "I", "L", "Q", "U", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 4,
    mb = 60,
    damage = 150,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = hole_summon_hook(2),
}
local oldwood: Chip = {
    codes = { "C", "M", "S", "T", "W", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 4,
    mb = 60,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = hole_summon_hook(3),
}

return {
    lavadrag = lavadrag,
    godstone = godstone,
    oldwood = oldwood,
}
