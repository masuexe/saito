--!strict
-- EXE2 Mega Navi Chips Part 1 (30 chips: IDs 194..223):
--   roll, rollv2, rollv3 (3 hits + 100/200/300 heal!),
--   gutsman, gutsmanv2, gutsmanv3 (cracks enemy area + front Break smash!),
--   protoman, protomnv2, protomnv3 (teleports to each enemy & 1x3 wide slash!),
--   airman..v3, quickman..v3, cutman..v3, shadoman..v3 (3 shurikens!),
--   knightmn..v3, magnetmn..v3, freezemn..v3.

local h = require("./helpers")
local shuriken = require("../../objects/shuriken")
local statuses = require("../../rules/status")

local SPR, FX, SFX = h.SPR, h.FX, h.SFX
local collision, regions, sparks = h.collision, h.regions, h.sparks

-- =============================================================================
-- 1. Roll / RollV2 / RollV3 (194..196): 3 whip hits on nearest enemy + 100/200/300 heal!
-- =============================================================================
type RollState = { heal_hp: number, hits: number }

local ROLL_CTRL = new.kind {
    id = "navis/roll-controller",
    pool = "effect",
    state = { heal_hp = "u16", hits = "u8" },
    update = h.navi_phases {
        name = "Roll",
        appear = h.appear_standard(SPR.roll),
        leave = h.leave_standard(),
        effect = function(me: Object)
            local s = me.state :: RollState
            if me.phase_init == 0 then
                local tx, ty = h.enemy_target(me.alliance)
                local dir = if me.alliance == 0 then 1 else -1
                local stand_x = math.clamp(tx - dir, 1, 6)
                h.move_navi(me, stand_x, ty)
                battle.play_sound(SFX.pa_roll)
                s.hits = 0
                me.timer = 0
                me.phase_init = 4
            end
            me.timer += 1
            if s.hits < 3 and (me.timer == 6 or me.timer == 14 or me.timer == 22) then
                s.hits += 1
                local tx, ty = h.enemy_target(me.alliance)
                h.dim_hitbox(me, {
                    panel_x = tx,
                    panel_y = ty,
                    element = 0,
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.roll,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = if s.hits == 3 then 3 else 1,
                })
                battle.play_sound(SFX.sword)
            elseif me.timer == 34 then
                local user = me.related1 or battle.player(me.alliance)
                if user and not user:status("dead") then
                    h.move_navi(me, user.panel_x, user.panel_y)
                    -- AE2E `0x080BCA56`: calls `AddActorHP` directly (`check_trap = false`), NEVER triggers AntiRecv!
                    user:heal(s.heal_hp, false)
                end
            elseif me.timer >= 46 then
                h.end_navi(me)
            end
            me:update_sprite_while_dimmed()
        end,
    },
}

