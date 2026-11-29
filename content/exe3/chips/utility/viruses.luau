--!strict
-- EXE3 All 9 Virus-Breeder Summon Chips (A6BE Family 0x1F, VirusDimParamTable 0x08047494):
--   1. Mettaur  (0x0A6, 04-01) - ShockWave advancing down row (10-00, SFX 0x7A)
--   2. Bunny    (0x0A7, 04-0a) - Paralyzing Elec ZapRing down row (10-03, SFX 0xB0)
--   3. Spikey   (0x0BA, 04-09) - Fire HeatShot down row (0c-38, SFX 0x82/0xA9)
--   4. Swordy   (0x0B9, 04-04) - Warps before enemy & performs Wide Sword slash (0c-0c, SFX 0x75)
--   5. Jelly    (0x0BC, 04-07) - Aqua wave advancing down row (0c-16, SFX 0xAE)
--   6. Mushy    (0x0BB, 04-0d) - Confusing Wood spore toss onto enemy (SFX 0x128)
--   7. Momogra  (0x04D, 04-17) - Underground pop-up breaking ambush on enemy (SFX 0x7E)
--   8. KillrEye (0x0BD, 04-16) - Piercing paralyzing Elec sensor beam down row (10-46, SFX 0x8D)
--   9. Scuttlst (0x04C, 04-12) - Multi-element Plus blast on enemy (SFX 0xBC)

local collision = require("../../rules/collision")
local dimming_chips = require("@exelib/dimming")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")
local statuses = require("../../rules/status")

local viruses = {}

local SPR = {
    [1] = asset.sprite("mettaur"), -- 04-01
    [2] = asset.sprite("bunny"), -- 04-0a
    [3] = asset.sprite("spikey"), -- 04-09
    [4] = asset.sprite("swordy"), -- 04-04
    [5] = asset.sprite("jelly"), -- 04-07
    [6] = asset.sprite("mushy"), -- 04-0d
    [7] = asset.sprite("momogra"), -- 04-17
    [8] = asset.sprite("sensor"), -- 04-16 (KillrEye)
    [9] = asset.sprite("scuttlst"), -- 04-12
}

local PROJ_SPR = {
    shockwave = asset.sprite("shockwave"), -- 10-00
    zapring = asset.sprite("zapring"), -- 10-03
    fireball = asset.sprite("fireball"), -- 0c-38
    bubble = asset.sprite("bubble-splash"), -- 0c-16
}

local FX = {
    slash = new.effect { sprite = asset.sprite("sword-slash"), anim = 0, palette = 0, steps = 12 },
    heat = new.effect { sprite = asset.sprite("heat-blast"), anim = 0, palette = 0, steps = 20 },
    bubble = new.effect { sprite = asset.sprite("bubble-splash"), anim = 0, palette = 0, steps = 16 },
    confuse = new.effect { sprite = asset.sprite("confusion"), anim = 0, palette = 0, steps = 16 },
    crack = new.effect { sprite = asset.sprite("ground-crack"), anim = 0, palette = 0, steps = 18 },
    beam = new.effect { sprite = asset.sprite("sensor-beam"), anim = 0, palette = 0, steps = 14 },
    blast = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 18 },
    puff = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 12 },
}

local SFX = {
    appear = asset.sound("appear"),
    shockwave = asset.sound("shockwave"), -- 0x7A
    zapring = asset.sound("zapring"), -- 0xB0
    flame = asset.sound("flamethrower"), -- 0x82
    heat_blast = asset.sound("heat-blast"), -- 0xA9
    sword = asset.sound("sword-swing"), -- 0x75
    freeze = asset.sound("freeze"), -- 0xAE
    confuse = asset.sound("confusion"), -- 0x128
    crack = asset.sound("crack-shot"), -- 0x7E
    sensor = asset.sound("sensor-beam"), -- 0x8D
    plasma = asset.sound("plasma-spark"), -- 0xBC
}

local function dim_hitbox(owner: Object, spec: HitboxSpec)
    local box = battle.hitbox(owner, spec)
    if box then
        box.run_while_dimmed = true
    end
end

local function enemy_pos(side: number): (number, number)
    local opp = battle.player(bit32.bxor(side, 1))
    if opp and not opp:status("dead") then
        return opp.panel_x, opp.panel_y
    end
    local actors = battle.alive_actors(bit32.bxor(side, 1))
    if #actors > 0 then
        return actors[1].panel_x, actors[1].panel_y
    end
    return if side == 0 then 5 else 2, 2
