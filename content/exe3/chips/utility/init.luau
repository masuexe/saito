--!strict
-- EXE3 Remaining Standard Utility, Elemental, Meteor, Totem, Counter, Team & Virus Chips (52 chips):
-- GrabBack, GrabRvng, NrthWind, Fanfare, Discord, Timpani, Panic,
-- RndmMetr, HoleMetr, ShotMetr, LavaCan1-3, Volcano, IceBall, LavaBall,
-- AirStrm1-3, Totem1-3, Spice1-3, CrsShld1-3, Geyser, Shake1-3, Condor,
-- Burning, FireRatn, RockArm1-3, Needler1-3, Team1, Team2,
-- Mettaur, Bunny, Spikey, Swordy, Jelly, Mushy, Momogra, KillrEye, Scuttlst.

local anims = require("../lib/anims")
local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local element = require("@exelib/element")
local hitbox = require("../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")
local viruses = require("@self/viruses")
local panels = require("@exelib/panels")
local U = {
    air_gust = require("../objects/air_gust"),
    rising_bubble = require("../objects/rising_bubble"),
    team_shot_puff_fx = new.effect { sprite = asset.sprite("immobilized"), anim = 2, palette = 0, steps = 4 },
    fireratn_die_fx = new.effect { sprite = asset.sprite("immobilized"), anim = 4, palette = 0, steps = 4 },
    hit_sound = asset.sound("hit"), -- A6BE 0x6F
    cannon_sound = asset.sound("cannon"), -- A6BE 0x74
    damage_bonus_sound = asset.sound("damage-bonus"), -- A6BE 0xED
    team_shot_sprite = asset.sprite("team-shot"),
    rockarm_immobilize = { statuses.immobilize_30, statuses.immobilize_60, statuses.immobilize } :: { Status },
}
local HEAL_FX = new.effect { sprite = asset.sprite("heal"), anim = 0, palette = 0, steps = 16 }
local INST_WARP_IN_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 1, palette = 0, steps = 4 }
local INST_WARP_OUT_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 0, palette = 0, steps = 4 }
local INST_EXPLOSION_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 27 }
local function inst_dim_effect(pos: Vec3, fx_spec: Effect)
    local fx = battle.effect(pos, fx_spec)
    if fx then
        fx.run_while_dimmed = true
    end
end
local APPEAR_SOUND = asset.sound("appear")
local ARRIVE_SOUND = asset.sound("arrive")
local BLAST_SOUND = asset.sound("hit-bomb")
local SPREADER_SOUND = asset.sound("spreader")
local RECOVER_SOUND = asset.sound("sfx-recover")
local SNAKE_SOUND = asset.sound("snake") -- A6BE 0xD2
local CRACK_SHOT_SOUND = asset.sound("crack-shot") -- A6BE 0x7E
local SHOCKWAVE_SOUND = asset.sound("shockwave") -- A6BE 0x7A
local NEEDLER_SPRITE = asset.sprite("needler")
local NEEDLER_DART_SPRITE = asset.sprite("needler-dart")
local TEAM_SPRITE = asset.sprite("team-ally")
local ROCKARM_SPRITE = asset.sprite("rockarm-obj")
local SHOCKWAVE_SPRITE = asset.sprite("shockwave")
local BREAK_ELEM = element.byte("null", { "break" })
type ActTimer = { timer: number }

-- 11f. RockArm1-3 (0x091..0x093): A6BE Fam 0x1C (`0x080B2B60`, `lockout = 32`) -> Atk 0x22 (`0x080D9980`):
--      Drops RockArm (`04-21` pal 0/1/2, `shadow = "ground"`, `anim 1` from z=180 at 8 px/t, SFX `0xD2`, class 1)
--      onto `(x+dir, y)`; on landing switches to `anim 2` slam (step 4 `[0x01]`), breaks landing panel, shakes
--      camera `(2, 30)` + `immobilize_60` on solid panels (`SFX 0x7E`), and launches `10-00` ShockWave (`10/10/8t`
--      per panel, `SFX 0x7A`); stays 60t as breakable obstacle (`14-00` + `0x76` if broken, `14-09` if expired)!
type RockWaveState = { pal: number, tick: number, spawned_next: boolean }

