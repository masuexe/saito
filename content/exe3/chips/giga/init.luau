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

local SOLID_PANEL, OCCUPIED_PANEL = 0x10, 0x0F880080

local SPR = {
    bass = asset.sprite("bass"), -- 08-12
    serenade = asset.sprite("serenade"), -- 08-11
    protoman = asset.sprite("protoman"), -- 08-09
    alpha_arm = asset.sprite("alpha-arm"), -- 08-07
    bass_burst = asset.sprite("bass-burst"), -- 10-50
    bass_breaker = asset.sprite("bass-breaker"), -- 10-51
    alpha_shot = asset.sprite("alpha-shot"), -- 10-5c
    alpha_fist = asset.sprite("alpha-fist"), -- 10-5d
}

local FX = {
    blast = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 20 },
    slash = new.effect { sprite = asset.sprite("sword-slash"), anim = 0, palette = 0, steps = 12 },
    lightning = new.effect { sprite = asset.sprite("lightning"), anim = 0, palette = 0, steps = 14 },
    flash = new.effect { sprite = asset.sprite("pink-flash"), anim = 1, palette = 0, steps = 10 },
    puff = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 12 },
    crack = new.effect { sprite = asset.sprite("ground-crack"), anim = 0, palette = 0, steps = 20 },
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
}

local function dim_hitbox(owner: Object, spec: HitboxSpec)
    navi_helpers.dim_hitbox(owner, spec)
end

local function enemy_target(side: number): (number, number)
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
-- WHITE GIGA 2: Bass (0x132) - DarkHole/DarkLicense checked in rules/init.luau!
-- Summons Bass (08-12, SFX 0x8F) and fires 15 advancing AirBurst projectiles
-- (`10-50`, SFX 0xE0, stepping every 7t flashing panels, piercing+breaking, hit_mod=3)!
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
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            ;(me.state :: BurstProjState).tick = 0
            battle.play_sound(SFX.bass_burst)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: BurstProjState
            if s.tick == 0 then
                field.highlight(me.panel_x, me.panel_y)
                dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.blast,
                    target = collision.hits_navis,
                    self_type = collision.piercing_break,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
            end
            s.tick += 1
            if s.tick >= 7 then
                s.tick = 0
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) then
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x = nx
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type VolleyState = { shots: number, next_tick: number }
local BASS_CADENCE: { number } = { 8, 10, 12 }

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
                s.next_tick = 61
                me.phase_init = 4
            end
            if me.timer == 56 then
                me.anim, me.anim_loaded = 8, 0xFF
            end
            if s.shots < 15 and me.timer == s.next_tick then
                s.shots += 1
                local sx = me.panel_x + me.facing
                local dy = (battle.rng_positive() % 3) - 1
                local sy = math.clamp(me.panel_y + dy, 1, 3)
                if field.valid(sx, sy) then
                    local b = battle.spawn(BASS_BURST_KIND)
                    if b then
                        b.panel_x, b.panel_y = sx, sy
                        b.alliance, b.flip = me.alliance, me.flip
                        b.run_while_dimmed = true
                        b:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    end
                end
                s.next_tick = me.timer + BASS_CADENCE[(s.shots % 3) + 1]
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if s.shots >= 15 and me.timer >= s.next_tick + 32 then
                end_giga_navi(me)
            end
        end,
        leave = navi_helpers.leave_shader_alpha(10, 11),
    },
}

-- =============================================================================
-- WHITE GIGA 3: Serenade (0x133) - DarkHole/DarkLicense checked in rules/init.luau!
-- Checks solid standing panel, summons Serenade (08-11, anim 3->4, SFX 0xF3),
-- fires 16 waves x up to 2 random enemy panels of HolyShock pillars (`10-50`, SFX 0xBB)!
-- =============================================================================
type ShockState = { tick: number }

