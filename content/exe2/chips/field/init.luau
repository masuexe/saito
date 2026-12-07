--!strict
-- EXE2 Field, Obstacle, Sensor, Cloud, Meteor, Summon & Guard Chips (30 chips, verified against AE2E `bn2.gba`):
--   guard, panlout1, panlout3, lineout,
--   timebom1, timebom2, timebom3, mine, frntsnsr, dblsnsr,
--   satelit1, satelit2, satelit3, remobit1, remobit2, remobit3,
--   lilcloud, medcloud, bigcloud, meteor9, meteor12, meteor15, meteor18, meteors,
--   geyser, lavadrag, godstone, oldwood, whirlpl, blckhole.

local anims = require("../lib/anims")
local collision = require("../rules/collision")
local crack = require("../lib/crack")
local dimming_chips = require("@exelib/dimming")
local guard_lib = require("../lib/guard")
local hitbox = require("../lib/hitbox")
local looks = require("@exelib/looks")
local regions = require("@exelib/regions")
local shield = require("../objects/shield")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")

local SHOCKWAVE_SPRITE = asset.sprite("shockwave") -- `"10-00"`
local LINEOUT_SPRITE = asset.sprite("lineout") -- `"04-16"`
local TIMEBOMB_SPRITE = asset.sprite("timebomb") -- `"10-05"`
local MAGBOMB_SPRITE = asset.sprite("magbomb") -- `"0c-27"` (`Whirlpl`/`Blckhole` thrown orb)
local MINE_SPRITE = asset.sprite("mine") -- `"0c-1f"`
local SENSOR_SPRITE = asset.sprite("sensor") -- `"0c-32"`
local SENSOR_PULSE_SPRITE = asset.sprite("sensor-pulse") -- `"0c-33"`
local EXPLOSION_SPRITE = asset.sprite("explosion") -- `"14-00"` (`Atk7F` anim 1)
local SATELLITE_SPRITE = asset.sprite("satellite") -- `"04-19"`
local REMOBIT_SPRITE = asset.sprite("remobit") -- `"04-13"`
local RAIN_CLOUD_SPRITE = asset.sprite("rain-cloud") -- `"10-02"`
local RAIN_CURTAIN_SPRITE = asset.sprite("rain-curtain") -- `"10-03"` (`Eff29[0]`)
local METEOR_ROD_SPRITE = asset.sprite("zapring-arm") -- `"0c-26"`
local METEOR_SPRITE = asset.sprite("zapring") -- `"10-07"`
local SUMMON_SEED_SPRITE = asset.sprite("summon-seed") -- `"0c-0e"`
local LAVADRAG_SPRITE = asset.sprite("lavadrag") -- `"04-27"` (`Act[0x58]` `0x080A4F24`)
local LAVADRAG_FLAME_SPRITE = asset.sprite("lavadrag-flame") -- `"10-62"` (`0x080A5046`)
local FIRE_TOWER_SPRITE = asset.sprite("fire-tower") -- `"10-19"` (`Atk97[3]` `0x080B97E8`)
local GODSTONE_SPRITE = asset.sprite("godstone") -- `"0c-39"`
local GODSTONE_PORTAL_SPRITE = asset.sprite("godstone-portal") -- `"0c-3a"`
local GODSTONE_ROCK_SPRITE = asset.sprite("godstone-rock") -- `"0c-3b"`
local OLDWOOD_SPRITE = asset.sprite("oldwood") -- `"0c-3c"`
local OLDWOOD_TOWER_SPRITE = asset.sprite("oldwood-tower") -- `"0c-0d"`
local VORTEX_SPRITE = asset.sprite("vortex") -- `"10-35"`

local BLAST_FX = new.effect { sprite = EXPLOSION_SPRITE, anim = 0, palette = 0, steps = 29 }
local NAPALM_BLAST_FX = new.effect { sprite = asset.sprite("napalm-explosion"), anim = 0, palette = 0, steps = 19 }
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local PARA_FX = new.effect { sprite = asset.sprite("hit-spark"), anim = 6, palette = 0, steps = 17 }
local GEYSER_FX = new.effect { sprite = asset.sprite("bomb-cube-arm"), anim = 0, palette = 0, steps = 20 }
local LAVADRAG_SPLASH_FX = new.effect { sprite = asset.sprite("lavadrag-splash"), anim = 0, palette = 0, steps = 16 } -- Eff00[0x4C] `10-61`
local REMOBIT_BOLT_FX = new.effect { sprite = asset.sprite("thunderman-bolt"), anim = 0, palette = 0, steps = 8 }
local MINE_BLAST_FX = new.effect { sprite = asset.sprite("mine-blast"), anim = 0, palette = 0, steps = 22 }
local SUMMON_SEED_FX = new.effect { sprite = SUMMON_SEED_SPRITE, anim = 0, palette = 0, steps = 16 }

local SHOCKWAVE_SOUND = asset.sound("shockwave") -- SFX `0x7A`
local GUARD_WAVE_SOUND = asset.sound("guard-wave") -- SFX `0x8E`
local BLAST_SOUND = asset.sound("hit-bomb") -- SFX `0x76`
local BIG_BLAST_SOUND = asset.sound("big-explosion") -- SFX `0xED`
local CRACK_SOUND = asset.sound("panel-crack") -- SFX `0x7B`
local STONE_BREAK_SOUND = asset.sound("stone-break") -- SFX `0x95`
local PRISM_LAND_SOUND = asset.sound("prism-land") -- SFX `0x7E`
local FIZZLE_SHOT_SOUND = asset.sound("charge-shot") -- SFX `0x7F`
local LINEOUT_HOP_SOUND = asset.sound("lineout-hop") -- SFX `0xF3`
local TICK_SOUND = asset.sound("timebomb-tick") -- SFX `0x8A`
local LAST_TICK_SOUND = asset.sound("timebomb-last") -- SFX `0x8B`
local MINE_ARM_SOUND = asset.sound("mine-arm") -- SFX `0xB1`
local TRANSFORM_SOUND = asset.sound("appear") -- SFX `0x92`
local FADE_SOUND = asset.sound("fade") -- SFX `0x93`
local LIGHTNING_SOUND = asset.sound("lightning") -- SFX `0xBB`
local CLOUD_SPAWN_SOUND = asset.sound("cloud-spawn") -- SFX `0x9A`
local CLOUD_RAIN_SOUND = asset.sound("cloud-rain") -- SFX `0x9B`
local GEYSER_SOUND = asset.sound("geyser") -- SFX `0xB2`
local FREEZE_SOUND = asset.sound("freeze") -- SFX `0xAE`
local FROST_CHIME_SOUND = asset.sound("frost-chime") -- SFX `0x9C` (`OldWood` tower)
local SUMMON_SEED_SOUND = asset.sound("summon-seed") -- SFX `0x78`
local GUARD_CLANG_SOUND = asset.sound("guard-clang") -- SFX `0x112` (summon hole fizzle)
local NAVI_APPEAR_SOUND = asset.sound("navi-appear") -- SFX `0xDE`
local SWOOP_SOUND = asset.sound("bass-swoop") -- SFX `0xE1`
local HEAT_PILLAR_SOUND = asset.sound("heat-pillar") -- SFX `0x80`
local FLAME_SOUND = asset.sound("flamethrower") -- AE2E Act58_LavaDrag: SFX `0x82`
local VORTEX_OPEN_SOUND = asset.sound("vortex-open") -- SFX `0x11B`
local THROW_SOUND = asset.sound("minibomb-throw") -- SFX `0x77`

local SOLID_PANEL = 0x10
local OCCUPIED_PANEL = 0x3F880080

local function actor_on_panel(px: number, py: number): boolean
    for s = 0, 1 do
        for _, a in battle.alive_actors(s) do
            if a.panel_x == px and a.panel_y == py and not a:status("dead") then
                return true
            end
        end
    end
    return false
end

