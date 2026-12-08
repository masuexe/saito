--!strict
-- EXE3's 11 panel types (compat/panels.toml, A6BE IWRAM 0x03006E84):
-- missing (0), broken (1), normal (2), cracked (3), poison (4), metal (5),
-- grass (6), ice (7), lava (8), holy (9), sand (10).

local panel_types = require("@exelib/panel_types")
local rising_bubble = require("../objects/rising_bubble")
local sparks = require("../lib/sparks")
local panels = require("@exelib/panels")

local ARRIVE_SOUND = asset.sound("arrive")

local BURN = panel_types.burn {
    damage = 50,
    spared_by = { "invisible", "flashing" },
    mood = 0,
    players_while_dimmed = false,
    spark = sparks.fire,
}

-- A6BE 0x080AD62C..0x080AD638: SimpleFx row 1 (`14-02` `small-puff`, anim 1, 16t) with `r4 = 0x0401` (palette 4, sand dust).
local SAND_PUFF = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 4, steps = 16 }

local function has_shadow_shoes(side: number): boolean
    local ok, val = pcall(function(): boolean
        return battle.navi(side).shadow_shoes == true
    end)
    return ok and val == true
end

-- A6BE 0x080AD5FC..0x080AD60C: FloatShoes (`obj+0x2E & 0x10`), Invulnerable (`obj+0x2E & 0x80`),
-- or floating collision self-bit (`coll+0x34 & 0x00200000`, set by both FlotShoe and ShdwShoe).
local function sand_immune(me: Object): boolean
    if me:status("float_shoe") or me:status("invulnerable") then
        return true
    end
    local side = me.alliance
    return side <= 1 and battle.player(side) == me and has_shadow_shoes(side)
end

-- A6BE 0x080AD5D8..0x080AD63C (`BattleMegaMan_CheckPushSlide`):
-- Landing on Sand holds a grounded Navi for 14 ticks (`IMMOBILIZED`, `obj+0x32 = 0x0E`) with
-- `SimpleFx 0x0401`, skipped while dimmed, already statused (`0x1C08`), or immune.
local function sand_hold(me: Object)
    if battle.dimmed() or sand_immune(me) then
        return
    end
    local side = me.alliance
    if side > 1 or battle.player(side) ~= me then
        return
    end
    if
        me:status("paralyzed")
        or me:status("frozen")
        or me:status("bubbled")
        or me:status("confused")
        or me:status("immobilized")
    then
        return
    end
    me:set_status_timer("immobilize", 14)
    me:set_status("immobilized", true)
    battle.effect(me.pos, SAND_PUFF)
end

local function sand_move_end(me: Object)
    if me:status("drag") or me:status("moving") then
        return
    end
    sand_hold(me)
end

-- A6BE 0x080B084E..0x080B0854 -> 0x080AD5D8 (player slide) and 0x080AFF5C (ObstacleSlideFullRow):
-- Obstacles slide across Sand without stopping; a non-immune player slide (Ice/Wind) stops on Sand
-- and takes the 14-tick Sand hold.
local function sand_slide(me: Object, how: SlideHow): SlideAnswer?
    if how ~= "slide" or sand_immune(me) then
        return nil
    end
    sand_hold(me)
    return "stop"
end

-- A6BE 0x080B0CBC..0x080B0CEE (`BattleMegaMan_ApplyPoisonTrail`):
-- `Geddon3_SetPoisonPanel` (`0x0800B73C`) returns 1 for any solid panel (including already-Poison),
-- playing SFX `0xB6` (`arrive`) and spawning purple `Effect_RisingPuff` (`14-02` anim 1, palette 1, +2 px/t).
local function poison_trail(x: number, y: number)
    battle.play_sound(ARRIVE_SOUND)
    local cx, cy = field.center(x, y)
    rising_bubble.spawn(Vec3.new(cx, cy, 0), 1)
end

return {
    types = {
        missing = { flags = 0x00018000 },
        broken = { flags = 0x00014000 },
        normal = { flags = 0x00010010 },
        cracked = { flags = 0x00010050 },
        poison = { flags = 0x00010110, stand = panel_types.poison, trail = poison_trail },
        metal = { flags = 0x00030010, unbreakable = true },
        grass = { flags = 0x00010410, doubles = "fire", stand = panel_types.grass(nil), cleared_by = "fire" },
        ice = {
            flags = 0x00010810,
            doubles = "elec",
            move_end = panel_types.ice_slides,
            slide = panel_types.ice,
        },
        lava = { flags = 0x00011010, burn = BURN, cleared_by = "aqua" },
        holy = { flags = 0x00012010, damage_shift = 1 },
        sand = {
            flags = 0x00010210,
            move_end = sand_move_end,
            slide = sand_slide,
        },
    },
    numbers = {
        "missing",
        "broken",
        "normal",
        "cracked",
        "poison",
        "metal",
        "grass",
        "ice",
        "lava",
        "holy",
        "sand",
    },
    roles = { missing = "missing", broken = "broken", cracked = "cracked", normal = "normal" },
    start_visible = {
        { true, true, true, true, true, true, true, true },
        { true, true, true, true, true, true, true, true },
        { true, true, true, true, true, true, true, true },
        { true, true, true, true, true, true, true, true },
        { true, true, true, true, true, true, true, true },
    },
    front_edges = {
        { false, false, false, false, false, false, false, false },
        { false, false, false, false, false, false, false, false },
        { false, false, false, false, false, false, false, false },
        { false, true, true, true, true, true, true, false },
        { false, false, false, false, false, false, false, false },
    },
    step = {
        grounded = {
            { require = 0x00000010, forbid = 0x3b8800a0 },
            { require = 0x00000030, forbid = 0x37880080 },
        },
        floor_free = {
            { require = 0x00000000, forbid = 0x3b8800a0 },
            { require = 0x00000020, forbid = 0x37880080 },
        },
    },
    dash_step = {
        grounded = {
            { require = 0x00000010, forbid = 0x3f8800a0 },
            { require = 0x00000030, forbid = 0x3f880080 },
        },
        floor_free = {
            { require = 0x00000000, forbid = 0x3f8800a0 },
            { require = 0x00000020, forbid = 0x3f880080 },
        },
    },
    any_side_step = {
        grounded = {
            { require = 0x00000010, forbid = 0x07800000 },
            { require = 0x00000010, forbid = 0x0B800000 },
        },
        floor_free = {
            { require = 0x00000000, forbid = 0x07800000 },
            { require = 0x00000000, forbid = 0x0B800000 },
        },
    },
    mend = { normal = 600, battle_mode_1 = 600 },
    reservations = "unmarked",
    type_mask = 0x00023F5F,
    occupied_mask = panels.OCCUPIED,
    drawn = "own_tables",
}
