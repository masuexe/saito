--!strict
-- EXE3 Guardian statue obstacle (AtkObj 0x32, A6BE 0x080DBEFC; stage actor type 0x06 at 0x08005BAC;
-- also summoned by Guardian Mega chip 0x0CB and Heavy stage TurnGuardian Eff 0x0F).

local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local hitbox = require("../lib/hitbox")
local punisher = require("../chips/punisher").punisher
local regions = require("@exelib/regions")
local rising_bubble = require("./rising_bubble")
local sparks = require("../lib/sparks")

local SOLID_PANEL, OCCUPIED_PANEL = 0x10, 0x0F880080
local GUARDIAN_STRIKE_REGION: { [number]: Region } = {
    [0] = new.region { field = { require = 0x0020_0000, forbid = 0 } },
    [1] = new.region { field = { require = 0x0040_0000, forbid = 0 } },
}

local GUARDIAN_SPRITE = asset.sprite("guardian-obj") -- 10-1f
local LIGHTNING_FX = new.effect { sprite = asset.sprite("lightning"), anim = 0, palette = 0, steps = 8 }
-- ROM SimpleEffectSpriteTable (`0x080EDB88`): row 4 (`0x080DC088`/`0x080DC118`/`0x080DC176`) = `14-09` anim 2 (4t);
-- row 5 (`0x080DBF66`) = `14-09` anim 3 (4t).
local PUFF_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 2, palette = 0, steps = 4 }
local ARRIVAL_FLASH_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 3, palette = 0, steps = 4 }
local LIGHTNING_SFX = asset.sound("lightning") -- 0xBB

type GuardianStatueState = {
    staged: boolean,
    strike: boolean,
    attackers: number,
}

local GUARDIAN_SIDE0_HITS, GUARDIAN_SIDE1_HITS = 0xAA00_0000, 0x5500_0000

local function guardian_avenging_side(hits: number): number?
    local by0, by1 = bit32.btest(hits, GUARDIAN_SIDE0_HITS), bit32.btest(hits, GUARDIAN_SIDE1_HITS)
    if by1 and not by0 then
        return 0
    elseif by0 and not by1 then
        return 1
    end
    return nil
end

