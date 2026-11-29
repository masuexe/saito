--!strict
-- EXE3 Non-Navi Mega Chips (15 chips, ROM-verified against A6BE `bn3.gba` & A3XE `bn3b.gba`):
--   guardian (0x0CB), zeushamr (0x0D0), godstone (0x0D1), oldwood (0x0D2),
--   meteors  (0x0D4), poltrgst (0x0D5), jealousy (0x0D6),
--   standout (0x0D7), salamndr (0x111),
--   watrline (0x0D8), fountain (0x112),
--   ligtning (0x0D9), bolt     (0x113),
--   gaiaswrd (0x0DA), gaiablad (0x114).

local anims = require("../lib/anims")
local attachment = require("../objects/attachment")
local chip_hand = require("@exelib/chip_hand")
local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local guardian_controller = require("@exelib/guardian/controller")
local guardian_statue = require("@exelib/guardian/statue")
local regions = require("@exelib/regions")
local rising_bubble = require("../objects/rising_bubble")
local sparks = require("../lib/sparks")
local swords = require("../lib/swords")

local OCCUPIED_PANEL = 0x0F880080

local SPR = {
    guardian = asset.sprite("guardian-obj"), -- 10-1f
    godstone = asset.sprite("anubis"), -- 0c-2b
    godstone_hand = asset.sprite("godstone-hand"), -- 0c-2c
    boulder = asset.sprite("rockcube"), -- 0c-2d
    oldwood = asset.sprite("totem"), -- 0c-2e
    oldwood_spike = asset.sprite("oldwood-spike"), -- 0c-31
    meteor = asset.sprite("meteor"), -- 10-0a
    fire_pillar = asset.sprite("fire-pillar"), -- 10-22
    fireball = asset.sprite("fireball"), -- 0c-38
    geyser = asset.sprite("geyser-obj"), -- 10-23
    bubble_splash = asset.sprite("bubble-splash"), -- 0c-16
    sword_slash = asset.sprite("sword-slash"), -- 0c-0c
    hammer_arm = attachment.look { sprite = asset.sprite("hammer"), palette = 1 },
}

local FX = {
    lightning = new.effect { sprite = asset.sprite("lightning"), anim = 0, palette = 0, steps = 14 },
    explosion = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 18 },
    ground_crack = new.effect { sprite = asset.sprite("ground-crack"), anim = 0, palette = 0, steps = 22 },
    puff = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 12 },
    bubble_splash = new.effect { sprite = SPR.bubble_splash, anim = 0, palette = 0, steps = 16 },
    geyser = new.effect { sprite = SPR.geyser, anim = 0, palette = 0, steps = 16 },
    gaia_wide = new.effect { sprite = SPR.sword_slash, anim = 0, palette = 8, steps = 15 },
    gaia_long = new.effect { sprite = SPR.sword_slash, anim = 1, palette = 8, steps = 15 },
}

local SFX = {
    appear = asset.sound("appear"), -- 0x92
    fade = asset.sound("fade"), -- 0x93
    place = asset.sound("grab-shot-land"), -- 0x79
    drop = asset.sound("grab-shot-fall"), -- 0x78
    blast = asset.sound("hit-bomb"), -- 0x76
    crack_shot = asset.sound("crack-shot"), -- 0x7E
    hammer_empty = asset.sound("hammer-empty"), -- 0xCD
    guard = asset.sound("guard"), -- 0x112
    boulder_land = asset.sound("boulder-land"), -- 0x95
    oldwood_spike = asset.sound("oldwood-spike"), -- 0x9C
    meteor_fall = asset.sound("meteor-fall"), -- 0xE1
    lightning = asset.sound("lightning"), -- 0xBB
    fire_damage = asset.sound("damage"), -- 0x80
    watrline_fizzle = asset.sound("watrline-fizzle"), -- 0x90
    geyser = asset.sound("checkmate"), -- 0xB2
    water_step = asset.sound("freeze"), -- 0xAE
    flash = asset.sound("flashman-flash"), -- 0xC5
    bonus = asset.sound("damage-bonus"), -- 0xED
}

local function dim_hitbox(owner: Object, spec: HitboxSpec)
    local box = battle.hitbox(owner, spec)
    if box then
        box.run_while_dimmed = true
    end
end

local function is_empty_hole(px: number, py: number): boolean
    if not field.valid(px, py) then
        return false
    end
    if field.solid(px, py) then
        return false
    end
    return field.check(px, py, 0, OCCUPIED_PANEL)
end

local function collect_enemy_panels(side: number, solid_only: boolean): { number }
    local opp_side = bit32.bxor(side, 1)
    local out: { number } = {}
    for x = 1, 6 do
        for y = 1, 3 do
            local p = field.panel(x, y)
            if p and p.alliance == opp_side and p.kind ~= "missing" then
                if not solid_only or field.solid(x, y) then
                    table.insert(out, bit32.bor(x, bit32.lshift(y, 4)))
                end
            end
        end
    end
    return out
end

local function shuffle_panels(list: { number })
    for i = #list, 2, -1 do
        local j = (battle.rng_positive() % i) + 1
        list[i], list[j] = list[j], list[i]
    end
end

-- =============================================================================
-- 1. Guardian (0x0CB): 10-HP statue (`10-1f`); retaliation is Elec (elem 3 in Saito),
--    60t dim wait, lightning FX (`14-0e`), SFX `0xBB`!
-- =============================================================================
type GuardianStatueFlag = { strike: boolean }