local SERENADE_SHOCK_KIND = new.kind {
    id = "giga/serenade-holyshock",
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
            sp.palette = 1
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            ;(me.state :: ShockState).tick = 0
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: ShockState
            s.tick += 1
            if s.tick <= 6 then
                field.highlight(me.panel_x, me.panel_y)
            elseif s.tick == 7 then
                dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.heavy,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.effect(me.pos, FX.lightning)
                battle.play_sound(SFX.lightning)
            elseif s.tick >= 16 then
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

local SERENADE_KIND = new.kind {
    id = "giga/serenade-controller",
    pool = "effect",
    state = { shots = "u8", next_tick = "u16" },
    update = navi_helpers.navi_phases {
        name = "Serenade",
        appear = navi_helpers.appear_shader(SPR.serenade, 10, 6, 11, 32, nil, false),
        effect = function(me: Object)
            local s = me.state :: VolleyState
            if me.phase_init == 0 then
                me.timer = 0
                s.shots = 0
                if not field.solid(me.panel_x, me.panel_y) then
                    end_giga_navi(me)
                    return
                end
                s.next_tick = 42
                me.phase_init = 4
            end
            if me.timer == 31 then
                me.anim, me.anim_loaded = 3, 0xFF
            elseif me.timer == 42 and s.shots == 0 then
                me.anim, me.anim_loaded = 4, 0xFF
                battle.palette_flash(1, 14, true, true)
                battle.play_sound(SFX.drill_erupt)
            end
            if s.shots < 16 and me.timer == s.next_tick then
                s.shots += 1
                s.next_tick = me.timer + 12
                local opp_side = bit32.bxor(me.alliance, 1)
                local list: { number } = {}
                for x = 1, 6 do
                    for y = 1, 3 do
                        local p = field.panel(x, y)
                        if p and p.alliance == opp_side and p.kind ~= "missing" then
                            table.insert(list, bit32.bor(x, bit32.lshift(y, 4)))
                        end
                    end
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
                    local sh = battle.spawn(SERENADE_SHOCK_KIND)
                    if sh then
                        sh.panel_x, sh.panel_y = tx, ty
                        sh.alliance, sh.flip = me.alliance, me.flip
                        sh.run_while_dimmed = true
                        sh:set_damage_word(dmg_word)
                    end
                end
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if s.shots >= 16 and me.timer >= s.next_tick + 18 then
                end_giga_navi(me)
            end
        end,
        leave = navi_helpers.leave_shader_alpha(10, 11),
    },
}

-- =============================================================================
-- WHITE GIGA 4: Balance (0x134) - ceiling half `(hp + 1) // 2` across ALL alive actors!
-- ROM 0x080FDBBC: SFX 0xBB, lightning FX, 3x shake (3, 30).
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
                battle.shake_camera(3, 30)
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer == 20 or me.timer == 40 then
                battle.shake_camera(3, 30)
                battle.play_sound(SFX.lightning)
            end
            if me.timer == 44 then
                local seen: { [Object]: boolean } = {}
                for side = 0, 1 do
                    for _, actor in battle.alive_actors(side) do
                        if not seen[actor] and not actor:status("dead") and actor.hp > 1 then
                            seen[actor] = true
                            actor.hp = math.max(1, math.floor((actor.hp + 1) / 2))
                            battle.effect(actor.pos, FX.lightning)
                        end
                    end
                    local p = battle.player(side)
                    if p and not seen[p] and not p:status("dead") and p.hp > 1 then
                        seen[p] = true
                        p.hp = math.max(1, math.floor((p.hp + 1) / 2))
                        battle.effect(p.pos, FX.lightning)
                    end
                end
            end
            me.timer += 1
            if me.timer >= 76 then
                dimming_chips.done(me)
            end
        end,
    },
}

-- =============================================================================
-- WHITE GIGA 5: AlphArmΣ (`alpharmsg`, 0x131) - summons Alpha Arm (`08-07`) at (2,2)/(5,2)
-- firing 16 `10-5c` (`alpha-shot`) volleys every 10t across enemy area (`hit_mod=3`)!
-- =============================================================================
type AlphaShotState = { tick: number }

