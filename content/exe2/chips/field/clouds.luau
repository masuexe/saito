--!strict

local collision = require("../../rules/collision")
local hitbox = require("../../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")
local panels = require("@exelib/panels")
local RAIN_CLOUD_SPRITE = asset.sprite("rain-cloud") -- `"10-02"`
local RAIN_CURTAIN_SPRITE = asset.sprite("rain-curtain") -- `"10-03"` (`Eff29[0]`)
local METEOR_ROD_SPRITE = asset.sprite("zapring-arm") -- `"0c-26"`
local METEOR_SPRITE = asset.sprite("zapring") -- `"10-07"`
local NAPALM_BLAST_FX = new.effect { sprite = asset.sprite("napalm-explosion"), anim = 0, palette = 0, steps = 19 }
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local BLAST_SOUND = asset.sound("hit-bomb") -- SFX `0x76`
local CLOUD_SPAWN_SOUND = asset.sound("cloud-spawn") -- SFX `0x9A`
local CLOUD_RAIN_SOUND = asset.sound("cloud-rain") -- SFX `0x9B`
local SWOOP_SOUND = asset.sound("bass-swoop") -- SFX `0xE1`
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

-- AE2E `Atk52` (`0x080AF95E`): check whether column `col` belongs to opponent and either
-- contains an opposing actor (`0x0020_0000` for side 0, `0x0040_0000` for side 1) or is the
-- back-most column (next column `col + facing` is off-field).
local function cloud_should_stop_in_column(side: number, facing: number, col: number): boolean
    if col < 1 or col > 6 then
        return false
    end
    local opp_side = bit32.bxor(side, 1)
    local opp_actor_bit = if side == 0 then 0x0020_0000 else 0x0040_0000
    local has_opp_panel = false
    local has_opp_actor = false
    for py = 1, 3 do
        local p = field.panel(col, py)
        if p and p.alliance == opp_side then
            has_opp_panel = true
        end
        if bit32.btest(field.flags(col, py), opp_actor_bit) then
            has_opp_actor = true
        end
    end
    if not has_opp_panel then
        return false
    end
    if has_opp_actor then
        return true
    end
    local next_col = col + facing
    return next_col < 1 or next_col > 6
end

