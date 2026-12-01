--!strict
-- EXE2 Mega Navi Chips Part 2 + All 4 Giga Gospel Breath Chips (32 chips: IDs 224..250, 261..265):
--   heatman..v3, toadman..v3, thunman..v3, snakeman..v3 (hole-scaled!),
--   gateman..v3 (3/4/5 soldiers!), gatesp, planetmn..v3, napalmmn..v3,
--   pharoman..v3, bass/bassv2/bassv3 (strips barriers/auras + barrage!),
--   firegspl, aquagspl, elecgspl, woodgspl (600-dmg Giga breath!).

local h = require("./helpers")
local statuses = require("../../rules/status")

local SPR, FX, SFX = h.SPR, h.FX, h.SFX
local collision, regions, sparks = h.collision, h.regions, h.sparks

type Pack2State = {
    mode: number,
    param: number,
    step_n: number,
    max_steps: number,
}

local PACK2_SPRITES: { [number]: SpriteAsset } = {
    [1] = SPR.heatman,
    [2] = SPR.toadman,
    [3] = SPR.thunderman,
    [4] = SPR.snakeman,
    [5] = SPR.gateman,
    [6] = SPR.gateman,
    [7] = SPR.planetman,
    [8] = SPR.napalmman,
    [9] = SPR.pharaohman,
    [10] = SPR.bass,
    [11] = SPR.gospel,
}

-- AE2E `Atk 0x0E` (`0x080B72FC`): GateMan V1..V3 soldier (`10-57` anim 1, 6f/panel, despawns on first hit / Prism)!
local GATEMAN_SOLDIER_KIND = new.kind {
    id = "navis/gateman-soldier",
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
            sp:load(SPR.gateman_portal)
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.run_while_dimmed = true
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.piercing, collision.hits_navis, 3)
            me.collision:set_hit_effect(sparks.impact)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(SFX.cannon)
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() or c.hit_flags ~= 0 then
                c:set_region(nil)
                h.dim_effect(me.pos, FX.puff, me.alliance)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local p = me.pos
            -- 40px / 6f ~= 0x06_AAAA per tick
            me.pos = Vec3.new(int.i32(p.x + me.facing * 0x06_AAAA), p.y, p.z)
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

local GATEMAN_PORTAL_FX = new.effect { sprite = SPR.gateman_portal, anim = 0, palette = 0, steps = 40 }

