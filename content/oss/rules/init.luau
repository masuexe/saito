--!strict
-- OSS rules definition: save/build setup, character selection, folder checks, ADD hand_size, roles, and rule sections.

local add = require("@self/add")
local api = require("@self/api")
local buster_weapon = require("./navis/megaman/weapons/buster").weapon
local charged_weapon = require("./navis/megaman/weapons/charged_shot").weapon
local star = require("./navis/megaman/star")
local lock = require("./lib/ss_lock")
local folder = require("@self/folder")
local fresh_stats = require("@self/fresh_stats")
local legality = require("@self/legality")
local barriers = require("./lib/barriers")
local grab = require("./lib/grab")
local iron = require("./lib/iron_body")
local stealth = require("./lib/stealth")
local pa = require("./lib/pa")
local field_objects = require("./chips/field/objects")
local field_slot = require("./chips/field/slot")
local save = require("@self/save")

require("@self/builds")
require("@self/rulesets")

local oss_rules: Rules = {
    state = api.STATE,
    setup = {
        navi = "navi",
        folder = schema.list({ chip = "chip", code = "code" }, 30),
        regular_chip = "u8?",
        hp = save.schema.hp,
        buster_attack = save.schema.buster_attack,
        buster_rapid = save.schema.buster_rapid,
        buster_charge = save.schema.buster_charge,
        character = { "exe", "star" },
    },
    setup_defaults = {
        navi = "megaman",
        hp = save.defaults.hp,
        buster_attack = save.defaults.buster_attack,
        buster_rapid = save.defaults.buster_rapid,
        buster_charge = save.defaults.buster_charge,
        character = "exe",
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
        weapons_loaded = function(side: number, user: Object)
            if rules.setup_of(side).character == "star" then
                user.ticked = true
            end
        end,
        navi_tick = function(side: number, user: Object)
            iron.tick(side, user)
            pa.tick(side, user)
            stealth.tick(side, user)
            local stats = battle.navi(side)
            if stats.form == star.form then
                star.input(side, user)
            end
            user.ticked = stats.form == star.form or stats.iron_ticks > 0 or stats.pa_ticks > 0 or stats.pa_uses > 0 or api.state(side).stealth >= 2
        end,
        navi_palette = iron.palette,
        navi_hit_shown = lock.hit,
        chip_used = function(side: number, user: Object, chip: Chip, _weapon: Weapon?)
            stealth.chip_used(side, user)
            lock.used(user, chip)
        end,
        -- on entry to Custom, even if this player sends no chips.
        custom_requested = function(side: number)
            lock.cancel(side)
            local navi = battle.player(side)
            if navi and navi.has_collision then
                barriers.clear_bubble(navi)
                stealth.clear(navi)
                local stats = battle.navi(side)
                local is_star = stats.form == star.form
                local def_buster = if is_star then star.form.weapons.buster else buster_weapon
                local def_charge = if is_star then star.form.weapons.charge_shot else charged_weapon
                if stats.buster_weapon ~= def_buster then
                    stats.buster_weapon = def_buster
                    stats.charge_shot_weapon = def_charge
                    navi.buster_weapon = def_buster
                    navi.charge_shot_weapon = def_charge
                end
            end
        end,
        custom_hold = function(side: number): number?
            if side == 0 then
                return grab.custom_hold()
            end
            return nil
        end,
        custom_closed = function(side: number)
            pa.clear(side)
        end,
        -- B6XJ OV0 0x0206CFA4: clear buffs, stealth, IronBody, Drain, PA queues,
        -- B-overrides, SS lock-on, per-side summons, and 4-slot placed field objects.
        max_mode_activated = function(side: number)
            local s = api.state(side)
            s.drain_ticks = 0
            local drain_fx = s.drain_aura
            if drain_fx and drain_fx.active then
                drain_fx:free()
            end
            s.drain_aura = nil
            pa.clear(side)
            field_slot.clear(side, true)
            if side == 0 then
                field_objects.clear_all()
            end
            local navi = battle.player(side)
            lock.reset(side, navi)
            if navi and navi.has_collision then
                stealth.clear_all(navi)
                local stats = battle.navi(side)
                local is_star = stats.form == star.form
                local def_buster = if is_star then star.form.weapons.buster else buster_weapon
                local def_charge = if is_star then star.form.weapons.charge_shot else charged_weapon
                stats.buster_weapon = def_buster
                stats.charge_shot_weapon = def_charge
                navi.buster_weapon = def_buster
                navi.charge_shot_weapon = def_charge
                navi.ticked = is_star
            end
        end,
        round_setup = save.round_setup,
        folder_check = folder.check,
        folder_view = folder.view,
        overview = function(side: number): SetupOverview?
            local out: SetupOverview = { abilities = {}, bugs = {}, lists = {}, charge_shot = { name = "charge_shot.buster" } }
            if rules.setup_of(side).character == "star" then
                out.charge_shot = { name = "charge_shot.star" }
                table.insert(out.abilities, { name = "shield" } :: SetupSource)
                table.insert(out.abilities, { name = "lock_on" } :: SetupSource)
            end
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

return oss_rules
