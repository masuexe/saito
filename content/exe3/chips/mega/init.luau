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
local guardian_obj = require("../objects/guardian")
local hitbox = require("../lib/hitbox")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local swords = require("../lib/swords")

local SOLID_PANEL, OCCUPIED_PANEL = 0x10, 0x0F880080
local TARGETABLE_PANEL_MASK = 0x3F800000
local SIDE_OCCUPANT: { [number]: number } = { [0] = 0x0040_0000, [1] = 0x0020_0000 }
local ENEMY_OCCUPANT: { [number]: number } = { [0] = 0x0020_0000, [1] = 0x0040_0000 }
local SIDE_SOLID_REGION: { [number]: Region } = {
    [0] = new.region { field = { require = 0x0000_0010, forbid = 0x0000_0020 } },
    [1] = new.region { field = { require = 0x0000_0030, forbid = 0x0000_0000 } },
}

local SPR = {
    guardian = asset.sprite("guardian-obj"), -- 10-1f
    seed = asset.sprite("grab-shot"), -- 0c-0e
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
    lightning = asset.sprite("lightning"), -- 14-0e
    sword_slash = asset.sprite("sword-slash"), -- 0c-0c
    hit = asset.sprite("hit"), -- 14-06
    dust = asset.sprite("dust"), -- 14-0a
    burst = asset.sprite("burst"), -- 14-0b
    hammer_arm = attachment.look { sprite = asset.sprite("hammer"), palette = 1 },
}

local POLT_KIND_SPRITES: { [string]: SpriteAsset } = {
    ["rockcube/rock"] = asset.sprite("rockcube-obj"),
    ["rockcube/metal"] = asset.sprite("rockcube-obj"),
    ["rockcube/ice"] = asset.sprite("rockcube-obj"),
    ["boulder"] = asset.sprite("boulder"),
    ["mega/guardian-statue"] = SPR.guardian,
    ["poison/anubis-statue"] = asset.sprite("guardian"),
    ["utility/instrument-obstacle"] = asset.sprite("instrument"),
    ["utility/totem"] = asset.sprite("totem-obj"),
    ["utility/needler-turret"] = asset.sprite("needler"),
    ["utility/shake-mole"] = asset.sprite("shake-mole"),
    ["utility/team-ally"] = asset.sprite("team-ally"),
    ["utility/fireratn-obstacle"] = asset.sprite("ratton-obj"),
    ["utility/rockarm-object"] = asset.sprite("rockarm-obj"),
    ["utility/meteor-rock"] = asset.sprite("meteor-rock"),
    ["wind/fan-object"] = asset.sprite("wind-fan"),
    ["elec/sensor-turret"] = asset.sprite("sensor"),
    ["elec/plasma-ball"] = asset.sprite("plasma"),
    ["trap/timebomb"] = asset.sprite("fan"),
    ["trap/blkbomb"] = asset.sprite("black-bomb"),
    ["trap/prism"] = asset.sprite("ice"),
    ["trap/rook-obstacle"] = asset.sprite("chess"),
    ["trap/pawn"] = asset.sprite("chess"),
    ["trap/knight"] = asset.sprite("chess"),
    ["pa/timebom-plus-bomb"] = asset.sprite("fan-alt"),
    ["navis/bowlman-pin"] = asset.sprite("bowlman"),
}

local FX = {
    lightning = new.effect { sprite = SPR.lightning, anim = 0, palette = 0, steps = 8 },
    explosion = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 18 },
    puff = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 12 },
    boulder_dust = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 },
    seed_fizzle = new.effect { sprite = SPR.hit, anim = 0, palette = 0, steps = 10 },
    meteor_burst = new.effect { sprite = SPR.burst, anim = 0, palette = 0, steps = 19 },
    blank_puff = new.effect { sprite = asset.sprite("small-puff"), anim = 0, palette = 0, steps = 10 },
    gaia_wide = new.effect { sprite = SPR.sword_slash, anim = 0, palette = 8, steps = 15 },
    gaia_long = new.effect { sprite = SPR.sword_slash, anim = 1, palette = 8, steps = 15 },
}

local SFX = {
    appear = asset.sound("appear"), -- 0x92
    fade = asset.sound("fade"), -- 0x93
    drop = asset.sound("grab-shot-fall"), -- 0x78
    blast = asset.sound("hit-bomb"), -- 0x76
    crack_shot = asset.sound("crack-shot"), -- 0x7E
    mist_strike = asset.sound("mist-strike"), -- 0x7F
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
    arrive = asset.sound("arrive"), -- 0xB6
    obstacle_throw = asset.sound("obstacle-throw"), -- 0x134
}

local function dim_hitbox(owner: Object, spec: HitboxSpec)
    hitbox.dim(owner, spec)
end

local function is_empty_hole(px: number, py: number): boolean
    if not field.valid(px, py) then
        return false
    end
    local p = field.panel(px, py)
    -- ROM 0x080E001C: `require = 0, forbid = 0x3E000010` (bodies + obstacles), so BOTH `"missing"` and `"broken"` holes qualify!
    if p == nil or field.solid(px, py) then
        return false
    end
    return field.check(px, py, 0, 0x3F880080)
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

-- ROM PlayerAction[0x15] (`0x080B226E`): Style-element mismatch misfire (10t blank puff + SFX 0xB6, lockout = 0).
local function start_style_misfire(me: Object)
    me:set_animation(anims.buster_blank(me))
    me:set_status("using_action", true)
    local cx, cy = field.center(me.panel_x, me.panel_y)
    battle.effect(Vec3.new(int.i32(cx + me.facing * 0x04_0000), cy, 0x30_0000), FX.blank_puff)
    battle.play_sound(SFX.arrive)
    me.attack_lockout = 0
end

-- =============================================================================
-- 1. Guardian (0x0CB): Dim `0x080F9428`, AttackObj[0x31] `0x080DBEFC`
--    Statue kind lives in `content/exe3/objects/guardian/init.luau` (shared with Heavy stages).
-- =============================================================================
local GUARDIAN_STATUE_KIND = guardian_obj.kind

type GuardianCtrlState = { bonus: number }

