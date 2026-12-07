--!strict
-- EXE2 Punches, Fists, Dash, Hammers, and Lance (9 chips, verified against AE2E `bn2.gba`):
--   gutpunch, coldpnch, brnzfist, silvfist, goldfist,
--   dashatk, hammer, zeushamr, lance.

local anims = require("../lib/anims")
local attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local hitbox = require("../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")

local BOXING_GLOVE_SPRITE = asset.sprite("ratton-arm") -- AE2E `ChipAct18` (`0x08087354`) & `Atk8D`: `"0c-13"`
local HAMMER_SPRITE = asset.sprite("guts-punch") -- AE2E `ChipAct20` (`0x080875C4`): `"0c-14"`
local ZEUS_HAMMER_SPRITE = asset.sprite("zeus-hammer") -- AE2E `ChipAct41` (`0x0808836E`): `"0c-1e"`
local DASH_AURA_SPRITE = asset.sprite("dash-aura") -- AE2E `ChipAct29` (`0x08087B60`): `"0c-16"`
local LANCE_SPRITE = asset.sprite("lance") -- AE2E `Atk77` (`0x080B5788`): `"0c-31"`

local GUTS_GLOVE_LOOK = attachment.look { sprite = BOXING_GLOVE_SPRITE, palette = 0 }
local COLD_GLOVE_LOOK = attachment.look { sprite = BOXING_GLOVE_SPRITE, palette = 1 }
local BRNZ_GLOVE_LOOK = attachment.look { sprite = BOXING_GLOVE_SPRITE, palette = 2 }
local SILV_GLOVE_LOOK = attachment.look { sprite = BOXING_GLOVE_SPRITE, palette = 3 }
local GOLD_GLOVE_LOOK = attachment.look { sprite = BOXING_GLOVE_SPRITE, palette = 4 }
local HAMMER_LOOK = attachment.look { sprite = HAMMER_SPRITE, palette = 0 }
local ZEUS_HAMMER_LOOK = attachment.look { sprite = ZEUS_HAMMER_SPRITE, palette = 0 }
local DASH_AURA_LOOK = attachment.look { sprite = DASH_AURA_SPRITE, palette = 0 }

local CANNON_SPARK_FX = new.effect { sprite = asset.sprite("cannon-spark"), anim = 0, palette = 0, steps = 26 }

local PUNCH_SOUND = asset.sound("charge-shot") -- SFX `0x7F`
local CMD_CHIME_SOUND = asset.sound("custom-ok") -- AE2E `0x08088B38`: SFX `0x6D`
local DASH_CHARGE_SOUND = asset.sound("dash-charge") -- SFX `0xB4`
local BURST_SOUND = asset.sound("burst") -- SFX `0x94`
local PRISM_LAND_SOUND = asset.sound("prism-land") -- SFX `0x7E`
local HAMMER_WHIFF_SOUND = asset.sound("hammer-whiff") -- SFX `0xCD`
local SWING_SOUND = asset.sound("sword-swing") -- SFX `0x75`

local SOLID_PANEL = 0x10
local OCCUPIED_PANEL = 0x3F880080

local function has_blocking_obstacle(px: number, py: number): boolean
    for _, obj in field.all_objects() do
        if obj.active and obj.panel_x == px and obj.panel_y == py and obstacle.present(obj) then
            return true
        end
    end
    return false
end

local function has_target_on_panel(px: number, py: number): boolean
    if has_blocking_obstacle(px, py) then
        return true
    end
    for s = 0, 1 do
        for _, a in battle.alive_actors(s) do
            if a.panel_x == px and a.panel_y == py and not a:status("dead") then
                return true
            end
        end
    end
    return false
end

local function push_actor_at(tx: number, ty: number, step_dx: number, opp_side: number)
    for _, opp in battle.alive_actors(opp_side) do
        if opp.panel_x == tx and opp.panel_y == ty and not opp:status("dead") then
            local nx = opp.panel_x + step_dx
            if field.valid(nx, ty) then
                local p = field.panel(nx, ty)
                if p and p.alliance == opp.alliance and field.check(nx, ty, SOLID_PANEL, OCCUPIED_PANEL) and opp:can_move() then
                    opp.panel_x = nx
                    opp.future_panel_x, opp.future_panel_y = nx, ty
                    opp:set_coordinates_from_panel()
                end
            end
        end
    end
end

-- =============================================================================
-- 1. GutPunch (`Chip 45`, non-Break) & ColdPnch (`Chip 46`, Break):
--    AE2E `ChipAct18` (`0x080872FE`): NO command input! `1x1` melee punch (`hit_mod = 4` push).
-- =============================================================================
type TimerState = { timer: number }

