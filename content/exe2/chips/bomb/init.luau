--!strict
-- EXE2 Bombs, Prism, BlkBomb, TreeBom1..3, and Elemental Balls:
--   minibomb, lilbomb, crosbomb, bigbomb, cannball, wrecker, freezbom,
--   blkbomb, treebom1, treebom2, treebom3, prism (AE2E single-burst rule!),
--   aquaball, elecball, heatball.

local anims = require("../lib/anims")
local api = require("../rules/api")
local attachment = require("../objects/attachment")
local bombs = require("../lib/bombs")
local collision = require("../rules/collision")
local hitbox = require("../lib/hitbox")
local looks = require("@exelib/looks")
local panels = require("@exelib/panels")
local poltrgst = require("../lib/poltrgst")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")

local SPR = {
    iron_ball = asset.sprite("spreader-burst"), -- AE2E `Atk05` (`0x080A62C0`): `"10-09"`
    freezbom = asset.sprite("freezbom"), -- AE2E `Atk8A` (`0x080B7DC0`): `"0c-36"`
    elemball = asset.sprite("elemball"), -- AE2E `Atk1C` (`0x080A8A9C`): `"10-1a"`
    elemball_counter = asset.sprite("elemball-counter"), -- AE2E `Eff18` (`0x080BC190`): `"14-13"`
    blkbomb = asset.sprite("blkbomb"),
    prism_thrown = asset.sprite("prism-thrown"),
    prism = asset.sprite("prism"),
    oldwood_tower = asset.sprite("oldwood-tower"), -- AE2E `Atk25`: `"0c-0d"`
    treebom_seed = asset.sprite("treebom-seed"), -- AE2E `Atk27`: `"10-27"`
    explosion = asset.sprite("explosion"), -- `"14-00"`
    small_puff = asset.sprite("small-puff"), -- `"14-01"`
    treebom_pillar = asset.sprite("treebom-pillar"), -- `"0c-07"`
    freezbom_pillar = asset.sprite("freezbom-pillar"), -- `"10-4a"`
    bubbler_burst = asset.sprite("bubbler-burst"), -- `"0c-08"`
    thunderman_bolt = asset.sprite("thunderman-bolt"), -- `"14-14"`
}
local PRISM_THROWN_LOOK = attachment.look { sprite = SPR.prism_thrown, palette = 0 }

local FX = {
    blast = new.effect { sprite = SPR.explosion, anim = 0, palette = 0, steps = 29 },
    turf_blkbomb = new.effect { sprite = SPR.explosion, anim = 1, palette = 0, steps = 8 },
    puff_wrecker = new.effect { sprite = SPR.small_puff, anim = 0, palette = 0, steps = 16 },
    puff = new.effect { sprite = SPR.small_puff, anim = 1, palette = 0, steps = 16 },
    heat_burst = new.effect { sprite = SPR.treebom_pillar, anim = 0, palette = 0, steps = 36 },
    turf_heat = new.effect { sprite = SPR.treebom_pillar, anim = 1, palette = 0, steps = 8 },
    freezbom_frost = new.effect { sprite = SPR.freezbom_pillar, anim = 0, palette = 0, steps = 13 },
    freezbom_pillar = new.effect { sprite = SPR.freezbom_pillar, anim = 1, palette = 0, steps = 15 },
    aqua_burst = new.effect { sprite = SPR.bubbler_burst, anim = 0, palette = 0, steps = 26 },
    turf_aqua = new.effect { sprite = SPR.bubbler_burst, anim = 1, palette = 0, steps = 10 },
    elec_burst = new.effect { sprite = SPR.thunderman_bolt, anim = 0, palette = 0, steps = 8 },
}

local SFX = {
    throw = asset.sound("minibomb-throw"),
    blast = asset.sound("hit-bomb"), -- SFX `0x76`
    big_blast = asset.sound("big-explosion"), -- SFX `0xED`
    crack = asset.sound("panel-crack"),
    frost_chime = asset.sound("frost-chime"),
    freeze = asset.sound("freeze"), -- SFX `0xAE`
    heat_burst = asset.sound("heat-burst"), -- SFX `0xA9`
    lightning = asset.sound("lightning"), -- SFX `0xBB`
    bubble_wrap = asset.sound("bubble-wrap"),
    hit = asset.sound("hit"), -- SFX `0x6F`
    prism_land = asset.sound("prism-land"), -- SFX `0x7E`
}


-- =============================================================================
-- 1. Standard Thrown Bombs: MiniBomb (1x1), LilBomb (1x3), CrosBomb (+), BigBomb (3x3)
--    AE2E `Atk03` (`0x080A5E30`): `hit_mod = 0` (no mercy iframes!), released on tick 7.
-- =============================================================================
local function bomb_variant(region: Region, hit_mod: number): BombVariant
    return bombs.variant {
        collision = {
            is = collision.attack,
            hits = collision.hits_navis,
        },
        hit_mod = hit_mod,
        palette = 0,
        anim = 1,
        blast = region,
    }
end

local MINI_VAR = bomb_variant(regions.single, 0)
local LIL_VAR = bomb_variant(regions.wide, 0)
local CROSS_VAR = bomb_variant(regions.plus, 0)
local BIG_VAR = bomb_variant(regions.square, 0)

type ThrowActState = { timer: number, fizzle: boolean }