local GUARDIAN_CTRL_KIND = new.kind {
    id = "mega/guardian-controller",
    pool = "effect",
    state = { bonus = "u16" },
    update = dimming_chips.phases {
        name = "Guardian's controller",
        effect = function(me: Object)
            if me.phase_init == 0 then
                -- ROM `0x080F94AC`: plays SFX `0x92` (`appear`) and spawns `10-1f` at `(x+facing, y)`
                -- whenever in-bounds (statue itself crumbles on tick 3 if hole/occupied!).
                battle.play_sound(SFX.appear)
                local x, y = me.panel_x + me.facing, me.panel_y
                if field.valid(x, y) then
                    local o = battle.spawn(GUARDIAN_STATUE_KIND)
                    if o then
                        o.panel_x, o.panel_y = x, y
                        o.future_panel_x, o.future_panel_y = x, y
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = 0
                        o:set_damage_word(me.damage)
                        o.run_while_dimmed = true
                        obstacle.register(o, me.alliance, 1)
                    end
                end
                me.timer = 30 -- ROM 0x1E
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

local function guardian_hook(user: Object, spec: DimmingChipSpec): Object?
    local o = dimming_chips.spawn(GUARDIAN_CTRL_KIND, user, spec)
    if o then
        (o.state :: GuardianCtrlState).bonus = spec.bonus
    end
    return o
end

-- =============================================================================
-- 2. ZeusHamr (0x0D0): Non-dimming hammer slam (Fam 47 `0x080B3B0E`, AttackObj[0x4D] `0x080DFA14`).
--    Player anim `0x24` (`HAMMER`, 32t, `[0x01]` trigger at tick 16) -> `0x25` (`PANLOUT_END`, 5t)
--    with hammer `0c-13` pal 1 switching `anim 0` -> `anim 1`, exiting at tick 37 (`lockout = 0`).
--    If `(x+facing, y)` is SOLID: spawns `AttackObj[0x4D]` hitting own-side solid panels on tick 1
--    and opponent-side solid panels on tick 2 (`both_sides_break`, `hit_mod=3`, NO ground-crack FX!).
--    If HOLE: single-panel hit on `(x+facing, y)` (`SFX 0x7E` if occupied, else `SFX 0xCD`).
-- =============================================================================
type MegaActState = { timer: number, step: number, misfire: boolean }
type ZeusQuakeState = { phase: number }

local ZEUSHAMR_QUAKE_KIND = new.kind {
    id = "mega/zeushamr-quake",
    pool = "attack",
    state = { phase = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            -- Tick 1 (`0x080DFA34`): hit user's own side solid panels (`0x87` / `0x88`).
            hitbox.spawn(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = 0,
                z = 0,
                region = SIDE_SOLID_REGION[me.alliance],
                hit_effect = nil,
                target = collision.hits_both_sides,
                self_type = collision.both_sides_break,
                damage = me.damage,
                stamina = me.stamina,
                hit_mod = 3,
            })
            ;(me.state :: ZeusQuakeState).phase = 1
            me:set_lifecycle("update")
        elseif l == "update" then
            if not battle.over() then
                -- Tick 2 (`0x080DFA64`): hit opponent's side solid panels (`0x88` / `0x87`).
                local opp_side = bit32.bxor(me.alliance, 1)
                hitbox.spawn(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0,
                    region = SIDE_SOLID_REGION[opp_side],
                    hit_effect = nil,
                    target = collision.hits_both_sides,
                    self_type = collision.both_sides_break,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
            end
            me:set_lifecycle("destroy")
        else
            me:destroy()
        end
    end,
}

local ZEUSHAMR_ACTION = new.action {
    id = "mega/zeushamr-action",
    state = { timer = "u16", step = "u8", misfire = "bool" },
    update = function(me: Object, s: MegaActState)
        if me.step_init == 0 then
            me:set_animation(anims.HAMMER)
            me:open_counter_window()
            attachment.attach(me, SPR.hammer_arm, "related", 0, true)
            me:set_status("using_action", true)
            s.timer = 0
            me.step_init = 4
        end
        if s.timer == 16 then
            local fx, fy = me.panel_x + me.facing, me.panel_y
            local dmg = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            if field.valid(fx, fy) and field.solid(fx, fy) then
                field.highlight(fx, fy)
                local q = battle.spawn(ZEUSHAMR_QUAKE_KIND)
                if q then
                    q.panel_x, q.panel_y = me.panel_x, me.panel_y
                    q.alliance, q.flip = me.alliance, me.flip
                    q.element = 0
                    q:set_damage_word(dmg)
                end
                battle.play_sound(SFX.crack_shot)
                battle.shake_camera(2, 60)
            elseif field.valid(fx, fy) then
                battle.hitbox(me, {
                    panel_x = fx,
                    panel_y = fy,
                    element = 0,
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.heavy,
                    target = collision.hits_navis,
                    self_type = collision.attack,
                    damage = bit32.band(dmg, 0xFFFF),
                    stamina = bit32.rshift(dmg, 16),
                    hit_mod = 3,
                })
                local occupied = bit32.btest(field.flags(fx, fy), TARGETABLE_PANEL_MASK)
                battle.play_sound(if occupied then SFX.crack_shot else SFX.hammer_empty)
            else
                battle.play_sound(SFX.hammer_empty)
            end
        elseif s.timer == 32 then
            me:set_animation(anims.PANLOUT_END)
            local arm = me.related1
            if arm and arm.active then
                arm:set_animation(1)
            end
        end
        s.timer += 1
        if s.timer >= 37 then
            me.related1 = nil
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- 3 & 4. GodStone (0x0D1, `0x080FAC2C` -> `Actor[0x29]` `0x080C10C8`) &
--        OldWood  (0x0D2, `0x080FAD8C` -> `Actor[0x2A]` `0x080C12B4`)
--    ENTIRE sequence runs WHILE DIMMED:
--      1. Warp player out -> wait 30t -> drop `0c-0e` seed (`z=256`, `-8 px/t` = 32t, SFX `0x78`).
--      2. At `z=0`, require strict unoccupied HOLE at `(x+facing, y)` (else puff + SFX `0x112`).
--      3. Summon emerges over 32t, waits 40t, runs full attack while dimmed, waits 120t, sinks 32t.
--      4. Wait 30t -> warp player back in -> wait 30t -> undim!
-- =============================================================================
type PebbleState = { vx: number, vz: number, blinking: boolean, timer: number }

local GODSTONE_PEBBLE_KIND = new.kind {
    id = "mega/godstone-pebble",
    pool = "effect",
    state = { vx = "i32", vz = "i32", blinking = "bool", timer = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.dust)
            sp.shadow = "ground"
            me.anim, me.anim_loaded = 0, 0xFF
            local s = me.state :: PebbleState
            s.blinking = false
            s.timer = 0
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: PebbleState
            if s.blinking then
                if s.timer == 0 then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                s.timer -= 1
                me.visible = bit32.band(s.timer, 2) ~= 0
                me:update_sprite_while_dimmed()
                return
            end
            local nx = int.i32(me.pos.x + s.vx)
            local nz = int.i32(me.pos.z + s.vz)
            s.vz = int.i32(s.vz - 0x00_3000)
            if nz <= 0 then
                me.pos = Vec3.new(nx, me.pos.y, 0)
                s.blinking = true
                s.timer = 6
                me:update_sprite_while_dimmed()
                return
            end
            me.pos = Vec3.new(nx, me.pos.y, nz)
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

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
            me.pos = Vec3.new(cx, cy, 0x100_0000) -- z = 256 (`0x080E02F4`)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local p = me.pos
            local nz = math.max(0, int.i32(p.z - 0x08_0000)) -- `-8 px/t` = 32t fall (`0x080E034E`)
            me.pos = Vec3.new(p.x, p.y, nz)
            if nz == 0 then
                dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = nil,
                    target = collision.hits_navis,
                    self_type = collision.breaking,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                if not is_empty_hole(me.panel_x, me.panel_y) then
                    battle.effect(Vec3.new(p.x, p.y, 0x10_0000), FX.boulder_dust)
                    for _, vx in { -0x00_8000, 0x00_8000 } do
                        local peb = battle.spawn(GODSTONE_PEBBLE_KIND, Vec3.new(p.x, p.y, 0x01_0000))
                        if peb then
                            peb.alliance = me.alliance
                            peb.run_while_dimmed = true
                            local ps = peb.state :: PebbleState
                            ps.vx = vx
                            ps.vz = if vx < 0 then 0x02_8000 else 0x03_0000
                        end
                    end
                    battle.play_sound(SFX.boulder_land)
                end
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type HandState = { tick: number, slam_left: number }

local GODSTONE_HAND_KIND = new.kind {
    id = "mega/godstone-hand",
    pool = "attack",
    state = { tick = "u16", slam_left = "u8" },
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
            sp.shadow = "ground" -- ROM `0x080E00B8`: ground shadow, NO hflip (`0c-2c` is symmetric)
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0)
            sp.alpha = 0
            local s = me.state :: HandState
            s.tick = 0
            s.slam_left = 0
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: HandState
            s.tick += 1
            if s.tick <= 32 then
                me.sprite.alpha = if s.tick >= 32 then nil else (s.tick // 2)
            elseif s.tick > 408 then
                local sink = s.tick - 408
                if sink >= 32 then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.sprite.alpha = (32 - sink) // 2
            else
                me.sprite.alpha = nil
            end
            if s.slam_left > 0 then
                s.slam_left -= 1
                if s.slam_left == 0 then
                    me:set_animation(0)
                end
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type GodStoneState = { slams: number, tick: number, hand_up: Object?, hand_dn: Object? }

local GODSTONE_KIND = new.kind {
    id = "mega/godstone-statue",
    pool = "actor",
    state = { slams = "u8", tick = "u16", hand_up = "object", hand_dn = "object" },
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
            sp.shadow = "ground" -- ROM `0x080C10FA`
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0)
            sp.alpha = 0
            local s = me.state :: GodStoneState
            s.slams = 0
            s.tick = 0
            if field.valid(me.panel_x, me.panel_y - 1) then
                local h = battle.spawn(GODSTONE_HAND_KIND)
                if h then
                    h.panel_x, h.panel_y = me.panel_x, me.panel_y - 1
                    h.alliance, h.flip = me.alliance, me.flip
                    h.run_while_dimmed = true
                    s.hand_up = h
                end
            end
            if field.valid(me.panel_x, me.panel_y + 1) then
                local h = battle.spawn(GODSTONE_HAND_KIND)
                if h then
                    h.panel_x, h.panel_y = me.panel_x, me.panel_y + 1
                    h.alliance, h.flip = me.alliance, me.flip
                    h.run_while_dimmed = true
                    s.hand_dn = h
                end
            end
            battle.play_sound(SFX.appear)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: GodStoneState
            s.tick += 1
            if s.tick <= 32 then
                me.sprite.alpha = if s.tick >= 32 then nil else (s.tick // 2)
            elseif s.tick > 408 then
                local sink = s.tick - 408
                if sink >= 32 then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.sprite.alpha = (32 - sink) // 2
            else
                me.sprite.alpha = nil
            end

            -- ROM `0x080C11B8` + `0x080E0154`: 32t emerge + 40t wait -> 3 hand slams spaced 90t apart
            -- (`anim 1` starts at 73, 163, 253; boulder drop fires at end of `anim 1` +35t at 108, 198, 288).
            if s.tick == 73 or s.tick == 163 or s.tick == 253 then
                for _, h in { s.hand_up, s.hand_dn } do
                    if h and h.active then
                        h:set_animation(1)
                        ;(h.state :: HandState).slam_left = 35
                    end
                end
            elseif s.slams < 3 and (s.tick == 108 or s.tick == 198 or s.tick == 288) then
                s.slams += 1
                -- ROM `0x080E0176`: only drops boulders if `(hx, hy-1)` OR `(hx, hy+1)` is a solid panel!
                local up_solid = field.valid(me.panel_x, me.panel_y - 1) and field.solid(me.panel_x, me.panel_y - 1)
                local dn_solid = field.valid(me.panel_x, me.panel_y + 1) and field.solid(me.panel_x, me.panel_y + 1)
                if up_solid or dn_solid then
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
                            b.run_while_dimmed = true
                            b:set_damage_word(dmg_word)
                        end
                    end
                else
                    battle.play_sound(SFX.mist_strike) -- ROM `0x080E01B2`: SFX `0x7F`, 0 boulders!
                end
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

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
            -- ROM `0x080E0454` (row 4): `0c-31` (`shadow="with_sprite"`, NO flip), hidden during 8t panel highlight!
            me.visible = false
            local sp = me.sprite
            sp:load(SPR.oldwood_spike)
            sp.shadow = "with_sprite"
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.element = 4
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 1)
            me.collision.hits_while_dimmed = true
            me.collision:set_hit_effect(sparks.wood)
            me.collision:set_region(nil)
            me.collision:present()
            ;(me.state :: SpikeState).tick = 0
            field.highlight(me.panel_x, me.panel_y)
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local s = me.state :: SpikeState
            s.tick += 1
            if s.tick < 8 then
                field.highlight(me.panel_x, me.panel_y)
            elseif s.tick == 8 then
                me.visible = true
                me:set_animation(0) -- 11t erupt (`1+1+3+4+2`)
                battle.play_sound(SFX.oldwood_spike)
            elseif s.tick == 19 then
                me:set_animation(1) -- 8t active loop
                c:set_region(regions.single)
                field.highlight(me.panel_x, me.panel_y)
            elseif s.tick > 19 and s.tick < 27 then
                field.highlight(me.panel_x, me.panel_y)
            elseif s.tick == 27 then
                c:set_region(nil)
                me:set_animation(2) -- 10t retract
            elseif s.tick >= 37 then
                me.visible = false
                me:set_lifecycle("destroy")
                return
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

type OldWoodState = { count: number, idx: number, tick: number, done_tick: number, targets: { number } }

local OLDWOOD_KIND = new.kind {
    id = "mega/oldwood-statue",
    pool = "actor",
    state = { count = "u8", idx = "u8", tick = "u16", done_tick = "u16", targets = "u8[18]" },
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
            sp.shadow = "ground" -- ROM `0x080C12E8`
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0)
            sp.alpha = 0
            local s = me.state :: OldWoodState
            local list = collect_enemy_panels(me.alliance, true)
            shuffle_panels(list)
            local n = if me.damage > 0 then #list else 0
            s.count = n
            for i = 1, n do
                s.targets[i] = list[i]
            end
            s.idx = 0
            s.tick = 0
            -- 32t emerge + 40t wait + (n > 0 ? (n-1)*15 + 1 : 0) + 120t linger!
            local last_spawn = if n > 0 then (73 + (n - 1) * 15) else 72
            s.done_tick = last_spawn + 120
            battle.play_sound(SFX.appear)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: OldWoodState
            s.tick += 1
            if s.tick <= 32 then
                me.sprite.alpha = if s.tick >= 32 then nil else (s.tick // 2)
            elseif s.tick > s.done_tick then
                local sink = s.tick - s.done_tick
                if sink >= 32 then
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me.sprite.alpha = (32 - sink) // 2
            else
                me.sprite.alpha = nil
            end
            if s.tick >= 73 and (s.tick - 73) % 15 == 0 and s.idx < s.count then
                s.idx += 1
                local packed = s.targets[s.idx]
                local tx, ty = bit32.band(packed, 7), bit32.rshift(packed, 4)
                local spk = battle.spawn(OLDWOOD_SPIKE_KIND)
                if spk then
                    spk.panel_x, spk.panel_y = tx, ty
                    spk.alliance, spk.flip = me.alliance, me.flip
                    spk.element = 4
                    spk.run_while_dimmed = true
                    spk:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                end
            end
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type SeedState = { is_wood: boolean, parent: Object? }
type HoleCtrlState = { is_wood: boolean, bonus: number, child: Object? }

local HOLE_SEED_KIND = new.kind {
    id = "mega/hole-summon-seed",
    pool = "attack",
    state = { is_wood = "bool", parent = "object" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.seed) -- `0c-0e` (`0x080DFF78`)
            sp.shadow = "with_sprite"
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0x100_0000) -- z = 256 (`-8 px/t` = 32t)
            battle.play_sound(SFX.drop)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local p = me.pos
            local nz = math.max(0, int.i32(p.z - 0x08_0000))
            me.pos = Vec3.new(p.x, p.y, nz)
            if nz == 0 then
                local s = me.state :: SeedState
                if is_empty_hole(me.panel_x, me.panel_y) then
                    local o = battle.spawn(if s.is_wood then OLDWOOD_KIND else GODSTONE_KIND)
                    if o then
                        o.panel_x, o.panel_y = me.panel_x, me.panel_y
                        o.alliance, o.flip = me.alliance, me.flip
                        o.element = if s.is_wood then 4 else 0
                        o.run_while_dimmed = true
                        o:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                        local ctrl = s.parent
                        if ctrl and ctrl.active then
                            (ctrl.state :: HoleCtrlState).child = o
                        end
                    end
                else
                    -- ROM `0x080E003E`: `14-06` hit FX + SFX `0x112` (`guard`) if front panel isn't an empty hole!
                    battle.effect(Vec3.new(p.x, p.y, 0), FX.seed_fizzle)
                    battle.play_sound(SFX.guard)
                end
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

local HOLE_SUMMON_CTRL = new.kind {
    id = "mega/hole-summon-controller",
    pool = "effect",
    state = { is_wood = "bool", bonus = "u16", child = "object" },
    update = dimming_chips.phases {
        name = "HoleSummon",
        effect = function(me: Object)
            local s = me.state :: HoleCtrlState
            local user = me.related1 or battle.player(me.alliance)
            local ph = me.phase
            if ph == 0 then
                -- Phase 0 (`0x080FAC80`): warp user out, wait 30t!
                if user and user.active then
                    dimming.hide_user(user)
                    navi_chip.warp(user, true)
                end
                me.timer = 30
                me.phase = 4
            elseif ph == 4 then
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t > 0 then
                    return
                end
                -- Phase 4 (`0x080FACAC`): drop `0c-0e` seed 1 panel ahead!
                if user then
                    local hx, hy = user.panel_x + user.facing, user.panel_y
                    if field.valid(hx, hy) then
                        local seed = battle.spawn(HOLE_SEED_KIND)
                        if seed then
                            seed.panel_x, seed.panel_y = hx, hy
                            seed.alliance, seed.flip = user.alliance, user.flip
                            seed.element = if s.is_wood then 4 else 0
                            seed.run_while_dimmed = true
                            seed:set_damage_word(dimming_chips.damage_plus(me, s.bonus))
                            local ss = seed.state :: SeedState
                            ss.is_wood = s.is_wood
                            ss.parent = me
                            s.child = seed
                        end
                    else
                        battle.play_sound(SFX.guard)
                    end
                end
                me.phase = 8
            elseif ph == 8 then
                -- Phase 8 (`0x080FACFC`): wait while seed / summon is active, then wait 30t!
                local ch = s.child
                if ch and ch.active then
                    return
                end
                me.timer = 30
                me.phase = 12
            elseif ph == 12 then
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t > 0 then
                    return
                end
                if user and user.active then
                    dimming.show_user(user)
                    navi_chip.warp(user, false)
                end
                me.timer = 30
                me.phase = 16
            else
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t <= 0 then
                    dimming_chips.done(me)
                end
            end
        end,
    },
}

local function hole_summon_hook(is_wood: boolean): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(HOLE_SUMMON_CTRL, user, spec)
        if o then
            local s = o.state :: HoleCtrlState
            s.is_wood = is_wood
            s.bonus = spec.bonus
        end
        return o
    end
end

-- =============================================================================
-- 5. Meteors (0x0D4): Dim `0x080FB96C`, sweep `0x080FBA98`, AttackObj[0x0A] `0x080D6C2C`
--    30 Fire meteors (`10-0a`, `shadow="with_sprite"`, 30t pre-warning highlight before
--    16t fall from `dx=-256*facing, z=256` at `16 px/t`, SFX `0xE1` on fall start!),
--    sweeping enemy columns back-to-front (`6..1` for Side 0, `1..6` for Side 1, `y=1..3`),
--    with 90t (`0x5A`) linger after the 30th meteor!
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
            -- ROM `0x080D6C2C`: hidden during 30t warning highlight; `shadow = "with_sprite"`!
            me.visible = false
            local sp = me.sprite
            sp:load(SPR.meteor)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            local s = me.state :: MeteorFallState
            s.tx, s.ty = cx, cy
            s.tick = 0
            me.pos = Vec3.new(int.i32(cx - me.facing * 0x100_0000), cy, 0x100_0000)
            field.highlight(me.panel_x, me.panel_y)
            me:set_lifecycle("update")
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: MeteorFallState
            s.tick += 1
            if s.tick <= 30 then
                if (s.tick // 5) % 2 == 0 then
                    field.highlight(me.panel_x, me.panel_y)
                end
                if s.tick == 30 then
                    me.visible = true
                    battle.play_sound(SFX.meteor_fall)
                end
                return
            end
            field.highlight(me.panel_x, me.panel_y)
            local fall_t = s.tick - 30
            local rem = 16 - fall_t
            if rem <= 0 then
                me.pos = Vec3.new(s.tx, s.ty, 0)
                dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 1, -- Fire (`1` in Saito)
                    z = 0x10_0000,
                    region = regions.single,
                    hit_effect = sparks.fire,
                    target = collision.hits_navis,
                    self_type = collision.thrown,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                if field.solid(me.panel_x, me.panel_y) or bit32.btest(field.flags(me.panel_x, me.panel_y), TARGETABLE_PANEL_MASK) then
                    battle.effect(Vec3.new(s.tx, s.ty, 0), FX.meteor_burst)
                    battle.play_sound(SFX.blast)
                    battle.shake_camera(1, 15)
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me.pos = Vec3.new(int.i32(s.tx - me.facing * rem * 0x10_0000), s.ty, int.i32(rem * 0x10_0000))
            me:update_sprite_while_dimmed()
        else
            me:destroy()
        end
    end,
}

type MeteorCtrlState = { fired: number, col: number, row: number, bonus: number, linger: number }

local function next_meteor_panel(side: number, col: number, row: number): (number?, number?, number, number)
    local opp_side = bit32.bxor(side, 1)
    local step_x = if side == 0 then -1 else 1
    local start_x = if side == 0 then 6 else 1
    local cx, cy = col, row + 1
    for _ = 1, 18 do
        if cy > 3 then
            cy = 1
            cx += step_x
            if cx < 1 or cx > 6 then
                cx = start_x
            end
        end
        local p = field.panel(cx, cy)
        if p and p.alliance == opp_side and p.kind ~= "missing" then
            return cx, cy, cx, cy
        end
        cy += 1
    end
    return nil, nil, cx, cy
end

local METEORS_KIND = new.kind {
    id = "mega/meteors-controller",
    pool = "effect",
    state = { fired = "u8", col = "u8", row = "u8", bonus = "u16", linger = "u8" },
    update = dimming_chips.phases {
        name = "Meteors",
        effect = function(me: Object)
            local s = me.state :: MeteorCtrlState
            if me.phase_init == 0 then
                -- ROM `0x080FB9A8`: NO `SFX.appear`! Starts at back-most enemy col (`6` for Side 0, `1` for Side 1), `row = 0`.
                s.fired = 0
                s.col = if me.alliance == 0 then 6 else 1
                s.row = 0
                s.linger = 0
                me.timer = 1
                me.phase_init = 4
            end
            if s.linger > 0 then
                s.linger -= 1
                if s.linger == 0 then
                    dimming_chips.done(me)
                end
                return
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t > 0 then
                return
            end
            me.timer = 10
            local tx, ty, ncol, nrow = next_meteor_panel(me.alliance, s.col, s.row)
            s.col, s.row = ncol, nrow
            if tx == nil or ty == nil then
                s.linger = 90 -- ROM `0x5A`
                return
            end
            s.fired += 1
            local m = battle.spawn(METEORS_FALL_KIND)
            if m then
                local user = me.related1 or battle.player(me.alliance)
                m.panel_x, m.panel_y = tx, ty
                m.alliance = me.alliance
                m.flip = if user then user.flip else 0
                m.element = 1
                m.run_while_dimmed = true
                m:set_damage_word(dimming_chips.damage_plus(me, s.bonus))
            end
            if s.fired >= 30 then
                s.linger = 90 -- ROM `0x5A` (`0x080FBA52`)
            end
        end,
    },
}

-- =============================================================================
-- 6. Poltrgst (0x0D5): Dim `0x080FB080`, obstacle flight `0x080AFFEC`
--    Waits 10t, then lifts ALL throwable obstacles on BOTH sides (`32t` at `2 px/t`
--    to `z=64`, SFX `0x93`), jitters 30t (`±3 px`), then hurls at `8 px/t` (SFX `0x134`)
--    at enemy-occupied panel (fallback enemy panel, fallback any panel) for hardcoded
--    150 Null `collision.piercing` (`col 0x12/0x13`, `hit_mod=3`), lingering 30t after last hit!
-- =============================================================================
type PoltProjState = {
    sx: number,
    sy: number,
    tx: number,
    ty: number,
    tpx: number,
    tpy: number,
    tick: number,
    fly_ticks: number,
    spr: SpriteAsset?,
    anim_id: number,
    pal: number,
    flip_val: number,
    shadow_ground: boolean,
}

local function pick_polt_target(side: number, self_x: number, self_y: number): (number, number)
    local occ_flag = ENEMY_OCCUPANT[side]
    local navis: { number } = {}
    local enemy: { number } = {}
    local all_p: { number } = {}
    local opp_side = bit32.bxor(side, 1)
    for y = 3, 1, -1 do
        for x = 6, 1, -1 do
            local p = field.panel(x, y)
            if p and p.kind ~= "missing" then
                local packed = bit32.bor(x, bit32.lshift(y, 4))
                table.insert(all_p, packed)
                if field.check(x, y, occ_flag, 0) then
                    table.insert(navis, packed)
                end
                if p.alliance == opp_side and not (x == self_x and y == self_y) then
                    table.insert(enemy, packed)
                end
            end
        end
    end
    local pool = if #navis > 0 then navis elseif #enemy > 0 then enemy else all_p
    if #pool == 0 then
        return if side == 0 then 5 else 2, 2
    end
    local packed = pool[(battle.rng_positive() % #pool) + 1]
    return bit32.band(packed, 7), bit32.rshift(packed, 4)
end

local POLT_THROW_KIND = new.kind {
    id = "mega/poltrgst-throw",
    pool = "attack",
    state = {
        sx = "i32",
        sy = "i32",
        tx = "i32",
        ty = "i32",
        tpx = "u8",
        tpy = "u8",
        tick = "u16",
        fly_ticks = "u16",
        spr = "sprite",
        anim_id = "u8",
        pal = "u8",
        flip_val = "u8",
        shadow_ground = "bool",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: PoltProjState
            me.visible = true
            local sp = me.sprite
            sp:load(s.spr or SPR.boulder)
            sp.shadow = if s.shadow_ground then "ground" else "with_sprite"
            sp.palette = s.pal
            sp:set_flip(s.flip_val)
            me.anim, me.anim_loaded = s.anim_id, 0xFF
            s.sx, s.sy = field.center(me.panel_x, me.panel_y)
            s.tick = 0
            s.fly_ticks = 1
            me.pos = Vec3.new(s.sx, s.sy, 0)
            battle.play_sound(SFX.fade) -- ROM `0x080B004C`: SFX `0x93`
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: PoltProjState
            s.tick += 1
            if s.tick <= 32 then
                -- ROM `0x080B0064`: lift 32t at `2 px/t` -> `z = 64 px`
                me.pos = Vec3.new(s.sx, s.sy, int.i32(s.tick * 0x02_0000))
            elseif s.tick <= 62 then
                -- ROM `0x080B009C`: jitter ±3 px at `z = 64 px` for 30t; pick target on tick 62!
                local base = Vec3.new(s.sx, s.sy, 0x40_0000)
                me.pos = battle.jitter(3, base)
                if s.tick == 62 then
                    me.pos = base
                    local tpx, tpy = pick_polt_target(me.alliance, me.panel_x, me.panel_y)
                    s.tpx, s.tpy = tpx, tpy
                    s.tx, s.ty = field.center(tpx, tpy)
                    local dx_px = math.abs(s.tx - s.sx) // 0x10000
                    local dy_px = math.abs(s.ty - s.sy) // 0x10000
                    local dist_sq = dx_px * dx_px + dy_px * dy_px
                    local dist_px = 0
                    if dist_sq > 0 then
                        local x = dist_sq
                        local y = (x + 1) // 2
                        while y < x do
                            x = y
                            y = (x + dist_sq // x) // 2
                        end
                        dist_px = x
                    end
                    s.fly_ticks = if dist_px >= 8 then (dist_px // 8) else 8
                end
            else
                local ft = s.tick - 62
                if ft < s.fly_ticks then
                    local px = int.i32(s.sx + ((s.tx - s.sx) * ft) // s.fly_ticks)
                    local py = int.i32(s.sy + ((s.ty - s.sy) * ft) // s.fly_ticks)
                    local pz = int.i32(((s.fly_ticks - ft) * 0x40_0000) // s.fly_ticks)
                    me.pos = Vec3.new(px, py, pz)
                else
                    -- ROM `0x080B010C`: hardcoded 150 Null `collision.attack`, `sparks.blast`, `hit_mod=3`!
                    dim_hitbox(me, {
                        panel_x = s.tpx,
                        panel_y = s.tpy,
                        element = 0,
                        z = 0,
                        region = regions.single,
                        hit_effect = sparks.blast,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = 150,
                        stamina = 0,
                        hit_mod = 3,
                    })
                    battle.effect(Vec3.new(s.tx, s.ty, 0x10_0000), FX.puff)
                    me.visible = false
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

local function resolve_obstacle_sprite(obj: Object): (SpriteAsset, boolean)
    local id = obj.identity
    if id and id.look and id.look.sprite then
        return id.look.sprite, true
    end
    local kid = obj.kind.id or ""
    local mapped = POLT_KIND_SPRITES[kid]
    if mapped then
        return mapped, true
    end
    return SPR.boulder, true
end

type PoltCtrlState = { phase_step: number }

local POLTRGST_KIND = new.kind {
    id = "mega/poltrgst-controller",
    pool = "effect",
    state = { phase_step = "u8" },
    update = dimming_chips.phases {
        name = "Poltrgst",
        effect = function(me: Object)
            local s = me.state :: PoltCtrlState
            if me.phase_init == 0 then
                s.phase_step = 0
                me.timer = 10 -- ROM `0x080FB0DC`: 10t initial wait
                me.phase_init = 4
            end
            if s.phase_step == 0 then
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t > 0 then
                    return
                end
                for _, obj in field.all_objects(me.alliance) do
                    local kid = obj.kind.id or ""
                    local id = obj.identity
                    local throwable = (id == nil or id.throwable ~= false)
                        and kid ~= "trap/dark-hole"
                        and kid ~= "navis/darkman-hole"
                        and kid ~= "navis/dark-hole"
                        and kid ~= "pa/evercrse-haunt"
                        and kid ~= "pa/bodygrd-striker"
                        and kid ~= "pa/momquake-spawner"
                    if obj.active and not obj:status("dead") and obj.action ~= 2 and throwable then
                        local spr, sh_ground = resolve_obstacle_sprite(obj)
                        local anim_id = obj.sprite.animation
                        local proj = battle.spawn(POLT_THROW_KIND)
                        if proj then
                            proj.panel_x, proj.panel_y = obj.panel_x, obj.panel_y
                            proj.alliance, proj.flip = me.alliance, me.flip
                            proj.run_while_dimmed = true
                            local ps = proj.state :: PoltProjState
                            ps.spr = spr
                            ps.anim_id = anim_id
                            ps.pal = obj.sprite.palette
                            ps.flip_val = if obj.sprite.hflip then 1 else 0
                            ps.shadow_ground = sh_ground
                        end
                        if obj.has_collision then
                            obj.collision:remove()
                            obj.collision:set_region(nil)
                        end
                        obj:unreserve_panel(obj.future_panel_x, obj.future_panel_y)
                        obstacle.release_tracking(obj)
                        obstacle.unregister(obj)
                        obj.hp = 0
                        obj.visible = false
                        obj:set_lifecycle("destroy")
                    end
                end
                s.phase_step = 1
            elseif s.phase_step == 1 then
                if #battle.objects_of(POLT_THROW_KIND) > 0 then
                    return
                end
                me.timer = 30 -- ROM `0x080FB102`: 30t linger after last obstacle lands!
                s.phase_step = 2
            else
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
-- 7. Jealousy (0x0D6): ROM `0x080FAEEC` — counts opponent's chips in hand (or max
--    `chips_held` of enemy actors in PvE `0x080FAFFC`), strikes enemy-occupied panels
--    (`x=6..1, y=3..1`) every 10t with `collision.chip_destroy_break`, `sparks.chip_destruction`,
--    `hit_mod=3`, and waits 30t (`0x1E`) before undimming!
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
                local opp_side = bit32.bxor(me.alliance, 1)
                local opp = battle.player(opp_side)
                local n = 0
                if opp and not opp:status("dead") then
                    n = chip_hand.left(opp_side)
                else
                    for _, act in battle.alive_actors(opp_side) do
                        if not act:status("dead") and act.chips_held > n then
                            n = act.chips_held
                        end
                    end
                end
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
                local occ_flag = ENEMY_OCCUPANT[me.alliance]
                local hit_any = false
                for x = 6, 1, -1 do
                    for y = 3, 1, -1 do
                        if field.check(x, y, occ_flag, 0) then
                            dim_hitbox(me, {
                                panel_x = x,
                                panel_y = y,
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
                end
                s.left -= 1
                if not hit_any or s.left == 0 then
                    me.phase, me.phase_init = 8, 0
                end
            else
                if me.phase_init == 0 then
                    me.timer = 30 -- ROM 0x1E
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
--    ROM `0x080B43D2`: requires `me.element == 1` (Fire), `anims.ROPE_WINDUP` (`0x3A`),
--    `lockout = 30` (`0x1E`), Guard defense during 75t self `10-22` fire pillar (`Attack[0x3B]`),
--    and at tick 15 launches `0c-38` (`Attack[0xAA]`) along each direction `(0,-1), (0,+1), (+facing,0)`
--    that contains a hole; `0c-38` advances every 12t across solid panels and stops on the hole (`anim 1`)!
-- =============================================================================
type StandPillarState = { tick: number }

local STANDOUT_PILLAR_KIND = new.kind {
    id = "mega/standout-pillar",
    pool = "attack",
    state = { tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.fire_pillar)
            sp.shadow = "with_sprite"
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.element = 1
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.fire)
            me.collision:set_region(regions.single)
            me.collision:present()
            ;(me.state :: StandPillarState).tick = 0
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if battle.over() or not field.solid(me.panel_x, me.panel_y) then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local s = me.state :: StandPillarState
            s.tick += 1
            if s.tick == 3 then
                me:set_animation(1) -- 75t loop
            elseif s.tick == 78 then
                me:set_animation(2) -- 3t end
            elseif s.tick >= 81 then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
            c:present()
        else
            me:destroy()
        end
    end,
}

type StandFlameState = { dx: number, dy: number, tick: number, fading: boolean }

local STANDOUT_FLAME_KIND: Kind
STANDOUT_FLAME_KIND = new.kind {
    id = "mega/standout-flame",
    pool = "attack",
    state = { dx = "i8", dy = "i8", tick = "u8", fading = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(SPR.fireball) -- `0c-38` (`0x080ECB74`), symmetric, `z = 16 px`
            sp.shadow = "with_sprite"
            me.anim, me.anim_loaded = 0, 0xFF
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0x10_0000)
            me.element = 1
            if not me:create_collision() then
                me:free()
                return
            end
            -- ROM `0x080ECBB8`: `col 0x01/0x02` (`collision.attack`), `hit_mod = 3`!
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.shock)
            me.collision:set_region(regions.single)
            me.collision:present()
            local s = me.state :: StandFlameState
            s.tick = 0
            s.fading = false
            field.highlight(me.panel_x, me.panel_y)
            battle.play_sound(SFX.fire_damage)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local s = me.state :: StandFlameState
            s.tick += 1
            if not s.fading then
                field.highlight(me.panel_x, me.panel_y)
            end
            if not s.fading and s.tick == 12 then
                -- ROM `0x080ECC40`: ONLY spawns next `0c-38` if current panel is SOLID (`0x10`);
                -- once it reaches the hole panel, it stops advancing and plays `anim 1` (`13t`)!
                if field.solid(me.panel_x, me.panel_y) then
                    local nx, ny = me.panel_x + s.dx, me.panel_y + s.dy
                    if field.valid(nx, ny) then
                        local nxt = battle.spawn(STANDOUT_FLAME_KIND)
                        if nxt then
                            nxt.panel_x, nxt.panel_y = nx, ny
                            nxt.alliance, nxt.flip = me.alliance, me.flip
                            nxt.element = 1
                            nxt:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                            local ns = nxt.state :: StandFlameState
                            ns.dx, ns.dy = s.dx, s.dy
                        end
                    end
                end
                s.fading = true
                s.tick = 0
                me:set_animation(1)
            elseif s.fading and s.tick >= 13 then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me:update_sprite()
            c:present()
        else
            me:destroy()
        end
    end,
}

local function direction_has_hole(sx: number, sy: number, dx: number, dy: number): boolean
    local x, y = sx + dx, sy + dy
    while field.valid(x, y) do
        local p = field.panel(x, y)
        if p and not field.solid(x, y) then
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
        state = { timer = "u16", step = "u8", misfire = "bool" },
        update = function(me: Object, s: MegaActState)
            if me.step_init == 0 then
                s.timer = 0
                s.step = 0
                me.step_init = 4
                -- ROM `0x080B4400`: requires Heat element (`me.element == 1` in Saito)!
                if me.element ~= 1 then
                    s.misfire = true
                    start_style_misfire(me)
                    return
                end
                s.misfire = false
                me.attack_lockout = 30 -- ROM `0x080B44CE` (`0x1E`)
                me:set_animation(anims.ROPE_WINDUP) -- ROM `0x3A`
                me:set_status("using_action", true)
                me:set_status_timer("invulnerable", 0xFFFF)
                me:set_status("invulnerable", true)
                local dmg = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                local pil = battle.spawn(STANDOUT_PILLAR_KIND)
                if pil then
                    pil.panel_x, pil.panel_y = me.panel_x, me.panel_y
                    pil.alliance, pil.flip = me.alliance, me.flip
                    pil.element = 1
                    pil:set_damage_word(dmg)
                end
                battle.play_sound(SFX.fire_damage)
            end
            if s.misfire then
                s.timer += 1
                if s.timer >= 10 then
                    me:exit_attack()
                end
                return
            end
            if s.timer == 15 then
                -- ROM `0x080B4464`: check `(+facing, 0), (0, +1), (0, -1)` for a hole!
                local dmg = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                local dirs = { { me.facing, 0 }, { 0, 1 }, { 0, -1 } }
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
                me:set_status_timer("invulnerable", 0)
                me:set_status("invulnerable", false)
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 10 & 11. WatrLine (0x0D8, 180) / Fountain (0x112, 240): Non-dimming Aqua Style Mega!
--    ROM `0x080B44DA`: requires `me.element == 2` (Aqua), `anims.THROW_LOW` (`0x23`, 34t,
--    `[0x01]` trigger at tick 11), `lockout = 40` (`0x28`).
--    Requires empty HOLE at `(x+facing, y)` (else 10-dmg Aqua fizzle `hit_mod=0`, SFX `0x90`, NO puff!).
--    If hole: persistent `10-23` geyser (`Attack[0xAB]`, SFX `0xB2`) -> forward `0c-16` wave (`Attack[0xAC]`,
--    `collision.attack` non-piercing, `hit_mod=3`, SFX `0xAE`, cracks solid panels, hides over missing)!
-- =============================================================================
type GeyserObjState = { tick: number }
type WatrWaveState = { tick: number, done: boolean }

local WATRLINE_WAVE_KIND: Kind

local WATRLINE_GEYSER_KIND = new.kind {
    id = "mega/watrline-geyser",
    pool = "effect",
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
            sp:load(SPR.geyser) -- `10-23` (`0x080ECCDC`)
            sp.shadow = "with_sprite"
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            ;(me.state :: GeyserObjState).tick = 0
            battle.play_sound(SFX.geyser) -- SFX `0xB2`
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: GeyserObjState
            s.tick += 1
            if s.tick == 20 then
                me:set_animation(1) -- 40t loop
                local wx = me.panel_x + me.facing
                if field.valid(wx, me.panel_y) then
                    local w = battle.spawn(WATRLINE_WAVE_KIND)
                    if w then
                        w.panel_x, w.panel_y = wx, me.panel_y
                        w.alliance, w.flip = me.alliance, me.flip
                        w.element = 2
                        w:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    end
                end
            elseif s.tick == 60 then
                me:set_animation(2) -- 20t end
            elseif s.tick >= 80 then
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

WATRLINE_WAVE_KIND = new.kind {
    id = "mega/watrline-wave",
    pool = "attack",
    state = { tick = "u8", done = "bool" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local sp = me.sprite
            sp:load(SPR.bubble_splash) -- `0c-16` (`0x080ECE20`)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.element = 2
            if not me:create_collision() then
                me:free()
                return
            end
            -- ROM `0x080ECE58`: `col 0x01/0x02` (`collision.attack` non-piercing!), `hit_mod = 3`!
            me:setup_collision(collision.attack, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.aqua)
            local p = field.panel(me.panel_x, me.panel_y)
            if p == nil or p.kind == "metal" then
                me.visible = false
                me.collision:set_region(nil)
            else
                me.visible = true
                me.collision:set_region(regions.single)
                field.highlight(me.panel_x, me.panel_y)
                battle.play_sound(SFX.water_step) -- SFX `0xAE`
                if field.solid(me.panel_x, me.panel_y) then
                    field.crack(me.panel_x, me.panel_y)
                end
            end
            me.collision:present()
            local s = me.state :: WatrWaveState
            s.tick = 0
            s.done = false
            me:set_lifecycle("update")
            if me.visible then
                me:update_sprite()
            end
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                me:set_lifecycle("destroy")
                return
            end
            if c.hit_flags ~= 0 then
                c:set_region(nil)
            end
            local s = me.state :: WatrWaveState
            s.tick += 1
            if not s.done and s.tick == 12 then
                local nx = me.panel_x + me.facing
                if field.valid(nx, me.panel_y) then
                    local nxt = battle.spawn(WATRLINE_WAVE_KIND)
                    if nxt then
                        nxt.panel_x, nxt.panel_y = nx, me.panel_y
                        nxt.alliance, nxt.flip = me.alliance, me.flip
                        nxt.element = 2
                        nxt:set_damage_word(int.u32(bit32.bor(me.damage, bit32.lshift(me.stamina, 16))))
                    end
                end
                s.done = true
            end
            if s.tick >= 26 then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if me.visible then
                field.highlight(me.panel_x, me.panel_y)
                me:update_sprite()
            end
            c:present()
        else
            me:destroy()
        end
    end,
}

local function make_aqua_jet_action(id: string): Action
    return new.action {
        id = id,
        state = { timer = "u16", step = "u8", misfire = "bool" },
        update = function(me: Object, s: MegaActState)
            if me.step_init == 0 then
                s.timer = 0
                s.step = 0
                me.step_init = 4
                -- ROM `0x080B4508`: requires Aqua element (`me.element == 2` in Saito)!
                if me.element ~= 2 then
                    s.misfire = true
                    start_style_misfire(me)
                    return
                end
                s.misfire = false
                me.attack_lockout = 40 -- ROM `0x080B4590` (`0x28`)
                me:set_animation(anims.THROW_LOW) -- ROM `0x23` (34t, `[0x01]` at tick 11)
                me:set_status("using_action", true)
            end
            if s.misfire then
                s.timer += 1
                if s.timer >= 10 then
                    me:exit_attack()
                end
                return
            end
            if s.timer == 11 then
                local fx, fy = me.panel_x + me.facing, me.panel_y
                local dmg = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                if is_empty_hole(fx, fy) then
                    local g = battle.spawn(WATRLINE_GEYSER_KIND)
                    if g then
                        g.panel_x, g.panel_y = fx, fy
                        g.alliance, g.flip = me.alliance, me.flip
                        g.element = 2
                        g:set_damage_word(dmg)
                    end
                else
                    -- ROM `0x080B454C`: 10-dmg Aqua fizzle (`thrown`, `sparks.heavy`, `hit_mod = 0`) + SFX `0x90`!
                    if field.valid(fx, fy) then
                        battle.hitbox(me, {
                            panel_x = fx,
                            panel_y = fy,
                            element = 2,
                            z = 0,
                            region = regions.single,
                            hit_effect = sparks.heavy,
                            target = collision.hits_navis,
                            self_type = collision.thrown,
                            damage = 10,
                            stamina = 0,
                            hit_mod = 0,
                        })
                    end
                    battle.play_sound(SFX.watrline_fizzle)
                end
            end
            s.timer += 1
            if s.timer >= 34 then
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 12 & 13. Ligtning (0x0D9, 160) / Bolt (0x113, 210): Non-dimming Elec Style Mega!
--    ROM `0x080B459C`: requires `me.element == 3` (Elec), `anims.ROPE_WINDUP` (`0x3A`),
--    `lockout = 20` (`0x14`), screen flash + SFX `0xC5`, 10t initial wait, then every 4t
--    sweeps `col = 2..6` (Side 0) / `5..1` (Side 1), `y = 3..1`, striking `regions.ring` (`0x10`)
--    around each obstacle with `collision.attack` (non-piercing!), Elec, `hit_mod=3`, SFX `0xBB`, NO shake!
-- =============================================================================
local function make_elec_bolt_action(id: string): Action
    return new.action {
        id = id,
        state = { timer = "u16", step = "u8", misfire = "bool" },
        update = function(me: Object, s: MegaActState)
            if me.step_init == 0 then
                s.timer = 0
                s.step = if me.alliance == 0 then 1 else 6
                me.step_init = 4
                -- ROM `0x080B45CC`: requires Elec element (`me.element == 3` in Saito)!
                if me.element ~= 3 then
                    s.misfire = true
                    start_style_misfire(me)
                    return
                end
                s.misfire = false
                me.attack_lockout = 20 -- ROM `0x080B4674` (`0x14`)
                me:set_animation(anims.ROPE_WINDUP) -- ROM `0x3A`
                me:set_status("using_action", true)
                battle.palette_flash(1, 10, true, true)
                battle.play_sound(SFX.flash)
            end
            if s.misfire then
                s.timer += 1
                if s.timer >= 10 then
                    me:exit_attack()
                end
                return
            end
            s.timer += 1
            if s.timer >= 11 and (s.timer - 11) % 4 == 0 then
                local col = s.step + me.facing
                s.step = col
                if not field.valid(col, 1) then
                    me:exit_attack()
                    return
                end
                local dmg = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                for y = 3, 1, -1 do
                    for _, obj in field.all_objects(me.alliance) do
                        local kid = obj.kind.id or ""
                        if
                            obj.active
                            and not obj:status("dead")
                            and obj.action ~= 2
                            and kid ~= "trap/dark-hole"
                            and kid ~= "navis/darkman-hole"
                            and kid ~= "navis/dark-hole"
                            and kid ~= "pa/evercrse-haunt"
                            and kid ~= "pa/bodygrd-striker"
                            and kid ~= "pa/momquake-spawner"
                            and obj.panel_x == col
                            and obj.panel_y == y
                        then
                            -- ROM `0x080ECF6C`: `Attack[0xAD]` plays `SFX 0xBB` (`lightning`), `col 0x01/0x02` (`collision.attack`),
                            -- `region 0x10` (`regions.ring`), Elec, `hit_mod = 3`, NO camera shake!
                            hitbox.spawn(me, {
                                panel_x = col,
                                panel_y = y,
                                element = 3, -- Elec (`3` in Saito)
                                z = 0,
                                region = regions.ring,
                                hit_effect = sparks.elec,
                                target = collision.hits_navis,
                                self_type = collision.attack,
                                damage = bit32.band(dmg, 0xFFFF),
                                stamina = bit32.rshift(dmg, 16),
                                hit_mod = 3,
                            })
                            local cx, cy = field.center(col, y)
                            battle.effect(Vec3.new(cx, cy, 0), FX.lightning)
                            battle.play_sound(SFX.lightning)
                            break
                        end
                    end
                end
            end
        end,
    }
end

-- =============================================================================
-- 14 & 15. GaiaSwrd (0x0DA, Wide) / GaiaBlad (0x114, Long 2x1): Wood Style Mega!
--    ROM `0x0800F878` & `0x080B16CE` & `0x080D65CC` rows 11/12:
--    Requires `me.element == 4` (Wood), absorbs ALL subsequent non-PA chips at Custom Screen
--    commit (`builder::fold_absorbers`, keeping PAs), uses `sword` blade (`0c-00`),
--    `sword-slash` (`0c-0c` anim 0/1 pal 8, properly flipped via `bit32.bxor(alliance, flip)`!),
--    strikes on tick 8 of 22-tick `SWORD_SWING` -> 7-tick `SWORD_RECOVER` (`29t`), SFX `0x75`!
-- =============================================================================
type GaiaState = { timer: number, total_dmg: number, misfire: boolean }

local function make_gaia_action(id: string, region: Region, slash_fx: Effect): Action
    return new.action {
        id = id,
        state = { timer = "u16", total_dmg = "u16", misfire = "bool" },
        update = function(me: Object, s: GaiaState)
            if me.step_init == 0 then
                s.timer = 0
                me.step_init = 4
                -- ROM `0x080B1722`: requires Wood element (`me.element == 4` in Saito)!
                if me.element ~= 4 then
                    s.misfire = true
                    start_style_misfire(me)
                    return
                end
                s.misfire = false
                me.attack_lockout = 0
                me:set_animation(anims.SWORD_SWING)
                me:open_counter_window()
                me:set_status("using_action", true)
                attachment.attach(me, swords.blade, "related", 0)
                s.total_dmg = math.clamp(me.attack_damage + me.extra, 0, 9999)
                battle.play_sound(swords.swing) -- ROM SFX `0x75`
            end
            if s.misfire then
                s.timer += 1
                if s.timer >= 10 then
                    me:exit_attack()
                end
                return
            end
            if s.timer == 8 then
                local tx = me.panel_x + me.facing
                local z_hit = int.i32(me.pos.z + 0x08_0000)
                if field.valid(tx, me.panel_y) then
                    hitbox.spawn(me, {
                        panel_x = tx,
                        panel_y = me.panel_y,
                        element = 4, -- Wood (`4` in Saito)
                        z = z_hit,
                        region = region,
                        hit_effect = sparks.wood,
                        target = collision.hits_navis,
                        self_type = collision.slash,
                        damage = s.total_dmg,
                        stamina = me.hit_param,
                        hit_mod = 3,
                    })
                end
                local sx = int.i32(me.pos.x + me.facing * 0x28_0000)
                battle.effect(Vec3.new(sx, me.pos.y, z_hit), slash_fx, bit32.bxor(me.alliance, me.flip))
            elseif s.timer == 22 then
                me.related1 = nil
                me:set_animation(anims.SWORD_RECOVER)
            end
            s.timer += 1
            if s.timer >= 29 then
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
        flags = { "dimming", "library" },
        dimming = guardian_hook,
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
        damage = {
            formula = "count",
            of = { panels = "grass" },
            by_count = { 100, 120, 140, 160, 180, 200, 220, 240, 260, 280, 300, 320, 340, 360, 380, 400, 420, 440, 460 },
        },
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "library", "variable_damage" },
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
            local o = dimming_chips.spawn(METEORS_KIND, user, spec, true)
            if o then
                (o.state :: MeteorCtrlState).bonus = spec.bonus
            end
            return o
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
        flags = { "dimming", "library" },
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
        lockout = 30,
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
        lockout = 30,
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
        lockout = 40,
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
        lockout = 40,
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
        lockout = 20,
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
        lockout = 20,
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
        traits = { "absorbs_following" },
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
        traits = { "absorbs_following" },
    },
}

return chips