local ALPHA_SHOT_KIND = new.kind {
    id = "giga/alpha-shot",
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
            sp:load(SPR.alpha_shot)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            ;(me.state :: AlphaShotState).tick = 0
            battle.play_sound(SFX.plasma)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: AlphaShotState
            s.tick += 1
            if s.tick == 2 then
                dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.other_area[me.alliance],
                    hit_effect = sparks.blast,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.shake_camera(1, 4)
            elseif s.tick >= 10 then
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
        appear = appear_alpharm,
        effect = function(me: Object)
            local s = me.state :: VolleyState
            if me.phase_init == 0 then
                me.timer = 0
                s.shots = 0
                s.next_tick = 32
                me.phase_init = 4
            end
            if me.timer == 21 then
                me.anim, me.anim_loaded = 0x0C, 0xFF
                battle.play_sound(SFX.fade)
            end
            if s.shots < 16 and me.timer == s.next_tick then
                s.shots += 1
                s.next_tick = me.timer + 10
                local tx, ty = enemy_target(me.alliance)
                local sh = battle.spawn(ALPHA_SHOT_KIND)
                if sh then
                    sh.panel_x, sh.panel_y = tx, ty
                    sh.alliance, sh.flip = me.alliance, me.flip
                    sh.run_while_dimmed = true
                    sh:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                end
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if s.shots >= 16 and me.timer >= s.next_tick + 14 then
                end_giga_navi(me)
            end
        end,
        leave = navi_helpers.leave_shader_alpha(10, 0, 15, 7),
    },
}

-- =============================================================================
-- BLUE GIGA 1: FoldrBak (0x12F) - Non-dimming white-flash folder restore + immediate Custom open!
-- Verified against A3XE `0x08013AF0` (`+0x0B = 0x02`, NOT dimming!) & `SpellController[0x34]` (`0x080FC50C`):
--   - NO screen darkening (`dim_screen`) and NO dimming telop (`show_telop`).
--   - Freezes battle action (`set_dimmed(true)`), plays SFX `0x120`, shakes `(3, 70)`, and flashes
--     screen white (`palette_flash(0, 70, true, false)`) for `1 + 70` ticks.
--   - Fills Custom Gauge, restores & reshuffles all 30 folder chips (including FoldrBak itself),
--     waits `1 + 20` ticks, then sets `request_custom_screen()` (`BattleState[+0x36] = 1`) and
--     unfreezes so the Custom Screen opens immediately on the very next tick!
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
-- BLUE GIGA 2: DeltaRay (0x12E) - ProtoMan (08-09) triangle warp + A-button timing prompt!
-- ROM 0x080D1F98: Warps to vertex 1 (tx-dir, ty-1) for Slash 1 (`hit_mod=3`, SFX 0x75);
-- polls `dimmed_pressed("a")` for Slash 2 (`+2*dir, +1`, flipped) and Slash 3 (`-2*dir, +1`, SFX 0xDF)!
-- =============================================================================
type DeltaState = {
    stage: number,
    tx: number,
    ty: number,
    vx: number,
    vy: number,
    pressed_a: boolean,
    sub_tick: number,
}

local function delta_can_stand(px: number, py: number): boolean
    return field.valid(px, py) and field.solid(px, py) and field.check(px, py, SOLID_PANEL, OCCUPIED_PANEL)
end

