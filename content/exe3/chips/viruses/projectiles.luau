--!strict
-- EXE3 All 9 Virus-Breeder Summon Chips (A6BE Family 0x1F `0x0804752A`, VirusDimParamTable `0x08047494`,
-- Base Damage Table `0x0800D764` + BugFrag Feed Table `0x0800D78A`):
--   1. Mettaur  (0x0A6, sub=0, `04-01`, Actor `0x16` `0x080BC940`) - ShockWave (`10-00`, `Atk 0x1B` `0x080D8AE0`, 23/15/10/8t per panel, SFX `0x7A`)
--   2. Bunny    (0x0A7, sub=1, `04-0a`, Actor `0x22` `0x080BF5A0`) - Elec ZapRing (`10-03`, `Atk 0x0D` `0x080D71C8`, 8px/t, tiered paralysis, SFX `0xB0`)
--   3. Spikey   (0x0BA, sub=3, `04-09`, Actor `0x23` `0x080BF90C`) - Fire HeatShot (`Atk 0x15` `0x080D82E0`, 13.33px/t at z=32px, +1 behind splash `0c-15` + SFX `0xA9`)
--   4. Swordy   (0x0B9, sub=2, `04-04`, Actor `0x25` `0x080C01B0`) - LongSwrd slash (`0x080C047C`, Region `0x02`, `0c-0c` anim 1, sparkless `0xFE`, SFX `0x75`)
--   5. Jelly    (0x0BC, sub=5, `04-07`, Actor `0x4A` `0x080CB95C`) - 3-row elemental wave (`10-3b`, `Atk 0x6B` `0x080E35F8`, 20t/panel across y=1..3, SFX `0xB3`)
--   6. Mushy    (0x0BB, sub=4, `04-0d`, Actor `0x3D` `0x080C6CF4`) - 7-panel clockwise Wood spore sweep (`10-11` anim 0, 10t/panel, confuse, SFX `0x10D`)
--   7. Momogra  (0x04D, sub=7, `04-17`, Actor `0x49` `0x080CB6E8`) - Mound emerge & forward claw (`0x080CB874`, `set_flip(alliance)`, Null heavy hit)
--   8. KillrEye (0x0BD, sub=6, `04-16`, Actor `0x4D` `0x080CC3C4`) - 64t propagating Sensor Beam (`10-46`, `Atk 0x7E/0x7D` `0x080E6C54`, 2t/panel, piercing_break + paralysis, SFX `0x8D` every 16t)
--   9. Scuttlst (0x04C, sub=8, `04-12`, Actor `0x57` `0x080CFF78`) - 5-panel sequential Eleball beam (`Atk 0x7C` `0x080E6AD0`, ticks 6/9/12/14/17, sparkless `0xFE`, SFX `0x97`)

local collision = require("../../rules/collision")
local hitbox = require("../../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")
local statuses = require("../../rules/status")

local proj = {}


