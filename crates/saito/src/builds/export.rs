//! Exporting a player's build to `.saitotactic` or a Japanese `.sav` (`S-173`).
//!
//! - `.saitotactic` export works for every game, preserving the full build
//!   (`tactic`, `reserve`, `ruleset_ref`, and per-ABD-mode profiles) for PC ↔ mobile transfer.
//! - `.sav` export supports OSS and the six GBA games, and is strictly gated behind
//!   ruleset legality checks so only cartridge-valid single-version builds can be written to a save:
//!   - `exe1`, `exe2`, `oss`: Unrestricted (`unrestricted`)
//!   - `exe3`: Unrestricted (`unrestricted`, single-version White or Blue)
//!   - `exe4`: Masters (`masters`) or Senior (`senior`)
//!   - `exe5`: Masters (`masters`), Senior (`senior`), or Senior-5DS (`senior_5ds`)
//!   - `exe6`: Masters (`masters`), Senior (`senior`), or Gate (`gate`)

use crate::builds::grid::{self, GridData};
use crate::builds::import::Compat;
use crate::builds::store::{self, Build};
use crate::builds::{Kit, module_data};
use saito_battle::Content;
use saito_match::Side;
use saito_match::build::Checked;
use saito_match::check::Problem;
use saito_match::facts::{self, Stated};
use saito_match::ruleset::{self, Name, Rulesets};
use std::sync::Arc;

/// Preset IDs that a build must pass (at least one) to be exported as a `.sav`.
pub fn allowed_sav_rulesets(game: &str) -> &'static [&'static str] {
    match game {
        oss_compat::ROOT | "exe1" | "exe2" | "exe3" => &["unrestricted"],
        "exe4" => &["masters", "senior"],
        "exe5" => &["masters", "senior", "senior_5ds"],
        "exe6" => &["masters", "senior", "gate"],
        _ => &[],
    }
}

/// Whether `game` supports exporting builds to `.sav`.
pub fn supports_sav(game: &str) -> bool {
    !allowed_sav_rulesets(game).is_empty()
}

/// Sanitize a build title into a cross-platform filename stem (preserving Unicode letters/CJK).
pub fn file_stem(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() { "tactic".to_string() } else { trimmed.to_string() }
}

/// Why a build cannot be exported to a `.sav`.
#[derive(Clone, Debug)]
pub enum SavExportError {
    /// This game does not support `.sav` export.
    UnsupportedGame,
    /// Base-game legality check (`Checked::of`) failed.
    InvalidBuild(Vec<Problem>),
    /// Build passed base-game checks, but failed every allowed `.sav` export ruleset.
    RulesetRejected {
        /// Allowed preset IDs for this game (in display order).
        allowed: Vec<String>,
        /// Representative problems from the closest allowed ruleset.
        reasons: Vec<Problem>,
    },
    /// Internal / compat encoding failure.
    Failed(String),
}

/// Check whether `side` is eligible for `.sav` export under `game`'s allowed single-version rulesets.
/// Returns the ID of the first matching allowed preset on success.
pub fn check_sav_eligibility(
    content: &Arc<Content>,
    game: &str,
    rulesets: &Rulesets,
    side: &Side,
    preferred_ruleset: Option<&Name>,
) -> Result<String, SavExportError> {
    let allowed = allowed_sav_rulesets(game);
    if allowed.is_empty() {
        return Err(SavExportError::UnsupportedGame);
    }

    let checked = Checked::of(content, game, side);
    if !checked.problems.is_empty() {
        return Err(SavExportError::InvalidBuild(checked.problems));
    }

    let mut failures: Vec<(&str, Vec<Problem>)> = Vec::with_capacity(allowed.len());
    for &preset_id in allowed {
        let Some(ruleset) = rulesets.preset(preset_id) else {
            return Err(SavExportError::Failed(format!("{game} has no preset {preset_id:?}")));
        };
        let problems = ruleset.problems(rulesets, content, side);
        if problems.is_empty() {
            return Ok(preset_id.to_string());
        }
        failures.push((preset_id, problems));
    }

    let preferred_id = match preferred_ruleset {
        Some(Name::Preset(id)) if allowed.contains(&id.as_str()) => Some(id.as_str()),
        _ => None,
    };
    let reasons = preferred_id
        .and_then(|id| failures.iter().find(|(pid, _)| *pid == id).map(|(_, p)| p.clone()))
        .or_else(|| failures.into_iter().min_by_key(|(_, p)| p.len()).map(|(_, p)| p))
        .unwrap_or_default();

    Err(SavExportError::RulesetRejected {
        allowed: allowed.iter().map(|id| (*id).to_string()).collect(),
        reasons,
    })
}

