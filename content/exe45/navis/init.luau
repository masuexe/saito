--!strict
local roster = require("@self/roster")
local buster = require("@self/megaman/weapons/buster")
local skills = require("@self/skills")
local junk = require("@self/junk")
local cloud = require("@self/cloud")
local idle = require("./objects/idle_layers")

-- BR4J 0800E938: these three navis wear actor 57 on top of their body.
-- The chip summon of Bass instead uses a second animation bank on 08-19.
local overlays: { [string]: SpriteAsset } = {
    fireman = asset.sprite("fireman-flame"),
    knightman = asset.sprite("knightman-ball"),
    bass = asset.sprite("bass-cape"),
}

local function wear(sprite: SpriteAsset)
    return function(owner: Object)
        owner.related2 = battle.form_overlay(owner, { sprite = sprite, stepping = "normal", owner_palette = true })
    end
end

-- 0800E938 also sets up actor 5C and MetalMan's follow effect 31.
local extras: { [string]: (Object) -> () } = {
    numberman = function(owner: Object)
        owner.related2 = idle.numberman.spawn(owner)
    end,
    aquaman = function(owner: Object)
        owner.related2 = idle.aquaman.spawn(owner)
    end,
    windman = function(owner: Object)
        local head = idle.windman.spawn(owner)
        owner.related2 = head
        if head then
            owner.second_overlay = idle.rotors.spawn(owner)
        end
    end,
    metalman = function(owner: Object)
        local p = owner.pos
        local jet = idle.metalman.spawn(owner, Vec3.new(p.x, p.y - 0x10000, p.z), owner.alliance)
        if jet then
            jet.run_while_paused = true
        end
        owner.related2 = jet
    end,
}

-- BR4J Effect 6 status visual offsets (0x080AB394), signed (forward, height) by NaviStats +0x23.
local status_marks: { [number]: { number } } = {
    [0] = { 8, 50 }, { 0, 56 }, { 0, 48 }, { -4, 74 }, { 8, 56 }, { 0, 64 },
    { 0, 56 }, { 4, 48 }, { 0, 56 }, { 0, 64 }, { 8, 48 }, { 0, 40 },
    { 0, 72 }, { 0, 0 }, { 0, 0 }, { 0, 64 }, { 0, 84 }, { 0, 75 },
    { 0, 64 }, { 4, 41 }, { 0, 72 }, { 0, 64 }, { 10, 64 },
}

-- All operators share one controller. Only RockMan uses the emotion variants
-- of the base form. Other players wear their own navi sprite and portrait.
local navis: { [string]: NaviDef } = {}
for key, row in roster do
    local n = row.index
    local overlay = overlays[key]
    local equip = if overlay then wear(overlay) else extras[key]
    navis[key] = {
        sprite = asset.sprite(if key == "bass" then "bass-navi" else key),
        element = row.element,
        post_init = if key == "thunderman" then cloud.spawn elseif key == "junkman" then junk.init else nil,
        forms = if n == 0 then {} else nil,
        buster_bonus = 0,
        move_lag = { 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4 },
        banners = { win = asset.banner(key .. "-win"), lose = asset.banner(key .. "-deleted") },
        run_message = { portrait = asset.sprite(key .. "-portrait") },
        weapons = { buster = buster.weapon, charge_shot = skills.weapon(row.charge.move) },
        mugshot = asset.mugshot(key),
        fresh = { hp = row.limit, mega_level = 5, giga_level = 1 },
        identity = new.identity {
            class = "player",
            version = 0,
            actor_type = "player",
            ai_index = n,
            parts = if equip then { own = equip } else nil,
            -- 0800EB40: FireMan and Bass reload the animation, KnightMan keeps his.
            overlay_hooks = if key == "knightman" then { "death", "lets_go" } elseif overlay then { "death", "refresh" } elseif equip then { "death" } else nil,
            aura_anim = n,
            chip_icons_at = row.icons,
            status_mark = status_marks[n],
        },
    }
end
return navis
