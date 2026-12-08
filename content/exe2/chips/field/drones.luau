--!strict

local collision = require("../../rules/collision")
local crack = require("../../lib/crack")
local hitbox = require("../../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")
local panels = require("@exelib/panels")
local SATELLITE_SPRITE = asset.sprite("satellite") -- `"04-19"`
local REMOBIT_SPRITE = asset.sprite("remobit") -- `"04-13"`
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local PARA_FX = new.effect { sprite = asset.sprite("hit-spark"), anim = 6, palette = 0, steps = 17 }
local REMOBIT_BOLT_FX = new.effect { sprite = asset.sprite("thunderman-bolt"), anim = 0, palette = 0, steps = 8 }
local CRACK_SOUND = asset.sound("panel-crack") -- SFX `0x7B`
local PRISM_LAND_SOUND = asset.sound("prism-land") -- SFX `0x7E`
local LIGHTNING_SOUND = asset.sound("lightning") -- SFX `0xBB`

-- =============================================================================
-- 6. Real-Time Class-1 Summons:
--    - `Satelit1..3` (`Atk33` `0x080ABDE0`, `"04-19"` pal `0/2/4`, `50/80/120` HP, airborne Elec orbiter)
--    - `Remobit1..3` (`Atk6D` `0x080B4220` `40/10/100`-HP controller box + `Atk6C` `0x080B3C88` patrolling drone)
--    - `LilCloud/MedCloud/BigCloud` (`Atk52` `0x080AF658`, `"10-02"`, `300`f Aqua rain cloud)
--    - `Meteor9..18` (`Atk30` `0x080AB530`, `"0c-26"` `40/60/80/100`-HP rod dropping `9/12/15/18` meteors)
-- =============================================================================
type SatelitObjState = { tier: number, vx: number, vy: number }