/// Determine the single version group ID (`redsun`/`bluemoon`, `protoman`/`colonel`, `gregar`/`falzar`)
/// held by `side`, falling back to the game's first group when the build is version-neutral.
pub fn detect_version(content: &Content, rulesets: &Rulesets, side: &Side) -> Option<String> {
    let changes_form = side.stated_navi(content).is_none_or(|n| content.navi(n).changes_form());
    let non_version_form_facts: Vec<&str> = if changes_form {
        Vec::new()
    } else {
        facts::form_facts(content)
            .into_iter()
            .filter(|f| !facts::is_version_form(content, f))
            .map(|f| f.name)
            .collect()
    };

    for category in &rulesets.categories {
        if non_version_form_facts.contains(&category.fact.as_str()) {
            continue;
        }
        for item in ruleset::held(content, side, &category.fact) {
            if let Some(group) = rulesets.group_of(category.registry, &item) {
                return Some(group.id.clone());
            }
        }
    }

    for group in &rulesets.groups {
        for (fact, variant) in group.variants() {
            if matches!(side.facts.get(content, fact), Some(Stated::Variant(Some(v))) if v == variant) {
                return Some(group.id.clone());
            }
        }
    }

    rulesets.groups.first().map(|g| g.id.clone())
}

fn navicust_grid_5x5(grid_data: &GridData, content: &Content, side: &Side) -> ([[u8; 5]; 5], Vec<String>) {
    let parts = grid::placed(content, side);
    let occupied = grid_data.occupied(&parts);
    let mut out = [[0u8; 5]; 5];
    for row in 0..5 {
        for col in 0..5 {
            if let Some(&idx) = occupied.get(&(col as i32 + 1, row as i32 + 1)) {
                out[row][col] = (idx + 1) as u8;
            }
        }
    }
    (out, grid::colors_placed(&parts))
}

fn navicust_grid_7x7(grid_data: &GridData, content: &Content, side: &Side) -> ([[u8; 7]; 7], Vec<String>) {
    let parts = grid::placed(content, side);
    let occupied = grid_data.occupied(&parts);
    let mut out = [[0u8; 7]; 7];
    for row in 0..7 {
        for col in 0..7 {
            if let Some(&idx) = occupied.get(&(col as i32, row as i32)) {
                out[row][col] = (idx + 1) as u8;
            }
        }
    }
    (out, grid::colors_placed(&parts))
}

