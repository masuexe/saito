//! Exporting a player's build to `.saitotactic` or a Japanese GBA `.sav` (`S-173`).
//!
//! - `.saitotactic` export works for every game (`exe3`/`exe4`/`exe5`/`exe6`), preserving the full build
//!   (`tactic`, `reserve`, `ruleset_ref`, and per-ABD-mode profiles) for PC ↔ mobile transfer.
//! - `.sav` export supports `exe4`, `exe5`, and `exe6`, and is strictly gated behind single-version ruleset
//!   legality checks so only cartridge-valid builds can be written to a GBA save:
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

/// Preset IDs that a build must pass (at least one) to be exported as a GBA `.sav`.
pub fn allowed_sav_rulesets(game: &str) -> &'static [&'static str] {
    match game {
        "exe4" => &["masters", "senior"],
        "exe5" => &["masters", "senior", "senior_5ds"],
        "exe6" => &["masters", "senior", "gate"],
        _ => &[],
    }
}

/// Whether `game` supports exporting builds to GBA `.sav`.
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

/// Why a build cannot be exported to a GBA `.sav`.
#[derive(Clone, Debug)]
pub enum SavExportError {
    /// This game does not support `.sav` export (e.g. EXE3).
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

/// Check whether `side` is eligible for GBA `.sav` export under `game`'s allowed single-version rulesets.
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

/// Export `side` to a 64 KiB Japanese GBA `.sav`, enforcing S-173 ruleset eligibility checks.
pub fn export_sav_with(
    content: &Arc<Content>,
    game: &str,
    rulesets: &Rulesets,
    compat: &Compat,
    side: &Side,
    preferred_ruleset: Option<&Name>,
) -> Result<Vec<u8>, SavExportError> {
    let _matched_preset = check_sav_eligibility(content, game, rulesets, side, preferred_ruleset)?;
    let version = detect_version(content, rulesets, side)
        .ok_or_else(|| SavExportError::Failed(format!("{game} has no version groups")))?;
    let grid_data = grid::read(content, module_data(content, game, grid::MODULE).as_ref());

    match (compat, game) {
        (Compat::Exe4(compat), "exe4") => {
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

/// Export `build` to a 64 KiB Japanese GBA `.sav` using `kit`.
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
    use saito_match::testing::{PlacedProgram, exe3_content, exe4_content, exe5_content, exe6_content, patch_cards, set_navicust};

    #[test]
    fn allowed_rulesets_match_s173_spec() {
        assert_eq!(allowed_sav_rulesets("exe4"), &["masters", "senior"]);
        assert_eq!(allowed_sav_rulesets("exe5"), &["masters", "senior", "senior_5ds"]);
        assert_eq!(allowed_sav_rulesets("exe6"), &["masters", "senior", "gate"]);
        assert!(allowed_sav_rulesets("exe3").is_empty());
        assert!(!supports_sav("exe3"));
        assert!(supports_sav("exe4") && supports_sav("exe5") && supports_sav("exe6"));
    }

    #[test]
    fn file_stem_preserves_cjk_and_sanitizes_separators() {
        assert_eq!(file_stem("热人卡组 / v2: test?"), "热人卡组 _ v2_ test_");
        assert_eq!(file_stem("..."), "tactic");
        assert_eq!(file_stem("  "), "tactic");
    }

    #[test]
    fn exe3_sav_export_is_unsupported() {
        let content = exe3_content();
        let builds = Builds::of(&content, "exe3").unwrap();
        let rulesets = Rulesets::of(&content, "exe3").unwrap();
        let side = builds.new_build(&content, "white").unwrap();
        assert!(matches!(
            check_sav_eligibility(&content, "exe3", &rulesets, &side, None),
            Err(SavExportError::UnsupportedGame)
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
