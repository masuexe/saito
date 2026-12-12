--!strict
-- EXE1 Navi chips (ROM-verified frame timings against `AREE` / `AREJ`):
--   - `Roll` (`0x0A0`, code R): `Dim1E_Roll` (`0x0809A28C`) + `Act30_RollSummon` (`0x08067BAC`) + `Eff32_RollHeart` (`0x08080094`).
--     60/80/100 Null melee hit at frame 100 of slap barrage + 30/50/80 HP heal (`Roll_HealTable = [30, 50, 80]`).
--   - `GutsMan` (`0x0A3`, code G): `Dim07_GutsMan` (`0x08098AC0`) + `Act19_GutsManSummon` (`0x080603B4`) + `Atk0E_GutsWave` (`0x08070800`).
--     Cracks all solid enemy panels + 3 rows of marching 40/70/100 Null shockwaves (`1` column per `15`f, `32`f lifetime).

local dimming_chips = require("@exelib/dimming")
local collision = require("../rules/collision")
local hitbox = require("../lib/hitbox")
local sparks = require("../lib/sparks")
local regions = require("@exelib/regions")

local ROLL_SPRITE = asset.sprite("roll")
local ROLL_HEART_SPRITE = asset.sprite("roll-heart")
local WARP_BEAM_SPRITE = asset.sprite("warp-beam")
local HIT_SPARK_SPRITE = asset.sprite("hit-spark")
local GUTSMAN_SPRITE = asset.sprite("gutsman")
local GUTSWAVE_SPRITE = asset.sprite("guts-wave")

local APPEAR_SOUND = asset.sound("navi-appear")
local RESTORE_SOUND = asset.sound("appear")
local SMASH_SOUND = asset.sound("gutsman-smash")
local WAVE_SOUND = asset.sound("shockwave")
local HIT_SOUND = asset.sound("hit")
local WARP_SOUND = asset.sound("warp")

local warp_out_fx = new.effect { id = "roll-warp-out", sprite = WARP_BEAM_SPRITE, anim = 0, palette = 0, steps = 4 }
local warp_in_fx = new.effect { id = "roll-warp-in", sprite = WARP_BEAM_SPRITE, anim = 1, palette = 0, steps = 4 }
local slap_spark_fx = new.effect { id = "roll-slap-spark", sprite = HIT_SPARK_SPRITE, anim = 0, palette = 0, steps = 10 }

local function find_opponent(side: number): Object?
    return battle.player(1 - side)
end

local function is_panel_solid(x: number, y: number): boolean
    local p = field.panel(x, y)
    if not p then
        return false
    end
    return p.kind ~= "broken" and p.kind ~= "missing"
end

-- Marching GutsWave (`Atk0E_GutsWave`, `AREE 0x08070800`):
-- `00-73` anim 0 (`32`f total, faces left -> `set_flip(alliance ^ 1)`), spawns next column at frame `15`,
-- stops on OOB or broken panel.
type WaveState = { timer: number, damage: number }

local guts_wave_kind: Kind
guts_wave_kind = new.kind {
    id = "navis/guts-wave",
    pool = "attack",
    state = { timer = "u16", damage = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        local st = me.state :: WaveState
        if l == "destroy" then
            me:free()
            return
        end
        if l == "init" then
            if not is_panel_solid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0)
            me.sprite:load(GUTSWAVE_SPRITE)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(bit32.bxor(me.alliance, 1))
            me.sprite:set_animation(0)
            me.visible = true
            battle.play_sound(WAVE_SOUND)
            hitbox.spawn(me, {
                panel_x = me.panel_x,
                panel_y = me.panel_y,
                element = 0,
                z = 0,
                region = regions.single,
                hit_effect = sparks.plain,
                target = collision.ally_and_obstacle,
                self_type = collision.attack,
                damage = st.damage,
                hit_mod = 2,
            }, true)
            st.timer = 0
            me:set_lifecycle("update")
            return
        end
        me.sprite:step()
        st.timer += 1
        if st.timer == 15 then
            local facing = if me.alliance == 0 then 1 else -1
            local nx = me.panel_x + facing
            if nx >= 1 and nx <= 6 and is_panel_solid(nx, me.panel_y) then
                local next_wave = battle.spawn(guts_wave_kind, Vec3.zero)
                if next_wave then
                    next_wave.alliance = me.alliance
                    next_wave.panel_x = nx
                    next_wave.panel_y = me.panel_y
                    next_wave.run_while_dimmed = true
                    ;(next_wave.state :: WaveState).damage = st.damage
                end
            end
        end
        if st.timer >= 32 then
            me:set_lifecycle("destroy")
        end
    end,
}

