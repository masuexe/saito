--!strict
-- EXE3 Electric Chips: Sensor1-3 (0x065..0x067) and Plasma1-3 (0x05D..0x05F).

local anims = require("../lib/anims")
local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")

local HIT_SPARKS = asset.sprite("hit-sparks")
local SENSOR_SPRITE = asset.sprite("sensor")
local SENSOR_BEAM_SPRITE = asset.sprite("sensor-beam")
local SENSOR_RADAR_SPRITE = asset.sprite("sensor-radar") -- A6BE `10-45` anim 0 radar pulse (`0x080F0360`)
local PLASMA_SPRITE = asset.sprite("plasma")
local PLASMA_SPARK_SPRITE = asset.sprite("plasma-spark")
local IMMOBILIZED_SPRITE = asset.sprite("immobilized")
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 12 }
local SENSOR_WARP_IN_FX = new.effect { sprite = IMMOBILIZED_SPRITE, anim = 1, palette = 0, steps = 4 }
local SENSOR_WARP_OUT_FX = new.effect { sprite = IMMOBILIZED_SPRITE, anim = 0, palette = 0, steps = 4 }
local PLASMA_OUT_FX = new.effect { sprite = IMMOBILIZED_SPRITE, anim = 4, palette = 0, steps = 4 }
local PLASMA_IN_FX = new.effect { sprite = IMMOBILIZED_SPRITE, anim = 5, palette = 0, steps = 4 }
local BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 27 }
local APPEAR_SOUND = asset.sound("appear")
local SENSOR_BEAM_SOUND = asset.sound("sensor-beam")
local MAGNUM_TICK_SOUND = asset.sound("magnum-tick") -- A6BE 0xEC (`0x080F03D0`)
local PLASMA_SPARK_SOUND = asset.sound("plasma-spark")
local BLAST_SOUND = asset.sound("hit-bomb")

local SOLID_PANEL, OCCUPIED_PANEL = 0x10, 0x3F880080

local function sensor_dim_effect(pos: Vec3, fx: Effect)
    local o = battle.effect(pos, fx)
    if o then
        o.run_while_dimmed = true
    end
end

-- =============================================================================
-- Sensor1 / Sensor2 / Sensor3 (A6BE Dim 62 `0x080FCF60` -> AtkObj 0x83 `0x080E7664`):
--   - Dimming controller: `14-09` anim 1 warp-in ring + SFX `0x92` at `(x + dir, y, 16px)`,
--     2t delay -> spawns `04-16` obstacle (or `14-09` anim 0 warp-out ring if blocked/hole), 30t hold.
--   - Destructible obstacle (HP 40 / 60 / 80, lifetime 600t, `04-16` pal 0/3/6, `shadow = "ground"`, class 1).
--   - Scan modes (`0x080E76A6..0x080E76C4` & `0x080E7738`):
--       * Sensor1 (or row 2): straight (`dy = 0`, idle `anim 0`, fire `anim 1` [15t], beam `anim 0`, glint pal 0).
--       * Sensor2/3 at row 1: down-diag (`dy = +1`, idle `anim 5`, fire `anim 6` [16t], beam `anim 2`, glint pal 2).
--       * Sensor2/3 at row 3: up-diag (`dy = -1`, idle `anim 2`, fire `anim 3` [16t], beam `anim 1`, glint pal 1).
--   - 20t appear delay -> scans ray (`0x080CC040`), spawning `14-1b` anim 0 glint every 24t ->
--     plays 15t/16t fire windup anim -> spawns 64t propagating `10-46` beam (`AtkObj 0x7E` + `0x7D`,
--     advancing 1 panel on frame `f2` flag `0x01` = 2 ticks after spawn, `collision.piercing_break`,
--     `hit_mod = 0`, `paralyze_90`, each segment disarming `c:set_region(nil)` immediately on first hit).
--   - After 64t beam + 60t cooldown: Sensor1/2 despawn (`14-09` anim 0); Sensor3 re-arms!
-- =============================================================================
local SENSOR_HP: { number } = { 40, 60, 80 }

type SensorRadarState = { dy: number, timer: number }