local ROCKARM_WAVE_KIND: Kind
ROCKARM_WAVE_KIND = new.kind {
    id = "utility/rockarm-wave",
    pool = "attack",
    state = { pal = "u8", tick = "u8", spawned_next = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: RockWaveState
            me.visible = true
            local sprite = me.sprite
            sprite:load(SHOCKWAVE_SPRITE)
            sprite.shadow = "with_sprite"
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            local anim_idx = math.clamp(s.pal, 0, 2)
            me.anim, me.anim_loaded = anim_idx, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.element = 0 -- ROM 0x080D68A0: Null element (0), NOT Break!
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
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local s = me.state :: RockWaveState
            s.tick += 1
            local step_t = ({ 23, 15, 10 })[s.pal + 1] or 23
            if not s.spawned_next and s.tick >= step_t then
                s.spawned_next = true
                local nx = me.panel_x + me.facing
                if field.valid(nx, me.panel_y) and field.solid(nx, me.panel_y) then
                    local w = battle.spawn(ROCKARM_WAVE_KIND)
                    if w then
                        w.panel_x, w.panel_y = nx, me.panel_y
                        w.alliance, w.flip = me.alliance, me.flip
                        w.element = 0
                        w:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        ;(w.state :: RockWaveState).pal = s.pal
                    end
                end
            end
            local life_t = ({ 28, 21, 14 })[s.pal + 1] or 28
            if s.tick >= life_t then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if c.region ~= nil then
                field.highlight(me.panel_x, me.panel_y)
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type RockArmObjState = { pal: number, stage: number, tick: number }

local ROCKARM_OBJ_KIND = new.kind {
    id = "utility/rockarm-object",
    pool = "attack",
    state = { pal = "u8", stage = "u8", tick = "u8" },
    update = function(me: Object)
        local function shatter(c: Collision)
            c:set_region(nil)
            me:unreserve_panel(me.future_panel_x, me.future_panel_y)
            obstacle.release_tracking(me)
            obstacle.unregister(me)
            battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x0C_0000), INST_EXPLOSION_FX)
            battle.play_sound(BLAST_SOUND)
            me.visible = false
            me:set_lifecycle("destroy")
        end
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: RockArmObjState
            me.visible = true
            local sprite = me.sprite
            sprite:load(ROCKARM_SPRITE)
            sprite.shadow = "ground"
            sprite.palette = s.pal
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 1, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0xB4_0000) -- z = 180
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 0xFFFF, 0xFFFF
            s.stage = 0
            s.tick = 20
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.poison_mask, collision.hit_by_other_side, 3)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me:unreserve_panel(me.future_panel_x, me.future_panel_y)
                obstacle.release_tracking(me)
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: RockArmObjState
            if me.hp == 0 or (s.stage >= 2 and not field.solid(me.panel_x, me.panel_y)) or (s.stage == 3 and bit32.btest(c.hit_flags, 0x3E000002)) then
                shatter(c)
                return
            end
            if s.stage == 3 and c.final_damage > 0 then
                me.sprite.white = true
                battle.play_sound(U.hit_sound)
            end
            me.hp = 0xFFFF
            if battle.dimmed() then
                c:present()
                return
            end
            if s.stage == 0 then
                -- ROM 0x080D99F2 / 0x080D9AB8: 20t hover at `z = 180` before falling!
                s.tick -= 1
                if s.tick <= 0 then
                    s.stage = 1
                end
            elseif s.stage == 1 then
                local p = me.pos
                local nz = int.i32(p.z - 0x08_0000)
                if nz <= 0 then
                    me.pos = Vec3.new(p.x, p.y, 0)
                    c:set_region(regions.single)
                    s.stage = 2
                else
                    me.pos = Vec3.new(p.x, p.y, nz)
                end
            elseif s.stage == 2 then
                -- Body collision just resolved slam on tick T+1 (`0x080D9AE4..0x080D9B7E`).
                local lp = field.panel(me.panel_x, me.panel_y)
                local is_sand = lp ~= nil and lp.kind == "sand"
                if not is_sand then
                    battle.hitbox(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0,
                        region = regions.field,
                        hit_effect = nil,
                        target = collision.hits_navis,
                        self_type = collision.thrown,
                        damage = 0,
                        stamina = 0,
                        hit_mod = 0,
                        status = U.rockarm_immobilize[s.pal + 1] or statuses.immobilize_60,
                    })
                    battle.shake_camera(2, 30)
                    battle.play_sound(CRACK_SHOT_SOUND)
                    local wx = me.panel_x + me.facing
                    if field.valid(wx, me.panel_y) and field.solid(wx, me.panel_y) then
                        local w = battle.spawn(ROCKARM_WAVE_KIND)
                        if w then
                            w.panel_x, w.panel_y = wx, me.panel_y
                            w.alliance, w.flip = me.alliance, me.flip
                            w.element = 0
                            w:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                            ;(w.state :: RockWaveState).pal = s.pal
                        end
                    end
                end
                if not field.check(me.panel_x, me.panel_y, panels.SOLID, 0x3E080080) then
                    shatter(c)
                    return
                end
                me.anim, me.anim_loaded = 2, 0xFF
                s.stage = 3
                s.tick = 60
            else
                if bit32.btest(c.hit_flags, 0x3E00_0000) then
                    c:set_region(nil)
                end
                s.tick -= 1
                if s.tick <= 0 then
                    shatter(c)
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

