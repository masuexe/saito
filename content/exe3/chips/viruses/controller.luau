--!strict
-- EXE3 Virus-Breeder Summon Controller (all 9 virus chips).

local breeder = require("./breeder")
local collision = require("../../rules/collision")
local dimming_chips = require("@exelib/dimming")
local spawn_synced_overlay = require("../../lib/synced_overlay")
local panels = require("@exelib/panels")
local proj = require("./projectiles")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")
local statuses = require("../../rules/status")

local viruses = {}

local SPR = proj.SPR
local FX = proj.FX
local SFX = proj.SFX
local MUSHY_SWEEP = proj.MUSHY_SWEEP
local scuttlst_attack = require("./scuttlst")
local dim_effect = proj.dim_effect
local dim_hitbox = proj.dim_hitbox
local METTAUR_WAVE_KIND = proj.METTAUR_WAVE_KIND
local BUNNY_ZAPRING_KIND = proj.BUNNY_ZAPRING_KIND
local SPIKEY_FIREBALL_KIND = proj.SPIKEY_FIREBALL_KIND
local JELLY_WAVE_KIND = proj.JELLY_WAVE_KIND
local KILLREYE_BEAM_KIND = proj.KILLREYE_BEAM_KIND

type VirusState = {
    vkind: number,
    tier: number,
    selection_ticks: number,
    stage: number,
    sub_tick: number,
    step_idx: number,
    firing: number,
    wave_done: boolean,
}

-- A6BE 0x080C04E4 (region and element) and 0x080C0508 (effect).
local SWORDY_BLADE = asset.sprite("swordy-blade")
local SWORDS = {
    { region = regions.long, element = 0, effect = FX.long_slash },
    { region = regions.wide, element = 1, effect = new.effect { sprite = asset.sprite("sword-slash"), anim = 0, palette = 1, steps = 15 } },
    { region = regions.wide, element = 2, effect = new.effect { sprite = asset.sprite("sword-slash"), anim = 0, palette = 2, steps = 15 } },
    { region = regions.wide_long, element = 0, effect = new.effect { sprite = asset.sprite("big-slash"), anim = 0, palette = 0, steps = 15 } },
}
local JELLY_ELEMENTS = { 2, 1, 4, 2 }
local EYE_IDLE = { 0, 2, 5, 0 } -- A6BE 0x080CC544
local EYE_FIRE = { 7, 8, 9, 7 }

local SELECT = new.effect { sprite = asset.sprite("virus-selection"), anim = 0, palette = 0, steps = 300 }
local SCUTTLST_PALETTES = { 4, 0, 1, 2, 3, 5 }

local function set_virus_anim(obj: Object, anim: number)
    obj.anim, obj.anim_loaded = anim, 0xFF
end

local function show_tier(obj: Object, s: VirusState)
    local tier = s.tier
    if s.vkind == 9 then
        obj.sprite.palette = SCUTTLST_PALETTES[tier + 1]
    elseif s.vkind == 8 then
        obj.sprite.palette = tier * 3
        if obj.anim ~= EYE_IDLE[tier + 1] then
            set_virus_anim(obj, EYE_IDLE[tier + 1])
        end
    else
        obj.sprite.palette = tier
    end
end

local function clear_selection(obj: Object)
    local marker = obj.related2
    if marker and marker.active then
        marker:free()
    end
    obj.related2 = nil
end

-- 0x080BCB30 and the eight sibling actors pause after materializing. A fresh
-- A press takes the visible tier, while timeout returns to the first capture.
local function selecting(obj: Object, s: VirusState): boolean
    local family = breeder.families[s.vkind]
    if s.selection_ticks == 0 then
        obj.related2 = dim_effect(Vec3.new(obj.pos.x, obj.pos.y, int.i32(family.marker_z * 0x10000)), SELECT)
        s.selection_ticks = 1
        return true
    end
    local user = obj.related1 or battle.player(obj.alliance)
    if s.selection_ticks == 300 then
        s.tier = 0
    elseif not (user and user:dimmed_pressed("a")) then
        if s.selection_ticks % family.period == 0 then
            s.tier = breeder.next_tier(s.vkind, s.tier)
            show_tier(obj, s)
        end
        s.selection_ticks += 1
        return true
    end
    clear_selection(obj)
    show_tier(obj, s)
    obj:set_damage_word(breeder.damage(obj.alliance, s.vkind, s.tier))
    return false
