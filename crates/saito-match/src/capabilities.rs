//! Per-game rule, lobby, and UI capabilities.
//!
//! Centralizes game-specific feature availability so match validation,
//! lobby wire codecs, and UI screens query capabilities instead of branching
//! on literal game ID strings.

/// Which Nintendo DS battle-voice table (if any) a game uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DsVoiceProfile {
    /// No DS battle voices.
    #[default]
    None,
    /// Mega Man Battle Network 5: Double Team DS (`A5TJ`/`A5TE`/`A5TP`).
    Exe5Ds,
    /// Rockman EXE Operate Shooting Star (`B6XJ`), shared by EXE1 and OSS.
    Oss,
}

/// Capabilities declared for a game pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameCapabilities {
    /// Chip copy limits are tiered by MB (e.g. EXE6) instead of a single flat
    /// standard-chip copy limit.
    pub mb_tier_copy_limits: bool,
    /// Ruleset supports a flat standard-chip copy limit override (e.g. EXE2/EXE3/EXE4/EXE5).
    pub flat_standard_copy_limit: bool,
    /// Base standard-chip max copies when un-overridden (`5` in EXE2, `4` in EXE3–5).
    pub default_standard_copies: u32,
    /// Base Mega-chip max copies when un-overridden (`5` in EXE2, `1` in EXE3–5).
    pub default_mega_copies: u32,
    /// Base Giga-chip max copies when un-overridden (`5` in EXE2, `1` in EXE3–5).
    pub default_giga_copies: u32,
    /// Ruleset supports a total `*`-code chip limit override (e.g. EXE2 Capcom Official 2002 max 5 `*` chips).
    pub star_code_limit: bool,
    /// Ruleset supports a Regular chip MB limit override (EXE2–EXE6).
    pub regular_mb_limit: bool,
    /// Ruleset supports a Tag chip pair combined MB limit override (EXE6).
    pub tag_mb_limit: bool,
    /// Ruleset supports Dark chip copy/total limit overrides (EXE5).
    pub dark_chip_limits: bool,
    /// Ruleset supports a patch-card MB budget override (e.g. EXE5/EXE6).
    pub patch_card_mb_limit: bool,
    /// Supports the Legacy Collection All Guard patch-card disable toggle (EXE4).
    pub all_guard_toggle: bool,
    /// Supports the Legacy Collection refused dimming dark-chip cut-in fix (EXE5).
    pub dark_cut_in_fix: bool,
    /// Supports the EXE6 Legacy Collection ElcPuls2 hold time toggle (`false` = Original GBA 5 ticks, `true` = Legacy Collection 60 ticks).
    pub elcpuls2_lc_toggle: bool,
    /// Supports the 2-way screen-dimming Cut-In toggle (`false` = Original no cut-in, `true` = Cut-In enabled, EXE1/EXE2).
    pub cut_in_toggle: bool,
    /// Untagged lobby settings and replays allow cut-ins for this game.
    pub legacy_cut_in: bool,
    /// Supports the EXE2 Prism splash mercy-flashing toggle (`false` = Original GBA no flash, `true` = Legacy Collection flash).
    pub prism_flash_toggle: bool,
    /// Supports the EXE2 Balloon 999 toggle (`false` = Off, `true` = SonicBoom lingers on Balloons only to stack 999).
    pub balloon_999_toggle: bool,
    /// Supports the EXE4.5 Real Operation Auto Charge toggle (`false` = Original, `true` = attack charge commands stay active).
    pub real_op_auto_charge_toggle: bool,
    /// Supports the 3-way dimming counter mode toggle (Timing Guard / Cut-In / Both, EXE3).
    pub dimming_counter_toggle: bool,
    /// Supports weight-class NetBattle stage pools (Tri-Battle / Light / Middle / Heavy / All, EXE3).
    pub stage_weight_class: bool,
    /// Supports the once-per-battle FoldrBak rule toggle (EXE3).
    pub foldrbak_once_toggle: bool,
    /// Supports per-round Program Advance formation limit overrides (EXE3).
    pub pa_limit_toggle: bool,
    /// Supports tiered ruleset sub-modes (e.g. EXE5 5DS / Gate-Party).
    pub ruleset_sub_modes: bool,
    /// Supports Random Battle mode (EXE6).
    pub random_battle: bool,
    /// The player can use B+Back specials (EXE2–6, excluding Real Operation).
    pub back_special: bool,
    /// Practice dummy supports the DarkInvs AI action (EXE5).
    pub practice_dark_invs: bool,
    /// Practice dummy supports the neutral Real Operation Dodges AI action (EXE4.5).
    pub practice_real_op_dodges: bool,
    /// Supports the EXE5DS indoor/outdoor sunlight toggle (`sun_enabled`).
    pub ds_sun_toggle: bool,
    /// Supports EXE5DS Danger HUD and microphone Shout (`ds_shout_enabled` / `ds_shout_max_only`).
    pub ds_shout_toggle: bool,
    /// Chips have no distinct player-facing code letters (EXE4.5: all coded chips share code `A`).
    pub no_chip_codes: bool,
    /// Minimum canvas height in pixels for full-body build previews.
    pub min_sprite_preview_height: usize,
    /// Style preset and horizontal adjustment in logical pixels on the landscape build card.
    pub landscape_sprite_shift: Option<(&'static str, i32)>,
    /// Align the base form's portrait crop and highlights with EXE5.
    pub correct_base_portrait: bool,
    /// Which DS SSAR battle-voice observer profile applies to this game.
    pub ds_voice_profile: DsVoiceProfile,
}

