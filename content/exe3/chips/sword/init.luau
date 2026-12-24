--!strict
-- EXE3 Swords: Sword, WideSwrd, LongSwrd, FireSwrd, AquaSwrd, ElecSwrd, BambSwrd,
-- CustSwrd, VarSwrd, StepSwrd, StepCros, Slasher, Muramasa, HeroSwrd.

local anims = require("../lib/anims")
local attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local hitbox = require("../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local swords = require("../lib/swords")
local varswrd_lib = require("@self/varswrd")

local HIT = { hits = collision.hits_navis, is = collision.slash }
local SLASH = asset.sprite("sword-slash")
local BIG_SLASH_SPRITE = asset.sprite("big-slash")
local CROSS_SLASH_SPRITE = asset.sprite("nobeam") -- A6BE `0c-35` (StepCros X-slash)

-- EXE3 `0c-0c` (`sword-slash`) animations & palettes verified against A6BE (`bn3.gba` `0x080D65CC`):
--   anim 0 = WideSwrd (1x3), anim 1 = LongSwrd (2x1), anim 2 = Sword (1x1),
--   anim 3 = FighterSwd/Muramasa, anim 4 = HeroSwrd.
--   ROM rows 3..6 (`fireswrd`/`aquaswrd`/`elecswrd`/`bambswrd`) all use pal `0`!
local SWORD_SLASH = new.effect { sprite = SLASH, anim = 2, palette = 0, steps = 12 }
local WIDE_SLASH = new.effect { sprite = SLASH, anim = 0, palette = 0, steps = 15 }
local LONG_SLASH = new.effect { sprite = SLASH, anim = 1, palette = 0, steps = 15 }
local HERO_SLASH = new.effect { sprite = SLASH, anim = 4, palette = 2, steps = 15 }
local MURAMASA_SLASH = new.effect { sprite = SLASH, anim = 3, palette = 3, steps = 15 }
local STEP_CROSS_SLASH = new.effect { sprite = CROSS_SLASH_SPRITE, anim = 0, palette = 0, steps = 10 }
local CUST_SLASH = new.effect { sprite = BIG_SLASH_SPRITE, anim = 0, palette = 1, steps = 15 }

local function slash(id: string, region: Region, effect: Effect, sound: Sound?, blade: AttachmentLook?, hit_mod: number?): Action
    return swords.slash {
        id = id,
        blade = blade or swords.blade,
        hit = { region = region, collision = HIT, hit_mod = hit_mod or 3 },
        effect = effect,
        sound = sound or swords.swing,
    }
end

local sword: Chip = {
    action = slash("sword/action", regions.single, SWORD_SLASH),
    codes = { "E", "H", "L", "S", "Y" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 0,
    mb = 10,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local wideswrd: Chip = {
    action = slash("wideswrd/action", regions.wide, WIDE_SLASH),
    codes = { "C", "E", "L", "Q", "Y" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 1,
    mb = 16,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local longswrd: Chip = {
    action = slash("longswrd/action", regions.long, LONG_SLASH),
    codes = { "E", "I", "L", "R", "Y" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 2,
    mb = 24,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local fireswrd: Chip = {
    action = slash("fireswrd/action", regions.wide, WIDE_SLASH, nil, swords.fire_blade),
    codes = { "F", "N", "P", "R", "U" },
    element = "fire",
    family = "sword",
    class = "standard",
    rarity = 2,
    mb = 20,
    damage = 130,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local aquaswrd: Chip = {
    action = slash("aquaswrd/action", regions.wide, WIDE_SLASH, nil, swords.aqua_blade),
    codes = { "A", "H", "N", "P", "T" },
    element = "aqua",
    family = "sword",
    class = "standard",
    rarity = 2,
    mb = 25,
    damage = 150,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local elecswrd: Chip = {
    action = slash("elecswrd/action", regions.wide, WIDE_SLASH, nil, swords.elec_blade),
    codes = { "E", "K", "N", "P", "V" },
    element = "elec",
    family = "sword",
    class = "standard",
    rarity = 2,
    mb = 23,
    damage = 130,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local bambswrd: Chip = {
    action = slash("bambswrd/action", regions.wide, WIDE_SLASH, nil, swords.wood_blade, 1),
    codes = { "B", "L", "N", "P", "W" },
    element = "wood",
    family = "sword",
    class = "standard",
    rarity = 2,
    mb = 18,
    damage = 140,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

-- CustSwrd (0x025): 3x2 blade whose damage scales with the Custom Gauge! (ROM SFX 0x75)
local custswrd: Chip = {
    damage = { formula = "gauge", full = 0 },
    action = slash("custswrd/action", regions.wide_long, CUST_SLASH, swords.swing),
    codes = { "B", "F", "R", "V", "Z" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 2,
    mb = 21,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "damage_shown_variable", "library", "variable_damage" },
    traits = { "no_plus_modifier" },
}

-- VarSwrd (0x026): Variable Sword with classic command inputs!
local varswrd: Chip = {
    action = varswrd_lib.make_action(sword, wideswrd, longswrd),
    codes = { "B", "C", "D", "E", "F" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 3,
    mb = 68,
    damage = 160,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local stepswrd: Chip = {
    action = swords.step_slash {
        id = "stepswrd/action",
        blade = swords.blade,
        hit = { region = regions.wide, collision = HIT, hit_mod = 3 },
        effect = WIDE_SLASH,
        sound = swords.swing,
    },
    codes = { "L", "M", "N", "O", "P" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 3,
    mb = 43,
    damage = 130,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

-- StepCros (0x028): Steps 2 panels forward and slashes an X pattern (`0c-35` anim 0 pal 0, SFX `0x75`)!
local stepcros: Chip = {
    action = swords.step_slash {
        id = "stepcros/action",
        blade = swords.blade,
        hit = { region = regions.rising, collision = HIT, hit_mod = 3 },
        second_hit = { region = regions.falling, collision = HIT },
        effect = STEP_CROSS_SLASH,
        sound = swords.swing,
    },
    codes = { "P", "Q", "R", "S", "T" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 3,
    mb = 74,
    damage = 130,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

-- Slasher (0x02B): Hold A to wait; slashes any enemy entering user's own area for 240!
type SlasherState = { timer: number, target_x: number }
local SLASHER_START, SLASHER_WAIT, SLASHER_HIT, SLASHER_RECOVER = 0x0, 0x4, 0x8, 0xC
local SLASHER_ENEMY_ACTOR = {
    [0] = 0x05000000,
    [1] = 0x0A000000,
}

local function find_intruder_col(me: Object): number
    local mask = SLASHER_ENEMY_ACTOR[me.alliance] or 0x05000000
    local x = 1 + 5 * me.alliance
    while x >= 1 and x <= 6 do
        for y = 3, 1, -1 do
            local p = field.panel(x, y)
            if p and p.alliance == me.alliance and bit32.btest(field.flags(x, y), mask) then
                return x
            end
        end
        x += me.facing
    end
    return 0
end

local SLASHER_ACTION = new.action {
    id = "slasher/action",
    state = { timer = "u16", target_x = "u8" },
    update = function(me: Object, s: SlasherState)
        local step = me.step
        if step == SLASHER_START then
            me:set_animation(anims.idle(me))
            me:set_status("using_action", true)
            -- ROM 0x080B36A6: check A held before triggering!
            if me:held("a") then
                local x = find_intruder_col(me)
                if x ~= 0 then
                    s.target_x = x
                    me.step, me.step_init = SLASHER_HIT, 0
                else
                    me.step, me.step_init = SLASHER_WAIT, 0
                end
            else
                me:exit_attack()
            end
        elseif step == SLASHER_WAIT then
            me:set_status("using_action", true)
            if me:held("a") then
                local x = find_intruder_col(me)
                if x ~= 0 then
                    s.target_x = x
                    me.step, me.step_init = SLASHER_HIT, 0
                end
            else
                me:exit_attack()
            end
        elseif step == SLASHER_HIT then
            if me.step_init == 0 then
                me:set_animation(anims.SWORD_HOLD)
                me:open_counter_window()
                battle.play_sound(swords.swing)
                attachment.attach(me, swords.blade, "related", 1)
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 2 then
                local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                local elem = bit32.band(me.attack_element, 0x07)
                local spark = if elem == 0 then sparks.shock else sparks.of_element(elem)
                local z = int.i32(me.pos.z + 0x08_0000)
                hitbox.spawn(me, {
                    panel_x = s.target_x,
                    panel_y = 2,
                    element = me.attack_element,
                    z = z,
                    region = regions.wide,
                    hit_effect = spark,
                    target = HIT.hits,
                    self_type = HIT.is,
                    damage = bit32.band(word, 0xFFFF),
                    stamina = bit32.rshift(word, 16),
                    hit_mod = 3,
                })
                local cx, cy = field.center(s.target_x, 2)
                battle.effect(Vec3.new(cx, cy, z), WIDE_SLASH, me.alliance, 0)
            elseif s.timer >= 16 then
                me.related1 = nil
                me.step, me.step_init = SLASHER_RECOVER, 0
            end
        elseif step == SLASHER_RECOVER then
            if me.step_init == 0 then
                me:set_animation(anims.SWORD_RECOVER)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer >= 7 then
                me.related1 = nil
                me.overlay = nil
                me:exit_attack()
            end
        else
            me:exit_attack()
        end
    end,
}

local slasher: Chip = {
    action = SLASHER_ACTION,
    codes = { "B", "D", "G", "R", "S" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 2,
    mb = 12,
    damage = 240,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
    -- A6BE 0x080B47AE (`cmp r0, #0x2B`): Slasher skips remote used-chip naming on use.
    traits = { "not_named_on_use" },
}

-- Muramasa (0x0CA): Mega sword dealing damage equal to user's missing HP (cap 999), 2x1 LongSwrd, SFX `0x75` (`0x080B17AC[9]`)!
local muramasa: Chip = {
    damage = { formula = "hp_lost", cap = 999 },
    action = slash("muramasa/action", regions.long, MURAMASA_SLASH, swords.swing),
    codes = { "M" },
    element = "null",
    family = "sword",
    class = "mega",
    rarity = 4,
    mb = 74,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "damage_shown_variable", "library", "variable_damage" },
    traits = { "no_plus_modifier" },
}

-- HeroSwrd (0x0CF): Mega sword cutting 3 panels ahead for 180, SFX `0x75`!
local heroswrd: Chip = {
    action = slash("heroswrd/action", regions.line, HERO_SLASH, swords.swing),
    codes = { "P" },
    element = "null",
    family = "sword",
    class = "mega",
    rarity = 3,
    mb = 65,
    damage = 180,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "library" },
}

return {
    sword = sword,
    wideswrd = wideswrd,
    longswrd = longswrd,
    fireswrd = fireswrd,
    aquaswrd = aquaswrd,
    elecswrd = elecswrd,
    bambswrd = bambswrd,
    custswrd = custswrd,
    varswrd = varswrd,
    stepswrd = stepswrd,
    stepcros = stepcros,
    slasher = slasher,
    muramasa = muramasa,
    heroswrd = heroswrd,
}