local SENSOR_RADAR_KIND = new.kind {
    id = "elec/sensor-radar",
    pool = "effect",
    state = { dy = "i8", timer = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: SensorRadarState
            me.visible = true
            local sprite = me.sprite
            sprite:load(SENSOR_RADAR_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = 0
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            battle.play_sound(MAGNUM_TICK_SOUND)
            -- ROM 0x080F03DA..0x080F03E8: initializes timer=4 then immediately ticks once on spawn frame.
            s.timer = 3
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
            local s = me.state :: SensorRadarState
            s.timer -= 1
            if s.timer == 0 then
                s.timer = 4
                local nx, ny = me.panel_x + me.facing, me.panel_y + s.dy
                if not field.valid(nx, ny) then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x, me.panel_y = nx, ny
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function sensor_mode_info(tier: number, py: number): (number, number, number, number, number, number)
    -- Returns: dy, idle_anim, fire_anim, fire_ticks, beam_anim, glint_pal
    -- ROM 0x080E7823 (`[8, 7, 9]`): `04-16` anims 7/8/9 are all 5t (`[1, 3, 1]`).
    if tier >= 2 then
        if py == 1 then
            return 1, 5, 9, 5, 2, 2
        elseif py == 3 then
            return -1, 2, 8, 5, 1, 1
        end
    end
    return 0, 0, 7, 5, 0, 0
end

type SensorBeamSegState = {
    dy: number,
    beam_anim: number,
    prop_wait: number,
    life: number,
}

type SensorState = {
    tier: number,
    phase: number,
    wait: number,
    firing: number,
    beam_sfx: number,
    dy: number,
    idle_anim: number,
    fire_anim: number,
    fire_ticks: number,
    beam_anim: number,
    glint_pal: number,
}

local SENSOR_BEAM_SEG_KIND: Kind
SENSOR_BEAM_SEG_KIND = new.kind {
    id = "elec/sensor-beam",
    pool = "attack",
    state = { dy = "i8", beam_anim = "u8", prop_wait = "u8", life = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: SensorBeamSegState
            me.visible = true
            local sprite = me.sprite
            sprite:load(SENSOR_BEAM_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = s.beam_anim, s.beam_anim
            sprite:set_animation(s.beam_anim)
            sprite:step()
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            me.element = 3 -- elec
            -- ROM 0x080E6D4E (`tst r0, #0x81`): `10-46` frame `f2` carries flag `0x01`, spawning next panel on update #2!
            s.prop_wait = 2
            -- ROM 0x080E6D7A / 0x080E6D8C: independent 64t segment timer decoupled from turret lifetime.
            s.life = 64
            if not me:create_collision() then
                me:free()
                return
            end
            -- ROM 0x080E6CAE..0x080E6CD2: row 0x3D (`piercing_break`), `hit_mod = 0`, `paralyze_90` (`0x10`), `sparks.elec`.
            local c = me.collision
            me:setup_collision(collision.piercing_break, collision.hits_navis, 0)
            c:set_region(regions.single)
            c:set_hit_effect(sparks.elec)
            c.status_base = statuses.paralyze_90
            c:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            -- ROM 0x080E6D0A..0x080E6D10: disarm collision immediately after hitting once!
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                c:present()
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: SensorBeamSegState
            if not battle.dimmed() then
                s.life -= 1
                if s.life <= 0 then
                    c:set_region(nil)
                    me.visible = false
                    c:present()
                    me:set_lifecycle("destroy")
                    return
                end
                if s.prop_wait > 0 then
                    s.prop_wait -= 1
                    if s.prop_wait == 0 then
                        local nx, ny = me.panel_x + me.facing, me.panel_y + s.dy
                        if field.valid(nx, ny) then
                            local seg = battle.spawn(SENSOR_BEAM_SEG_KIND)
                            if seg then
                                seg.panel_x, seg.panel_y = nx, ny
                                seg.alliance, seg.flip = me.alliance, me.flip
                                seg.element = 3
                                seg:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                                local ns = seg.state :: SensorBeamSegState
                                ns.dy = s.dy
                                ns.beam_anim = s.beam_anim
                            end
                        end
                    end
                end
                me:update_sprite()
            end
            c:present()
        else
            me:destroy()
        end
    end,
}

local function sensor_destroy(me: Object)
    local s = me.state :: SensorState
    s.firing = 0
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    if me.hp == 0 then
        battle.play_sound(BLAST_SOUND)
        battle.effect(Vec3.new(me.pos.x, me.pos.y, 0), BLAST_FX)
    else
        battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x10_0000), SENSOR_WARP_OUT_FX)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local SENSOR_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
        me.collision:set_region(regions.single)
        local s = me.state :: SensorState
        -- ROM 0x080E778C..0x080E77B2: 20-tick appear delay before scanning begins.
        s.phase = 0
        s.wait = 20
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = sensor_destroy,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.knocked_back,
    [6] = obstacle.frozen,
    [7] = obstacle.bubbled,
    [8] = function(me: Object)
        if battle.over() or not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
            return
        end
        local s = me.state :: SensorState
        if s.phase == 0 then
            -- 20t appear delay (runs even if still dimmed, matching 0x080E779C).
            s.wait -= 1
            if s.wait <= 0 then
                s.phase = 1
                s.wait = 1
            end
            return
        end
        if battle.dimmed() then
            -- ROM 0x080E6E38 checks IsBattleOver (`0x0801493A`); dimming merely pauses beam & cooldown.
            return
        end
        if s.phase == 1 then
            -- Scanning (`0x080E77D8`): radar pulse `10-45` every 24t + ray scan along `(facing, dy)`.
            s.wait -= 1
            if s.wait <= 0 then
                s.wait = 24
                local rx, ry = me.panel_x + me.facing, me.panel_y + s.dy
                if field.valid(rx, ry) then
                    local radar = battle.spawn(SENSOR_RADAR_KIND)
                    if radar then
                        radar.panel_x, radar.panel_y = rx, ry
                        radar.alliance, radar.flip = me.alliance, me.flip
                        ;(radar.state :: SensorRadarState).dy = s.dy
                    end
                end
            end
            -- ROM 0x080CC040: `0x1A000000` / `0x2C000000` includes neutral obstacles (`0x00800000`).
            local enemy_mask = if me.alliance == 0 then 0x15800000 else 0x2A800000
            local opp_side = bit32.bxor(me.alliance, 1)
            local triggered = false
            local sx, sy = me.panel_x + me.facing, me.panel_y + s.dy
            while field.valid(sx, sy) do
                if bit32.btest(field.flags(sx, sy), enemy_mask) then
                    triggered = true
                    break
                end
                for _, opp in battle.alive_actors(opp_side) do
                    if opp.panel_x == sx and opp.panel_y == sy and not opp:status("dead") then
                        triggered = true
                        break
                    end
                end
                if triggered then
                    break
                end
                sx += me.facing
                sy += s.dy
            end
            if triggered then
                me.anim, me.anim_loaded = s.fire_anim, 0xFF
                s.phase = 2
                s.wait = s.fire_ticks
            end
        elseif s.phase == 2 then
            -- Fire windup (`0x080E7826`): wait for `fire_anim` (15t/16t) to finish, then launch 64t beam!
            s.wait -= 1
            if s.wait <= 0 then
                local bx, by = me.panel_x + me.facing, me.panel_y + s.dy
                s.firing = 64
                s.beam_sfx = 1
                s.phase = 3
                if field.valid(bx, by) then
                    local seg = battle.spawn(SENSOR_BEAM_SEG_KIND)
                    if seg then
                        seg.panel_x, seg.panel_y = bx, by
                        seg.alliance, seg.flip = me.alliance, me.flip
                        seg.element = 3
                        seg:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        local bs = seg.state :: SensorBeamSegState
                        bs.dy = s.dy
                        bs.beam_anim = s.beam_anim
                    end
                end
            end
        elseif s.phase == 3 then
            -- Beam active (`0x080E6E36` + `0x080E787C`): 64 ticks, SFX `0x8D` every 16 ticks.
            s.beam_sfx -= 1
            if s.beam_sfx <= 0 then
                s.beam_sfx = 16
                battle.play_sound(SENSOR_BEAM_SOUND)
            end
            s.firing -= 1
            if s.firing <= 0 then
                s.firing = 0
                me.anim = s.idle_anim
                s.phase = 4
                s.wait = 60
            end
        else
            -- 60-tick post-beam cooldown (`0x080E7892`): Sensor3 re-arms; Sensor1/2 despawn!
            s.wait -= 1
            if s.wait <= 0 then
                if s.tier >= 3 then
                    s.phase = 1
                    s.wait = 1
                else
                    me:set_action(2)
                end
            end
        end
    end,
}

local SENSOR_KIND = new.kind {
    id = "elec/sensor-turret",
    pool = "attack",
    state = {
        tier = "u8",
        phase = "u8",
        wait = "u8",
        firing = "u8",
        beam_sfx = "u8",
        dy = "i8",
        idle_anim = "u8",
        fire_anim = "u8",
        fire_ticks = "u8",
        beam_anim = "u8",
        glint_pal = "u8",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: SensorState
            local hp = SENSOR_HP[s.tier] or 40
            local dy, idle_anim, fire_anim, fire_ticks, beam_anim, glint_pal = sensor_mode_info(s.tier, me.panel_y)
            s.dy = dy
            s.idle_anim = idle_anim
            s.fire_anim = fire_anim
            s.fire_ticks = fire_ticks
            s.beam_anim = beam_anim
            s.glint_pal = glint_pal
            s.firing = 0
            s.beam_sfx = 0
            me.visible = true
            local sprite = me.sprite
            sprite:load(SENSOR_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = math.max(0, s.tier - 1) * 3
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = idle_anim, idle_anim
            sprite:set_animation(idle_anim)
            sprite:step()
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = hp, hp
            me.timer = 600
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            -- Tick once on spawn frame (matching `0x080E7722: bl 0x080E7744`) so collision presents immediately!
            local fn0 = SENSOR_ACTIONS[0]
            if fn0 then
                fn0(me)
            end
            if me.has_collision then
                me.collision:present()
            end
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me)
            me:hit_spark()
            if not battle.dimmed() then
                obstacle.tick_lifetime(me)
            end
            local a = obstacle.react(me, "destroys")
            if a then
                local fn = SENSOR_ACTIONS[a]
                if fn then
                    fn(me)
                end
            end
            me:update_sprite()
            if me.has_collision then
                me.collision:present()
            end
        else
            me:destroy()
        end
    end,
}

type SensorCtrlState = { tier: number, tx: number, ty: number, bonus: number }

local SENSOR_CTRL = new.kind {
    id = "elec/sensor-controller",
    pool = "effect",
    state = { tier = "u8", tx = "i8", ty = "i8", bonus = "u16" },
    update = dimming_chips.phases {
        name = "Sensor",
        effect = function(me: Object)
            local s = me.state :: SensorCtrlState
            if me.phase == 0 then
                -- ROM 0x080FCFD2..0x080FD002: `14-09` anim 1 warp-in ring + SFX `0x92` (`appear`), wait 2t.
                local user = me.related1 or battle.player(me.alliance)
                local dir = if me.alliance == 0 then 1 else -1
                local ux = if user then user.panel_x else me.panel_x
                local uy = if user then user.panel_y else me.panel_y
                local tx, ty = ux + dir, uy
                s.tx, s.ty = tx, ty
                local cx = (40 * tx - 140) * 0x10000
                local cy = (24 * ty - 20) * 0x10000
                sensor_dim_effect(Vec3.new(cx, cy, 0x10_0000), SENSOR_WARP_IN_FX)
                battle.play_sound(APPEAR_SOUND)
                me.timer = 2
                me.phase = 4
                return
            elseif me.phase == 4 then
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t > 0 then
                    return
                end
                -- ROM 0x080FD014..0x080FD080: spawn Sensor obstacle if solid & unoccupied; else `14-09` anim 0 warp-out ring!
                local tx, ty = s.tx, s.ty
                if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, OCCUPIED_PANEL) then
                    local o = battle.spawn(SENSOR_KIND)
                    if o then
                        o.panel_x, o.panel_y = tx, ty
                        o.alliance, o.flip = me.alliance, 0
                        o.element = 3
                        o.run_while_dimmed = true
                        o:set_damage_word(dimming_chips.damage_plus(me, s.bonus))
                        ;(o.state :: SensorState).tier = s.tier
                        obstacle.register(o, me.alliance, 1)
                    end
                else
                    local cx = (40 * tx - 140) * 0x10000
                    local cy = (24 * ty - 20) * 0x10000
                    sensor_dim_effect(Vec3.new(cx, cy, 0x10_0000), SENSOR_WARP_OUT_FX)
                end
                me.timer = 30
                me.phase = 8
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

local function sensor_hook(tier: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(SENSOR_CTRL, user, spec, true)
        if o then
            local st = o.state :: SensorCtrlState
            st.tier = tier
            st.bonus = spec.bonus
        end
        return o
    end
end

-- =============================================================================
-- Plasma1 / Plasma2 / Plasma3 (A6BE 0x080B2AD4, 0x080D938E, 0x080D9288):
-- Places a Class-1 EleBall obstacle (`04-23`, palette 0/1/2, HP 10/30/50, Null body,
-- `shadow = "ground"`, immediate `anim 1`) 1 panel ahead.
-- After 40 ticks, fires rotating opposite pairs of electric sparks (`10-07` `anim 1`,
-- `shadow = "with_sprite"`, `pos.z = 0`, 15t persistent single-hit collision + panel
-- highlight, including visual off-grid border sparks) on the 8 surrounding panels
-- (`12x/15t`, `15x/12t`, `22x/8t`).
-- =============================================================================
local PLASMA_OFFSETS = {
    { 0, -1 },
    { -1, -1 },
    { -1, 0 },
    { -1, 1 },
}

type PlasmaSparkState = { life: number }

local PLASMA_SPARK_KIND = new.kind {
    id = "elec/plasma-spark",
    pool = "attack",
    state = { life = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(PLASMA_SPARK_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_coordinates_from_panel()
            local p = me.pos
            me.pos = Vec3.new(p.x, p.y, 0)
            ;(me.state :: PlasmaSparkState).life = 14
            if field.valid(me.panel_x, me.panel_y) and me:create_collision() then
                me:setup_collision(collision.attack, collision.hits_navis, 1)
                me.collision:set_region(regions.single)
                me.collision:present()
                field.highlight(me.panel_x, me.panel_y)
            end
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if me.has_collision then
                local c = me.collision
                c:remove()
                if c.hit_flags ~= 0 then
                    c:set_region(nil)
                end
            end
            if battle.over() then
                if me.has_collision then
                    me.collision:set_region(nil)
                end
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: PlasmaSparkState
            if s.life <= 0 then
                if me.has_collision then
                    me.collision:set_region(nil)
                end
                me:set_lifecycle("destroy")
                return
            end
            s.life -= 1
            if me.has_collision then
                if me.collision.region ~= nil then
                    field.highlight(me.panel_x, me.panel_y)
                end
                me.collision:present()
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type PlasmaState = { tier: number, hp: number, timer: number, interval: number, remaining: number, step: number }

local function spawn_plasma_spark(owner: Object, px: number, py: number)
    if px < 0 or px > 7 or py < 0 or py > 4 then
        return
    end
    local o = battle.spawn(PLASMA_SPARK_KIND)
    if o then
        o.panel_x, o.panel_y = px, py
        o.alliance, o.flip = owner.alliance, owner.flip
        o.element = 3
        o:set_damage_word(int.u32(bit32.bor(owner.damage, bit32.lshift(owner.stamina, 16))))
    end
end

local function plasma_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    if me.hp == 0 then
        battle.play_sound(BLAST_SOUND)
        battle.effect(Vec3.new(me.pos.x, me.pos.y, 0), BLAST_FX)
    else
        battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x1E_0000), PLASMA_OUT_FX)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local PLASMA_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.valid(me.panel_x, me.panel_y) or not field.check(me.panel_x, me.panel_y, 0, OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
        me.collision:set_region(regions.single)
        me.anim, me.anim_loaded = 1, 0xFF
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = plasma_destroy,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.knocked_back,
    [6] = obstacle.frozen,
    [7] = obstacle.bubbled,
    [8] = function(me: Object)
        if battle.over() then
            me:set_action(2)
            return
        end
        local s = me.state :: PlasmaState
        if s.timer > 0 then
            s.timer -= 1
        end
        if s.timer == 0 then
            local pair = PLASMA_OFFSETS[(s.step % 4) + 1]
            local dx = pair[1] * me.facing
            local dy = pair[2]
            spawn_plasma_spark(me, me.panel_x + dx, me.panel_y + dy)
            spawn_plasma_spark(me, me.panel_x - dx, me.panel_y - dy)
            battle.play_sound(PLASMA_SPARK_SOUND)
            s.remaining -= 1
            if s.remaining == 0 then
                me:set_action(2)
                return
            end
            s.step = (s.step + 1) % 4
            s.timer = s.interval
        end
    end,
}

local PLASMA_KIND = new.kind {
    id = "elec/plasma-ball",
    pool = "attack",
    state = { tier = "u8", hp = "u16", timer = "u16", interval = "u8", remaining = "u8", step = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            if not field.check(me.panel_x, me.panel_y, 0, OCCUPIED_PANEL) then
                me:set_coordinates_from_panel()
                battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x1E_0000), PLASMA_OUT_FX)
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: PlasmaState
            me.visible = true
            local sprite = me.sprite
            sprite:load(PLASMA_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = s.tier
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp = s.hp
            me.max_hp = s.hp
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision:set_region(regions.single)
            me.collision:present()
            s.timer = 40
            s.step = 0
            me:set_action(obstacle.action_byte(me, 8))
            battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x1E_0000), PLASMA_IN_FX)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me)
            me:hit_spark()
            local a = obstacle.react(me, "destroys")
            if a then
                local fn = PLASMA_ACTIONS[a]
                if fn then
                    fn(me)
                end
            end
            me:update_sprite()
            if me.has_collision then
                me.collision:present()
            end
        else
            me:destroy()
        end
    end,
}

type PlasmaActState = { timer: number }

local function make_plasma_action(id: string, tier: number, hp: number, pulses: number, interval: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: PlasmaActState)
            if me.step_init == 0 then
                me:set_animation(anims.FLAMETHROWER)
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
            elseif s.timer == 1 then
                local tx = me.panel_x + me.facing
                local ty = me.panel_y
                if field.valid(tx, ty) then
                    local o = battle.spawn(PLASMA_KIND)
                    if o then
                        o.panel_x, o.panel_y = tx, ty
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = 0
                        local dmg = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                        o:set_damage_word(dmg)
                        local ps = o.state :: PlasmaState
                        ps.tier = tier
                        ps.hp = hp
                        ps.remaining = pulses
                        ps.interval = interval
                        obstacle.register(o, me.alliance, 1)
                    end
                    battle.play_sound(APPEAR_SOUND)
                end
            end
            s.timer += 1
            if s.timer >= 16 then
                me:exit_attack()
            end
        end,
    }
end

local sensor1: Chip = {
    codes = { "C", "K", "L", "O", "P" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 62,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = sensor_hook(1),
}

local sensor2: Chip = {
    codes = { "A", "G", "H", "N", "S" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 70,
    damage = 130,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = sensor_hook(2),
}

local sensor3: Chip = {
    codes = { "B", "E", "J", "O", "P" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 72,
    damage = 130,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = sensor_hook(3),
}

local plasma1: Chip = {
    action = make_plasma_action("plasma1/action", 0, 10, 12, 15),
    codes = { "B", "D", "J", "R", "T" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 0,
    mb = 14,
    damage = 30,
    hit_param = 0,
    lockout = 32,
    flags = { "has_damage", "standard_library", "library" },
}

local plasma2: Chip = {
    action = make_plasma_action("plasma2/action", 1, 30, 15, 12),
    codes = { "A", "G", "K", "M", "Q" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 1,
    mb = 26,
    damage = 60,
    hit_param = 0,
    lockout = 32,
    flags = { "has_damage", "standard_library", "library" },
}

local plasma3: Chip = {
    action = make_plasma_action("plasma3/action", 2, 50, 22, 8),
    codes = { "F", "I", "N", "P", "S" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 34,
    damage = 90,
    hit_param = 0,
    lockout = 32,
    flags = { "has_damage", "standard_library", "library" },
}

return {
    sensor1 = sensor1,
    sensor2 = sensor2,
    sensor3 = sensor3,
    plasma1 = plasma1,
    plasma2 = plasma2,
    plasma3 = plasma3,
}
