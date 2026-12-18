--!strict
local roster = require("@self/roster")
local buster = require("@self/megaman/weapons/buster")
local skills = require("@self/skills")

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

-- All operators share one controller. Only RockMan uses the emotion variants
-- of the base form. Other players wear their own navi sprite and portrait.
local navis: { [string]: NaviDef } = {}
for key, row in roster do
    local n = row.index
    local overlay = overlays[key]
    navis[key] = {
        sprite = asset.sprite(if key == "bass" then "bass-navi" else key),
        element = row.element,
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
            parts = if overlay then { own = wear(overlay) } else nil,
            -- 0800EB40: FireMan and Bass reload the animation, KnightMan keeps his.
            overlay_hooks = if key == "knightman" then { "death" } elseif overlay then { "death", "refresh" } else nil,
            aura_anim = n,
            chip_icons_at = row.icons,
            status_mark = { 8, -row.icons[2] - 5 },
        },
    }
end
return navis
