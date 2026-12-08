--!strict
-- Shared helpers, effects, sounds, and BN3 ROM-accurate summon lifecycle for EXE3 Navi chips (V1-V5, Giga & PA).
--
-- BN3 ROM Navi Summon Course (`0x0800904E` -> `0x08008F64` -> `0x080090D2` -> `0x080F90CC` -> `0x080091C2` -> `0x080090A8`):
--   1. `DIM`       (20f): darken screen (`0x0800904E`)
--   2. `ANTI_NAVI`      : opponent AntiNavi reversal check (`0x08008F64`, skipped for family-0x0C PAs & BigHeart)
--   3. `NAME`      (60f): chip banner & cut-in window (`0x080090D2`)
--   4. `PRE_WAIT`  (31f): `WarpOutPlayer` (`0x080FE284`, 4f MegaMan shrink-out, no SFX) + `0x1E` wait on empty panel
--   5. `APPEAR`         : Pool-1 Navi Actor materialization (white+alpha / alpha / shader+alpha / beam / sky-drop / sand / bubble) + settle
--   6. `EFFECT`         : Navi attack execution
--   7. `LEAVE`          : Pool-1 Navi Actor departure animation (white+alpha / alpha / shader+alpha / beam / sky-leap / sink)
--   8. `POST_WAIT` (31f): `0x1E` wait after Navi leaves + `WarpInPlayer` (`0x080FE2C2`, immediate `ShowPlayer`)
--   9. `UNDIM`     (20f): brighten screen (`0x080090A8`)

local collision = require("../../rules/collision")
local dimming_chips = require("@exelib/dimming")
local hitbox = require("../../lib/hitbox")
local looks = require("@exelib/looks")
local navi_ctrl = require("@exelib/navi_chips/controller")
local panels = require("@exelib/panels")
local regions = require("@exelib/regions")
local rules_api = require("../../rules/api")
local sparks = require("../../lib/sparks")

local helpers = {}

local DIM, ANTI_NAVI, NAME, PRE_WAIT, APPEAR, EFFECT, LEAVE, POST_WAIT, UNDIM =
    0x0, 0x4, 0x8, 0xC, 0x10, 0x14, 0x18, 0x1C, 0x20

helpers.SOLID_PANEL = 0x10
helpers.OCCUPIED_PANEL = panels.OCCUPIED
helpers.OPP_BODY_MASK = { [0] = 0x0400_0000, [1] = 0x0800_0000 }
helpers.ENEMY_OR_OBJECT_MASK = { [0] = 0x3780_0000, [1] = 0x3B80_0000 }
-- Enemy actors + enemy/neutral obstacles (permits own Navi & own obstacles).
helpers.ENEMY_ACTOR_AND_OBJECT_MASK = { [0] = 0x1580_0000, [1] = 0x2A80_0000 }

-- BN3 CollisionTable row 0x22 (`0x80000095` / `0x40000095`): thrown + piercing + breaking (`BassGS` & `Guardian` retaliation only).
helpers.THROWN_PIERCING_BREAK = new.collision {
    side0 = 0x8000000e,
    side1 = 0x4000000e,
    row_offset = 0xd0,
}

local MEGAMAN_SPRITE = asset.sprite("megaman")
local HIT_SPARKS = asset.sprite("hit-sparks")

helpers.MEGAMAN_SPRITE = MEGAMAN_SPRITE
helpers.FLASHMAN_SPRITE = asset.sprite("flashman")
helpers.BEASTMAN_SPRITE = asset.sprite("beastman")
helpers.BUBBLMAN_SPRITE = asset.sprite("bubble-wrap")
helpers.DESRTMAN_SPRITE = asset.sprite("desrtman")
helpers.PLANTMAN_SPRITE = asset.sprite("plantman")
helpers.FLAMMAN_SPRITE = asset.sprite("flamman")
helpers.DRILLMAN_SPRITE = asset.sprite("drillman")
helpers.GUTSMAN_SPRITE = asset.sprite("gutsman")
helpers.PROTOMAN_SPRITE = asset.sprite("protoman")
helpers.METALMAN_SPRITE = asset.sprite("metalman")
helpers.PUNK_SPRITE = asset.sprite("punk")
helpers.KINGMAN_SPRITE = asset.sprite("kingman")
helpers.MISTMAN_LAMP_SPRITE = asset.sprite("mistman-lamp")
helpers.MISTMAN_SPRITE = asset.sprite("mistman")
helpers.MIST_CLOUD_SPRITE = asset.sprite("mist-cloud")
helpers.BOWLMAN_SPRITE = asset.sprite("bowlman")
helpers.DARKMAN_SPRITE = asset.sprite("darkman")
helpers.DARKHOLE_SPRITE = asset.sprite("dark-hole")
helpers.JAPANMAN_SPRITE = asset.sprite("japanman")
helpers.ROLL_SPRITE = asset.sprite("roll")
helpers.ROLL_SPARKLE_SPRITE = asset.sprite("roll-sparkle")
helpers.ROLL_ATTACK_SPRITE = asset.sprite("roll-attack")
helpers.ROLL_HEART_SPRITE = asset.sprite("roll-heart")
helpers.ROLL_BIGHEART_SPRITE = asset.sprite("roll-bigheart")
helpers.SHOCKWAVE_SPRITE = asset.sprite("shockwave")
helpers.ROPE_VINE_SPRITE = asset.sprite("rope-vine")
helpers.BUBBLMAN_DROP_SPRITE = asset.sprite("bubblman-drop")
helpers.FIRE_PILLAR_SPRITE = asset.sprite("fire-pillar")
helpers.DRILL_BOULDER_SPRITE = asset.sprite("drill-boulder")
helpers.KINGMAN_WAVE_SPRITE = asset.sprite("kingman-wave")
helpers.PUNK_BIG_BALL_SPRITE = asset.sprite("punk-big-ball")
helpers.PUNK_ROLLER_SPRITE = asset.sprite("punk-roller")

helpers.FIRE_FX = new.effect { sprite = HIT_SPARKS, anim = 2, palette = 0, steps = 16 }
helpers.AQUA_FX = new.effect { sprite = HIT_SPARKS, anim = 3, palette = 0, steps = 14 }
helpers.ELEC_FX = new.effect { sprite = HIT_SPARKS, anim = 4, palette = 0, steps = 14 }
helpers.WOOD_FX = new.effect { sprite = HIT_SPARKS, anim = 5, palette = 0, steps = 16 }
helpers.WOOD_VINES_FX = new.effect { sprite = asset.sprite("wood-vines"), anim = 0, palette = 0, steps = 27 }
helpers.PLANT_LEAF_FX = new.effect { sprite = helpers.PLANTMAN_SPRITE, anim = 6, palette = 0, steps = 25 }
helpers.HEAVY_FX = new.effect { sprite = HIT_SPARKS, anim = 8, palette = 0, steps = 10 }
helpers.BREAK_FX = new.effect { sprite = HIT_SPARKS, anim = 1, palette = 0, steps = 12 }
helpers.SLASH_FX = new.effect { sprite = asset.sprite("sword-slash"), anim = 0, palette = 0, steps = 15 }
helpers.BIG_SLASH_FX = new.effect { sprite = asset.sprite("big-slash"), anim = 0, palette = 0, steps = 15 }
helpers.BEAST_CLAW_FX = new.effect { sprite = helpers.BEASTMAN_SPRITE, anim = 10, palette = 0, steps = 13 }
helpers.BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 18 }
helpers.IMPACT_FX = new.effect { sprite = asset.sprite("impact"), anim = 0, palette = 0, steps = 18 }
helpers.BURST_FX = new.effect { sprite = asset.sprite("burst"), anim = 0, palette = 0, steps = 14 }
helpers.PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 12 }
helpers.DUST_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 14 }
helpers.HEAL_FX = new.effect { sprite = asset.sprite("heal"), anim = 0, palette = 0, steps = 16 }
helpers.FLASH_FX = new.effect { sprite = asset.sprite("pink-flash"), anim = 1, palette = 0, steps = 10 }
helpers.BUBBLE_FX = new.effect { sprite = asset.sprite("bubble"), anim = 0, palette = 0, steps = 12 }
helpers.TARGET_FX = new.effect { sprite = HIT_SPARKS, anim = 0, palette = 0, steps = 14 }
helpers.CONFUSE_FX = new.effect { sprite = asset.sprite("confusion"), anim = 0, palette = 0, steps = 16 }
helpers.BLIND_FX = new.effect { sprite = asset.sprite("blindness"), anim = 0, palette = 0, steps = 16 }
helpers.WARP_OUT_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 0, palette = 0, steps = 4 }
helpers.WARP_IN_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 1, palette = 0, steps = 4 }
helpers.GUTS_WARP_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 2, palette = 0, steps = 4 }
helpers.CLAW_OUT_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 4, palette = 0, steps = 4 }
helpers.CLAW_IN_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 5, palette = 0, steps = 4 }
helpers.ROLL_SPARKLE_FX = new.effect { sprite = helpers.ROLL_SPARKLE_SPRITE, anim = 0, palette = 0, steps = 16 }
helpers.ROLL_ATTACK_FX = new.effect { sprite = helpers.ROLL_ATTACK_SPRITE, anim = 0, palette = 0, steps = 15 }
helpers.ROLL_LASH_1_FX = new.effect { sprite = helpers.ROLL_ATTACK_SPRITE, anim = 1, palette = 0, steps = 30 }
helpers.ROLL_LASH_3_FX = new.effect { sprite = helpers.ROLL_ATTACK_SPRITE, anim = 1, palette = 0, steps = 90 }
helpers.MIST_CLOUD_FX = new.effect { sprite = helpers.MIST_CLOUD_SPRITE, anim = 0, palette = 0, steps = 24 }
helpers.FIRE_PILLAR_FX = new.effect { sprite = helpers.FIRE_PILLAR_SPRITE, anim = 0, palette = 0, steps = 20 }
helpers.KINGMAN_WAVE_FX = new.effect { sprite = helpers.KINGMAN_WAVE_SPRITE, anim = 0, palette = 0, steps = 20 }
helpers.BUBBL_RISE_1_FX = new.effect { sprite = helpers.BUBBLMAN_SPRITE, anim = 7, palette = 0, steps = 15 }
helpers.BUBBL_RISE_2_FX = new.effect { sprite = helpers.BUBBLMAN_SPRITE, anim = 8, palette = 0, steps = 10 }
helpers.BUBBL_RISE_3_FX = new.effect { sprite = helpers.BUBBLMAN_SPRITE, anim = 9, palette = 0, steps = 6 }
helpers.BUBBL_DROP_FX = new.effect { sprite = helpers.BUBBLMAN_DROP_SPRITE, anim = 0, palette = 0, steps = 25 }
helpers.GROUND_CRACK_FX = new.effect { sprite = asset.sprite("ground-crack"), anim = 0, palette = 0, steps = 22 }
helpers.DRILL_DIRT_1_FX = new.effect { sprite = helpers.DRILLMAN_SPRITE, anim = 6, palette = 0, steps = 17 }
helpers.DRILL_DIRT_2_FX = new.effect { sprite = helpers.DRILLMAN_SPRITE, anim = 7, palette = 0, steps = 6 }

