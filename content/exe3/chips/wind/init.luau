--!strict
-- EXE3 Wind (0x08F) and Fan (0x090) (ROM-verified against A6BE Dim 5 0x080F8F3C -> AtkObj 0x2D 0x080DB4F4):
--   - Places an 80 HP destructible obstacle (`04-0b` pal 0 Wind / pal 1 Fan, 6000t life, class 1)
--     on solid unoccupied panel ahead (fails with puff if hole or occupied).
--   - Continuously blows away opponent Barriers/Auras (`collision.wind_strip`, bit 0x20 + Wind elem)
--     and pushes (Wind) or pulls (Fan) opponent Navis with SFX `nrthwind` (0xEF).

local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local element = require("@exelib/element")
local regions = require("@exelib/regions")

local WIND_FAN_SPRITE = asset.sprite("wind-fan")
local SMALL_PUFF_SPRITE = asset.sprite("small-puff")
local WIND_FX = new.effect { sprite = SMALL_PUFF_SPRITE, anim = 1, palette = 0, steps = 12 }
local PUFF_FX = new.effect { sprite = SMALL_PUFF_SPRITE, anim = 1, palette = 0, steps = 12 }
local WIND_SOUND = asset.sound("nrthwind")
local APPEAR_SOUND = asset.sound("appear")
local BLAST_SOUND = asset.sound("hit-bomb")

local WIND_ELEMENT = element.byte("null", { "wind" })
local SOLID_PANEL, OCCUPIED_PANEL = 0x10, 0x0F880080

type FanState = { pulls: boolean, tick: number }

local function fan_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    battle.effect(me.pos, PUFF_FX)
    if me.hp == 0 then
        battle.play_sound(BLAST_SOUND)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local FAN_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
        me.collision:set_region(regions.single)
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = fan_destroy,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.slide,
    [6] = obstacle.frozen,
    [7] = obstacle.bubbled,
    [8] = function(me: Object)
        if battle.over() or not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
            return
        end
        local s = me.state :: FanState
        if s.tick % 20 == 0 then
            -- Emit Wind barrier-strip hitbox across enemy area (bit 0x20 strips Barrier/Aura cleanly).
            battle.hitbox(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = WIND_ELEMENT,
                z = 0x10_0000,
                region = regions.other_area[me.alliance],
                hit_effect = nil,
                target = collision.hits_navis,
                self_type = collision.wind_strip,
                damage = 0,
                hit_mod = 0,
            })
            local opp = battle.player(bit32.bxor(me.alliance, 1))
            if opp and not opp:status("dead") then
                local step_dx = if s.pulls then -me.facing else me.facing
                local nx = opp.panel_x + step_dx
                local ny = opp.panel_y
                if field.valid(nx, ny) then
                    local p = field.panel(nx, ny)
                    if p and p.alliance == opp.alliance and p.kind ~= "missing" and p.kind ~= "broken" then
                        if opp:can_move() then
                            opp.panel_x = nx
                            opp:set_coordinates_from_panel()
                            opp:update_collision_panels()
                            battle.effect(opp.pos, WIND_FX)
                        end
                    end
                end
            end
            if s.tick % 40 == 0 then
                battle.play_sound(WIND_SOUND)
            end
        end
        s.tick += 1
    end,
}

local FAN_KIND = new.kind {
    id = "wind/fan-object",
    pool = "attack",
    state = { pulls = "bool", tick = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local s = me.state :: FanState
            local sprite = me.sprite
            sprite:load(WIND_FAN_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = if s.pulls then 1 else 0
            me.anim, me.anim_loaded = 0, 0xFF
            sprite:set_flip(bit32.bxor(me.alliance, 1))
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 80, 80
            me.timer = 6000
            s.tick = 0
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision:set_region(nil)
            me.collision:present()
            battle.play_sound(APPEAR_SOUND)
            battle.effect(me.pos, PUFF_FX)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me)
            me:hit_spark()
            obstacle.tick_lifetime(me)
            local a = obstacle.react(me, "destroys")
            if a then
                local fn = FAN_ACTIONS[a]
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

type CtrlState = { pulls: boolean }

local WIND_CTRL = new.kind {
    id = "wind/controller",
    pool = "effect",
    state = { pulls = "bool" },
    update = dimming_chips.phases {
        name = "Wind",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local user = me.related1
                local s = me.state :: CtrlState
                if user then
                    local tx = user.panel_x + user.facing
                    local ty = user.panel_y
                    if field.valid(tx, ty) and field.check(tx, ty, SOLID_PANEL, OCCUPIED_PANEL) then
                        local o = battle.spawn(FAN_KIND)
                        if o then
                            o.panel_x, o.panel_y = tx, ty
                            o.alliance, o.flip = user.alliance, user.flip
                            o.run_while_dimmed = true
                            ;(o.state :: FanState).pulls = s.pulls
                            obstacle.register(o, user.alliance, 1)
                        end
                    else
                        battle.effect(user.pos, PUFF_FX)
                    end
                end
                me.timer = 20
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t < 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

local function wind_hook(pulls: boolean): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(WIND_CTRL, user, spec)
        if o then
            local st = o.state :: CtrlState
            st.pulls = pulls
        end
        return o
    end
end

local wind: Chip = {
    codes = { "A", "E", "H", "O", "S", "*" },
    element = "null",
    family = "wind",
    class = "standard",
    rarity = 0,
    mb = 14,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = wind_hook(false),
}

local fan: Chip = {
    codes = { "A", "G", "L", "R", "T", "*" },
    element = "null",
    family = "wind",
    class = "standard",
    rarity = 0,
    mb = 14,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = wind_hook(true),
}

return {
    wind = wind,
    fan = fan,
}