local SPR: { [number]: SpriteAsset } = {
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

local SHOCKWAVE_SPR = asset.sprite("shockwave") -- 10-00
local ZAPRING_SPR = asset.sprite("zapring") -- 10-03
local FIREBALL_SPR = asset.sprite("spikey-fireball") -- 10-0d
local ELEM_WAVE_SPR = asset.sprite("element-wave") -- 10-3b
local SENSOR_BEAM_SPR = asset.sprite("sensor-beam") -- 10-46
local WARP_RING_SPR = asset.sprite("immobilized") -- 14-09

local FX = {
    warp_in = new.effect { sprite = WARP_RING_SPR, anim = 5, palette = 0, steps = 4 }, -- EffectObj[0] 0x07 (14-09 anim 5)
    warp_out = new.effect { sprite = WARP_RING_SPR, anim = 4, palette = 0, steps = 4 }, -- EffectObj[0] 0x06 (14-09 anim 4)
    spikey_in = new.effect { sprite = WARP_RING_SPR, anim = 3, palette = 0, steps = 4 }, -- SimpleFx 0x05
    spikey_out = new.effect { sprite = WARP_RING_SPR, anim = 2, palette = 0, steps = 4 }, -- EffectObj[0] 0x04 (14-09 anim 2)
    long_slash = new.effect { sprite = asset.sprite("sword-slash"), anim = 1, palette = 0, steps = 15 }, -- EffectObj[0] 0x28 (0c-0c anim 1)
    heat_blast = new.effect { sprite = asset.sprite("heat-blast"), anim = 0, palette = 0, steps = 36 }, -- EffectObj[0] 0x10 (0c-15 anim 0)
    spore = new.effect { sprite = asset.sprite("spice-powder"), anim = 0, palette = 0, steps = 15 }, -- EffectObj[0] 0x37 (10-11 anim 0)
    eleball_beam = new.effect { sprite = asset.sprite("scuttlst-beam"), anim = 0, palette = 0, steps = 50 }, -- 10-47 anim 0 (50t)
}

local SFX = {
    fall = asset.sound("metagel-fall"), -- 0xDA
    appear = asset.sound("appear"), -- 0x92
    shockwave = asset.sound("shockwave"), -- 0x7A
    zapring = asset.sound("zapring"), -- 0xB0
    flame = asset.sound("spikey-shot"), -- 0xFC
    heat_blast = asset.sound("heat-blast"), -- 0xA9
    sword = asset.sound("sword-swing"), -- 0x75
    wave_step = asset.sound("wave-step"), -- 0xB3
    spice_bloom = asset.sound("spice-bloom"), -- 0x10D (0x0E + 0xFF)
    claw = asset.sound("momogra-claw"), -- 0x10B (0x0C + 0xFF)
    sensor = asset.sound("sensor-beam"), -- 0x8D
    nobeam = asset.sound("nobeam"), -- 0x97
}

-- ROM 0x080C6FE0 (read in reverse index 6..0 at 0x080C6F6C..0x080C6F90):
-- clockwise 7-panel ring around Mushy starting from top-back (-1, -1), skipping MegaMan's (-1, 0).
local MUSHY_SWEEP: { { number } } = {
    { -1, -1 },
    { 0, -1 },
    { 1, -1 },
    { 1, 0 },
    { 1, 1 },
    { 0, 1 },
    { -1, 1 },
}

-- ROM 0x080E6BD4: Scuttlst (Eleball) 5-panel sequential beam trigger ticks.
local SCUTTLST_BEAM_TICKS: { number } = { 6, 9, 12, 14, 17 }

local function dim_effect(pos: Vec3, fx: Effect, flip: number?): Object?
    local o = if flip ~= nil then battle.effect(pos, fx, flip) else battle.effect(pos, fx)
    if o then
        o.run_while_dimmed = true
    end
    return o
end

local function dim_hitbox(owner: Object, spec: HitboxSpec)
    hitbox.dim(owner, spec)
end

type VirusState = { tier: number, wave_done: boolean }

-- Projectile owners are the active virus controllers. The selected tier is
-- stable while their waves, beams and shots are being spawned.
local function tier_index(me: Object): number
    local ctrl = me.related1
    return if ctrl and ctrl.active then (ctrl.state :: VirusState).tier + 1 else 1
end

local WAVE_INTERVAL = { 23, 15, 10, 8 } -- 0x080BCCB8
local RING_STATUS = { statuses.paralyze_90, statuses.paralyze_140, statuses.paralyze_190, statuses.paralyze_190 }
local FIRE_SPLASH = { regions.region_03, regions.region_0e, regions.region_05, regions.ring } -- 0x080D840C
local WAVE_PALETTE = { 1, 0, 0, 3 } -- 0x080E36C4 in Saito element order
local EYE_DY = { 0, -1, 1, 0 } -- 0x080CC6D4
local EYE_ANIM = { 0, 1, 2, 0 }
local EYE_STATUS = { statuses.paralyze_90, statuses.paralyze_140, statuses.paralyze_140, statuses.paralyze_190 }
proj.EYE_DY = EYE_DY

-- =============================================================================
-- 1. Mettaur ShockWave (A6BE Atk[0x1B] `0x080D8AE0..0x080D8C6E`):
--    Sprite `10-00` anim 0 (28t), `shadow = "with_sprite"`, `set_flip(alliance ^ 1)`,
--    `SFX 0x7A`, advances at a tier-dependent interval across solid panels,
--    disarming each cell on first hit while continuing propagation until hole/edge.
-- =============================================================================
type MettaurWaveState = { tick: number, spawned_next: boolean }

local METTAUR_WAVE_KIND: Kind
METTAUR_WAVE_KIND = new.kind {
    id = "viruses/virus-mettaur-wave",
    pool = "attack",
    state = { tick = "u8", spawned_next = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            local ctrl = me.related1
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                if ctrl and ctrl.active then
                    (ctrl.state :: VirusState).wave_done = true
                end
                me:free()
                return
            end
            local s = me.state :: MettaurWaveState
            me.visible = true
            local sp = me.sprite
            sp:load(SHOCKWAVE_SPR)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.element = 0
            s.tick = 0
            s.spawned_next = false
            if not me:create_collision() then
                if ctrl and ctrl.active then
                    (ctrl.state :: VirusState).wave_done = true
                end
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.shock)
            me.collision:set_region(regions.single)
            me.collision:present()
            field.highlight(me.panel_x, me.panel_y)
            battle.play_sound(SFX.shockwave)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            local ctrl = me.related1
            local s = me.state :: MettaurWaveState
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                if not s.spawned_next and ctrl and ctrl.active then
                    (ctrl.state :: VirusState).wave_done = true
                end
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            s.tick += 1
            if not s.spawned_next and s.tick >= WAVE_INTERVAL[tier_index(me)] then
                s.spawned_next = true
                local nx = me.panel_x + me.facing
                if field.valid(nx, me.panel_y) and field.solid(nx, me.panel_y) then
                    local nxt = battle.spawn(METTAUR_WAVE_KIND)
                    if nxt then
                        nxt.panel_x, nxt.panel_y = nx, me.panel_y
                        nxt.alliance, nxt.flip = me.alliance, me.flip
                        nxt.related1 = ctrl
                        nxt.run_while_dimmed = true
                        nxt:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    elseif ctrl and ctrl.active then
                        (ctrl.state :: VirusState).wave_done = true
                    end
                elseif ctrl and ctrl.active then
                    (ctrl.state :: VirusState).wave_done = true
                end
            end
            if s.tick >= 28 then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            c:present()
            if c.region ~= nil then
                field.highlight(me.panel_x, me.panel_y)
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

-- =============================================================================
-- 2. Bunny ZapRing (A6BE Atk[0x0D] `0x080D71C8..0x080D72C2`):
--    Sprite `10-03` anim 0, `shadow = "with_sprite"`, `z = 16px`, continuous
--    `vx = facing * 8px/t`, Elec, `hit_mod = 0`, status by tier (0x080D71A0).
-- =============================================================================
local BUNNY_ZAPRING_KIND = new.kind {
    id = "viruses/virus-bunny-zapring",
    pool = "attack",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(ZAPRING_SPR)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            me.element = 3 -- elec
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 0)
            me.collision:set_hit_effect(sparks.elec)
            me.collision.status_base = RING_STATUS[tier_index(me)]
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x08_0000), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

-- =============================================================================
-- 3. Spikey Fireball / HeatShot (A6BE Atk[0x15] `0x080D82E0..0x080D841C`):
--    `z = 32px` (`0x20_0000`), continuous `vx = facing * 0x000D_5555` (`13.33px/t`),
--    Fire (`element = 1`), `hit_mod = 3`, `sparks.fire`. On contact (`0x080D838E`),
--    bursts `0c-15` + `SFX 0xA9` on hit panel and the tier's splash region.
-- =============================================================================
local SPIKEY_FIREBALL_KIND = new.kind {
    id = "viruses/virus-spikey-fireball",
    pool = "attack",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(FIREBALL_SPR)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x20_0000)
            me.element = 1 -- fire
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(nil)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                -- The direct hit has already resolved. Only the splash uses this region.
                local hx, hy = field.center(me.panel_x, me.panel_y)
                dim_effect(Vec3.new(hx, hy, 0), FX.heat_blast)
                battle.play_sound(SFX.heat_blast)
                local splash = FIRE_SPLASH[tier_index(me)]
                for _, offset in splash.panels or {} do
                    local x = me.panel_x + me.facing * offset[1]
                    local y = me.panel_y + offset[2]
                    if field.valid(x, y) then
                        local cx, cy = field.center(x, y)
                        dim_effect(Vec3.new(cx, cy, 0x10_0000), FX.heat_blast)
                    end
                end
                dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 1,
                    z = 0x20_0000,
                    region = splash,
                    hit_effect = sparks.fire,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x000D_5555), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