impl Default for GameCapabilities {
    fn default() -> Self {
        UNKNOWN
    }
}

const EXE1: GameCapabilities = GameCapabilities {
    landscape_sprite_shift: None,
    mb_tier_copy_limits: false,
    flat_standard_copy_limit: true,
    default_standard_copies: 10,
    default_mega_copies: 5,
    default_giga_copies: 0,
    star_code_limit: false,
    regular_mb_limit: false,
    tag_mb_limit: false,
    dark_chip_limits: false,
    patch_card_mb_limit: false,
    all_guard_toggle: false,
    dark_cut_in_fix: false,
    elcpuls2_lc_toggle: false,
    cut_in_toggle: true,
    legacy_cut_in: true,
    prism_flash_toggle: false,
    balloon_999_toggle: false,
    real_op_auto_charge_toggle: false,
    dimming_counter_toggle: false,
    stage_weight_class: false,
    foldrbak_once_toggle: false,
    pa_limit_toggle: false,
    ruleset_sub_modes: false,
    random_battle: false,
    back_special: false,
    practice_dark_invs: false,
    practice_real_op_dodges: false,
    ds_sun_toggle: false,
    ds_shout_toggle: false,
    no_chip_codes: false,
    min_sprite_preview_height: 50,
    correct_base_portrait: false,
    ds_voice_profile: DsVoiceProfile::Oss,
};

const OSS: GameCapabilities = GameCapabilities {
    flat_standard_copy_limit: true,
    default_standard_copies: 5,
    default_mega_copies: 1,
    default_giga_copies: 0,
    min_sprite_preview_height: 50,
    ds_voice_profile: DsVoiceProfile::Oss,
    ..UNKNOWN
};

const EXE2: GameCapabilities = GameCapabilities {
    landscape_sprite_shift: None,
    mb_tier_copy_limits: false,
    flat_standard_copy_limit: true,
    default_standard_copies: 5,
    default_mega_copies: 5,
    default_giga_copies: 5,
    star_code_limit: true,
    regular_mb_limit: true,
    tag_mb_limit: false,
    dark_chip_limits: false,
    patch_card_mb_limit: false,
    all_guard_toggle: false,
    dark_cut_in_fix: false,
    elcpuls2_lc_toggle: false,
    cut_in_toggle: true,
    legacy_cut_in: false,
    prism_flash_toggle: true,
    balloon_999_toggle: true,
    real_op_auto_charge_toggle: false,
    dimming_counter_toggle: false,
    stage_weight_class: false,
    foldrbak_once_toggle: false,
    pa_limit_toggle: false,
    ruleset_sub_modes: false,
    random_battle: false,
    back_special: true,
    practice_dark_invs: false,
    practice_real_op_dodges: false,
    ds_sun_toggle: false,
    ds_shout_toggle: false,
    no_chip_codes: false,
    min_sprite_preview_height: 50,
    correct_base_portrait: false,
    ds_voice_profile: DsVoiceProfile::None,
};