helpers.APPEAR_SOUND = asset.sound("appear")
helpers.FADE_SOUND = asset.sound("fade")
helpers.FLASHMAN_FLASH_SOUND = asset.sound("flashman-flash")
helpers.SWING_SOUND = asset.sound("big-sword-swing")
helpers.SWORD_SOUND = asset.sound("sword-swing")
helpers.WARP_SOUND = asset.sound("warp")
helpers.BLAST_SOUND = asset.sound("hit-bomb")
helpers.SPREADER_SOUND = asset.sound("spreader")
helpers.DAMAGE_SOUND = asset.sound("damage")
helpers.CRACK_SOUND = asset.sound("panel-crack")
helpers.CRACK_SHOT_SOUND = asset.sound("crack-shot")
helpers.SHOCKWAVE_SOUND = asset.sound("shockwave")
helpers.RECOVER_SOUND = asset.sound("sfx-recover")
helpers.BUBBLE_SOUND = asset.sound("bubble")
helpers.BUBBLE_EMERGE_SOUND = asset.sound("bubblman-emerge")
helpers.BUBBLE_POP_SOUND = asset.sound("bubble-pop")
helpers.THROW_SOUND = asset.sound("obstacle-throw")
helpers.BURST_SOUND = asset.sound("burst")
helpers.CONFUSE_SOUND = asset.sound("confusion")
helpers.ARRIVE_SOUND = asset.sound("arrive")
helpers.CANNON_SOUND = asset.sound("cannon")
helpers.VINES_SOUND = asset.sound("vines")
helpers.CLAW_SOUND = asset.sound("claw")
helpers.MIST_STRIKE_SOUND = asset.sound("mist-strike")
helpers.ROLL_FLY_SOUND = asset.sound("roll-fly")
helpers.BOWL_PIN_SOUND = asset.sound("bowl-pin")
helpers.BOWL_ROLL_SOUND = asset.sound("bowl-roll")
helpers.BOWL_STRIKE_SOUND = asset.sound("bowl-strike")
helpers.SAND_EMERGE_SOUND = asset.sound("sand-emerge")
helpers.GAUGE_FULL_SOUND = asset.sound("gauge-full")
helpers.DRILL_SPIN_SOUND = asset.sound("drill-spin")
helpers.DRILL_ERUPT_SOUND = asset.sound("drill-erupt")
helpers.BOULDER_LAND_SOUND = asset.sound("boulder-land")
helpers.BOULDER_HIT_SOUND = asset.sound("boulder-hit")
helpers.DASH_SOUND = asset.sound("dash")
helpers.CHECKMATE_SOUND = asset.sound("checkmate")
helpers.DARK_HOLE_SOUND = asset.sound("dark-hole")
helpers.DARK_BAT_SOUND = asset.sound("dark-bat")
helpers.SPEAR_FLURRY_SOUND = asset.sound("spear-flurry")
helpers.SPEAR_FINISH_SOUND = asset.sound("spear-finish")
helpers.PUNK_ROLL_SOUND = asset.sound("punk-roll")

-- =============================================================================
-- MegaMan Warp-Out / Warp-In Effect (`0x080FE284` / `0x080FE2C2`):
--   - `WarpOutPlayer` (`0x080FE284` -> `Effect #0` row `0x1A` `0x080EDBF0`):
--     Immediately hides MegaMan (`0x0800137E`) and plays `00-00` `anim 0x0A` for
--     3 visible frames (`0x080EDD2C` + `0x080EDD56` step twice on init) in his
--     active Style palette.
--   - `WarpInPlayer` (`0x080FE2C2` -> `0x080013A8` + `Effect #0` row `0x1B` `0x080EDBF4`):
--     Immediately restores MegaMan (`0x080013A8`); row `0x1B` (`00-00` `anim 0x09`,
--     1-step reaction frame) steps twice on init and frees itself on the same tick.
-- =============================================================================
local WARP_OUT_STEPS = 2

local function warp_out_tick(me: Object)
    local navi = me.related1
    if not navi then
        me.visible = false
        me:set_lifecycle("destroy")
        return
    end
    local is_player = looks.actor_type(navi.identity) == "player"
    if me.phase_init == 0 then
        if is_player then
            dimming.hide_user(navi)
        else
            dimming.hide_actor(navi)
        end
        me.phase_init = 4
    end
    if me.sprite.steps >= (if is_player then WARP_OUT_STEPS else 1) then
        me.visible = false
        me:set_lifecycle("destroy")
        return
    end
    me:update_sprite_while_dimmed()
end

local NAVI_WARP_KIND = new.kind {
    id = "navis/megaman-warp",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            local navi = me.related1
            if navi and looks.actor_type(navi.identity) == "player" then
                local sprite = me.sprite
                looks.load_like(sprite, navi)
                sprite.shadow = "with_sprite"
                looks.copy(sprite, navi.sprite, "palette")
                sprite:set_flip(bit32.bxor(navi.alliance, navi.flip))
                me.pos = navi.pos
                me.visible = true
                me.anim = 0x0A
                me.anim_loaded = 0xFF
            end
            me:set_lifecycle("update")
            warp_out_tick(me)
        elseif l == "update" then
            warp_out_tick(me)
        else
            me:free()
        end
    end,
}

function helpers.warp_user(user: Object, out: boolean)
    local is_player = looks.actor_type(user.identity) == "player"
    if not out then
        if is_player then
            dimming.show_user(user)
        else
            dimming.show_actor(user)
        end
        return
    end
    -- ROM `WarpOutPlayer` (`0x080FE284`): unconditionally hides the user and spawns
    -- `Effect #0` row `0x1A`. Do not gate on `user.visible`, which reflects
    -- `local_side`'s presentation flag (`Sight::ByViewer`) and is false whenever
    -- side 1 has Invis / side 0 is Blind or on a blink-off frame.
    local o = battle.spawn(NAVI_WARP_KIND, Vec3.zero)
    if o then
        o.alliance = user.alliance
        o.flip = user.flip
        o.related1 = user
        o.run_while_dimmed = true
    else
        if is_player then
            dimming.hide_user(user)
        else
            dimming.hide_actor(user)
        end
    end
end

function helpers.dim_effect(pos: Vec3, effect: Effect, flip: number?): Object?
    local fx = battle.effect(pos, effect, flip)
    if fx then
        fx.run_while_dimmed = true
    end
    return fx
