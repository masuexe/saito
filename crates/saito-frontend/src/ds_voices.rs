//! Presentation-only Nintendo DS battle voice observer for EXE5DS and
//! Operate Shooting Star (OSS / EXE1).
//!
//! Observes read-only [`Battle`] state transitions each fresh tick on the
//! local viewer's side and triggers authentic `SSAR` voice clips on
//! [`BattleAudio`] (EXE5DS: Lan, MegaMan, ProtoMan, Colonel; OSS / EXE1:
//! Lan, EXE MegaMan, Shooting Star MegaMan).
//!
//! Strictly isolated from battle simulation: never mutates [`Battle`], never
//! touches simulation RNG, and produces zero digest or wire-protocol changes.

use saito_audio::BattleAudio;
use saito_battle::actor::status as ai_status;
use saito_battle::battle::{battle_flags, fight, mode};
use saito_battle::collision::f1;
use saito_battle::content::{ChipClass, ChipFlags, StatRole};
use saito_battle::custom::screen::{Phase as CustomPhase, ProgramAdvanceStep};
use saito_battle::setup::effects;
use saito_battle::transform::{SequencerState, TransformPhase};
use saito_battle::Battle;
use saito_content_api::{keys, ChipHandle, FieldValue, FormHandle};
use saito_match::capabilities::{self, DsVoiceProfile};
use std::sync::atomic::{AtomicBool, Ordering};

/// Voice mixer channel for operator (Lan) callouts.
pub const CH_LAN: usize = 0;
/// Voice mixer channel for active Navi cries (MegaMan / SS MegaMan / ProtoMan / Colonel).
pub const CH_NAVI: usize = 1;

/// Global presentation toggle controlled by the host's Settings (`exe5ds_voices`).
static ENABLED: AtomicBool = AtomicBool::new(true);

/// Global presentation toggle controlled by the host's Settings (`oss_voices`).
static OSS_ENABLED: AtomicBool = AtomicBool::new(true);

/// Whether EXE5DS battle voices are currently enabled.
pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Enable or disable EXE5DS battle voices globally.
pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

/// Whether OSS / EXE1 battle voices are currently enabled.
pub fn oss_enabled() -> bool {
    OSS_ENABLED.load(Ordering::Relaxed)
}

/// Enable or disable OSS / EXE1 battle voices globally.
pub fn set_oss_enabled(on: bool) {
    OSS_ENABLED.store(on, Ordering::Relaxed);
}

/// Deterministic presentation-only hash (splitmix64) so random clip variant
/// selection never touches simulation RNG.
fn voice_hash(ticks: u32, side: u8, salt: u32) -> u32 {
    let mut z = ((ticks as u64) << 32) ^ ((side as u64) << 24) ^ (salt as u64) ^ 0x9E37_79B9_7F4A_7C15;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (z ^ (z >> 31)) as u32
}

/// SSAR voice ID offset for a voiced EXE5DS playable Navi (verified from
/// EXE5DS JP ARM9 table `0x020CBA48`: MegaMan = `+0`, ProtoMan = `+100`,
/// Colonel = `+200`, all other Team Navis = `None`).
///
/// DarkSoul (`dark_megaman`) is explicitly muted (`None`), matching EXE5DS
/// ARM9 checks on `NaviStats +0x58 != 0` (`0x02098A74`, `0x02098AC8`,
/// `0x02098AE0`, `0x02098B16`, `0x02002B1C`, `0x0221ED52`).
pub fn navi_voice_offset(navi_local_key: &str) -> Option<u16> {
    match navi_local_key {
        "megaman" => Some(0x00),
        "protoman" => Some(0x64),
        "colonel" => Some(0xC8),
        _ => None,
    }
}

/// Navi's Turn 1 Battle Start callout from EXE5DS ARM9 `0x02002AF0` / table
/// `0x020CBAC4` (called at `0x0208DABC` & `0x020A2B4E` on turn 1 start banner):
/// - MegaMan: `0x261..=0x264` (`V_ROCK0401..0404`, 4 clips)
/// - ProtoMan: `0x2C5..=0x2C7` (`V_BLUES0401..0403`, 3 clips)
/// - Colonel: `0x329..=0x32B` (`V_COLONEL0401..0403`, 3 clips)
/// - All other Team Navis / DarkSoul: silent (`None`).
pub fn battle_start_voice(navi_local_key: &str, variant: u32) -> Option<u16> {
    let table: &[u16] = match navi_local_key {
        "megaman" => &[0x261, 0x262, 0x263, 0x264],
        "protoman" => &[0x2C5, 0x2C6, 0x2C7],
        "colonel" => &[0x329, 0x32A, 0x32B],
        _ => return None,
    };
    Some(table[variant as usize % table.len()])
}

/// Navi's Danger Microphone Shout cry from EXE5DS `OV423` `T4 0x93`
/// (`0x0221ED44`, table `0x02223D10`), indexed by Navi and shout strength
/// tier (`0` = low, `1` = medium, `2` = high/Full Synchro):
/// - MegaMan: `[0x289, 0x28A, 0x286]` (`V_ROCK0811`, `0812`, `0808`)
/// - ProtoMan: `[0x2EE, 0x2ED, 0x2EC]` (`V_BLUES0812`, `0811`, `0810`)
/// - Colonel: `[0x352, 0x350, 0x34E]` (`V_COLONEL0812`, `0810`, `0808`)
/// - All other Team Navis / DarkSoul: silent (`None`).
pub fn danger_shout_voice(navi_local_key: &str, strength: u8) -> Option<u16> {
    let idx = (strength as usize).min(2);
    let table: [u16; 3] = match navi_local_key {
        "megaman" => [0x289, 0x28A, 0x286],
        "protoman" => [0x2EE, 0x2ED, 0x2EC],
        "colonel" => [0x352, 0x350, 0x34E],
        _ => return None,
    };
    Some(table[idx])
}

/// Lan's Soul Unison (`0x1FC..=0x207`) or Chaos Unison (`0x208..=0x213`) voice
/// for the 12 EXE5 Double Souls.
pub fn soul_voice(form_local_key: &str, chaos: bool) -> Option<u16> {
    let idx: u16 = match form_local_key {
        "protosoul" => 0,
        "magnetsoul" => 1,
        "gyrosoul" => 2,
        "napalmsoul" => 3,
        "searchsoul" => 4,
        "meddysoul" => 5,
        "colonelsoul" => 6,
        "knightsoul" => 7,
        "shadowsoul" => 8,
        "tomahawksoul" => 9,
        "numbersoul" => 10,
        "toadsoul" => 11,
        _ => return None,
    };
    Some(if chaos { 0x208 + idx } else { 0x1FC + idx })
}

/// Lan's Party Navi Change voices `(NC_id, PLS_id)` from ARM9 `0x021309E4`
/// (`BANK[37..=62]`).
pub fn navi_switch_voices(navi_local_key: &str) -> Option<(u16, u16)> {
    match navi_local_key {
        "megaman" => Some((0x214, 0x221)),
        "protoman" => Some((0x215, 0x222)),
        "magnetman" => Some((0x216, 0x223)),
        "gyroman" => Some((0x217, 0x224)),
        "napalmman" => Some((0x218, 0x225)),
        "searchman" => Some((0x219, 0x226)),
        "meddy" => Some((0x21A, 0x227)),
        "colonel" => Some((0x21B, 0x228)),
        "knightman" => Some((0x21C, 0x229)),
        "shadowman" => Some((0x21D, 0x22A)),
        "tomahawkman" => Some((0x21E, 0x22B)),
        "numberman" => Some((0x21F, 0x22C)),
        "toadman" => Some((0x220, 0x22D)),
        _ => None,
    }
}

/// Lan's Program Advance callout (`BANK[63..=81]`, `0x23E..=0x250`).
pub fn pa_voice(chip_local_key: &str, class: ChipClass) -> Option<u16> {
    let specific = match chip_local_key {
        "gigacan1" | "gigacan2" | "gigacan3" => Some(0x23F),
        "infvulc1" | "infvulc2" | "infvulc3" => Some(0x240),
        "boxer1" | "boxer2" | "boxer3" => Some(0x241),
        "suprspr1" | "suprspr2" | "suprspr3" => Some(0x242),
        "shakpar1" | "shakpar2" | "shakpar3" => Some(0x243),
        "cacdanc1" | "cacdanc2" | "cacdanc3" => Some(0x244),
        "h-burst" => Some(0x245),
        "lifesrd" => Some(0x246),
        "greatyo" => Some(0x247),
        "pithoky" => Some(0x248),
        "poisphar" => Some(0x249),
        "timebom" => Some(0x24A),
        "bodygrd" => Some(0x24B),
        "piledrvr" => Some(0x24C),
        "csmopris" => Some(0x24D),
        "wildbird" => Some(0x24E),
        "football" => Some(0x24F),
        "bignoise" => Some(0x250),
        _ => None,
    };
    specific.or_else(|| (class == ChipClass::ProgramAdvance).then_some(0x23E))
}

/// Damaging chip attack cry base ID (4 damage tiers matching ARM9 `0x02098A60`:
/// `<=80`, `<=139`, `<=200`, `>200`), 3 variants per tier.
pub fn chip_cry_voice(damage_total: u16, speaker_offset: u16, variant: u32) -> u16 {
    let base = if damage_total <= 80 {
        0x27F
    } else if damage_total <= 139 {
        0x282
    } else if damage_total <= 200 {
        0x285
    } else {
        0x288
    };
    base + (variant % 3) as u16 + speaker_offset
}

/// Hurt/damage cry ID (3 damage tiers matching ARM9 `0x02098B04` / `0x021309D8`:
/// `<70`, `<150`, `>=150`), 3 variants per tier.
pub fn hurt_cry_voice(damage_taken: u16, speaker_offset: u16, variant: u32) -> u16 {
    let base = if damage_taken < 70 {
        0x26E
    } else if damage_taken < 150 {
        0x271
    } else {
        0x274
    };
    base + (variant % 3) as u16 + speaker_offset
}

/// Drag / knockback cry (`0x02098AE0`, called solely from ARM9 `0x020615B4`
/// inside player Action 5 `start_drag`): 6 variants (`0x277..=0x27C`) + speaker offset.
pub fn status_cry_voice(speaker_offset: u16, variant: u32) -> u16 {
    0x277 + (variant % 6) as u16 + speaker_offset
}

/// Round Win (`0x02070FC4` / `0x02109800`) or Lose (`0x02074A3E`) result voice
/// for the observed side:
/// - Win: 3 HP/rank tiers (`0x268..=0x269` >=75% HP, `0x26A..=0x26B` >=25% HP,
///   `0x26C..=0x26D` <25% HP) + speaker offset.
/// - Lose: post-defeat line (`0x266..=0x267`) + speaker offset.
pub fn result_voice(won: bool, hp: u16, max_hp: u16, speaker_offset: u16, variant: u32) -> u16 {
    if won {
        let max_hp = max_hp.max(1) as u32;
        let hp = hp as u32;
        let base = if hp * 4 >= max_hp * 3 {
            0x268 // Rank >= 9 tier
        } else if hp * 4 >= max_hp {
            0x26A // Rank 5..=8 tier
        } else {
            0x26C // Rank <= 4 tier
        };
        base + (variant & 1) as u16 + speaker_offset
    } else {
        0x266 + (variant & 1) as u16 + speaker_offset
    }
}

// ---- Rockman EXE Operate Shooting Star (B6XJ) voice tables (shared by OSS & EXE1) ----

/// Turn 1 Battle Start callout from OSS OV0 `0x0206D400` / tables `0x02085508` (EXE)
/// and `0x02085510` (Shooting Star):
/// - EXE MegaMan: `0x1C8..=0x1CB` (`V_ROCK_BT_01..04`, 4 clips)
/// - SS MegaMan (`form == "star"`): `0x1FE..=0x201` (`V_SSR_BT_01..04`, 4 clips).
pub fn oss_battle_start_voice(is_ss: bool, variant: u32) -> u16 {
    let base = if is_ss { 0x1FE } else { 0x1C8 };
    base + (variant & 3) as u16
}

/// Lan's Program Advance banner callout (`V_NET_PA_000` = `0x132`, OV9 `0x021A4ACE`),
/// played when the Program Advance banner first appears.
pub const OSS_PA_BANNER_VOICE: u16 = 0x132;

