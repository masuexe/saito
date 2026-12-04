//! A game's builds as a list has them (Play's, and any other's that picks one: the UI's `BuildRow`,
//! build.slint): each file of the game's builds folder read on the game's content and checked under a ruleset
//! (the one it is made for, or in a lobby the host's), with its row's words in the language shown ("MegaMan ·
//! ready", or how many problems, and the name of the ruleset it is made for).

use crate::builds::external::{self, Source};
use crate::builds::store::{self, Build, Listed};
use crate::builds::words::Words;
use crate::builds::Kit;
use crate::games::Names;
use crate::rulesets::{MadeFor, Pickable};
use crate::shell::Shell;
use saito_match::Side;
use saito_match::build::Checked;
use saito_match::check::Problem;
use saito_match::ruleset::{Name, Ruleset, Rulesets};
use saito_ui::BuildEntry;
use slint::ComponentHandle;
use std::path::PathBuf;
use std::sync::Arc;

/// A ruleset a list checks its builds under, one of the game's `rulesets`: a lobby's.
#[derive(Clone, Copy)]
pub struct Under<'a> {
    pub rulesets: &'a Rulesets,
    pub ruleset: &'a Ruleset,
}

/// The rulesets a list's builds are made for, read once for the list: the game's (`Kit::rulesets`), and those the
/// player can pick (`rulesets::pickable`), of which each build's is (`rulesets::made_for`).
pub struct Own {
    rulesets: Arc<Rulesets>,
    picks: Vec<Pickable>,
}

impl Own {
    /// `kit`'s game's. None where it has no rulesets: its builds are checked by the game's rules alone.
    pub fn of(kit: &Kit) -> Option<Own> {
        Some(Own { rulesets: kit.rulesets()?, picks: crate::rulesets::pickable(kit) })
    }
}

/// One of a game's builds, as a list has it.
pub struct Shelved {
    /// Its file: where it is, and what it holds.
    pub listed: Listed,
    /// Where this entry comes from (local `.saitotactic` vs read-only external folder file).
    pub source: Source,
    /// Relative subfolder within the mounted external folder (empty for local builds or root files).
    pub subpath: String,
    /// The build. None: its file doesn't read as one on this content (why is in the log).
    pub build: Option<Build>,
    /// What is wrong with it by the game's rules alone (`Checked::of`'s problems), which a ruleset's are added
    /// to: kept, so that another ruleset checks it without its round set up again.
    rules: Vec<Problem>,
    /// What is wrong with it under the ruleset it is checked by (`Checked::under`'s problems). Empty: it can be
    /// played there.
    pub problems: Vec<Problem>,
    /// The ruleset it is made for, which its row names and it is checked under outside a lobby; and the game's
    /// rulesets. None where the game has none, or its file doesn't read.
    made_for: Option<(Arc<Rulesets>, MadeFor)>,
    /// Its row.
    pub row: BuildEntry,
}

impl Shelved {
    /// Whether this build comes from the mounted external saves folder (read-only).
    pub fn is_external(&self) -> bool {
        self.source.is_external()
    }

    /// Its name: the build's, or its file's where that doesn't read as one.
    pub fn name(&self) -> &str {
        self.build.as_ref().map_or(self.listed.name.as_str(), |b| b.name.as_str())
    }

    /// Its side, where its file reads on the game's content.
    pub fn side(&self) -> Option<&Side> {
        self.build.as_ref().map(|b| &b.side)
    }

    /// Its side resolved for `abd_mode` (applying LC/5DS folder & auto-battle overrides when configured).
    pub fn side_for(&self, content: &saito_battle::Content, abd_mode: saito_match::AbdMode) -> Option<Side> {
        self.build.as_ref().map(|b| b.side_for(content, abd_mode))
    }

    /// The ruleset it is made for (none where the game has none, or its file doesn't read).
    pub fn made_for(&self) -> Option<&MadeFor> {
        self.made_for.as_ref().map(|(_, made)| made)
    }

    /// It can be played under the ruleset it is checked by: it reads, and nothing is wrong with it.
    pub fn usable(&self) -> bool {
        self.build.is_some() && self.problems.is_empty()
    }

    /// It can be played by the game's rules, whatever a ruleset holds back: what joining a lobby asks of a
    /// build, as the lobby's ruleset is the host's and the lobby checks the build under it.
    pub fn playable(&self) -> bool {
        self.build.is_some() && self.rules.is_empty()
    }