local function make_rockarm_action(id: string, pal: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: ActTimer)
            if me.step_init == 0 then
                me:set_animation(anims.FLAMETHROWER)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 1 then
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    local o = battle.spawn(ROCKARM_OBJ_KIND)
                    if o then
                        o.panel_x, o.panel_y = sx, me.panel_y
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = BREAK_ELEM
                        o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        ;(o.state :: RockArmObjState).pal = pal
                        obstacle.register(o, me.alliance, 1)
                        battle.play_sound(SNAKE_SOUND)
                    end
                end
            elseif s.timer >= 15 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 12. Needler1-3 (0x09A..0x09C) & Team1 (0x084) / Team2 (0x0A9)
--     - Needler1-3 (Dim 0x28 `0x080FB35C` -> Atk 0x5C `0x080E1688` + Atk 0x5B `0x080E153C`):
--       `04-1e` pal 0/1/2 (`shadow = "ground"`, HP 10/50/100, 6000t, class 1, `own_body`);
--       rolls forward (`5/7/9 px/t`) while owner holds `A`, stopping on `A` release for 260t and firing
--       simultaneous 3-direction needles (forward `6/7/8 px/t`, up `-3 px/t`, down `+3 px/t`, `SFX 0x7D`,
--       `hit_mod = 0` on Needler2 and `3` on Needler1/3)!
--     - Team1 / Team2 (Dim 0x3F `0x080FD0BC` -> Atk 0x8D `0x080E8E14`, `04-26` pal 0/4, `shadow = "ground"`,
--       40 HP, 300t/600t life, class 1, `own_body`):
--       Team1 speeds up (`60->35->30->25->20t`) as owner takes hits & fires `10-28` (`SFX 0xB6`).
--       Team2 heals owner 500 HP + `0c-06` `HEAL_FX` + `SFX 0x72` whenever owner HP <= 25% max HP (60t blink CD)!
-- =============================================================================
local NEEDLER_HP: { number } = { 10, 50, 100 }
local NEEDLER_ROLL_VX: { number } = { 0x05_0000, 0x07_0000, 0x09_0000 }
local NEEDLE_SHOT_VX: { number } = { 0x06_0000, 0x07_0000, 0x08_0000 }
local NEEDLE_SHOT_VY = 0x03_0000

type NeedleShotState = { vx: number, vy: number, hit_mod: number }

local NEEDLER_SHOT_KIND = new.kind {
    id = "utility/needler-shot",
    pool = "attack",
    state = { vx = "i32", vy = "i32", hit_mod = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: NeedleShotState
            me.visible = true
            local sprite = me.sprite
            sprite:load(NEEDLER_DART_SPRITE)
            sprite.shadow = "with_sprite"
            local dart_anim = if s.vy < 0 then 1 elseif s.vy > 0 then 2 else 0
            sprite:set_flip(if dart_anim == 0 then bit32.bxor(me.alliance, 1) else 0)
            me.anim, me.anim_loaded = dart_anim, 0xFF
            local nx, ny = field.panel_at(me.pos.x, me.pos.y, me.alliance)
            if not field.valid(nx, ny) then
                me:free()
                return
            end
            me.panel_x, me.panel_y = nx, ny
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, s.hit_mod)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(regions.single)
            me.collision:present()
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
            if battle.dimmed() then
                c:present()
                return
            end
            local s = me.state :: NeedleShotState
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + s.vx), int.i32(p.y + s.vy), p.z)
            local nx, ny = field.panel_at(me.pos.x, me.pos.y, me.alliance)
            me.panel_x, me.panel_y = nx, ny
            if not field.valid(nx, ny) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = nx, ny
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type NeedlerObjState = {
    tier: number,
    stage: number,
    stopped: boolean,
    cd: number,
    step_ticks: number,
    deploy_life: number,
    shot3: Object?,
}

