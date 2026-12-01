--!strict
-- EXE3 Version-Exclusive Giga Chips (10 chips, ROM-verified against A6BE `bn3.gba` & A3XE `bn3b.gba`):
--   White (`version = "white"`): navrcycl, bass, serenade, balance, alpharmsg (AlphArmΣ)
--   Blue  (`version = "blue"`):  foldrbak, deltaray, darkaura, alpharmom (AlphArmΩ), bass-137 (Bass+)
-- Note: DarkHole / DarkLicense requirement (ROM 0x080B595C) for darkaura, bass, serenade, bass-137
-- and single-global NavRcycl recording/substitution are enforced in `rules/init.luau`.

local anims = require("../lib/anims")
local api = require("../rules/api")
local barriers = require("../lib/barriers")
local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local navi_helpers = require("./navis/helpers")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")

local SOLID_PANEL = 0x10
local ENEMY_OCCUPANT: { [number]: number } = { [0] = 0x0020_0000, [1] = 0x0040_0000 }

-- ROM `0x080EC2F4`: AlphaArmΣ wide 3-row fan beam (column ahead + top/bottom of next 2 columns).
local ALPHA_FAN_REGION = new.region {
    panels = {
        { 0, 0 },
        { 0, -1 },
        { 0, 1 },
        { 1, -1 },
        { 1, 1 },
        { 2, -1 },
        { 2, 1 },
    },
}

local SPR = {
    bass = asset.sprite("bass"), -- 08-12
    serenade = asset.sprite("serenade"), -- 08-11
    protoman = asset.sprite("protoman"), -- 08-09
    alpha_arm = asset.sprite("alpha-arm"), -- 08-07
    bass_burst = asset.sprite("bass-burst"), -- 10-50
    bass_breaker = asset.sprite("bass-breaker"), -- 10-51
    alpha_shot = asset.sprite("alpha-shot"), -- 10-5c
    alpha_fist = asset.sprite("alpha-fist"), -- 10-5d
    impact = asset.sprite("impact"), -- 14-01
}

local FX = {
    blast = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 20 },
    slash = new.effect { sprite = asset.sprite("sword-slash"), anim = 0, palette = 0, steps = 15 },
    delta_triangle = new.effect { sprite = SPR.protoman, anim = 7, palette = 0, steps = 6 },
    lightning = new.effect { sprite = asset.sprite("lightning"), anim = 0, palette = 0, steps = 14 },
    puff = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 12 },
    blank_puff = new.effect { sprite = asset.sprite("small-puff"), anim = 0, palette = 0, steps = 10 },
}

local SFX = {
    appear = asset.sound("appear"), -- 0x92
    fade = asset.sound("fade"), -- 0x93
    burst = asset.sound("burst"), -- 0x94
    blast = asset.sound("hit-bomb"), -- 0x76
    sword = asset.sound("sword-swing"), -- 0x75
    warp = asset.sound("warp"), -- 0xA8
    dark_hole = asset.sound("dark-hole"), -- 0x8F
    bass_burst = asset.sound("bass-burst"), -- 0xE0
    checkmate = asset.sound("checkmate"), -- 0xB2
    lightning = asset.sound("lightning"), -- 0xBB
    plasma = asset.sound("plasma-spark"), -- 0xBC
    drill_erupt = asset.sound("drill-erupt"), -- 0xF3
    foldrbak = asset.sound("foldrbak"), -- 0x120
    delta_finish = asset.sound("program-advance"), -- 0xDF
    omega_impact = asset.sound("damage-bonus"), -- 0xED (`bn3b` `0x080EC5E4` / `0x080EC6D2`)
    arrive = asset.sound("arrive"), -- 0xB6
}

local function dim_hitbox(owner: Object, spec: HitboxSpec)
    navi_helpers.dim_hitbox(owner, spec)
end

local function check_alpharm_spawn(me: Object): boolean
    -- ROM `0x080D46F8` + `0x080D4AEA`: spawns at `(2, 2)` (Side 0) / `(5, 2)` (Side 1),
    -- requiring solid panel free of opponent actors/obstacles!
    local ax = if me.alliance == 0 then 2 else 5
    me.panel_x, me.panel_y = ax, 2
    return field.valid(ax, 2) and field.check(ax, 2, SOLID_PANEL, navi_helpers.ENEMY_OR_OBJECT_MASK[me.alliance])
end

local function appear_alpharm(me: Object): boolean
    if me.phase_init == 0 then
        me.visible = false
        me.panel_x = if me.alliance == 0 then 2 else 5
        me.panel_y = 2
        battle.shake_camera(1, 20)
        me.timer = 0
        me.phase_init = 4
    end
    local t = me.timer
    if t == 20 then
        local sp = me.sprite
        sp:load(SPR.alpha_arm)
        sp.shadow = "with_sprite"
        sp.palette = 0
        sp:set_flip(bit32.bxor(me.alliance, 1))
        me:set_coordinates_from_panel()
        me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
        me.visible = true
        me.anim, me.anim_loaded = 7, 0xFF
        sp.alpha = 0
        sp.color_shader = bit32.lshift(0x1F, 10)
        battle.play_sound(SFX.appear)
    elseif t > 20 and t < 26 then
        me.sprite.alpha = (t - 20) * 3
    elseif t == 26 then
        me.sprite.alpha = nil
    elseif t > 26 then
        local lvl = math.clamp(0x1F - (t - 26), 0, 0x1F)
        me.sprite.color_shader = bit32.lshift(lvl, 10)
    end
    if me.visible then
        me:update_sprite_while_dimmed()
    end
    me.timer = t + 1
    if me.timer >= 58 then
        me.sprite.alpha = nil
        me.sprite.color_shader = 0
        return true
    end
    return false
end

local function end_giga_navi(me: Object)
    navi_helpers.end_navi(me)
end