    /// Check it again under `under` (a lobby's ruleset; none: the one it is made for, or where there is none the
    /// game's rules alone), and its row's words with it. Its row names the ruleset it is made for, whichever.
    pub fn check_under(&mut self, words: &Words, under: Option<Under>) {
        self.check_under_abd(words, under, saito_match::AbdMode::Original);
    }

    /// [`Self::check_under`], resolving the build's side for `abd_mode` (GBA / LC / 5DS).
    pub fn check_under_abd(&mut self, words: &Words, under: Option<Under>, abd_mode: saito_match::AbdMode) {
        let Some(build) = &self.build else { return };
        let kit = words.kit;
        let has_override = abd_mode != saito_match::AbdMode::Original && build.profiles.contains_key(&abd_mode);
        let resolved;
        let side = if has_override {
            resolved = build.side_for(kit.content(), abd_mode);
            &resolved
        } else {
            &build.side
        };
        let own = self.made_for.as_ref().map(|(rulesets, made)| Under { rulesets, ruleset: &made.pick.ruleset });
        let problems = check_problems(kit.content(), &kit.game, side, &self.rules, has_override, under.or(own));
        let navi = words.names.navi(side.navi(kit.content()));
        let (status, bad) = words.status(&navi, &problems);
        let (ruleset, missing) = self.made_for.as_ref().map(|(_, made)| made.shown(words.names)).unwrap_or_default();
        self.row = BuildEntry {
            name: build.name.as_str().into(),
            status: status.into(),
            bad,
            ruleset: ruleset.into(),
            ruleset_missing: missing,
            source_kind: self.source.kind_code(),
            source_subpath: self.subpath.as_str().into(),
        };
        self.problems = problems;
    }

    /// The player's own ruleset `from` renamed `to` (its files are: `rulesets::rename`): it is made for it by its
    /// new name where it was made for it; its row says so once it is checked again.
    pub fn follow_rename(&mut self, from: &Name, to: &Pickable) {
        let Some(build) = self.build.as_mut().filter(|b| b.ruleset.as_ref() == Some(from)) else { return };
        build.ruleset = Some(to.ruleset.name.clone());
        if let Some((_, made)) = &mut self.made_for {
            *made = MadeFor { pick: to.clone(), missing: None };
        }
    }
}

fn check_problems(
    content: &Arc<saito_battle::content::Content>,
    game: &str,
    side: &Side,
    base_rules: &[Problem],
    has_override: bool,
    effective: Option<Under>,
) -> Vec<Problem> {
    if let Some(u) = effective
        && !u.ruleset.limits.is_empty()
    {
        return Checked::under(content, game, side, u.rulesets, u.ruleset).problems;
    }
    let mut problems = if has_override {
        Checked::of(content, game, side).problems
    } else {
        base_rules.to_vec()
    };
    if let Some(u) = effective {
        problems.extend(u.ruleset.problems(u.rulesets, content, side));
    }
    problems
}

/// `build` (the file `listed`'s) as a list has it, made for its ruleset among `own`'s (none: the game has no
/// rulesets) and checked under it.
pub fn shelved(words: &Words, listed: Listed, build: Option<Build>, own: Option<&Own>) -> Shelved {
    shelved_with_source(words, listed, build, own, Source::Local, String::new())
}

/// [`shelved`], tagged with its [`Source`] and optional external relative subfolder path.
pub fn shelved_with_source(
    words: &Words,
    listed: Listed,
    build: Option<Build>,
    own: Option<&Own>,
    source: Source,
    subpath: String,
) -> Shelved {
    let kit = words.kit;
    let Some(build) = build else {
        let row = BuildEntry {
            name: listed.name.as_str().into(),
            status: words.ui.global::<saito_ui::BuildWords>().invoke_unreadable(),
            bad: true,
            source_kind: source.kind_code(),
            source_subpath: subpath.as_str().into(),
            ..Default::default()
        };
        return Shelved { listed, source, subpath, build: None, rules: Vec::new(), problems: Vec::new(), made_for: None, row };
    };
    let rules = Checked::of(kit.content(), &kit.game, &build.side).problems;
    let made_for = own.and_then(|own| Some((own.rulesets.clone(), crate::rulesets::made_for(&own.picks, build.ruleset.as_ref())?)));
    let mut shelved = Shelved { listed, source, subpath, build: Some(build), rules, problems: Vec::new(), made_for, row: BuildEntry::default() };
    shelved.check_under(words, None);
    shelved
}

