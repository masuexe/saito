--!strict

local dimming_chips = require("@exelib/dimming")
local kinds = require("./hole_summon_kinds")

local LAVADRAG_SPRITE = asset.sprite("lavadrag") -- `"04-27"` (`Act[0x58]` `0x080A4F24`)
local GODSTONE_SPRITE = asset.sprite("godstone") -- `"0c-39"`
local OLDWOOD_SPRITE = asset.sprite("oldwood") -- `"0c-3c"`
local WARP_BEAM_SPRITE = asset.sprite("navi-warp-beam") -- `"14-0e"` (`Eff5B`)
local LAVADRAG_SPLASH_FX = new.effect { sprite = asset.sprite("lavadrag-splash"), anim = 0, palette = 0, steps = 16 } -- Eff00[0x4C] `10-61`
local AURA_BLOCK_FX = new.effect { sprite = asset.sprite("aura-block"), anim = 0, palette = 0, steps = 10 } -- `14-0c` anim 0
local WARP_OUT_FX = new.effect { sprite = WARP_BEAM_SPRITE, anim = 1, palette = 0, steps = 8 }
local WARP_IN_FX = new.effect { sprite = WARP_BEAM_SPRITE, anim = 0, palette = 0, steps = 4 }
local TRANSFORM_SOUND = asset.sound("appear") -- SFX `0x92`
local FADE_SOUND = asset.sound("fade") -- SFX `0x93`
local PRISM_LAND_SOUND = asset.sound("prism-land") -- SFX `0x7E`
local FIZZLE_SHOT_SOUND = asset.sound("charge-shot") -- SFX `0x7F`
local SUMMON_SEED_SOUND = asset.sound("summon-seed") -- SFX `0x78`
local GUARD_CLANG_SOUND = asset.sound("guard-clang") -- SFX `0x112` (summon hole fizzle)
local FLAME_SOUND = asset.sound("flamethrower") -- AE2E Act58_LavaDrag: SFX `0x82`

type HoleSummonState = {
    bonus: number,
    mode: number,
    stage: number,
    tx: number,
    ty: number,
    wave_seq: number,
    sfx_t: number,
    panel_count: number,
    panel_idx: number,
    user_hidden: boolean,
    targets: { number },
}