/// Lan's Program Advance name callout (`V_NET_PA_001..030` = `0x133..=0x150`) from
/// OSS OV9 `0x021A4FF0` / table `0x021D00A8` (indexed by `chip_id - 202`), covering
/// all 38 OSS / EXE1 Program Advances.
pub fn oss_pa_voice(chip_local_key: &str) -> Option<u16> {
    Some(match chip_local_key {
        "z-canon1" | "z-canon2" | "z-canon3" => 0x133,
        "z-spread" => 0x134,
        "z-raton1" | "z-raton2" | "z-raton3" => 0x135,
        "z-arrow" => 0x136,
        "z-spear" => 0x137,
        "z-lance" => 0x138,
        "o-canon1" | "o-canon2" | "o-canon3" => 0x139,
        "o-spread" => 0x13A,
        "o-raton1" | "o-raton2" | "o-raton3" => 0x13B,
        "o-arrow" => 0x13C,
        "o-spear" => 0x13D,
        "o-lance" => 0x13E,
        "b-bomb" => 0x13F,
        "b-sword" => 0x140,
        "b-wave" => 0x141,
        "b-quake" => 0x142,
        "s-bomb" => 0x143,
        "s-sword" => 0x144,
        "s-wave" => 0x145,
        "s-quake" => 0x146,
        "pwr-canon" => 0x147,
        "hvystamp" => 0x148,
        "bgstrait" => 0x149,
        "bloodsuk" => 0x14A,
        "storm" => 0x14B,
        "gtsshoot" => 0x14C,
        "lifesavr" => 0x14D,
        "2xhero" => 0x14E,
        "dblrock" => 0x14F,
        "dblhero2" => 0x150,
        _ => return None,
    })
}

/// Chip attack cry from OSS OV0 `0x020709C0` (all 17 callers across `Act00` chip actions
/// in `0x020859F0`): maps each voiced chip key to its exact `(EXE, SS)` voice ID
/// (`V_ROCK_BT_05..07` = `0x1CC..=0x1D1`, `V_SSR_BT_05..07` = `0x202..=0x207`).
pub fn oss_chip_cry_voice(chip_local_key: &str, is_ss: bool) -> Option<u16> {
    let exe_id: u16 = match chip_local_key {
        // Act[3] swords -> BT_05 (0x1CC / 0x202)
        "sword" | "wideswrd" | "longswrd" | "fireswrd" | "elecswrd" | "aquaswrd"
        | "ftrsword" | "kngtswrd" | "heroswrd" | "muramasa" => 0x1CC,
        // Act[5] spreaders, Act[25] thunders, Act[23] sub>=3 rattons -> BT_06 (0x1CD / 0x203)
        "spreader" | "bubbler" | "heater" | "shotgun" | "crossgun"
        | "thunder1" | "thunder2" | "thunder3"
        | "ratton1" | "ratton2" | "ratton3" => 0x1CD,
        // Act[2] cannons, Act[8] shockwaves, Act[17] tri-arrows, Act[26] ringzaps, Act[23] sub<3 waves -> BT_06A (0x1CE / 0x204)
        "cannon" | "hicannon" | "m-cannon"
        | "shokwave" | "soniwave" | "dynawave"
        | "triarrow" | "trispear" | "trilance"
        | "ringzap1" | "ringzap2" | "ringzap3"
        | "wave" | "redwave" | "bigwave" => 0x1CE,
        // Act[9] sub<3 towers, Act[19] dash, Act[28] wind -> BT_06B (0x1CF / 0x205)
        "firetowr" | "aquatowr" | "woodtowr" | "dash" | "typhoon" | "huricane" | "cyclone" => 0x1CF,
        // Act[4] bombs/quakes/howitzer, Act[9] sub>=3 punches -> BT_06C (0x1D0 / 0x206)
        "lilbomb" | "crosbomb" | "bigbomb" | "minibomb"
        | "quake1" | "quake2" | "quake3" | "howitzer"
        | "gutspnch" | "icepunch" => 0x1D0,
        // Act[18] hammer, Act[27] bodyburn, Act[29] gaia -> BT_07 (0x1D1 / 0x207)
        "hammer" | "bodyburn" | "gaia1" | "gaia2" | "gaia3" => 0x1D1,
        _ => return None,
    };
    Some(if is_ss { exe_id + (0x202 - 0x1CC) } else { exe_id })
}

/// Hurt/damage cry from OSS OV0 `Act00_PlayHurtSfx` (`0x0206E548`) / tables `0x02085868`
/// (EXE) and `0x0208586E` (SS): 3 damage tiers (`<70`, `<140`, `>=140`):
/// - EXE MegaMan: `[0x1D2, 0x1D3, 0x1D4]` (`V_ROCK_BT_08..10`)
/// - SS MegaMan: `[0x208, 0x209, 0x20A]` (`V_SSR_BT_08..10`).
pub fn oss_hurt_cry_voice(damage_taken: u16, is_ss: bool) -> u16 {
    let tier: u16 = if damage_taken < 70 {
        0
    } else if damage_taken < 140 {
        1
    } else {
        2
    };
    (if is_ss { 0x208 } else { 0x1D2 }) + tier
}

/// Deletion cry from OSS OV0 `Act00_PlayDeathSfx` (`0x0206E524`):
/// - EXE MegaMan: `0x1D5` (`V_ROCK_BT_11`)
/// - SS MegaMan: `0x20B` (`V_SSR_BT_11`).
pub fn oss_deletion_voice(is_ss: bool) -> u16 {
    if is_ss { 0x20B } else { 0x1D5 }
}

/// Round Win (`OV9 0x021A5E68` / tables `0x021D0364` & `0x021D0394`) or Lose
/// (`OV10 0x021A82EC`) result voice for OSS / EXE1:
/// - Win: 3 HP/rank tiers (`>=75%`: `0x1D6..=0x1D7`, `>=25%`: `0x1D8..=0x1D9`,
///   `<25%`: `0x1DA..=0x1DB` for EXE; `0x20C..=0x211` for SS).
/// - Lose: NetBattle defeat lines (`0x1DF..=0x1E0` EXE; `0x1FC..=0x1FD` SS).
pub fn oss_result_voice(won: bool, hp: u16, max_hp: u16, is_ss: bool, variant: u32) -> u16 {
    if won {
        let max_hp = max_hp.max(1) as u32;
        let hp = hp as u32;
        let offset: u16 = if hp * 4 >= max_hp * 3 {
            0 // Rank 8..=11 tier (BT_12..13)
        } else if hp * 4 >= max_hp {
            2 // Rank 4..=7 tier (BT_14..15)
        } else {
            4 // Rank 0..=3 tier (BT_16..17)
        };
        let base = if is_ss { 0x20C } else { 0x1D6 };
        base + offset + (variant & 1) as u16
    } else {
        let base = if is_ss { 0x1FC } else { 0x1DF };
        base + (variant & 1) as u16
    }
}

/// Presentation-only state tracker that observes one console side of a DS-voiced
/// battle (EXE5DS or OSS/EXE1) and fires voice clips on [`BattleAudio`].
#[derive(Clone, Debug, Default)]
pub struct DsVoiceObserver {
    initialized: bool,
    last_ticks: u32,
    started_round: bool,
    prev_hp: Option<u16>,
    prev_total_damage: Option<u16>,
    prev_party_active: u8,
    prev_form: Option<FormHandle>,
    announced_form: Option<FormHandle>,
    prev_used_chip: Option<(ChipHandle, u8)>,
    prev_pa_active: bool,
    /// `(chip, kind, step, step_init, anim, open_anim)` for an active PA shot
    /// (`kind == 2`, `pa_ticks > 0` or `pa_uses > 0`) or buster chip override
    /// (`kind == 1`, `BstrSwrd`/`BstrBomb`/`BstrPnch`).
    prev_special_attack: Option<(ChipHandle, u8, u8, u8, u8, Option<u8>)>,
    prev_telop: Option<(u8, Option<ChipHandle>)>,
    prev_pa_step: Option<ProgramAdvanceStep>,
    pa_result_announced: bool,
    prev_danger: bool,
    prev_drag: bool,
    prev_sea_cry: bool,
    /// Practice-only easter egg: when enabled, stepping onto an EXE5 Sea panel
    /// (causing `f1::IMMOBILIZED` hold or `f1::BUBBLED` dive) plays `0x277..=0x27C`,
    /// preserving the original pre-S-157 quirk without affecting normal battles.
    sea_step_cry: bool,
    prev_transform_fade: bool,
    result_played: bool,
    deleted_played: bool,
}

impl DsVoiceObserver {
    pub fn new() -> Self {
        Self::default()
    }

    /// Enable or disable the Practice-only Sea-panel step cry easter egg.
    pub fn set_sea_step_cry(&mut self, on: bool) {
        self.sea_step_cry = on;
    }

    /// Whether the Practice-only Sea-panel step cry easter egg is enabled.
    pub fn sea_step_cry(&self) -> bool {
        self.sea_step_cry
    }

    /// Clear tracked state for a fresh round or battle restart (preserving config).
    pub fn reset(&mut self) {
        let sea_step_cry = self.sea_step_cry;
        *self = Self { sea_step_cry, ..Self::default() };
    }

    /// Observe `battle` from `side`'s console and fire any triggered EXE5DS
    /// battle voices into `audio`.
    pub fn observe(&mut self, battle: &Battle, side: u8, audio: &mut BattleAudio) {
        self.observe_with(battle, side, |clip, ch| audio.play_voice(clip, ch));
    }

    /// Observe `battle` from `side`'s console and pass each triggered
    /// `(ssar_clip_id, channel)` to `emit`.
    pub(crate) fn observe_with(&mut self, battle: &Battle, side: u8, emit: impl FnMut(u16, usize)) {
        self.observe_playback(battle, side, false, emit);
    }

    pub(crate) fn observe_playback(&mut self, battle: &Battle, side: u8, replay: bool, emit: impl FnMut(u16, usize)) {
        match capabilities::for_game(battle.content.game()).ds_voice_profile {
            DsVoiceProfile::Exe5Ds => {
                if enabled() {
                    self.observe_exe5(battle, side, emit);
                }
            }
            DsVoiceProfile::Oss => {
                if oss_enabled() {
                    self.observe_oss(battle, side, replay, emit);
                }
            }
            DsVoiceProfile::None => {}
        }
    }