-- Roll controller (`Act30_RollSummon` `0x08067BAC` + `Dim1E_Roll` `0x0809A28C` + `Eff32_RollHeart` `0x08080094`):
--   Phase 0: `anim 2` (3f warp-in) -> `anim 0` (40f pose)
--   Phase 1: 1-column warp steps (`anim 5` + warp_out_fx + SFX 0xA8 -> move -> `anim 4` + warp_in_fx + 2f)
--   Phase 2: `anim 3` slap barrage (`100`f total; visual spark + SFX 0x6F every 8f -> single hit at frame 100)
--   Phase 3: `anim 6` victory pose (`40`f) -> `anim 1` warp-out (`3`f) -> `20`f -> restore MegaMan + SFX 0x92
--   Phase 4: `15`f wait -> falling `roll-heart` (`00-c7`, z = 144 -> 0 at 4 px/f = 36f) -> heal by tier + SFX 0x72 + `heal` fx -> `60`f -> undim
type RollState = {
    user: Object?,
    damage: number,
    heal: number,
    stage: number,
    tx: number,
    ty: number,
    slap_count: number,
    heart_z: number,
}

local HEART_START_Z = 144 * 0x1_0000
local HEART_FALL_SPEED = 4 * 0x1_0000

local roll_ctrl = new.kind {
    id = "navis/roll-controller",
    pool = "effect",
    state = {
        user = "object",
        damage = "u16",
        heal = "u16",
        stage = "u8",
        tx = "u8",
        ty = "u8",
        slap_count = "u16",
        heart_z = "i32",
    },
    update = dimming_chips.phases {
        name = "Roll",
        effect = function(me: Object)
            local st = me.state :: RollState
            local facing = if me.alliance == 0 then 1 else -1
            if me.phase_init == 0 then
                local user = st.user
                local sx, sy = if me.alliance == 0 then 2 else 5, 2
                if user and user.active then
                    sx, sy = user.panel_x, user.panel_y
                    dimming.hide_user(user)
                end
                me.sprite:load(ROLL_SPRITE)
                me.sprite.shadow = "ground"
                me.sprite:set_flip(me.alliance)
                me.sprite:set_animation(2)
                me.visible = true
                me.panel_x, me.panel_y = sx, sy
                local cx, cy = field.center(sx, sy)
                me.pos = Vec3.new(cx, cy, 0)
                battle.play_sound(APPEAR_SOUND)
                st.stage = 0
                st.slap_count = 0
                me.timer = 0
                me.phase_init = 4
            end

            local stage = st.stage
            me.sprite:step()
            me.timer += 1

            if stage == 0 then
                -- anim 2 (3f warp-in)
                if me.timer >= 3 then
                    me.sprite:set_animation(0)
                    me.timer = 0
                    st.stage = 1
                end
            elseif stage == 1 then
                -- anim 0 (40f idle pose), then pick target tile (enemy_x - facing, enemy_y)
                if me.timer >= 40 then
                    local target = find_opponent(me.alliance)
                    if target and target.active then
                        st.tx = math.clamp(target.panel_x - facing, 1, 6)
                        st.ty = target.panel_y
                        me.timer = 0
                        st.stage = 2
                    else
                        me.sprite:set_animation(1)
                        me.timer = 0
                        st.stage = 7
                    end
                end
            elseif stage == 2 then
                -- Check if arrived at (tx, ty); otherwise start 1-column warp-out step
                if me.panel_x == st.tx and me.panel_y == st.ty then
                    me.sprite:set_animation(3)
                    me.timer = 0
                    st.slap_count = 0
                    st.stage = 5
                else
                    me.sprite:set_animation(5)
                    battle.effect(me.pos, warp_out_fx, me.alliance)
                    battle.play_sound(WARP_SOUND)
                    me.timer = 0
                    st.stage = 3
                end
            elseif stage == 3 then
                -- Wait 4f warp-out, advance 1 column (or snap directly when |dx| <= 1)
                if me.timer >= 4 then
                    local dx = st.tx - me.panel_x
                    if math.abs(dx) <= 1 then
                        me.panel_x, me.panel_y = st.tx, st.ty
                    else
                        me.panel_x += if dx > 0 then 1 else -1
                    end
                    local cx, cy = field.center(me.panel_x, me.panel_y)
                    me.pos = Vec3.new(cx, cy, 0)
                    me.sprite:set_animation(4)
                    battle.effect(me.pos, warp_in_fx, me.alliance)
                    me.timer = 0
                    st.stage = 4
                end
            elseif stage == 4 then
                -- Wait 3f anim 4 + 2f settle (`0x08067D12`)
                if me.timer >= 5 then
                    me.timer = 0
                    st.stage = 2
                end
            elseif stage == 5 then
                -- 100f slap barrage (`0x08067D7A..0x08067E10`): spark + SFX 0x6F every 8f, single hit at frame 100
                st.slap_count += 1
                if st.slap_count % 8 == 0 and st.slap_count < 100 then
                    local target = find_opponent(me.alliance)
                    local hit_x = me.panel_x + facing
                    if target and target.active and target.panel_x == hit_x and target.panel_y == me.panel_y then
                        local tx, ty = field.center(hit_x, me.panel_y)
                        local jx = ((st.slap_count // 8) % 3 - 1) * 4 * 0x1_0000
                        local jz = (15 + ((st.slap_count // 8) % 2) * 8) * 0x1_0000
                        battle.effect(Vec3.new(tx + jx, ty, jz), slap_spark_fx, 0)
                        battle.play_sound(HIT_SOUND)
                    end
                end
                if st.slap_count >= 100 then
                    local hit_x = me.panel_x + facing
                    if hit_x >= 1 and hit_x <= 6 then
                        hitbox.spawn(me, {
                            panel_x = hit_x,
                            panel_y = me.panel_y,
                            element = 0,
                            z = 0,
                            region = regions.single,
                            hit_effect = sparks.plain,
                            target = collision.ally_and_obstacle,
                            self_type = collision.attack,
                            damage = st.damage,
                            hit_mod = 2,
                        }, true)
                    end
                    me.sprite:set_animation(6)
                    me.timer = 0
                    st.stage = 6
                end
            elseif stage == 6 then
                -- anim 6 victory pose held 40f (`0x08067E08`)
                if me.timer >= 40 then
                    me.sprite:set_animation(1)
                    me.timer = 0
                    st.stage = 7
                end
            elseif stage == 7 then
                -- anim 1 warp-out (3f), hide Roll, wait 20f -> restore MegaMan + SFX 0x92
                if me.timer == 3 then
                    me.visible = false
                elseif me.timer >= 23 then
                    local user = st.user
                    if user and user.active then
                        dimming.show_user(user)
                        battle.play_sound(RESTORE_SOUND)
                    end
                    me.timer = 0
                    st.stage = 8
                end
            elseif stage == 8 then
                -- 15f pause before falling heart (`Dim1E_Roll` / `Eff32_RollHeart`)
                if me.timer >= 15 then
                    local user = st.user
                    if user and user.active then
                        me.sprite:load(ROLL_HEART_SPRITE)
                        me.sprite.shadow = "with_sprite"
                        me.sprite:set_flip(0)
                        me.sprite:set_animation(0)
                        st.heart_z = HEART_START_Z
                        local p = user.pos
                        me.pos = Vec3.new(p.x, p.y, st.heart_z)
                        me.visible = true
                        me.timer = 0
                        st.stage = 9
                    else
                        me.visible = false
                        dimming_chips.done(me)
                    end
                end
            elseif stage == 9 then
                -- Falling heart (`z = 144 -> 0` at `4` px/f = 36f)
                local user = st.user
                st.heart_z -= HEART_FALL_SPEED
                if user and user.active then
                    local p = user.pos
                    me.pos = Vec3.new(p.x, p.y, math.max(st.heart_z, 0))
                end
                if st.heart_z <= 0 then
                    me.visible = false
                    if user and user.active then
                        user:heal(st.heal, true)
                    end
                    me.timer = 0
                    st.stage = 10
                end
            else
                -- 60f post-heal hold (`Dim1E_Roll`), then undim
                if me.timer >= 60 then
                    me.visible = false
                    dimming_chips.done(me)
                end
            end
        end,
    },
}

-- GutsMan controller (`Act19_GutsManSummon` `0x080603B4` + `Dim07_GutsMan` `0x08098AC0`):
--   Phase 0: `anim 2` (8f warp-in) -> `anim 0` (45f idle pose)
--   Phase 1: `anim 3` (`49`f slam; keyframe `0x01` impact at frame `26` -> shake 100f, crack enemy panels, SFX 0x7E,
--            spawn 3 marching `guts_wave_kind` at `(col + facing, 1..3)` if front panel is solid)
--   Phase 2: `anim 4` (`9`f recovery) -> hold `120`f (or `60`f if front panel broken) while waves march across
--   Phase 3: `anim 1` (`6`f warp-out) -> hide -> `60`f -> restore MegaMan + SFX 0x92 -> undim
type GutsState = {
    user: Object?,
    damage: number,
    stage: number,
    hold_ticks: number,
}

local guts_ctrl = new.kind {
    id = "navis/gutsman-controller",
    pool = "effect",
    state = { user = "object", damage = "u16", stage = "u8", hold_ticks = "u16" },
    update = dimming_chips.phases {
        name = "GutsMan",
        effect = function(me: Object)
            local st = me.state :: GutsState
            local facing = if me.alliance == 0 then 1 else -1
            if me.phase_init == 0 then
                local user = st.user
                local hx, hy = if me.alliance == 0 then 2 else 5, 2
                if user and user.active then
                    hx, hy = user.panel_x, user.panel_y
                    dimming.hide_user(user)
                end
                me.sprite:load(GUTSMAN_SPRITE)
                me.sprite.shadow = "ground"
                me.sprite:set_flip(bit32.bxor(me.alliance, 1))
                me.sprite:set_animation(2)
                me.visible = true
                me.panel_x, me.panel_y = hx, hy
                local cx, cy = field.center(hx, hy)
                me.pos = Vec3.new(cx, cy, 0)
                battle.play_sound(APPEAR_SOUND)
                st.stage = 0
                st.hold_ticks = 120
                me.timer = 0
                me.phase_init = 4
            end

            local stage = st.stage
            me.sprite:step()
            me.timer += 1

            if stage == 0 then
                -- anim 2 (8f warp-in)
                if me.timer >= 8 then
                    me.sprite:set_animation(0)
                    me.timer = 0
                    st.stage = 1
                end
            elseif stage == 1 then
                -- anim 0 (45f idle pose, `0x08060470`)
                if me.timer >= 45 then
                    me.sprite:set_animation(3)
                    me.timer = 0
                    st.stage = 2
                end
            elseif stage == 2 then
                -- anim 3 (49f slam windup); keyframe 0x01 fist impact at frame 26 (`0x080604C2`)
                if me.timer == 26 then
                    local front_x = me.panel_x + facing
                    if front_x >= 1 and front_x <= 6 and is_panel_solid(front_x, me.panel_y) then
                        battle.shake_camera(2, 100)
                        battle.play_sound(SMASH_SOUND)
                        for y = 1, 3 do
                            for x = 1, 6 do
                                local p = field.panel(x, y)
                                if p and p.alliance ~= me.alliance and is_panel_solid(x, y) then
                                    field.crack(x, y)
                                end
                            end
                            local wave = battle.spawn(guts_wave_kind, Vec3.zero)
                            if wave then
                                wave.alliance = me.alliance
                                wave.panel_x = front_x
                                wave.panel_y = y
                                wave.run_while_dimmed = true
                                ;(wave.state :: WaveState).damage = st.damage
                            end
                        end
                        st.hold_ticks = 120
                    else
                        st.hold_ticks = 60
                    end
                elseif me.timer >= 49 then
                    me.sprite:set_animation(4)
                    me.timer = 0
                    st.stage = 3
                end
            elseif stage == 3 then
                -- anim 4 (9f recovery, `0x08060550`)
                if me.timer >= 9 then
                    me.timer = 0
                    st.stage = 4
                end
            elseif stage == 4 then
                -- Hold 120f (or 60f if front panel broken) while marching waves finish (`0x08060562`)
                if me.timer >= st.hold_ticks then
                    me.sprite:set_animation(1)
                    me.timer = 0
                    st.stage = 5
                end
            else
                -- anim 1 (6f warp-out) -> hide -> 60f (`0x0806058E`) -> restore MegaMan + SFX 0x92 -> undim
                if me.timer == 6 then
                    me.visible = false
                elseif me.timer >= 66 then
                    local user = st.user
                    if user and user.active then
                        dimming.show_user(user)
                        battle.play_sound(RESTORE_SOUND)
                    end
                    me.visible = false
                    dimming_chips.done(me)
                end
            end
        end,
    },
}

local function summon(kind: Kind, code: string, rarity: number, damage: number, heal: number?): ChipSpec
    return {
        codes = { code },
        element = "null",
        family = "summon",
        class = "mega",
        rarity = rarity,
        mb = 0,
        damage = damage,
        hit_param = 0,
        lockout = 16,
        slot_in_limit = 0,
        flags = { "dimming", "has_damage", "navi" },
        navi = function(user: Object, spec: DimmingChipSpec): Object?
            local o = dimming_chips.spawn(kind, user, spec, true)
            if o then
                local st = o.state :: { user: Object?, damage: number }
                st.user = user
                st.damage = bit32.band(spec.damage, 0xFFFF)
                if heal then
                    (o.state :: RollState).heal = heal
                end
            end
            return o
        end,
    }
end

return {
    roll = summon(roll_ctrl, "R", 2, 60, 30),
    roll2 = summon(roll_ctrl, "R", 3, 80, 50),
    roll3 = summon(roll_ctrl, "R", 4, 100, 80),
    gutsman = summon(guts_ctrl, "G", 2, 40),
    gutsman2 = summon(guts_ctrl, "G", 3, 70),
    gutsman3 = summon(guts_ctrl, "G", 4, 100),
}
