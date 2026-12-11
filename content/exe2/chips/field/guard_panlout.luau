--!strict

local collision = require("../../rules/collision")
local crack = require("../../lib/crack")
local dimming_chips = require("@exelib/dimming")
local guard_lib = require("../../lib/guard")
local hitbox = require("../../lib/hitbox")
local regions = require("@exelib/regions")
local shield = require("../../objects/shield")
local sparks = require("../../lib/sparks")
local panels = require("@exelib/panels")
local SHOCKWAVE_SPRITE = asset.sprite("shockwave") -- `"10-00"`
local LINEOUT_SPRITE = asset.sprite("lineout") -- `"04-16"`
local EXPLOSION_SPRITE = asset.sprite("explosion") -- `"14-00"`
local BLAST_FX = new.effect { sprite = EXPLOSION_SPRITE, anim = 0, palette = 0, steps = 29 }
local NAPALM_BLAST_FX = new.effect { sprite = asset.sprite("napalm-explosion"), anim = 0, palette = 0, steps = 19 }
local WARP_BEAM_0_FX = new.effect { sprite = asset.sprite("navi-warp-beam"), anim = 0, palette = 0, steps = 4 }
local WARP_BEAM_1_FX = new.effect { sprite = asset.sprite("navi-warp-beam"), anim = 1, palette = 0, steps = 4 }
local SHOCKWAVE_SOUND = asset.sound("shockwave") -- SFX `0x7A`
local GUARD_WAVE_SOUND = asset.sound("guard-wave") -- SFX `0x8E`
local BLAST_SOUND = asset.sound("hit-bomb") -- SFX `0x76`
local STONE_BREAK_SOUND = asset.sound("stone-break") -- SFX `0x95`
local LINEOUT_HOP_SOUND = asset.sound("lineout-hop") -- SFX `0xF3`
local ICICLE_SHATTER_SOUND = asset.sound("icicle-shatter") -- SFX `0xF4`
local TRANSFORM_SOUND = asset.sound("appear") -- SFX `0x92`

-- =============================================================================
-- 1. Guard (Chip 111, `0x080873CA` `sub=0`):
--    `26`f `"0c-03"` shield (`SFX 0x8C`); when hit while `(x+facing, y)` is solid,
--    launches `40`-dmg `"10-00"` shockwave (`5`f/panel, `SFX 0x8E`, `60`f recovery)!
-- =============================================================================
type GuardWaveState = { tick: number, spawned_next: boolean }

