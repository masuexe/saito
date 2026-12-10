--!strict
-- EXE6's rules, their one definition (docs/design/rules-in-luau.md §2.5): what a side keeps through a round, what a
-- player brings, the hooks the framework calls (each says which of the game's modules it runs, in what order), the
-- custom screen's buttons and windows, EXE6's fields on its definitions, its rule sections and its roles. The modules
-- of this folder are the game's code (the save, the Crosses, Beast Out, the form changes, the NaviCust, the patch
-- cards, the emotions, the folder rules, the dark chips), which these call. The framework (Rust) still runs the EXE6
-- rules no module has taken over yet; the modules take them slice by slice (§8).

local beast = require("@self/beast")
local cross = require("@self/cross")
local dark_chips = require("@self/dark_chips")
local emotion = require("@self/emotion")
local folder = require("@self/folder")
local forms = require("@self/forms")
local fresh_stats = require("@self/fresh_stats")
local navicust = require("@self/navicust")
local navicust_board = require("@self/navicust/board")
local navicust_bugs = require("@self/navicust/bugs")
local patch_cards = require("@self/patch_cards")
local save = require("@self/save")

-- What the tools read of the game's builds, as data (./builds: the versions, a new save's folder): loaded with the
-- rules, which read none of it.
require("@self/builds")
-- And what a ruleset may hold back of a build, and the game's ready-made rulesets (./rulesets), likewise.
require("@self/rulesets")