local GUARDIAN_STRIKE_KIND = new.kind {
    id = "mega/guardian-strike",
    pool = "effect",
    update = dimming_chips.phases {
        name = "Guardian",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local statue = me.related1
                if statue then
                    (statue.state :: GuardianStatueFlag).strike = true
                end
                me.timer = 60 -- ROM 0x3C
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

local GUARDIAN_STRIKE = {
    telop = {} :: DimmingTelop,
    spawn = function(statue: Object): Object?
        local o = battle.spawn(GUARDIAN_STRIKE_KIND, Vec3.zero)
        if not o then
            return nil
        end
        o.panel_x, o.panel_y = statue.panel_x, statue.panel_y
        o.element = 3 -- Elec
        o.related1 = statue
        o.alliance = statue.alliance
        o.damage, o.stamina = statue.damage, statue.stamina
        return o
    end,
}

local function guardian_return_to_idle(me: Object)
    me.run_while_paused = false
    obstacle.return_to_idle(me)
end

local GUARDIAN_STATUE = guardian_statue.make {
    id = "mega/guardian-statue",
    sprite = SPR.guardian,
    hp = 10,
    sounds = { place = SFX.place, strike = SFX.lightning },
    arrival = FX.puff,
    burst = FX.lightning,
    is = collision.navi,
    hits = collision.navi_target,
    strike_is = collision.piercing_break,
    strike_hits = collision.hits_navis,
    strike = GUARDIAN_STRIKE,
    effects = { puff = FX.puff },
    bubble = rising_bubble.kind,
    reads_no_removal = true,
    untracked = true,
    strikes_on_any_hit = true,
    keeps_region_striking = true,
    actions = {
        [1] = guardian_return_to_idle,
        [3] = function(_me: Object) end,
        [4] = obstacle.paralyzed,
        [5] = obstacle.knocked_back,
    },
}

local function spawn_guardian_elec(owner: Object?, x: number, y: number, damage: number, pos: Vec3): Object?
    local o = GUARDIAN_STATUE.spawn(owner, x, y, damage, pos)
    if o then
        -- ROM 0x080DC0B4: retaliation strike is Elec element (`3` in Saito)!
        o.element = 3
    end
    return o
end

local GUARDIAN_CTRL = guardian_controller.make {
    id = "mega/guardian-controller",
    statue = spawn_guardian_elec,
}

-- =============================================================================
-- 2. ZeusHamr (0x0D0): Non-dimming hammer slam (Fam 47 `0x080B3B0E`).
--    If (x+facing, y) is SOLID: hits ALL grounded actors on BOTH sides via normal collision
--    (`regions.solid`, `collision.both_sides_break`, `collision.hits_both_sides`, `hit_mod=3`)!
--    If HOLE / off-field: NO earthquake; single-panel hit on (x+facing, y) only!
-- =============================================================================
type MegaActState = { timer: number, step: number }

local ZEUSHAMR_ACTION = new.action {
    id = "mega/zeushamr-action",
    state = { timer = "u16", step = "u8" },
    update = function(me: Object, s: MegaActState)
        if me.step_init == 0 then
            me:set_animation(anims.HAMMER)
            me:open_counter_window()
            attachment.attach(me, SPR.hammer_arm, "related", 0, true)
            me:set_status("using_action", true)
            s.timer = 0
            me.step_init = 4
        end
        if s.timer == 14 then
            local fx, fy = me.panel_x + me.facing, me.panel_y
            local solid_ahead = field.valid(fx, fy) and field.solid(fx, fy)
            local dmg = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            if solid_ahead then
                field.highlight(fx, fy)
                battle.hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0,
                    region = regions.solid,
                    hit_effect = sparks.breaking,
                    target = collision.hits_both_sides,
                    self_type = collision.both_sides_break,
                    damage = bit32.band(dmg, 0xFFFF),
                    stamina = bit32.rshift(dmg, 16),
                    hit_mod = 3,
                })
                battle.region_effects(me.panel_x, me.panel_y, regions.solid, me.alliance, FX.ground_crack, 0x08_0000)
                battle.play_sound(SFX.crack_shot)
                battle.shake_camera(2, 60)
            elseif field.valid(fx, fy) then
                battle.hitbox(me, {
                    panel_x = fx,
                    panel_y = fy,
                    element = 0,
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.breaking,
                    target = collision.hits_navis,
                    self_type = collision.breaking,
                    damage = bit32.band(dmg, 0xFFFF),
                    stamina = bit32.rshift(dmg, 16),
                    hit_mod = 3,
                })
                battle.play_sound(SFX.hammer_empty)
            else
                battle.play_sound(SFX.hammer_empty)
            end
        end
        s.timer += 1
        if s.timer >= 36 then
            me.related1 = nil
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 3. GodStone (0x0D1): Strict unoccupied HOLE at (x+facing, y) (else fizzle SFX 0x112!).
--    Summons GodStone (`0c-2b`) + 2 floating hands (`0c-2c`), slams 3 times (every 90t)
--    dropping 3–5 breaking boulders (`0c-2d`, no panel cracking, SFX 0x95)!
-- =============================================================================
local GODSTONE_BOULDER_KIND = new.kind {
    id = "mega/godstone-boulder",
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
            sp:load(SPR.boulder)
            sp.shadow = "ground"
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0x100_0000) -- z = 256
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local p = me.pos
            local nz = math.max(0, int.i32(p.z - 0x10_0000)) -- falls 16t
            me.pos = Vec3.new(p.x, p.y, nz)
            if nz == 0 then
                if field.solid(me.panel_x, me.panel_y) then
                    battle.hitbox(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0x10_0000,
                        region = regions.single,
                        hit_effect = sparks.breaking,
                        target = collision.hits_navis,
                        self_type = collision.breaking,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    battle.effect(me.pos, FX.ground_crack)
                    battle.play_sound(SFX.boulder_land)
                else
                    battle.effect(me.pos, FX.puff)
                end
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type HandState = { tick: number }

local GODSTONE_HAND_KIND = new.kind {
    id = "mega/godstone-hand",
    pool = "effect",
    state = { tick = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.godstone_hand)
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0x18_0000)
            ;(me.state :: HandState).tick = 0
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local s = me.state :: HandState
            s.tick += 1
            if battle.over() or s.tick >= 240 then
                battle.effect(me.pos, FX.puff)
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type GodStoneState = { slams: number, tick: number }

local GODSTONE_KIND = new.kind {
    id = "mega/godstone-statue",
    pool = "attack",
    state = { slams = "u8", tick = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.godstone)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            local s = me.state :: GodStoneState
            s.slams = 0
            s.tick = 0
            for _, dy in { -1, 1 } do
                local hy = me.panel_y + dy
                if field.valid(me.panel_x, hy) then
                    local h = battle.spawn(GODSTONE_HAND_KIND)
                    if h then
                        h.panel_x, h.panel_y = me.panel_x, hy
                        h.alliance, h.flip = me.alliance, me.flip
                    end
                end
            end
            battle.play_sound(SFX.appear)
            battle.effect(me.pos, FX.puff)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: GodStoneState
            s.tick += 1
            if s.slams < 3 and (s.tick == 20 or s.tick == 110 or s.tick == 200) then
                s.slams += 1
                battle.play_sound(SFX.crack_shot)
                battle.shake_camera(2, 30)
                local list = collect_enemy_panels(me.alliance, false)
                shuffle_panels(list)
                local drop_n = math.min(#list, 3 + (battle.rng_positive() % 3)) -- 3..5 boulders
                local dmg_word = int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16)))
                for i = 1, drop_n do
                    local packed = list[i]
                    local bx, by = bit32.band(packed, 7), bit32.rshift(packed, 4)
                    local b = battle.spawn(GODSTONE_BOULDER_KIND)
                    if b then
                        b.panel_x, b.panel_y = bx, by
                        b.alliance, b.flip = me.alliance, me.flip
                        b.element = 0
                        b:set_damage_word(dmg_word)
                    end
                end
            end
            if s.tick >= 240 then
                battle.effect(me.pos, FX.puff)
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

-- =============================================================================
-- 4. OldWood (0x0D2): Strict unoccupied HOLE at (x+facing, y) (else fizzle SFX 0x112!).
--    Summons OldWood (`0c-2e`), waits 40t, then spawns single-panel (`regions.single`)
--    Wood spikes (`0c-31`, hit_mod=1, SFX 0x9C) every 15t on all solid enemy panels (up to 9)!
-- =============================================================================
type SpikeState = { tick: number }

local OLDWOOD_SPIKE_KIND = new.kind {
    id = "mega/oldwood-spike",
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
            sp:load(SPR.oldwood_spike)
            sp.shadow = "hidden"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            ;(me.state :: SpikeState).tick = 0
            field.highlight(me.panel_x, me.panel_y)
            battle.play_sound(SFX.oldwood_spike)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: SpikeState
            s.tick += 1
            if s.tick == 4 then
                me.anim, me.anim_loaded = 1, 0xFF
                battle.hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 4, -- wood
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.wood,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 1,
                })
            elseif s.tick == 12 then
                me.anim, me.anim_loaded = 2, 0xFF
            elseif s.tick >= 18 then
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type OldWoodState = { count: number, idx: number, tick: number, targets: { number } }