const EXE3: GameCapabilities = GameCapabilities {
    landscape_sprite_shift: Some(("shadow", -4)),
    mb_tier_copy_limits: false,
    flat_standard_copy_limit: true,
    default_standard_copies: 4,
    default_mega_copies: 1,
    default_giga_copies: 1,
    star_code_limit: false,
    regular_mb_limit: true,
    tag_mb_limit: false,
    dark_chip_limits: false,
    patch_card_mb_limit: false,
    all_guard_toggle: false,
    dark_cut_in_fix: false,
    elcpuls2_lc_toggle: false,
    cut_in_toggle: false,
    legacy_cut_in: false,
    prism_flash_toggle: false,
    balloon_999_toggle: false,
    real_op_auto_charge_toggle: false,
    dimming_counter_toggle: true,
    stage_weight_class: true,
    foldrbak_once_toggle: true,
    pa_limit_toggle: true,
    ruleset_sub_modes: false,
    random_battle: false,
    back_special: true,
    practice_dark_invs: false,
    practice_real_op_dodges: false,
    ds_sun_toggle: false,
    ds_shout_toggle: false,
    no_chip_codes: false,
    min_sprite_preview_height: 50,
    correct_base_portrait: false,
    ds_voice_profile: DsVoiceProfile::None,
};

const EXE4: GameCapabilities = GameCapabilities {
    landscape_sprite_shift: None,
    mb_tier_copy_limits: false,
    flat_standard_copy_limit: true,
    default_standard_copies: 4,
    default_mega_copies: 1,
    default_giga_copies: 1,
    star_code_limit: false,
    regular_mb_limit: true,
    tag_mb_limit: false,
    dark_chip_limits: false,
    patch_card_mb_limit: false,
    all_guard_toggle: true,
    dark_cut_in_fix: false,
    elcpuls2_lc_toggle: false,
    cut_in_toggle: false,
    legacy_cut_in: false,
    prism_flash_toggle: false,
    balloon_999_toggle: false,
    real_op_auto_charge_toggle: false,
    dimming_counter_toggle: false,
    stage_weight_class: false,
    foldrbak_once_toggle: false,
    pa_limit_toggle: false,
    ruleset_sub_modes: false,
    random_battle: false,
    back_special: true,
    practice_dark_invs: false,
    practice_real_op_dodges: false,
    ds_sun_toggle: false,
    ds_shout_toggle: false,
    no_chip_codes: false,
    min_sprite_preview_height: 0,
    correct_base_portrait: false,
    ds_voice_profile: DsVoiceProfile::None,
};

const EXE45: GameCapabilities = GameCapabilities {
    flat_standard_copy_limit: true,
    default_standard_copies: 3,
    default_mega_copies: 1,
    default_giga_copies: 1,
    real_op_auto_charge_toggle: true,
    practice_real_op_dodges: true,
    no_chip_codes: true,
    ..UNKNOWN
};

const EXE5: GameCapabilities = GameCapabilities {
    landscape_sprite_shift: None,
    mb_tier_copy_limits: false,
    flat_standard_copy_limit: true,
    default_standard_copies: 4,
    default_mega_copies: 1,
    default_giga_copies: 1,
    star_code_limit: false,
    regular_mb_limit: true,
    tag_mb_limit: false,
    dark_chip_limits: true,
    patch_card_mb_limit: true,
    all_guard_toggle: false,
    dark_cut_in_fix: true,
    elcpuls2_lc_toggle: false,
    cut_in_toggle: false,
    legacy_cut_in: false,
    prism_flash_toggle: false,
    balloon_999_toggle: false,
    real_op_auto_charge_toggle: false,
    dimming_counter_toggle: false,
    stage_weight_class: false,
    foldrbak_once_toggle: false,
    pa_limit_toggle: false,
    ruleset_sub_modes: true,
    random_battle: false,
    back_special: true,
    practice_dark_invs: true,
    practice_real_op_dodges: false,
    ds_sun_toggle: true,
    ds_shout_toggle: true,
    no_chip_codes: false,
    min_sprite_preview_height: 0,
    correct_base_portrait: false,
    ds_voice_profile: DsVoiceProfile::Exe5Ds,
};