local GUARD_WAVE_KIND: Kind
GUARD_WAVE_KIND = new.kind {
    id = "field/guard-shockwave",
    pool = "attack",
    state = { tick = "u8", spawned_next = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(SHOCKWAVE_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            local s = me.state :: GuardWaveState
            s.tick = 0
            s.spawned_next = false
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.shock)
            me.collision:set_region(regions.single)
            me.collision:present()
            field.highlight(me.panel_x, me.panel_y)
            battle.play_sound(SHOCKWAVE_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local s = me.state :: GuardWaveState
            s.tick += 1
            if not s.spawned_next and s.tick >= 5 then
                s.spawned_next = true
                local nx = me.panel_x + me.facing
                if field.valid(nx, me.panel_y) and field.solid(nx, me.panel_y) then
                    local next_cell = battle.spawn(GUARD_WAVE_KIND)
                    if next_cell then
                        next_cell.panel_x, next_cell.panel_y = nx, me.panel_y
                        next_cell.alliance, next_cell.flip = me.alliance, me.flip
                        next_cell.element = 0
                        next_cell:set_damage_word(me.damage)
                    end
                end
            end
            if s.tick >= 12 then
                c:set_region(nil)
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

local GUARD_SHIELD_LOOK = shield.look { anim = 0, fade_anim = 2 }

local GUARD_ACTION = guard_lib.action {
    id = "guard/action",
    ticks = 26,
    shield = GUARD_SHIELD_LOOK,
    counter_lockout = 60,
    counter = function(me: Object, x: number, y: number, _damage: number)
        if field.valid(x, y) and field.solid(x, y) then
            battle.play_sound(GUARD_WAVE_SOUND)
            local w = battle.spawn(GUARD_WAVE_KIND)
            if w then
                w.panel_x, w.panel_y = x, y
                w.alliance, w.flip = me.alliance, me.flip
                w.element = 0
                w:set_damage_word(int.u32(40 + me.extra))
            end
        end
    end,
}

-- =============================================================================
-- 2. LineOut (Chip 115, `Dim08` `0x080C3AAC` -> `Atk32` `0x080AB8F4`):
--    - `Dim08` unconditionally evicts Class-1, spawns `Atk32` at `(user.x + dir, user.y)` (`SFX 0x92`), holds `30`f.
--    - `Atk32`: `40`-HP `"04-16"` Fire bomber (`6000`f, blinks final `180`f), allows holes on deploy & idle!
--    - Waits stationary (`anim 0`) until an opposing actor enters any panel ahead in row `y`:
--      1. Charge `45`f (`anim 1`) -> launch prep `6`f (`anim 2`) -> rocket up `20`f (`anim 3`, `+8 px/f`, `SFX 0xF3`).
--      2. Hide at `z = 160`, move to frontmost opponent-owned panel in row `y`, blink highlight (`5f on / 5f off`) `30`f.
--      3. Alternate Dive-Bomb Down (`20`f `anim 4`, `14-06` + break empty + `SFX 0xF4` if broke; hole -> `14-0e:0`) and
--         Pop-Up Eruption (`20`f `anim 3`, 1f Fire hitbox, `14-06` + break empty + `SFX 0x95`; hole -> `14-0e:1`)
--         advancing `panel_x += facing` until OOB -> explode (`SFX 0x76` + `BLAST_FX`).
-- =============================================================================
local function lineout_explode(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    obstacle.unregister(me)
    battle.play_sound(BLAST_SOUND)
    local fx = battle.effect(me.pos, BLAST_FX)
    if fx and battle.dimmed() then
        fx.run_while_dimmed = true
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local function frontmost_opponent_panel_in_row(alliance: number, row: number): number?
    local opp_side = bit32.bxor(alliance, 1)
    local start_x, end_x, step_x = if alliance == 0 then 1 else 6, if alliance == 0 then 6 else 1, if alliance == 0 then 1 else -1
    local x = start_x
    while (step_x > 0 and x <= end_x) or (step_x < 0 and x >= end_x) do
        local p = field.panel(x, row)
        if p and p.alliance == opp_side then
            return x
        end
        x += step_x
    end
    return nil
end

type LineOutObjState = {
    stage: number, -- 0=idle, 1=charge(45f), 2=prep(6f), 3=rocket-up(20f), 4=hidden-blink(30f), 5=dive-down(20f), 6=popup-up(20f)
    tick: number,
    next_is_popup: boolean,
    hit_done: boolean,
    atk_dmg: number,
    atk_stam: number,
}

local LINEOUT_OBJ = new.kind {
    id = "field/lineout-bomber",
    pool = "attack",
    state = { stage = "u8", tick = "u8", next_is_popup = "bool", hit_done = "bool", atk_dmg = "u16", atk_stam = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: LineOutObjState
        if l == "init" then
            if battle.over() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(LINEOUT_SPRITE)
            sp.shadow = "with_sprite"
            sp.palette = 0
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 40, 40
            me.timer = 6000
            me.element = 1
            s.stage = 0
            s.tick = 0
            s.next_is_popup = false
            s.hit_done = false
            s.atk_dmg = me.damage
            s.atk_stam = me.stamina
            local warp_fx = battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x20_0000), WARP_BEAM_1_FX)
            if warp_fx and battle.dimmed() then
                warp_fx.run_while_dimmed = true
            end
            -- Deploy check (runs during dimming): in-bounds & unoccupied (ALLOWS HOLES!).
            if not field.valid(me.panel_x, me.panel_y) or bit32.btest(field.flags(me.panel_x, me.panel_y), panels.OCCUPIED) then
                lineout_explode(me)
                return
            end
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision.self_damage = 0
            me.collision.panel_x, me.collision.panel_y = me.panel_x, me.panel_y
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            if battle.dimmed() then
                me:update_sprite_while_dimmed()
            else
                me:update_sprite()
            end
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            if battle.over() then
                c:set_region(nil)
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if s.stage <= 2 or (s.stage == 3 and me.pos.z <= 0x10_0000) then
                local raw_flags = c.hit_flags
                if me:take_damage(0) < 0 then
                    me.hp = 0
                end
                me:hit_spark()
                -- Survives holes! Instant-dies on Break (`0x02`), `hp <= 0`, or actor/obstacle contact (`0x3F80_0000`).
                if me.hp <= 0 or bit32.btest(raw_flags, 0x3F80_0002) then
                    lineout_explode(me)
                    return
                end
            elseif s.stage == 5 then
                me:hit_spark()
                if c.hit_flags ~= 0 then
                    s.hit_done = true
                    c:set_region(nil)
                end
                if me.hp <= 0 then
                    lineout_explode(me)
                    return
                end
            else
                if me.hp <= 0 then
                    lineout_explode(me)
                    return
                end
            end
            if battle.dimmed() then
                if c.region ~= nil then
                    c:present()
                end
                return
            end
            if s.stage == 0 then
                -- Idle: wait stationary on spawn panel until an opposing actor enters any panel ahead in row `y`.
                me.timer -= 1
                if me.timer <= 0 then
                    lineout_explode(me)
                    return
                end
                me.visible = not (me.timer <= 180 and bit32.btest(me.timer, 2))
                local opp_side = bit32.bxor(me.alliance, 1)
                local triggered = false
                for _, opp in battle.alive_actors(opp_side) do
                    if opp.panel_y == me.panel_y and not opp:status("dead") and (opp.panel_x - me.panel_x) * me.facing > 0 then
                        triggered = true
                        break
                    end
                end
                if triggered then
                    me.visible = true
                    me.anim, me.anim_loaded = 1, 0xFF
                    s.stage = 1
                    s.tick = 45
                end
                c:present()
                me:update_sprite()
            elseif s.stage == 1 then
                -- Charge `45`f (`anim 1`)
                me.visible = true
                s.tick -= 1
                if s.tick == 0 then
                    me.anim, me.anim_loaded = 2, 0xFF
                    s.stage = 2
                    s.tick = 6
                end
                c:present()
                me:update_sprite()
            elseif s.stage == 2 then
                -- Launch prep `6`f (`anim 2`)
                s.tick -= 1
                if s.tick == 0 then
                    me.anim, me.anim_loaded = 3, 0xFF
                    s.stage = 3
                    s.tick = 20
                    battle.play_sound(LINEOUT_HOP_SOUND)
                end
                c:present()
                me:update_sprite()
            elseif s.stage == 3 then
                -- Rocket straight up `20`f (`anim 3`, `vz = +8 px/f`, disables collision above `z = 16`).
                local nz = int.i32(me.pos.z + 0x08_0000)
                me.pos = Vec3.new(me.pos.x, me.pos.y, nz)
                if nz > 0x10_0000 then
                    c:set_region(nil)
                end
                s.tick -= 1
                if s.tick == 0 then
                    c:set_region(nil)
                    me.visible = false
                    local tx = frontmost_opponent_panel_in_row(me.alliance, me.panel_y)
                    if not tx then
                        lineout_explode(me)
                        return
                    end
                    me.panel_x = tx
                    me.future_panel_x = tx
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0xA0_0000)
                    s.stage = 4
                    s.next_is_popup = false
                    s.tick = 30
                    return
                end
                if nz <= 0x10_0000 then
                    c:present()
                end
                me:update_sprite()
            elseif s.stage == 4 then
                -- Hidden warning blink (`5f on / 5f off`) for `30`f.
                me.visible = false
                local elapsed = 30 - s.tick
                if (elapsed // 5) % 2 == 0 then
                    field.highlight(me.panel_x, me.panel_y)
                end
                s.tick -= 1
                if s.tick == 0 then
                    if not s.next_is_popup then
                        -- Enter Step 3: Dive-Bomb Down (`20`f, `anim 4`, `z: 160 -> 0` at `-8 px/f`).
                        me.visible = true
                        me.anim, me.anim_loaded = 4, 0xFF
                        me.pos = Vec3.new(me.pos.x, me.pos.y, 0xA0_0000)
                        me.element = 1
                        me:set_damage_word(int.u32(s.atk_dmg + s.atk_stam * 0x10000))
                        me:setup_collision(collision.attack, collision.hits_navis, 3)
                        c:set_hit_effect(sparks.fire)
                        c.panel_x, c.panel_y = me.panel_x, me.panel_y
                        c:set_region(nil)
                        s.hit_done = false
                        s.stage = 5
                        s.tick = 20
                    else
                        -- Enter Step 4: Pop-Up Eruption (`z = 0` impact + `20`f ascent `anim 3`).
                        me.visible = true
                        me.anim, me.anim_loaded = 3, 0xFF
                        me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                        c:set_region(nil)
                        hitbox.spawn(me, {
                            panel_x = me.panel_x,
                            panel_y = me.panel_y,
                            element = 1, -- fire
                            z = 0,
                            region = regions.single,
                            hit_effect = sparks.fire,
                            target = collision.hits_navis,
                            self_type = collision.attack,
                            damage = s.atk_dmg,
                            stamina = s.atk_stam,
                            hit_mod = 3,
                        })
                        if field.solid(me.panel_x, me.panel_y) then
                            battle.effect(Vec3.new(me.pos.x, me.pos.y, 0), NAPALM_BLAST_FX)
                            field.break_empty(me.panel_x, me.panel_y)
                            battle.play_sound(STONE_BREAK_SOUND)
                        else
                            battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x20_0000), WARP_BEAM_1_FX)
                        end
                        s.stage = 6
                        s.tick = 20
                    end
                    me:update_sprite()
                end
            elseif s.stage == 5 then
                -- Step 3: Dive-Bomb Down (`20`f, `anim 4`, `z: 160 -> 0` at `-8 px/f`).
                local nz = math.max(0, int.i32(me.pos.z - 0x08_0000))
                me.pos = Vec3.new(me.pos.x, me.pos.y, nz)
                s.tick -= 1
                if s.tick == 0 then
                    c:set_region(nil)
                    if not s.hit_done then
                        hitbox.spawn(me, {
                            panel_x = me.panel_x,
                            panel_y = me.panel_y,
                            element = 1, -- fire
                            z = 0,
                            region = regions.single,
                            hit_effect = sparks.fire,
                            target = collision.hits_navis,
                            self_type = collision.attack,
                            damage = s.atk_dmg,
                            stamina = s.atk_stam,
                            hit_mod = 3,
                        })
                    end
                    if field.solid(me.panel_x, me.panel_y) then
                        battle.effect(Vec3.new(me.pos.x, me.pos.y, 0), NAPALM_BLAST_FX)
                        if field.break_empty(me.panel_x, me.panel_y) then
                            battle.play_sound(ICICLE_SHATTER_SOUND)
                        end
                    else
                        battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x20_0000), WARP_BEAM_0_FX)
                    end
                    local nx = me.panel_x + me.facing
                    if not field.valid(nx, me.panel_y) then
                        lineout_explode(me)
                        return
                    end
                    me.panel_x = nx
                    me.future_panel_x = nx
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                    me.visible = false
                    s.stage = 4
                    s.next_is_popup = true
                    s.tick = 30
                    return
                end
                if nz <= 0x10_0000 and not s.hit_done then
                    c.panel_x, c.panel_y = me.panel_x, me.panel_y
                    c:set_region(regions.single)
                    c:present()
                end
                me:update_sprite()
            else
                -- Step 4: Pop-Up Eruption ascent (`20`f, `anim 3`, `z: 0 -> 160` at `+8 px/f`).
                me.pos = Vec3.new(me.pos.x, me.pos.y, int.i32(me.pos.z + 0x08_0000))
                s.tick -= 1
                if s.tick == 0 then
                    local nx = me.panel_x + me.facing
                    if not field.valid(nx, me.panel_y) then
                        lineout_explode(me)
                        return
                    end
                    me.panel_x = nx
                    me.future_panel_x = nx
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0xA0_0000)
                    me.visible = false
                    s.stage = 4
                    s.next_is_popup = false
                    s.tick = 30
                    return
                end
                me:update_sprite()
            end
        else
            obstacle.unregister(me)
            me:destroy()
        end
    end,
}

