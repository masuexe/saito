--!strict
-- EXE3's battle statuses and status rules:
--   - Emotion Window disabled (`emotion = { enabled = false }`)
--   - Counter Hits disabled (`counter_hits = false`)
--   - Data-driven barrier rules (`barrier.types`), resolving EXE3's ID 8 FirstBarrier (plain 100 HP) vs BubbleWrap (ID 9)

local status = {
    paralyze = new.status {
        id = "paralyze",
        requests = 0x00000008,
        duration = 120,
        timer = "paralyze",
    },
    paralyze_90 = new.status {
        id = "paralyze-90",
        requests = 0x00000008,
        duration = 90,
        timer = "paralyze",
    },
    paralyze_140 = new.status {
        id = "paralyze-140",
        requests = 0x00000008,
        duration = 140,
        timer = "paralyze",
    },
    paralyze_180 = new.status {
        id = "paralyze-180",
        requests = 0x00000008,
        duration = 180,
        timer = "paralyze",
    },
    paralyze_190 = new.status {
        id = "paralyze-190",
        requests = 0x00000008,
        duration = 190,
        timer = "paralyze",
    },
    paralyze_240 = new.status {
        id = "paralyze-240",
        requests = 0x00000008,
        duration = 240,
        timer = "paralyze",
    },
    -- EXE3 Vine Bind (`0x30`/`0x31`/`0x32`, A6BE `0x080B4EF8`, `obj+0x2E` bit `0x0800`):
    -- stunned like paralysis, blinks green `0x03E0`, mashes out at 4f/tick, spawns `14-17` `wood-vines`.
    vine_bind_120 = new.status {
        id = "vine-bind-120",
        requests = 0x00040008,
        duration = 120,
        timer = "paralyze",
    },
    vine_bind_180 = new.status {
        id = "vine-bind-180",
        requests = 0x00040008,
        duration = 180,
        timer = "paralyze",
    },
    vine_bind_240 = new.status {
        id = "vine-bind-240",
        requests = 0x00040008,
        duration = 240,
        timer = "paralyze",
    },
    freeze = new.status {
        id = "freeze",
        requests = 0x00010000,
        duration = 180,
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
    confuse = new.status {
        id = "confuse",
        requests = 0x00000080,
        duration = 480,
        timer = "confuse",
    },
    confuse_4 = new.status {
        id = "confuse-4",
        requests = 0x00000080,
        duration = 4,
        timer = "confuse",
    },
    confuse_720 = new.status {
        id = "confuse-720",
        requests = 0x00000080,
        duration = 720,
        timer = "confuse",
    },
    confuse_960 = new.status {
        id = "confuse-960",
        requests = 0x00000080,
        duration = 960,
        timer = "confuse",
    },
    blind = new.status {
        id = "blind",
        requests = 0x00000020,
        duration = 480,
        timer = "blind",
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
    -- A6BE 0x080B5A20[4], MomQuake tremor (status 0x44).
    immobilize_26 = new.status {
        id = "immobilize-26",
        requests = 0x00000040,
        duration = 26,
        timer = "immobilize",
    },
    immobilize_30 = new.status {
        id = "immobilize-30",
        requests = 0x00000040,
        duration = 30,
        timer = "immobilize",
    },
    rules = {
        hp_drain = { periods = "stat", stops_while_paused = false },
        custom_drain = { periods = "stat", status = 0x1 },
        form_tick = false,
        form_keeps_back_special = true,
        flash_hides_on_clear = true,
        invis_hides_from_opponent = true,
        -- A6BE 0x080B4D48 + 0x080B5270: mercy invulnerability flashes white (2t on / 2t off) for the first 60t,
        -- then blinks visibility (1t off / 1t on) for the remaining 60t.
        mercy_white_flash_ticks = 60,
        -- A6BE 0x080B0B08..0x080B0B36: flinch writes anim 0x08 without resetting `anim_loaded` and ends when
        -- anim 0x08 finishes (23t), so subsequent flinching hits while already flinching do not restart it.
        flinch_restarts = false,
        missing_collision_status = 0xE3A02004,
        reactions = "flash_timer_first",
        reaction_actions = "plain",
        drag = { poses = { otherwise = 8 }, ending = "keeps_pose" },
        bugs_before_drain = true,
        no_charge_drive = false,
        hp_loss = "hit_drains_gauge",
        -- A6BE `0x080B4CD4..0x080B4CEA`: element-5 direct/poison damage (`col[+0x24]`: poison gas & poison panels)
        -- is counted into `total_damage_taken` (`mm_runtime[+0x50]`) for the NetBattle Damage Judge.
        direct_damage_judged = true,
        hit_sound = "by_navi",
        -- Data-driven barrier rules for EXE3:
        --   ID 1/2/3 = Barrier / Barr100 / Barr200 (plain HP barriers)
        --   ID 6/7   = Aura (100) / LifeAura (200) (threshold auras)
        --   ID 8     = FirstBarrier (0x080B048C: plain 100-HP barrier, NOT BubbleWrap!)
        --   ID 9     = BubbleWrap (1 HP, elec pop, 240-tick regrow)
        --   ID 0x10  = Popped state
        barrier = {
            stops_while_paused = true,
            ticks_while_dimmed = true,
            wind = "takes_away_passes",
            types = {
                { id = 1, wind_pops = true, threshold_aura = false },
                { id = 2, wind_pops = true, threshold_aura = false },
                { id = 3, wind_pops = true, threshold_aura = false },
                { id = 4, wind_pops = true, threshold_aura = false },
                { id = 6, wind_pops = true, threshold_aura = true },
                { id = 7, wind_pops = true, threshold_aura = true },
                { id = 10, wind_pops = true, threshold_aura = true },
                { id = 8, wind_pops = true, bubble = false, elec_pops = false, regrow = false, threshold_aura = false },
                {
                    id = 9,
                    wind_pops = true,
                    bubble = true,
                    elec_pops = true,
                    regrow = true,
                    regrow_ticks = 240,
                    regrow_hp = 1,
                    regrow_blocked_by_status = true,
                    threshold_aura = false,
                },
                { id = 0x10, popped = true },
            },
        },
        anti_traps = {
            -- A6BE 0x080B4C50 (`DispatchPlayerAntiTrap`) runs BEFORE `BarrierHandler` (`0x080B4C72`),
            -- and `TriggerAntiDmgTrap` (`0x080B4FFA`) tests `coll+0x2C & 0xFE000000` with NO damage
            -- minimum (so 0-dmg NrthWind triggers AntiDmg while `element == 5` drain/wind/status
            -- attacks strip `0xFF800000` in collision registration and never trigger it).
            before_barrier = true,
            interrupts_actions = true,
            damage_min = 0,
            armed_swallows_below = false,
            sword_spares = 0,
            drops_requests = 0,
            anti_recovery_instant = true,
            anti_damage_chip_variant = 3,
        },
        chip_destruction = "hand",
        pierce_ends_flash = false,
        -- A6BE 0x080B4E3E -> 0x080B5832: Paralyze (and Vine Bind 0x080B4EF8) immediately clear Invis/Flash/Mole.
        paralyze_clears_flash = true,
        hit_ends_submerged = false,
        -- Gen-1 (EXE1-3): no Emotion Window and no Counter Hits.
        emotion = { enabled = false },
        counter_hits = false,
        form_break = "any_form",
        weakness_hit_breaks_form = false,
        weakness_mark = "weak_element_damage",
        paused_navi = "stops_at_control",
        timers_while_paused = true,
        idle_stands = true,
        idle_asks_controller = false,
    },
}

return status