/// Export `side` to a 64 KiB `.sav`, enforcing single-version ruleset eligibility checks.
pub fn export_sav_with(
    content: &Arc<Content>,
    game: &str,
    rulesets: &Rulesets,
    compat: &Compat,
    side: &Side,
    preferred_ruleset: Option<&Name>,
) -> Result<Vec<u8>, SavExportError> {
    let _matched_preset = check_sav_eligibility(content, game, rulesets, side, preferred_ruleset)?;
    let detect_ver = || {
        detect_version(content, rulesets, side)
            .ok_or_else(|| SavExportError::Failed(format!("{game} has no version groups")))
    };
    let grid_data = grid::read(content, module_data(content, game, grid::MODULE).as_ref());

    match (compat, game) {
        (Compat::Oss(compat), oss_compat::ROOT) => oss_compat::save::export_sav(compat, content, side).map_err(SavExportError::Failed),
        (Compat::Exe1(compat), "exe1") => exe1_compat::export::export_sav(compat, content, side).map_err(SavExportError::Failed),
        (Compat::Exe2(compat), "exe2") => exe2_compat::export::export_sav(compat, content, side).map_err(SavExportError::Failed),
        (Compat::Exe3(compat), "exe3") => {
            let version = detect_ver()?;
            let ver = match version.as_str() {
                "white" => exe3_compat::Version::White,
                "blue" => exe3_compat::Version::Blue,
                other => return Err(SavExportError::Failed(format!("unknown EXE3 version {other:?}"))),
            };
            let grid_opt = grid_data.as_ref().map(|gd| navicust_grid_5x5(gd, content, side).0);
            exe3_compat::export::export_sav(compat, content, side, ver, grid_opt.as_ref())
                .map_err(SavExportError::Failed)
        }
        (Compat::Exe4(compat), "exe4") => {
            let version = detect_ver()?;
            let ver = match version.as_str() {
                "redsun" => exe4_compat::Version::RedSun,
                "bluemoon" => exe4_compat::Version::BlueMoon,
                other => return Err(SavExportError::Failed(format!("unknown EXE4 version {other:?}"))),
            };
            let (grid_opt, color_bar) = match grid_data.as_ref() {
                Some(gd) => {
                    let (g, colors) = navicust_grid_5x5(gd, content, side);
                    let bar: Vec<u8> = colors.iter().filter_map(|c| exe4_compat::export::color_bar_byte(c)).collect();
                    (Some(g), bar)
                }
                None => (None, Vec::new()),
            };
            exe4_compat::export::export_sav(compat, content, side, ver, grid_opt.as_ref(), &color_bar)
                .map_err(SavExportError::Failed)
        }
        (Compat::Exe5(compat), "exe5") => {
            let version = detect_ver()?;
            let ver = match version.as_str() {
                "protoman" => exe5_compat::Version::Protoman,
                "colonel" => exe5_compat::Version::Colonel,
                other => return Err(SavExportError::Failed(format!("unknown EXE5 version {other:?}"))),
            };
            let (grid_opt, color_bar) = match grid_data.as_ref() {
                Some(gd) => {
                    let (g, colors) = navicust_grid_5x5(gd, content, side);
                    let bar: Vec<u8> = colors.iter().filter_map(|c| exe5_compat::export::color_bar_byte(c)).collect();
                    (Some(g), bar)
                }
                None => (None, Vec::new()),
            };
            exe5_compat::export::export_sav(compat, content, side, ver, grid_opt.as_ref(), &color_bar)
                .map_err(SavExportError::Failed)
        }
        (Compat::Exe6(compat), "exe6") => {
            let version = detect_ver()?;
            let ver = match version.as_str() {
                "gregar" => exe6_compat::GameVersion::Gregar,
                "falzar" => exe6_compat::GameVersion::Falzar,
                other => return Err(SavExportError::Failed(format!("unknown EXE6 version {other:?}"))),
            };
            let (grid_opt, color_bar) = match grid_data.as_ref() {
                Some(gd) => {
                    let (g, colors) = navicust_grid_7x7(gd, content, side);
                    let bar: Vec<u8> = colors.iter().filter_map(|c| exe6_compat::export::color_bar_byte(c)).collect();
                    (Some(g), bar)
                }
                None => (None, Vec::new()),
            };
            exe6_compat::export::export_sav(compat, content, side, ver, grid_opt.as_ref(), &color_bar)
                .map_err(SavExportError::Failed)
        }
        _ => Err(SavExportError::UnsupportedGame),
    }
}

/// Export `build` to a 64 KiB Japanese `.sav` using `kit`.
pub fn export_sav(kit: &Kit, build: &Build) -> Result<Vec<u8>, SavExportError> {
    if !supports_sav(&kit.game) {
        return Err(SavExportError::UnsupportedGame);
    }
    let rulesets = kit
        .rulesets()
        .ok_or_else(|| SavExportError::Failed(format!("{} has no rulesets loaded", kit.game)))?;
    let compat = kit
        .compat()
        .ok_or_else(|| SavExportError::Failed(format!("{} has no compat tables loaded", kit.game)))?;
    export_sav_with(kit.content(), &kit.game, &rulesets, compat, &build.side, build.ruleset.as_ref())
}