/// The selected game's builds, by name, in the language shown, each checked under the ruleset it is made for.
/// Local builds come first in `store::list` order, followed by matching read-only builds scanned recursively
/// from the player's mounted external saves folder (if configured on desktop).
pub fn load(shell: &Shell, kit: &Kit) -> Vec<Shelved> {
    let ui = shell.ui();
    let graphics = kit.ready.graphics(shell.i18n.code);
    let names = Names::of(kit.content(), &graphics);
    let words = Words { ui: &ui, kit, names: &names, i18n: &shell.i18n };
    let own = Own::of(kit);
    let local_listed = store::list(&kit.game);
    let local_paths: Vec<PathBuf> = local_listed.iter().map(|l| l.path.clone()).collect();
    let mut out: Vec<Shelved> = local_listed
        .into_iter()
        .map(|listed| {
            let build = store::read(kit.content(), &kit.game, &listed.text).map_err(|why| crate::errors::log(&format!("reading the build {}", listed.path.display()), &why)).ok();
            shelved(&words, listed, build, own.as_ref())
        })
        .collect();
    if saito_dialogs::FOLDERS_READ_AGAIN
        && let Some(folder) = shell.settings.saves_folder.as_deref()
    {
        for ext in external::load_from_folder(folder, kit, &local_paths) {
            let listed = Listed { path: ext.path, name: ext.build.name.clone(), text: String::new() };
            out.push(shelved_with_source(&words, listed, Some(ext.build), own.as_ref(), ext.source, ext.subpath));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_battle::custom::FolderChip;
    use saito_match::Wrong;
    use saito_match::build::Builds;
    use saito_match::ruleset::{Name, Ruleset, Rulesets};

    /// S-219: `Shelved::check_under_abd` must evaluate builds via `Checked::under` whenever the effective ruleset
    /// overrides numeric limits (`patch_card_mb`, `mb_tier_copies`, etc.), rather than cloning base-game problems.
    #[test]
    fn custom_ruleset_limits_clear_base_game_budget_and_copy_problems() {
        let content = saito_match::testing::exe6_content();
        let rulesets = Rulesets::of(&content, "exe6").expect("exe6 rulesets");
        let mut side = Builds::of(&content, "exe6").unwrap().new_build(&content, "gregar").unwrap();

        // Put 2 copies of a >=50 MB Mega chip (`roll`, 50 MB) and 6 copies of a <=19 MB chip (`cannon`) in the folder.
        let cannon = saito_match::ids::chip(&content, "exe6", "cannon").unwrap();
        let cannon_code = content.defs.chip(cannon).record.codes[0];
        let mut folder = side.folder(&content);
        for slot in &mut folder.chips[..6] {
            *slot = Some(FolderChip::new(cannon, cannon_code));
        }
        side.set_folder(&content, &folder).unwrap();

        // Base-game check rejects 6 copies of Cannon (base <=19 MB limit is 5).
        let base_rules = Checked::of(&content, "exe6", &side).problems;
        assert!(
            base_rules.iter().any(|p| matches!(p.what, Wrong::Copies { chip, .. } if chip == cannon)),
            "base rules must reject 6 copies of Cannon: {base_rules:?}"
        );

        // Under a custom ruleset raising `mb_tier_copies` to `[6, 5, 4, 3, 2]` and `patch_card_mb = 160`,
        // shelf validation must invoke `Checked::under` and clear the overridden copy limit problem.
        let mut custom = Ruleset::open(Name::Own("Custom".into()));
        custom.one_per_build = false;
        custom.limits.patch_card_mb = Some(160);
        custom.limits.mb_tier_copies = [Some(6), Some(5), Some(4), Some(3), Some(2)];
        let problems = check_problems(
            &content,
            "exe6",
            &side,
            &base_rules,
            false,
            Some(Under { rulesets: &rulesets, ruleset: &custom }),
        );
        assert!(
            !problems.iter().any(|p| matches!(p.what, Wrong::Copies { chip, .. } if chip == cannon)),
            "custom ruleset with mb_tier_copies[0]=6 must accept 6 copies of Cannon, got: {problems:?}"
        );
    }
}
