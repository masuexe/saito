--!strict
-- Act00_Chip04_BombQuake (AREE 0x080579BA) and Atk0A (0x08070130).
local regions = require("@exelib/regions")
local collision = require("../rules/collision")
local hitbox = require("../lib/hitbox")

local BOMB = asset.sprite("bomb")
local THROW = asset.sound("minibomb-throw")
local IMPACT = asset.sound("hit-bomb")
local BLAST = new.effect { sprite = asset.sprite("bomb-blast"), anim = 0, palette = 0, steps = 28 }

-- Eff04 only collides on its first tick. A hole at the center cancels
-- the whole burst. Elsewhere it removes just that panel from the pattern.
local function land(me: Object, region: Region)
    me:set_panel_from_coordinates()
    local x, y = me.panel_x, me.panel_y
    if not field.valid(x, y) or not field.solid(x, y) then
        return
    end
    for _, offset in region.panels or {} do
        local px, py = x + offset[1], y + offset[2]
        if field.valid(px, py) and field.solid(px, py) then
            local cx, cy = field.center(px, py)
            battle.effect(Vec3.new(cx, cy, 0), BLAST)
            hitbox.spawn(me, {
                panel_x = px,
                panel_y = py,
                element = 0,
                region = regions.single,
                self_type = collision.attack,
                target = collision.ally_and_obstacle,
                damage = me.damage,
                hit_mod = 0,
            })
        end
    end
    battle.play_sound(IMPACT)
end

-- The first eight ticks play the windup at the thrower's starting position.
-- Atk0A advances velocity before height and lands by timer, even if z > 0.
local RELEASE = 8
local FLIGHT = 40
local thrown = new.kind {
    id = "bomb/thrown",
    pool = "attack",
    state = { region = "region" },
    update = function(me: Object)
        if me.lifecycle == "destroy" then
            me:destroy()
            return
        end
        if battle.over() then
            me:free()
            return
        end
        if me.lifecycle == "init" then
            me.sprite:load(BOMB)
            -- Sprite 0x6E's first part is the bomb itself. It follows z.
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(me.alliance)
            me.sprite:set_animation(0)
            me.visible = true
            me.timer = 0
            me:set_lifecycle("update")
            return
        end
        me.timer += 1
        local pos = me.pos
        if me.timer == RELEASE then
            me.sprite:set_animation(1)
            me.pos = Vec3.new(pos.x + me.facing * 0x04_0000, pos.y, pos.z + 0x30_0000)
            me.vel = Vec3.new(me.facing * 0x02_E666, 0, 0x02_0666)
        elseif me.timer > RELEASE + FLIGHT then
            land(me, (me.state :: { region: Region }).region)
            me.visible = false
            me:set_lifecycle("destroy")
        else
            if me.timer > RELEASE then
                local vel = me.vel
                local vz = vel.z - 0x2800
                me.vel = Vec3.new(vel.x, 0, vz)
                me.pos = Vec3.new(pos.x + vel.x, pos.y, pos.z + vz)
            end
            me.sprite:step()
        end
    end,
}

local function make(id: string, codes: { string }, rarity: number, damage: number, region: Region): ChipSpec
    return {
        codes = codes,
        element = "null",
        family = "null",
        class = "standard",
        rarity = rarity,
        mb = 0,
        damage = damage,
        hit_param = 0,
        lockout = 60,
        slot_in_limit = 0,
        flags = { "has_damage" },
        action = new.action {
            id = id,
            state = { timer = "u8" },
            update = function(me: Object, s: { timer: number })
                if me.step_init == 0 then
                    me:set_animation(10)
                    me:set_status("using_action", true)
                    local bomb = battle.spawn(thrown, me.pos)
                    if bomb then
                        bomb.alliance, bomb.flip = me.alliance, me.flip
                        bomb:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        ;(bomb.state :: { region: Region }).region = region
                    end
                    s.timer = 0
                    me.step_init = 4
                    return
                end
                s.timer += 1
                if s.timer == 7 then
                    battle.play_sound(THROW)
                elseif s.timer == 22 then
                    me:exit_attack()
                end
            end,
        },
    }
end

return {
    minibomb = make("minibomb", { "C", "E", "J", "L", "P" }, 0, 50, regions.single),
    lilbomb = make("lilbomb", { "B", "D", "G", "O", "T" }, 0, 50, regions.wide),
    crosbomb = make("crosbomb", { "B", "D", "H", "J", "L" }, 1, 70, regions.plus),
    bigbomb = make("bigbomb", { "B", "G", "O", "S", "T" }, 3, 90, regions.square),
}
