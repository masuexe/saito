--!strict
-- OSS roles table (`rules/roles.luau`): maps engine roles to OSS definitions and assets.

local lock = require("../lib/ss_lock")
local charge_glow = require("./charge_glow")
local collision = require("./collision")
local deletion = require("./deletion")
local charged_shot = require("../navis/megaman/weapons/charged_shot")
local effects = require("../lib/effects")
local sparks = require("../lib/sparks")
local statuses = require("./status")
local zeroed = require("../chips/zeroed").zeroed
local invalid = require("../chips/invalid").invalid
local regions = require("@exelib/regions")

local noop_action = new.action {
    id = "role-noop",
    update = function(me: Object, _s: any)
        me:exit_attack()
    end,
}

local noop_kind = new.kind {
    id = "role-noop-kind",
    pool = "effect",
    update = function(me: Object)
        me:free()
    end,
}

local roles: RolesSpec = {
    actions = {
        forced_charged_shot = charged_shot.action,
        deletion = deletion.action,
        anti_damage_counter = noop_action,
        anti_sword_counter = noop_action,
        body_guard_counter = noop_action,
        stun_strike = noop_action,
        switch_protect = noop_action,
        turn = noop_action,
        switch_knockout = noop_action,
        volley = noop_action,
        ungrounded = noop_action,
        glowless = noop_action,
        wrapper = lock.wrapper,
    },
    kinds = {
        charge_glow = charge_glow.kind,
        absorbed_obstacle = noop_kind,
        falling_rock = noop_kind,
        support = noop_kind,
        anti_recovery = noop_kind,
        mode9_attack = noop_kind,
        mode9_actor = noop_kind,
        dive_ripple = noop_kind,
    },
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
    effects = {
        deletion = effects.deletion,
        recovery = effects.heal,
        cut_in_flash = effects.cut_in_flash,
        trap_mark = effects.trap_mark,
        burst = effects.burst,
        -- B6XJ OV0 0x0206CF50: Fx00[0x0E] -> OV9 0x021CFE5C = sprite 0x00F7 (`heal`, anim 0).
        max_mode = effects.heal,
    },
    sparks = {
        plain = sparks.plain,
        guard = sparks.guard,
        thrown_obstacle = sparks.plain,
    },
    regions = {
        anchor = regions.single,
    },
    collision = {
        navi = collision.player_self,
        floating_navi = collision.player_floating,
        navi_target = collision.player_target,
        thrown_obstacle = collision.thrown_obstacle,
        thrown_obstacle_target = collision.thrown_obstacle_target,
    },
    sounds = {
        panel_crack = asset.sound("panel-crack"),
        own_hit = asset.sound("damage"),
        hit = asset.sound("hit"),
        auto_battle_hit = asset.sound("hit"),
        damage = asset.sound("damage"),
        guard = asset.sound("guard"),
        counter_hit = asset.sound("hit"),
        deleted = asset.sound("navi-deleted"),
        recovery = asset.sound("sfx-recover"),
        damage_bonus = asset.sound("chip-pick"),
        gauge_full = asset.sound("gauge-full"),
        low_hp = asset.sound("low-hp"),
        cut_in = asset.sound("cut-in"),
        trap_mark = asset.sound("chip-refused"),
        buster_charge = asset.sound("buster-charge"),
        buster_charged = asset.sound("buster-charge"),
        confusion = asset.sound("confusion"),
        invisible = asset.sound("invisible"),
        appear = asset.sound("appear"),
        arrive = asset.sound("warp"),
        fade = asset.sound("fade"),
        obstacle_lift = asset.sound("steal-land"),
        refused = asset.sound("chip-refused"),
        navi_switch = asset.sound("navi-appear"),
        ice_shatter = asset.sound("rock-break"),
        freeze = asset.sound("spreader"), -- shared SFX 0x7D
        bubble = asset.sound("aqua-tower"),
        bubble_pop = asset.sound("burst"),
        custom_open = asset.sound("custom-open"),
        custom_cursor = asset.sound("custom-cursor"),
        custom_pick = asset.sound("chip-pick"),
        custom_cancel = asset.sound("chip-cancel"),
        custom_ok = asset.sound("custom-ok"),
        custom_back = asset.sound("chip-cancel"),
        custom_description = asset.sound("chip-pick"),
        custom_description_close = asset.sound("chip-cancel"),
        custom_redeal = asset.sound("chip-pick"),
        custom_redeal_shuffle = asset.sound("custom-cursor"),
        custom_scrap = asset.sound("chip-pick"),
        custom_scrap_done = asset.sound("custom-ok"),
        program_advance_part = asset.sound("program-advance-part"),
        program_advance = asset.sound("program-advance"),
        max_mode_effect = asset.sound("max-mode-effect"),
        max_mode_banner = asset.sound("max-mode-logo"),
        encounter = asset.sound("encounter"),
    },
    music = {
        link_battle = asset.sound("net-battle"),
        link_battle_single = asset.sound("operation"),
        winner = asset.sound("winner"),
        winner_special = asset.sound("winner"),
        loser = asset.sound("loser"),
        title_screen = asset.sound("title-screen"),
    },
    sprites = {
        charge_glow = asset.sprite("charge-glow"),
        charge_glow_a = asset.sprite("charge-glow"),
        full_synchro_aura = asset.sprite("small-puff"),
        confusion = asset.sprite("small-puff"),
        blindness = asset.sprite("small-puff"),
        immobilized = asset.sprite("small-puff"),
        ice = asset.sprite("ice-spike"),
        bubble = asset.sprite("small-puff"),
        hit_marker = asset.sprite("hit-spark"),
        target_marker = asset.sprite("hit-spark"),
    },
    banners = {
        round_start = asset.banner("round-start"),
        turn_start = asset.banner("turn-start"),
        final_turn = asset.banner("final-turn"),
        draw = asset.banner("draw"),
        win = asset.banner("enemy-deleted"),
        win_judged = asset.banner("win-judged"),
        lose_judged = asset.banner("lose-judged"),
        judge = asset.banner("judge"),
        max_mode = asset.banner("max-mode"),
        program_advance = asset.banner("program-advance"),
        program_advance_empty = asset.banner("ok"),
    },
}

return roles