local function make_punch_action(id: string, element: number, look: AttachmentLook, is_break: boolean): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: TimerState)
            if me.step_init == 0 then
                me:open_counter_window()
                me:set_status("using_action", true)
                me:set_animation(anims.GUTPUNCH_BASE)
                attachment.attach(me, look, "related", 0)
                battle.play_sound(PUNCH_SOUND)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 5 then
                local tx = me.panel_x + me.facing
                if field.valid(tx, me.panel_y) then
                    local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                    hitbox.spawn(me, {
                        panel_x = tx,
                        panel_y = me.panel_y,
                        element = element,
                        z = 0x18_0000,
                        region = regions.single,
                        hit_effect = if element == 2 then sparks.aqua else sparks.heavy,
                        target = collision.hits_navis,
                        self_type = if is_break then collision.pushing_break else collision.pushing,
                        damage = bit32.band(word, 0xFFFF),
                        stamina = bit32.rshift(word, 16),
                        hit_mod = 4,
                    })
                    push_actor_at(tx, me.panel_y, me.facing, bit32.bxor(me.alliance, 1))
                end
            elseif s.timer >= 30 then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 2. BrnzFist / SilvFist / GoldFist (Chips 118..120, AE2E `ChipAct50` `0x08088A5C` & `Atk8D` `0x080B848C`):
--    - Base melee (no command): `1x1` single-panel Break + knockback punch (`hit_mod = 4`, SFX `0x7F`)!
--    - 48f Hold-A Command Input (Side-1 mirrors Left `0x20` <-> Right `0x10`):
--      * BrnzFist: `Down+A, Down+Fwd+A, Fwd+A` -> 1 Rocket Fist down `me.panel_y`
--      * SilvFist: `Fwd+A, Back+A, Down+A, Fwd+A` -> 3 Rocket Fists (`10`f apart) down `y = 3, 2, 1`
--      * GoldFist: `A+B, Down+A, Down+Fwd+A, Fwd+A, A+B` -> 9 Rocket Fists (`10`f apart, 3 sweeps `y = 3, 2, 1`)
-- =============================================================================
type RocketFistState = { rocket_pal: number }