-- =============================================================================
-- 5. Jelly 3-Row Elemental Wave (A6BE Atk[0x6B] `0x080E35F8..0x080E3782`):
--    Sprite `10-3b` anim 0 (25t), palette by element, `shadow = "with_sprite"`,
--    `set_flip(alliance)` (`0x080E365E`), `SFX 0xB3` on each step, 20t/panel across solid panels,
--    stops propagating on first hit (`0x080E36DA`).
-- =============================================================================
type JellyWaveState = { tick: number, hit_stopped: boolean, spawned_next: boolean }

local JELLY_WAVE_KIND: Kind
JELLY_WAVE_KIND = new.kind {
    id = "viruses/virus-jelly-wave",
    pool = "attack",
    state = { tick = "u8", hit_stopped = "bool", spawned_next = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: JellyWaveState
            me.visible = true
            local sp = me.sprite
            sp:load(ELEM_WAVE_SPR)
            sp.shadow = "with_sprite"
            sp.palette = WAVE_PALETTE[me.element]
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            s.tick = 0
            s.hit_stopped = false
            s.spawned_next = false
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.of_element(me.element))
            me.collision:set_region(regions.single)
            me.collision:present()
            field.highlight(me.panel_x, me.panel_y)
            battle.play_sound(SFX.wave_step)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: JellyWaveState
            if c.hit_flags ~= 0 then
                s.hit_stopped = true
                c:set_region(nil)
            end
            s.tick += 1
            if not s.spawned_next and not s.hit_stopped and s.tick >= 20 then
                s.spawned_next = true
                local nx = me.panel_x + me.facing
                if field.valid(nx, me.panel_y) and field.solid(nx, me.panel_y) then
                    local nxt = battle.spawn(JELLY_WAVE_KIND)
                    if nxt then
                        nxt.panel_x, nxt.panel_y = nx, me.panel_y
                        nxt.alliance, nxt.flip = me.alliance, me.flip
                        nxt.element = me.element
                        nxt.run_while_dimmed = true
                        nxt:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    end
                end
            end
            if s.tick >= 25 then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            c:present()
            if c.region ~= nil then
                field.highlight(me.panel_x, me.panel_y)
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

-- =============================================================================
-- 8. KillrEye Sensor Beam Segment (A6BE Atk[0x7D] `0x080E6C54..0x080E6DD4`):
--    Sprite `10-46` anim 0, `shadow = "with_sprite"`, `set_flip(alliance)` (`0x080E6C8A`),
--    `z = 16px`, propagates 1 panel forward on frame `f2` (`[0x01]`, 2 ticks),
--    Elec `piercing_break`, `hit_mod = 0`, `paralyze_90`, disarms on first hit,
--    and gives each segment its own `64t` timer (`0x080E6D8C`).
-- =============================================================================
type KillrBeamState = { prop_wait: number, life: number }

local KILLREYE_BEAM_KIND: Kind
KILLREYE_BEAM_KIND = new.kind {
    id = "viruses/virus-killreye-beam",
    pool = "attack",
    state = { prop_wait = "u8", life = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: KillrBeamState
            me.visible = true
            local sp = me.sprite
            sp:load(SENSOR_BEAM_SPR)
            sp.shadow = "with_sprite"
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = EYE_ANIM[tier_index(me)], 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            me.element = 3 -- elec
            s.prop_wait = 2
            s.life = 64
            if not me:create_collision() then
                me:free()
                return
            end
            local c = me.collision
            me:setup_collision(collision.piercing_break, collision.hits_navis, 0)
            c:set_region(regions.single)
            c:set_hit_effect(sparks.elec)
            c.status_base = EYE_STATUS[tier_index(me)]
            c:present()
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                c:present()
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: KillrBeamState
            if s.prop_wait > 0 then
                s.prop_wait -= 1
                if s.prop_wait == 0 then
                    local nx, ny = me.panel_x + me.facing, me.panel_y + EYE_DY[tier_index(me)]
                    if field.valid(nx, ny) then
                        local seg = battle.spawn(KILLREYE_BEAM_KIND)
                        if seg then
                            seg.panel_x, seg.panel_y = nx, ny
                            seg.related1 = me.related1
                            seg.alliance, seg.flip = me.alliance, me.flip
                            seg.run_while_dimmed = true
                            seg:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        end
                    end
                end
            else
                s.life -= 1
                if s.life <= 0 then
                    c:set_region(nil)
                    me.visible = false
                    c:present()
                    me:set_lifecycle("destroy")
                    return
                end
            end
            me:update_sprite_while_dimmed()
            c:present()
        else
            me:destroy()
        end
    end,
}


proj.SPR = SPR
proj.FX = FX
proj.SFX = SFX
proj.MUSHY_SWEEP = MUSHY_SWEEP
proj.SCUTTLST_BEAM_TICKS = SCUTTLST_BEAM_TICKS
proj.dim_effect = dim_effect
proj.dim_hitbox = dim_hitbox
proj.METTAUR_WAVE_KIND = METTAUR_WAVE_KIND
proj.BUNNY_ZAPRING_KIND = BUNNY_ZAPRING_KIND
proj.SPIKEY_FIREBALL_KIND = SPIKEY_FIREBALL_KIND
proj.JELLY_WAVE_KIND = JELLY_WAVE_KIND
proj.KILLREYE_BEAM_KIND = KILLREYE_BEAM_KIND

return proj
