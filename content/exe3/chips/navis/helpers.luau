--!strict
-- Shared helpers, effects, sounds, and chip constructor for EXE3 Navi chips (V1-V5).

local dimming_chips = require("@exelib/dimming")
local navi_ctrl = require("@exelib/navi_chips/controller")

local helpers = {}

local DIM, ANTI_NAVI, NAME, EFFECT, UNDIM = 0x0, 0x4, 0x8, 0xC, 0x10

helpers.SOLID_PANEL = 0x10
helpers.OCCUPIED_PANEL = 0x0F880080

-- Dimming phases with native AntiNavi trap check (reverses Navi chip back against caster).
function helpers.navi_phases(spec: { name: string, effect: (me: Object) -> () }): (me: Object) -> ()
    return function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            dimming.begin(me)
        elseif l == "update" then
            local a = me.action
            if a == DIM then
                dimming.dim_screen(me)
            elseif a == ANTI_NAVI then
                navi_ctrl.anti_navi(me, true)
            elseif a == NAME then
                navi_ctrl.name(me, nil, true)
            elseif a == EFFECT then
                spec.effect(me)
            elseif a == UNDIM then
                dimming.undim_screen(me)
            else
                error(string.format("%s's controller: action %#x reads past its table", spec.name, a))
            end
        else
            me.visible = false
            local user = me.related1 or battle.player(me.alliance)
            if user then
                dimming.show_user(user)
            end
            dimming.finish(me)
        end
    end
end

function helpers.done_navi(me: Object)
    me:set_action(UNDIM)
end

local HIT_SPARKS = asset.sprite("hit-sparks")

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
helpers.SHOCKWAVE_SPRITE = asset.sprite("shockwave")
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
helpers.HEAVY_FX = new.effect { sprite = HIT_SPARKS, anim = 8, palette = 0, steps = 10 }
helpers.BREAK_FX = new.effect { sprite = HIT_SPARKS, anim = 1, palette = 0, steps = 12 }
helpers.SLASH_FX = new.effect { sprite = asset.sprite("sword-slash"), anim = 0, palette = 0, steps = 12 }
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
helpers.WARP_OUT_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 0, palette = 0, steps = 8 }
helpers.WARP_IN_FX = new.effect { sprite = asset.sprite("immobilized"), anim = 1, palette = 0, steps = 8 }
helpers.ROLL_ATTACK_FX = new.effect { sprite = helpers.ROLL_ATTACK_SPRITE, anim = 0, palette = 0, steps = 12 }
helpers.MIST_CLOUD_FX = new.effect { sprite = helpers.MIST_CLOUD_SPRITE, anim = 0, palette = 0, steps = 16 }
helpers.FIRE_PILLAR_FX = new.effect { sprite = helpers.FIRE_PILLAR_SPRITE, anim = 0, palette = 0, steps = 20 }
helpers.KINGMAN_WAVE_FX = new.effect { sprite = helpers.KINGMAN_WAVE_SPRITE, anim = 0, palette = 0, steps = 20 }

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

function helpers.dim_hitbox(owner: Object, spec: HitboxSpec)
    local box = battle.hitbox(owner, spec)
    if box then
        box.run_while_dimmed = true
    end
end

-- Hide the user's MegaMan and materialize the summoned Navi sprite on their panel.
function helpers.begin_navi(
    me: Object,
    sprite: SpriteAsset,
    anim: number?,
    face_right_in_rom: boolean?,
    shadow_on: boolean?,
    no_sound: boolean?,
    start_z: number?
)
    local user = me.related1 or battle.player(me.alliance)
    if user then
        dimming.hide_user(user)
        me.panel_x, me.panel_y = user.panel_x, user.panel_y
    end
    local s = me.sprite
    s:load(sprite)
    s.shadow = if shadow_on then "ground" else "hidden"
    s.palette = 0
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

-- Dismiss the summoned Navi, restore the user's MegaMan, and finish dimming.
function helpers.end_navi(me: Object)
    me.visible = false
    local user = me.related1 or battle.player(me.alliance)
    if user then
        dimming.show_user(user)
    end
    helpers.done_navi(me)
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

function helpers.simple_hook(kind: Kind, side_only: boolean?): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        return dimming_chips.spawn(kind, user, spec, side_only)
    end
end

return helpers
