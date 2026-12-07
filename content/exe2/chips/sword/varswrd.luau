--!strict
-- EXE2 VarSwrd command-input helper (Chip 121, AE2E `ChipAct51` `0x08088C5C`, table `0x08088CE8`):
--   Exact 5 sequences in EXE2 (Side-1 mirrors Left `0x20` <-> Right `0x10`; NO Elemental SonicBoom in EXE2):
--   1. LongSwrd:   Down, Down+Fwd, Fwd
--   2. HeroSwrd:   Back, Down+Back, Down, Down+Fwd, Fwd (3x1 line, bypasses Normal-Style gate!)
--   3. WideSwrd:   Up, Fwd, Down
--   4. LifeSwrd:   Down, Back, Up, Fwd, Down (2x3 `0c-2a` pal 0, SFX 0xD6 `big-sword-swing`)
--   5. SonicBoom:  Back, A+B, Fwd, A+B -> 3 Null SonicBoom waves (`hit_mod = 3` on all 3)!

local anims = require("../../lib/anims")
local attachment = require("../../objects/attachment")
local collision = require("../../rules/collision")
local sonic_boom = require("../../objects/sonic_boom")
local regions = require("@exelib/regions")
local swords = require("../../lib/swords")

local varswrd = {}

local CMD_CHIME_SOUND = asset.sound("custom-ok") -- AE2E `0x08088D7A`: SFX `0x6D`
local SWORD_HIT = { hits = collision.hits_navis, is = collision.slash }
local BIG_SLASH_FX = new.effect { sprite = asset.sprite("lifeswrd-slash"), anim = 0, palette = 0, steps = 15 }
local LINE_SLASH_FX = new.effect { sprite = asset.sprite("dash"), anim = 3, palette = 2, steps = 15 }

type BoomState = { timer: number, thrown: number, stage: number }

local function make_sonic_action(id: string, count: number, elements: { number }, all_flash: boolean): Action
    return new.action {
        id = id,
        state = { timer = "u16", thrown = "u8", stage = "u8" },
        update = function(me: Object, s: BoomState)
            if me.step_init == 0 then
                me:open_counter_window()
                me:set_animation(anims.SWORD_SWING)
                attachment.attach(me, swords.blade, "related", 0)
                battle.play_sound(swords.swing)
                me:set_status("using_action", true)
                s.timer = 0
                s.thrown = 0
                s.stage = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.stage == 0 then
                if s.timer == 8 then
                    s.thrown += 1
                    local elem = elements[s.thrown] or 0
                    local dmg = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                    local x = me.panel_x + me.facing
                    if field.valid(x, me.panel_y) then
                        local hm = if all_flash or s.thrown == count then 3 else 1
                        sonic_boom.throw(me, x, me.panel_y, elem, dmg, {
                            hit_mod = hm,
                            pierces = false,
                        })
                    end
                elseif s.timer >= 22 then
                    if s.thrown < count then
                        s.timer = 0
                        me.related1 = nil
                        me:set_animation(anims.SWORD_SWING)
                        attachment.attach(me, swords.blade, "related", 0)
                        battle.play_sound(swords.swing)
                    else
                        s.stage = 1
                        s.timer = 0
                        me.related1 = nil
                        me:set_animation(anims.SWORD_RECOVER)
                    end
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
end

local ftrsword_pick: Chip = {
    id = "varswrd/ftrsword",
    action = swords.slash {
        id = "varswrd/ftrsword-action",
        blade = swords.life_blade,
        hit = { region = regions.line, collision = SWORD_HIT, hit_mod = 3 },
        effect = LINE_SLASH_FX,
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
        effect = BIG_SLASH_FX,
        sound = swords.big_swing,
    },
    damage = 160,
    element = "null",
    family = "sword",
}

local sonicbom_pick: Chip = {
    id = "varswrd/sonicbom",
    action = make_sonic_action("varswrd/sonicbom-action", 3, { 0, 0, 0 }, true),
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

local SEQUENCES: { [number]: { { number } } } = {
    [0] = {
        { 0x81, 0x91, 0x11, 0 },
        { 0x21, 0xA1, 0x81, 0x91, 0x11, 0 },
        { 0x41, 0x11, 0x81, 0 },
        { 0x81, 0x21, 0x41, 0x11, 0x81, 0 },
        { 0x21, 0x03, 0x11, 0x03, 0 },
    },
    [1] = {
        { 0x81, 0xA1, 0x21, 0 },
        { 0x11, 0x91, 0x81, 0xA1, 0x21, 0 },
        { 0x41, 0x21, 0x81, 0 },
        { 0x81, 0x11, 0x41, 0x21, 0x81, 0 },
        { 0x11, 0x03, 0x21, 0x03, 0 },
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
    local picks: { Chip } = { longswrd, ftrsword_pick, wideswrd, lifeswrd_pick, sonicbom_pick }
    return new.action {
        id = "varswrd/action",
        state = { side = "u8", progress = "u8[5]" },
        args = { sword = sword, picks = picks },
        update = function(me: Object, s: VarSwrdState)
            if me.step == 0 then
                me.attack_count = 0x30
                -- Index by `me.flip` (matching `exe6/lib/swords/vari.luau`): in `saito`, `PlayerTick` is
                -- console-relative (`Right` = forward on both Side 0 and Side 1 when `me.flip == 0`),
                -- while `me.flip == 1` mirrors Left (`0x20`) <-> Right (`0x10`).
                s.side = me.flip
                for i = 1, 5 do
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

return varswrd
