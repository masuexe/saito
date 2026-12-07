--!strict
-- EXE3's engine roles: chips, statuses, sparks, collision types, regions, actions, kinds, sounds, effects, sprites,
-- music, and banners.

local anti_counters = require("../chips/anti/counters")
local barriers = require("../lib/barriers")
local charge_glow = require("./charge_glow")
local collision = require("./collision")
local deletion = require("./deletion")
local invalid = require("../chips/invalid").invalid
local machine_gun = require("../navis/megaman/weapons/machine_gun")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local statuses = require("./status")
local support_chips = require("../chips/supports")
local support_ctrl = require("../lib/supports/controller")
local underground_hole = require("../objects/underground_hole")
local vine_visual = require("../objects/vine_visual")
local zeroed = require("../chips/zeroed").zeroed
local blindness_sprite = asset.sprite("blindness")
local bubble_sprite = asset.sprite("bubble")
local burst_sprite = asset.sprite("burst")
local charge_glow_sprite = asset.sprite("charge-glow")
local charge_glow_a_sprite = charge_glow_sprite
local confusion_sprite = asset.sprite("confusion")
local deletion_sprite = asset.sprite("deletion")
local heal_sprite = asset.sprite("heal")
local hit_marker_sprite = asset.sprite("hit-marker")
local hit_sparks_sprite = asset.sprite("hit-sparks")
local ice_sprite = asset.sprite("ice")
local immobilized_sprite = asset.sprite("immobilized")
local target_marker_sprite = hit_sparks_sprite

local roles: RolesSpec = {
    chips = {
        zeroed = zeroed,
        invalid = invalid,
        rush = support_chips.rush,
        beat = support_chips.beat,
        tango = support_chips.tango,
    },
    statuses = {
        damage_word_paralysis = statuses.paralyze,
        damage_word_confusion = statuses.confuse,
        damage_word_blindness = statuses.blind,
        counter_paralysis = statuses.paralyze,
    },
    sparks = {
        plain = sparks.plain,
        guard = sparks.guard,
        thrown_obstacle = sparks.plain,
    },
    collision = {
        navi = collision.navi,
        floating_navi = collision.floating_navi,
        navi_target = collision.navi_target,
        thrown_obstacle = collision.breaking,
        thrown_obstacle_target = collision.hits_navis,
    },
    regions = {
        anchor = regions.single,
    },
    actions = {
        deletion = deletion.action,
        forced_charged_shot = machine_gun.action,
        anti_damage_counter = anti_counters.anti_damage,
        anti_sword_counter = anti_counters.anti_sword,
    },
    kinds = {
        charge_glow = charge_glow.kind,
        support = support_ctrl.kind,
        anti_recovery = anti_counters.anti_recovery,
        dive_ripple = underground_hole.kind,
        vine_visual = vine_visual.kind,
    },
    sounds = {
        appear = asset.sound("appear"),
        arrive = asset.sound("arrive"),
        auto_battle_hit = asset.sound("own-hit"),
        bubble = asset.sound("bubble"),
        bubble_pop = asset.sound("bubble-pop"),
        burst = asset.sound("burst"),
        buster_charge = asset.sound("buster-charge"),
        buster_charged = asset.sound("buster-charged"),
        confusion = asset.sound("confusion"),
        -- A6BE 0x080AF98E / 0x080AFA40 (obstacle take_hits): SFX 0x6F (`hit`), NOT `0x80` (`damage`, which is flame).
        damage = asset.sound("hit"),
        deleted = asset.sound("deleted"),
        fade = asset.sound("fade"),
        freeze = asset.sound("freeze"),
        gauge_full = asset.sound("gauge-full"),
        invisible = asset.sound("invisible"),
        low_hp = asset.sound("low-hp"),
        counter_hit = asset.sound("counter-hit"),
        damage_bonus = asset.sound("damage-bonus"),
        panel_crack = asset.sound("panel-crack"),
        refused = asset.sound("sfx-error"),
        custom_open = asset.sound("sfx-custom-open"),
        custom_cursor = asset.sound("custom-cursor"),
        custom_pick = asset.sound("custom-pick"),
        custom_ok = asset.sound("custom-ok"),
        custom_back = asset.sound("custom-back"),
        custom_cancel = asset.sound("custom-back"),
        custom_description = asset.sound("description-open"),
        program_advance_part = asset.sound("program-advance-part"),
        program_advance = asset.sound("program-advance"),
        encounter = asset.sound("encounter"),
        hit = asset.sound("hit"),
        own_hit = asset.sound("own-hit"),
        guard = asset.sound("guard"),
        timing_guard = asset.sound("antiswrd-counter"), -- A6BE 0x080B4C38: SFX 0x109
        recovery = asset.sound("sfx-recover"),
        cut_in = asset.sound("trap-mark"), -- S-180: Saito-added EXE3 cut-in plays trap-mark (SFX 0x127)
        trap_mark = asset.sound("trap-mark"),
        obstacle_lift = asset.sound("obstacle-lift"),
        obstacle_throw = asset.sound("obstacle-throw"),
        pause = asset.sound("pause"),
    },
    effects = {
        recovery = new.effect { sprite = heal_sprite, anim = 0, palette = 0, steps = 16 },
        cut_in_flash = new.effect { sprite = hit_marker_sprite, anim = 0, palette = 0, steps = 18 },
        trap_mark = new.effect { sprite = hit_sparks_sprite, anim = 7, palette = 0, steps = 24 },
        deletion = new.effect { sprite = deletion_sprite, anim = 0, palette = 0, steps = 32 },
        burst = new.effect { sprite = burst_sprite, anim = 0, palette = 0, steps = 16 },
        -- A6BE 0x080B4C2E: SimpleFx 0x20 (`14-05` anim 10, pal 0, 5 frames × 2t = 10 steps).
        timing_guard = new.effect { sprite = hit_sparks_sprite, anim = 10, palette = 0, steps = 10 },
    },
    hooks = {
        first_barrier = function(navi: Object)
            local barrier = battle.navi(navi.alliance).first_barrier
            if barrier then
                barriers.raise(navi, barrier, true)
            end
        end,
    },
    sprites = {
        charge_glow = charge_glow_sprite,
        charge_glow_a = charge_glow_a_sprite,
        confusion = confusion_sprite,
        blindness = blindness_sprite,
        immobilized = immobilized_sprite,
        ice = ice_sprite,
        bubble = bubble_sprite,
        hit_marker = hit_marker_sprite,
        target_marker = target_marker_sprite,
    },
    music = {
        link_battle = asset.sound("boss-battle"),
        link_battle_single = asset.sound("virus-battle"),
        winner = asset.sound("winner"),
        winner_special = asset.sound("winner"),
        loser = asset.sound("loser"),
        title_screen = asset.sound("title-screen"),
    },
    banners = {
        round_start = asset.banner("round-start"),
        turn_start = asset.banner("turn-start"),
        final_turn = asset.banner("final-turn"),
        draw = asset.banner("draw"),
        win = asset.banner("enemy-deleted"),
        win_judged = asset.banner("win"),
        lose_judged = asset.banner("lose"),
        judge = asset.banner("hit-damage"),
        time_up = asset.banner("time-up"),
        program_advance = asset.banner("program-advance"),
        program_advance_empty = asset.banner("program-advance"),
    },
}

return roles