-- =============================================================================
-- WHITE GIGA 1: NavRcycl (0x130) - handled by rules/init.luau single-global
-- substitution & non-dimming fizzle when empty; fallback controller kept clean.
-- =============================================================================
local NAVRCYCL_KIND = new.kind {
    id = "giga/navrcycl-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "NavRcycl",
        effect = function(me: Object)
            if me.phase_init == 0 then
                battle.play_sound(SFX.appear)
                me.timer = 12
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t < 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

-- =============================================================================
-- WHITE GIGA 2: Bass (0x132, `0x080D2590`, AttackObj[0x93] `0x080E9A04`)
-- DarkHole/DarkLicense checked in rules/init.luau!
-- Summons Bass (`08-12`), charges 60t (`SFX 0x8F` at 0t and 30t), then fires 15
-- AirBurst projectiles (`10-50`, SFX `0xE0`, cadence `{8, 12, 16}` at `0x080D2770`,
-- advancing every 7t, `collision.piercing`, `hit_mod=3`, NO panel highlight)!
-- =============================================================================
type BurstProjState = { tick: number }

local BASS_BURST_KIND = new.kind {
    id = "giga/bass-airburst",
    pool = "attack",
    state = { tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.bass_burst)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            if not me:create_collision() then
                me:free()
                return
            end
            -- ROM `0x080E9A8A`: `col 0x12/0x13` = `collision.piercing` (NOT breaking!), `hit_mod = 3`.
            me:setup_collision(collision.piercing, collision.hits_navis, 3)
            me.collision.hits_while_dimmed = true
            me.collision:set_hit_effect(sparks.blast)
            me.collision:set_region(regions.single)
            me.collision:present()
            ;(me.state :: BurstProjState).tick = 0
            battle.play_sound(SFX.bass_burst)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: BurstProjState
            s.tick += 1
            if s.tick >= 7 then
                s.tick = 0
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x = nx
                me:set_coordinates_from_panel()
                me:update_collision_panels()
            end
            me:update_sprite_while_dimmed()
            c:present()
        else
            me:destroy()
        end
    end,
}

type VolleyState = { shots: number, next_tick: number }
local BASS_CADENCE: { number } = { 8, 12, 16 } -- ROM `0x080D2770`: `08, 0C, 10`

local BASS_KIND = new.kind {
    id = "giga/bass-controller",
    pool = "effect",
    state = { shots = "u8", next_tick = "u16" },
    update = navi_helpers.navi_phases {
        name = "Bass",
        appear = navi_helpers.appear_shader(SPR.bass, 10, 6, 11, 32, nil, false),
        effect = function(me: Object)
            local s = me.state :: VolleyState
            if me.phase_init == 0 then
                me.anim, me.anim_loaded = 6, 0xFF
                battle.play_sound(SFX.dark_hole)
                me.timer = 0
                s.shots = 0
                s.next_tick = 68 -- 60t charge + first 8t interval
                me.phase_init = 4
            end
            if me.timer == 30 then
                battle.play_sound(SFX.dark_hole) -- ROM `0x080D26C8`: plays every 30t during 60t charge
            elseif me.timer == 60 then
                me.anim, me.anim_loaded = 8, 0xFF
            end
            if s.shots < 15 and me.timer == s.next_tick then
                local cadence = BASS_CADENCE[(s.shots % 3) + 1]
                s.shots += 1
                local sx = me.panel_x + me.facing
                local dy = (battle.rng_positive() % 3) - 1
                local sy = me.panel_y + dy
                if field.valid(sx, sy) then
                    local b = battle.spawn(BASS_BURST_KIND)
                    if b then
                        b.panel_x, b.panel_y = sx, sy
                        b.alliance, b.flip = me.alliance, me.flip
                        b.run_while_dimmed = true
                        b:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    end
                end
                s.next_tick = if s.shots < 15 then (me.timer + cadence) else me.timer
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if s.shots >= 15 and me.timer >= s.next_tick + 30 then
                end_giga_navi(me)
            end
        end,
        leave = navi_helpers.leave_shader_alpha(10, 11),
    },
}

-- =============================================================================
-- WHITE GIGA 3: Serenade (0x133, `0x080D5900`, AttackObj[0xB1] `0x080ED4E8`, AttackObj[0xA7] `0x080EC680`)
-- DarkHole/DarkLicense checked in rules/init.luau!
-- Checks solid standing panel (`0x080D5A3A`), waits 30t -> `anim 3` (10t) -> `anim 4`,
-- spawns `08-11 anim 10` HolyShock orb 1 panel ahead (`SFX 0xF3`, 240t `shake(2, 2)`),
-- firing 16 waves (every 15t) x up to 2 shuffled enemy panels ahead with `14-01` (`impact`):
-- 10t pre-warning (5t highlight), then `SFX 0xBB`, `thrown_piercing` (`col 0x18/0x19`, `hit_mod=3`)
-- on solid panels, plus 25% (`rng & 3 == 0`) panel crack chance (`0x080ED840` + `0x080EC7EC`)!
-- =============================================================================
type ShockStrikeState = { tick: number, cracks: boolean }

local SERENADE_SHOCK_KIND = new.kind {
    id = "giga/serenade-holyshock",
    pool = "attack",
    state = { tick = "u8", cracks = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            -- ROM `0x080EC680` rows 3/4: `14-01` (`SPR.impact`), hidden during 10t pre-warning!
            me.visible = false
            local sp = me.sprite
            sp:load(SPR.impact)
            sp.shadow = "with_sprite"
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            ;(me.state :: ShockStrikeState).tick = 0
            field.highlight(me.panel_x, me.panel_y)
            me:set_lifecycle("update")
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: ShockStrikeState
            s.tick += 1
            if s.tick <= 10 then
                if s.tick <= 5 then
                    field.highlight(me.panel_x, me.panel_y)
                end
                if s.tick == 10 then
                    me.visible = true
                    me.anim_loaded = 0xFF
                    battle.play_sound(SFX.lightning) -- SFX `0xBB`
                    if field.solid(me.panel_x, me.panel_y) then
                        dim_hitbox(me, {
                            panel_x = me.panel_x,
                            panel_y = me.panel_y,
                            element = 0,
                            z = 0,
                            region = regions.single,
                            hit_effect = sparks.heavy,
                            target = collision.hits_navis,
                            self_type = collision.thrown_piercing, -- ROM `col 0x18/0x19`
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                    end
                    if s.cracks then
                        field.crack(me.panel_x, me.panel_y)
                    end
                end
            elseif s.tick >= 18 then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
        else
            me:destroy()
        end
    end,
}

type HolyOrbState = { tick: number }

local SERENADE_ORB_KIND = new.kind {
    id = "giga/serenade-orb",
    pool = "effect",
    state = { tick = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.serenade)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 10, 0xFF -- ROM `08-11 anim 10` HolyShock orb
            local cx = (40 * me.panel_x - 140) * 0x10000
            local cy = (24 * me.panel_y - 20) * 0x10000
            me.pos = Vec3.new(cx, cy, 0)
            ;(me.state :: HolyOrbState).tick = 0
            battle.play_sound(SFX.drill_erupt) -- SFX `0xF3`
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: HolyOrbState
            if s.tick % 15 == 0 and s.tick < 240 then
                local opp_side = bit32.bxor(me.alliance, 1)
                local dir = if me.alliance == 0 then 1 else -1
                local list: { number } = {}
                local x = me.panel_x + dir
                while x >= 1 and x <= 6 do
                    for y = 1, 3 do
                        local p = field.panel(x, y)
                        if p and p.alliance == opp_side and p.kind ~= "missing" then
                            table.insert(list, bit32.bor(x, bit32.lshift(y, 4)))
                        end
                    end
                    x += dir
                end
                for i = #list, 2, -1 do
                    local j = (battle.rng_positive() % i) + 1
                    list[i], list[j] = list[j], list[i]
                end
                local pick_n = math.min(#list, 2)
                local dmg_word = int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16)))
                for i = 1, pick_n do
                    local packed = list[i]
                    local tx, ty = bit32.band(packed, 7), bit32.rshift(packed, 4)
                    local cracks = bit32.band(battle.rng_positive(), 3) == 0 -- ROM `0x080ED840`: 1/4 chance
                    local sh = battle.spawn(SERENADE_SHOCK_KIND)
                    if sh then
                        sh.panel_x, sh.panel_y = tx, ty
                        sh.alliance, sh.flip = me.alliance, me.flip
                        sh.run_while_dimmed = true
                        sh:set_damage_word(dmg_word)
                        ;(sh.state :: ShockStrikeState).cracks = cracks
                    end
                end
            end
            battle.shake_camera(2, 2)
            s.tick += 1
            if s.tick >= 240 then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type SerenadeCtrlState = { orb: Object? }

local SERENADE_KIND = new.kind {
    id = "giga/serenade-controller",
    pool = "effect",
    state = { orb = "object" },
    update = navi_helpers.navi_phases {
        name = "Serenade",
        appear = navi_helpers.appear_shader(SPR.serenade, 10, 6, 11, 32, nil, false),
        effect = function(me: Object)
            local s = me.state :: SerenadeCtrlState
            if me.phase_init == 0 then
                me.timer = 0
                s.orb = nil
                if not field.solid(me.panel_x, me.panel_y) then
                    end_giga_navi(me)
                    return
                end
                me.phase_init = 4
            end
            if me.timer == 30 then
                me.anim, me.anim_loaded = 3, 0xFF
            elseif me.timer == 40 then
                me.anim, me.anim_loaded = 4, 0xFF
                local orb = battle.spawn(SERENADE_ORB_KIND)
                if orb then
                    orb.panel_x = me.panel_x + me.facing
                    orb.panel_y = me.panel_y
                    orb.alliance, orb.flip = me.alliance, me.flip
                    orb.run_while_dimmed = true
                    orb:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    s.orb = orb
                end
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer > 40 then
                local orb = s.orb
                if orb == nil or not orb.active then
                    -- ROM `0x080D5AE4`: 30t settle after HolyShock orb finishes (`40 + 240 + 30 = 310t`)!
                    if me.timer >= 310 then
                        me.anim, me.anim_loaded = 0, 0xFF
                        end_giga_navi(me)
                    end
                end
            end
        end,
        leave = navi_helpers.leave_shader_alpha(10, 11),
    },
}

-- =============================================================================
-- WHITE GIGA 4: Balance (0x134, `0x080FDAF4`, EffectObj[0x0E] `0x080EEDA8`)
-- Ceiling half `(hp + 1) // 2` across ALL alive actors on BOTH sides!
-- Exact ROM timing: flash+shake(3,60)+SFX `0xBB` -> 90t -> flash+shake(3,60)+SFX `0xBB` ->
-- 20t -> halve HP + lightning FX -> 120t -> undim!
-- =============================================================================
local BALANCE_KIND = new.kind {
    id = "giga/balance-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "Balance",
        effect = function(me: Object)
            if me.phase_init == 0 then
                battle.palette_flash(0, 16, true, true)
                battle.play_sound(SFX.lightning)
                battle.shake_camera(3, 60)
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer == 90 then
                battle.palette_flash(0, 16, true, true)
                battle.play_sound(SFX.lightning)
                battle.shake_camera(3, 60)
            elseif me.timer == 110 then
                battle.play_sound(SFX.lightning)
                local seen: { [Object]: boolean } = {}
                for side = 0, 1 do
                    for _, actor in battle.alive_actors(side) do
                        if not seen[actor] and not actor:status("dead") and actor.hp > 0 then
                            seen[actor] = true
                            actor.hp = math.max(1, (actor.hp + 1) // 2)
                            battle.effect(actor.pos, FX.lightning)
                        end
                    end
                    local p = battle.player(side)
                    if p and not seen[p] and not p:status("dead") and p.hp > 0 then
                        seen[p] = true
                        p.hp = math.max(1, (p.hp + 1) // 2)
                        battle.effect(p.pos, FX.lightning)
                    end
                end
            end
            me.timer += 1
            if me.timer >= 230 then -- 90 + 20 + 120 (`0x78` at `0x080FDBE2`)
                dimming_chips.done(me)
            end
        end,
    },
}

-- =============================================================================
-- WHITE GIGA 5: AlphArmΣ (`alpharmsg`, 0x131, `0x080D46B0` `r4=0`, `0x080EC0B0..0x080EC31C`)
-- Summons Alpha Arm (`08-07`) at `(2,2)`/`(5,2)` (requires solid & free of enemy/obstacle!),
-- plays `anim 12` (45t, SFX `0x93`) -> `anim 13`, firing 16 alternating claw laser sweeps
-- every 10t anchored at `(alpha.x + facing, 2)`:
--   - Even sweeps (`10-5c anim 0`): 3-panel center line `regions.line`
--   - Odd sweeps  (`10-5c anim 1`): 7-panel 3-row wide fan `ALPHA_FAN_REGION`!
-- =============================================================================
type AlphaShotState = { tick: number, wide: boolean }

local ALPHA_SHOT_KIND = new.kind {
    id = "giga/alpha-shot",
    pool = "attack",
    state = { tick = "u8", wide = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: AlphaShotState
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.alpha_shot) -- `10-5c` (`0x080EC148`)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = if s.wide then 1 else 0, 0xFF
            me:set_coordinates_from_panel()
            s.tick = 0
            dim_hitbox(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = 0,
                z = 0,
                region = if s.wide then ALPHA_FAN_REGION else regions.line,
                hit_effect = sparks.blast,
                target = collision.hits_navis,
                self_type = collision.piercing, -- ROM `0x12130901` / `0x12130904`
                damage = me.damage,
                stamina = me.stamina,
                hit_mod = 3,
            })
            battle.play_sound(SFX.plasma) -- SFX `0xBC`
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: AlphaShotState
            s.tick += 1
            if s.tick >= 10 then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

local ALPHARMSG_KIND = new.kind {
    id = "giga/alpharmsg-controller",
    pool = "effect",
    state = { shots = "u8", next_tick = "u16" },
    update = navi_helpers.navi_phases {
        name = "AlphArmΣ",
        no_anti_navi = true,
        check_spawn = check_alpharm_spawn,
        appear = appear_alpharm,
        effect = function(me: Object)
            local s = me.state :: VolleyState
            if me.phase_init == 0 then
                me.timer = 0
                s.shots = 0
                s.next_tick = 75 -- 20t wait + 45t `anim 12` + 10t `anim 13` windup
                me.phase_init = 4
            end
            if me.timer == 20 then
                me.anim, me.anim_loaded = 0x0C, 0xFF
                battle.play_sound(SFX.fade)
            elseif me.timer == 65 then
                me.anim, me.anim_loaded = 0x0D, 0xFF
            end
            if s.shots < 16 and me.timer == s.next_tick then
                local is_wide = (s.shots % 2) == 1
                s.shots += 1
                s.next_tick = me.timer + 10
                local bx = me.panel_x + (if me.alliance == 0 then 1 else -1)
                if field.valid(bx, 2) then
                    local sh = battle.spawn(ALPHA_SHOT_KIND)
                    if sh then
                        sh.panel_x, sh.panel_y = bx, 2
                        sh.alliance = me.alliance
                        sh.flip = 0
                        sh.run_while_dimmed = true
                        sh:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        ;(sh.state :: AlphaShotState).wide = is_wide
                    end
                end
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if s.shots >= 16 and me.timer >= s.next_tick + 10 then
                end_giga_navi(me)
            end
        end,
        leave = navi_helpers.leave_shader_alpha(10, 0, 15, 7),
    },
}

-- =============================================================================
-- BLUE GIGA 1: FoldrBak (0x12F) - Non-dimming white-flash folder restore + immediate Custom open!
-- Verified against A3XE `0x08013AF0` (`+0x0B = 0x02`, NOT dimming!) & `SpellController[0x34]` (`0x080FC50C`).
-- =============================================================================
type FoldrBakState = { stage: number, ticks: number }

local FOLDRBAK_KIND = new.kind {
    id = "giga/foldrbak-controller",
    pool = "effect",
    state = { stage = "u8", ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: FoldrBakState
        if l == "init" then
            me.run_while_dimmed = true
            battle.set_hud("gauge", false)
            battle.set_hud("chip_icons", false, 0)
            battle.set_hud("chip_icons", false, 1)
            s.stage = 0
            s.ticks = 0
            me:set_lifecycle("update")
        elseif l == "update" then
            if s.stage == 0 then
                battle.play_sound(SFX.foldrbak)
                battle.shake_camera(3, 70)
                battle.palette_flash(0, 70, true, false)
                s.ticks = 70
                s.stage = 1
            elseif s.stage == 1 then
                s.ticks -= 1
                if s.ticks == 0 then
                    s.stage = 2
                end
            elseif s.stage == 2 then
                battle.fill_custom_gauge()
                api.restore_folder(me.alliance)
                s.ticks = 20
                s.stage = 3
            else
                s.ticks -= 1
                if s.ticks == 0 then
                    battle.set_hud("gauge", true)
                    battle.set_hud("chip_icons", true, 0)
                    battle.set_hud("chip_icons", true, 1)
                    battle.request_custom_screen()
                    battle.set_dimmed(false)
                    me:free()
                end
            end
        else
            battle.set_hud("gauge", true)
            battle.set_hud("chip_icons", true, 0)
            battle.set_hud("chip_icons", true, 1)
            battle.set_dimmed(false)
            me:free()
        end
    end,
}

local FOLDRBAK_ACTION = new.action {
    id = "giga/foldrbak-action",
    update = function(me: Object)
        api.mark_foldrbak_used(me.alliance)
        me:set_animation(anims.idle(me))
        local o = battle.spawn(FOLDRBAK_KIND, Vec3.zero)
        if o then
            o.alliance = me.alliance
            o.run_while_dimmed = true
            battle.set_dimmed(true)
        end
        me.attack_lockout = math.max(me.attack_lockout, 2)
        me:exit_attack()
    end,
}

-- =============================================================================
-- BLUE GIGA 2: DeltaRay (0x12E, `bn3b` `0x080D2088..0x080D2630`)
-- ProtoMan (`08-09`, `shadow="ground"`) triangle warp + anti-mash A-button timing prompt:
--   - Searches forward columns (`x = home_x + dir` stepping `+dir`, `y = 1..3`) for first enemy
--     whose top-front vertex `v1 = (ex - dir, ey - 1)` is valid, solid, and free of enemy/obstacle!
--   - If none valid (`0x080D241E`), plays fail puff + waits 60t and leaves!
--   - Vertex 1 `(ex - dir, ey - 1)` (`slash_dir = +dir`) -> Vertex 2 `(v1x + 2*dir, v1y + 1)` (`slash_dir = -dir`) ->
--     Vertex 3 `(v2x - 2*dir, v2y + 1)` (`slash_dir = +dir`, flash + `SFX 0xDF` at tick 16)!
--   - Anti-mash (`0x080D2608`): pressing A BEFORE tick 12 of a slash sets `a_state = 2` (disqualified);
--     pressing A on ticks `12..=22` sets `a_state = 1` to chain the next slash!
-- =============================================================================
type DeltaState = {
    stage: number,
    slashes: number,
    vx: number,
    vy: number,
    slash_dir: number,
    home_x: number,
    home_y: number,
    a_state: number,
    window_open: boolean,
    sub_tick: number,
}

local function delta_can_stand(px: number, py: number, side: number): boolean
    return field.valid(px, py) and field.check(px, py, SOLID_PANEL, navi_helpers.ENEMY_OR_OBJECT_MASK[side])
end

local function find_delta_v1(side: number, start_x: number): (number, number, boolean)
    local dir = if side == 0 then 1 else -1
    local occ_flag = ENEMY_OCCUPANT[side]
    local fallback_x, fallback_y = 0, 0
    local x = start_x + dir
    while x >= 1 and x <= 6 do
        for y = 1, 3 do
            if field.check(x, y, occ_flag, 0) then
                local v1x, v1y = x - dir, y - 1
                if fallback_x == 0 then
                    fallback_x, fallback_y = v1x, v1y
                end
                if delta_can_stand(v1x, v1y, side) then
                    return v1x, v1y, true
                end
            end
        end
        x += dir
    end
    return fallback_x, fallback_y, false
end

local DELTARAY_KIND = new.kind {
    id = "giga/deltaray-controller",
    pool = "effect",
    state = {
        stage = "u8",
        slashes = "u8",
        vx = "u8",
        vy = "u8",
        slash_dir = "i8",
        home_x = "u8",
        home_y = "u8",
        a_state = "u8",
        window_open = "bool",
        sub_tick = "u8",
    },
    update = navi_helpers.navi_phases {
        name = "DeltaRay",
        appear = navi_helpers.appear_beam(SPR.protoman, 60, 4),
        effect = function(me: Object)
            local s = me.state :: DeltaState
            local user = me.related1 or battle.player(me.alliance)
            local dir = if me.alliance == 0 then 1 else -1

            local function poll_delta_a()
                if s.a_state ~= 0 then
                    return
                end
                if user and user:dimmed_pressed("a") then
                    -- ROM `0x080D2608`: pressing A before `window_open` (tick 12) disqualifies (`2`)!
                    s.a_state = if s.window_open then 1 else 2
                end
            end

            if me.phase_init == 0 then
                s.home_x, s.home_y = me.panel_x, me.panel_y
                local v1x, v1y, ok = find_delta_v1(me.alliance, me.panel_x)
                s.vx, s.vy = v1x, v1y
                s.slash_dir = dir
                s.slashes = 0
                s.a_state = 0
                s.window_open = false
                s.sub_tick = 0
                if ok then
                    s.stage = 0 -- 30t pre-warp wait (`0x080D2204`)
                else
                    s.stage = 5 -- fail (`0x080D241E`): puff + 60t wait
                    local fx_x = math.clamp(if v1x ~= 0 then v1x else (me.panel_x + dir), 1, 6)
                    local fx_y = math.clamp(if v1y ~= 0 then v1y else me.panel_y, 1, 3)
                    local cx, cy = field.center(fx_x, fx_y)
                    navi_helpers.dim_effect(Vec3.new(cx, cy, 0x20_0000), FX.puff)
                    battle.play_sound(SFX.arrive)
                end
                me.phase_init = 4
            end

            s.sub_tick += 1
            if s.stage == 0 then
                if s.sub_tick >= 30 then
                    s.stage = 1
                    s.sub_tick = 0
                end
            elseif s.stage == 1 then
                -- Warp out (`2t`, `0x080D2226`), `window_open = false`!
                if s.sub_tick == 1 then
                    s.a_state = 0
                    s.window_open = false
                    me.anim, me.anim_loaded = 3, 0xFF
                    navi_helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), navi_helpers.WARP_OUT_FX)
                    battle.play_sound(SFX.warp)
                end
                poll_delta_a()
                if s.sub_tick >= 2 then
                    s.stage = 2
                    s.sub_tick = 0
                end
            elseif s.stage == 2 then
                -- Warp in at `(s.vx, s.vy)` (`2t`, `0x080D2268`)!
                if s.sub_tick == 1 then
                    navi_helpers.move_navi(me, s.vx, s.vy)
                    me.sprite:set_flip(if s.slash_dir > 0 then 1 else 0)
                    me.anim, me.anim_loaded = 4, 0xFF
                    navi_helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), navi_helpers.WARP_IN_FX)
                end
                poll_delta_a()
                if s.sub_tick >= 2 then
                    s.stage = 3
                    s.sub_tick = 0
                end
            elseif s.stage == 3 then
                -- Slash (`22t`, `0x080D22B6..0x080D23DE`): `anim 5` + `SFX 0x75` on tick 1;
                -- hitbox + `window_open = true` on tick 12; `SFX 0xDF` on tick 16 (3rd slash); chain check on tick 22!
                if s.sub_tick == 1 then
                    me.anim, me.anim_loaded = 5, 0xFF
                    battle.play_sound(SFX.sword)
                elseif s.sub_tick == 12 then
                    s.slashes += 1
                    s.window_open = true
                    local sx = s.vx + s.slash_dir
                    if field.valid(sx, s.vy) then
                        dim_hitbox(me, {
                            panel_x = sx,
                            panel_y = s.vy,
                            element = 0,
                            z = 0x20_0000,
                            region = regions.wide,
                            hit_effect = sparks.heavy,
                            target = collision.hits_navis,
                            self_type = collision.piercing_slash,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                    end
                    local slash_flip = if s.slash_dir > 0 then 0 else 1
                    navi_helpers.dim_effect(
                        Vec3.new(int.i32(me.pos.x + s.slash_dir * 0x2C_0000), me.pos.y, me.pos.z),
                        FX.slash,
                        slash_flip
                    )
                    if s.slashes >= 3 then
                        -- ROM `bn3b` `0x080D2328..0x080D2344`: Effect `0x4C` (`08-09` `anim 7` DeltaRay triangle)
                        navi_helpers.dim_effect(
                            Vec3.new(int.i32(me.pos.x + s.slash_dir * 0x28_0000), int.i32(me.pos.y - 0x18_0000), 0),
                            FX.delta_triangle,
                            bit32.bxor(me.alliance, 1)
                        )
                        battle.palette_flash(0, 4, true, true)
                    end
                elseif s.sub_tick == 16 and s.slashes >= 3 then
                    battle.play_sound(SFX.delta_finish) -- SFX `0xDF`
                end
                poll_delta_a()
                if s.sub_tick >= 22 then
                    if s.slashes < 3 and s.a_state == 1 then
                        -- ROM `0x080D25FC`:
                        --   Slash 2 (`slashes == 1`): `dx = +2*dir, dy = +1, slash_dir = -dir`
                        --   Slash 3 (`slashes == 2`): `dx = -2*dir, dy = +1, slash_dir = +dir`
                        local nx = if s.slashes == 1 then (s.vx + 2 * dir) else (s.vx - 2 * dir)
                        local ny = s.vy + 1
                        local ndir = if s.slashes == 1 then -dir else dir
                        if delta_can_stand(nx, ny, me.alliance) then
                            s.vx, s.vy = nx, ny
                            s.slash_dir = ndir
                            s.stage = 1
                            s.sub_tick = 0
                        else
                            s.stage = 4
                            s.sub_tick = 0
                        end
                    else
                        s.stage = 4
                        s.sub_tick = 0
                    end
                end
            elseif s.stage == 4 then
                -- Return to `(home_x, home_y)` and wait 60t (`0x080D23E4`)!
                if s.sub_tick == 1 then
                    navi_helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), navi_helpers.WARP_OUT_FX)
                    navi_helpers.move_navi(me, s.home_x, s.home_y)
                    me.sprite:set_flip(bit32.bxor(me.alliance, 1))
                    me.anim, me.anim_loaded = 0, 0xFF
                    navi_helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), navi_helpers.WARP_IN_FX)
                elseif s.sub_tick >= 60 then
                    end_giga_navi(me)
                    return
                end
            else
                if s.sub_tick >= 60 then
                    end_giga_navi(me)
                    return
                end
            end
            me:update_sprite_while_dimmed()
        end,
        leave = navi_helpers.leave_beam(3, 15),
    },
}