local function needler_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    battle.effect(me.pos, INST_EXPLOSION_FX)
    battle.play_sound(BLAST_SOUND)
    me.visible = false
    me:set_lifecycle("destroy")
end

local function spawn_needle_volley(me: Object, tier: number)
    local vx_mag = NEEDLE_SHOT_VX[tier] or 0x06_0000
    local hit_mod = if tier == 2 then 0 else 3 -- ROM 0x080AE990 bit 0x80: Needler2 has no hitstun/i-frames!
    local dmg_word = int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16)))
    local p = me.pos
    local specs = {
        { ox = me.facing * 0x15_0000, oy = 0, vx = me.facing * vx_mag, vy = 0 },
        { ox = 0, oy = -0x0D_0000, vx = 0, vy = -NEEDLE_SHOT_VY },
        { ox = 0, oy = 0x0D_0000, vx = 0, vy = NEEDLE_SHOT_VY },
    }
    for i, sp in specs do
        local n = battle.spawn(NEEDLER_SHOT_KIND, Vec3.new(int.i32(p.x + sp.ox), int.i32(p.y + sp.oy), 0x10_0000))
        if n then
            n.alliance, n.flip = me.alliance, me.flip
            n.element = 0
            n:set_damage_word(dmg_word)
            local ns = n.state :: NeedleShotState
            ns.vx = sp.vx
            ns.vy = sp.vy
            ns.hit_mod = hit_mod
            if i == 1 then
                me.related1 = n
            elseif i == 2 then
                me.related2 = n
            else
                local ms = me.state :: NeedlerObjState
                ms.shot3 = n
            end
        end
    end
    battle.play_sound(SPREADER_SOUND)
end

local NEEDLER_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, panels.SOLID, panels.OCCUPIED) then
            me:set_action(2)
            return
        end
        local s = me.state :: NeedlerObjState
        me.anim, me.anim_loaded = 0, 0xFF
        me.collision:set_region(regions.single)
        s.stage = 0
        s.cd = 10
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = needler_destroy,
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
        if battle.dimmed() then
            return
        end
        local s = me.state :: NeedlerObjState
        if s.stage == 0 then
            me.anim, me.anim_loaded = 1, 0xFF
            s.stage = 1
        elseif s.stage == 1 then
            s.cd -= 1
            if s.cd <= 0 then
                if s.stopped then
                    me.anim, me.anim_loaded = 0, 0xFF
                    s.deploy_life = 260
                    s.cd = 20
                    s.stage = 3
                else
                    s.step_ticks = 1
                    me.anim, me.anim_loaded = 2, 0xFF
                    s.stage = 2
                end
            end
        elseif s.stage == 2 then
            local vx = NEEDLER_ROLL_VX[s.tier] or 0x05_0000
            s.step_ticks -= 1
            if s.step_ticks <= 0 then
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                if s.stopped then
                    me.anim, me.anim_loaded = 0, 0xFF
                    s.deploy_life = 260
                    s.cd = 20
                    s.stage = 3
                    return
                end
                s.step_ticks = math.max(1, int.tdiv(0x28_0000, vx))
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * vx), p.y, 0)
            local nx, ny = field.panel_at(me.pos.x, me.pos.y, me.alliance)
            me.panel_x, me.panel_y = nx, ny
            me.future_panel_x, me.future_panel_y = nx, ny
            me.collision.panel_x, me.collision.panel_y = nx, ny
            if not field.valid(nx, ny) or not field.solid(nx, ny) then
                me:set_action(2)
                return
            end
        else
            s.deploy_life -= 1
            if s.deploy_life < 0 then
                me:set_action(2)
                return
            end
            local live1 = me.related1 ~= nil and me.related1.active
            local live2 = me.related2 ~= nil and me.related2.active
            local live3 = s.shot3 ~= nil and s.shot3.active
            if live1 or live2 or live3 then
                return
            end
            s.cd -= 1
            if s.cd <= 0 then
                s.cd = 10
                spawn_needle_volley(me, s.tier)
            end
        end
    end,
}

local function needler_check_hold(me: Object, s: NeedlerObjState)
    if s.stopped then
        return
    end
    local owner = battle.player(me.alliance)
    if not owner or owner:status("dead") then
        s.stopped = true
        return
    end
    local a_held = if battle.dimmed() then owner:dimmed_held("a") else owner:held("a")
    if not a_held then
        s.stopped = true
    end
end

