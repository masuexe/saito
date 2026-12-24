--!strict
-- OSS Steal controller, falling pods and turn-end territory return.

local api = require("../rules/api")
local dimming_chips = require("@exelib/dimming")
local strike = require("./strike")
local panels = require("@exelib/panels")

local grab = {}

local SPRITE = asset.sprite("steal-pod")
local LAND_SOUND = asset.sound("steal-land")
local FALL_SOUND = asset.sound("steal-fall")
-- B6XJ OV0 0x0206D3A4: SFX 0x66 (102, `gauge-warn`) plays every 16 ticks during the 64-tick return flash.
local RETURN_BLINK_SOUND = asset.sound("gauge-warn")

local START_Z, FALL_SPEED = 0x100_0000, 0x8_0000
local HOLD_TICKS, WAIT = 20, 60
local OCCUPATION_DAMAGE = 10

type PodState = { timer: number, bonus: number }
type CtrlState = { bonus: number }

local pod_kind = new.kind {
    id = "steal-pod",
    pool = "attack",
    state = { timer = "u16", bonus = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: PodState
        if l == "init" then
            me.sprite:load(SPRITE)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(me.alliance)
            me.sprite:set_animation(0)
            me.visible = true
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, START_Z)
            me:set_lifecycle("update")
            battle.play_sound(FALL_SOUND)
            return
        elseif l == "destroy" then
            me:free()
            return
        end
        me.sprite:step()
        if me.action == 0 then
            local p = me.pos
            local z = int.i32(p.z - FALL_SPEED)
            if z > 0 then
                me.pos = Vec3.new(p.x, p.y, z)
                return
            end
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me:set_action(4)
            me.sprite:set_animation(1)
            s.timer = HOLD_TICKS
            battle.play_sound(LAND_SOUND)
            local x, y = me.panel_x, me.panel_y
            local pan = field.panel(x, y)
            if pan then
                local flags = field.flags(x, y)
                if bit32.btest(flags, panels.OCCUPIED) then
                    if pan.alliance == me.alliance then
                        return
                    end
                    -- OV9 0x021AA36E uses the live dimmed hit on landing.
                    strike.panel(me, x, y, OCCUPATION_DAMAGE + s.bonus, 0, 2)
                elseif x ~= 1 and x ~= 6 then
                    -- OV9 0x021AA374 writes solid ground on every free inner
                    -- panel in the column, even one we captured earlier.
                    field.set_alliance(x, y, me.alliance)
                    field.set_type(x, y, "normal")
                end
            end
        else
            if s.timer > 0 then
                s.timer -= 1
            else
                me:set_lifecycle("destroy")
            end
        end
    end,
}

local function target_column(side: number): number?
    local start_x = if side == 0 then 1 else 6
    local step_x = if side == 0 then 1 else -1
    local x = start_x
    for _ = 1, 6 do
        for y = 1, 3 do
            local p = field.panel(x, y)
            if p and p.alliance ~= side then
                return x
            end
        end
        x += step_x
    end
    return nil
end

grab.controller = new.kind {
    id = "steal-controller",
    pool = "effect",
    state = { bonus = "u16" },
    update = dimming_chips.phases {
        name = "Steal",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local col = target_column(me.alliance)
                local bonus = (me.state :: CtrlState).bonus
                if col then
                    for y = 1, 3 do
                        local pod = battle.spawn(pod_kind, Vec3.zero)
                        if pod then
                            pod.alliance = me.alliance
                            pod.flip = me.flip
                            pod.panel_x = col
                            pod.panel_y = y
                            pod.run_while_dimmed = true
                            ;(pod.state :: PodState).bonus = bonus
                        end
                    end
                end
                me.timer = WAIT
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = t
            if t < 0 then
                -- B6XJ OV9 0x021B4C06 resets one battle-wide counter even on a blocked cast.
                api.state(0).steal_turns = 3
                dimming_chips.done(me)
            end
        end,
    },
}

type ReturnFlashState = { cells: number, timer: number }

-- Inner columns (x = 2, 3, 4, 5) mapped to bit groups 0..3 (3 rows each = 12 bits).
local RETURN_COLS = { 2, 3, 4, 5 }
local RETURN_FLASH_TICKS = 64
local RETURN_POST_WAIT_TICKS = 30

