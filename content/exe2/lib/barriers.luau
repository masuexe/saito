--!strict
-- EXE2's 10 Barriers & Auras (`col+0x06`, AE2E `0x080834FE`, `0x080880F0`, table `0x080BD64C`, `Effect2A` `0x080BD72C`):
--   0x04 : Barrier   (`0c-04`, pal 0, 1-hit full absorb, SFX `0xCE`)
--   0x08 : BblWrap   (`0c-1c`, pal 0, 1-hit, regrows after 180f, shattered permanently by Elec, SFX `0xAB` / `0xAD`)
--   0x0C : LeafShld  (`0c-1d`, pal 0, 1-hit, heals owner by absorbed hit amount, SFX `0xCE`)
--   0x10 : AquaAura  (`0c-1a`, pal 2, `hidden_parts = 0x01F00000` `"10"`,  threshold 10,  weak = "elec")
--   0x14 : FireAura  (`0c-1a`, pal 1, `hidden_parts = 0x02F00000` `"40"`,  threshold 40,  weak = "aqua")
--   0x18 : WoodAura  (`0c-1a`, pal 4, `hidden_parts = 0x03700000` `"80"`,  threshold 80,  weak = "fire")
--   0x1C : ElecAura  (`0c-1a`, pal 3, `hidden_parts = 0x03B00000` `"100"`, threshold 100, weak = "wood")
--   0x20 : LifeAur1  (`0c-1a`, pal 0, `hidden_parts = 0x03B00000` `"100"`, threshold 100)
--   0x24 : LifeAur2  (`0c-1a`, pal 0, `hidden_parts = 0x03D00000` `"150"`, threshold 150)
--   0x28 : LifeAur3  (`0c-1a`, pal 0, `hidden_parts = 0x03E00000` `"200"`, threshold 200)
-- All 10 have infinite duration (`timer = 0xFFFF`) and are NEVER stripped by Wind/Fan/Tornado/Twister.

local barrier_visual = require("../objects/barrier_visual")
local common_controller = require("@exelib/barriers/controller")
local common_visual = require("@exelib/barriers/visual")
local element = require("@exelib/element")

local barriers = {}

local BARRIER_SPRITE = asset.sprite("barrier")
local BBLWRAP_SPRITE = asset.sprite("bblwrap")
local LEAFSHLD_SPRITE = asset.sprite("leafshld")
local AURA_SPRITE = asset.sprite("barrier-aura")

local BARRIER_UP_SOUND = asset.sound("barrier-up") -- AE2E 0xCE
local BUBBLE_WRAP_SOUND = asset.sound("bubble-wrap") -- AE2E 0xAB
local BUBBLE_POP_SOUND = asset.sound("bubble-pop") -- AE2E 0xAD
local NO_TIMER = 0xFFFF

local BARRIER_IDS: { [string]: number } = {
    barrier = 0x04,
    bblwrap = 0x08,
    leafshld = 0x0C,
    aquaaura = 0x10,
    fireaura = 0x14,
    woodaura = 0x18,
    elecaura = 0x1C,
    lifeaur1 = 0x20,
    lifeaur2 = 0x24,
    lifeaur3 = 0x28,
}

local function make_shield_look(sprite: SpriteAsset, up_steps: number, down_steps: number)
    return {
        sprite = sprite,
        anim = 0,
        palette = 0,
        attach_point = 0,
        hidden_parts = 0,
        up_steps = up_steps,
        down_steps = down_steps,
    }
end

local function make_aura_look(palette: number, hidden_parts: number)
    return {
        sprite = AURA_SPRITE,
        anim = 0,
        palette = palette,
        attach_point = 0,
        hidden_parts = hidden_parts,
        up_steps = 9,
        down_steps = 19,
    }
end

local function barrier(b: Barrier): Barrier
    return new.record("barrier", b)
end

-- 0x04: Barrier (Chip 112 & Shield/HubStyle FirstBarrier; absorbs 100% of any single hit).
barriers.barrier = barrier {
    id = "barrier",
    behavior = "plain",
    hp = 1,
    threshold = 0,
    timer = NO_TIMER,
    look = make_shield_look(BARRIER_SPRITE, 22, 0),
    sound = BARRIER_UP_SOUND,
}

