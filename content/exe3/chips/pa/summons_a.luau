--!strict

local S = require("./shared")
local collision = S.collision
local dimming_chips = S.dimming_chips
local hitbox = S.hitbox
local looks = S.looks
local navi_helpers = S.navi_helpers
local regions = S.regions
local shuriken = S.shuriken
local sparks = S.sparks
local SPR = S.SPR
local FX = S.FX
local SFX = S.SFX

-- =============================================================================
-- 19. BodyGrd (0x158, `0x080FDEC4` -> EffectObj 0x2C `0x080F0C68`):
--     Registers in owner obstacle slot (`0x080FDF0A`), undims after 20t, then throws
--     18 shurikens (`18 x (100+bonus)` dmg) every 20 non-dimmed ticks, ALL `hit_mod=1`!
-- =============================================================================
type StrikerState = { left: number, tick: number }

local BODYGRD_STRIKER = new.kind {
    id = "pa/bodygrd-striker",
    pool = "effect",
    state = { left = "u8", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.hp, me.max_hp = 1, 1
            local s = me.state :: StrikerState
            s.left = 18 -- ROM 0x080F0CBA: [r5+0x22] = 19 -> 18 shurikens!
            s.tick = 20
            me:set_lifecycle("update")
        elseif l == "update" then
            if battle.over() or me.hp == 0 then
                obstacle.unregister(me)
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                return
            end
            local s = me.state :: StrikerState
            s.tick -= 1
            if s.tick == 0 then
                if s.left > 0 then
                    s.left -= 1
                    s.tick = 20
                    local tx, ty = shuriken.target_enemy(me)
                    if tx and ty then
                        shuriken.spawn(me, tx, ty, 0, 1, me.damage) -- ALL 18 hits hit_mod=1!
                    end
                end
                if s.left == 0 then
                    obstacle.unregister(me)
                    me:set_lifecycle("destroy")
                end
            end
        else
            me:destroy()
        end
    end,
}

local BODYGRD_CTRL = new.kind {
    id = "pa/bodygrd-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "BodyGrd",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local o = battle.spawn(BODYGRD_STRIKER)
                if o then
                    o.alliance, o.flip = me.alliance, me.flip
                    o:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    obstacle.register(o, me.alliance, 1)
                end
                me.timer = 20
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
-- 21. BigHeart (0x15A): DimDispatch[0x07] Param1=5 (skips AntiNavi at 0x08008F86)!
--     Summons Roll (`10-14`), sky-teleports in front of nearest enemy ahead, performs
--     3 rounds of 3 whip hits (`9x50 = 450`, `collision.attack`, `hit_mod = 3`),
--     sky-leaps out, recalls MegaMan, and drops giant `10-17` heart healing 300 HP!
-- =============================================================================
local BIGHEART_KIND = navi_helpers.make_roll_controller("pa/bigheart-controller", "BigHeart", true, 3, 300)

-- =============================================================================
-- 22. GtsShoot (0x15B, `0x080FC2C4` -> ActorObj 0x42 `0x080C8688` -> AttackObj 0x72 `0x080E4FA8`):
--     NO AntiNavi; checks `panel_free_of_opp_actors` & `field.solid` in PRE_WAIT (`0x080FC376`, `0x080FC398`).
--     GutsMan (`08-08`) materializes for 37t behind MegaMan, hides real MegaMan, and hurls `00-00`
--     (`flip=alliance`, Style palette, `anim 0x31` 14t windup -> `anim 0x32` 10 px/t, SFX `0x94`)
--     for `300 + bonus` Null breaking (`hit_mod=3`)!
-- =============================================================================
type GtsProjState = { stage: number }

local GTSSHOOT_PROJ_KIND = new.kind {
    id = "pa/gtsshoot-megaman",
    pool = "attack",
    state = { stage = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.megaman)
            sp.shadow = "ground"
            local user = battle.player(me.alliance)
            if user then
                looks.copy(sp, user.sprite, "palette")
            end
            -- ROM 0x080E500E: `00-00` faces right -> `set_flip(me.alliance)`!
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0x31, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            ;(me.state :: GtsProjState).stage = 0
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.breaking, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                if c.hit_flags ~= 0 then
                    battle.effect(me.pos, FX.blast)
                    battle.play_sound(SFX.blast)
                    battle.shake_camera(1, 15)
                end
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: GtsProjState
            if s.stage == 0 then
                c:set_region(nil)
                if me.sprite.steps >= 14 then
                    s.stage = 1
                    me.anim, me.anim_loaded = 0x32, 0xFF
                    battle.play_sound(SFX.burst) -- ROM 0x080E50E2: 0x94
                    c:set_region(regions.single)
                end
                c:present()
                me:update_sprite_while_dimmed()
                return
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x0A_0000), p.y, p.z) -- 10 px/t
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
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

local GTSSHOOT_KIND = new.kind {
    id = "pa/gtsshoot-controller",
    pool = "effect",
    update = navi_helpers.navi_phases {
        name = "GtsShoot",
        no_anti_navi = true,
        user_stays = true,
        plain_show_user = true,
        post_wait = 15,
        check_spawn = function(me: Object): boolean
            return navi_helpers.panel_free_of_opp_actors(me.panel_x, me.panel_y, me.alliance)
                and field.solid(me.panel_x, me.panel_y)
        end,
        appear = function(me: Object): boolean
            if me.phase_init == 0 then
                navi_helpers.begin_navi(me, SPR.gutsman, 4, false, true, false, 0, true)
                me.pos = Vec3.new(int.i32(me.pos.x - me.facing * 0x08_0000), int.i32(me.pos.y - 0x02_0000), 0)
                me.timer = 0
                me.phase_init = 4
            elseif me.timer == 7 then
                navi_helpers.set_navi_anim(me, 0)
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 37 then
                if not field.solid(me.panel_x, me.panel_y) then
                    navi_helpers.end_navi(me)
                    return false
                end
                return true
            end
            return false
        end,
        effect = function(me: Object)
            if me.phase_init == 0 then
                local user = me.related1 or battle.player(me.alliance)
                if user then
                    dimming.hide_user(user)
                end
                navi_helpers.set_navi_anim(me, 7)
                -- ROM 0x080C87E0: spawns projectile on MegaMan/GutsMan's own panel (anim 0x31 winds up in hand).
                if field.valid(me.panel_x, me.panel_y) then
                    local proj = battle.spawn(GTSSHOOT_PROJ_KIND)
                    if proj then
                        proj.panel_x, proj.panel_y = me.panel_x, me.panel_y
                        proj.alliance, proj.flip = me.alliance, me.flip
                        proj.run_while_dimmed = true
                        proj:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    end
                end
                me.timer = 0
                me.phase_init = 4
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 97 then
                navi_helpers.end_navi(me)
            end
        end,
        leave = function(me: Object): boolean
            if me.phase_init == 0 then
                if me.visible then
                    navi_helpers.set_navi_anim(me, 3)
                end
                me.timer = 0
                me.phase_init = 4
            elseif me.timer == 5 then
                me.visible = false
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
            me.timer += 1
            return me.timer >= 20
        end,
    },
}

-- =============================================================================
-- 23. MomQuake (0x15D, `0x080FDFD4` -> AttackObj 0xAF `0x080ED1E0`):
--     Registers in owner obstacle slot (`0x080FE044`), undims after 30t, runs 480 non-dimmed
--     ticks dropping 19 falling `200 + bonus` breaking boulders (`10-35`, NO panel cracking,
--     SFX `0xD8` every 32t, `shake_camera(2, 25)` every 25t, SFX `0x95` on land)!
-- =============================================================================
local MOMQUAKE_BOULDER_KIND = new.kind {
    id = "pa/momquake-boulder",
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
            sp:load(SPR.boulder)
            sp.shadow = "ground"
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0xB0_0000)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local p = me.pos
            local nz = math.max(0, int.i32(p.z - 0x0C_0000))
            me.pos = Vec3.new(p.x, p.y, nz)
            if nz == 0 then
                if field.solid(me.panel_x, me.panel_y) then
                    hitbox.spawn(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0x10_0000,
                        region = regions.single,
                        hit_effect = sparks.breaking,
                        target = collision.hits_navis,
                        self_type = collision.breaking,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    battle.effect(me.pos, FX.ground_crack)
                    battle.play_sound(SFX.boulder_land)
                else
                    battle.effect(me.pos, FX.puff)
                end
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type QuakeState = { tick: number }

local MOMQUAKE_SPAWNER_KIND = new.kind {
    id = "pa/momquake-spawner",
    pool = "effect",
    state = { tick = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.hp, me.max_hp = 1, 1
            local s = me.state :: QuakeState
            s.tick = 0
            me:set_lifecycle("update")
        elseif l == "update" then
            if battle.over() or me.hp == 0 then
                obstacle.unregister(me)
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                return
            end
            local s = me.state :: QuakeState
            if s.tick % 32 == 0 then
                battle.play_sound(SFX.quake)
            end
            if s.tick % 25 == 0 then
                battle.shake_camera(2, 25)
                local rx, ry = navi_helpers.random_enemy_panel(me.alliance, false)
                if rx and ry then
                    local b = battle.spawn(MOMQUAKE_BOULDER_KIND)
                    if b then
                        b.panel_x, b.panel_y = rx, ry
                        b.alliance, b.flip = me.alliance, me.flip
                        b:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    end
                end
            end
            s.tick += 1
            if s.tick >= 480 then
                obstacle.unregister(me)
                me:set_lifecycle("destroy")
            end
        else
            me:destroy()
        end
    end,
}

local MOMQUAKE_KIND = new.kind {
    id = "pa/momquake-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "MomQuake",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local sp = battle.spawn(MOMQUAKE_SPAWNER_KIND)
                if sp then
                    sp.alliance, sp.flip = me.alliance, me.flip
                    sp:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    obstacle.register(sp, me.alliance, 1)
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
-- 24. PrixPowr (0x15E, `0x080FDF3C` -> `0x080D4BB0..0x080D4D24` -> AttackObj 0xAE `0x080ED04C`):
--     AntiNavi-checkable! Summons BowlMan (`08-0E`), checks `field.solid` after 38t fade-in,
--     winds up 62t (`12t` anim 3 + `50t`), then rolls 6x `300 + bonus` breaking bowling balls
--     (`10-44` anim 1, `shadow="with_sprite"`, `flip=alliance^1`, 5 px/t, SFX `0xE0`) 14t apart
--     across relative rows `{0, -1, +1, 0, -1, +1}` from `me.panel_y` (`0x080D4CF0`)!
-- =============================================================================
local PRIXPOWR_BALL_KIND = new.kind {
    id = "pa/prixpowr-ball",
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
            sp:load(SPR.bowl_ball)
            sp.shadow = "with_sprite" -- ROM 0x080ED08A: 0x08002DB8!
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.breaking, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.breaking)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                if c.hit_flags ~= 0 then
                    battle.effect(me.pos, FX.impact)
                end
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x05_0000), p.y, p.z) -- 5 px/t
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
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

type CountState = { hits: number }
-- ROM 0x080D4CF0: signed byte offsets `{0, -1, +1}` relative to `me.panel_y`, repeated twice.
local PRIX_ROW_OFFSETS: { number } = { 0, -1, 1, 0, -1, 1 }

local PRIXPOWR_APPEAR = navi_helpers.appear_alpha(SPR.bowlman, false)

local PRIXPOWR_KIND = new.kind {
    id = "pa/prixpowr-controller",
    pool = "effect",
    state = { hits = "u8" },
    update = navi_helpers.navi_phases {
        name = "PrixPowr",
        appear = function(me: Object): boolean
            local done = PRIXPOWR_APPEAR(me)
            if done and not field.solid(me.panel_x, me.panel_y) then
                navi_helpers.end_navi(me)
                return false
            end
            return done
        end,
        effect = function(me: Object)
            local s = me.state :: CountState
            if me.phase_init == 0 then
                navi_helpers.set_navi_anim(me, 3)
                me.timer = 0
                s.hits = 0
                me.phase_init = 4
            end
            if me.timer == 62 then
                navi_helpers.set_navi_anim(me, 5)
            end
            if me.timer >= 62 and (me.timer - 62) % 14 == 0 and s.hits < 6 then
                s.hits += 1
                local row = me.panel_y + PRIX_ROW_OFFSETS[s.hits]
                local sx = me.panel_x + me.facing
                battle.play_sound(SFX.bass_burst) -- ROM 0x080D4CCE: plays 0xE0 on each roll!
                if row >= 1 and row <= 3 and field.valid(sx, row) then
                    local b = battle.spawn(PRIXPOWR_BALL_KIND)
                    if b then
                        b.panel_x, b.panel_y = sx, row
                        b.alliance, b.flip = me.alliance, me.flip
                        b.run_while_dimmed = true
                        b:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    end
                end
            elseif me.timer == 62 + 6 * 14 then
                navi_helpers.set_navi_anim(me, 0)
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if s.hits >= 6 and me.timer >= 62 + 6 * 14 + 10 then
                navi_helpers.end_navi(me)
            end
        end,
        leave = navi_helpers.leave_alpha(24, 0),
    },
}


return {
    BODYGRD_CTRL = BODYGRD_CTRL,
    BIGHEART_KIND = BIGHEART_KIND,
    GTSSHOOT_KIND = GTSSHOOT_KIND,
    MOMQUAKE_KIND = MOMQUAKE_KIND,
    PRIXPOWR_KIND = PRIXPOWR_KIND,
}