/// Serialize `build` into its `.saitotactic` JSON payload.
pub fn export_tactic(kit: &Kit, build: &Build) -> String {
    store::text(kit.content(), &kit.game, build)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builds::import;
    use saito_battle::rules::Fact;
    use saito_content_api::{Registry, Value};
    use saito_match::build::Builds;
    use saito_match::ids;
    use saito_match::testing::{
        PlacedProgram, exe1_content, exe2_content, exe3_content, exe4_content, exe5_content, exe6_content, patch_cards, set_navicust,
    };

    #[test]
    fn allowed_rulesets_match_s173_spec() {
        assert_eq!(allowed_sav_rulesets("exe1"), &["unrestricted"]);
        assert_eq!(allowed_sav_rulesets("exe2"), &["unrestricted"]);
        assert_eq!(allowed_sav_rulesets("exe3"), &["unrestricted"]);
        assert_eq!(allowed_sav_rulesets("exe4"), &["masters", "senior"]);
        assert_eq!(allowed_sav_rulesets("exe5"), &["masters", "senior", "senior_5ds"]);
        assert_eq!(allowed_sav_rulesets("exe6"), &["masters", "senior", "gate"]);
        assert!(allowed_sav_rulesets("unknown").is_empty());
        assert!(!supports_sav("unknown"));
        assert!(
            supports_sav("exe1")
                && supports_sav("exe2")
                && supports_sav("exe3")
                && supports_sav("exe4")
                && supports_sav("exe5")
                && supports_sav("exe6")
        );
    }

    #[test]
    fn file_stem_preserves_cjk_and_sanitizes_separators() {
        assert_eq!(file_stem("热人卡组 / v2: test?"), "热人卡组 _ v2_ test_");
        assert_eq!(file_stem("..."), "tactic");
        assert_eq!(file_stem("  "), "tactic");
    }

    #[test]
    fn oss_export_preserves_both_characters_wildcards_and_recovery_bank() {
        let content = saito_match::testing::oss_content();
        let game = oss_compat::ROOT;
        let builds = Builds::of(&content, game).unwrap();
        let rulesets = Rulesets::of(&content, game).unwrap();
        let compat = import::tests::compat(game);
        let mut side = builds.new_build(&content, "").unwrap();
        let mut folder = side.folder(&content);
        folder.chips.swap(0, 29);
        side.set_folder(&content, &folder).unwrap();
        assert!(supports_sav(game));
        for name in ["exe", "star"] {
            builds.take_preset(&content, &mut side, "character", name).unwrap();
            let mut sav = export_sav_with(&content, game, &rulesets, &compat, &side, None).unwrap();
            assert_eq!(sav.len(), 65536);
            // Stock uses the printed code slot, and library flags are MSB-first.
            assert_eq!(sav[0x100 + 0x158 + 16], 1); // Cannon A
            assert_eq!(sav[0x100 + 0x158 + 4 * 16 + 4], 2); // Sword S
            assert_ne!(sav[0x100 + 0x1078] & 0x40, 0);
            for generation in [2, 1] {
                let save = oss_compat::save::Save::read(&sav).unwrap();
                assert_eq!((save.generation, save.star, save.max_hp, save.buster), (generation, name == "star", 1000, [5; 3]));
                assert_eq!(save.folder[11].code, 0x1b);
                let imported = import::side_of_save(&compat, &content, &builds, &sav).unwrap();
                assert_eq!(imported.side.folder(&content), folder);
                assert_eq!(imported.side.facts.get(&content, "character"), side.facts.get(&content, "character"));
                sav[0x3380] ^= 1;
            }
        }
        folder.chips[0] = None;
        side.set_folder(&content, &folder).unwrap();
        assert!(matches!(export_sav_with(&content, game, &rulesets, &compat, &side, None), Err(SavExportError::InvalidBuild(_))));
    }

    #[test]
    fn exe1_exports_japanese_save_with_build_folder_and_armor() {
        use exe1_compat::save::{Region, Save};

        let content = exe1_content();
        let builds = Builds::of(&content, "exe1").unwrap();
        let rulesets = Rulesets::of(&content, "exe1").unwrap();
        let compat = import::tests::compat("exe1");
        let mut side = builds.new_build(&content, "").unwrap();
        let mut folder = side.folder(&content);
        folder.chips.swap(0, 29);
        side.set_folder(&content, &folder).unwrap();

        for armor in ["normal", "heat", "aqua", "wood"] {
            side.set_fact(&content, "armor", &[Fact::Name(armor)]).unwrap();
            let sav = export_sav_with(&content, "exe1", &rulesets, &compat, &side, None).unwrap();
            assert_eq!(sav.len(), 65536);
            let save = Save::read(&sav).unwrap();
            assert_eq!(save.region(), Region::Jp);
            assert_eq!((save.hp(), save.max_hp(), save.hp_memory_count()), (1000, 1000, 45));
            assert_eq!(save.buster_levels(), (5, 5, 5));
            let imported = import::side_of_save(&compat, &content, &builds, &sav).unwrap();
            assert_eq!(imported.side.folder(&content), folder);
            assert_eq!(imported.side.facts.get(&content, "armor"), Some(Stated::Variant(Some(armor.into()))));
        }

        folder.chips[29] = None;
        side.set_folder(&content, &folder).unwrap();
        assert!(matches!(
            export_sav_with(&content, "exe1", &rulesets, &compat, &side, None),
            Err(SavExportError::InvalidBuild(_))
        ));
    }

    #[test]
    fn exe2_ruleset_gate_and_full_round_trip() {
        let content = exe2_content();
        let builds = Builds::of(&content, "exe2").unwrap();
        let rulesets = Rulesets::of(&content, "exe2").unwrap();
        let compat = import::tests::compat("exe2");

        // Legal EXE2 AquaCustom build with Regular chip.
        let mut side = builds.new_build(&content, "").unwrap();
        side.set_fact(&content, "style_type", &[Fact::Name("custom")]).unwrap();
        side.set_fact(&content, "style_element", &[Fact::Name("aqua")]).unwrap();
        let mut folder = side.folder(&content);
        folder.regular = Some(0); // Cannon A (16 MB)
        side.set_folder(&content, &folder).unwrap();

        assert_eq!(check_sav_eligibility(&content, "exe2", &rulesets, &side, None).unwrap(), "unrestricted");
        let sav = export_sav_with(&content, "exe2", &rulesets, &compat, &side, None).unwrap();
        assert_eq!(sav.len(), 65536);

        let imported = import::side_of_save(&compat, &content, &builds, &sav).unwrap();
        assert_eq!(imported.side.folder(&content), side.folder(&content));
        assert_eq!(imported.side.facts.get(&content, "style_type"), Some(Stated::Variant(Some("custom".into()))));
        assert_eq!(imported.side.facts.get(&content, "style_element"), Some(Stated::Variant(Some("aqua".into()))));

        // HubStyle round-trip.
        let mut hub = builds.new_build(&content, "").unwrap();
        hub.set_fact(&content, "style_type", &[Fact::Name("hub")]).unwrap();
        let hub_sav = export_sav_with(&content, "exe2", &rulesets, &compat, &hub, None).unwrap();
        let hub_in = import::side_of_save(&compat, &content, &builds, &hub_sav).unwrap();
        assert_eq!(hub_in.side.facts.get(&content, "style_type"), Some(Stated::Variant(Some("hub".into()))));

        // Illegal EXE2 build (29-chip incomplete folder) must be refused!
        let mut illegal = side.clone();
        let mut incomplete = illegal.folder(&content);
        incomplete.chips[29] = None;
        illegal.set_folder(&content, &incomplete).unwrap();
        assert!(matches!(
            export_sav_with(&content, "exe2", &rulesets, &compat, &illegal, None),
            Err(SavExportError::InvalidBuild(_))
        ));
    }

    #[test]
    fn exe3_ruleset_gate_and_full_round_trip() {
        let content = exe3_content();
        let builds = Builds::of(&content, "exe3").unwrap();
        let rulesets = Rulesets::of(&content, "exe3").unwrap();
        let compat = import::tests::compat("exe3");

        // 1. Legal White Ground Style build with White Giga + NaviCust + ModTools EX code + Regular chip.
        let mut white = builds.new_build(&content, "white").unwrap();
        white.set_fact(&content, "style_type", &[Fact::Name("ground")]).unwrap();
        white.set_fact(&content, "style_element", &[Fact::Name("heat")]).unwrap();
        let mut folder = white.folder(&content);
        let navrcycl = ids::chip(&content, "exe3", "navrcycl").unwrap();
        let nc_code = *content.chip(navrcycl).codes.iter().next().unwrap();
        folder.chips[0] = Some(saito_battle::custom::FolderChip { id: navrcycl, code: nc_code });
        folder.regular = Some(1);
        white.set_folder(&content, &folder).unwrap();

        let undersht = ids::entry(&content, "exe3", "navicust_programs", "undersht").unwrap();
        let setgreen = ids::entry(&content, "exe3", "navicust_programs", "setgreen").unwrap();
        set_navicust(
            &content,
            &mut white,
            &[
                PlacedProgram { program: undersht, color: 0, x: 2, y: 3, rotation: 0, compressed: false },
                PlacedProgram { program: setgreen, color: 0, x: 4, y: 3, rotation: 0, compressed: true },
            ],
            0,
        );
        let ex = ids::entry(&content, "exe3", "navicust_ex_codes", "megfldr5").unwrap();
        white
            .set_fact(&content, "navicust_ex_code", &[Fact::Value(Value::Def(Registry::Entry, ex.0))])
            .unwrap();

        assert_eq!(check_sav_eligibility(&content, "exe3", &rulesets, &white, None).unwrap(), "unrestricted");
        let sav = export_sav_with(&content, "exe3", &rulesets, &compat, &white, None).unwrap();
        assert_eq!(sav.len(), 65536);
        assert_eq!(exe3_compat::save::Save::read(&sav).unwrap().version, exe3_compat::Version::White);

        let imported = import::side_of_save(&compat, &content, &builds, &sav).unwrap();
        assert_eq!(imported.side.folder(&content), white.folder(&content));
        assert_eq!(imported.side.facts.get(&content, "navicust_ex_code"), white.facts.get(&content, "navicust_ex_code"));
        assert_eq!(grid::placed(&content, &imported.side).len(), 2);

        // 2. Legal Blue Shadow Style build with Blue Giga (`foldrbak`).
        let mut blue = builds.new_build(&content, "blue").unwrap();
        blue.set_fact(&content, "style_type", &[Fact::Name("shadow")]).unwrap();
        blue.set_fact(&content, "style_element", &[Fact::Name("aqua")]).unwrap();
        let foldrbak = ids::chip(&content, "exe3", "foldrbak").unwrap();
        let fb_code = *content.chip(foldrbak).codes.iter().next().unwrap();
        let mut bf = blue.folder(&content);
        bf.chips[0] = Some(saito_battle::custom::FolderChip { id: foldrbak, code: fb_code });
        blue.set_folder(&content, &bf).unwrap();

        let blue_sav = export_sav_with(&content, "exe3", &rulesets, &compat, &blue, None).unwrap();
        assert_eq!(exe3_compat::save::Save::read(&blue_sav).unwrap().version, exe3_compat::Version::Blue);
        let blue_in = import::side_of_save(&compat, &content, &builds, &blue_sav).unwrap();
        assert_eq!(blue_in.side.folder(&content), blue.folder(&content));

        // 3. Cross-version mixed EXE3 build #1 (White Ground Style + Blue FoldrBak Giga) must be refused!
        let mut mixed_style = white.clone();
        let mut mf = mixed_style.folder(&content);
        mf.chips[0] = Some(saito_battle::custom::FolderChip { id: foldrbak, code: fb_code });
        mixed_style.set_folder(&content, &mf).unwrap();
        assert!(matches!(
            export_sav_with(&content, "exe3", &rulesets, &compat, &mixed_style, None),
            Err(SavExportError::RulesetRejected { .. })
        ));

        // 4. Cross-version mixed EXE3 build #2 (Custom Style + GigFldr+1 EX code + White NavRcycl + Blue FoldrBak) must be refused!
        let mut mixed_giga = builds.new_build(&content, "white").unwrap();
        let gigfldr1 = ids::entry(&content, "exe3", "navicust_ex_codes", "gigfldr1").unwrap();
        mixed_giga
            .set_fact(&content, "navicust_ex_code", &[Fact::Value(Value::Def(Registry::Entry, gigfldr1.0))])
            .unwrap();
        let mut mgf = mixed_giga.folder(&content);
        mgf.chips[0] = Some(saito_battle::custom::FolderChip { id: navrcycl, code: nc_code });
        mgf.chips[1] = Some(saito_battle::custom::FolderChip { id: foldrbak, code: fb_code });
        mixed_giga.set_folder(&content, &mgf).unwrap();
        assert!(matches!(
            export_sav_with(&content, "exe3", &rulesets, &compat, &mixed_giga, None),
            Err(SavExportError::RulesetRejected { .. })
        ));

        // 5. Illegal EXE3 build (incomplete 29-chip folder) must be refused!
        let mut illegal = builds.new_build(&content, "white").unwrap();
        let mut inc = illegal.folder(&content);
        inc.chips[29] = None;
        illegal.set_folder(&content, &inc).unwrap();
        assert!(matches!(
            export_sav_with(&content, "exe3", &rulesets, &compat, &illegal, None),
            Err(SavExportError::InvalidBuild(_))
        ));
    }

    #[test]
    fn exe4_ruleset_gate_and_full_round_trip() {
        let content = exe4_content();
        let builds = Builds::of(&content, "exe4").unwrap();
        let rulesets = Rulesets::of(&content, "exe4").unwrap();
        let compat = import::tests::compat("exe4");

        // Legal Red Sun Masters build with NaviCust + Patch Card + Regular chip.
        let mut side = builds.new_build(&content, "redsun").unwrap();
        let mut folder = side.folder(&content);
        let redsun_giga = ids::chip(&content, "exe4", "redsun").unwrap();
        let code = content.chip(redsun_giga).codes.iter().next().unwrap();
        folder.chips[0] = Some(saito_battle::custom::FolderChip { id: redsun_giga, code: *code });
        folder.regular = Some(2);
        side.set_folder(&content, &folder).unwrap();
        let undersht = ids::entry(&content, "exe4", "navicust_programs", "undersht").unwrap();
        let hp100 = ids::entry(&content, "exe4", "navicust_programs", "hp-100").unwrap();
        set_navicust(
            &content,
            &mut side,
            &[
                PlacedProgram { program: undersht, color: 0, x: 4, y: 4, rotation: 0, compressed: false },
                PlacedProgram { program: hp100, color: 0, x: 2, y: 2, rotation: 0, compressed: false },
            ],
            0,
        );
        // EXE4 slot-based patch card.
        let hp_card = ids::entry(&content, "exe4", "patch_cards", "001-max-hp-up").unwrap();
        builds.slots.as_ref().unwrap().put(&content, &mut side, hp_card).unwrap();

        assert_eq!(
            check_sav_eligibility(&content, "exe4", &rulesets, &side, None).unwrap(),
            "masters"
        );
        let sav = export_sav_with(&content, "exe4", &rulesets, &compat, &side, None).unwrap();
        assert_eq!(sav.len(), 65536);

        let imported = import::side_of_save(&compat, &content, &builds, &sav).unwrap();
        assert_eq!(imported.side.folder(&content), side.folder(&content));
        assert_eq!(grid::placed(&content, &imported.side).len(), 2);
        assert_eq!(
            imported.side.facts.get(&content, "patch_cards"),
            side.facts.get(&content, "patch_cards")
        );

        // Mixed-version build (Red Sun souls + Blue Moon Giga chip) must be refused!
        let mut mixed = side.clone();
        let bluemoon_giga = ids::chip(&content, "exe4", "bluemoon").unwrap();
        let bm_code = content.chip(bluemoon_giga).codes.iter().next().unwrap();
        let mut mixed_folder = mixed.folder(&content);
        mixed_folder.chips[0] = Some(saito_battle::custom::FolderChip { id: bluemoon_giga, code: *bm_code });
        mixed.set_folder(&content, &mixed_folder).unwrap();
        assert!(matches!(
            export_sav_with(&content, "exe4", &rulesets, &compat, &mixed, None),
            Err(SavExportError::RulesetRejected { .. })
        ));
    }

    #[test]
    fn exe5_ruleset_gate_and_full_round_trip() {
        let content = exe5_content();
        let builds = Builds::of(&content, "exe5").unwrap();
        let rulesets = Rulesets::of(&content, "exe5").unwrap();
        let compat = import::tests::compat("exe5");

        // Legal Team Colonel build with NaviCust + Patch Card.
        let mut side = builds.new_build(&content, "colonel").unwrap();
        let airshoes = ids::entry(&content, "exe5", "navicust_programs", "airshoes").unwrap();
        set_navicust(
            &content,
            &mut side,
            &[PlacedProgram { program: airshoes, color: 0, x: 3, y: 3, rotation: 0, compressed: true }],
            2,
        );
        side.set_fact(&content, "patch_cards", &patch_cards(&content, "exe5", "mettaur")).unwrap();

        let sav = export_sav_with(&content, "exe5", &rulesets, &compat, &side, None).unwrap();
        assert_eq!(sav.len(), 65536);
        let imported = import::side_of_save(&compat, &content, &builds, &sav).unwrap();
        assert_eq!(imported.side.folder(&content), side.folder(&content));
        let parts = grid::placed(&content, &imported.side);
        assert_eq!(parts.len(), 1);
        assert!(parts[0].compressed);

        // Senior-5DS with SolCross MegaMan (DS-only card) must pass via `senior_5ds`!
        let mut sol = builds.new_build(&content, "protoman").unwrap();
        sol.set_fact(&content, "patch_cards", &patch_cards(&content, "exe5", "sol-cross-megaman")).unwrap();
        assert_eq!(
            check_sav_eligibility(&content, "exe5", &rulesets, &sol, None).unwrap(),
            "senior_5ds"
        );
        let sol_sav = export_sav_with(&content, "exe5", &rulesets, &compat, &sol, None).unwrap();
        assert_eq!(sol_sav.len(), 65536);

        // EXE5 Gate (Team Navi operated, e.g. ProtoMan) is NOT in allowed EXE5 rulesets -> must be refused!
        let mut gate = builds.new_build(&content, "protoman").unwrap();
        let protoman = ids::navi(&content, "exe5", "protoman").unwrap();
        builds.set_navi(&content, &mut gate, protoman).unwrap();
        assert!(matches!(
            export_sav_with(&content, "exe5", &rulesets, &compat, &gate, None),
            Err(SavExportError::RulesetRejected { .. })
        ));

        // EXE5 Masters-5DS (SolCross + normal patch card together) is NOT allowed -> must be refused!
        let mut masters_5ds = builds.new_build(&content, "protoman").unwrap();
        masters_5ds
            .set_fact(&content, "patch_cards", &patch_cards(&content, "exe5", "sol-cross-megaman,mettaur"))
            .unwrap();
        assert!(matches!(
            export_sav_with(&content, "exe5", &rulesets, &compat, &masters_5ds, None),
            Err(SavExportError::RulesetRejected { .. })
        ));
    }

    #[test]
    fn exe6_ruleset_gate_and_full_round_trip() {
        let content = exe6_content();
        let builds = Builds::of(&content, "exe6").unwrap();
        let rulesets = Rulesets::of(&content, "exe6").unwrap();
        let compat = import::tests::compat("exe6");

        // 1. Falzar Masters build with NaviCust (compressed + rotated) + Patch Card + Regular & Tag chips.
        let mut side = builds.new_build(&content, "falzar").unwrap();
        let mut folder = side.folder(&content);
        folder.regular = Some(0);
        folder.tags = Some((1, 2));
        side.set_folder(&content, &folder).unwrap();
        let undersht = ids::entry(&content, "exe6", "navicust_programs", "undersht").unwrap();
        set_navicust(
            &content,
            &mut side,
            &[PlacedProgram { program: undersht, color: 0, x: 3, y: 3, rotation: 1, compressed: true }],
            2,
        );
        side.set_fact(&content, "patch_cards", &patch_cards(&content, "exe6", "canodumb")).unwrap();

        assert_eq!(
            check_sav_eligibility(&content, "exe6", &rulesets, &side, None).unwrap(),
            "masters"
        );
        let sav = export_sav_with(&content, "exe6", &rulesets, &compat, &side, None).unwrap();
        assert_eq!(sav.len(), 65536);
        let imported = import::side_of_save(&compat, &content, &builds, &sav).unwrap();
        assert_eq!(imported.side.folder(&content), side.folder(&content));
        let parts = grid::placed(&content, &imported.side);
        assert_eq!(parts.len(), 1);
        assert!(parts[0].compressed);
        assert_eq!(parts[0].rotation, 1);

        // 2. EXE6 Gate Link Navi (HeatMan in Gregar) passes via `gate` and round-trips!
        let mut heat = builds.new_build(&content, "gregar").unwrap();
        let heatman = ids::navi(&content, "exe6", "heatman").unwrap();
        builds.set_navi(&content, &mut heat, heatman).unwrap();
        assert_eq!(
            check_sav_eligibility(&content, "exe6", &rulesets, &heat, None).unwrap(),
            "gate"
        );
        let heat_sav = export_sav_with(&content, "exe6", &rulesets, &compat, &heat, None).unwrap();
        let heat_in = import::side_of_save(&compat, &content, &builds, &heat_sav).unwrap();
        assert_eq!(heat_in.side.stated_navi(&content), Some(heatman));

        // 3. Mixed-version EXE6 build (Falzar Beast + Gregar HeatCross) must be refused!
        let mut mixed = builds.new_build(&content, "falzar").unwrap();
        let heat_cross = ids::form(&content, "exe6", "heatcross").unwrap();
        mixed.set_fact(&content, "crosses", &[Fact::Value(Value::Def(Registry::Form, heat_cross.0))]).unwrap();
        assert!(matches!(
            export_sav_with(&content, "exe6", &rulesets, &compat, &mixed, None),
            Err(SavExportError::RulesetRejected { .. })
        ));
    }

    #[test]
    fn tactic_export_round_trips_build() {
        let content = exe6_content();
        let builds = Builds::of(&content, "exe6").unwrap();
        let side = builds.new_build(&content, "gregar").unwrap();
        let build = Build::new(&content, "Gregar Test", side).made_for(Some(Name::Preset("masters".into())));
        let text = store::text(&content, "exe6", &build);
        let parsed = store::read(&content, "exe6", &text).unwrap();
        assert_eq!(parsed, build);
    }
}