end

local function restore_user(me: Object)
    clear_selection(me)
    me.visible = false
    local s = me.state :: VirusState
    s.firing = 0
end

local function finish_summon(obj: Object)
    restore_user(obj)
    dimming_chips.done(obj)
end

-- A6BE 0x080BCA08..0x080BCB12. Integrate vz -= 1/4 pixel before
-- each move. The 33rd move lands, followed by 12 ticks of impact shake.
local function mettaur_drop(obj: Object, t: number)
    if t == 4 then
        battle.play_sound(SFX.fall)
    end
    if t <= 37 then
        local n = math.max(0, t - 4)
        local z = math.max(0, 0x8C_0000 - n * (n + 1) * 0x2000)
        obj.pos = Vec3.new(obj.pos.x, obj.pos.y, int.i32(z))
    elseif t <= 49 and t % 2 == 1 then
        local x, y = field.center(obj.panel_x, obj.panel_y)
        local center = Vec3.new(x, y, 0)
        obj.pos = if t == 49 then center else battle.jitter(1, center)
    elseif t == 54 then
        set_virus_anim(obj, 4)
    end
end

local function enter(obj: Object, vk: number, t: number)
    if vk == 1 then
        mettaur_drop(obj, t)
    elseif vk == 2 or vk == 3 then
        -- 0x080BF65C / 0x080BF9C0. The ring precedes the visible actor.
        if t == 0 then
            obj.visible = false
            local z = if vk == 2 then 0x10_0000 else 0x20_0000
            dim_effect(Vec3.new(obj.pos.x, obj.pos.y, z), if vk == 2 then FX.warp_in else FX.spikey_in)
        elseif t == 3 then
            obj.visible = true
            battle.play_sound(SFX.appear)
        elseif vk == 2 and t == 10 then
            set_virus_anim(obj, 2)
        elseif vk == 2 and t == 17 then
            set_virus_anim(obj, 0)
        end
    else
        if t == 0 then
            battle.play_sound(SFX.appear)
        end
        if vk == 6 then
            -- 0x080C6DB0. Mushy emerges in two steps before idling.
            if t == 0 then
                dim_effect(Vec3.new(obj.pos.x, obj.pos.y, 0x0A_0000), FX.warp_in)
            elseif t == 5 then
                set_virus_anim(obj, 2)
            elseif t == 11 then
                set_virus_anim(obj, 0)
            end
        elseif vk ~= 7 and t <= 16 then
            -- Swordy, Jelly, KillrEye and Scuttlst blend in. Momogra
            -- stays in its mound until the player confirms a tier.
            obj.sprite.alpha = if t < 16 then t else nil
            if vk == 9 then
                -- 0x080D0056/82. Use the horizontal mosaic size for
                -- both axes since the renderer supports square blocks.
                obj.sprite.mosaic = if t == 0 then 15 elseif t < 15 then t + 1 else nil
            end
        end
    end
end

-- Mettaur and Momogra check the panel before becoming visible. Bunny
-- checks at the end of animation 2, the others after their ready wait.
local function blocked(obj: Object, vk: number, t: number): boolean
    if vk == 1 and t == 37 then
        return not field.solid(obj.panel_x, obj.panel_y)
    end
    local check_at = if vk == 1 or vk == 7 then 0 elseif vk == 2 then 16 else breeder.families[vk].ready - 1
    if t ~= check_at then
        return false
    end
    local required = if vk == 4 or vk == 8 then 0 else panels.SOLID
    return not field.check(obj.panel_x, obj.panel_y, required, panels.OCCUPIED)