local ROCKET_FIST_KIND = new.kind {
    id = "punch/rocket-fist",
    pool = "attack",
    state = { rocket_pal = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: RocketFistState
            me.visible = true
            local sprite = me.sprite
            sprite:load(BOXING_GLOVE_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = s.rocket_pal
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 2, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x14_0000)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.pushing_break, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.breaking)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(PUNCH_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x10_0000), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                battle.effect(p, CANNON_SPARK_FX)
                c:set_region(nil)
                me.visible = false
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

local FIST_KEYS: { { key: Key, bit: number } } = {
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

local function fist_held_word(me: Object): number
    local w = 0
    for _, k in FIST_KEYS do
        if me:held(k.key) then
            w += k.bit
        end
    end
    return w
end

local FIST_SEQS: { [number]: { [number]: { number } } } = {
    [1] = {
        [0] = { 0x81, 0x91, 0x11, 0 },
        [1] = { 0x81, 0xA1, 0x21, 0 },
    },
    [2] = {
        [0] = { 0x11, 0x21, 0x81, 0x11, 0 },
        [1] = { 0x21, 0x11, 0x81, 0x21, 0 },
    },
    [3] = {
        [0] = { 0x03, 0x81, 0x91, 0x11, 0x03, 0 },
        [1] = { 0x03, 0x81, 0xA1, 0x21, 0x03, 0 },
    },
}

type FistActState = {
    timer: number,
    phase: number,
    cmd_step: number,
    fired: number,
}

local function make_fist_action(id: string, tier: number, glove_look: AttachmentLook): Action
    local total_rockets = if tier == 1 then 1 elseif tier == 2 then 3 else 9
    return new.action {
        id = id,
        state = { timer = "u16", phase = "u8", cmd_step = "u8", fired = "u8" },
        update = function(me: Object, s: FistActState)
            if me.step_init == 0 then
                me:set_status("using_action", true)
                s.timer = 48
                s.phase = 0
                s.cmd_step = 0
                s.fired = 0
                me.step_init = 4
            end
            local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            if s.phase == 0 then
                s.timer -= 1
                if s.timer > 0 then
                    local held = fist_held_word(me)
                    if bit32.btest(held, 0x001) then
                        local seq = FIST_SEQS[tier][me.flip] or FIST_SEQS[tier][0]
                        local want = seq[s.cmd_step + 1]
                        if want == 0 then
                            battle.play_sound(CMD_CHIME_SOUND)
                            me:open_counter_window()
                            s.phase = 2
                            s.timer = 0
                            s.fired = 0
                            me:set_animation(anims.PUNCH_COMBO)
                            return
                        end
                        if held == want then
                            s.cmd_step += 1
                        end
                        return
                    end
                end
                -- Fallback base melee (`ChipAct18` `sub=2..4`): `1x1` Break + 1-panel knockback!
                s.phase = 1
                s.timer = 0
                me:open_counter_window()
                me:set_animation(anims.GUTPUNCH_BASE)
                attachment.attach(me, glove_look, "related", 0)
                battle.play_sound(PUNCH_SOUND)
                return
            end

            s.timer += 1
            if s.phase == 1 then
                if s.timer == 5 then
                    local tx = me.panel_x + me.facing
                    if field.valid(tx, me.panel_y) then
                        hitbox.spawn(me, {
                            panel_x = tx,
                            panel_y = me.panel_y,
                            element = 0,
                            z = 0x18_0000,
                            region = regions.single,
                            hit_effect = sparks.breaking,
                            target = collision.hits_navis,
                            self_type = collision.pushing_break,
                            damage = bit32.band(word, 0xFFFF),
                            stamina = bit32.rshift(word, 16),
                            hit_mod = 4,
                        })
                        push_actor_at(tx, me.panel_y, me.facing, bit32.bxor(me.alliance, 1))
                    end
                elseif s.timer >= 30 then
                    me.related1 = nil
                    me:exit_attack()
                end
            else
                if s.fired < total_rockets and (s.timer == 1 or (s.timer > 1 and (s.timer - 1) % 10 == 0)) then
                    local idx = s.fired
                    s.fired += 1
                    local row_y = if tier == 1 then me.panel_y else (3 - (idx % 3))
                    local tx = me.panel_x + me.facing
                    if field.valid(tx, row_y) then
                        local f = battle.spawn(ROCKET_FIST_KIND)
                        if f then
                            f.panel_x, f.panel_y = tx, row_y
                            f.alliance, f.flip = me.alliance, me.flip
                            f.element = 0
                            f:set_damage_word(word)
                            ;(f.state :: RocketFistState).rocket_pal = tier - 1
                        end
                    end
                end
                if s.fired >= total_rockets and s.timer >= (total_rockets - 1) * 10 + 18 then
                    me.related1 = nil
                    me:exit_attack()
                end
            end
        end,
    }
end

-- =============================================================================
-- 3. DashAtk (Chip 50, AE2E `ChipAct29` `0x08087B08`):
--    `30`f charge (`0c-16` anim 0, SFX `0xB4`) -> `10 px/f` airborne dash (`0c-16` anim 2, SFX `0x94`)
--    piercing through all Navis/viruses, stopping early ONLY on solid obstacles (`lockout = 8`)!
-- =============================================================================
type DashState = { timer: number, orig_x: number, stage: number, last_hit_x: number }

local function dash_warp_back(me: Object, s: DashState)
    s.stage = 2
    s.timer = 0
    me.related1 = nil
    me:unreserve_panel(s.orig_x, me.panel_y)
    me.panel_x = s.orig_x
    me:set_coordinates_from_panel()
    me:set_animation(anims.MOVE_ARRIVE)
    if me.has_collision then
        me.collision:set_region(regions.single)
        me:update_collision_panels()
    end
end

local function dash_strike_panel(me: Object, px: number, s: DashState): boolean
    if not field.valid(px, me.panel_y) then
        return false
    end
    local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
    battle.hitbox(me, {
        panel_x = px,
        panel_y = me.panel_y,
        element = 0,
        z = 0x18_0000,
        region = regions.single,
        hit_effect = sparks.heavy,
        target = collision.hits_navis,
        self_type = collision.attack,
        damage = bit32.band(word, 0xFFFF),
        stamina = bit32.rshift(word, 16),
        hit_mod = 3,
    })
    if has_blocking_obstacle(px, me.panel_y) then
        dash_warp_back(me, s)
        return true
    end
    return false
end

local DASHATK_ACTION = new.action {
    id = "dashatk/action",
    state = { timer = "u16", orig_x = "u8", stage = "u8", last_hit_x = "u8" },
    update = function(me: Object, s: DashState)
        if me.step_init == 0 then
            me:set_animation(anims.DASH)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, DASH_AURA_LOOK, "related", 0)
            battle.play_sound(DASH_CHARGE_SOUND)
            s.timer = 0
            s.orig_x = me.panel_x
            s.stage = 0
            s.last_hit_x = me.panel_x
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.stage == 0 then
            if s.timer == 26 then
                me:set_animation(anims.DASH_PRE)
                attachment.attach(me, DASH_AURA_LOOK, "related", 1)
            elseif s.timer >= 30 then
                s.stage = 1
                s.timer = 0
                me:set_animation(anims.DASH_FLY)
                attachment.attach(me, DASH_AURA_LOOK, "related", 2)
                battle.play_sound(BURST_SOUND)
                me:reserve_panel(s.orig_x, me.panel_y)
                if me.has_collision then
                    me.collision:set_region(nil)
                end
                local nx = me.panel_x + me.facing
                if field.valid(nx, me.panel_y) and has_blocking_obstacle(nx, me.panel_y) then
                    dash_strike_panel(me, nx, s)
                    return
                end
            end
        elseif s.stage == 1 then
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x0A_0000), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                dash_warp_back(me, s)
                return
            end
            if me.panel_x ~= s.last_hit_x then
                s.last_hit_x = me.panel_x
                if dash_strike_panel(me, me.panel_x, s) then
                    return
                end
                local ahead_x = me.panel_x + me.facing
                if field.valid(ahead_x, me.panel_y) and has_blocking_obstacle(ahead_x, me.panel_y) then
                    dash_strike_panel(me, ahead_x, s)
                    return
                end
            end
        else
            if s.timer >= 4 then
                me.related1 = nil
                me:exit_attack()
            end
        end
    end,
}

