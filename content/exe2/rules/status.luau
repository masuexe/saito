--!strict
-- EXE2's battle statuses and status rules (`AE2E` `0x08083060..0x08083110`, `0x080852EE`, `0x080855DA`):
--   - Paralyze = 90f (including Elec Style ZapRing Charge Shot, `0x0808309C`), Freeze = 240f,
--     Bubble = 180f, Blind = 300f, Confuse = 180f, MagBomb Immobilize = 300f.
--   - All 10 Barriers & Auras (`0x04..=0x28` step `4`) have `wind_pops = false` (Wind/Fan/Tornado/Twister
--     NEVER strip Barriers or Auras in EXE2!).
--   - `BblWrap` (`0x08`): `elec_pops = false` (so `weak = "elec"` shatters `c.barrier = 0` permanently and
--     pierces without 2x doubling on non-Aqua bodies), regrows after `180`f.
--   - `LeafShld` (`0x0C`): `heals_owner = true` (absorbs 1 hit and heals owner by absorbed damage).
--   - `0x10..=0x28`: `threshold_aura = true` (blocks `< threshold` intact; breaks while absorbing `>= threshold`).

local status = {
    paralyze = new.status {
        id = "paralyze",
        requests = 0x00000008,
        duration = 90,
        timer = "paralyze",
        -- AE2E `0x080830BA`: Paralyze zeroes `col[+0x0B]` (`recv_hit_mod`), cancelling flinch & mercy flash!
        cancels_flinch = true,
    },
    paralyze_60 = new.status {
        id = "paralyze-60",
        requests = 0x00000008,
        duration = 60,
        timer = "paralyze",
        cancels_flinch = true,
    },
    paralyze_90 = new.status {
        id = "paralyze-90",
        requests = 0x00000008,
        duration = 90,
        timer = "paralyze",
        cancels_flinch = true,
    },
    paralyze_120 = new.status {
        id = "paralyze-120",
        requests = 0x00000008,
        duration = 120,
        timer = "paralyze",
        cancels_flinch = true,
    },
    paralyze_180 = new.status {
        id = "paralyze-180",
        requests = 0x00000008,
        duration = 180,
        timer = "paralyze",
        cancels_flinch = true,
    },
    freeze = new.status {
        id = "freeze",
        requests = 0x00010000,
        duration = 240,
        timer = "freeze",
        cancels_flinch = true,
    },
    bubble = new.status {
        id = "bubble",
        requests = 0x00020000,
        duration = 180,
        timer = "bubble",
        survives_counter = true,
    },
    blind = new.status {
        id = "blind",
        requests = 0x00000020,
        duration = 300,
        timer = "blind",
    },
    confuse = new.status {
        id = "confuse",
        requests = 0x00000080,
        duration = 180,
        timer = "confuse",
    },
    immobilize = new.status {
        id = "immobilize",
        requests = 0x00000040,
        duration = 120,
        timer = "immobilize",
    },
    immobilize_60 = new.status {
        id = "immobilize-60",
        requests = 0x00000040,
        duration = 60,
        timer = "immobilize",
    },
    immobilize_300 = new.status {
        id = "immobilize-300",
        requests = 0x00000040,
        duration = 300,
        timer = "immobilize",
    },
    rules = {
        hp_drain = { periods = "stat", stops_while_paused = false },
        custom_drain = { periods = "stat", status = 0x1 },
        form_tick = false,
        form_keeps_back_special = true,
        flash_hides_on_clear = true,
        -- AE2E 0x080851FC: link-battle Invis hides opponent body (and overhead HP via 0x0800DBA4).
        invis_hides_from_opponent = true,
        -- AE2E 0x08085F20: 60f white flash + 60f visibility blink (120f total mercy invincibility).
        mercy_white_flash_ticks = 60,
        flinch_restarts = false,
        missing_collision_status = 0xE3A02004,
        reactions = "flash_timer_first",
        reaction_actions = "plain",
        drag = { poses = { otherwise = 1 }, ending = "keeps_pose" },
        bugs_before_drain = true,
        no_charge_drive = false,
        hp_loss = "hit_drains_gauge",
        -- AE2E `0x08085BA4..0x08085BBA`: element-5 direct/poison damage (`col[+0x1E]`: poison gas & poison panels)
        -- is counted into `total_damage_taken` (`mm_runtime[+0x74]`) for the NetBattle Damage Judge.
        direct_damage_judged = true,
        hit_sound = "by_navi",
        barrier = {
            stops_while_paused = false,
            wind = "takes_away",
            types = {
                -- 0x04: Barrier (1-hit full absorb)
                { id = 0x04, wind_pops = false, threshold_aura = false },
                -- 0x08: BblWrap (1-hit, regrows after 180f; `elec_pops = false` so `weak = "elec"` shatters permanently without 2x)
                {
                    id = 0x08,
                    wind_pops = false,
                    bubble = true,
                    elec_pops = false,
                    regrow = true,
                    regrow_ticks = 180,
                    regrow_hp = 1,
                    regrow_blocked_by_status = false,
                    threshold_aura = false,
                },
                -- 0x0C: LeafShld (1-hit, heals owner by absorbed hit)
                { id = 0x0C, wind_pops = false, threshold_aura = false, heals_owner = true },
                -- 0x10: AquaAura (threshold 10, weak = "elec")
                { id = 0x10, wind_pops = false, threshold_aura = true },
                -- 0x14: FireAura (threshold 40, weak = "aqua")
                { id = 0x14, wind_pops = false, threshold_aura = true },
                -- 0x18: WoodAura (threshold 80, weak = "fire")
                { id = 0x18, wind_pops = false, threshold_aura = true },
                -- 0x1C: ElecAura (threshold 100, weak = "wood")
                { id = 0x1C, wind_pops = false, threshold_aura = true },
                -- 0x20: LifeAur1 (threshold 100)
                { id = 0x20, wind_pops = false, threshold_aura = true },
                -- 0x24: LifeAur2 (threshold 150)
                { id = 0x24, wind_pops = false, threshold_aura = true },
                -- 0x28: LifeAur3 (threshold 200)
                { id = 0x28, wind_pops = false, threshold_aura = true },
            },
        },
        -- AE2E 0x08085CFA (`MegaManAntiTrapDispatch`) runs BEFORE `BarrierAndAuraDamageIntake` (`0x080834FE`),
        -- and `MegaManAntiDmgCheck` (`0x08085D42`) tests `col+0x24 & 0xFE000000` with no damage minimum.
        anti_traps = { before_barrier = true, interrupts_actions = true, damage_min = 0, armed_swallows_below = false, sword_spares = 0x10000, drops_requests = 0 },
        chip_destruction = "hand",
        emotion = { enabled = false },
        counter_hits = false,
        form_break = "any_form",
        weakness_hit_breaks_form = false,
        weakness_mark = "weak_element_damage",
        paused_navi = "stops_at_control",
        link_body_hit_mod = 0,
        -- AE2E `Act00_MegaMan` (`0x080851AC`, `0x0808521C`): `BattleIsScreenDimmed` (`0x08010F84`) skips
        -- reaction state timers (Flinch, Paralyze, Freeze, Bubble), Mercy/Invis blink, and body timers while dimmed!
        timers_while_paused = false,
        idle_stands = true,
        idle_asks_controller = false,
    },
}

return status
