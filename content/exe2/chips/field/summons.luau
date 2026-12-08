--!strict

local dimming_chips = require("@exelib/dimming")
local panels = require("@exelib/panels")
local FIZZLE_SHOT_SOUND = asset.sound("charge-shot") -- SFX `0x7F`
local TRANSFORM_SOUND = asset.sound("appear") -- SFX `0x92`
local SWOOP_SOUND = asset.sound("bass-swoop") -- SFX `0xE1`

local drones = require("./drones")
local clouds = require("./clouds")
local SATELIT_OBJ = drones.SATELIT_OBJ
local REMOBIT_BOX_OBJ = drones.REMOBIT_BOX_OBJ
local CLOUD_OBJ = clouds.CLOUD_OBJ
local METEOR_FALL_KIND = clouds.METEOR_FALL_KIND
local METEOR_ROD_OBJ = clouds.METEOR_ROD_OBJ

type SatelitObjState = { tier: number, vx: number, vy: number }
type RemobitBoxState = { tier: number, drop_ticks: number }
type SummonPlaceCtrlState = {
    bonus: number,
    which: number, -- 0=satelit, 1=remobit, 2=cloud, 3=meteor_rod
    tier: number,
    shots: number,
    interval: number,
    hp: number,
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
type MeteorFallState = { run_dim: boolean, phase: number, timer_t: number }

local SUMMON_PLACE_CTRL = new.kind {
    id = "field/summon-place-controller",
    pool = "effect",
    state = { bonus = "u16", which = "u8", tier = "u8", shots = "u8", interval = "u8", hp = "u16" },
    update = dimming_chips.phases {
        name = "FieldSummonPlace",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local s = me.state :: SummonPlaceCtrlState
                local user = me.related1 or battle.player(me.alliance)
                local dir = if me.alliance == 0 then 1 else -1
                local tx = (if user then user.panel_x else me.panel_x) + dir
                local ty = if user then user.panel_y else me.panel_y
                local word = dimming_chips.damage_plus(me, s.bonus)
                if s.which == 0 then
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
                elseif s.which == 1 then
                    if field.valid(tx, ty) and field.check(tx, ty, panels.SOLID, panels.OCCUPIED) then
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
                elseif s.which == 2 then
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
                        end
                    else
                        battle.play_sound(FIZZLE_SHOT_SOUND)
                    end
                else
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
                end
                me.timer = 24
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
type MeteorsCtrlState = { bonus: number, spawned: number }

local METEORS_CTRL = new.kind {
    id = "field/meteors-secret-controller",
    pool = "effect",
    state = { bonus = "u16", spawned = "u8" },
    update = dimming_chips.phases {
        name = "Meteors",
        effect = function(me: Object)
            local s = me.state :: MeteorsCtrlState
            if me.phase_init == 0 then
                s.spawned = 0
                me.timer = 1
                me.phase_init = 4
            end
            me.timer -= 1
            if me.timer > 0 then
                return
            end
            if s.spawned < 30 then
                local idx = s.spawned
                s.spawned += 1
                local col_step = math.floor(idx / 3) % 3
                local tx = if me.alliance == 0 then (4 + col_step) else (3 - col_step)
                local ty = (idx % 3) + 1
                battle.play_sound(SWOOP_SOUND)
                local m = battle.spawn(METEOR_FALL_KIND)
                if m then
                    m.panel_x, m.panel_y = tx, ty
                    m.alliance, m.flip = me.alliance, me.flip
                    m.element = 1
                    m:set_damage_word(dimming_chips.damage_plus(me, s.bonus))
                    ;(m.state :: MeteorFallState).run_dim = true
                end
                me.timer = if s.spawned >= 30 then 20 else 10
                return
            end
            dimming_chips.done(me)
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