local function make_bomb_throw_action(id: string, variant: BombVariant): Action
    local thrower = bombs.thrower(variant)
    return new.action {
        id = id,
        state = { timer = "u16", fizzle = "bool" },
        update = function(me: Object, s: ThrowActState)
            if me.step_init == 0 then
                me:set_animation(anims.BOMB_THROW)
                me:open_counter_window()
                me:set_status("using_action", true)
                attachment.attach(me, bombs.held, "related", 0)
                s.timer = 0
                s.fizzle = false
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 7 then
                battle.play_sound(SFX.throw)
                me.related1 = nil
                local p = me.pos
                local origin = Vec3.new(int.i32(p.x + me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
                local damage = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                thrower.throw(me, origin, damage)
            elseif s.timer >= 22 then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 2. Ballistic Heavy / Freeze Bombs: CannBall, Wrecker (`Atk05`), FreezBom (`Atk8A`)
-- =============================================================================
local BALL_SPEED_X = 0x02_C000
local FREEZBOM_SPEED_X = 0x02_E666
local BALL_INIT_VZ = 0x02_72EF
local BALL_GRAVITY = -0x2800
local BALL_FLIGHT_TICKS = 45
local FREEZBOM_FLIGHT_TICKS = 40

type BallisticState = { land_px: number, land_py: number, ticks_left: number, vz: number, mode: number, frost_wait: number }

local FREEZE_240 = statuses.freeze

local BALLISTIC_KIND = new.kind {
    id = "bomb/cannball",
    pool = "attack",
    state = { land_px = "i8", land_py = "i8", ticks_left = "u8", vz = "i32", mode = "u8", frost_wait = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: BallisticState
            me.visible = true
            local sprite = me.sprite
            sprite:load(if s.mode == 2 then SPR.freezbom else SPR.iron_ball)
            sprite.shadow = "ground"
            sprite.palette = 0
            me.anim, me.anim_loaded = 0, 0xFF
            s.ticks_left = if s.mode == 2 then FREEZBOM_FLIGHT_TICKS else BALL_FLIGHT_TICKS
            s.vz = BALL_INIT_VZ
            s.frost_wait = 0
            local vx = if s.mode == 2 then FREEZBOM_SPEED_X else BALL_SPEED_X
            me.vel = Vec3.new(me.facing * vx, 0, BALL_INIT_VZ)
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
            local s = me.state :: BallisticState
            if s.frost_wait > 0 then
                s.frost_wait -= 1
                if s.frost_wait == 0 then
                    local lx, ly = s.land_px, s.land_py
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
                        hit_mod = 0, -- AE2E `Atk8A` (`0x080B7F18`): `hit_mod = 0`!
                        status = FREEZE_240,
                        active = 15,
                    })
                    battle.region_effects(lx, ly, regions.plus, me.alliance, FX.freezbom_pillar, 0)
                    me:set_lifecycle("destroy")
                end
                return
            end
            s.ticks_left -= 1
            if s.ticks_left > 0 then
                local vz = int.i32(s.vz + BALL_GRAVITY)
                s.vz = vz
                local p = me.pos
                local nz = int.i32(p.z + vz)
                if nz > 0 then
                    me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, nz)
                    me:update_sprite()
                    return
                end
            end
            local lx, ly = s.land_px, s.land_py
            local end_x = (40 * lx - 140) * 0x10000
            local end_y = (24 * ly - 20) * 0x10000
            me.pos = Vec3.new(end_x, end_y, 0)
            if s.mode == 2 then
                me.visible = false
                if field.valid(lx, ly) and field.solid(lx, ly) then
                    battle.region_effects(lx, ly, regions.plus, me.alliance, FX.freezbom_frost, 0)
                    battle.play_sound(SFX.frost_chime)
                    s.frost_wait = 11
                    return
                end
                battle.effect(Vec3.new(end_x, end_y, 0), FX.puff)
                me:set_lifecycle("destroy")
                return
            end

            -- AE2E `Atk05` (`0x080A6406`): BOTH Wrecker (`mode = 1`) and CannBall (`mode = 0`)
            -- call `0x080085D0` (breaks unoccupied solid panel; cracks occupied solid panel)
            -- and play SFX `0x7B` unconditionally!
            battle.play_sound(SFX.crack)
            if field.valid(lx, ly) and field.solid(lx, ly) then
                battle.hitbox(me, {
                    panel_x = lx,
                    panel_y = ly,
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
                if not field.break_empty(lx, ly) then
                    field.crack(lx, ly)
                end
            end
            battle.effect(Vec3.new(end_x, end_y, 0), if s.mode == 1 then FX.puff_wrecker else FX.puff)
            me.visible = false
            me:set_lifecycle("destroy")
        else
            me:destroy()
        end
    end,
}

local function make_ballistic_action(id: string, mode: number, zeta_override_dmg: number): Action
    return new.action {
        id = id,
        state = { timer = "u16", fizzle = "bool" },
        update = function(me: Object, s: ThrowActState)
            if me.step_init == 0 then
                -- AE2E `ChipAct47_FreezBom` (`0x0808881E`): requires Aqua Style!
                if mode == 2 and api.style_element(me.alliance) ~= "aqua" then
                    api.start_fizzle(me)
                    s.timer = 0
                    s.fizzle = true
                    me.step_init = 4
                    return
                end
                me:set_animation(anims.BOMB_THROW)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                s.fizzle = false
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.fizzle then
                if s.timer >= 10 then
                    me:exit_attack()
                end
                return
            end
            if s.timer == 7 then
                battle.play_sound(SFX.throw)
                local p = me.pos
                local origin = Vec3.new(int.i32(p.x - me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
                local cb = battle.spawn(BALLISTIC_KIND, origin)
                if cb then
                    cb.panel_x, cb.panel_y = me.panel_x, me.panel_y
                    cb.alliance, cb.flip = me.alliance, me.flip
                    local base_dmg = me.attack_damage
                    if zeta_override_dmg > 0 and api.state(me.alliance).zeta_ticks > 0 and base_dmg < zeta_override_dmg then
                        base_dmg = zeta_override_dmg
                    end
                    cb.element = if mode == 2 then 2 else 0
                    cb:set_damage_word(int.u32(base_dmg + me.hit_param * 0x10000 + me.extra))
                    local cbs = cb.state :: BallisticState
                    cbs.land_px = me.panel_x + me.facing * 3
                    cbs.land_py = me.panel_y
                    cbs.mode = mode
                end
            elseif s.timer >= 22 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 3. Prism (`prism`, Chip 145) + TreeBom1..3 (`treebom1..3`, Chips 20..22):
--    AE2E (`0x080B75EC`, `0x080B7870`, `0x080AA138`, `0x080A9DF0`):
--    - `Prism`: `0c-38` thrown (`30`f arc + `6`f settle, SFX `0x7E` + shake) -> `10-34` landed Class-1
--      obstacle (`600`f, blinks last `180`f, `HP = 0xFFFF`, Poltrgst-eligible; destroyed by Break /
--      actor overlap / broken panel / Class-1 eviction / 600f timeout / Poltrgst with `SFX 0x76` +
--      `BLAST_FX` at `z+16`). Relays `damage > 0` as Null (`hit_mod = 0`, `sparks.prism` at `z = 16`,
--      non-Invis-piercing even while dimmed) onto enemy-occupied surrounding 8-ring panels.
--    - `TreeBom1..3`: `10-27` seed (`43`f flight, `vz0 = 0x023E3C`, `90`f planted, `treebom_self`
--      never hurts own Navi; Aqua hit doubles damage `2x` & erupts immediately with `4`f/panel `0c-0d`
--      `Atk25` WoodTower row; expiry erupts `16`f/panel `0c-0d` WoodTower row; direct actor/Prism hit
--      deals `1x` Wood with Wood hit spark only and vanishes immediately).
-- =============================================================================
type PrismState = PoltrgstState & {
    land_px: number, land_py: number, ticks_left: number, settle_ticks: number, vz: number, landed: boolean,
}

local PRISM_FLIGHT_TICKS = 30
local PRISM_SPEED_X = 0x04_2AAA
local PRISM_INIT_VZ = 0x01_B800
local PRISM_GRAVITY = -0x2800
local TREEBOM_FLIGHT_TICKS = 43
local TREEBOM_SPEED_X = 0x02_E666
local TREEBOM_INIT_VZ = 0x02_3E3C
local BLKBOMB_FLIGHT_TICKS = 45

local function actor_on_panel(px: number, py: number, side_filter: number?): boolean
    for s = 0, 1 do
        if side_filter == nil or side_filter == s then
            for _, a in battle.alive_actors(s) do
                if a.panel_x == px and a.panel_y == py and not a:status("dead") then
                    return true
                end
            end
        end
    end
    return false
end

local function destroy_prism(me: Object, _s: any?)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    obstacle.unregister(me)
    if not battle.over() then
        local fx = battle.effect(Vec3.new(me.pos.x, me.pos.y, int.i32(me.pos.z + 0x10_0000)), FX.blast)
        if fx and battle.dimmed() then
            fx.run_while_dimmed = true
        end
        battle.play_sound(SFX.blast)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local PRISM_KIND: Kind
PRISM_KIND = new.kind {
    id = "bomb/prism",
    pool = "attack",
    state = poltrgst.mixin({ land_px = "i8", land_py = "i8", ticks_left = "u8", settle_ticks = "u8", vz = "i32", landed = "bool" }),
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: PrismState
            me.visible = true
            local sprite = me.sprite
            sprite:load(SPR.prism_thrown)
            sprite.shadow = "with_sprite"
            sprite.palette = 0
            me.anim, me.anim_loaded = 0, 0xFF
            s.ticks_left = PRISM_FLIGHT_TICKS
            s.settle_ticks = 6
            s.vz = PRISM_INIT_VZ
            s.landed = false
            me.vel = Vec3.new(me.facing * PRISM_SPEED_X, 0, PRISM_INIT_VZ)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local s = me.state :: PrismState
            if s.landed then
                if s.pg_phase == 0 and me.has_collision then
                    me.collision:remove()
                end
                if poltrgst.step(me, s, true, destroy_prism) then
                    if me.lifecycle == "update" then
                        me:update_sprite_while_dimmed()
                    end
                    return
                end
            end
            if battle.over() then
                poltrgst.cleanup(s)
                if me.has_collision then
                    me.collision:set_region(nil)
                end
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if not s.landed then
                if battle.dimmed() then
                    return
                end
                if s.ticks_left > 0 then
                    s.ticks_left -= 1
                    if s.ticks_left > 0 then
                        local vz = int.i32(s.vz + PRISM_GRAVITY)
                        s.vz = vz
                        local p = me.pos
                        local nz = math.max(0, int.i32(p.z + vz))
                        me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, nz)
                        me:update_sprite()
                        return
                    end
                    local lx, ly = s.land_px, s.land_py
                    if not field.valid(lx, ly) or not field.solid(lx, ly) then
                        local end_x = (40 * lx - 140) * 0x10000
                        local end_y = (24 * ly - 20) * 0x10000
                        battle.effect(Vec3.new(end_x, end_y, 0), FX.puff)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                    me.panel_x, me.panel_y = lx, ly
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                    battle.play_sound(SFX.prism_land)
                    battle.shake_camera(1, 15)
                end
                if s.settle_ticks > 0 then
                    s.settle_ticks -= 1
                    me:update_sprite()
                    if s.settle_ticks > 0 then
                        return
                    end
                end
                local lx, ly = s.land_px, s.land_py
                if not field.valid(lx, ly) or not field.solid(lx, ly) then
                    battle.effect(me.pos, FX.puff)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x, me.panel_y = lx, ly
                me.future_panel_x, me.future_panel_y = lx, ly
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                me.sprite:load(SPR.prism)
                me.sprite.shadow = "with_sprite"
                me.sprite.palette = 0
                me.anim, me.anim_loaded = 0, 0xFF
                me.hp, me.max_hp = 32000, 32000
                me.timer = 600
                me.run_while_dimmed = true
                if not me:create_collision() then
                    me:free()
                    return
                end
                me:setup_collision(collision.neutral_object, collision.everything, 3)
                me.collision.self_damage = 0
                me.collision:set_region(regions.single)
                me.collision:present()
                obstacle.register(me, me.alliance, 1)
                s.landed = true
                me:update_sprite()
                return
            end

            -- Landed Prism (`Atk 0x86`): evicted (`me.hp == 0`), panel broken, or overlapped by actor -> shatter!
            local c = me.collision
            if me.hp == 0 or not field.solid(me.panel_x, me.panel_y) or actor_on_panel(me.panel_x, me.panel_y, nil) then
                destroy_prism(me)
                return
            end

            me.sprite.white = false
            local raw_flags = c.hit_flags
            local raw_elems = c.damage_elements
            local prev_hp = me.hp
            if me:take_damage(0) < 0 then
                me.hp = 0
            end
            me:hit_spark()
            local took = prev_hp - me.hp

            -- Break hit (`0x00000002` or Break element bit `0x10`) shatters Prism!
            if bit32.btest(raw_flags, 0x00000002) or bit32.btest(raw_elems, 0x10) then
                destroy_prism(me)
                return
            end

            -- Reset HP (`0xFFFF` behavior in AE2E `0x080B76A8`) so non-Break damage never depletes Prism!
            me.hp = 32000

            if took > 0 then
                local relay_dmg = math.min(9999, took)
                local opp_side = bit32.bxor(me.alliance, 1)
                local dimmed_now = battle.dimmed()
                -- E2-01a toggle: 0 = GBA non-flashing splash (`AE2E`), 3 = Legacy Collection PvP mercy flashing (`PRISM_FLASH`).
                local splash_hit_mod = if bit32.btest(battle.effects(), 0x0000_0100) then 3 else 0
                for dy = -1, 1 do
                    for dx = -1, 1 do
                        if dx ~= 0 or dy ~= 0 then
                            local tx, ty = me.panel_x + dx, me.panel_y + dy
                            if field.valid(tx, ty) and actor_on_panel(tx, ty, opp_side) then
                                local spec: HitboxSpec = {
                                    panel_x = tx, panel_y = ty, element = 0, z = 0x10_0000,
                                    region = regions.single, hit_effect = sparks.prism,
                                    target = collision.hits_navis, self_type = collision.attack,
                                    damage = relay_dmg, stamina = 0, hit_mod = splash_hit_mod,
                                }
                                if dimmed_now then
                                    hitbox.dim(me, spec)
                                else
                                    hitbox.spawn(me, spec)
                                end
                            end
                        end
                    end
                end
            end

            if not battle.dimmed() then
                me.timer -= 1
                if me.timer <= 0 then
                    destroy_prism(me)
                    return
                end
                me.visible = if me.timer <= 180 then (me.timer % 2 == 0) else true
                me:update_sprite()
            else
                me.visible = true
                me:update_sprite_while_dimmed()
            end
            c:present()
        else
            me:destroy()
        end
    end,
}

type TreeBomTowerState = { active_ticks: number, step_ticks: number, stage: number, hit_done: boolean }

local TREEBOM_TOWER_KIND: Kind

local function spawn_treebom_tower(me: Object, dmg: number, active_ticks: number)
    local nx = me.panel_x + me.facing
    if field.valid(nx, me.panel_y) and field.solid(nx, me.panel_y) then
        local tw = battle.spawn(TREEBOM_TOWER_KIND)
        if tw then
            tw.panel_x, tw.panel_y = nx, me.panel_y
            tw.alliance, tw.flip = me.alliance, me.flip
            tw.element = 4
            tw:set_damage_word(int.u32(dmg + me.stamina * 0x10000))
            ;(tw.state :: TreeBomTowerState).active_ticks = active_ticks
        end
    end
end

TREEBOM_TOWER_KIND = new.kind {
    id = "bomb/treebom-tower",
    pool = "attack",
    state = { active_ticks = "u8", step_ticks = "u8", stage = "u8", hit_done = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: TreeBomTowerState
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.oldwood_tower)
            sp.shadow = "with_sprite"
            sp.palette = 0
            looks.by_console(sp, "hflip", false, true)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 1)
            me.collision:set_hit_effect(sparks.wood)
            me.collision:set_region(nil)
            battle.play_sound(SFX.frost_chime)
            s.stage = 0
            s.hit_done = false
            -- Exact 11t of `anim 0` (tick 0 init + ticks 1..10 update -> stage 1 on tick 11), matching ROM init fall-through.
            me.timer = 11
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            -- ROM freezes `Atk25_ElemTower` completely during screen dim (do NOT re-present collision).
            if battle.dimmed() then
                return
            end
            local c = me.collision
            c:remove()
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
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
            if s.stage == 0 then
                me.timer -= 1
                if me.timer <= 0 then
                    s.stage = 1
                    me.anim, me.anim_loaded = 1, 0xFF
                    local ticks = if s.active_ticks > 0 then s.active_ticks else 16
                    s.step_ticks = ticks
                    me.timer = ticks
                    if not s.hit_done then
                        c:set_region(regions.single)
                    end
                end
            elseif s.stage == 1 then
                if s.step_ticks > 0 then
                    s.step_ticks -= 1
                    if s.step_ticks == 0 then
                        spawn_treebom_tower(me, me.damage, s.active_ticks)
                    end
                end
                me.timer -= 1
                if me.timer <= 0 then
                    c:set_region(nil)
                    s.stage = 2
                    me.anim, me.anim_loaded = 2, 0xFF
                    me.timer = 10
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
            if s.stage == 1 and not s.hit_done then
                field.highlight(me.panel_x, me.panel_y)
                c:present()
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type TreeBomState = { land_px: number, land_py: number, ticks_left: number, vz: number, planted: boolean, fuse: number }

local TREEBOM_KIND = new.kind {
    id = "bomb/treebom",
    pool = "attack",
    state = { land_px = "i8", land_py = "i8", ticks_left = "u8", vz = "i32", planted = "bool", fuse = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: TreeBomState
            me.visible = true
            local sprite = me.sprite
            sprite:load(SPR.treebom_seed)
            sprite.shadow = "with_sprite"
            sprite.palette = 0
            looks.by_console(sprite, "hflip", false, true)
            me.anim, me.anim_loaded = 0, 0xFF
            s.ticks_left = TREEBOM_FLIGHT_TICKS
            s.vz = TREEBOM_INIT_VZ
            s.planted = false
            s.fuse = 90
            me.vel = Vec3.new(me.facing * TREEBOM_SPEED_X, 0, TREEBOM_INIT_VZ)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                if me.has_collision then
                    me.collision:remove()
                    me.collision:set_region(nil)
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            -- ROM freezes `Atk27_TreeBomSeed` completely during screen dim (do NOT call `c:present()`).
            if battle.dimmed() then
                return
            end
            local s = me.state :: TreeBomState
            if not s.planted then
                s.ticks_left -= 1
                if s.ticks_left > 0 then
                    local vz = int.i32(s.vz + BALL_GRAVITY)
                    s.vz = vz
                    local p = me.pos
                    local nz = int.i32(p.z + vz)
                    if nz >= 0 then
                        me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, nz)
                        me:update_sprite()
                        return
                    end
                end
                local lx, ly = s.land_px, s.land_py
                if not field.valid(lx, ly) then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                if not field.solid(lx, ly) then
                    local end_x = (40 * lx - 140) * 0x10000
                    local end_y = (24 * ly - 20) * 0x10000
                    battle.effect(Vec3.new(end_x, end_y, 0), FX.puff)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x, me.panel_y = lx, ly
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                me.hp, me.max_hp = 32000, 32000
                if me:create_collision() then
                    me:setup_collision(collision.elemball_self, collision.elemball_target, 1)
                    me.collision.self_damage = 0
                    me.collision:set_hit_effect(sparks.wood)
                    me.collision:set_region(regions.single)
                    me.collision:present()
                end
                s.planted = true
                s.fuse = 90
                me:update_sprite()
                return
            end

            local c = if me.has_collision then me.collision else nil
            if c then
                c:remove()
            end
            local raw_flags = if c then c.hit_flags else 0
            local aqua_dmg = if c then c:element_damage(2) else 0
            if aqua_dmg > 0 then
                if c then c:set_region(nil) end
                spawn_treebom_tower(me, math.min(9999, me.damage * 2), 4)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if bit32.btest(raw_flags, 0x3F800002) then
                if c then c:set_region(nil) end
                -- Direct opposing Navi / obstacle contact (`self_damage = 0` prevents own-Navi self-hit while
                -- keeping `elemball_self` targetable by own-side Aqua chips like Bubbler).
                if bit32.btest(raw_flags, 0x3F800000) then
                    hitbox.spawn(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 4,
                        z = 0,
                        region = regions.single,
                        hit_effect = sparks.wood,
                        target = collision.hits_both_sides,
                        self_type = collision.attack,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 1,
                    })
                end
                me:hit_spark()
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            s.fuse -= 1
            if s.fuse <= 0 then
                if c then c:set_region(nil) end
                spawn_treebom_tower(me, me.damage, 16)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if c then
                c:present()
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function make_spawn_throw_action(id: string, kind: Kind, element: number, register_class_on_throw: number?): Action
    return new.action {
        id = id,
        state = { timer = "u16", fizzle = "bool" },
        update = function(me: Object, s: ThrowActState)
            if me.step_init == 0 then
                me:set_animation(anims.BOMB_THROW)
                me:open_counter_window()
                me:set_status("using_action", true)
                if kind == PRISM_KIND then
                    attachment.attach(me, PRISM_THROWN_LOOK, "related", 0)
                end
                s.timer = 0
                s.fizzle = false
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 7 then
                me.related1 = nil
                battle.play_sound(SFX.throw)
                local p = me.pos
                local origin = Vec3.new(int.i32(p.x - me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
                local o = battle.spawn(kind, origin)
                if o then
                    o.panel_x, o.panel_y = me.panel_x, me.panel_y
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = element
                    o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                    local st = o.state :: { land_px: number, land_py: number }
                    st.land_px = me.panel_x + me.facing * 3
                    st.land_py = me.panel_y
                    if register_class_on_throw ~= nil then
                        o.hp, o.max_hp = 40, 40
                        obstacle.register(o, me.alliance, register_class_on_throw)
                    end
                end
            elseif s.timer >= 22 then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- Shared `Eff1A` Staggered Turf Blast Spawner (BlkBomb `mode = 0`, ElemBall `mode = 1..3`)
-- Shuffles all panels owned by `turf_side` and spawns 1 panel every 2 frames.
-- =============================================================================
type TurfBlastFxState = { turf_side: number, mode: number, count: number, idx: number, panels: { number } }

local function spawn_turf_panel_fx(packed: number, mode: number)
    local cx, cy = field.center(panels.x(packed), panels.y(packed))
    local eff = if mode == 0 then FX.turf_blkbomb elseif mode == 1 then FX.turf_heat elseif mode == 2 then FX.turf_aqua else FX.elec_burst
    local fx = battle.effect(Vec3.new(cx, cy, 0), eff)
    if fx and battle.dimmed() then fx.run_while_dimmed = true end
    if mode == 3 then battle.play_sound(SFX.lightning) end
end

local TURF_BLAST_FX_KIND = new.kind {
    id = "bomb/turf-blast-fx",
    pool = "effect",
    state = { turf_side = "u8", mode = "u8", count = "u8", idx = "u8", panels = "u8[18]" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: TurfBlastFxState
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.run_while_dimmed = true
            local list: { number } = {}
            for y = 1, 3 do
                for x = 1, 6 do
                    local p = field.panel(x, y)
                    if p and p.alliance == s.turf_side then
                        local packed: number = panels.pack(x, y)
                        table.insert(list, packed)
                    end
                end
            end
            local count = #list
            if count == 0 then
                me:free()
                return
            end
            if count > 1 then
                local ord = battle.shuffle_order(count, count)
                for i = 1, count do
                    s.panels[i] = list[ord[i]]
                end
            else
                s.panels[1] = list[1]
            end
            s.count = count
            spawn_turf_panel_fx(s.panels[1], s.mode)
            s.idx = 2
            if s.idx > s.count then
                me:set_lifecycle("destroy")
            else
                me.timer = 2
                me:set_lifecycle("update")
            end
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            me.timer -= 1
            if me.timer <= 0 then
                if s.idx <= s.count then
                    spawn_turf_panel_fx(s.panels[s.idx], s.mode)
                    s.idx += 1
                end
                if s.idx > s.count then
                    me:set_lifecycle("destroy")
                else
                    me.timer = 2
                end
            end
        else
            me:destroy()
        end
    end,
}

local function spawn_turf_blast_fx(turf_side: number, mode: number)
    local ctrl = battle.spawn(TURF_BLAST_FX_KIND)
    if ctrl then
        local cs = ctrl.state :: TurfBlastFxState
        cs.turf_side = turf_side
        cs.mode = mode
        ctrl.run_while_dimmed = true
    end
end

-- =============================================================================
-- 4. BlkBomb (`blkbomb`, Chip 255): Class-1 40-HP Fire-detonated bomb (`45`f arc,
--    Poltrgst-eligible, 1-panel push-slide, dimming wait, staggered `Eff1A[1]` blast)!
-- =============================================================================
type BlkBombState = PoltrgstState & {
    land_px: number, land_py: number, ticks_left: number, vz: number, landed: boolean, blast_dmg: number,
    slide_dir: number, step_ticks: number, target_x: number, ignite_pending: boolean, destroy_pending: boolean,
}

local function teardown_blkbomb(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    obstacle.unregister(me)
    me.visible = false
    me:set_lifecycle("destroy")
end

local function shatter_blkbomb(me: Object, _s: any?)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    obstacle.unregister(me)
    if not battle.over() then
        local fx = battle.effect(me.pos, FX.blast)
        if fx and battle.dimmed() then
            fx.run_while_dimmed = true
        end
        battle.play_sound(SFX.blast)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local function detonate_blkbomb(me: Object, s: BlkBombState)
    local pnl = field.panel(me.panel_x, me.panel_y)
    local target_side = if pnl then pnl.alliance else bit32.bxor(me.alliance, 1)
    local atk_side = bit32.bxor(target_side, 1)
    me.alliance = atk_side
    local area = regions.other_area[atk_side]
    hitbox.spawn(me, {
        panel_x = me.panel_x, panel_y = me.panel_y, element = 1, z = 0,
        region = area, target = collision.hits_navis, self_type = collision.attack,
        damage = s.blast_dmg, stamina = me.stamina, hit_mod = 3,
    })
    spawn_turf_blast_fx(target_side, 0)
    if me.hp == 0 then
        battle.effect(me.pos, FX.blast)
    end
    battle.play_sound(SFX.big_blast)
    battle.shake_camera(1, 60)
    teardown_blkbomb(me)
end

local BLKBOMB_KIND = new.kind {
    id = "bomb/blkbomb",
    pool = "attack",
    state = poltrgst.mixin({
        land_px = "i8", land_py = "i8", ticks_left = "u8", vz = "i32", landed = "bool", blast_dmg = "u16",
        slide_dir = "i8", step_ticks = "u8", target_x = "u8", ignite_pending = "bool", destroy_pending = "bool",
    }),
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: BlkBombState
            me.visible = true
            local sprite = me.sprite
            sprite:load(SPR.blkbomb)
            sprite.shadow = "ground"
            sprite.palette = 0
            me.anim, me.anim_loaded = 0, 0xFF
            me.hp, me.max_hp = 40, 40
            s.blast_dmg = me.damage
            s.ticks_left = BLKBOMB_FLIGHT_TICKS
            s.vz = BALL_INIT_VZ
            s.landed = false
            s.slide_dir = 0
            s.step_ticks = 0
            s.target_x = 0
            s.ignite_pending = false
            s.destroy_pending = false
            me.vel = Vec3.new(me.facing * BALL_SPEED_X, 0, BALL_INIT_VZ)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local s = me.state :: BlkBombState
            if s.landed then
                if s.ignite_pending then
                    if battle.over() then
                        teardown_blkbomb(me)
                    elseif not battle.dimmed() then
                        detonate_blkbomb(me, s)
                    end
                    return
                end
                if s.destroy_pending then
                    if battle.over() then
                        teardown_blkbomb(me)
                    elseif not battle.dimmed() then
                        shatter_blkbomb(me)
                    end
                    return
                end
                if s.pg_phase == 0 and me.has_collision then
                    me.collision:remove()
                end
                if poltrgst.step(me, s, s.slide_dir == 0, shatter_blkbomb) then
                    if me.lifecycle == "update" then
                        me:update_sprite_while_dimmed()
                    end
                    return
                end
            end
            if battle.over() then
                poltrgst.cleanup(s)
                teardown_blkbomb(me)
                return
            end
            if not s.landed then
                if me.hp == 0 then
                    shatter_blkbomb(me)
                    return
                end
                if battle.dimmed() then
                    return
                end
                s.ticks_left -= 1
                if s.ticks_left > 0 then
                    local vz = int.i32(s.vz + BALL_GRAVITY)
                    s.vz = vz
                    local p = me.pos
                    local nz = int.i32(p.z + vz)
                    if nz > 0 then
                        me.pos = Vec3.new(int.i32(p.x + me.vel.x), p.y, nz)
                        me:update_sprite()
                        return
                    end
                end
                local lx, ly = s.land_px, s.land_py
                -- AE2E `Atk8B_BlkBomb` (`0x080B8156`): checks ONLY `IsObjPanelSolid` (no occupancy check);
                -- overlapping an enemy deals `200` Null Break (`hit_mod = 0`) and destroys with `SFX 0x76` + `BLAST_FX`!
                if not field.valid(lx, ly) or not field.solid(lx, ly) then
                    local end_x = (40 * lx - 140) * 0x10000
                    local end_y = (24 * ly - 20) * 0x10000
                    battle.effect(Vec3.new(end_x, end_y, 0), FX.puff)
                    teardown_blkbomb(me)
                    return
                end
                me.panel_x, me.panel_y = lx, ly
                me.future_panel_x, me.future_panel_y = lx, ly
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                me.hp, me.max_hp = 40, 40
                me.timer = 6000
                me.run_while_dimmed = true
                battle.play_sound(SFX.prism_land)
                battle.shake_camera(1, 15)
                if not me:create_collision() then
                    obstacle.unregister(me)
                    me:free()
                    return
                end
                me:setup_collision(collision.neutral_object, collision.everything, 0)
                me.collision.self_damage = s.blast_dmg
                me.collision:set_hit_effect(sparks.breaking)
                me.collision:set_region(regions.single)
                me.collision:present()
                s.landed = true
                me:update_sprite()
                return
            end

            local c = me.collision
            me.sprite.white = false
            local dimmed_now = battle.dimmed()
            if me.hp == 0 then
                if dimmed_now then
                    s.destroy_pending = true
                    c:set_region(nil)
                else
                    shatter_blkbomb(me)
                end
                return
            end

            local raw_flags = c.hit_flags
            local fire_dmg = c:element_damage(1)
            local prev_hp = me.hp
            local pnl = field.panel(me.panel_x, me.panel_y)
            if not dimmed_now and s.slide_dir == 0 and pnl and pnl.kind == "lava" then
                field.overwrite(me.panel_x, me.panel_y, "normal")
                battle.spark(me, Vec3.new(me.pos.x, me.pos.y, 0x10_0000), sparks.fire)
                fire_dmg += 1
            end

            local push_bits = bit32.band(raw_flags, 0x0C00)
            local pushed_no_break = (push_bits == 0x0400 or push_bits == 0x0800) and not bit32.btest(raw_flags, 0x00000002)
            if s.slide_dir == 0 and pushed_no_break and fire_dmg == 0 then
                -- Non-Break push: zero incoming damage and slide 1 panel at 10 px/f (4f) onto solid non-obstacle panel.
                local dir = if push_bits == 0x0400 then 1 else -1
                local next_x = me.panel_x + dir
                if field.valid(next_x, me.panel_y) and field.check(next_x, me.panel_y, panels.SOLID, 0x00800000) then
                    s.slide_dir = dir
                    s.target_x = next_x
                    s.step_ticks = 4
                    me.future_panel_x = next_x
                    c.self_damage = 200
                end
            else
                if me:take_damage(0) < 0 then
                    me.hp = 0
                end
                if bit32.btest(raw_flags, 0x3F800002) then
                    me.hp = 0
                end
                me:hit_spark()
                if fire_dmg == 0 and me.hp > 0 and me.hp < prev_hp then
                    me.sprite.white = true
                    battle.play_sound(SFX.hit)
                end
            end

            if fire_dmg > 0 then
                if dimmed_now then
                    s.ignite_pending = true
                    c:set_region(nil)
                else
                    detonate_blkbomb(me, s)
                end
                return
            end
            if me.hp <= 0 or not field.solid(me.panel_x, me.panel_y) then
                if dimmed_now then
                    s.destroy_pending = true
                    c:set_region(nil)
                else
                    shatter_blkbomb(me)
                end
                return
            end
            if dimmed_now then
                c:present()
                return
            end
            if s.slide_dir ~= 0 then
                local nx_pos = int.i32(me.pos.x + s.slide_dir * 0x0A_0000)
                me.pos = Vec3.new(nx_pos, me.pos.y, 0)
                local px, py = field.panel_at(nx_pos, me.pos.y, me.alliance)
                if field.valid(px, py) then
                    me.panel_x, me.panel_y = px, py
                    c.panel_x, c.panel_y = px, py
                end
                s.step_ticks -= 1
                if s.step_ticks <= 0 then
                    s.slide_dir = 0
                    me.panel_x = s.target_x
                    me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
                    c.panel_x, c.panel_y = me.panel_x, me.panel_y
                    c.self_damage = s.blast_dmg
                    me:set_coordinates_from_panel()
                    me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                end
            end
            me.timer -= 1
            if me.timer <= 0 then
                teardown_blkbomb(me)
                return
            end
            me.visible = not (me.timer <= 180 and bit32.btest(me.timer, 2))
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

-- =============================================================================
-- 5. AquaBall / ElecBall / HeatBall (Chips 100..102, AE2E `ChipAct25` `0x0808788E`,
--    `Atk1C` `0x080A8A9C`, `Eff18` `0x080BC190`, `Eff1A` staggered turf VFX):
-- =============================================================================
type ElemBallState = {
    counter: number, init_ticks: number, bob_phase: number, detonate_pending: boolean, shake_ticks: number, base_x: number,
}

-- Matches `navi` (`0x0C`), `own_body` (`0x03`), `own_object` (`0x30`), `neutral_object` (`0x00800000`), and `breaking` (`0x02`),
-- excluding non-Break attacks (`0x80000000` / `0x40000000`) — exact AE2E `0x3E000040` semantics.
local ELEMBALL_CONTACT_MASK = 0x3F800002

-- Exact AE2E `0x08004A6C` integer sine table (256 = 1.0, quarter-wave indices 0..64):
local SIN_Q256: { number } = {
    0, 6, 12, 18, 25, 31, 37, 43, 49, 56, 62, 68, 74, 80, 86, 92,
    97, 103, 109, 115, 120, 126, 131, 136, 142, 147, 152, 157, 162, 167, 171, 176,
    181, 185, 189, 193, 197, 201, 205, 209, 212, 216, 219, 222, 225, 228, 231, 234,
    236, 238, 241, 243, 244, 246, 248, 249, 251, 252, 253, 254, 254, 255, 255, 255,
    256,
}

local function sin256(phase: number): number
    local p = phase % 256
    if p <= 64 then
        return SIN_Q256[p + 1]
    elseif p <= 128 then
        return SIN_Q256[129 - p]
    elseif p <= 192 then
        return -SIN_Q256[p - 127]
    else
        return -SIN_Q256[257 - p]
    end
end

-- Exact AE2E `Eff18` (`0x080BC1E4..0x080BC274`) 3-digit bitmask table for `"14-13"` (`hidden_parts`):
local ELEMBALL_DIGIT_BITS: { [number]: number } = {
    [0] = 0x00400000, [1] = 0x80000000, [2] = 0x40000000, [3] = 0x20000000, [4] = 0x10000000,
    [5] = 0x08000000, [6] = 0x04000000, [7] = 0x02000000, [8] = 0x01000000, [9] = 0x00800000,
}

local function elemball_counter_hidden_parts(value: number): number
    local n = math.clamp(math.floor(value), 0, 999)
    local mask = 0xFFFFFFFC
    local hundreds = math.floor(n / 100)
    local rem = n % 100
    local tens = math.floor(rem / 10)
    local ones = rem % 10
    if hundreds ~= 0 then
        mask = bit32.band(mask, bit32.bnot(ELEMBALL_DIGIT_BITS[hundreds]))
    end
    if tens ~= 0 or hundreds ~= 0 then
        mask = bit32.band(mask, bit32.bnot(bit32.rshift(ELEMBALL_DIGIT_BITS[tens], 10)))
    end
    mask = bit32.band(mask, bit32.bnot(bit32.rshift(ELEMBALL_DIGIT_BITS[ones], 20)))
    return mask
end

local ELEMBALL_COUNTER_KIND = new.kind {
    id = "bomb/elemball-counter",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            local orb = me.related1
            if battle.over() or not orb or not orb.active or not orb.visible then
                me:free()
                return
            end
            me.visible = true
            me.run_while_dimmed = true
            local sp = me.sprite
            sp:load(SPR.elemball_counter)
            sp.shadow = "with_sprite"
            looks.by_console(sp, "hflip", false, true)
            me.anim, me.anim_loaded = 0, 0xFF
            local es = orb.state :: ElemBallState
            sp.hidden_parts = elemball_counter_hidden_parts(es.counter)
            local op = orb.pos
            me.pos = Vec3.new(op.x, op.y, int.i32(op.z + 0x30_0000))
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local orb = me.related1
            if battle.over() or not orb or not orb.active or not orb.visible then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local es = orb.state :: ElemBallState
            me.sprite.hidden_parts = elemball_counter_hidden_parts(es.counter)
            local op = orb.pos
            me.pos = Vec3.new(op.x, op.y, int.i32(op.z + 0x30_0000))
            if not battle.dimmed() then
                me:update_sprite()
            end
        else
            me:destroy()
        end
    end,
}

local function teardown_elemball(me: Object, c: Collision?, spawn_burst: boolean)
    if c then
        c:set_region(nil)
    end
    if spawn_burst and not battle.over() then
        local burst_fx = if me.element == 2 then FX.aqua_burst elseif me.element == 3 then FX.elec_burst else FX.heat_burst
        local burst_sfx = if me.element == 2 then SFX.freeze elseif me.element == 3 then SFX.lightning else SFX.heat_burst
        local p = me.pos
        local fx = battle.effect(Vec3.new(p.x, p.y, 0), burst_fx)
        if fx and battle.dimmed() then fx.run_while_dimmed = true end
        battle.play_sound(burst_sfx)
    end
    local counter_fx = me.related1
    if counter_fx and counter_fx.active then
        counter_fx.visible = false
        counter_fx:set_lifecycle("destroy")
    end
    me.related1 = nil
    obstacle.unregister(me)
    me.visible = false
    me:set_lifecycle("destroy")
end

local function detonate_elemball(me: Object, c: Collision?, s: ElemBallState)
    local pnl = field.panel(me.panel_x, me.panel_y)
    local turf_side = if pnl then pnl.alliance else bit32.bxor(me.alliance, 1)
    local area = regions.area[turf_side]
    hitbox.spawn(me, {
        panel_x = me.panel_x, panel_y = me.panel_y, element = me.element, z = 0,
        region = area, target = collision.hits_both_sides, self_type = collision.both_sides_attack,
        damage = s.counter, stamina = me.stamina, hit_mod = 3,
    })
    spawn_turf_blast_fx(turf_side, me.element)
    teardown_elemball(me, c, true)
end

local ELEMBALL_KIND = new.kind {
    id = "bomb/elemball",
    pool = "attack",
    state = { counter = "u16", init_ticks = "u8", bob_phase = "u8", detonate_pending = "bool", shake_ticks = "u8", base_x = "i32" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: ElemBallState
            me.visible = true
            me.run_while_dimmed = true
            local sprite = me.sprite
            sprite:load(SPR.elemball)
            sprite.shadow = "ground"
            -- Aqua=0, Elec=1, Heat=2 (`0x080A8AE8`)
            sprite.palette = if me.element == 2 then 0 elseif me.element == 3 then 1 else 2
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            me.hp, me.max_hp = 32000, 32000
            s.counter = math.clamp(me.damage, 1, 999)
            s.init_ticks = 63
            s.bob_phase = 0
            s.detonate_pending = false
            s.shake_ticks = 0
            s.base_x = me.pos.x
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            -- AE2E `0x080A8B30`: non-crushing `self_idx = 0x24`, `self_damage = 0` so floating orb does not crush obstacles!
            me:setup_collision(collision.elemball_self, collision.elemball_target, 0)
            me.collision.self_damage = 0
            me.collision:set_region(regions.single)
            -- Do NOT call `present()` in `init` (matching ROM `0x080A8B56`), so any Class-1 obstacle
            -- evicted on spawn finishes teardown before ElemBall begins colliding.
            local counter_fx = battle.spawn(ELEMBALL_COUNTER_KIND)
            if counter_fx then
                counter_fx.related1 = me
                counter_fx.alliance = me.alliance
                me.related1 = counter_fx
            end
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local s = me.state :: ElemBallState
            if s.shake_ticks > 0 then
                me.pos = Vec3.new(s.base_x, me.pos.y, me.pos.z)
                s.shake_ticks -= 1
            end
            local c = me.collision
            if s.detonate_pending then
                if battle.over() then
                    teardown_elemball(me, c, false)
                elseif not battle.dimmed() then
                    detonate_elemball(me, c, s)
                end
                return
            end
            c:remove()
            if battle.over() then
                teardown_elemball(me, c, false)
                return
            end
            if me.hp == 0 then
                teardown_elemball(me, c, true)
                return
            end
            me.sprite.white = false
            local dimmed_now = battle.dimmed()

            -- Contact check FIRST (`0x080A8D5A..0x080A8D62`, `0x080A8B88..0x080A8B9C`):
            -- touching any enemy actor, enemy obstacle, or neutral obstacle skips absorption
            -- and blasts all turf panels owning `(panel_x, panel_y)` (latched during screen dim)!
            local hf = c.hit_flags
            if bit32.band(hf, ELEMBALL_CONTACT_MASK) ~= 0 then
                if dimmed_now then
                    s.detonate_pending = true
                    c:set_region(nil)
                else
                    detonate_elemball(me, c, s)
                end
                return
            end

            -- Push / Wind direction reversal (`0x080A8E18`): opposing pushing bit flips alliance & velocity.
            local opp_push_bit = if me.alliance == 0 then 0x00000800 else 0x00000400
            if bit32.band(hf, opp_push_bit) ~= 0 then
                me.alliance = bit32.bxor(me.alliance, 1)
                me.flip = me.alliance
                me:reset_collision_types(collision.elemball_self, collision.elemball_target, 0)
                me.collision.self_damage = 0
            end

            -- Weakness check (`0x080A8D6E`): Elec (3) pops AquaBall (2), Wood (4) pops ElecBall (3), Aqua (2) pops HeatBall (1)!
            local weak_elem = if me.element == 2 then 3 elseif me.element == 3 then 4 else 2
            local weak_dmg = c:element_damage(weak_elem)
            local prev_hp = me.hp
            local remain = me:take_damage(0)
            local absorbed = if remain < 0 then prev_hp else (prev_hp - me.hp)
            me.hp = 32000
            if weak_dmg > 0 then
                teardown_elemball(me, c, true)
                return
            end
            if absorbed > 0 then
                s.counter = math.min(999, s.counter + absorbed)
                me.sprite.white = true
                s.shake_ticks = 4
                battle.play_sound(SFX.hit)
            end

            if not dimmed_now then
                if s.init_ticks > 0 then
                    s.init_ticks -= 1
                    if s.init_ticks == 0 then
                        me.anim, me.anim_loaded = 1, 0xFF
                        battle.play_sound(SFX.bubble_wrap)
                        -- First tick after `anim 0` (`63t`) finishes: bob Z without moving X yet; X drift starts next tick.
                        s.bob_phase = (s.bob_phase + 2) % 256
                        local p = me.pos
                        local bob_z = int.i32(0x18_0000 + sin256(s.bob_phase) * 6 * 256)
                        me.pos = Vec3.new(p.x, p.y, bob_z)
                    end
                else
                    s.bob_phase = (s.bob_phase + 2) % 256
                    local p = me.pos
                    local bob_z = int.i32(0x18_0000 + sin256(s.bob_phase) * 6 * 256)
                    me.pos = Vec3.new(int.i32(p.x + me.facing * 0x00_9999), p.y, bob_z)
                    me:set_panel_from_coordinates()
                    if not field.valid(me.panel_x, me.panel_y) then
                        teardown_elemball(me, c, true)
                        return
                    end
                    c.panel_x, c.panel_y = me.panel_x, me.panel_y
                end
            end

            if s.shake_ticks > 0 then
                s.base_x = me.pos.x
                local jx = (if s.shake_ticks % 2 == 0 then 2 else -2) * 0x1_0000
                me.pos = Vec3.new(int.i32(s.base_x + jx), me.pos.y, me.pos.z)
            end
            c:present()
            if not dimmed_now then
                me:update_sprite()
            end
        else
            me:destroy()
        end
    end,
}

local function make_elemball_action(id: string, element: number): Action
    return new.action {
        id = id,
        state = { timer = "u16", fizzle = "bool" },
        update = function(me: Object, s: ThrowActState)
            if me.step_init == 0 then
                me:set_animation(anims.FLAMETHROWER)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                s.fizzle = false
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 1 then
                local tx = me.panel_x + me.facing
                if field.valid(tx, me.panel_y) then
                    local o = battle.spawn(ELEMBALL_KIND)
                    if o then
                        o.panel_x, o.panel_y = tx, me.panel_y
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = element
                        o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        obstacle.register(o, me.alliance, 1)
                    end
                end
            elseif s.timer >= 65 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- Chip Definitions (15 chips)
-- =============================================================================
local DMG_STD_FLAGS: { string } = { "has_damage", "standard_library", "library" }

local function std_chip(
    action: Action, codes: { string }, element: string, family: string,
    rarity: number, mb: number, damage: number, lockout: number, flags: { string }?
): Chip
    return {
        action = action, codes = codes, element = element, family = family,
        class = "standard", rarity = rarity, mb = mb, damage = damage,
        hit_param = 0, lockout = lockout, flags = flags or DMG_STD_FLAGS,
    }
end

local CHIPS: { [string]: Chip } = {
    minibomb = std_chip(make_bomb_throw_action("minibomb/action", MINI_VAR), { "B", "E", "G", "L", "O", "*" }, "null", "null", 0, 8, 50, 60),
    lilbomb = std_chip(make_bomb_throw_action("lilbomb/action", LIL_VAR), { "F", "J", "O", "Q", "T", "*" }, "null", "null", 0, 12, 50, 60),
    crosbomb = std_chip(make_bomb_throw_action("crosbomb/action", CROSS_VAR), { "D", "J", "O", "Q", "T", "*" }, "null", "null", 1, 16, 60, 60),
    bigbomb = std_chip(make_bomb_throw_action("bigbomb/action", BIG_VAR), { "O", "Q", "T", "V", "Y", "*" }, "null", "null", 2, 32, 70, 60),
    cannball = std_chip(make_ballistic_action("cannball/action", 0, 300), { "O", "P", "Q", "R", "S", "*" }, "null", "break", 3, 22, 150, 60),
    wrecker = std_chip(make_ballistic_action("wrecker/action", 1, 0), { "O", "Q", "S", "U", "W", "*" }, "null", "break", 2, 16, 80, 60),
    freezbom = std_chip(make_ballistic_action("freezbom/action", 2, 0), { "A", "I", "J", "Q", "U", "*" }, "aqua", "aqua", 4, 56, 180, 60),
    blkbomb = std_chip(make_spawn_throw_action("blkbomb/action", BLKBOMB_KIND, 0, 1), { "B", "G", "F", "P", "R", "*" }, "fire", "fire", 4, 64, 200, 40),
    treebom1 = std_chip(make_spawn_throw_action("treebom1/action", TREEBOM_KIND, 4), { "B", "G", "H", "P", "R", "*" }, "wood", "wood", 0, 10, 100, 60),
    treebom2 = std_chip(make_spawn_throw_action("treebom2/action", TREEBOM_KIND, 4), { "C", "D", "J", "N", "S", "*" }, "wood", "wood", 1, 15, 120, 60),
    treebom3 = std_chip(make_spawn_throw_action("treebom3/action", TREEBOM_KIND, 4), { "K", "O", "P", "T", "V", "*" }, "wood", "wood", 2, 20, 150, 60),
    prism = std_chip(make_spawn_throw_action("prism/action", PRISM_KIND, 0), { "B", "C", "L", "N", "Q", "*" }, "null", "summon", 2, 24, 0, 60, { "standard_library", "library" }),
    aquaball = std_chip(make_elemball_action("aquaball/action", 2), { "A", "B", "Q", "T", "W", "*" }, "aqua", "aqua", 2, 20, 10, 0),
    elecball = std_chip(make_elemball_action("elecball/action", 3), { "E", "H", "J", "K", "V", "*" }, "elec", "elec", 2, 20, 10, 0),
    heatball = std_chip(make_elemball_action("heatball/action", 1), { "C", "F", "R", "S", "U", "*" }, "fire", "fire", 2, 20, 10, 0),
}

return CHIPS
