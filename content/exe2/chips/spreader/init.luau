--!strict
-- EXE2 Spreader family (compat/chips.toml IDs 4..15):
--   ShotGun, V-Gun, CrossGun (4 diagonals!), Spreader,
--   Bubbler, Bub-V, BubCross, BubSprd,
--   HeatShot, Heat-V, HeatCros, HeatSprd.

local anims = require("../lib/anims")
local bullet = require("../objects/bullet")
local collision = require("../rules/collision")
local regions = require("@exelib/regions")

local FIRE_SOUND = asset.sound("spreader")
local AQUA_BURST_SOUND = asset.sound("bubble")
local HEAT_BURST_SOUND = asset.sound("hit-bomb")

local MUZZLE_FLASH = new.effect { sprite = asset.sprite("spreader-shot"), anim = 0, palette = 0, steps = 7 }
local NULL_BURST_FX = new.effect { sprite = asset.sprite("spreader-burst"), anim = 0, palette = 0, steps = 12 }
local AQUA_BURST_FX = new.effect { sprite = asset.sprite("bubble-status"), anim = 0, palette = 0, steps = 16 }
local HEAT_BURST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 20 }

type ProberState = { variant: BulletVariant }

local PROBER_KIND = new.kind {
    id = "spreader/prober",
    pool = "attack",
    state = { variant = "record:bullet-variant" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = false
            me:set_coordinates_from_panel()
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.nothing, collision.hits_navis, 0)
            me.collision:set_hit_effect(nil)
            me.collision:set_region(regions.single)
            me.collision:present()
            me.phase_init = 0
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: ProberState
            if me.phase_init == 0 then
                if c.hit_flags ~= 0 then
                    local v = s.variant
                    me:setup_collision(collision.attack, collision.hits_navis, v.hit_mod)
                    c:set_hit_effect(nil)
                    c:set_region(v.region)
                    if v.effect then
                        battle.region_effects(me.panel_x, me.panel_y, v.region, me.alliance, v.effect, me.pos.z)
                    end
                    if v.sound then
                        battle.play_sound(v.sound)
                    end
                    me.phase_init = 4
                    c:present()
                    return
                end
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) then
                    c:set_region(nil)
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x = nx
                c.panel_x = nx
                me:set_coordinates_from_panel()
                c:present()
            else
                c:set_region(nil)
                me:set_lifecycle("destroy")
            end
        else
            me:destroy()
        end
    end,
}

type SpreaderState = { phase: number, timer: number }

local function make_spreader_action(id: string, shot: BulletVariant): Action
    return new.action {
        id = id,
        state = { phase = "u8", timer = "u16" },
        update = function(me: Object, s: SpreaderState)
            if me.step_init == 0 then
                me:set_animation(anims.buster_shoot(me))
                me:open_counter_window()
                me:set_status("using_action", true)
                s.phase = 0
                s.timer = 0
                me.step_init = 4
                return
            end
            if s.phase == 0 then
                if me.sprite.steps >= 3 then
                    battle.play_sound(FIRE_SOUND)
                    local pos = me.pos
                    battle.effect(pos, MUZZLE_FLASH, me.alliance)
                    local tx = me.panel_x + me.facing
                    if field.valid(tx, me.panel_y) then
                        local b = battle.spawn(PROBER_KIND)
                        if b then
                            b.alliance, b.flip = me.alliance, me.flip
                            b.panel_x, b.panel_y = tx, me.panel_y
                            b.element = me.attack_element
                            b:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                            local bs = b.state :: ProberState
                            bs.variant = shot
                        end
                    end
                    s.phase = 1
                    s.timer = 15
                end
            else
                s.timer -= 1
                if s.timer == 0 then
                    me.related1 = nil
                    me.overlay = nil
                    me:exit_attack()
                end
            end
        end,
    }
end

local SHOTGUN_BURST = bullet.variant { region = regions.long, hit_mod = 0, effect = NULL_BURST_FX, sound = nil }
local VGUN_BURST = bullet.variant { region = regions.fork, hit_mod = 0, effect = NULL_BURST_FX, sound = nil }
local CROSSGUN_BURST = bullet.variant { region = regions.x, hit_mod = 0, effect = NULL_BURST_FX, sound = nil }
local SPREADER_BURST = bullet.variant { region = regions.square, hit_mod = 0, effect = NULL_BURST_FX, sound = nil }

local BUBBLER_BURST = bullet.variant { region = regions.long, hit_mod = 0, effect = AQUA_BURST_FX, sound = AQUA_BURST_SOUND }
local BUBV_BURST = bullet.variant { region = regions.fork, hit_mod = 0, effect = AQUA_BURST_FX, sound = AQUA_BURST_SOUND }
local BUBCROSS_BURST = bullet.variant { region = regions.x, hit_mod = 0, effect = AQUA_BURST_FX, sound = AQUA_BURST_SOUND }
local BUBSPRD_BURST = bullet.variant { region = regions.square, hit_mod = 0, effect = AQUA_BURST_FX, sound = AQUA_BURST_SOUND }