end

function helpers.dim_region_effects(x: number, y: number, region: Region, side: number, effect: Effect, z: number?)
    battle.region_effects(x, y, region, side, effect, z)
end

function helpers.dim_hitbox(owner: Object, spec: HitboxSpec)
    hitbox.dim(owner, spec)
end

-- =============================================================================
-- Paired EffectObj Synced Overlay Helper (`Eff[0x26]`, `Eff[0x2B]`, `Eff[0x0B]`, `Eff[0x1E]`)
-- =============================================================================
export type SyncOverlayOpts = {
    dx: number?,
    dy: number?,
    dz: number?,
    flip: number?,
    fixed_anim: number?,
    palette: number?,
    alpha_only: boolean?,
    shadow: ("with_sprite" | "ground" | "hidden")?,
    under_objects: boolean?,
}

type SyncOverlayState = {
    anim_offset: number,
    fixed_anim: number,
    use_fixed_anim: boolean,
    dx: number,
    dy: number,
    dz: number,
    override_flip: number,
    has_override_flip: boolean,
    alpha_only: boolean,
}

local function sync_overlay_step(me: Object)
    local parent = me.related1
    if parent == nil or not parent.active then
        me.visible = false
        me:free()
        return
    end
    local s = me.state :: SyncOverlayState
    local pp = parent.pos
    me.pos = Vec3.new(int.i32(pp.x + s.dx), int.i32(pp.y + s.dy), int.i32(pp.z + s.dz))
    me.visible = parent.visible
    if s.has_override_flip then
        me.sprite:set_flip(s.override_flip)
    else
        looks.copy(me.sprite, parent.sprite, "hflip")
    end
    me.sprite.alpha = parent.sprite.alpha
    if not s.alpha_only then
        me.sprite.white = parent.sprite.white
        me.sprite.color_shader = parent.sprite.color_shader
    end
    local target_anim = if s.use_fixed_anim then s.fixed_anim else (parent.anim + s.anim_offset)
    if target_anim ~= me.anim then
        me.anim = target_anim
        me.anim_loaded = 0xFF
    end
    if me.visible then
        me:update_sprite_while_dimmed()
    end
end

local SYNCED_OVERLAY_KIND = new.kind {
    id = "navis/synced-overlay",
    pool = "effect",
    state = {
        anim_offset = "i16",
        fixed_anim = "i16",
        use_fixed_anim = "bool",
        dx = "i32",
        dy = "i32",
        dz = "i32",
        override_flip = "u8",
        has_override_flip = "bool",
        alpha_only = "bool",
    },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me:set_lifecycle("update")
            sync_overlay_step(me)
        elseif l == "update" then
            sync_overlay_step(me)
        else
            me:free()
        end
    end,
}

function helpers.spawn_synced_overlay(
    parent: Object,
    sprite: SpriteAsset,
    anim_offset: number,
    opts: SyncOverlayOpts?
): Object?
    local o = battle.spawn(SYNCED_OVERLAY_KIND, parent.pos)
    if not o then
        return nil
    end
    local cfg: SyncOverlayOpts = opts or {}
    local sp = o.sprite
    sp:load(sprite)
    sp.shadow = cfg.shadow or "with_sprite"
    sp.under_objects = cfg.under_objects == true
    if cfg.palette ~= nil then
        sp.palette = cfg.palette
    end
    o.alliance = parent.alliance
    o.related1 = parent
    o.run_while_dimmed = true
    local s = o.state :: SyncOverlayState
    s.anim_offset = anim_offset
    s.use_fixed_anim = cfg.fixed_anim ~= nil
    s.fixed_anim = cfg.fixed_anim or 0
    s.dx = cfg.dx or 0
    s.dy = cfg.dy or 0
    s.dz = cfg.dz or 0
    s.has_override_flip = cfg.flip ~= nil
    s.override_flip = cfg.flip or 0
    s.alpha_only = cfg.alpha_only == true
    if s.has_override_flip then
        sp:set_flip(s.override_flip)
    else
        looks.copy(sp, parent.sprite, "hflip")
    end
    local init_anim = if s.use_fixed_anim then s.fixed_anim else (parent.anim + anim_offset)
    o.anim, o.anim_loaded = init_anim, 0xFF
    return o
end

-- =============================================================================
-- BN3 Navi Dimming Controller Phases (`helpers.navi_phases`)
-- =============================================================================
export type NaviCourseSpec = {
    name: string,
    no_anti_navi: boolean?,
    user_stays: boolean?,
    no_user_panel_abort: boolean?,
    check_spawn: ((me: Object) -> boolean)?,
    user_returned: boolean?,
    plain_show_user: boolean?,
    pre_wait: number?,
    post_wait: number?,
    appear: ((me: Object) -> boolean)?,
    effect: (me: Object) -> (),
    leave: ((me: Object) -> boolean)?,
}

-- ROM `0x08008EF0(x, y, side)`: returns false when any live opponent actor occupies `(x, y)`.
function helpers.panel_free_of_opp_actors(x: number, y: number, side: number): boolean
    for _, opp in battle.alive_actors(bit32.bxor(side, 1)) do
        local ox, oy = field.panel_at(opp.pos.x, opp.pos.y, opp.alliance)
        if (ox == x and oy == y) or (opp.panel_x == x and opp.panel_y == y) then
            return false
        end
    end
    return true
end

local function anti_navi_waits(side: number): boolean
    local trap = battle.linked(bit32.bxor(side, 1)).chip
    return trap ~= nil and trap.trap == "anti_navi"
end

local function show_navi_name(me: Object, in_block: boolean)
    if not dimming.telop_running(me, nil) then
        return
    end
    local user = dimming.user(me.alliance)
    if user and user.hp == 0 then
        me:set_action(UNDIM)
        return
    end
    if in_block and anti_navi_waits(me.alliance) then
        me:set_action(ANTI_NAVI)
        return
    end
    me:set_action(PRE_WAIT)
end

function helpers.navi_phases(spec: NaviCourseSpec): (me: Object) -> ()
    local in_block = not spec.no_anti_navi
    local pre_wait = spec.pre_wait or 0x1E
    local post_wait = spec.post_wait or 0x1E
    return function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if me.related2 ~= nil then
                me:set_lifecycle("update")
                me:set_action(PRE_WAIT)
                return
            end
            dimming.begin(me)
        elseif l == "update" then
            local a = me.action
            if a == DIM then
                dimming.dim_screen(me)
            elseif a == ANTI_NAVI then
                if in_block then
                    local prev_action, prev_side = me.action, me.alliance
                    navi_ctrl.anti_navi(me, true)
                    if me.action ~= prev_action and me.alliance ~= prev_side then
                        rules_api.suppress_navrcycl()
                    end
                else
                    me:set_action(NAME)
                end
            elseif a == NAME then
                show_navi_name(me, in_block)
            elseif a == PRE_WAIT then
                if me.related2 ~= nil then
                    local user = me.related1 or battle.player(me.alliance)
                    if user then
                        me.panel_x, me.panel_y = user.panel_x, user.panel_y
                    end
                    if spec.check_spawn then
                        if not spec.check_spawn(me) then
                            me:set_action(POST_WAIT)
                            return
                        end
                    elseif not spec.user_stays and not spec.no_user_panel_abort then
                        if not helpers.panel_free_of_opp_actors(me.panel_x, me.panel_y, me.alliance) then
                            me:set_action(POST_WAIT)
                            return
                        end
                    end
                    me:set_action(if spec.appear then APPEAR else EFFECT)
                    return
                end
                if me.phase_init == 0 then
                    me.visible = false
                    local user = me.related1 or battle.player(me.alliance)
                    if user then
                        me.panel_x, me.panel_y = user.panel_x, user.panel_y
                        if not spec.user_stays then
                            helpers.warp_user(user, true)
                        end
                    end
                    me.timer = pre_wait
                    me.phase_init = 4
                    return
                end
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t <= 0 then
                    -- ROM `0x08008EA0` / `0x08008EBC`: abort straight to POST_WAIT if blocked by an opponent actor!
                    if spec.check_spawn then
                        if not spec.check_spawn(me) then
                            me:set_action(POST_WAIT)
                            return
                        end
                    elseif not spec.user_stays and not spec.no_user_panel_abort then
                        if not helpers.panel_free_of_opp_actors(me.panel_x, me.panel_y, me.alliance) then
                            me:set_action(POST_WAIT)
                            return
                        end
                    end
                    me:set_action(if spec.appear then APPEAR else EFFECT)
                end
            elseif a == APPEAR then
                local appear_fn = spec.appear
                if not appear_fn then
                    me:set_action(EFFECT)
                    return
                end
                local done = appear_fn(me)
                if done and me.action == APPEAR then
                    me:set_action(EFFECT)
                end
            elseif a == EFFECT then
                spec.effect(me)
            elseif a == LEAVE then
                local leave_fn = spec.leave
                if not leave_fn then
                    me.visible = false
                    me.sprite.white = false
                    me.sprite.alpha = nil
                    me.sprite.mosaic = nil
                    me.sprite.color_shader = 0
                    me:set_action(POST_WAIT)
                    return
                end
                local done = leave_fn(me)
                if done and me.action == LEAVE then
                    me.visible = false
                    me.sprite.white = false
                    me.sprite.alpha = nil
                    me.sprite.mosaic = nil
                    me.sprite.color_shader = 0
                    me:set_action(POST_WAIT)
                end
            elseif a == POST_WAIT then
                if me.phase_init == 0 then
                    me.visible = false
                    me.sprite.white = false
                    me.sprite.alpha = nil
                    me.sprite.mosaic = nil
                    me.sprite.color_shader = 0
                    me.timer = post_wait
                    me.phase_init = 4
                    return
                end
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t <= 0 then
                    local user = me.related1 or battle.player(me.alliance)
                    if user then
                        if spec.user_returned or spec.plain_show_user then
                            dimming.show_user(user)
                        else
                            helpers.warp_user(user, false)
                        end
                    end
                    me:set_action(UNDIM)
                end
            elseif a == UNDIM then
                if me.related2 ~= nil then
                    me.visible = false
                    me:free()
                    return
                end
                dimming.undim_screen(me)
            else
                error(string.format("%s's controller: action %#x reads past its table", spec.name, a))
            end
        else
            me.visible = false
            me.sprite.white = false
            me.sprite.alpha = nil
            me.sprite.mosaic = nil
            me.sprite.color_shader = 0
            if me.related2 ~= nil then
                me:free()
                return
            end
            local user = me.related1 or battle.player(me.alliance)
            if user then
                dimming.show_user(user)
            end
            dimming.finish(me)
        end
    end
