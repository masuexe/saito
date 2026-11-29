--!strict
-- EXE3 VarSwrd helper (ROM-verified against A6BE Fam 32 `0x080B2D24`, AttackObj `0x31` `0x080DBD9C`):
--   - All 6 ROM command sequences (`progress = "u8[6]"`), indexed by `me.alliance` (fixes PVP Side-1 reversal!):
--     1. LongSword:  Down, Down+Fwd, Fwd
--     2. FighterSwd: Back, Down+Back, Down, Down+Fwd, Fwd
--     3. WideSword:  Up, Fwd, Down
--     4. LifeSword:  Down, Back, Up, Fwd, Down (SFX 0xD6)
--     5. SonicBoom:  Back, A+B, Fwd, A+B -> 3 Null waves (`hit_mod = 3` on EVERY wave, non-piercing!)
--     6. ElemSonic:  A+B, A, A+B, Back, Down, Up -> 4 Elemental waves Fire->Aqua->Elec->Wood (`hit_mod = 1,1,1,3`,
--                    elemental palettes `[0, 5, 6, 7, 8]`, non-piercing!)
--   - Success chime SFX: `0x117` (`cmd-chime`).

local anims = require("../../lib/anims")
local attachment = require("../../objects/attachment")
local collision = require("../../rules/collision")
local regions = require("@exelib/regions")
local sonic_boom = require("@exelib/swords/sonic_boom")
local sparks = require("../../lib/sparks")
local swords = require("../../lib/swords")

local varswrd = {}

local SLASH_SPRITE = asset.sprite("sword-slash")
local BIG_SLASH_SPRITE = asset.sprite("big-slash")
local CMD_CHIME_SOUND = asset.sound("cmd-chime") -- A6BE 0x080B2E6A = 0x117

local SWORD_HIT = { hits = collision.hits_navis, is = collision.slash }
local BIG_SLASH = new.effect { sprite = BIG_SLASH_SPRITE, anim = 0, palette = 0, steps = 15 }
local LINE_SLASH = new.effect { sprite = SLASH_SPRITE, anim = 3, palette = 0, steps = 15 }

-- ROM `0x080DBE58` elemental palettes for `0c-0c` (Null=0, Fire=5, Aqua=6, Elec=7, Wood=8);
-- AttackObj `0x31` (`0x080DBE7C`) destroys on first hit (`pierces = false`).
local BOOM_KIND = sonic_boom.make_kind("varswrd/sonic-boom", {
    sprite = SLASH_SPRITE,
    z = 0x10_0000,
    piercing_palette = 0,
    element_mask = 0x7,
    palettes = { [0] = 0, [1] = 5, [2] = 6, [3] = 7, [4] = 8 },
    is = collision.slash,
    hits = collision.hits_navis,
})

type BoomState = { timer: number, thrown: number }