-- =============================================================================
-- 4. Hammer (Chip 84, `0c-14`) & ZeusHamr (Chip 117, `0c-1e` non-dimming both-sides Break quake!)
-- =============================================================================
local HAMMER_ACTION = new.action {
    id = "hammer/action",
    state = { timer = "u16" },
    update = function(me: Object, s: TimerState)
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
            local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            local tx = me.panel_x + me.facing
            if field.valid(tx, me.panel_y) then
                local hit_sfx = if field.solid(tx, me.panel_y) or has_target_on_panel(tx, me.panel_y)
                    then PRISM_LAND_SOUND
                    else HAMMER_WHIFF_SOUND
                battle.play_sound(hit_sfx)
                battle.hitbox(me, {
                    panel_x = tx,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.breaking,
                    target = collision.hits_navis,
                    self_type = collision.breaking,
                    damage = bit32.band(word, 0xFFFF),
                    stamina = bit32.rshift(word, 16),
                    hit_mod = 3,
                })
            else
                battle.play_sound(HAMMER_WHIFF_SOUND)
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

local ZEUSHAMR_ACTION = new.action {
    id = "zeushamr/action",
    state = { timer = "u16" },
    update = function(me: Object, s: TimerState)
        if me.step_init == 0 then
            me:set_animation(anims.HAMMER)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, ZEUS_HAMMER_LOOK, "related", 0)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 16 then
            local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            local dmg = bit32.band(word, 0xFFFF)
            local stam = bit32.rshift(word, 16)
            local tx = me.panel_x + me.facing
            if field.valid(tx, me.panel_y) and field.solid(tx, me.panel_y) then
                -- AE2E `Atk7A` (`0x080B5E98`): hits ALL actors/obstacles on solid panels across BOTH sides (including MegaMan)!
                field.highlight(tx, me.panel_y)
                battle.play_sound(PRISM_LAND_SOUND)
                battle.shake_camera(2, 60)
                hitbox.spawn(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0,
                    region = regions.solid,
                    hit_effect = sparks.breaking,
                    target = collision.hits_both_sides,
                    self_type = collision.both_sides_break,
                    damage = dmg,
                    stamina = stam,
                    hit_mod = 3,
                })
            else
                local hit_sfx = if field.valid(tx, me.panel_y) and has_target_on_panel(tx, me.panel_y)
                    then PRISM_LAND_SOUND
                    else HAMMER_WHIFF_SOUND
                battle.play_sound(hit_sfx)
                if field.valid(tx, me.panel_y) then
                    battle.hitbox(me, {
                        panel_x = tx,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0,
                        region = regions.single,
                        hit_effect = sparks.plain,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = dmg,
                        stamina = stam,
                        hit_mod = 3,
                    })
                end
            end
        elseif s.timer == 32 then
            me:set_animation(anims.PANLOUT_END)
            attachment.attach(me, ZEUS_HAMMER_LOOK, "related", 1)
        elseif s.timer >= 37 then
            me.related1 = nil
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 5. Lance (Chip 116, AE2E `ChipAct40` `0x08088332` & `Atk77` `0x080B5758`):
--    Instant 1-frame MegaMan exit (`SFX 0x75`, `lockout = 20`); spawns 3 `"0c-31"` lances
--    thrusting inward `-8*facing px/f` for `8`f onto enemy back column (`hit_mod = 3`, NO push/pull)!
-- =============================================================================
type LanceSpearState = { tick: number, hit_done: boolean }