local DELTARAY_KIND = new.kind {
    id = "giga/deltaray-controller",
    pool = "effect",
    state = {
        stage = "u8",
        tx = "u8",
        ty = "u8",
        vx = "u8",
        vy = "u8",
        home_x = "u8",
        home_y = "u8",
        pressed_a = "bool",
        sub_tick = "u8",
    },
    update = navi_helpers.navi_phases {
        name = "DeltaRay",
        appear = navi_helpers.appear_beam(SPR.protoman, 60, 4),
        effect = function(me: Object)
            local s = me.state :: DeltaState & { home_x: number, home_y: number }
            local user = me.related1 or battle.player(me.alliance)
            local dir = me.facing

            local function do_slash(vx: number, vy: number, flipped: boolean, is_third: boolean)
                navi_helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), navi_helpers.WARP_OUT_FX)
                me.panel_x, me.panel_y = vx, vy
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                navi_helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), navi_helpers.WARP_IN_FX)
                me.sprite:set_flip(if flipped then me.alliance else bit32.bxor(me.alliance, 1))
                me.anim, me.anim_loaded = 5, 0xFF
                local slash_x = vx + (if flipped then -dir else dir)
                if not field.valid(slash_x, vy) then
                    slash_x = s.tx
                end
                dim_hitbox(me, {
                    panel_x = slash_x,
                    panel_y = vy,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.wide,
                    hit_effect = sparks.heavy,
                    target = collision.hits_navis,
                    self_type = collision.piercing_slash,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.region_effects(slash_x, vy, regions.wide, me.alliance, FX.slash, 0x10_0000)
                battle.play_sound(SFX.sword)
                if is_third then
                    battle.palette_flash(1, 14, true, true)
                    battle.play_sound(SFX.delta_finish)
                    battle.shake_camera(2, 16)
                end
            end

            if me.phase_init == 0 then
                s.home_x, s.home_y = me.panel_x, me.panel_y
                s.tx, s.ty = enemy_target(me.alliance)
                s.stage = 0
                s.pressed_a = false
                s.sub_tick = 0
                me.phase_init = 4
            end

            s.sub_tick += 1
            if s.stage == 0 then
                if field.valid(s.tx, s.ty) then
                    field.highlight(s.tx, s.ty)
                end
                if s.sub_tick == 31 then
                    local v1x = s.tx - dir
                    local v1y = if s.ty > 1 then (s.ty - 1) else s.ty
                    if not delta_can_stand(v1x, v1y) and v1y ~= s.ty then
                        v1y = s.ty
                    end
                    if delta_can_stand(v1x, v1y) then
                        s.vx, s.vy = v1x, v1y
                        battle.play_sound(SFX.warp)
                        do_slash(v1x, v1y, false, false)
                        s.stage = 1
                        s.sub_tick = 0
                        s.pressed_a = false
                    else
                        -- Vertex 1 blocked/hole -> fail cleanly!
                        s.stage = 4
                        s.sub_tick = 0
                    end
                end
            elseif s.stage == 1 then
                -- Timing window for Slash 2: poll `dimmed_pressed("a")`!
                if user and user:dimmed_pressed("a") then
                    s.pressed_a = true
                end
                if s.sub_tick >= 16 then
                    local v2x = s.vx + dir * 2
                    local v2y = math.min(3, s.vy + 1)
                    if s.pressed_a and delta_can_stand(v2x, v2y) then
                        s.vx, s.vy = v2x, v2y
                        battle.play_sound(SFX.warp)
                        do_slash(v2x, v2y, true, false)
                        s.stage = 2
                        s.sub_tick = 0
                        s.pressed_a = false
                    else
                        s.stage = 4
                        s.sub_tick = 0
                    end
                end
            elseif s.stage == 2 then
                -- Timing window for Slash 3: poll `dimmed_pressed("a")`!
                if user and user:dimmed_pressed("a") then
                    s.pressed_a = true
                end
                if s.sub_tick >= 16 then
                    local v3x = s.vx - dir * 2
                    local v3y = math.min(3, s.vy + 1)
                    if s.pressed_a and delta_can_stand(v3x, v3y) then
                        s.vx, s.vy = v3x, v3y
                        battle.play_sound(SFX.warp)
                        do_slash(v3x, v3y, false, true)
                        s.stage = 3
                        s.sub_tick = 0
                    else
                        s.stage = 4
                        s.sub_tick = 0
                    end
                end
            else
                if s.sub_tick == 20 and (me.panel_x ~= s.home_x or me.panel_y ~= s.home_y) then
                    navi_helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), navi_helpers.WARP_OUT_FX)
                    navi_helpers.move_navi(me, s.home_x, s.home_y)
                    me.sprite:set_flip(bit32.bxor(me.alliance, 1))
                    navi_helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), navi_helpers.WARP_IN_FX)
                    me.anim, me.anim_loaded = 0, 0xFF
                elseif s.sub_tick >= 26 then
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
-- BLUE GIGA 3: DarkAura (0x135) - non-dimming 300-threshold / 3000-tick DarkAura (pal 2)!
-- DarkHole/DarkLicense requirement enforced in `rules/init.luau`.
-- =============================================================================
local DARKAURA_ACTION = barriers.action("darkaura/action", barriers.dark_aura)

