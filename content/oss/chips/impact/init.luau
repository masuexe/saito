--!strict
-- Act00_Chip09 (punch), Chip18 (Hammer) and Chip29 (Gaia).
local attachment = require("@exelib/attachment")
local obj_attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local sparks = require("../lib/sparks")
local strike = require("../lib/strike")
local wind = require("@self/wind")
local charge = require("@self/charge")

local PUNCH = asset.sprite("punch")
local SWING = asset.sound("punch")
local SMASH = asset.sound("gutsman-smash")
local MISS = asset.sound("hammer-miss")
local WAVE = asset.sprite("gaia-wave")
local BLAST = asset.sound("hit-bomb")
local DUST = new.effect { sprite = asset.sprite("small-puff"), anim = 0, palette = 0, steps = 16 }

local function punch(id: string, ice: boolean): ChipSpec
    local arm = attachment.look { sprite = PUNCH, palette = if ice then 1 else 0 }
    return {
        codes = { "B", "H", "M", "N", "T" }, element = if ice then "aqua" else "null",
        family = if ice then "aqua" else "null", class = "standard",
        rarity = if ice then 1 else 0, damage = if ice then 150 else 160, flags = { "has_damage" },
        action = new.action {
            id = id,
            state = { timer = "u8" },
            update = function(me: Object, s: { timer: number })
                if me.step_init == 0 then
                    me:set_animation(38)
                    me:set_status("using_action", true)
                    attachment.attach(obj_attachment.kind, me, arm, "related", { anim = 0 })
                    battle.play_sound(SWING)
                    me.step_init = 4
                    s.timer = 0
                    return
                end
                s.timer += 1
                if s.timer == 5 then
                    strike.panel(me, me.panel_x + me.facing, me.panel_y, strike.power(me),
                        if ice then 2 else 0, 2, collision.punch, if ice then sparks.aqua else sparks.sword)
                elseif s.timer == 23 then
                    me.related1 = nil
                elseif s.timer == 30 then
                    me:exit_attack()
                end
            end,
        },
    }
end

-- Atk50 starts one independent wave in each row. A wave stays on a
-- panel for the 22 frames of its animation, including after a hit.
type WaveState = { hit: boolean, tier: number }
local TSUNAMI = asset.sprite("wave")
local SURF = asset.sound("wave")

local wave = new.kind {
    id = "impact/wave",
    state = { hit = "bool", tier = "u8" },
    pool = "attack",
    update = function(me: Object)
        local s = me.state :: WaveState
        local gaia = s.tier == 0
        if battle.over() or me.lifecycle == "destroy" then
            me:destroy()
            return
        end
        if me.lifecycle == "init" then
            me.sprite:load(if gaia then WAVE else TSUNAMI)
            me.sprite.palette = math.max(0, s.tier - 1)
            me.sprite.shadow = if gaia then "ground" else "with_sprite"
            me.sprite:set_flip(if gaia then me.alliance else 1 - me.alliance)
            me.visible = true
            me.timer = 0
            me:set_lifecycle("update")
        else
            me.timer += 1
            if not s.hit then
                me.collision:remove()
                if me.collision.hit_flags ~= 0 then
                    me:hit_spark()
                    if not gaia then
                        me:destroy()
                        return
                    end
                    s.hit = true
                end
            end
            if me.timer == (if gaia then 22 else 24) then
                if s.hit then
                    me:destroy()
                    return
                end
                me.panel_x += me.facing
                me.timer = 0
            end
        end
        if me.timer == 0 then
            if not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:destroy()
                return
            end
            me:set_coordinates_from_panel()
            me.sprite:set_animation(0)
            battle.play_sound(if gaia then BLAST else SURF)
            if not me.has_collision and not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.ally_and_obstacle, 2)
            me.collision.panel_x = me.panel_x
            me.collision:set_hit_effect(if gaia then sparks.plain elseif s.tier == 2 then sparks.fire else sparks.aqua)
        else
            me.sprite:step()
        end
        if not s.hit then
            me.collision:present()
            if not gaia then
                field.highlight(me.panel_x, me.panel_y)
            end
        end
    end,
}

local function waves(me: Object, x: number, tier: number)
    for row = 3, 1, -1 do
        local o = battle.spawn(wave, Vec3.zero)
        if o then
            o.alliance, o.flip = me.alliance, me.flip
            o.panel_x, o.panel_y = x, row
            o.element = me.attack_element
            local s = o.state :: WaveState
            s.tier = tier
            o:set_damage_word(strike.power(me))
        end
    end