end

local VIRUS_CTRL = new.kind {
    id = "viruses/virus-controller",
    pool = "effect",
    state = {
        vkind = "u8",
        tier = "u8",
        selection_ticks = "u16",
        stage = "u8",
        sub_tick = "u16",
        step_idx = "u8",
        firing = "u8",
        wave_done = "bool",
    },
    update = function(me: Object)
        if me.lifecycle == "destroy" then
            restore_user(me)
        end
        dimming_chips.phases {
            name = "Virus",
            effect = function(obj: Object)
                local s = obj.state :: VirusState
                local vk = s.vkind

                -- Stage 0: Materialize 1 panel ahead of MegaMan (`0x080F9A22`..`0x080FD4F6`).
                if obj.phase_init == 0 then
                    local user = obj.related1 or battle.player(obj.alliance)
                    local ux, uy = obj.panel_x, obj.panel_y
                    if user then
                        ux, uy = user.panel_x, user.panel_y
                    end
                    local sx, sy = ux + obj.facing, uy
                    if not field.valid(sx, sy) then
                        finish_summon(obj)
                        return
                    end
                    obj.panel_x, obj.panel_y = sx, sy

                    local sp = obj.sprite
                    sp:load(SPR[vk] or SPR[1])
                    -- ROM `0x080BF942` (Spikey) & `0x080C01E6` (Swordy) use `"with_sprite"`; all other 7 use `"ground"`!
                    sp.shadow = if vk == 3 or vk == 4 then "with_sprite" else "ground"
                    s.tier, s.selection_ticks = 0, 0
                    show_tier(obj, s)
                    sp:set_flip(bit32.bxor(obj.alliance, 1))
                    obj:set_coordinates_from_panel()
                    obj.pos = Vec3.new(obj.pos.x, obj.pos.y, 0)
                    obj.visible = true

                    local init_anim = if vk == 1
                        then 3
                        elseif vk == 2 or vk == 6 then 1
                        elseif vk == 7 then 2
                        else 0
                    set_virus_anim(obj, init_anim)
                    if vk == 4 then
                        -- A6BE 0x080C022C spawns effect 0x13 independently of the slash.
                        spawn_synced_overlay(obj, SWORDY_BLADE, 0, { sync_palette = true })
                    end

                    s.stage = 0
                    s.sub_tick = 0
                    s.step_idx = 0
                    s.firing = 0
                    s.wave_done = false
                    obj.phase_init = 4
                end

                -- Finish the entrance before starting the 300-tick selection.
                if s.stage == 0 then
                    local t = s.sub_tick
                    if blocked(obj, vk, t) then
                        if t > 0 and vk ~= 4 then
                            local fx = if vk == 3 then FX.spikey_out else FX.warp_out
                            local rz = if vk == 3 then 0x20_0000 elseif vk == 2 then 0x10_0000 else 0x0A_0000
                            dim_effect(Vec3.new(obj.pos.x, obj.pos.y, rz), fx)
                        end
                        finish_summon(obj)
                        return
                    end
                    if t < breeder.families[vk].ready then
                        enter(obj, vk, t)
                        s.sub_tick += 1
                        obj:update_sprite_while_dimmed()
                        return
                    elseif selecting(obj, s) then
                        obj:update_sprite_while_dimmed()
                        return
                    end
                    s.stage, s.sub_tick = 1, 0
                end

                local dmg_word = int.u32(bit32.bor(obj.damage, bit32.lshift(obj.stamina, 16)))

                -- =============================================================
                -- 1. Mettaur (`0x080BCA08`..`0x080BCC50`)
                -- =============================================================
                if vk == 1 then
                    if s.stage == 1 then
                        set_virus_anim(obj, 1)
                        s.stage = 2
                    elseif s.stage == 2 then
                        -- 36t (`0x24`) anim 1 windup (`0x080BCBD8`) -> spawn ShockWave!
                        s.sub_tick += 1
                        if s.sub_tick >= 36 then
                            local wx = obj.panel_x + obj.facing
                            if field.valid(wx, obj.panel_y) and field.solid(wx, obj.panel_y) then
                                local w = battle.spawn(METTAUR_WAVE_KIND)
                                if w then
                                    w.panel_x, w.panel_y = wx, obj.panel_y
                                    w.alliance, w.flip = obj.alliance, obj.flip
                                    w.related1 = obj
                                    w.run_while_dimmed = true
                                    w:set_damage_word(dmg_word)
                                else
                                    s.wave_done = true
                                end
                            else
                                s.wave_done = true
                            end
                            s.stage = 3
                            s.sub_tick = 0
                        end
                    elseif s.stage == 3 then
                        if s.wave_done then
                            dim_effect(Vec3.new(obj.pos.x, obj.pos.y, 0x0A_0000), FX.warp_out)
                            s.stage = 4
                            s.sub_tick = 0
                        end
                    else
                        s.sub_tick += 1
                        if s.sub_tick >= 3 then
                            finish_summon(obj)
                            return
                        end
                    end

                -- =============================================================
                -- 2. Bunny (`0x080BF660`..`0x080BF88C`)
                -- =============================================================
                elseif vk == 2 then
                    if s.stage == 1 then
                        set_virus_anim(obj, 3)
                        s.stage = 2
                    elseif s.stage == 2 then
                        -- 50t (`0x32`) anim 3; fires ZapRing at tick 27 (`remaining == 23` at `0x080BF804`)!
                        s.sub_tick += 1
                        if s.sub_tick == 27 then
                            battle.play_sound(SFX.zapring)
                            local zx = obj.panel_x + obj.facing
                            if field.valid(zx, obj.panel_y) then
                                local z = battle.spawn(BUNNY_ZAPRING_KIND)
                                if z then
                                    z.panel_x, z.panel_y = zx, obj.panel_y
                                    z.alliance, z.flip = obj.alliance, obj.flip
                                    z.related1 = obj
                                    z.run_while_dimmed = true
                                    z:set_damage_word(dmg_word)
                                end
                            end
                        elseif s.sub_tick >= 50 then
                            set_virus_anim(obj, 4)
                            s.stage = 3
                            s.sub_tick = 0
                        end
                    elseif s.stage == 3 then
                        s.sub_tick += 1
                        if s.sub_tick >= 20 then
                            dim_effect(Vec3.new(obj.pos.x, obj.pos.y, 0x0A_0000), FX.warp_out)
                            s.stage = 4
                            s.sub_tick = 0
                        end
                    else
                        s.sub_tick += 1
                        if s.sub_tick >= 3 then
                            finish_summon(obj)
                            return
                        end
                    end

                -- =============================================================
                -- 3. Spikey (`0x080BF9F2`..`0x080BFBA0`)
                -- =============================================================
                elseif vk == 3 then
                    if s.stage == 1 then
                        set_virus_anim(obj, 1)
                        s.stage = 2
                    elseif s.stage == 2 then
                        -- 67t (`0x43`) anim 1; fires Fireball at tick 38 (`remaining == 29` at `0x080BFB18`)!
                        s.sub_tick += 1
                        if s.sub_tick == 38 then
                            battle.play_sound(SFX.flame)
                            local fx_x = obj.panel_x + obj.facing
                            if field.valid(fx_x, obj.panel_y) then
                                local fb = battle.spawn(SPIKEY_FIREBALL_KIND)
                                if fb then
                                    fb.panel_x, fb.panel_y = fx_x, obj.panel_y
                                    fb.alliance, fb.flip = obj.alliance, obj.flip
                                    fb.related1 = obj
                                    fb.run_while_dimmed = true
                                    fb:set_damage_word(dmg_word)
                                end
                            end
                        elseif s.sub_tick >= 67 then
                            set_virus_anim(obj, 2)
                            s.stage = 3
                            s.sub_tick = 0
                        end
                    elseif s.stage == 3 then
                        s.sub_tick += 1
                        if s.sub_tick >= 20 then
                            dim_effect(Vec3.new(obj.pos.x, obj.pos.y, 0x0A_0000), FX.warp_out)
                            s.stage = 4
                            s.sub_tick = 0
                        end
                    else
                        s.sub_tick += 1
                        if s.sub_tick >= 3 then
                            finish_summon(obj)
                            return
                        end
                    end

                -- =============================================================
                -- 4. Swordy (`0x080C0278`..`0x080C04DC`)
                -- =============================================================
                elseif vk == 4 then
                    if s.stage == 1 then
                        set_virus_anim(obj, 2)
                        s.stage = 2
                    elseif s.stage == 2 then
                        -- 80t (`0x50`) anim 2; slashes at tick 25 (`remaining == 55` at `0x080C03B8`)!
                        s.sub_tick += 1
                        if s.sub_tick == 25 then
                            battle.play_sound(SFX.sword)
                            local tx, ty = obj.panel_x + obj.facing, obj.panel_y
                            if field.valid(tx, ty) then
                                local cx, cy = field.center(tx, ty)
                                local sword = SWORDS[s.tier + 1]
                                dim_effect(Vec3.new(cx, cy, 0), sword.effect, obj.alliance)
                                dim_hitbox(obj, {
                                    panel_x = tx,
                                    panel_y = ty,
                                    element = sword.element,
                                    z = 0,
                                    region = sword.region,
                                    hit_effect = nil, -- ROM `0x080C04E5`: spark `0xFE` (none)
                                    target = collision.hits_navis,
                                    self_type = collision.slash,
                                    damage = obj.damage,
                                    stamina = obj.stamina,
                                    hit_mod = 3,
                                })
                            end
                        elseif s.sub_tick >= 80 then
                            set_virus_anim(obj, 0)
                            s.stage = 3
                            s.sub_tick = 0
                        end
                    else
                        -- 20t anim 0 + 16t fade (`0x080C03DA..0x080C043C`)
                        s.sub_tick += 1
                        if s.sub_tick >= 36 then
                            finish_summon(obj)
                            return
                        end
                    end

                -- =============================================================
                -- 5. Jelly (`0x080CBA1C`..`0x080CBC40`)
                -- =============================================================
                elseif vk == 5 then
                    if s.stage == 1 then
                        if s.sub_tick == 0 then
                            set_virus_anim(obj, 1)
                        end
                        s.sub_tick += 1
                        if s.sub_tick > 50 then
                            set_virus_anim(obj, 3)
                            -- Spawn 3 elemental waves across ALL 3 rows (`y = 1, 2, 3`) at `0x080CBBA8..0x080CBBBC`!
                            local wx = obj.panel_x + obj.facing
                            for py = 1, 3 do
                                if field.valid(wx, py) and field.solid(wx, py) then
                                    local w = battle.spawn(JELLY_WAVE_KIND)
                                    if w then
                                        w.panel_x, w.panel_y = wx, py
                                        w.alliance, w.flip = obj.alliance, obj.flip
                                        w.element = JELLY_ELEMENTS[s.tier + 1]
                                        w.run_while_dimmed = true
                                        w:set_damage_word(dmg_word)
                                    end
                                end
                            end
                            s.stage = 2
                            s.sub_tick = 0
                        end
                    elseif s.stage == 2 then
                        -- 9t anim 3 + 16t fade (`0x080CBB90..0x080CBC18`)
                        s.sub_tick += 1
                        if s.sub_tick >= 25 then
                            obj.visible = false
                            s.stage = 3
                            s.sub_tick = 0
                        end
                    else
                        -- 44t (`0x2C`) wait (`0x080CBC2A`)
                        s.sub_tick += 1
                        if s.sub_tick >= 44 then
                            finish_summon(obj)
                            return
                        end
                    end

                -- =============================================================
                -- 6. Mushy (`0x080C6DB0`..`0x080C70B0`)
                -- =============================================================
                elseif vk == 6 then
                    if s.stage == 1 then
                        set_virus_anim(obj, 3)
                        s.stage = 2
                    elseif s.stage == 2 then
                        -- 39t (`0x27`) anim 3 windup (`0x080C6F20`) -> anim 4 loop
                        s.sub_tick += 1
                        if s.sub_tick >= 39 then
                            set_virus_anim(obj, 4)
                            s.stage = 3
                            s.sub_tick = 0
                            s.step_idx = 0
                        end
                    elseif s.stage == 3 then
                        -- 7-step clockwise spore sweep every 10t (`0x080C6F50..0x080C6FCA`)!
                        s.sub_tick += 1
                        if s.sub_tick >= 10 then
                            s.sub_tick = 0
                            s.step_idx += 1
                            if s.step_idx <= 7 then
                                local off = MUSHY_SWEEP[s.step_idx]
                                local tx = obj.panel_x + off[1] * obj.facing
                                local ty = obj.panel_y + off[2]
                                if field.valid(tx, ty) then
                                    local cx, cy = field.center(tx, ty)
                                    dim_effect(Vec3.new(cx, cy, 0), FX.spore)
                                    dim_hitbox(obj, {
                                        panel_x = tx,
                                        panel_y = ty,
                                        element = 4, -- wood
                                        z = 0,
                                        region = regions.single,
                                        hit_effect = sparks.wood,
                                        target = collision.hits_navis,
                                        self_type = collision.attack,
                                        damage = obj.damage,
                                        stamina = obj.stamina,
                                        hit_mod = 0, -- ROM `0x080C6FD8`: `0x2000` (confuse, hit_mod = 0)
                                        status = if s.tier == 0 then statuses.confuse elseif s.tier == 1 then statuses.confuse_720 else statuses.confuse_960,
                                    })
                                end
                                battle.play_sound(SFX.spice_bloom)
                            else
                                set_virus_anim(obj, 5)
                                s.stage = 4
                                s.sub_tick = 0
                            end
                        end
                    else
                        -- 9t anim 5 -> 30t anim 0 -> 4t anim 1 -> warp_out + 5t anim 2 (`0x080C6FFA..0x080C70B0`)
                        s.sub_tick += 1
                        if s.sub_tick == 9 then
                            set_virus_anim(obj, 0)
                        elseif s.sub_tick == 39 then
                            set_virus_anim(obj, 1)
                        elseif s.sub_tick == 43 then
                            set_virus_anim(obj, 2)
                            dim_effect(Vec3.new(obj.pos.x, obj.pos.y, 0x0A_0000), FX.warp_out)
                        elseif s.sub_tick >= 48 then
                            finish_summon(obj)
                            return
                        end
                    end

                -- =============================================================
                -- 7. Momogra (`0x080CB788`..`0x080CB91A`)
                -- =============================================================
                elseif vk == 7 then
                    if s.stage == 1 then
                        -- ROM `0x080CB87C`: `04-17` faces right at `hflip = 0`, so set `set_flip(alliance)` on emerge!
                        obj.sprite:set_flip(obj.alliance)
                        set_virus_anim(obj, 3)
                        s.stage = 2
                    elseif s.stage == 2 then
                        -- 20t (`0x14`) emerge (`anim 3`, `0x080CB886`) -> claw slash (`anim 4`, `0x080CB8A6`)!
                        s.sub_tick += 1
                        if s.sub_tick >= 20 then
                            set_virus_anim(obj, 4)
                            battle.play_sound(SFX.claw)
                            local tx, ty = obj.panel_x + obj.facing, obj.panel_y
                            if field.valid(tx, ty) then
                                dim_hitbox(obj, {
                                    panel_x = tx,
                                    panel_y = ty,
                                    element = 0,
                                    z = 0,
                                    region = regions.single,
                                    hit_effect = sparks.heavy, -- ROM `0x080CB8F4`: `0x09` (`14-05` anim 8)
                                    target = collision.hits_navis,
                                    self_type = collision.attack,
                                    damage = obj.damage,
                                    stamina = obj.stamina,
                                    hit_mod = 3,
                                })
                            end
                            s.stage = 3
                            s.sub_tick = 0
                        end
                    elseif s.stage == 3 then
                        -- 20t (`0x14`) anim 4 -> 10t (`0x0A`) anim 5 burrow (`0x080CB8AA..0x080CB91A`)
                        s.sub_tick += 1
                        if s.sub_tick == 20 then
                            set_virus_anim(obj, 5)
                        elseif s.sub_tick >= 30 then
                            finish_summon(obj)
                            return
                        end
                    end

                -- =============================================================
                -- 8. KillrEye (`0x080CC494`..`0x080CC780`)
                -- =============================================================
                elseif vk == 8 then
                    if s.stage == 1 then
                        if s.sub_tick == 0 then
                            set_virus_anim(obj, EYE_FIRE[s.tier + 1])
                        end
                        s.sub_tick += 1
                        if s.sub_tick > 4 then
                            s.firing = 64 -- ROM `0x080E6E0E`: `0x40` = 64t Sensor beam duration
                            battle.play_sound(SFX.sensor)
                            local bx, by = obj.panel_x + obj.facing, obj.panel_y + proj.EYE_DY[s.tier + 1]
                            if field.valid(bx, by) then
                                local seg = battle.spawn(KILLREYE_BEAM_KIND)
                                if seg then
                                    seg.panel_x, seg.panel_y = bx, by
                                    seg.alliance, seg.flip = obj.alliance, obj.flip
                                    seg.related1 = obj
                                    seg.run_while_dimmed = true
                                    seg:set_damage_word(dmg_word)
                                end
                            end
                            s.stage = 2
                            s.sub_tick = 0
                        end
                    elseif s.stage == 2 then
                        -- ROM `0x080E6E48`: replays `SFX 0x8D` every 16t during the 64t beam!
                        s.sub_tick += 1
                        if s.firing > 0 then
                            s.firing -= 1
                            if s.firing > 0 and s.sub_tick % 16 == 0 then
                                battle.play_sound(SFX.sensor)
                            end
                        end
                        if s.firing == 0 then
                            set_virus_anim(obj, 0)
                            s.stage = 3
                            s.sub_tick = 0
                        end
                    else
                        -- 20t anim 0 + 16t fade + 10t wait (`0x080CC6E6..0x080CC780`)
                        s.sub_tick += 1
                        if s.sub_tick == 36 then
                            obj.visible = false
                        elseif s.sub_tick >= 46 then
                            finish_summon(obj)
                            return
                        end
                    end

                -- =============================================================
                -- 9. Scuttlst (`0x080D0038`..`0x080D046E`, Eleball `Atk 0x7C` `0x080E6AD0`)
                -- =============================================================
                else
                    if s.stage == 1 then
                        if s.sub_tick == 0 then
                            set_virus_anim(obj, 2)
                        end
                        s.sub_tick += 1
                        if s.sub_tick > 26 then
                            s.stage = 2
                            s.sub_tick = 0
                            s.step_idx = 0
                            scuttlst_attack(obj, s)
                        end
                    elseif s.stage == 2 then
                        s.sub_tick += 1
                        if scuttlst_attack(obj, s) then
                            s.stage = 3
                            s.sub_tick = 0
                        end
                    else
                        -- 16t fade (`0x080D043C`)
                        s.sub_tick += 1
                        if s.sub_tick >= 16 then
                            finish_summon(obj)
                            return
                        end
                    end
                end

                obj:update_sprite_while_dimmed()
            end,
        }(me)
    end,
}

function viruses.hook(vkind: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(VIRUS_CTRL, user, spec)
        if o then
            (o.state :: VirusState).vkind = vkind
        end
        return o
    end
end

return viruses
