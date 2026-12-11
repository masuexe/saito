--!strict
-- EXE2 Swords (21 chips):
--   sword, wideswrd, longswrd, fireswrd, aquaswrd, elecswrd,
--   fireblde, aquablde, elecblde, stepswrd, muramasa, custswrd,
--   kunai1, kunai2, kunai3, slasher, varswrd, gaiaswrd,
--   ftrsword, kngtswrd, heroswrd.

local anims = require("../lib/anims")
local api = require("../rules/api")
local attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local hitbox = require("../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local swords = require("../lib/swords")
local varswrd_lib = require("@self/varswrd")

local HIT = { hits = collision.hits_navis, is = collision.slash }
local SLASH_ARC_SPRITE = asset.sprite("dash") -- AE2E `Atk06` (`0x080A6454`): `"0c-09"`
local LIFESWRD_ARC_SPRITE = asset.sprite("lifeswrd-slash") -- AE2E `Atk06` (`0x080A6490`): `"0c-2a"`
local KUNAI_SPRITE = asset.sprite("kunai") -- AE2E `Atk70` (`0x080B47C8`): `"10-43"`
local SLASHER_AURA_LOOK = attachment.look { sprite = asset.sprite("bass-cape"), palette = 0 } -- AE2E `Atk9C`: `"10-46"`
local KUNAI_SOUND = asset.sound("kunai-throw") -- SFX `0xF1`
local SLASHER_HOLD_SOUND = asset.sound("slasher-hold") -- SFX `0x109`

local SWORD_SLASH = new.effect { sprite = SLASH_ARC_SPRITE, anim = 2, palette = 0, steps = 12 }
local WIDE_SLASH = new.effect { sprite = SLASH_ARC_SPRITE, anim = 0, palette = 0, steps = 15 }
local LONG_SLASH = new.effect { sprite = SLASH_ARC_SPRITE, anim = 1, palette = 0, steps = 15 }
local MURAMASA_SLASH = new.effect { sprite = SLASH_ARC_SPRITE, anim = 2, palette = 3, steps = 12 }
local FTR_SLASH = new.effect { sprite = SLASH_ARC_SPRITE, anim = 3, palette = 0, steps = 15 }
local KNGT_SLASH = new.effect { sprite = SLASH_ARC_SPRITE, anim = 3, palette = 1, steps = 15 }
local HERO_SLASH = new.effect { sprite = SLASH_ARC_SPRITE, anim = 3, palette = 2, steps = 15 }
local GAIA_SLASH = new.effect { sprite = SLASH_ARC_SPRITE, anim = 0, palette = 8, steps = 15 }
local CUST_SLASH = new.effect { sprite = LIFESWRD_ARC_SPRITE, anim = 0, palette = 1, steps = 15 }

local function slash(
    id: string,
    region: Region,
    effect: Effect,
    sound: Sound?,
    blade: AttachmentLook?,
    hit_mod: number?,
    normal_only: boolean?
): Action
    return swords.slash {
        id = id,
        blade = blade or swords.blade,
        hit = { region = region, collision = HIT, hit_mod = hit_mod or 3 },
        effect = effect,
        -- `battle.effect` adds `palette_add` on top of `effect.palette`; keep `0` so
        -- palette-shifted slashes (`Muramasa`, `KngtSwrd`, `HeroSwrd`, `CustSwrd`) aren't doubled!
        effect_palette = 0,
        sound = sound or swords.swing,
        normal_only = normal_only,
    }
end

-- =============================================================================
-- Kunai1..3 (Chips 35..37, AE2E `ChipAct07` `0x08086B1E` & `Atk70` `0x080B47C8`):
-- MegaMan plays `anim 54` (`32`f total, `1`f lockout), spawning `Atk70_Kunai` at
-- `(x + col_offset*facing, y - 1)` and `(x + col_offset*facing, y + 1)` on tick 2 — NEVER row `y`!
-- Each valid kunai plays `SFX 0xF1` on init and lasts `30`f across three `10`f hit windows
-- (`hit_mod = 1, 1, 3`, max `3 x 40 = 120` damage).
-- =============================================================================
type KunaiObjState = { timer: number, hits_left: number, armed: boolean }

local KUNAI_OBJ_KIND = new.kind {
    id = "sword/kunai",
    pool = "attack",
    state = { timer = "u8", hits_left = "u8", armed = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(KUNAI_SPRITE)
            sp.shadow = "with_sprite"
            sp.palette = 0
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.slash, collision.hits_navis, 1)
            me.collision:set_hit_effect(sparks.shock)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(KUNAI_SOUND)
            local s = me.state :: KunaiObjState
            s.timer = 0
            s.hits_left = 2
            s.armed = true
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: KunaiObjState
            if s.armed and c.hit_flags ~= 0 then
                me:hit_spark()
                s.armed = false
                c:set_region(nil)
            end
            if battle.dimmed() then
                return
            end
            s.timer += 1
            if s.timer >= 30 then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if s.timer == 10 then
                s.hits_left = 1
                s.armed = true
                c.hit_mod_base = 1
                c:set_region(regions.single)
            elseif s.timer == 20 then
                s.hits_left = 0
                s.armed = true
                c.hit_mod_base = 3
                c:set_region(regions.single)
            end
            if s.armed then
                c:present()
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type KunaiState = { timer: number }

local function make_kunai_action(id: string, col_offset: number): Action
    return new.action {
        id = id,
        state = { timer = "u16" },
        update = function(me: Object, s: KunaiState)
            if me.step_init == 0 then
                me:set_animation(anims.KUNAI_THROW)
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 2 then
                local tx = me.panel_x + me.facing * col_offset
                local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                for _, dy in { -1, 1 } do
                    local ty = me.panel_y + dy
                    if field.valid(tx, ty) then
                        local k = battle.spawn(KUNAI_OBJ_KIND)
                        if k then
                            k.panel_x, k.panel_y = tx, ty
                            k.alliance, k.flip = me.alliance, me.flip
                            k.element = 0
                            k:set_damage_word(word)
                        end
                    end
                end
            elseif s.timer >= 32 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- Slasher (Chip 38, AE2E `ChipAct08` `0x08086BAA` & `Atk9C` `0x080BA020`):
-- Hold A up to `80` frames (`10-46` aura + SFX `0x109`) to counter any enemy on
-- user's own area with `anim 56` (`1x3` wide slash, `180` Null Sword, `hit_mod = 3`)!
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
                battle.play_sound(SLASHER_HOLD_SOUND)
                attachment.attach(me, SLASHER_AURA_LOOK, "related", 0)
                s.timer = 80
                local x = find_intruder_col(me)
                if x ~= 0 then
                    s.target_x = x
                    me.related1 = nil
                    me.step, me.step_init = SLASHER_HIT, 0
                else
                    me.step, me.step_init = SLASHER_WAIT, 0
                end
            else
                me:exit_attack()
            end
        elseif step == SLASHER_WAIT then
            s.timer -= 1
            if s.timer > 0 and me:held("a") then
                local x = find_intruder_col(me)
                if x ~= 0 then
                    s.target_x = x
                    me.related1 = nil
                    me.step, me.step_init = SLASHER_HIT, 0
                end
            else
                me.related1 = nil
                me:exit_attack()
            end
        elseif step == SLASHER_HIT then
            if me.step_init == 0 then
                me:set_animation(anims.SLASHER_SWING)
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
            me.related1 = nil
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- GaiaSwrd (Chip 254, AE2E `0x0800C20C` & `ChipAct42` `0x08088492`):
-- Wood-Style gated `1x3` wide slash (`Atk06[14]`, `0c-09` anim 0 pal 8, SFX `0x75`)!
-- Hand chips queued after `GaiaSwrd` are consumed on Custom confirm (`hooks.custom_result`),
-- with an idempotent fallback here when hands are populated directly in unit tests.
-- =============================================================================
type GaiaState = { timer: number, stage: number, fizzle: boolean }

local GAIASWRD_ACTION = new.action {
    id = "gaiaswrd/action",
    state = { timer = "u16", stage = "u8", fizzle = "bool" },
    update = function(me: Object, s: GaiaState)
        if me.step_init == 0 then
            local side = me.alliance
            local cur = battle.hand_cursor(side)
            local added = 0
            if cur > 0 then
                local slot = cur
                local kept: { { chip: Chip, damage: number, ab: number, cb: number, turn: number, marks: number } } = {}
                local total_slots = slot
                while slot < 10 do
                    local c = battle.hand_entry(side, slot, "chip") :: Chip?
                    if c == nil then
                        break
                    end
                    total_slots = slot + 1
                    local d = (battle.hand_entry(side, slot, "damage") :: number) or 0
                    local ab = (battle.hand_entry(side, slot, "attack_bonus") :: number) or 0
                    local cb = (battle.hand_entry(side, slot, "charge_bonus") :: number) or 0
                    local trn = (battle.hand_entry(side, slot, "turn") :: number) or 0
                    local mrk = (battle.hand_entry(side, slot, "marks") :: number) or 0
                    if c.class == "program_advance" then
                        kept[#kept + 1] = { chip = c, damage = d, ab = 0, cb = cb, turn = trn, marks = mrk }
                    else
                        local cid = c.id or ""
                        if cid ~= "muramasa" and cid ~= "custswrd" and cid ~= "chip-266" and d < 9999 and table.find(c.flags or {}, "has_damage") ~= nil then
                            added += d + ab + cb
                        end
                    end
                    slot += 1
                end
                if total_slots > cur then
                    for i = cur, total_slots - 1 do
                        local k = kept[i - cur + 1]
                        if k ~= nil then
                            battle.set_hand_entry(side, i, "chip", k.chip)
                            battle.set_hand_entry(side, i, "damage", k.damage)
                            battle.set_hand_entry(side, i, "attack_bonus", k.ab)
                            battle.set_hand_entry(side, i, "charge_bonus", k.cb)
                            battle.set_hand_entry(side, i, "turn", k.turn)
                            battle.set_hand_entry(side, i, "marks", k.marks)
                        else
                            battle.set_hand_entry(side, i, "chip", nil)
                            battle.set_hand_entry(side, i, "damage", 0)
                            battle.set_hand_entry(side, i, "attack_bonus", 0)
                            battle.set_hand_entry(side, i, "charge_bonus", 0)
                        end
                    end
                    me.chips_held = #kept
                end
            else
                added = api.apply_gaia_hand_steal(side, 0)
            end
            if added > 0 then
                me.attack_damage = math.min(9999, me.attack_damage + added)
            end

            if api.style_element(side) ~= "wood" then
                api.start_fizzle(me)
                s.timer = 0
                s.stage = 0
                s.fizzle = true
                me.step_init = 4
                return
            end

            s.fizzle = false
            s.stage = 0
            s.timer = 0
            me:set_animation(anims.SWORD_SWING)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, swords.blade, "related", 0)
            battle.play_sound(swords.swing)
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.fizzle then
            if s.timer >= 10 then
                me:exit_attack()
            end
            return
        end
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
                        region = regions.wide, -- AE2E `Atk06[14]` (`0x080A648F`): `region = 0x04` (`1x3` wide)!
                        hit_effect = sparks.wood,
                        target = HIT.hits,
                        self_type = HIT.is,
                        damage = bit32.band(word, 0xFFFF),
                        stamina = bit32.rshift(word, 16),
                        hit_mod = 3,
                    })
                end
                local cx, cy = field.center(me.panel_x, me.panel_y)
                -- `GAIA_SLASH` already specifies `palette = 8`; passing `palette_add = 8` caused OOB palette `16`!
                battle.effect(Vec3.new(int.i32(cx + me.facing * 0x28_0000), cy, z), GAIA_SLASH, bit32.bxor(me.alliance, me.flip), 0)
            elseif s.timer >= 22 then
                s.stage = 1
                s.timer = 0
                me.related1 = nil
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
    action = slash("wideswrd/action", regions.wide, WIDE_SLASH),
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
    action = slash("longswrd/action", regions.long, LONG_SLASH),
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
    action = slash("fireswrd/action", regions.wide, WIDE_SLASH, nil, swords.fire_blade),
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
    action = slash("aquaswrd/action", regions.wide, WIDE_SLASH, nil, swords.aqua_blade),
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
    action = slash("elecswrd/action", regions.wide, WIDE_SLASH, nil, swords.elec_blade),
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
    action = slash("fireblde/action", regions.long, LONG_SLASH, nil, swords.fire_blade),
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
    action = slash("aquablde/action", regions.long, LONG_SLASH, nil, swords.aqua_blade),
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
    action = slash("elecblde/action", regions.long, LONG_SLASH, nil, swords.elec_blade),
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
        effect = WIDE_SLASH,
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
    action = slash("muramasa/action", regions.single, MURAMASA_SLASH, swords.swing),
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
    action = slash("custswrd/action", regions.wide_long, CUST_SLASH, swords.swing, swords.blade),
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
    lockout = 1,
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
    lockout = 1,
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
    lockout = 1,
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
    action = slash("ftrsword/action", regions.line, FTR_SLASH, swords.swing, swords.life_blade, 3, true),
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
    action = slash("kngtswrd/action", regions.line, KNGT_SLASH, swords.swing, swords.life_blade, 3, true),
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
    action = slash("heroswrd/action", regions.line, HERO_SLASH, swords.swing, swords.life_blade, 3, true),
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