local GUARDIAN_STRIKE_KIND = new.kind {
    id = "mega/guardian-strike",
    pool = "effect",
    update = dimming_chips.phases {
        name = "Guardian",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local statue = me.related1
                if statue and statue.active then
                    (statue.state :: GuardianStatueState).strike = true
                end
                me.timer = 60 -- ROM 0x3C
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

-- ROM Dim 0x0C (`0x080F9534`): telop names chip 0x175 (`punisher`: "Punisher" / "バチアタリ" / "神罚").
local GUARDIAN_TELOP: DimmingTelop = { chip = punisher }

local guardian = {}

local GUARDIAN_STATUE_KIND: Kind
GUARDIAN_STATUE_KIND = new.kind {
    id = "mega/guardian-statue",
    pool = "attack",
    state = { staged = "bool", strike = "bool", attackers = "u32" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(GUARDIAN_SPRITE)
            sp.shadow = "ground"
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.hp, me.max_hp = 10, 10
            me.timer = 6000 -- ROM 0x1770
            me.timer2 = 3
            if not (me.state :: GuardianStatueState).staged then
                local p = me.pos
                battle.effect(Vec3.new(p.x, p.y, int.i32(p.z + 0x10_0000)), ARRIVAL_FLASH_FX)
            end
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.neutral_object, collision.everything, 3)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            me.visible = true
            obstacle.take_hits(me)
            me:hit_spark()
            obstacle.tick_lifetime(me)
            local act = obstacle.react(me, "breaks")
            if act ~= nil then
                local s = me.state :: GuardianStatueState
                local function leave_statue()
                    me.collision:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                end
                local function puff_statue()
                    local p = me.pos
                    battle.effect(Vec3.new(p.x, p.y, int.i32(p.z + 0x10_0000)), PUFF_FX)
                end
                local function destroy_statue()
                    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
                    obstacle.unregister(me)
                    if me.hp == 0 then
                        local hits = me.collision.hit_flags
                        s.attackers = hits
                        if hits ~= 0 then
                            me.action = obstacle.action_byte(me, 9)
                            me.phase, me.phase_init = 0, 0
                            return
                        end
                    end
                    puff_statue()
                    rising_bubble.spawn(me.pos, 0)
                    leave_statue()
                end

                if act == 0 then
                    local t = me.timer2 - 1
                    me.timer2 = int.u16(t)
                    if t == 0 then
                        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
                            destroy_statue()
                        else
                            me.collision:set_region(regions.single)
                            me.action = obstacle.action_byte(me, 8)
                            me.phase, me.phase_init = 0, 0
                        end
                    end
                elseif act == 1 then
                    me.run_while_paused = false
                    obstacle.return_to_idle(me)
                elseif act == 2 then
                    destroy_statue()
                elseif act == 4 then
                    obstacle.paralyzed(me)
                elseif act == 5 then
                    obstacle.knocked_back(me)
                elseif act == 8 then
                    -- Idle standing (`0x080DC018`)
                elseif act == 9 then
                    -- Retaliation sequence (`0x080DC040..0x080DC13A`)
                    local ph = me.phase
                    if ph == 0 then
                        if not battle.dimmed() then
                            me.prevent_anim = 0
                            local side = if battle.over() then nil else guardian_avenging_side(s.attackers)
                            if side == nil then
                                puff_statue()
                                leave_statue()
                            else
                                me.alliance = side
                                local ctrl = battle.spawn(GUARDIAN_STRIKE_KIND, Vec3.zero)
                                if ctrl then
                                    ctrl.panel_x, ctrl.panel_y = me.panel_x, me.panel_y
                                    ctrl.element = 3
                                    ctrl.related1 = me
                                    ctrl.alliance = side
                                    ctrl.damage, ctrl.stamina = me.damage, me.stamina
                                end
                                dimming.start(side, true, ctrl, me, GUARDIAN_TELOP)
                                me.phase = 4
                            end
                        end
                    elseif ph == 4 then
                        if s.strike then
                            local region = GUARDIAN_STRIKE_REGION[me.alliance]
                            hitbox.dim(me, {
                                panel_x = me.panel_x,
                                panel_y = me.panel_y,
                                element = 3, -- Elec (`0x080DC0B4`)
                                z = 0,
                                region = region,
                                hit_effect = sparks.elec,
                                target = collision.hits_navis,
                                self_type = collision.piercing_break,
                                damage = me.damage,
                                stamina = me.stamina,
                                hit_mod = 3,
                            })
                            battle.region_effects(me.panel_x, me.panel_y, region, me.alliance, LIGHTNING_FX, 0)
                            battle.shake_camera(1, 60)
                            battle.play_sound(LIGHTNING_SFX)
                            me.anim = 1
                            me.phase = 8
                        end
                    elseif ph == 8 then
                        local steps_req = if me.sprite.animation == 1 then 36 else 29
                        if me.sprite.steps >= steps_req then
                            puff_statue()
                            me.phase = 12
                        end
                    else
                        me.collision:set_region(nil)
                        me.visible = false
                        if not battle.dimmed() then
                            me:set_lifecycle("destroy")
                        end
                    end
                end
            end
            me:update_sprite_while_paused()
            if me.lifecycle == "update" then
                me.collision:present()
            end
        else
            me:unreserve_panel(me.future_panel_x, me.future_panel_y)
            obstacle.unregister(me)
            me:destroy()
        end
    end,
    place = function(spec: PlaceSpec): Object?
        local x, y = spec.panel_x, spec.panel_y
        if not field.valid(x, y) then
            return nil
        end
        local o = battle.spawn(GUARDIAN_STATUE_KIND)
        if not o then
            return nil
        end
        local panel = field.panel(x, y)
        local side = if panel then panel.alliance else spec.side
        o.panel_x, o.panel_y = x, y
        o.future_panel_x, o.future_panel_y = x, y
        o.alliance, o.flip = side, 0
        o.element = 0
        o:set_damage_word(200)
        ;(o.state :: GuardianStatueState).staged = true
        o.run_while_paused = true
        o.run_while_dimmed = true
        obstacle.register(o, side, 1)
        return o
    end,
}

guardian.kind = GUARDIAN_STATUE_KIND

return guardian