end

-- Advance directly to post-summon wait (used when Navi is already hidden or aborts in 0f).
function helpers.done_navi(me: Object)
    me.visible = false
    me.sprite.white = false
    me.sprite.alpha = nil
    me.sprite.mosaic = nil
    me.sprite.color_shader = 0
    me:set_action(POST_WAIT)
end

function helpers.abort_navi(me: Object)
    helpers.done_navi(me)
end

-- Transition from `EFFECT` (or `APPEAR`) into the Navi's `LEAVE` departure animation.
function helpers.end_navi(me: Object)
    me:set_action(LEAVE)
end

-- Materialize the summoned Navi sprite on the user's panel (without touching MegaMan if already warped out).
function helpers.begin_navi(
    me: Object,
    sprite: SpriteAsset,
    anim: number?,
    face_right_in_rom: boolean?,
    shadow_on: boolean?,
    no_sound: boolean?,
    start_z: number?,
    keep_user_shown: boolean?
)
    local user = me.related1 or battle.player(me.alliance)
    if user then
        if not keep_user_shown then
            dimming.hide_user(user)
        end
        me.panel_x, me.panel_y = user.panel_x, user.panel_y
    end
    local s = me.sprite
    s:load(sprite)
    s.shadow = if shadow_on then "ground" else "with_sprite"
    s.palette = 0
    s.white = false
    s.alpha = nil
    s.mosaic = nil
    s.color_shader = 0
    s:set_flip(if face_right_in_rom then me.alliance else bit32.bxor(me.alliance, 1))
    me:set_coordinates_from_panel()
    me.pos = Vec3.new(me.pos.x, me.pos.y, start_z or 0)
    me.visible = true
    me.anim = anim or 0
    me.anim_loaded = 0xFF
    if not no_sound then
        battle.play_sound(helpers.APPEAR_SOUND)
    end
end

-- Check whether the user's panel is solid (ROM `IsPanelSolid` 0x0800BF4A).
function helpers.user_panel_solid(me: Object): boolean
    return field.solid(me.panel_x, me.panel_y)
end

-- Reposition the summoned Navi to panel (px, py) on the ground (or at z).
function helpers.move_navi(me: Object, px: number, py: number, z: number?)
    if field.valid(px, py) then
        me.panel_x, me.panel_y = px, py
        me:set_coordinates_from_panel()
        me.pos = Vec3.new(me.pos.x, me.pos.y, z or 0)
    end
end

-- Switch the summoned Navi's animation cleanly.
function helpers.set_navi_anim(me: Object, anim: number)
    me.anim = anim
    me.anim_loaded = 0xFF
end

-- =============================================================================
-- BN3 ROM-Verified Navi Appear (`State 0x00`) & Leave (`State 0x08`) Presets
-- (`0x08002AF0` = `sprite_setAlpha`, `0x08002B30` = `sprite_clearAlpha`,
--  `0x08002C00` = `sprite_forceWhitePalette`, `0x08002C28` = `sprite_clearWhitePalette`,
--  `0x08002D18` = `sprite_setColorShader`)
-- =============================================================================

-- Standard 38-tick semi-transparent alpha fade-in + idle settle (`6t` alpha `0,3,6,9,12,15` -> `32t` opaque `anim 0`):
-- MistMan (`0x080CC898`), BowlMan (`0x080CDE70`), DarkMan (`0x080D1DF4`), JapanMan (`0x080D39E4`), Punk (`0x080C9CA0`), PrixPowr (`0x080D4BB4`).
function helpers.appear_alpha(
    sprite: SpriteAsset,
    face_right_in_rom: boolean?,
    on_tick: ((me: Object, t: number) -> ())?,
    shadow_on: boolean?
): (me: Object) -> boolean
    return function(me: Object): boolean
        if me.phase_init == 0 then
            helpers.begin_navi(me, sprite, 0, face_right_in_rom, if shadow_on then true else false)
            me.sprite.alpha = 0
            me.timer = 0
            me.phase_init = 4
        end
        local t = me.timer
        if t < 6 then
            me.sprite.alpha = t * 3
        elseif t == 6 then
            me.sprite.alpha = nil
        end
        if on_tick then
            on_tick(me, t)
        end
        me:update_sprite_while_dimmed()
        me.timer = t + 1
        if me.timer >= 38 then
            me.sprite.alpha = nil
            return true
        end
        return false
    end
end

-- FlashMan (`0x080B6790`):
--   - Checks solid panel at T=0 (0f abort if hole!).
--   - `t = 0..3`: pure white silhouette (`0x08002C00`) + alpha `0, 4, 8, 12` (`0x08002AF0`).
--   - `t = 4..7`: opaque pure white silhouette (`0x08002B30`, 4 frames).
--   - `t = 8..39`: full-color `anim 0` (`0x08002C28`) with `4, 2, 3` neon bulb palette cycle (`0x080B61A0`) = 40t.
function helpers.appear_flashman(): (me: Object) -> boolean
    return function(me: Object): boolean
        if me.phase_init == 0 then
            local user = me.related1 or battle.player(me.alliance)
            if user then
                me.panel_x, me.panel_y = user.panel_x, user.panel_y
            end
            if not helpers.user_panel_solid(me) then
                helpers.abort_navi(me)
                return false
            end
            helpers.begin_navi(me, helpers.FLASHMAN_SPRITE, 0, false, true)
            me.sprite.white = true
            me.sprite.alpha = 0
            me.timer = 0
            me.phase_init = 4
        end
        local t = me.timer
        if t < 4 then
            me.sprite.white = true
            me.sprite.alpha = t * 4
        elseif t == 4 then
            me.sprite.white = true
            me.sprite.alpha = nil
        elseif t == 8 then
            me.sprite.white = false
            me.sprite.palette = 0
        elseif t >= 9 then
            local dt = (t - 9) % 9
            me.sprite.palette = if dt < 4 then 0 elseif dt < 6 then 1 else 2
        end
        me:update_sprite_while_dimmed()
        me.timer = t + 1
        if me.timer >= 40 then
            me.sprite.white = false
            me.sprite.alpha = nil
            me.sprite.palette = 0
            return true
        end
        return false
    end
end

-- FlashMan departure (`0x080B69D0..0x080B6A48`):
--   - `t = 0..3`: 4t opaque pure white (`0x08002C00`)
--   - `t = 4..9`: 6t pure white + alpha `16, 13, 10, 7, 4, 1` (`0x08002AF0`)
--   - `t = 10..21`: hide (`0x08002B30`) + 11t post-hide wait = 22t.
function helpers.leave_flashman(): (me: Object) -> boolean
    return function(me: Object): boolean
        if me.phase_init == 0 then
            me.sprite.white = true
            me.sprite.alpha = nil
            me.timer = 0
            me.phase_init = 4
        end
        local t = me.timer
        if t >= 4 and t < 10 then
            me.sprite.white = true
            me.sprite.alpha = 16 - (t - 4) * 3
        elseif t == 10 then
            me.visible = false
            me.sprite.white = false
            me.sprite.alpha = nil
            me.sprite.palette = 0
        end
        if me.visible then
            me:update_sprite_while_dimmed()
        end
        me.timer = t + 1
        return me.timer >= 22
    end
