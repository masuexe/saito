--!strict
-- EXE2 Punches, Fists, Dash, Hammers, and Lance (9 chips):
--   gutpunch, coldpnch, brnzfist, silvfist, goldfist,
--   dashatk, hammer, zeushamr, lance.

local anims = require("../lib/anims")
local attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local hitbox = require("../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")

local GUTS_PUNCH_SPRITE = asset.sprite("guts-punch")
local GUTS_PUNCH_LOOK = attachment.look { sprite = GUTS_PUNCH_SPRITE, palette = 0 }
local COLD_PUNCH_LOOK = attachment.look { sprite = GUTS_PUNCH_SPRITE, palette = 1 }
local DASH_LOOK = attachment.look { sprite = asset.sprite("dash"), palette = 0 }

local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local LANCE_FX = new.effect { sprite = asset.sprite("sword"), anim = 0, palette = 4, steps = 12 }

local PUNCH_SOUND = asset.sound("charge-shot")
local CMD_CHIME_SOUND = asset.sound("cmd-chime")
local CRACK_SOUND = asset.sound("panel-crack")
local QUAKE_SOUND = asset.sound("quake")
local BURST_SOUND = asset.sound("burst")
local SWING_SOUND = asset.sound("sword-swing")

local SOLID_PANEL = 0x10
local OCCUPIED_PANEL = 0x0F880080

local function has_blocking_obstacle(px: number, py: number): boolean
    for _, obj in field.all_objects() do
        if obj.active and obj.panel_x == px and obj.panel_y == py and obstacle.present(obj) then
            return true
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
-- 1. GutPunch / ColdPnch (Chips 45..46): 1-panel Break knockback + Rocket Fist cmd!
-- =============================================================================
type RocketFistState = { last_x: number }

local ROCKET_FIST_KIND = new.kind {
    id = "punch/rocket-fist",
    pool = "attack",
    state = { last_x = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(GUTS_PUNCH_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = if me.element == 2 then 1 else 0
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            ;(me.state :: RocketFistState).last_x = me.panel_x
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.breaking, collision.hits_navis, 4)
            me.collision:set_hit_effect(if me.element == 2 then sparks.aqua else sparks.heavy)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(BURST_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                push_actor_at(me.panel_x, me.panel_y, me.facing, bit32.bxor(me.alliance, 1))
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x0C_0000), p.y, p.z)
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

local GUTS_KEYS: { { key: Key, bit: number } } = {
    { key = "a", bit = 0x001 },
    { key = "b", bit = 0x002 },
    { key = "right", bit = 0x010 },
    { key = "left", bit = 0x020 },
    { key = "up", bit = 0x040 },
    { key = "down", bit = 0x080 },
}

local function punch_held_word(me: Object): number
    local w = 0
    for _, k in GUTS_KEYS do
        if me:held(k.key) then
            w += k.bit
        end
    end
    return w
end

local ROCKET_SEQ: { [number]: { number } } = {
    [0] = { 0x81, 0x91, 0x11, 0 },
    [1] = { 0x81, 0xA1, 0x21, 0 },
}

type PunchState = { timer: number, phase: number, cmd_step: number }

local function make_punch_action(id: string, element: number, look: AttachmentLook): Action
    return new.action {
        id = id,
        state = { timer = "u16", phase = "u8", cmd_step = "u8" },
        update = function(me: Object, s: PunchState)
            if me.step_init == 0 then
                me:set_status("using_action", true)
                s.timer = 48
                s.phase = 0
                s.cmd_step = 0
                me.step_init = 4
            end
            local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            if s.phase == 0 then
                s.timer -= 1
                if s.timer > 0 then
                    local held = punch_held_word(me)
                    if bit32.btest(held, 0x001) then
                        local seq = ROCKET_SEQ[me.alliance] or ROCKET_SEQ[0]
                        local want = seq[s.cmd_step + 1]
                        if want == 0 then
                            battle.play_sound(CMD_CHIME_SOUND)
                            me:open_counter_window()
                            s.phase = 2
                            s.timer = 0
                            me:set_animation(anims.PUNCH)
                            attachment.attach(me, look, "related", 0)
                            return
                        end
                        if held == want then
                            s.cmd_step += 1
                        end
                        return
                    end
                end
                s.phase = 1
                s.timer = 0
                me:open_counter_window()
                me:set_animation(anims.GUTPUNCH_BASE)
                attachment.attach(me, look, "related", 0)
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
                            element = element,
                            z = 0x18_0000,
                            region = regions.single,
                            hit_effect = if element == 2 then sparks.aqua else sparks.heavy,
                            target = collision.hits_navis,
                            self_type = collision.pushing,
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
                if s.timer == 5 then
                    me.related1 = nil
                    local tx = me.panel_x + me.facing
                    if field.valid(tx, me.panel_y) then
                        local f = battle.spawn(ROCKET_FIST_KIND)
                        if f then
                            f.panel_x, f.panel_y = tx, me.panel_y
                            f.alliance, f.flip = me.alliance, me.flip
                            f.element = element
                            f:set_damage_word(word)
                        end
                    end
                elseif s.timer >= 20 then
                    me.related1 = nil
                    me:exit_attack()
                end
            end
        end,
    }
end

-- =============================================================================
-- 2. BrnzFist / SilvFist / GoldFist (Chips 118..120): 1x3 Wide Break Fist!
-- =============================================================================
type TimerState = { timer: number }

local function make_wide_fist_action(id: string): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: TimerState)
            if me.step_init == 0 then
                me:set_animation(anims.PUNCH)
                me:open_counter_window()
                me:set_status("using_action", true)
                attachment.attach(me, GUTS_PUNCH_LOOK, "related", 0)
                battle.play_sound(PUNCH_SOUND)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 6 then
                local tx = me.panel_x + me.facing
                if field.valid(tx, me.panel_y) then
                    local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                    hitbox.spawn(me, {
                        panel_x = tx,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0x10_0000,
                        region = regions.wide,
                        hit_effect = sparks.breaking,
                        target = collision.hits_navis,
                        self_type = collision.breaking,
                        damage = bit32.band(word, 0xFFFF),
                        stamina = bit32.rshift(word, 16),
                        hit_mod = 3,
                    })
                    battle.region_effects(tx, me.panel_y, regions.wide, me.alliance, PUFF_FX, 0)
                end
            elseif s.timer >= 26 then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 3. DashAtk (Chip 50): Intangible dash across row, stops on obstacle, warps back!