-- =============================================================================
-- BLUE GIGA 4: AlphArmΩ (`alpharmom`, 0x136) - summons Alpha Arm (`08-07`, anim 0x0E)
-- firing rocket fist (`10-5d`, SFX 0x94, 4 px/t) exploding across `regions.square` (8-ring + impact)!
-- =============================================================================
type FistState = { tick: number, exploded: boolean }

local ALPHA_FIST_KIND = new.kind {
    id = "giga/alpha-fist",
    pool = "attack",
    state = { tick = "u8", exploded = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.alpha_fist)
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            local s = me.state :: FistState
            s.tick = 0
            s.exploded = false
            battle.play_sound(SFX.burst)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: FistState
            s.tick += 1
            if not s.exploded then
                local p = me.pos
                me.pos = Vec3.new(int.i32(p.x + me.facing * 0x04_0000), p.y, p.z) -- 4 px/t
                me:set_panel_from_coordinates()
                local opp_side = bit32.bxor(me.alliance, 1)
                local hit_target = false
                if field.valid(me.panel_x, me.panel_y) then
                    for _, opp in battle.alive_actors(opp_side) do
                        if not opp:status("dead") and opp.panel_x == me.panel_x and opp.panel_y == me.panel_y then
                            hit_target = true
                            break
                        end
                    end
                end
                local at_edge = not field.valid(me.panel_x + me.facing, me.panel_y)
                if hit_target or at_edge or s.tick >= 60 then
                    s.exploded = true
                    local cx_p = math.clamp(me.panel_x, 1, 6)
                    local cy_p = math.clamp(me.panel_y, 1, 3)
                    dim_hitbox(me, {
                        panel_x = cx_p,
                        panel_y = cy_p,
                        element = 0,
                        z = 0x10_0000,
                        region = regions.square,
                        hit_effect = sparks.blast,
                        target = collision.hits_navis,
                        self_type = collision.breaking,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    battle.region_effects(cx_p, cy_p, regions.square, me.alliance, FX.blast, 0x10_0000)
                    battle.play_sound(SFX.blast)
                    battle.shake_camera(3, 20)
                    battle.palette_flash(0, 12, true, true)
                    me.anim, me.anim_loaded = 2, 0xFF
                    s.tick = 0
                end
            else
                if s.tick >= 16 then
                    me:set_lifecycle("destroy")
                    return
                end
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

local ALPHARMOM_KIND = new.kind {
    id = "giga/alpharmom-controller",
    pool = "effect",
    update = navi_helpers.navi_phases {
        name = "AlphArmΩ",
        no_anti_navi = true,
        appear = appear_alpharm,
        effect = function(me: Object)
            if me.phase_init == 0 then
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer == 21 then
                me.anim, me.anim_loaded = 0x0E, 0xFF
                battle.play_sound(SFX.fade)
            elseif me.timer == 42 then
                local _, ty = enemy_target(me.alliance)
                local sx = me.panel_x + me.facing
                if field.valid(sx, ty) then
                    local f = battle.spawn(ALPHA_FIST_KIND)
                    if f then
                        f.panel_x, f.panel_y = sx, ty
                        f.alliance, f.flip = me.alliance, me.flip
                        f.run_while_dimmed = true
                        f:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    end
                end
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 115 then
                end_giga_navi(me)
            end
        end,
        leave = navi_helpers.leave_shader_alpha(10, 0, 15, 7),
    },
}

-- =============================================================================
-- BLUE GIGA 5: Bass+ (`bass-137`, 0x137) - DarkHole/DarkLicense checked in rules/init.luau!
-- Summons Bass (08-12), teleports to `(enemy_col - dir, 2)`, plays anim `0x0B`,
-- spawns 3x `10-51` (`bass-breaker`, SFX 0xB2) breaking vertical column `(x+dir, y=1..3)`!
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
            sp:load(SPR.bass_breaker)
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            ;(me.state :: BreakerState).tick = 0
            dim_hitbox(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = 0,
                z = 0x10_0000,
                region = regions.single,
                hit_effect = sparks.blast,
                target = collision.hits_navis,
                self_type = collision.breaking,
                damage = me.damage,
                stamina = me.stamina,
                hit_mod = 3,
            })
            field.break_panel(me.panel_x, me.panel_y)
            battle.effect(me.pos, FX.crack)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local s = me.state :: BreakerState
            s.tick += 1
            if battle.over() or s.tick >= 20 then
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type BassPlusState = { target_col: number, home_x: number, home_y: number, ok: boolean }

local BASS_PLUS_KIND = new.kind {
    id = "giga/bass-plus-controller",
    pool = "effect",
    state = { target_col = "u8", home_x = "u8", home_y = "u8", ok = "bool" },
    update = navi_helpers.navi_phases {
        name = "Bass+",
        appear = navi_helpers.appear_shader(SPR.bass, 10, 6, 11, 32, nil, false),
        effect = function(me: Object)
            local s = me.state :: BassPlusState
            if me.phase_init == 0 then
                s.home_x, s.home_y = me.panel_x, me.panel_y
                local ex, _ = enemy_target(me.alliance)
                local stand_x = ex - me.facing
                s.target_col = ex
                s.ok = field.valid(stand_x, 2) and field.solid(stand_x, 2)
                if not s.ok then
                    end_giga_navi(me)
                    return
                end
                me.anim, me.anim_loaded = 3, 0xFF
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer == 4 then
                navi_helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), navi_helpers.WARP_OUT_FX)
                navi_helpers.move_navi(me, s.target_col - me.facing, 2)
                navi_helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), navi_helpers.WARP_IN_FX)
                me.anim, me.anim_loaded = 0x0A, 0xFF
                battle.play_sound(SFX.warp)
            elseif me.timer == 29 then
                me.anim, me.anim_loaded = 0x0B, 0xFF
            elseif me.timer == 36 then
                local col = me.panel_x + me.facing
                if field.valid(col, 2) then
                    local dmg_word = int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16)))
                    for py = 1, 3 do
                        local b = battle.spawn(BASS_BREAKER_KIND)
                        if b then
                            b.panel_x, b.panel_y = col, py
                            b.alliance, b.flip = me.alliance, me.flip
                            b.run_while_dimmed = true
                            b:set_damage_word(dmg_word)
                        end
                    end
                    battle.play_sound(SFX.checkmate)
                    battle.shake_camera(2, 60)
                end
            elseif me.timer == 72 then
                navi_helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), navi_helpers.WARP_OUT_FX)
                navi_helpers.move_navi(me, s.home_x, s.home_y)
                navi_helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), navi_helpers.WARP_IN_FX)
                me.anim, me.anim_loaded = 0, 0xFF
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 76 then
                end_giga_navi(me)
            end
        end,
        leave = navi_helpers.leave_shader_alpha(10, 11),
    },
}

local function dim_hook(kind: Kind): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        return dimming_chips.spawn(kind, user, spec, true)
    end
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
        flags = { "dimming", "has_damage", "library" },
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
        flags = { "dimming", "has_damage", "library" },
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
