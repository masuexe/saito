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

-- AE2E `Eff29[0]` (`0x080BD558`): `"10-03"` `anim 0`, `z_off = -32` rain curtain attached to `CLOUD_OBJ`.
local function column_has_enemy_panel(side: number, col: number): boolean
    if col < 1 or col > 6 then
        return false
    end
    local opp_side = bit32.bxor(side, 1)
    for py = 1, 3 do
        local p = field.panel(col, py)
        if p and p.alliance == opp_side then
            return true
        end
    end
    return false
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
            s.row_dir = 1
            s.last_row = 0
            battle.play_sound(CLOUD_SPAWN_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() or me.hp == 0 then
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
            if battle.dimmed() then
                return
            end
            local s = me.state :: CloudObjState
            if s.stage == 0 then
                -- Drift forward at `4 px/f`; every `10`f (starting tick `1`) check if aligned with an enemy column!
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x + me.facing * 0x04_0000), p.y, p.z)
                me:set_panel_from_coordinates()
                s.check_ticks -= 1
                if s.check_ticks <= 0 then
                    s.check_ticks = 10
                    if not field.valid(me.panel_x, me.panel_y) then
                        obstacle.unregister(me)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                    if column_has_enemy_panel(me.alliance, me.panel_x) then
                        me:set_coordinates_from_panel()
                        me.pos = Vec3.new(me.pos.x, me.pos.y, 0x38_0000)
                        me.anim, me.anim_loaded = 1, 0xFF
                        s.stage = 1
                        s.stage_ticks = 12 -- `10-02 anim 1` = `12`f darken/charge!
                    end
                end
                me:update_sprite()
                return
            elseif s.stage == 1 then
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

type MeteorFallState = { run_dim: boolean, phase: number, timer_t: number }

local METEOR_FALL_KIND = new.kind {
    id = "field/meteor-fall",
    pool = "attack",
    state = { run_dim = "bool", phase = "u8", timer_t = "u8" },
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
            me:set_coordinates_from_panel()
            s.phase = 0
            s.timer_t = 0
            me:set_lifecycle("update")
        elseif l == "update" then
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: MeteorFallState
            me.run_while_dimmed = s.run_dim
            if s.phase == 0 then
                if s.run_dim then
                    s.phase = 2
                    me.visible = true
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(int.i32(me.pos.x - me.facing * 0x100_0000), me.pos.y, 0x100_0000)
                    me:update_sprite_while_dimmed()
                    return
                else
                    s.phase = 1
                    s.timer_t = 30
                    if not battle.dimmed() then
                        field.highlight(me.panel_x, me.panel_y)
                    end
                    return
                end
            elseif s.phase == 1 then
                if battle.dimmed() then
                    return
                end
                field.highlight(me.panel_x, me.panel_y)
                s.timer_t -= 1
                if s.timer_t <= 0 then
                    s.phase = 2
                    me.visible = true
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(int.i32(me.pos.x - me.facing * 0x100_0000), me.pos.y, 0x100_0000)
                    battle.play_sound(SWOOP_SOUND)
                    me:update_sprite()
                end
                return
            end
            if battle.dimmed() and not s.run_dim then
                return
            end
            field.highlight(me.panel_x, me.panel_y)
            local p = me.pos
            local nz = math.max(0, int.i32(p.z - 0x10_0000))
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x10_0000), p.y, nz)
            if nz == 0 then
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
                    hit_mod = 1,
                }
                if s.run_dim and battle.dimmed() then
                    hitbox.dim(me, spec)
                else
                    hitbox.spawn(me, spec)
                end
                local cx, cy = field.center(me.panel_x, me.panel_y)
                local fx = battle.effect(Vec3.new(cx, cy, 0), NAPALM_BLAST_FX)
                if fx and s.run_dim and battle.dimmed() then
                    fx.run_while_dimmed = true
                end
                battle.play_sound(BLAST_SOUND)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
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
            s.wait = 10
            s.blink_ticks = 0
            s.anim_ticks = 13
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.neutral_object, collision.everything, 3)
            me.collision.self_damage = 0
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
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
            if battle.dimmed() then
                c:present()
                return
            end
            local s = me.state :: MeteorRodState
            if s.anim_ticks > 0 then
                s.anim_ticks -= 1
                if s.anim_ticks == 0 then
                    me.anim, me.anim_loaded = 1, 0xFF
                end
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
                    local tx, ty = random_enemy_panel(me.alliance, false)
                    local opp = battle.player(bit32.bxor(me.alliance, 1))
                    if opp and not opp:status("dead") and s.shots_left % 2 == 0 then
                        tx, ty = opp.panel_x, opp.panel_y
                    end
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
