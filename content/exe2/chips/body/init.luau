--!strict
-- EXE2 Body-State Chips, All 10 Barriers & Auras, All 7 Anti* Traps, and All 9 `+` Modifiers (36 chips):
--   invis1 (180f), invis2 (300f), invis3 (420f), dropdown (1200f), popup (1200f),
--   stonebod (1200f), shadow1 (360f), shadow2 (540f), shadow3 (720f), undersht,
--   barrier, bblwrap, leafshld, aquaaura, fireaura, woodaura, elecaura, lifeaur1..3,
--   antifire, antielec, antiwatr, antidmg, antiswrd, antinavi, antirecv,
--   atk-10, atk-20, atk-30, fire-40, aqua-40, wood-40, elec-40, navi-20, navi-40.

local anims = require("../lib/anims")
local api = require("../rules/api")
local barriers = require("../lib/barriers")
local dimming_chips = require("@exelib/dimming")
local plus = require("../lib/plus")
local spawners = require("../lib/spawners")

local INVIS_SOUND = asset.sound("invisible") -- AE2E `0x080876A0`: SFX `0x91` (`Invis1..3`, `DropDown`, `PopUp`, `Shadow1..3`, `UnderSht`, `Anti*`)
local VANISH_SOUND = INVIS_SOUND
local STONE_BODY_SOUND = asset.sound("stone-body") -- AE2E `DimChip1B_StoneBody`: SFX `0xD0`
local INVIS_FLASH_FX = new.effect { sprite = asset.sprite("invis-flash"), anim = 0, palette = 0, steps = 12 } -- AE2E `Eff00[0x2F]`: `0c-22`

-- =============================================================================
-- 1. Invis1..3 (Chips 153..155): Non-dimming 180 / 300 / 420f Invis!
-- =============================================================================
type InvisState = { timer: number }

