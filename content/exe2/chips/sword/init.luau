--!strict
-- EXE2 Swords (21 chips):
--   sword, wideswrd, longswrd, fireswrd, aquaswrd, elecswrd,
--   fireblde, aquablde, elecblde, stepswrd, muramasa, custswrd,
--   kunai1, kunai2, kunai3, slasher, varswrd, gaiaswrd,
--   ftrsword, kngtswrd, heroswrd.

local anims = require("../lib/anims")
local attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local hitbox = require("../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local swords = require("../lib/swords")
local varswrd_lib = require("@self/varswrd")

local HIT = { hits = collision.hits_navis, is = collision.slash }
local SWORD_SPRITE = asset.sprite("sword")
local FIRE_SWORD_SPRITE = asset.sprite("fire-sword")
local AQUA_SWORD_SPRITE = asset.sprite("aqua-sword")
local ELEC_SWORD_SPRITE = asset.sprite("elec-sword")
local LIFE_SWORD_SPRITE = asset.sprite("life-sword")
local KUNAI_FX = new.effect { sprite = asset.sprite("spreader-shot"), anim = 0, palette = 0, steps = 8 }

local SWORD_SLASH = new.effect { sprite = SWORD_SPRITE, anim = 0, palette = 0, steps = 12 }
local FIRE_SLASH = new.effect { sprite = FIRE_SWORD_SPRITE, anim = 0, palette = 0, steps = 22 }
local AQUA_SLASH = new.effect { sprite = AQUA_SWORD_SPRITE, anim = 0, palette = 0, steps = 22 }
local ELEC_SLASH = new.effect { sprite = ELEC_SWORD_SPRITE, anim = 0, palette = 0, steps = 22 }
local WOOD_SLASH = new.effect { sprite = SWORD_SPRITE, anim = 0, palette = 4, steps = 15 }
local CUST_SLASH = new.effect { sprite = LIFE_SWORD_SPRITE, anim = 0, palette = 0, steps = 15 }

local function slash(id: string, region: Region, effect: Effect, sound: Sound?, blade: AttachmentLook?, hit_mod: number?): Action
    return swords.slash {
        id = id,
        blade = blade or swords.blade,
        hit = { region = region, collision = HIT, hit_mod = hit_mod or 3 },
        effect = effect,
        sound = sound or swords.swing,
    }
end

-- =============================================================================
-- Kunai1..3 (Chips 35..37): Throws kunai striking 1 / 2 / 3 columns ahead (1x3 wide)!
-- =============================================================================
type KunaiState = { timer: number }

local function make_kunai_action(id: string, col_offset: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: KunaiState)
            if me.step_init == 0 then
                me:set_animation(anims.SWORD_SWING)
                me:open_counter_window()
                me:set_status("using_action", true)
                battle.play_sound(swords.swing)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 6 then
                local tx = me.panel_x + me.facing * col_offset
                local ty = me.panel_y
                if field.valid(tx, ty) then
                    local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                    hitbox.spawn(me, {
                        panel_x = tx,
                        panel_y = ty,
                        element = 0,
                        z = 0x10_0000,
                        region = regions.wide,
                        hit_effect = sparks.shock,
                        target = HIT.hits,
                        self_type = HIT.is,
                        damage = bit32.band(word, 0xFFFF),
                        stamina = bit32.rshift(word, 16),
                        hit_mod = 0,
                    })
                    battle.region_effects(tx, ty, regions.wide, me.alliance, KUNAI_FX, 0x10_0000)
                end
            elseif s.timer == 18 then
                me:set_animation(anims.SWORD_RECOVER)
            elseif s.timer >= 24 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- Slasher (Chip 38): Hold A to counter any enemy on user's own area for 180!
-- =============================================================================
type SlasherState = { timer: number, target_x: number }
local SLASHER_START, SLASHER_WAIT, SLASHER_HIT, SLASHER_RECOVER = 0x0, 0x4, 0x8, 0xC
local SLASHER_SEARCH = {
    [0] = { require = 0x00200000, forbid = 0x00000020 },
    [1] = { require = 0x00400020, forbid = 0x00000000 },
}

local function find_intruder_col(me: Object): number
    local s = SLASHER_SEARCH[me.alliance]
    local x = 1 + 5 * me.alliance
    while x >= 1 and x <= 6 do
        for y = 3, 1, -1 do
            if field.check(x, y, s.require, s.forbid) then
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
                attachment.attach(me, swords.blade, "related", 0)
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 2 then
                local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                local z = int.i32(me.pos.z + 0x08_0000)
                hitbox.spawn(me, {
                    panel_x = s.target_x,
                    panel_y = 2,
                    element = me.attack_element,
                    z = z,
                    region = regions.wide,
                    hit_effect = sparks.shock,
                    target = HIT.hits,
                    self_type = HIT.is,
                    damage = bit32.band(word, 0xFFFF),
                    stamina = bit32.rshift(word, 16),
                    hit_mod = 3,
                })
                local cx, cy = field.center(s.target_x, 2)
                battle.effect(Vec3.new(cx, cy, z), SWORD_SLASH, me.alliance, 0)
            elseif s.timer >= 16 then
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

-- =============================================================================
-- GaiaSwrd (Chip 254): Absorbs remaining damaging chips in hand into 1 Wood slash!
-- =============================================================================
type GaiaState = { timer: number, stage: number }

local GAIASWRD_ACTION = new.action {
    id = "gaiaswrd/action",
    state = { timer = "u16", stage = "u8" },
    update = function(me: Object, s: GaiaState)
        if me.step_init == 0 then
            -- Fold remaining damaging hand chips into GaiaSwrd's attack!
            local side = me.alliance
            local cur = battle.hand_cursor(side)
            local added = 0
            while true do
                local next_chip = battle.hand_entry(side, cur, "chip") :: Chip?
                if next_chip == nil then
                    break
                end
                local next_dmg = (battle.hand_entry(side, cur, "damage") :: number?) or 0
                local next_bon = (battle.hand_entry(side, cur, "attack_bonus") :: number?) or 0
                if next_dmg > 0 or table.find(next_chip.flags or {}, "has_damage") ~= nil then
                    added += next_dmg + next_bon
                    battle.advance_hand(side)
                    cur = battle.hand_cursor(side)
                else
                    break
                end
            end
            if added > 0 then
                me.attack_damage = math.min(9999, me.attack_damage + added)
            end
            s.stage = 0
            s.timer = 0
            me:set_animation(anims.SWORD_SWING)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, swords.wood_blade, "related", 0)
            battle.play_sound(swords.big_swing)
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.stage == 0 then
            if s.timer == 8 then
                local tx = me.panel_x + me.facing
                local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                local z = int.i32(me.pos.z + 0x08_0000)
                if field.valid(tx, me.panel_y) then
                    hitbox.spawn(me, {
                        panel_x = tx,
                        panel_y = me.panel_y,
                        element = 4, -- wood
                        z = z,
                        region = regions.long,
                        hit_effect = sparks.wood,
                        target = HIT.hits,
                        self_type = HIT.is,
                        damage = bit32.band(word, 0xFFFF),
                        stamina = bit32.rshift(word, 16),
                        hit_mod = 3,
                    })
                end
                local cx, cy = field.center(me.panel_x, me.panel_y)
                battle.effect(Vec3.new(int.i32(cx + me.facing * 0x28_0000), cy, z), WOOD_SLASH, bit32.bxor(me.alliance, me.flip))
            elseif s.timer >= 22 then
                s.stage = 1
                s.timer = 0
                me:set_animation(anims.SWORD_RECOVER)
            end
        else
            if s.timer >= 7 then
                me.related1 = nil
                me.overlay = nil
                me:exit_attack()
            end
        end
    end,
}

