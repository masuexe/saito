--!strict
-- EXE2 Complete Program Advances (all 32 PAs: IDs 272..=303 / `0x110..=0x12F`), verified against `AE2E` (`bn2.gba`):
--   - CRITICAL ORDERING: Orders 1..8 register all 8 5-chip Omega code-runs (`count = 5`) BEFORE
--     Orders 9..16 register the 8 3-chip Zeta code-runs (`count = 3`), matching ROM `L = 5 -> 4 -> 3`
--     scan priority (`0x0800BD50`, `0x0800C0A8`) so 5 consecutive letters form Omega rather than Zeta!
--   - Orders 17..45 register all 16 Sequence PAs (including V1/V2/V3 Navi and 4 Gospel variants).
--   - All 6 `ChipAct24` Navi-summon PAs (`Gater`, `GtsShoot`, `BigHeart`, `BodyGrd`, `2xHero`, `Darkness`)
--     bypass `AntiNavi` (`no_anti_navi = true`), and none of them have `0x04` (`Navi+` does not apply).

local anims = require("../lib/anims")
local api = require("../rules/api")
local attachment = require("../objects/attachment")
local blades = require("./sword")
local bodies = require("./body")
local bombs = require("./bomb")
local cannons = require("./cannon")
local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local fields = require("./field")
local hitbox = require("../lib/hitbox")
local looks = require("@exelib/looks")
local navi_helpers = require("./navis/helpers")
local navis = require("./navis")
local punches = require("./punch")
local ranged = require("./ranged")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local spreaders = require("./spreader")
local statuses = require("../rules/status")
local styles = require("../rules/styles")
local supports = require("./support")
local swords = require("../lib/swords")
local waves = require("./wave")
local zeta = require("../lib/zeta")

local SOLID_PANEL = 0x10
local OCCUPIED_PANEL = 0x3F880080
local DRAIN_ELEMENT = 5
local DRAIN_DAMAGE = 1
local DRAIN_COUNTER = 0x81

local PA_CODES: { string } = {}
local SWORD_HIT = { hits = collision.hits_navis, is = collision.slash }

local SPR = {
    megaman = asset.sprite("megaman"),
    shadoman = asset.sprite("shadoman"),
    gospel = asset.sprite("gospel"),
    gospel_breath = asset.sprite("gospel-breath"),
    gutsman = asset.sprite("gutsman"),
    protoman = asset.sprite("protoman"),
    bass = asset.sprite("bass"),
    darkness_pillar = asset.sprite("darkness-pillar"),
    gateman = asset.sprite("gateman"),
    roll = asset.sprite("roll"),
    bigheart = asset.sprite("bigheart"),
    sword = asset.sprite("sword"),
    lifeswrd_slash = asset.sprite("lifeswrd-slash"),
    fist_arm = asset.sprite("ratton-arm"),
    arrows_bow = asset.sprite("arrows-bow"),
    hvystamp_boot = asset.sprite("hvystamp-boot"),
    spreader_muzzle = asset.sprite("spreader-muzzle"),
    spreader_burst_fx = asset.sprite("spreader-burst-fx"),
    treebom_seed = asset.sprite("treebom-seed"),
    pharaohman = asset.sprite("pharaohman"),
    timebomb_plus = asset.sprite("timebomb-plus"),
    crsshld = asset.sprite("crsshld"),
    explosion = asset.sprite("explosion"),
    napalm_explosion = asset.sprite("napalm-explosion"),
    puff = asset.sprite("small-puff"),
    charge_glow = asset.sprite("charge-glow"),
    hit_spark = asset.sprite("hit-spark"),
    shadow_shuriken = asset.sprite("shadow-shuriken"),
    gtsshoot_trail = asset.sprite("gtsshoot-trail"),
    heal = asset.sprite("heal"),
    dash = asset.sprite("dash"),
    gater_1 = asset.sprite("gater-1"),
    gater_2 = asset.sprite("gater-2"),
    gater_3 = asset.sprite("gater-3"),
    gater_4 = asset.sprite("gater-4"),
    gater_5 = asset.sprite("gater-5"),
    gater_6 = asset.sprite("gater-6"),
    gater_7 = asset.sprite("gater-7"),
}

local LOOKS = {
    punch_arm = attachment.look { sprite = SPR.fist_arm, anim = 0, palette = 0 },
    arrows_windup = attachment.look { sprite = SPR.arrows_bow, anim = 0, palette = 0 },
    arrows_fire = attachment.look { sprite = SPR.arrows_bow, anim = 1, palette = 0 },
    arrows_end = attachment.look { sprite = SPR.arrows_bow, anim = 2, palette = 0 },
    hvystamp_boot = attachment.look { sprite = SPR.hvystamp_boot, anim = 0, palette = 0 },
    crsshld = attachment.look { sprite = SPR.crsshld, anim = 0, palette = 0 },
    crsshld_end = attachment.look { sprite = SPR.crsshld, anim = 2, palette = 0 },
}

local FX = {
    blast = new.effect { sprite = SPR.explosion, anim = 0, palette = 0, steps = 29 },
    ultrabmb_ring = new.effect { sprite = SPR.explosion, anim = 1, palette = 0, steps = 8 },
    napalm_blast = new.effect { sprite = SPR.napalm_explosion, anim = 0, palette = 0, steps = 19 },
    puff = new.effect { sprite = SPR.puff, anim = 1, palette = 0, steps = 16 },
    warp = new.effect { sprite = SPR.puff, anim = 0, palette = 0, steps = 16 },
    spreader_muzzle = new.effect { sprite = SPR.spreader_muzzle, anim = 0, palette = 0, steps = 7 },
    burst_wave = new.effect { sprite = SPR.spreader_burst_fx, anim = 2, palette = 0, steps = 7 },
    burst_spark = new.effect { sprite = SPR.spreader_burst_fx, anim = 1, palette = 0, steps = 12 },
    break_spark = new.effect { sprite = SPR.hit_spark, anim = 8, palette = 0, steps = 5 },
    gater_blast = new.effect { sprite = SPR.hit_spark, anim = 8, palette = 0, steps = 5 },
    life_slash = new.effect { sprite = SPR.lifeswrd_slash, anim = 0, palette = 0, steps = 15 },
    hero_slash = new.effect { sprite = SPR.dash, anim = 0, palette = 0, steps = 15 },
    shuriken = new.effect { sprite = SPR.shadow_shuriken, anim = 0, palette = 0, steps = 15 },
    countdown_3 = new.effect { sprite = SPR.charge_glow, anim = 0, palette = 0, steps = 20 },
    countdown_2 = new.effect { sprite = SPR.charge_glow, anim = 1, palette = 0, steps = 20 },
    countdown_1 = new.effect { sprite = SPR.charge_glow, anim = 2, palette = 0, steps = 25 },
    countdown_bass_3 = new.effect { sprite = SPR.charge_glow, anim = 0, palette = 0, steps = 12 },
    countdown_bass_2 = new.effect { sprite = SPR.charge_glow, anim = 1, palette = 0, steps = 12 },
    countdown_bass_1 = new.effect { sprite = SPR.charge_glow, anim = 2, palette = 0, steps = 12 },
    darkness_pillar = new.effect { sprite = SPR.darkness_pillar, anim = 0, palette = 0, steps = 12 },
    heal = new.effect { sprite = SPR.heal, anim = 0, palette = 0, steps = 16 },
}

local SFX = {
    buster = asset.sound("buster-shot"), -- 0x6E
    recover = asset.sound("sfx-recover"), -- 0x72
    appear = asset.sound("appear"), -- 0x92
    navi_appear = asset.sound("navi-appear"), -- 0xDE
    cannon = asset.sound("cannon"), -- 0x74
    sword = asset.sound("sword-swing"), -- 0x75
    blast = asset.sound("hit-bomb"), -- 0x76
    throw = asset.sound("minibomb-throw"), -- 0x77
    crack = asset.sound("panel-crack"), -- 0x7B
    spreader = asset.sound("spreader"), -- 0x7D
    prism_land = asset.sound("prism-land"), -- 0x7E
    charge_shot = asset.sound("charge-shot"), -- 0x7F
    heat_pillar = asset.sound("heat-pillar"), -- 0x80
    flame = asset.sound("flamethrower"), -- 0x82
    tick = asset.sound("timebomb-tick"), -- 0x8A
    tick_last = asset.sound("timebomb-last"), -- 0x8B
    shield = asset.sound("shield"), -- 0x8C
    invisible = asset.sound("invisible"), -- 0x91
    fade = asset.sound("fade"), -- 0x93
    burst = asset.sound("burst"), -- 0x94
    warp = asset.sound("warp"), -- 0xA8
    buster_charge = asset.sound("buster-charge"), -- 0xB5
    shuriken_throw = asset.sound("shuriken-throw"), -- 0xB7
    pa_roll = asset.sound("pa-roll"), -- 0xCA
    big_sword = asset.sound("big-sword-swing"), -- 0xD6
    bass_swoop = asset.sound("bass-swoop"), -- 0xE1
    big_blast = asset.sound("big-explosion"), -- 0xED
    curse_bite = asset.sound("curse-bite"), -- 0x111
    gater_open = asset.sound("aura-strip"), -- 0x113 (`0x080A1D2A` GateMan chest gate open)
    bass_countdown = asset.sound("bass-countdown"), -- 0x12B
}

local function megaman_style_palette(side: number): number
    local p = battle.player(side)
    if p then
        return styles.navi_palette(side, p) or 0
    end
    return 0
end

local function dim_spawn(kind: Kind, user: Object, spec: DimmingChipSpec, side_only: boolean?): Object?
    local o = dimming_chips.spawn(kind, user, spec, side_only)
    if o and spec.bonus ~= 0 then
        o:set_damage_word(dimming_chips.damage_plus(o, spec.bonus))
    end
    return o
end

