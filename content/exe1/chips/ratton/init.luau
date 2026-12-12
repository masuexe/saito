--!strict
-- Act00_Chip23_RattonWave (AREE 0x08058564) and Atk2D (0x080744FC).
local collision = require("../rules/collision")

local RATTON = asset.sprite("ratton")
local LAUNCH = asset.sound("ratton-launch")
local IMPACT = asset.sound("hit-bomb")
local BLAST = new.effect { sprite = asset.sprite("deletion"), anim = 0, palette = 0, steps = 17 }
local FALL = new.effect { sprite = asset.sprite("warp-beam"), anim = 4, palette = 0, steps = 4 }

type State = { tier: number, next_x: number }

-- Test the current column only when crossing its center. Keep fractional
-- progress between columns, then snap to the center on the single turn.
local function move(me: Object, s: State)
    local pos, vel = me.pos, me.vel
    me.pos = Vec3.new(pos.x + vel.x, pos.y + vel.y, 0)
    if vel.x ~= 0 and field.valid(s.next_x, me.panel_y) then
        local cx, cy = field.center(s.next_x, me.panel_y)
        if (me.pos.x - cx) * me.facing >= 0 then
            local enemy = battle.player(1 - me.alliance)
            if enemy and enemy.active and enemy.panel_x == s.next_x and enemy.panel_y ~= me.panel_y then
                me.pos = Vec3.new(cx, cy, 0)
                me.vel = Vec3.new(0, if enemy.panel_y < me.panel_y then -math.abs(vel.x) else math.abs(vel.x), 0)
            end
            s.next_x += me.facing
        end
    end
    me:set_panel_from_coordinates()
end

local ratton = new.kind {
    id = "ratton/projectile",
    pool = "attack",
    state = { tier = "u8", next_x = "i8" },
    update = function(me: Object)
        if me.lifecycle == "destroy" or battle.over() then
            me:destroy()
            return
        end
        local s = me.state :: State
        if me.lifecycle == "init" then
            if not me:create_collision() then
                me:free()
                return
            end
            me:set_coordinates_from_panel()
            me.sprite:load(RATTON)
            me.sprite.shadow = "with_sprite"
            me.sprite.palette = s.tier
            me.sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.sprite:set_animation(0)
            me.visible = true
            me.hp = 20 + 10 * s.tier
            me.max_hp = me.hp
            s.next_x = me.panel_x + me.facing
            local speed = if s.tier == 2 then 0x03_8000 else 0x02_8000
            me.vel = Vec3.new(me.facing * speed, 0, 0)
            me:setup_collision(collision.attack_object, collision.player_target, 0)
            me.collision:present()
            me:set_lifecycle("update")
            return
        end
        local c = me.collision
        c:remove()
        -- Contact detonates the projectile. Incoming shots instead drain HP.
        if bit32.band(c.hit_flags, 0x3F800001) ~= 0 or me:take_damage(2) < 0 then
            battle.play_sound(IMPACT)
            battle.effect(me.pos, BLAST, me.alliance)
            me:destroy()
            return
        end
        move(me, s)
        if not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
            battle.effect(me.pos, FALL, me.alliance)
            me:destroy()
            return
        end
        c.panel_x, c.panel_y = me.panel_x, me.panel_y
        c:present()
        me.sprite:step()
    end,
}

local function make(id: string, codes: { string }, tier: number, damage: number): ChipSpec
    return {
        codes = codes,
        element = "null",
        family = "null",
        class = "standard",
        rarity = tier,
        mb = 0,
        damage = damage,
        hit_param = 0,
        lockout = 30,
        slot_in_limit = 0,
        flags = { "has_damage" },
        action = new.action {
            id = id,
            state = { timer = "u8" },
            update = function(me: Object, s: { timer: number })
                if me.step_init == 0 then
                    me:set_animation(35)
                    me:set_status("using_action", true)
                    s.timer = 0
                    me.step_init = 4
                    return
                end
                s.timer += 1
                if s.timer == 13 then
                    battle.play_sound(LAUNCH)
                    local x, y = me.panel_x + me.facing, me.panel_y
                    if not field.valid(x, y) then
                        return
                    end
                    if not field.solid(x, y) then
                        local cx, cy = field.center(x, y)
                        battle.effect(Vec3.new(cx, cy, 0), FALL, me.alliance)
                        return
                    end
                    local o = battle.spawn(ratton, me.pos)
                    if o then
                        o.alliance, o.flip = me.alliance, me.flip
                        o.panel_x, o.panel_y = x, y
                        o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        ;(o.state :: State).tier = tier
                    end
                elseif s.timer == 34 then
                    me:exit_attack()
                end
            end,
        },
    }
end

return {
    ratton1 = make("ratton1", { "A", "B", "C", "D", "E" }, 0, 80),
    ratton2 = make("ratton2", { "F", "G", "H", "I", "J" }, 1, 100),
    ratton3 = make("ratton3", { "K", "L", "M", "N", "O" }, 2, 120),
}