-- =============================================================================
-- Chip Definitions (21 chips)
-- =============================================================================
local sword: Chip = {
    action = slash("sword/action", regions.single, SWORD_SLASH),
    codes = { "A", "K", "L", "S", "Y", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 0,
    mb = 12,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local wideswrd: Chip = {
    action = slash("wideswrd/action", regions.wide, SWORD_SLASH),
    codes = { "A", "C", "L", "Q", "Y", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 0,
    mb = 16,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local longswrd: Chip = {
    action = slash("longswrd/action", regions.long, SWORD_SLASH),
    codes = { "A", "I", "L", "O", "Y", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 1,
    mb = 22,
    damage = 80,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local fireswrd: Chip = {
    action = slash("fireswrd/action", regions.wide, FIRE_SLASH, nil, swords.fire_blade),
    codes = { "F", "H", "N", "R", "U", "*" },
    element = "fire",
    family = "sword",
    class = "standard",
    rarity = 1,
    mb = 24,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local aquaswrd: Chip = {
    action = slash("aquaswrd/action", regions.wide, AQUA_SLASH, nil, swords.aqua_blade),
    codes = { "A", "H", "N", "R", "W", "*" },
    element = "aqua",
    family = "sword",
    class = "standard",
    rarity = 1,
    mb = 26,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local elecswrd: Chip = {
    action = slash("elecswrd/action", regions.wide, ELEC_SLASH, nil, swords.elec_blade),
    codes = { "E", "H", "N", "R", "V", "*" },
    element = "elec",
    family = "sword",
    class = "standard",
    rarity = 2,
    mb = 28,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local fireblde: Chip = {
    action = slash("fireblde/action", regions.long, FIRE_SLASH, nil, swords.fire_blade),
    codes = { "F", "H", "P", "R", "Z", "*" },
    element = "fire",
    family = "sword",
    class = "standard",
    rarity = 2,
    mb = 32,
    damage = 90,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local aquablde: Chip = {
    action = slash("aquablde/action", regions.long, AQUA_SLASH, nil, swords.aqua_blade),
    codes = { "A", "F", "J", "R", "Z", "*" },
    element = "aqua",
    family = "sword",
    class = "standard",
    rarity = 2,
    mb = 32,
    damage = 90,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local elecblde: Chip = {
    action = slash("elecblde/action", regions.long, ELEC_SLASH, nil, swords.elec_blade),
    codes = { "E", "F", "M", "N", "R", "*" },
    element = "elec",
    family = "sword",
    class = "standard",
    rarity = 2,
    mb = 32,
    damage = 90,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local stepswrd: Chip = {
    action = swords.step_slash {
        id = "stepswrd/action",
        blade = swords.blade,
        hit = { region = regions.wide, collision = HIT, hit_mod = 3 },
        effect = SWORD_SLASH,
        sound = swords.swing,
    },
    codes = { "D", "H", "M", "Q", "U", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 2,
    mb = 54,
    damage = 150,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local muramasa: Chip = {
    damage = { formula = "hp_lost", cap = 999 },
    action = slash("muramasa/action", regions.single, SWORD_SLASH, swords.swing),
    codes = { "N", "O", "T", "U", "W", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 4,
    mb = 88,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "damage_shown_variable", "library", "variable_damage" },
}

local custswrd: Chip = {
    damage = { formula = "gauge", full = 0 },
    action = slash("custswrd/action", regions.wide_long, CUST_SLASH, swords.big_swing, swords.life_blade),
    codes = { "B", "G", "K", "Q", "T", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 3,
    mb = 68,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "damage_shown_variable", "library", "variable_damage" },
}

local kunai1: Chip = {
    action = make_kunai_action("kunai1/action", 1),
    codes = { "E", "I", "L", "P", "S", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 0,
    mb = 48,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local kunai2: Chip = {
    action = make_kunai_action("kunai2/action", 2),
    codes = { "D", "F", "J", "Q", "R", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 1,
    mb = 64,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local kunai3: Chip = {
    action = make_kunai_action("kunai3/action", 3),
    codes = { "C", "G", "H", "K", "N", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 2,
    mb = 78,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local slasher: Chip = {
    action = SLASHER_ACTION,
    codes = { "A", "D", "H", "L", "Q", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 3,
    mb = 24,
    damage = 180,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local varswrd: Chip = {
    action = varswrd_lib.make_action(sword, wideswrd, longswrd),
    codes = { "B", "L", "N", "T", "Z", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 3,
    mb = 40,
    damage = 160,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local gaiaswrd: Chip = {
    action = GAIASWRD_ACTION,
    codes = { "D", "L", "N", "W", "Y", "*" },
    element = "wood",
    family = "sword",
    class = "standard",
    rarity = 4,
    mb = 72,
    damage = 200,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local ftrsword: Chip = {
    action = slash("ftrsword/action", regions.line, SWORD_SLASH),
    codes = { "A", "I", "L", "S", "Y", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 4,
    mb = 50,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local kngtswrd: Chip = {
    action = slash("kngtswrd/action", regions.line, SWORD_SLASH),
    codes = { "F", "J", "K", "M", "Q", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 4,
    mb = 64,
    damage = 150,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

local heroswrd: Chip = {
    action = slash("heroswrd/action", regions.line, SWORD_SLASH, swords.big_swing),
    codes = { "E", "N", "O", "T", "Z", "*" },
    element = "null",
    family = "sword",
    class = "standard",
    rarity = 4,
    mb = 90,
    damage = 200,
    hit_param = 0,
    lockout = 0,
    flags = { "has_damage", "standard_library", "library" },
}

return {
    sword = sword,
    wideswrd = wideswrd,
    longswrd = longswrd,
    fireswrd = fireswrd,
    aquaswrd = aquaswrd,
    elecswrd = elecswrd,
    fireblde = fireblde,
    aquablde = aquablde,
    elecblde = elecblde,
    stepswrd = stepswrd,
    muramasa = muramasa,
    custswrd = custswrd,
    kunai1 = kunai1,
    kunai2 = kunai2,
    kunai3 = kunai3,
    slasher = slasher,
    varswrd = varswrd,
    gaiaswrd = gaiaswrd,
    ftrsword = ftrsword,
    kngtswrd = kngtswrd,
    heroswrd = heroswrd,
}