local function make_invis_action(id: string, ticks: number): Action
    return new.action {
        id = id,
        state = { timer = "i16" },
        update = function(me: Object, s: InvisState)
            if me.step == 0 then
                me:set_animation(anims.idle(me))
                api.set_drop_down(me.alliance, 0)
                api.set_pop_up(me.alliance, 0)
                api.set_shadow(me.alliance, 0)
                me:set_status_timer("flash", ticks)
                me:set_status("invisible", true)
                battle.effect(me.pos, INVIS_FLASH_FX, me.alliance)
                battle.play_sound(VANISH_SOUND)
                s.timer = 10
                me.step = 4
                return
            end
            s.timer -= 1
            if s.timer <= 0 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 2. Dimming Body Chips: DropDown, PopUp, StoneBod, Shadow1..3, UnderSht!
-- =============================================================================
type BodyCtrlState = {
    mode: number, -- 1=dropdown, 2=popup, 3=stonebod, 4=shadow, 5=undersht
    ticks: number,
}

local BODY_CTRL = new.kind {
    id = "body/state-controller",
    pool = "effect",
    state = { mode = "u8", ticks = "u16" },
    update = dimming_chips.phases {
        name = "BodyState",
        effect = function(me: Object)
            local s = me.state :: BodyCtrlState
            if me.phase_init == 0 then
                local side = me.alliance
                local user = me.related1 or battle.player(side)
                if s.mode == 3 then
                    -- AE2E `DimChip1B_StoneBody` (`0x080C5264..0x080C52CC`):
                    -- `Eff00[0x2F]` flash + `SFX 0xD0` -> wait `10`f -> apply StoneBody -> wait `30`f.
                    battle.play_sound(STONE_BODY_SOUND)
                    if user then
                        local fx = battle.effect(user.pos, INVIS_FLASH_FX, side)
                        if fx then
                            fx.run_while_dimmed = true
                        end
                    end
                    me.timer = 10
                    me.phase_init = 2
                    return
                end
                if s.mode == 1 then
                    api.set_shadow(side, 0)
                    api.set_drop_down(side, s.ticks)
                    battle.play_sound(VANISH_SOUND)
                elseif s.mode == 2 then
                    api.set_shadow(side, 0)
                    api.set_pop_up(side, s.ticks)
                    battle.play_sound(VANISH_SOUND)
                elseif s.mode == 4 then
                    if user then
                        user:set_status_timer("flash", 0)
                        user:set_status("invisible", false)
                    end
                    api.set_drop_down(side, 0)
                    api.set_pop_up(side, 0)
                    api.set_shadow(side, s.ticks)
                    battle.play_sound(VANISH_SOUND)
                else
                    if user then
                        user:set_status("undershirt", true)
                        battle.navi(side).undershirt = true
                    end
                    battle.play_sound(INVIS_SOUND)
                end
                if user then
                    local fx = battle.effect(user.pos, INVIS_FLASH_FX, side)
                    if fx then
                        fx.run_while_dimmed = true
                    end
                end
                me.timer = 24
                me.phase_init = 4
            elseif me.phase_init == 2 then
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t <= 0 then
                    api.set_stone_body(me.alliance, s.ticks)
                    me.timer = 30
                    me.phase_init = 4
                end
                return
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t <= 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

local function body_hook(mode: number, ticks: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(BODY_CTRL, user, spec, true)
        if o then
            local s = o.state :: BodyCtrlState
            s.mode = mode
            s.ticks = ticks
        end
        return o
    end
end

-- =============================================================================
-- 3. All 7 Anti* Traps (Chips 181..187): Hidden dimming telop ("????")!
-- =============================================================================
type TrapCtrlState = {
    chip: Chip?,
    bonus: number,
    elem_kind: number, -- 0=native linked, 1=anti_fire, 2=anti_elec, 3=anti_water
}

local TRAP_CTRL = new.kind {
    id = "body/trap-controller",
    pool = "effect",
    state = { chip = "chip", bonus = "u16", elem_kind = "u8" },
    update = dimming_chips.phases {
        name = "AntiTrap",
        hidden = true,
        effect = function(me: Object)
            if me.phase_init == 0 then
                local s = me.state :: TrapCtrlState
                local side = me.alliance
                battle.clear_linked(side)
                api.clear_anti_trap(side)
                local dmg = bit32.band(dimming_chips.damage_plus(me, s.bonus), 0xFFFF)
                if s.elem_kind == 1 then
                    api.set_anti_trap(side, "anti_fire", dmg)
                elseif s.elem_kind == 2 then
                    api.set_anti_trap(side, "anti_elec", dmg)
                elseif s.elem_kind == 3 then
                    api.set_anti_trap(side, "anti_water", dmg)
                else
                    local user = me.related1 or battle.player(side)
                    if user then
                        battle.set_linked(side, {
                            chip = s.chip,
                            bonus = s.bonus,
                            damage = bit32.bor(me.damage, bit32.lshift(me.stamina, 16)),
                            owner = user,
                            object = nil,
                        })
                    end
                end
                battle.play_sound(INVIS_SOUND)
                me.timer = 36
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t < 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

local function trap_hook(elem_kind: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(TRAP_CTRL, user, spec, true)
        if o then
            local s = o.state :: TrapCtrlState
            s.chip = spec.chip
            s.bonus = spec.bonus
            s.elem_kind = elem_kind
        end
        return o
    end
end

-- =============================================================================
-- Chip Definitions (36 chips)
-- =============================================================================
local invis1: Chip = {
    action = make_invis_action("invis1/action", 180),
    codes = { "A", "F", "L", "R", "U", "*" },
    element = "null",
    family = "invisible",
    class = "standard",
    rarity = 0,
    mb = 12,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local invis2: Chip = {
    action = make_invis_action("invis2/action", 300),
    codes = { "B", "H", "M", "Q", "V", "*" },
    element = "null",
    family = "invisible",
    class = "standard",
    rarity = 1,
    mb = 24,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local invis3: Chip = {
    action = make_invis_action("invis3/action", 420),
    codes = { "C", "G", "K", "P", "W", "*" },
    element = "null",
    family = "invisible",
    class = "standard",
    rarity = 2,
    mb = 48,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local dropdown: Chip = {
    codes = { "A", "C", "F", "Q", "S", "*" },
    element = "null",
    family = "invisible",
    class = "standard",
    rarity = 3,
    mb = 64,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = body_hook(1, 1200),
}

local popup: Chip = {
    codes = { "D", "I", "J", "T", "W", "*" },
    element = "null",
    family = "invisible",
    class = "standard",
    rarity = 4,
    mb = 84,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = body_hook(2, 1200),
}

local stonebod: Chip = {
    codes = { "C", "E", "S", "T", "W", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 2,
    mb = 64,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = body_hook(3, 1200),
}

local shadow1: Chip = {
    codes = { "B", "G", "H", "L", "R", "*" },
    element = "null",
    family = "invisible",
    class = "standard",
    rarity = 1,
    mb = 32,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = body_hook(4, 360),
}

local shadow2: Chip = {
    codes = { "D", "E", "J", "M", "T", "*" },
    element = "null",
    family = "invisible",
    class = "standard",
    rarity = 2,
    mb = 48,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = body_hook(4, 540),
}

local shadow3: Chip = {
    codes = { "C", "F", "K", "N", "V", "*" },
    element = "null",
    family = "invisible",
    class = "standard",
    rarity = 3,
    mb = 64,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = body_hook(4, 720),
}

local undersht: Chip = {
    codes = { "H", "J", "N", "R", "W", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 3,
    mb = 18,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = body_hook(5, 0),
}

-- 10 Barriers & Auras
local barrier: Chip = {
    action = barriers.action("barrier/action", barriers.barrier),
    codes = { "B", "E", "L", "S", "T", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 8,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local bblwrap: Chip = {
    action = barriers.action("bblwrap/action", barriers.bblwrap),
    codes = { "I", "J", "Q", "R", "W", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 3,
    mb = 36,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local leafshld: Chip = {
    action = barriers.action("leafshld/action", barriers.leafshld),
    codes = { "A", "D", "R", "S", "W", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 3,
    mb = 26,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local aquaaura: Chip = {
    action = barriers.action("aquaaura/action", barriers.aquaaura),
    codes = { "A", "E", "I", "M", "Q", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 2,
    mb = 30,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local fireaura: Chip = {
    action = barriers.action("fireaura/action", barriers.fireaura),
    codes = { "B", "F", "J", "N", "R", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 2,
    mb = 36,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local woodaura: Chip = {
    action = barriers.action("woodaura/action", barriers.woodaura),
    codes = { "C", "G", "K", "O", "S", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 2,
    mb = 42,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local elecaura: Chip = {
    action = barriers.action("elecaura/action", barriers.elecaura),
    codes = { "D", "H", "L", "P", "T", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 48,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local lifeaur1: Chip = {
    action = barriers.action("lifeaur1/action", barriers.lifeaur1),
    codes = { "B", "G", "I", "O", "Q", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 3,
    mb = 60,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local lifeaur2: Chip = {
    action = barriers.action("lifeaur2/action", barriers.lifeaur2),
    codes = { "D", "F", "J", "N", "R", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 3,
    mb = 70,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local lifeaur3: Chip = {
    action = barriers.action("lifeaur3/action", barriers.lifeaur3),
    codes = { "E", "H", "K", "M", "T", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 3,
    mb = 80,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

-- 7 Anti* Traps
local antifire: Chip = {
    codes = { "F", "K", "L", "P", "T", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 2,
    mb = 32,
    damage = 200,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = trap_hook(1),
}

local antielec: Chip = {
    codes = { "E", "H", "N", "U", "Y", "*" },
    element = "elec",
    family = "elec",
    class = "standard",
    rarity = 2,
    mb = 32,
    damage = 200,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = trap_hook(2),
}

local antiwatr: Chip = {
    codes = { "A", "D", "Q", "W", "Z", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 2,
    mb = 32,
    damage = 200,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = trap_hook(3),
}

local antidmg: Chip = {
    codes = { "C", "J", "M", "R", "S", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 32,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    trap = "anti_damage",
    dimming = trap_hook(0),
}

local antiswrd: Chip = {
    codes = { "D", "H", "I", "M", "T", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 2,
    mb = 32,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    trap = "anti_sword",
    dimming = trap_hook(0),
}

local antinavi: Chip = {
    codes = { "K", "L", "O", "T", "X", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 3,
    mb = 32,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    trap = "anti_navi",
    dimming = trap_hook(0),
}

local antirecv: Chip = {
    codes = { "B", "D", "M", "P", "W", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 3,
    mb = 32,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    trap = "anti_recovery",
    dimming = trap_hook(0),
}

-- 9 `+` Modifiers
local atk_10: Chip = {
    modifier = "attack_plus",
    action = spawners.action { id = "atk-10/action", spawn = plus.spawner(10) },
    codes = { "*" },
    element = "null",
    family = "plus",
    class = "standard",
    rarity = 0,
    mb = 4,
    damage = 10,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
    extra_flags = { "modifier" },
}

local atk_20: Chip = {
    modifier = "attack_plus",
    action = spawners.action { id = "atk-20/action", spawn = plus.spawner(20) },
    codes = { "*" },
    element = "null",
    family = "plus",
    class = "standard",
    rarity = 1,
    mb = 20,
    damage = 20,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
    extra_flags = { "modifier" },
}

local atk_30: Chip = {
    modifier = "attack_plus",
    action = spawners.action { id = "atk-30/action", spawn = plus.spawner(30) },
    codes = { "*" },
    element = "null",
    family = "plus",
    class = "standard",
    rarity = 2,
    mb = 38,
    damage = 30,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
    extra_flags = { "modifier" },
}

local fire_40: Chip = {
    modifier = "fire_plus",
    action = spawners.action { id = "fire-40/action", spawn = plus.spawner(40) },
    codes = { "*" },
    element = "null",
    family = "plus",
    class = "standard",
    rarity = 1,
    mb = 12,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
    extra_flags = { "modifier" },
}

local aqua_40: Chip = {
    modifier = "aqua_plus",
    action = spawners.action { id = "aqua-40/action", spawn = plus.spawner(40) },
    codes = { "*" },
    element = "null",
    family = "plus",
    class = "standard",
    rarity = 1,
    mb = 12,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
    extra_flags = { "modifier" },
}

local wood_40: Chip = {
    modifier = "wood_plus",
    action = spawners.action { id = "wood-40/action", spawn = plus.spawner(40) },
    codes = { "*" },
    element = "null",
    family = "plus",
    class = "standard",
    rarity = 1,
    mb = 12,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
    extra_flags = { "modifier" },
}

local elec_40: Chip = {
    modifier = "elec_plus",
    action = spawners.action { id = "elec-40/action", spawn = plus.spawner(40) },
    codes = { "*" },
    element = "null",
    family = "plus",
    class = "standard",
    rarity = 1,
    mb = 12,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
    extra_flags = { "modifier" },
}

local navi_20: Chip = {
    modifier = "navi_plus",
    action = spawners.action { id = "navi-20/action", spawn = plus.spawner(20) },
    codes = { "*" },
    element = "null",
    family = "plus",
    class = "standard",
    rarity = 1,
    mb = 24,
    damage = 20,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
    extra_flags = { "modifier" },
}

local navi_40: Chip = {
    modifier = "navi_plus",
    action = spawners.action { id = "navi-40/action", spawn = plus.spawner(40) },
    codes = { "*" },
    element = "null",
    family = "plus",
    class = "standard",
    rarity = 3,
    mb = 42,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
    extra_flags = { "modifier" },
}

return {
    invis1 = invis1,
    invis2 = invis2,
    invis3 = invis3,
    dropdown = dropdown,
    popup = popup,
    stonebod = stonebod,
    shadow1 = shadow1,
    shadow2 = shadow2,
    shadow3 = shadow3,
    undersht = undersht,
    barrier = barrier,
    bblwrap = bblwrap,
    leafshld = leafshld,
    aquaaura = aquaaura,
    fireaura = fireaura,
    woodaura = woodaura,
    elecaura = elecaura,
    lifeaur1 = lifeaur1,
    lifeaur2 = lifeaur2,
    lifeaur3 = lifeaur3,
    antifire = antifire,
    antielec = antielec,
    antiwatr = antiwatr,
    antidmg = antidmg,
    antiswrd = antiswrd,
    antinavi = antinavi,
    antirecv = antirecv,
    ["atk-10"] = atk_10,
    ["atk-20"] = atk_20,
    ["atk-30"] = atk_30,
    ["fire-40"] = fire_40,
    ["aqua-40"] = aqua_40,
    ["wood-40"] = wood_40,
    ["elec-40"] = elec_40,
    ["navi-20"] = navi_20,
    ["navi-40"] = navi_40,
}