end

-- Color-shader + semi-transparent alpha fade-in:
--   FlamMan (`0x080C6114`: `shift = 5`, `6t` alpha + `0t` hold + `32t` shader = `38t`)
--   Bass / Bass+ / BassGS / Serenade (`0x080D25F8`: `shift = 10`, `6t` alpha + `11t` hold + `32t` shader = `49t`)
function helpers.appear_shader(
    sprite: SpriteAsset,
    shift: number,
    alpha_ticks: number,
    hold_ticks: number,
    fade_ticks: number,
    on_tick: ((me: Object, t: number) -> ())?,
    shadow_on: boolean?
): (me: Object) -> boolean
    local total = alpha_ticks + hold_ticks + fade_ticks
    local fade_start = alpha_ticks + hold_ticks
    return function(me: Object): boolean
        if me.phase_init == 0 then
            helpers.begin_navi(me, sprite, 0, false, if shadow_on == nil then true else shadow_on)
            me.sprite.alpha = 0
            me.sprite.color_shader = bit32.lshift(0x1F, shift)
            me.timer = 0
            me.phase_init = 4
        end
        local t = me.timer
        if t < alpha_ticks then
            me.sprite.alpha = math.min(15, t * 3)
        elseif t == alpha_ticks then
            me.sprite.alpha = nil
        end
        if t >= fade_start then
            local lvl = math.clamp(0x1F - (t - fade_start), 0, 0x1F)
            me.sprite.color_shader = bit32.lshift(lvl, shift)
        end
        if on_tick then
            on_tick(me, t)
        end
        me:update_sprite_while_dimmed()
        me.timer = t + 1
        if me.timer >= total then
            me.sprite.alpha = nil
            me.sprite.color_shader = 0
            return true
        end
        return false
    end
end

-- PlantMan (`0x080C2388`): persistent `Eff[0x15]` (`08-04 anim 6`, `flip = 0`) leaf-whirl aura through attack ->
-- 25t -> solid check (`end_navi` to LEAVE on hole) -> 32t green shader fade-in (`with_sprite`) = 57t.
local PLANT_LEAF_AURA_KIND = new.kind {
    id = "navis/plantman-leaf-aura",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        local parent = me.related1
        if l == "init" then
            if battle.over() or parent == nil or not parent.active then
                me:free()
                return
            end
            local sp = me.sprite
            sp:load(helpers.PLANTMAN_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(0)
            me.anim, me.anim_loaded = 6, 0xFF
            me:set_coordinates_from_panel()
            me.visible = true
            me:set_lifecycle("update")
            me:update_sprite_while_dimmed()
        elseif l == "update" then
            if battle.over() or parent == nil or not parent.active or parent.action >= 0x1C then
                me.visible = false
                me:free()
                return
            end
            me.panel_x, me.panel_y = parent.panel_x, parent.panel_y
            me:set_coordinates_from_panel()
            if parent.action >= 0x18 then
                me.sprite.alpha = parent.sprite.alpha
                me.sprite.color_shader = parent.sprite.color_shader
            end
            me:update_sprite_while_dimmed()
        else
            me:free()
        end
    end,
}

function helpers.appear_plantman(): (me: Object) -> boolean
    return function(me: Object): boolean
        if me.phase_init == 0 then
            local user = me.related1 or battle.player(me.alliance)
            if user then
                me.panel_x, me.panel_y = user.panel_x, user.panel_y
            end
            me.visible = false
            local aura = battle.spawn(PLANT_LEAF_AURA_KIND, Vec3.zero)
            if aura then
                aura.panel_x, aura.panel_y = me.panel_x, me.panel_y
                aura.alliance = me.alliance
                aura.flip = 0
                aura.related1 = me
                aura.run_while_dimmed = true
            end
            me.timer = 0
            me.phase_init = 4
        end
        local t = me.timer
        if t == 25 then
            if not helpers.user_panel_solid(me) then
                helpers.end_navi(me)
                return false
            end
            helpers.begin_navi(me, helpers.PLANTMAN_SPRITE, 0, false, false)
            me.sprite.color_shader = bit32.lshift(0x1F, 5)
        elseif t > 25 then
            local lvl = math.clamp(0x1F - (t - 25), 0, 0x1F)
            me.sprite.color_shader = bit32.lshift(lvl, 5)
        end
        if me.visible then
            me:update_sprite_while_dimmed()
        end
        me.timer = t + 1
        if me.timer >= 57 then
            me.sprite.color_shader = 0
            return true
        end
        return false
    end
end

-- Beam materialization (`14-09` anim 1 + `0x92` + settle): ProtoMan (`1+30`), DeltaRay (`1+60`).
function helpers.appear_beam(sprite: SpriteAsset, settle_ticks: number, init_anim: number?): (me: Object) -> boolean
    local total = 1 + settle_ticks
    return function(me: Object): boolean
        if me.phase_init == 0 then
            helpers.begin_navi(me, sprite, init_anim or 4, false, true)
            helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), helpers.WARP_IN_FX)
            me.timer = 0
            me.phase_init = 4
        elseif me.timer == 1 then
            helpers.set_navi_anim(me, 0)
        end
        me:update_sprite_while_dimmed()
        me.timer += 1
        return me.timer >= total
    end
end

-- BeastMan (`0x080BADBC`): solid check at T=0 -> 2t invisible beam (`t=0,1`) + 22t visible `anim 0` (`t=2..23`) = 24t.
function helpers.appear_beastman(): (me: Object) -> boolean
    return function(me: Object): boolean
        if me.phase_init == 0 then
            local user = me.related1 or battle.player(me.alliance)
            if user then
                me.panel_x, me.panel_y = user.panel_x, user.panel_y
            end
            if not helpers.user_panel_solid(me) then
                helpers.abort_navi(me)
                return false
            end
            me.visible = false
            local cx, cy = field.center(me.panel_x, me.panel_y)
            helpers.dim_effect(Vec3.new(cx, cy, 0x14_0000), helpers.WARP_IN_FX)
            me.timer = 0
            me.phase_init = 4
        elseif me.timer == 2 then
            helpers.begin_navi(me, helpers.BEASTMAN_SPRITE, 0, false, true)
        end
        if me.visible then
            me:update_sprite_while_dimmed()
        end
        me.timer += 1
        return me.timer >= 24
    end
end

-- MetalMan (`0x080BE2C0`): 3t invisible teleport beam on user's panel before 31t aiming window.
function helpers.appear_metalman(): (me: Object) -> boolean
    return function(me: Object): boolean
        if me.phase_init == 0 then
            local user = me.related1 or battle.player(me.alliance)
            if user then
                me.panel_x, me.panel_y = user.panel_x, user.panel_y
            end
            me.visible = false
            local cx, cy = field.center(me.panel_x, me.panel_y)
            helpers.dim_effect(Vec3.new(cx, cy, 0x20_0000), helpers.WARP_IN_FX)
            me.timer = 0
            me.phase_init = 4
        end
        me.timer += 1
        return me.timer >= 3
    end
end

-- =============================================================================
-- Roll V1-V3 (`0x0DB..0x0DD`) & BigHeart (`0x15A`) Shared Actor `#0x04` (`0x080B6A74`)
-- & `RollHeart` Attack `#0x16` (`0x080D8180`):
--   - Appear (`33t`, `0x080B6B0C`): `10-14` `anim 0` (`shadow = "ground"`, `flip = alliance`),
--     `10-13` sparkle + `0x92`, `17t` even-tick flicker & gray shader fade + `16t` settle.
--   - Target Search (`1t`, `0x080B6F22`): nearest enemy body strictly ahead whose landing
--     panel `(ex - facing, ey)` is free of enemy bodies/objects (allows user panel & holes).
--   - Sky Teleport (`36t`, `0x080B6BF2..CE8`): `6t` `anim 6` + `0x10C` -> `12t` invisible rise
--     (`+15 px/t` to `z = 165`, jittered `10-13` sparkles at `z = 45, 120`) -> `12t` invisible
--     descent above `(stand_x, target_y)` (`-15 px/t`, jittered `10-13` sparkles at `z = 165, 120, 75, 30`)
--     -> `6t` visible `anim 6` + overhead `10-13` sparkle.
--   - Whip Flurry (`52t` / `112t`, `0x080B6CEA..DFE`): `10t` `anim 3` + `10-15` `anim 0` (`15t`) on Roll
--     -> `31t` (`91t` BigHeart) `anim 4` (24f uninterrupted per 3-hit round) + `10-15` `anim 1` (`30t`/`90t`)
--     on Roll, hitting `(panel_x + facing, panel_y)` every `10t` (`collision.attack`, `hit_mod = 3`,
--     `z = 0x14_0000`, `sparks.roll`, NO swing SFX) -> `11t` `anim 5` retract.
--   - Sky-Leap + `RollHeart` (`120t`, `0x080B6E00..F1A` + `0x080D8180..2BC`): `6t` `anim 6` + `0x10C`
--     -> hide & `12t` invisible rise with jittered sparkles -> `11t` wait -> `WarpInPlayer` ->
--     spawn `10-16` (`<300`) / `10-17` (`>=300`) heart at `z = 160` sinking `-3 px/t` for `54t`
--     (jittered sparkles every `10t`), healing raw `player.hp` (`0x080ADA0C`, NO `AntiRecv` hook!)
--     with `0x72` + `0c-06` `heal` while controller waits `91t`.
-- =============================================================================
export type RollCourseState = {
    heal_hp: number,
    home_x: number,
    home_y: number,
    stand_x: number,
    target_y: number,
    sub: number,
    hits_left: number,
    rounds_left: number,
}

