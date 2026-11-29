--!strict
-- EXE3 Punch, Hammer, Dash & AirSwrd chips (ROM-verified against A6BE `bn3.gba`):
--   - AirSwrd  (0x02A): Fam 8 sub 8 (`0x080B16CE`) -> wide Null+Sword slash (`hit_mod=0`, SFX `0x75`)
--                       + 3 traveling Wind gust projectiles (Atk #0x1E, `10-0f`, 10 px/t) pushing targets
--                       to back col, stripping Barriers/Auras, and clearing Sand panels!
--   - GutPunch (0x02F): Fam 26 sub 0 (`0x080B25F2`) -> base 1-panel non-breaking knockback (`hit_mod=4`, SFX `0x7F`);
--                       Hold-A [Down+Fwd] command chime (`0x117`) -> full-row breaking rocket fist (Atk #0x1A, SFX `0xBD`).
--   - GutStrgt (0x030): Fam 26 sub 1 -> base flying fist Atk #0x1A (`0c-12` anim 1, 8 px/t, 2 panels, `hit_mod=4`);
--                       Hold-A [Down+B] command -> 3 full-row breaking rocket fists 15t apart!
--   - GutImpct (0x031): Fam 26 sub 2 -> base 1-panel non-breaking knockback (`hit_mod=4`, NO crack, 1-panel push);
--                       Hold-A [Back+B] command -> 5-hit breaking combo (4x100 + 160 = 560 dmg)!
--   - DashAtk  (0x035): Fam 33 sub 0 (`0x080B2F62`) -> 30t+7t windup (`0x28`->`0x29`, `0c-1e`, SFX `0xB4`),
--                       intangible smooth 10 px/t dash (`0x2A`, SFX `0x94`), stops on obstacle, warps back (`0x0A`)!
--   - Hammer   (0x040): Fam 34 sub 0 (`0x080B31BA`) -> 37t total (`0x24`->`0x25`, strike tick 16, `0c-13` anim 0->1),
--                       `collision.breaking` `hit_mod=3` (NO panel crack, NO forced obstacle deletion), SFX `0x7E`/`0xCD`.

local anims = require("../lib/anims")
local attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local element = require("@exelib/element")
local hitbox = require("../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")

local GUTS_PUNCH_SPRITE = asset.sprite("guts-punch")
local GUTS_PUNCH_LOOK = attachment.look { sprite = GUTS_PUNCH_SPRITE, palette = 0 }
local HAMMER_LOOK = attachment.look { sprite = asset.sprite("hammer"), palette = 0 }
local SWORD_LOOK = attachment.look { sprite = asset.sprite("sword"), palette = 0 }
local DASH_LOOK = attachment.look { sprite = asset.sprite("boomer"), palette = 0 } -- A6BE `0c-1e` anim 0/1/2
local AIR_GUST_SPRITE = asset.sprite("air-gust") -- A6BE `10-0f`

local SLASH_FX = new.effect { sprite = asset.sprite("sword-slash"), anim = 0, palette = 0, steps = 12 }
local PUNCH_SOUND = asset.sound("mist-strike") -- A6BE 0x7F
local ROCKET_SOUND = asset.sound("claw") -- A6BE 0xBD
local CMD_CHIME_SOUND = asset.sound("cmd-chime") -- A6BE 0x117
local CRACK_SOUND = asset.sound("crack-shot") -- A6BE 0x7E
local HAMMER_EMPTY_SOUND = asset.sound("hammer-empty") -- A6BE 0xCD
local SWING_SOUND = asset.sound("sword-swing") -- A6BE 0x75
local DASH_WINDUP_SOUND = asset.sound("dash") -- A6BE 0xB4
local DASH_LAUNCH_SOUND = asset.sound("burst") -- A6BE 0x94
local HEAVY_SOUND = asset.sound("obstacle-throw") -- A6BE 0x134

local SOLID_PANEL = 0x10
local OCCUPIED_PANEL = 0x0F880080
local WIND_ELEM = element.byte("null", { "wind" })

local function push_target_at(attacker: Object, tx: number, ty: number, to_back: boolean, launch_obstacles: boolean, damage: number)
    local opp_side = bit32.bxor(attacker.alliance, 1)
    for _, opp in battle.alive_actors(opp_side) do
        if opp.panel_x == tx and opp.panel_y == ty and not opp:status("dead") and not opp:status("super_armor") then
            local steps = if to_back then 6 else 1
            for _ = 1, steps do
                local nx = opp.panel_x + attacker.facing
                if field.valid(nx, ty) then
                    local p = field.panel(nx, ty)
                    if p and p.alliance == opp.alliance and field.check(nx, ty, SOLID_PANEL, OCCUPIED_PANEL) and opp:can_move() then
                        opp.panel_x = nx
                        opp:set_coordinates_from_panel()
                        opp:update_collision_panels()
                    else
                        break
                    end
                else
                    break
                end
            end
        end
    end
    if launch_obstacles then
        for _, obj in field.all_objects() do
            if obj.active and obj.panel_x == tx and obj.panel_y == ty and obstacle.present(obj) then
                local land_x = math.clamp(tx + attacker.facing * 3, 1, 6)
                obstacle.throw(obj, attacker.alliance, land_x, ty, 4, damage)
                battle.play_sound(HEAVY_SOUND)
            end
        end
    end
end

-- =============================================================================
-- 1. AirSwrd (0x02A): 3 traveling Wind Gusts (Atk #0x1E, 10 px/t) + wide slash
-- =============================================================================
local AIR_GUST_KIND = new.kind {
    id = "punch/air-gust",
    pool = "attack",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(AIR_GUST_SPRITE)
            sprite.shadow = "hidden"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.wind_strip, collision.hits_navis, 0)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            -- Clear Sand panels to Normal as the wind gust crosses (`0x080D9206`).
            local cur_p = field.panel(me.panel_x, me.panel_y)
            if cur_p and cur_p.kind == "sand" then
                field.set_type(me.panel_x, me.panel_y, "normal")
            end
            if c.hit_flags ~= 0 then
                push_target_at(me, me.panel_x, me.panel_y, true, false, 0)
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x0A_0000), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type AirSwrdState = { timer: number }

local AIRSWRD_ACTION = new.action {
    id = "airswrd/action",
    state = { timer = "u16" },
    update = function(me: Object, s: AirSwrdState)
        if me.step_init == 0 then
            me:set_animation(anims.SWORD_SWING)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, SWORD_LOOK, "related", 0)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 7 then
            local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            local tx = me.panel_x + me.facing
            if field.valid(tx, me.panel_y) then
                -- ROM 0x080D65CC[8]: Null+Sword wide slash, hit_mod = 0, SFX 0x75 only!
                hitbox.spawn(me, {
                    panel_x = tx,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x08_0000,
                    region = regions.wide,
                    hit_effect = sparks.plain,
                    target = collision.hits_navis,
                    self_type = collision.slash,
                    damage = damage,
                    hit_mod = 0,
                })
                battle.region_effects(tx, me.panel_y, regions.wide, me.alliance, SLASH_FX, 0x08_0000)
                battle.play_sound(SWING_SOUND)
                -- Spawn 3 traveling Wind gust projectiles (rows y-1, y, y+1).
                for _, dy in { -1, 0, 1 } do
                    local ry = me.panel_y + dy
                    if field.valid(tx, ry) then
                        local g = battle.spawn(AIR_GUST_KIND)
                        if g then
                            g.panel_x, g.panel_y = tx, ry
                            g.alliance, g.flip = me.alliance, me.flip
                            g.element = WIND_ELEM
                            g:set_damage_word(0)
                        end
                    end
                end
            end
        elseif s.timer == 22 then
            me:set_animation(anims.SWORD_RECOVER)
            me.related1 = nil
        elseif s.timer >= 29 then
            me.related1 = nil
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 2. GutPunch / GutStrgt / GutImpct: Base attacks + Hold-A Command Inputs!
-- =============================================================================
type FistState = {
    speed_px: number,
    panels_left: number,
    last_x: number,
    breaking: boolean,
}

local GUTS_FIST_KIND = new.kind {
    id = "punch/guts-fist",
    pool = "attack",
    state = { speed_px = "u8", panels_left = "u8", last_x = "u8", breaking = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: FistState
            me.visible = true
            local sprite = me.sprite
            sprite:load(GUTS_PUNCH_SPRITE)
            sprite.shadow = "hidden"
            sprite:set_flip(bit32.bxor(me.alliance, me.flip))
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            s.last_x = me.panel_x
            if not me:create_collision() then
                me:free()
                return
            end
            local self_type = if s.breaking then collision.breaking else collision.attack
            me:setup_collision(self_type, collision.hits_navis, 4)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(ROCKET_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            local s = me.state :: FistState
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                push_target_at(me, me.panel_x, me.panel_y, false, true, me.damage)
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * s.speed_px * 0x01_0000), p.y, p.z)
            me:set_panel_from_coordinates()
            if me.panel_x ~= s.last_x then
                s.last_x = me.panel_x
                if s.panels_left <= 1 then
                    c:set_region(nil)
                    me:set_lifecycle("destroy")
                    return
                end
                s.panels_left -= 1
            end
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function spawn_fist(me: Object, damage: number, speed_px: number, panels: number, breaking: boolean)
    local tx = me.panel_x + me.facing
    if not field.valid(tx, me.panel_y) then
        return
    end
    local f = battle.spawn(GUTS_FIST_KIND)
    if not f then
        return
    end
    f.panel_x, f.panel_y = tx, me.panel_y
    f.alliance, f.flip = me.alliance, me.flip
    f.element = 0
    f:set_damage_word(damage)
    local fs = f.state :: FistState
    fs.speed_px = speed_px
    fs.panels_left = panels
    fs.breaking = breaking
end

type GutsState = {
    timer: number,
    phase: number, -- 0=input/charge check, 1=base attack, 2=command attack
    cmd_step: number,
    shots_left: number,
}

local function make_guts_action(id: string, tier: number): Action
    -- tier 0 = GutPunch, 1 = GutStrgt, 2 = GutImpct
    return new.action {
        id = id,
        state = { timer = "u16", phase = "u8", cmd_step = "u8", shots_left = "u8" },
        update = function(me: Object, s: GutsState)
            local fwd_key = if me.alliance == 0 then "right" else "left"
            local back_key = if me.alliance == 0 then "left" else "right"
            if me.step_init == 0 then
                me:set_animation(if tier == 1 then anims.PUNCH else anims.GUTPUNCH_BASE)
                me:open_counter_window()
                me:set_status("using_action", true)
                attachment.attach(me, GUTS_PUNCH_LOOK, "related", 0)
                s.timer = 0
                s.phase = 0
                s.cmd_step = 0
                s.shots_left = 0
                me.step_init = 4
                return
            end
            local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            if s.phase == 0 then
                -- Poll Hold-A command inputs up to 48 ticks (releases immediately into base attack if A released!).
                if me:held("a") and s.timer < 48 then
                    if tier == 0 then
                        -- GutPunch command: Down -> Fwd (rocket punch)
                        if s.cmd_step == 0 and me:held("down") then
                            s.cmd_step = 1
                        elseif s.cmd_step == 1 and me:held(fwd_key) then
                            s.phase = 2
                            s.timer = 0
                            s.shots_left = 1
                            battle.play_sound(CMD_CHIME_SOUND)
                            me:set_animation(anims.PUNCH)
                            return
                        end
                    elseif tier == 1 then
                        -- GutStrgt command: Down -> Back -> Fwd or B + Down (3x rocket punches)
                        if s.cmd_step == 0 and me:held("down") then
                            s.cmd_step = 1
                        elseif s.cmd_step == 1 and (me:held(back_key) or me:held("b")) then
                            s.cmd_step = 2
                        elseif s.cmd_step == 2 and me:held(fwd_key) then
                            s.phase = 2
                            s.timer = 0
                            s.shots_left = 3
                            battle.play_sound(CMD_CHIME_SOUND)
                            me:set_animation(anims.PUNCH)
                            return
                        end
                    else
                        -- GutImpct command: Back -> Down -> B (5-hit 560-dmg breaking combo!)
                        if s.cmd_step == 0 and me:held(back_key) then
                            s.cmd_step = 1
                        elseif s.cmd_step == 1 and me:held("down") then
                            s.cmd_step = 2
                        elseif s.cmd_step == 2 and me:held("b") then
                            s.phase = 2
                            s.timer = 0
                            s.shots_left = 5
                            battle.play_sound(CMD_CHIME_SOUND)
                            me:set_animation(anims.PUNCH)
                            return
                        end
                    end
                    s.timer += 1
                    return
                end
                -- A released or 48t elapsed without command -> execute base attack!
                s.phase = 1
                s.timer = 0
            end

            if s.phase == 1 then
                -- Base attacks: GutPunch/GutImpct = 1-panel non-breaking knockback (`hit_mod=4`, SFX `0x7F`);
                -- GutStrgt = flying fist Atk #0x1A (`0c-12` anim 1, 8 px/t, 2 panels, `hit_mod=4`).
                if s.timer == 4 then
                    battle.play_sound(PUNCH_SOUND)
                    local tx = me.panel_x + me.facing
                    if tier == 1 then
                        spawn_fist(me, damage, 8, 2, false)
                    elseif field.valid(tx, me.panel_y) then
                        battle.hitbox(me, {
                            panel_x = tx,
                            panel_y = me.panel_y,
                            element = 0,
                            z = 0x18_0000,
                            region = regions.single,
                            hit_effect = sparks.heavy,
                            target = collision.hits_navis,
                            self_type = collision.attack,
                            damage = damage,
                            hit_mod = 4,
                        })
                        push_target_at(me, tx, me.panel_y, false, true, damage)
                    end
                end
                s.timer += 1
                local finish = if tier == 1 then 14 else 30
                if s.timer >= finish then
                    me.related1 = nil
                    me:exit_attack()
                end
            else
                -- Command attacks!
                if tier == 0 or tier == 1 then
                    -- Rocket punch(es): 1 for GutPunch, 3 (15t apart) for GutStrgt.
                    if s.shots_left > 0 and s.timer % 15 == 4 then
                        s.shots_left -= 1
                        me:set_animation(anims.PUNCH)
                        battle.play_sound(PUNCH_SOUND)
                        spawn_fist(me, damage, 16, 6, true)
                    end
                    s.timer += 1
                    if s.shots_left == 0 and s.timer >= (if tier == 1 then 48 else 22) then
                        me.related1 = nil
                        me:exit_attack()
                    end
                else
                    -- GutImpct 5-hit breaking combo: 4x100 breaking (hit_mod=1) + 160 finisher (hit_mod=4)!
                    local tx = me.panel_x + me.facing
                    if s.shots_left > 0 and s.timer % 8 == 4 then
                        s.shots_left -= 1
                        local is_last = s.shots_left == 0
                        local hit_dmg = if is_last then 160 else 100
                        me:set_animation(if s.shots_left == 2 then anims.SWORD_HOLD else anims.PUNCH)
                        battle.play_sound(if s.shots_left == 2 then SWING_SOUND else PUNCH_SOUND)
                        if field.valid(tx, me.panel_y) then
                            battle.hitbox(me, {
                                panel_x = tx,
                                panel_y = me.panel_y,
                                element = 0,
                                z = 0x18_0000,
                                region = regions.single,
                                hit_effect = sparks.heavy,
                                target = collision.hits_navis,
                                self_type = collision.breaking,
                                damage = hit_dmg,
                                hit_mod = if is_last then 4 else 1,
                            })
                            if is_last then
                                push_target_at(me, tx, me.panel_y, false, true, hit_dmg)
                            end
                        end
                    end
                    s.timer += 1
                    if s.shots_left == 0 and s.timer >= 56 then
                        me.related1 = nil
                        me:exit_attack()
                    end
                end
            end
        end,
    }
end

-- =============================================================================
-- 3. DashAtk (0x035): 30t+7t windup -> intangible smooth 10 px/t dash -> return!
-- =============================================================================
type DashState = { timer: number, orig_x: number, last_x: number, stage: number }

local DASHATK_ACTION = new.action {
    id = "dashatk/action",
    state = { timer = "u16", orig_x = "u8", last_x = "u8", stage = "u8" },
    update = function(me: Object, s: DashState)
        if me.step_init == 0 then
            me:set_animation(anims.DASH_WINDUP)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, DASH_LOOK, "related", 0)
            battle.play_sound(DASH_WINDUP_SOUND)
            s.timer = 0
            s.orig_x = me.panel_x
            s.last_x = me.panel_x
            s.stage = 0 -- 0=windup(30t), 1=launch(7t), 2=dash, 3=return(8t)
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.stage == 0 then
            if s.timer >= 30 then
                s.stage = 1
                s.timer = 0
                me:set_animation(anims.DASH_LAUNCH)
                if me.related1 then
                    me.related1.anim = 1
                end
            end
        elseif s.stage == 1 then
            if s.timer >= 7 then
                s.stage = 2
                s.timer = 0
                me:set_animation(anims.DASH_FLY)
                if me.related1 then
                    me.related1.anim = 2
                end
                battle.play_sound(DASH_LAUNCH_SOUND)
                -- ROM 0x080B3046: intangible during dash flight!
                if me.has_collision then
                    me.collision:set_region(nil)
                end
            end
        elseif s.stage == 2 then
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x0A_0000), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                s.stage = 3
                s.timer = 0
                me.related1 = nil
                me.panel_x = s.orig_x
                me:set_coordinates_from_panel()
                me:set_animation(anims.MOVE_ARRIVE)
                if me.has_collision then
                    me.collision:set_region(regions.single)
                    me:update_collision_panels()
                end
                return
            end
            if me.panel_x ~= s.last_x then
                s.last_x = me.panel_x
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                battle.hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.heavy,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = damage,
                    hit_mod = 3,
                })
                -- ROM 0x080B30C6: abort early if hitting a blocking obstacle!
                for _, obj in field.all_objects() do
                    if obj.active and obj.panel_x == me.panel_x and obj.panel_y == me.panel_y and obstacle.present(obj) then
                        s.stage = 3
                        s.timer = 0
                        me.related1 = nil
                        me.panel_x = s.orig_x
                        me:set_coordinates_from_panel()
                        me:set_animation(anims.MOVE_ARRIVE)
                        if me.has_collision then
                            me.collision:set_region(regions.single)
                            me:update_collision_panels()
                        end
                        return
                    end
                end
            end
        else
            if s.timer >= 8 then
                me.related1 = nil
                me:exit_attack()
            end
        end
    end,
}