    fn observe_exe5(&mut self, battle: &Battle, side: u8, mut emit: impl FnMut(u16, usize)) {
        let s = side as usize & 1;

        let ticks = battle.round.ticks;
        if self.initialized && ticks < self.last_ticks {
            self.reset();
        }

        let active_navi = battle.stats[s].navi;
        let navi_key = battle
            .content
            .defs
            .navis
            .get(active_navi.0 as usize)
            .map(|d| keys::local(&d.key))
            .unwrap_or("");
        let cur_party_active = battle.party[s].active;
        // EXE5DS ARM9 (`0x02098A60`, `0x02098ABC`, `0x02098AE0`, `0x02098B04`,
        // `0x02002AF0`, `0x0221ED44`) all gate Navi battle voices on
        // `NaviStats +0x58 == 0` (slot 0 / leader only). Non-leader party
        // members never play Navi cries or deletion screams.
        let leader_active = cur_party_active == 0;
        let speaker_offset = if leader_active { navi_voice_offset(navi_key) } else { None };
        let leader_navi = if leader_active || battle.party[s].count == 0 {
            active_navi
        } else {
            battle.party[s].members[0].navi
        };
        let leader_navi_key = battle
            .content
            .defs
            .navis
            .get(leader_navi.0 as usize)
            .map(|d| keys::local(&d.key))
            .unwrap_or("");
        let result_speaker_offset = navi_voice_offset(leader_navi_key);
        let player_ref = battle.player(side);
        let cur_hp = player_ref.map(|r| battle.objects.get(r).hp);
        // `actor.total_damage_taken` accumulates only direct hit damage (`final_damage`),
        // matching EXE5DS ARM9 `0x020629B0..0x02062A16` where hurt cries (`0x02098B04`)
        // trigger only on direct hits (`+0x78`), never on passive poison / HP-bug drain (`+0x84`).
        let cur_total_damage = player_ref
            .and_then(|r| battle.objects.get(r).actor)
            .map(|a| battle.actors.get(a).total_damage_taken);
        // ARM9 `0x020615B4` -> `0x02098AE0` (`0x277..=0x27C`) is called exclusively in
        // player Action 5 (`start_drag`, setting `f1::USING_ACTION | f1::DRAG`), never on
        // paralysis, Sea-panel `f1::IMMOBILIZED` hold, or Sea-panel `f1::BUBBLED` dive.
        let cur_drag = player_ref.is_some_and(|r| {
            battle.objects.get(r).collision.is_some_and(|c| {
                battle.collision.get(c).f1 & f1::DRAG != 0
            })
        });
        // Optional Practice-only easter egg (`sea_step_cry`): reproduces the original pre-S-157
        // quirk where stepping onto a Sea panel (`f1::IMMOBILIZED` hold or `f1::BUBBLED` dive)
        // triggers `0x277..=0x27C`.
        let cur_sea_cry = player_ref.is_some_and(|r| {
            battle.objects.get(r).collision.is_some_and(|c| {
                let coll = battle.collision.get(c);
                if coll.f1 & (f1::IMMOBILIZED | f1::BUBBLED) == 0 {
                    return false;
                }
                let panel = coll.panel;
                battle.field.panel(panel.x, panel.y).is_some_and(|p| {
                    battle.game_rules().panels.rule(p.kind).submerges
                })
            })
        });
        let cur_form = battle.stats[s].form;
        let cur_danger = battle.is_danger(side);
        let cur_used = battle.used_chips[s].map(|u| (u.chip, u.ticks));
        let cur_telop = battle.banner.telop.map(|t| (t.side, t.chip));
        let cur_pa = battle.custom.sides[s].screen.as_ref().and_then(|scr| match scr.phase {
            CustomPhase::ProgramAdvance { anim } => scr.program_advance.map(|pa| (anim.step, pa.chip)),
            _ => None,
        });
        let cur_pa_step = cur_pa.map(|(step, _)| step);
        let in_transform_fade = matches!(
            battle.transform_seq.state,
            SequencerState::Transform { phase: TransformPhase::FadeOut, .. }
        );

        if !self.initialized {
            self.initialized = true;
            self.last_ticks = ticks;
            self.prev_hp = cur_hp;
            self.prev_total_damage = cur_total_damage;
            self.prev_party_active = cur_party_active;
            self.prev_form = Some(cur_form);
            self.announced_form = None;
            self.prev_used_chip = cur_used;
            self.prev_telop = cur_telop;
            self.prev_pa_step = cur_pa_step;
            self.prev_danger = cur_danger;
            self.prev_drag = cur_drag;
            self.prev_sea_cry = cur_sea_cry;
            self.prev_transform_fade = in_transform_fade;
            return;
        }
        self.last_ticks = ticks;

        // 1. Battle Start (Turn 1 START_BANNER): ARM9 `0x02002AF0` / table `0x020CBAC4`
        //    Navi battle-start line (MegaMan `0x261..=0x264`, ProtoMan `0x2C5..=0x2C7`,
        //    Colonel `0x329..=0x32B`; other Team Navis / DarkSoul silent).
        if !self.started_round && battle.round.mode == mode::FIGHTING && battle.fight.state == fight::START_BANNER {
            self.started_round = true;
            if leader_active {
                let h = voice_hash(ticks, side, 0x11);
                if let Some(clip) = battle_start_voice(navi_key, h) {
                    emit(clip, CH_NAVI);
                }
            }
        }

        // 2. Program Advance Formation (Custom Screen PA reveal, ARM9 `0x0200CB1A` -> `0x0200CDC0`):
        //    fires at the exact `BannerIn -> Names` transition (20 ticks after PA banner holds).
        if let Some((ProgramAdvanceStep::Names, pa_chip)) = cur_pa
            && self.prev_pa_step != Some(ProgramAdvanceStep::Names)
            && let Some(chip_def) = battle.content.defs.chips.get(pa_chip.0 as usize)
        {
            let chip_data = battle.content.chip(pa_chip);
            if let Some(pa_clip) = pa_voice(keys::local(&chip_def.key), chip_data.class) {
                emit(pa_clip, CH_LAN);
            }
        }

        // 3. Party Navi Switch:
        //    - Custom-screen switch (`0x02007D64` / table `0x020CC204`): always `NC` (`0x214..=0x220`).
        //    - In-battle switch (`0x02098B90` / table `0x021309E4`): 50/50 `NC` or `PLS` (`0x221..=0x22D`).
        //    - Knockout take-back (`0x0202C25C` / `0x0202C2D8`, paused `0x0202BFCC` / `0x0202C058`):
        //      never calls `0x02098B90`, so no switch voice plays when a fallen partner returns to slot 0.
        if cur_party_active != self.prev_party_active {
            let is_switch_knockout = player_ref
                .and_then(|r| battle.objects.get(r).actor)
                .is_some_and(|a| battle.actors.get(a).status & ai_status::SWITCH_KNOCKOUT != 0);
            let prev_member_dead = (self.prev_party_active as usize) < battle.party[s].count as usize
                && battle.party[s].members[self.prev_party_active as usize].hp == 0;
            let is_knockout_take_back =
                cur_party_active == 0 && (self.prev_hp == Some(0) || prev_member_dead || is_switch_knockout);
            if !is_knockout_take_back
                && let Some((nc_id, pls_id)) = navi_switch_voices(navi_key)
            {
                let from_custom = battle.transform_seq.busy || battle.turn_transforms[s].navi_switch.is_some();
                let clip = if from_custom {
                    nc_id
                } else {
                    let h = voice_hash(ticks, side, 0x51);
                    if (h & 1) == 0 { nc_id } else { pls_id }
                };
                emit(clip, CH_LAN);
            }
            // Avoid mistaking the incoming navi's different HP / damage / status for damage or drag.
            self.prev_hp = cur_hp;
            self.prev_total_damage = cur_total_damage;
            self.prev_drag = cur_drag;
            self.prev_sea_cry = cur_sea_cry;
            self.deleted_played = false;
        }

        // 4. Soul Unison / Chaos Unison transformation (`0x0205FED6` -> `0x02007D64`):
        //    plays on `TransformPhase::FadeOut` entry for this side's own request.
        if in_transform_fade && !self.prev_transform_fade {
            let req = battle.transform_seq.requests[s];
            if let Some(form) = req.form
                && let Some(form_def) = battle.content.defs.forms.get(form.0 as usize)
                && let Some(clip) = soul_voice(keys::local(&form_def.key), req.alternate)
            {
                self.announced_form = Some(form);
                emit(clip, CH_LAN);
            }
        } else if self.prev_form.is_some_and(|prev| prev != cur_form) {
            if self.announced_form == Some(cur_form) {
                self.announced_form = None;
            } else if let Some(form_def) = battle.content.defs.forms.get(cur_form.0 as usize)
                && let Some(clip) = soul_voice(keys::local(&form_def.key), battle.turn_transforms[s].alternate)
            {
                emit(clip, CH_LAN);
            }
        }

        // 5. Chip Used (non-dimming via `used_chips[s]`, dimming/cut-in via `telop`):
        //    ARM9 `0x02007086` -> `0x02098A60` Navi attack cry (including PA chip execution,
        //    since Lan already called out the PA name during Custom Screen formation).
        let mut newly_used_chip: Option<(ChipHandle, u16)> = None;
        if let Some(used) = battle.used_chips[s] {
            let is_new = match self.prev_used_chip {
                None => true,
                Some((prev_chip, prev_ticks)) => prev_chip != used.chip || used.ticks > prev_ticks,
            };
            if is_new {
                newly_used_chip = Some((used.chip, used.damage.saturating_add(used.bonus)));
            }
        }
        if newly_used_chip.is_none()
            && let Some(telop) = battle.banner.telop
            && telop.side == side
            && let Some(chip) = telop.chip
            && self.prev_telop != Some((telop.side, Some(chip)))
        {
            newly_used_chip = Some((chip, telop.damage.saturating_add(telop.bonus)));
        }
        if let Some((chip, shown_dmg)) = newly_used_chip
            && let Some(offset) = speaker_offset
        {
            let chip_data = battle.content.chip(chip);
            let has_damage = (chip_data.flags.0 & ChipFlags::HAS_DAMAGE) != 0 || shown_dmg > 0;
            if has_damage {
                let dmg = if shown_dmg > 0 { shown_dmg } else { chip_data.damage };
                let h = voice_hash(ticks, side, chip.0 as u32 ^ 0xA3);
                emit(chip_cry_voice(dmg, offset, h), CH_NAVI);
            }
        }

        // 6. Danger Microphone Shout triggered (`OV423` `T4 0x93`, `0x0221ED44` / `0x02223D10`):
        if leader_active
            && self.prev_danger
            && !cur_danger
            && battle.mic_levels[s] >= 30
            && (battle.round.flags & battle_flags::DIMMED) != 0
        {
            let level = battle.mic_levels[s];
            let max_only = (battle.setup.settings.effects & effects::DS_SHOUT_MAX_ONLY) != 0;
            let strength = if max_only || level > 0x4B {
                2
            } else if level > 0x28 {
                1
            } else {
                0
            };
            if let Some(clip) = danger_shout_voice(navi_key, strength) {
                emit(clip, CH_NAVI);
            }
        }

        // 7. Drag / knockback cry (`0x020615B4` -> `0x02098AE0`, Action 5 `start_drag`),
        //    plus optional Practice-only Sea-panel step cry easter egg (`sea_step_cry`).
        let drag_cry = cur_drag && !self.prev_drag;
        let sea_cry = self.sea_step_cry && cur_sea_cry && !self.prev_sea_cry;
        if (drag_cry || sea_cry)
            && cur_hp.is_some_and(|hp| hp > 0)
            && let Some(offset) = speaker_offset
        {
            let h = voice_hash(ticks, side, 0x77);
            emit(status_cry_voice(offset, h), CH_NAVI);
        }

        // 8. Hurt cry (`0x02098B04`, direct hits only — excludes poison/HP-bug drain)
        //    & Deletion cry (`0x02098ABC`, any HP -> 0).
        let mut deleted_this_tick = false;
        if let (Some(prev), Some(cur)) = (self.prev_hp, cur_hp)
            && cur < prev
            && let Some(offset) = speaker_offset
        {
            if cur == 0 && !self.deleted_played {
                self.deleted_played = true;
                deleted_this_tick = true;
                emit(0x265 + offset, CH_NAVI);
            } else if cur > 0
                && let (Some(prev_dmg), Some(cur_dmg)) = (self.prev_total_damage, cur_total_damage)
                && cur_dmg > prev_dmg
            {
                let hit_dmg = cur_dmg - prev_dmg;
                // ARM9 `0x02098B04`: 2/8 (25%) chance on direct hit, using pure presentation hash.
                let h = voice_hash(ticks, side, ((cur as u32) << 16) | hit_dmg as u32);
                if (h & 7) >= 6 {
                    emit(hurt_cry_voice(hit_dmg, offset, h >> 3), CH_NAVI);
                }
            }
        }

        // 9. Round Win (`0x02070FC4` / `0x02109800`) & Lose (`0x02074A3E`) Result voices.
        //    `battle.fight.state` (`fight::WIN` / `fight::LOSE`) is relative to
        //    `battle.round.local_side`, so invert it when observing the opposite side
        //    (e.g. side 1 in netplay or replay playback).
        let side_won = if battle.round.mode == mode::FIGHTING {
            match battle.fight.state {
                fight::WIN => Some((side & 1) == (battle.round.local_side & 1)),
                fight::LOSE => Some((side & 1) != (battle.round.local_side & 1)),
                _ => None,
            }
        } else {
            None
        };
        if !self.result_played
            && let Some(won) = side_won
            && let Some(offset) = result_speaker_offset
        {
            self.result_played = true;
            if won {
                let h = voice_hash(ticks, side, 0x91);
                let clip = result_voice(true, cur_hp.unwrap_or(0), battle.stats[s].max_hp, offset, h);
                emit(clip, CH_NAVI);
            } else if !deleted_this_tick {
                // Deletion cry (`0x265`) plays ~90 frames earlier when HP hits 0;
                // when defeat begins, play the post-defeat line (`0x266..=0x267`)
                // unless deletion happened on this exact tick.
                let h = voice_hash(ticks, side, 0x92);
                let clip = result_voice(false, cur_hp.unwrap_or(0), battle.stats[s].max_hp, offset, h);
                emit(clip, CH_NAVI);
            }
        }

        self.prev_hp = cur_hp;
        self.prev_total_damage = cur_total_damage;
        self.prev_party_active = cur_party_active;
        self.prev_form = Some(cur_form);
        self.prev_used_chip = cur_used;
        self.prev_telop = cur_telop;
        self.prev_pa_step = cur_pa_step;
        self.prev_danger = cur_danger;
        self.prev_drag = cur_drag;
        self.prev_sea_cry = cur_sea_cry;
        self.prev_transform_fade = in_transform_fade;
    }