end

local function slam(me: Object, gaia: boolean)
    local x, y = me.panel_x + me.facing, me.panel_y
    if not field.valid(x, y) then
        return
    end
    if not gaia then
        if strike.occupied(x, y) then
            strike.panel(me, x, y, strike.power(me), 0, 2, collision.breaking, sparks.sword)
            battle.play_sound(SMASH)
        else
            strike.effect(x, y, DUST, me.alliance)
            battle.play_sound(MISS)
        end
        return
    end
    strike.panel(me, x, y, 0, 0, 0, collision.breaking)
    if not field.solid(x, y) or bit32.btest(field.flags(x, y), 0x0080_0000) then
        return
    end
    battle.play_sound(SMASH)
    battle.shake_camera(2, 60)
    waves(me, x, 0)
end

local function hammer(id: string, codes: { string }, damage: number, tier: number): ChipSpec
    local gaia = tier > 0
    local arm = attachment.look {
        sprite = if gaia then asset.sprite("gaia-hammer") else asset.sprite("hammer"),
        palette = math.max(0, tier - 1),
    }
    local recover = if gaia then 92 else 32
    return {
        codes = codes, element = "null", family = "null", class = "standard",
        rarity = if gaia then tier + 1 else 2, damage = damage, flags = { "has_damage" }, lockout = if gaia then 40 else 0,
        action = new.action {
            id = id,
            state = { timer = "u8" },
            update = function(me: Object, s: { timer: number })
                if me.step_init == 0 then
                    me:set_animation(12)
                    me:set_status("using_action", true)
                    attachment.attach(obj_attachment.kind, me, arm, "related", { anim = 0 })
                    me.step_init = 4
                    s.timer = 0
                    return
                end
                s.timer += 1
                if s.timer == 16 then
                    slam(me, gaia)
                elseif s.timer == recover then
                    me:set_animation(13)
                    local hand = me.related1
                    if hand then
                        hand:set_animation(1)
                    end
                elseif s.timer == recover + 5 then
                    me.related1 = nil
                    me:exit_attack()
                end
            end,
        },
    }
end

local function tsunami(id: string, codes: { string }, tier: number, power: number): ChipSpec
    local element = if tier == 2 then "fire" else "aqua"
    return {
        codes = codes, element = element, family = element, class = "standard",
        rarity = if tier == 3 then 3 else 2, damage = power, flags = { "has_damage" }, lockout = 30,
        action = new.action {
            id = id,
            state = { timer = "u8" },
            update = function(me: Object, s: { timer: number })
                if me.step_init == 0 then
                    me:set_animation(35)
                    me:set_status("using_action", true)
                    me.step_init = 4
                    s.timer = 0
                    return
                end
                s.timer += 1
                if s.timer == 13 then
                    waves(me, me.panel_x + me.facing, tier)
                elseif s.timer == 34 then
                    me:exit_attack()
                end
            end,
        },
    }
end

return {
    typhoon = wind("typhoon", { "A", "B", "D", "E", "G" }, 0, 25),
    huricane = wind("huricane", { "G", "I", "J", "K", "L" }, 1, 12),
    cyclone = wind("cyclone", { "E", "F", "G", "H", "I" }, 2, 8),
    dash = {
        codes = { "B", "D", "G", "L", "O" }, element = "null", family = "null", class = "standard",
        rarity = 0, damage = 50, flags = { "has_damage" }, action = charge.dash,
    } :: ChipSpec,
    bodyburn = {
        codes = { "E", "F", "K", "M", "*" }, element = "fire", family = "fire", class = "standard",
        rarity = 3, damage = 180, flags = { "has_damage" }, lockout = 30, action = charge.burn,
    } :: ChipSpec,
    wave = tsunami("wave", { "A", "D", "I", "L", "M" }, 1, 80),
    redwave = tsunami("redwave", { "B", "E", "J", "N", "P" }, 2, 100),
    bigwave = tsunami("bigwave", { "C", "H", "K", "L", "Q" }, 3, 160),
    gutspnch = punch("gutspnch", false),
    icepunch = punch("icepunch", true),
    hammer = hammer("hammer", { "A", "F", "I", "M", "*" }, 220, 0),
    gaia1 = hammer("gaia1", { "C", "D", "L", "O", "T" }, 100, 1),
    gaia2 = hammer("gaia2", { "C", "F", "K", "P", "S" }, 130, 2),
    gaia3 = hammer("gaia3", { "C", "G", "M", "R", "T" }, 160, 3),
}