local function make_sonic_action(id: string, count: number, elements: { number }, all_flash: boolean): Action
    return new.action {
        id = id,
        state = { timer = "u16", thrown = "u8" },
        update = function(me: Object, s: BoomState)
            if me.step_init == 0 then
                me:set_animation(anims.SWORD_SWING)
                attachment.attach(me, swords.blade, "related", 0)
                me:set_status("using_action", true)
                s.timer = 0
                s.thrown = 0
                me.step_init = 4
            end
            if s.timer % 12 == 4 and s.thrown < count then
                s.thrown += 1
                me:set_animation(anims.SWORD_SWING)
                local elem = elements[s.thrown] or 0
                local dmg = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                battle.play_sound(swords.swing)
                local x = me.panel_x + me.facing
                if field.valid(x, me.panel_y) then
                    sonic_boom.throw(BOOM_KIND, me, x, me.panel_y, elem, dmg, {
                        hit_mod = if all_flash or s.thrown == count then 3 else 1,
                        pierces = false,
                    })
                end
            end
            s.timer += 1
            if s.timer >= count * 12 + 12 then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

-- Sub-chips used internally by VarSwrd's 6 command inputs (not in library).
local ftrsword_pick: Chip = {
    id = "varswrd/ftrsword",
    action = swords.slash {
        id = "varswrd/ftrsword-action",
        blade = swords.blade,
        hit = { region = regions.line, collision = SWORD_HIT, hit_mod = 3 },
        effect = LINE_SLASH,
        sound = swords.swing,
    },
    damage = 160,
    element = "null",
    family = "sword",
}

local lifeswrd_pick: Chip = {
    id = "varswrd/lifeswrd",
    action = swords.slash {
        id = "varswrd/lifeswrd-action",
        blade = swords.blade,
        hit = { region = regions.wide_long, collision = SWORD_HIT, hit_mod = 3 },
        effect = BIG_SLASH,
        sound = swords.big_swing,
    },
    damage = 160,
    element = "null",
    family = "sword",
}

-- ROM 0x080B2ED8: SonicBoom fires 3 Null waves, ALL with hit_mod = 3!
local sonicbom_pick: Chip = {
    id = "varswrd/sonicbom",
    action = make_sonic_action("varswrd/sonicbom-action", 3, { 0, 0, 0 }, true),
    damage = 160,
    element = "null",
    family = "sword",
}

-- ROM 0x080B2F04: ElemSonic fires 4 waves Fire->Aqua->Elec->Wood (`hit_mod = 1,1,1,3`).
local elemsonic_pick: Chip = {
    id = "varswrd/elemsonic",
    action = make_sonic_action("varswrd/elemsonic-action", 4, { 1, 2, 3, 4 }, false),
    damage = 160,
    element = "null",
    family = "sword",
}

local KEYS: { { key: Key, bit: number } } = {
    { key = "a", bit = 0x001 },
    { key = "b", bit = 0x002 },
    { key = "select", bit = 0x004 },
    { key = "start", bit = 0x008 },
    { key = "right", bit = 0x010 },
    { key = "left", bit = 0x020 },
    { key = "up", bit = 0x040 },
    { key = "down", bit = 0x080 },
    { key = "r", bit = 0x100 },
    { key = "l", bit = 0x200 },
}

local function held_word(me: Object): number
    local w = 0
    for _, k in KEYS do
        if me:held(k.key) then
            w += k.bit
        end
    end
    return w
end

-- Joypad bits: A=0x001, B=0x002, Right=0x010, Left=0x020, Up=0x040, Down=0x080.
local SEQUENCES: { [number]: { { number } } } = {
    -- Side 0 (facing right: forward = Right 0x10, back = Left 0x20)
    [0] = {
        { 0x81, 0x91, 0x11, 0 },                   -- [1] LongSwrd:   Down, Down+Right, Right
        { 0x21, 0xA1, 0x81, 0x91, 0x11, 0 },       -- [2] FighterSwd: Left, Down+Left, Down, Down+Right, Right
        { 0x41, 0x11, 0x81, 0 },                   -- [3] WideSwrd:   Up, Right, Down
        { 0x81, 0x21, 0x41, 0x11, 0x81, 0 },       -- [4] LifeSwrd:   Down, Left, Up, Right, Down
        { 0x21, 0x03, 0x11, 0x03, 0 },             -- [5] SonicBoom:  Left, A+B, Right, A+B
        { 0x03, 0x01, 0x03, 0x21, 0x81, 0x41, 0 }, -- [6] ElemSonic:  A+B, A, A+B, Left, Down, Up
    },
    -- Side 1 (facing left: forward = Left 0x20, back = Right 0x10)
    [1] = {
        { 0x81, 0xA1, 0x21, 0 },                   -- [1] LongSwrd:   Down, Down+Left, Left
        { 0x11, 0x91, 0x81, 0xA1, 0x21, 0 },       -- [2] FighterSwd: Right, Down+Right, Down, Down+Left, Left
        { 0x41, 0x21, 0x81, 0 },                   -- [3] WideSwrd:   Up, Left, Down
        { 0x81, 0x11, 0x41, 0x21, 0x81, 0 },       -- [4] LifeSwrd:   Down, Right, Up, Left, Down
        { 0x11, 0x03, 0x21, 0x03, 0 },             -- [5] SonicBoom:  Right, A+B, Left, A+B
        { 0x03, 0x01, 0x03, 0x11, 0x81, 0x41, 0 }, -- [6] ElemSonic:  A+B, A, A+B, Right, Down, Up
    },
}

type VarSwrdState = {
    side: number,
    progress: { number },
}

local function become(me: Object, chip: Chip)
    local a = chip.action
    if a == nil then
        error("VarSwrd pick has no action")
    end
    me:set_attack(a, 0)
end

function varswrd.make_action(sword: Chip, wideswrd: Chip, longswrd: Chip): Action
    local picks: { Chip } = { longswrd, ftrsword_pick, wideswrd, lifeswrd_pick, sonicbom_pick, elemsonic_pick }
    return new.action {
        id = "varswrd/action",
        state = { side = "u8", progress = "u8[6]" },
        args = { sword = sword, picks = picks },
        update = function(me: Object, s: VarSwrdState)
            if me.step == 0 then
                me.attack_count = 0x30 -- 48 ticks
                -- ROM 0x080B2D5A: selects sequence table by `me.alliance` (fixes PVP Side-1 reversal!).
                s.side = me.alliance
                for i = 1, 6 do
                    s.progress[i] = 0
                end
                me.marker = 0
                me.step = 4
                me.step_init = 0
            end
            local left = me.attack_count - 1
            me.attack_count = left
            if left == 0 then
                return become(me, sword)
            end
            local held = held_word(me)
            if not bit32.btest(held, 0x001) then
                return become(me, sword)
            end
            local seqs = SEQUENCES[s.side] or SEQUENCES[0]
            for i = #seqs, 1, -1 do
                local at = s.progress[i]
                local want = seqs[i][at + 1]
                if want == 0 then
                    battle.play_sound(CMD_CHIME_SOUND)
                    return become(me, picks[i])
                end
                if held == want then
                    s.progress[i] = at + 1
                end
            end
        end,
    }
end

varswrd.sonicbom_pick = sonicbom_pick
varswrd.elemsonic_pick = elemsonic_pick
varswrd.sparks = sparks

return varswrd