-- =============================================================================
type DashState = { timer: number, orig_x: number, stage: number }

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

local function dash_strike_ahead(me: Object, s: DashState): boolean
    local nx = me.panel_x + me.facing
    if field.valid(nx, me.panel_y) then
        local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
        battle.hitbox(me, {
            panel_x = nx,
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
            me:set_animation(anims.DASH)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, DASH_LOOK, "related", 0)
            s.timer = 0
            s.orig_x = me.panel_x
            s.stage = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.stage == 0 then
            if s.timer >= 20 then
                s.stage = 1
                s.timer = 0
                battle.play_sound(BURST_SOUND)
                me:reserve_panel(s.orig_x, me.panel_y)
                if me.has_collision then
                    me.collision:set_region(nil)
                end
                if dash_strike_ahead(me, s) then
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
            if s.timer % 4 == 0 then
                if dash_strike_ahead(me, s) then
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
-- 4. Hammer (Chip 84) & ZeusHamr (Chip 117, non-dimming field-wide Break smash!)
-- =============================================================================
local HAMMER_ACTION = new.action {
    id = "hammer/action",
    state = { timer = "u16" },
    update = function(me: Object, s: TimerState)
        if me.step_init == 0 then
            me:set_animation(anims.HAMMER)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, GUTS_PUNCH_LOOK, "related", 0)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 16 then
            local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            local tx = me.panel_x + me.facing
            if field.valid(tx, me.panel_y) then
                battle.play_sound(CRACK_SOUND)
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
            end
        elseif s.timer == 32 then
            me:set_animation(anims.PANLOUT_END)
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
            attachment.attach(me, GUTS_PUNCH_LOOK, "related", 0)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 16 then
            local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            local dmg = bit32.band(word, 0xFFFF)
            local stam = bit32.rshift(word, 16)
            -- Hits ALL grounded actors on solid panels across BOTH sides!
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
            battle.play_sound(QUAKE_SOUND)
            battle.shake_camera(2, 30)
        elseif s.timer == 32 then
            me:set_animation(anims.PANLOUT_END)
        elseif s.timer >= 37 then
            me.related1 = nil
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 5. Lance (Chip 116): Bamboo lances thrust from enemy back column across all 3 rows,
--    pushing enemies 1 panel forward toward the user!
-- =============================================================================
local LANCE_ACTION = new.action {
    id = "lance/action",
    state = { timer = "u16" },
    update = function(me: Object, s: TimerState)
        if me.step_init == 0 then
            me:set_animation(anims.THROW_LOW)
            me:open_counter_window()
            me:set_status("using_action", true)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 8 then
            battle.play_sound(SWING_SOUND)
            local back_x = if me.alliance == 0 then 6 else 1
            local push_dx = -me.facing
            local opp_side = bit32.bxor(me.alliance, 1)
            local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            local dmg = bit32.band(word, 0xFFFF)
            local stam = bit32.rshift(word, 16)
            for py = 1, 3 do
                if field.valid(back_x, py) then
                    hitbox.spawn(me, {
                        panel_x = back_x,
                        panel_y = py,
                        element = 4, -- wood
                        z = 0x10_0000,
                        region = regions.single,
                        hit_effect = sparks.wood,
                        target = collision.hits_navis,
                        self_type = collision.slash,
                        damage = dmg,
                        stamina = stam,
                        hit_mod = 4,
                    })
                    push_actor_at(back_x, py, push_dx, opp_side)
                    local cx, cy = field.center(back_x, py)
                    battle.effect(Vec3.new(cx, cy, 0x10_0000), LANCE_FX, opp_side)
                end
            end
        elseif s.timer >= 24 then
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- Chip Definitions (9 chips)
-- =============================================================================
local gutpunch: Chip = {
    action = make_punch_action("gutpunch/action", 0, GUTS_PUNCH_LOOK),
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
    action = make_punch_action("coldpnch/action", 2, COLD_PUNCH_LOOK),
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
    action = make_wide_fist_action("brnzfist/action"),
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
    action = make_wide_fist_action("silvfist/action"),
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
    action = make_wide_fist_action("goldfist/action"),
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
    lockout = 0,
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
    lockout = 0,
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