local function roll_hook(heal_hp: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = h.spawn_navi_ctrl(ROLL_CTRL, user, spec)
        if o then
            (o.state :: RollState).heal_hp = heal_hp
        end
        return o
    end
end

-- =============================================================================
-- 2. GutsMan / V2 / V3 (197..199): Cracks all enemy panels + 1x3 Break smash ahead!
-- =============================================================================
local GUTSMAN_CTRL = new.kind {
    id = "navis/gutsman-controller",
    pool = "effect",
    update = h.navi_phases {
        name = "GutsMan",
        appear = h.appear_standard(SPR.gutsman),
        leave = h.leave_standard(),
        effect = function(me: Object)
            if me.phase_init == 0 then
                me.anim, me.anim_loaded = 1, 0xFF
                me.timer = 0
                me.phase_init = 4
            end
            me.timer += 1
            if me.timer == 14 then
                local side = me.alliance
                for y = 1, 3 do
                    for x = 1, 6 do
                        local p = field.panel(x, y)
                        if p and p.alliance ~= side then
                            field.crack(x, y)
                        end
                    end
                end
                local dir = if side == 0 then 1 else -1
                local tx = math.clamp(me.panel_x + dir, 1, 6)
                h.dim_hitbox(me, {
                    panel_x = tx,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0,
                    region = regions.wide,
                    hit_effect = sparks.breaking,
                    target = collision.hits_navis,
                    self_type = collision.piercing_break,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.region_effects(tx, me.panel_y, regions.wide, side, FX.puff, 0)
                battle.play_sound(SFX.quake)
                battle.shake_camera(2, 24)
            elseif me.timer >= 34 then
                h.end_navi(me)
            end
            me:update_sprite_while_dimmed()
        end,
    },
}

-- =============================================================================
-- 3. ProtoMan / V2 / V3 (200..202): Teleports before each enemy and WideSwrd slashes!
-- =============================================================================
type ProtoState = { idx: number }

local PROTOMAN_CTRL = new.kind {
    id = "navis/protoman-controller",
    pool = "effect",
    state = { idx = "u8" },
    update = h.navi_phases {
        name = "ProtoMan",
        appear = h.appear_standard(SPR.protoman),
        leave = h.leave_standard(),
        effect = function(me: Object)
            local s = me.state :: ProtoState
            if me.phase_init == 0 then
                s.idx = 0
                me.timer = 4
                me.phase_init = 4
                return
            end
            if me.timer > 0 then
                me.timer -= 1
                if me.timer > 0 then
                    me:update_sprite_while_dimmed()
                    return
                end
            end
            local opp_side = bit32.bxor(me.alliance, 1)
            local enemies = battle.alive_actors(opp_side)
            s.idx += 1
            if s.idx > #enemies then
                if s.idx == 1 then
                    local dir = if me.alliance == 0 then 1 else -1
                    local tx = math.clamp(me.panel_x + dir, 1, 6)
                    h.dim_hitbox(me, {
                        panel_x = tx,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0,
                        region = regions.wide,
                        hit_effect = sparks.shock,
                        target = collision.hits_navis,
                        self_type = collision.piercing_slash,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = 3,
                    })
                    battle.play_sound(SFX.sword)
                end
                h.end_navi(me)
                return
            end
            local target = enemies[s.idx]
            local dir = if me.alliance == 0 then 1 else -1
            local sx = math.clamp(target.panel_x - dir, 1, 6)
            h.move_navi(me, sx, target.panel_y)
            battle.play_sound(SFX.warp)
            h.dim_hitbox(me, {
                panel_x = target.panel_x,
                panel_y = target.panel_y,
                element = 0,
                z = 0,
                region = regions.wide,
                hit_effect = sparks.shock,
                target = collision.hits_navis,
                self_type = collision.piercing_slash,
                damage = me.damage,
                stamina = me.stamina,
                hit_mod = 3,
            })
            local cx, cy = field.center(target.panel_x, target.panel_y)
            h.dim_effect(Vec3.new(cx, cy, 0), FX.slash, me.alliance)
            battle.play_sound(SFX.sword)
            me.timer = 14
            me:update_sprite_while_dimmed()
        end,
    },
}

-- =============================================================================
-- 4..10. AirMan, QuickMan, CutMan, ShadoMan, KnightMn, MagnetMn, FreezeMn!
-- =============================================================================
type Pack1State = { mode: number, step_n: number }

local PACK1_SPRITES: { [number]: SpriteAsset } = {
    [1] = SPR.airman,
    [2] = SPR.quickman,
    [3] = SPR.cutman,
    [4] = SPR.shadoman,
    [5] = SPR.knightman,
    [6] = SPR.magnetman,
    [7] = SPR.freezeman,
}

local PACK1_CTRL = new.kind {
    id = "navis/pack1-controller",
    pool = "effect",
    state = { mode = "u8", step_n = "u8" },
    update = h.navi_phases {
        name = "NaviPack1",
        appear = function(me: Object): boolean
            local s = me.state :: Pack1State
            local sp = PACK1_SPRITES[s.mode] or SPR.airman
            if me.phase_init == 0 then
                h.begin_navi(me, sp)
                me.timer = 0
                me.phase_init = 4
            end
            me:update_sprite_while_dimmed()
            me.timer += 1
            return me.timer >= 18
        end,
        leave = h.leave_standard(),
        effect = function(me: Object)
            local s = me.state :: Pack1State
            if me.phase_init == 0 then
                s.step_n = 0
                me.timer = 4
                me.phase_init = 4
                return
            end
            if me.timer > 0 then
                me.timer -= 1
                if me.timer > 0 then
                    me:update_sprite_while_dimmed()
                    return
                end
            end
            local side = me.alliance
            local dir = if side == 0 then 1 else -1
            s.step_n += 1

            if s.mode == 1 then
                -- AirMan: 3-row tornado sweep across enemy area (NO wind barrier-pop in EXE2)!
                local area = regions.other_area[side]
                h.dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0,
                    region = area,
                    hit_effect = sparks.heavy,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.region_effects(me.panel_x, me.panel_y, area, side, FX.wind, 0)
                battle.play_sound(SFX.twister)
                h.end_navi(me)
            elseif s.mode == 2 then
                -- QuickMan: 2 boomerang passes down `me.panel_y` (out & back)!
                h.dim_hitbox(me, {
                    panel_x = math.clamp(me.panel_x + dir, 1, 6),
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0,
                    region = regions.row,
                    hit_effect = sparks.shock,
                    target = collision.hits_navis,
                    self_type = collision.piercing_slash,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = if s.step_n >= 2 then 3 else 1,
                })
                battle.play_sound(SFX.sword)
                if s.step_n >= 2 then
                    h.end_navi(me)
                else
                    me.timer = 12
                end
            elseif s.mode == 3 then
                -- CutMan: Rolling Cutter 3 panels ahead!
                local tx = math.clamp(me.panel_x + dir * 3, 1, 6)
                h.dim_hitbox(me, {
                    panel_x = tx,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.shock,
                    target = collision.hits_navis,
                    self_type = collision.piercing_slash,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                local cx, cy = field.center(tx, me.panel_y)
                h.dim_effect(Vec3.new(cx, cy, 0), FX.slash, side)
                battle.play_sound(SFX.big_sword)
                h.end_navi(me)
            elseif s.mode == 4 then
                -- ShadoMan: 3 shurikens diving onto alive enemies!
                local tx, ty = shuriken.target_enemy(me)
                if not tx or not ty then
                    tx, ty = h.enemy_target(side)
                end
                h.dim_hitbox(me, {
                    panel_x = tx,
                    panel_y = ty,
                    element = 0,
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.shock,
                    target = collision.hits_navis,
                    self_type = collision.piercing_slash,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = if s.step_n >= 3 then 3 else 1,
                })
                local cx, cy = field.center(tx, ty)
                h.dim_effect(Vec3.new(cx, cy, 0), FX.puff, side)
                battle.play_sound(SFX.throw)
                if s.step_n >= 3 then
                    h.end_navi(me)
                else
                    me.timer = 8
                end
            elseif s.mode == 5 then
                -- KnightMn: Royal Wrecking Ball 3x3 ring around user!
                h.dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0,
                    region = regions.ring,
                    hit_effect = sparks.breaking,
                    target = collision.hits_navis,
                    self_type = collision.piercing_break,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.region_effects(me.panel_x, me.panel_y, regions.ring, side, FX.puff, 0)
                battle.play_sound(SFX.quake)
                battle.shake_camera(2, 20)
                h.end_navi(me)
            elseif s.mode == 6 then
                -- MagnetMn: Homing Elec tackle on opponent!
                local tx, ty = h.enemy_target(side)
                h.dim_hitbox(me, {
                    panel_x = tx,
                    panel_y = ty,
                    element = 3, -- elec
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.elec,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                    status = statuses.paralyze_90,
                })
                local cx, cy = field.center(tx, ty)
                h.dim_effect(Vec3.new(cx, cy, 0), FX.elec, side)
                battle.play_sound(SFX.zapring)
                h.end_navi(me)
            else
                -- FreezeMn: 5 Aqua icicle drops across enemy panels!
                local tx, ty = h.enemy_target(side)
                if s.step_n % 2 == 0 then
                    ty = ((ty + s.step_n) % 3) + 1
                end
                h.dim_hitbox(me, {
                    panel_x = tx,
                    panel_y = ty,
                    element = 2, -- aqua
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.aqua,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = if s.step_n >= 5 then 3 else 1,
                })
                local cx, cy = field.center(tx, ty)
                h.dim_effect(Vec3.new(cx, cy, 0), FX.aqua, side)
                battle.play_sound(SFX.freeze)
                if s.step_n >= 5 then
                    h.end_navi(me)
                else
                    me.timer = 6
                end
            end
            me:update_sprite_while_dimmed()
        end,
    },
}

local function pack1_hook(mode: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = h.spawn_navi_ctrl(PACK1_CTRL, user, spec)
        if o then
            (o.state :: Pack1State).mode = mode
        end
        return o
    end
end

local function simple_hook(kind: Kind): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        return h.spawn_navi_ctrl(kind, user, spec)
    end
end

local function make_navi_chip(
    code: string,
    elem: ElementName,
    rarity: number,
    mb: number,
    damage: number,
    hook: (user: Object, spec: DimmingChipSpec) -> Object?
): Chip
    return {
        codes = { code, "*" },
        element = elem,
        family = "summon",
        class = "mega",
        rarity = rarity,
        mb = mb,
        damage = damage,
        hit_param = 0,
        lockout = 0,
        flags = h.NAVI_FLAGS,
        dimming = hook,
    }
end

return {
    roll = make_navi_chip("R", "null", 2, 8, 60, roll_hook(100)),
    rollv2 = make_navi_chip("R", "null", 3, 24, 80, roll_hook(200)),
    rollv3 = make_navi_chip("R", "null", 4, 48, 100, roll_hook(300)),
    gutsman = make_navi_chip("G", "null", 2, 32, 50, simple_hook(GUTSMAN_CTRL)),
    gutsmanv2 = make_navi_chip("G", "null", 3, 48, 70, simple_hook(GUTSMAN_CTRL)),
    gutsmanv3 = make_navi_chip("G", "null", 4, 64, 90, simple_hook(GUTSMAN_CTRL)),
    protoman = make_navi_chip("B", "null", 2, 52, 120, simple_hook(PROTOMAN_CTRL)),
    protomnv2 = make_navi_chip("B", "null", 3, 64, 160, simple_hook(PROTOMAN_CTRL)),
    protomnv3 = make_navi_chip("B", "null", 4, 76, 200, simple_hook(PROTOMAN_CTRL)),
    airman = make_navi_chip("A", "null", 2, 16, 40, pack1_hook(1)),
    airmanv2 = make_navi_chip("A", "null", 3, 34, 70, pack1_hook(1)),
    airmanv3 = make_navi_chip("A", "null", 4, 72, 100, pack1_hook(1)),
    quickman = make_navi_chip("Q", "null", 2, 32, 50, pack1_hook(2)),
    quickmnv2 = make_navi_chip("Q", "null", 3, 56, 70, pack1_hook(2)),
    quickmnv3 = make_navi_chip("Q", "null", 4, 80, 100, pack1_hook(2)),
    cutman = make_navi_chip("C", "null", 2, 20, 150, pack1_hook(3)),
    cutmanv2 = make_navi_chip("C", "null", 3, 50, 200, pack1_hook(3)),
    cutmanv3 = make_navi_chip("C", "null", 4, 80, 300, pack1_hook(3)),
    shadoman = make_navi_chip("S", "null", 2, 64, 60, pack1_hook(4)),
    shadomnv2 = make_navi_chip("S", "null", 3, 80, 70, pack1_hook(4)),
    shadomnv3 = make_navi_chip("S", "null", 4, 96, 80, pack1_hook(4)),
    knightmn = make_navi_chip("K", "null", 2, 64, 160, pack1_hook(5)),
    knghtmnv2 = make_navi_chip("K", "null", 3, 80, 210, pack1_hook(5)),
    knghtmnv3 = make_navi_chip("K", "null", 4, 96, 260, pack1_hook(5)),
    magnetmn = make_navi_chip("M", "elec", 2, 48, 130, pack1_hook(6)),
    magntmnv2 = make_navi_chip("M", "elec", 3, 64, 140, pack1_hook(6)),
    magntmnv3 = make_navi_chip("M", "elec", 4, 80, 150, pack1_hook(6)),
    freezemn = make_navi_chip("F", "aqua", 2, 64, 50, pack1_hook(7)),
    frzmanv2 = make_navi_chip("F", "aqua", 3, 80, 60, pack1_hook(7)),
    frzmanv3 = make_navi_chip("F", "aqua", 4, 96, 70, pack1_hook(7)),
}
