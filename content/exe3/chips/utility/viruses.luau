--!strict
-- EXE3 All 9 Virus-Breeder Summon Chips (A6BE Family 0x1F `0x0804752A`, VirusDimParamTable `0x08047494`,
-- Base Damage Table `0x0800D764` + BugFrag Feed Table `0x0800D78A`):
--   1. Mettaur  (0x0A6, sub=0, `04-01`, Actor `0x16` `0x080BC940`) - ShockWave (`10-00`, `Atk 0x1B` `0x080D8AE0`, 23t/panel, SFX `0x7A`)
--   2. Bunny    (0x0A7, sub=1, `04-0a`, Actor `0x22` `0x080BF5A0`) - Elec ZapRing (`10-03`, `Atk 0x0D` `0x080D71C8`, 10px/t, paralyze_90, SFX `0xB0`)
--   3. Spikey   (0x0BA, sub=3, `04-09`, Actor `0x23` `0x080BF90C`) - Fire HeatShot (`Atk 0x15` `0x080D82E0`, 13.33px/t at z=32px, +1 behind splash `0c-15` + SFX `0xA9`)
--   4. Swordy   (0x0B9, sub=2, `04-04`, Actor `0x25` `0x080C01B0`) - LongSwrd slash (`0x080C047C`, Region `0x02`, `0c-0c` anim 1, sparkless `0xFE`, SFX `0x75`)
--   5. Jelly    (0x0BC, sub=5, `04-07`, Actor `0x4A` `0x080CB95C`) - 3-row Aqua Wave (`10-3b`, `Atk 0x6B` `0x080E35F8`, 20t/panel across y=1..3, SFX `0xB3`)
--   6. Mushy    (0x0BB, sub=4, `04-0d`, Actor `0x3D` `0x080C6CF4`) - 7-panel clockwise Wood spore sweep (`10-11` anim 0, 10t/panel, confuse, SFX `0x10D`)
--   7. Momogra  (0x04D, sub=7, `04-17`, Actor `0x49` `0x080CB6E8`) - Mound emerge & forward claw (`0x080CB874`, `set_flip(alliance)`, Null heavy hit)
--   8. KillrEye (0x0BD, sub=6, `04-16`, Actor `0x4D` `0x080CC3C4`) - 64t propagating Sensor Beam (`10-46`, `Atk 0x7E/0x7D` `0x080E6C54`, 2t/panel, piercing_break + paralyze_90, SFX `0x8D` every 16t)
--   9. Scuttlst (0x04C, sub=8, `04-12`, Actor `0x57` `0x080CFF78`) - 5-panel sequential Eleball beam (`Atk 0x7C` `0x080E6AD0`, ticks 6/9/12/14/17, sparkless `0xFE`, SFX `0x97`)

local collision = require("../../rules/collision")
local dimming_chips = require("@exelib/dimming")
local hitbox = require("../../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../../lib/sparks")
local statuses = require("../../rules/status")

local viruses = {}

local SOLID_PANEL = 0x10
local OCCUPIED_PANEL = 0x3F880080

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
    spikey_out = new.effect { sprite = WARP_RING_SPR, anim = 2, palette = 0, steps = 4 }, -- EffectObj[0] 0x04 (14-09 anim 2)
    long_slash = new.effect { sprite = asset.sprite("sword-slash"), anim = 1, palette = 0, steps = 15 }, -- EffectObj[0] 0x28 (0c-0c anim 1)
    heat_blast = new.effect { sprite = asset.sprite("heat-blast"), anim = 0, palette = 0, steps = 36 }, -- EffectObj[0] 0x10 (0c-15 anim 0)
    spore = new.effect { sprite = asset.sprite("spice-powder"), anim = 0, palette = 0, steps = 15 }, -- EffectObj[0] 0x37 (10-11 anim 0)
    eleball_beam = new.effect { sprite = asset.sprite("scuttlst-beam"), anim = 0, palette = 0, steps = 18 }, -- 10-47 anim 0
}

