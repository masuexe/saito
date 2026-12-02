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
local statuses = require("../rules/status")

local GUTS_PUNCH_SPRITE = asset.sprite("guts-punch")
local GUTS_PUNCH_LOOK = attachment.look { sprite = GUTS_PUNCH_SPRITE, palette = 0 }
local HAMMER_LOOK = attachment.look { sprite = asset.sprite("hammer"), palette = 0 }
local SWORD_LOOK = attachment.look { sprite = asset.sprite("sword"), palette = 0 }
local DASH_LOOK = attachment.look { sprite = asset.sprite("boomer"), palette = 0 } -- A6BE `0c-1e` anim 0/1/2

local SLASH_FX = new.effect { sprite = asset.sprite("sword-slash"), anim = 0, palette = 0, steps = 15 }
local PUNCH_SOUND = asset.sound("mist-strike") -- A6BE 0x7F
local ROCKET_SOUND = asset.sound("claw") -- A6BE 0xBD
local CMD_CHIME_SOUND = asset.sound("cmd-chime") -- A6BE 0x117
local CRACK_SOUND = asset.sound("crack-shot") -- A6BE 0x7E
local HAMMER_EMPTY_SOUND = asset.sound("hammer-empty") -- A6BE 0xCD
local SWING_SOUND = asset.sound("sword-swing") -- A6BE 0x75
local DASH_WINDUP_SOUND = asset.sound("dash") -- A6BE 0xB4
local DASH_LAUNCH_SOUND = asset.sound("burst") -- A6BE 0x94

local SOLID_PANEL = 0x10
local OCCUPIED_PANEL = 0x3F880080
local WIND_ELEM = element.byte("null", { "wind" })
local RAW_BARE_JAB_ANIM = 0x39 -- A6BE `00-00` anim 0x39 (7t [END], [0x01] at step 5)

local function has_blocking_obstacle(px: number, py: number): boolean
    for _, obj in field.all_objects() do
        if obj.active and obj.panel_x == px and obj.panel_y == py and obstacle.present(obj) then
            return true
        end
    end
    return false
end