local PACK2_CTRL = new.kind {
    id = "navis/pack2-controller",
    pool = "effect",
    state = { mode = "u8", param = "u8", step_n = "u8", max_steps = "u8" },
    update = h.navi_phases {
        name = "NaviPack2",
        appear = function(me: Object): boolean
            local s = me.state :: Pack2State
            local sp = PACK2_SPRITES[s.mode] or SPR.gateman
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
            local s = me.state :: Pack2State
            local side = me.alliance
            local opp_side = bit32.bxor(side, 1)
            local dir = if side == 0 then 1 else -1

            if me.phase_init == 0 then
                s.step_n = 0
                if s.mode == 4 then
                    -- SnakeMan: 3 snakes + 1 extra snake per broken/missing panel on own side!
                    local holes = 0
                    for y = 1, 3 do
                        for x = 1, 6 do
                            local p = field.panel(x, y)
                            if p and p.alliance == side and not field.solid(x, y) then
                                holes += 1
                            end
                        end
                    end
                    s.max_steps = 3 + holes
                elseif s.mode == 5 then
                    -- GateMan V1/V2/V3: 3 / 4 / 5 soldiers!
                    s.max_steps = s.param
                elseif s.mode == 7 then
                    -- PlanetMan: 3 elemental planets!
                    s.max_steps = 3
                elseif s.mode == 10 then
                    -- Bass V1/V2/V3: strips opponent Barriers & Auras on startup, then fires barrage!
                    h.strip_enemy_barriers(side)
                    s.max_steps = s.param
                else
                    s.max_steps = 1
                end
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
            s.step_n += 1

            if s.mode == 1 then
                -- HeatMan: 2x3 flame column wall ahead!
                local tx = math.clamp(me.panel_x + dir, 1, 6)
                h.dim_hitbox(me, {
                    panel_x = tx,
                    panel_y = me.panel_y,
                    element = 1, -- fire
                    z = 0,
                    region = regions.wide_long,
                    hit_effect = sparks.fire,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.region_effects(tx, me.panel_y, regions.wide_long, side, FX.flame, 0)
                battle.play_sound(SFX.flame)
                h.end_navi(me)
            elseif s.mode == 2 then
                -- ToadMan: Homing shocking melody note (240f Paralyze)!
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
                    status = statuses.paralyze,
                })
                local cx, cy = field.center(tx, ty)
                h.dim_effect(Vec3.new(cx, cy, 0), FX.elec, side)
                battle.play_sound(SFX.zapring)
                h.end_navi(me)
            elseif s.mode == 3 then
                -- ThunMan: 3-panel lightning column on enemy target!
                local tx, _ = h.enemy_target(side)
                h.dim_hitbox(me, {
                    panel_x = tx,
                    panel_y = 2,
                    element = 3, -- elec
                    z = 0,
                    region = regions.wide,
                    hit_effect = sparks.elec,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.region_effects(tx, 2, regions.wide, side, FX.elec, 0)
                battle.play_sound(SFX.lightning)
                h.end_navi(me)
            elseif s.mode == 4 then
                -- SnakeMan: Wood snakes slithering onto enemy!
                local tx, ty = h.enemy_target(side)
                h.dim_hitbox(me, {
                    panel_x = tx,
                    panel_y = ty,
                    element = 4, -- wood
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.wood,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = if s.step_n >= s.max_steps then 3 else 1,
                })
                local cx, cy = field.center(tx, ty)
                h.dim_effect(Vec3.new(cx, cy, 0), FX.puff, side)
                battle.play_sound(SFX.throw)
                if s.step_n >= s.max_steps then
                    h.end_navi(me)
                else
                    me.timer = 6
                end
            elseif s.mode == 5 then
                -- GateMan V1/V2/V3 (`236..238`, AE2E `0x080A198C` + `Atk 0x0E` `0x080B72FC`):
                -- Summons portal (`10-57` anim 0) ahead & dispatches 3 / 4 / 5 soldiers (`10-57` anim 1,
                -- `40`+plus Null, `6`f/panel, despawns on first hit / `Prism`)!
                if s.step_n <= s.max_steps then
                    local sx = me.panel_x + dir
                    if field.valid(sx, me.panel_y) then
                        if s.step_n == 1 then
                            local cx, cy = field.center(sx, me.panel_y)
                            h.dim_effect(Vec3.new(cx, cy, 0), GATEMAN_PORTAL_FX, side)
                        end
                        local sol = battle.spawn(GATEMAN_SOLDIER_KIND)
                        if sol then
                            sol.panel_x, sol.panel_y = sx, me.panel_y
                            sol.alliance, sol.flip = side, me.flip
                            sol.element = 0
                            sol.run_while_dimmed = true
                            sol:set_damage_word(int.u32(me.damage + me.stamina * 0x10000))
                        end
                    end
                    me.timer = if s.step_n == s.max_steps then 34 else 14
                else
                    h.end_navi(me)
                end
            elseif s.mode == 6 then
                -- GateSP: Gate Cannon piercing row blast!
                local tx = math.clamp(me.panel_x + dir, 1, 6)
                h.dim_hitbox(me, {
                    panel_x = tx,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0,
                    region = regions.row,
                    hit_effect = sparks.blast,
                    target = collision.hits_navis,
                    self_type = collision.piercing_break,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.region_effects(tx, me.panel_y, regions.row, side, FX.blast, 0)
                battle.play_sound(SFX.cannon)
                battle.shake_camera(2, 20)
                h.end_navi(me)
            elseif s.mode == 7 then
                -- PlanetMan: 3 elemental planets (Aqua, Fire, Elec) + Wood body!
                local elems = { 2, 1, 3 }
                local el = elems[s.step_n] or 4
                local tx, ty = h.enemy_target(side)
                h.dim_hitbox(me, {
                    panel_x = tx,
                    panel_y = ty,
                    element = el,
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.of_element(el),
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = if s.step_n >= 3 then 3 else 1,
                })
                local cx, cy = field.center(tx, ty)
                h.dim_effect(Vec3.new(cx, cy, 0), FX.blast, side)
                battle.play_sound(SFX.blast)
                if s.step_n >= 3 then
                    h.end_navi(me)
                else
                    me.timer = 9
                end
            elseif s.mode == 8 then
                -- NapalmMan: 3x3 Napalm Bomb 3 panels ahead!
                local tx = math.clamp(me.panel_x + dir * 3, 1, 6)
                h.dim_hitbox(me, {
                    panel_x = tx,
                    panel_y = me.panel_y,
                    element = 1, -- fire
                    z = 0,
                    region = regions.square,
                    hit_effect = sparks.fire,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                field.crack(tx, me.panel_y)
                battle.region_effects(tx, me.panel_y, regions.square, side, FX.blast, 0)
                battle.play_sound(SFX.blast)
                battle.shake_camera(2, 24)
                h.end_navi(me)
            elseif s.mode == 9 then
                -- PharaohMan: Coffin laser sweeping entire row!
                local tx = math.clamp(me.panel_x + dir, 1, 6)
                h.dim_hitbox(me, {
                    panel_x = tx,
                    panel_y = me.panel_y,
                    element = 0,
                    z = 0,
                    region = regions.row,
                    hit_effect = sparks.blast,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.region_effects(tx, me.panel_y, regions.row, side, FX.blast, 0)
                battle.play_sound(SFX.lightning)
                h.end_navi(me)
            elseif s.mode == 10 then
                -- Bass / BassV2 / BassV3: AirBurst barrage across enemy area!
                local tx, ty = h.enemy_target(side)
                if s.step_n % 2 == 0 then
                    local opp_list: { number } = {}
                    for y = 1, 3 do
                        for x = 1, 6 do
                            local p = field.panel(x, y)
                            if p and p.alliance == opp_side and p.kind ~= "missing" then
                                table.insert(opp_list, bit32.bor(x, bit32.lshift(y, 4)))
                            end
                        end
                    end
                    if #opp_list > 0 then
                        local pick = opp_list[(battle.rng_positive() % #opp_list) + 1]
                        tx, ty = bit32.band(pick, 7), bit32.rshift(pick, 4)
                    end
                end
                h.dim_hitbox(me, {
                    panel_x = tx,
                    panel_y = ty,
                    element = 0,
                    z = 0,
                    region = regions.single,
                    hit_effect = sparks.blast,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = if s.step_n >= s.max_steps then 3 else 1,
                })
                local cx, cy = field.center(tx, ty)
                h.dim_effect(Vec3.new(cx, cy, 0), FX.blast, side)
                battle.play_sound(SFX.blast)
                if s.step_n >= s.max_steps then
                    h.end_navi(me)
                else
                    me.timer = 4
                end
            else
                -- 4 Giga Gospel Breaths (`firegspl`, `aquagspl`, `elecgspl`, `woodgspl`, 600 dmg):
                -- Sweeps entire enemy area (`regions.other_area`)!
                local elem = s.param
                local area = regions.other_area[side]
                h.dim_hitbox(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = elem,
                    z = 0,
                    region = area,
                    hit_effect = sparks.of_element(elem),
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                local fx = if elem == 1
                    then FX.flame
                    elseif elem == 2 then FX.aqua
                    elseif elem == 3 then FX.elec
                    else FX.wind
                battle.region_effects(me.panel_x, me.panel_y, area, side, fx, 0)
                battle.play_sound(if elem == 3 then SFX.lightning elseif elem == 2 then SFX.bubble else SFX.flame)
                battle.shake_camera(2, 36)
                h.end_navi(me)
            end
            me:update_sprite_while_dimmed()
        end,
    },
}

local function pack2_hook(mode: number, param: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = h.spawn_navi_ctrl(PACK2_CTRL, user, spec)
        if o then
            local s = o.state :: Pack2State
            s.mode = mode
            s.param = param
        end
        return o
    end
end

local function make_navi_chip(
    code: string,
    elem: ElementName,
    cls: "mega" | "giga",
    rarity: number,
    mb: number,
    damage: number,
    hook: (user: Object, spec: DimmingChipSpec) -> Object?
): Chip
    return {
        codes = { code, "*" },
        element = elem,
        family = "summon",
        class = cls,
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
    heatman = make_navi_chip("H", "fire", "mega", 2, 64, 100, pack2_hook(1, 0)),
    heatmanv2 = make_navi_chip("H", "fire", "mega", 3, 80, 130, pack2_hook(1, 0)),
    heatmanv3 = make_navi_chip("H", "fire", "mega", 4, 96, 160, pack2_hook(1, 0)),
    toadman = make_navi_chip("T", "elec", "mega", 2, 28, 100, pack2_hook(2, 0)),
    toadmanv2 = make_navi_chip("T", "elec", "mega", 3, 48, 140, pack2_hook(2, 0)),
    toadmanv3 = make_navi_chip("T", "elec", "mega", 4, 68, 180, pack2_hook(2, 0)),
    thunman = make_navi_chip("T", "elec", "mega", 2, 30, 80, pack2_hook(3, 0)),
    thunmanv2 = make_navi_chip("T", "elec", "mega", 3, 60, 130, pack2_hook(3, 0)),
    thunmanv3 = make_navi_chip("T", "elec", "mega", 4, 90, 180, pack2_hook(3, 0)),
    snakeman = make_navi_chip("S", "wood", "mega", 2, 25, 30, pack2_hook(4, 0)),
    snakemnv2 = make_navi_chip("S", "wood", "mega", 3, 50, 40, pack2_hook(4, 0)),
    snakemnv3 = make_navi_chip("S", "wood", "mega", 4, 75, 50, pack2_hook(4, 0)),
    gateman = make_navi_chip("G", "null", "mega", 2, 24, 40, pack2_hook(5, 3)),
    gatemanv2 = make_navi_chip("G", "null", "mega", 3, 40, 40, pack2_hook(5, 4)),
    gatemanv3 = make_navi_chip("G", "null", "mega", 4, 56, 40, pack2_hook(5, 5)),
    gatesp = make_navi_chip("G", "null", "mega", 4, 50, 300, pack2_hook(6, 0)),
    planetmn = make_navi_chip("P", "wood", "mega", 4, 64, 70, pack2_hook(7, 0)),
    plnetmnv2 = make_navi_chip("P", "wood", "mega", 4, 80, 80, pack2_hook(7, 0)),
    plnetmnv3 = make_navi_chip("P", "wood", "mega", 4, 96, 90, pack2_hook(7, 0)),
    napalmmn = make_navi_chip("N", "fire", "mega", 4, 48, 220, pack2_hook(8, 0)),
    naplmmnv2 = make_navi_chip("N", "fire", "mega", 4, 64, 240, pack2_hook(8, 0)),
    naplmmnv3 = make_navi_chip("N", "fire", "mega", 4, 80, 260, pack2_hook(8, 0)),
    pharoman = make_navi_chip("P", "null", "mega", 4, 32, 240, pack2_hook(9, 0)),
    pharomnv2 = make_navi_chip("P", "null", "mega", 4, 48, 270, pack2_hook(9, 0)),
    pharomnv3 = make_navi_chip("P", "null", "mega", 4, 64, 300, pack2_hook(9, 0)),
    bass = make_navi_chip("F", "null", "mega", 4, 96, 50, pack2_hook(10, 8)),
    bassv2 = make_navi_chip("F", "null", "mega", 4, 96, 60, pack2_hook(10, 10)),
    bassv3 = make_navi_chip("X", "null", "mega", 4, 96, 70, pack2_hook(10, 12)),
    -- 4 Giga Gospel Breath Chips (IDs 261..264)
    firegspl = make_navi_chip("X", "fire", "giga", 4, 96, 600, pack2_hook(11, 1)),
    aquagspl = make_navi_chip("X", "aqua", "giga", 4, 96, 600, pack2_hook(11, 2)),
    elecgspl = make_navi_chip("X", "elec", "giga", 4, 96, 600, pack2_hook(11, 3)),
    woodgspl = make_navi_chip("X", "wood", "giga", 4, 96, 600, pack2_hook(11, 4)),
}