local OLDWOOD_KIND = new.kind {
    id = "mega/oldwood-statue",
    pool = "attack",
    state = { count = "u8", idx = "u8", tick = "u16", targets = "u8[18]" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.oldwood)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            local s = me.state :: OldWoodState
            local list = collect_enemy_panels(me.alliance, true)
            shuffle_panels(list)
            local n = math.min(#list, 9)
            s.count = n
            for i = 1, n do
                s.targets[i] = list[i]
            end
            s.idx = 0
            s.tick = 0
            battle.play_sound(SFX.appear)
            battle.effect(me.pos, FX.puff)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: OldWoodState
            s.tick += 1
            if s.tick >= 40 and (s.tick - 40) % 15 == 0 and s.idx < s.count then
                s.idx += 1
                local packed = s.targets[s.idx]
                local tx, ty = bit32.band(packed, 7), bit32.rshift(packed, 4)
                local sp = battle.spawn(OLDWOOD_SPIKE_KIND)
                if sp then
                    sp.panel_x, sp.panel_y = tx, ty
                    sp.alliance, sp.flip = me.alliance, me.flip
                    sp.element = 4
                    sp:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                end
            end
            if s.idx >= s.count and s.tick >= 40 + s.count * 15 + 20 then
                battle.effect(me.pos, FX.puff)
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type HoleCtrlState = { is_wood: boolean }

local HOLE_SUMMON_CTRL = new.kind {
    id = "mega/hole-summon-controller",
    pool = "effect",
    state = { is_wood = "bool" },
    update = dimming_chips.phases {
        name = "HoleSummon",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local user = me.related1 or battle.player(me.alliance)
                local s = me.state :: HoleCtrlState
                if user then
                    local hx, hy = user.panel_x + user.facing, user.panel_y
                    if is_empty_hole(hx, hy) then
                        local o = battle.spawn(if s.is_wood then OLDWOOD_KIND else GODSTONE_KIND)
                        if o then
                            o.panel_x, o.panel_y = hx, hy
                            o.alliance, o.flip = user.alliance, user.flip
                            o.element = if s.is_wood then 4 else 0
                            o:set_damage_word(dimming_chips.damage_plus(me, 0))
                        end
                        battle.play_sound(SFX.drop)
                    else
                        -- ROM AttackObj[0x50] 0x080DFF78: fizzles with puff + SFX 0x112 if front panel isn't an empty hole!
                        local fx, fy = field.center(math.clamp(hx, 1, 6), hy)
                        battle.effect(Vec3.new(fx, fy, 0x10_0000), FX.puff)
                        battle.play_sound(SFX.guard)
                    end
                end
                me.timer = 20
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

local function hole_summon_hook(is_wood: boolean): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(HOLE_SUMMON_CTRL, user, spec)
        if o then
            (o.state :: HoleCtrlState).is_wood = is_wood
        end
        return o
    end
end

-- =============================================================================
-- 5. Meteors (0x0D4): 30 Fire meteors (`10-0a`) every 10t cycling deterministically
--    through enemy panels (`0x080FBA98`), piercing+breaking, `hit_mod=3`, NO panel cracking!
-- =============================================================================
type MeteorFallState = { tick: number, tx: number, ty: number }

local METEORS_FALL_KIND = new.kind {
    id = "mega/meteors-drop",
    pool = "attack",
    state = { tick = "u8", tx = "i32", ty = "i32" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.meteor)
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            local s = me.state :: MeteorFallState
            s.tx, s.ty = cx, cy
            s.tick = 0
            me.pos = Vec3.new(int.i32(cx - me.facing * 0x40_0000), cy, 0x80_0000)
            battle.play_sound(SFX.meteor_fall)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: MeteorFallState
            s.tick += 1
            field.highlight(me.panel_x, me.panel_y)
            local frac = math.min(1, s.tick / 16)
            local px = int.i32(s.tx - math.floor((1 - frac) * me.facing * 0x40_0000))
            local pz = int.i32(math.floor((1 - frac) * 0x80_0000))
            me.pos = Vec3.new(px, s.ty, pz)
            if s.tick >= 16 then
                dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 1, -- fire
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.fire,
                    target = collision.hits_navis,
                    self_type = collision.piercing_break,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.effect(Vec3.new(s.tx, s.ty, 0x10_0000), FX.explosion)
                battle.play_sound(SFX.blast)
                battle.shake_camera(1, 15)
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type MeteorCtrlState = { fired: number, cursor: number }

local METEORS_KIND = new.kind {
    id = "mega/meteors-controller",
    pool = "effect",
    state = { fired = "u8", cursor = "u8" },
    update = dimming_chips.phases {
        name = "Meteors",
        effect = function(me: Object)
            local s = me.state :: MeteorCtrlState
            if me.phase_init == 0 then
                battle.play_sound(SFX.appear)
                me.timer = 0
                s.fired = 0
                s.cursor = 0
                me.phase_init = 4
            end
            if me.timer % 10 == 0 and s.fired < 30 then
                s.fired += 1
                local panels = collect_enemy_panels(me.alliance, false)
                local tx, ty: number, number
                if #panels > 0 then
                    local idx = (s.cursor % #panels) + 1
                    s.cursor += 1
                    local packed = panels[idx]
                    tx, ty = bit32.band(packed, 7), bit32.rshift(packed, 4)
                else
                    tx, ty = if me.alliance == 0 then 5 else 2, 2
                end
                local m = battle.spawn(METEORS_FALL_KIND)
                if m then
                    m.panel_x, m.panel_y = tx, ty
                    m.alliance, m.flip = me.alliance, me.flip
                    m.element = 1
                    m.run_while_dimmed = true
                    m:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                end
            end
            me.timer += 1
            if me.timer >= 30 * 10 + 24 then
                dimming_chips.done(me)
            end
        end,
    },
}

-- =============================================================================
-- 6. Poltrgst (0x0D5): Lifts & hurls ALL obstacles on BOTH sides at enemy actors/panels
--    for hardcoded 150 Null piercing+breaking (`hit_mod=3`, SFX `0x93`)!
-- =============================================================================
type PoltProjState = {
    sx: number,
    sy: number,
    tx: number,
    ty: number,
    tpx: number,
    tpy: number,
    tick: number,
}

local POLT_THROW_KIND = new.kind {
    id = "mega/poltrgst-throw",
    pool = "attack",
    state = { sx = "i32", sy = "i32", tx = "i32", ty = "i32", tpx = "u8", tpy = "u8", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.boulder)
            sp.shadow = "ground"
            me.anim, me.anim_loaded = 0, 0xFF
            local s = me.state :: PoltProjState
            s.sx, s.sy = field.center(me.panel_x, me.panel_y)
            s.tx, s.ty = field.center(s.tpx, s.tpy)
            s.tick = 0
            me.pos = Vec3.new(s.sx, s.sy, 0)
            battle.play_sound(SFX.fade)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: PoltProjState
            s.tick += 1
            if s.tick <= 20 then
                -- Lift z += 2/t
                me.pos = Vec3.new(s.sx, s.sy, int.i32(s.tick * 0x02_0000))
            elseif s.tick <= 34 then
                -- Fly to target panel
                local frac = (s.tick - 20) / 14
                local px = int.i32(s.sx + math.floor((s.tx - s.sx) * frac))
                local py = int.i32(s.sy + math.floor((s.ty - s.sy) * frac))
                local pz = int.i32(math.floor((1 - frac) * 0x28_0000))
                me.pos = Vec3.new(px, py, pz)
            else
                -- Hardcoded 150 Null piercing+breaking (`hit_mod=3`, ROM 0x080B010C)!
                dim_hitbox(me, {
                    panel_x = s.tpx,
                    panel_y = s.tpy,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.breaking,
                    target = collision.hits_navis,
                    self_type = collision.piercing_break,
                    damage = 150,
                    stamina = 0,
                    hit_mod = 3,
                })
                battle.effect(Vec3.new(s.tx, s.ty, 0x10_0000), FX.explosion)
                battle.play_sound(SFX.blast)
                battle.shake_camera(2, 10)
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type PoltCtrlState = { count: number }

local POLTRGST_KIND = new.kind {
    id = "mega/poltrgst-controller",
    pool = "effect",
    state = { count = "u8" },
    update = dimming_chips.phases {
        name = "Poltrgst",
        effect = function(me: Object)
            local s = me.state :: PoltCtrlState
            if me.phase_init == 0 then
                local opp_side = bit32.bxor(me.alliance, 1)
                local enemy_actors = battle.alive_actors(opp_side)
                local enemy_panels = collect_enemy_panels(me.alliance, false)
                local count = 0
                -- ROM 0x080AFFEC: collect ALL obstacles on BOTH sides!
                for _, obj in field.all_objects() do
                    if obj.active and not obj:status("dead") and obj.action ~= 2 then
                        count += 1
                        local tpx, tpy: number, number
                        if #enemy_actors > 0 then
                            local pick = enemy_actors[(battle.rng_positive() % #enemy_actors) + 1]
                            tpx, tpy = pick.panel_x, pick.panel_y
                        elseif #enemy_panels > 0 then
                            local packed = enemy_panels[(battle.rng_positive() % #enemy_panels) + 1]
                            tpx, tpy = bit32.band(packed, 7), bit32.rshift(packed, 4)
                        else
                            tpx, tpy = if me.alliance == 0 then 5 else 2, 2
                        end
                        local proj = battle.spawn(POLT_THROW_KIND)
                        if proj then
                            proj.panel_x, proj.panel_y = obj.panel_x, obj.panel_y
                            proj.alliance, proj.flip = me.alliance, me.flip
                            proj.run_while_dimmed = true
                            local ps = proj.state :: PoltProjState
                            ps.tpx, ps.tpy = tpx, tpy
                        end
                        obj.hp = 0
                        obj:set_lifecycle("destroy")
                    end
                end
                s.count = count
                me.timer = 0
                me.phase_init = 4
            end
            me.timer += 1
            if me.timer >= (if s.count > 0 then 56 else 24) then
                dimming_chips.done(me)
            end
        end,
    },
}

-- =============================================================================
-- 7. Jealousy (0x0D6): ROM 0x080FAEEC — hits enemy once per chip in opponent's hand
--    using `collision.chip_destroy_break` (destroys opponent's chips in hand!),
--    `hit_mod=3` on every hit, and waits 30t (`0x1E`) after last hit before undimming!
-- =============================================================================
type JealousyState = { left: number, bonus: number }

local JEALOUSY_KIND = new.kind {
    id = "mega/jealousy-controller",
    pool = "effect",
    state = { left = "u8", bonus = "u16" },
    update = dimming_chips.phases {
        name = "Jealousy",
        effect = function(me: Object)
            local s = me.state :: JealousyState
            if me.phase == 0 then
                local opp = battle.player(bit32.bxor(me.alliance, 1))
                local n = if opp and not opp:status("dead") then chip_hand.left(opp.alliance) else 0
                s.left = n
                if n > 0 then
                    me.timer = 1
                    me.phase = 4
                else
                    me.phase = 8
                end
                me.phase_init = 0
            elseif me.phase == 4 then
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t > 0 then
                    return
                end
                me.timer = 10
                local word = dimming_chips.damage_plus(me, s.bonus)
                local opp_side = bit32.bxor(me.alliance, 1)
                local hit_any = false
                for _, opp in battle.alive_actors(opp_side) do
                    if not opp:status("dead") and field.valid(opp.panel_x, opp.panel_y) then
                        dim_hitbox(me, {
                            panel_x = opp.panel_x,
                            panel_y = opp.panel_y,
                            element = 0,
                            z = 0,
                            region = regions.single,
                            hit_effect = sparks.heavy,
                            target = collision.hits_navis,
                            self_type = collision.chip_destroy_break,
                            damage = bit32.band(word, 0xFFFF),
                            stamina = bit32.rshift(word, 16),
                            hit_mod = 3,
                        })
                        hit_any = true
                    end
                end
                s.left -= 1
                if not hit_any or s.left == 0 then
                    me.phase, me.phase_init = 8, 0
                end
            else
                if me.phase_init == 0 then
                    me.timer = 30 -- ROM 0x1E (NOT 90t!)
                    me.phase_init = 4
                end
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t <= 0 then
                    dimming_chips.done(me)
                end
            end
        end,
    },
}

-- =============================================================================
-- 8 & 9. StandOut (0x0D7, 220) / Salamndr (0x111, 300): Non-dimming Heat Style Mega!
--    Wraps MegaMan in 75t self fire pillar (`10-22`, 60t invincibility), and at tick 15
--    checks 3 directions (0,-1), (0,+1), (+facing,0) for a HOLE panel, launching traveling
--    `0c-38` flames along each direction that contains a hole!
-- =============================================================================
type StandFlameState = { dx: number, dy: number, tick: number }

local STANDOUT_FLAME_KIND = new.kind {
    id = "mega/standout-flame",
    pool = "attack",
    state = { dx = "i8", dy = "i8", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.fireball)
            sp.shadow = "hidden"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            ;(me.state :: StandFlameState).tick = 0
            battle.play_sound(SFX.fire_damage)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: StandFlameState
            if s.tick == 0 then
                battle.hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 1, -- fire
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.fire,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
            end
            s.tick += 1
            if s.tick >= 12 then
                s.tick = 0
                local nx, ny = me.panel_x + s.dx, me.panel_y + s.dy
                if not field.valid(nx, ny) then
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x, me.panel_y = nx, ny
                me:set_coordinates_from_panel()
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local STANDOUT_PILLAR_FX = new.effect { sprite = SPR.fire_pillar, anim = 0, palette = 0, steps = 25 }

local function direction_has_hole(sx: number, sy: number, dx: number, dy: number): boolean
    local x, y = sx + dx, sy + dy
    while field.valid(x, y) do
        if not field.solid(x, y) then
            return true
        end
        x += dx
        y += dy
    end
    return false
end

local function make_fire_pillar_action(id: string): Action
    return new.action {
        id = id,
        state = { timer = "u16", step = "u8" },
        update = function(me: Object, s: MegaActState)
            if me.step_init == 0 then
                me:set_animation(anims.idle(me))
                me:set_status("using_action", true)
                me:set_status_timer("flash", 60)
                battle.effect(me.pos, STANDOUT_PILLAR_FX)
                battle.play_sound(SFX.fire_damage)
                s.timer = 0
                s.step = 0
                me.step_init = 4
            end
            local dmg = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            if s.timer % 25 == 0 and s.timer < 75 then
                battle.effect(me.pos, STANDOUT_PILLAR_FX)
                battle.hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 1,
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.fire,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = bit32.band(dmg, 0xFFFF),
                    stamina = bit32.rshift(dmg, 16),
                    hit_mod = 3,
                })
            end
            if s.timer == 15 then
                -- ROM 0x080B44AC: check 3 directions (0,-1), (0,+1), (+facing,0) for a hole!
                local dirs = { { 0, -1 }, { 0, 1 }, { me.facing, 0 } }
                for _, d in dirs do
                    if direction_has_hole(me.panel_x, me.panel_y, d[1], d[2]) then
                        local nx, ny = me.panel_x + d[1], me.panel_y + d[2]
                        if field.valid(nx, ny) then
                            local f = battle.spawn(STANDOUT_FLAME_KIND)
                            if f then
                                f.panel_x, f.panel_y = nx, ny
                                f.alliance, f.flip = me.alliance, me.flip
                                f.element = 1
                                f:set_damage_word(dmg)
                                local fs = f.state :: StandFlameState
                                fs.dx, fs.dy = d[1], d[2]
                            end
                        end
                    end
                end
            end
            s.timer += 1
            if s.timer >= 75 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 10 & 11. WatrLine (0x0D8, 180) / Fountain (0x112, 240): Non-dimming Aqua Style Mega!
--    Requires empty HOLE at (x+facing, y) (else 10-dmg fizzle + SFX 0x90!).
--    If hole: geyser (`10-23`, SFX 0xB2) -> forward-only wave (`0c-16`, SFX 0xAE, 12t/panel),
--    CRACKING every solid panel it traverses!
-- =============================================================================
type WatrWaveState = { tick: number }

local WATRLINE_WAVE_KIND = new.kind {
    id = "mega/watrline-wave",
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
            sp:load(SPR.bubble_splash)
            sp.shadow = "hidden"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            ;(me.state :: WatrWaveState).tick = 0
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: WatrWaveState
            if s.tick == 0 then
                battle.hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 2, -- aqua
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.aqua,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.effect(me.pos, FX.bubble_splash)
                battle.play_sound(SFX.water_step)
                if field.solid(me.panel_x, me.panel_y) then
                    field.crack(me.panel_x, me.panel_y)
                end
            end
            s.tick += 1
            if s.tick >= 12 then
                s.tick = 0
                local nx = me.panel_x + me.facing
                if not field.valid(nx, me.panel_y) then
                    me:set_lifecycle("destroy")
                    return
                end
                me.panel_x = nx
                me:set_coordinates_from_panel()
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local function make_aqua_jet_action(id: string): Action
    return new.action {
        id = id,
        state = { timer = "u16", step = "u8" },
        update = function(me: Object, s: MegaActState)
            if me.step_init == 0 then
                me:set_animation(anims.idle(me))
                me:set_status("using_action", true)
                s.timer = 0
                s.step = 0
                me.step_init = 4
            end
            if s.timer == 6 then
                local fx, fy = me.panel_x + me.facing, me.panel_y
                local dmg = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                if is_empty_hole(fx, fy) then
                    local cx, cy = field.center(fx, fy)
                    battle.effect(Vec3.new(cx, cy, 0), FX.geyser)
                    battle.play_sound(SFX.geyser)
                    local wx = fx + me.facing
                    if field.valid(wx, fy) then
                        local w = battle.spawn(WATRLINE_WAVE_KIND)
                        if w then
                            w.panel_x, w.panel_y = wx, fy
                            w.alliance, w.flip = me.alliance, me.flip
                            w.element = 2
                            w:set_damage_word(dmg)
                        end
                    end
                elseif field.valid(fx, fy) then
                    -- ROM 0x080B4562: 10-dmg fizzle + SFX 0x90 if front panel is not an empty hole!
                    battle.hitbox(me, {
                        panel_x = fx,
                        panel_y = fy,
                        element = 2,
                        z = 0x10_0000,
                        region = regions.single,
                        hit_effect = sparks.aqua,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = 10,
                        stamina = 0,
                        hit_mod = 1,
                    })
                    local cx, cy = field.center(fx, fy)
                    battle.effect(Vec3.new(cx, cy, 0x10_0000), FX.puff)
                    battle.play_sound(SFX.watrline_fizzle)
                else
                    battle.play_sound(SFX.watrline_fizzle)
                end
            end
            s.timer += 1
            if s.timer >= 24 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 12 & 13. Ligtning (0x0D9, 160) / Bolt (0x113, 210): Non-dimming Elec Style Mega!
--    Flashes screen (SFX 0xC5), sweeps columns 1..6 every 4t targeting FIELD OBSTACLES,
--    and strikes the 8 surrounding panels (`regions.ring`) around each obstacle with
--    Elec lightning (`14-0e`, SFX `0xBB`, `hit_mod=3`)!
-- =============================================================================
local function make_elec_bolt_action(id: string): Action
    return new.action {
        id = id,
        state = { timer = "u16", step = "u8" },
        update = function(me: Object, s: MegaActState)
            if me.step_init == 0 then
                me:set_animation(anims.idle(me))
                me:set_status("using_action", true)
                battle.palette_flash(1, 10, true, true)
                battle.play_sound(SFX.flash)
                s.timer = 0
                s.step = 0
                me.step_init = 4
            end
            if s.timer % 4 == 2 and s.step < 6 then
                s.step += 1
                local col = if me.alliance == 0 then s.step else (7 - s.step)
                local dmg = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                local struck = false
                for _, obj in field.all_objects() do
                    if obj.active and not obj:status("dead") and obj.action ~= 2 and obj.panel_x == col then
                        struck = true
                        battle.hitbox(me, {
                            panel_x = obj.panel_x,
                            panel_y = obj.panel_y,
                            element = 3, -- elec
                            z = 0x10_0000,
                            region = regions.ring,
                            hit_effect = sparks.elec,
                            target = collision.hits_navis,
                            self_type = collision.piercing,
                            damage = bit32.band(dmg, 0xFFFF),
                            stamina = bit32.rshift(dmg, 16),
                            hit_mod = 3,
                        })
                        battle.region_effects(obj.panel_x, obj.panel_y, regions.ring, me.alliance, FX.lightning, 0x10_0000)
                    end
                end
                if struck then
                    battle.play_sound(SFX.lightning)
                    battle.shake_camera(2, 10)
                end
            end
            s.timer += 1
            if s.timer >= 28 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 14 & 15. GaiaSwrd (0x0DA, Wide) / GaiaBlad (0x114, Long 2x1): Wood Style Mega!
--    Absorbs ALL subsequent non-PA chips in hand (skipping CustSwrd/Muramasa/Virus chips),
--    uses `sword` blade (`0c-00`), `sword-slash` (`0c-0c` anim 0/1 pal 8), SFX `0x75`!
-- =============================================================================
local GAIA_SKIP: { [string]: boolean } = {
    custswrd = true,
    muramasa = true,
    mettaur = true,
    bunny = true,
    spikey = true,
    swordy = true,
    jelly = true,
    mushy = true,
    momogra = true,
    killreye = true,
    scuttlst = true,
}

type GaiaState = { timer: number, total_dmg: number }

local function make_gaia_action(id: string, region: Region, slash_fx: Effect): Action
    return new.action {
        id = id,
        state = { timer = "u16", total_dmg = "u16" },
        update = function(me: Object, s: GaiaState)
            if me.step_init == 0 then
                me.anim = anims.SWORD_SWING
                me:open_counter_window()
                me:set_status("using_action", true)
                attachment.attach(me, swords.blade, "related", 0)
                local base = me.attack_damage + me.extra
                local absorbed = 0
                local side = me.alliance
                for _ = 1, 5 do
                    local cur = battle.hand_cursor(side)
                    local c = chip_hand.chip(side, cur)
                    if c == nil then
                        break
                    end
                    -- ROM 0x0800F894: keep PAs (`class == "program_advance"`), consume all non-PA chips!
                    if c.class == "program_advance" then
                        break
                    end
                    local cid = c.id or ""
                    local d = (battle.hand_entry(side, cur, "damage") :: number) or 0
                    local ab = (battle.hand_entry(side, cur, "attack_bonus") :: number) or 0
                    local cb = (battle.hand_entry(side, cur, "charge_bonus") :: number) or 0
                    if chip_hand.damages(side, cur) and not GAIA_SKIP[cid] and d < 9999 then
                        absorbed += d + ab + cb
                    end
                    battle.advance_hand(side)
                end
                if absorbed > 0 then
                    battle.play_sound(SFX.bonus)
                end
                s.total_dmg = math.clamp(base + absorbed, 0, 9999)
                s.timer = 0
                battle.play_sound(swords.swing) -- ROM SFX 0x75
                me.step_init = 4
            end
            if s.timer == 6 then
                local tx = me.panel_x + me.facing
                if field.valid(tx, me.panel_y) then
                    battle.hitbox(me, {
                        panel_x = tx,
                        panel_y = me.panel_y,
                        element = 4, -- wood
                        z = 0x10_0000,
                        region = region,
                        hit_effect = sparks.wood,
                        target = collision.hits_navis,
                        self_type = collision.slash,
                        damage = s.total_dmg,
                        stamina = me.hit_param,
                        hit_mod = 3,
                    })
                    local cx, cy = field.center(tx, me.panel_y)
                    battle.effect(Vec3.new(cx, cy, 0x10_0000), slash_fx, me.alliance)
                end
            end
            s.timer += 1
            if s.timer >= 20 then
                me.related1 = nil
                me:exit_attack()
            end
        end,
    }
end

local chips: { [string]: Chip } = {
    guardian = {
        codes = { "O" },
        element = "null",
        family = "summon",
        class = "mega",
        rarity = 4,
        mb = 82,
        damage = 200,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "library" },
        dimming = GUARDIAN_CTRL.hook,
    },
    zeushamr = {
        action = ZEUSHAMR_ACTION,
        codes = { "Z" },
        element = "null",
        family = "break",
        class = "mega",
        rarity = 4,
        mb = 90,
        damage = 250,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage", "library" },
    },
    godstone = {
        codes = { "S" },
        element = "null",
        family = "summon",
        class = "mega",
        rarity = 3,
        mb = 66,
        damage = 150,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "library" },
        dimming = hole_summon_hook(false),
    },
    oldwood = {
        codes = { "W" },
        element = "wood",
        family = "wood",
        class = "mega",
        rarity = 3,
        mb = 72,
        damage = 100,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "library" },
        dimming = hole_summon_hook(true),
    },
    meteors = {
        codes = { "R" },
        element = "fire",
        family = "fire",
        class = "mega",
        rarity = 3,
        mb = 86,
        damage = 40,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "library" },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dimming_chips.spawn(METEORS_KIND, user, spec, true)
        end,
    },
    poltrgst = {
        codes = { "G" },
        element = "null",
        family = "null",
        class = "mega",
        rarity = 4,
        mb = 58,
        damage = 150,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "library" },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dimming_chips.spawn(POLTRGST_KIND, user, spec, true)
        end,
    },
    jealousy = {
        codes = { "J" },
        element = "null",
        family = "null",
        class = "mega",
        rarity = 2,
        mb = 64,
        damage = 100,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "library" },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            local o = dimming_chips.spawn(JEALOUSY_KIND, user, spec, true)
            if o then
                (o.state :: JealousyState).bonus = spec.bonus
            end
            return o
        end,
    },
    standout = {
        action = make_fire_pillar_action("standout/action"),
        codes = { "P", "*" },
        element = "fire",
        family = "fire",
        class = "mega",
        rarity = 2,
        mb = 22,
        damage = 220,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage", "library" },
    },
    salamndr = {
        action = make_fire_pillar_action("salamndr/action"),
        codes = { "S", "*" },
        element = "fire",
        family = "fire",
        class = "mega",
        rarity = 3,
        mb = 50,
        damage = 300,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage", "library" },
    },
    watrline = {
        action = make_aqua_jet_action("watrline/action"),
        codes = { "C", "*" },
        element = "aqua",
        family = "aqua",
        class = "mega",
        rarity = 2,
        mb = 18,
        damage = 180,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage", "library" },
    },
    fountain = {
        action = make_aqua_jet_action("fountain/action"),
        codes = { "D", "*" },
        element = "aqua",
        family = "aqua",
        class = "mega",
        rarity = 2,
        mb = 48,
        damage = 240,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage", "library" },
    },
    ligtning = {
        action = make_elec_bolt_action("ligtning/action"),
        codes = { "L", "*" },
        element = "elec",
        family = "elec",
        class = "mega",
        rarity = 2,
        mb = 30,
        damage = 160,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage", "library" },
    },
    bolt = {
        action = make_elec_bolt_action("bolt/action"),
        codes = { "T", "*" },
        element = "elec",
        family = "elec",
        class = "mega",
        rarity = 2,
        mb = 52,
        damage = 210,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage", "library" },
    },
    gaiaswrd = {
        action = make_gaia_action("gaiaswrd/action", regions.wide, FX.gaia_wide),
        codes = { "G", "*" },
        element = "wood",
        family = "sword",
        class = "mega",
        rarity = 2,
        mb = 28,
        damage = 100,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage", "library" },
    },
    gaiablad = {
        action = make_gaia_action("gaiablad/action", regions.long, FX.gaia_long),
        codes = { "G", "*" },
        element = "wood",
        family = "sword",
        class = "mega",
        rarity = 3,
        mb = 55,
        damage = 100,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage", "library" },
    },
}

return chips