end

-- Advancing row projectile used by Mettaur (mode 1), Bunny (mode 2), Spikey (mode 3), Jelly (mode 5).
type VirusProjState = { mode: number, tick: number }

local VIRUS_PROJ_KIND = new.kind {
    id = "utility/virus-projectile",
    pool = "attack",
    state = { mode = "u8", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: VirusProjState
            if s.mode == 1 and not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            if s.mode == 1 then
                sp:load(PROJ_SPR.shockwave)
            elseif s.mode == 2 then
                sp:load(PROJ_SPR.zapring)
            elseif s.mode == 3 then
                sp:load(PROJ_SPR.fireball)
            else
                sp:load(PROJ_SPR.bubble)
            end
            sp.shadow = "hidden"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, if s.mode == 1 then 0 else 0x10_0000)
            s.tick = 0
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: VirusProjState
            if s.tick == 0 then
                local elem = if s.mode == 2 then 3 elseif s.mode == 3 then 1 elseif s.mode == 5 then 2 else 0
                local spark = if s.mode == 2
                    then sparks.elec
                    elseif s.mode == 3 then sparks.fire
                    elseif s.mode == 5 then sparks.aqua
                    else sparks.plain
                local status: Status? = if s.mode == 2 then statuses.paralyze_90 else nil
                dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = elem,
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = spark,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                    status = status,
                })
                if s.mode == 1 then
                    battle.play_sound(SFX.shockwave)
                elseif s.mode == 3 then
                    battle.effect(me.pos, FX.heat)
                elseif s.mode == 5 then
                    battle.effect(me.pos, FX.bubble)
                    battle.play_sound(SFX.freeze)
                end
            end
            s.tick += 1
            local step_t = if s.mode == 1 then 6 else 4
            if s.tick >= step_t then
                s.tick = 0
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) then
                    me:set_lifecycle("destroy")
                    return
                end
                if s.mode == 1 and not field.solid(nx, me.panel_y) then
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x = nx
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, if s.mode == 1 then 0 else 0x10_0000)
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type VirusState = { vkind: number }

local function restore_user(me: Object)
    me.visible = false
    local user = me.related1 or battle.player(me.alliance)
    if user then
        dimming.show_user(user)
    end
end