local NEEDLER_KIND = new.kind {
    id = "utility/needler-turret",
    pool = "attack",
    state = { tier = "u8", stage = "u8", stopped = "bool", cd = "u8", step_ticks = "u8", deploy_life = "i16", shot3 = "object" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: NeedlerObjState
            local hp = NEEDLER_HP[s.tier] or 10
            me.visible = true
            local sprite = me.sprite
            sprite:load(NEEDLER_SPRITE)
            -- ROM 0x080E16BC: `04-1e` part 0 is a 32x16 ground shadow (`shadow = "ground"`), `own_body` (`keeps_damage`).
            sprite.shadow = "ground"
            sprite.palette = math.max(0, s.tier - 1)
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp, me.max_hp = hp, hp
            me.timer = 6000
            s.stage = 0
            s.stopped = false
            s.cd = 10
            s.step_ticks = 8
            s.deploy_life = 260
            needler_check_hold(me, s)
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_body, collision.hit_by_other_side, 3)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            local fn0 = NEEDLER_ACTIONS[0]
            if fn0 then
                fn0(me)
            end
            if me.has_collision then
                me.collision:present()
            end
        elseif l == "update" then
            local s = me.state :: NeedlerObjState
            needler_check_hold(me, s)
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me, "keeps_damage")
            me:hit_spark()
            obstacle.tick_lifetime(me)
            local a = obstacle.react(me, "breaks")
            if a then
                local fn = NEEDLER_ACTIONS[a]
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

type NeedlerCtrlState = { tier: number, tx: number, ty: number }

local NEEDLER_CTRL = new.kind {
    id = "utility/needler-controller",
    pool = "effect",
    state = { tier = "u8", tx = "i8", ty = "i8" },
    update = dimming_chips.phases {
        name = "Needler",
        effect = function(me: Object)
            local s = me.state :: NeedlerCtrlState
            if me.phase == 0 then
                local user = me.related1 or battle.player(me.alliance)
                local dir = if me.alliance == 0 then 1 else -1
                local ux = if user then user.panel_x else me.panel_x
                local uy = if user then user.panel_y else me.panel_y
                local tx, ty = ux + dir, uy
                s.tx, s.ty = tx, ty
                local cx = (40 * tx - 140) * 0x10000
                local cy = (24 * ty - 20) * 0x10000
                inst_dim_effect(Vec3.new(cx, cy, 0x10_0000), INST_WARP_IN_FX)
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
                local tx, ty = s.tx, s.ty
                if field.valid(tx, ty) and field.check(tx, ty, panels.SOLID, panels.OCCUPIED) then
                    local o = battle.spawn(NEEDLER_KIND)
                    if o then
                        o.panel_x, o.panel_y = tx, ty
                        o.alliance, o.flip = me.alliance, 0
                        o.run_while_dimmed = true
                        o:set_damage_word(dimming_chips.damage_plus(me, 0))
                        ;(o.state :: NeedlerObjState).tier = s.tier
                        obstacle.register(o, me.alliance, 1)
                    end
                else
                    local cx = (40 * tx - 140) * 0x10000
                    local cy = (24 * ty - 20) * 0x10000
                    inst_dim_effect(Vec3.new(cx, cy, 0x10_0000), INST_WARP_OUT_FX)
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

local function needler_hook(tier: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(NEEDLER_CTRL, user, spec, true)
        if o then
            (o.state :: NeedlerCtrlState).tier = tier
        end
        return o
    end
end

-- Team1 projectile (`Atk 0x49` `0x080DF034`, 10 HP destructible, `collision.own_body`, `hit_mod = 2`, flies forward!)
type TeamShotState = { stage: number, ticks: number, speed_lvl: number }

local TEAM_SHOT_KIND = new.kind {
    id = "utility/team-shot",
    pool = "attack",
    state = { stage = "u8", ticks = "u8", speed_lvl = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(U.team_shot_sprite)
            sprite.shadow = "with_sprite"
            sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x05_0000)
            me.element = 0
            me.hp, me.max_hp = 10, 10
            local s = me.state :: TeamShotState
            s.stage = 0
            s.ticks = 36
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.own_body, collision.hit_by_other_side, 2)
            me.collision:set_hit_effect(sparks.plain)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local taken = 0
            for e = 0, 4 do
                taken += c:element_damage(e)
            end
            if taken > 0 then
                me:subtract_hp(taken)
                if me.hp > 0 then
                    me.sprite.white = true
                    battle.play_sound(U.hit_sound)
                end
            end
            local s = me.state :: TeamShotState
            if me.hp == 0 or (s.stage == 1 and bit32.btest(c.hit_flags, 0x3E000002)) then
                c:set_region(nil)
                battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x10_0000), U.team_shot_puff_fx)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if s.stage == 0 then
                s.ticks -= 1
                if s.ticks <= 0 then
                    me.anim, me.anim_loaded = 1, 0xFF
                    c:set_region(regions.single)
                    s.stage = 1
                end
            else
                local step_t = ({ 10, 8, 7, 6, 5 })[s.speed_lvl + 1] or 10
                local vx = me.facing * int.tdiv(0x28_0000, step_t)
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x + vx), p.y, p.z)
                local nx, _ = field.panel_at(me.pos.x, me.pos.y, me.alliance)
                me.panel_x = nx
                if not field.valid(nx, me.panel_y) then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                c.panel_x, c.panel_y = nx, me.panel_y
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local TEAM1_CDS: { number } = { 60, 35, 30, 25, 20 }

