--!strict
-- OV0 0x02070962..0x02070B72. Only an eligible next chip enables X.
-- The two players in a link battle each have their own lock and return panel.
local api = require("../rules/api")
local panels = require("@exelib/panels")
local lock = {}
type State = typeof(api.state(0))

-- ChipTable +0x0C. Category 1 fires in place. Categories 2..4
-- start looking one, two or three panels short of the target.
local category: { [string]: number } = {
    cannon = 1, hicannon = 1, ["m-cannon"] = 1, spreader = 1, bubbler = 1,
    heater = 1, shotgun = 1, crossgun = 1, dash = 1, triarrow = 1,
    trispear = 1, trilance = 1,
    sword = 2, wideswrd = 2, longswrd = 2, shokwave = 2, soniwave = 2,
    dynawave = 2, fireswrd = 2, elecswrd = 2, aquaswrd = 2, gutspnch = 2,
    icepunch = 2, ftrsword = 2, kngtswrd = 2, heroswrd = 2, hammer = 2,
    ratton1 = 2, ratton2 = 2, ratton3 = 2, muramasa = 2,
    typhoon = 3, huricane = 3, cyclone = 3,
    lilbomb = 4, crosbomb = 4, bigbomb = 4, minibomb = 4, quake1 = 4,
    quake2 = 4, quake3 = 4, howitzer = 4,
}

local function kind(chip: Chip?): number
    return if chip then category[chip.id :: string] or 0 else 0
end

local function target(user: Object): Object?
    local enemy = battle.player(1 - user.alliance)
    if enemy and enemy.active and enemy.hp > 0 and enemy.panel_y == user.panel_y
        and (enemy.panel_x - user.panel_x) * user.facing > 0 then
        return enemy
    end
    return nil
end

local RETICLE = asset.sprite("ss-reticle")
local SEARCH, FOUND = asset.sound("ss-search"), asset.sound("ss-lock")

-- OV9 0x021A7D54. The search animation follows the user. The acquired
-- marker tracks the opponent and only plays its cue on acquisition.
local cursor = new.kind {
    id = "ss-reticle",
    pool = "effect",
    state = { mode = "u8", beep = "u8" },
    update = function(me: Object)
        local user = me.related1
        local s = api.state(me.alliance)
        if not user or not user.active or not s.lock_on or s.lock_cursor ~= me or battle.over() then
            if s.lock_cursor == me then
                s.lock_cursor = nil
            end
            me:free()
            return
        end
        local c = me.state :: { mode: number, beep: number }
        if me.lifecycle == "init" then
            me.sprite:load(RETICLE)
            me.sprite.shadow = "with_sprite"
            c.mode = 2
            me:set_lifecycle("update")
        end
        me.flip = user.flip
        me.sprite:set_flip(bit32.bxor(me.alliance, user.flip))
        local other = target(user)
        local mode = if other then 1 else 0
        if c.mode ~= mode then
            c.mode, c.beep = mode, 0
            me.sprite:set_animation(mode)
            if other then
                battle.play_sound_for(me.alliance, FOUND)
            end
        end
        if other then
            local p = other.pos
            me.pos = Vec3.new(p.x, p.y, p.z + 0xC_0000)
        else
            me.pos = user.pos
            if c.beep == 0 then
                battle.play_sound_for(me.alliance, SEARCH)
                c.beep = 19
            end
            c.beep -= 1
        end
        me:set("visible", true, me.alliance)
        me:set("visible", false, 1 - me.alliance)
        me.sprite:step()
    end,
}

function lock.cancel(side: number)
    api.state(side).lock_on = false
end

local function restore(user: Object, s: State)
    user:unreserve_panel(s.warp_dest, s.warp_row)
    user.future_panel_x, user.future_panel_y = s.warp_home, s.warp_row
    user:snap_to_future_panel()
    user:set_status("moving", false)
    user.wrapped = 0
    s.warp_home, s.warp_dest, s.warp_timer = 0, 0, 0
end

function lock.reset(side: number, user: Object?)
    local s = api.state(side)
    s.lock_on = false
    local fx = s.lock_cursor
    if fx and fx.active then
        fx:free()
    end
    s.lock_cursor = nil
    if s.warp_home ~= 0 and user and user.active then
        if user.has_collision then
            user.collision:remove()
        end
        restore(user, s)
        if user.has_collision then
            user.collision:present()
        end
        user.wrapped = 0
        user:set_navi_state("controllable", true)
        if user:navi_action() ~= "idle" then
            user:exit_attack(true)
        end
    end
end

