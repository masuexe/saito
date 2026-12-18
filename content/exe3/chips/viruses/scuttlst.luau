--!strict
-- Six entries at 0x080D01B4. The first and last share the beam.
local collision = require("../../rules/collision")
local proj = require("./projectiles")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")
local statuses = require("../../rules/status")

local FIRE = asset.sprite("fire-pillar")
local ICE = asset.sprite("rockcube-obj")
local LIGHTNING = new.effect { sprite = asset.sprite("lightning"), anim = 0, palette = 0, steps = 8 }
local VINES = new.effect { sprite = asset.sprite("rope-vine"), anim = 0, palette = 0, steps = 34 }
local FIRE_SOUND = asset.sound("damage")
local ICE_SOUND = asset.sound("scuttlst-ice")
local SHATTER = asset.sound("icecube-break")
local BOLT = asset.sound("lightning")
local VINE_SOUND = asset.sound("vines")

-- The ice block forms on the first panel, then slides 10 px/t (0x080E96CC).
local ICE_BLOCK = new.kind {
    id = "viruses/scuttlst-ice",
    pool = "attack",
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.visible = true
            me.sprite:load(ICE)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.element = 2
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.aqua)
            me.collision:set_region(regions.single)
            me.collision:present()
            me.timer = 0
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif me.lifecycle == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            me.timer += 1
            if me.timer == 12 then
                me.anim, me.anim_loaded = 4, 0xFF
            elseif me.timer > 12 then
                me.pos = Vec3.new(int.i32(me.pos.x + me.facing * 0xA_0000), me.pos.y, 0)
                me:set_panel_from_coordinates()
            end
            if c.hit_flags ~= 0 then
                battle.play_sound(SHATTER)
                proj.dim_effect(me.pos, proj.FX.warp_out)
            end
            if battle.over() or c.hit_flags ~= 0 or not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

