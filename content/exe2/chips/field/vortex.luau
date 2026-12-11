--!strict

local anims = require("../../lib/anims")
local collision = require("../../rules/collision")
local hitbox = require("../../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")
local statuses = require("../../rules/status")
local panels = require("@exelib/panels")
local MAGBOMB_SPRITE = asset.sprite("magbomb") -- `"0c-27"` (`Geyser`/`Whirlpl`/`Blckhole` thrown orb)
local GEYSER_SPRITE = asset.sprite("bomb-cube-arm") -- `"0c-0b"` (`Geyser` center pillar `anim 0/1/2`)
local VORTEX_SPRITE = asset.sprite("vortex") -- `"10-35"`
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local BUBBLER_BURST_FX = new.effect { sprite = asset.sprite("bubbler-burst"), anim = 0, palette = 0, steps = 26 }
local GEYSER_SOUND = asset.sound("geyser") -- SFX `0xB2`
local FREEZE_SOUND = asset.sound("freeze") -- SFX `0xAE`
local VORTEX_OPEN_SOUND = asset.sound("vortex-open") -- SFX `0x11B`
local THROW_SOUND = asset.sound("minibomb-throw") -- SFX `0x77`

-- =============================================================================
-- 8. Non-Dimming Geyser (`103`, hole-only `3x3`!), Whirlpl (`109`, `120`f), Blckhole (`110`, `240`f)
-- =============================================================================
type ThrowTimer = { timer: number }

local GEYSER_ORTHO: { { number } } = { { 0, -1 }, { 0, 1 }, { 1, 0 }, { -1, 0 } }
local GEYSER_DIAGS: { { number } } = { { 1, -1 }, { -1, 1 }, { 1, 1 }, { -1, -1 } }

local function spawn_geyser_ring(me: Object, lx: number, ly: number, offsets: { { number } })
    for _, off in offsets do
        local nx, ny = lx + off[1], ly + off[2]
        if field.valid(nx, ny) then
            hitbox.spawn(me, {
                panel_x = nx,
                panel_y = ny,
                element = 2, -- aqua
                z = 0,
                region = regions.single,
                hit_effect = nil,
                target = collision.hits_navis,
                self_type = collision.attack,
                damage = me.damage,
                stamina = me.stamina,
                hit_mod = 3,
            })
            local cx, cy = field.center(nx, ny)
            battle.effect(Vec3.new(cx, cy, 0), BUBBLER_BURST_FX)
        end
    end
end

type GeyserBallState = { land_px: number, land_py: number, ticks_left: number, vz: number, erupt_stage: number, stage_wait: number }

local GEYSER_BALL_KIND = new.kind {
    id = "field/geyser-ball",
    pool = "attack",
    state = { land_px = "i8", land_py = "i8", ticks_left = "u8", vz = "i32", erupt_stage = "u8", stage_wait = "u8" },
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
            sp:load(MAGBOMB_SPRITE)
            sp.shadow = "with_sprite"
            sp.palette = 0
            sp:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            s.ticks_left = 43
            s.vz = 0x02_72EF
            s.erupt_stage = 0
            s.stage_wait = 0
            me.vel = Vec3.new(me.facing * 0x02_E666, 0, 0x02_72EF)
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
            if s.erupt_stage > 0 then
                s.stage_wait -= 1
                if s.stage_wait == 0 then
                    if s.erupt_stage == 1 then
                        me.anim, me.anim_loaded = 1, 0xFF
                        spawn_geyser_ring(me, s.land_px, s.land_py, GEYSER_ORTHO)
                        s.erupt_stage = 2
                        s.stage_wait = 15
                    elseif s.erupt_stage == 2 then
                        me.anim, me.anim_loaded = 2, 0xFF
                        battle.play_sound(FREEZE_SOUND)
                        spawn_geyser_ring(me, s.land_px, s.land_py, GEYSER_DIAGS)
                        s.erupt_stage = 3
                        s.stage_wait = 20
                    else
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                end
                me:update_sprite()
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
            -- AE2E `Atk2F` (`0x080AB428`): erupts ONLY on an in-bounds HOLE (`not field.solid(lx, ly)`)!
            if field.valid(lx, ly) and not field.solid(lx, ly) then
                me.panel_x, me.panel_y = lx, ly
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                me.visible = true
                local sp = me.sprite
                sp:load(GEYSER_SPRITE)
                sp.shadow = "with_sprite"
                sp.palette = 0
                sp:set_flip(0)
                me.anim, me.anim_loaded = 0, 0xFF
                hitbox.spawn(me, {
                    panel_x = lx,
                    panel_y = ly,
                    element = 2, -- aqua
                    z = 0,
                    region = regions.single,
                    hit_effect = nil,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.play_sound(GEYSER_SOUND)
                s.erupt_stage = 1
                s.stage_wait = 20
                me:update_sprite()
                return
            end
            me.visible = false
            local cx, cy = me.pos.x, me.pos.y
            if field.valid(lx, ly) then
                cx, cy = field.center(lx, ly)
            end
            battle.effect(Vec3.new(cx, cy, 0), PUFF_FX)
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
            local origin = Vec3.new(int.i32(p.x - me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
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
                if not field.check(lx, ly, panels.SOLID, panels.OCCUPIED) then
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
    lockout = 60,
    flags = { "has_damage", "standard_library", "library" },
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
    geyser = geyser,
    whirlpl = whirlpl,
    blckhole = blckhole,
}
