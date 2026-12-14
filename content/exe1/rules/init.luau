--!strict
-- EXE1 rules definition: save/build setup, Armor form selection, folder checks, ADD hand_size, roles, and rule sections.

local add = require("@self/add")
local api = require("@self/api")
local armors = require("@self/armors")
local folder = require("@self/folder")
local fresh_stats = require("@self/fresh_stats")
local legality = require("@self/legality")
local buster_weapon = require("./navis/megaman/weapons/buster").weapon
local charged_weapon = require("./navis/megaman/weapons/charged_shot").weapon
local barriers = require("./lib/barriers")
local iron = require("./lib/iron_body")
local stealth = require("./lib/stealth")
local pa = require("./lib/pa")
local save = require("@self/save")

require("@self/builds")
require("@self/rulesets")

local exe1_rules: Rules = {
    state = api.STATE,
    setup = {
        navi = "navi",
        folder = schema.list({ chip = "chip", code = "code" }, 30),
        regular_chip = "u8?",
        hp = save.schema.hp,
        buster_attack = save.schema.buster_attack,
        buster_rapid = save.schema.buster_rapid,
        buster_charge = save.schema.buster_charge,
        armor = armors.schema.armor,
    },
    setup_defaults = {
        navi = "megaman",
        hp = save.defaults.hp,
        buster_attack = save.defaults.buster_attack,
        buster_rapid = save.defaults.buster_rapid,
        buster_charge = save.defaults.buster_charge,
        armor = armors.defaults.armor,
    },
    stats = {
        iron_ticks = "u16",
        pa_chip = "chip",
        pa_countdown = "chip",
        pa_ticks = "u16",
        pa_duration = "u16",
        pa_uses = "u8",
    },
    buttons = add.buttons,
    custom = {
        hand_size = add.hand_size,
    },
    hooks = {
        navi_tick = function(side: number, user: Object)
            iron.tick(side, user)
            pa.tick(side, user)
            stealth.tick(side, user)
            local stats = battle.navi(side)
            user.ticked = stats.iron_ticks > 0 or stats.pa_ticks > 0 or stats.pa_uses > 0 or api.state(side).stealth >= 2
        end,
        navi_palette = iron.palette,
        chip_used = function(side: number, user: Object, _chip: Chip, _weapon: Weapon?)
            stealth.chip_used(side, user)
        end,
        -- Act00_TurnReset (AREE 0x0805758A, AREJ 0x08057332): clears Bstr* override (0x080573C8),
        -- BblWrap1..3 (navi+0x0C != 0), and Dropdown/Popup (navi+0x0D != 1) on entry to Custom;
        -- keeps Barrier, LeafShld, all four Auras, and timed Invis1..3.
        custom_requested = function(side: number)
            local navi = battle.player(side)
            if navi and navi.has_collision then
                barriers.clear_bubble(navi)
                stealth.clear(navi)
                local stats = battle.navi(side)
                if stats.buster_weapon ~= buster_weapon then
                    stats.buster_weapon = buster_weapon
                    stats.charge_shot_weapon = charged_weapon
                    navi.buster_weapon = buster_weapon
                    navi.charge_shot_weapon = charged_weapon
                end
            end
        end,
        custom_closed = function(side: number)
            pa.clear(side)
        end,
        round_setup = function(side: number)
            save.round_setup(side)
            armors.round_setup(side)
        end,
        folder_check = folder.check,
        folder_view = folder.view,
        overview = function(side: number): SetupOverview?
            local out: SetupOverview = { abilities = {}, bugs = {}, lists = {}, charge_shot = { name = "charge_shot.buster" } }
            armors.overview(side, out)
            return out
        end,
        validate = function(side: number): { SetupProblem }
            local out: { SetupProblem } = {}
            local function problem(p: SetupProblem)
                table.insert(out, p)
            end
            save.validate(side, problem)
            legality.validate(side, rules.setup_of(side), problem)
            folder.validate(side, problem)
            return out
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

return exe1_rules