local function random_enemy_panel(side: number, free_only: boolean): (number?, number?)
    local opp_side = bit32.bxor(side, 1)
    local list: { number } = {}
    for y = 1, 3 do
        for x = 1, 6 do
            local p = field.panel(x, y)
            if p and p.alliance == opp_side and p.kind ~= "missing" then
                if not free_only or field.check(x, y, SOLID_PANEL, OCCUPIED_PANEL) then
                    table.insert(list, bit32.bor(x, bit32.lshift(y, 4)))
                end
            end
        end
    end
    if #list == 0 then
        if free_only then
            return nil, nil
        end
        local opp = battle.player(opp_side)
        if opp then
            return opp.panel_x, opp.panel_y
        end
        return if side == 0 then 5 else 2, 2
    end
    local pick = list[(battle.rng_positive() % #list) + 1]
    return bit32.band(pick, 7), bit32.rshift(pick, 4)
end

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
--    Class-1 `40`-HP `"04-16"` bomber obstacle (`6000`f) at `(mm.x + facing, mm.y)`;
--    in real-time hops forward (`20`f arc `SFX 0xF3`, `30`f pause), dealing `40` Heat contact dmg
--    and breaking unoccupied solid panels (`field.break_empty`, `SFX 0x95`)!
-- =============================================================================
type LineOutObjState = { hopping: boolean, tick: number, start_x_pos: number, atk_dmg: number }

local LINEOUT_OBJ = new.kind {
    id = "field/lineout-bomber",
    pool = "attack",
    state = { hopping = "bool", tick = "u8", start_x_pos = "i32", atk_dmg = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: LineOutObjState
            me.visible = true
            local sp = me.sprite
            sp:load(LINEOUT_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 40, 40
            me.timer = 6000
            s.hopping = false
            s.tick = 15
            s.atk_dmg = me.damage
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.attack_object, collision.everything, 3)
            me.collision:set_hit_effect(sparks.fire)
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
            if battle.over() or me.hp <= 0 then
                c:set_region(nil)
                obstacle.unregister(me)
                battle.effect(me.pos, PUFF_FX)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if bit32.btest(raw_flags, 0x3F800000) then
                c:set_region(nil)
                obstacle.unregister(me)
                battle.effect(me.pos, BLAST_FX)
                battle.play_sound(BLAST_SOUND)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local s = me.state :: LineOutObjState
            if not s.hopping then
                if not field.solid(me.panel_x, me.panel_y) then
                    c:set_region(nil)
                    obstacle.unregister(me)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                s.tick -= 1
                if s.tick == 0 then
                    if field.break_empty(me.panel_x, me.panel_y) then
                        battle.play_sound(STONE_BREAK_SOUND)
                    end
                    local nx = me.panel_x + me.facing
                    if not field.valid(nx, me.panel_y) then
                        c:set_region(nil)
                        obstacle.unregister(me)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                    s.hopping = true
                    s.tick = 0
                    s.start_x_pos = me.pos.x
                    me.future_panel_x = nx
                    battle.play_sound(LINEOUT_HOP_SOUND)
                end
            else
                s.tick += 1
                local dx_step = 2 * me.facing -- 20f * 2 px/f = 40 px (1 panel)
                local arc_z = (100 - (s.tick - 10) * (s.tick - 10)) * 0x2000
                me.pos = Vec3.new(int.i32(s.start_x_pos + s.tick * dx_step * 0x10000), me.pos.y, math.max(0, arc_z))
                if s.tick >= 20 then
                    me.panel_x = me.panel_x + me.facing
                    me.future_panel_x = me.panel_x
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                    c.panel_x = me.panel_x
                    if not field.solid(me.panel_x, me.panel_y) then
                        c:set_region(nil)
                        obstacle.unregister(me)
                        battle.effect(me.pos, PUFF_FX)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                    s.hopping = false
                    s.tick = 30
                end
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
                if field.valid(sx, ry) and field.check(sx, ry, SOLID_PANEL, OCCUPIED_PANEL) then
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
                else
                    battle.play_sound(FIZZLE_SHOT_SOUND)
                end
                me.timer = 20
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

-- =============================================================================
-- 3. TimeBom1..3 (Chips 88..90, `Dim06` `0x080C3874` -> `0x08008B8C` -> `Atk29` `0x080AA770`):
--    Class-1 (`1`/side summon, `0x080861BE`) `40/60/80`-HP (`0x080C3990`) `"10-05"` `pal 0/1/2` obstacle
--    spawned on frontmost enemy column with free panels; `210`f real-time countdown (`3×60f + 30f`),
--    blasts all panels of whichever side owns `(bx, by)`!
-- =============================================================================
local function frontmost_enemy_free_panel(side: number): (number?, number?)
    local opp_side = bit32.bxor(side, 1)
    local start_x, end_x, step_x = if side == 0 then 1 else 6, if side == 0 then 6 else 1, if side == 0 then 1 else -1
    local x = start_x
    while (step_x > 0 and x <= end_x) or (step_x < 0 and x >= end_x) do
        local rows: { number } = {}
        for y = 1, 3 do
            local p = field.panel(x, y)
            if p and p.alliance == opp_side and field.check(x, y, SOLID_PANEL, OCCUPIED_PANEL) then
                table.insert(rows, y)
            end
        end
        if #rows > 0 then
            local ry = rows[(battle.rng_positive() % #rows) + 1]
            return x, ry
        end
        x += step_x
    end
    return nil, nil
end

type TimeBomState = { sub: number, ticks: number, init_hp: number, tier: number }

local TIMEBOM_OBJ = new.kind {
    id = "field/timebomb",
    pool = "attack",
    state = { sub = "u8", ticks = "u16", init_hp = "u16", tier = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: TimeBomState
            me.visible = true
            local sp = me.sprite
            sp:load(TIMEBOMB_SPRITE)
            -- AE2E `Atk29` (`0x080AA790`): TimeBom1..3 all use `"10-05"` pal `0` (`10-05` only has 2 palettes)
            -- and `SpriteNoMirrorFlip` (`0x080AA7C2`) so countdown digits never mirror on Console 1!
            sp.palette = 0
            sp.shadow = "ground"
            sp:set_flip(0)
            looks.by_console(sp, "hflip", false, true)
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            local hp = if s.init_hp > 0 then s.init_hp else 40
            me.hp, me.max_hp = hp, hp
            me.timer = 6000
            s.sub = 0
            s.ticks = 60
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.neutral_object, collision.everything, 3)
            me.collision.self_damage = 0
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(TICK_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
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
            local s = me.state :: TimeBomState
            s.ticks -= 1
            if s.ticks == 0 then
                if s.sub < 2 then
                    s.sub += 1
                    s.ticks = 60
                    me.anim, me.anim_loaded = 1 + s.sub, 0xFF
                    battle.play_sound(TICK_SOUND)
                elseif s.sub == 2 then
                    s.sub = 3
                    s.ticks = 30
                    me.anim, me.anim_loaded = 4, 0xFF
                    battle.play_sound(LAST_TICK_SOUND)
                else
                    local cur_p = field.panel(me.panel_x, me.panel_y)
                    local target_side = if cur_p then cur_p.alliance else bit32.bxor(me.alliance, 1)
                    local atk_side = bit32.bxor(target_side, 1)
                    me.alliance = atk_side
                    local area = regions.other_area[atk_side]
                    hitbox.spawn(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0, -- Null (`AE2E` `0x080AA968`)!
                        z = 0,
                        region = area,
                        hit_effect = sparks.blast,
                        target = collision.hits_both_sides,
                        self_type = collision.piercing,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    battle.region_effects(me.panel_x, me.panel_y, area, atk_side, BLAST_FX, 0)
                    battle.play_sound(BIG_BLAST_SOUND)
                    battle.shake_camera(1, 30)
                    c:set_region(nil)
                    obstacle.unregister(me)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type TimeBomCtrlState = { bonus: number, hp: number, tier: number }

local TIMEBOM_CTRL = new.kind {
    id = "field/timebomb-controller",
    pool = "effect",
    state = { bonus = "u16", hp = "u16", tier = "u8" },
    update = dimming_chips.phases {
        name = "TimeBomb",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local s = me.state :: TimeBomCtrlState
                local rx, ry = frontmost_enemy_free_panel(me.alliance)
                if rx and ry and field.valid(rx, ry) and field.check(rx, ry, SOLID_PANEL, OCCUPIED_PANEL) then
                    local o = battle.spawn(TIMEBOM_OBJ)
                    if o then
                        o.panel_x, o.panel_y = rx, ry
                        o.alliance, o.flip = me.alliance, me.flip
                        o.hp, o.max_hp = s.hp, s.hp
                        local ts = o.state :: TimeBomState
                        ts.init_hp = s.hp
                        ts.tier = s.tier
                        o:set_damage_word(dimming_chips.damage_plus(me, s.bonus))
                        o.run_while_dimmed = true
                        obstacle.register(o, me.alliance, 1)
                    end
                else
                    battle.play_sound(FIZZLE_SHOT_SOUND)
                end
                me.timer = 20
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

-- =============================================================================
-- 4. Mine (Chip 94, `Dim29` `0x080C6318` -> `Atk78` `0x080B58C4`):
--    Class-0 `1`-HP `"0c-1f"` trap on random unoccupied solid enemy panel:
--    - Runs a `120`f (`60` hops × `2`f, `SFX 0xB1` each hop) panel-roulette animation across all valid
--      unoccupied enemy panels while dimmed (`run_while_dimmed = true`), then locks onto the chosen
--      panel and immediately turns invisible (`visible = false`, `run_while_dimmed = false`) before
--      battle resumes (`Dim29` `0x080C6400..0x080C641E`)!
--    - Explodes for `300` Null (`SFX 0x76`, `14-16` blast) when stepped on by any grounded non-floating actor.
-- =============================================================================
type MineObjState = { hops_left: number, step_ticks: number, cursor: number, seed: number, target_x: number, target_y: number }

local function collect_enemy_mine_panels(side: number): { { number } }
    local opp_side = bit32.bxor(side, 1)
    local out: { { number } } = {}
    for py = 1, 3 do
        for px = 1, 6 do
            local p = field.panel(px, py)
            if p and p.alliance == opp_side and field.check(px, py, SOLID_PANEL, OCCUPIED_PANEL) then
                table.insert(out, { px, py })
            end
        end
    end
    return out
end

local MINE_OBJ = new.kind {
    id = "field/mine-trap",
    pool = "attack",
    state = { hops_left = "u8", step_ticks = "u8", cursor = "u8", seed = "u16", target_x = "u8", target_y = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: MineObjState
            me.visible = true
            me.run_while_dimmed = true
            local sp = me.sprite
            sp:load(MINE_SPRITE)
            sp.shadow = "with_sprite"
            looks.by_console(sp, "hflip", false, true) -- AE2E `0x080B590A`: `SpriteNoMirrorFlip`
            me.anim, me.anim_loaded = 0, 0xFF
            me.hp, me.max_hp = 1, 1
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.timer = 6000
            s.hops_left = 60
            s.step_ticks = 2
            s.cursor = 0
            me:set_lifecycle("update")
            if battle.dimmed() then
                me:update_sprite_while_dimmed()
            else
                me:update_sprite()
            end
        elseif l == "update" then
            if battle.over() or me.hp == 0 or not field.solid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me.visible = false
                me.run_while_dimmed = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: MineObjState
            if s.hops_left > 0 then
                -- AE2E `Atk78` (`0x080B59D6..0x080B5A30`): hop every `2`f (`60` hops = `120`f) while dimmed!
                s.step_ticks -= 1
                if s.step_ticks == 0 then
                    s.step_ticks = 2
                    s.hops_left -= 1
                    if s.hops_left == 0 then
                        me.panel_x, me.panel_y = s.target_x, s.target_y
                        me:set_coordinates_from_panel()
                        me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                        -- Lock in & hide (`0x080B59F2`: clears VISIBLE `0x02` and RUN_WHILE_DIMMED `0x10`)!
                        me.visible = false
                        me.run_while_dimmed = false
                    else
                        local cands = collect_enemy_mine_panels(me.alliance)
                        if #cands > 0 then
                            s.cursor = (s.cursor + 1) % #cands
                            local pick = cands[((s.cursor + s.seed) % #cands) + 1]
                            me.panel_x, me.panel_y = pick[1], pick[2]
                            me:set_coordinates_from_panel()
                            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                        end
                        battle.play_sound(MINE_ARM_SOUND)
                    end
                end
                if battle.dimmed() then
                    me:update_sprite_while_dimmed()
                else
                    me:update_sprite()
                end
                return
            end
            if battle.dimmed() then
                return
            end
            for side = 0, 1 do
                for _, actor in battle.alive_actors(side) do
                    if
                        actor.panel_x == me.panel_x
                        and actor.panel_y == me.panel_y
                        and not actor:status("dead")
                        and not actor:status("air_shoe")
                        and not actor:status("float_shoe")
                        and actor.pos.z <= 0
                    then
                        hitbox.spawn(me, {
                            panel_x = me.panel_x,
                            panel_y = me.panel_y,
                            element = 0,
                            z = 0,
                            region = regions.single,
                            hit_effect = sparks.blast,
                            target = collision.hits_both_sides,
                            self_type = collision.mine,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                        battle.effect(me.pos, MINE_BLAST_FX)
                        battle.play_sound(BLAST_SOUND)
                        obstacle.unregister(me)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                end
            end
            me.timer -= 1
            if me.timer <= 0 then
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
            end
        else
            me:destroy()
        end
    end,
}

local MINE_CTRL = new.kind {
    id = "field/mine-controller",
    pool = "effect",
    state = { bonus = "u16" },
    update = dimming_chips.phases {
        name = "Mine",
        hidden = false,
        effect = function(me: Object)
            if me.phase_init == 0 then
                local s = me.state :: { bonus: number }
                local rx, ry = random_enemy_panel(me.alliance, true)
                if rx and ry then
                    local o = battle.spawn(MINE_OBJ)
                    if o then
                        o.panel_x, o.panel_y = rx, ry
                        o.alliance, o.flip = me.alliance, me.flip
                        o.hp, o.max_hp = 1, 1
                        o.run_while_dimmed = true
                        o:set_damage_word(dimming_chips.damage_plus(me, s.bonus))
                        local ms = o.state :: MineObjState
                        ms.target_x, ms.target_y = rx, ry
                        ms.seed = bit32.band(battle.rng(), 0xFF)
                        obstacle.register(o, me.alliance, 1)
                        obstacle.unregister(o)
                        obstacle.register(o, me.alliance, 0)
                        me.related2 = o
                    end
                    battle.play_sound(MINE_ARM_SOUND)
                    me.timer = 30
                else
                    battle.play_sound(FIZZLE_SHOT_SOUND)
                    me.timer = 30
                end
                me.phase_init = 4
            end
            -- AE2E `Dim29` (`0x080C6400..0x080C6404`): hold dimming while Mine is still in roulette (`run_while_dimmed`)!
            local mine = me.related2
            if mine and mine.active and mine.run_while_dimmed then
                return
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t <= 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

-- =============================================================================
-- 5. FrntSnsr (95) & DblSnsr (96) (`Dim2B` `0x080C65A8` -> `Atk7D` `0x080B6214`):
--    Class-1 `30`-HP `"0c-32"` obstacle (`3000`f, sight `"1c-33"`):
--    - `FrntSnsr` scans `(facing, 0)` straight ahead!
--    - `DblSnsr` scans ONLY the two 45° forward diagonals `(facing, -1)` & `(facing, +1)` (NOT `dy == 0`)!
-- =============================================================================
type SensorState = { double_diag: boolean, fire_delay: number, hit_x: number, hit_y: number }

type SensorRayState = { dx: number, dy: number, step_t: number, life_t: number, spawned_next: boolean, hit_done: boolean }

local SENSOR_PULSE_KIND = new.kind {
    id = "field/sensor-pulse",
    pool = "effect",
    state = { dx = "i8", dy = "i8", step_t = "u8", life_t = "u8", spawned_next = "bool", hit_done = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: SensorRayState
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SENSOR_PULSE_SPRITE)
            sp.shadow = "with_sprite"
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            s.step_t = 4
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                return
            end
            s.step_t -= 1
            if s.step_t <= 0 then
                s.step_t = 4
                me.panel_x += s.dx
                me.panel_y += s.dy
                if not field.valid(me.panel_x, me.panel_y) then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local SENSOR_WAVE_KIND: Kind
SENSOR_WAVE_KIND = new.kind {
    id = "field/sensor-wave",
    pool = "attack",
    state = { dx = "i8", dy = "i8", step_t = "u8", life_t = "u8", spawned_next = "bool", hit_done = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: SensorRayState
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(EXPLOSION_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.impact)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(BLAST_SOUND)
            s.step_t = 4
            s.life_t = 16
            s.spawned_next = false
            s.hit_done = false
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
            if not s.hit_done and c.hit_flags ~= 0 then
                me:hit_spark()
                s.hit_done = true
                c:set_region(nil)
            end
            if battle.dimmed() then
                if not s.hit_done then
                    c:present()
                end
                return
            end
            if not s.spawned_next then
                s.step_t -= 1
                if s.step_t <= 0 then
                    s.spawned_next = true
                    local nx, ny = me.panel_x + s.dx, me.panel_y + s.dy
                    if field.valid(nx, ny) then
                        local w = battle.spawn(SENSOR_WAVE_KIND)
                        if w then
                            w.panel_x, w.panel_y = nx, ny
                            w.alliance, w.flip = me.alliance, me.flip
                            w.element = 0
                            w:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                            local ws = w.state :: SensorRayState
                            ws.dx, ws.dy = s.dx, s.dy
                        end
                    end
                end
            end
            s.life_t -= 1
            if s.life_t <= 0 then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if not s.hit_done then
                c:present()
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function spawn_sensor_pulse(me: Object, dx: number, dy: number)
    local px, py = me.panel_x + dx, me.panel_y + dy
    if not field.valid(px, py) then
        return
    end
    local p = battle.spawn(SENSOR_PULSE_KIND)
    if p then
        p.panel_x, p.panel_y = px, py
        p.alliance, p.flip = me.alliance, me.flip
        local ps = p.state :: SensorRayState
        ps.dx, ps.dy = dx, dy
    end
end

local function spawn_sensor_wave(me: Object, dx: number, dy: number)
    local px, py = me.panel_x + dx, me.panel_y + dy
    if not field.valid(px, py) then
        return
    end
    local w = battle.spawn(SENSOR_WAVE_KIND)
    if w then
        w.panel_x, w.panel_y = px, py
        w.alliance, w.flip = me.alliance, me.flip
        w.element = 0
        w:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
        local ws = w.state :: SensorRayState
        ws.dx, ws.dy = dx, dy
    end
end

type SensorState = { double_diag: boolean, fire_delay: number, deploy_ticks: number }

local SENSOR_OBJ = new.kind {
    id = "field/sensor",
    pool = "attack",
    state = { double_diag = "bool", fire_delay = "u8", deploy_ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SENSOR_SPRITE)
            sp.shadow = "ground"
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 30, 30
            me.timer = 3000
            local s = me.state :: SensorState
            s.fire_delay = 0
            s.deploy_ticks = 14
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision.self_damage = 0
            me.collision:set_region(nil)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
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
            local s = me.state :: SensorState
            if s.deploy_ticks > 0 then
                s.deploy_ticks -= 1
                if s.deploy_ticks == 0 then
                    me.anim, me.anim_loaded = if s.double_diag then 2 else 1, 0xFF
                    c:set_region(regions.single)
                    c:present()
                end
                me:update_sprite()
                return
            end
            if s.fire_delay > 0 then
                me.sprite.white = true
                s.fire_delay -= 1
                if s.fire_delay == 0 then
                    if not s.double_diag then
                        spawn_sensor_wave(me, me.facing, 0)
                    else
                        spawn_sensor_wave(me, me.facing, -1)
                        spawn_sensor_wave(me, me.facing, 1)
                    end
                    c:set_region(nil)
                    obstacle.unregister(me)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                c:present()
                me:update_sprite()
                return
            end
            if me.timer % 24 == 0 then
                if not s.double_diag then
                    spawn_sensor_pulse(me, me.facing, 0)
                else
                    spawn_sensor_pulse(me, me.facing, -1)
                    spawn_sensor_pulse(me, me.facing, 1)
                end
            end
            local opp_side = bit32.bxor(me.alliance, 1)
            for _, opp in battle.alive_actors(opp_side) do
                local dx = (opp.panel_x - me.panel_x) * me.facing
                local dy = math.abs(opp.panel_y - me.panel_y)
                -- AE2E `0x080B6404`: DblSnsr scans ONLY 45° forward diagonals (`dx > 0 and dy == dx`)!
                local match = if s.double_diag then (dx > 0 and dy == dx) else (dx > 0 and dy == 0)
                if match and not opp:status("dead") then
                    me.sprite.white = true
                    s.fire_delay = 8
                    c:present()
                    me:update_sprite()
                    return
                end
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

type SensorCtrlState = { bonus: number, double_diag: boolean }

local SENSOR_CTRL = new.kind {
    id = "field/sensor-controller",
    pool = "effect",
    state = { bonus = "u16", double_diag = "bool" },
    update = dimming_chips.phases {
        name = "Sensor",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local s = me.state :: SensorCtrlState
                local user = me.related1 or battle.player(me.alliance)
                local dir = if me.alliance == 0 then 1 else -1
                local tx = (if user then user.panel_x else me.panel_x) + dir
                local ty = if user then user.panel_y else me.panel_y
                if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, OCCUPIED_PANEL) then
                    local o = battle.spawn(SENSOR_OBJ)
                    if o then
                        o.panel_x, o.panel_y = tx, ty
                        o.alliance, o.flip = me.alliance, me.flip
                        o:set_damage_word(dimming_chips.damage_plus(me, s.bonus))
                        o.run_while_dimmed = true
                        ;(o.state :: SensorState).double_diag = s.double_diag
                        obstacle.register(o, me.alliance, 1)
                    end
                    battle.play_sound(FADE_SOUND)
                else
                    battle.play_sound(FIZZLE_SHOT_SOUND)
                end
                me.timer = 20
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

-- AE2E `Eff29[0]` (`0x080BD558`): `"10-03"` `anim 0`, `z_off = -32` rain curtain attached to `CLOUD_OBJ`.
local CLOUD_RAIN_CURTAIN_OBJ = new.kind {
    id = "field/cloud-rain-curtain",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(RAIN_CURTAIN_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.dimmed() then
                return
            end
            local owner = me.related1
            if battle.over() or not owner or not owner.active or owner.lifecycle == "destroy" then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local op = owner.pos
            me.pos = Vec3.new(op.x, op.y, math.max(0, int.i32(op.z - 0x20_0000)))
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

-- AE2E `Atk52` (`0x080AF640`): per-tier vertical bob period (`80/60/40`f) & speed (`0x4CCC / 0x6666 / 0x9999` px/f).
local CLOUD_BOB_PERIOD: { [number]: number } = { [1] = 80, [2] = 60, [3] = 40 }
local CLOUD_BOB_SPEED: { [number]: number } = { [1] = 0x4CCC, [2] = 0x6666, [3] = 0x9999 }

type CloudObjState = {
    tier: number,
    stage: number, -- 0=drifting (`anim 0`), 1=charging (`anim 1`, 12f), 2=raining (`anim 2`, 300f)
    stage_ticks: number,
    check_ticks: number,
    bob_ticks: number,
    sfx_ticks: number,
    row_dir: number,
    last_row: number,
}

local CLOUD_OBJ = new.kind {
    id = "field/rain-cloud",
    pool = "attack",
    state = {
        tier = "u8",
        stage = "u8",
        stage_ticks = "u16",
        check_ticks = "u8",
        bob_ticks = "u8",
        sfx_ticks = "u8",
        row_dir = "i8",
        last_row = "u8",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: CloudObjState
            me.visible = true
            local sp = me.sprite
            sp:load(RAIN_CLOUD_SPRITE)
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            -- AE2E `Atk52` (`0x080AF688`): `"10-02"` has ONLY 1 palette (`pal 0`); never set `tier - 1`!
            sp.palette = 0
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x38_0000)
            me.hp, me.max_hp = 32000, 32000
            s.stage = 0
            s.stage_ticks = 0
            s.check_ticks = 1
            s.bob_ticks = CLOUD_BOB_PERIOD[s.tier] or 80
            s.sfx_ticks = 15
            s.row_dir = 1
            s.last_row = 0
            battle.play_sound(CLOUD_SPAWN_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() or me.hp == 0 then
                local curtain = me.related1
                if curtain and curtain.active then
                    curtain.visible = false
                    curtain:set_lifecycle("destroy")
                end
                me.related1 = nil
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                return
            end
            local s = me.state :: CloudObjState
            if s.stage == 0 then
                -- Drift forward at `4 px/f`; every `10`f (starting tick `1`) check if aligned with an enemy column!
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x + me.facing * 0x04_0000), p.y, p.z)
                me:set_panel_from_coordinates()
                s.check_ticks -= 1
                if s.check_ticks <= 0 then
                    s.check_ticks = 10
                    if not field.valid(me.panel_x, me.panel_y) then
                        obstacle.unregister(me)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                    if column_has_enemy_panel(me.alliance, me.panel_x) then
                        me:set_coordinates_from_panel()
                        me.pos = Vec3.new(me.pos.x, me.pos.y, 0x38_0000)
                        me.anim, me.anim_loaded = 1, 0xFF
                        s.stage = 1
                        s.stage_ticks = 12 -- `10-02 anim 1` = `12`f darken/charge!
                    end
                end
                me:update_sprite()
                return
            elseif s.stage == 1 then
                s.stage_ticks -= 1
                if s.stage_ticks <= 0 then
                    -- Spawn attached `"10-03"` rain curtain (`Eff29[0]`) and enter `300`f rain phase (`anim 2`)!
                    local curtain = battle.spawn(CLOUD_RAIN_CURTAIN_OBJ, Vec3.new(me.pos.x, me.pos.y, math.max(0, int.i32(me.pos.z - 0x20_0000))))
                    if curtain then
                        curtain.alliance = me.alliance
                        curtain.related1 = me
                        me.related1 = curtain
                    end
                    me.anim, me.anim_loaded = 2, 0xFF
                    s.stage = 2
                    s.stage_ticks = 300
                    s.bob_ticks = CLOUD_BOB_PERIOD[s.tier] or 80
                    s.sfx_ticks = 15
                    s.last_row = 0
                end
                me:update_sprite()
                return
            end

            -- Stage 2: raining (`300`f), smooth vertical bobbing (`vy = 0x4CCC/0x6666/0x9999`), `1x1` Aqua hits!
            s.sfx_ticks -= 1
            if s.sfx_ticks <= 0 then
                s.sfx_ticks = 15
                battle.play_sound(CLOUD_RAIN_SOUND)
            end
            local speed = CLOUD_BOB_SPEED[s.tier] or 0x4CCC
            local pos = me.pos
            local _, top_y = field.center(me.panel_x, 1)
            local _, bot_y = field.center(me.panel_x, 3)
            local ny_coord = int.i32(pos.y + s.row_dir * speed)
            if ny_coord <= top_y then
                ny_coord = top_y
                s.row_dir = 1
            elseif ny_coord >= bot_y then
                ny_coord = bot_y
                s.row_dir = -1
            end
            me.pos = Vec3.new(pos.x, ny_coord, pos.z)
            me:set_panel_from_coordinates()
            me.panel_y = math.clamp(me.panel_y, 1, 3)

            if me.panel_y ~= s.last_row or s.stage_ticks % 15 == 0 then
                s.last_row = me.panel_y
                hitbox.spawn(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 2, -- aqua
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.aqua,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
            end

            s.bob_ticks -= 1
            if s.bob_ticks <= 0 then
                s.bob_ticks = CLOUD_BOB_PERIOD[s.tier] or 80
                local next_row = me.panel_y + s.row_dir
                if next_row < 1 or next_row > 3 then
                    s.row_dir = -s.row_dir
                end
            end

            s.stage_ticks -= 1
            if s.stage_ticks == 0 then
                local curtain = me.related1
                if curtain and curtain.active then
                    curtain.visible = false
                    curtain:set_lifecycle("destroy")
                end
                me.related1 = nil
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type MeteorFallState = { run_dim: boolean, phase: number, timer_t: number }

local METEOR_FALL_KIND = new.kind {
    id = "field/meteor-fall",
    pool = "attack",
    state = { run_dim = "bool", phase = "u8", timer_t = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: MeteorFallState
            me.visible = false
            me.run_while_dimmed = s.run_dim
            local sp = me.sprite
            sp:load(METEOR_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            s.phase = 0
            s.timer_t = 0
            me:set_lifecycle("update")
        elseif l == "update" then
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: MeteorFallState
            me.run_while_dimmed = s.run_dim
            if s.phase == 0 then
                if s.run_dim then
                    s.phase = 2
                    me.visible = true
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(int.i32(me.pos.x - me.facing * 0x100_0000), me.pos.y, 0x100_0000)
                    me:update_sprite_while_dimmed()
                    return
                else
                    s.phase = 1
                    s.timer_t = 30
                    if not battle.dimmed() then
                        field.highlight(me.panel_x, me.panel_y)
                    end
                    return
                end
            elseif s.phase == 1 then
                if battle.dimmed() then
                    return
                end
                field.highlight(me.panel_x, me.panel_y)
                s.timer_t -= 1
                if s.timer_t <= 0 then
                    s.phase = 2
                    me.visible = true
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(int.i32(me.pos.x - me.facing * 0x100_0000), me.pos.y, 0x100_0000)
                    battle.play_sound(SWOOP_SOUND)
                    me:update_sprite()
                end
                return
            end
            if battle.dimmed() and not s.run_dim then
                return
            end
            field.highlight(me.panel_x, me.panel_y)
            local p = me.pos
            local nz = math.max(0, int.i32(p.z - 0x10_0000))
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x10_0000), p.y, nz)
            if nz == 0 then
                local spec: HitboxSpec = {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 1, -- fire
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.fire,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 1,
                }
                if s.run_dim and battle.dimmed() then
                    hitbox.dim(me, spec)
                else
                    hitbox.spawn(me, spec)
                end
                local cx, cy = field.center(me.panel_x, me.panel_y)
                local fx = battle.effect(Vec3.new(cx, cy, 0), NAPALM_BLAST_FX)
                if fx and s.run_dim and battle.dimmed() then
                    fx.run_while_dimmed = true
                end
                battle.play_sound(BLAST_SOUND)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if s.run_dim and battle.dimmed() then
                me:update_sprite_while_dimmed()
            else
                me:update_sprite()
            end
        else
            me:destroy()
        end
    end,
}

type MeteorRodState = { shots_left: number, interval: number, wait: number, init_hp: number, blink_ticks: number, anim_ticks: number }

local METEOR_ROD_OBJ = new.kind {
    id = "field/meteor-rod",
    pool = "attack",
    state = { shots_left = "u8", interval = "u8", wait = "u8", init_hp = "u16", blink_ticks = "u8", anim_ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: MeteorRodState
            me.visible = true
            local sp = me.sprite
            sp:load(METEOR_ROD_SPRITE)
            sp.shadow = "ground"
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            local hp = if s.init_hp > 0 then s.init_hp else 40
            me.hp, me.max_hp = hp, hp
            s.wait = 10
            s.blink_ticks = 0
            s.anim_ticks = 13
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.neutral_object, collision.everything, 3)
            me.collision.self_damage = 0
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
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
            local s = me.state :: MeteorRodState
            if s.anim_ticks > 0 then
                s.anim_ticks -= 1
                if s.anim_ticks == 0 then
                    me.anim, me.anim_loaded = 1, 0xFF
                end
            end
            if s.blink_ticks > 0 then
                s.blink_ticks -= 1
                me.visible = (s.blink_ticks % 2 == 0)
                if s.blink_ticks == 0 then
                    c:set_region(nil)
                    obstacle.unregister(me)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                c:present()
                me:update_sprite()
                return
            end
            s.wait -= 1
            if s.wait == 0 then
                if s.shots_left > 0 then
                    s.shots_left -= 1
                    s.wait = s.interval
                    local tx, ty = random_enemy_panel(me.alliance, false)
                    local opp = battle.player(bit32.bxor(me.alliance, 1))
                    if opp and not opp:status("dead") and s.shots_left % 2 == 0 then
                        tx, ty = opp.panel_x, opp.panel_y
                    end
                    if tx and ty then
                        local m = battle.spawn(METEOR_FALL_KIND)
                        if m then
                            m.panel_x, m.panel_y = tx, ty
                            m.alliance, m.flip = me.alliance, me.flip
                            m.element = 1
                            m:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                            ;(m.state :: MeteorFallState).run_dim = false
                        end
                    end
                    if s.shots_left == 0 then
                        s.blink_ticks = 60
                    end
                else
                    s.blink_ticks = 60
                end
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type SummonPlaceCtrlState = {
    bonus: number,
    which: number, -- 0=satelit, 1=remobit, 2=cloud, 3=meteor_rod
    tier: number,
    shots: number,
    interval: number,
    hp: number,
}

local SUMMON_PLACE_CTRL = new.kind {
    id = "field/summon-place-controller",
    pool = "effect",
    state = { bonus = "u16", which = "u8", tier = "u8", shots = "u8", interval = "u8", hp = "u16" },
    update = dimming_chips.phases {
        name = "FieldSummonPlace",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local s = me.state :: SummonPlaceCtrlState
                local user = me.related1 or battle.player(me.alliance)
                local dir = if me.alliance == 0 then 1 else -1
                local tx = (if user then user.panel_x else me.panel_x) + dir
                local ty = if user then user.panel_y else me.panel_y
                local word = dimming_chips.damage_plus(me, s.bonus)
                if s.which == 0 then
                    if field.valid(tx, ty) then
                        local o = battle.spawn(SATELIT_OBJ)
                        if o then
                            o.panel_x, o.panel_y = tx, ty
                            o.alliance, o.flip = me.alliance, me.flip
                            o.element = 3
                            o:set_damage_word(word)
                            o.run_while_dimmed = true
                            ;(o.state :: SatelitObjState).tier = s.tier
                            obstacle.register(o, me.alliance, 1)
                        end
                        battle.play_sound(TRANSFORM_SOUND)
                    else
                        battle.play_sound(FIZZLE_SHOT_SOUND)
                    end
                elseif s.which == 1 then
                    if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, OCCUPIED_PANEL) then
                        local o = battle.spawn(REMOBIT_BOX_OBJ)
                        if o then
                            o.panel_x, o.panel_y = tx, ty
                            o.alliance, o.flip = me.alliance, me.flip
                            o.element = 3
                            o:set_damage_word(word)
                            o.run_while_dimmed = true
                            ;(o.state :: RemobitBoxState).tier = s.tier
                            obstacle.register(o, me.alliance, 1)
                        end
                    else
                        battle.play_sound(FIZZLE_SHOT_SOUND)
                    end
                elseif s.which == 2 then
                    if field.valid(tx, ty) then
                        local o = battle.spawn(CLOUD_OBJ)
                        if o then
                            o.panel_x, o.panel_y = tx, ty
                            o.alliance, o.flip = me.alliance, me.flip
                            o.element = 2
                            o:set_damage_word(word)
                            o.run_while_dimmed = true
                            ;(o.state :: CloudObjState).tier = s.tier
                            obstacle.register(o, me.alliance, 1)
                        end
                    else
                        battle.play_sound(FIZZLE_SHOT_SOUND)
                    end
                else
                    if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, OCCUPIED_PANEL) then
                        local o = battle.spawn(METEOR_ROD_OBJ)
                        if o then
                            o.panel_x, o.panel_y = tx, ty
                            o.alliance, o.flip = me.alliance, me.flip
                            o.element = 1
                            o:set_damage_word(word)
                            o.run_while_dimmed = true
                            local ms = o.state :: MeteorRodState
                            ms.shots_left = s.shots
                            ms.interval = s.interval
                            ms.init_hp = s.hp
                            obstacle.register(o, me.alliance, 1)
                        end
                        battle.play_sound(TRANSFORM_SOUND)
                    else
                        battle.play_sound(FIZZLE_SHOT_SOUND)
                    end
                end
                me.timer = 24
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

local function summon_place_hook(which: number, tier: number, shots: number, interval: number, hp: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(SUMMON_PLACE_CTRL, user, spec, true)
        if o then
            local s = o.state :: SummonPlaceCtrlState
            s.bonus = spec.bonus
            s.which = which
            s.tier = tier
            s.shots = shots
            s.interval = interval
            s.hp = hp
        end
        return o
    end
end

-- =============================================================================
-- 7. Dimming Meteors (`259`, `30` × `40` Heat) & Hole-Gated Summons (`LavaDrag`, `GodStone`, `OldWood` `Atk98` `0x080B9A6C`):
--    CRITICAL (`0x080B9B14`): `LavaDrag`, `GodStone`, and `OldWood` ALL drop `"0c-0e"` onto `(mm.x + facing, mm.y)`
--    and FIZZLE (`SFX 0x112`) unless `(mm.x + facing, mm.y)` is an UNOCCUPIED HOLE (`not field.solid`)!
-- =============================================================================
type MeteorsCtrlState = { bonus: number, spawned: number }

local METEORS_CTRL = new.kind {
    id = "field/meteors-secret-controller",
    pool = "effect",
    state = { bonus = "u16", spawned = "u8" },
    update = dimming_chips.phases {
        name = "Meteors",
        effect = function(me: Object)
            local s = me.state :: MeteorsCtrlState
            if me.phase_init == 0 then
                s.spawned = 0
                me.timer = 1
                me.phase_init = 4
            end
            me.timer -= 1
            if me.timer > 0 then
                return
            end
            if s.spawned < 30 then
                local idx = s.spawned
                s.spawned += 1
                local col_step = math.floor(idx / 3) % 3
                local tx = if me.alliance == 0 then (4 + col_step) else (3 - col_step)
                local ty = (idx % 3) + 1
                battle.play_sound(SWOOP_SOUND)
                local m = battle.spawn(METEOR_FALL_KIND)
                if m then
                    m.panel_x, m.panel_y = tx, ty
                    m.alliance, m.flip = me.alliance, me.flip
                    m.element = 1
                    m:set_damage_word(dimming_chips.damage_plus(me, s.bonus))
                    ;(m.state :: MeteorFallState).run_dim = true
                end
                me.timer = if s.spawned >= 30 then 20 else 10
                return
            end
            dimming_chips.done(me)
        end,
    },
}

-- AE2E `Act58_LavaDrag` (`0x080A5046`) attached flame breath (`10-62`, `anim 0` 8f loop, `SpriteNoShadow`, `flip = alliance ^ 1`).
local LAVADRAG_FLAME_KIND = new.kind {
    id = "field/lavadrag-flame",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.visible = true
            local sp = me.sprite
            sp:load(LAVADRAG_FLAME_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me.run_while_dimmed = true
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.dimmed() then
                return
            end
            local owner = me.related1
            if battle.over() or not owner or not owner.active or me.timer <= 0 then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me.timer -= 1
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

-- AE2E `Atk97_TowerEruption` (`0x080B9810`, `sub = 3`): `10-19` FireTower (`SpriteNoShadow`).
-- `30`f hidden telegraph highlighting panel -> `anim 0` (`6`f) + `SFX 0x80` -> `anim 1` (`60`f active `200` Fire) -> `anim 0` (`6`f).
type LavaTowerState = { stage: number, hit_done: boolean }

local LAVADRAG_TOWER_KIND = new.kind {
    id = "field/lavadrag-tower",
    pool = "attack",
    state = { stage = "u8", hit_done = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = false
            local sp = me.sprite
            sp:load(FIRE_TOWER_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.run_while_dimmed = true
            local s = me.state :: LavaTowerState
            s.stage = 0
            s.hit_done = false
            me.timer = 30
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.fire)
            me.collision:set_region(nil)
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: LavaTowerState
            if not s.hit_done and c.hit_flags ~= 0 then
                me:hit_spark()
                s.hit_done = true
                c:set_region(nil)
            end
            if s.stage == 0 then
                field.highlight(me.panel_x, me.panel_y)
                me.timer -= 1
                if me.timer <= 0 then
                    me.visible = true
                    me.anim, me.anim_loaded = 0, 0xFF
                    battle.play_sound(HEAT_PILLAR_SOUND)
                    s.stage = 1
                    me.timer = 6
                end
            elseif s.stage == 1 then
                me.timer -= 1
                if me.timer <= 0 then
                    me.anim, me.anim_loaded = 1, 0xFF
                    if not s.hit_done then
                        c:set_region(regions.single)
                    end
                    s.stage = 2
                    me.timer = 60
                end
            elseif s.stage == 2 then
                if not s.hit_done then
                    field.highlight(me.panel_x, me.panel_y)
                end
                me.timer -= 1
                if me.timer <= 0 then
                    c:set_region(nil)
                    me.anim, me.anim_loaded = 0, 0xFF
                    s.stage = 3
                    me.timer = 6
                end
            else
                me.timer -= 1
                if me.timer <= 0 then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            if c.region ~= nil then
                c:present()
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
        else
            me:destroy()
        end
    end,
}

type HoleSummonState = {
    bonus: number,
    mode: number, -- 1=lavadrag, 2=godstone, 3=oldwood
    stage: number,
    tx: number,
    ty: number,
    shots_left: number,
    sfx_t: number,
}

type GodStonePortalState = { ticks: number }

local GODSTONE_PORTAL_KIND = new.kind {
    id = "field/godstone-portal",
    pool = "effect",
    state = { ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: GodStonePortalState
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(GODSTONE_PORTAL_SPRITE)
            sp.shadow = "ground"
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.run_while_dimmed = true
            s.ticks = 30
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local owner = me.related1
            if battle.over() or not owner or not owner.active or owner.lifecycle == "destroy" then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if s.ticks > 0 then
                s.ticks -= 1
                if s.ticks == 0 then
                    me.anim, me.anim_loaded = 1, 0xFF
                end
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

local GODSTONE_ROCK_KIND = new.kind {
    id = "field/godstone-rock",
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
            sp:load(GODSTONE_ROCK_SPRITE)
            sp.shadow = "ground"
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x100_0000)
            me.run_while_dimmed = true
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            field.highlight(me.panel_x, me.panel_y)
            local p = me.pos
            local nz = math.max(0, int.i32(p.z - 0x08_0000))
            me.pos = Vec3.new(p.x, p.y, nz)
            if nz == 0 then
                hitbox.dim(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.breaking,
                    target = collision.hits_navis,
                    self_type = collision.thrown_break,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                local fx = battle.effect(Vec3.new(p.x, p.y, 0x10_0000), PUFF_FX)
                if fx then
                    fx.run_while_dimmed = true
                end
                battle.play_sound(STONE_BREAK_SOUND)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type OldWoodTowerState = { stage: number, hit_done: boolean }

local OLDWOOD_TOWER_KIND = new.kind {
    id = "field/oldwood-tower",
    pool = "attack",
    state = { stage = "u8", hit_done = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: OldWoodTowerState
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = false
            local sp = me.sprite
            sp:load(OLDWOOD_TOWER_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.run_while_dimmed = true
            s.stage = 0
            s.hit_done = false
            me.timer = 30
            me:set_lifecycle("update")
        elseif l == "update" then
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                if me.has_collision then
                    me.collision:remove()
                    me.collision:set_region(nil)
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if me.has_collision then
                local c = me.collision
                c:remove()
                if not s.hit_done and c.hit_flags ~= 0 then
                    me:hit_spark()
                    s.hit_done = true
                    c:set_region(nil)
                end
            end
            if s.stage == 0 then
                field.highlight(me.panel_x, me.panel_y)
                me.timer -= 1
                if me.timer <= 0 then
                    s.stage = 1
                    me.visible = true
                    me.anim, me.anim_loaded = 0, 0xFF
                    battle.play_sound(FROST_CHIME_SOUND)
                    me.timer = 11
                    me:update_sprite_while_dimmed()
                end
                return
            elseif s.stage == 1 then
                me.timer -= 1
                if me.timer <= 0 then
                    s.stage = 2
                    me.anim, me.anim_loaded = 1, 0xFF
                    if me:create_collision() then
                        me:setup_collision(collision.attack, collision.hits_navis, 3)
                        me.collision:set_hit_effect(sparks.wood)
                        me.collision:set_region(regions.single)
                    end
                    me.timer = 8
                end
            elseif s.stage == 2 then
                if not s.hit_done then
                    field.highlight(me.panel_x, me.panel_y)
                end
                me.timer -= 1
                if me.timer <= 0 then
                    if me.has_collision then
                        me.collision:set_region(nil)
                    end
                    s.stage = 3
                    me.anim, me.anim_loaded = 2, 0xFF
                    me.timer = 10
                end
            else
                me.timer -= 1
                if me.timer <= 0 then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            if s.stage == 2 and not s.hit_done and me.has_collision then
                me.collision:present()
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type HoleSummonState = {
    bonus: number,
    mode: number,
    stage: number,
    tx: number,
    ty: number,
    shots_left: number,
    sfx_t: number,
    panel_count: number,
    panel_idx: number,
    targets: { number },
}

local HOLE_SUMMON_CTRL = new.kind {
    id = "field/hole-summon-controller",
    pool = "effect",
    state = {
        bonus = "u16",
        mode = "u8",
        stage = "u8",
        tx = "i8",
        ty = "i8",
        shots_left = "u8",
        sfx_t = "u8",
        panel_count = "u8",
        panel_idx = "u8",
        targets = "u8[18]",
    },
    update = dimming_chips.phases {
        name = "HoleSummon",
        effect = function(me: Object)
            local s = me.state :: HoleSummonState
            if me.phase_init == 0 then
                local user = me.related1 or battle.player(me.alliance)
                local dir = if me.alliance == 0 then 1 else -1
                s.tx = (if user then user.panel_x else me.panel_x) + dir
                s.ty = if user then user.panel_y else me.panel_y
                s.stage = 0
                s.sfx_t = 0
                s.panel_count = 0
                s.panel_idx = 0
                battle.play_sound(SUMMON_SEED_SOUND)
                if field.valid(s.tx, s.ty) then
                    local cx, cy = field.center(s.tx, s.ty)
                    local fx = battle.effect(Vec3.new(cx, cy, 0x20_0000), SUMMON_SEED_FX)
                    if fx then
                        fx.run_while_dimmed = true
                    end
                end
                me.timer = 16
                me.phase_init = 4
                return
            end
            -- Tick LavaDrag repeated flame SFX every 15f during the 90f breath (`0x080A506E..0x080A507C`).
            if s.mode == 1 and s.stage == 3 then
                s.sfx_t += 1
                if s.sfx_t >= 15 then
                    s.sfx_t = 0
                    battle.play_sound(FLAME_SOUND)
                end
            elseif (s.mode == 2 or s.mode == 3) and s.stage == 1 and me.visible then
                -- AE2E `Act5A` (`0x080A573A`) / `Act5B` (`0x080A590A`): 32f mosaic + alpha fade-in (`31..0`).
                local m = math.floor(math.max(0, me.timer - 1) / 2)
                me.sprite.mosaic = if m > 0 then m else nil
                me.sprite.alpha = if m > 0 then (16 - m) else nil
            elseif (s.mode == 2 or s.mode == 3) and s.stage == 5 and me.visible then
                -- AE2E `Act5A` / `Act5B` (`0x080A59C0`): 32f mosaic + alpha fade-out (`0..31`).
                local elapsed = 32 - me.timer
                local m = math.floor(math.max(0, elapsed) / 2)
                me.sprite.mosaic = if m > 0 then m else nil
                me.sprite.alpha = math.max(1, 16 - m)
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
            me.timer -= 1
            if me.timer > 0 then
                return
            end
            local word = dimming_chips.damage_plus(me, s.bonus)
            local dmg = bit32.band(word, 0xFFFF)
            local stam = bit32.rshift(word, 16)
            if s.stage == 0 then
                -- AE2E `Atk98` (`0x080B9B14`): MUST be a valid, UNOCCUPIED HOLE (`not field.solid(tx, ty)`)!
                if not field.valid(s.tx, s.ty) or field.solid(s.tx, s.ty) or actor_on_panel(s.tx, s.ty) then
                    battle.play_sound(GUARD_CLANG_SOUND)
                    if field.valid(s.tx, s.ty) then
                        local cx, cy = field.center(s.tx, s.ty)
                        local fx = battle.effect(Vec3.new(cx, cy, 0), PUFF_FX)
                        if fx then
                            fx.run_while_dimmed = true
                        end
                    end
                    s.stage = 9
                    me.timer = 14
                    return
                end
                -- Summon actor directly on `(tx, ty)`!
                me.panel_x, me.panel_y = s.tx, s.ty
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                me.visible = true
                local sp = me.sprite
                if s.mode == 1 then
                    -- AE2E `Act58_LavaDrag` (`0x080A4F4A..0x080A4FF4`): `04-27` (`SpriteNoShadow`), `anim 1` (`19`f emerge),
                    -- `Eff00[0x4C]` (`10-61` lava splash), `SFX 0x92`, hold `40`f (`0x28`).
                    sp:load(LAVADRAG_SPRITE)
                    sp.shadow = "with_sprite"
                    sp:set_flip(bit32.bxor(me.alliance, 1))
                    me.anim, me.anim_loaded = 1, 0xFF
                    local fx = battle.effect(me.pos, LAVADRAG_SPLASH_FX)
                    if fx then
                        fx.run_while_dimmed = true
                    end
                    battle.play_sound(TRANSFORM_SOUND)
                    s.stage = 1
                    me.timer = 40
                elseif s.mode == 2 then
                    sp:load(GODSTONE_SPRITE)
                    sp.shadow = "ground"
                    sp:set_flip(bit32.bxor(me.alliance, 1))
                    me.anim, me.anim_loaded = 0, 0xFF
                    sp.mosaic = 15
                    sp.alpha = 1
                    battle.play_sound(FADE_SOUND)
                    s.shots_left = 3 + (battle.rng_positive() % 3)
                    s.stage = 1
                    me.timer = 32
                else
                    sp:load(OLDWOOD_SPRITE)
                    sp.shadow = "ground"
                    sp:set_flip(bit32.bxor(me.alliance, 1))
                    me.anim, me.anim_loaded = 0, 0xFF
                    sp.mosaic = 15
                    sp.alpha = 1
                    battle.play_sound(FADE_SOUND)
                    local opp_side = bit32.bxor(me.alliance, 1)
                    local list: { number } = {}
                    for py = 1, 3 do
                        for px = 1, 6 do
                            local p = field.panel(px, py)
                            if p and p.alliance == opp_side and field.solid(px, py) then
                                table.insert(list, bit32.bor(px, bit32.lshift(py, 4)))
                            end
                        end
                    end
                    for i = #list, 2, -1 do
                        local j = (battle.rng_positive() % i) + 1
                        list[i], list[j] = list[j], list[i]
                    end
                    s.panel_count = math.min(#list, 18)
                    for i = 1, s.panel_count do
                        s.targets[i] = list[i]
                    end
                    s.panel_idx = 0
                    s.stage = 1
                    me.timer = 32
                end
                me:update_sprite_while_dimmed()
                return
            elseif s.mode == 1 then
                -- LavaDrag (`Act58_LavaDrag` `0x080A5004..0x080A5158`):
                if s.stage == 1 then
                    -- Open mouth `anim 2` (`7`f)
                    me.anim, me.anim_loaded = 2, 0xFF
                    s.stage = 2
                    me.timer = 7
                elseif s.stage == 2 then
                    -- Roaring mouth `anim 3` (`2`f) -> `SFX 0x82` + `10-62` flame jet + `Atk97(sub=3)` FireTowers
                    -- across ALL solid enemy-owned panels in columns ahead of `(tx, ty)` (`0x080A510A..0x080A5150`)!
                    me.anim, me.anim_loaded = 3, 0xFF
                    battle.play_sound(FLAME_SOUND)
                    s.sfx_t = 0
                    local flame = battle.spawn(LAVADRAG_FLAME_KIND, me.pos)
                    if flame then
                        flame.related1 = me
                        flame.alliance, flame.flip = me.alliance, me.flip
                        flame.timer = 90
                        flame.run_while_dimmed = true
                    end
                    local opp_side = bit32.bxor(me.alliance, 1)
                    local dir = if me.alliance == 0 then 1 else -1
                    local col = s.tx + dir
                    while col >= 1 and col <= 6 do
                        for py = 3, 1, -1 do
                            local p = field.panel(col, py)
                            if p and p.alliance == opp_side and field.solid(col, py) then
                                local tw = battle.spawn(LAVADRAG_TOWER_KIND)
                                if tw then
                                    tw.panel_x, tw.panel_y = col, py
                                    tw.alliance, tw.flip = me.alliance, me.flip
                                    tw.element = 1 -- Fire
                                    tw:set_damage_word(word)
                                    tw.run_while_dimmed = true
                                end
                            end
                        end
                        col += dir
                    end
                    s.stage = 3
                    me.timer = 90
                elseif s.stage == 3 then
                    -- Close mouth `anim 4` (`6`f) -> hold `40`f (`0x080A508C..0x080A50A4`)
                    me.anim, me.anim_loaded = 4, 0xFF
                    s.stage = 4
                    me.timer = 46
                elseif s.stage == 4 then
                    -- Submerge into lava `anim 5` (`12`f, `0x080A50B6`)
                    me.anim, me.anim_loaded = 5, 0xFF
                    s.stage = 5
                    me.timer = 12
                else
                    me.visible = false
                    dimming_chips.done(me)
                    return
                end
                me:update_sprite_while_dimmed()
                return
            elseif s.stage == 1 then
                -- GodStone / OldWood finish mosaic fade-in -> hold `40`f (`0x080A5760` / `0x080A5930`)
                me.sprite.mosaic = nil
                me.sprite.alpha = nil
                s.stage = 2
                me.timer = 40
                return
            elseif s.stage == 2 then
                if s.mode == 2 then
                    if s.sfx_t == 0 then
                        s.sfx_t = 1
                        for _, py_off in { -1, 1 } do
                            local py = s.ty + py_off
                            if field.valid(s.tx, py) then
                                local pt = battle.spawn(GODSTONE_PORTAL_KIND)
                                if pt then
                                    pt.panel_x, pt.panel_y = s.tx, py
                                    pt.alliance, pt.flip = me.alliance, me.flip
                                    pt.related1 = me
                                end
                            end
                        end
                    end
                    -- GodStone (`Act5A` `0x080A566C`): drops `3..5` `150` Null Break boulders (`0c-3b`) from `z=256`!
                    s.shots_left -= 1
                    local rx, ry = random_enemy_panel(me.alliance, false)
                    local opp = battle.player(bit32.bxor(me.alliance, 1))
                    if opp and not opp:status("dead") and s.shots_left == 0 then
                        rx, ry = opp.panel_x, opp.panel_y
                    end
                    if rx and ry then
                        local rk = battle.spawn(GODSTONE_ROCK_KIND)
                        if rk then
                            rk.panel_x, rk.panel_y = rx, ry
                            rk.alliance, rk.flip = me.alliance, me.flip
                            rk.element = 0
                            rk:set_damage_word(word)
                        end
                    end
                    if s.shots_left == 0 then
                        s.stage = 4
                        me.timer = 40
                    else
                        me.timer = 20
                    end
                else
                    -- OldWood (`Act5B` `0x080A5858`): staggered `0c-0d` WoodTowers every `15`f -> `120`f hold!
                    if s.panel_idx < s.panel_count then
                        s.panel_idx += 1
                        local packed = s.targets[s.panel_idx]
                        local px, py = bit32.band(packed, 7), bit32.rshift(packed, 4)
                        local tw = battle.spawn(OLDWOOD_TOWER_KIND)
                        if tw then
                            tw.panel_x, tw.panel_y = px, py
                            tw.alliance, tw.flip = me.alliance, me.flip
                            tw.element = 4
                            tw:set_damage_word(int.u32(bit32.bor(dmg, bit32.lshift(stam, 16))))
                        end
                    end
                    if s.panel_idx < s.panel_count then
                        me.timer = 15
                    else
                        s.stage = 4
                        me.timer = 120
                    end
                end
                return
            elseif s.stage == 4 then
                s.stage = 5
                me.timer = 32
                return
            elseif s.stage == 5 then
                me.sprite.mosaic = nil
                me.sprite.alpha = nil
            end
            me.visible = false
            dimming_chips.done(me)
        end,
    },
}

local function hole_summon_hook(mode: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(HOLE_SUMMON_CTRL, user, spec, true)
        if o then
            local s = o.state :: HoleSummonState
            s.bonus = spec.bonus
            s.mode = mode
        end
        return o
    end
end

-- =============================================================================
-- 8. Non-Dimming Geyser (`103`, hole-only `3x3`!), Whirlpl (`109`, `120`f), Blckhole (`110`, `240`f)
-- =============================================================================
type ThrowTimer = { timer: number }

type GeyserBallState = { land_px: number, land_py: number, ticks_left: number, vz: number, stage2_wait: number }

local GEYSER_BALL_KIND = new.kind {
    id = "field/geyser-ball",
    pool = "attack",
    state = { land_px = "i8", land_py = "i8", ticks_left = "u8", vz = "i32", stage2_wait = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: GeyserBallState
            me.visible = true
            local sp = me.sprite
            sp:load(TIMEBOMB_SPRITE)
            sp.shadow = "ground"
            me.anim, me.anim_loaded = 0, 0xFF
            s.ticks_left = 43
            s.vz = 0x02_72EF
            s.stage2_wait = 0
            me.vel = Vec3.new(me.facing * 0x02_C800, 0, 0x02_72EF)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                return
            end
            local s = me.state :: GeyserBallState
            if s.stage2_wait > 0 then
                s.stage2_wait -= 1
                if s.stage2_wait == 0 then
                    hitbox.spawn(me, {
                        panel_x = s.land_px,
                        panel_y = s.land_py,
                        element = 2, -- aqua
                        z = 0,
                        region = regions.square,
                        hit_effect = sparks.aqua,
                        target = collision.hits_navis,
                        self_type = collision.thrown,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    battle.region_effects(s.land_px, s.land_py, regions.square, me.alliance, GEYSER_FX, 0)
                    battle.play_sound(FREEZE_SOUND)
                    me:set_lifecycle("destroy")
                end
                return
            end
            s.ticks_left -= 1
            if s.ticks_left > 0 then
                s.vz = int.i32(s.vz - 0x2800)
                local p = me.pos
                local nz = int.i32(p.z + s.vz)
                if nz > 0 then
                    me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, nz)
                    me:update_sprite()
                    return
                end
            end
            local lx, ly = s.land_px, s.land_py
            me.visible = false
            -- AE2E `Atk2F` (`0x080AB428`): erupts ONLY when `(lx, ly)` is a HOLE (`not field.solid(lx, ly)`)!
            if field.valid(lx, ly) and not field.solid(lx, ly) then
                hitbox.spawn(me, {
                    panel_x = lx,
                    panel_y = ly,
                    element = 2, -- aqua
                    z = 0,
                    region = regions.plus,
                    hit_effect = sparks.aqua,
                    target = collision.hits_navis,
                    self_type = collision.thrown,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.region_effects(lx, ly, regions.plus, me.alliance, GEYSER_FX, 0)
                battle.play_sound(GEYSER_SOUND)
                s.stage2_wait = 15
                return
            end
            if field.valid(lx, ly) then
                local cx, cy = field.center(lx, ly)
                battle.effect(Vec3.new(cx, cy, 0), PUFF_FX)
            end
            me:set_lifecycle("destroy")
        else
            me:destroy()
        end
    end,
}

local GEYSER_ACTION = new.action {
    id = "geyser/action",
    state = { timer = "u16" },
    update = function(me: Object, s: ThrowTimer)
        if me.step_init == 0 then
            me:set_animation(anims.BOMB_THROW)
            me:open_counter_window()
            me:set_status("using_action", true)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 7 then
            battle.play_sound(THROW_SOUND)
            local p = me.pos
            local origin = Vec3.new(int.i32(p.x + me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
            local g = battle.spawn(GEYSER_BALL_KIND, origin)
            if g then
                g.panel_x, g.panel_y = me.panel_x, me.panel_y
                g.alliance, g.flip = me.alliance, me.flip
                g.element = 2
                g:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                local gs = g.state :: GeyserBallState
                gs.land_px = me.panel_x + me.facing * 3
                gs.land_py = me.panel_y
            end
        elseif s.timer >= 22 then
            me:exit_attack()
        end
    end,
}

type VortexPitState = {
    land_px: number,
    land_py: number,
    ticks_left: number,
    vz: number,
    landed: boolean,
    strong: boolean,
    vortex_stage: number,
    stage_t: number,
}

local VORTEX_PIT_KIND = new.kind {
    id = "field/vortex-pit",
    pool = "attack",
    state = {
        land_px = "i8",
        land_py = "i8",
        ticks_left = "u8",
        vz = "i32",
        landed = "bool",
        strong = "bool",
        vortex_stage = "u8",
        stage_t = "u8",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: VortexPitState
            me.visible = true
            local sp = me.sprite
            sp:load(MAGBOMB_SPRITE)
            sp.shadow = "ground"
            sp:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            s.ticks_left = 43
            s.vz = 0x02_72EF
            s.landed = false
            s.vortex_stage = 0
            s.stage_t = 0
            me.vel = Vec3.new(me.facing * 0x02_C800, 0, 0x02_72EF)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() or (me.hp == 0 and (me.state :: VortexPitState).landed) then
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                return
            end
            local s = me.state :: VortexPitState
            if not s.landed then
                s.ticks_left -= 1
                if s.ticks_left > 0 then
                    s.vz = int.i32(s.vz - 0x2800)
                    local p = me.pos
                    local nz = int.i32(p.z + s.vz)
                    if nz > 0 then
                        me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, nz)
                        me:update_sprite()
                        return
                    end
                end
                local lx, ly = s.land_px, s.land_py
                if not field.valid(lx, ly) or not field.solid(lx, ly) then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                if not field.check(lx, ly, SOLID_PANEL, OCCUPIED_PANEL) then
                    -- Direct hit on occupied panel deals `10` Null damage!
                    hitbox.spawn(me, {
                        panel_x = lx,
                        panel_y = ly,
                        element = 0,
                        z = 0,
                        region = regions.single,
                        hit_effect = sparks.plain,
                        target = collision.hits_navis,
                        self_type = collision.thrown,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                -- Open Class-1 vortex pit (`120`f Whirlpl / `240`f Blckhole, `SFX 0x11B`)!
                me.panel_x, me.panel_y = lx, ly
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                local sp = me.sprite
                sp:load(VORTEX_SPRITE)
                sp.shadow = "with_sprite"
                sp.palette = if s.strong then 1 else 0
                sp:set_flip(me.alliance)
                me.anim, me.anim_loaded = 0, 0xFF
                me.hp, me.max_hp = 32000, 32000
                me.timer = if s.strong then 240 else 120
                s.vortex_stage = 0
                s.stage_t = 12
                obstacle.register(me, me.alliance, 1)
                battle.play_sound(VORTEX_OPEN_SOUND)
                s.landed = true
                me:update_sprite()
                return
            end

            if s.vortex_stage == 2 then
                s.stage_t -= 1
                if s.stage_t <= 0 then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me:update_sprite()
                return
            end
            if not field.solid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if s.vortex_stage == 0 then
                s.stage_t -= 1
                if s.stage_t <= 0 then
                    s.vortex_stage = 1
                    me.anim, me.anim_loaded = 1, 0xFF
                end
            end
            local opp_side = bit32.bxor(me.alliance, 1)
            for _, opp in battle.alive_actors(opp_side) do
                if opp.panel_x == me.panel_x and opp.panel_y == me.panel_y and not opp:status("dead") then
                    if opp.actor_type == "virus" then
                        opp:subtract_hp(opp.hp)
                    else
                        hitbox.spawn(me, {
                            panel_x = opp.panel_x,
                            panel_y = opp.panel_y,
                            element = 0,
                            z = 0,
                            region = regions.single,
                            hit_effect = sparks.heavy,
                            target = collision.hits_navis,
                            self_type = collision.attack,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                            status = statuses.immobilize_60,
                        })
                    end
                    obstacle.unregister(me)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
            end
            me.timer -= 1
            if me.timer <= 0 then
                obstacle.unregister(me)
                s.vortex_stage = 2
                s.stage_t = 9
                me.anim, me.anim_loaded = 2, 0xFF
                me:update_sprite()
                return
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function make_vortex_pit_action(id: string, strong: boolean): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ThrowTimer)
            if me.step_init == 0 then
                me:set_animation(anims.BOMB_THROW)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 7 then
                battle.play_sound(THROW_SOUND)
                local p = me.pos
                local origin = Vec3.new(int.i32(p.x + me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
                local v = battle.spawn(VORTEX_PIT_KIND, origin)
                if v then
                    v.panel_x, v.panel_y = me.panel_x, me.panel_y
                    v.alliance, v.flip = me.alliance, me.flip
                    v.element = 0
                    v:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    local vs = v.state :: VortexPitState
                    vs.land_px = me.panel_x + me.facing * 3
                    vs.land_py = me.panel_y
                    vs.strong = strong
                end
            elseif s.timer >= 22 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- Chip Definitions (30 chips)
-- =============================================================================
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

local function timebom_hook(hp: number, tier: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(TIMEBOM_CTRL, user, spec, true)
        if o then
            local s = o.state :: TimeBomCtrlState
            s.bonus = spec.bonus
            s.hp = hp
            s.tier = tier
        end
        return o
    end
end

local timebom1: Chip = {
    codes = { "C", "G", "K", "M", "Z", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 0,
    mb = 32,
    damage = 70,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = timebom_hook(40, 1),
}

local timebom2: Chip = {
    codes = { "F", "G", "K", "O", "Z", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 1,
    mb = 48,
    damage = 120,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = timebom_hook(60, 2),
}

local timebom3: Chip = {
    codes = { "E", "G", "K", "P", "Z", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 2,
    mb = 64,
    damage = 200,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = timebom_hook(80, 3),
}

local mine: Chip = {
    codes = { "L", "N", "R", "S", "V", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 3,
    mb = 12,
    damage = 300,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(MINE_CTRL, user, spec, true)
        if o then
            (o.state :: { bonus: number }).bonus = spec.bonus
        end
        return o
    end,
}

local frntsnsr: Chip = {
    codes = { "H", "M", "Q", "R", "T", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 3,
    mb = 14,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(SENSOR_CTRL, user, spec)
        if o then
            local s = o.state :: SensorCtrlState
            s.bonus = spec.bonus
            s.double_diag = false
        end
        return o
    end,
}

local dblsnsr: Chip = {
    codes = { "E", "J", "P", "W", "Y", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 3,
    mb = 24,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(SENSOR_CTRL, user, spec)
        if o then
            local s = o.state :: SensorCtrlState
            s.bonus = spec.bonus
            s.double_diag = true
        end
        return o
    end,
}

local satelit1: Chip = {
    codes = { "G", "O", "Q", "U", "W", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 0,
    mb = 20,
    damage = 60,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(0, 1, 0, 0, 50),
}

local satelit2: Chip = {
    codes = { "H", "J", "K", "P", "R", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 1,
    mb = 24,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(0, 2, 0, 0, 80),
}

local satelit3: Chip = {
    codes = { "L", "S", "T", "Y", "Z", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 28,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(0, 3, 0, 0, 120),
}

local remobit1: Chip = {
    codes = { "E", "G", "J", "K", "N", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 0,
    mb = 8,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(1, 1, 0, 0, 40),
}

local remobit2: Chip = {
    codes = { "B", "F", "I", "R", "U", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 1,
    mb = 16,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(1, 2, 0, 0, 10),
}

local remobit3: Chip = {
    codes = { "A", "L", "M", "T", "Y", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 32,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(1, 3, 0, 0, 100),
}

local lilcloud: Chip = {
    codes = { "C", "G", "I", "K", "N", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 0,
    mb = 16,
    damage = 70,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(2, 1, 0, 0, 0),
}

local medcloud: Chip = {
    codes = { "D", "H", "J", "L", "O", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 1,
    mb = 24,
    damage = 90,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(2, 2, 0, 0, 0),
}

local bigcloud: Chip = {
    codes = { "Q", "R", "T", "U", "W", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 2,
    mb = 32,
    damage = 110,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(2, 3, 0, 0, 0),
}

local meteor9: Chip = {
    codes = { "C", "E", "L", "S", "V", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 0,
    mb = 12,
    damage = 60,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(3, 1, 9, 30, 40),
}

local meteor12: Chip = {
    codes = { "A", "C", "F", "J", "W", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 1,
    mb = 24,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(3, 2, 12, 25, 60),
}

local meteor15: Chip = {
    codes = { "D", "G", "H", "R", "Z", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 2,
    mb = 48,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(3, 3, 15, 20, 80),
}

local meteor18: Chip = {
    codes = { "B", "G", "I", "K", "O", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 3,
    mb = 60,
    damage = 150,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(3, 4, 18, 20, 100),
}

local meteors: Chip = {
    codes = { "B", "H", "O", "R", "V", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 4,
    mb = 68,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(METEORS_CTRL, user, spec, true)
        if o then
            (o.state :: MeteorsCtrlState).bonus = spec.bonus
        end
        return o
    end,
}

local geyser: Chip = {
    action = GEYSER_ACTION,
    codes = { "A", "B", "D", "L", "S", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 3,
    mb = 40,
    damage = 200,
    hit_param = 0,
    lockout = 30,
    flags = { "has_damage", "standard_library", "library" },
}

local lavadrag: Chip = {
    codes = { "F", "G", "O", "R", "Y", "*" },
    element = "fire",
    family = "summon",
    class = "standard",
    rarity = 4,
    mb = 60,
    damage = 200,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = hole_summon_hook(1),
}

local godstone: Chip = {
    codes = { "E", "I", "L", "Q", "U", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 4,
    mb = 60,
    damage = 150,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = hole_summon_hook(2),
}

local oldwood: Chip = {
    codes = { "C", "M", "S", "T", "W", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 4,
    mb = 60,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = hole_summon_hook(3),
}

local whirlpl: Chip = {
    action = make_vortex_pit_action("whirlpl/action", false),
    codes = { "A", "C", "E", "G", "I", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 20,
    damage = 10,
    hit_param = 0,
    lockout = 20,
    flags = { "standard_library", "library" },
}

local blckhole: Chip = {
    action = make_vortex_pit_action("blckhole/action", true),
    codes = { "B", "D", "F", "H", "J", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 30,
    damage = 10,
    hit_param = 0,
    lockout = 20,
    flags = { "standard_library", "library" },
}

return {
    guard = guard,
    panlout1 = panlout1,
    panlout3 = panlout3,
    lineout = lineout,
    timebom1 = timebom1,
    timebom2 = timebom2,
    timebom3 = timebom3,
    mine = mine,
    frntsnsr = frntsnsr,
    dblsnsr = dblsnsr,
    satelit1 = satelit1,
    satelit2 = satelit2,
    satelit3 = satelit3,
    remobit1 = remobit1,
    remobit2 = remobit2,
    remobit3 = remobit3,
    lilcloud = lilcloud,
    medcloud = medcloud,
    bigcloud = bigcloud,
    meteor9 = meteor9,
    meteor12 = meteor12,
    meteor15 = meteor15,
    meteor18 = meteor18,
    meteors = meteors,
    geyser = geyser,
    lavadrag = lavadrag,
    godstone = godstone,
    oldwood = oldwood,
    whirlpl = whirlpl,
    blckhole = blckhole,
}