local VIRUS_CTRL = new.kind {
    id = "utility/virus-controller",
    pool = "effect",
    state = { vkind = "u8" },
    update = function(me: Object)
        if me.lifecycle == "destroy" then
            restore_user(me)
        end
        dimming_chips.phases {
            name = "Virus",
            effect = function(obj: Object)
                local s = obj.state :: VirusState
                local vk = s.vkind
                if obj.phase_init == 0 then
                    local user = obj.related1 or battle.player(obj.alliance)
                    if user then
                        dimming.hide_user(user)
                        obj.panel_x, obj.panel_y = user.panel_x, user.panel_y
                    end
                    local sp = obj.sprite
                    sp:load(SPR[vk] or SPR[1])
                    sp.shadow = "ground"
                    sp.palette = 0
                    sp:set_flip(bit32.bxor(obj.alliance, 1))
                    obj:set_coordinates_from_panel()
                    obj.pos = Vec3.new(obj.pos.x, obj.pos.y, 0)
                    obj.visible = true
                    obj.anim, obj.anim_loaded = 0, 0xFF
                    battle.play_sound(SFX.appear)
                    obj.timer = 0
                    obj.phase_init = 4
                end

                if obj.timer == 10 then
                    local dmg_word = int.u32(bit32.bor(obj.damage, bit32.lshift(obj.stamina, 16)))
                    local sx = obj.panel_x + obj.facing
                    if vk == 1 or vk == 2 or vk == 3 or vk == 5 then
                        if vk == 2 then
                            battle.play_sound(SFX.zapring)
                        elseif vk == 3 then
                            battle.play_sound(SFX.flame)
                        end
                        if field.valid(sx, obj.panel_y) then
                            local p = battle.spawn(VIRUS_PROJ_KIND)
                            if p then
                                p.panel_x, p.panel_y = sx, obj.panel_y
                                p.alliance, p.flip = obj.alliance, obj.flip
                                p.run_while_dimmed = true
                                p:set_damage_word(dmg_word)
                                ;(p.state :: VirusProjState).mode = vk
                            end
                        end
                    elseif vk == 4 then
                        -- Swordy: warp in front of enemy & perform Wide Sword slash!
                        local tx, ty = enemy_pos(obj.alliance)
                        local wx = tx - obj.facing
                        if field.valid(wx, ty) and field.solid(wx, ty) then
                            obj.panel_x, obj.panel_y = wx, ty
                            obj:set_coordinates_from_panel()
                        end
                        dim_hitbox(obj, {
                            panel_x = tx,
                            panel_y = ty,
                            element = 0,
                            z = 0x10_0000,
                            region = regions.wide,
                            hit_effect = sparks.heavy,
                            target = collision.hits_navis,
                            self_type = collision.slash,
                            damage = obj.damage,
                            stamina = obj.stamina,
                            hit_mod = 3,
                        })
                        battle.region_effects(tx, ty, regions.wide, obj.alliance, FX.slash, 0x10_0000)
                        battle.play_sound(SFX.sword)
                    elseif vk == 6 then
                        -- Mushy: toss confusing Wood spore onto enemy!
                        local tx, ty = enemy_pos(obj.alliance)
                        dim_hitbox(obj, {
                            panel_x = tx,
                            panel_y = ty,
                            element = 4, -- wood
                            z = 0x10_0000,
                            region = regions.single,
                            hit_effect = sparks.wood,
                            target = collision.hits_navis,
                            self_type = collision.thrown,
                            damage = obj.damage,
                            stamina = obj.stamina,
                            hit_mod = 3,
                            status = statuses.confuse,
                        })
                        local cx, cy = field.center(tx, ty)
                        battle.effect(Vec3.new(cx, cy, 0x10_0000), FX.confuse)
                        battle.play_sound(SFX.confuse)
                    elseif vk == 7 then
                        -- Momogra: pop up underground right on enemy with breaking ambush!
                        local tx, ty = enemy_pos(obj.alliance)
                        obj.panel_x, obj.panel_y = tx, ty
                        obj:set_coordinates_from_panel()
                        dim_hitbox(obj, {
                            panel_x = tx,
                            panel_y = ty,
                            element = 0,
                            z = 0x10_0000,
                            region = regions.single,
                            hit_effect = sparks.breaking,
                            target = collision.hits_navis,
                            self_type = collision.piercing_break,
                            damage = obj.damage,
                            stamina = obj.stamina,
                            hit_mod = 3,
                        })
                        battle.effect(obj.pos, FX.crack)
                        battle.play_sound(SFX.crack)
                        battle.shake_camera(2, 12)
                    elseif vk == 8 then
                        -- KillrEye: piercing paralyzing Elec sensor beam down row!
                        if field.valid(sx, obj.panel_y) then
                            dim_hitbox(obj, {
                                panel_x = sx,
                                panel_y = obj.panel_y,
                                element = 3, -- elec
                                z = 0x10_0000,
                                region = regions.row,
                                hit_effect = sparks.elec,
                                target = collision.hits_navis,
                                self_type = collision.piercing,
                                damage = obj.damage,
                                stamina = obj.stamina,
                                hit_mod = 3,
                                status = statuses.paralyze_90,
                            })
                            battle.region_effects(sx, obj.panel_y, regions.row, obj.alliance, FX.beam, 0x10_0000)
                            battle.play_sound(SFX.sensor)
                        end
                    else
                        -- Scuttlst: multi-element Plus blast on enemy!
                        local tx, ty = enemy_pos(obj.alliance)
                        dim_hitbox(obj, {
                            panel_x = tx,
                            panel_y = ty,
                            element = 0,
                            z = 0x10_0000,
                            region = regions.plus,
                            hit_effect = sparks.blast,
                            target = collision.hits_navis,
                            self_type = collision.piercing,
                            damage = obj.damage,
                            stamina = obj.stamina,
                            hit_mod = 3,
                        })
                        battle.region_effects(tx, ty, regions.plus, obj.alliance, FX.blast, 0x10_0000)
                        battle.play_sound(SFX.plasma)
                        battle.shake_camera(2, 10)
                    end
                end

                obj:update_sprite_while_dimmed()
                obj.timer += 1
                if obj.timer >= 38 then
                    restore_user(obj)
                    dimming_chips.done(obj)
                end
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
