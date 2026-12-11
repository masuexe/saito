--!strict
-- EXE3 BlkBomb obstacle (AtkObj 0x42, A6BE 0x080DDFCC; stage actor type 0x07 at 0x08005BCC;
-- also thrown by BlkBomb1-3 chips 0x01B..0x01D).
--   - 100 HP Null-body destructible obstacle (`0c-22` `shadow = "ground"`).
--   - Detonates when struck by Fire-element damage (`0x080DE214..0x080DE29A`), blasting ALL panels
--     of whichever side's area the BlkBomb is currently standing on (SFX `0xED`, shake 60t).

local collision = require("../rules/collision")
local hitbox = require("../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local panels = require("@exelib/panels")

local BLKBOMB_SPRITE = asset.sprite("black-bomb") -- 0c-22
local BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 27 }
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local BLAST_SOUND = asset.sound("hit-bomb") -- 0x76
local BONUS_SOUND = asset.sound("damage-bonus") -- 0xED

local BLKBOMB_FLIGHT_TICKS = 45
local STAGE_DAMAGE = 150 -- ROM 0x08005BE2: `mov r6, #0x96`

local function blkbomb_destroy(me: Object)
    if (me.state :: { detonated: boolean }).detonated then
        if me.has_collision then
            me.collision:set_region(nil)
        end
        me:unreserve_panel(me.future_panel_x, me.future_panel_y)
        obstacle.release_tracking(me)
        obstacle.unregister(me)
        me.visible = false
        me:set_lifecycle("destroy")
        return
    end
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    local p = me.pos
    if me.hp == 0 then
        battle.effect(Vec3.new(p.x, p.y, p.z), BLAST_FX)
        battle.play_sound(BLAST_SOUND)
    else
        battle.effect(Vec3.new(p.x, p.y, p.z + 0x10_0000), PUFF_FX)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local BLKBOMB_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
            return
        end
        me.collision:set_region(regions.single)
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = function(me: Object)
        me.run_while_paused = false
        obstacle.return_to_idle(me)
    end,
    [2] = blkbomb_destroy,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.knocked_back,
    [6] = obstacle.frozen,
    [7] = obstacle.bubbled,
    [8] = function(me: Object)
        if battle.over() or not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
        end
    end,
}

local blkbomb = {}

type BlkBombState = { detonated: boolean, pending_blast: boolean }

local function blkbomb_quiet_destroy(me: Object)
    (me.state :: BlkBombState).detonated = true
    blkbomb_destroy(me)
end

local BLKBOMB_KIND: Kind
BLKBOMB_KIND = new.kind {
    id = "trap/blkbomb",
    pool = "attack",
    state = { detonated = "bool", pending_blast = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(BLKBOMB_SPRITE)
            -- ROM 0x080DE00C: `0c-22` part 0 is a 32x8 ground shadow (`shadow = "ground"`), unflipped, Null body.
            sprite.shadow = "ground"
            sprite.palette = 0
            me.anim, me.anim_loaded = 0, 0
            sprite:set_animation(0)
            sprite:step()
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0 -- Null body (only detonates on Fire hit!)
            me.hp, me.max_hp = 100, 100
            me.timer = 6000 - BLKBOMB_FLIGHT_TICKS
            local s = me.state :: BlkBombState
            s.detonated = false
            s.pending_blast = false
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.neutral_object, collision.everything, 3)
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            local s = me.state :: BlkBombState
            -- ROM 0x080DE0C6 & E3-14 (JP v1.1 / Legacy Collection):
            -- BlackBombs standing on a Lava panel ignite immediately — even during pre-fight intro
            -- before the first Custom Screen opens (e.g. SetLava on a preset BlackBomb).
            obstacle.take_hits(me, "keeps_damage")
            local cur_panel_check = field.panel(me.panel_x, me.panel_y)
            local lava_hit = not battle.dimmed() and cur_panel_check ~= nil and cur_panel_check.kind == "lava"
            if lava_hit then
                field.set_type(me.panel_x, me.panel_y, "normal")
                battle.spark(me, Vec3.new(me.pos.x, me.pos.y, 0x10_0000), sparks.fire)
            end
            local fire_hit = lava_hit or (me.has_collision and me.collision:element_damage(1) > 0)
            if fire_hit then
                s.pending_blast = true
                if me.has_collision then
                    me.collision:set_region(nil)
                end
            end
            if s.pending_blast then
                if battle.dimmed() then
                    me:update_sprite()
                    if me.has_collision then
                        me.collision:present()
                    end
                    return
                end
                local cur_panel = field.panel(me.panel_x, me.panel_y)
                local target_side = if cur_panel then cur_panel.alliance else bit32.bxor(me.alliance, 1)
                local attacker_side = bit32.bxor(target_side, 1)
                me.alliance, me.flip = attacker_side, 0
                local blast_area = regions.other_area[attacker_side]
                if battle.paused() or not battle.fighting() then
                    -- Pre-fight / intro detonation (before Turn 1 Custom Screen): players have not entered
                    -- fight hit-intake yet, so resolve Fire blast damage against any Navi in target_side's area.
                    for sid = 0, 1 do
                        local navi = battle.player(sid)
                        if navi and navi.active and not navi:status("dead") and not navi:status("invulnerable") then
                            local np = field.panel(navi.panel_x, navi.panel_y)
                            if np and np.alliance == target_side then
                                local mult = bit32.lshift(1, battle.weakness(navi.element, 1))
                                local dmg = math.min(0xFFFF, me.damage * mult)
                                navi:subtract_hp(dmg)
                                battle.spark(navi, navi.pos, sparks.fire)
                            end
                        end
                    end
                else
                    hitbox.spawn(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 1, -- fire
                        z = 0,
                        region = blast_area,
                        hit_effect = sparks.fire,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                end
                battle.region_effects(me.panel_x, me.panel_y, blast_area, attacker_side, BLAST_FX, 0)
                battle.play_sound(BONUS_SOUND)
                battle.shake_camera(1, 60)
                blkbomb_quiet_destroy(me)
                return
            end
            me:hit_spark()
            if not battle.dimmed() then
                obstacle.tick_lifetime(me)
                if me.timer == 0 then
                    local p = me.pos
                    battle.effect(Vec3.new(p.x, p.y, p.z + 0x10_0000), PUFF_FX)
                    blkbomb_quiet_destroy(me)
                    return
                end
            end
            local a = obstacle.react(me, "breaks")
            if a then
                local fn = BLKBOMB_ACTIONS[a]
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
    place = function(spec: PlaceSpec): Object?
        local x, y = spec.panel_x, spec.panel_y
        if not field.valid(x, y) then
            return nil
        end
        local panel = field.panel(x, y)
        local side = if panel then panel.alliance else spec.side
        local o = battle.spawn(BLKBOMB_KIND)
        if not o then
            return nil
        end
        o.panel_x, o.panel_y = x, y
        o.alliance, o.flip = side, 0
        o:set_damage_word(STAGE_DAMAGE)
        o.run_while_paused = true
        o.run_while_dimmed = true
        obstacle.register(o, side, 0)
        return o
    end,
}

blkbomb.kind = BLKBOMB_KIND

return blkbomb