local HEATSHOT_BURST = bullet.variant { region = regions.long, hit_mod = 0, effect = HEAT_BURST_FX, sound = HEAT_BURST_SOUND }
local HEATV_BURST = bullet.variant { region = regions.fork, hit_mod = 0, effect = HEAT_BURST_FX, sound = HEAT_BURST_SOUND }
local HEATCROS_BURST = bullet.variant { region = regions.x, hit_mod = 0, effect = HEAT_BURST_FX, sound = HEAT_BURST_SOUND }
local HEATSPRD_BURST = bullet.variant { region = regions.square, hit_mod = 0, effect = HEAT_BURST_FX, sound = HEAT_BURST_SOUND }

local shotgun: Chip = {
    action = make_spreader_action("shotgun/action", SHOTGUN_BURST),
    codes = { "B", "F", "H", "J", "N", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 4,
    damage = 30,
    hit_param = 0,
    lockout = 15,
    flags = { "has_damage", "standard_library", "library" },
}

local v_gun: Chip = {
    action = make_spreader_action("v-gun/action", VGUN_BURST),
    codes = { "A", "F", "G", "L", "P", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 4,
    damage = 30,
    hit_param = 0,
    lockout = 15,
    flags = { "has_damage", "standard_library", "library" },
}

local crossgun: Chip = {
    action = make_spreader_action("crossgun/action", CROSSGUN_BURST),
    codes = { "H", "J", "M", "Q", "S", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 8,
    damage = 30,
    hit_param = 0,
    lockout = 15,
    flags = { "has_damage", "standard_library", "library" },
}

local spreader_chip: Chip = {
    action = make_spreader_action("spreader/action", SPREADER_BURST),
    codes = { "M", "N", "O", "P", "Q", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 20,
    damage = 30,
    hit_param = 0,
    lockout = 15,
    flags = { "has_damage", "standard_library", "library" },
}

local bubbler: Chip = {
    action = make_spreader_action("bubbler/action", BUBBLER_BURST),
    codes = { "B", "G", "H", "P", "R", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 0,
    mb = 12,
    damage = 40,
    hit_param = 0,
    lockout = 15,
    flags = { "has_damage", "standard_library", "library" },
}

local bub_v: Chip = {
    action = make_spreader_action("bub-v/action", BUBV_BURST),
    codes = { "C", "D", "J", "N", "S", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 0,
    mb = 16,
    damage = 40,
    hit_param = 0,
    lockout = 15,
    flags = { "has_damage", "standard_library", "library" },
}

local bubcross: Chip = {
    action = make_spreader_action("bubcross/action", BUBCROSS_BURST),
    codes = { "K", "O", "P", "T", "V", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 1,
    mb = 20,
    damage = 40,
    hit_param = 0,
    lockout = 15,
    flags = { "has_damage", "standard_library", "library" },
}

local bubsprd: Chip = {
    action = make_spreader_action("bubsprd/action", BUBSPRD_BURST),
    codes = { "E", "F", "I", "L", "M", "*" },
    element = "aqua",
    family = "aqua",
    class = "standard",
    rarity = 2,
    mb = 32,
    damage = 40,
    hit_param = 0,
    lockout = 15,
    flags = { "has_damage", "standard_library", "library" },
}

local heatshot: Chip = {
    action = make_spreader_action("heatshot/action", HEATSHOT_BURST),
    codes = { "B", "G", "H", "P", "R", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 0,
    mb = 14,
    damage = 50,
    hit_param = 0,
    lockout = 15,
    flags = { "has_damage", "standard_library", "library" },
}

local heat_v: Chip = {
    action = make_spreader_action("heat-v/action", HEATV_BURST),
    codes = { "C", "D", "J", "N", "S", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 0,
    mb = 18,
    damage = 50,
    hit_param = 0,
    lockout = 15,
    flags = { "has_damage", "standard_library", "library" },
}

local heatcros: Chip = {
    action = make_spreader_action("heatcros/action", HEATCROS_BURST),
    codes = { "K", "O", "P", "T", "V", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 1,
    mb = 22,
    damage = 50,
    hit_param = 0,
    lockout = 15,
    flags = { "has_damage", "standard_library", "library" },
}

local heatsprd: Chip = {
    action = make_spreader_action("heatsprd/action", HEATSPRD_BURST),
    codes = { "E", "F", "I", "L", "M", "*" },
    element = "fire",
    family = "fire",
    class = "standard",
    rarity = 2,
    mb = 36,
    damage = 50,
    hit_param = 0,
    lockout = 15,
    flags = { "has_damage", "standard_library", "library" },
}

return {
    shotgun = shotgun,
    ["v-gun"] = v_gun,
    crossgun = crossgun,
    spreader = spreader_chip,
    bubbler = bubbler,
    ["bub-v"] = bub_v,
    bubcross = bubcross,
    bubsprd = bubsprd,
    heatshot = heatshot,
    ["heat-v"] = heat_v,
    heatcros = heatcros,
    heatsprd = heatsprd,
}
