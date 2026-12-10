--!strict
-- EXE4's rules, their one definition (docs/design/rules-in-luau.md §2.5): what a player brings, the hooks the framework
-- calls, the custom screen's buttons and windows, EXE4's fields on its definitions, its rule sections and its roles.
-- The port is under way (docs/design/exe4-map.md): a section's value the engine can't say EXE4's way yet is the nearest
-- it can, each one an entry of exe4-map.md §18, which lists what is still to port.

local auto_battle = require("@self/auto_battle")
local dark_chips = require("@self/dark_chips")
local folder = require("@self/folder")
local fresh_stats = require("@self/fresh_stats")
local legality = require("@self/legality")
local legality_check = require("@exelib/legality")
local light_dark = require("@self/light_dark")
local patch_cards = require("@self/patch_cards")
local navicust = require("@self/navicust")
local navicust_bugs = require("@self/navicust/bugs")
local save = require("@self/save")
local sent_chips = require("@self/sent_chips")
local souls = require("@self/souls")
local soul_turns = require("@self/souls/turns")
local wind = require("@self/wind")
local souls_intake = require("@self/souls/intake")

-- What the tools read of the game's builds, as data (./builds: the versions, a new save's folder): loaded with the
-- rules, which read none of it.
require("@self/builds")
-- And what a ruleset may hold back of a build, and the game's ready-made rulesets (./rulesets), likewise.
require("@self/rulesets")

-- What a side keeps through a round: the dark chips' (./dark_chips), the chips sent (./sent_chips), Double Soul's
-- (./souls), its NaviCust bugs' counts (./navicust), its auto battle data as sent (./auto_battle) and its wind
-- (./wind).
local state: StateSchema = {}
for _, part in { dark_chips.state, sent_chips.state, souls.state, navicust.state, auto_battle.state, wind.state } do
    for name, field in part do
        state[name] = field
    end
end

