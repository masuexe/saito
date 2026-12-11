--!strict

local S = require("./shared")
local api = S.api
local collision = S.collision
local dimming_chips = S.dimming_chips
local hitbox = S.hitbox
local looks = S.looks
local navi_helpers = S.navi_helpers
local panels = S.panels
local poltrgst = require("../../lib/poltrgst")
local regions = S.regions
local sparks = S.sparks
local DRAIN_ELEMENT = S.DRAIN_ELEMENT
local DRAIN_DAMAGE = S.DRAIN_DAMAGE
local DRAIN_COUNTER = S.DRAIN_COUNTER
local SPR = S.SPR
local FX = S.FX
local SFX = S.SFX
local megaman_style_palette = S.megaman_style_palette
local random_enemy_panel = S.random_enemy_panel
local frontmost_enemy_free_panel = S.frontmost_enemy_free_panel
local spawn_rising_puff = S.spawn_rising_puff

-- =============================================================================
-- 8. TimeBom+ (`295`, `timebom`): AE2E `DimChip11` (`0x080C4564`) + `Atk 0x29` (`0x080AA770` `sub = 0`):
--    Dimming `300`-HP Class-1 obstacle on a random enemy-owned panel (fizzles if team already has a TimeBom!);
--    `3 x 60f + 30f ("0" anim 4, SFX 0x8B) = 210f` countdown -> `500` Null `collision.attack` (`hit_mod = 3`)
--    across all panels currently owned by `(me.panel_x, me.panel_y)`'s side!
-- =============================================================================
type TimeBomPlusState = { sub: number, ticks: number, owner_side: number } & poltrgst.PoltrgstState

local function timebom_plus_destroy(me: Object)
    poltrgst.cleanup(me.state)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    if me.hp == 0 then
        battle.play_sound(SFX.blast)
        local fx = battle.effect(Vec3.new(me.pos.x, me.pos.y, int.i32(me.pos.z + 0x10_0000)), FX.blast)
        if fx and battle.dimmed() then
            fx.run_while_dimmed = true
        end
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local TIMEBOM_PLUS_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        -- AE2E `Atk29` (`0x080AA856`): wait for `0c-29 anim 0` (`28`f) to finish before starting `"3"` + collision!
        if me.sprite.steps < 28 then
            return
        end
        if not field.check(me.panel_x, me.panel_y, panels.SOLID, panels.OCCUPIED) then
            me:set_action(2)
            return
        end
        local s = me.state :: TimeBomPlusState
        s.sub = 0
        s.ticks = 60
        me.anim, me.anim_loaded = 1, 0xFF
        battle.play_sound(SFX.tick)
        me.collision:set_region(regions.single)
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = timebom_plus_destroy,
    [5] = obstacle.slide,
    [6] = function(me: Object)
        if battle.over() or not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
            return
        end
        local s = me.state :: TimeBomPlusState
        s.ticks -= 1
        if s.ticks > 0 then
            return
        end
        if s.sub == 0 then
            s.sub = 4
            s.ticks = 60
            me.anim, me.anim_loaded = 2, 0xFF
            battle.play_sound(SFX.tick)
        elseif s.sub == 4 then
            s.sub = 8
            s.ticks = 60
            me.anim, me.anim_loaded = 3, 0xFF
            battle.play_sound(SFX.tick)
        elseif s.sub == 8 then
            s.sub = 12
            s.ticks = 30
            me.anim, me.anim_loaded = 4, 0xFF
            battle.play_sound(SFX.tick_last)
        else
            local cur_panel = field.panel(me.panel_x, me.panel_y)
            local target_side = if cur_panel then cur_panel.alliance else bit32.bxor(s.owner_side, 1)
            local attacker_side = bit32.bxor(target_side, 1)
            me.alliance, me.flip = attacker_side, 0
            local area = regions.other_area[attacker_side]
            hitbox.spawn(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = 0,
                z = 0,
                region = area,
                hit_effect = sparks.blast,
                target = collision.hits_both_sides,
                self_type = collision.attack,
                damage = me.damage,
                stamina = me.stamina,
                hit_mod = 3,
            })
            battle.region_effects(me.panel_x, me.panel_y, area, attacker_side, FX.blast, 0)
            battle.play_sound(SFX.big_blast)
            -- AE2E `Atk29` (`0x080AA9A4`): `sub == 2` (`TimeBom+`) shakes camera `(1, 60)`.
            battle.shake_camera(1, 60)
            me.hp = 1
            me:set_action(2)
        end
    end,
}
TIMEBOM_PLUS_ACTIONS[8] = TIMEBOM_PLUS_ACTIONS[6]