local ROLL_STATE_SCHEMA = {
    heal_hp = "u16",
    home_x = "u8",
    home_y = "u8",
    stand_x = "u8",
    target_y = "u8",
    sub = "u8",
    hits_left = "u8",
    rounds_left = "u8",
}

local ROLL_ENEMY_NAVI: { [number]: number } = helpers.OPP_BODY_MASK
local ROLL_OCCUPIED: { [number]: number } = helpers.ENEMY_OR_OBJECT_MASK

local function roll_heart_tick(me: Object)
    if me.action == 0 then
        local t = me.timer + 1
        me.timer = t
        if t % 10 == 0 then
            helpers.dim_effect(battle.jitter(0x10, me.pos), helpers.ROLL_SPARKLE_FX)
        end
        local p = me.pos
        local z_px = (p.z // 0x10000) - 3
        if z_px >= 0 then
            me.pos = Vec3.new(p.x, p.y, int.i32(z_px * 0x10000))
        else
            me.visible = false
            me:set_action(4)
            me.phase = 0
        end
    else
        if me.phase == 0 then
            local player = battle.player(me.alliance) or me.related1
            if player and not player:status("dead") then
                local amt = if me.damage == 0 then player.max_hp else me.damage
                player.hp = math.min(player.hp + amt, player.max_hp)
                battle.play_sound(helpers.RECOVER_SOUND)
                helpers.dim_effect(player.pos, helpers.HEAL_FX)
            end
            me.timer = 60
            me.phase = 4
        else
            local left = me.timer - 1
            me.timer = int.u16(left)
            if left <= 0 then
                me:set_lifecycle("destroy")
                return
            end
        end
    end
    if me.visible then
        me:update_sprite_while_dimmed()
    end
end

local ROLL_HEART_KIND = new.kind {
    id = "navis/roll-heart",
    pool = "attack",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            me.visible = true
            local sprite = me.sprite
            sprite:load(if me.damage >= 300 then helpers.ROLL_BIGHEART_SPRITE else helpers.ROLL_HEART_SPRITE)
            sprite.shadow = "with_sprite"
            sprite.palette = 0
            sprite:set_flip(0)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0xA0_0000)
            me.timer = 0
            me:set_action(0)
            me.phase = 0
            me:set_lifecycle("update")
            roll_heart_tick(me)
        elseif l == "update" then
            roll_heart_tick(me)
        else
            me:free()
        end
    end,
}

local function spawn_roll_heart(owner: Object, hx: number, hy: number, heal_hp: number)
    local o = battle.spawn(ROLL_HEART_KIND, Vec3.zero)
    if o then
        o.panel_x, o.panel_y = hx, hy
        o:set_damage_word(heal_hp)
        o.alliance = owner.alliance
        o.related1 = owner.related1 or battle.player(owner.alliance)
        o.run_while_dimmed = true
    end
end

local function roll_find_target(me: Object): (number, number)
    local found: { number } = panels.filtered_except(me, ROLL_ENEMY_NAVI[me.alliance], 0)
    if #found == 0 then
        return 0, 0
    end
    local occupied = ROLL_OCCUPIED[me.alliance]
    local right = bit32.bxor(me.alliance, me.flip) == 0
    local user = me.related1 or battle.player(me.alliance)
    local candidates: { { number } } = {}
    for _, packed in found do
        local ex: number, ey: number = panels.x(packed), panels.y(packed)
        local ahead = if right then ex > me.panel_x else me.panel_x > ex
        if ahead then
            local lx = ex - me.facing
            if (user ~= nil and lx == user.panel_x and ey == user.panel_y) or field.check(lx, ey, 0, occupied) then
                table.insert(candidates, { lx, ey })
            end
        end
    end
    local bx, by, bdx, bdy = 0, 0, 0xFF, 0xFF
    for _, c in candidates do
        local cx: number, cy: number = c[1], c[2]
        local dx, dy = math.abs(cx - me.panel_x), math.abs(cy - me.panel_y)
        local take = false
        if dx < bdx then
            take = true
        elseif dx == bdx then
            if cy < bdy then
                take = true
            elseif cy == bdy then
                take = cy < by
            end
        end
        if take then
            bx, by, bdx, bdy = cx, cy, dx, dy
        end
    end
    return bx, by
end

local function roll_whip_hit(me: Object)
    local hx = me.panel_x + me.facing
    local hy = me.panel_y
    if field.valid(hx, hy) then
        helpers.dim_hitbox(me, {
            panel_x = hx,
            panel_y = hy,
            element = 0,
            z = 0x14_0000,
            region = regions.single,
            hit_effect = sparks.roll,
            target = collision.hits_navis,
            self_type = collision.attack,
            damage = me.damage,
            stamina = me.stamina,
            hit_mod = 3,
        })
    end
end

function helpers.appear_roll(): (me: Object) -> boolean
    return function(me: Object): boolean
        if me.phase_init == 0 then
            helpers.begin_navi(me, helpers.ROLL_SPRITE, 0, true, true)
            local s = me.state :: RollCourseState
            s.home_x, s.home_y = me.panel_x, me.panel_y
            helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), helpers.ROLL_SPARKLE_FX)
            me.sprite.color_shader = 0x7FFF
            me.timer = 0
            me.phase_init = 4
        end
        local t = me.timer
        if t < 17 then
            me.visible = (t % 2 == 0)
            local lvl = math.clamp(0x1F - t * 2, 0, 0x1F)
            me.sprite.color_shader = lvl * 0x421
        elseif t == 17 then
            me.visible = true
            me.sprite.color_shader = 0
        end
        me:update_sprite_while_dimmed()
        me.timer = t + 1
        if me.timer >= 33 then
            me.visible = true
            me.sprite.color_shader = 0
            return true
        end
        return false
    end
end