local CLOUD_RAIN_CURTAIN_OBJ = new.kind {
    id = "field/cloud-rain-curtain",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(RAIN_CURTAIN_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.dimmed() then
                return
            end
            local owner = me.related1
            if battle.over() or not owner or not owner.active or owner.lifecycle == "destroy" then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local op = owner.pos
            me.pos = Vec3.new(op.x, op.y, math.max(0, int.i32(op.z - 0x20_0000)))
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

-- AE2E `Atk52` (`0x080AF640`): per-tier vertical bob period (`80/60/40`f) & speed (`0x4CCC / 0x6666 / 0x9999` px/f).
local CLOUD_BOB_PERIOD: { [number]: number } = { [1] = 80, [2] = 60, [3] = 40 }
local CLOUD_BOB_SPEED: { [number]: number } = { [1] = 0x4CCC, [2] = 0x6666, [3] = 0x9999 }

type CloudObjState = {
    tier: number,
    stage: number, -- 0=drifting (`anim 0`), 1=charging (`anim 1`, 12f), 2=raining (`anim 2`, 300f)
    stage_ticks: number,
    check_ticks: number,
    bob_ticks: number,
    sfx_ticks: number,
    row_dir: number,
    last_row: number,
}

local CLOUD_OBJ = new.kind {
    id = "field/rain-cloud",
    pool = "attack",
    state = {
        tier = "u8",
        stage = "u8",
        stage_ticks = "u16",
        check_ticks = "u8",
        bob_ticks = "u8",
        sfx_ticks = "u8",
        row_dir = "i8",
        last_row = "u8",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: CloudObjState
            me.visible = true
            local sp = me.sprite
            sp:load(RAIN_CLOUD_SPRITE)
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            -- AE2E `Atk52` (`0x080AF688`): `"10-02"` has ONLY 1 palette (`pal 0`); never set `tier - 1`!
            sp.palette = 0
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x38_0000)
            me.hp, me.max_hp = 32000, 32000
            s.stage = 0
            s.stage_ticks = 0
            s.check_ticks = 1
            s.bob_ticks = CLOUD_BOB_PERIOD[s.tier] or 80
            s.sfx_ticks = 15
            -- AE2E `0x080AF6BE`: `row_dir` starts `1` -> `0x08001006(1) = -1` (moves up first; flips if row 1).
            s.row_dir = -1
            s.last_row = 0
            battle.play_sound(CLOUD_SPAWN_SOUND)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() or me.hp == 0 then
                local curtain = me.related1
                if curtain and curtain.active then
                    curtain.visible = false
                    curtain:set_lifecycle("destroy")
                end
                me.related1 = nil
                me.run_while_dimmed = false
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: CloudObjState
            if s.stage == 0 then
                -- AE2E `0x080AF790` + `0x080C5558`: drift forward at `4 px/f` WHILE DIMMED!
                -- Every `10`f (starting tick `1`) snap to panel center and test `0x080AF95E`.
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x + me.facing * 0x04_0000), p.y, p.z)
                me:set_panel_from_coordinates()
                s.check_ticks -= 1
                if s.check_ticks <= 0 then
                    s.check_ticks = 10
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0x38_0000)
                    if not field.valid(me.panel_x, me.panel_y) then
                        me.run_while_dimmed = false
                        obstacle.unregister(me)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                    if cloud_should_stop_in_column(me.alliance, me.facing, me.panel_x) then
                        -- AE2E `0x080AF80C..0x080AF818`: enter `anim 1` charge and CLEAR `run_while_dimmed`
                        -- so `DimChip1D_RainCloud` counts down its `30`f hold and undims!
                        me.anim, me.anim_loaded = 1, 0xFF
                        me.run_while_dimmed = false
                        s.stage = 1
                        s.stage_ticks = 12 -- `10-02 anim 1` = `12`f darken/charge!
                    end
                end
                if battle.dimmed() then
                    me:update_sprite_while_dimmed()
                else
                    me:update_sprite()
                end
                return
            end
            if battle.dimmed() then
                return
            end
            if s.stage == 1 then
                s.stage_ticks -= 1
                if s.stage_ticks <= 0 then
                    -- Spawn attached `"10-03"` rain curtain (`Eff29[0]`) and enter `300`f rain phase (`anim 2`)!
                    local curtain = battle.spawn(CLOUD_RAIN_CURTAIN_OBJ, Vec3.new(me.pos.x, me.pos.y, math.max(0, int.i32(me.pos.z - 0x20_0000))))
                    if curtain then
                        curtain.alliance = me.alliance
                        curtain.related1 = me
                        me.related1 = curtain
                    end
                    me.anim, me.anim_loaded = 2, 0xFF
                    s.stage = 2
                    s.stage_ticks = 300
                    s.bob_ticks = CLOUD_BOB_PERIOD[s.tier] or 80
                    s.sfx_ticks = 15
                    s.last_row = 0
                    -- AE2E `0x080AF93E`: flip initial vertical direction if next row is out of bounds.
                    if me.panel_y + s.row_dir < 1 or me.panel_y + s.row_dir > 3 then
                        s.row_dir = -s.row_dir
                    end
                end
                me:update_sprite()
                return
            end

            -- Stage 2: raining (`300`f), smooth vertical bobbing (`vy = 0x4CCC/0x6666/0x9999`), `1x1` Aqua hits!
            s.sfx_ticks -= 1
            if s.sfx_ticks <= 0 then
                s.sfx_ticks = 15
                battle.play_sound(CLOUD_RAIN_SOUND)
            end
            local speed = CLOUD_BOB_SPEED[s.tier] or 0x4CCC
            local pos = me.pos
            local _, top_y = field.center(me.panel_x, 1)
            local _, bot_y = field.center(me.panel_x, 3)
            local ny_coord = int.i32(pos.y + s.row_dir * speed)
            if ny_coord <= top_y then
                ny_coord = top_y
                s.row_dir = 1
            elseif ny_coord >= bot_y then
                ny_coord = bot_y
                s.row_dir = -1
            end
            me.pos = Vec3.new(pos.x, ny_coord, pos.z)
            me:set_panel_from_coordinates()
            me.panel_y = math.clamp(me.panel_y, 1, 3)
            field.highlight(me.panel_x, me.panel_y)

            if me.panel_y ~= s.last_row or s.stage_ticks % 15 == 0 then
                s.last_row = me.panel_y
                hitbox.spawn(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 2, -- aqua
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.aqua,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
            end

            s.bob_ticks -= 1
            if s.bob_ticks <= 0 then
                s.bob_ticks = CLOUD_BOB_PERIOD[s.tier] or 80
                local next_row = me.panel_y + s.row_dir
                if next_row < 1 or next_row > 3 then
                    s.row_dir = -s.row_dir
                end
            end

            s.stage_ticks -= 1
            if s.stage_ticks == 0 then
                local curtain = me.related1
                if curtain and curtain.active then
                    curtain.visible = false
                    curtain:set_lifecycle("destroy")
                end
                me.related1 = nil
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

-- AE2E `Atk0A_Meteor` (`0x080A69B4..0x080A6B4E`, identical to EXE3):
-- 30t blinking pre-warning highlight (`Eff06` `0x080BAD48`, hidden during wait) ->
-- `SFX 0xE1` + 16t fall from `(tx - 256*facing, ty, z=256)` at `16 px/t` ->
-- on solid/occupied panel (`0x3E100010`): `14-06` blast + `SFX 0x76` + `shake_camera(1, 15)` + Fire hitbox!
local TARGETABLE_PANEL_MASK = 0x3F800000
type MeteorFallState = { run_dim: boolean, tick: number, tx: number, ty: number }

local METEOR_FALL_KIND = new.kind {
    id = "field/meteor-fall",
    pool = "attack",
    state = { run_dim = "bool", tick = "u8", tx = "i32", ty = "i32" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: MeteorFallState
            me.visible = false
            me.run_while_dimmed = s.run_dim
            local sp = me.sprite
            sp:load(METEOR_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            s.tx, s.ty = cx, cy
            s.tick = 0
            me.pos = Vec3.new(int.i32(cx - me.facing * 0x100_0000), cy, 0x100_0000)
            if s.run_dim or not battle.dimmed() then
                field.highlight(me.panel_x, me.panel_y)
            end
            me:set_lifecycle("update")
        elseif l == "update" then
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: MeteorFallState
            me.run_while_dimmed = s.run_dim
            if battle.dimmed() and not s.run_dim then
                return
            end
            s.tick += 1
            if s.tick <= 30 then
                if (s.tick // 5) % 2 == 0 then
                    field.highlight(me.panel_x, me.panel_y)
                end
                if s.tick == 30 then
                    me.visible = true
                    battle.play_sound(SWOOP_SOUND)
                end
                return
            end
            field.highlight(me.panel_x, me.panel_y)
            local rem = 16 - (s.tick - 30)
            if rem <= 0 then
                me.pos = Vec3.new(s.tx, s.ty, 0)
                if field.solid(me.panel_x, me.panel_y) or bit32.btest(field.flags(me.panel_x, me.panel_y), TARGETABLE_PANEL_MASK) then
                    local spec: HitboxSpec = {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 1, -- fire
                        z = 0,
                        region = regions.single,
                        hit_effect = sparks.fire,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    }
                    if s.run_dim and battle.dimmed() then
                        hitbox.dim(me, spec)
                    else
                        hitbox.spawn(me, spec)
                    end
                    local fx = battle.effect(Vec3.new(s.tx, s.ty, 0), NAPALM_BLAST_FX)
                    if fx and s.run_dim and battle.dimmed() then
                        fx.run_while_dimmed = true
                    end
                    battle.play_sound(BLAST_SOUND)
                    battle.shake_camera(1, 15)
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me.pos = Vec3.new(int.i32(s.tx - me.facing * rem * 0x100_0000), s.ty, int.i32(rem * 0x100_0000))
            if s.run_dim and battle.dimmed() then
                me:update_sprite_while_dimmed()
            else
                me:update_sprite()
            end
        else
            me:destroy()
        end
    end,
}

type MeteorRodState = { shots_left: number, interval: number, wait: number, init_hp: number, blink_ticks: number, anim_ticks: number }

local METEOR_ROD_OBJ = new.kind {
    id = "field/meteor-rod",
    pool = "attack",
    state = { shots_left = "u8", interval = "u8", wait = "u8", init_hp = "u16", blink_ticks = "u8", anim_ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: MeteorRodState
            me.visible = true
            local sp = me.sprite
            sp:load(METEOR_ROD_SPRITE)
            sp.shadow = "ground"
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            local hp = if s.init_hp > 0 then s.init_hp else 40
            me.hp, me.max_hp = hp, hp
            -- AE2E `0x080AB664`: initial firing wait equals per-tier interval (`30/25/20/20`f).
            s.wait = if s.interval > 0 then s.interval else 30
            s.blink_ticks = 0
            s.anim_ticks = 13
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.neutral_object, collision.everything, 3)
            me.collision.self_damage = 0
            -- AE2E `0x080AB5A8` / `0x080AB62A`: collision activates once `anim 0` summon finishes!
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            if me:take_damage(0) < 0 then
                me.hp = 0
            end
            me:hit_spark()
            if battle.over() or me.hp <= 0 or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                obstacle.unregister(me)
                battle.effect(me.pos, PUFF_FX)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: MeteorRodState
            -- AE2E `0x080AB5F8` + `0x080848EC`: substate 0 (`anim 0` -> `anim 1` rod materialize)
            -- completes DURING dimming (`DimChip07` 30f hold); firing pauses until undimmed!
            if s.anim_ticks > 0 then
                s.anim_ticks -= 1
                if s.anim_ticks == 0 then
                    me.anim, me.anim_loaded = 1, 0xFF
                    c:set_region(regions.single)
                end
                c:present()
                if battle.dimmed() then
                    me:update_sprite_while_dimmed()
                else
                    me:update_sprite()
                end
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            if s.blink_ticks > 0 then
                s.blink_ticks -= 1
                me.visible = (s.blink_ticks % 2 == 0)
                if s.blink_ticks == 0 then
                    c:set_region(nil)
                    obstacle.unregister(me)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                c:present()
                me:update_sprite()
                return
            end
            s.wait -= 1
            if s.wait == 0 then
                if s.shots_left > 0 then
                    s.shots_left -= 1
                    s.wait = s.interval
                    -- AE2E `0x080AB748`: pick a random opponent-owned panel.
                    local tx, ty = random_enemy_panel(me.alliance, false)
                    if tx and ty then
                        local m = battle.spawn(METEOR_FALL_KIND)
                        if m then
                            m.panel_x, m.panel_y = tx, ty
                            m.alliance, m.flip = me.alliance, me.flip
                            m.element = 1
                            m:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                            ;(m.state :: MeteorFallState).run_dim = false
                        end
                    end
                    if s.shots_left == 0 then
                        s.blink_ticks = 60
                    end
                else
                    s.blink_ticks = 60
                end
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type SummonPlaceCtrlState = {
    bonus: number,
    which: number, -- 0=satelit, 1=remobit, 2=cloud, 3=meteor_rod
    tier: number,
    shots: number,
    interval: number,
    hp: number,
}

return {
    CLOUD_OBJ = CLOUD_OBJ,
    METEOR_FALL_KIND = METEOR_FALL_KIND,
    METEOR_ROD_OBJ = METEOR_ROD_OBJ,
}