local TIMEBOM_PLUS_OBJ = new.kind {
    id = "pa/timebom-plus-bomb",
    pool = "attack",
    state = poltrgst.mixin({ sub = "u8", ticks = "u16", owner_side = "u8" }),
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if (not battle.dimmed() and battle.over()) or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            me.run_while_dimmed = true
            local sp = me.sprite
            sp:load(SPR.timebomb_plus)
            sp.palette = 0
            sp.shadow = "ground"
            sp:set_flip(0)
            -- AE2E `Atk29` (`0x080AA7C2` `SpriteNoMirrorFlip`): keep countdown digits unflipped on Console 1!
            looks.by_console(sp, "hflip", false, true)
            me.anim, me.anim_loaded = 0, 0
            sp:set_animation(0)
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp, me.max_hp = 300, 300
            me.timer = 6000
            local s = me.state :: TimeBomPlusState
            s.sub = 0
            s.ticks = 60
            s.owner_side = me.alliance
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.neutral_object, collision.everything, 3)
            me.collision.self_damage = 0
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            local s = me.state :: TimeBomPlusState
            local can_lift = me.action ~= 0 and me.action ~= 2
            if s.pg_phase > 0 or (can_lift and battle.dimmed() and api.poltrgst_active() and me.hp > 0) then
                if s.pg_phase == 0 and me.has_collision then
                    me.collision:remove()
                end
                if poltrgst.step(me, s, can_lift, function(obj: Object)
                    timebom_plus_destroy(obj)
                end) then
                    if me.lifecycle ~= "destroy" then
                        me:update_sprite_while_dimmed()
                    end
                    return
                end
            end
            obstacle.take_hits(me)
            me:hit_spark()
            if not battle.time_up() and not battle.dimmed() then
                local a = obstacle.react(me, "destroys")
                if a then
                    local fn = TIMEBOM_PLUS_ACTIONS[a]
                    if fn then
                        fn(me)
                    end
                end
            end
            me:update_sprite()
            if me.has_collision then
                me.collision:present()
            end
        else
            poltrgst.cleanup(me.state)
            me:destroy()
        end
    end,
}