-- Each pillar follows a target in the next column by at most one row
-- (0x080E6A1A). Combat is frozen during the sweep.
local function next_row(obj: Object, x: number, y: number): number
    local enemy = if obj.alliance == 0 then 0x0400_0000 else 0x0800_0000
    if field.check(x, y, enemy, 0) then
        return y
    end
    local rows = {}
    for row = 1, 3 do
        if field.check(x, row, enemy, 0) then
            table.insert(rows, row)
        end
    end
    if #rows == 0 then
        return y
    end
    local target = rows[1 + battle.rng_positive() % #rows]
    return y + math.clamp(target - y, -1, 1)
end

local PILLAR = new.kind {
    id = "viruses/scuttlst-fire",
    pool = "attack",
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.visible = true
            me.sprite:load(FIRE)
            me.sprite.shadow = "with_sprite"
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.element = 1
            battle.play_sound(FIRE_SOUND)
            me.timer = 0
            me:set_lifecycle("update")
        elseif me.lifecycle == "destroy" then
            me:free()
            return
        end
        if me.timer == 3 then
            me.anim, me.anim_loaded = 1, 0xFF
            proj.dim_hitbox(me, {
                panel_x = me.panel_x, panel_y = me.panel_y,
                element = 1, z = 0, region = regions.single, hit_effect = sparks.fire,
                target = collision.hits_navis, self_type = collision.attack,
                damage = me.damage, stamina = me.stamina, hit_mod = 3,
            })
        elseif me.timer == 93 then
            me.anim, me.anim_loaded = 2, 0xFF
        elseif me.timer >= 96 or battle.over() then
            me:free()
            return
        end
        me.timer += 1
        me:update_sprite_while_dimmed()
    end,
}

local function spawn(obj: Object, kind: Kind, x: number, y: number)
    if not field.valid(x, y) then
        return
    end
    local shot = battle.spawn(kind)
    if shot then
        shot.panel_x, shot.panel_y = x, y
        shot.alliance, shot.flip = obj.alliance, obj.flip
        shot.run_while_dimmed = true
        shot:set_damage_word(int.u32(bit32.bor(obj.damage, bit32.lshift(obj.stamina, 16))))
    end
end

local function strike(obj: Object, x: number, y: number, element: number)
    proj.dim_hitbox(obj, {
        panel_x = x, panel_y = y, element = element, z = 0x10_0000,
        region = regions.single, hit_effect = if element == 0 then nil else sparks.elec,
        target = collision.hits_navis, self_type = collision.attack,
        damage = obj.damage, stamina = obj.stamina, hit_mod = 3,
    })
end

local function attack(obj: Object, s: { tier: number, sub_tick: number, step_idx: number }): boolean
    local t = s.sub_tick
    if s.tier == 1 then
        -- Atk 0x7B, 3t emerge + 20t to the next pillar (0x080E6810).
        if t % 23 == 0 then
            local x = obj.panel_x + (1 + t // 23) * obj.facing
            if field.valid(x, obj.panel_y) then
                local y = if t == 0 then obj.panel_y else s.step_idx
                spawn(obj, PILLAR, x, y)
                s.step_idx = if field.valid(x + obj.facing, y) then next_row(obj, x + obj.facing, y) else y
            end
        end
        return t >= 120
    elseif s.tier == 2 then
        if t == 0 then
            battle.play_sound(ICE_SOUND)
            spawn(obj, ICE_BLOCK, obj.panel_x + obj.facing, obj.panel_y)
        end
    elseif s.tier == 3 then
        -- Atk 0x53, row 5. Lightning targets the opposing actor across rows.
        local target = battle.player(bit32.bxor(obj.alliance, 1))
        if target and target.active then
            local x, y = target.panel_x, target.panel_y
            if t < 15 then
                field.highlight(x, y)
            elseif t == 15 then
                local cx, cy = field.center(x, y)
                proj.dim_effect(Vec3.new(cx, cy, 0), LIGHTNING)
                battle.play_sound(BOLT)
            elseif t == 23 then
                strike(obj, x, y, 3)
            end
        end
    elseif s.tier == 4 then
        -- 0x080D03A2: at 33 ticks remaining bind on solid enemy panels.
        if t == 0 then
            local enemy = if obj.alliance == 0 then 0x1580_0000 else 0x2A80_0000
            for y = 1, 3 do
                for x = 1, 6 do
                    local panel = field.panel(x, y)
                    if panel and panel.alliance ~= obj.alliance and field.solid(x, y) and bit32.btest(field.flags(x, y), enemy) then
                        local cx, cy = field.center(x, y)
                        proj.dim_effect(Vec3.new(cx, cy, 0), VINES)
                    end
                end
            end
            battle.play_sound(VINE_SOUND)
        elseif t == 27 then
            proj.dim_hitbox(obj, {
                panel_x = obj.panel_x, panel_y = obj.panel_y, element = 4, z = 0,
                region = if obj.alliance == 0 then regions.field_solid_right else regions.field_solid_left,
                hit_effect = sparks.wood, target = collision.hits_navis, self_type = collision.thrown_break,
                damage = obj.damage, stamina = obj.stamina, hit_mod = 0, status = statuses.vine_bind_240,
            })
        end
    elseif t == 0 then
        battle.play_sound(proj.SFX.nobeam)
        -- 0x080E6AB4..0x080E6ACE centers 10-47 96 px ahead of the summon.
        local x = int.i32(obj.pos.x + obj.facing * 0x60_0000)
        proj.dim_effect(Vec3.new(x, obj.pos.y, 0), proj.FX.eleball_beam, bit32.bxor(obj.alliance, 1))
    elseif t == proj.SCUTTLST_BEAM_TICKS[s.step_idx + 1] then
        s.step_idx += 1
        local x = obj.panel_x + s.step_idx * obj.facing
        if field.valid(x, obj.panel_y) then
            strike(obj, x, obj.panel_y, 0)
        end
    end
    return t >= 60
end

return attack