local rules: Rules = {
    -- What a side keeps through a round.
    state = {
        -- Beast Out (./beast). The rush's (./beast/rush.luau).
        rush_phase = "u8",
        rush_started = "bool",
        rush_home_x = "u8",
        rush_home_y = "u8",
        rush_chain = "bool",
        rush_chain_block = "u8",
        rush_countdown = "u16",
        -- The controllers' (./beast/berserk.luau, ./beast/cross_special.luau), which share them as the original's
        -- share their 0x10 bytes.
        controller_step = "u8",
        controller_moves = "u16",
        controller_volley = "u16",
        controller_started = "bool",
        -- AIData+0x0F: the turn-start Beast Out check's delay.
        check_delay = "u8",
        -- Beast Out on the custom screen (./beast/custom.luau).
        beast_out_used = "bool",
        -- The Crosses (./cross): consecutive screens opened in ChargeCross (`dword_20349A0`), and the Cross
        -- window's (./cross/window.luau).
        charge_cross_screens = "u8",
        crosses_used = "bool[5]",
        offered = schema.role("form_list.offered", "u8[5]"),
        offered_count = schema.role("form_list.count", "u8"),
        marked = schema.role("form_list.marked", "bool[5]"),
        cross_chosen = schema.role("form_list.chosen", "bool"),
        chosen = schema.role("form_list.chosen_place", "u8"),
        -- (What a form change notes of the round, `byte_203EAE0`, saito keeps none of: ./forms.)
        -- The NaviCust's emotion-swing bug (./emotion): AIData+0x3A, ticks toward the next swing, and AIData+0x0B,
        -- the emotion it last rolled.
        swing_ticks = "u16",
        swung = "u8",
        -- The bug frags (./dark_chips, `dword_203F7E0`), which the round starts with the player's.
        bug_frags = "u32",
        -- AIData+0x1C: the NaviCust's hit bug took this hit sequence (./navicust/bugs).
        hit_bug_latched = "bool",
        -- The side's wind (the battle state's +0xC0 + 4 × side, who placed it at +0xC8: @exelib/wind/registry, ./api).
        wind = { object = "object", source = { "obstacle", "navi" } } :: StateSchema,
    },
    -- The state of each navi, its object's own (the pack's `NaviState`): DustCross's absorbed obstacles, oldest first
    -- (AIData+0x6C, their count at +0x0D: navis/megaman/weapons/absorb, objects/absorbed_obstacle), and the one its
    -- last throw took (the attack's marker word: navis/megaman/forms/dustcross/throw_absorbed), which the buster's shot
    -- throws and the next throw replaces.
    navi_state = {
        absorbed = schema.list({ look = "record:absorbed-look", anim = "u8" }, 8),
        thrown_look = "record:absorbed-look",
        thrown_anim = "u8",
    },
    -- A navi's stats of EXE6's own, beside the engine's (NaviStats' bytes, which exe6-compat maps by these names): the
    -- Beast Out turns left (+0x21, 3 fresh: ./beast spends them, ./emotion reads them; the emotion window's box
    -- shows them), fighting in the sun (+0x22, MegaMan's: ./save), what the NaviCust does to chip drops and random
    -- encounters (+0x26: 1 its collector bug, bit 2 Collect; +0x28: 1 its encounter bug: no netbattle reads them,
    -- the patch cards' bug count does), and ChpShufl and NumbrOpn (+0x60, the custom screen's re-deal button,
    -- ./navicust; +0x61, ten chips dealt, ./cross).
    stats = {
        beast_out_counter = schema.role("window_count", "u8"),
        sun = "bool",
        chip_drops = "u8",
        encounters = "u8",
        chip_shuffle = "bool",
        number_open = "bool",
    },
    -- What a player brings (saito-match from a match's side, exe6-compat from a save or a recording): a side's
    -- facts.
    setup = {
        -- The navi they play: the round's stats are its (`Battle::new` holds them to it). No default: a side states
        -- it.
        navi = "navi",
        -- Their folder as the save keeps it, an entry with no chip empty (a folder being made); the Regular chip, an
        -- entry of it (from 0), dealt first. The tag chips, two entries, dealt next to each other (an empty list:
        -- none). A tool deals the round's battle folder from them; ./folder checks them (`validate`).
        folder = schema.list({ chip = "chip", code = "code" }, 30),
        regular_chip = "u8?",
        tag_chips = schema.list("u8", 2),
        -- The patch cards they have installed, in their list's order (./patch_cards): each applies (a save's card
        -- switched off is none of the side's: it does nothing in battle). A card each version's ROM gives effects of
        -- its own (card 117, Bass-Cross MegaMan) has the variant chosen for it, a version's (its effects'
        -- `variant`s), as a NaviCust program's color is chosen; a card without variants, none (left out).
        patch_cards = schema.list({ card = "patch_cards", variant = { "gregar", "falzar" } }, 32),
        -- Their NaviCust (./navicust): how far its board has been expanded (none: no NaviCust, the stats as the
        -- setup gives them: a navi but MegaMan's, a recording's), and the programs placed on its 7x7 grid in its
        -- list's order, each in one of its colors (its definition's `colors`), its center at (x, y), turned
        -- `rotation` quarters clockwise, compressed or not.
        navicust_expansions = "u8?",
        navicust_programs = schema.list({
            program = "navicust_programs",
            color = { "white", "pink", "yellow", "red", "blue", "green" },
            x = "u8",
            y = "u8",
            rotation = "u8",
            compressed = "bool",
        }, 49),
        -- Their Cybeast (docs/design/versions.md §2.1): the form Beast Out takes bare MegaMan into, Gregar's or
        -- Falzar's (one of MegaMan's forms' sets' `cybeast`), which is what a version decides in a battle: in the
        -- story the version is the Cybeast he took in. It decides Beast Out (./beast/custom.luau) and the Crosses
        -- MstrCros plays (the original's "his user's game", NaviStats+0x20), whatever the navi; its version's are
        -- the console's pictures (the engine's version: a form's own `version`). No default: a side states it, or
        -- the round doesn't start. A save's is its version's (Gregar's ROMs' or Falzar's), which a boundary writes.
        cybeast = schema.role("version", "form"),
        -- The Crosses they have (./cross/window.luau), up to five, of either version, in the window's order: as
        -- many as the window offers (`sub_8029EC8` counts five flags). A side that leaves them out has none. A
        -- save's are those of its version's five it owns (by Cross number: Gregar's event flags 0xE2-0xE6,
        -- Falzar's 0xE7-0xEB), which a boundary writes as the list of them. The engine's form list (the window's
        -- offer).
        crosses = schema.role("form_list", "form[5]"),
        -- Beast Out unlocked (event flag 0xE0).
        beast_out = "bool",
        -- What the save brings to the navi's stats (./save): the base HP (HP Memories, +0x3E), the Regular memory
        -- (RegUps, +0x09), fighting in the sun (+0x22), and the level of the navi code it received (0 to 14, none
        -- without one: event flag 0x163, `dword_203CFA0`). A side that states none has the highest (`setup_defaults`;
        -- a link navi its navi code's last level, which the tools state, MegaMan none).
        hp = "u16",
        reg_up = "u8",
        sun = "bool",
        level = "u8?",
        -- The save's bug frags (./dark_chips), which the init exchange shares.
        bug_frags = "u32",
        -- How long the save took to delete each SP navi (./sp_chips: the save's `byte_203EB00`), by its SP chip, in
        -- frames.
        sp_times = schema.list({ chip = "chip", frames = "u16" }, 18),
    },
    -- A setup that says nothing: Beast Out (a finished game's save); what every save brings at its highest: the
    -- base HP 1000, the Regular memory 50, the sun; no navi code received (no level: MegaMan's).
    setup_defaults = {
        -- A NaviCust with no programs on the largest board (MegaMan's compiles one; a recording's boundary states
        -- none, its stats already the NaviCust's).
        navicust_expansions = #navicust_board.boards - 1,
        beast_out = true,
        hp = save.MAX_HP,
        reg_up = save.MAX_REG_UP,
        sun = true,
        -- Every SP navi deleted in no time (its chip's best damage), in the save's order.
        sp_times = {
            { chip = "heatman-sp", frames = 0 },
            { chip = "elecman-sp", frames = 0 },
            { chip = "slashmn-sp", frames = 0 },
            { chip = "erasemn-sp", frames = 0 },
            { chip = "chrgemn-sp", frames = 0 },
            { chip = "spoutmn-sp", frames = 0 },
            { chip = "tmhkman-sp", frames = 0 },
            { chip = "tengumn-sp", frames = 0 },
            { chip = "grndman-sp", frames = 0 },
            { chip = "dustman-sp", frames = 0 },
            { chip = "protomn-sp", frames = 0 },
            { chip = "blastmn-sp", frames = 0 },
            { chip = "diveman-sp", frames = 0 },
            { chip = "crcusmn-sp", frames = 0 },
            { chip = "judgemn-sp", frames = 0 },
            { chip = "elmntmn-sp", frames = 0 },
            { chip = "count-sp", frames = 0 },
            { chip = "colonel-sp", frames = 0 },
        },
    },
    -- EXE6's fields on its definitions (docs/design/rules-in-luau.md §7.5), which the engine checks and reads none
    -- of.
    extends = {
        chip = {
            -- A chip's Beast rush (./beast): the lock-on mode it runs by (none: where the navi stands), and
            -- `rush = false` for a chip with a mode that doesn't rush.
            beast = { lockon = "record:lockon", rush = "bool" },
            -- A dark chip (./dark_chips): what its user gets with no bug frag left (`off_8010D84`), and how much its
            -- use worsens the user's HP bug (`sub_800B79A`).
            dark_substitute = "chip",
            hp_bug = "u8",
            -- An SP navi chip's damage by its deletion-time step (./sp_chips).
            sp = { by_time = "u16[11]" },
            -- The version whose saves hold the chip (./folder: a version's own Giga chips), and a chip a save can
            -- collect though no library lists it (the Japanese game's gift, DblBeast).
            version = { "gregar", "falzar" },
            collectible = "bool",
        },
        form = {
            -- Its kind (./forms/kind.luau: every form but the base form names one), the navi a Cross (and one in
            -- Beast Out) is made with, and the animation a change into a Cross lets the navi go of (`sub_8014B18`:
            -- GroundCross's drill). (Whose game's form it is is the form's `version`, the engine's field.)
            kind = { "cross", "beast", "cross_beast", "beast_over" },
            cross_of = "navi",
            cross_release_anim = "u8",
            -- ChargeCross's extra chips (`extra_chips`, `sub_802A49C`) and DustCross's scrap button
            -- (`scrap_button`, `sub_8027F10`), and theirs in Beast Out (./cross).
            extra_chips = "bool",
            scrap_button = "bool",
            -- A Cross's form in Beast Out, the Cross special's buster volley in a form (`special_volley`,
            -- `sub_802D4F0`), and a form whose charged sword runs inside the rush (./beast).
            beast = "form",
            special_volley = "u16",
            charged_sword_rush = "bool",
            -- VarSwrd's wait for its sequence while A is up (lib/swords/vari: SlashCross and its Beast form), and
            -- the Falzar Beast buster's shots' palette in the form (weapons/falzar_beast_buster, `byte_80EC784`: the
            -- Falzar Crosses' own in Beast Out; none, 0).
            var_sword_waits = "bool",
            beast_shot_palette = "u8",
            -- EraseCross's charged shot fires its own beam in it (navis/megaman/forms/erasecross/charge: EraseCross;
            -- in any other form, its Beast form's).
            plain_erase_beam = "bool",
        },
        navi = {
            -- VarSwrd's sword stays plain (lib/swords/vari): the navi waits for its sequence while A is up and gets
            -- neither the charged sword nor the Beast lock-on (ProtoMan).
            var_sword_plain = "bool",
            -- How many of its sprite's steps its warp out (animation 4) and its hold (animation 0xA) last, where an
            -- action waits for one to end (a step sword with nowhere to step: lib/swords/slash; TrnArrw's recovery);
            -- `hold_loops`: its hold loops, coming round every `hold` steps.
            animation_steps = { warp_out = "u8", hold = "u8", hold_loops = "bool" },
        },
    },
    -- Its own actions, which reach its state: the change into a form (./forms), the Beast rush and the Cross
    -- special (./beast).
    actions = { forms.action, beast.rush_action, beast.cross_special_action },
    -- The custom screen's buttons: DustCross's scrap (./cross), Beast Out (./beast/custom.luau), ChpShufl's re-deal
    -- (./navicust).
    buttons = {
        scrap = cross.scrap,
        beast_out = beast.custom.button,
        redeal = navicust.redeal,
    },
    -- Its windows: a Cross chosen (./cross/window.luau; the Cross window itself is each player's layer's, by the
    -- custom screen's `form_list`) and Beast Out's two.
    windows = {
        cross_chosen = cross.window.chosen,
        beast_out = beast.custom.window,
        beast_out_chip = beast.custom.chip_window,
    },
    custom = {
        -- ChargeCross's extra chips, NumbrOpn's 10, the hand-shrink bug.
        hand_size = cross.hand_size,
        open = function(side: number)
            cross.window.open(side)
            beast.custom.open(side)
        end,
        confirmed = function(side: number)
            cross.window.confirmed(side)
            beast.custom.confirmed(side)
        end,
        choose_form = cross.window.choose,
        unchoose_form = cross.window.unchoose,
        chip_picked = beast.custom.chip_picked,
        chip_taken_back = beast.custom.chip_taken_back,
    },
    hooks = {
        -- What the save brings to the navi's stats, and a link navi's at its level; then the NaviCust's compile,
        -- which reads them; then the patch cards, which apply to what it made; then the round's bug frags.
        round_setup = function(side: number)
            save.round_setup(side)
            navicust.round_setup(side)
            patch_cards.apply(side)
            dark_chips.round_setup(side)
            -- Whether the emotion window shows the Beast Out count (./beast).
            beast.round_setup(side)
        end,
        -- Tired at the start, and the NaviCust's swing bug (./emotion).
        round_start = emotion.round_start,
        countered = emotion.countered,
        navi_tick = emotion.navi_tick,
        -- Beast Out's turns, its rush, Beast Over's berserk and the Cross special (./beast).
        turn_check = beast.turn_check,
        turn_started = beast.turn_started,
        custom_requested = beast.custom_requested,
        custom_closed = beast.custom_closed,
        chip_used = beast.chip_used,
        controller = beast.controller,
        takeover_requested = beast.takeover_requested,
        takeover = beast.takeover,
        form_reverted = beast.form_reverted,
        -- The bugs a hit inflicts: the NaviCust's by their codes, the HP bug's, and the hit bug as damage lands
        -- (./navicust/bugs).
        navi_bug = navicust_bugs.navi_bug,
        hit_bug = navicust_bugs.hit_bug,
        bug_mark = navicust_bugs.bug_mark,
        navi_flinched = navicust_bugs.navi_flinched,
        -- A dark chip's bug frag, its substitute, and the HP bug its use worsens (./dark_chips).
        chip_substitute = dark_chips.chip_substitute,
        chip_prepared = dark_chips.chip_prepared,
        -- The folder's rules, which tools ask (the simulation never does): the rules a folder breaks, and what they
        -- allow of one.
        folder_check = folder.check,
        folder_view = folder.view,
        -- What a tool shows of the side's setup that the rules alone know: what gives the navi its abilities, its
        -- bugs, the patch cards' MB.
        overview = function(side: number): SetupOverview?
            local out: SetupOverview = { abilities = {}, bugs = {}, lists = {} }
            navicust.overview(side, out)
            patch_cards.overview(side, navicust.card_bug, out)
            local navi = battle.navi(side).navi
            if out.charge_shot == nil then
                if navi.forms ~= nil then
                    out.charge_shot = { name = "charge_shot.buster" }
                elseif navi.id ~= nil then
                    out.charge_shot = { name = "charge_shot." .. navi.id }
                end
            end
            if out.back_special == nil and navi.forms == nil and navi.weapons ~= nil and navi.weapons.back_special ~= nil and navi.id ~= nil then
                out.back_special = { name = "back_special." .. navi.id }
            end
            return out
        end,
        -- What is wrong with a side's setup, which tools ask (the simulation never does): what the save brings, the
        -- patch cards, the NaviCust, the folder.
        validate = function(side: number): { SetupProblem }
            local out: { SetupProblem } = {}
            local function problem(p: SetupProblem)
                table.insert(out, p)
            end
            save.validate(side, problem)
            patch_cards.validate(side, problem)
            navicust.validate(side, problem)
            folder.validate(side, problem)
            return out
        end,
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
    -- What a tool shows of a side's setup, pane by pane (./panes).
    panels = require("@self/panels"),
    pools = require("@self/pools"),
    reactions = require("@self/reactions"),
    roles = require("@self/roles"),
    status = require("@self/status").rules,
}

return rules
