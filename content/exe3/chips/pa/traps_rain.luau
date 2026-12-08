--!strict

local S = require("./shared")
type PaActState = { timer: number, hits: number }
local anims = S.anims
local attachment = S.attachment
local collision = S.collision
local dimming_chips = S.dimming_chips
local panels = S.panels
local poison_statue = S.poison_statue
local regions = S.regions
local sparks = S.sparks
local SPR = S.SPR
local FX = S.FX
local SFX = S.SFX
local dim_hitbox = S.dim_hitbox

-- =============================================================================
-- 15. HyperRat (0x154, Family 38 sub=3 `0x080B2BE4` -> AttackObj 0x23 `0x080D9C50..0x080D9E96`):
--     Non-dimming invulnerable Ratton missile (`0c-1f` pal 1, `shadow="with_sprite"`,
--     `flip=alliance` since `0c-1f` faces right, 4 px/t = 10t/x-panel & 6t/y-panel, turns
--     once vertically at panel center toward enemy, 500 Null `collision.attack`, `hit_mod=2`,
--     SFX `0xB0`/`0x76`, `shake_camera(1, 20)`, `lockout=10`)!
-- =============================================================================
type HyperRatState = { turned: boolean, dir_x: number, dir_y: number, step_left: number }

local function hyperrat_try_turn(me: Object, s: HyperRatState)
    if s.turned then
        return
    end
    local opp_side = bit32.bxor(me.alliance, 1)
    for _, opp in battle.alive_actors(opp_side) do
        if not opp:status("dead") and opp.panel_y ~= me.panel_y then
            if (opp.panel_x - me.panel_x) * me.facing <= 0 then
                s.turned = true
                s.dir_x = 0
                s.dir_y = if opp.panel_y > me.panel_y then 1 else -1
                return
            end
        end
    end
end