-- =============================================================================
-- BLUE GIGA 3: DarkAura (0x135, `bn3b` `0x080EE074` row 8)
-- Non-dimming 300-threshold / 3000-tick DarkAura (`0c-04` anim 0 pal 2)!
-- DarkHole/DarkLicense requirement enforced in `rules/init.luau` + defensive check here.
-- =============================================================================
type DarkAuraState = { timer: number, misfire: boolean }

local DARKAURA_ACTION = new.action {
    id = "darkaura/action",
    state = { timer = "u8", misfire = "bool" },
    update = function(me: Object, s: DarkAuraState)
        if me.step_init == 0 then
            s.timer = 0
            me.step_init = 4
            if not api.has_dark_access(me.alliance) then
                s.misfire = true
                me:set_animation(anims.buster_blank(me))
                me:set_status("using_action", true)
                local cx, cy = field.center(me.panel_x, me.panel_y)
                battle.effect(Vec3.new(int.i32(cx + me.facing * 0x04_0000), cy, 0x30_0000), FX.blank_puff)
                battle.play_sound(SFX.arrive)
                return
            end
            s.misfire = false
            barriers.raise(me, barriers.dark_aura)
            me:exit_attack()
            return
        end
        s.timer += 1
        if s.timer >= 10 then
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- BLUE GIGA 4: AlphArmΩ (`alpharmom`, 0x136, `bn3b` `0x080D47A0` `r4=1`, `0x080EC450..0x080EC758`)
-- Summons Alpha Arm (`08-07`, `anim 0x0E`) at `(2,2)`/`(5,2)`, spawning Giant Rocket (`10-5d`) at `(3,2)`/`(4,2)`:
--   - `anim 0` (9t) -> `anim 1` (10t) -> `anim 2` flying at `4 px/t` (`SFX 0x94`, `piercing_break`, 500 HP)!
--   - Direct hit (`0x080EC6C8`): `shake(3, 45)`, `palette_flash(1, 20)`, `SFX 0xED`, `regions.ring` shockwave + 2x3 blasts!
--   - Off-screen edge (`abs(pos.x) > 155 px`, `0x080EC5D4`): `shake(3, 45)`, `palette_flash(1, 20)`, `SFX 0xED`,
--     strikes back enemy column (`6`/`1`) 2t later and middle enemy column (`5`/`2`) 5t later (`regions.wide`, `piercing`)!
-- =============================================================================
type FistState = { mode: number, tick: number }

local function strike_omega_col(me: Object, col: number)
    if not field.valid(col, 2) then
        return
    end
    dim_hitbox(me, {
        panel_x = col,
        panel_y = 2,
        element = 0,
        z = 0,
        region = regions.wide,
        hit_effect = sparks.blast,
        target = collision.hits_navis,
        self_type = collision.piercing, -- ROM `0x1213FE04`
        damage = me.damage,
        stamina = me.stamina,
        hit_mod = 3,
    })
    for py = 1, 3 do
        local cx, cy = field.center(col, py)
        navi_helpers.dim_effect(Vec3.new(cx, cy, 0), FX.blast)
    end
end

local ALPHA_FIST_KIND = new.kind {
    id = "giga/alpha-fist",
    pool = "attack",
    state = { mode = "u8", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.alpha_fist) -- `10-5d`
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.hp, me.max_hp = 500, 500
            if not me:create_collision() then
                me:free()
                return
            end
            -- ROM `0x080EC486`: `col 0x1C, 0x13` = `collision.piercing_break`, `hit_mod = 3`!
            me:setup_collision(collision.piercing_break, collision.hits_navis, 3)
            me.collision.hits_while_dimmed = true
            me.collision:set_hit_effect(sparks.breaking)
            me.collision:set_region(regions.single)
            me.collision:present()
            local s = me.state :: FistState
            s.mode = 0
            s.tick = 0
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: FistState
            if s.mode < 2 and c.hit_flags ~= 0 then
                -- Direct hit (`0x080EC6C8`)!
                c:set_region(nil)
                me.visible = false
                local hx = math.clamp(me.panel_x, 1, 6)
                local hy = math.clamp(me.panel_y, 1, 3)
                dim_hitbox(me, {
                    panel_x = hx,
                    panel_y = hy,
                    element = 0,
                    z = 0,
                    region = regions.ring, -- `0x0A` + `0x0C` = 8 surrounding panels!
                    hit_effect = sparks.blast,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                local dir = if me.alliance == 0 then 1 else -1
                for _, dx in { -dir, 0 } do
                    local ex = hx + dx
                    for dy = -1, 1 do
                        local ey = hy + dy
                        if field.valid(ex, ey) then
                            local cx, cy = field.center(ex, ey)
                            navi_helpers.dim_effect(Vec3.new(cx, cy, 0), FX.blast)
                        end
                    end
                end
                battle.shake_camera(3, 45)
                battle.palette_flash(1, 20, true, true)
                battle.play_sound(SFX.omega_impact)
                me:set_lifecycle("destroy")
                return
            end

            s.tick += 1
            if s.mode == 0 then
                if s.tick == 9 then
                    me:set_animation(1)
                elseif s.tick == 19 then
                    me:set_animation(2)
                    battle.play_sound(SFX.burst) -- SFX `0x94`
                    s.mode = 1
                    s.tick = 0
                end
            elseif s.mode == 1 then
                local dir = if me.alliance == 0 then 1 else -1
                local p = me.pos
                local nx_pos = int.i32(p.x + dir * 0x04_0000)
                me.pos = Vec3.new(nx_pos, p.y, p.z)
                local px, py = field.panel_at(nx_pos, p.y, me.alliance)
                if field.valid(px, py) then
                    me.panel_x, me.panel_y = px, py
                    me:update_collision_panels()
                else
                    c:set_region(nil)
                end
                -- ROM `0x080EC5B6`: `x_px + 155 > 310` -> `abs(x_px) > 155`!
                if math.abs(nx_pos // 0x10000) > 155 then
                    c:set_region(nil)
                    me.visible = false
                    battle.shake_camera(3, 45)
                    battle.palette_flash(1, 20, true, true)
                    battle.play_sound(SFX.omega_impact)
                    s.mode = 2
                    s.tick = 0
                end
            else
                -- Off-screen edge detonation (`0x080EC600..0x080EC628`): 30t sequence!
                if s.tick == 2 then
                    strike_omega_col(me, if me.alliance == 0 then 6 else 1)
                elseif s.tick == 5 then
                    strike_omega_col(me, if me.alliance == 0 then 5 else 2)
                elseif s.tick >= 30 then
                    me:set_lifecycle("destroy")
                    return
                end
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
            c:present()
        else
            me:destroy()
        end
    end,
}

type AlphaOmState = { fist: Object? }

local ALPHARMOM_KIND = new.kind {
    id = "giga/alpharmom-controller",
    pool = "effect",
    state = { fist = "object" },
    update = navi_helpers.navi_phases {
        name = "AlphArmΩ",
        no_anti_navi = true,
        check_spawn = check_alpharm_spawn,
        appear = appear_alpharm,
        effect = function(me: Object)
            local s = me.state :: AlphaOmState
            if me.phase_init == 0 then
                me.timer = 0
                s.fist = nil
                me.phase_init = 4
            end
            if me.timer == 20 then
                me.anim, me.anim_loaded = 0x0E, 0xFF
                battle.play_sound(SFX.fade)
                local sx = me.panel_x + (if me.alliance == 0 then 1 else -1)
                if field.valid(sx, 2) then
                    local f = battle.spawn(ALPHA_FIST_KIND)
                    if f then
                        f.panel_x, f.panel_y = sx, 2
                        f.alliance, f.flip = me.alliance, 0
                        f.run_while_dimmed = true
                        f:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        s.fist = f
                    end
                end
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer > 20 then
                local f = s.fist
                if (f == nil or not f.active) and me.timer >= 140 then
                    end_giga_navi(me)
                end
            end
        end,
        leave = navi_helpers.leave_shader_alpha(10, 0, 15, 7),
    },
}

-- =============================================================================
-- BLUE GIGA 5: Bass+ (`bass-137`, 0x137, `bn3b` `0x080D2984` & `0x080E9C2C`)
-- DarkHole/DarkLicense checked in rules/init.luau!
-- Scans forward for first enemy column (`0x080D2CA0`), teleports to `(enemy_col - dir, 2)`
-- (Bass floats — `require = 0`, does NOT require solid panel, only free of enemy/obstacle!),
-- plays `anim 0x0B` and spawns 3x `10-51` (`bass-breaker`, `shadow="ground"`, NO hflip,
-- `THROWN_PIERCING_BREAK`, `hit_mod=3`, `field.break_panel`, `SFX 0xB2`) on `(x+dir, 1..3)`!
-- =============================================================================
type BreakerState = { tick: number }

local BASS_BREAKER_KIND = new.kind {
    id = "giga/bass-breaker",
    pool = "attack",
    state = { tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.bass_breaker) -- `10-51` (`0x080E9C66`), ground shadow, NO flip
            sp.shadow = "ground"
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            ;(me.state :: BreakerState).tick = 0
            field.break_panel(me.panel_x, me.panel_y)
            dim_hitbox(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = 0,
                z = 0,
                region = regions.single,
                hit_effect = sparks.breaking,
                target = collision.hits_navis,
                self_type = navi_helpers.THROWN_PIERCING_BREAK, -- ROM `col 0x1A/0x19`
                damage = me.damage,
                stamina = me.stamina,
                hit_mod = 3,
            })
            battle.play_sound(SFX.checkmate) -- SFX `0xB2`
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local s = me.state :: BreakerState
            s.tick += 1
            if battle.over() or s.tick >= 20 then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type BassPlusState = { stand_x: number, home_x: number, home_y: number }

local function find_bass_plus_stand_x(side: number, start_x: number): number?
    local dir = if side == 0 then 1 else -1
    local occ_flag = ENEMY_OCCUPANT[side]
    local x = start_x + dir
    while x >= 1 and x <= 6 do
        for y = 1, 3 do
            if field.check(x, y, occ_flag, 0) then
                local sx = x - dir
                -- ROM `0x080D2CDA`: `require = 0` (Bass floats over holes!), `forbid = ENEMY_OR_OBJECT_MASK`.
                local p = field.panel(sx, 2)
                if field.valid(sx, 2) and p ~= nil and p.kind ~= "missing" and field.check(sx, 2, 0, navi_helpers.ENEMY_OR_OBJECT_MASK[side]) then
                    return sx
                end
                return nil
            end
        end
        x += dir
    end
    return nil
end

local BASS_PLUS_KIND = new.kind {
    id = "giga/bass-plus-controller",
    pool = "effect",
    state = { stand_x = "u8", home_x = "u8", home_y = "u8" },
    update = navi_helpers.navi_phases {
        name = "Bass+",
        appear = navi_helpers.appear_shader(SPR.bass, 10, 6, 11, 32, nil, false),
        effect = function(me: Object)
            local s = me.state :: BassPlusState
            local dir = if me.alliance == 0 then 1 else -1
            if me.phase_init == 0 then
                s.home_x, s.home_y = me.panel_x, me.panel_y
                local sx = find_bass_plus_stand_x(me.alliance, me.panel_x)
                if sx == nil then
                    end_giga_navi(me)
                    return
                end
                s.stand_x = sx
                me.anim, me.anim_loaded = 3, 0xFF
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer == 3 then
                navi_helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), navi_helpers.WARP_OUT_FX)
                navi_helpers.move_navi(me, s.stand_x, 2)
                navi_helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), navi_helpers.WARP_IN_FX)
                me.anim, me.anim_loaded = 0x0A, 0xFF
                battle.play_sound(SFX.warp)
            elseif me.timer == 27 then
                me.anim, me.anim_loaded = 0x0B, 0xFF -- 90t smash anim (`90 - 83 = 7t` to impact!)
            elseif me.timer == 34 then
                local col = me.panel_x + dir
                if field.valid(col, 2) then
                    local dmg_word = int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16)))
                    for py = 1, 3 do
                        local b = battle.spawn(BASS_BREAKER_KIND)
                        if b then
                            b.panel_x, b.panel_y = col, py
                            b.alliance, b.flip = me.alliance, 0
                            b.run_while_dimmed = true
                            b:set_damage_word(dmg_word)
                        end
                    end
                    battle.shake_camera(2, 60)
                end
            elseif me.timer == 117 then
                navi_helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), navi_helpers.WARP_OUT_FX)
                navi_helpers.move_navi(me, s.home_x, s.home_y)
                navi_helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), navi_helpers.WARP_IN_FX)
                me.anim, me.anim_loaded = 0, 0xFF
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 147 then -- 30t settle on home panel before leaving!
                end_giga_navi(me)
            end
        end,
        leave = navi_helpers.leave_shader_alpha(10, 11),
    },
}