-- =============================================================================
-- 4. Hammer (0x040): 37t total (`0x24` 32t strike tick 16 -> `0x25` 5t),
--    `collision.breaking` `hit_mod=3` (NO panel crack, NO forced obstacle delete).
-- =============================================================================
type HammerState = { timer: number }

local HAMMER_ACTION = new.action {
    id = "hammer/action",
    state = { timer = "u16" },
    update = function(me: Object, s: HammerState)
        if me.step_init == 0 then
            me:set_animation(anims.HAMMER)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, HAMMER_LOOK, "related", 0)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 16 then
            local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            local tx = me.panel_x + me.facing
            if field.valid(tx, me.panel_y) then
                local occupied = not field.check(tx, me.panel_y, 0, OCCUPIED_PANEL)
                battle.play_sound(if occupied then CRACK_SOUND else HAMMER_EMPTY_SOUND)
                battle.hitbox(me, {
                    panel_x = tx,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.heavy,
                    target = collision.hits_navis,
                    self_type = collision.breaking,
                    damage = damage,
                    hit_mod = 3,
                })
            end
        elseif s.timer == 32 then
            me:set_animation(anims.PANLOUT_END)
            if me.related1 then
                me.related1.anim = 1
            end
        elseif s.timer >= 37 then
            me.related1 = nil
            me:exit_attack()
        end
    end,
}

local gutpunch: Chip = {
    action = make_guts_action("gutpunch/action", 0),
    codes = { "B", "C", "D", "E", "F" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 0,
    mb = 14,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local gutstrgt: Chip = {
    action = make_guts_action("gutstrgt/action", 1),
    codes = { "O", "P", "Q", "R", "S" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 1,
    mb = 30,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local gutimpct: Chip = {
    action = make_guts_action("gutimpct/action", 2),
    codes = { "G", "H", "I", "J", "K" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 2,
    mb = 50,
    damage = 160,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local hammer: Chip = {
    action = HAMMER_ACTION,
    codes = { "B", "G", "L", "P", "T", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 1,
    mb = 16,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local dashatk: Chip = {
    action = DASHATK_ACTION,
    codes = { "C", "D", "G", "J", "Z", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 11,
    damage = 90,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local airswrd: Chip = {
    action = AIRSWRD_ACTION,
    codes = { "D", "E", "N", "P", "R", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 1,
    mb = 15,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

return {
    gutpunch = gutpunch,
    gutstrgt = gutstrgt,
    gutimpct = gutimpct,
    hammer = hammer,
    dashatk = dashatk,
    airswrd = airswrd,
}
