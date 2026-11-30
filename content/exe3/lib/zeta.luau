--!strict
-- EXE3 Zeta Program Advance runtime (A6BE 0x080B23FC, 0x080B5444, 0x080B4750):
--   - Grants 300 ticks (5.0s) of true Invis (0x91) while MegaMan moves freely!
--   - Pressing A while idle during Zeta state re-fires the real underlying chip with no shot cap
--     and without consuming chips from the player's hand!
--   - Z-Canon1/2/3 fire ROM internal 3-hit cannons (AttackObj[0x15] 0x080D8018: 40x3 / 60x3 / 80x3,
--     hit_mod 0, 0, 3, SFX 0x74)!

local anims = require("./anims")
local api = require("../rules/api")
local attachment = require("../objects/attachment")
local collision = require("../rules/collision")
local regions = require("@exelib/regions")
local sparks = require("./sparks")

local zeta = {}

local CANNON_SPRITE = asset.sprite("cannon")
local CANNON_ARMS = {
    attachment.look { sprite = CANNON_SPRITE, palette = 0 },
    attachment.look { sprite = CANNON_SPRITE, palette = 1 },
    attachment.look { sprite = CANNON_SPRITE, palette = 2 },
}
local CANNON_DAMAGES = { 40, 60, 80 }
local CANNON_SOUND = asset.sound("cannon") -- ROM 0x74
local INVIS_SOUND = asset.sound("invisible") -- ROM 0x91
local BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 16 }
local MUZZLE_FX = new.effect { sprite = asset.sprite("hit-sparks"), anim = 0, palette = 0, steps = 8 }

-- ROM AttackObj[0x15] (0x080D8018): Z-Canon 3-hit scanning shot!
-- Scans 1 panel/tick (hit_mod=0); on hit schedules 2 follow-up blasts (+8t hit_mod=0, +16t hit_mod=3).
type ZCanonShotState = { stage: number, tick: number }

local Z_CANON_SHOT_KIND = new.kind {
    id = "zeta/z-canon-shot",
    pool = "attack",
    state = { stage = "u8", tick = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
            local s = me.state :: ZCanonShotState
            s.stage = 0
            s.tick = 0
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 0)
            me.collision:set_hit_effect(sparks.blast)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if battle.over() then
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            local s = me.state :: ZCanonShotState
            if s.stage == 0 then
                if c.hit_flags ~= 0 then
                    c:set_region(nil)
                    c:present()
                    battle.effect(me.pos, BLAST_FX)
                    s.stage = 1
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
                me.pos = Vec3.new(me.pos.x, me.pos.y, 0x18_0000)
                c.panel_x, c.panel_y = nx, me.panel_y
                c:present()
            else
                s.tick -= 1
                if s.tick == 0 then
                    local is_final = s.stage == 2
                    battle.hitbox(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 0,
                        z = 0x18_0000,
                        region = regions.single,
                        hit_effect = sparks.blast,
                        target = collision.hits_navis,
                        self_type = collision.attack,
                        damage = me.damage,
                        stamina = me.stamina,
                        hit_mod = if is_final then 3 else 0,
                    })
                    battle.effect(me.pos, BLAST_FX)
                    battle.play_sound(CANNON_SOUND)
                    if is_final then
                        c:set_region(nil)
                        me:set_lifecycle("destroy")
                        return
                    end
                    s.stage = 2
                    s.tick = 8
                end
                c:present()
            end
        else
            me:destroy()
        end
    end,
}

type ZCanonActState = { timer: number }

zeta.canon_action = new.action {
    id = "zeta/z-canon-fire",
    state = { timer = "u8" },
    update = function(me: Object, s: ZCanonActState)
        if me.step_init == 0 then
            local tier = math.clamp(me.attack_variant, 1, 3)
            me:set_animation(anims.CANNON_RAISE)
            me:open_counter_window()
            me:set_status("using_action", true)
            attachment.attach(me, CANNON_ARMS[tier], "related", 0)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 5 then
            me:set_animation(anims.CANNON_LOWER)
            local sx = me.panel_x + me.facing
            battle.play_sound(CANNON_SOUND)
            if field.valid(sx, me.panel_y) then
                local cx, cy = field.center(sx, me.panel_y)
                battle.effect(Vec3.new(cx, cy, 0x18_0000), MUZZLE_FX, bit32.bxor(me.alliance, me.flip))
                local o = battle.spawn(Z_CANON_SHOT_KIND)
                if o then
                    o.panel_x, o.panel_y = sx, me.panel_y
                    o.alliance, o.flip = me.alliance, me.flip
                    o.element = 0
                    o:set_damage_word(int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra))
                end
            end
        elseif s.timer >= 18 then
            me.related1 = nil
            me:exit_attack()
        end
    end,
}

function zeta.fire_now(me: Object, chip: Chip?, canon_tier: number, extra: number)
    me:set_request("chip", false)
    me:set_request("charged_chip", false)
    if canon_tier > 0 then
        local tier = math.clamp(canon_tier, 1, 3)
        me.attack_damage = CANNON_DAMAGES[tier]
        me.hit_param = 0
        me.extra = extra
        me.attack_variant = tier
        me:set_attack(zeta.canon_action, 2)
    elseif chip ~= nil then
        me:load_chip_attack(chip)
        me.extra = extra
        me:start_chip_attack(chip, 2)
    end
end

-- Activates 300-tick free-move Zeta state with true Invis (0x91) and immediately fires once.
-- ROM 0x080B2420 -> 0x080B57DA -> 0x080B5832 clears Mole (submerged) and Shadow on activation;
-- ROM 0x080B4750..0x080B476E applies hand Atk+ extra ONLY to the initial activation shot,
-- reloading raw ChipData[+0x0C] (extra = 0) on all rapid-fire A-presses during the 300t window.
function zeta.activate(me: Object, chip: Chip?, canon_tier: number)
    local extra = me.extra
    me:set_status_timer("submerged", 0)
    me:set_status("submerged", false)
    api.set_shadow_ticks(me.alliance, 0)
    me:set_status_timer("flash", 300)
    me:set_status("invisible", true)
    battle.play_sound(INVIS_SOUND)
    api.arm_zeta(me.alliance, 300, chip, canon_tier, 0)
    zeta.fire_now(me, chip, canon_tier, extra)
end

-- MegaMan idle hook (ROM 0x080B4750): while zeta_ticks > 0, pressing A re-fires the Zeta chip
-- without consuming any chip from hand, while MegaMan remains 100% free to walk!
function zeta.idle(navi: Object)
    local s = api.state(navi.alliance)
    if s.zeta_ticks <= 0 then
        return
    end
    if navi:pressed("a") then
        zeta.fire_now(navi, s.zeta_chip, s.zeta_canon_tier, 0)
    end
end

return zeta