local SFX = {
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
-- clockwise 7-panel ring around Mushy starting from top-back (-1, -1).
local MUSHY_SWEEP: { { number } } = {
    { -1, -1 },
    { -1, 0 },
    { -1, 1 },
    { 0, 1 },
    { 1, 1 },
    { 1, 0 },
    { 1, -1 },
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

type VirusState = {
    vkind: number,
    stage: number,
    sub_tick: number,
    step_idx: number,
    firing: number,
    wave_done: boolean,
}

-- =============================================================================
-- 1. Mettaur ShockWave (A6BE Atk[0x1B] `0x080D8AE0..0x080D8C6E`):
--    Sprite `10-00` anim 0 (28t), `shadow = "with_sprite"`, `set_flip(alliance ^ 1)`,
--    `SFX 0x7A`, advances every 23t (`0x080BCCB8[0] = 0x17`) across solid panels,
--    disarming each cell on first hit while continuing propagation until hole/edge.
-- =============================================================================
type MettaurWaveState = { tick: number, spawned_next: boolean }

local METTAUR_WAVE_KIND: Kind
METTAUR_WAVE_KIND = new.kind {
    id = "utility/virus-mettaur-wave",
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
            if not s.spawned_next and s.tick >= 23 then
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
--    `vx = facing * 10px/t` (`0x080D7190[0] = 0x0A`), Elec, `hit_mod = 0`, `paralyze_90`.
-- =============================================================================
local BUNNY_ZAPRING_KIND = new.kind {
    id = "utility/virus-bunny-zapring",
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
            me.collision.status_base = statuses.paralyze_90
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
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x0A_0000), p.y, p.z)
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
--    bursts `0c-15` + `SFX 0xA9` on hit panel AND 1 panel behind (`Region 0x03`: `+1, 0`)!
-- =============================================================================
local SPIKEY_FIREBALL_KIND = new.kind {
    id = "utility/virus-spikey-fireball",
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
            me.collision:set_hit_effect(sparks.fire)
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
                -- ROM 0x080D838E..0x080D83E6: burst `0c-15` on hit panel + secondary `Region 0x03` (`+facing, 0`) blast!
                local hx, hy = field.center(me.panel_x, me.panel_y)
                dim_effect(Vec3.new(hx, hy, 0), FX.heat_blast)
                battle.play_sound(SFX.heat_blast)
                local bx = me.panel_x + me.facing
                if field.valid(bx, me.panel_y) then
                    local bcx, bcy = field.center(bx, me.panel_y)
                    dim_effect(Vec3.new(bcx, bcy, 0x10_0000), FX.heat_blast)
                    dim_hitbox(me, {
                        panel_x = bx,
                        panel_y = me.panel_y,
                        element = 1,
                        z = 0x20_0000,
                        region = regions.single,
                        hit_effect = sparks.fire,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                end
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
--    Sprite `10-3b` anim 0 (25t), `palette = 0` (Aqua), `shadow = "with_sprite"`,
--    `set_flip(alliance)` (`0x080E365E`), `SFX 0xB3` on each step, 20t/panel across solid panels,
--    stops propagating on first hit (`0x080E36DA`).
-- =============================================================================
type JellyWaveState = { tick: number, hit_stopped: boolean, spawned_next: boolean }

local JELLY_WAVE_KIND: Kind
JELLY_WAVE_KIND = new.kind {
    id = "utility/virus-jelly-wave",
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
            sp.palette = 0
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.element = 2 -- aqua (BN3 `0x080CBB3C[0] = 0x03`)
            s.tick = 0
            s.hit_stopped = false
            s.spawned_next = false
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.aqua)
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
--    stays visible until parent controller's 64t firing window expires.
-- =============================================================================
type KillrBeamState = { prop_wait: number }

local KILLREYE_BEAM_KIND: Kind
KILLREYE_BEAM_KIND = new.kind {
    id = "utility/virus-killreye-beam",
    pool = "attack",
    state = { prop_wait = "u8" },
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
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            me.element = 3 -- elec
            s.prop_wait = 2
            if not me:create_collision() then
                me:free()
                return
            end
            local c = me.collision
            me:setup_collision(collision.piercing_break, collision.hits_navis, 0)
            c:set_region(regions.single)
            c:set_hit_effect(sparks.elec)
            c.status_base = statuses.paralyze_90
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
            local ctrl = me.related1
            local keep_alive = not battle.over()
                and ctrl ~= nil
                and ctrl.active
                and ctrl.lifecycle == "update"
                and (ctrl.state :: VirusState).firing > 0
            if not keep_alive then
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
                    local nx = me.panel_x + me.facing
                    if field.valid(nx, me.panel_y) then
                        local seg = battle.spawn(KILLREYE_BEAM_KIND)
                        if seg then
                            seg.panel_x, seg.panel_y = nx, me.panel_y
                            seg.alliance, seg.flip = me.alliance, me.flip
                            seg.related1 = ctrl
                            seg.run_while_dimmed = true
                            seg:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        end
                    end
                end
            end
            me:update_sprite_while_dimmed()
            c:present()
        else
            me:destroy()
        end
    end,
}

local function restore_user(me: Object)
    me.visible = false
    local s = me.state :: VirusState
    s.firing = 0
    local user = me.related1 or battle.player(me.alliance)
    if user then
        dimming.show_user(user)
    end
end

local function finish_summon(obj: Object)
    restore_user(obj)
    dimming_chips.done(obj)
end

local function set_virus_anim(obj: Object, anim: number)
    obj.anim, obj.anim_loaded = anim, 0xFF
end

local function any_summon_projectiles(alliance: number): boolean
    for _, o in field.all_objects() do
        if o.active and o.alliance == alliance and o.pool == "attack" and o.run_while_dimmed then
            return true
        end
    end
    return false
end

local VIRUS_CTRL = new.kind {
    id = "utility/virus-controller",
    pool = "effect",
    state = {
        vkind = "u8",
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
                        dimming.hide_user(user)
                        ux, uy = user.panel_x, user.panel_y
                    end
                    local sx, sy = ux + obj.facing, uy
                    local req_solid = if vk == 4 or vk == 8 then 0 else SOLID_PANEL
                    local can_spawn = field.valid(sx, sy) and field.check(sx, sy, req_solid, OCCUPIED_PANEL)
                    if field.valid(sx, sy) then
                        obj.panel_x, obj.panel_y = sx, sy
                    else
                        obj.panel_x, obj.panel_y = ux, uy
                    end

                    local sp = obj.sprite
                    sp:load(SPR[vk] or SPR[1])
                    -- ROM `0x080BF942` (Spikey) & `0x080C01E6` (Swordy) use `"with_sprite"`; all other 7 use `"ground"`!
                    sp.shadow = if vk == 3 or vk == 4 then "with_sprite" else "ground"
                    sp.palette = 0
                    sp:set_flip(bit32.bxor(obj.alliance, 1))
                    obj:set_coordinates_from_panel()
                    obj.pos = Vec3.new(obj.pos.x, obj.pos.y, 0)
                    obj.visible = field.valid(sx, sy)

                    local init_anim = if vk == 1
                        then 3
                        elseif vk == 2 or vk == 6 then 1
                        elseif vk == 7 then 2
                        else 0
                    set_virus_anim(obj, init_anim)
                    battle.play_sound(SFX.appear)
                    if obj.visible and (vk == 2 or vk == 6) then
                        local rz = if vk == 2 then 0x10_0000 else 0x0A_0000
                        dim_effect(Vec3.new(obj.pos.x, obj.pos.y, rz), FX.warp_in)
                    end

                    s.stage = if can_spawn then 1 else 99
                    s.sub_tick = 0
                    s.step_idx = 0
                    s.firing = 0
                    s.wave_done = false
                    obj.phase_init = 4
                end

                local dmg_word = int.u32(bit32.bor(obj.damage, bit32.lshift(obj.stamina, 16)))

                -- Stage 99: Blocked / off-field fizzle (`0x080BC9B4`, `0x080BF6E6`, `0x080BFA20`, etc.).
                if s.stage == 99 then
                    s.sub_tick += 1
                    if s.sub_tick >= 16 then
                        if obj.visible then
                            local fx = if vk == 3 then FX.spikey_out else FX.warp_out
                            local rz = if vk == 3 then 0x20_0000 elseif vk == 2 then 0x10_0000 else 0x0A_0000
                            dim_effect(Vec3.new(obj.pos.x, obj.pos.y, rz), fx)
                        end
                        finish_summon(obj)
                        return
                    end
                    obj:update_sprite_while_dimmed()
                    return
                end

                -- =============================================================
                -- 1. Mettaur (`0x080BCA08`..`0x080BCC50`)
                -- =============================================================
                if vk == 1 then
                    if s.stage == 1 then
                        -- 12t appear + 3t settle -> 30t anim 4 (`0x080BCAEC`)
                        s.sub_tick += 1
                        if s.sub_tick == 15 then
                            set_virus_anim(obj, 4)
                        elseif s.sub_tick >= 45 then
                            set_virus_anim(obj, 1)
                            s.stage = 2
                            s.sub_tick = 0
                        end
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
                        if s.wave_done and not any_summon_projectiles(obj.alliance) then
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
                        s.sub_tick += 1
                        if s.sub_tick == 8 then
                            set_virus_anim(obj, 0)
                        elseif s.sub_tick >= 38 then
                            set_virus_anim(obj, 3)
                            s.stage = 2
                            s.sub_tick = 0
                        end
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
                        if s.sub_tick >= 20 and not any_summon_projectiles(obj.alliance) then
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
                        s.sub_tick += 1
                        if s.sub_tick >= 30 then
                            set_virus_anim(obj, 1)
                            s.stage = 2
                            s.sub_tick = 0
                        end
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
                        if s.sub_tick >= 20 and not any_summon_projectiles(obj.alliance) then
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
                        -- 16t appear + 30t ready (`0x080C0278..0x080C02CE`)
                        s.sub_tick += 1
                        if s.sub_tick >= 46 then
                            set_virus_anim(obj, 2)
                            s.stage = 2
                            s.sub_tick = 0
                        end
                    elseif s.stage == 2 then
                        -- 80t (`0x50`) anim 2; slashes LongSwrd (`Region 0x02`) at tick 25 (`remaining == 55` at `0x080C03B8`)!
                        s.sub_tick += 1
                        if s.sub_tick == 25 then
                            battle.play_sound(SFX.sword)
                            local tx, ty = obj.panel_x + obj.facing, obj.panel_y
                            if field.valid(tx, ty) then
                                local cx, cy = field.center(tx, ty)
                                dim_effect(Vec3.new(cx, cy, 0), FX.long_slash, obj.alliance)
                                dim_hitbox(obj, {
                                    panel_x = tx,
                                    panel_y = ty,
                                    element = 0,
                                    z = 0,
                                    region = regions.long,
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
                        -- 16t appear -> 50t anim 1 (`0x080CBB6C`)
                        s.sub_tick += 1
                        if s.sub_tick == 16 then
                            set_virus_anim(obj, 1)
                        elseif s.sub_tick >= 66 then
                            set_virus_anim(obj, 3)
                            -- Spawn 3 Aqua Tsunami Waves across ALL 3 rows (`y = 1, 2, 3`) at `0x080CBBA8..0x080CBBBC`!
                            local wx = obj.panel_x + obj.facing
                            for py = 1, 3 do
                                if field.valid(wx, py) and field.solid(wx, py) then
                                    local w = battle.spawn(JELLY_WAVE_KIND)
                                    if w then
                                        w.panel_x, w.panel_y = wx, py
                                        w.alliance, w.flip = obj.alliance, obj.flip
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
                        -- 44t (`0x2C`) wait (`0x080CBC2A`) + wait for active waves to finish
                        s.sub_tick += 1
                        if s.sub_tick >= 44 and not any_summon_projectiles(obj.alliance) then
                            finish_summon(obj)
                            return
                        end
                    end

                -- =============================================================
                -- 6. Mushy (`0x080C6DB0`..`0x080C70B0`)
                -- =============================================================
                elseif vk == 6 then
                    if s.stage == 1 then
                        -- 4t anim 1 -> 5t anim 2 -> 20t anim 0 (`0x080C6DD8..0x080C6E30`)
                        s.sub_tick += 1
                        if s.sub_tick == 4 then
                            set_virus_anim(obj, 2)
                        elseif s.sub_tick == 9 then
                            set_virus_anim(obj, 0)
                        elseif s.sub_tick >= 29 then
                            set_virus_anim(obj, 3)
                            s.stage = 2
                            s.sub_tick = 0
                        end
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
                                        status = statuses.confuse,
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
                        -- 12t (`0x0C`) dirt mound (`anim 2`, `0x080CB79E`)
                        s.sub_tick += 1
                        if s.sub_tick >= 12 then
                            -- ROM `0x080CB87C`: `04-17` faces right at `hflip = 0`, so set `set_flip(alliance)` on emerge!
                            obj.sprite:set_flip(obj.alliance)
                            set_virus_anim(obj, 3)
                            s.stage = 2
                            s.sub_tick = 0
                        end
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
                        -- 16t appear + 10t ready -> 4t anim 7 (`0x080CC604..0x080CC66E`)
                        s.sub_tick += 1
                        if s.sub_tick == 26 then
                            set_virus_anim(obj, 7)
                        elseif s.sub_tick >= 30 then
                            s.firing = 64 -- ROM `0x080E6E0E`: `0x40` = 64t Sensor beam duration
                            battle.play_sound(SFX.sensor)
                            local bx = obj.panel_x + obj.facing
                            if field.valid(bx, obj.panel_y) then
                                local seg = battle.spawn(KILLREYE_BEAM_KIND)
                                if seg then
                                    seg.panel_x, seg.panel_y = bx, obj.panel_y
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
                        -- 16t appear + 10t ready (`0x080D004E..0x080D0094`) -> 26t (`0x1A`) anim 2 windup (`0x080D0188`)
                        s.sub_tick += 1
                        if s.sub_tick == 26 then
                            set_virus_anim(obj, 2)
                        elseif s.sub_tick >= 52 then
                            battle.play_sound(SFX.nobeam) -- ROM `0x080E6B4C`: `SFX 0x97`
                            s.stage = 2
                            s.sub_tick = 0
                            s.step_idx = 0
                        end
                    elseif s.stage == 2 then
                        -- 60t (`0x3C`) hold (`0x080D01F6`) while `Atk 0x7C` sweeps 5 forward panels at ticks 6/9/12/14/17!
                        s.sub_tick += 1
                        if s.step_idx < 5 and s.sub_tick >= SCUTTLST_BEAM_TICKS[s.step_idx + 1] then
                            s.step_idx += 1
                            local tx = obj.panel_x + s.step_idx * obj.facing
                            local ty = obj.panel_y
                            if field.valid(tx, ty) then
                                local cx, cy = field.center(tx, ty)
                                dim_effect(Vec3.new(cx, cy, 0x10_0000), FX.eleball_beam, bit32.bxor(obj.alliance, 1))
                                dim_hitbox(obj, {
                                    panel_x = tx,
                                    panel_y = ty,
                                    element = 0,
                                    z = 0x10_0000,
                                    region = regions.single,
                                    hit_effect = nil, -- ROM `0x080E6BCC`: spark `0xFE` (none)
                                    target = collision.hits_navis,
                                    self_type = collision.attack,
                                    damage = obj.damage,
                                    stamina = obj.stamina,
                                    hit_mod = 3,
                                })
                            end
                        end
                        if s.sub_tick >= 60 then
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