function lock.input(side: number, user: Object): boolean
    local s = api.state(side)
    if s.warp_home ~= 0 then
        -- Reactions can replace the chip's action between wrapper updates.
        if type(user:navi_action()) == "string" then
            restore(user, s)
        end
        return false
    end
    local next_chip = battle.navi(side).pa_chip or user:next_chip()
    if kind(next_chip) == 0 then
        s.lock_on = false
    elseif user:pressed("x") then
        s.lock_on = not s.lock_on
    end
    if s.lock_on and not s.lock_cursor then
        local fx = battle.spawn(cursor, user.pos)
        if fx then
            fx.alliance, fx.flip = side, user.flip
            fx.related1, s.lock_cursor = user, fx
        end
    end
    return s.lock_on
end

-- OV0 0x02070AD4 tests at most four entries of each signed offset
-- list. A panel on either side is eligible if solid and unoccupied.
local function destination(user: Object, cat: number): number?
    local other = target(user)
    if cat < 2 or not other then
        return nil
    end
    for range = cat - 1, math.min(cat + 2, 5) do
        local x, y = other.panel_x - range * user.facing, other.panel_y
        if x == user.panel_x then
            return nil
        end
        if field.solid(x, y) and not bit32.btest(field.flags(x, y), panels.OCCUPIED) then
            return x
        end
    end
    return nil
end

function lock.used(user: Object, chip: Chip)
    local s = api.state(user.alliance)
    if not s.lock_on then
        return
    end
    s.lock_on = false
    local col = destination(user, kind(chip))
    if not col or not user:can_move() or user:status("iron_body") then
        return
    end
    local hx, row = user.panel_x, user.panel_y
    if not user:reserve_panel(col, row) then
        return
    end
    if not user:reserve_panel(hx, row) then
        user:unreserve_panel(col, row)
        return
    end
    s.warp_home, s.warp_dest, s.warp_row = hx, col, row
    user.future_panel_x, user.future_panel_y = hx, row
    user.wrapped = 1
end

-- Animations 3 (leave) and 2 (arrive) each have four one-frame cels.
local WARP = 4
-- OV0 0x0206E380. A heavy hit stops the attack, but keeps both panels
-- reserved for the entire stun. Its return skips the normal warp cels.
local stunned = new.action {
    id = "ss-stunned",
    state = { t = "u8" },
    update = function(me: Object, a: { t: number })
        if a.t == 120 then
            restore(me, api.state(me.alliance))
            me:exit_attack(true)
            return
        end
        a.t += 1
    end,
}

-- At 0x0206F4D2 the warp selects hit handler +0x14 (0x0206EC0C).
-- This runs on final damage, even for a hit with no flinch modifier.
function lock.hit(side: number, user: Object)
    local s = api.state(side)
    if s.warp_home == 0 or s.warp_dest ~= user.panel_x or user.hp == 0 then
        return
    end
    user:set_request("flinch", false)
    user:set_request("drag", false)
    local damage = user.collision.final_damage
    if user:navi_action() == stunned then
        -- +0x10 (0x0206EBF0) cannot restart the stun.
        user:set_request("mercy_flash", damage >= 10)
    elseif damage < 60 then
        user:set_request("mercy_flash", true)
    else
        user:set_request("mercy_flash", false)
        user:set_attack(stunned, 1)
        user:set_navi_state("controllable", false)
        user:set_animation(20)
    end
end

local home = new.action {
    id = "ss-return",
    state = { t = "u8" },
    update = function(me: Object, a: { t: number })
        a.t += 1
        if a.t == WARP then
            restore(me, api.state(me.alliance))
            me:set_animation(2)
        elseif a.t == WARP * 2 then
            me:exit_attack(true)
        end
    end,
}

lock.wrapper = new.action {
    id = "ss-attack",
    update = function(me: Object, _a: any)
        local s = api.state(me.alliance)
        if me.wrapper_fresh then
            me.wrapper_fresh = false
            me:set_status("moving", true)
            me:set_animation(3)
            return
        end
        if s.warp_timer < 2 * WARP then
            s.warp_timer += 1
            if s.warp_timer == WARP then
                me:unreserve_panel(s.warp_dest, s.warp_row)
                me.panel_x, me.panel_y = s.warp_dest, s.warp_row
                me:set_coordinates_from_panel()
                me:update_collision_panels()
                me:set_animation(2)
            elseif s.warp_timer == 2 * WARP then
                me:set_animation(1)
            end
            return
        end
        me:run_wrapped()
        if me:navi_action() == "idle" then
            me:set_attack(home, 1)
            me:set_navi_state("controllable", false)
            me:set_animation(3)
        end
    end,
}

return lock
