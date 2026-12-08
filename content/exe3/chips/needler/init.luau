--!strict

local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local element = require("@exelib/element")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local panels = require("@exelib/panels")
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
local BLAST_SOUND = asset.sound("hit-bomb")
local SPREADER_SOUND = asset.sound("spreader")
local NEEDLER_SPRITE = asset.sprite("needler")
local NEEDLER_DART_SPRITE = asset.sprite("needler-dart")
local HIT_SOUND = asset.sound("hit") -- A6BE 0x6F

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
    id = "needler/needler-shot",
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
    id = "needler/needler-turret",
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
    id = "needler/needler-controller",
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

local chips: { [string]: Chip } = {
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
}

return chips