local LINEOUT_CTRL = new.kind {
    id = "field/lineout-controller",
    pool = "effect",
    state = { bonus = "u16" },
    update = dimming_chips.phases {
        name = "LineOut",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local s = me.state :: { bonus: number }
                local user = me.related1 or battle.player(me.alliance)
                local dir = if me.alliance == 0 then 1 else -1
                local sx = (if user then user.panel_x else me.panel_x) + dir
                local ry = if user then user.panel_y else me.panel_y
                local o = battle.spawn(LINEOUT_OBJ)
                if o then
                    o.panel_x, o.panel_y = sx, ry
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = 1 -- fire
                    o:set_damage_word(dimming_chips.damage_plus(me, s.bonus))
                    o.run_while_dimmed = true
                    obstacle.register(o, me.alliance, 1)
                end
                battle.play_sound(TRANSFORM_SOUND)
                me.timer = 30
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

local guard: Chip = {
    action = GUARD_ACTION,
    codes = { "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 2,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}
local panlout1: Chip = {
    action = crack.action { id = "panlout1/action", panels = crack.ahead },
    codes = { "A", "B", "D", "L", "S", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 0,
    mb = 4,
    damage = 10,
    hit_param = 0,
    lockout = 10,
    flags = { "standard_library", "library" },
}
local panlout3: Chip = {
    action = crack.action { id = "panlout3/action", panels = crack.column },
    codes = { "C", "E", "N", "R", "Y", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 1,
    mb = 8,
    damage = 10,
    hit_param = 0,
    lockout = 10,
    flags = { "standard_library", "library" },
}
local lineout: Chip = {
    codes = { "F", "H", "J", "Q", "T", "*" },
    element = "fire",
    family = "break",
    class = "standard",
    rarity = 1,
    mb = 24,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(LINEOUT_CTRL, user, spec)
        if o then
            (o.state :: { bonus: number }).bonus = spec.bonus
        end
        return o
    end,
}

return {
    guard = guard,
    panlout1 = panlout1,
    panlout3 = panlout3,
    lineout = lineout,
}