local HOLE_SUMMON_CTRL = new.kind {
    id = "field/hole-summon-controller",
    pool = "effect",
    state = {
        bonus = "u16",
        mode = "u8",
        stage = "u8",
        tx = "i8",
        ty = "i8",
        wave_seq = "u8",
        sfx_t = "u8",
        panel_count = "u8",
        panel_idx = "u8",
        user_hidden = "bool",
        targets = "u8[18]",
    },
    update = dimming_chips.phases {
        name = "HoleSummon",
        undim = function(me: Object)
            local s = me.state :: HoleSummonState
            if s.user_hidden then
                local user = me.related1 or battle.player(me.alliance)
                if user then
                    dimming.show_user(user)
                end
                s.user_hidden = false
            end
            dimming.undim_screen(me)
        end,
        effect = function(me: Object)
            local s = me.state :: HoleSummonState
            if me.phase_init == 0 then
                local user = me.related1 or battle.player(me.alliance)
                local dir = if me.alliance == 0 then 1 else -1
                s.tx = (if user then user.panel_x else me.panel_x) + dir
                s.ty = if user then user.panel_y else me.panel_y
                s.stage = 0
                s.wave_seq = 0
                s.sfx_t = 0
                s.panel_count = 0
                s.panel_idx = 0
                s.user_hidden = false
                -- Shared `DimChip3E`/`3F`/`40`: hide MegaMan + spawn `Eff5B` warp-out beam, wait `30`f.
                if user then
                    dimming.hide_user(user)
                    s.user_hidden = true
                    local fx = battle.effect(Vec3.new(user.pos.x, user.pos.y, int.i32(user.pos.z + 0x10_0000)), WARP_OUT_FX)
                    if fx then
                        fx.run_while_dimmed = true
                    end
                end
                me.timer = 30
                me.phase_init = 4
                return
            end
            -- Tick LavaDrag repeated flame SFX every 15f during the 90f breath (`0x080A506E..0x080A507C`).
            if s.mode == 1 and s.stage == 13 then
                s.sfx_t += 1
                if s.sfx_t >= 15 then
                    s.sfx_t = 0
                    battle.play_sound(FLAME_SOUND)
                end
            elseif (s.stage == 20 or s.stage == 30) and me.visible then
                -- AE2E `Act5A` (`0x080A573A`) / `Act5B` (`0x080A590A`): 32f mosaic + alpha fade-in (`31..0`).
                local m = math.floor(math.max(0, me.timer - 1) / 2)
                me.sprite.mosaic = if m > 0 then m else nil
                me.sprite.alpha = if m > 0 then (16 - m) else nil
            elseif (s.stage == 25 or s.stage == 34) and me.visible then
                -- AE2E `Act5A` / `Act5B` (`0x080A59C0`): 32f mosaic + alpha fade-out (`0..31`).
                local elapsed = 32 - me.timer
                local m = math.floor(math.max(0, elapsed) / 2)
                me.sprite.mosaic = if m > 0 then m else nil
                me.sprite.alpha = math.max(1, 16 - m)
            end
            if me.visible then
                me:update_sprite_while_dimmed()
            end
            me.timer -= 1
            if me.timer > 0 then
                return
            end
            local word = dimming_chips.damage_plus(me, s.bonus)
            local dmg = bit32.band(word, 0xFFFF)
            local stam = bit32.rshift(word, 16)

            if s.stage == 0 then
                -- Spawn falling `Atk98` seed (`0c-0e`, `z = 256 -> 0` at `8 px/f` for `32`f) + `SFX 0x78`!
                battle.play_sound(SUMMON_SEED_SOUND)
                local seed = battle.spawn(kinds.SUMMON_SEED_KIND)
                if seed then
                    seed.panel_x, seed.panel_y = s.tx, s.ty
                    seed.alliance, seed.flip = me.alliance, me.flip
                    seed.run_while_dimmed = true
                end
                s.stage = 1
                me.timer = 32
                return
            elseif s.stage == 1 then
                -- AE2E `Atk98` (`0x080B9B14`): MUST be an in-bounds, UNOCCUPIED HOLE (`not field.solid` and no actor/obstacle)!
                if not kinds.hole_unoccupied(s.tx, s.ty) then
                    battle.play_sound(GUARD_CLANG_SOUND)
                    local cx, cy = field.center(s.tx, s.ty)
                    local fx = battle.effect(Vec3.new(cx, cy, 0), AURA_BLOCK_FX)
                    if fx then
                        fx.run_while_dimmed = true
                    end
                    s.stage = 90
                    me.timer = 30
                    return
                end
                -- Summon actor directly on `(tx, ty)`!
                me.panel_x, me.panel_y = s.tx, s.ty
                me:set_coordinates_from_panel()
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                me.visible = true
                local sp = me.sprite
                if s.mode == 1 then
                    -- AE2E `Act58_LavaDrag` (`0x080A4F4A..0x080A4FF4`): `04-27` (`SpriteNoShadow`), `anim 1` (`19`f emerge),
                    -- `Eff00[0x4C]` (`10-61` lava splash), `SFX 0x92`, hold `40`f (`0x28`).
                    sp:load(LAVADRAG_SPRITE)
                    sp.shadow = "with_sprite"
                    sp:set_flip(bit32.bxor(me.alliance, 1))
                    me.anim, me.anim_loaded = 1, 0xFF
                    local fx = battle.effect(me.pos, LAVADRAG_SPLASH_FX)
                    if fx then
                        fx.run_while_dimmed = true
                    end
                    battle.play_sound(TRANSFORM_SOUND)
                    s.stage = 10
                    me.timer = 40
                elseif s.mode == 2 then
                    -- AE2E `Act5A_GodStone`: spawn BOTH `0c-3a` portals immediately at `(tx, ty - 1)` & `(tx, ty + 1)`,
                    -- fading in with `32`f mosaic+alpha alongside `Act5A`!
                    sp:load(GODSTONE_SPRITE)
                    sp.shadow = "ground"
                    sp:set_flip(bit32.bxor(me.alliance, 1))
                    me.anim, me.anim_loaded = 0, 0xFF
                    sp.mosaic = 15
                    sp.alpha = 1
                    battle.play_sound(FADE_SOUND)
                    s.wave_seq = 0
                    for _, py_off in { -1, 1 } do
                        local pt = battle.spawn(kinds.GODSTONE_PORTAL_KIND)
                        if pt then
                            pt.panel_x = s.tx
                            pt.panel_y = s.ty + py_off
                            pt.alliance, pt.flip = me.alliance, me.flip
                            pt.related1 = me
                            pt.run_while_dimmed = true
                        end
                    end
                    s.stage = 20
                    me.timer = 32
                else
                    -- AE2E `Act5B_OldWood`: `32`f mosaic+alpha fade-in, `40`f hold, THEN collect enemy solid panels!
                    sp:load(OLDWOOD_SPRITE)
                    sp.shadow = "ground"
                    sp:set_flip(bit32.bxor(me.alliance, 1))
                    me.anim, me.anim_loaded = 0, 0xFF
                    sp.mosaic = 15
                    sp.alpha = 1
                    battle.play_sound(FADE_SOUND)
                    s.stage = 30
                    me.timer = 32
                end
                me:update_sprite_while_dimmed()
                return
            elseif s.stage == 10 then
                -- LavaDrag: open mouth `anim 2` (`7`f)
                me.anim, me.anim_loaded = 2, 0xFF
                s.stage = 11
                me.timer = 7
                me:update_sprite_while_dimmed()
                return
            elseif s.stage == 11 then
                -- LavaDrag: wait `2`f for `anim 3` completion before starting breath + towers!
                me.anim, me.anim_loaded = 3, 0xFF
                s.stage = 12
                me.timer = 2
                me:update_sprite_while_dimmed()
                return
            elseif s.stage == 12 then
                -- LavaDrag (`0x080A5158`): start `10-62` flame breath + `SFX 0x82`, and spawn `Atk97(sub=3)` FireTowers
                -- ONLY on solid panels in columns ahead of `(tx, ty)` occupied by an opposing actor!
                battle.play_sound(FLAME_SOUND)
                s.sfx_t = 0
                local flame = battle.spawn(kinds.LAVADRAG_FLAME_KIND, me.pos)
                if flame then
                    flame.related1 = me
                    flame.alliance, flame.flip = me.alliance, me.flip
                    flame.timer = 95
                    flame.run_while_dimmed = true
                    me.related2 = flame
                end
                local opp_side = bit32.bxor(me.alliance, 1)
                local dir = if me.alliance == 0 then 1 else -1
                local col = s.tx + dir
                while col >= 1 and col <= 6 do
                    for py = 3, 1, -1 do
                        if field.solid(col, py) and kinds.opp_actor_on_panel(opp_side, col, py) then
                            local tw = battle.spawn(kinds.LAVADRAG_TOWER_KIND)
                            if tw then
                                tw.panel_x, tw.panel_y = col, py
                                tw.alliance, tw.flip = me.alliance, me.flip
                                tw.element = 1 -- Fire
                                tw:set_damage_word(word)
                                tw.run_while_dimmed = true
                            end
                        end
                    end
                    col += dir
                end
                s.stage = 13
                me.timer = 90
                return
            elseif s.stage == 13 then
                -- Explicitly destroy attached flame breath before closing mouth (`anim 4`).
                local flame = me.related2
                if flame and flame.active then
                    flame.visible = false
                    flame:set_lifecycle("destroy")
                end
                me.related2 = nil
                me.anim, me.anim_loaded = 4, 0xFF
                s.stage = 14
                me.timer = 46
                me:update_sprite_while_dimmed()
                return
            elseif s.stage == 14 then
                -- Submerge into lava `anim 5` (`12`f, `0x080A50B6`)
                me.anim, me.anim_loaded = 5, 0xFF
                s.stage = 15
                me.timer = 12
                me:update_sprite_while_dimmed()
                return
            elseif s.stage == 15 then
                me.visible = false
                s.stage = 90
                me.timer = 30
                return
            elseif s.stage == 20 then
                -- GodStone: finish 32f fade-in -> hold 40f
                me.sprite.mosaic = nil
                me.sprite.alpha = nil
                s.stage = 21
                me.timer = 40
                return
            elseif s.stage == 21 then
                -- GodStone: begin Wave 1 (`anim 1` 35f slam on portals, trigger at tick 30)
                s.wave_seq = 1
                s.stage = 22
                me.timer = 30
                return
            elseif s.stage == 22 then
                -- GodStone wave trigger (tick 30 of slam): check solid `(tx, ty + 1)` or `(tx, ty - 1)`!
                local has_solid_neighbor = (field.valid(s.tx, s.ty + 1) and field.solid(s.tx, s.ty + 1))
                    or (field.valid(s.tx, s.ty - 1) and field.solid(s.tx, s.ty - 1))
                if not has_solid_neighbor then
                    battle.play_sound(FIZZLE_SHOT_SOUND)
                else
                    battle.play_sound(PRISM_LAND_SOUND)
                    battle.shake_camera(2, 30)
                    local opp_side = bit32.bxor(me.alliance, 1)
                    local panels_list: { number } = {}
                    for py = 1, 3 do
                        for px = 1, 6 do
                            local p = field.panel(px, py)
                            if p and p.alliance == opp_side then
                                table.insert(panels_list, bit32.bor(px, bit32.lshift(py, 4)))
                            end
                        end
                    end
                    for i = #panels_list, 2, -1 do
                        local j = (battle.rng() % i) + 1
                        panels_list[i], panels_list[j] = panels_list[j], panels_list[i]
                    end
                    local count = math.min(#panels_list, 3 + (battle.rng() % 3))
                    for i = 1, count do
                        local packed = panels_list[i]
                        local rx, ry = bit32.band(packed, 7), bit32.rshift(packed, 4)
                        local rk = battle.spawn(kinds.GODSTONE_ROCK_KIND)
                        if rk then
                            rk.panel_x, rk.panel_y = rx, ry
                            rk.alliance, rk.flip = me.alliance, me.flip
                            rk.element = 0
                            rk:set_damage_word(word)
                            rk.run_while_dimmed = true
                        end
                    end
                end
                if s.wave_seq < 3 then
                    -- `60`f gap + `30`f next slam = `90`f wave period!
                    s.stage = 23
                    me.timer = 60
                else
                    -- After Wave 3 trigger: hold `120`f before `32`f fade-out!
                    s.stage = 24
                    me.timer = 120
                end
                return
            elseif s.stage == 23 then
                s.wave_seq += 1
                s.stage = 22
                me.timer = 30
                return
            elseif s.stage == 24 then
                s.stage = 25
                me.timer = 32
                return
            elseif s.stage == 25 then
                me.sprite.mosaic = nil
                me.sprite.alpha = nil
                me.visible = false
                s.stage = 90
                me.timer = 30
                return
            elseif s.stage == 30 then
                -- OldWood: finish 32f fade-in -> hold 40f
                me.sprite.mosaic = nil
                me.sprite.alpha = nil
                s.stage = 31
                me.timer = 40
                return
            elseif s.stage == 31 then
                -- OldWood (`Act5B` `0x080A5858`): collect opponent-owned solid panels AFTER `32f + 40f` fade+hold!
                local opp_side = bit32.bxor(me.alliance, 1)
                local list: { number } = {}
                for py = 1, 3 do
                    for px = 1, 6 do
                        local p = field.panel(px, py)
                        if p and p.alliance == opp_side and field.solid(px, py) then
                            table.insert(list, bit32.bor(px, bit32.lshift(py, 4)))
                        end
                    end
                end
                for i = #list, 2, -1 do
                    local j = (battle.rng_positive() % i) + 1
                    list[i], list[j] = list[j], list[i]
                end
                s.panel_count = math.min(#list, 18)
                for i = 1, s.panel_count do
                    s.targets[i] = list[i]
                end
                s.panel_idx = 0
                if s.panel_count > 0 then
                    s.panel_idx = 1
                    local packed = s.targets[1]
                    local px, py = bit32.band(packed, 7), bit32.rshift(packed, 4)
                    local tw = battle.spawn(kinds.OLDWOOD_TOWER_KIND)
                    if tw then
                        tw.panel_x, tw.panel_y = px, py
                        tw.alliance, tw.flip = me.alliance, me.flip
                        tw.element = 4
                        tw:set_damage_word(int.u32(bit32.bor(dmg, bit32.lshift(stam, 16))))
                        tw.run_while_dimmed = true
                    end
                    s.stage = 32
                    me.timer = 15
                else
                    s.stage = 33
                    me.timer = 120
                end
                return
            elseif s.stage == 32 then
                if s.panel_idx < s.panel_count then
                    s.panel_idx += 1
                    local packed = s.targets[s.panel_idx]
                    local px, py = bit32.band(packed, 7), bit32.rshift(packed, 4)
                    local tw = battle.spawn(kinds.OLDWOOD_TOWER_KIND)
                    if tw then
                        tw.panel_x, tw.panel_y = px, py
                        tw.alliance, tw.flip = me.alliance, me.flip
                        tw.element = 4
                        tw:set_damage_word(int.u32(bit32.bor(dmg, bit32.lshift(stam, 16))))
                        tw.run_while_dimmed = true
                    end
                    me.timer = 15
                else
                    -- `15`f after last tower already elapsed -> `120`f hold (`15 + 120 = 135`f total)!
                    s.stage = 33
                    me.timer = 120
                end
                return
            elseif s.stage == 33 then
                s.stage = 34
                me.timer = 32
                return
            elseif s.stage == 34 then
                me.sprite.mosaic = nil
                me.sprite.alpha = nil
                me.visible = false
                s.stage = 90
                me.timer = 30
                return
            elseif s.stage == 90 then
                -- Post-summon / post-fizzle `30`f wait done: show MegaMan + spawn `Eff5B` warp-in beam, wait `30`f!
                local user = me.related1 or battle.player(me.alliance)
                if user then
                    dimming.show_user(user)
                    s.user_hidden = false
                    local fx = battle.effect(Vec3.new(user.pos.x, user.pos.y, int.i32(user.pos.z + 0x10_0000)), WARP_IN_FX)
                    if fx then
                        fx.run_while_dimmed = true
                    end
                end
                s.stage = 91
                me.timer = 30
                return
            else
                me.visible = false
                dimming_chips.done(me)
            end
        end,
    },
}

local function hole_summon_hook(mode: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(HOLE_SUMMON_CTRL, user, spec, true)
        if o then
            local s = o.state :: HoleSummonState
            s.bonus = spec.bonus
            s.mode = mode
        end
        return o
    end
end

local lavadrag: Chip = {
    codes = { "F", "G", "O", "R", "Y", "*" },
    element = "fire",
    family = "summon",
    class = "standard",
    rarity = 4,
    mb = 60,
    damage = 200,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = hole_summon_hook(1),
}
local godstone: Chip = {
    codes = { "E", "I", "L", "Q", "U", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 4,
    mb = 60,
    damage = 150,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = hole_summon_hook(2),
}
local oldwood: Chip = {
    codes = { "C", "M", "S", "T", "W", "*" },
    element = "wood",
    family = "wood",
    class = "standard",
    rarity = 4,
    mb = 60,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "has_damage", "standard_library", "library" },
    dimming = hole_summon_hook(3),
}

return {
    lavadrag = lavadrag,
    godstone = godstone,
    oldwood = oldwood,
}