local function random_enemy_panel(side: number): (number?, number?)
    local opp_side = bit32.bxor(side, 1)
    local list: { number } = {}
    for y = 1, 3 do
        for x = 1, 6 do
            local p = field.panel(x, y)
            if p and p.alliance == opp_side then
                table.insert(list, bit32.bor(x, bit32.lshift(y, 4)))
            end
        end
    end
    if #list == 0 then
        return nil, nil
    end
    local pick = list[(battle.rng_positive() % #list) + 1]
    return bit32.band(pick, 7), bit32.rshift(pick, 4)
end

-- AE2E `0x08008B8C` (`FindFrontmostEnemyFreeColumnPanels`): front-to-back scan of opponent columns.
local function frontmost_enemy_free_panel(side: number): (number?, number?)
    local opp_side = bit32.bxor(side, 1)
    local start_x, end_x, step_x = if side == 0 then 1 else 6, if side == 0 then 6 else 1, if side == 0 then 1 else -1
    local x = start_x
    while (step_x > 0 and x <= end_x) or (step_x < 0 and x >= end_x) do
        local rows: { number } = {}
        for y = 1, 3 do
            local p = field.panel(x, y)
            if p and p.alliance == opp_side and field.check(x, y, SOLID_PANEL, OCCUPIED_PANEL) then
                table.insert(rows, y)
            end
        end
        if #rows > 0 then
            return x, rows[(battle.rng_positive() % #rows) + 1]
        end
        x += step_x
    end
    return nil, nil
end

-- AE2E `0x080BBE7C`: rising `"14-01"` `anim 1` puff (`pal 0` smoke / `pal 1` poison mist, `vz = +2 px/f`, `16`f).
type RisingPuffState = { pal: number }

local RISING_PUFF_KIND = new.kind {
    id = "pa/rising-puff",
    pool = "effect",
    state = { pal = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.puff)
            sp.shadow = "with_sprite"
            sp.palette = (me.state :: RisingPuffState).pal
            me.anim, me.anim_loaded = 1, 0xFF
            me.timer = 16
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.dimmed() then
                return
            end
            local p = me.pos
            me.pos = Vec3.new(p.x, p.y, int.i32(p.z + 0x02_0000))
            me.timer -= 1
            if me.timer <= 0 then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function spawn_rising_puff(pos: Vec3, pal: number)
    local o = battle.spawn(RISING_PUFF_KIND, pos)
    if o then
        local os = o.state :: RisingPuffState
        os.pal = pal
    end
end

local function random_enemy_free_panel(side: number): (number?, number?)
    local opp_side = bit32.bxor(side, 1)
    local list: { number } = {}
    for y = 1, 3 do
        for x = 1, 6 do
            local p = field.panel(x, y)
            if p and p.alliance == opp_side and field.check(x, y, SOLID_PANEL, OCCUPIED_PANEL) then
                table.insert(list, bit32.bor(x, bit32.lshift(y, 4)))
            end
        end
    end
    if #list == 0 then
        return nil, nil
    end
    local pick = list[(battle.rng_positive() % #list) + 1]
    return bit32.band(pick, 7), bit32.rshift(pick, 4)
end

local function push_target_one_panel(attacker: Object, tx: number, ty: number)
    local opp_side = bit32.bxor(attacker.alliance, 1)
    for _, opp in battle.alive_actors(opp_side) do
        if
            opp.panel_x == tx
            and opp.panel_y == ty
            and not opp:status("dead")
            and not opp:status("super_armor")
            and opp:can_move()
        then
            local nx = opp.panel_x + attacker.facing
            if field.valid(nx, ty) then
                local p = field.panel(nx, ty)
                if p and p.alliance == opp.alliance and field.check(nx, ty, SOLID_PANEL, OCCUPIED_PANEL) then
                    opp.panel_x = nx
                    opp.future_panel_x, opp.future_panel_y = nx, ty
                    opp:set_coordinates_from_panel()
                    if opp.has_collision then
                        opp.collision.panel_x, opp.collision.panel_y = nx, ty
                    end
                end
            end
        end
    end
end

-- =============================================================================
-- 1. Zeta (300f = 5.0s) & Omega (600f = 10.0s) Rapid-Fire PA Actions:
--    `z-canon1..3` (`1..3`), `z-ball` (`4`), `z-raton1..3` (`5..7`),
--    `o-canon1..3` (`1..3`), `o-ball` (`4`), `o-raton1..3` (`5..7`)
-- =============================================================================
local function make_zeta_action(id: string, mode_tier: number): Action
    return new.action {
        id = id,
        update = function(me: Object)
            zeta.activate(me, nil, mode_tier, 300)
        end,
    }
end

local function make_omega_action(id: string, mode_tier: number): Action
    return new.action {
        id = id,
        update = function(me: Object)
            zeta.omega(me, nil, mode_tier)
        end,
    }
end

-- =============================================================================
-- 2. H-Burst (`275`, `remaining = 5`) & M-Burst (`283`, `remaining = 10`):
--    AE2E `ChipAct27_Burst` (`0x0808799E`) + `Atk 0x36` (`0x080AC4EE`):
--    - Non-dimming, `15`f shoot hold (`0c-23` muzzle + `SFX 0x7D`), `60`f / `110`f lockout.
--    - `tst remaining, #1` (`0x080AC5FA`): odd `remaining` -> `X`, even `remaining` -> `+`!
--      (`H-Burst` `5..1` = `X, +, X, +, X`; `M-Burst` `10..1` = `+, X, +, X, ...`).
--    - `self_idx = 1` (`collision.attack` non-Invis-piercing), `hit_mod = 0` on ALL waves!
-- =============================================================================
type BurstShotState = { stage: number, remaining: number, tick: number }

local function spawn_burst_wave(me: Object, remaining: number)
    local reg = if bit32.band(remaining, 1) == 1 then regions.x else regions.plus
    hitbox.spawn(me, {
        panel_x = me.panel_x,
        panel_y = me.panel_y,
        element = 0,
        z = 0x10_0000,
        region = reg,
        hit_effect = nil,
        target = collision.hits_navis,
        self_type = collision.attack,
        damage = me.damage,
        stamina = me.stamina,
        hit_mod = 0,
    })
    battle.region_effects(me.panel_x, me.panel_y, reg, me.alliance, FX.burst_wave, 0x10_0000)
end

local BURST_SHOT_KIND = new.kind {
    id = "pa/burst-shot",
    pool = "attack",
    state = { stage = "u8", remaining = "u8", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = false
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            local s = me.state :: BurstShotState
            s.stage = 0
            s.tick = 0
            if s.remaining == 0 then
                s.remaining = 5
            end
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.nothing, collision.hits_navis, 0)
            me.collision:set_hit_effect(nil)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                if (me.state :: BurstShotState).stage == 0 then
                    c:present()
                end
                return
            end
            local s = me.state :: BurstShotState
            if s.stage == 0 then
                if c.hit_flags ~= 0 then
                    c:set_region(nil)
                    s.stage = 1
                    spawn_burst_wave(me, s.remaining)
                    s.remaining -= 1
                    if s.remaining == 0 then
                        me:set_lifecycle("destroy")
                        return
                    end
                    s.tick = 8
                    return
                end
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) then
                    c:set_region(nil)
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x = nx
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
                c.panel_x, c.panel_y = nx, me.panel_y
                c:present()
            else
                s.tick -= 1
                if s.tick == 0 then
                    spawn_burst_wave(me, s.remaining)
                    s.remaining -= 1
                    if s.remaining == 0 then
                        me:set_lifecycle("destroy")
                        return
                    end
                    s.tick = 8
                end
            end
        else
            me:destroy()
        end
    end,
}

type BurstActState = { timer: number, fired: boolean }

local function make_burst_action(id: string, max_blasts: number): Action
    return new.action {
        id = id,
        state = { timer = "u16", fired = "bool" },
        update = function(me: Object, s: BurstActState)
            if me.step_init == 0 then
                -- AE2E `ChipAct27_Burst` (`0x080879CE`): uses Style buster shoot pose (`mm_runtime[+0x13]`), NOT Cannon raise.
                me:set_animation(anims.buster_shoot(me))
                me:open_counter_window()
                me:set_status("using_action", true)
                s.timer = 0
                s.fired = false
                me.step_init = 4
                return
            end
            if not s.fired then
                s.fired = true
                s.timer = 15
                battle.play_sound(SFX.spreader)
                battle.effect(me.pos, FX.spreader_muzzle, bit32.bxor(me.alliance, me.flip))
                local sx = me.panel_x + me.facing
                if field.valid(sx, me.panel_y) then
                    local o = battle.spawn(BURST_SHOT_KIND)
                    if o then
                        o.panel_x, o.panel_y = sx, me.panel_y
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = 0
                        o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                        ;(o.state :: BurstShotState).remaining = max_blasts
                    end
                end
            else
                s.timer -= 1
                if s.timer == 0 then
                    me:exit_attack()
                end
            end
        end,
    }
end

-- =============================================================================
-- 3. Arrows (`288`): AE2E `ChipAct23` (`0x08087778` `sub = 4`) + `Atk 0x24` (`0x080A9C58`):
--    `24`f bow windup (`0c-15` `anim 0`), `10` arrows every `10`f (`SFX 0x7D`, `0c-15` `anim 6`),
--    `4`f/panel, `collision.attack`, `hit_mod = 1` (flinch without mercy flash), `20`f lockout!
-- =============================================================================
type ArrowShotState = { step_tick: number }

local ARROW_SHOT_KIND = new.kind {
    id = "pa/arrow-shot",
    pool = "attack",
    state = { step_tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.arrows_bow)
            sp.shadow = "with_sprite"
            -- AE2E `Atk24` (`0x080A9CC4`): `"0c-15"` faces right natively (`SpriteSetFlip(alliance)`, NO XOR!).
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 6, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            ;(me.state :: ArrowShotState).step_tick = 4
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 1)
            me.collision:set_hit_effect(sparks.plain)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                if c.hit_flags ~= 0 then
                    battle.effect(me.pos, FX.burst_spark)
                end
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local s = me.state :: ArrowShotState
            s.step_tick -= 1
            if s.step_tick == 0 then
                s.step_tick = 4
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) then
                    c:set_region(nil)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x = nx
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type ArrowsState = { timer: number, shots: number }

local ARROWS_ACTION = new.action {
    id = "arrows/action",
    state = { timer = "u16", shots = "u8" },
    update = function(me: Object, s: ArrowsState)
        if me.step_init == 0 then
            me:set_animation(anims.CANNON_RAISE)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, LOOKS.arrows_windup, "related", 0)
            s.timer = 0
            s.shots = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.shots < 10 and s.timer >= 24 and (s.timer - 24) % 10 == 0 then
            s.shots += 1
            attachment.attach(me, LOOKS.arrows_fire, "related", 0)
            battle.play_sound(SFX.spreader)
            local sx = me.panel_x + me.facing
            if field.valid(sx, me.panel_y) then
                local o = battle.spawn(ARROW_SHOT_KIND)
                if o then
                    o.panel_x, o.panel_y = sx, me.panel_y
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = 0
                    o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                end
            end
            if s.shots == 10 then
                attachment.attach(me, LOOKS.arrows_end, "related", 0)
            end
        end
        if s.shots >= 10 and s.timer >= 122 then
            me.related1 = nil
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 4. UltraBmb (`289`): AE2E `ChipAct28` (`0x08087A54`) + `Atk 0x3A` (`0x080ACE98`):
--    `7`f throw (`SFX 0x77`), `0c-28` `anim 0` seed `46`f arc 3 panels ahead,
--    `400` Null `Break` (`collision.breaking`) `3x3` (`regions.square`), `SFX 0xED`,
--    cracks/breaks all 9 panels (`0x080010D8` -> `PanelApplyGeddon1`), then spawns
--    `5` cascading 3-panel `Eff00[0x25]` (`14-00 anim 1`) blast rings every `8`f (`Region 0x16..0x12`)!
-- =============================================================================
local ULTRABMB_WAVES: { { { number } } } = {
    -- Region 0x16 -> 0x15 -> 0x14 -> 0x13 -> 0x12 (`0x080AD08E`: `r3 = remaining + 0x11` for `5..1`)
    { { -1, -1 }, { 0, 1 }, { 1, 1 } },
    { { 0, -1 }, { -1, 0 }, { 1, 0 } },
    { { 0, 0 }, { 1, -1 }, { -1, 1 } },
    { { 0, -1 }, { 1, 0 }, { -1, 1 } },
    { { -1, -1 }, { 1, -1 }, { 0, 1 } },
}

type UltraBombState = {
    stage: number,
    wave_idx: number,
    land_px: number,
    land_py: number,
    vx: number,
    vy: number,
    vz: number,
    ticks: number,
}

local ULTRABMB_SHOT_KIND = new.kind {
    id = "pa/ultrabmb-shot",
    pool = "attack",
    state = {
        stage = "u8",
        wave_idx = "u8",
        land_px = "i8",
        land_py = "i8",
        vx = "i32",
        vy = "i32",
        vz = "i32",
        ticks = "u8",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.treebom_seed)
            sp.shadow = "ground"
            sp:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            local s = me.state :: UltraBombState
            local end_x = (40 * s.land_px - 140) * 0x10000
            local end_y = (24 * s.land_py - 20) * 0x10000
            local flight = 46
            s.stage = 0
            s.wave_idx = 0
            s.ticks = flight
            s.vx = math.floor((end_x - me.pos.x) / flight)
            s.vy = math.floor((end_y - me.pos.y) / flight)
            s.vz = 0x03_9800
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                return
            end
            local s = me.state :: UltraBombState
            if s.stage == 0 then
                if s.ticks > 0 then
                    local p = me.pos
                    local nz = math.max(0, int.i32(p.z + s.vz))
                    me.pos = Vec3.new(int.i32(p.x + s.vx), int.i32(p.y + s.vy), nz)
                    s.vz = int.i32(s.vz - 0x2800)
                    s.ticks -= 1
                    me:update_sprite()
                    return
                end
                local lx, ly = s.land_px, s.land_py
                local end_x = (40 * lx - 140) * 0x10000
                local end_y = (24 * ly - 20) * 0x10000
                me.pos = Vec3.new(end_x, end_y, 0)
                me.visible = false
                if field.valid(lx, ly) and field.solid(lx, ly) then
                    hitbox.spawn(me, {
                        panel_x = lx,
                        panel_y = ly,
                        element = 0,
                        z = 0,
                        region = regions.square,
                        hit_effect = sparks.breaking,
                        target = collision.hits_navis,
                        self_type = collision.breaking,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    -- AE2E `0x080AD02A` -> `0x080010D8` (`PanelApplyGeddon1` across all 9 panels of `3x3`!).
                    for dy = -1, 1 do
                        for dx = -1, 1 do
                            local px, py = lx + dx, ly + dy
                            if field.valid(px, py) then
                                field.crack(px, py)
                            end
                        end
                    end
                    battle.effect(Vec3.new(end_x, end_y, 0), FX.napalm_blast)
                    battle.play_sound(SFX.big_blast)
                    s.stage = 1
                    s.wave_idx = 1
                    s.ticks = 2
                    return
                else
                    -- AE2E `0x080AD058`: rising smoke puff (`14-01 anim 1 pal 0`) on miss.
                    spawn_rising_puff(Vec3.new(end_x, end_y, 0), 0)
                    me:set_lifecycle("destroy")
                    return
                end
            else
                s.ticks -= 1
                if s.ticks > 0 then
                    return
                end
                local wave = ULTRABMB_WAVES[s.wave_idx]
                local dir = me.facing
                if wave then
                    for _, pt in wave do
                        local px = s.land_px + pt[1] * dir
                        local py = s.land_py + pt[2] * dir
                        if field.valid(px, py) then
                            local cx, cy = field.center(px, py)
                            battle.effect(Vec3.new(cx, cy, 0), FX.ultrabmb_ring)
                        end
                    end
                end
                s.wave_idx += 1
                if s.wave_idx > #ULTRABMB_WAVES then
                    me:set_lifecycle("destroy")
                else
                    s.ticks = 8
                end
            end
        else
            me:destroy()
        end
    end,
}

type ThrowActState = { timer: number }

local ULTRABMB_ACTION = new.action {
    id = "ultrabmb/action",
    state = { timer = "u16" },
    update = function(me: Object, s: ThrowActState)
        if me.step_init == 0 then
            me:set_animation(anims.BOMB_THROW)
            me:open_counter_window()
            me:set_status("using_action", true)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 7 then
            battle.play_sound(SFX.throw)
            local p = me.pos
            local origin = Vec3.new(int.i32(p.x - me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000))
            local o = battle.spawn(ULTRABMB_SHOT_KIND, origin)
            if o then
                o.panel_x, o.panel_y = me.panel_x, me.panel_y
                o.alliance, o.flip = me.alliance, me.flip
                o.element = 0
                o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                local os = o.state :: UltraBombState
                os.land_px = me.panel_x + me.facing * 3
                os.land_py = me.panel_y
            end
        elseif s.timer >= 19 then
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 5. LifeSrd1..3 (`290..292`): `400 / 500 / 600` Null `2x3` (`regions.wide_long`),
--    hilt `0c-00`, slash arc `0c-2a` `anim 0` (`lifeswrd-slash`), `SFX 0xD6`!
-- =============================================================================
local function make_lifesrd_action(id: string): Action
    return swords.slash {
        id = id,
        blade = swords.blade,
        hit = { region = regions.wide_long, collision = SWORD_HIT, hit_mod = 3 },
        effect = FX.life_slash,
        sound = swords.big_swing,
    }
end

-- =============================================================================
-- 6. Punch (`293`): AE2E `ChipAct52_Punch` (`0x08088E52`) + `Atk 0x8D` (`0x080B848C` `sub = 3`):
--    `6` row-traveling rocket-fist projectiles (`0c-13` `anim 1`, `8.0` px/f, `10`f apart, `SFX 0x7F`),
--    `Break + Confuse (180f) + 1-panel Knockback`, `hit_mod = 1` on all 6, `20`f lockout!
-- =============================================================================
local PUNCH_ROCKET_KIND = new.kind {
    id = "pa/punch-rocket",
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
            sp:load(SPR.fist_arm)
            -- AE2E `Atk8D` (`0x080B84DC..0x080B84EE`): `SpriteHasShadow`, `SpriteSetFlip(alliance)` (NO XOR!), `z = 0`.
            sp.shadow = "ground"
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.pushing_break, collision.hits_navis, 1)
            me.collision.status_base = statuses.confuse
            me.collision:set_hit_effect(sparks.breaking)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                push_target_one_panel(me, me.panel_x, me.panel_y)
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x08_0000), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type PunchPaState = { timer: number, hits: number }

local PUNCH_PA_ACTION = new.action {
    id = "punch/action",
    state = { timer = "u16", hits = "u8" },
    update = function(me: Object, s: PunchPaState)
        if me.step_init == 0 then
            me:set_animation(anims.PUNCH_COMBO)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, LOOKS.punch_arm, "related", 0)
            battle.play_sound(SFX.charge_shot)
            s.timer = 0
            s.hits = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.hits < 6 and s.timer >= 4 and (s.timer - 4) % 10 == 0 then
            s.hits += 1
            if s.hits > 1 then
                battle.play_sound(SFX.charge_shot)
            end
            local sx = me.panel_x + me.facing
            if field.valid(sx, me.panel_y) then
                local o = battle.spawn(PUNCH_ROCKET_KIND)
                if o then
                    o.panel_x, o.panel_y = sx, me.panel_y
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = 0
                    o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                end
            end
            if s.hits == 6 then
                me.related1 = nil
                me:set_animation(anims.PANLOUT_END)
            end
        end
        if s.hits >= 6 and s.timer >= 59 then
            me.related1 = nil
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 7. Curse (`294`): AE2E `ChipAct19_CurseShield` (`0x080873CA` `sub = 6`) + `Atk 0x4F` (`0x080AF1F0`):
--    `26`f guard (`0c-2f` `anim 0`, `SFX 0x8C`) + `6`f put-away (`anim 2`), `20`f lockout;
--    when struck, fires **3 simultaneous `500`-damage skulls across ALL 3 ROWS (`y = 1, 2, 3`)**
--    at `12.0` px/f (`anim 3` -> chomp `anim 4` + `SFX 0x111` on impact)!
-- =============================================================================
type CurseBiteState = { chomp_ticks: number }

local CURSE_BITE_KIND = new.kind {
    id = "pa/curse-bite",
    pool = "attack",
    state = { chomp_ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.crsshld)
            sp.shadow = "with_sprite"
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 3, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            ;(me.state :: CurseBiteState).chomp_ticks = 0
            if not me:create_collision() then
                me:free()
                return
            end
            -- AE2E `Atk4F` (`0x080AF268`): 0-damage probe while flying; deals `500` at `anim 4` keyframe (`tick 9`).
            me:setup_collision(collision.nothing, collision.hits_navis, 0)
            me.collision:set_hit_effect(nil)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            local s = me.state :: CurseBiteState
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if s.chomp_ticks > 0 then
                if not battle.dimmed() then
                    s.chomp_ticks -= 1
                    -- AE2E `0x080AF304..0x080AF328`: `0c-2f anim 4` keyframe (`flags & 0x01`) is at tick 9 (`1+7+1`).
                    if s.chomp_ticks == 3 then
                        hitbox.spawn(me, {
                            panel_x = me.panel_x,
                            panel_y = me.panel_y,
                            element = 0,
                            z = 0,
                            region = regions.single,
                            hit_effect = sparks.breaking,
                            target = collision.hits_navis,
                            self_type = collision.attack,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                        battle.play_sound(SFX.curse_bite)
                    end
                    me:update_sprite()
                end
                if s.chomp_ticks == 0 then
                    me.visible = false
                    me:set_lifecycle("destroy")
                end
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                me.anim, me.anim_loaded = 4, 0xFF
                s.chomp_ticks = 12
                me:update_sprite()
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x0C_0000), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type CurseActState = { timer: number, bit: boolean }

local CURSE_ACTION = new.action {
    id = "curse/action",
    state = { timer = "u16", bit = "bool" },
    update = function(me: Object, s: CurseActState)
        if me.step_init == 0 then
            me:set_animation(anims.idle(me))
            me:set_status("guard", true)
            me:set_status("using_action", true)
            attachment.attach(me, LOOKS.crsshld, "related", 0)
            battle.play_sound(SFX.shield)
            s.timer = 0
            s.bit = false
            me.step_init = 4
            return
        end
        s.timer += 1
        if not s.bit and s.timer <= 26 and me.collision.guard_dirs ~= 0 then
            s.bit = true
            me.related1 = nil
            me:set_status("guard", false)
            local sx = me.panel_x + me.facing
            local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            for ry = 1, 3 do
                if field.valid(sx, ry) then
                    local b = battle.spawn(CURSE_BITE_KIND)
                    if b then
                        b.panel_x, b.panel_y = sx, ry
                        b.alliance, b.flip = me.alliance, me.flip
                        b.element = 0
                        b:set_damage_word(word)
                    end
                end
            end
            s.timer = 26
        elseif not s.bit and s.timer == 26 then
            me:set_status("guard", false)
            attachment.attach(me, LOOKS.crsshld_end, "related", 0)
        end
        if s.timer >= 32 then
            me.related1 = nil
            me:set_status("guard", false)
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 8. TimeBom+ (`295`, `timebom`): AE2E `DimChip11` (`0x080C4564`) + `Atk 0x29` (`0x080AA770` `sub = 0`):
--    Dimming `300`-HP Class-1 obstacle on a random enemy-owned panel (fizzles if team already has a TimeBom!);
--    `3 x 60f + 30f ("0" anim 4, SFX 0x8B) = 210f` countdown -> `500` Null `collision.attack` (`hit_mod = 3`)
--    across all panels currently owned by `(me.panel_x, me.panel_y)`'s side!
-- =============================================================================
type TimeBomPlusState = { sub: number, ticks: number, owner_side: number }

local function timebom_plus_destroy(me: Object)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    if me.hp == 0 then
        battle.play_sound(SFX.blast)
        battle.effect(me.pos, FX.blast)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local TIMEBOM_PLUS_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        -- AE2E `Atk29` (`0x080AA856`): wait for `0c-29 anim 0` (`28`f) to finish before starting `"3"` + collision!
        if me.sprite.steps < 28 then
            return
        end
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
            me:set_action(2)
            return
        end
        local s = me.state :: TimeBomPlusState
        s.sub = 0
        s.ticks = 60
        me.anim, me.anim_loaded = 1, 0xFF
        battle.play_sound(SFX.tick)
        me.collision:set_region(regions.single)
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = timebom_plus_destroy,
    [5] = obstacle.slide,
    [6] = function(me: Object)
        if battle.over() or not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
            return
        end
        local s = me.state :: TimeBomPlusState
        s.ticks -= 1
        if s.ticks > 0 then
            return
        end
        if s.sub == 0 then
            s.sub = 4
            s.ticks = 60
            me.anim, me.anim_loaded = 2, 0xFF
            battle.play_sound(SFX.tick)
        elseif s.sub == 4 then
            s.sub = 8
            s.ticks = 60
            me.anim, me.anim_loaded = 3, 0xFF
            battle.play_sound(SFX.tick)
        elseif s.sub == 8 then
            s.sub = 12
            s.ticks = 30
            me.anim, me.anim_loaded = 4, 0xFF
            battle.play_sound(SFX.tick_last)
        else
            local cur_panel = field.panel(me.panel_x, me.panel_y)
            local target_side = if cur_panel then cur_panel.alliance else bit32.bxor(s.owner_side, 1)
            local attacker_side = bit32.bxor(target_side, 1)
            me.alliance, me.flip = attacker_side, 0
            local area = regions.other_area[attacker_side]
            hitbox.spawn(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = 0,
                z = 0,
                region = area,
                hit_effect = sparks.blast,
                target = collision.hits_both_sides,
                self_type = collision.attack,
                damage = me.damage,
                stamina = me.stamina,
                hit_mod = 3,
            })
            battle.region_effects(me.panel_x, me.panel_y, area, attacker_side, FX.blast, 0)
            battle.play_sound(SFX.big_blast)
            -- AE2E `Atk29` (`0x080AA9A4`): `sub == 2` (`TimeBom+`) shakes camera `(1, 60)`.
            battle.shake_camera(1, 60)
            me.hp = 1
            me:set_action(2)
        end
    end,
}
TIMEBOM_PLUS_ACTIONS[8] = TIMEBOM_PLUS_ACTIONS[6]

local TIMEBOM_PLUS_OBJ = new.kind {
    id = "pa/timebom-plus-bomb",
    pool = "attack",
    state = { sub = "u8", ticks = "u16", owner_side = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.timebomb_plus)
            sp.palette = 0
            sp.shadow = "ground"
            sp:set_flip(0)
            -- AE2E `Atk29` (`0x080AA7C2` `SpriteNoMirrorFlip`): keep countdown digits unflipped on Console 1!
            looks.by_console(sp, "hflip", false, true)
            me.anim, me.anim_loaded = 0, 0
            sp:set_animation(0)
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp, me.max_hp = 300, 300
            me.timer = 6000
            local s = me.state :: TimeBomPlusState
            s.sub = 0
            s.ticks = 60
            s.owner_side = me.alliance
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.neutral_object, collision.everything, 3)
            me.collision.self_damage = 0
            me.collision:set_region(nil)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            me.visible = true
            me.sprite.white = false
            obstacle.take_hits(me)
            me:hit_spark()
            if not battle.time_up() and not battle.dimmed() then
                local a = obstacle.react(me, "destroys")
                if a then
                    local fn = TIMEBOM_PLUS_ACTIONS[a]
                    if fn then
                        fn(me)
                    end
                end
            end
            me:update_sprite()
            if me.has_collision then
                me.collision:present()
            end
        else
            me:destroy()
        end
    end,
}

local TIMEBOM_PLUS_CTRL = new.kind {
    id = "pa/timebom-plus-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "TimeBom+",
        effect = function(me: Object)
            if me.phase_init == 0 then
                -- AE2E `DimChip11` (`0x080C45DE..0x080C4672`): frontmost enemy column free panel + Class-1 eviction.
                local rx, ry = frontmost_enemy_free_panel(me.alliance)
                if rx and ry then
                    local o = battle.spawn(TIMEBOM_PLUS_OBJ)
                    if o then
                        o.panel_x, o.panel_y = rx, ry
                        o.alliance, o.flip = me.alliance, me.flip
                        o.hp, o.max_hp = 300, 300
                        o:set_damage_word(dimming_chips.damage_plus(me, 0))
                        o.run_while_dimmed = true
                        ;(o.state :: TimeBomPlusState).owner_side = me.alliance
                        obstacle.register(o, me.alliance, 1)
                    end
                else
                    battle.effect(me.pos, FX.puff)
                end
                me.timer = 30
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
-- 9. HvyStamp (`296`): AE2E `DimChip12` (`0x080C46B8`) + `Act 0x21` (`0x08093B44`):
--    Targets PvP opponent or PvE highest-HP living enemy (`0x08001348`).
--    PA MegaMan (`00-00` + attached `0c-19` boot companion) plays `anim 29` (`3`f, boot `anim 0`) ->
--    hangs `20`f at `z = 64` (boot `anim 1`) -> drops `8` px/f (`8`f) -> impacts (`Eff00[0x20]`,
--    boot `anim 2`, `SFX 0x7E`, shake `(2, 45)`, `800` Null `collision.attack`, `anim 31` `8`f) ->
--    holds `80`f (`0x50`) -> `anim 32` (`3`f, boot `anim 3`) -> `32`f post-wait!
-- =============================================================================
type HvyStampState = { stage: number, tx: number, ty: number, fizzled: boolean, boot_anim: number }

local function hvystamp_target(side: number): (number?, number?)
    local opp_side = bit32.bxor(side, 1)
    local opp = battle.player(opp_side)
    if opp and not opp:status("dead") and opp.hp > 0 then
        return opp.panel_x, opp.panel_y
    end
    local best: Object? = nil
    for _, act in battle.alive_actors(opp_side) do
        if act.hp > 0 and (best == nil or act.hp >= best.hp) then
            best = act
        end
    end
    if best then
        return best.panel_x, best.panel_y
    end
    return nil, nil
end

local HVYSTAMP_BOOT_KIND = new.kind {
    id = "pa/hvystamp-boot",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            local owner = me.related1
            if not owner or battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.hvystamp_boot)
            sp.shadow = "with_sprite"
            sp:set_flip(owner.alliance)
            local ba = (owner.state :: HvyStampState).boot_anim
            me.anim, me.anim_loaded = ba, 0xFF
            me.pos = owner.pos
            me.run_while_dimmed = true
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local owner = me.related1
            if not owner or not owner.active or not owner.visible or owner.lifecycle == "destroy" or battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me.pos = owner.pos
            local ba = (owner.state :: HvyStampState).boot_anim
            if me.anim ~= ba then
                me.anim, me.anim_loaded = ba, 0xFF
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

local HVYSTAMP_CTRL = new.kind {
    id = "pa/hvystamp-controller",
    pool = "effect",
    state = { stage = "u8", tx = "u8", ty = "u8", fizzled = "bool", boot_anim = "u8" },
    update = navi_helpers.navi_phases {
        name = "HvyStamp",
        no_anti_navi = true,
        pre_wait = 30,
        post_wait = 32,
        appear = function(me: Object): boolean
            local s = me.state :: HvyStampState
            if me.phase_init == 0 then
                local tx, ty = hvystamp_target(me.alliance)
                if not tx or not ty then
                    s.fizzled = true
                    return true
                end
                s.fizzled = false
                navi_helpers.begin_navi(me, SPR.megaman, false)
                me.sprite.palette = megaman_style_palette(me.alliance)
                s.stage = 0
                s.tx, s.ty = tx, ty
                s.boot_anim = 0
                local cx, cy = field.center(tx, ty)
                me.panel_x, me.panel_y = tx, ty
                -- AE2E `Act21` (`0x08093B96`): `y += 1`, `z = 64` (`0x40_0000`), `anim 29` (`3`f) + boot `anim 0`.
                me.pos = Vec3.new(cx, int.i32(cy + 0x01_0000), 0x40_0000)
                me.anim, me.anim_loaded = 29, 0xFF
                local boot = battle.spawn(HVYSTAMP_BOOT_KIND)
                if boot then
                    boot.related1 = me
                    boot.alliance = me.alliance
                    boot.run_while_dimmed = true
                end
                me.timer = 0
                me.phase_init = 4
            end
            me.timer += 1
            if me.timer == 3 then
                s.boot_anim = 1
            end
            me:update_sprite_while_dimmed()
            -- `3`f `anim 29` + `20`f hang (`0x08093C4C`) = `23`f.
            return me.timer >= 23
        end,
        effect = function(me: Object)
            local s = me.state :: HvyStampState
            if s.fizzled then
                navi_helpers.end_navi(me)
                return
            end
            if me.phase_init == 0 then
                s.stage = 0
                me.timer = 0
                me.phase_init = 4
            end
            me.timer += 1
            if s.stage == 0 then
                local z = math.max(0, 0x40_0000 - me.timer * 0x08_0000)
                local cx, cy = field.center(s.tx, s.ty)
                me.pos = Vec3.new(cx, int.i32(cy + 0x01_0000), z)
                if z == 0 then
                    s.stage = 1
                    s.boot_anim = 2
                    me.anim, me.anim_loaded = 31, 0xFF
                    me.timer = 0
                    navi_helpers.dim_hitbox(me, {
                        panel_x = s.tx,
                        panel_y = s.ty,
                        element = 0,
                        z = 0,
                        region = regions.single,
                        hit_effect = sparks.heavy,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    navi_helpers.dim_effect(Vec3.new(cx, cy, 0), FX.napalm_blast, me.alliance)
                    battle.play_sound(SFX.prism_land)
                    battle.shake_camera(2, 45)
                end
            elseif me.timer >= 88 then
                -- `8`f `anim 31` (`0x1F`) + `80`f (`0x50`) post-stamp hold (`0x08093D20`).
                navi_helpers.end_navi(me)
            end
            me:update_sprite_while_dimmed()
        end,
        leave = function(me: Object): boolean
            local s = me.state :: HvyStampState
            if s.fizzled then
                return true
            end
            if me.phase_init == 0 then
                -- AE2E `0x08093D5A`: MegaMan `anim 32` (`3`f) + boot `anim 3` (`1`f).
                s.boot_anim = 3
                me.anim, me.anim_loaded = 32, 0xFF
                me.timer = 3
                me.phase_init = 4
                me:update_sprite_while_dimmed()
                return false
            end
            me.timer -= 1
            if me.timer <= 0 then
                me.visible = false
                return true
            end
            me:update_sprite_while_dimmed()
            return false
        end,
    },
}

-- =============================================================================
-- 10. PoisPhar (`297`): AE2E `DimChip28` (`0x080C61F0` `dim_sub = 1`) + `Atk 0x75` (`0x080B51BC` `sub = 1`):
--     Drops `1` panel directly ahead `(mm.x + facing, mm.y)` regardless of panel ownership (evicting any prior
--     Class-1 obstacle first, `0x080C62B4`); on landing (`20`f from `z = 160` at `8 px/f`), checks solid +
--     unoccupied (`0x080B52F6..0x080B5318`), plays `SFX 0x7E` + shake `(2, 30)`, `300` HP, `6000`f lifetime,
--     drains `1` HP every `1` frame (`60` HP/sec) across enemy area and emits rising poison mist (`14-01:a1 pal 1`)!
-- =============================================================================
type PoisPharObjState = { drop_ticks: number }

local POISPHAR_OBJ = new.kind {
    id = "pa/poisphar-statue",
    pool = "attack",
    state = { drop_ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.pharaohman)
            sp.shadow = "ground"
            sp.palette = 0
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 3, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0xA0_0000)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp, me.max_hp = 300, 300
            me.timer = 6000
            ;(me.state :: PoisPharObjState).drop_ticks = 20
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            -- AE2E `0x080B5252..0x080B5256`: allocate slot with collision disabled until landing.
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision.self_damage = 0
            me.collision:set_region(nil)
            me:set_lifecycle("update")
            if battle.dimmed() then
                me:update_sprite_while_dimmed()
            else
                me:update_sprite()
            end
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            local s = me.state :: PoisPharObjState
            if s.drop_ticks > 0 then
                s.drop_ticks -= 1
                me.pos = Vec3.new(me.pos.x, me.pos.y, s.drop_ticks * 0x08_0000)
                if battle.over() or me.hp == 0 then
                    c:set_region(nil)
                    obstacle.unregister(me)
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                if s.drop_ticks == 0 then
                    -- AE2E `0x080B52F6..0x080B533C`: check solid, shake `(2, 30)`, then check unoccupied (`0x3E100080`).
                    if not field.solid(me.panel_x, me.panel_y) then
                        c:set_region(nil)
                        obstacle.unregister(me)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                    battle.shake_camera(2, 30)
                    if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
                        c:set_region(nil)
                        obstacle.unregister(me)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                    c:set_region(regions.single)
                    c:present()
                    battle.play_sound(SFX.prism_land)
                end
                if battle.dimmed() then
                    me:update_sprite_while_dimmed()
                else
                    me:update_sprite()
                end
                return
            end
            obstacle.take_hits(me)
            me:hit_spark()
            if battle.over() or me.hp <= 0 or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                obstacle.unregister(me)
                -- AE2E `Atk75` (`0x080B53CA..0x080B53DE`): `SFX 0x76` + `Eff00[0x00]` explosion at `z + 16`.
                battle.play_sound(SFX.blast)
                battle.effect(Vec3.new(me.pos.x, me.pos.y, int.i32(me.pos.z + 0x10_0000)), FX.blast)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local area = regions.other_area[me.alliance]
            battle.hitbox(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = DRAIN_ELEMENT,
                z = 0,
                region = area,
                hit_effect = nil,
                target = collision.nothing,
                self_type = collision.drain,
                damage = DRAIN_DAMAGE,
                stamina = DRAIN_COUNTER,
                hit_mod = 0,
            })
            -- AE2E `Atk75` (`0x080B5362..0x080B5382`): every `16`f spawn rising purple poison mist (`14-01:a1 pal 1`)
            -- on a random enemy-owned panel!
            if me.timer % 16 == 0 then
                local rx, ry = random_enemy_panel(me.alliance)
                if rx and ry then
                    local cx, cy = field.center(rx, ry)
                    spawn_rising_puff(Vec3.new(cx, cy, 0), 1)
                end
            end
            me.timer -= 1
            if me.timer <= 0 then
                c:set_region(nil)
                obstacle.unregister(me)
                battle.play_sound(SFX.blast)
                battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x10_0000), FX.blast)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me.visible = if me.timer <= 180 then bit32.btest(me.timer, 2) else true
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local POISPHAR_CTRL = new.kind {
    id = "pa/poisphar-controller",
    pool = "effect",
    update = dimming_chips.phases {
        name = "PoisPhar",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local side = me.alliance
                local dir = if side == 0 then 1 else -1
                local user = me.related1 or battle.player(side)
                local tx = (if user then user.panel_x else me.panel_x) + dir
                local ty = if user then user.panel_y else me.panel_y
                -- AE2E `DimChip28` (`0x080C62B2..0x080C62DC`): always evicts any prior Class-1 obstacle and spawns
                -- `Atk75` at `(ux + dir, uy)` regardless of panel ownership; `Atk75` validates solid/free on landing!
                if field.valid(tx, ty) then
                    local o = battle.spawn(POISPHAR_OBJ)
                    if o then
                        o.panel_x, o.panel_y = tx, ty
                        o.alliance, o.flip = side, me.flip
                        o.hp, o.max_hp = 300, 300
                        o.run_while_dimmed = true
                        obstacle.register(o, side, 1)
                    end
                end
                me.timer = 90
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t <= 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

-- =============================================================================
-- 11. Gater (`298`): AE2E `DimChip35_Gater` (`0x080C7240`) + `Act 0x4E` (`0x080A1BC4`)
--     + `Act 0x4F` (`0x080A1EC0`) + `Atk 0x88` (`0x080B7A8C`):
--     - Bypasses `AntiNavi`; does NOT strip Barriers or Auras!
--     - Spawns GateMan (`08-0e`) at `(mm.x + facing, mm.y)` (`anim 4` 5f -> `anim 0` 30f), fizzling if blocked/broken.
--     - Synced 3-wave choreography with fanning MegaMan (`00-00` `anim 40`, 30f per wave):
--       Each wave: MegaMan push windup (5f) -> GateMan open chest `anim 5` (8f, `SFX 0x113`) ->
--       3 homing creatures (`4`f apart, `10.0` px/f Euclidean velocity via `atan2/cos/sin`, per-entry `flip_xor`) ->
--       10f hold -> GateMan close chest `anim 7` (8f) -> `anim 0`.
-- =============================================================================
local GATER_CREATURES: { { sprite: SpriteAsset, anim: number, flip_xor: number } } = {
    { sprite = SPR.dash, anim = 0, flip_xor = 0 },
    { sprite = SPR.gater_1, anim = 1, flip_xor = 1 },
    { sprite = SPR.gater_2, anim = 0, flip_xor = 1 },
    { sprite = SPR.gater_3, anim = 0, flip_xor = 1 },
    { sprite = SPR.gater_4, anim = 13, flip_xor = 1 },
    { sprite = SPR.gater_5, anim = 0, flip_xor = 1 },
    { sprite = SPR.gater_6, anim = 0, flip_xor = 1 },
    { sprite = SPR.gater_7, anim = 0, flip_xor = 1 },
}

type GaterShotState = { vx: number, vy: number, pick: number }

local GATER_SOLDIER_KIND = new.kind {
    id = "pa/gater-soldier",
    pool = "attack",
    state = { vx = "i32", vy = "i32", pick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: GaterShotState
            local entry = GATER_CREATURES[(s.pick % 8) + 1]
            me.visible = true
            local sp = me.sprite
            sp:load(entry.sprite)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, entry.flip_xor))
            me.anim, me.anim_loaded = entry.anim, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            me.run_while_dimmed = true
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.breaking)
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
                local fx = battle.effect(me.pos, FX.gater_blast)
                if fx then
                    fx.run_while_dimmed = true
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: GaterShotState
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + s.vx), int.i32(p.y + s.vy), p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            if battle.dimmed() then
                me:update_sprite_while_dimmed()
            else
                me:update_sprite()
            end
        else
            me:destroy()
        end
    end,
}

-- `Act4F_GaterMegaMan` (`0x080A1EC0`): partner MegaMan actor playing `anim 40` (30f push pose) on each of the 3 waves.
type GaterMegaManState = { push_ticks: number }

local GATER_MEGAMAN_KIND = new.kind {
    id = "pa/gater-megaman",
    pool = "effect",
    state = { push_ticks = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.megaman)
            sp.shadow = "ground"
            sp.palette = megaman_style_palette(me.alliance)
            sp:set_flip(me.alliance)
            -- AE2E `Act4F_GaterMegaMan` (`0x080A1EFA..0x080A1F06`): uses active Style idle anim (`0` / `44..47`).
            local idle = anims.idle(me)
            me.anim, me.anim_loaded = idle, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.run_while_dimmed = true
            ;(me.state :: GaterMegaManState).push_ticks = 0
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local owner = me.related1
            if battle.over() or not owner or not owner.active then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: GaterMegaManState
            if s.push_ticks > 0 then
                s.push_ticks -= 1
                if s.push_ticks == 0 then
                    local idle = anims.idle(me)
                    me.anim, me.anim_loaded = idle, 0xFF
                end
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

local function gater_round_robin_target(side: number, idx: number): (number, number)
    local opp_side = bit32.bxor(side, 1)
    local enemies = battle.alive_actors(opp_side)
    if #enemies > 0 then
        local pick = enemies[((idx - 1) % #enemies) + 1]
        return pick.panel_x, pick.panel_y
    end
    return navi_helpers.enemy_target(side)
end

type GaterCtrlState = {
    spawned: number,
    wave: number,
    wave_shot: number,
    stage: number,
    fizzled: boolean,
    gate_x: number,
    gate_y: number,
}

local function isqrt(n: number): number
    if n <= 0 then
        return 0
    end
    local x = n
    local y = math.floor((x + 1) / 2)
    while y < x do
        x = y
        y = math.floor((x + math.floor(n / x)) / 2)
    end
    return x
end

local gater_leave_std = navi_helpers.leave_standard()

local GATER_CTRL = new.kind {
    id = "pa/gater-controller",
    pool = "effect",
    state = {
        spawned = "u8",
        wave = "u8",
        wave_shot = "u8",
        stage = "u8",
        fizzled = "bool",
        gate_x = "u8",
        gate_y = "u8",
    },
    update = navi_helpers.navi_phases {
        name = "Gater",
        no_anti_navi = true,
        user_stays = true,
        post_wait = 15,
        appear = function(me: Object): boolean
            local s = me.state :: GaterCtrlState
            if me.phase_init == 0 then
                local side = me.alliance
                local dir = if side == 0 then 1 else -1
                local user = me.related1 or battle.player(side)
                local ux = if user then user.panel_x else me.panel_x
                local uy = if user then user.panel_y else me.panel_y
                local gx = ux + dir
                -- AE2E `DimChip35` (`0x080C733A`) + `Act4E` (`0x080A1C76..0x080A1CD8`):
                -- GateMan floats (does NOT require solid panel!) and warps in with `SFX 0xDE`,
                -- aborting only if out of bounds or occupied (`0x30000000`) after the 30f standoff.
                if not field.valid(gx, uy) then
                    s.fizzled = true
                    battle.play_sound(SFX.fade)
                    return true
                end
                s.fizzled = false
                s.gate_x, s.gate_y = gx, uy
                -- Swap real user for partner MegaMan (`Act4F_GaterMegaMan`) on `(ux, uy)` with zero flicker.
                if user then
                    dimming.hide_user(user)
                end
                local mm = battle.spawn(GATER_MEGAMAN_KIND)
                if mm then
                    mm.panel_x, mm.panel_y = ux, uy
                    mm.alliance, mm.flip = side, me.flip
                    mm.related1 = me
                    mm.run_while_dimmed = true
                    me.related2 = mm
                end
                navi_helpers.begin_navi(me, SPR.gateman, true)
                navi_helpers.move_navi(me, gx, uy, 0)
                battle.play_sound(navi_helpers.SFX.navi_appear)
                me.anim, me.anim_loaded = 4, 0xFF
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer == 5 then
                me.anim, me.anim_loaded = 0, 0xFF
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            if me.timer >= 35 then
                if not field.check(s.gate_x, s.gate_y, 0, OCCUPIED_PANEL) then
                    s.fizzled = true
                end
                return true
            end
            return false
        end,
        effect = function(me: Object)
            local s = me.state :: GaterCtrlState
            if s.fizzled then
                navi_helpers.end_navi(me)
                return
            end
            if me.phase_init == 0 then
                s.spawned = 0
                s.wave = 0
                s.wave_shot = 0
                s.stage = 0
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer > 0 then
                me.timer -= 1
                if me.timer > 0 then
                    me:update_sprite_while_dimmed()
                    return
                end
            end
            if s.stage == 0 then
                -- Start wave (1..3): partner MegaMan plays `anim 40` (30f push pose); signals GateMan after 5f (`0x080A200E`).
                s.wave += 1
                s.wave_shot = 0
                local mm = me.related2
                if mm and mm.active then
                    mm.anim, mm.anim_loaded = 40, 0xFF
                    ;(mm.state :: GaterMegaManState).push_ticks = 30
                end
                s.stage = 1
                me.timer = 5
            elseif s.stage == 1 then
                -- GateMan opens chest: `anim 5` (8f) + `SFX 0x113` (`0x080A1D26..0x080A1D42`).
                me.anim, me.anim_loaded = 5, 0xFF
                battle.play_sound(SFX.gater_open)
                s.stage = 2
                me.timer = 12 -- 8f `anim 5` + 4f initial shot timer (`0x080A1D5C`)
            elseif s.stage == 2 then
                -- Fire 3 homing creatures, `4`f apart (`0x080A1D58..0x080A1D8A`), at exact `10.0 px/f` (`0x080B7BD0..0x080B7BE6`).
                s.spawned += 1
                s.wave_shot += 1
                local side = me.alliance
                local dir = if side == 0 then 1 else -1
                local tx, ty = gater_round_robin_target(side, s.spawned)
                local sx, sy = field.center(s.gate_x, s.gate_y)
                local ex, ey = field.center(tx, ty)
                local dx = ex - sx
                local dy = ey - sy
                local dx8 = math.floor(dx / 0x100)
                local dy8 = math.floor(dy / 0x100)
                local dist8 = isqrt(dx8 * dx8 + dy8 * dy8)
                local vx: number
                local vy: number
                if dist8 > 0 then
                    vx = math.floor(dx8 * 0x0A_0000 / dist8)
                    vy = math.floor(dy8 * 0x0A_0000 / dist8)
                else
                    vx = dir * 0x0A_0000
                    vy = 0
                end
                local o = battle.spawn(GATER_SOLDIER_KIND)
                if o then
                    o.panel_x, o.panel_y = s.gate_x, s.gate_y
                    o.alliance, o.flip = side, me.flip
                    o.element = 0
                    o.run_while_dimmed = true
                    o:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                    local os = o.state :: GaterShotState
                    os.vx = vx
                    os.vy = vy
                    os.pick = battle.rng_positive() % 8
                end
                if s.wave_shot >= 3 then
                    s.stage = 3
                    me.timer = 10
                else
                    me.timer = 4
                end
            elseif s.stage == 3 then
                -- GateMan closes chest: `anim 7` (8f, `0x080A1DA4..0x080A1DB8`).
                me.anim, me.anim_loaded = 7, 0xFF
                s.stage = 4
                me.timer = 8
            else
                -- Wave complete (`0x080A1DC4..0x080A1DD8`): return to `anim 0` for next wave, or leave after wave 3.
                if s.wave < 3 then
                    me.anim, me.anim_loaded = 0, 0xFF
                    s.stage = 0
                    me.timer = 1
                else
                    navi_helpers.end_navi(me)
                    return
                end
            end
            me:update_sprite_while_dimmed()
        end,
        leave = function(me: Object): boolean
            local done = gater_leave_std(me)
            if done then
                local mm = me.related2
                if mm and mm.active then
                    mm:free()
                end
                local user = me.related1 or battle.player(me.alliance)
                if user then
                    dimming.show_user(user)
                end
            end
            return done
        end,
    },
}

-- =============================================================================
-- 12. GtsShoot (`299`): AE2E `DimChip37` (`0x080C7548`) + `Act 0x50` (`0x080A2084`)
--     + `Atk 0x8C` (`0x080B82C4`) + `Eff 0x3B` (`0x080BEE80`):
--     - Bypasses `AntiNavi`; spawns PA GutsMan (`08-0c`, `y -= 1, z -= 1`) ON MegaMan's own panel
--       (`anim 4` 7f `SFX 0xDE` -> `anim 0` 30f while real MegaMan stays visible in front).
--     - Hides real MegaMan, plays GutsMan `anim 7` (`37`f) & spawns `Atk 0x8C` (`00-00`, Style pal,
--       `y += 1, z += 1`, `anim 38` 14f pickup windup) -> launches in `anim 39` (`10.0` px/f, `SFX 0x94`)
--       with ONE attached `Eff 0x3B` (`0c-21 anim 0`) trail following `(x, y - 1, z - 1)`,
--       stopping on first hit (`400` Null `collision.attack`, `hit_mod = 3`)!
--     - GutsMan holds `60`f after `anim 7`, warps out `anim 3` (`5`f) -> `15`f hidden -> restores user -> `15`f wait.
-- =============================================================================
local GTSSHOOT_TRAIL_KIND = new.kind {
    id = "pa/gtsshoot-trail",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            local owner = me.related1
            if not owner or battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.gtsshoot_trail)
            sp.shadow = "with_sprite"
            -- AE2E `Eff3B` (`0x080BEEC8`): `SpriteSetFlip(alliance)` (NO XOR!).
            sp:set_flip(owner.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            local p = owner.pos
            me.pos = Vec3.new(p.x, int.i32(p.y - 0x01_0000), int.i32(p.z - 0x01_0000))
            me.run_while_dimmed = true
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local owner = me.related1
            if not owner or not owner.active or not owner.visible or owner.lifecycle == "destroy" or battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local p = owner.pos
            me.pos = Vec3.new(p.x, int.i32(p.y - 0x01_0000), int.i32(p.z - 0x01_0000))
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type GtsShootProjState = { pal: number, stage: number }

local GTSSHOOT_PROJ_KIND = new.kind {
    id = "pa/gtsshoot-megaman",
    pool = "attack",
    state = { pal = "u8", stage = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: GtsShootProjState
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.megaman)
            sp.shadow = "with_sprite"
            sp.palette = s.pal
            sp:set_flip(me.alliance)
            -- AE2E `Atk8C` (`0x080B8308..0x080B8318`): `y += 1, z += 1` (in front of GutsMan), `anim 38` (`14`f windup).
            me.anim, me.anim_loaded = anims.GTSSHOOT_WINDUP, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, int.i32(me.pos.y + 0x01_0000), 0x01_0000)
            me.run_while_dimmed = true
            s.stage = 0
            me.timer = 14
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.heavy)
            me.collision:set_region(nil)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if s.stage == 0 then
                me.timer -= 1
                if me.timer <= 0 then
                    -- AE2E `0x080B83FA..0x080B841A`: `SFX 0x94`, enable hitbox, switch to `anim 39`, spawn single `Eff3B`!
                    s.stage = 1
                    battle.play_sound(SFX.burst)
                    me.anim, me.anim_loaded = anims.GTSSHOOT_FLY, 0xFF
                    c:set_region(regions.single)
                    local trail = battle.spawn(GTSSHOOT_TRAIL_KIND)
                    if trail then
                        trail.related1 = me
                        trail.alliance = me.alliance
                        trail.run_while_dimmed = true
                    end
                    c.panel_x, c.panel_y = me.panel_x, me.panel_y
                    c:present()
                end
                me:update_sprite_while_dimmed()
                return
            end
            if c.hit_flags ~= 0 then
                navi_helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x10_0000), FX.blast, me.alliance)
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x0A_0000), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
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

type GtsShootState = { stage: number, hid_user: boolean }

local GTSSHOOT_CTRL = new.kind {
    id = "pa/gtsshoot-controller",
    pool = "effect",
    state = { stage = "u8", hid_user = "bool" },
    update = navi_helpers.navi_phases {
        name = "GtsShoot",
        no_anti_navi = true,
        user_stays = true,
        pre_wait = 30,
        post_wait = 15,
        appear = function(me: Object): boolean
            if me.phase_init == 0 then
                navi_helpers.begin_navi(me, SPR.gutsman, true, "ground", SFX.navi_appear)
                -- AE2E `Act50` (`0x080A20E0..0x080A20EA`): `y -= 1, z -= 1` behind MegaMan; `anim 4` (`7`f) -> `anim 0` (`30`f).
                me.pos = Vec3.new(me.pos.x, int.i32(me.pos.y - 0x01_0000), -0x01_0000)
                me.anim, me.anim_loaded = 4, 0xFF
                me.timer = 0
                ;(me.state :: GtsShootState).hid_user = false
                me.phase_init = 4
            end
            if me.timer == 7 then
                me.anim, me.anim_loaded = 0, 0xFF
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            return me.timer >= 37
        end,
        effect = function(me: Object)
            local s = me.state :: GtsShootState
            if me.phase_init == 0 then
                s.stage = 0
                local side = me.alliance
                local user = me.related1 or battle.player(side)
                if user then
                    dimming.hide_user(user)
                    s.hid_user = true
                end
                me.anim, me.anim_loaded = 7, 0xFF
                local o = battle.spawn(GTSSHOOT_PROJ_KIND)
                if o then
                    o.panel_x, o.panel_y = me.panel_x, me.panel_y
                    o.alliance, o.flip = side, me.flip
                    o.element = 0
                    o.run_while_dimmed = true
                    o:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                    ;(o.state :: GtsShootProjState).pal = megaman_style_palette(side)
                end
                -- `37`f `anim 7` + `60`f hold (`0x080A2206`) = `97`f.
                me.timer = 97
                me.phase_init = 4
                me:update_sprite_while_dimmed()
                return
            end
            me.timer -= 1
            if me.timer <= 0 then
                navi_helpers.end_navi(me)
            else
                me:update_sprite_while_dimmed()
            end
        end,
        leave = function(me: Object): boolean
            local s = me.state :: GtsShootState
            if me.phase_init == 0 then
                s.stage = 0
                me.anim, me.anim_loaded = 3, 0xFF
                me.timer = 5
                me.phase_init = 4
                me:update_sprite_while_dimmed()
                return false
            end
            me.timer -= 1
            if me.timer > 0 then
                if me.visible then
                    me:update_sprite_while_dimmed()
                end
                return false
            end
            if s.stage == 0 then
                s.stage = 1
                me.visible = false
                me.timer = 15
                return false
            end
            if s.hid_user then
                s.hid_user = false
                local user = me.related1 or battle.player(me.alliance)
                if user then
                    dimming.show_user(user)
                end
            end
            return true
        end,
    },
}

-- =============================================================================
-- 13. BigHeart (`300`): AE2E `DimChip0A_Roll` (`0x080C3C80` `dim_sub = 3`)
--     + `Atk 0x38` (`0x080AC938`) + `Eff 0x1E` (`0x080BC9A8`):
--     - Bypasses `AntiNavi` (`0x080C3D0E`); Roll (`10-2d`, `flip = alliance`) warps in (`anim 2` 3f `SFX 0xDE`
--       -> `anim 0` 30f), steps panel-by-panel (`anim 1` 3f `SFX 0xA8` -> step -> `anim 2` 3f) to `(tx - dir, ty)`,
--       plays `anim 3` (`10`f) -> `anim 4` (`60`f whip: tick `0` deals `300` Null `collision.attack`, `hit_mod = 3`,
--       visual sparks every `6`f) -> `anim 5` (`11`f) -> `15`f -> `anim 6` (`10`f) -> `30`f wait -> restores user ->
--       drops `"10-52"` BigHeart (`z = 160` at `4` px/f = `40`f) -> restores 100% Max HP (`check_trap = false`) +
--       `SFX 0x72` + `FX.heal` -> `60`f hold!
-- =============================================================================
type BigHeartCtrlState = {
    stage: number,
    sub: number,
    tx: number,
    ty: number,
    stand_x: number,
    stand_y: number,
    has_target: boolean,
    heart_done: boolean,
}

local BIGHEART_DROP_KIND = new.kind {
    id = "pa/bigheart-drop",
    pool = "effect",
    state = { stage = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: { stage: number }
        if l == "init" then
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.bigheart)
            sp.shadow = "with_sprite"
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0xA0_0000)
            s.stage = 0
            me.timer = 0
            me.run_while_dimmed = true
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                local ctrl = me.related2
                if ctrl and ctrl.active then
                    local cs = ctrl.state :: BigHeartCtrlState
                    cs.heart_done = true
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if s.stage == 0 then
                -- AE2E `Eff1E` (`0x080BCA3A`): `z -= 4 px/f` (`40`f from `z = 160`).
                local p = me.pos
                local nz = int.i32(p.z - 0x04_0000)
                if nz >= 0 then
                    me.pos = Vec3.new(p.x, p.y, nz)
                    me:update_sprite_while_dimmed()
                else
                    me.visible = false
                    s.stage = 1
                    me.timer = 60
                    local user = me.related1 or battle.player(me.alliance)
                    if user and not user:status("dead") then
                        user:heal(user.max_hp, false)
                        navi_helpers.dim_effect(user.pos, FX.heal, me.alliance)
                    end
                    battle.play_sound(SFX.recover)
                end
            else
                me.timer -= 1
                if me.timer <= 0 then
                    local ctrl = me.related2
                    if ctrl and ctrl.active then
                        local cs = ctrl.state :: BigHeartCtrlState
                        cs.heart_done = true
                    end
                    me:set_lifecycle("destroy")
                end
            end
        else
            me:destroy()
        end
    end,
}

local BIGHEART_CTRL = new.kind {
    id = "pa/bigheart-controller",
    pool = "effect",
    state = {
        stage = "u8",
        sub = "u8",
        tx = "u8",
        ty = "u8",
        stand_x = "u8",
        stand_y = "u8",
        has_target = "bool",
        heart_done = "bool",
    },
    update = navi_helpers.navi_phases {
        name = "BigHeart",
        no_anti_navi = true,
        pre_wait = 30,
        post_wait = 0,
        appear = function(me: Object): boolean
            local s = me.state :: BigHeartCtrlState
            if me.phase_init == 0 then
                navi_helpers.begin_navi(me, SPR.roll, false, "ground", SFX.navi_appear)
                -- AE2E `Atk38` (`0x080AC9FA`): `anim 2` (`3`f warp-in) -> `anim 0` (`30`f).
                me.anim, me.anim_loaded = 2, 0xFF
                local opp_side = bit32.bxor(me.alliance, 1)
                local dir = if me.alliance == 0 then 1 else -1
                s.has_target = false
                s.heart_done = false
                if #battle.alive_actors(opp_side) > 0 then
                    local tx, ty = navi_helpers.enemy_target(me.alliance)
                    local sx = tx - dir
                    if field.valid(sx, ty) and ((dir > 0 and sx >= me.panel_x) or (dir < 0 and sx <= me.panel_x)) then
                        s.has_target = true
                        s.tx, s.ty = tx, ty
                        s.stand_x, s.stand_y = sx, ty
                    end
                end
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer == 3 then
                me.anim, me.anim_loaded = 0, 0xFF
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            return me.timer >= 33
        end,
        effect = function(me: Object)
            local s = me.state :: BigHeartCtrlState
            if me.phase_init == 0 then
                s.stage = if s.has_target then 0 else 4
                s.sub = 0
                me.timer = 0
                me.phase_init = 4
            end
            if s.stage == 0 then
                -- AE2E `Atk38` (`0x080ACA60..0x080ACABE`): step 1 panel in x/y per warp hop toward `(stand_x, stand_y)`.
                if s.sub == 0 then
                    if me.panel_x == s.stand_x and me.panel_y == s.stand_y then
                        s.stage = 1
                        me.anim, me.anim_loaded = 3, 0xFF
                        me.timer = 10
                    else
                        s.sub = 1
                        me.anim, me.anim_loaded = 1, 0xFF
                        battle.play_sound(SFX.warp)
                        me.timer = 3
                    end
                elseif s.sub == 1 then
                    me.timer -= 1
                    if me.timer <= 0 then
                        local nx = me.panel_x + if s.stand_x > me.panel_x then 1 elseif s.stand_x < me.panel_x then -1 else 0
                        local ny = me.panel_y + if s.stand_y > me.panel_y then 1 elseif s.stand_y < me.panel_y then -1 else 0
                        navi_helpers.move_navi(me, nx, ny, 0)
                        me.anim, me.anim_loaded = 2, 0xFF
                        s.sub = 2
                        me.timer = 3
                    end
                else
                    me.timer -= 1
                    if me.timer <= 0 then
                        me.anim, me.anim_loaded = 0, 0xFF
                        s.sub = 0
                    end
                end
            elseif s.stage == 1 then
                -- `anim 3` (`10`f) whip startup.
                me.timer -= 1
                if me.timer <= 0 then
                    s.stage = 2
                    me.anim, me.anim_loaded = 4, 0xFF
                    me.timer = 60
                end
            elseif s.stage == 2 then
                -- AE2E `0x080ACB12..0x080ACB66`: `60`f `anim 4` whip loop (`6`f spark cadence, tick 0 deals `300` dmg!).
                if me.timer % 6 == 0 then
                    if me.timer == 60 then
                        navi_helpers.dim_hitbox(me, {
                            panel_x = s.tx,
                            panel_y = s.ty,
                            element = 0,
                            z = 0x20_0000,
                            region = regions.single,
                            hit_effect = sparks.breaking,
                            target = collision.hits_navis,
                            self_type = collision.attack,
                            damage = me.damage,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                    else
                        local cx, cy = field.center(s.tx, s.ty)
                        navi_helpers.dim_effect(Vec3.new(cx, cy, 0x20_0000), FX.break_spark, me.alliance)
                    end
                end
                me.timer -= 1
                if me.timer <= 0 then
                    s.stage = 3
                    me.anim, me.anim_loaded = 5, 0xFF
                    me.timer = 26 -- `11`f `anim 5` + `15`f hold (`0x080ACB7C`)
                end
            elseif s.stage == 3 then
                me.timer -= 1
                if me.timer <= 0 then
                    s.stage = 4
                    me.anim, me.anim_loaded = 6, 0xFF
                    me.timer = 10
                end
            elseif s.stage == 4 then
                -- `anim 6` (`10`f) departure (also reached immediately if no valid target).
                if me.timer == 0 then
                    me.anim, me.anim_loaded = 6, 0xFF
                    me.timer = 10
                end
                me.timer -= 1
                if me.timer <= 0 then
                    me.visible = false
                    s.stage = 5
                    me.timer = 30
                end
            elseif s.stage == 5 then
                -- AE2E `DimChip0A` (`0x080C3E5A..0x080C3E88`): `30`f wait -> restore user -> spawn `Eff1E` (`10-52`).
                me.timer -= 1
                if me.timer <= 0 then
                    s.stage = 6
                    local user = me.related1 or battle.player(me.alliance)
                    if user and not user:status("dead") then
                        dimming.show_user(user)
                        local heart = battle.spawn(BIGHEART_DROP_KIND)
                        if heart then
                            heart.panel_x, heart.panel_y = user.panel_x, user.panel_y
                            heart.alliance = me.alliance
                            heart.related1 = user
                            heart.related2 = me
                            heart.run_while_dimmed = true
                        else
                            s.heart_done = true
                        end
                    else
                        s.heart_done = true
                    end
                end
            else
                if s.heart_done or battle.over() then
                    navi_helpers.end_navi(me)
                end
                return
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
        end,
        leave = function(_me: Object): boolean
            return true
        end,
    },
}

-- =============================================================================
-- 14. BodyGrd (`301`): AE2E `DimChip2E` (`0x080C69CC`) + `Act 0x4A` (`0x080A0BB4`) + `Atk 0x23` (`0x080A9A84`):
--     - Bypasses `AntiNavi`; MegaMan stays on the field (`user_stays = true`) while ShadowMan (`08-03`)
--       appears `+20*dir` px in front (`anim 4` 6f `SFX 0xDE` -> `anim 0` 30f + 60f -> `anim 3` 6f `SFX 0x91` -> 15f),
--       then **releases time-freeze** (`DimChip2E` waits 15f and undims)!
--     - In **real-time** (pauses during any subsequent dimming chip, `0x080A0D4A`), rains `18` `Atk 0x23`
--       shurikens (`10-1c`, `run_while_dimmed = false`) every `20`f (`SFX 0xB7`) at the opponent Navi
--       (PvP `0x080A0E2E`) or highest-HP living enemy (PvE `0x080A0E0E`):
--       each highlights target panel `15`f (visible at `timer == 7`), lands with `SFX 0x7B`,
--       `collision.slash`, `hit_mod = 1` (flinch without mercy flash), stays active `2`f / stuck `30`f, blinks `60`f.
-- =============================================================================
local function bodygrd_enemy_target(side: number): (number?, number?)
    local opp_side = bit32.bxor(side, 1)
    local opp = battle.player(opp_side)
    if opp and not opp:status("dead") and opp.hp > 0 then
        return opp.panel_x, opp.panel_y
    end
    local best: Object? = nil
    for _, act in battle.alive_actors(opp_side) do
        if act.hp > 0 and (best == nil or act.hp >= best.hp) then
            best = act
        end
    end
    if best then
        return best.panel_x, best.panel_y
    end
    return nil, nil
end

type BodyGrdShurikenState = { stage: number, hit_once: boolean }

local BODYGRD_SHURIKEN_KIND = new.kind {
    id = "pa/bodygrd-shuriken",
    pool = "attack",
    state = { stage = "u8", hit_once = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: BodyGrdShurikenState
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = false
            local sp = me.sprite
            sp:load(SPR.shadow_shuriken)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.run_while_dimmed = false
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.slash, collision.hits_navis, 1)
            me.collision:set_hit_effect(sparks.plain)
            me.collision:set_region(nil)
            s.stage = 0
            s.hit_once = false
            me.timer = 15
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if not s.hit_once and c.hit_flags ~= 0 then
                s.hit_once = true
                c:set_region(nil)
            end

            if s.stage == 0 then
                -- AE2E `0x080A9B64`: highlight target panel 15f; reveal `10-1c anim 0` at `timer == 7`;
                -- impact at `timer == 0` with `SFX 0x7B` and active `hit_mod = 1` slash collision.
                field.highlight(me.panel_x, me.panel_y)
                if me.timer == 7 then
                    me.visible = true
                    me.anim, me.anim_loaded = 0, 0xFF
                end
                me.timer -= 1
                if me.timer == 0 then
                    s.stage = 1
                    me.timer = 30
                    battle.play_sound(SFX.crack)
                    c:set_region(regions.single)
                    c:present()
                end
            elseif s.stage == 1 then
                -- AE2E `0x080A9BA2`: hitbox stays active 2f (`timer == 28` disables), stays stuck 30f.
                if me.timer == 28 then
                    c:set_region(nil)
                end
                me.timer -= 1
                if me.timer == 0 then
                    c:set_region(nil)
                    s.stage = 2
                    me.timer = 60
                elseif not s.hit_once and me.timer > 28 then
                    c:present()
                end
            else
                -- AE2E `0x080A9BC0`: blink every 2f for 60f, then destroy.
                me.timer -= 1
                if me.timer == 0 then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.visible = bit32.btest(me.timer, 2)
            end

            if me.visible then
                me:update_sprite()
            end
        else
            me:destroy()
        end
    end,
}

type BodyGrdRainState = { left: number }

local BODYGRD_RAIN_KIND = new.kind {
    id = "pa/bodygrd-rain",
    pool = "effect",
    state = { left = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: BodyGrdRainState
        if l == "init" then
            me.visible = false
            me.run_while_dimmed = false
            -- AE2E `0x080A0D6E`: `count = 19` decremented before spawn -> 18 shurikens, `timer = 20`f apart.
            s.left = 19
            me.timer = 20
            me:set_lifecycle("update")
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            me.timer -= 1
            if me.timer > 0 then
                return
            end
            s.left -= 1
            if s.left == 0 then
                me:set_lifecycle("destroy")
                return
            end
            local tx, ty = bodygrd_enemy_target(me.alliance)
            if not tx or not ty then
                me:set_lifecycle("destroy")
                return
            end
            local sh = battle.spawn(BODYGRD_SHURIKEN_KIND)
            if sh then
                sh.panel_x, sh.panel_y = tx, ty
                sh.alliance, sh.flip = me.alliance, me.flip
                sh.element = 0
                sh.run_while_dimmed = false
                sh:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
            end
            local cx, _ = field.center(tx, ty)
            local dir = if me.alliance == 0 then 1 else -1
            battle.effect(Vec3.new(int.i32(cx - dir * 60 * 0x10000), 0, 60 * 0x10000), FX.puff, me.alliance)
            battle.play_sound(SFX.shuriken_throw)
            me.timer = 20
        else
            me:destroy()
        end
    end,
}

local BODYGRD_CTRL = new.kind {
    id = "pa/bodygrd-controller",
    pool = "effect",
    state = { stage = "u8" },
    update = navi_helpers.navi_phases {
        name = "BodyGrd",
        no_anti_navi = true,
        user_stays = true,
        pre_wait = 30,
        post_wait = 15,
        appear = function(me: Object): boolean
            if me.phase_init == 0 then
                navi_helpers.begin_navi(me, SPR.shadoman, true, "ground", SFX.navi_appear)
                -- AE2E `0x080A0C14..0x080A0C22`: ShadowMan stands `+20*dir` px in front of MegaMan.
                local dir = if me.alliance == 0 then 1 else -1
                me.pos = Vec3.new(int.i32(me.pos.x + dir * 20 * 0x10000), me.pos.y, 0)
                -- AE2E `Act4A` (`0x080A0C7A`): `anim 4` (`6E`) -> `anim 0` (`30f` + `60f` guard hold).
                me.anim, me.anim_loaded = 4, 0xFF
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer == 6 then
                me.anim, me.anim_loaded = 0, 0xFF
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            return me.timer >= 96
        end,
        effect = function(me: Object)
            local s = me.state :: { stage: number }
            if me.phase_init == 0 then
                -- AE2E `Act4A` (`0x080A0CFE`): vanish `anim 3` (`6E`, `SFX 0x91`) -> hide `15`f -> release dim!
                s.stage = 0
                me.anim, me.anim_loaded = 3, 0xFF
                battle.play_sound(SFX.invisible)
                me.timer = 6
                me.phase_init = 4
                me:update_sprite_while_dimmed()
                return
            end
            me.timer -= 1
            if me.timer > 0 then
                if me.visible then
                    me:update_sprite_while_dimmed()
                end
                return
            end
            if s.stage == 0 then
                s.stage = 1
                me.visible = false
                me.timer = 15
            else
                local rain = battle.spawn(BODYGRD_RAIN_KIND)
                if rain then
                    rain.panel_x, rain.panel_y = me.panel_x, me.panel_y
                    rain.alliance, rain.flip = me.alliance, me.flip
                    rain.element = 0
                    rain.run_while_dimmed = false
                    rain:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                end
                navi_helpers.end_navi(me)
            end
        end,
        leave = function(_me: Object): boolean
            return true
        end,
    },
}

-- =============================================================================
-- 15. 2xHero (`302`): AE2E `DimChip38` (`0x080C76A8`) + `Act 0x51` (`0x080A22B0`) + `Act 0x52` (`0x080A2588`):
--     - Bypasses `AntiNavi`; hides real MegaMan and spawns TWO offset partners at `(ux, uy)`:
--       * `Act 0x51` MegaMan (`00-00`): shifted `(+10*dir, +8)` px (front-lower)
--       * `Act 0x52` ProtoMan (`08-0d`): shifted `(-10*dir, -8)` px (back-upper), `anim 4` 3f `SFX 0xDE` -> `anim 0`
--     - Synced `30`f ready -> `"14-08"` charge glow (`0 -> 1 -> 2`, `20f / 20f / 25f`) on BOTH + `SFX 0xB5`.
--     - `8` slash waves every `25`f (MegaMan `anim 6` + ProtoMan `anim 5` + `70` Null `collision.slash` `hit_mod = 3`
--       across ALL enemy-owned panels `0xFE82`), with random enemy-panel `Eff00[0x05]` (`SFX 0x6E`) &
--       `Eff00[0x2D]` (`SFX 0x75`) bursts every `10`f -> `30`f hold -> restore user -> ProtoMan `anim 3` (`3`f) -> `15`f!
-- =============================================================================
type HeroState = { stage: number, hits: number, fx_tick: number, slash_seq: number, mm_done: boolean, hid_user: boolean }
type HeroMegaManState = { pal: number, seen_seq: number }

local HERO_MEGAMAN_KIND = new.kind {
    id = "pa/2xhero-megaman",
    pool = "effect",
    state = { pal = "u8", seen_seq = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: HeroMegaManState
        if l == "init" then
            local ctrl = me.related1
            if not ctrl or battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.megaman)
            sp.shadow = "ground"
            sp.palette = s.pal
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            local dir = if me.alliance == 0 then 1 else -1
            -- AE2E `Act51` (`0x080A2304..0x080A2312`): `x += 10 * dir, y += 8`.
            me.pos = Vec3.new(int.i32(me.pos.x + dir * 10 * 0x10000), int.i32(me.pos.y + 8 * 0x10000), 0)
            s.seen_seq = 0
            me.run_while_dimmed = true
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local ctrl = me.related1
            if not ctrl or not ctrl.active or ctrl.lifecycle == "destroy" or battle.over() then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local cs = ctrl.state :: HeroState
            if cs.mm_done then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if cs.slash_seq ~= s.seen_seq then
                s.seen_seq = cs.slash_seq
                me.anim, me.anim_loaded = 6, 0xFF
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

local function spawn_hero_charge_both(me: Object, fx: Effect)
    local z = 0x14_0000
    navi_helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, z), fx, 0)
    local mm = me.related2
    if mm and mm.active then
        navi_helpers.dim_effect(Vec3.new(mm.pos.x, mm.pos.y, z), fx, 0)
    end
end

local HERO_CTRL = new.kind {
    id = "pa/2xhero-controller",
    pool = "effect",
    state = { stage = "u8", hits = "u8", fx_tick = "u8", slash_seq = "u8", mm_done = "bool", hid_user = "bool" },
    update = navi_helpers.navi_phases {
        name = "2xHero",
        no_anti_navi = true,
        user_stays = true,
        pre_wait = 30,
        post_wait = 15,
        appear = function(me: Object): boolean
            local s = me.state :: HeroState
            if me.phase_init == 0 then
                local side = me.alliance
                local user = me.related1 or battle.player(side)
                if user then
                    dimming.hide_user(user)
                    s.hid_user = true
                end
                s.mm_done = false
                s.slash_seq = 0
                navi_helpers.begin_navi(me, SPR.protoman, true, "ground", SFX.navi_appear)
                local dir = if side == 0 then 1 else -1
                -- AE2E `Act52` (`0x080A25DC..0x080A25F0`): ProtoMan stands `(-10*dir, -8)` px behind MegaMan.
                me.pos = Vec3.new(int.i32(me.pos.x - dir * 10 * 0x10000), int.i32(me.pos.y - 8 * 0x10000), 0)
                me.anim, me.anim_loaded = 4, 0xFF
                local mm = battle.spawn(HERO_MEGAMAN_KIND)
                if mm then
                    mm.panel_x, mm.panel_y = me.panel_x, me.panel_y
                    mm.alliance, mm.flip = side, me.flip
                    mm.related1 = me
                    mm.run_while_dimmed = true
                    ;(mm.state :: HeroMegaManState).pal = megaman_style_palette(side)
                    me.related2 = mm
                end
                me.timer = 0
                me.phase_init = 4
            end
            if me.timer == 3 then
                me.anim, me.anim_loaded = 0, 0xFF
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            return me.timer >= 30
        end,
        effect = function(me: Object)
            local s = me.state :: HeroState
            local side = me.alliance
            if me.phase_init == 0 then
                s.stage = 0
                s.hits = 0
                s.fx_tick = 25
                me.timer = 0
                battle.play_sound(SFX.buster_charge)
                spawn_hero_charge_both(me, FX.countdown_3)
                me.phase_init = 4
            end
            if s.stage == 0 then
                me.timer += 1
                if me.timer == 20 then
                    spawn_hero_charge_both(me, FX.countdown_2)
                elseif me.timer == 40 then
                    spawn_hero_charge_both(me, FX.countdown_1)
                elseif me.timer >= 65 then
                    s.stage = 1
                    s.fx_tick = 25
                    me.timer = 25
                end
                me:update_sprite_while_dimmed()
                return
            elseif s.stage == 1 then
                -- AE2E `Act51`/`Act52` (`0x080A2466`/`0x080A2778`): random enemy-panel sparks/slashes every `10`f
                -- (starting at tick 25) and `8` full-area `70` Null sword slashes every `25`f!
                s.fx_tick -= 1
                if s.fx_tick == 0 then
                    s.fx_tick = 10
                    local rx1, ry1 = random_enemy_panel(side)
                    if rx1 and ry1 then
                        local cx, cy = field.center(rx1, ry1)
                        navi_helpers.dim_effect(Vec3.new(cx, cy, 0), FX.burst_spark, 0)
                        battle.play_sound(SFX.buster)
                    end
                    local rx2, ry2 = random_enemy_panel(side)
                    if rx2 and ry2 then
                        local cx, cy = field.center(rx2, ry2)
                        navi_helpers.dim_effect(Vec3.new(cx, cy, 0), FX.hero_slash, side)
                        battle.play_sound(SFX.sword)
                    end
                end
                me.timer -= 1
                if me.timer == 0 then
                    s.hits += 1
                    s.slash_seq += 1
                    me.anim, me.anim_loaded = 5, 0xFF
                    local area = regions.other_area[side]
                    navi_helpers.dim_hitbox(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0x10_0000,
                        region = area,
                        hit_effect = sparks.slash,
                        target = collision.hits_navis,
                        self_type = collision.slash,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    if s.hits >= 8 then
                        s.stage = 2
                        me.timer = 30
                    else
                        me.timer = 25
                    end
                end
                me:update_sprite_while_dimmed()
                return
            else
                me.timer -= 1
                if me.timer <= 0 then
                    s.mm_done = true
                    if s.hid_user then
                        s.hid_user = false
                        local user = me.related1 or battle.player(side)
                        if user then
                            dimming.show_user(user)
                        end
                    end
                    navi_helpers.end_navi(me)
                    return
                end
                me:update_sprite_while_dimmed()
            end
        end,
        leave = function(me: Object): boolean
            local s = me.state :: HeroState
            if me.phase_init == 0 then
                s.stage = 0
                s.mm_done = true
                if s.hid_user then
                    s.hid_user = false
                    local user = me.related1 or battle.player(me.alliance)
                    if user then
                        dimming.show_user(user)
                    end
                end
                me.anim, me.anim_loaded = 3, 0xFF
                me.timer = 3
                me.phase_init = 4
                me:update_sprite_while_dimmed()
                return false
            end
            me.timer -= 1
            if me.timer > 0 then
                if me.visible then
                    me:update_sprite_while_dimmed()
                end
                return false
            end
            if s.stage == 0 then
                s.stage = 1
                me.visible = false
                me.timer = 15
                return false
            end
            return true
        end,
    },
}

-- =============================================================================
-- 16. Darkness (`303`): AE2E `DimChip41` (`0x080C81F0`) + `Act 0x57` (`0x080A4BBC` `sub = 4`)
--     + `Act 0x59` (`0x080A518C`) + `Atk 0x96` (`0x080B9564`) + `Atk 0x6B` (`0x080B3B60`):
--     - Bypasses `AntiNavi`; `DimCanSpawnGospelHead` (`0x08006BEC`); NO manual barrier strip!
--     - **Simultaneous Intro**: Gospel (`08-07`, cycles palettes `0..5` every `8`f, 3 body parts)
--       at `(2,2)/(5,2)` AND Bass (`08-12` + `10-46` cape) at `(1,2)/(6,2), z = 25` BOTH mosaic-appear (`15`f, `SFX 0xDE`).
--       Bass hovers `90`f -> `anim 3` (`4`f) -> vanishes and signals `sync = 1`.
--     - **Phase 1 (Gospel Breath)**: opens mouth `anim 3` (`40`f) -> spawns `Atk 0x96` (`navis/gospel-breath`,
--       pal `4`, `3000` Null `collision.breaking`, `1-3-3` cone cascading every `3`f) for `180`f (`SFX 0x82` every `15`f)
--       -> closes mouth `anim 5` (`30`f) -> mosaic-vanish `15`f -> `30`f wait -> signals `sync = 2`.
--     - **Phase 2 (Bass Dive + Earthbreaker)**: if an enemy survives and `(tx - dir, ty)` is in bounds,
--       Bass warps to `(tx - dir, ty)` shifted `-80*dir` px, `z = 40`, plays `anim 4` (`4`f) ->
--       `anim 11` + `SFX 0x12B` + `"3 -> 2 -> 1"` (`12`f each at `x - 28*dir, z + 16`) ->
--       `anim 12` (`27`f) + `SFX 0xE1` + `6`f diagonal dive (`vx = 12*dir, vz = -4`), on tick `7` spawns
--       `1x3` `Atk 0x6B` (`10-48`, `12`f, `3000` Null `collision.breaking`, `SFX 0x80` + `field.break_empty`) +
--       `shake_camera(3, 30)` -> holds `30`f -> `anim 3` (`4`f) -> vanishes `15`f -> signals `sync = 3`.
-- =============================================================================
type DarknessState = { stage: number, sync: number, sfx_t: number, pal_t: number, pal_idx: number }
type DarknessBassState = { stage: number, vx: number, vz: number, tx: number, ty: number }

local function darkness_bass_target(side: number): (number?, number?)
    if battle.over() then
        return nil, nil
    end
    local opp_side = bit32.bxor(side, 1)
    local dir = if side == 0 then 1 else -1
    local opp = battle.player(opp_side)
    if opp then
        if opp:status("dead") or opp.hp == 0 then
            return nil, nil
        end
        local bx = opp.panel_x - dir
        if not field.valid(bx, opp.panel_y) then
            return nil, nil
        end
        return opp.panel_x, opp.panel_y
    end
    local best: Object? = nil
    for _, act in battle.alive_actors(opp_side) do
        if act.hp > 0 and (best == nil or act.panel_x < best.panel_x) then
            best = act
        end
    end
    if not best then
        return nil, nil
    end
    local bx = best.panel_x - dir
    if not field.valid(bx, 2) then
        return nil, nil
    end
    return best.panel_x, 2
end

local DARKNESS_PILLAR_KIND = new.kind {
    id = "pa/darkness-pillar",
    pool = "attack",
    state = { hit_once = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: { hit_once: boolean }
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.darkness_pillar)
            sp.shadow = "ground"
            sp:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            field.break_empty(me.panel_x, me.panel_y)
            me.run_while_dimmed = true
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.breaking, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.breaking)
            me.collision:set_region(regions.single)
            me.collision:present()
            s.hit_once = false
            me.timer = 12 -- AE2E `10-48 anim 0`: `12E` (6 frames)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if not s.hit_once and c.hit_flags ~= 0 then
                s.hit_once = true
                c:set_region(nil)
            end
            me.timer -= 1
            if me.timer <= 0 then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if not s.hit_once then
                c:present()
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

local DARKNESS_BASS_KIND = new.kind {
    id = "pa/darkness-bass",
    pool = "effect",
    state = { stage = "u8", vx = "i32", vz = "i32", tx = "u8", ty = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        local s = me.state :: DarknessBassState
        local ctrl = me.related1
        if l == "init" then
            if not ctrl or battle.over() then
                me:free()
                return
            end
            local side = me.alliance
            local px = if side == 0 then 1 else 6
            me.panel_x, me.panel_y = px, 2
            local sp = me.sprite
            sp:load(SPR.bass)
            sp.palette = 0
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(side, 1))
            sp.mosaic = 15
            me:set_coordinates_from_panel()
            -- AE2E `0x080A51E4..0x080A51EE`: `z = 25`, `y -= 1` px.
            me.pos = Vec3.new(me.pos.x, int.i32(me.pos.y - 0x10000), 25 * 0x10000)
            me.anim, me.anim_loaded = 0, 0xFF
            me.visible = true
            me.run_while_dimmed = true
            navi_helpers.spawn_companion(me, navi_helpers.COMPANION.BASS_CAPE)
            s.stage = 0
            me.timer = 15
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if not ctrl or ctrl.lifecycle == "destroy" or battle.over() then
                if ctrl and ctrl.lifecycle ~= "destroy" then
                    (ctrl.state :: DarknessState).sync = 3
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local cs = ctrl.state :: DarknessState
            local side = me.alliance
            local dir = if side == 0 then 1 else -1
            if s.stage == 0 then
                -- Mosaic appear `15`f (`0x080A525C`).
                me.sprite.mosaic = me.timer
                me.timer -= 1
                if me.timer == 0 then
                    me.sprite.mosaic = nil
                    s.stage = 1
                    me.timer = 90 -- AE2E `0x080A5290`: `0x5A` = 90f hover standoff
                end
            elseif s.stage == 1 then
                me.timer -= 1
                if me.timer == 0 then
                    me.anim, me.anim_loaded = 3, 0xFF
                    s.stage = 2
                    me.timer = 4 -- AE2E `0x080A52F8`: `4`f vanish anim
                end
            elseif s.stage == 2 then
                me.timer -= 1
                if me.timer == 0 then
                    me.visible = false
                    cs.sync = 1 -- Signal Gospel to begin breath (`0x080A530E`)
                    s.stage = 3
                end
            elseif s.stage == 3 then
                -- Wait for Gospel to finish breath + vanish (`cs.sync == 2`).
                if cs.sync == 2 then
                    local tx, ty = darkness_bass_target(side)
                    if not tx or not ty then
                        cs.sync = 3
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                    s.tx, s.ty = tx, ty
                    me.panel_x, me.panel_y = tx - dir, ty
                    me:set_coordinates_from_panel()
                    -- AE2E `0x080A534A..0x080A536C`: start `-80*dir` px behind, `z = 40`, `vx = 12*dir`, `vz = -4`.
                    me.pos = Vec3.new(int.i32(me.pos.x - dir * 80 * 0x10000), me.pos.y, 40 * 0x10000)
                    s.vx = int.i32(dir * 12 * 0x10000)
                    s.vz = -4 * 0x10000
                    me.visible = true
                    me.anim, me.anim_loaded = 4, 0xFF
                    s.stage = 4
                    me.timer = 4 -- `08-12 anim 4`: `4E`
                end
            elseif s.stage == 4 then
                me.timer -= 1
                if me.timer == 0 then
                    -- AE2E `0x080A539A`: `anim 11` + `SFX 0x12B` + `"3"` (`12`f) at `x - 28*dir, z + 16`.
                    me.anim, me.anim_loaded = 11, 0xFF
                    battle.play_sound(SFX.bass_countdown)
                    navi_helpers.dim_effect(
                        Vec3.new(int.i32(me.pos.x - dir * 28 * 0x10000), me.pos.y, int.i32(me.pos.z + 16 * 0x10000)),
                        FX.countdown_bass_3,
                        0
                    )
                    s.stage = 5
                    me.timer = 12
                end
            elseif s.stage == 5 then
                me.timer -= 1
                if me.timer == 0 then
                    navi_helpers.dim_effect(
                        Vec3.new(int.i32(me.pos.x - dir * 28 * 0x10000), me.pos.y, int.i32(me.pos.z + 16 * 0x10000)),
                        FX.countdown_bass_2,
                        0
                    )
                    s.stage = 6
                    me.timer = 12
                end
            elseif s.stage == 6 then
                me.timer -= 1
                if me.timer == 0 then
                    navi_helpers.dim_effect(
                        Vec3.new(int.i32(me.pos.x - dir * 28 * 0x10000), me.pos.y, int.i32(me.pos.z + 16 * 0x10000)),
                        FX.countdown_bass_1,
                        0
                    )
                    s.stage = 7
                    me.timer = 12
                end
            elseif s.stage == 7 then
                me.timer -= 1
                if me.timer == 0 then
                    -- AE2E `0x080A5490`: `anim 12` (`27E`) + `SFX 0xE1` + 6f diagonal dive!
                    me.anim, me.anim_loaded = 12, 0xFF
                    battle.play_sound(SFX.bass_swoop)
                    s.stage = 8
                    me.timer = 0
                end
            elseif s.stage == 8 then
                -- AE2E `0x080A54A6`: dive 6f (`timer < 6`), slam `1x3` `Atk 0x6B` at `timer == 7`, wait `anim 12` (`27E`).
                if me.timer < 6 then
                    me.pos = Vec3.new(int.i32(me.pos.x + s.vx), me.pos.y, int.i32(me.pos.z + s.vz))
                end
                me.timer += 1
                if me.timer == 7 then
                    local word = int.u32(me.damage + me.stamina * 0x10000)
                    for dy = -1, 1 do
                        local py = s.ty + dy
                        if field.valid(s.tx, py) then
                            local pil = battle.spawn(DARKNESS_PILLAR_KIND)
                            if pil then
                                pil.panel_x, pil.panel_y = s.tx, py
                                pil.alliance, pil.flip = side, me.flip
                                pil.element = 0
                                pil.run_while_dimmed = true
                                pil:set_damage_word(word)
                            end
                            battle.play_sound(SFX.heat_pillar)
                        end
                    end
                    battle.shake_camera(3, 30)
                end
                if me.timer >= 27 then
                    s.stage = 9
                    me.timer = 30 -- AE2E `0x080A54DE`: 30f post-slam hold
                end
            elseif s.stage == 9 then
                me.timer -= 1
                if me.timer == 0 then
                    -- AE2E `0x080A55FE`: leave `anim 3` (`4E`) -> hide + `15`f wait.
                    me.anim, me.anim_loaded = 3, 0xFF
                    s.stage = 10
                    me.timer = 4
                end
            elseif s.stage == 10 then
                me.timer -= 1
                if me.timer == 0 then
                    me.visible = false
                    s.stage = 11
                    me.timer = 15
                end
            else
                me.timer -= 1
                if me.timer == 0 then
                    cs.sync = 3
                    me:set_lifecycle("destroy")
                    return
                end
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
        else
            me:destroy()
        end
    end,
}

local function tick_gospel_palette(me: Object, s: DarknessState)
    -- AE2E `0x080A4EDC`: Gospel head (and synced body parts) cycles palettes `0..5` every `8` frames.
    s.pal_t += 1
    if s.pal_t >= 8 then
        s.pal_t = 0
        s.pal_idx = (s.pal_idx + 1) % 6
        me.sprite.palette = s.pal_idx
    end
end

local DARKNESS_CTRL = new.kind {
    id = "pa/darkness-controller",
    pool = "effect",
    state = { stage = "u8", sync = "u8", sfx_t = "u16", pal_t = "u8", pal_idx = "u8" },
    update = navi_helpers.navi_phases {
        name = "Darkness",
        no_anti_navi = true,
        gospel_spawn = true,
        pre_wait = 30,
        post_wait = 15,
        appear = function(me: Object): boolean
            local s = me.state :: DarknessState
            if me.phase_init == 0 then
                local side = me.alliance
                local gx = if side == 0 then 2 else 5
                local dmg = if me.damage > 0 then me.damage else 3000
                me:set_damage_word(int.u32(dmg + me.stamina * 0x10000))
                navi_helpers.begin_navi(me, SPR.gospel, false, "with_sprite", SFX.navi_appear)
                me.sprite.palette = 0
                me.sprite.color_shader = 0
                me.sprite.mosaic = 15
                navi_helpers.move_navi(me, gx, 2, 0)
                navi_helpers.spawn_gospel_bodies(me)
                -- Spawn Bass simultaneously (`DimChip41` `0x080C82CA` & `0x080C82DE`).
                local bass = battle.spawn(DARKNESS_BASS_KIND)
                if bass then
                    bass.related1 = me
                    bass.alliance, bass.flip = side, me.flip
                    bass.element = 0
                    bass.run_while_dimmed = true
                    bass:set_damage_word(int.u32(dmg + me.stamina * 0x10000))
                end
                s.stage = 0
                s.sync = 0
                s.sfx_t = 0
                s.pal_t = 0
                s.pal_idx = 0
                me.timer = 15
                me.phase_init = 4
            end
            tick_gospel_palette(me, s)
            if s.stage == 0 then
                me.sprite.mosaic = me.timer
                me.timer -= 1
                if me.timer == 0 then
                    me.sprite.mosaic = nil
                    s.stage = 1
                    me.timer = 30 -- AE2E `0x080A4D2C`: 30f idle before waiting for Bass signal
                end
            else
                me.timer -= 1
                if me.timer == 0 then
                    me:update_sprite_while_dimmed()
                    return true
                end
            end
            me:update_sprite_while_dimmed()
            return false
        end,
        effect = function(me: Object)
            local s = me.state :: DarknessState
            local side = me.alliance
            local dir = if side == 0 then 1 else -1
            if me.phase_init == 0 then
                s.stage = 0
                me.phase_init = 4
            end
            if me.visible then
                tick_gospel_palette(me, s)
            end
            if s.stage == 0 then
                -- Wait for Bass to finish 90f standoff & vanish (`sync == 1`, `0x080A4D58`).
                if s.sync == 1 then
                    me.anim, me.anim_loaded = 3, 0xFF -- `08-07 anim 3`: `40E` open mouth
                    me.timer = 40
                    s.stage = 1
                end
            elseif s.stage == 1 then
                me.timer -= 1
                if me.timer == 0 then
                    -- Spawn `Atk 0x96` Gospel Breath (`180`f, pal `4` Darkness purple, Null Break).
                    local word = int.u32(me.damage + me.stamina * 0x10000)
                    navi_helpers.spawn_gospel_breath(me, me.panel_x + dir, 2, 0, 4, word)
                    s.sfx_t = 0
                    me.timer = 180
                    s.stage = 2
                end
            elseif s.stage == 2 then
                -- AE2E `0x080A4B94`: play `SFX 0x82` every `15`f while breath is active.
                if s.sfx_t % 15 == 0 then
                    battle.play_sound(SFX.flame)
                end
                s.sfx_t += 1
                me.timer -= 1
                if me.timer == 0 then
                    me.anim, me.anim_loaded = 5, 0xFF -- `08-07 anim 5`: close mouth (`30`f hold, `0x080A4E28`)
                    me.timer = 30
                    s.stage = 3
                end
            elseif s.stage == 3 then
                me.timer -= 1
                if me.timer == 0 then
                    s.stage = 4
                    me.timer = 0 -- Mosaic vanish `0..14` (`15`f, `0x080A4E64`)
                end
            elseif s.stage == 4 then
                me.sprite.mosaic = me.timer
                me.timer += 1
                if me.timer >= 15 then
                    me.sprite.mosaic = 15
                    me.visible = false
                    s.stage = 5
                    me.timer = 30 -- AE2E `0x080A4EA8`: 30f wait after vanish before Bass phase
                end
            elseif s.stage == 5 then
                me.timer -= 1
                if me.timer == 0 then
                    s.sync = 2 -- Signal Bass to dive (`0x080A4EC4`)
                    s.stage = 6
                end
            else
                -- Wait for Bass to finish (`sync == 3`).
                if s.sync >= 3 then
                    navi_helpers.end_navi(me)
                    return
                end
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
        end,
        leave = function(_me: Object): boolean
            return true
        end,
    },
}

local function darkness_damage(_side: number, _chip: Chip): number
    return 3000
end

-- =============================================================================
-- All 32 Program Advance Chip Definitions (`272..=303`)
-- =============================================================================
local chips: { [string]: Chip } = {
    -- -------------------------------------------------------------------------
    -- 8 Zeta 3-Chip Code-Run PAs (`272..279`, `order = 9..16`)
    -- -------------------------------------------------------------------------
    ["z-canon1"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 40,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 9, code_run = { chip = cannons.cannon, count = 3 } },
        },
        action = make_zeta_action("z-canon1/action", 1),
    },
    ["z-canon2"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 60,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 10, code_run = { chip = cannons.hicannon, count = 3 } },
        },
        action = make_zeta_action("z-canon2/action", 2),
    },
    ["z-canon3"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 80,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 11, code_run = { chip = cannons["m-cannon"], count = 3 } },
        },
        action = make_zeta_action("z-canon3/action", 3),
    },
    ["h-burst"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 100,
        hit_param = 0,
        lockout = 60,
        flags = { "has_damage" },
        program_advances = {
            { order = 12, code_run = { chip = spreaders.spreader, count = 3 } },
        },
        action = make_burst_action("h-burst/action", 5),
    },
    ["z-ball"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 300,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 13, code_run = { chip = bombs.cannball, count = 3 } },
        },
        action = make_zeta_action("z-ball/action", 4),
    },
    ["z-raton1"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 70,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 14, code_run = { chip = ranged.ratton1, count = 3 } },
        },
        action = make_zeta_action("z-raton1/action", 5),
    },
    ["z-raton2"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 80,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 15, code_run = { chip = ranged.ratton2, count = 3 } },
        },
        action = make_zeta_action("z-raton2/action", 6),
    },
    ["z-raton3"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 90,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 16, code_run = { chip = ranged.ratton3, count = 3 } },
        },
        action = make_zeta_action("z-raton3/action", 7),
    },

    -- -------------------------------------------------------------------------
    -- 8 Omega 5-Chip Code-Run PAs (`280..287`, `order = 1..8` FIRST!)
    -- -------------------------------------------------------------------------
    ["o-canon1"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 40,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 1, code_run = { chip = cannons.cannon, count = 5 } },
        },
        action = make_omega_action("o-canon1/action", 1),
    },
    ["o-canon2"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 60,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 2, code_run = { chip = cannons.hicannon, count = 5 } },
        },
        action = make_omega_action("o-canon2/action", 2),
    },
    ["o-canon3"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 80,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 3, code_run = { chip = cannons["m-cannon"], count = 5 } },
        },
        action = make_omega_action("o-canon3/action", 3),
    },
    ["m-burst"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 100,
        hit_param = 0,
        lockout = 110,
        flags = { "has_damage" },
        program_advances = {
            { order = 4, code_run = { chip = spreaders.spreader, count = 5 } },
        },
        action = make_burst_action("m-burst/action", 10),
    },
    ["o-ball"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 300,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 5, code_run = { chip = bombs.cannball, count = 5 } },
        },
        action = make_omega_action("o-ball/action", 4),
    },
    ["o-raton1"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 70,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 6, code_run = { chip = ranged.ratton1, count = 5 } },
        },
        action = make_omega_action("o-raton1/action", 5),
    },
    ["o-raton2"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 80,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 7, code_run = { chip = ranged.ratton2, count = 5 } },
        },
        action = make_omega_action("o-raton2/action", 6),
    },
    ["o-raton3"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 90,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 8, code_run = { chip = ranged.ratton3, count = 5 } },
        },
        action = make_omega_action("o-raton3/action", 7),
    },

    -- -------------------------------------------------------------------------
    -- 16 Multi-Chip Sequence PAs (`288..303`, `order = 17..45`)
    -- -------------------------------------------------------------------------
    arrows = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 100,
        hit_param = 0,
        lockout = 20,
        flags = { "has_damage" },
        program_advances = {
            { order = 17, sequence = { ranged.doubndl, ranged.tripndl, ranged.quadndl } },
        },
        action = ARROWS_ACTION,
    },
    ultrabmb = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 400,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 18, sequence = { bombs.lilbomb, bombs.crosbomb, bombs.bigbomb } },
        },
        action = ULTRABMB_ACTION,
    },
    lifesrd1 = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 400,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 19, sequence = { blades.sword, blades.wideswrd, blades.longswrd } },
        },
        action = make_lifesrd_action("lifesrd1/action"),
    },
    lifesrd2 = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 500,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 20, sequence = { blades.fireswrd, blades.aquaswrd, blades.elecswrd } },
        },
        action = make_lifesrd_action("lifesrd2/action"),
    },
    lifesrd3 = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 600,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 21, sequence = { blades.fireblde, blades.aquablde, blades.elecblde } },
        },
        action = make_lifesrd_action("lifesrd3/action"),
    },
    punch = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 80,
        hit_param = 0,
        lockout = 20,
        flags = { "has_damage" },
        program_advances = {
            { order = 22, sequence = { punches.gutpunch, punches.coldpnch, punches.dashatk } },
        },
        action = PUNCH_PA_ACTION,
    },
    curse = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 500,
        hit_param = 0,
        lockout = 20,
        flags = { "has_damage" },
        program_advances = {
            { order = 23, sequence = { ranged.crsshld1, ranged.crsshld2, ranged.crsshld3 } },
        },
        action = CURSE_ACTION,
    },
    timebom = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 500,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 24, sequence = { fields.timebom1, fields.timebom2, fields.timebom3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(TIMEBOM_PLUS_CTRL, user, spec)
        end,
    },
    hvystamp = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 800,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 25, sequence = { waves.quake1, waves.quake2, waves.quake3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(HVYSTAMP_CTRL, user, spec)
        end,
    },
    poisphar = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 0,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming" },
        program_advances = {
            { order = 26, sequence = { supports.poismask, supports.poisface, supports.anubis } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(POISPHAR_CTRL, user, spec)
        end,
    },
    gater = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 100,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 27, sequence = { supports.wind, supports.fan, navis.gateman } },
            { order = 28, sequence = { supports.wind, supports.fan, navis.gatemanv2 } },
            { order = 29, sequence = { supports.wind, supports.fan, navis.gatemanv3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(GATER_CTRL, user, spec)
        end,
    },
    gtsshoot = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 400,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 30, sequence = { fields.guard, punches.dashatk, navis.gutsman } },
            { order = 31, sequence = { fields.guard, punches.dashatk, navis.gutsmanv2 } },
            { order = 32, sequence = { fields.guard, punches.dashatk, navis.gutsmanv3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(GTSSHOOT_CTRL, user, spec)
        end,
    },
    bigheart = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 300,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 33, sequence = { supports.holypanl, supports.recov300, navis.roll } },
            { order = 34, sequence = { supports.holypanl, supports.recov300, navis.rollv2 } },
            { order = 35, sequence = { supports.holypanl, supports.recov300, navis.rollv3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(BIGHEART_CTRL, user, spec)
        end,
    },
    bodygrd = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 100,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 36, sequence = { bodies.dropdown, bodies.antidmg, navis.shadoman } },
            { order = 37, sequence = { bodies.dropdown, bodies.antidmg, navis.shadomnv2 } },
            { order = 38, sequence = { bodies.dropdown, bodies.antidmg, navis.shadomnv3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(BODYGRD_CTRL, user, spec)
        end,
    },
    ["2xhero"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 70,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 39, sequence = { blades.custswrd, blades.varswrd, navis.protoman } },
            { order = 40, sequence = { blades.custswrd, blades.varswrd, navis.protomnv2 } },
            { order = 41, sequence = { blades.custswrd, blades.varswrd, navis.protomnv3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(HERO_CTRL, user, spec)
        end,
    },
    darkness = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = darkness_damage,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 42, sequence = { navis.bassv3, bodies.antinavi, navis.firegspl } },
            { order = 43, sequence = { navis.bassv3, bodies.antinavi, navis.aquagspl } },
            { order = 44, sequence = { navis.bassv3, bodies.antinavi, navis.elecgspl } },
            { order = 45, sequence = { navis.bassv3, bodies.antinavi, navis.woodgspl } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(DARKNESS_CTRL, user, spec)
        end,
    },
}

return chips