function helpers.make_roll_controller(
    id: string,
    name: string,
    no_anti_navi: boolean,
    rounds: number,
    default_heal_hp: number
): Kind
    return new.kind {
        id = id,
        pool = "effect",
        state = ROLL_STATE_SCHEMA,
        update = helpers.navi_phases {
            name = name,
            no_anti_navi = no_anti_navi,
            user_returned = true,
            appear = helpers.appear_roll(),
            effect = function(me: Object)
                local s = me.state :: RollCourseState
                if me.phase_init == 0 then
                    me.phase_init = 4
                    local lx, ly = roll_find_target(me)
                    if lx == 0 then
                        helpers.end_navi(me)
                        me:update_sprite_while_dimmed()
                        return
                    end
                    s.stand_x, s.target_y = lx, ly
                    s.sub = 1
                    me.timer = 0
                    me:update_sprite_while_dimmed()
                    return
                end
                if s.sub == 1 then
                    if me.timer == 0 then
                        helpers.set_navi_anim(me, 6)
                        battle.play_sound(helpers.ROLL_FLY_SOUND)
                    end
                    if me.timer < 5 then
                        me.timer += 1
                        me:update_sprite_while_dimmed()
                    else
                        me.visible = false
                        s.sub = 2
                        me.timer = 0
                    end
                elseif s.sub == 2 then
                    if me.timer > 0 then
                        local p = me.pos
                        me.pos = Vec3.new(p.x, p.y, int.i32(p.z + 0x0F_0000))
                        if me.timer == 3 or me.timer == 8 then
                            helpers.dim_effect(battle.jitter(0x10, me.pos), helpers.ROLL_SPARKLE_FX)
                        end
                    end
                    if me.timer >= 11 then
                        s.sub = 3
                        me.timer = 0
                    else
                        me.timer += 1
                    end
                elseif s.sub == 3 then
                    if me.timer == 0 then
                        helpers.move_navi(me, s.stand_x, s.target_y, me.pos.z)
                        helpers.dim_effect(battle.jitter(0x10, me.pos), helpers.ROLL_SPARKLE_FX)
                    else
                        local p = me.pos
                        local nz = math.max(0, int.i32(p.z - 0x0F_0000))
                        me.pos = Vec3.new(p.x, p.y, nz)
                        if nz > 0 and me.timer % 3 == 0 then
                            helpers.dim_effect(battle.jitter(0x10, me.pos), helpers.ROLL_SPARKLE_FX)
                        end
                    end
                    if me.timer >= 11 then
                        s.sub = 4
                        me.timer = 0
                    else
                        me.timer += 1
                    end
                elseif s.sub == 4 then
                    if me.timer == 0 then
                        helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), helpers.ROLL_SPARKLE_FX)
                        me.visible = true
                    end
                    me:update_sprite_while_dimmed()
                    if me.timer >= 5 then
                        s.sub = 5
                        me.timer = 0
                    else
                        me.timer += 1
                    end
                elseif s.sub == 5 then
                    if me.timer == 0 then
                        helpers.dim_effect(me.pos, helpers.ROLL_ATTACK_FX, me.alliance)
                        helpers.set_navi_anim(me, 3)
                    end
                    me:update_sprite_while_dimmed()
                    if me.timer >= 9 then
                        s.sub = 6
                        me.timer = 0
                    else
                        me.timer += 1
                    end
                elseif s.sub == 6 then
                    if me.timer == 0 then
                        helpers.dim_effect(
                            me.pos,
                            if rounds > 1 then helpers.ROLL_LASH_3_FX else helpers.ROLL_LASH_1_FX,
                            me.alliance
                        )
                        s.hits_left = 3
                        s.rounds_left = rounds
                        helpers.set_navi_anim(me, 4)
                        roll_whip_hit(me)
                        me.timer = 10
                    else
                        me.timer -= 1
                        if me.timer == 0 then
                            me.timer = 10
                            s.hits_left -= 1
                            if s.hits_left > 0 then
                                roll_whip_hit(me)
                            else
                                s.rounds_left -= 1
                                if s.rounds_left > 0 then
                                    s.hits_left = 3
                                    me.anim_loaded = 0xFF
                                    roll_whip_hit(me)
                                else
                                    s.sub = 7
                                    me.timer = 0
                                    me:update_sprite_while_dimmed()
                                    return
                                end
                            end
                        end
                    end
                    me:update_sprite_while_dimmed()
                else
                    if me.timer == 0 then
                        helpers.set_navi_anim(me, 5)
                    end
                    me:update_sprite_while_dimmed()
                    if me.timer >= 10 then
                        helpers.end_navi(me)
                    else
                        me.timer += 1
                    end
                end
            end,
            leave = function(me: Object): boolean
                local s = me.state :: RollCourseState
                if me.phase_init == 0 then
                    s.sub = 0
                    me.timer = 0
                    me.phase_init = 4
                end
                if s.sub == 0 then
                    if me.timer == 0 then
                        helpers.set_navi_anim(me, 6)
                        battle.play_sound(helpers.ROLL_FLY_SOUND)
                    end
                    if me.timer < 5 then
                        me.timer += 1
                        me:update_sprite_while_dimmed()
                    else
                        me.visible = false
                        s.sub = 1
                        me.timer = 0
                    end
                    return false
                elseif s.sub == 1 then
                    if me.timer > 0 then
                        local p = me.pos
                        me.pos = Vec3.new(p.x, p.y, int.i32(p.z + 0x0F_0000))
                        if me.timer == 3 or me.timer == 8 then
                            helpers.dim_effect(battle.jitter(0x10, me.pos), helpers.ROLL_SPARKLE_FX)
                        end
                    end
                    if me.timer >= 11 then
                        s.sub = 2
                        me.timer = 0
                    else
                        me.timer += 1
                    end
                    return false
                elseif s.sub == 2 then
                    if me.timer < 10 then
                        me.timer += 1
                    else
                        local user = me.related1 or battle.player(me.alliance)
                        if user then
                            helpers.warp_user(user, false)
                        end
                        s.sub = 3
                        me.timer = 0
                    end
                    return false
                else
                    if me.timer == 0 then
                        local amt = if s.heal_hp > 0 then s.heal_hp else default_heal_hp
                        spawn_roll_heart(me, s.home_x, s.home_y, amt)
                    end
                    if me.timer >= 90 then
                        return true
                    end
                    me.timer += 1
                    return false
                end
            end,
        },
    }
end

-- BubblMan (`0x080BC2EC..0x080BC39E`):
--   - `t = 0`: `08-02` `anim 7` (`15t`) + SFX `0xAB` (`BUBBLE_EMERGE_SOUND`)
--   - `t = 12`: `08-02` `anim 8` (`10t`)
--   - `t = 21`: `08-02` `anim 9` (`6t`) + SFX `0xAD` (`BUBBLE_POP_SOUND`) + show BubblMan `anim 5` (`ground` shadow) for `11t` = `32t` (NO hole check!).
function helpers.appear_bubblman(): (me: Object) -> boolean
    return function(me: Object): boolean
        if me.phase_init == 0 then
            local user = me.related1 or battle.player(me.alliance)
            if user then
                me.panel_x, me.panel_y = user.panel_x, user.panel_y
            end
            me.visible = false
            local cx, cy = field.center(me.panel_x, me.panel_y)
            helpers.dim_effect(Vec3.new(cx, cy, 0), helpers.BUBBL_RISE_1_FX, 0)
            battle.play_sound(helpers.BUBBLE_EMERGE_SOUND)
            me.timer = 0
            me.phase_init = 4
        end
        local t = me.timer
        local cx, cy = field.center(me.panel_x, me.panel_y)
        if t == 12 then
            helpers.dim_effect(Vec3.new(cx, cy, 0), helpers.BUBBL_RISE_2_FX, 0)
        elseif t == 21 then
            helpers.dim_effect(Vec3.new(cx, cy, 0), helpers.BUBBL_RISE_3_FX, 0)
            helpers.begin_navi(me, helpers.BUBBLMAN_SPRITE, 5, false, true, true)
            battle.play_sound(helpers.BUBBLE_POP_SOUND)
        end
        if me.visible then
            me:update_sprite_while_dimmed()
        end
        me.timer = t + 1
        return me.timer >= 32
    end
end