local HYPERRAT_KIND = new.kind {
    id = "pa/hyperrat-missile",
    pool = "attack",
    state = { turned = "bool", dir_x = "i8", dir_y = "i8", step_left = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                if field.valid(me.panel_x, me.panel_y) then
                    local cx, cy = field.center(me.panel_x, me.panel_y)
                    battle.effect(Vec3.new(cx, cy, 0x04_0000), FX.puff)
                end
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.hyper_rat)
            sp.shadow = "with_sprite"
            sp.palette = 1 -- ROM 0x080D9C44: 0c-1F pal 1!
            sp:set_flip(me.alliance) -- ROM 0x080D9C8C: 0c-1F faces right!
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            local s = me.state :: HyperRatState
            s.turned = false
            s.dir_x = me.facing
            s.dir_y = 0
            hyperrat_try_turn(me, s)
            s.step_left = if s.dir_x ~= 0 then 10 else 6
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 2)
            me.collision:set_hit_effect(sparks.blast)
            me.collision:set_region(regions.single)
            me.collision:present()
            field.highlight(me.panel_x, me.panel_y)
            battle.play_sound(SFX.zapring) -- ROM 0xB0
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                if c.hit_flags ~= 0 then
                    battle.effect(me.pos, FX.blast)
                    battle.effect(me.pos, FX.burst)
                    battle.play_sound(SFX.blast)
                    battle.shake_camera(1, 20)
                end
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: HyperRatState
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + s.dir_x * 0x04_0000), int.i32(p.y + s.dir_y * 0x04_0000), p.z)
            s.step_left -= 1
            if s.step_left == 0 then
                me.panel_x = int.u8(me.panel_x + s.dir_x)
                me.panel_y = int.u8(me.panel_y + s.dir_y)
                if not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                    if field.valid(me.panel_x, me.panel_y) then
                        local cx, cy = field.center(me.panel_x, me.panel_y)
                        battle.effect(Vec3.new(cx, cy, 0x04_0000), FX.puff)
                    else
                        battle.effect(me.pos, FX.puff)
                    end
                    c:set_region(nil)
                    me:set_lifecycle("destroy")
                    return
                end
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                hyperrat_try_turn(me, s)
                s.step_left = if s.dir_x ~= 0 then 10 else 6
            end
            field.highlight(me.panel_x, me.panel_y)
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local HYPERRAT_ACTION = new.action {
    id = "pa/hyperrat-action",
    state = { timer = "u16", hits = "u8" },
    update = function(me: Object, s: PaActState)
        if me.step_init == 0 then
            me:set_animation(anims.THROW_LOW)
            me:open_counter_window()
            me:set_status("using_action", true)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 11 then
            local sx = me.panel_x + me.facing
            if field.valid(sx, me.panel_y) and field.solid(sx, me.panel_y) then
                local o = battle.spawn(HYPERRAT_KIND)
                if o then
                    o.panel_x, o.panel_y = sx, me.panel_y
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = 0
                    o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                end
            elseif field.valid(sx, me.panel_y) then
                local cx, cy = field.center(sx, me.panel_y)
                battle.effect(Vec3.new(cx, cy, 0x04_0000), FX.puff)
            end
        elseif s.timer >= 34 then
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 16. EverCrse (0x155, Family 3 sub=6 `0x080B12D4` -> AttackObj 0x44 `0x080DE380` variant 3
--     -> AttackObj 0x71 `0x080E4D68`):
--     26t CrsShld guard (`0c-03` anim 6 pal 0, SFX `0x8C`). If unhit, plays `0c-03` anim 7 fade (`6t`).
--     If hit during the 26t window, plays SFX `0x112`, fires initial `0c-03` anim 9->10 pal 0 bite
--     (`12 px/t`, `hit_mod=0`, SFX `0x111`), and ONLY when that initial bite connects and finishes
--     `anim 10` (`12t`, `0x080DE4F8`), spawns haunting `EVERCRSE_HAUNT_KIND` (`600` non-dimmed ticks
--     in owner obstacle slot, teleporting onto a random live enemy every `30t` to bite with `anim 10`)!
-- =============================================================================
type EverHauntState = { life: number, cooldown: number, stage: number }

local EVERCRSE_HAUNT_KIND = new.kind {
    id = "pa/evercrse-haunt",
    pool = "attack",
    state = { life = "u16", cooldown = "u8", stage = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.visible = false
            local sp = me.sprite
            sp:load(SPR.shield)
            sp.shadow = "with_sprite"
            sp.palette = 0
            sp:set_flip(me.alliance)
            me.hp, me.max_hp = 1, 1
            local s = me.state :: EverHauntState
            s.life = 600
            s.cooldown = 30
            s.stage = 0
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 0)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or me.hp == 0 then
                c:set_region(nil)
                me.visible = false
                obstacle.unregister(me)
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:set_region(nil)
                c:present()
                return
            end
            local s = me.state :: EverHauntState
            s.life -= 1
            if s.life == 0 then
                c:set_region(nil)
                me.visible = false
                obstacle.unregister(me)
                me:set_lifecycle("destroy")
                return
            end
            if s.stage == 0 then
                c:set_region(nil)
                s.cooldown -= 1
                if s.cooldown == 0 then
                    s.cooldown = 30
                    local opp_side = bit32.bxor(me.alliance, 1)
                    local actors = battle.alive_actors(opp_side)
                    local cands: { Object } = {}
                    for _, a in actors do
                        if not a:status("dead") and field.valid(a.panel_x, a.panel_y) then
                            table.insert(cands, a)
                        end
                    end
                    if #cands > 0 then
                        local pick = cands[(battle.rng_positive() % #cands) + 1]
                        me.panel_x, me.panel_y = pick.panel_x, pick.panel_y
                        c.panel_x, c.panel_y = pick.panel_x, pick.panel_y
                        me:set_coordinates_from_panel()
                        me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                        me.visible = true
                        me.anim, me.anim_loaded = 10, 0xFF
                        s.stage = 1
                    end
                end
            elseif s.stage == 1 then
                if me.sprite.steps >= 8 then
                    c:set_region(regions.single)
                    battle.play_sound(SFX.bite)
                    s.stage = 2
                else
                    c:set_region(nil)
                end
            else
                c:set_region(nil)
                if me.sprite.steps >= 12 then
                    me.visible = false
                    s.stage = 0
                end
            end
            c:present()
            if me.visible then
                me:update_sprite()
            end
        else
            me:destroy()
        end
    end,
}

type EverBiteState = { stage: number, full_dmg: number }

local EVERCRSE_BITE_KIND = new.kind {
    id = "pa/evercrse-initial-bite",
    pool = "attack",
    state = { stage = "u8", full_dmg = "u32" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.shield)
            sp.shadow = "with_sprite"
            sp.palette = 0
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 9, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            me:set_damage_word(0)
            me:setup_collision(collision.nothing, collision.hits_navis, 0)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local s = me.state :: EverBiteState
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if s.stage == 0 then
                if c.hit_flags ~= 0 then
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                    me.anim, me.anim_loaded = 10, 0xFF
                    s.stage = 1
                else
                    local p = me.pos
                    me.pos = Vec3.new(int.i32(p.x + me.facing * 0x0C_0000), p.y, 0)
                    local nx, ny = field.panel_at(me.pos.x, me.pos.y, me.alliance)
                    me.panel_x, me.panel_y = nx, ny
                    c.panel_x, c.panel_y = nx, ny
                    if not field.valid(nx, ny) then
                        c:set_region(nil)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                end
            elseif s.stage == 1 then
                if me.sprite.steps >= 8 then
                    me:set_damage_word(s.full_dmg)
                    me:setup_collision(collision.attack, collision.hits_navis, 0)
                    c:set_hit_effect(sparks.heavy)
                    c:set_region(regions.single)
                    battle.play_sound(SFX.bite)
                    s.stage = 2
                end
            else
                c:set_region(nil)
                if me.sprite.steps >= 12 then
                    -- ROM 0x080DE4F8: initial bite completed -> arm 600-tick haunting curse!
                    local h = battle.spawn(EVERCRSE_HAUNT_KIND)
                    if h then
                        h.alliance, h.flip = me.alliance, me.flip
                        h.element = 0
                        h:set_damage_word(s.full_dmg)
                        obstacle.register(h, me.alliance, 1)
                    end
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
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

local EVERCRSE_ACTION = new.action {
    id = "pa/evercrse-action",
    state = { timer = "u16", hits = "u8" },
    update = function(me: Object, s: PaActState)
        if me.step_init == 0 then
            me:set_animation(anims.idle(me))
            me:set_status("guard", true)
            me:set_status("using_action", true)
            attachment.attach(me, SPR.shield_look, "related", 6)
            battle.play_sound(SFX.shield)
            s.timer = 0
            s.hits = 0
            me.step_init = 4
            return
        end
        if s.hits == 0 and me.collision.guard_dirs ~= 0 then
            s.hits = 1
            me.related1 = nil
            me:set_status("guard", false)
            battle.play_sound(SFX.guard)
            local sx = me.panel_x + me.facing
            if field.valid(sx, me.panel_y) then
                local dmg = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                local b = battle.spawn(EVERCRSE_BITE_KIND)
                if b then
                    b.panel_x, b.panel_y = sx, me.panel_y
                    b.alliance, b.flip = me.alliance, me.flip
                    b.element = 0
                    local bs = b.state :: EverBiteState
                    bs.stage = 0
                    bs.full_dmg = dmg
                end
            end
            s.timer = 26
        end
        s.timer += 1
        if s.hits == 0 and s.timer == 26 then
            me.related1 = nil
            me:set_status("guard", false)
            battle.effect(me.pos, FX.shield_fade, bit32.bxor(me.alliance, me.flip))
        elseif s.timer >= 32 then
            me.related1 = nil
            me:set_status("guard", false)
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 17. GelRain (0x156, `0x080FDD48..0x080FDEC2` -> AttackObj 0x3D `0x080DD580`):
--     Dynamically scans the front-most column containing any enemy-owned panel
--     (`0x0800BA80`, `req/forbid = 0x20/0x00` for side 0, `0x00/0x20` for side 1 — does NOT
--     skip enemy-occupied panels!), dropping up to 6 MetaGel objects (`04-1c`, random pal `0..3`,
--     `z=256px` at `-8 px/t`, `32t` apart, SFX `0xDA`/`0xAC`), 150 Aqua `collision.thrown`
--     (`hit_mod=3`), advancing to the next front-most enemy column once a column's initial count
--     has been dropped (or re-targeting remaining enemy panels in that column if blocked), then
--     waiting 60t (`0x3C`) before undimming.
-- =============================================================================
type GelDropState = { pal: number }

local function gel_stays(x: number, y: number, side: number): boolean
    if side == 0 then
        return field.check(x, y, 0x30, panels.OCCUPIED)
    end
    return field.check(x, y, 0x10, 0x3F88_00A0)
end

local function gel_may_take(x: number, y: number, side: number): boolean
    local pnl = field.panel(x, y)
    if not pnl or pnl.kind == "missing" then
        return false
    end
    if side == 0 then
        return field.check(x, y, 0x20, panels.OCCUPIED)
    end
    return field.check(x, y, 0x00, 0x3F88_00A0)
end

local function gel_is_enemy_panel(x: number, y: number, side: number): boolean
    if side == 0 then
        return field.check(x, y, 0x20, 0x00)
    end
    return field.check(x, y, 0x00, 0x20)
end

local function gel_find_front_enemy_column(side: number): number
    local start_x = if side == 0 then 1 else 6
    local step_x = if side == 0 then 1 else -1
    local x = start_x
    for _ = 1, 6 do
        for y = 1, 3 do
            if gel_is_enemy_panel(x, y, side) then
                return x
            end
        end
        x += step_x
    end
    return 0
end

local function gel_count_enemy_in_column(x: number, side: number): number
    local n = 0
    for y = 1, 3 do
        if gel_is_enemy_panel(x, y, side) then
            n += 1
        end
    end
    return n
end

local function tick_gelrain_drop(me: Object)
    if battle.over() then
        me.lifecycle = "destroy"
        return
    end
    local a = me.action
    if a == 0 then
        local p = me.pos
        local nz = int.i32(p.z - 0x08_0000)
        me.pos = Vec3.new(p.x, p.y, nz)
        if nz > 0 then
            me:update_sprite()
            return
        end
        me.pos = Vec3.new(p.x, p.y, 0)
        battle.play_sound(SFX.bubble)
        local x, y = me.panel_x, me.panel_y
        dim_hitbox(me, {
            panel_x = x,
            panel_y = y,
            element = 2,
            z = 0,
            region = regions.single,
            hit_effect = sparks.aqua,
            target = collision.hits_navis,
            self_type = collision.thrown,
            damage = me.damage,
            stamina = me.stamina,
            hit_mod = 3,
        })
        if not gel_stays(x, y, me.alliance) then
            battle.effect(Vec3.new(p.x, p.y, 0x10_0000), FX.vanish_flash)
            me:free()
            return
        end
        if gel_may_take(x, y, me.alliance) then
            field.set_alliance(x, y, me.alliance)
            field.set_column_timer(x, 0x708)
        end
        me.action = 4
    elseif a == 4 then
        me.anim = 3
        me.action = 8
    elseif a == 8 then
        local done = if me.sprite.animation == 3
            then me.sprite.steps >= 12
            else me.sprite.steps >= 24
        if done then
            me.anim = 0
            me.timer = 60
            me.action = 12
        end
    else
        local t = me.timer - 1
        me.timer = int.u16(t)
        if t <= 0 then
            local p = me.pos
            battle.effect(Vec3.new(p.x, p.y, p.z + 0x10_0000), FX.vanish_flash)
            me.lifecycle = "destroy"
            return
        end
    end
    me:update_sprite()
end

local GELRAIN_DROP_KIND = new.kind {
    id = "pa/gelrain-drop",
    pool = "attack",
    state = { pal = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: GelDropState
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.metagel)
            sp.shadow = "with_sprite"
            sp.palette = s.pal
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 2, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0x100_0000)
            battle.play_sound(SFX.metagel_fall)
            me:set_lifecycle("update")
            tick_gelrain_drop(me)
        elseif l == "update" then
            tick_gelrain_drop(me)
        else
            me:free()
        end
    end,
}

type GelCtrlState = { drops_left: number, col_x: number, row_y: number, col_left: number }

local GELRAIN_KIND = new.kind {
    id = "pa/gelrain-controller",
    pool = "effect",
    state = { drops_left = "i8", col_x = "u8", row_y = "u8", col_left = "i8" },
    update = dimming_chips.phases {
        name = "GelRain",
        effect = function(me: Object)
            local s = me.state :: GelCtrlState
            if me.phase == 0 then
                s.drops_left = 6
                s.row_y = 1
                local col = gel_find_front_enemy_column(me.alliance)
                s.col_x = col
                if col == 0 then
                    me.timer = 60
                    me.phase = 8
                    return
                end
                local cnt = gel_count_enemy_in_column(col, me.alliance)
                s.col_left = cnt
                if cnt == 0 then
                    me.timer = 60
                    me.phase = 8
                    return
                end
                me.timer = 1
                me.phase = 4
            end
            if me.phase == 4 then
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t > 0 then
                    return
                end
                me.timer = 32
                s.drops_left -= 1
                if s.drops_left < 0 then
                    me.timer = 60
                    me.phase = 8
                    return
                end
                s.col_left -= 1
                if s.col_left < 0 then
                    s.row_y = 1
                    local col = gel_find_front_enemy_column(me.alliance)
                    s.col_x = col
                    if col == 0 then
                        me.timer = 60
                        me.phase = 8
                        return
                    end
                    local cnt = gel_count_enemy_in_column(col, me.alliance)
                    s.col_left = cnt - 1
                    if s.col_left < 0 then
                        me.timer = 60
                        me.phase = 8
                        return
                    end
                end
                local pal = battle.rng_positive() % 4
                local y = s.row_y
                while y <= 3 and not gel_is_enemy_panel(s.col_x, y, me.alliance) do
                    y += 1
                end
                if y > 3 then
                    me.timer = 60
                    me.phase = 8
                    return
                end
                local g = battle.spawn(GELRAIN_DROP_KIND, Vec3.zero)
                if g then
                    g.panel_x, g.panel_y = s.col_x, y
                    g.alliance = me.alliance
                    g.element = 2
                    g.run_while_dimmed = true
                    g:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    ;(g.state :: GelDropState).pal = pal
                end
                y += 1
                if y > 3 then
                    y = 1
                end
                s.row_y = y
            else
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t <= 0 then
                    dimming_chips.done(me)
                end
            end
        end,
    },
}

-- =============================================================================
-- 18. PoisPhar (0x157): 300-HP destructible Pharaoh statue (`0c-29` anim 1 pal 0, 6000t, 1 HP/t)!
-- =============================================================================
local POISPHAR_CTRL = new.kind {
    id = "pa/poisphar-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "PoisPhar",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local user = me.related1
                if user then
                    local tx = user.panel_x + user.facing
                    local ty = user.panel_y
                    if field.valid(tx, ty) then
                        poison_statue.spawn(user, tx, ty, 300, 1, 1, 0)
                    end
                end
                me.timer = 90
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t < 0 then
                dimming_chips.done(me)
            end
        end,
    },
}


return {
    HYPERRAT_ACTION = HYPERRAT_ACTION,
    EVERCRSE_ACTION = EVERCRSE_ACTION,
    GELRAIN_KIND = GELRAIN_KIND,
    POISPHAR_CTRL = POISPHAR_CTRL,
}