    fn observe_oss(&mut self, battle: &Battle, side: u8, replay: bool, mut emit: impl FnMut(u16, usize)) {
        let s = side as usize & 1;

        let ticks = battle.round.ticks;
        if self.initialized && ticks < self.last_ticks {
            self.reset();
        }

        let cur_form = battle.stats[s].form;
        let is_ss = battle
            .content
            .defs
            .forms
            .get(cur_form.0 as usize)
            .is_some_and(|d| keys::local(&d.key) == "star");
        let player_ref = battle.player(side);
        let cur_hp = player_ref.map(|r| battle.objects.get(r).hp);
        let cur_total_damage = player_ref
            .and_then(|r| battle.objects.get(r).actor)
            .map(|a| battle.actors.get(a).total_damage_taken);
        let cur_used = battle.used_chips[s].map(|u| (u.chip, u.ticks));
        let cur_pa_active = matches!(battle.stat(side, StatRole::PaTicks), Some(FieldValue::U16(t)) if t > 0)
            || matches!(battle.stat(side, StatRole::PaUses), Some(FieldValue::U8(u)) if u > 0);
        let cur_special_attack = player_ref.and_then(|r| {
            let obj = battle.objects.get(r);
            let actor = battle.actors.get(obj.actor?);
            if !actor.navi_action.is_attack() {
                return None;
            }
            let chip = actor.attack.chip?;
            let is_chip_attack = actor.attack.kind == 2;
            let is_buster_override = actor.attack.kind == 1
                && matches!(
                    actor.navi_action,
                    saito_battle::kinds::player::NaviAction::Content(h)
                        if matches!(
                            battle.content.defs.chip(chip).usage,
                            saito_battle::content::ChipUsage::Action(action) if action == h
                        )
                );
            (is_chip_attack || is_buster_override).then_some((
                chip,
                actor.attack.kind,
                actor.attack.step,
                actor.attack.step_init,
                obj.anim,
            ))
        });
        let cur_pa = battle.custom.sides[s].screen.as_ref().and_then(|scr| match scr.phase {
            CustomPhase::ProgramAdvance { anim } => scr.program_advance.map(|pa| (anim.step, anim.timer, pa.chip)),
            _ => None,
        });
        let cur_pa_step = cur_pa.map(|(step, _, _)| step);

        if !self.initialized {
            self.initialized = true;
            self.last_ticks = ticks;
            self.prev_hp = cur_hp;
            self.prev_total_damage = cur_total_damage;
            self.prev_form = Some(cur_form);
            self.prev_used_chip = cur_used;
            self.prev_pa_active = cur_pa_active;
            self.prev_special_attack = cur_special_attack
                .map(|(c, kind, step, step_init, anim)| (c, kind, step, step_init, anim, (step_init != 0).then_some(anim)));
            self.prev_pa_step = cur_pa_step;
            self.pa_result_announced = false;
            return;
        }
        self.last_ticks = ticks;

        // 1. Battle Start (Turn 1 START_BANNER, OV0 `0x0206D400` / `0x02085508` & `0x02085510`):
        // A seek can reset the observer. Use the recorded score and turn to
        // distinguish the set opening from subsequent banners.
        let opening = !replay || (battle.setup.score.round == 0 && battle.round.turn == 1);
        if opening && !self.started_round && battle.round.mode == mode::FIGHTING && battle.fight.state == fight::START_BANNER {
            self.started_round = true;
            let h = voice_hash(ticks, side, 0x11);
            emit(oss_battle_start_voice(is_ss, h), CH_NAVI);
        }

        // 2. Program Advance Formation (Custom Screen, OV9 `0x021A4AB4` & `0x021A4C78 -> 0x021A4FF0`):
        //    - `BannerIn` entry: Lan calls "Program Advance!" (`0x132`).
        //    - `Result` at `timer >= 0x10` (exact frame the PA name appears on screen):
        //      Lan calls the specific PA name (`0x133..=0x150`).
        match cur_pa {
            Some((ProgramAdvanceStep::BannerIn, _, _)) => {
                if self.prev_pa_step != Some(ProgramAdvanceStep::BannerIn) {
                    self.pa_result_announced = false;
                    emit(OSS_PA_BANNER_VOICE, CH_LAN);
                }
            }
            Some((ProgramAdvanceStep::Result, timer, pa_chip)) => {
                if !self.pa_result_announced
                    && timer >= 0x10
                    && let Some(chip_def) = battle.content.defs.chips.get(pa_chip.0 as usize)
                    && let Some(pa_clip) = oss_pa_voice(keys::local(&chip_def.key))
                {
                    self.pa_result_announced = true;
                    emit(pa_clip, CH_LAN);
                }
            }
            None => {
                self.pa_result_announced = false;
            }
            _ => {}
        }

        // 3. Chip Attack Cry (`OV0 0x020709C0`, all 17 callers across Act00 chip actions):
        //    Covers both normal chip launches (`used_chips[s]`) and timed/queued PA shots
        //    (`Z-Canon`, `B-Sword`, `B-Bomb`, etc., launched via `start_chip_attack(..., 2)`).
        let mut newly_used_chip: Option<ChipHandle> = None;
        if let Some(used) = battle.used_chips[s] {
            let is_new = match self.prev_used_chip {
                None => true,
                Some((prev_chip, prev_ticks)) => prev_chip != used.chip || used.ticks > prev_ticks,
            };
            if is_new {
                newly_used_chip = Some(used.chip);
            }
        }
        let next_special_attack = if let Some((chip, kind, step, step_init, anim)) = cur_special_attack {
            let (is_new, open_anim) = match self.prev_special_attack {
                None => (true, (step_init != 0).then_some(anim)),
                Some((prev_chip, prev_kind, prev_step, prev_step_init, prev_anim, prev_open_anim)) => {
                    if prev_chip != chip || prev_kind != kind {
                        (true, (step_init != 0).then_some(anim))
                    } else if step < prev_step
                        || step_init < prev_step_init
                        || (prev_open_anim == Some(anim) && anim != prev_anim)
                    {
                        (true, (step_init != 0).then_some(anim))
                    } else {
                        (false, prev_open_anim.or_else(|| (step_init != 0).then_some(anim)))
                    }
                }
            };
            if newly_used_chip.is_none() && is_new {
                newly_used_chip = Some(chip);
            }
            Some((chip, kind, step, step_init, anim, open_anim))
        } else {
            None
        };
        if let Some(chip) = newly_used_chip
            && let Some(chip_def) = battle.content.defs.chips.get(chip.0 as usize)
            && let Some(clip) = oss_chip_cry_voice(keys::local(&chip_def.key), is_ss)
        {
            emit(clip, CH_NAVI);
        }

        // 4. Hurt cry (`OV0 0x0206E548`, 50% on direct hit, 3 damage tiers) &
        //    Deletion cry (`OV0 0x0206E524`, HP -> 0).
        let mut deleted_this_tick = false;
        if let (Some(prev), Some(cur)) = (self.prev_hp, cur_hp)
            && cur < prev
        {
            if cur == 0 && !self.deleted_played {
                self.deleted_played = true;
                deleted_this_tick = true;
                emit(oss_deletion_voice(is_ss), CH_NAVI);
            } else if cur > 0
                && let (Some(prev_dmg), Some(cur_dmg)) = (self.prev_total_damage, cur_total_damage)
                && cur_dmg > prev_dmg
            {
                let hit_dmg = cur_dmg - prev_dmg;
                // OV0 `0x0206E558`: `(rng & 0xFF) < 0x80` (50% chance) on direct hit.
                let h = voice_hash(ticks, side, ((cur as u32) << 16) | hit_dmg as u32);
                if (h & 1) == 0 {
                    emit(oss_hurt_cry_voice(hit_dmg, is_ss), CH_NAVI);
                }
            }
        }

        // 5. Round Win (`OV9 0x021A5E68`) & Lose (`OV10 0x021A82EC`) Result voices.
        let side_won = if battle.round.mode == mode::FIGHTING {
            match battle.fight.state {
                fight::WIN => Some((side & 1) == (battle.round.local_side & 1)),
                fight::LOSE => Some((side & 1) != (battle.round.local_side & 1)),
                _ => None,
            }
        } else {
            None
        };
        if !self.result_played
            && let Some(won) = side_won
        {
            self.result_played = true;
            if won {
                let h = voice_hash(ticks, side, 0x91);
                let clip = oss_result_voice(true, cur_hp.unwrap_or(0), battle.stats[s].max_hp, is_ss, h);
                emit(clip, CH_NAVI);
            } else if !deleted_this_tick {
                let h = voice_hash(ticks, side, 0x92);
                let clip = oss_result_voice(false, cur_hp.unwrap_or(0), battle.stats[s].max_hp, is_ss, h);
                emit(clip, CH_NAVI);
            }
        }

        self.prev_hp = cur_hp;
        self.prev_total_damage = cur_total_damage;
        self.prev_form = Some(cur_form);
        self.prev_used_chip = cur_used;
        self.prev_pa_active = cur_pa_active;
        self.prev_special_attack = next_special_attack;
        self.prev_pa_step = cur_pa_step;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speaker_offsets_and_battle_start_and_shout_match_arm9_tables() {
        assert_eq!(navi_voice_offset("megaman"), Some(0));
        assert_eq!(navi_voice_offset("dark_megaman"), None);
        assert_eq!(navi_voice_offset("protoman"), Some(0x64));
        assert_eq!(navi_voice_offset("colonel"), Some(0xC8));
        assert_eq!(navi_voice_offset("gyroman"), None);
        assert_eq!(navi_voice_offset("tomahawkman"), None);

        // ARM9 0x020CBAC4 Battle Start Navi callouts
        assert_eq!(battle_start_voice("megaman", 0), Some(0x261));
        assert_eq!(battle_start_voice("megaman", 3), Some(0x264));
        assert_eq!(battle_start_voice("protoman", 0), Some(0x2C5));
        assert_eq!(battle_start_voice("protoman", 2), Some(0x2C7));
        assert_eq!(battle_start_voice("protoman", 3), Some(0x2C5));
        assert_eq!(battle_start_voice("colonel", 0), Some(0x329));
        assert_eq!(battle_start_voice("colonel", 2), Some(0x32B));
        assert_eq!(battle_start_voice("dark_megaman", 0), None);
        assert_eq!(battle_start_voice("gyroman", 0), None);

        // OV423 0x02223D10 Danger Shout cries by strength tier (0, 1, 2)
        assert_eq!(danger_shout_voice("megaman", 0), Some(0x289));
        assert_eq!(danger_shout_voice("megaman", 1), Some(0x28A));
        assert_eq!(danger_shout_voice("megaman", 2), Some(0x286));
        assert_eq!(danger_shout_voice("protoman", 0), Some(0x2EE));
        assert_eq!(danger_shout_voice("protoman", 1), Some(0x2ED));
        assert_eq!(danger_shout_voice("protoman", 2), Some(0x2EC));
        assert_eq!(danger_shout_voice("colonel", 0), Some(0x352));
        assert_eq!(danger_shout_voice("colonel", 1), Some(0x350));
        assert_eq!(danger_shout_voice("colonel", 2), Some(0x34E));
        assert_eq!(danger_shout_voice("dark_megaman", 2), None);
        assert_eq!(danger_shout_voice("tomahawkman", 2), None);

        // ARM9 0x02098AE0 Status/stun cry (6 variants)
        assert_eq!(status_cry_voice(0, 0), 0x277);
        assert_eq!(status_cry_voice(0, 5), 0x27C);
        assert_eq!(status_cry_voice(0x64, 1), 0x2DC);
        assert_eq!(status_cry_voice(0xC8, 2), 0x341);
    }

    #[test]
    fn damage_tiers_match_arm9_thresholds() {
        // Chip cries: <=80, <=139, <=200, >200
        assert_eq!(chip_cry_voice(80, 0, 0), 0x27F);
        assert_eq!(chip_cry_voice(81, 0, 0), 0x282);
        assert_eq!(chip_cry_voice(139, 0, 0), 0x282);
        assert_eq!(chip_cry_voice(140, 0, 0), 0x285);
        assert_eq!(chip_cry_voice(200, 0, 0), 0x285);
        assert_eq!(chip_cry_voice(201, 0, 0), 0x288);
        assert_eq!(chip_cry_voice(50, 0x64, 2), 0x2E5);
        assert_eq!(chip_cry_voice(300, 0xC8, 1), 0x351);

        // Hurt cries: <70, <150, >=150
        assert_eq!(hurt_cry_voice(69, 0, 0), 0x26E);
        assert_eq!(hurt_cry_voice(70, 0, 0), 0x271);
        assert_eq!(hurt_cry_voice(149, 0, 0), 0x271);
        assert_eq!(hurt_cry_voice(150, 0, 0), 0x274);
        assert_eq!(hurt_cry_voice(150, 0x64, 2), 0x2DA);
        assert_eq!(hurt_cry_voice(150, 0xC8, 2), 0x33E);
    }

    #[test]
    fn all_souls_navis_and_program_advances_map_to_ssar_ids() {
        let souls = [
            "protosoul", "magnetsoul", "gyrosoul", "napalmsoul", "searchsoul", "meddysoul",
            "colonelsoul", "knightsoul", "shadowsoul", "tomahawksoul", "numbersoul", "toadsoul",
        ];
        for (i, s) in souls.iter().enumerate() {
            assert_eq!(soul_voice(s, false), Some(0x1FC + i as u16));
            assert_eq!(soul_voice(s, true), Some(0x208 + i as u16));
        }

        let navis = [
            "megaman", "protoman", "magnetman", "gyroman", "napalmman", "searchman", "meddy",
            "colonel", "knightman", "shadowman", "tomahawkman", "numberman", "toadman",
        ];
        for (i, n) in navis.iter().enumerate() {
            assert_eq!(navi_switch_voices(n), Some((0x214 + i as u16, 0x221 + i as u16)));
        }

        let pas = [
            ("gigacan1", 0x23F),
            ("infvulc2", 0x240),
            ("boxer3", 0x241),
            ("suprspr1", 0x242),
            ("shakpar2", 0x243),
            ("cacdanc3", 0x244),
            ("h-burst", 0x245),
            ("lifesrd", 0x246),
            ("greatyo", 0x247),
            ("pithoky", 0x248),
            ("poisphar", 0x249),
            ("timebom", 0x24A),
            ("bodygrd", 0x24B),
            ("piledrvr", 0x24C),
            ("csmopris", 0x24D),
            ("wildbird", 0x24E),
            ("football", 0x24F),
            ("bignoise", 0x250),
        ];
        for (key, expected) in pas {
            assert_eq!(pa_voice(key, ChipClass::ProgramAdvance), Some(expected));
        }
        assert_eq!(pa_voice("unknown_pa", ChipClass::ProgramAdvance), Some(0x23E));
        assert_eq!(pa_voice("cannon", ChipClass::Standard), None);
    }

    #[test]
    fn voice_observer_triggers_on_exe5_battle_without_affecting_digest() {
        use crate::driver::{InFight, LivePlayer, Opponent};
        use crate::player::Player;
        use saito_audio::{BattleAudio, Songs};
        use saito_battle::battle::mode;
        use saito_match::Set;
        use std::collections::BTreeMap;
        use std::sync::Arc;

        let content = saito_match::testing::exe5_content();
        let m = saito_match::pick::live(&content, "exe5", 11, None).expect("exe5 live match");
        let set_a = Set::of(&content, &m, 11);
        let set_b = Set::of(&content, &m, 11);

        // Minimal silent M4A bank + synthetic DS voice bank containing Battle Start + chip cries.
        let m4a_bank = Arc::new(m4a::SoundBank {
            mixer: m4a::bank::MixerConfig {
                mix_rate: 13_379,
                ds_channels: 4,
                master_volume: 15,
                reverb: 0,
                dac_resolution: 1,
            },
            players: Vec::new(),
            songs: Vec::new(),
            voicegroups: Vec::new(),
            key_maps: Vec::new(),
            samples: Vec::new(),
            waves: Vec::new(),
        });
        let songs = Songs::numbers(content.assets.sounds.len().max(1));
        let wave = sdat::Wave {
            samples: (0..2048).map(|i| if (i / 12) % 2 == 0 { 14000 } else { -14000 }).collect(),
            sample_rate: 11_025,
            looped: false,
            loop_start: 0,
            loop_end: 2048,
        };
        let mut clips = BTreeMap::new();
        for id in (0x261u16..=0x28A)
            .chain(0x2C5..=0x2EE)
            .chain(0x329..=0x352)
        {
            clips.insert(id, sdat::VoiceClip { volume: 88, steps: vec![sdat::VoiceStep { wave: 0, delay_samples: 0 }] });
        }
        let voice_bank = Arc::new(sdat::VoiceBank { waves: vec![wave], clips });

        let audio_silent = BattleAudio::new(m4a_bank.clone(), songs.clone());
        let mut audio_voiced = BattleAudio::new(m4a_bank, songs);
        audio_voiced.set_voice_bank(Some(voice_bank));

        set_enabled(true);
        let opp = Opponent { in_fight: InFight::AttacksAtRandom, ..Opponent::default() };
        let mut p_silent = Player::with(
            crate::testing::graphics(&content, 0x7FFF).renderer(crate::game::Enhancements::NONE, None),
            None,
            Some(audio_silent),
            Box::new(LivePlayer::against(set_a, opp.clone(), 5)),
        );
        let mut p_voiced = Player::with(
            crate::testing::graphics(&content, 0x7FFF).renderer(crate::game::Enhancements::NONE, None),
            None,
            Some(audio_voiced),
            Box::new(LivePlayer::against(set_b, opp, 5)),
        );

        let (mut samples_silent, mut samples_voiced) = (Vec::new(), Vec::new());
        let mut custom_step = 0u8;
        for tick in 0..350u32 {
            // Pick first chip and confirm custom screen once it finishes sliding in.
            let choosing = p_silent
                .battle()
                .presented(0)
                .is_some_and(|p| p.screen.phase == saito_battle::custom::Phase::Choosing);
            if choosing {
                if custom_step == 0 {
                    p_silent.choose(saito_battle::ScreenChoice::Pick(0));
                    p_voiced.choose(saito_battle::ScreenChoice::Pick(0));
                    custom_step = 1;
                } else if custom_step == 1 {
                    p_silent.choose(saito_battle::ScreenChoice::Ok);
                    p_voiced.choose(saito_battle::ScreenChoice::Ok);
                    custom_step = 2;
                }
            } else {
                custom_step = 0;
            }
            let btn = if p_silent.battle().round.mode == mode::FIGHTING && tick % 10 == 0 {
                saito_battle::input::keys::A
            } else {
                0
            };
            assert!(p_silent.tick(btn));
            assert!(p_voiced.tick(btn));
            p_silent.take_samples(&mut samples_silent);
            p_voiced.take_samples(&mut samples_voiced);
        }

        assert!(p_voiced.battle().round.turn >= 1, "fight must have started");
        // Strict simulation isolation: digests must be 100% bit-identical!
        assert_eq!(p_silent.battle().digest(), p_voiced.battle().digest(), "DS voices must never alter Battle digest");
        let peak_silent = samples_silent.iter().flat_map(|s| *s).map(f32::abs).fold(0.0_f32, f32::max);
        let peak_voiced = samples_voiced.iter().flat_map(|s| *s).map(f32::abs).fold(0.0_f32, f32::max);
        assert_eq!(peak_silent, 0.0, "silent M4A bank without voices stays silent");
        assert!(peak_voiced > 0.1, "EXE5 battle must trigger audible DS voices, peak={peak_voiced}");
    }

    #[test]
    fn result_voice_tiers_and_defeat_match_arm9() {
        // MegaMan (+0), ProtoMan (+0x64), Colonel (+0xC8)
        for offset in [0u16, 0x64, 0xC8] {
            // Win Rank >= 9 (>=75% HP): 0x268..=0x269 + offset
            assert_eq!(result_voice(true, 1000, 1000, offset, 0), 0x268 + offset);
            assert_eq!(result_voice(true, 750, 1000, offset, 1), 0x269 + offset);
            // Win Rank 5..=8 (25%..75% HP): 0x26A..=0x26B + offset
            assert_eq!(result_voice(true, 749, 1000, offset, 0), 0x26A + offset);
            assert_eq!(result_voice(true, 250, 1000, offset, 1), 0x26B + offset);
            // Win Rank <= 4 (<25% HP): 0x26C..=0x26D + offset
            assert_eq!(result_voice(true, 249, 1000, offset, 0), 0x26C + offset);
            assert_eq!(result_voice(true, 1, 1000, offset, 1), 0x26D + offset);
            // Defeat: 0x266..=0x267 + offset
            assert_eq!(result_voice(false, 0, 1000, offset, 0), 0x266 + offset);
            assert_eq!(result_voice(false, 500, 1000, offset, 1), 0x267 + offset);
        }
    }

    /// S-142: `battle.fight.state` (`fight::WIN` / `fight::LOSE`) is relative to
    /// `battle.round.local_side`, not the observed viewer `side`. Verify that both
    /// side 0 and side 1 play victory clips (`0x268..=0x26D`) when they win and
    /// defeat clips (`0x266..=0x267`) when they lose, under both `round.local_side == 0`
    /// and `round.local_side == 1`, and across consecutive rounds in a multi-round set.
    #[test]
    fn result_voices_follow_observed_side_not_round_local_side() {
        use saito_battle::input::PlayerTick;
        use saito_battle::ScreenChoice;

        set_enabled(true);
        let content = saito_match::testing::exe5_content();
        let m = saito_match::pick::live(&content, "exe5", 11, None).expect("exe5 live match");

        let run_round = |obs: &mut [DsVoiceObserver; 2], local_side: u8, winner_side: u8| {
            let mut setup = m.round(&content, 0x5EED);
            setup.local_side = local_side;
            let mut b = Battle::new(setup, content.clone());
            let mut fired: [Vec<u16>; 2] = [Vec::new(), Vec::new()];
            let mut ko_triggered = false;

            for t in 0..1200u32 {
                let mut input = [PlayerTick::default(); 2];
                for s in 0..2 {
                    if b.presented(s as u8).is_some_and(|p| p.screen.phase == saito_battle::custom::Phase::Choosing) && t % 2 == 0 {
                        input[s] = PlayerTick::default().with_choice(Some(ScreenChoice::Ok));
                    }
                }
                b.tick(&input, Default::default());

                if !ko_triggered && b.round.mode == mode::FIGHTING && b.fight.state == fight::FIGHTING {
                    let loser = winner_side ^ 1;
                    if let Some(r) = b.player(loser) {
                        b.objects.get_mut(r).hp = 0;
                        ko_triggered = true;
                    }
                }

                for side in 0..2u8 {
                    obs[side as usize].observe_with(&b, side, |clip, _| fired[side as usize].push(clip));
                }

                if b.round_end().is_some() {
                    break;
                }
            }
            assert!(ko_triggered, "local_side={local_side} winner={winner_side}: fight never started");

            let winner_clips = &fired[winner_side as usize];
            let loser_clips = &fired[(winner_side ^ 1) as usize];

            let win_voices: Vec<u16> = winner_clips.iter().copied().filter(|c| (0x268..=0x26D).contains(c)).collect();
            let winner_defeat_voices: Vec<u16> = winner_clips.iter().copied().filter(|c| (0x266..=0x267).contains(c)).collect();
            assert_eq!(
                win_voices.len(),
                1,
                "local_side={local_side} winner={winner_side}: winner must play exactly one win voice, got {winner_clips:#x?}"
            );
            assert!(
                winner_defeat_voices.is_empty(),
                "local_side={local_side} winner={winner_side}: winner must never play a defeat voice, got {winner_clips:#x?}"
            );

            let loser_deletion: Vec<u16> = loser_clips.iter().copied().filter(|&c| c == 0x265).collect();
            let loser_defeat_voices: Vec<u16> = loser_clips.iter().copied().filter(|c| (0x266..=0x267).contains(c)).collect();
            let loser_win_voices: Vec<u16> = loser_clips.iter().copied().filter(|c| (0x268..=0x26D).contains(c)).collect();
            assert_eq!(
                loser_deletion.len(),
                1,
                "local_side={local_side} winner={winner_side}: loser must play deletion cry 0x265, got {loser_clips:#x?}"
            );
            assert_eq!(
                loser_defeat_voices.len(),
                1,
                "local_side={local_side} winner={winner_side}: loser must play exactly one defeat voice, got {loser_clips:#x?}"
            );
            assert!(
                loser_win_voices.is_empty(),
                "local_side={local_side} winner={winner_side}: loser must never play a win voice, got {loser_clips:#x?}"
            );
        };

        // Test all 4 (round.local_side, winner_side) combinations with fresh observers.
        for local_side in [0u8, 1u8] {
            for winner_side in [0u8, 1u8] {
                let mut obs = [DsVoiceObserver::new(), DsVoiceObserver::new()];
                run_round(&mut obs, local_side, winner_side);
            }
        }

        // Test consecutive rounds reusing the same observers (without manual reset):
        // ticks drop back to 1 on round 2, automatically resetting `result_played`.
        let mut set_obs = [DsVoiceObserver::new(), DsVoiceObserver::new()];
        run_round(&mut set_obs, 0, 1);
        run_round(&mut set_obs, 0, 0);
    }

    #[test]
    fn exe5_sea_panel_cry_is_silent_by_default_and_plays_when_practice_toggle_enabled() {
        use saito_battle::Battle;
        use saito_battle::input::{keys, PlayerTick, ScreenChoice};

        set_enabled(true);
        let content = saito_match::testing::exe5_content();
        let sea_kind = content.rules().panels.named("sea").expect("EXE5 sea panel");
        let is_drag_cry = |c: u16| (0..6).any(|v| status_cry_voice(0, v) == c);

        let setup_fight = || {
            let mut m = saito_match::pick::live(&content, "exe5", 11, None).expect("exe5 live match");
            // Use the plain link-battle stage (no obstacles blocking movement) and clear FloatShoe/bugs.
            m.rounds[0].stage = saito_match::link_battle_stages(&content, "exe5").first().copied();
            let mut b = Battle::new(m.round(&content, 0x5EED), content.clone());
            let mut obs = DsVoiceObserver::new();
            for t in 0..800u32 {
                let mut input = [PlayerTick::default(); 2];
                for s in 0..2 {
                    if b.presented(s as u8).is_some_and(|p| p.screen.phase == saito_battle::custom::Phase::Choosing) && t % 2 == 0 {
                        input[s] = PlayerTick::default().with_choice(Some(ScreenChoice::Ok));
                    }
                }
                b.tick(&input, Default::default());
                obs.observe_with(&b, 0, |_, _| {});
                if b.round.mode == mode::FIGHTING && b.fight.state == fight::FIGHTING {
                    break;
                }
            }
            (b, obs)
        };

        // 1. Real step onto an EXE5 Sea panel (triggers `panel_types.holds(20)` -> `f1::IMMOBILIZED`):
        //    - Default (`sea_step_cry == false`): MUST NOT play `0x277..=0x27C`.
        //    - Practice toggle On (`sea_step_cry == true`): MUST play `0x277..=0x27C`.
        for sea_toggle in [false, true] {
            let (mut b, mut obs) = setup_fight();
            obs.set_sea_step_cry(sea_toggle);
            let p0 = b.player(0).expect("side 0 player");
            let c0 = b.objects.get(p0).collision.expect("player collision");
            // Ensure MegaMan is grounded (no FloatShoe from the picked build) and normal element.
            b.collision.get_mut(c0).f1 &= !f1::FLOATSHOE;
            let pos = b.objects.get(p0).panel;
            let target_x = if pos.x < 3 { pos.x + 1 } else { pos.x - 1 };
            let dir_key = if target_x > pos.x { keys::RIGHT } else { keys::LEFT };
            b.set_panel_type(target_x, pos.y, sea_kind);

            let mut clips = Vec::new();
            let mut held_by_sea = false;
            for _ in 0..40u32 {
                let mut input = [PlayerTick::default(); 2];
                if b.objects.get(p0).panel.x != target_x {
                    input[0].held = dir_key;
                }
                b.tick(&input, Default::default());
                obs.observe_with(&b, 0, |clip, _| clips.push(clip));
                let c0 = b.objects.get(p0).collision.expect("player collision");
                if b.collision.get(c0).f1 & f1::IMMOBILIZED != 0 {
                    held_by_sea = true;
                }
            }
            assert_eq!(b.objects.get(p0).panel.x, target_x, "MegaMan must have moved onto the Sea panel");
            assert!(held_by_sea, "stepping onto EXE5 Sea panel must immobilize non-Aqua MegaMan");
            assert_eq!(
                clips.iter().copied().any(is_drag_cry),
                sea_toggle,
                "sea_step_cry={sea_toggle}: clips={clips:#x?}"
            );
        }

        // 2. Verify flag transitions on a Sea panel vs non-Sea panel + ARM9 `f1::DRAG` + `reset()` preservation.
        let (mut b, mut obs) = setup_fight();
        let p0 = b.player(0).expect("side 0 player");
        let c0 = b.objects.get(p0).collision.expect("player collision");
        let pos = b.collision.get(c0).panel;

        // Non-Sea panel: paralysis and immobilize do NOT emit `0x277..=0x27C`, even with `sea_step_cry == true`.
        obs.set_sea_step_cry(true);
        b.collision.get_mut(c0).f1 |= f1::PARALYZED | f1::IMMOBILIZED;
        let mut normal_clips = Vec::new();
        obs.observe_with(&b, 0, |clip, _| normal_clips.push(clip));
        assert!(
            !normal_clips.iter().copied().any(is_drag_cry),
            "non-Sea immobilize/paralysis must not play cry: {normal_clips:#x?}"
        );
        b.collision.get_mut(c0).f1 &= !(f1::PARALYZED | f1::IMMOBILIZED);
        obs.observe_with(&b, 0, |_, _| {});

        // Sea panel submersion (`f1::BUBBLED`): silent when toggle Off, cries when toggle On.
        b.set_panel_type(pos.x, pos.y, sea_kind);
        obs.set_sea_step_cry(false);
        b.collision.get_mut(c0).f1 |= f1::BUBBLED;
        let mut dive_off_clips = Vec::new();
        obs.observe_with(&b, 0, |clip, _| dive_off_clips.push(clip));
        assert!(
            !dive_off_clips.iter().copied().any(is_drag_cry),
            "Sea submersion must be silent when toggle is Off: {dive_off_clips:#x?}"
        );
        b.collision.get_mut(c0).f1 &= !f1::BUBBLED;
        obs.observe_with(&b, 0, |_, _| {});

        obs.set_sea_step_cry(true);
        // `reset()` preserves the Practice toggle across round restarts.
        obs.reset();
        assert!(obs.sea_step_cry(), "reset() must preserve Practice sea_step_cry setting");
        obs.observe_with(&b, 0, |_, _| {});
        b.collision.get_mut(c0).f1 |= f1::BUBBLED;
        let mut dive_on_clips = Vec::new();
        obs.observe_with(&b, 0, |clip, _| dive_on_clips.push(clip));
        assert!(
            dive_on_clips.iter().copied().any(is_drag_cry),
            "Sea submersion must play cry when toggle is On: {dive_on_clips:#x?}"
        );

        // Authentic ARM9 `0x020615B4` -> `0x02098AE0`: `f1::DRAG` MUST play cry even when `sea_step_cry == false`.
        obs.set_sea_step_cry(false);
        b.collision.get_mut(c0).f1 |= f1::DRAG;
        let mut drag_clips = Vec::new();
        obs.observe_with(&b, 0, |clip, _| drag_clips.push(clip));
        assert!(
            drag_clips.iter().copied().any(is_drag_cry),
            "f1::DRAG must always play ARM9 0x02098AE0 cry: {drag_clips:#x?}"
        );
    }

    #[test]
    fn oss_tables_match_b6xj_ov0_ov9_ov10() {
        // Battle Start: OV0 0x02085508 (EXE) / 0x02085510 (SS)
        for v in 0..4u32 {
            assert_eq!(oss_battle_start_voice(false, v), 0x1C8 + v as u16);
            assert_eq!(oss_battle_start_voice(true, v), 0x1FE + v as u16);
        }
        assert_eq!(oss_battle_start_voice(false, 4), 0x1C8);
        assert_eq!(oss_battle_start_voice(true, 4), 0x1FE);

        // Chip cries: OV0 0x020709C0 (all 6 cry groups, EXE and SS)
        for (chip, exe, ss) in [
            ("sword", 0x1CC, 0x202),
            ("muramasa", 0x1CC, 0x202),
            ("spreader", 0x1CD, 0x203),
            ("thunder3", 0x1CD, 0x203),
            ("ratton1", 0x1CD, 0x203),
            ("cannon", 0x1CE, 0x204),
            ("shokwave", 0x1CE, 0x204),
            ("triarrow", 0x1CE, 0x204),
            ("ringzap2", 0x1CE, 0x204),
            ("bigwave", 0x1CE, 0x204),
            ("firetowr", 0x1CF, 0x205),
            ("dash", 0x1CF, 0x205),
            ("cyclone", 0x1CF, 0x205),
            ("lilbomb", 0x1D0, 0x206),
            ("quake3", 0x1D0, 0x206),
            ("gutspnch", 0x1D0, 0x206),
            ("howitzer", 0x1D0, 0x206),
            ("hammer", 0x1D1, 0x207),
            ("bodyburn", 0x1D1, 0x207),
            ("gaia3", 0x1D1, 0x207),
        ] {
            assert_eq!(oss_chip_cry_voice(chip, false), Some(exe), "EXE {chip}");
            assert_eq!(oss_chip_cry_voice(chip, true), Some(ss), "SS {chip}");
        }
        assert_eq!(oss_chip_cry_voice("recov10", false), None);
        assert_eq!(oss_chip_cry_voice("barrier", true), None);

        // PA voices: OV9 0x021D00A8 (all 38 PAs)
        assert_eq!(OSS_PA_BANNER_VOICE, 0x132);
        for (pa, expected) in [
            ("z-canon1", 0x133),
            ("z-canon3", 0x133),
            ("z-spread", 0x134),
            ("z-raton2", 0x135),
            ("z-arrow", 0x136),
            ("z-spear", 0x137),
            ("z-lance", 0x138),
            ("o-canon1", 0x139),
            ("o-spread", 0x13A),
            ("o-raton3", 0x13B),
            ("o-arrow", 0x13C),
            ("o-spear", 0x13D),
            ("o-lance", 0x13E),
            ("b-bomb", 0x13F),
            ("b-sword", 0x140),
            ("b-wave", 0x141),
            ("b-quake", 0x142),
            ("s-bomb", 0x143),
            ("s-sword", 0x144),
            ("s-wave", 0x145),
            ("s-quake", 0x146),
            ("pwr-canon", 0x147),
            ("hvystamp", 0x148),
            ("bgstrait", 0x149),
            ("bloodsuk", 0x14A),
            ("storm", 0x14B),
            ("gtsshoot", 0x14C),
            ("lifesavr", 0x14D),
            ("2xhero", 0x14E),
            ("dblrock", 0x14F),
            ("dblhero2", 0x150),
        ] {
            assert_eq!(oss_pa_voice(pa), Some(expected), "PA {pa}");
        }
        assert_eq!(oss_pa_voice("cannon"), None);

        // Hurt cries: OV0 0x02085868 / 0x0208586E (<70, <140, >=140)
        assert_eq!(oss_hurt_cry_voice(69, false), 0x1D2);
        assert_eq!(oss_hurt_cry_voice(70, false), 0x1D3);
        assert_eq!(oss_hurt_cry_voice(139, false), 0x1D3);
        assert_eq!(oss_hurt_cry_voice(140, false), 0x1D4);
        assert_eq!(oss_hurt_cry_voice(69, true), 0x208);
        assert_eq!(oss_hurt_cry_voice(70, true), 0x209);
        assert_eq!(oss_hurt_cry_voice(140, true), 0x20A);

        // Deletion cry: OV0 0x0206E524
        assert_eq!(oss_deletion_voice(false), 0x1D5);
        assert_eq!(oss_deletion_voice(true), 0x20B);

        // Win (OV9 0x021D0364/0x021D0394) & Lose (OV10 0x021A82EC)
        assert_eq!(oss_result_voice(true, 1000, 1000, false, 0), 0x1D6);
        assert_eq!(oss_result_voice(true, 750, 1000, false, 1), 0x1D7);
        assert_eq!(oss_result_voice(true, 500, 1000, false, 0), 0x1D8);
        assert_eq!(oss_result_voice(true, 100, 1000, false, 1), 0x1DB);
        assert_eq!(oss_result_voice(false, 0, 1000, false, 0), 0x1DF);
        assert_eq!(oss_result_voice(false, 0, 1000, false, 1), 0x1E0);

        assert_eq!(oss_result_voice(true, 1000, 1000, true, 0), 0x20C);
        assert_eq!(oss_result_voice(true, 500, 1000, true, 1), 0x20F);
        assert_eq!(oss_result_voice(true, 100, 1000, true, 0), 0x210);
        assert_eq!(oss_result_voice(false, 0, 1000, true, 0), 0x1FC);
        assert_eq!(oss_result_voice(false, 0, 1000, true, 1), 0x1FD);
    }

    #[test]
    fn oss_voice_observer_triggers_on_exe1_and_oss_without_affecting_digest() {
        use crate::driver::{InFight, LivePlayer, Opponent};
        use crate::player::Player;
        use saito_audio::{BattleAudio, Songs};
        use saito_battle::battle::mode;
        use saito_match::Set;
        use std::collections::BTreeMap;
        use std::sync::Arc;

        let wave = sdat::Wave {
            samples: (0..2048).map(|i| if (i / 12) % 2 == 0 { 14000 } else { -14000 }).collect(),
            sample_rate: 12_000,
            looped: false,
            loop_start: 0,
            loop_end: 2048,
        };
        let mut clips = BTreeMap::new();
        for id in (0x132u16..=0x150)
            .chain(0x1C8..=0x1E0)
            .chain(0x1F9..=0x211)
        {
            clips.insert(id, sdat::VoiceClip { volume: 127, steps: vec![sdat::VoiceStep { wave: 0, delay_samples: 0 }] });
        }
        let voice_bank = Arc::new(sdat::VoiceBank { waves: vec![wave], clips });

        for (game, content) in [
            ("exe1", saito_match::testing::exe1_content()),
            ("oss", saito_match::testing::oss_content()),
        ] {
            let m = saito_match::pick::live(&content, game, 11, None).expect("live match");
            let set_a = Set::of(&content, &m, 11);
            let set_b = Set::of(&content, &m, 11);

            let m4a_bank = Arc::new(m4a::SoundBank {
                mixer: m4a::bank::MixerConfig {
                    mix_rate: 13_379,
                    ds_channels: 4,
                    master_volume: 15,
                    reverb: 0,
                    dac_resolution: 1,
                },
                players: Vec::new(),
                songs: Vec::new(),
                voicegroups: Vec::new(),
                key_maps: Vec::new(),
                samples: Vec::new(),
                waves: Vec::new(),
            });
            let songs = Songs::numbers(content.assets.sounds.len().max(1));
            let audio_silent = BattleAudio::new(m4a_bank.clone(), songs.clone());
            let mut audio_voiced = BattleAudio::new(m4a_bank, songs);
            audio_voiced.set_voice_bank(Some(voice_bank.clone()));

            set_oss_enabled(true);
            let opp = Opponent { in_fight: InFight::AttacksAtRandom, ..Opponent::default() };
            let mut p_silent = Player::with(
                crate::testing::graphics(&content, 0x7FFF).renderer(crate::game::Enhancements::NONE, None),
                None,
                Some(audio_silent),
                Box::new(LivePlayer::against(set_a, opp.clone(), 5)),
            );
            let mut p_voiced = Player::with(
                crate::testing::graphics(&content, 0x7FFF).renderer(crate::game::Enhancements::NONE, None),
                None,
                Some(audio_voiced),
                Box::new(LivePlayer::against(set_b, opp, 5)),
            );

            let (mut samples_silent, mut samples_voiced) = (Vec::new(), Vec::new());
            let mut custom_step = 0u8;
            for tick in 0..350u32 {
                let choosing = p_silent
                    .battle()
                    .presented(0)
                    .is_some_and(|p| p.screen.phase == saito_battle::custom::Phase::Choosing);
                if choosing {
                    if custom_step == 0 {
                        p_silent.choose(saito_battle::ScreenChoice::Pick(0));
                        p_voiced.choose(saito_battle::ScreenChoice::Pick(0));
                        custom_step = 1;
                    } else if custom_step == 1 {
                        p_silent.choose(saito_battle::ScreenChoice::Ok);
                        p_voiced.choose(saito_battle::ScreenChoice::Ok);
                        custom_step = 2;
                    }
                } else {
                    custom_step = 0;
                }
                let btn = if p_silent.battle().round.mode == mode::FIGHTING && tick % 10 == 0 {
                    saito_battle::input::keys::A
                } else {
                    0
                };
                assert!(p_silent.tick(btn));
                assert!(p_voiced.tick(btn));
                p_silent.take_samples(&mut samples_silent);
                p_voiced.take_samples(&mut samples_voiced);
            }

            assert!(p_voiced.battle().round.turn >= 1, "{game}: fight must have started");
            assert_eq!(p_silent.battle().digest(), p_voiced.battle().digest(), "{game}: OSS voices must never alter Battle digest");
            let peak_silent = samples_silent.iter().flat_map(|s| *s).map(f32::abs).fold(0.0_f32, f32::max);
            let peak_voiced = samples_voiced.iter().flat_map(|s| *s).map(f32::abs).fold(0.0_f32, f32::max);
            assert_eq!(peak_silent, 0.0, "{game}: silent bank without voices stays silent");
            assert!(peak_voiced > 0.1, "{game}: battle must trigger audible OSS voices, peak={peak_voiced}");
        }
    }

    #[test]
    fn oss_viewer_rewind_only_announces_the_opening_turn_of_the_set() {
        set_oss_enabled(true);
        let content = saito_match::testing::oss_content();
        let m = saito_match::pick::live(&content, "oss", 11, None).unwrap();
        let mut b = Battle::new(m.round(&content, 0x5EED), content);
        let mut viewer = DsVoiceObserver::new();
        for (round, turn, expected) in [(0, 1, 1), (1, 1, 0), (2, 1, 0), (0, 2, 0), (0, 1, 1)] {
            viewer.reset();
            b.setup.score.round = round;
            b.round.turn = turn;
            b.round.mode = mode::FIGHTING;
            let mut player = DsVoiceObserver::new();
            let mut calls = [0; 2];
            // Play the banner, then rewind to just before it. A tick decrease
            // resets the observer even without an explicit round transition.
            for tick in [40, 41, 42, 40, 41, 42] {
                b.round.ticks = tick;
                b.fight.state = if tick == 40 { fight::FIGHTING } else { fight::START_BANNER };
                for ((obs, replay), count) in [(&mut viewer, true), (&mut player, false)].into_iter().zip(&mut calls) {
                    obs.observe_playback(&b, 0, replay, |clip, channel| {
                        if channel == CH_NAVI && ((0x1C8..=0x1CB).contains(&clip) || (0x1FE..=0x201).contains(&clip)) {
                            *count += 1;
                        }
                    });
                }
            }
            assert_eq!(calls[0], 2 * expected, "viewer round={round} turn={turn}");
            if turn == 1 {
                assert_eq!(calls[1], 2, "players still hear each round's opening");
            }
        }
    }

    #[test]
    fn oss_result_and_star_form_voices_follow_observed_side() {
        use saito_battle::input::PlayerTick;
        use saito_battle::ScreenChoice;

        set_oss_enabled(true);
        let content = saito_match::testing::oss_content();
        let builds = saito_match::build::Builds::of(&content, "oss").unwrap();

        for is_ss in [false, true] {
            let mut m = saito_match::pick::live(&content, "oss", 11, None).expect("oss live match");
            if is_ss {
                builds.take_preset(&content, &mut m.sides[0], "character", "star").unwrap();
                builds.take_preset(&content, &mut m.sides[1], "character", "star").unwrap();
            }
            let mut setup = m.round(&content, 0x5EED);
            setup.local_side = 0;
            let mut b = Battle::new(setup, content.clone());
            let mut obs = [DsVoiceObserver::new(), DsVoiceObserver::new()];
            let mut fired: [Vec<u16>; 2] = [Vec::new(), Vec::new()];
            let mut ko_triggered = false;

            for t in 0..1200u32 {
                let mut input = [PlayerTick::default(); 2];
                for s in 0..2 {
                    if b.presented(s as u8).is_some_and(|p| p.screen.phase == saito_battle::custom::Phase::Choosing) && t % 2 == 0 {
                        input[s] = PlayerTick::default().with_choice(Some(ScreenChoice::Ok));
                    }
                }
                b.tick(&input, Default::default());

                if !ko_triggered && b.round.mode == mode::FIGHTING && b.fight.state == fight::FIGHTING {
                    if let Some(r) = b.player(1) {
                        b.objects.get_mut(r).hp = 0;
                        ko_triggered = true;
                    }
                }

                for side in 0..2u8 {
                    obs[side as usize].observe_with(&b, side, |clip, _| fired[side as usize].push(clip));
                }

                if b.round_end().is_some() {
                    break;
                }
            }
            assert!(ko_triggered, "is_ss={is_ss}: fight never started");

            let start_range = if is_ss { 0x1FE..=0x201 } else { 0x1C8..=0x1CB };
            let win_range = if is_ss { 0x20C..=0x211 } else { 0x1D6..=0x1DB };
            let lose_range = if is_ss { 0x1FC..=0x1FD } else { 0x1DF..=0x1E0 };
            let del_id = oss_deletion_voice(is_ss);

            assert!(fired[0].iter().any(|c| start_range.contains(c)), "is_ss={is_ss}: side 0 battle start missing: {:x?}", fired[0]);
            assert!(fired[0].iter().any(|c| win_range.contains(c)), "is_ss={is_ss}: side 0 win missing: {:x?}", fired[0]);
            assert!(!fired[0].iter().any(|c| lose_range.contains(c)), "is_ss={is_ss}: side 0 must not play lose: {:x?}", fired[0]);

            assert!(fired[1].contains(&del_id), "is_ss={is_ss}: side 1 deletion cry missing: {:x?}", fired[1]);
            assert!(fired[1].iter().any(|c| lose_range.contains(c)), "is_ss={is_ss}: side 1 defeat line missing: {:x?}", fired[1]);
            assert!(!fired[1].iter().any(|c| win_range.contains(c)), "is_ss={is_ss}: side 1 must not play win: {:x?}", fired[1]);
        }
    }

    #[test]
    fn oss_sword_plays_attack_cry_exactly_once_per_swing() {
        use saito_battle::input::{keys as input_keys, PlayerTick};
        use saito_battle::ScreenChoice;

        set_oss_enabled(true);
        for (game, content) in [
            ("oss", saito_match::testing::oss_content()),
            ("exe1", saito_match::testing::exe1_content()),
        ] {
            let sword_chip = content
                .defs
                .chips
                .iter()
                .enumerate()
                .find_map(|(i, c)| (keys::local(&c.key) == "sword").then_some(ChipHandle(i as u16)))
                .expect("sword chip");
            let mut m = saito_match::pick::live(&content, game, 11, None).expect("live match");
            let code = content.chip(sword_chip).codes[0];
            let mut folder = m.sides[0].folder(&content);
            for slot in &mut folder.chips {
                *slot = Some(saito_battle::custom::FolderChip::new(sword_chip, code));
            }
            m.sides[0].set_folder(&content, &folder).expect("set sword folder");
            let mut setup = m.round(&content, 0x5EED);
            setup.local_side = 0;
            let mut b = Battle::new(setup, content.clone());
            let mut obs = DsVoiceObserver::new();
            let mut fired = Vec::new();
            let mut picked = false;
            let mut swung = false;
            let mut ticks_after_swing = 0u32;

            for t in 0..400u32 {
                let mut input = [PlayerTick::default(); 2];
                for s in 0..2 {
                    if b.presented(s as u8).is_some_and(|p| p.screen.phase == saito_battle::custom::Phase::Choosing) && t % 2 == 0 {
                        if s == 0 && !picked {
                            input[0] = PlayerTick::default().with_choice(Some(ScreenChoice::Pick(0)));
                            picked = true;
                        } else {
                            input[s] = PlayerTick::default().with_choice(Some(ScreenChoice::Ok));
                        }
                    }
                }
                if b.round.mode == mode::FIGHTING && b.fight.state == fight::FIGHTING && !swung {
                    input[0].held = input_keys::A;
                    swung = true;
                }
                b.tick(&input, Default::default());
                obs.observe_with(&b, 0, |clip, _| fired.push(clip));
                if swung {
                    ticks_after_swing += 1;
                    if ticks_after_swing >= 60 {
                        break;
                    }
                }
            }

            assert!(swung, "{game}: never reached FIGHTING state");
            let sword_cries: Vec<u16> = fired.iter().copied().filter(|&c| c == 0x1CC).collect();
            assert_eq!(
                sword_cries.len(),
                1,
                "{game}: single Sword swing must trigger 0x1CC exactly once (not again on anim 6->7), got {fired:#x?}"
            );
        }
    }

    #[test]
    fn oss_pa_rapid_shots_and_buster_overrides_play_one_cry_per_attack() {
        use saito_battle::input::{keys as input_keys, PlayerTick};
        use saito_battle::ScreenChoice;

        set_oss_enabled(true);
        let find_chip = |content: &saito_battle::Content, name: &str| {
            content
                .defs
                .chips
                .iter()
                .enumerate()
                .find_map(|(i, c)| (keys::local(&c.key) == name).then_some(ChipHandle(i as u16)))
                .unwrap_or_else(|| panic!("missing chip {name}"))
        };
        let start_fight = |game: &str, content: &std::sync::Arc<saito_battle::Content>| {
            let m = saito_match::pick::live(content, game, 11, None).expect("live match");
            let mut setup = m.round(content, 0x5EED);
            setup.local_side = 0;
            let mut b = Battle::new(setup, content.clone());
            let mut obs = DsVoiceObserver::new();
            for t in 0..400u32 {
                let mut input = [PlayerTick::default(); 2];
                for s in 0..2 {
                    if b.presented(s as u8).is_some_and(|p| p.screen.phase == saito_battle::custom::Phase::Choosing) && t % 2 == 0 {
                        input[s] = PlayerTick::default().with_choice(Some(ScreenChoice::Ok));
                    }
                }
                b.tick(&input, Default::default());
                obs.observe_with(&b, 0, |_, _| {});
                if b.round.mode == mode::FIGHTING && b.fight.state == fight::FIGHTING {
                    break;
                }
            }
            assert_eq!(b.fight.state, fight::FIGHTING, "{game}: never reached FIGHTING");
            (b, obs)
        };

        let set_single_chip = |b: &mut Battle, chip: ChipHandle| {
            b.hands[0].cursor = 0;
            b.hands[0].ids = [None; 6];
            b.hands[0].damage = [0; 6];
            b.hands[0].attack_bonus = [0; 6];
            b.hands[0].ids[0] = Some(chip);
            b.hands[0].damage[0] = b.content.chip(chip).damage;
        };

        for (game, content) in [
            ("oss", saito_match::testing::oss_content()),
            ("exe1", saito_match::testing::exe1_content()),
        ] {
            // 1. Z-Canon1 rapid buffered shots: every Cannon shot fired must emit 0x1CE.
            {
                let (mut b, mut obs) = start_fight(game, &content);
                if let Some(opp) = b.player(1) {
                    b.objects.get_mut(opp).hp = 5000;
                }
                let z_canon = find_chip(&content, "z-canon1");
                let cannon_cue = saito_battle::sound::SoundCue::Effect(saito_battle::sound::SoundId(
                    content
                        .assets
                        .sounds
                        .iter()
                        .enumerate()
                        .find_map(|(i, s)| (keys::local(s) == "cannon").then_some(i as u16))
                        .expect("cannon sound"),
                ));
                set_single_chip(&mut b, z_canon);

                let mut cries = 0usize;
                let mut cannon_shots = 0usize;
                let mut cry_ticks = Vec::new();
                let mut shot_ticks = Vec::new();
                let mut activated = false;
                for t in 0..560u32 {
                    let mut input = [PlayerTick::default(); 2];
                    if !activated {
                        input[0].held = input_keys::A;
                        activated = true;
                    } else if t % 2 == 0 {
                        input[0].held = input_keys::A;
                    }
                    b.tick(&input, Default::default());
                    for cue in b.sound_cues_for(0) {
                        if *cue == cannon_cue {
                            cannon_shots += 1;
                            shot_ticks.push(t);
                        }
                    }
                    obs.observe_with(&b, 0, |clip, _| {
                        if clip == 0x1CE {
                            cries += 1;
                            cry_ticks.push(t);
                        }
                    });
                }
                assert!(cannon_shots >= 5, "{game}: Z-Canon1 expected multiple rapid shots, got {cannon_shots}");
                assert_eq!(
                    cries, cannon_shots,
                    "{game}: Z-Canon1 must emit one 0x1CE cry per shot (shots={cannon_shots} @{shot_ticks:?}, cries={cries} @{cry_ticks:?})"
                );
            }

            // 2. B-Sword queued PA: all 6 consecutive swings must emit 0x1CC exactly 6 times.
            {
                let (mut b, mut obs) = start_fight(game, &content);
                let b_sword = find_chip(&content, "b-sword");
                set_single_chip(&mut b, b_sword);

                let mut cries = 0usize;
                let mut activated = false;
                for t in 0..320u32 {
                    let mut input = [PlayerTick::default(); 2];
                    if !activated {
                        input[0].held = input_keys::A;
                        activated = true;
                    } else if t % 2 == 0 {
                        input[0].held = input_keys::A;
                    }
                    b.tick(&input, Default::default());
                    obs.observe_with(&b, 0, |clip, _| {
                        if clip == 0x1CC {
                            cries += 1;
                        }
                    });
                }
                assert_eq!(cries, 6, "{game}: B-Sword 6 queued swings must emit 0x1CC exactly 6 times");
            }

            // 3. Buster overrides (BstrSwrd -> 0x1CC, BstrPnch -> 0x1D0) emit one cry per B attack,
            //    while ordinary Buster after using Sword stays silent.
            for (override_name, expected_cry) in [("bstrswrd", 0x1CCu16), ("bstrpnch", 0x1D0u16)] {
                let (mut b, mut obs) = start_fight(game, &content);
                let chip = find_chip(&content, override_name);
                set_single_chip(&mut b, chip);

                let mut cries = 0usize;
                let mut activated = false;
                let mut attacks_started = 0u32;
                let mut cooldown = 0u32;
                for _ in 0..260u32 {
                    let mut input = [PlayerTick::default(); 2];
                    if !activated {
                        input[0].held = input_keys::A;
                        activated = true;
                        cooldown = 1;
                    } else if !b.is_dimmed() && attacks_started < 2 {
                        if cooldown == 0 {
                            input[0].held = input_keys::B;
                            attacks_started += 1;
                            cooldown = 50;
                        } else {
                            cooldown -= 1;
                        }
                    }
                    b.tick(&input, Default::default());
                    obs.observe_with(&b, 0, |clip, _| {
                        if clip == expected_cry {
                            cries += 1;
                        }
                    });
                }
                assert_eq!(attacks_started, 2, "{game} {override_name}: expected 2 B attacks");
                assert_eq!(
                    cries, 2,
                    "{game} {override_name}: 2 buster-override attacks must emit {expected_cry:#x} twice"
                );
            }

            // 4. Ordinary Buster fired after normal Sword must stay silent (no stale `attack.chip` cry).
            {
                let (mut b, mut obs) = start_fight(game, &content);
                let sword = find_chip(&content, "sword");
                set_single_chip(&mut b, sword);

                let mut cries = 0usize;
                for t in 0..140u32 {
                    let mut input = [PlayerTick::default(); 2];
                    if t == 0 {
                        input[0].held = input_keys::A;
                    } else if t == 50 || t == 80 {
                        input[0].held = input_keys::B;
                    }
                    b.tick(&input, Default::default());
                    obs.observe_with(&b, 0, |clip, _| {
                        if clip == 0x1CC {
                            cries += 1;
                        }
                    });
                }
                assert_eq!(cries, 1, "{game}: ordinary Buster after Sword must not replay Sword cry");
            }
        }
    }

    #[test]
    fn exe5_party_member_knockout_plays_no_deletion_or_switch_voice() {
        use saito_battle::input::PlayerTick;
        use saito_battle::ScreenChoice;

        set_enabled(true);
        let content = saito_match::testing::exe5_content();
        let mut m = saito_match::pick::live(&content, "exe5", 11, None).expect("exe5 live match");
        let colonel = saito_match::ids::navi(&content, "exe5", "colonel").expect("colonel navi");
        let meddy = saito_match::ids::navi(&content, "exe5", "meddy").expect("meddy navi");
        let protoman = saito_match::ids::navi(&content, "exe5", "protoman").expect("protoman navi");
        m.sides[0].set_navi(&content, colonel).expect("set colonel leader");
        let party_entries = [
            saito_match::facts::Stated::Record(vec![
                ("navi".into(), saito_match::facts::Stated::Def(saito_content_api::Registry::Navi, Some(meddy.0))),
                ("programs".into(), saito_match::facts::Stated::List(vec![])),
            ]),
            saito_match::facts::Stated::Record(vec![
                ("navi".into(), saito_match::facts::Stated::Def(saito_content_api::Registry::Navi, Some(protoman.0))),
                ("programs".into(), saito_match::facts::Stated::List(vec![])),
            ]),
        ];
        let facts: Vec<_> = party_entries.iter().map(saito_match::facts::fact_of).collect();
        m.sides[0].facts.set(&content, "party", &facts).expect("set party");

        let mut setup = m.round(&content, 0x5EED);
        setup.local_side = 0;
        let mut b = Battle::new(setup, content.clone());
        let mut obs = DsVoiceObserver::new();
        let mut fired: Vec<u16> = Vec::new();

        // Advance past Turn 1 custom screen into fighting.
        for t in 0..1200u32 {
            let mut input = [PlayerTick::default(); 2];
            for s in 0..2 {
                if b.presented(s as u8).is_some_and(|p| p.screen.phase == saito_battle::custom::Phase::Choosing) && t % 2 == 0 {
                    input[s] = PlayerTick::default().with_choice(Some(ScreenChoice::Ok));
                }
            }
            b.tick(&input, Default::default());
            obs.observe_with(&b, 0, |clip, _| fired.push(clip));
            if b.round.mode == mode::FIGHTING && b.fight.state == fight::FIGHTING && !b.is_dimmed() {
                break;
            }
        }
        assert_eq!(b.party[0].count, 3, "expected 3-member party (Colonel + Meddy + ProtoMan)");
        assert_eq!(b.party[0].active, 0);

        let switch_to = |b: &mut Battle, obs: &mut DsVoiceObserver, member: u8| -> Vec<u16> {
            let mut clips = Vec::new();
            let ask = PlayerTick { switch_to: Some(member), ..Default::default() };
            b.tick(&[ask, PlayerTick::default()], Default::default());
            obs.observe_with(b, 0, |c, _| clips.push(c));
            for _ in 0..80 {
                b.tick(&[PlayerTick::default(); 2], Default::default());
                obs.observe_with(b, 0, |c, _| clips.push(c));
                if b.party[0].active == member && !b.is_dimmed() {
                    break;
                }
            }
            assert_eq!(b.party[0].active, member, "switch to member {member} never completed");
            clips
        };

        // 1. Voluntary switch to Meddy (slot 1): Lan MUST call Meddy's switch voice (`0x21A` or `0x227`).
        let meddy_sw = switch_to(&mut b, &mut obs, 1);
        assert!(
            meddy_sw.iter().any(|&c| c == 0x21A || c == 0x227),
            "voluntary switch to Meddy must play Lan's Meddy switch voice, got {meddy_sw:#x?}"
        );

        // 2. Knock out Meddy (HP -> 0 -> party/knockout -> take_back to Colonel):
        //    MUST NOT emit any deletion cry (`0x265`/`0x2C9`/`0x32D`) or Lan switch voice (`0x214..=0x22D`).
        let mut ko_meddy = Vec::new();
        let p0 = b.player(0).unwrap();
        b.objects.get_mut(p0).hp = 0;
        for _ in 0..80 {
            b.tick(&[PlayerTick::default(); 2], Default::default());
            obs.observe_with(&b, 0, |c, _| ko_meddy.push(c));
            if b.party[0].active == 0 && !b.is_dimmed() {
                break;
            }
        }
        assert_eq!(b.party[0].active, 0, "Meddy knockout must return to leader Colonel");
        assert!(
            ko_meddy.is_empty(),
            "S-409: Meddy knockout/take-back must play no voice (no deletion cry or switch voice), got {ko_meddy:#x?}"
        );

        // 3. Voluntary switch to ProtoMan (slot 2, a voiced Navi in a non-leader slot):
        //    Lan calls ProtoMan's switch voice (`0x215` or `0x222`), then knocking out ProtoMan
        //    MUST NOT emit ProtoMan's deletion cry (`0x2C9`), Colonel's deletion cry (`0x32D`),
        //    or Lan's switch voice (`0x21B`/`0x228`).
        let proto_sw = switch_to(&mut b, &mut obs, 2);
        assert!(
            proto_sw.iter().any(|&c| c == 0x215 || c == 0x222),
            "voluntary switch to ProtoMan must play Lan's ProtoMan switch voice, got {proto_sw:#x?}"
        );
        let mut ko_proto = Vec::new();
        let p0 = b.player(0).unwrap();
        b.objects.get_mut(p0).hp = 0;
        for _ in 0..80 {
            b.tick(&[PlayerTick::default(); 2], Default::default());
            obs.observe_with(&b, 0, |c, _| ko_proto.push(c));
            if b.party[0].active == 0 && !b.is_dimmed() {
                break;
            }
        }
        assert_eq!(b.party[0].active, 0, "ProtoMan knockout must return to leader Colonel");
        assert!(
            ko_proto.is_empty(),
            "S-409: non-leader ProtoMan knockout must play no deletion cry or switch voice, got {ko_proto:#x?}"
        );

        // 4. Leader Colonel (slot 0) truly deleted: Colonel's deletion cry (`0x32D`) MUST still play.
        let mut ko_leader = Vec::new();
        let p0 = b.player(0).unwrap();
        b.objects.get_mut(p0).hp = 0;
        for _ in 0..40 {
            b.tick(&[PlayerTick::default(); 2], Default::default());
            obs.observe_with(&b, 0, |c, _| ko_leader.push(c));
        }
        assert!(
            ko_leader.contains(&0x32D),
            "leader Colonel true deletion must still play Colonel's deletion cry 0x32D, got {ko_leader:#x?}"
        );
    }
}
