--!strict
-- Act00_Chip17 (AREE 080581CC). Each shot is a separate Atk22 (08072DAC).
local attachment = require("@exelib/attachment")
local obj_attachment = require("../objects/attachment")
local collision = require("../rules/collision")

local BOW = attachment.look { sprite = asset.sprite("bow"), palette = 0 }
local ARROW = asset.sprite("arrow")
local FIRE = asset.sound("spreader")
local HIT = asset.sound("arrow-hit")
local STEP = 4
local BURST = 8

local arrow = new.kind {
    id = "arrow/shot",
    pool = "attack",
    state = { burst = "bool" },
    update = function(me: Object)
        if battle.over() then
            me:destroy()
            return
        end
        if me.lifecycle == "init" then
            if not me:create_collision() then
                me:free()
                return
            end
            me.sprite:load(ARROW)
            me.sprite:set_flip(1 - me.alliance)
            me.sprite:set_animation(0)
            me.visible = true
            me:setup_collision(collision.attack, collision.ally_and_obstacle, 0)
            me.collision:present()
            me.timer = STEP
            me:set_lifecycle("update")
            return
        end
        local s = me.state :: { burst: boolean }
        me.timer -= 1
        if s.burst then
            if me.timer == 0 then
                me:destroy()
            else
                me.sprite:step()
            end
            return
        end
        local c = me.collision
        c:remove()
        if c.hit_flags ~= 0 then
            s.burst = true
            me.timer = BURST
            me.sprite:set_animation(2)
            battle.play_sound(HIT)
            return
        end
        if me.timer == 0 then
            me.timer = STEP
            local x = me.panel_x + me.facing
            if not field.valid(x, me.panel_y) then
                me:destroy()
                return
            end
            me.panel_x, c.panel_x = x, x
            local cx, cy = field.center(x, me.panel_y)
            me.pos = Vec3.new(cx, cy, me.pos.z)
        end
        c:present()
        me.sprite:step()
    end,
}

local function pose(me: Object, anim: number)
    me:set_animation(17 + anim)
    attachment.attach(obj_attachment.kind, me, BOW, "related", { anim = anim })
end

local function shoot(me: Object)
    pose(me, 1)
    battle.play_sound(FIRE)
    local x, y = me.panel_x + me.facing, me.panel_y
    if not field.valid(x, y) then
        return
    end
    local cx, cy = field.center(x, y)
    local o = battle.spawn(arrow, Vec3.new(cx, cy, me.pos.z + 0x1A_0000))
    if o then
        o.panel_x, o.panel_y = x, y
        o.alliance, o.flip = me.alliance, me.flip
        o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
    end
end

local function make(id: string, codes: { string }, rarity: number, damage: number, delay: number): ChipSpec
    return {
        codes = codes,
        element = "null",
        family = "null",
        class = "standard",
        rarity = rarity,
        mb = 0,
        damage = damage,
        hit_param = 0,
        lockout = 0,
        slot_in_limit = 0,
        flags = { "has_damage" },
        action = new.action {
            id = id,
            state = { timer = "u8", shots = "u8" },
            update = function(me: Object, s: { timer: number, shots: number })
                if me.step_init == 0 then
                    pose(me, 0)
                    me:set_status("using_action", true)
                    s.timer, s.shots = 24, 0
                    me.step_init = 4
                    return
                end
                s.timer -= 1
                if s.timer > 0 then
                    return
                end
                if s.shots < 3 then
                    shoot(me)
                    s.shots += 1
                    s.timer = delay
                elseif s.shots == 3 then
                    pose(me, 2)
                    s.shots = 4
                    s.timer = 7
                else
                    me.related1 = nil
                    me:exit_attack()
                end
            end,
        },
    }
end

return {
    triarrow = make("triarrow", { "A", "B", "C", "D", "E" }, 0, 40, 20),
    trispear = make("trispear", { "F", "G", "H", "I", "J" }, 1, 50, 14),
    trilance = make("trilance", { "K", "L", "M", "N", "O" }, 3, 60, 8),
}
