--!strict
-- EXE3 CopyDmg (0x0C2, ROM Action 0x09 A6BE 0x080B18A0 -> AtkObj 0x05 0x080D61EC):
--   - MegaMan plays buster-shoot (`0x0C + style`), fires unseen row-scanning probe on frame 2 (`s.timer == 2`)
--     with SFX `0x6E` (`buster-shot`), waits buster rapid recovery (`0x080B59D4`) + 10t with `attack_lockout = 10`.
--   - Probe (`14-05` anim 6 invisible -> anim 11 `0x0B` visible on mark) steps 1 panel/tick and marks ANY
--     enemy actor (BOTH viruses and navis per `0x080D633E: 0x00C00000` + `0x080ADB9C`, unlike BN4-6 player-only)
--     for 90 ticks (`0x5A`) with SFX `0x98` (`copydmg`).

local anims = require("../lib/anims")
local collision = require("../rules/collision")
local projectile = require("../lib/projectile")
local regions = require("@exelib/regions")

local HIT_SPARKS = asset.sprite("hit-sparks")
local SHOT_SOUND = asset.sound("buster-shot")
local MARK_SOUND = asset.sound("copydmg")

local PROBE_ANIM = 6
local MARK_ANIM = 11
local MARK_TICKS = 90
local SIXTH_ELEMENT = 5

local function carry_side(me: Object): number
    return if me.alliance == 0 then 1 else 0
end

local function actor_at(x: number, y: number, side: number): Object?
    for _, o in battle.alive_actors(side) do
        if o.panel_x == x and o.panel_y == y then
            return o
        end
    end
    return nil
end

local function vanish(me: Object)
    me.visible = false
    me:set_lifecycle("finish")
end

local COPYDMG_MARK = new.kind {
    id = "copydmg/mark",
    pool = "attack",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            local sprite = me.sprite
            sprite:load(HIT_SPARKS)
            sprite.shadow = "with_sprite"
            me.anim, me.anim_loaded = PROBE_ANIM, PROBE_ANIM
            sprite:set_animation(PROBE_ANIM)
            sprite:step()
            me:set_coordinates_from_panel()
            me.vel = Vec3.new(me.facing, me.vel.y, me.vel.z)
            me.element = SIXTH_ELEMENT
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 0)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if c.hit_flags ~= 0 then
                c:set_region(nil)
                local target = actor_at(me.panel_x, me.panel_y, 1 - me.alliance)
                if target then
                    me.related1 = target
                    battle.set_damage_carry(carry_side(me), {
                        this_tick = 0,
                        previous = 0,
                        source = me,
                        target = target,
                    })
                    me.anim, me.anim_loaded = MARK_ANIM, 0xFF
                    me.visible = true
                    me.timer = MARK_TICKS
                    battle.play_sound(MARK_SOUND)
                    me.pos = target.pos
                    me:set_lifecycle("destroy")
                    me:update_sprite()
                    return
                end
                vanish(me)
                return
            end
            if battle.time_up() then
                vanish(me)
                return
            end
            me.panel_x = me.panel_x + me.vel.x
            me:set_coordinates_from_panel()
            me:update_collision_panels()
            if not field.valid(me.panel_x, me.panel_y) then
                vanish(me)
                return
            end
            c:present()
            me:update_sprite()
        elseif l == "destroy" then
            local side = carry_side(me)
            local rec = battle.damage_carry(side)
            local target = me.related1
            if rec.source == me and rec.target ~= nil and target and target.active then
                me.pos = target.pos
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t > 0 then
                    me:update_sprite()
                    return
                end
            end
            if rec.source == me then
                battle.set_damage_carry(side, {
                    this_tick = rec.this_tick,
                    previous = rec.previous,
                    source = nil,
                    target = nil,
                })
            end
            vanish(me)
        else
            me:destroy()
        end
    end,
}

local function spawn_mark(owner: Object, x: number, y: number, damage: number): Object?
    if not field.valid(x, y) then
        return nil
    end
    local o = battle.spawn_at_end(COPYDMG_MARK, Vec3.new(y, 0, owner.pos.z + 0x18_0000))
    if o then
        o.panel_x, o.panel_y = x, y
        o:set_damage_word(damage)
        o.alliance, o.flip = owner.alliance, owner.flip
    end
    return o
end

type State = { timer: number }

local copydmg: Chip = {
    action = new.action {
        id = "copydmg/action",
        state = { timer = "i16" },
        update = function(me: Object, s: State)
            local step = me.step
            if step == 0 then
                if me.step_init == 0 then
                    me:set_animation(anims.buster_shoot(me))
                    me:set_status("using_action", true)
                    me.step_init = 4
                    s.timer = 0
                end
                if s.timer == 2 then
                    battle.play_sound(SHOT_SOUND)
                    local sx = me.panel_x + me.facing
                    local damage = int.u32(me.attack_damage + me.hit_param * 0x10000)
                    spawn_mark(me, sx, me.panel_y, damage)
                    me.attack_count = projectile.recovery(me, sx, me.panel_y, battle.navi(me.alliance).rapid)
                    me.step, me.step_init = 4, 0
                    return
                end
                s.timer += 1
                if s.timer >= 5 then
                    me.step, me.step_init = 4, 0
                end
            elseif step == 4 then
                if me.step_init == 0 then
                    s.timer = math.max(1, me.attack_count)
                    me.step_init = 4
                end
                s.timer -= 1
                if s.timer <= 0 then
                    me.attack_lockout = 10
                    s.timer = 10
                    me.step, me.step_init = 8, 0
                end
            else
                s.timer -= 1
                if s.timer <= 0 then
                    me.related1 = nil
                    me:exit_attack()
                end
            end
        end,
    },
    codes = { "A", "F", "H", "L", "Y", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 18,
    damage = 0,
    hit_param = 0,
    lockout = 4,
    flags = { "standard_library", "library" },
}

return { copydmg = copydmg }