type TeamObjState = {
    mode: number,
    started: boolean,
    cd: number,
    speed_lvl: number,
    scan_row: number,
    blink_cd: number,
    last_owner_hp: number,
}

local function team_pick_target(me: Object, s: TeamObjState): (number?, number?)
    -- ROM 0x080E906E: cycles rows 1->2->3->1, picking frontmost solid panel owned by opponent!
    local opp_side = bit32.bxor(me.alliance, 1)
    local start_x = if me.alliance == 0 then 1 else 6
    local end_x = if me.alliance == 0 then 6 else 1
    local step_x = if me.alliance == 0 then 1 else -1
    for _ = 1, 3 do
        s.scan_row = (s.scan_row % 3) + 1
        local row = s.scan_row
        for x = start_x, end_x, step_x do
            local p = field.panel(x, row)
            if p and p.alliance == opp_side and field.solid(x, row) then
                return x, row
            end
        end
    end
    return nil, nil
end

local function team_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    -- ROM 0x080E900A: always spawns warp-out ring `SimpleFx 0x02` (`z+20px`), no explosion even at 0 HP!
    battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), INST_WARP_OUT_FX)
    me.visible = false
    me:set_lifecycle("destroy")
end

local TEAM_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, panels.SOLID, panels.OCCUPIED) then
            me:set_action(2)
            return
        end
        me.collision:set_region(regions.single)
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = team_destroy,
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
        if battle.dimmed() then
            return
        end
        local s = me.state :: TeamObjState
        if not s.started then
            -- ROM 0x080E8F0E..0x080E8F58: wait `04-26` anim 0 completion + `5t` before entering fire/watch mode!
            if me.sprite.steps < 15 then
                return
            end
            s.cd -= 1
            if s.cd > 0 then
                return
            end
            s.started = true
            if s.mode == 1 then
                s.cd = 30
            end
            return
        end
        local owner = battle.player(me.alliance)
        local took_damage = false
        if owner and not owner:status("dead") then
            if owner.hp < s.last_owner_hp then
                took_damage = true
                if s.speed_lvl < 4 then
                    s.speed_lvl += 1
                end
            end
            s.last_owner_hp = owner.hp
        end
        if s.mode == 1 then
            if s.cd > 1 then
                s.cd -= 1
                return
            end
            local tx, ty = team_pick_target(me, s)
            if tx ~= nil and ty ~= nil then
                local shot = battle.spawn(TEAM_SHOT_KIND)
                if shot then
                    shot.panel_x, shot.panel_y = tx, ty
                    shot.alliance, shot.flip = me.alliance, me.flip
                    shot:set_damage_word(int.u32(bit32.bor(math.max(10, me.damage), bit32.lshift(me.stamina, 16))))
                    ;(shot.state :: TeamShotState).speed_lvl = s.speed_lvl
                end
                battle.play_sound(ARRIVE_SOUND)
            end
            s.cd = TEAM1_CDS[s.speed_lvl + 1] or 20
        else
            -- Team2 (`0x080E8FB0`): 60t white flash cooldown; when owner takes damage & HP <= 25% max HP, heals 500 HP + `0c-06` + `0x72`!
            if s.blink_cd > 0 then
                s.blink_cd -= 1
                me.sprite.white = bit32.btest(s.blink_cd, 2)
            end
            if took_damage and owner and not owner:status("dead") and owner.hp > 0 and owner.hp <= math.floor(owner.max_hp / 4) then
                owner:heal(500, true)
                battle.effect(owner.pos, HEAL_FX)
                battle.play_sound(RECOVER_SOUND)
                s.blink_cd = 60
                me.sprite.white = true
            end
        end
    end,
}