local LANCE_SPEAR_KIND = new.kind {
    id = "punch/lance-spear",
    pool = "attack",
    state = { tick = "u8", hit_done = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(LANCE_SPRITE)
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(int.i32(me.pos.x + me.facing * 0x40_0000), me.pos.y, 0x10_0000)
            local s = me.state :: LanceSpearState
            s.tick = 0
            s.hit_done = false
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.wood)
            me.collision:set_region(nil)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: LanceSpearState
            if not s.hit_done and c.hit_flags ~= 0 then
                me:hit_spark()
                s.hit_done = true
                c:set_region(nil)
            end
            s.tick += 1
            if s.tick <= 8 then
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x - me.facing * 0x08_0000), p.y, p.z)
                if s.tick == 6 and not s.hit_done then
                    c:set_region(regions.single)
                end
                if s.tick >= 6 and not s.hit_done then
                    c:present()
                end
                me:update_sprite()
            elseif s.tick <= 28 then
                me.visible = (s.tick % 2 == 0)
                if not s.hit_done then
                    c:present()
                end
                me:update_sprite()
            else
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
            end
        else
            me:destroy()
        end
    end,
}

local LANCE_ACTION = new.action {
    id = "lance/action",
    state = { timer = "u16" },
    update = function(me: Object, _s: TimerState)
        battle.play_sound(SWING_SOUND)
        local back_x = if me.alliance == 0 then 6 else 1
        local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
        for py = 1, 3 do
            if field.valid(back_x, py) then
                local sp = battle.spawn(LANCE_SPEAR_KIND)
                if sp then
                    sp.panel_x, sp.panel_y = back_x, py
                    sp.alliance, sp.flip = me.alliance, me.flip
                    sp.element = 4 -- wood
                    sp:set_damage_word(word)
                end
            end
        end
        me:exit_attack()
    end,
}

-- =============================================================================
-- Chip Definitions (9 chips)
-- =============================================================================
local gutpunch: Chip = {
    action = make_punch_action("gutpunch/action", 0, GUTS_GLOVE_LOOK, false),
    codes = { "B", "D", "H", "K", "N", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 0,
    mb = 8,
    damage = 70,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local coldpnch: Chip = {
    action = make_punch_action("coldpnch/action", 2, COLD_GLOVE_LOOK, true),
    codes = { "B", "D", "L", "P", "S", "*" },
    element = "aqua",
    family = "break",
    class = "standard",
    rarity = 1,
    mb = 8,
    damage = 70,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local brnzfist: Chip = {
    action = make_fist_action("brnzfist/action", 1, BRNZ_GLOVE_LOOK),
    codes = { "B", "N", "O", "R", "S", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 1,
    mb = 18,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local silvfist: Chip = {
    action = make_fist_action("silvfist/action", 2, SILV_GLOVE_LOOK),
    codes = { "E", "I", "L", "S", "V", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 2,
    mb = 30,
    damage = 140,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local goldfist: Chip = {
    action = make_fist_action("goldfist/action", 3, GOLD_GLOVE_LOOK),
    codes = { "D", "G", "L", "O", "Z", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 3,
    mb = 60,
    damage = 180,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local dashatk: Chip = {
    action = DASHATK_ACTION,
    codes = { "B", "D", "G", "J", "L", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 12,
    damage = 90,
    hit_param = 0,
    lockout = 8,
    flags = { "has_damage", "standard_library", "library" },
}

local hammer: Chip = {
    action = HAMMER_ACTION,
    codes = { "R", "T", "U", "V", "Z", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 3,
    mb = 24,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local zeushamr: Chip = {
    action = ZEUSHAMR_ACTION,
    codes = { "J", "K", "O", "V", "Z", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 3,
    mb = 70,
    damage = 200,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local lance: Chip = {
    action = LANCE_ACTION,
    codes = { "O", "P", "T", "V", "Y", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 2,
    mb = 20,
    damage = 90,
    hit_param = 0,
    lockout = 20,
    flags = { "has_damage", "standard_library", "library" },
}

return {
    gutpunch = gutpunch,
    coldpnch = coldpnch,
    brnzfist = brnzfist,
    silvfist = silvfist,
    goldfist = goldfist,
    dashatk = dashatk,
    hammer = hammer,
    zeushamr = zeushamr,
    lance = lance,
}