const EXE6: GameCapabilities = GameCapabilities {
    landscape_sprite_shift: None,
    mb_tier_copy_limits: true,
    flat_standard_copy_limit: false,
    default_standard_copies: 4,
    default_mega_copies: 1,
    default_giga_copies: 1,
    star_code_limit: false,
    regular_mb_limit: true,
    tag_mb_limit: true,
    dark_chip_limits: false,
    patch_card_mb_limit: true,
    all_guard_toggle: false,
    dark_cut_in_fix: false,
    elcpuls2_lc_toggle: true,
    cut_in_toggle: false,
    legacy_cut_in: false,
    prism_flash_toggle: false,
    balloon_999_toggle: false,
    real_op_auto_charge_toggle: false,
    dimming_counter_toggle: false,
    stage_weight_class: false,
    foldrbak_once_toggle: false,
    pa_limit_toggle: false,
    ruleset_sub_modes: false,
    random_battle: true,
    back_special: true,
    practice_dark_invs: false,
    practice_real_op_dodges: false,
    ds_sun_toggle: false,
    ds_shout_toggle: false,
    no_chip_codes: false,
    min_sprite_preview_height: 0,
    correct_base_portrait: true,
    ds_voice_profile: DsVoiceProfile::None,
};

const UNKNOWN: GameCapabilities = GameCapabilities {
    landscape_sprite_shift: None,
    mb_tier_copy_limits: false,
    flat_standard_copy_limit: false,
    default_standard_copies: 4,
    default_mega_copies: 1,
    default_giga_copies: 1,
    star_code_limit: false,
    regular_mb_limit: false,
    tag_mb_limit: false,
    dark_chip_limits: false,
    patch_card_mb_limit: false,
    all_guard_toggle: false,
    dark_cut_in_fix: false,
    elcpuls2_lc_toggle: false,
    cut_in_toggle: false,
    legacy_cut_in: false,
    prism_flash_toggle: false,
    balloon_999_toggle: false,
    real_op_auto_charge_toggle: false,
    dimming_counter_toggle: false,
    stage_weight_class: false,
    foldrbak_once_toggle: false,
    pa_limit_toggle: false,
    ruleset_sub_modes: false,
    random_battle: false,
    back_special: false,
    practice_dark_invs: false,
    practice_real_op_dodges: false,
    ds_sun_toggle: false,
    ds_shout_toggle: false,
    no_chip_codes: false,
    min_sprite_preview_height: 0,
    correct_base_portrait: false,
    ds_voice_profile: DsVoiceProfile::None,
};