local function dim_hook(kind: Kind): (user: Object, spec: DimmingChipSpec) -> Object?
    return navi_helpers.simple_hook(kind, true)
end

local chips: { [string]: Chip } = {
    -- White Version Giga Chips
    navrcycl = {
        version = "white",
        codes = { "*" },
        element = "null",
        family = "null",
        class = "giga",
        rarity = 4,
        mb = 50,
        damage = 0,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "library" },
        dimming = dim_hook(NAVRCYCL_KIND),
    },
    bass = {
        version = "white",
        codes = { "X" },
        element = "null",
        family = "null",
        class = "giga",
        rarity = 4,
        mb = 98,
        damage = 90,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "navi", "library" },
        dimming = dim_hook(BASS_KIND),
    },
    serenade = {
        version = "white",
        codes = { "S" },
        element = "null",
        family = "null",
        class = "giga",
        rarity = 4,
        mb = 97,
        damage = 100,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "navi", "library" },
        dimming = dim_hook(SERENADE_KIND),
    },
    balance = {
        version = "white",
        codes = { "Y" },
        element = "null",
        family = "null",
        class = "giga",
        rarity = 4,
        mb = 60,
        damage = 0,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "library" },
        dimming = dim_hook(BALANCE_KIND),
    },
    alpharmsg = {
        version = "white",
        codes = { "V" },
        element = "null",
        family = "null",
        class = "giga",
        rarity = 4,
        mb = 97,
        damage = 50,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "navi", "library" },
        dimming = dim_hook(ALPHARMSG_KIND),
    },
    -- Blue Version Giga Chips
    foldrbak = {
        version = "blue",
        action = FOLDRBAK_ACTION,
        codes = { "*" },
        element = "null",
        family = "null",
        class = "giga",
        rarity = 4,
        mb = 99,
        damage = 0,
        hit_param = 0,
        lockout = 0,
        flags = { "library" },
    },
    deltaray = {
        version = "blue",
        codes = { "Z" },
        element = "null",
        family = "sword",
        class = "giga",
        rarity = 4,
        mb = 92,
        damage = 220,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "navi", "library" },
        dimming = dim_hook(DELTARAY_KIND),
    },
    darkaura = {
        version = "blue",
        action = DARKAURA_ACTION,
        codes = { "A" },
        element = "null",
        family = "null",
        class = "giga",
        rarity = 4,
        mb = 55,
        damage = 0,
        hit_param = 0,
        lockout = 0,
        flags = { "library" },
    },
    alpharmom = {
        version = "blue",
        codes = { "V" },
        element = "null",
        family = "break",
        class = "giga",
        rarity = 4,
        mb = 97,
        damage = 500,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "navi", "library" },
        dimming = dim_hook(ALPHARMOM_KIND),
    },
    ["bass-137"] = {
        version = "blue",
        codes = { "X" },
        element = "null",
        family = "break",
        class = "giga",
        rarity = 4,
        mb = 98,
        damage = 550,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "navi", "library" },
        dimming = dim_hook(BASS_PLUS_KIND),
    },
}

return chips
