--!strict

local dimming_chips = require("@exelib/dimming")
local panels = require("@exelib/panels")
local FIZZLE_SHOT_SOUND = asset.sound("charge-shot") -- SFX `0x7F`
local TRANSFORM_SOUND = asset.sound("appear") -- SFX `0x92`

local drones = require("./drones")
local clouds = require("./clouds")
local SATELIT_OBJ = drones.SATELIT_OBJ
local REMOBIT_BOX_OBJ = drones.REMOBIT_BOX_OBJ
local CLOUD_OBJ = clouds.CLOUD_OBJ
local METEOR_FALL_KIND = clouds.METEOR_FALL_KIND
local METEOR_ROD_OBJ = clouds.METEOR_ROD_OBJ

type SatelitObjState = { tier: number, mode: number, slide_ticks: number, angle: number, vx: number, vy: number, cx: number, cy: number }
type RemobitBoxState = { tier: number, drop_ticks: number }
type SummonPlaceCtrlState = {
    bonus: number,
    which: number, -- 0=satelit, 1=remobit, 2=cloud, 3=meteor_rod
    tier: number,
    shots: number,
    interval: number,
    hp: number,
    stage: number,
    tx: number,
    ty: number,
}
type CloudObjState = {
    tier: number,
    stage: number, -- 0=drifting (`anim 0`), 1=charging (`anim 1`, 12f), 2=raining (`anim 2`, 300f)
    stage_ticks: number,
    check_ticks: number,
    bob_ticks: number,
    sfx_ticks: number,
    row_dir: number,
    last_row: number,
}
type MeteorRodState = { shots_left: number, interval: number, wait: number, init_hp: number, blink_ticks: number, anim_ticks: number }
type MeteorFallState = { run_dim: boolean, tick: number, tx: number, ty: number }

