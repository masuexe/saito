--!strict
-- EXE3's barriers and auras, using data-driven `status.intake.barrier.types` IDs:
--   ID 1: Barrier (10 HP, plain)
--   ID 2: Barr100 (100 HP, plain)
--   ID 3: Barr200 (200 HP, plain)
--   ID 6: Aura (100 threshold, 3000 ticks)
--   ID 7: LifeAura (200 threshold, 3000 ticks)
--   ID 8: FirstBarrier (EXE3 Bug Style positive perk 0x0800763E -> BattleMegaManInit 0x080B048C: plain 100-HP barrier, NOT BubbleWrap!)
--   ID 9: BubbleWrap (distinct EXE3 ID with elec pop + 240-tick regrow)

local barrier_visual = require("../objects/barrier_visual")
local common_controller = require("@exelib/barriers/controller")
local common_visual = require("@exelib/barriers/visual")
local element = require("@exelib/element")
local aura_sprite = asset.sprite("aura")
local barrier_sprite = aura_sprite
local bubble_wrap_sprite = asset.sprite("bubble-wrap")

local barriers = {}

local SPRITE, AURA = barrier_sprite, aura_sprite
local SOUND = asset.sound("barrier")
local BUBBLE_SOUND = asset.sound("fade")
local BUBBLE_POP_SOUND = asset.sound("bubble-pop")
local NO_TIMER = 0xFFFF

local BARRIER_IDS: { [string]: number } = {
    ["barrier/10"] = 1,
    ["barrier/100"] = 2,
    ["barrier/200"] = 3,
    ["barrier/500"] = 4,
    ["barrier/aura"] = 6,
    ["barrier/life-aura"] = 7,
    ["barrier/first"] = 8,
    ["barrier/bubble-wrap"] = 9,
    ["barrier/dark-aura"] = 10,
}

local function barrier(b: Barrier): Barrier
    return new.record("barrier", b)
end

-- ID 1: Barrier (10 HP; A6BE 0x080EDFF4 row 1: 0c-04 anim 4, pal 0, 22t loop, no down anim).
barriers.barrier_10 = barrier {
    id = "barrier/10",
    behavior = "plain",
    hp = 10,
    threshold = 0,
    timer = NO_TIMER,
    look = { sprite = SPRITE, anim = 4, palette = 0, attach_point = 0, hidden_parts = 0, up_steps = 22, down_steps = 0 },
    sound = SOUND,
}

-- ID 2: Barr100 (100 HP; A6BE 0x080EDFF4 row 2: 0c-04 anim 4, pal 1, no down anim).
barriers.barrier_100 = barrier {
    id = "barrier/100",
    behavior = "plain",
    hp = 100,
    threshold = 0,
    timer = NO_TIMER,
    look = { sprite = SPRITE, anim = 4, palette = 1, attach_point = 0, hidden_parts = 0, up_steps = 22, down_steps = 0 },
    sound = SOUND,
}

-- ID 3: Barr200 (200 HP; A6BE 0x080EDFF4 row 3: 0c-04 anim 4, pal 2, no down anim).
barriers.barrier_200 = barrier {
    id = "barrier/200",
    behavior = "plain",
    hp = 200,
    threshold = 0,
    timer = NO_TIMER,
    look = { sprite = SPRITE, anim = 4, palette = 2, attach_point = 0, hidden_parts = 0, up_steps = 22, down_steps = 0 },
    sound = SOUND,
}

-- ID 4: 500Barr PA (500 HP; A6BE 0x080EDFF4 row 4: 0c-04 anim 4, pal 3, no down anim).
barriers.barrier_500 = barrier {
    id = "barrier/500",
    behavior = "plain",
    hp = 500,
    threshold = 0,
    timer = NO_TIMER,
    look = { sprite = SPRITE, anim = 4, palette = 3, attach_point = 0, hidden_parts = 0, up_steps = 22, down_steps = 0 },
    sound = SOUND,
}

-- ID 6: Aura (blocks < 100 damage for 3000 ticks; A6BE 0x080EE054 row 6: 0c-04 anim 0 pal 0, z_ofs -4, hidden_parts 0x03B00000).
barriers.aura = barrier {
    id = "barrier/aura",
    behavior = "plain",
    hp = 1,
    threshold = 100,
    timer = 3000,
    look = { sprite = AURA, anim = 0, palette = 0, attach_point = 0, hidden_parts = 0x03B00000, up_steps = 9, down_steps = 19 },
    sound = SOUND,
}

-- ID 7: LifeAura (blocks < 200 damage for 3000 ticks; A6BE 0x080EE064 row 7: 0c-04 anim 0 pal 1, z_ofs -4, hidden_parts 0x03D00000).
barriers.life_aura = barrier {
    id = "barrier/life-aura",
    behavior = "plain",
    hp = 1,
    threshold = 200,
    timer = 3000,
    look = { sprite = AURA, anim = 0, palette = 1, attach_point = 0, hidden_parts = 0x03D00000, up_steps = 9, down_steps = 19 },
    sound = SOUND,
}

-- ID 8: FirstBarrier (EXE3 Bug Style positive perk 0x0800763E -> A6BE 0x080B048C: plain 100-HP barrier, ID 8, pal 1).
barriers.first_barrier = barrier {
    id = "barrier/first",
    behavior = "plain",
    hp = 100,
    threshold = 0,
    timer = NO_TIMER,
    look = { sprite = SPRITE, anim = 4, palette = 1, attach_point = 0, hidden_parts = 0, up_steps = 22, down_steps = 0 },
    sound = SOUND,
}

-- ID 9: BubbleWrap (1 HP, regrows after 240 ticks, popped by elec; A6BE `0x080EE044`: `08-02` anim 1/2, hidden_parts 0x03B00000).
barriers.bubble_wrap = barrier {
    id = "barrier/bubble-wrap",
    behavior = "bubble",
    hp = 1,
    threshold = 0,
    timer = NO_TIMER,
    weak = "elec",
    look = { sprite = bubble_wrap_sprite, anim = 8, palette = 0, attach_point = 0, hidden_parts = 0, up_steps = 40, down_steps = 6 },
    sound = BUBBLE_SOUND,
    down_sound = BUBBLE_POP_SOUND,
}

-- ID 10: DarkAura (blocks < 300 damage for 3000 ticks; A6BE/A3XE 0x080EE074 row 8: 0c-04 anim 0 pal 2, z_ofs -4, hidden_parts 0x03E00000).
barriers.dark_aura = barrier {
    id = "barrier/dark-aura",
    behavior = "plain",
    hp = 1,
    threshold = 300,
    timer = 3000,
    look = { sprite = AURA, anim = 0, palette = 2, attach_point = 0, hidden_parts = 0x03E00000, up_steps = 9, down_steps = 19 },
    sound = SOUND,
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
        if old.state.barrier.look.down_steps == 0 then
            common_visual.finish(old)
        end
    end
    barrier_visual.spawn(navi, b)
end

-- Non-dimming instant barrier/aura raise (A6BE Family 3, 0x080B117C).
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