local SATELIT_OBJ = new.kind {
    id = "field/satellite-orbiter",
    pool = "attack",
    state = { tier = "u8", vx = "i32", vy = "i32" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: SatelitObjState
            local tier = math.clamp(s.tier, 1, 3)
            me.visible = true
            local sp = me.sprite
            sp:load(SATELLITE_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            sp.palette = (tier - 1) * 2
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            local hp = if tier == 1 then 50 elseif tier == 2 then 80 else 120
            me.hp, me.max_hp = hp, hp
            me.timer = 6000
            s.vx = me.facing * (0x03_0000 + tier * 0x01_0000)
            s.vy = 0x02_0000
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.attack_object, collision.everything, 3)
            me.collision:set_hit_effect(sparks.elec)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            local raw_flags = c.hit_flags
            if me:take_damage(0) < 0 then
                me.hp = 0
            end
            me:hit_spark()
            if battle.over() or me.hp <= 0 or bit32.btest(raw_flags, 0x3F800000) then
                c:set_region(nil)
                obstacle.unregister(me)
                battle.effect(me.pos, PARA_FX)
                battle.play_sound(LIGHTNING_SOUND)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local s = me.state :: SatelitObjState
            local p = me.pos
            local nx = int.i32(p.x + s.vx)
            local ny = int.i32(p.y + s.vy)
            if nx < -100 * 0x10000 then
                nx = -100 * 0x10000
                s.vx = -s.vx
                battle.play_sound(LIGHTNING_SOUND)
            elseif nx > 100 * 0x10000 then
                nx = 100 * 0x10000
                s.vx = -s.vx
                battle.play_sound(LIGHTNING_SOUND)
            end
            if ny < 4 * 0x10000 then
                ny = 4 * 0x10000
                s.vy = -s.vy
            elseif ny > 52 * 0x10000 then
                ny = 52 * 0x10000
                s.vy = -s.vy
            end
            me.pos = Vec3.new(nx, ny, p.z)
            me:set_panel_from_coordinates()
            me.panel_x = math.clamp(me.panel_x, 1, 6)
            me.panel_y = math.clamp(me.panel_y, 1, 3)
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            me.timer -= 1
            if me.timer <= 0 then
                c:set_region(nil)
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type RemobitDroneState = {
    tier: number,
    phase: number,
    step_idx: number,
    vert_dir: number,
    horiz_dir: number,
    axis: number,
    timer: number,
    target_coord: number,
    vel: number,
}

local REMOBIT_SPEEDS: { [number]: number } = {
    [1] = 0x4CCC, -- AE2E `0x080B4208`: 0.3 px/f
    [2] = 0x6666, -- 0.4 px/f
    [3] = 0x3333, -- 0.2 px/f
}

-- AE2E `0x080B3E20`: Tier 1 cyclic 8-step figure-8 patrol relative to enemy side
-- (dx_dir: 1 = outward / +facing, -1 = inward / -facing; dy: +1 = down, -1 = up).
local REMOBIT_T1_STEPS: { { number } } = {
    { -1, 0 },
    { 0, 1 },
    { 1, 0 },
    { 0, 1 },
    { -1, 0 },
    { 0, -1 },
    { 1, 0 },
    { 0, -1 },
}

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

local function can_enter_remobit_panel(alliance: number, nx: number, ny: number): boolean
    return field.valid(nx, ny) and column_has_enemy_panel(alliance, nx)
end

local REMOBIT_DRONE_OBJ = new.kind {
    id = "field/remobit-drone",
    pool = "attack",
    state = {
        tier = "u8",
        phase = "u8",
        step_idx = "u8",
        vert_dir = "u8",
        horiz_dir = "u8",
        axis = "u8",
        timer = "u16",
        target_coord = "i32",
        vel = "i32",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: RemobitDroneState
            local tier = math.clamp(s.tier, 1, 3)
            me.visible = true
            local sp = me.sprite
            sp:load(REMOBIT_SPRITE)
            sp.shadow = "ground"
            sp.palette = (tier - 1) * 2
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x28_0000)
            s.phase = 4
            s.step_idx = 0
            s.vert_dir = 0
            s.horiz_dir = 0
            s.axis = 0
            s.timer = 30
            s.target_coord = 0
            s.vel = 0
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local box = me.related1
            if battle.over() or box == nil or not box.active or box.hp <= 0 then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                return
            end
            local s = me.state :: RemobitDroneState
            local tier = math.clamp(s.tier, 1, 3)
            local speed = REMOBIT_SPEEDS[tier] or 0x4CCC

            local function start_glide(nx: number, ny: number, horiz: boolean)
                local tx, ty = field.center(nx, ny)
                if horiz then
                    s.target_coord = tx
                    s.vel = if tx < me.pos.x then -speed else speed
                    s.phase = 2
                else
                    s.target_coord = ty
                    s.vel = if ty < me.pos.y then -speed else speed
                    s.phase = 3
                end
            end

            if s.phase == 1 then
                local moved = false
                if tier == 1 then
                    for _ = 1, #REMOBIT_T1_STEPS do
                        local dir_pair = REMOBIT_T1_STEPS[s.step_idx + 1]
                        s.step_idx = (s.step_idx + 1) % #REMOBIT_T1_STEPS
                        local nx = me.panel_x + dir_pair[1] * me.facing
                        local ny = me.panel_y + dir_pair[2]
                        if can_enter_remobit_panel(me.alliance, nx, ny) then
                            start_glide(nx, ny, dir_pair[1] ~= 0)
                            moved = true
                            break
                        end
                    end
                else
                    if s.axis == 0 then
                        local dy = if s.vert_dir == 0 then 1 else -1
                        if can_enter_remobit_panel(me.alliance, me.panel_x, me.panel_y + dy) then
                            start_glide(me.panel_x, me.panel_y + dy, false)
                            moved = true
                        else
                            s.vert_dir = 1 - s.vert_dir
                            s.axis = 1
                        end
                    end
                    if not moved and s.axis == 1 then
                        local dx = if s.horiz_dir == 0 then -me.facing else me.facing
                        if can_enter_remobit_panel(me.alliance, me.panel_x + dx, me.panel_y) then
                            start_glide(me.panel_x + dx, me.panel_y, true)
                            moved = true
                        else
                            s.horiz_dir = 1 - s.horiz_dir
                            dx = if s.horiz_dir == 0 then -me.facing else me.facing
                            if can_enter_remobit_panel(me.alliance, me.panel_x + dx, me.panel_y) then
                                start_glide(me.panel_x + dx, me.panel_y, true)
                                moved = true
                            end
                        end
                        s.axis = 0
                    end
                end
                if not moved then
                    s.phase = 4
                    s.timer = 30
                end
            elseif s.phase == 2 then
                local p = me.pos
                local nx = int.i32(p.x + s.vel)
                local arrived = (s.vel > 0 and nx >= s.target_coord) or (s.vel < 0 and nx <= s.target_coord) or s.vel == 0
                if arrived then
                    me.pos = Vec3.new(s.target_coord, p.y, 0x28_0000)
                    me:set_panel_from_coordinates()
                    s.phase = 4
                    s.timer = 30
                else
                    me.pos = Vec3.new(nx, p.y, 0x28_0000)
                    me:set_panel_from_coordinates()
                end
            elseif s.phase == 3 then
                local p = me.pos
                local ny = int.i32(p.y + s.vel)
                local arrived = (s.vel > 0 and ny >= s.target_coord) or (s.vel < 0 and ny <= s.target_coord) or s.vel == 0
                if arrived then
                    me.pos = Vec3.new(p.x, s.target_coord, 0x28_0000)
                    me:set_panel_from_coordinates()
                    s.phase = 4
                    s.timer = 30
                else
                    me.pos = Vec3.new(p.x, ny, 0x28_0000)
                    me:set_panel_from_coordinates()
                end
            elseif s.phase == 4 then
                s.timer -= 1
                if s.timer == 0 then
                    -- AE2E `Atk6C` (`0x080B40F6` / `0x080B41BC`): ONLY strike & break solid OPPONENT-owned panels!
                    local dx, dy = me.panel_x, me.panel_y
                    local cur_pnl = field.panel(dx, dy)
                    if cur_pnl and cur_pnl.alliance ~= me.alliance and field.solid(dx, dy) then
                        hitbox.spawn(me, {
                            panel_x = dx,
                            panel_y = dy,
                            element = 3,
                            z = 0,
                            region = regions.single,
                            hit_effect = sparks.elec,
                            target = collision.hits_navis,
                            self_type = collision.attack,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                        local cx, cy = field.center(dx, dy)
                        battle.effect(Vec3.new(cx, cy, 0), REMOBIT_BOLT_FX)
                        battle.play_sound(LIGHTNING_SOUND)
                        local broke = field.break_empty(dx, dy)
                        local cracked = (not broke) and field.crack(dx, dy)
                        if broke or cracked then
                            battle.play_sound(CRACK_SOUND)
                        end
                    end
                    s.phase = 5
                    s.timer = 30
                end
            else
                s.timer -= 1
                if s.timer == 0 then
                    s.phase = 1
                end
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type RemobitBoxState = { tier: number, drop_ticks: number }

local REMOBIT_BOX_OBJ = new.kind {
    id = "field/remobit-box",
    pool = "attack",
    state = { tier = "u8", drop_ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: RemobitBoxState
            local tier = math.clamp(s.tier, 1, 3)
            me.visible = true
            local sp = me.sprite
            sp:load(REMOBIT_SPRITE)
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            sp.palette = (tier - 1) * 2
            me.anim, me.anim_loaded = 4, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0xA0_0000)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            -- AE2E `0x080B4208`: HP = 40 / 10 / 100!
            local hp = if tier == 1 then 40 elseif tier == 2 then 10 else 100
            me.hp, me.max_hp = hp, hp
            me.timer = 6000
            s.drop_ticks = 20
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision.self_damage = 0
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            local s = me.state :: RemobitBoxState
            if s.drop_ticks > 0 then
                s.drop_ticks -= 1
                me.pos = Vec3.new(me.pos.x, me.pos.y, s.drop_ticks * 0x08_0000)
                if s.drop_ticks == 0 then
                    battle.play_sound(PRISM_LAND_SOUND)
                    local drone = battle.spawn(REMOBIT_DRONE_OBJ)
                    if drone then
                        -- AE2E `Atk6C` (`0x080B3DA0`): always starts at enemy back corner `(6, 1)` / `(1, 1)`!
                        drone.panel_x = if me.alliance == 0 then 6 else 1
                        drone.panel_y = 1
                        drone.alliance, drone.flip = me.alliance, me.flip
                        drone.element = 3
                        drone:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        drone.related1 = me
                        ;(drone.state :: RemobitDroneState).tier = s.tier
                    end
                end
                c:present()
                if battle.dimmed() then
                    me:update_sprite_while_dimmed()
                else
                    me:update_sprite()
                end
                return
            end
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
            me.timer -= 1
            if me.timer <= 0 then
                c:set_region(nil)
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

return {
    SATELIT_OBJ = SATELIT_OBJ,
    REMOBIT_BOX_OBJ = REMOBIT_BOX_OBJ,
}