-- B6XJ OV0 0x0206CECC / 0x0206D34C: 64 ticks of alternating red/blue solid panel
-- flash (toggling every 8 ticks via `(timer >> 3) & 1`, SFX 102 when `(timer & 15) == 15`),
-- committing solid home panels on `timer == 0`, followed by a 30-tick hold before Custom.
local return_flash_kind = new.kind {
    id = "steal-return-flash",
    pool = "effect",
    state = { cells = "u16", timer = "u8" },
    update = function(me: Object)
        local s = me.state :: ReturnFlashState
        if s.timer == 0 then
            me:free()
            return
        end
        s.timer -= 1
        local t = s.timer
        if bit32.band(t, 0x0F) == 0x0F then
            battle.play_sound(RETURN_BLINK_SOUND)
        end
        local blink_side = bit32.band(bit32.rshift(t, 3), 1)
        for ci = 1, 4 do
            local x = RETURN_COLS[ci]
            for y = 1, 3 do
                local bit = bit32.lshift(1, (ci - 1) * 3 + (y - 1))
                if bit32.btest(s.cells, bit) then
                    if t > 0 then
                        field.blink(x, y, "normal", blink_side)
                    else
                        local p = field.panel(x, y)
                        if p then
                            field.set_alliance(x, y, p.home)
                            field.set_type(x, y, "normal")
                        end
                    end
                end
            end
        end
        if t == 0 then
            me:free()
        end
    end,
}

-- OV0 0x0206D290 checks each team's inner columns from the back toward
-- the center. An occupied stolen panel holds its column and the path home.
local function collect_column(x: number, ci: number): (boolean, number)
    local mask = 0
    for y = 1, 3 do
        local p = field.panel(x, y)
        if p and p.alliance ~= p.home then
            if bit32.btest(field.flags(x, y), panels.OCCUPIED) then
                return false, 0
            end
            mask = bit32.bor(mask, bit32.lshift(1, (ci - 1) * 3 + (y - 1)))
        end
    end
    return true, mask
end

function grab.custom_hold(): number?
    -- OV0 0x0206CCDC: at zero, retry blocked columns on each later turn change.
    local s = api.state(0)
    if s.steal_turns > 0 then
        s.steal_turns -= 1
        if s.steal_turns > 0 then
            return nil
        end
    end
    local cells = 0
    local ok2, m2 = collect_column(2, 1)
    if ok2 then
        cells = bit32.bor(cells, m2)
        local ok3, m3 = collect_column(3, 2)
        if ok3 then
            cells = bit32.bor(cells, m3)
        end
    end
    local ok5, m5 = collect_column(5, 4)
    if ok5 then
        cells = bit32.bor(cells, m5)
        local ok4, m4 = collect_column(4, 3)
        if ok4 then
            cells = bit32.bor(cells, m4)
        end
    end
    if cells == 0 then
        return nil
    end
    local fx = battle.spawn(return_flash_kind, Vec3.zero)
    if fx then
        fx.run_while_paused = true
        local fs = fx.state :: ReturnFlashState
        fs.cells = cells
        fs.timer = RETURN_FLASH_TICKS
        -- `fx` runs its first tick on this frame (after `fight_fighting`), so `CUSTOM_HOLD`
        -- counts the remaining `63 + 30 = 93` ticks for `64` flash + `30` post-return ticks.
        return RETURN_FLASH_TICKS - 1 + RETURN_POST_WAIT_TICKS
    end
    -- Fallback if the effect pool is full: return immediately without hanging.
    for ci = 1, 4 do
        local x = RETURN_COLS[ci]
        for y = 1, 3 do
            local bit = bit32.lshift(1, (ci - 1) * 3 + (y - 1))
            if bit32.btest(cells, bit) then
                local p = field.panel(x, y)
                if p then
                    field.set_alliance(x, y, p.home)
                    field.set_type(x, y, "normal")
                end
            end
        end
    end
    return nil
end

function grab.steal(user: Object, spec: DimmingChipSpec): Object?
    local o = dimming_chips.spawn(grab.controller, user, spec, true)
    if o then
        local bonus = bit32.band(spec.damage, 0xFFFF)
        ;(o.state :: CtrlState).bonus = bonus
    end
    return o
end

return grab