/// Historical simulation-compatibility epochs for replay playback across
/// engine minor lines.
///
/// Kept here instead of inside `saito-replay` so the replay format crate stays
/// game-agnostic.
pub const SIM_EPOCHS: &[saito_replay::SimEpoch] = &[
    // 0.1 -> 0.2 only modified EXE5 party knockout / custom switch state (S-004, S-005).
    // 0.2 -> 0.3 only modified EXE5 navi-switch guard clearing and party mood init (S-020, S-030).
    // 0.3 -> 0.4 only modified EXE5 party-switch hand size recomputation and barrier wind rule (S-050, S-056).
    // 0.4 -> 0.5 added EXE5 5DS ABD cooldown behavior in auto_battle/ai.luau (S-026).
    // 0.5 -> 0.6 modified battle simulation across EXE4, EXE5, and EXE6 (S-093, S-094, S-097, S-104).
    // 0.6 -> 0.7 added EXE4/EXE5 ABD high-class chip cap, EXE5 Gate-Party lead PartyCust/team support,
    // and battle/HUD state updates (S-107, S-109, S-110).
    // 0.7 -> 0.8 added 2-bit mic_tier input word, EXE5DS Sol Cross 70MB patch card, indoor/outdoor sun,
    // Danger/Shout gating, and EXE6 Random Battle replay validation (S-118, S-120).
    // 0.8 -> 0.9 refined EXE5 5DS battle rules (TomahawkMan StatusGuard scoping, 5DS ABD cooldown,
    // solo Team Navi dark chip restriction) and added EXE5DS SDAT music/voices & mic permissions (S-121..S-137).
    // 0.9 -> 0.10 added HD vector PET UI theme, Vol. 1 / EXE1-3 optional BGM & backgrounds, external saves folder,
    // ABD Battle Preview & Inspect dummy, Music Library bound backgrounds, and UI/rendering fixes (S-140..S-168).
    // 0.10 -> 0.11 launches playable EXE3 NetBattle (ROM-verified chips/styles/NaviCust/rulesets/Timing Guard/cut-in SFX),
    // EXE4/EXE5 battle & ABD fixes, build editor improvements, and smooth live spectating (S-157, S-164..S-180).
    // 0.11 -> 0.12 completes EXE3 weight-class terrains, ROM-audited Standard/Mega/Giga chips, NaviCust/Supports/Buster,
    // tournament intros, spectate resync, tactic/GBA save export, merged code pills, and P.A. recipe importer (S-155..S-207).
    // 0.12 -> 0.13 polishes EXE2/EXE3 ROM battle & rendering fidelity (Punk, ZapRing, HeatArm, Gear/Wind stages, Vine Bind,
    // DialogueFont/HudFont8x16), adds custom tournament intro colors & Reg/Tag/Dark ruleset limits, and fixes tournament
    // backdrop glide fade-in flicker (S-209..S-225).
    // 0.13 -> 0.14 launches playable EXE2 NetBattle by default (ROM-verified chips/PAs/styles/rulesets/cut-in toggle),
    // fixes EXE2/EXE3 AntiDmg vs Barrier/NrthWind, Navi telop/bonus & Invis warp-out, EXE3 wind/charge/obstacle bugs,
    // and adds practice random-attack dummy, gamepad input display, replay BGM mute, and classic folder list toggle (S-218, S-226..S-244).
    // 0.14 -> 0.15 completes EXE2 ROM battle/animation/SFX/32-PA parity & Style/Heat Flamethrower fixes, EXE3 Vine Bind/Paralyze/HeatArm fixes,
    // adds EXE2/EXE3 .sav export, online/spectate live input overlay improvements, and the EXE2 Hub Style viridian-teal UI palette (S-245..S-258).
    // 0.15 -> 0.16 adds Modern Mode one-button commands & presets (EXE2-6) and B+← shortcut, quick build naming/template builder,
    // split title/submenu & 3-stage escalating BGM / match-point pools, EXE2/EXE3 ROM battle/VFX/PA/Mole fixes, and practice/input UI polish (S-179, S-259, S-261..S-273).
    // 0.16 -> 0.17 adds EXE1 vertical slice & ROM battle fixes, EXE2/EXE3 poison judge & Geddon/PoisPhar/Catcher/Mine fixes,
    // EXE3/5/6 LC localization alignment, performance mode & async HTTP/replay offload, and turn-1 opponent Navi/Player ID/Hidden display (S-289..S-293).
    // 0.17 -> 0.18 adds EXE1 ROM battle/MegaBuster charge/sprite/panel fixes, UI color palette & per-game colors/tone presets/save slots,
    // 9-group Settings with search & mobile jump bar, build list search, audio mute toggles, EXE1-3 build overview details, and Notepad++ launch guard (S-294..S-306).
    // 0.18 -> 0.19 adds EXE1/EXE2/EXE3 ROM battle/chip/glitch/LC parity fixes, EXE2 Prism Flash & Balloon 999 toggles, practice All-chips catalog mode,
    // cross-game room auto-switch, replay export live preview, build editor/installer/UI/Android IME polish (S-307..S-326).
    saito_replay::SimEpoch { line: "0.1", game: Some("exe5"), version: 1 },
    saito_replay::SimEpoch { line: "0.2", game: Some("exe5"), version: 2 },
    saito_replay::SimEpoch { line: "0.3", game: Some("exe5"), version: 3 },
    saito_replay::SimEpoch { line: "0.4", game: Some("exe5"), version: 4 },
    saito_replay::SimEpoch { line: "0.5", game: Some("exe5"), version: 5 },
    saito_replay::SimEpoch { line: "0.1", game: None, version: 2 },
    saito_replay::SimEpoch { line: "0.2", game: None, version: 2 },
    saito_replay::SimEpoch { line: "0.3", game: None, version: 2 },
    saito_replay::SimEpoch { line: "0.4", game: None, version: 2 },
    saito_replay::SimEpoch { line: "0.5", game: None, version: 2 },
    saito_replay::SimEpoch { line: "0.6", game: None, version: 6 },
    saito_replay::SimEpoch { line: "0.7", game: None, version: 7 },
    saito_replay::SimEpoch { line: "0.8", game: None, version: 8 },
    saito_replay::SimEpoch { line: "0.9", game: None, version: 9 },
    saito_replay::SimEpoch { line: "0.10", game: None, version: 10 },
    saito_replay::SimEpoch { line: "0.11", game: None, version: 11 },
    saito_replay::SimEpoch { line: "0.12", game: None, version: 12 },
    saito_replay::SimEpoch { line: "0.13", game: None, version: 13 },
    saito_replay::SimEpoch { line: "0.14", game: None, version: 14 },
    saito_replay::SimEpoch { line: "0.15", game: None, version: 15 },
    saito_replay::SimEpoch { line: "0.16", game: None, version: 16 },
    saito_replay::SimEpoch { line: "0.17", game: None, version: 17 },
    saito_replay::SimEpoch { line: "0.18", game: None, version: 18 },
    saito_replay::SimEpoch { line: "0.19", game: None, version: 19 },
    // EXE1 arenas, chips and PAs, EXE2 Remobit timing and EXE3 hit resolution.
    saito_replay::SimEpoch { line: "0.20", game: None, version: 20 },
];