local TIMEBOM_PLUS_CTRL = new.kind {
    id = "pa/timebom-plus-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "TimeBom+",
        effect = function(me: Object)
            if me.phase_init == 0 then
                -- AE2E `DimChip11` (`0x080C45DE..0x080C4672`): frontmost enemy column free panel + Class-1 eviction.
                local rx, ry = frontmost_enemy_free_panel(me.alliance)
                if rx and ry then
                    local o = battle.spawn(TIMEBOM_PLUS_OBJ)
                    if o then
                        o.panel_x, o.panel_y = rx, ry
                        o.alliance, o.flip = me.alliance, me.flip
                        o.hp, o.max_hp = 300, 300
                        o:set_damage_word(dimming_chips.damage_plus(me, 0))
                        o.run_while_dimmed = true
                        ;(o.state :: TimeBomPlusState).owner_side = me.alliance
                        obstacle.register(o, me.alliance, 1)
                    end
                else
                    battle.effect(me.pos, FX.puff)
                end
                me.timer = 30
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

-- =============================================================================
-- 9. HvyStamp (`296`): AE2E `DimChip12` (`0x080C46B8`) + `Act 0x21` (`0x08093B44`):
--    Targets PvP opponent or PvE highest-HP living enemy (`0x08001348`).
--    PA MegaMan (`00-00` + attached `0c-19` boot companion) plays `anim 29` (`3`f, boot `anim 0`) ->
--    hangs `20`f at `z = 64` (boot `anim 1`) -> drops `8` px/f (`8`f) -> impacts (`Eff00[0x20]`,
--    boot `anim 2`, `SFX 0x7E`, shake `(2, 45)`, `800` Null `collision.attack`, `anim 31` `8`f) ->
--    holds `80`f (`0x50`) -> `anim 32` (`3`f, boot `anim 3`) -> `32`f post-wait!
-- =============================================================================
type HvyStampState = { stage: number, tx: number, ty: number, fizzled: boolean, boot_anim: number }

local function hvystamp_target(side: number): (number?, number?)
    local opp_side = bit32.bxor(side, 1)
    local opp = battle.player(opp_side)
    if opp and not opp:status("dead") and opp.hp > 0 then
        return opp.panel_x, opp.panel_y
    end
    local best: Object? = nil
    for _, act in battle.alive_actors(opp_side) do
        if act.hp > 0 and (best == nil or act.hp >= best.hp) then
            best = act
        end
    end
    if best then
        return best.panel_x, best.panel_y
    end
    return nil, nil
end

local HVYSTAMP_BOOT_KIND = new.kind {
    id = "pa/hvystamp-boot",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            local owner = me.related1
            if not owner then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.hvystamp_boot)
            sp.shadow = "with_sprite"
            sp:set_flip(owner.alliance)
            local ba = (owner.state :: HvyStampState).boot_anim
            me.anim, me.anim_loaded = ba, 0xFF
            me.pos = owner.pos
            me.run_while_dimmed = true
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local owner = me.related1
            if not owner or not owner.active or not owner.visible or owner.lifecycle == "destroy" then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me.pos = owner.pos
            local ba = (owner.state :: HvyStampState).boot_anim
            if me.anim ~= ba then
                me.anim, me.anim_loaded = ba, 0xFF
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

local HVYSTAMP_CTRL = new.kind {
    id = "pa/hvystamp-controller",
    pool = "effect",
    state = { stage = "u8", tx = "u8", ty = "u8", fizzled = "bool", boot_anim = "u8" },
    update = navi_helpers.navi_phases {
        name = "HvyStamp",
        no_anti_navi = true,
        pre_wait = 30,
        post_wait = 32,
        appear = function(me: Object): boolean
            local s = me.state :: HvyStampState
            if me.phase_init == 0 then
                local tx, ty = hvystamp_target(me.alliance)
                if not tx or not ty then
                    s.fizzled = true
                    return true
                end
                s.fizzled = false
                navi_helpers.begin_navi(me, SPR.megaman, false)
                me.sprite.palette = megaman_style_palette(me.alliance)
                s.stage = 0
                s.tx, s.ty = tx, ty
                s.boot_anim = 0
                local cx, cy = field.center(tx, ty)
                me.panel_x, me.panel_y = tx, ty
                -- AE2E `Act21` (`0x08093B96`): `y += 1`, `z = 64` (`0x40_0000`), `anim 29` (`3`f) + boot `anim 0`.
                me.pos = Vec3.new(cx, int.i32(cy + 0x01_0000), 0x40_0000)
                me.anim, me.anim_loaded = 29, 0xFF
                local boot = battle.spawn(HVYSTAMP_BOOT_KIND)
                if boot then
                    boot.related1 = me
                    boot.alliance = me.alliance
                    boot.run_while_dimmed = true
                end
                me.timer = 0
                me.phase_init = 4
            end
            me.timer += 1
            if me.timer == 3 then
                s.boot_anim = 1
            end
            me:update_sprite_while_dimmed()
            -- `3`f `anim 29` + `20`f hang (`0x08093C4C`) = `23`f.
            return me.timer >= 23
        end,
        effect = function(me: Object)
            local s = me.state :: HvyStampState
            if s.fizzled then
                navi_helpers.end_navi(me)
                return
            end
            if me.phase_init == 0 then
                s.stage = 0
                me.timer = 0
                me.phase_init = 4
            end
            me.timer += 1
            if s.stage == 0 then
                local z = math.max(0, 0x40_0000 - me.timer * 0x08_0000)
                local cx, cy = field.center(s.tx, s.ty)
                me.pos = Vec3.new(cx, int.i32(cy + 0x01_0000), z)
                if z == 0 then
                    s.stage = 1
                    s.boot_anim = 2
                    me.anim, me.anim_loaded = 31, 0xFF
                    me.timer = 0
                    navi_helpers.dim_hitbox(me, {
                        panel_x = s.tx,
                        panel_y = s.ty,
                        element = 0,
                        z = 0,
                        region = regions.single,
                        hit_effect = sparks.heavy,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    navi_helpers.dim_effect(Vec3.new(cx, cy, 0), FX.napalm_blast, me.alliance)
                    battle.play_sound(SFX.prism_land)
                    battle.shake_camera(2, 45)
                end
            elseif me.timer >= 88 then
                -- `8`f `anim 31` (`0x1F`) + `80`f (`0x50`) post-stamp hold (`0x08093D20`).
                navi_helpers.end_navi(me)
            end
            me:update_sprite_while_dimmed()
        end,
        leave = function(me: Object): boolean
            local s = me.state :: HvyStampState
            if s.fizzled then
                return true
            end
            if me.phase_init == 0 then
                -- AE2E `0x08093D5A`: MegaMan `anim 32` (`3`f) + boot `anim 3` (`1`f).
                s.boot_anim = 3
                me.anim, me.anim_loaded = 32, 0xFF
                me.timer = 3
                me.phase_init = 4
                me:update_sprite_while_dimmed()
                return false
            end
            me.timer -= 1
            if me.timer <= 0 then
                me.visible = false
                return true
            end
            me:update_sprite_while_dimmed()
            return false
        end,
    },
}

-- =============================================================================
-- 10. PoisPhar (`297`): AE2E `DimChip28` (`0x080C61F0` `dim_sub = 1`) + `Atk 0x75` (`0x080B51BC` `sub = 1`):
--     Drops `1` panel directly ahead `(mm.x + facing, mm.y)` regardless of panel ownership (evicting any prior
--     Class-1 obstacle first, `0x080C62B4`); on landing (`20`f from `z = 160` at `8 px/f`), checks solid +
--     unoccupied (`0x080B52F6..0x080B5318`), plays `SFX 0x7E` + shake `(2, 30)`, `300` HP, `6000`f lifetime,
--     drains `1` HP every `1` frame (`60` HP/sec) across enemy area and emits rising poison mist (`14-01:a1 pal 1`)!
-- =============================================================================
local POISPHAR_FALL_HEIGHT = 0xA0_0000
local POISPHAR_FALL_SPEED = 0x08_0000

type PoisPharState = poltrgst.PoltrgstState

local function poisphar_destroy(me: Object)
    poltrgst.cleanup(me.state)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    -- AE2E `Atk75` (`0x080B53CA..0x080B53DE`): `SFX 0x76` + `Eff00[0x00]` explosion at `z + 16`.
    battle.play_sound(SFX.blast)
    local fx = battle.effect(Vec3.new(me.pos.x, me.pos.y, int.i32(me.pos.z + 0x10_0000)), FX.blast)
    if fx and battle.dimmed() then
        fx.run_while_dimmed = true
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local POISPHAR_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        local p = me.pos
        local z = int.i32(p.z - POISPHAR_FALL_SPEED)
        me.pos = Vec3.new(p.x, p.y, z)
        if z > 0 then
            return
        end
        me.pos = Vec3.new(p.x, p.y, 0)
        -- AE2E `0x080B52F6..0x080B533C`: check solid, shake `(2, 30)`, then check unoccupied (`0x3E100080`).
        if field.solid(me.panel_x, me.panel_y) then
            battle.shake_camera(2, 30)
            if field.check(me.panel_x, me.panel_y, panels.SOLID, panels.OCCUPIED) then
                me.collision:set_region(regions.single)
                battle.play_sound(SFX.prism_land)
                me:set_action(obstacle.action_byte(me, 8))
                return
            end
        end
        me.collision:set_region(nil)
        me.hp = 0
        me:set_action(2)
    end,
    [1] = obstacle.return_to_idle,
    [2] = poisphar_destroy,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.slide,
    [6] = obstacle.frozen,
    [7] = obstacle.bubbled,
    [8] = function(me: Object)
        if battle.over() or battle.time_up() or not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
            return
        end
        if battle.dimmed() then
            return
        end
        local area = regions.other_area[me.alliance]
        battle.hitbox(me, {
            panel_x = me.panel_x,
            panel_y = me.panel_y,
            element = DRAIN_ELEMENT,
            z = 0,
            region = area,
            hit_effect = nil,
            target = collision.nothing,
            self_type = collision.drain,
            damage = DRAIN_DAMAGE,
            stamina = DRAIN_COUNTER,
            hit_mod = 0,
        })
        -- AE2E `Atk75` (`0x080B5362..0x080B5382`): every `16`f spawn rising purple poison mist (`14-01:a1 pal 1`)
        -- on a random enemy-owned panel!
        if me.timer % 16 == 0 then
            local rx, ry = random_enemy_panel(me.alliance)
            if rx and ry then
                local cx, cy = field.center(rx, ry)
                spawn_rising_puff(Vec3.new(cx, cy, 0), 1)
            end
        end
    end,
}

local POISPHAR_OBJ = new.kind {
    id = "pa/poisphar-statue",
    pool = "attack",
    state = poltrgst.mixin({}),
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if (not battle.dimmed() and battle.over()) or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            me.run_while_dimmed = true
            local sp = me.sprite
            sp:load(SPR.pharaohman)
            sp.shadow = "ground"
            sp.palette = 0
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 3, 3
            sp:set_animation(3)
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, POISPHAR_FALL_HEIGHT)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp, me.max_hp = 300, 300
            me.timer = 6000
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            -- AE2E `0x080B5252..0x080B5256`: allocate slot with collision disabled until landing.
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision.self_damage = 0
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            if battle.dimmed() then
                me:update_sprite_while_dimmed()
            else
                me:update_sprite()
            end
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            local s = me.state :: PoisPharState
            local can_lift = me.action ~= 0 and me.action ~= 2
            if s.pg_phase > 0 or (can_lift and battle.dimmed() and api.poltrgst_active() and me.hp > 0) then
                if s.pg_phase == 0 and me.has_collision then
                    me.collision:remove()
                end
                if poltrgst.step(me, s, can_lift, function(obj: Object)
                    poisphar_destroy(obj)
                end) then
                    if me.lifecycle ~= "destroy" then
                        me:update_sprite_while_dimmed()
                    end
                    return
                end
            end
            obstacle.take_hits(me, "keeps_damage")
            me:hit_spark()
            obstacle.tick_lifetime(me)
            local a = obstacle.react(me, "destroys")
            if a then
                local fn = POISPHAR_ACTIONS[a]
                if fn then
                    fn(me)
                end
            end
            if battle.dimmed() then
                me:update_sprite_while_dimmed()
            else
                me:update_sprite()
            end
            if me.has_collision then
                me.collision:present()
            end
        else
            poltrgst.cleanup(me.state)
            me:destroy()
        end
    end,
}

local POISPHAR_CTRL = new.kind {
    id = "pa/poisphar-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "PoisPhar",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local side = me.alliance
                local dir = if side == 0 then 1 else -1
                local user = me.related1 or battle.player(side)
                local tx = (if user then user.panel_x else me.panel_x) + dir
                local ty = if user then user.panel_y else me.panel_y
                -- AE2E `DimChip28` (`0x080C62B2..0x080C62DC`): always evicts any prior Class-1 obstacle and spawns
                -- `Atk75` at `(ux + dir, uy)` regardless of panel ownership; `Atk75` validates solid/free on landing!
                if field.valid(tx, ty) then
                    local o = battle.spawn(POISPHAR_OBJ)
                    if o then
                        o.panel_x, o.panel_y = tx, ty
                        o.alliance, o.flip = side, me.flip
                        o.hp, o.max_hp = 300, 300
                        o.run_while_dimmed = true
                        obstacle.register(o, side, 1)
                    end
                end
                me.timer = 90
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t <= 0 then
                dimming_chips.done(me)
            end
        end,
    },
}


return {
    TIMEBOM_PLUS_CTRL = TIMEBOM_PLUS_CTRL,
    HVYSTAMP_CTRL = HVYSTAMP_CTRL,
    POISPHAR_CTRL = POISPHAR_CTRL,
}