local TEAM_KIND = new.kind {
    id = "utility/team-ally",
    pool = "attack",
    state = { mode = "u8", started = "bool", cd = "u8", speed_lvl = "u8", scan_row = "u8", blink_cd = "u8", last_owner_hp = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: TeamObjState
            me.visible = true
            local sprite = me.sprite
            sprite:load(TEAM_SPRITE)
            -- ROM 0x080E8E48: `04-26` part 0 is a 32x16 ground shadow (`shadow = "ground"`), `own_body` (`keeps_damage`).
            sprite.shadow = "ground"
            sprite.palette = if s.mode == 2 then 4 else 0
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp, me.max_hp = 40, 40
            me.timer = if s.mode == 2 then 600 else 300
            s.started = false
            s.cd = 5
            s.speed_lvl = 0
            s.scan_row = 0
            s.blink_cd = 0
            local owner = battle.player(me.alliance)
            s.last_owner_hp = if owner then owner.hp else 0
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_body, collision.hit_by_other_side, 3)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            local fn0 = TEAM_ACTIONS[0]
            if fn0 then
                fn0(me)
            end
            if me.has_collision then
                me.collision:present()
            end
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me, "keeps_damage")
            me:hit_spark()
            obstacle.tick_lifetime(me)
            local a = obstacle.react(me, "breaks")
            if a then
                local fn = TEAM_ACTIONS[a]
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

type TeamState = { mode: number, tx: number, ty: number }