/// Whether two engine versions share identical simulation behavior for `game`.
pub fn same_sim(a: &str, b: &str, game: &str) -> bool {
    saito_replay::same_sim(SIM_EPOCHS, a, b, game)
}

/// Capabilities for the given game ID.
pub fn for_game(game: &str) -> GameCapabilities {
    match game {
        "exe1" => EXE1,
        "oss" => OSS,
        "exe2" => EXE2,
        "exe3" => EXE3,
        "exe4" => EXE4,
        "exe45" => EXE45,
        "exe5" => EXE5,
        "exe6" => EXE6,
        _ => UNKNOWN,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_previews_keep_their_canvas_and_portrait_corrections() {
        for game in ["exe1", "oss", "exe2", "exe3", "exe4", "exe45", "exe5", "exe6", "unknown"] {
            let caps = for_game(game);
            let height = if matches!(game, "exe1" | "oss" | "exe2" | "exe3") { 50 } else { 0 };
            assert_eq!(caps.min_sprite_preview_height, height, "{game}");
            assert_eq!(caps.landscape_sprite_shift, if game == "exe3" { Some(("shadow", -4)) } else { None }, "{game}");
            assert_eq!(caps.correct_base_portrait, game == "exe6", "{game}");
        }
    }

    #[test]
    fn known_games_match_expected_capabilities() {
        let e1 = for_game("exe1");
        assert!(e1.flat_standard_copy_limit);
        assert_eq!(e1.default_standard_copies, 10);
        assert_eq!(e1.default_mega_copies, 5);
        assert_eq!(e1.default_giga_copies, 0);
        assert!(!e1.star_code_limit);
        assert!(!e1.regular_mb_limit);
        assert!(!e1.mb_tier_copy_limits);
        assert!(e1.cut_in_toggle);

        let e2 = for_game("exe2");
        assert!(e2.flat_standard_copy_limit);
        assert_eq!(e2.default_standard_copies, 5);
        assert_eq!(e2.default_mega_copies, 5);
        assert_eq!(e2.default_giga_copies, 5);
        assert!(e2.star_code_limit);
        assert!(!e2.mb_tier_copy_limits);
        assert!(e2.cut_in_toggle);
        assert!(!e2.dimming_counter_toggle);

        let e3 = for_game("exe3");
        assert!(e3.flat_standard_copy_limit);
        assert!(!e3.mb_tier_copy_limits);
        assert!(!e3.patch_card_mb_limit);
        assert!(!e3.all_guard_toggle);
        assert!(!e3.dark_cut_in_fix);
        assert!(!e3.cut_in_toggle);
        assert!(e3.dimming_counter_toggle);
        assert!(!e3.ruleset_sub_modes);
        assert!(!e3.random_battle);
        assert!(!e3.practice_dark_invs);
        assert!(!e3.ds_sun_toggle);
        assert!(!e3.ds_shout_toggle);

        let e4 = for_game("exe4");
        assert!(e4.flat_standard_copy_limit);
        assert!(!e4.mb_tier_copy_limits);
        assert!(!e4.patch_card_mb_limit);
        assert!(e4.all_guard_toggle);
        assert!(!e4.dark_cut_in_fix);
        assert!(!e4.cut_in_toggle);
        assert!(!e4.dimming_counter_toggle);
        assert!(!e4.ruleset_sub_modes);
        assert!(!e4.random_battle);
        assert!(!e4.practice_dark_invs);

        let e5 = for_game("exe5");
        assert!(e5.flat_standard_copy_limit);
        assert!(!e5.mb_tier_copy_limits);
        assert!(e5.patch_card_mb_limit);
        assert!(!e5.all_guard_toggle);
        assert!(e5.dark_cut_in_fix);
        assert!(!e5.elcpuls2_lc_toggle);
        assert!(!e5.cut_in_toggle);
        assert!(!e5.dimming_counter_toggle);
        assert!(e5.ruleset_sub_modes);
        assert!(!e5.random_battle);
        assert!(e5.practice_dark_invs);

        let e6 = for_game("exe6");
        assert!(!e6.flat_standard_copy_limit);
        assert!(e6.mb_tier_copy_limits);
        assert!(e6.patch_card_mb_limit);
        assert!(!e6.all_guard_toggle);
        assert!(!e6.dark_cut_in_fix);
        assert!(e6.elcpuls2_lc_toggle);
        assert!(!e6.cut_in_toggle);
        assert!(!e6.dimming_counter_toggle);
        assert!(!e6.ruleset_sub_modes);
        assert!(e6.random_battle);
        assert!(!e6.practice_dark_invs);

        let e45 = for_game("exe45");
        assert!(e45.flat_standard_copy_limit);
        assert_eq!(e45.default_standard_copies, 3);
        assert_eq!(e45.default_mega_copies, 1);
        assert_eq!(e45.default_giga_copies, 1);
        assert!(e45.practice_real_op_dodges);
        assert!(!e6.practice_real_op_dodges);
        assert!(e45.no_chip_codes);
        assert!(!e45.regular_mb_limit);
        assert!(!e45.mb_tier_copy_limits);

        assert_eq!(for_game("unknown"), GameCapabilities::default());
    }

    #[test]
    fn sim_epochs_preserve_historical_replay_compatibility() {
        assert!(same_sim("0.1.2", "0.5.0", "exe6"));
        assert!(!same_sim("0.5.0", "0.6.0", "exe6"));
        assert!(same_sim("0.1.0", "0.5.0", "exe4"));
        assert!(!same_sim("0.5.0", "0.6.0", "exe4"));
        assert!(!same_sim("0.1.2", "0.2.0", "exe5"));
        assert!(!same_sim("0.4.0", "0.5.0", "exe5"));
        assert!(!same_sim("0.5.0", "0.6.0", "exe5"));
        assert!(same_sim("0.6.0", "0.6.1", "exe5"));
        assert!(!same_sim("0.6.0", "0.7.0", "exe4"));
        assert!(!same_sim("0.6.0", "0.7.0", "exe5"));
        assert!(!same_sim("0.6.0", "0.7.0", "exe6"));
        assert!(same_sim("0.7.0", "0.7.1", "exe5"));
        assert!(!same_sim("0.7.0", "0.8.0", "exe4"));
        assert!(!same_sim("0.7.0", "0.8.0", "exe5"));
        assert!(!same_sim("0.7.0", "0.8.0", "exe6"));
        assert!(same_sim("0.8.0", "0.8.1", "exe5"));
        assert!(!same_sim("0.8.0", "0.9.0", "exe4"));
        assert!(!same_sim("0.8.0", "0.9.0", "exe5"));
        assert!(!same_sim("0.8.0", "0.9.0", "exe6"));
        assert!(same_sim("0.9.0", "0.9.1", "exe5"));
        assert!(!same_sim("0.9.0", "0.10.0", "exe4"));
        assert!(!same_sim("0.9.0", "0.10.0", "exe5"));
        assert!(!same_sim("0.9.0", "0.10.0", "exe6"));
        assert!(same_sim("0.10.0", "0.10.1", "exe5"));
        assert!(!same_sim("0.10.0", "0.11.0", "exe4"));
        assert!(!same_sim("0.10.0", "0.11.0", "exe5"));
        assert!(!same_sim("0.10.0", "0.11.0", "exe6"));
        assert!(same_sim("0.11.0", "0.11.1", "exe3"));
        assert!(same_sim("0.11.0", "0.11.1", "exe5"));
        assert!(!same_sim("0.11.0", "0.12.0", "exe3"));
        assert!(!same_sim("0.11.0", "0.12.0", "exe4"));
        assert!(!same_sim("0.11.0", "0.12.0", "exe5"));
        assert!(!same_sim("0.11.0", "0.12.0", "exe6"));
        assert!(same_sim("0.12.0", "0.12.1", "exe3"));
        assert!(same_sim("0.12.0", "0.12.1", "exe6"));
        assert!(!same_sim("0.12.0", "0.13.0", "exe3"));
        assert!(!same_sim("0.12.0", "0.13.0", "exe4"));
        assert!(!same_sim("0.12.0", "0.13.0", "exe5"));
        assert!(!same_sim("0.12.0", "0.13.0", "exe6"));
        assert!(same_sim("0.13.0", "0.13.1", "exe3"));
        assert!(same_sim("0.13.0", "0.13.1", "exe6"));
        assert!(!same_sim("0.13.0", "0.14.0", "exe2"));
        assert!(!same_sim("0.13.0", "0.14.0", "exe3"));
        assert!(!same_sim("0.13.0", "0.14.0", "exe4"));
        assert!(!same_sim("0.13.0", "0.14.0", "exe5"));
        assert!(!same_sim("0.13.0", "0.14.0", "exe6"));
        assert!(same_sim("0.14.0", "0.14.1", "exe2"));
        assert!(same_sim("0.14.0", "0.14.1", "exe3"));
        assert!(same_sim("0.14.0", "0.14.1", "exe6"));
        assert!(!same_sim("0.14.0", "0.15.0", "exe2"));
        assert!(!same_sim("0.14.0", "0.15.0", "exe3"));
        assert!(!same_sim("0.14.0", "0.15.0", "exe4"));
        assert!(!same_sim("0.14.0", "0.15.0", "exe5"));
        assert!(!same_sim("0.14.0", "0.15.0", "exe6"));
        assert!(same_sim("0.15.0", "0.15.1", "exe2"));
        assert!(same_sim("0.15.0", "0.15.1", "exe3"));
        assert!(same_sim("0.15.0", "0.15.1", "exe6"));
        assert!(!same_sim("0.15.0", "0.16.0", "exe2"));
        assert!(!same_sim("0.15.0", "0.16.0", "exe3"));
        assert!(!same_sim("0.15.0", "0.16.0", "exe4"));
        assert!(!same_sim("0.15.0", "0.16.0", "exe5"));
        assert!(!same_sim("0.15.0", "0.16.0", "exe6"));
        assert!(same_sim("0.16.0", "0.16.1", "exe2"));
        assert!(same_sim("0.16.0", "0.16.1", "exe3"));
        assert!(same_sim("0.16.0", "0.16.1", "exe6"));
        assert!(!same_sim("0.16.0", "0.17.0", "exe2"));
        assert!(!same_sim("0.16.0", "0.17.0", "exe3"));
        assert!(!same_sim("0.16.0", "0.17.0", "exe4"));
        assert!(!same_sim("0.16.0", "0.17.0", "exe5"));
        assert!(!same_sim("0.16.0", "0.17.0", "exe6"));
        assert!(same_sim("0.17.0", "0.17.1", "exe2"));
        assert!(same_sim("0.17.0", "0.17.1", "exe3"));
        assert!(same_sim("0.17.0", "0.17.1", "exe6"));
        assert!(!same_sim("0.17.0", "0.18.0", "exe2"));
        assert!(!same_sim("0.17.0", "0.18.0", "exe3"));
        assert!(!same_sim("0.17.0", "0.18.0", "exe4"));
        assert!(!same_sim("0.17.0", "0.18.0", "exe5"));
        assert!(!same_sim("0.17.0", "0.18.0", "exe6"));
        assert!(same_sim("0.18.0", "0.18.1", "exe2"));
        assert!(same_sim("0.18.0", "0.18.1", "exe3"));
        assert!(same_sim("0.18.0", "0.18.1", "exe6"));
        assert!(!same_sim("0.18.0", "0.19.0", "exe2"));
        assert!(!same_sim("0.18.0", "0.19.0", "exe3"));
        assert!(!same_sim("0.18.0", "0.19.0", "exe4"));
        assert!(!same_sim("0.18.0", "0.19.0", "exe5"));
        assert!(!same_sim("0.18.0", "0.19.0", "exe6"));
        assert!(same_sim("0.19.0", "0.19.1", "exe2"));
        assert!(same_sim("0.19.0", "0.19.1", "exe3"));
        assert!(same_sim("0.19.0", "0.19.1", "exe6"));
        for game in ["exe1", "exe2", "exe3", "exe4", "exe5", "exe6"] {
            assert!(!same_sim("0.19.0", "0.20.0", game));
            assert!(same_sim("0.20.0", "0.20.1", game));
        }
    }
}