-- =============================================================================
-- 1. AirSwrd (0x02A): 3 invisible Wind Gusts (Atk #0x1E sub 0x80, 10 px/t) + wide slash
-- =============================================================================
type AirGustState = { picked_sand: boolean }

local AIR_GUST_KIND = new.kind {
    id = "punch/air-gust",
    pool = "attack",
    state = { picked_sand = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: AirGustState
            -- ROM 0x080D90A0 (`sub = 0x80` -> `bcs 0x080D90AC`): AirSwrd gusts are invisible (`z = 0`)!
            me.visible = false
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            s.picked_sand = false
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.pushing, collision.hits_navis, 0)
            me.collision:set_hit_effect(nil)
            -- ROM 0x080D911A -> 0x080D9206: initial Sand check on spawn panel.
            local cur_p = field.panel(me.panel_x, me.panel_y)
            if cur_p and cur_p.kind == "sand" then
                field.set_type(me.panel_x, me.panel_y, "normal")
                s.picked_sand = true
                me.element = 0
                me:setup_collision(collision.attack, collision.hits_navis, 0)
                me.collision:set_hit_effect(sparks.roll)
            end
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            local s = me.state :: AirGustState
            if battle.over() or (s.picked_sand and c.hit_flags ~= 0) then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                -- ROM 0x080D918E (`0x08000000` obstacle bit): stops when hitting an obstacle!
                if has_blocking_obstacle(me.panel_x, me.panel_y) then
                    c:set_region(nil)
                    me:set_lifecycle("destroy")
                    return
                end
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
            battle.play_sound(SWING_SOUND)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 8 then
            local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            local tx, ty = me.panel_x + me.facing, me.panel_y
            -- ROM 0x080D65CC[8]: Null+Sword wide slash, hit_mod = 0, sparks.shock (`0x02`), 1 single `0c-0c` anim 0!
            hitbox.spawn(me, {
                panel_x = tx,
                panel_y = ty,
                element = 0,
                z = int.i32(me.pos.z + 0x08_0000),
                region = regions.wide,
                hit_effect = sparks.shock,
                target = collision.hits_navis,
                self_type = collision.slash,
                damage = bit32.band(word, 0xFFFF),
                stamina = bit32.rshift(word, 16),
                hit_mod = 0,
            })
            local cx, cy = (40 * tx - 140) * 0x10000, (24 * ty - 20) * 0x10000
            battle.effect(Vec3.new(cx, cy, int.i32(me.pos.z + 0x08_0000)), SLASH_FX, bit32.bxor(me.alliance, me.flip), 0)
            -- Spawn 3 traveling Wind gust projectiles (rows y+1, y, y-1 per 0x080D672A..0x080D6750).
            for _, dy in { 1, 0, -1 } do
                local ry = ty + dy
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
        elseif s.timer == 22 then
            me:set_animation(anims.SWORD_RECOVER)
        elseif s.timer >= 29 then
            me.related1 = nil
            me.overlay = nil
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
            sprite.shadow = "ground"
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            s.last_x = me.panel_x
            if not me:create_collision() then
                me:free()
                return
            end
            local self_type = if s.breaking then collision.pushing_break else collision.pushing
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

local GUTS_KEYS: { { key: Key, bit: number } } = {
    { key = "a", bit = 0x001 },
    { key = "b", bit = 0x002 },
    { key = "select", bit = 0x004 },
    { key = "start", bit = 0x008 },
    { key = "right", bit = 0x010 },
    { key = "left", bit = 0x020 },
    { key = "up", bit = 0x040 },
    { key = "down", bit = 0x080 },
    { key = "r", bit = 0x100 },
    { key = "l", bit = 0x200 },
}

local function guts_held_word(me: Object): number
    local w = 0
    for _, k in GUTS_KEYS do
        if me:held(k.key) then
            w += k.bit
        end
    end
    return w
end

-- Exact ROM u16 sequences (`0x080B269C..0x080B26E6`): A=0x01, B=0x02, Right=0x10, Left=0x20, Up=0x40, Down=0x80.
local GUTS_SEQUENCES: { [number]: { [number]: { number } } } = {
    [0] = {
        [0] = { 0x81, 0x91, 0x11, 0 },
        [1] = { 0x03, 0x01, 0x03, 0x81, 0x21, 0x11, 0x03, 0 },
        [2] = { 0x21, 0x03, 0x81, 0x03, 0x81, 0x03, 0 },
    },
    [1] = {
        [0] = { 0x81, 0xA1, 0x21, 0 },
        [1] = { 0x03, 0x01, 0x03, 0x81, 0x11, 0x21, 0x03, 0 },
        [2] = { 0x11, 0x03, 0x81, 0x03, 0x81, 0x03, 0 },
    },
}

type GutsState = {
    timer: number,
    phase: number, -- 0=input/charge check, 1=base attack, 2=command attack
    cmd_step: number,
    shots_left: number,
    sub_stage: number,
}

type PunchPushState = { breaking: boolean }

local PUNCH_PUSH_HIT_KIND = new.kind {
    id = "punch/knockback-hit",
    pool = "attack",
    state = { breaking = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = false
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            if not me:create_collision() then
                me:free()
                return
            end
            local ps = me.state :: PunchPushState
            me:setup_collision(if ps.breaking then collision.pushing_break else collision.pushing, collision.hits_navis, 4)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            c:set_region(nil)
            me:set_lifecycle("destroy")
        else
            me:destroy()
        end
    end,
}

local function spawn_push_punch_hit(me: Object, dmg_val: number, breaking: boolean)
    local tx = me.panel_x + me.facing
    if not field.valid(tx, me.panel_y) then
        return
    end
    local h = battle.spawn(PUNCH_PUSH_HIT_KIND)
    if h then
        h.panel_x, h.panel_y = tx, me.panel_y
        h.alliance, h.flip = me.alliance, me.flip
        h.element = 0
        h:set_damage_word(int.u32(bit32.bor(dmg_val, bit32.lshift(me.hit_param, 16))))
        ;(h.state :: PunchPushState).breaking = breaking
    end
end

local function spawn_combo_hit(me: Object, dmg_val: number, is_finisher: boolean)
    if is_finisher then
        -- ROM 0x080B2AAA (`0x08020901`, `hit_mod = 4`): CollisionTable[0x08] 1-panel breaking knockback punch!
        spawn_push_punch_hit(me, dmg_val, true)
        return
    end
    local tx = me.panel_x + me.facing
    if not field.valid(tx, me.panel_y) then
        return
    end
    battle.hitbox(me, {
        panel_x = tx,
        panel_y = me.panel_y,
        element = 0,
        z = 0x18_0000,
        region = regions.single,
        hit_effect = sparks.heavy,
        target = collision.hits_navis,
        self_type = collision.breaking,
        damage = dmg_val,
        stamina = me.hit_param,
        hit_mod = 0,
        status = statuses.paralyze_90,
    })
end

local function make_guts_action(id: string, tier: number): Action
    -- tier 0 = GutPunch, 1 = GutStrgt, 2 = GutImpct
    return new.action {
        id = id,
        state = { timer = "u16", phase = "u8", cmd_step = "u8", shots_left = "u8", sub_stage = "u8" },
        update = function(me: Object, s: GutsState)
            if me.step_init == 0 then
                me:set_status("using_action", true)
                s.timer = 48
                s.phase = 0
                s.cmd_step = 0
                s.shots_left = 0
                s.sub_stage = 0
                me.step_init = 4
            end
            local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            local fin_dmg = bit32.band(word, 0xFFFF)

            if s.phase == 0 then
                -- ROM 0x080B2654..0x080B272A: polls up to 48 ticks while A is held;
                -- if A is not held (including Tick 0 tap), starts base punch immediately on the same tick!
                s.timer -= 1
                if s.timer > 0 then
                    local held = guts_held_word(me)
                    if bit32.btest(held, 0x001) then
                        local seq = (GUTS_SEQUENCES[me.alliance] or GUTS_SEQUENCES[0])[tier]
                        if held == seq[s.cmd_step + 1] then
                            s.cmd_step += 1
                        end
                        if seq[s.cmd_step + 1] == 0 then
                            battle.play_sound(CMD_CHIME_SOUND)
                            me:open_counter_window()
                            s.phase = 2
                            s.sub_stage = 0
                            s.timer = 0
                            me:set_animation(anims.PUNCH)
                            attachment.attach(me, GUTS_PUNCH_LOOK, "related", 0)
                            if tier == 2 then
                                battle.play_sound(PUNCH_SOUND)
                            else
                                s.shots_left = if tier == 1 then 3 else 1
                            end
                            return
                        end
                        return
                    end
                end
                -- Start base punch (`0x080B27FE` / `0x080B2892`).
                s.phase = 1
                s.timer = 0
                me:open_counter_window()
                me:set_animation(if tier == 1 then anims.PUNCH else anims.GUTPUNCH_BASE)
                attachment.attach(me, GUTS_PUNCH_LOOK, "related", 0)
                battle.play_sound(PUNCH_SOUND)
                return
            end

            if s.phase == 1 then
                s.timer += 1
                if s.timer == 5 then
                    local tx = me.panel_x + me.facing
                    if tier == 1 then
                        me.related1 = nil
                        spawn_fist(me, word, 8, 2, false)
                    elseif field.valid(tx, me.panel_y) then
                        spawn_push_punch_hit(me, fin_dmg, tier == 2)
                    end
                end
                local finish = if tier == 1 then 14 else 30
                if s.timer >= finish then
                    me.related1 = nil
                    me:exit_attack()
                end
            elseif tier == 0 or tier == 1 then
                -- ROM 0x080B272C..0x080B27FC: rocket punch(es) (`speed=16, panels=8, breaking=true`), 15t cadence, `0x25` 5t end.
                if s.sub_stage == 0 then
                    s.timer += 1
                    if s.timer >= 5 then
                        me.related1 = nil
                        spawn_fist(me, word, 16, 8, true)
                        s.shots_left -= 1
                        s.sub_stage = 1
                        s.timer = 15
                    end
                elseif s.sub_stage == 1 then
                    s.timer -= 1
                    if s.timer == 0 then
                        if s.shots_left > 0 then
                            spawn_fist(me, word, 16, 8, true)
                            s.shots_left -= 1
                            s.timer = 15
                        else
                            me:set_animation(anims.PANLOUT_END)
                            s.sub_stage = 2
                            s.timer = 5
                        end
                    end
                else
                    s.timer -= 1
                    if s.timer == 0 then
                        me.related1 = nil
                        me:exit_attack()
                    end
                end
            else
                -- ROM 0x080B28EE..0x080B2AD2: GutImpct 5-hit breaking combo (4x100 paralyze_90 + finisher)!
                local st = s.sub_stage
                if st == 0 then
                    s.timer += 1
                    if s.timer >= 5 then
                        spawn_combo_hit(me, 100, false)
                        s.sub_stage = 1
                        s.timer = 4
                    end
                elseif st == 1 then
                    s.timer -= 1
                    if s.timer == 0 then
                        me.related1 = nil
                        me:set_animation(RAW_BARE_JAB_ANIM)
                        battle.play_sound(PUNCH_SOUND)
                        s.sub_stage = 2
                        s.timer = 0
                    end
                elseif st == 2 then
                    s.timer += 1
                    if s.timer >= 5 then
                        spawn_combo_hit(me, 100, false)
                        s.sub_stage = 3
                        s.timer = 4
                    end
                elseif st == 3 then
                    s.timer -= 1
                    if s.timer == 0 then
                        me:set_animation(anims.SWORD_HOLD)
                        attachment.attach(me, SWORD_LOOK, "related", 1)
                        battle.play_sound(SWING_SOUND)
                        s.sub_stage = 4
                        s.timer = 0
                    end
                elseif st == 4 then
                    s.timer += 1
                    if s.timer >= 2 then
                        spawn_combo_hit(me, 100, false)
                        s.sub_stage = 5
                        s.timer = 8
                    end
                elseif st == 5 then
                    s.timer -= 1
                    if s.timer == 0 then
                        me.related1 = nil
                        me:set_animation(anims.PUNCH)
                        attachment.attach(me, GUTS_PUNCH_LOOK, "related", 0)
                        battle.play_sound(PUNCH_SOUND)
                        s.sub_stage = 6
                        s.timer = 0
                    end
                elseif st == 6 then
                    s.timer += 1
                    if s.timer >= 5 then
                        spawn_combo_hit(me, 100, false)
                        s.sub_stage = 7
                        s.timer = 4
                    end
                elseif st == 7 then
                    s.timer -= 1
                    if s.timer == 0 then
                        me.related1 = nil
                        me:set_animation(RAW_BARE_JAB_ANIM)
                        battle.play_sound(PUNCH_SOUND)
                        s.sub_stage = 8
                        s.timer = 0
                    end
                elseif st == 8 then
                    s.timer += 1
                    if s.timer >= 5 then
                        spawn_combo_hit(me, fin_dmg, true)
                        s.sub_stage = 9
                        s.timer = 32
                    end
                else
                    s.timer -= 1
                    if s.timer == 0 then
                        me.related1 = nil
                        me:exit_attack()
                    end
                end
            end
        end,
    }
end

-- =============================================================================
-- 3. DashAtk (0x035): 30t+7t windup -> intangible smooth 10 px/t dash -> 4t return!
-- =============================================================================
type DashHitState = { life: number }

local DASH_HITBOX_KIND = new.kind {
    id = "punch/dash-hitbox",
    pool = "attack",
    state = { life = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = false
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            local ds = me.state :: DashHitState
            ds.life -= 1
            if battle.over() or c.hit_flags ~= 0 or ds.life <= 0 then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            c:present()
        else
            me:destroy()
        end
    end,
}

type DashState = { timer: number, orig_x: number, stage: number }

local function dash_warp_back(me: Object, s: DashState)
    s.stage = 3
    s.timer = 0
    me.related1 = nil
    me:set_status("untouchable", false)
    me:unreserve_panel(s.orig_x, me.panel_y)
    me.panel_x = s.orig_x
    me:set_coordinates_from_panel()
    me:set_animation(anims.MOVE_ARRIVE)
    if me.has_collision then
        me.collision:set_region(regions.single)
        me:update_collision_panels()
    end
end

local function dash_strike_ahead(me: Object, s: DashState, life: number): boolean
    local nx = me.panel_x + me.facing
    if field.valid(nx, me.panel_y) then
        local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
        local hb = battle.spawn(DASH_HITBOX_KIND)
        if hb then
            hb.panel_x, hb.panel_y = nx, me.panel_y
            hb.alliance, hb.flip = me.alliance, me.flip
            hb.element = 0
            hb:set_damage_word(word)
            ;(hb.state :: DashHitState).life = life
        end
        -- ROM 0x080B30C6: checks `(panel_x + facing, panel_y)` for obstacle BEFORE moving onto it!
        if has_blocking_obstacle(nx, me.panel_y) then
            dash_warp_back(me, s)
            return true
        end
    end
    return false
end

local DASHATK_ACTION = new.action {
    id = "dashatk/action",
    state = { timer = "u16", orig_x = "u8", stage = "u8" },
    update = function(me: Object, s: DashState)
        if me.step_init == 0 then
            me:set_animation(anims.DASH_WINDUP)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, DASH_LOOK, "related", 0)
            battle.play_sound(DASH_WINDUP_SOUND)
            s.timer = 0
            s.orig_x = me.panel_x
            s.stage = 0 -- 0=windup(30t), 1=launch(7t), 2=dash, 3=return(4t)
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.stage == 0 then
            if s.timer >= 30 then
                s.stage = 1
                s.timer = 0
                me:set_animation(anims.DASH_LAUNCH)
                attachment.attach(me, DASH_LOOK, "related", 1)
            end
        elseif s.stage == 1 then
            if s.timer >= 7 then
                s.stage = 2
                s.timer = 0
                me:set_animation(anims.DASH_FLY)
                attachment.attach(me, DASH_LOOK, "related", 2)
                battle.play_sound(DASH_LAUNCH_SOUND)
                me:reserve_panel(s.orig_x, me.panel_y)
                me:set_status("untouchable", true)
                if me.has_collision then
                    me.collision:set_region(nil)
                end
                if dash_strike_ahead(me, s, 2) then
                    return
                end
            end
        elseif s.stage == 2 then
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x0A_0000), p.y, p.z)
            me:set_panel_from_coordinates()
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                dash_warp_back(me, s)
                return
            end
            if s.timer >= 2 and (s.timer - 2) % 4 == 0 then
                if dash_strike_ahead(me, s, 4) then
                    return
                end
            end
        else
            if s.timer >= 4 then
                me.related1 = nil
                me:set_status("untouchable", false)
                me:exit_attack()
            end
        end
    end,
}

-- =============================================================================
-- 4. Hammer (0x040): 37t total (`0x24` 32t strike tick 17 -> `0x25` 5t),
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
        if s.timer == 17 then
            local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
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
                    damage = bit32.band(word, 0xFFFF),
                    stamina = bit32.rshift(word, 16),
                    hit_mod = 3,
                })
            end
        elseif s.timer == 32 then
            me:set_animation(anims.PANLOUT_END)
            attachment.attach(me, HAMMER_LOOK, "related", 1)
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
    lockout = 8,
    flags = { "has_damage", "standard_library", "library" },
}

local airswrd: Chip = {
    action = AIRSWRD_ACTION,
    codes = { "C", "E", "H", "J", "R", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 2,
    mb = 30,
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