local SUMMON_PLACE_CTRL = new.kind {
    id = "field/summon-place-controller",
    pool = "effect",
    state = { bonus = "u16", which = "u8", tier = "u8", shots = "u8", interval = "u8", hp = "u16", stage = "u8", tx = "i8", ty = "i8" },
    update = dimming_chips.phases {
        name = "FieldSummonPlace",
        effect = function(me: Object)
            local s = me.state :: SummonPlaceCtrlState
            if me.phase_init == 0 then
                local user = me.related1 or battle.player(me.alliance)
                local dir = if me.alliance == 0 then 1 else -1
                s.tx = (if user then user.panel_x else me.panel_x) + dir
                s.ty = if user then user.panel_y else me.panel_y
                s.stage = 0
                me.phase_init = 4
                -- AE2E `DimChip23_Remobit` (`0x080C5CFC`) & `DimChip1D_RainCloud` (`0x080C54E0`) wait `2`f before spawn.
                if s.which == 1 or s.which == 2 then
                    me.timer = 2
                    return
                end
            end
            if s.stage == 0 then
                if s.which == 1 or s.which == 2 then
                    local wt = me.timer - 1
                    me.timer = int.u16(wt)
                    if wt > 0 then
                        return
                    end
                end
                local tx, ty = s.tx, s.ty
                local word = dimming_chips.damage_plus(me, s.bonus)
                if s.which == 0 then
                    -- AE2E `DimChip09_Satellite` (`0x080C3BF8`): spawn `Atk33`, `SFX 0x92`, hold `30`f!
                    if field.valid(tx, ty) then
                        local o = battle.spawn(SATELIT_OBJ)
                        if o then
                            o.panel_x, o.panel_y = tx, ty
                            o.alliance, o.flip = me.alliance, me.flip
                            o.element = 3
                            o:set_damage_word(word)
                            o.run_while_dimmed = true
                            ;(o.state :: SatelitObjState).tier = s.tier
                            obstacle.register(o, me.alliance, 1)
                        end
                        battle.play_sound(TRANSFORM_SOUND)
                    else
                        battle.play_sound(FIZZLE_SHOT_SOUND)
                    end
                    me.timer = 30
                elseif s.which == 1 then
                    -- AE2E `DimChip23_Remobit` (`0x080C5D20`): spawn `Atk6D` (drops 20f, shakes `(2, 30)`), hold `90`f!
                    if field.valid(tx, ty) and not bit32.btest(field.flags(tx, ty), panels.OCCUPIED) then
                        local o = battle.spawn(REMOBIT_BOX_OBJ)
                        if o then
                            o.panel_x, o.panel_y = tx, ty
                            o.alliance, o.flip = me.alliance, me.flip
                            o.element = 3
                            o:set_damage_word(word)
                            o.run_while_dimmed = true
                            ;(o.state :: RemobitBoxState).tier = s.tier
                            obstacle.register(o, me.alliance, 1)
                        end
                    else
                        battle.play_sound(FIZZLE_SHOT_SOUND)
                    end
                    me.timer = 90
                elseif s.which == 2 then
                    -- AE2E `DimChip1D_RainCloud` (`0x080C5504..0x080C557E`): spawn `Atk52` (`run_while_dimmed = true`),
                    -- wait until cloud finishes drifting (clears `run_while_dimmed`), then hold `30`f before undim!
                    if field.valid(tx, ty) then
                        local o = battle.spawn(CLOUD_OBJ)
                        if o then
                            o.panel_x, o.panel_y = tx, ty
                            o.alliance, o.flip = me.alliance, me.flip
                            o.element = 2
                            o:set_damage_word(word)
                            o.run_while_dimmed = true
                            ;(o.state :: CloudObjState).tier = s.tier
                            obstacle.register(o, me.alliance, 1)
                            me.related2 = o
                        end
                    else
                        battle.play_sound(FIZZLE_SHOT_SOUND)
                    end
                    me.timer = 30
                else
                    -- AE2E `DimChip07_MeteorRod` (`0x080C3A28`): spawn `Atk30`, `SFX 0x92`, hold `30`f so 13f summon completes dimmed!
                    if field.valid(tx, ty) and field.check(tx, ty, panels.SOLID, panels.OCCUPIED) then
                        local o = battle.spawn(METEOR_ROD_OBJ)
                        if o then
                            o.panel_x, o.panel_y = tx, ty
                            o.alliance, o.flip = me.alliance, me.flip
                            o.element = 1
                            o:set_damage_word(word)
                            o.run_while_dimmed = true
                            local ms = o.state :: MeteorRodState
                            ms.shots_left = s.shots
                            ms.interval = s.interval
                            ms.init_hp = s.hp
                            obstacle.register(o, me.alliance, 1)
                        end
                        battle.play_sound(TRANSFORM_SOUND)
                    else
                        battle.play_sound(FIZZLE_SHOT_SOUND)
                    end
                    me.timer = 30
                end
                s.stage = 1
                return
            end
            if s.which == 2 then
                local cloud = me.related2
                if cloud and cloud.active and cloud.run_while_dimmed then
                    return
                end
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t <= 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

local function summon_place_hook(which: number, tier: number, shots: number, interval: number, hp: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(SUMMON_PLACE_CTRL, user, spec, true)
        if o then
            local s = o.state :: SummonPlaceCtrlState
            s.bonus = spec.bonus
            s.which = which
            s.tier = tier
            s.shots = shots
            s.interval = interval
            s.hp = hp
        end
        return o
    end
end

-- =============================================================================
-- 7. Dimming Meteors (`259`, `30` × `40` Heat) & Hole-Gated Summons (`LavaDrag`, `GodStone`, `OldWood` `Atk98` `0x080B9A6C`):
--    CRITICAL (`0x080B9B14`): `LavaDrag`, `GodStone`, and `OldWood` ALL drop `"0c-0e"` onto `(mm.x + facing, mm.y)`
--    and FIZZLE (`SFX 0x112`) unless `(mm.x + facing, mm.y)` is an UNOCCUPIED HOLE (`not field.solid`)!
-- =============================================================================
-- AE2E `DimChip2D_Meteors` (`0x080C6810`, identical to EXE3):
-- 30 Fire meteors (`10`f apart, `2`f lead, `90`f post-30th linger) sweeping enemy columns
-- back-to-front (`6..1` for Side 0, `1..6` for Side 1, `y = 1..3`)!
type MeteorsCtrlState = { bonus: number, spawned: number, col: number, row: number, linger: number }

local function next_meteor_panel(side: number, col: number, row: number): (number?, number?, number, number)
    local opp_side = bit32.bxor(side, 1)
    local step_x = if side == 0 then -1 else 1
    local start_x = if side == 0 then 6 else 1
    local cx, cy = col, row + 1
    for _ = 1, 18 do
        if cy > 3 then
            cy = 1
            cx += step_x
            if cx < 1 or cx > 6 then
                cx = start_x
            end
        end
        local p = field.panel(cx, cy)
        if p and p.alliance == opp_side and p.kind ~= "missing" then
            return cx, cy, cx, cy
        end
        cy += 1
    end
    return nil, nil, cx, cy
end

local METEORS_CTRL = new.kind {
    id = "field/meteors-secret-controller",
    pool = "effect",
    state = { bonus = "u16", spawned = "u8", col = "u8", row = "u8", linger = "u8" },
    update = dimming_chips.phases {
        name = "Meteors",
        effect = function(me: Object)
            local s = me.state :: MeteorsCtrlState
            if me.phase_init == 0 then
                s.spawned = 0
                s.col = if me.alliance == 0 then 6 else 1
                s.row = 0
                s.linger = 0
                me.timer = 2 -- AE2E `0x080C689A`: 2f lead before first meteor
                me.phase_init = 4
            end
            if s.linger > 0 then
                s.linger -= 1
                if s.linger == 0 then
                    dimming_chips.done(me)
                end
                return
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t > 0 then
                return
            end
            me.timer = 10
            local tx, ty, ncol, nrow = next_meteor_panel(me.alliance, s.col, s.row)
            s.col, s.row = ncol, nrow
            if tx == nil or ty == nil then
                s.linger = 90 -- AE2E `0x080C68AC`: 90f linger if no enemy panels
                return
            end
            s.spawned += 1
            local m = battle.spawn(METEOR_FALL_KIND)
            if m then
                local user = me.related1 or battle.player(me.alliance)
                m.panel_x, m.panel_y = tx, ty
                m.alliance = me.alliance
                m.flip = if user then user.flip else me.flip
                m.element = 1
                m.run_while_dimmed = true
                m:set_damage_word(dimming_chips.damage_plus(me, s.bonus))
                ;(m.state :: MeteorFallState).run_dim = true
            end
            if s.spawned >= 30 then
                s.linger = 90 -- AE2E `0x080C6902`: 90f (`0x5A`) linger after 30th meteor
            end
        end,
    },
}

local satelit1: Chip = {
    codes = { "G", "O", "Q", "U", "W", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 0,
    mb = 20,
    damage = 60,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(0, 1, 0, 0, 50),
}
local satelit2: Chip = {
    codes = { "H", "J", "K", "P", "R", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 1,
    mb = 24,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(0, 2, 0, 0, 80),
}
local satelit3: Chip = {
    codes = { "L", "S", "T", "Y", "Z", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 28,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(0, 3, 0, 0, 120),
}
local remobit1: Chip = {
    codes = { "E", "G", "J", "K", "N", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 0,
    mb = 8,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(1, 1, 0, 0, 40),
}
local remobit2: Chip = {
    codes = { "B", "F", "I", "R", "U", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 1,
    mb = 16,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(1, 2, 0, 0, 10),
}
local remobit3: Chip = {
    codes = { "A", "L", "M", "T", "Y", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 32,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(1, 3, 0, 0, 100),
}
local lilcloud: Chip = {
    codes = { "C", "G", "I", "K", "N", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 0,
    mb = 16,
    damage = 70,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(2, 1, 0, 0, 0),
}
local medcloud: Chip = {
    codes = { "D", "H", "J", "L", "O", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 1,
    mb = 24,
    damage = 90,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(2, 2, 0, 0, 0),
}
local bigcloud: Chip = {
    codes = { "Q", "R", "T", "U", "W", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 2,
    mb = 32,
    damage = 110,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(2, 3, 0, 0, 0),
}
local meteor9: Chip = {
    codes = { "C", "E", "L", "S", "V", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 0,
    mb = 12,
    damage = 60,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(3, 1, 9, 30, 40),
}
local meteor12: Chip = {
    codes = { "A", "C", "F", "J", "W", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 1,
    mb = 24,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(3, 2, 12, 25, 60),
}
local meteor15: Chip = {
    codes = { "D", "G", "H", "R", "Z", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 2,
    mb = 48,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(3, 3, 15, 20, 80),
}
local meteor18: Chip = {
    codes = { "B", "G", "I", "K", "O", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 3,
    mb = 60,
    damage = 150,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = summon_place_hook(3, 4, 18, 20, 100),
}
local meteors: Chip = {
    codes = { "B", "H", "O", "R", "V", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 4,
    mb = 68,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(METEORS_CTRL, user, spec, true)
        if o then
            (o.state :: MeteorsCtrlState).bonus = spec.bonus
        end
        return o
    end,
}

return {
    satelit1 = satelit1,
    satelit2 = satelit2,
    satelit3 = satelit3,
    remobit1 = remobit1,
    remobit2 = remobit2,
    remobit3 = remobit3,
    lilcloud = lilcloud,
    medcloud = medcloud,
    bigcloud = bigcloud,
    meteor9 = meteor9,
    meteor12 = meteor12,
    meteor15 = meteor15,
    meteor18 = meteor18,
    meteors = meteors,
}