local rules: Rules = {
    -- EXE4's own stats (NaviStats bytes the engine's stats don't hold): BustPack's weapon level (+0x0B, which the
    -- charged shot reads), and the NaviCust's and the patch cards' move bug (+0x0D: 0xFF confused at the start, 0x10
    -- and 0x20 steps of its own, right and left: ./navicust).
    stats = {
        weapon_level = "u8",
        move_bug = "u8",
        -- The Full Synchro at the start (+0x1F: patch card 45's, ./patch_cards; the reload's reset clears it), which
        -- the starting mood reads (./light_dark).
        full_synchro_start = "bool",
        -- MegaMan's color (+0x27: 0, or patch cards 59, 60, 89, 90's 1 to 4, ./patch_cards; the reset clears it),
        -- which his palette reads (./light_dark).
        color = "u8",
        -- All Guard (+0x28: the pair of patch cards 76 and 77, ./patch_cards; the reset clears it), which raises the
        -- navi's guard whenever its abilities are reset (./roles' `abilities_reset`, 0x0800D8E4).
        all_guard = "bool",
        -- Fighting in the sun (+0x29: the overworld sets it by the map, 0x0802A770, and the reset keeps it: ./save),
        -- which GunSol reads.
        sun = "bool",
        -- The NaviCust's encounter and result bugs (+0x15 = 1, +0x19 = 1: ./navicust), which no netbattle feels but
        -- the count of the navi's kinds of bug reads (./navicust's `bug_kinds`: Static's).
        encounter_bug = "bool",
        result_bug = "bool",
    },
    -- What a player brings (saito-match from a match's side, exe4-compat from a recording): a side's facts.
    setup = {
        -- The navi they play: the round's stats are its. No default: a side states it.
        navi = "navi",
        -- Their folder as the folder screen shows it, an entry with no chip empty (a folder being made); the Regular
        -- chip, an entry of it (from 0), dealt first.
        folder = schema.list({ chip = "chip", code = "code" }, 30),
        regular_chip = "u8?",
        -- What the save brings to the navi's stats (./save): MegaMan's HP, the Regular memory and fighting in the sun
        -- (NaviStats +0x29).
        hp = "u16",
        reg_up = "u8",
        sun = "bool",
        -- MegaMan's light/dark value (NaviStats +0x36): ./light_dark.
        karma = "u16",
        -- Their wins less their losses in link battles against the rival game's players, -100 to 100 (the save's
        -- signed halfword at 0x21D6, the game state's struct the toolkit's +0x44 points at, its +0x22: the status
        -- screen's "VS BM Battles: +100 W", 0x0803A978; such a battle's win adds 1 and its loss takes 1, 0x0803AB90),
        -- which each side's link record carries (+0xB6), the battle keeps at 0x0203BE72 + 8 a side and RedSun's and
        -- BlueMoon's damage reads (./sun_and_moon).
        rival_wins = "i16",
        -- Their NaviCust (./navicust): the programs placed on its 5x5 board (the engine's 7x7 grid's middle) in its
        -- list's order, each in one of its colors (its definition's `colors`), its center at (x, y), turned
        -- `rotation` quarters clockwise, compressed or not.
        navicust_programs = schema.list({
            program = "navicust_programs",
            color = { "white", "pink", "yellow", "red", "blue", "green" },
            x = "u8",
            y = "u8",
            rotation = "u8",
            compressed = "bool",
        }, 25),
        -- Their patch cards (./patch_cards): each card switched on and the slot it is in (a save's 0x464C, by slot).
        patch_cards = schema.list({ card = "patch_cards", slot = "u8" }, patch_cards.SLOTS),
        -- How long the save took to delete each SP navi (./sp_chips: a battle's copy at 0x02037C80), by its SP chip,
        -- in frames; one not stated, deleted in no time.
        sp_times = schema.list({ chip = "chip", frames = "u16" }, 22),
        -- The souls the save has (./souls/custom), which the UNITE button may offer: a save's are its version's that
        -- it has (the soul flags, 0x08020018's by soul: a boundary's, which writes them as the list of them; the
        -- app's presets name each version's six). And Double Soul (event flag 0x14): without it the custom screen has
        -- no UNITE button.
        souls = "form[12]",
        double_soul = "bool",
        -- Their auto battle data as their save holds it (./auto_battle/block: the block's 42 places), which the dark
        -- soul of a dark MegaMan plays of his own player as their console sends it.
        auto_battle_places = schema.list(auto_battle.block.PLACE, auto_battle.block.PLACES),
    },
    -- A setup that says nothing: what every save brings at its highest (the sun too); the default block's light/dark
    -- value (500:
    -- the starting mood 0x99); Double Soul and every soul (by id: a form's module reads ./souls, so this names them
    -- rather than reads theirs).
    setup_defaults = {
        hp = save.MAX_HP,
        reg_up = save.MAX_REG_UP,
        sun = true,
        karma = 500,
        -- (reference twelve netplay saves hold 100, the most the damage counts.)
        rival_wins = 100,
        souls = {
            "rollsoul",
            "gutssoul",
            "windsoul",
            "searchsoul",
            "firesoul",
            "thundersoul",
            "protosoul",
            "numbersoul",
            "metalsoul",
            "junksoul",
            "aquasoul",
            "woodsoul",
        },
        double_soul = true,
    },
    state = state,
    -- EXE4's fields on its definitions (docs/design/rules-in-luau.md §7.5), which the engine checks and reads none of.
    -- An SP navi chip's damage by its deletion-time step (./sp_chips).
    -- What a soul's form says for Double Soul (./souls; a soul is named by its form's id, the original's number for it,
    -- NaviStats +0x24, is compat's): the family of the chips given up for it (0x08020008's table) and its turns
    -- (0x080180A8's: 3 every one), its chip (which OK puts in the hand for it, its use the soul's change:
    -- ./souls/change), and its navi's image at the change (./souls/image, a `SoulImage`). And what it wears, if
    -- anything (0x08018068 by the soul: FireSoul's flames and NumberSoul's overlay), for what shows that beside the
    -- form's own `put_on`: a GigaCan's afterimages (lib/cannon).
    extends = {
        chip = {
            sp = "u16[11]",
            -- The MegaMan who may use it (./light_dark; its record's +0x15): none, anyone.
            megaman = { "light", "dark" },
            -- The version whose saves hold the chip (a version's own Giga chips: each version's game gives its own
            -- five, and a Giga chip isn't traded), which a ruleset's groups go by (./builds' `groups`). None: either
            -- version's (the e-Reader's Duo).
            version = { "redsun", "bluemoon" },
            -- A chip a save can collect though no library lists it (./folder: an e-Reader card's: Duo, PrixPowr).
            collectible = "bool",
            -- What the auto battle AI reads of it (./auto_battle/place; the record's bytes 13, 14 and 23): how the navi
            -- gets in place for it, its positioning class, for the classes that read one its reach list
            -- (./auto_battle/data's, by name) or its spot test, and the loss it answers ahead of its turn
            -- (./auto_battle/ai). A chip without it the AI can't play (its class past the table).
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
                },
                range = {
                    "ahead_then_column", "two_ahead", "column_two_ahead", "three_in_row", "three_ahead",
                    "cross_two_ahead", "one_ahead", "column_ahead", "two_in_row", "column_three_ahead",
                    "two_columns_ahead", "columns_two_to_four", "columns_two_and_three", "ring_two_ahead",
                    "x_one_ahead", "ahead_in_row", "two_and_three_ahead",
                    "ahead_within_a_row", "a_row_off", "on_far_ring",
                },
                -- A `sword_swing` chip's swings, by the side's sword pick (0x08023A68: VarSwrd's six from its byte 0,
                -- NeoVari's four from byte 6), each a reach list or a spot test; an element trap, which a
                -- `when_trap_free` chip may set over (0x08024108: chips 0x8C to 0x8F); and the loss a chip answers
                -- (the record's byte 14: bit 0 a loss of the side's area, bit 1 its spoiled panels).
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
        form = {
            soul = {
                family = {
                    "recovery", "break", "wind", "invisible", "fire", "elec", "sword", "plus", "metal", "summon",
                    "aqua", "wood",
                },
                turns = "u8",
            },
            chip = "chip",
            image = "record:soul-image",
            wears = "sprite",
            custom = "record:soul-custom",
        },
    },
    -- Its own actions, which reach its state: the souls' changes and the revert (./souls).
    actions = souls.actions,
    -- The custom screen's buttons and windows: Double Soul's, and each soul's own (./souls).
    buttons = souls.buttons,
    windows = souls.windows,
    -- The custom screen's: the hand's size (./souls/custom); the dark chips' offer as it deals (./dark_chips), then
    -- what the soul the navi is in does there (./souls/custom); what OK sends: the dark chips (./dark_chips), the
    -- folder's chips (./sent_chips), the soul given and the soul's own part (./souls/custom); Double Soul's offer as
    -- the screen opens.
    custom = {
        hand_size = souls.custom.hand_size,
        open = souls.custom.open,
        deal = function(side: number)
            dark_chips.deal(side)
            souls.custom.deal(side)
        end,
        chip_picked = dark_chips.chip_picked,
        chip_taken_back = dark_chips.chip_taken_back,
        confirmed = function(side: number)
            dark_chips.confirmed(side)
            sent_chips.confirmed(side)
            souls.custom.built(side)
            souls.custom.confirmed(side)
        end,
    },
    hooks = {
        -- What the save brings to the navi's stats (./save), then the NaviCust and the patch cards compiled into them
        -- (./navicust, ./patch_cards).
        round_setup = function(side: number)
            save.round_setup(side)
            navicust.run(side)
            -- The auto battle data both consoles send, shuffled alike, once for the round (./auto_battle/block).
            if side == 0 then
                auto_battle.block.send()
            end
            -- What each tick asks only where something can come of it (rules.listen): the panels light and dark
            -- MegaMan act on (./light_dark); the dark soul's AI and pulse from his emerging (./souls/dark).
            light_dark.listen(side)
            rules.listen(side, "controller", false)
            rules.listen(side, "navi_shader", false)
        end,
        -- A navi that starts the round in a soul (a soul patch card's, ./patch_cards): its turns are never counted
        -- (./souls/turns: the navi's init, 0x08010828).
        round_start = function(side: number)
            soul_turns.round_start(battle.navi(side).form)
            souls_intake.listen(side)
        end,
        -- As each hand is installed: first what the soul the navi is in did to it as OK built it (./souls/custom: the
        -- engine builds a hand without the soul's part, so WoodSoul's fold comes here, before the install sees the
        -- hand); then its picks listed (./sent_chips) and each entry marked, a dark chip costing its user
        -- (./dark_chips).
        custom_result = function(side: number)
            souls.custom.installed(side)
            sent_chips.installed(side)
            dark_chips.custom_result(side)
            souls_intake.listen(side)
        end,
        -- Light and dark MegaMan (./light_dark): his starting mood; on the panels he acts on, the holy panel a dark one
        -- clears and the hole a navi that isn't dark closes; then, each tick of the navi's intake while the souls have
        -- something to do there (./souls/intake), WoodSoul's heal on grass (./souls, 0x08012FB6) and Double Soul's
        -- change or revert asked for (./souls, 0x0800B658).
        starting_mood = light_dark.starting_mood,
        navi_panel = light_dark.navi_panel,
        navi_intake = function(side: number, navi: Object)
            souls.grass_heal(side, navi)
            souls.navi_intake(side, navi)
            souls_intake.listen(side)
        end,
        -- Light and dark MegaMan (./light_dark): a chip of the other kind of MegaMan fizzles at its use, and doesn't
        -- cut in.
        chip_check = light_dark.chip_check,
        cut_in_barred = light_dark.cut_in_barred,
        -- A soul's turns, counted as a custom screen is asked for (./souls).
        custom_requested = souls.custom_requested,
        -- Light and dark MegaMan (./light_dark): his palette.
        navi_palette = light_dark.navi_palette,
        -- The dark soul (./souls/dark): a dark MegaMan whose HP a hit empties holds and changes into it; in it, the
        -- AI's counts each tick and its decisions where his idle would step, a hand chip's use starting them over,
        -- and his last ticks' pulse.
        hp_emptied = souls.dark.hp_emptied,
        navi_tick = souls.dark.navi_tick,
        controller = souls.dark.controller,
        chip_used = function(side: number, _navi: Object, _chip: Chip, _weapon: Weapon?)
            souls.dark.chip_used(side)
        end,
        navi_shader = souls.dark.navi_shader,
        -- What is wrong with a side's setup, which tools ask (the simulation never does).
        validate = function(side: number): { SetupProblem }
            local out: { SetupProblem } = {}
            local function problem(p: SetupProblem)
                table.insert(out, p)
            end
            save.validate(side, problem)
            navicust.validate(side, problem)
            patch_cards.validate(side, problem)
            folder.validate(side, problem)
            auto_battle.block.validate(side, problem)
            return out
        end,
        -- What is wrong with a side's setup as a player's build, beside what `validate` says of any setup: a patch
        -- card out of its own slot (./patch_cards) and dark MegaMan's base HP cap (./save).
        build_check = function(side: number): { SetupProblem }
            local out: { SetupProblem } = {}
            local function problem(p: SetupProblem)
                table.insert(out, p)
            end
            save.build_check(side, problem)
            patch_cards.build_check(side, problem)
            legality_check.build_check(legality, rules.setup_of(side), problem)
            return out
        end,
        -- What rules a folder a tool asks of breaks, and what they allow of one (./folder).
        folder_check = folder.check,
        folder_view = folder.view,
        -- What a tool shows of the side's setup that the rules alone know: what gives the navi its abilities, its
        -- bugs, the patch cards' MB.
        overview = function(side: number): SetupOverview?
            local out: SetupOverview = { abilities = {}, bugs = {}, lists = {} }
            navicust.overview(side, out)
            patch_cards.overview(side, out)
            if out.charge_shot == nil then
                out.charge_shot = { name = "charge_shot.buster" }
            end
            return out
        end,
        -- The NaviCust bug a hit inflicts, by its code (./navicust/bugs).
        navi_bug = navicust_bugs.navi_bug,
    },
    -- Its rule sections (each a plain table, which the engine reads by its schema) and its roles.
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
