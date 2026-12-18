--!strict
-- EXE4.5 Real Operation rules: Controller-3 (no Battle Chip Gate), codeless 30-chip
-- folders (3 Standard / 1 Mega (max 5) / 1 Giga (max 1)), RockMan vertical slice.

local folder = require("@self/folder")
local fresh_stats = require("@self/fresh_stats")
local legality = require("@self/legality")
local legality_check = require("@exelib/legality")
local real_op = require("@self/real_op")
local save = require("@self/save")
local wind = require("@self/wind")
local operation = require("@self/operation")
local navicust = require("@self/navicust")

-- Loaded with the rules so tools can read EXE4.5 builds and rulesets.
require("@self/builds")
require("@self/rulesets")

local state: StateSchema = {}
for _, part in { real_op.state, wind.state, operation.state, navicust.state } do
    for name, field in part do
        state[name] = field
    end
end

local rules: Rules = {
    stats = {
        weapon_level = "u8",
        move_bug = "u8",
        full_synchro_start = "bool",
        color = "u8",
        all_guard = "bool",
        sun = "bool",
        encounter_bug = "bool",
        result_bug = "bool",
    },
    setup = {
        navi = "navi",
        folder = schema.list({ chip = "chip", code = "code" }, 30),
        regular_chip = "u8?",
        action_r = save.schema.action_r,
        action_l = save.schema.action_l,
        hp = "u16",
        buster_attack = "u8",
        buster_rapid = "u8",
        buster_charge = "u8",
    },
    setup_defaults = {
        action_r = save.defaults.action_r,
        action_l = save.defaults.action_l,
        hp = save.DEFAULT_HP,
        buster_attack = save.defaults.buster_attack,
        buster_rapid = save.defaults.buster_rapid,
        buster_charge = save.defaults.buster_charge,
    },
    state = state,
    extends = {
        chip = {
            sp = "u16[11]",
            megaman = { "light", "dark" },
            version = { "redsun", "bluemoon" },
            collectible = "bool",
            -- BR4J chip record +0x16 bit 0: checks gauge threshold on confirm, but does not deduct gauge cost.
            real_op_free = "bool",
            -- BR4J +0x16 bit 7 skips placement, even when the record has an aiming class.
            real_op_direct = "bool",
            auto_battle = {
                class = {
                    "into_reach", "into_target_row", "behind_target", "past_obstacle", "to_front", "at_once",
                    "when_counterable", "when_hp_low", "when_run_clear", "landing_ahead", "spot_test",
                    "three_ahead_near_enemy", "lava_ahead", "gauge_into_reach", "sword_swing", "when_enemy_in_area",
                    "no_hole_ahead", "when_front_free", "when_hole_in_area", "when_far_front_free", "three_ahead_open",
                    "when_object_hurt", "when_area_lost", "when_panel_changed", "when_area_whole", "when_visible",
                    "when_unbarriered", "when_enemy_barrier", "own_panel_ahead", "when_trap_free", "into_empty_row",
                    "when_any_obstacle", "into_open_row", "own_panel_before_enemy", "when_enemy_on_cracked",
                    "when_enemy_on_grass", "hurt_into_reach", "when_bugged", "when_enemy_at_home", "two_solid_ahead",
                    "into_whole_row", "to_front_before_solid", "when_enemy_approachable",
                    "three_before_around_target", "three_before_target", "into_target_row_on_ground",
                    "cannon_aim", "magbolt_aim",
                },
                range = {
                    "ahead_then_column", "two_ahead", "column_two_ahead", "three_in_row", "three_ahead",
                    "cross_two_ahead", "one_ahead", "column_ahead", "two_in_row", "column_three_ahead",
                    "two_columns_ahead", "columns_two_to_four", "columns_two_and_three", "ring_two_ahead",
                    "x_one_ahead", "ahead_in_row", "two_and_three_ahead",
                    "ahead_within_a_row", "a_row_off", "on_far_ring", "fang_rows",
                },
                swings = {
                    {
                        "ahead_then_column", "two_ahead", "column_two_ahead", "three_in_row", "three_ahead",
                        "cross_two_ahead", "one_ahead", "column_ahead", "two_in_row", "column_three_ahead",
                        "two_columns_ahead", "columns_two_to_four", "columns_two_and_three", "ring_two_ahead",
                        "x_one_ahead", "ahead_in_row", "two_and_three_ahead",
                        "ahead_within_a_row", "a_row_off", "on_far_ring",
                    },
                },
                element_trap = "bool",
                answers = { "area_lost", "panels_spoiled" },
            },
        },
    },
    hooks = {
        chip_prepared = operation.chip_prepared,
        navi_hit_shown = real_op.hit,
        round_setup = function(side: number)
            save.round_setup(side)
        end,
        round_start = function(side: number)
            navicust.round_start(side)
            real_op.round_start(side)
        end,
        fight_tick = real_op.fight_tick,
        controller = real_op.controller,
        countered = real_op.countered,
        navi_shader = real_op.navi_shader,
        validate = function(side: number): { SetupProblem }
            local out: { SetupProblem } = {}
            local function problem(p: SetupProblem)
                table.insert(out, p)
            end
            save.validate(side, problem)
            folder.validate(side, problem)
            return out
        end,
        build_check = function(side: number): { SetupProblem }
            local out: { SetupProblem } = {}
            local function problem(p: SetupProblem)
                table.insert(out, p)
            end
            legality_check.build_check(legality, rules.setup_of(side), problem)
            return out
        end,
        folder_check = folder.check,
        folder_view = folder.view,
        overview = function(side: number): SetupOverview?
            local key = battle.navi(side).navi.id :: string
            return {
                abilities = {},
                bugs = {},
                lists = {},
                charge_shot = { name = "charge_shot." .. (if key == "megaman" then "buster" else key) },
            }
        end,
    },
    banners = require("@self/banners"),
    buster = require("@self/buster"),
    chip_use = require("@self/chip_use"),
    custom_screen = require("@self/custom_screen"),
    effects = require("@self/effects"),
    elements = require("@self/elements"),
    flow = require("@self/flow"),
    fresh_stats = fresh_stats,
    link_pick = require("@self/link_pick"),
    math = require("@self/math"),
    panels = require("@self/panels"),
    pools = require("@self/pools"),
    reactions = require("@self/reactions"),
    roles = require("@self/roles"),
    status = require("@self/status").rules,
}

return rules
