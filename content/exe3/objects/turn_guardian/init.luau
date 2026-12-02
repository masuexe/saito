--!strict
-- EXE3 turn-start Guardian spawner (EffObj 0x0F, A6BE 0x080EEDE0 + Dim 0x10 0x080F981C, stage actor type 0x0A
-- at 0x08005C08):
--   - Watches the battle's turn counter (`battle.turn()`). Whenever a new turn begins (custom screen closed and
--     fighting resumes), checks both side 0 and side 1:
--       - If a side currently has NO active Guardian statue (`mega/guardian-statue`), picks a random solid
--         unoccupied panel belonging to that side (`0x080EEEF0`: req `0x10`/`0x30`, forbid `0x3E08_00A0`/`0x3E08_0080`)
--         via RNG2.
--       - If 1 or 2 panels were chosen, briefly dims (non-cut-in) and spawns a 200-damage Guardian on each chosen panel.

local dimming_chips = require("@exelib/dimming")
local guardian = require("./guardian")
local restock = require("../chips/restock").restock

local APPEAR_SFX = asset.sound("appear") -- A6BE 0x92
local GUARDIAN_DAMAGE = 200

local SIDE_REQ: { [number]: number } = { [0] = 0x0000_0010, [1] = 0x0000_0030 }
local SIDE_FORBID: { [number]: number } = { [0] = 0x0F88_00A0, [1] = 0x0F88_0080 }

local function has_guardian_on_side(side: number): boolean
    for _, obj in battle.objects_of(guardian.kind) do
        if obj.active and obj.alliance == side then
            return true
        end
    end
    return false
end

local function pick_panel_for_side(side: number): (number?, number?)
    local req = SIDE_REQ[side]
    local forbid = SIDE_FORBID[side]
    local xs: { number } = {}
    local ys: { number } = {}
    for y = 1, 3 do
        for x = 1, 6 do
            if field.check(x, y, req, forbid) then
                table.insert(xs, x)
                table.insert(ys, y)
            end
        end
    end
    local n = #xs
    if n == 0 then
        return nil, nil
    end
    local idx = (battle.rng_positive() % n) + 1
    return xs[idx], ys[idx]
end

type SpawnCtrlState = {
    count: number,
    x0: number,
    y0: number,
    s0: number,
    x1: number,
    y1: number,
    s1: number,
}

local SPAWN_CTRL_KIND = new.kind {
    id = "stage/turn-guardian-ctrl",
    pool = "effect",
    state = {
        count = "u8",
        x0 = "u8",
        y0 = "u8",
        s0 = "u8",
        x1 = "u8",
        y1 = "u8",
        s1 = "u8",
    },
    update = dimming_chips.phases {
        name = "Stage Guardian",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local st = me.state :: SpawnCtrlState
                local function spawn_one(px: number, py: number, side: number)
                    local o = battle.spawn(guardian.kind)
                    if o then
                        o.panel_x, o.panel_y = px, py
                        o.future_panel_x, o.future_panel_y = px, py
                        o.alliance, o.flip = side, 0
                        o.element = 3
                        o:set_damage_word(GUARDIAN_DAMAGE)
                        o.run_while_dimmed = true
                        obstacle.register(o, side, 1)
                    end
                end
                battle.play_sound(APPEAR_SFX)
                if st.count >= 1 then
                    spawn_one(st.x0, st.y0, st.s0)
                end
                if st.count >= 2 then
                    spawn_one(st.x1, st.y1, st.s1)
                end
                me.timer = 30 -- ROM 0x080F98C0: `mov r0, #0x1E`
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

-- ROM Dim 0x10 (`0x080F9890..0x080F9898`): banner 0x0F (centered, x=120) names chip 0x176 (`restock`: "Restock" / "シカケホジュウ" / "机关补充").
local RESTOCK_TELOP: DimmingTelop = { chip = restock, centered = true }

type TurnGuardianState = {
    last_turn: number,
}

local turn_guardian = {}

turn_guardian.kind = new.kind {
    id = "stage/turn-guardian",
    pool = "effect",
    state = { last_turn = "u8" },
    update = function(me: Object)
        if not battle.fighting() or battle.paused() or battle.dimmed() or battle.over() then
            return
        end
        local s = me.state :: TurnGuardianState
        local cur = battle.turn()
        if cur == s.last_turn then
            return
        end
        s.last_turn = cur
        -- Check side 0 and side 1 for missing Guardians (`0x080EEE44..0x080EEE86`).
        local count = 0
        local x0, y0, s0 = 0, 0, 0
        local x1, y1, s1 = 0, 0, 0
        for side = 0, 1 do
            if not has_guardian_on_side(side) then
                local px, py = pick_panel_for_side(side)
                if px ~= nil and py ~= nil then
                    count += 1
                    if count == 1 then
                        x0, y0, s0 = px, py, side
                    else
                        x1, y1, s1 = px, py, side
                    end
                end
            end
        end
        if count > 0 then
            local ctrl = battle.spawn(SPAWN_CTRL_KIND, Vec3.zero)
            if ctrl then
                local st = ctrl.state :: SpawnCtrlState
                st.count = count
                st.x0, st.y0, st.s0 = x0, y0, s0
                st.x1, st.y1, st.s1 = x1, y1, s1
                ctrl.alliance = me.alliance
                dimming.start(me.alliance, true, ctrl, me, RESTOCK_TELOP)
            end
        end
    end,
    place = function(spec: PlaceSpec): Object?
        local o = battle.spawn(turn_guardian.kind)
        if not o then
            return nil
        end
        o.alliance = spec.side
        ;(o.state :: TurnGuardianState).last_turn = 0
        return o
    end,
}

return turn_guardian