-- DesrtMan (`0x080C0E60`): 18t `anim 3` sand rise (`0x11B`, `with_sprite`) -> solid check -> 41t `anim 0` (`8f` pal cycle `0..2`) = 59t.
function helpers.appear_desrtman(): (me: Object) -> boolean
    return function(me: Object): boolean
        if me.phase_init == 0 then
            helpers.begin_navi(me, helpers.DESRTMAN_SPRITE, 3, false, false, true)
            battle.play_sound(helpers.SAND_EMERGE_SOUND)
            me.timer = 0
            me.phase_init = 4
        end
        local t = me.timer
        if t == 18 then
            if not helpers.user_panel_solid(me) then
                helpers.end_navi(me)
                return false
            end
            helpers.set_navi_anim(me, 0)
            me.sprite.palette = 0
        elseif t > 18 then
            me.sprite.palette = ((t - 18) // 8) % 3
        end
        me:update_sprite_while_dimmed()
        me.timer = t + 1
        return me.timer >= 59
    end
end

-- Semi-transparent alpha fade-out departure (`settle_ticks` in `anim 0` + `7t` alpha `16,13,10,7,4,1 -> hide` + `post_hide_ticks`):
-- MistMan (`0x080CC9BC`), BowlMan (`0x080CDFC8`), DarkMan (`0x080D1F14`), JapanMan (`0x080D3C0C`), KingMan (`0x080C85D2`), Punk (`0x080CA2D0`), PrixPowr (`0x080D4D60`).
function helpers.leave_alpha(
    settle_ticks: number?,
    post_hide_ticks: number?,
    on_fade_start: ((me: Object) -> ())?
): (me: Object) -> boolean
    local settle = settle_ticks or 31
    local post = post_hide_ticks or 0
    local hide_at = settle + 6
    local total = hide_at + 1 + post
    return function(me: Object): boolean
        if me.phase_init == 0 then
            if me.visible then
                helpers.set_navi_anim(me, 0)
            end
            me.timer = 0
            me.phase_init = 4
        end
        local t = me.timer
        if t == settle and on_fade_start then
            on_fade_start(me)
        end
        if t >= settle and t < hide_at then
            me.sprite.alpha = 16 - (t - settle) * 3
        elseif t == hide_at then
            me.visible = false
            me.sprite.alpha = nil
        end
        if me.visible then
            me:update_sprite_while_dimmed()
        end
        me.timer = t + 1
        return me.timer >= total
    end
end

-- Color-shader + semi-transparent alpha fade-out departure:
--   PlantMan (`0x080C2580`, `shift = 5`), FlamMan (`0x080C62B8`, `shift = 5`),
--   Bass / Bass+ / BassGS / Serenade / AlphArm (`0x080D27D0` / `0x080D4A38`, `shift = 10`).
function helpers.leave_shader_alpha(
    shift: number,
    hold_ticks: number?,
    post_hide_ticks: number?,
    idle_anim: number?
): (me: Object) -> boolean
    local hold = hold_ticks or 0
    local post = post_hide_ticks or 0
    local fade_start = 31 + hold
    local hide_at = fade_start + 6
    local total = hide_at + 1 + post
    return function(me: Object): boolean
        if me.phase_init == 0 then
            if me.visible then
                helpers.set_navi_anim(me, idle_anim or 0)
            end
            me.timer = 0
            me.phase_init = 4
        end
        local t = me.timer
        if t < 31 then
            me.sprite.color_shader = bit32.lshift(t, shift)
        elseif t < fade_start then
            me.sprite.color_shader = bit32.lshift(0x1F, shift)
        elseif t >= fade_start and t < hide_at then
            me.sprite.color_shader = bit32.lshift(0x1F, shift)
            me.sprite.alpha = 16 - (t - fade_start) * 3
        elseif t == hide_at then
            me.visible = false
            me.sprite.alpha = nil
            me.sprite.color_shader = 0
        end
        if me.visible then
            me:update_sprite_while_dimmed()
        end
        me.timer = t + 1
        return me.timer >= total
    end
end

-- Beam departure (`14-09` anim 0 + hide + `post_hide_ticks`): ProtoMan, DeltaRay, MetalMan, Punk.
function helpers.leave_beam(anim: number?, post_hide_ticks: number?): (me: Object) -> boolean
    local post = post_hide_ticks or 15
    local hide_at = if anim ~= nil then 1 else 0
    local total = hide_at + post
    return function(me: Object): boolean
        if me.phase_init == 0 then
            if anim ~= nil and me.visible then
                helpers.set_navi_anim(me, anim)
            end
            helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x14_0000), helpers.WARP_OUT_FX)
            if hide_at == 0 then
                me.visible = false
            end
            me.timer = 0
            me.phase_init = 4
        elseif me.timer == hide_at then
            me.visible = false
        end
        if me.visible then
            me:update_sprite_while_dimmed()
        end
        me.timer += 1
        return me.timer >= total
    end
end

-- GutsMan departure (`0x080B90D6..0x080B9146`): `anim 3` (5t) -> hide + `14-09` `anim 2` at `z=32px` + 10t = 15t.
function helpers.leave_sky_puff(): (me: Object) -> boolean
    return function(me: Object): boolean
        if me.phase_init == 0 then
            if me.visible then
                helpers.set_navi_anim(me, 3)
            end
            me.timer = 0
            me.phase_init = 4
        elseif me.timer == 5 then
            me.visible = false
            helpers.dim_effect(Vec3.new(me.pos.x, me.pos.y, 0x20_0000), helpers.GUTS_WARP_FX)
        end
        if me.visible then
            me:update_sprite_while_dimmed()
        end
        me.timer += 1
        return me.timer >= 15
    end
end

-- DesrtMan departure (`0x080C0FE0`): reset `palette = 0`, `anim 1` sand sink (18t) -> hide.
function helpers.leave_desrtman(): (me: Object) -> boolean
    return function(me: Object): boolean
        if me.phase_init == 0 then
            me.sprite.palette = 0
            helpers.set_navi_anim(me, 1)
            me.timer = 0
            me.phase_init = 4
        end
        me:update_sprite_while_dimmed()
        me.timer += 1
        if me.timer >= 18 then
            me.visible = false
            return true
        end
        return false
    end
end

-- BubblMan departure (`0x080BC476..0x080BC57E`):
--   - `t = 0`: `08-02` `anim 7` (`15t`) + SFX `0xAB` (`BUBBLE_EMERGE_SOUND`)
--   - `t = 12`: `08-02` `anim 8` (`10t`)
--   - `t = 21`: `08-02` `anim 9` (`6t`) + SFX `0xAD` (`BUBBLE_POP_SOUND`) + hide BubblMan
--   - `t = 23`: 3x `10-1e` (`BUBBL_DROP_FX`, `25t`) droplets (`z=36`, `(x-14*dir, z=32)`, `(x+14*dir, z=32)`), done at `t = 42`.
function helpers.leave_bubblman(): (me: Object) -> boolean
    return function(me: Object): boolean
        if me.phase_init == 0 then
            local cx, cy = field.center(me.panel_x, me.panel_y)
            helpers.dim_effect(Vec3.new(cx, cy, 0), helpers.BUBBL_RISE_1_FX, 0)
            battle.play_sound(helpers.BUBBLE_EMERGE_SOUND)
            me.timer = 0
            me.phase_init = 4
        end
        local t = me.timer
        local cx, cy = field.center(me.panel_x, me.panel_y)
        if t == 12 then
            helpers.dim_effect(Vec3.new(cx, cy, 0), helpers.BUBBL_RISE_2_FX, 0)
        elseif t == 21 then
            helpers.dim_effect(Vec3.new(cx, cy, 0), helpers.BUBBL_RISE_3_FX, 0)
            battle.play_sound(helpers.BUBBLE_POP_SOUND)
            me.visible = false
        elseif t == 24 then
            helpers.dim_effect(Vec3.new(int.i32(cx + 0x08_0000), cy, 0x10_0000), helpers.BUBBL_DROP_FX, 0)
            helpers.dim_effect(Vec3.new(cx, cy, 0x10_0000), helpers.BUBBL_DROP_FX, 1)
            helpers.dim_effect(Vec3.new(int.i32(cx + 0x20_0000), cy, 0x20_0000), helpers.BUBBL_DROP_FX, 0)
        end
        if me.visible then
            me:update_sprite_while_dimmed()
        end
        me.timer = t + 1
        return me.timer >= 42
    end
end

function helpers.enemy_target(side: number): (number, number)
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

-- Pick a random enemy-side panel (never uses broken `regions.random_panel` on field regions).
function helpers.random_enemy_panel(side: number, solid_only: boolean?): (number?, number?)
    local opp_side = bit32.bxor(side, 1)
    local list: { number } = {}
    for y = 1, 3 do
        for x = 1, 6 do
            local p = field.panel(x, y)
            if p and p.alliance == opp_side and p.kind ~= "missing" then
                if not solid_only or field.solid(x, y) then
                    table.insert(list, bit32.bor(x, bit32.lshift(y, 4)))
                end
            end
        end
    end
    if #list == 0 then
        return nil, nil
    end
    local pick = list[battle.rng_positive() % #list + 1]
    return bit32.band(pick, 7), bit32.rshift(pick, 4)
end

function helpers.enemy_front_col(side: number): number
    local opp_side = bit32.bxor(side, 1)
    if side == 0 then
        for x = 1, 6 do
            for y = 1, 3 do
                local p = field.panel(x, y)
                if p and p.alliance == opp_side then
                    return x
                end
            end
        end
        return 4
    else
        for x = 6, 1, -1 do
            for y = 1, 3 do
                local p = field.panel(x, y)
                if p and p.alliance == opp_side then
                    return x
                end
            end
        end
        return 3
    end
end

function helpers.navi_chip(
    codes: { string },
    elem: string,
    fam: string,
    power: number,
    mb: number,
    rarity: number,
    hook: (user: Object, spec: DimmingChipSpec) -> Object?,
    class_override: string?
): Chip
    return {
        codes = codes,
        element = elem,
        family = fam,
        class = class_override or "mega",
        rarity = rarity,
        mb = mb,
        damage = power,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "navi", "library" },
        dimming = hook,
    }
end

-- Spawn a Navi dimming controller with `side_only = true` (`flip = 0`, matching `0x08047506`)
-- and apply `spec.bonus` (`Navi+20`, `Navi+40`, `Atk+10`, `Atk+30`, elemental `+30`, `NavRcycl`).
function helpers.spawn_controller(kind: Kind, user: Object, spec: DimmingChipSpec, side_only: boolean?): Object?
    local o = dimming_chips.spawn(kind, user, spec, if side_only == nil then true else side_only)
    if o then
        o:set_damage_word(dimming_chips.damage_plus(o, spec.bonus))
    end
    return o
end

function helpers.simple_hook(kind: Kind, side_only: boolean?): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        return helpers.spawn_controller(kind, user, spec, side_only)
    end
end

return helpers