local TEAM_CTRL = new.kind {
    id = "utility/team-controller",
    pool = "effect",
    state = { mode = "u8", tx = "i8", ty = "i8" },
    update = dimming_chips.phases {
        name = "Team",
        effect = function(me: Object)
            local s = me.state :: TeamState
            if me.phase == 0 then
                local user = me.related1 or battle.player(me.alliance)
                local dir = if me.alliance == 0 then 1 else -1
                local ux = if user then user.panel_x else me.panel_x
                local uy = if user then user.panel_y else me.panel_y
                local tx, ty = ux + dir, uy
                s.tx, s.ty = tx, ty
                local cx = (40 * tx - 140) * 0x10000
                local cy = (24 * ty - 20) * 0x10000
                inst_dim_effect(Vec3.new(cx, cy, 0x10_0000), INST_WARP_IN_FX)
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
                local tx, ty = s.tx, s.ty
                if field.valid(tx, ty) and field.check(tx, ty, panels.SOLID, panels.OCCUPIED) then
                    local o = battle.spawn(TEAM_KIND)
                    if o then
                        o.panel_x, o.panel_y = tx, ty
                        o.alliance, o.flip = me.alliance, 0
                        o.run_while_dimmed = true
                        o:set_damage_word(dimming_chips.damage_plus(me, 0))
                        ;(o.state :: TeamObjState).mode = s.mode
                        obstacle.register(o, me.alliance, 1)
                    end
                else
                    local cx = (40 * tx - 140) * 0x10000
                    local cy = (24 * ty - 20) * 0x10000
                    inst_dim_effect(Vec3.new(cx, cy, 0x10_0000), INST_WARP_OUT_FX)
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

local function team_hook(mode: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(TEAM_CTRL, user, spec, true)
        if o then
            local st = o.state :: TeamState
            st.mode = mode
        end
        return o
    end
end

-- =============================================================================
-- 13. Virus-Breeder Standard Chips (9 chips -> real dimmed virus summons in `viruses.luau`!):
-- Mettaur, Bunny, Spikey, Swordy, Jelly, Mushy, Momogra, KillrEye, Scuttlst.
-- =============================================================================
local virus_hook = viruses.hook

-- =============================================================================
-- Chip Definitions (52 chips, exact metadata from compat/chips.toml)
-- =============================================================================
local chips: { [string]: Chip } = {
    rockarm1 = {
        action = make_rockarm_action("rockarm1/action", 0),
        codes = { "D", "H", "J", "O", "P", "*" },
        element = "null",
        family = "break",
        class = "standard",
        rarity = 0,
        mb = 23,
        damage = 100,
        hit_param = 0,
        lockout = 32,
        flags = { "has_damage", "standard_library", "library" },
    },
    rockarm2 = {
        action = make_rockarm_action("rockarm2/action", 1),
        codes = { "G", "M", "P", "S", "V", "*" },
        element = "null",
        family = "break",
        class = "standard",
        rarity = 1,
        mb = 35,
        damage = 150,
        hit_param = 0,
        lockout = 32,
        flags = { "has_damage", "standard_library", "library" },
    },
    rockarm3 = {
        action = make_rockarm_action("rockarm3/action", 2),
        codes = { "C", "I", "L", "T", "Z" },
        element = "null",
        family = "break",
        class = "standard",
        rarity = 2,
        mb = 47,
        damage = 200,
        hit_param = 0,
        lockout = 32,
        flags = { "has_damage", "standard_library", "library" },
    },
    needler1 = {
        codes = { "I", "J", "M", "R", "S" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 0,
        mb = 32,
        damage = 30,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = needler_hook(1),
    },
    needler2 = {
        codes = { "F", "H", "M", "T", "V" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 1,
        mb = 52,
        damage = 40,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = needler_hook(2),
    },
    needler3 = {
        codes = { "D", "L", "O", "U", "Z" },
        element = "null",
        family = "null",
        class = "standard",
        rarity = 2,
        mb = 72,
        damage = 50,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = needler_hook(3),
    },
    team1 = {
        codes = { "A", "C", "E", "T", "Z", "*" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 1,
        mb = 16,
        damage = 10,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "standard_library", "library" },
        dimming = team_hook(1),
    },
    team2 = {
        codes = { "D", "L", "P", "S", "Z", "*" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 1,
        mb = 20,
        damage = 0,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "standard_library", "library" },
        dimming = team_hook(2),
    },
    mettaur = {
        codes = { "E", "L", "M", "O", "T" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 4,
        mb = 30,
        damage = 90, -- A6BE `0x0800D764[0]` (40) + max BugFrag feed (+50 at `0x0800D78A`)
        hit_param = 0,
        lockout = 2, -- A6BE `0x0804751E` (`EndPlayerChipAction_Lockout(2)`)
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        traits = { "no_plus_modifier" },
        dimming = virus_hook(1),
    },
    bunny = {
        codes = { "A", "B", "I", "R", "L" },
        element = "elec",
        family = "elec",
        class = "standard",
        rarity = 4,
        mb = 32,
        damage = 110, -- A6BE `0x0800D764[4]` (60) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        traits = { "no_plus_modifier" },
        dimming = virus_hook(2),
    },
    spikey = {
        codes = { "A", "E", "G", "R", "U" },
        element = "fire",
        family = "fire",
        class = "standard",
        rarity = 4,
        mb = 34,
        damage = 100, -- A6BE `0x0800D764[12]` (50) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        traits = { "no_plus_modifier" },
        dimming = virus_hook(3),
    },
    swordy = {
        codes = { "D", "I", "O", "S", "W" },
        element = "null",
        family = "sword",
        class = "standard",
        rarity = 4,
        mb = 30,
        damage = 170, -- A6BE `0x0800D764[8]` (120) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        traits = { "no_plus_modifier" },
        dimming = virus_hook(4),
    },
    jelly = {
        codes = { "E", "J", "L", "R", "Y" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 4,
        mb = 46,
        damage = 100, -- A6BE `0x0800D764[20]` (50) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        traits = { "no_plus_modifier" },
        dimming = virus_hook(5),
    },
    mushy = {
        codes = { "C", "H", "M", "S", "Y" },
        element = "wood",
        family = "wood",
        class = "standard",
        rarity = 4,
        mb = 38,
        damage = 110, -- A6BE `0x0800D764[16]` (60) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        traits = { "no_plus_modifier" },
        dimming = virus_hook(6),
    },
    momogra = {
        codes = { "G", "M", "O", "R", "U" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 4,
        mb = 38,
        damage = 140, -- A6BE `0x0800D764[28]` (90) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        traits = { "no_plus_modifier" },
        dimming = virus_hook(7),
    },
    killreye = {
        codes = { "E", "I", "K", "L", "R" },
        element = "elec",
        family = "elec",
        class = "standard",
        rarity = 4,
        mb = 50,
        damage = 150, -- A6BE `0x0800D764[24]` (100) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        traits = { "no_plus_modifier" },
        dimming = virus_hook(8),
    },
    scuttlst = {
        codes = { "A", "D", "E", "M", "R" },
        element = "null",
        family = "summon",
        class = "standard",
        rarity = 4,
        mb = 52,
        damage = 150, -- A6BE `0x0800D764[32]` (100) + max BugFrag feed (+50)
        hit_param = 0,
        lockout = 2,
        flags = { "dimming", "has_damage", "damage_shown_variable", "standard_library", "library" },
        traits = { "no_plus_modifier" },
        dimming = virus_hook(9),
    },
}

return chips
