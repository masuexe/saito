--!strict
-- EXE2's engine roles: chips, statuses, sparks, collision types, regions, actions, kinds, sounds, effects, sprites,
-- music, and banners (strictly verified against `content/exe2/compat/assets.toml`).

local anti_counters = require("../lib/anti_counters")
local barriers = require("../lib/barriers")
local charge_glow = require("./charge_glow")
local collision = require("./collision")
local deletion = require("./deletion")
local invalid = require("../chips/invalid").invalid
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local statuses = require("./status")
local zeroed = require("../chips/zeroed").zeroed

local blind_fx_sprite = asset.sprite("blind-fx")
local bubble_sprite = asset.sprite("bubble-status")
local charge_glow_sprite = asset.sprite("charge-glow")
local confuse_fx_sprite = asset.sprite("confuse-fx")
local cube_sprite = asset.sprite("cube")
local deletion_sprite = asset.sprite("deletion")
local heal_sprite = asset.sprite("heal")
local hit_marker_sprite = asset.sprite("hit-marker")
local hit_spark_sprite = asset.sprite("hit-spark")
local magbomb_field_sprite = asset.sprite("magbomb-field")
local small_puff_sprite = asset.sprite("small-puff")

local roles: RolesSpec = {
    chips = {
        zeroed = zeroed,
        invalid = invalid,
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
        anti_damage_counter = anti_counters.anti_damage,
        anti_sword_counter = anti_counters.anti_sword,
        body_guard_counter = anti_counters.body_guard,
    },
    kinds = {
        charge_glow = charge_glow.kind,
        anti_recovery = anti_counters.anti_recovery,
    },
    sounds = {
        appear = asset.sound("appear"),
        arrive = asset.sound("warp"),
        auto_battle_hit = asset.sound("own-hit"),
        bubble = asset.sound("bubble"),
        bubble_pop = asset.sound("bubble-pop"),
        burst = asset.sound("burst"),
        buster_charge = asset.sound("buster-charge"),
        buster_charged = asset.sound("buster-charge"),
        confusion = asset.sound("confusion"),
        counter_hit = asset.sound("cmd-chime"),
        custom_back = asset.sound("custom-back"),
        custom_cancel = asset.sound("sfx-cancel"),
        custom_cursor = asset.sound("custom-cursor"),
        custom_description = asset.sound("description-open"),
        custom_ok = asset.sound("custom-ok"),
        custom_open = asset.sound("sfx-custom-open"),
        custom_pick = asset.sound("custom-pick"),
        cut_in = asset.sound("dim-chime"), -- Saito-added EXE2 cut-in plays dim-chime (SFX 0x127)
        damage = asset.sound("hit"),
        damage_bonus = asset.sound("big-explosion"),
        deleted = asset.sound("deleted"),
        encounter = asset.sound("encounter"),
        fade = asset.sound("fade"),
        freeze = asset.sound("ice-encase"),
        gauge_full = asset.sound("gauge-full"),
        guard = asset.sound("guard-clang"),
        hit = asset.sound("hit"),
        invisible = asset.sound("invisible"),
        low_hp = asset.sound("low-hp"),
        obstacle_lift = asset.sound("fade"),
        obstacle_throw = asset.sound("ice-shatter"),
        own_hit = asset.sound("own-hit"),
        panel_crack = asset.sound("panel-crack"),
        pause = asset.sound("pause"),
        program_advance = asset.sound("program-advance"),
        program_advance_part = asset.sound("program-advance-part"),
        recovery = asset.sound("sfx-recover"),
        refused = asset.sound("sfx-error"),
        trap_mark = asset.sound("dim-chime"),
    },
    effects = {
        recovery = new.effect { sprite = heal_sprite, anim = 0, palette = 0, steps = 16 },
        cut_in_flash = new.effect { sprite = hit_marker_sprite, anim = 0, palette = 0, steps = 18 },
        trap_mark = new.effect { sprite = hit_spark_sprite, anim = 7, palette = 0, steps = 24 },
        deletion = new.effect { sprite = deletion_sprite, anim = 0, palette = 0, steps = 22 },
        encased = new.effect { sprite = small_puff_sprite, anim = 0, palette = 0, steps = 16 },
        burst = new.effect { sprite = small_puff_sprite, anim = 1, palette = 0, steps = 16 },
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
        charge_glow_a = charge_glow_sprite,
        full_synchro_aura = charge_glow_sprite,
        confusion = confuse_fx_sprite,
        blindness = blind_fx_sprite,
        immobilized = magbomb_field_sprite,
        ice = cube_sprite,
        bubble = bubble_sprite,
        hit_marker = hit_marker_sprite,
        target_marker = hit_spark_sprite,
    },
    music = {
        link_battle = asset.sound("battle-spirit"),
        link_battle_single = asset.sound("battle-spirit"),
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