-- 0x08: BblWrap (Chip 163; 1-hit, regrows after 180f, permanently broken & pierced by Elec).
barriers.bblwrap = barrier {
    id = "bblwrap",
    behavior = "bubble",
    hp = 1,
    threshold = 0,
    timer = NO_TIMER,
    weak = "elec",
    look = make_shield_look(BBLWRAP_SPRITE, 46, 6),
    sound = BUBBLE_WRAP_SOUND,
    down_sound = BUBBLE_POP_SOUND,
}

-- 0x0C: LeafShld (Chip 164; 1-hit, heals owner by absorbed damage via `heals_owner = true`).
barriers.leafshld = barrier {
    id = "leafshld",
    behavior = "plain",
    hp = 1,
    threshold = 0,
    timer = NO_TIMER,
    look = make_shield_look(LEAFSHLD_SPRITE, 30, 0),
    sound = BARRIER_UP_SOUND,
}

-- 0x10: AquaAura (Chip 165; threshold 10, weak to Elec).
barriers.aquaaura = barrier {
    id = "aquaaura",
    behavior = "plain",
    hp = 1,
    threshold = 10,
    timer = NO_TIMER,
    weak = "elec",
    look = make_aura_look(2, 0x01F00000),
    sound = BARRIER_UP_SOUND,
}

-- 0x14: FireAura (Chip 166; threshold 40, weak to Aqua).
barriers.fireaura = barrier {
    id = "fireaura",
    behavior = "plain",
    hp = 1,
    threshold = 40,
    timer = NO_TIMER,
    weak = "aqua",
    look = make_aura_look(1, 0x02F00000),
    sound = BARRIER_UP_SOUND,
}

-- 0x18: WoodAura (Chip 167; threshold 80, weak to Fire/Heat).
barriers.woodaura = barrier {
    id = "woodaura",
    behavior = "plain",
    hp = 1,
    threshold = 80,
    timer = NO_TIMER,
    weak = "fire",
    look = make_aura_look(4, 0x03700000),
    sound = BARRIER_UP_SOUND,
}

-- 0x1C: ElecAura (Chip 168; threshold 100, weak to Wood).
barriers.elecaura = barrier {
    id = "elecaura",
    behavior = "plain",
    hp = 1,
    threshold = 100,
    timer = NO_TIMER,
    weak = "wood",
    look = make_aura_look(3, 0x03B00000),
    sound = BARRIER_UP_SOUND,
}

-- 0x20: LifeAur1 (Chip 169; threshold 100, no elemental weakness).
barriers.lifeaur1 = barrier {
    id = "lifeaur1",
    behavior = "plain",
    hp = 1,
    threshold = 100,
    timer = NO_TIMER,
    look = make_aura_look(0, 0x03B00000),
    sound = BARRIER_UP_SOUND,
}

-- 0x24: LifeAur2 (Chip 170; threshold 150, no elemental weakness).
barriers.lifeaur2 = barrier {
    id = "lifeaur2",
    behavior = "plain",
    hp = 1,
    threshold = 150,
    timer = NO_TIMER,
    look = make_aura_look(0, 0x03D00000),
    sound = BARRIER_UP_SOUND,
}

-- 0x28: LifeAur3 (Chip 171 & LifeAura3 PA; threshold 200, no elemental weakness).
barriers.lifeaur3 = barrier {
    id = "lifeaur3",
    behavior = "plain",
    hp = 1,
    threshold = 200,
    timer = NO_TIMER,
    look = make_aura_look(0, 0x03E00000),
    sound = BARRIER_UP_SOUND,
}

function barriers.raise(navi: Object, b: Barrier, keep_old: boolean?)
    navi:raise_barrier {
        id = if b.id then BARRIER_IDS[b.id] else nil,
        behavior = b.behavior,
        hp = b.hp,
        threshold = b.threshold,
        timer = b.timer,
        weak_element = if b.weak then element.byte(b.weak) else 0,
    }
    local old = navi.barrier_visual
    if old and not keep_old then
        common_visual.finish(old)
    end
    barrier_visual.spawn(navi, b)
end

function barriers.action(id: string, b: Barrier): Action
    return new.action {
        id = id,
        update = function(me: Object)
            barriers.raise(me, b)
            me:exit_attack()
        end,
    }
end

barriers.controller = common_controller.make {
    id = "barriers/controller",
    raise = function(navi: Object, b: Barrier)
        barriers.raise(navi, b)
    end,
}

return barriers
