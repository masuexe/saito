//! Local build selection, filtering, lobby validation and previews.
use super::{Play, Session, list, remembered, remembered_build, shelved};
use crate::builds::{self, overview, shelf, words};
use crate::errors::UserError;
use crate::games::Names;
use crate::shell::Shell;
use saito_match::Side;
use saito_ui::{BuildSheet, PlayBuild, PlayView};
use slint::{ComponentHandle, ModelRc, VecModel};

impl Play {
    /// Read the selected game's builds ([`shelved`]): the one chosen before chosen again (preferring its exact file
    /// path so duplicate names across subfolders stay distinct), else the one remembered (the one chosen before,
    /// renamed in the editor: [`follow_rename`]).
    pub(super) fn read_builds(&mut self, shell: &Shell, game: &str) {
        let before_path = self.build().map(|b| b.listed.path.clone()).filter(|p| !p.as_os_str().is_empty());
        let before = self.build().map(|b| b.name().to_string());
        let Some(kit) = builds::kit(shell) else {
            self.builds = Vec::new();
            return;
        };
        self.builds = shelved(shell, &kit);
        self.builds_of = Some(game.to_string());
        self.builds_lang = Some(shell.i18n.code);
        self.chosen = before_path
            .and_then(|path| self.builds.iter().position(|b| b.listed.path == path))
            .or_else(|| [before, remembered(shell, game)].into_iter().flatten().find_map(|name| self.builds.iter().position(|b| b.name() == name)))
            .unwrap_or(0);
    }

    /// The builds checked again under `under` (a lobby's ruleset: the host's) and `abd_mode`, and the rows shown
    /// with them. Their files aren't read again.
    pub(super) fn check_builds_for(&mut self, shell: &Shell, under: Option<shelf::Under>, abd_mode: saito_match::AbdMode) {
        let Some(kit) = builds::kit(shell) else { return };
        let ui = shell.ui();
        let graphics = kit.ready.graphics(shell.i18n.code);
        let names = Names::of(kit.content(), &graphics);
        let words = words::Words { ui: &ui, kit: &kit, names: &names, i18n: &shell.i18n };
        for build in &mut self.builds {
            build.check_under_abd(&words, under, abd_mode);
        }
        self.sync_build_list(shell);
        if self.changing {
            self.sync_change_list(shell);
        }
    }

    /// The visible row index of `self.chosen` inside `self.visible_builds`, if not filtered out.
    pub(super) fn visible_chosen(&self) -> Option<usize> {
        self.visible_builds.iter().position(|&idx| idx == self.chosen)
    }

    /// The visible row index of `self.chosen` inside `self.change_visible`, if not filtered out.
    pub(super) fn change_visible_chosen(&self) -> Option<usize> {
        self.change_visible.iter().position(|&idx| idx == self.chosen)
    }

    /// Recompute `self.visible_builds` from `self.build_search` and push the filtered list to `PlayView`.
    pub(super) fn sync_build_list(&mut self, shell: &Shell) {
        self.visible_builds = list::filter_build_indices(&self.builds, &self.build_search, shell.settings.search_fuzzy_multilang);
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_builds(ModelRc::new(VecModel::from(
            self.visible_builds.iter().map(|&i| self.builds[i].row.clone()).collect::<Vec<_>>(),
        )));
        view.set_total_builds(self.builds.len() as i32);
        view.set_chosen(self.visible_chosen().map_or(-1, |i| i as i32));
        view.set_has_chosen(self.build().is_some());
        view.set_search_open(self.build_search_open);
        view.set_search(self.build_search.as_str().into());
        view.set_build(self.build().map(|b| b.row.clone()).unwrap_or_default());
    }

    /// Recompute `self.change_visible` from `self.change_search` and push the filtered lobby list to `PlayView`.
    pub(super) fn sync_change_list(&mut self, shell: &Shell) {
        self.change_visible = list::filter_build_indices(&self.builds, &self.change_search, shell.settings.search_fuzzy_multilang);
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_change_builds(ModelRc::new(VecModel::from(
            self.change_visible.iter().map(|&i| self.builds[i].row.clone()).collect::<Vec<_>>(),
        )));
        view.set_change_chosen(self.change_visible_chosen().map_or(-1, |i| i as i32));
        view.set_change_search(self.change_search.as_str().into());
    }

    /// Expand the Plan C build list search field and enter edit mode once it is enabled and laid out.
    pub(super) fn open_build_search(&mut self, shell: &mut Shell) {
        if self.builds.is_empty() || shell.scale.phone {
            return;
        }
        self.build_search_open = true;
        self.sync_build_list(shell);
        let ui = shell.ui();
        shell.nav.focus_editing(&ui, "search", 0);
    }

    /// Clear the build search query and collapse the search bar back into the compact Search button.
    pub(super) fn close_build_search(&mut self, shell: &mut Shell) {
        if !self.build_search_open && self.build_search.is_empty() {
            return;
        }
        self.build_search_open = false;
        self.build_search.clear();
        self.sync_build_list(shell);
        if let Some(row) = self.visible_chosen() {
            shell.nav.focus("builds", row as i32);
        } else if !self.visible_builds.is_empty() {
            shell.nav.focus("builds", 0);
        } else {
            shell.nav.focus("new", 0);
        }
    }

    /// Clear the active search text while keeping the search bar open and ready for a new query.
    pub(super) fn clear_build_search(&mut self, shell: &mut Shell) {
        self.build_search.clear();
        self.sync_build_list(shell);
        let ui = shell.ui();
        shell.nav.list_to_top(&ui, "builds");
        if self.build_search_open {
            shell.nav.focus_editing(&ui, "search", 0);
        }
    }

    /// The chosen build's overview, beside the list (made again only when the build or the language shown
    /// changed: the builds are read each time the screen is shown), and whether it reads as one.
    pub(super) fn show_sheet(&mut self, shell: &Shell) {
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_readable(self.build().is_some_and(|b| b.build.is_some()));
        let key = self.build().map(|b| (b.name().to_string(), b.side().cloned(), shell.i18n.code));
        if key == self.sheet_of {
            return;
        }
        self.sheet_of = key;
        let (sheet, shift) = match (builds::kit(shell), self.build().and_then(|b| Some((b.name(), b.side()?)))) {
            (Some(kit), Some((name, side))) => {
                let shift = saito_match::capabilities::for_game(&kit.game).landscape_sprite_shift
                    .filter(|(style, _)| kit.builds.preset_of(kit.content(), side, "style_type").is_some_and(|p| p.id == *style))
                    .map_or(0, |(_, shift)| shift);
                (overview::sheet(shell, &kit, "", name, side), shift)
            }
            _ => (BuildSheet::default(), 0),
        };
        view.set_sprite_shift(shift);
        view.set_sheet(sheet);
    }

    /// This player's card in the lobby: the build they bring, as the match plays it (while the host waits for the
    /// other player, the chosen build). In EXE6 Random Battle, shows the Rank's fixed MegaMan performance summary.
    pub(super) fn show_card(&mut self, shell: &Shell) {
        if let Some(rank) = self.live.random_battle
            && let Some((_, ready)) = shell.ready()
        {
            let content = ready.content();
            let graphics = ready.graphics(shell.i18n.code);
            let names = Names::of(content, &graphics);
            let ability_keys: &[&str] = match rank {
                saito_match::RandomRank::Rank1 => &["suprarmr", "undersht"],
                saito_match::RandomRank::Rank2 => &["suprarmr", "airshoes"],
                saito_match::RandomRank::Rank3 => &["chpshufl", "shield"],
            };
            let abilities: Vec<String> = ability_keys
                .iter()
                .filter_map(|key| saito_match::ids::entry(content, content.game(), "navicust", key))
                .map(|entry| names.entry(entry))
                .collect();
            let b = rank.buster_level();
            let summary = format!(
                "HP {} · {b}/{b}/{b} · Cust {} · {}",
                rank.hp(),
                rank.custom_level(),
                shell.i18n.list(&abilities),
            );
            let card = PlayBuild {
                name: format!("Random Battle · Rank {}", rank.as_u8()).into(),
                navi: summary.into(),
            };
            shell.ui().global::<PlayView>().set_card(card);
            return;
        }
        let side = self.session.as_mut().and_then(Session::lobby).map(|lobby| lobby.side().clone()).or_else(|| self.side(shell, false).ok());
        let (Some(side), Some((_, ready)), Some(build)) = (side, shell.ready(), self.build()) else { return };
        let graphics = ready.graphics(shell.i18n.code);
        let names = Names::of(ready.content(), &graphics);
        let card = PlayBuild { name: build.name().into(), navi: names.navi(side.navi(ready.content())).into() };
        shell.ui().global::<PlayView>().set_card(card);
    }

    /// Choose a build: the one a link brings, and the one the overview shows and its buttons act on.
    pub(super) fn choose_build(&mut self, shell: &mut Shell, index: usize) {
        if index >= self.builds.len() || index == self.chosen {
            return;
        }
        self.chosen = index;
        self.remember_chosen(shell);
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_chosen(self.visible_chosen().map_or(-1, |i| i as i32));
        view.set_has_chosen(true);
        if self.changing {
            view.set_change_chosen(self.change_visible_chosen().map_or(-1, |i| i as i32));
        }
        view.set_build(self.builds[index].row.clone());
        view.set_chosen_external(self.builds[index].is_external());
        self.show_sheet(shell);
        // (What was wrong with the build before is no more.)
        if matches!(self.problem, Some(UserError::BuildUnusable { .. })) {
            self.problem = None;
            view.set_message(self.notice.as_str().into());
            view.set_message_quiet(true);
        }
    }

    /// The chosen build is remembered for its game: the one chosen when Play is next shown.
    pub(super) fn remember_chosen(&self, shell: &mut Shell) {
        if let (Some(game), Some(build)) = (&self.builds_of, self.build()) {
            shell.settings.remembered.insert(remembered_build(game), build.name().to_string());
            shell.save_settings();
        }
    }

    /// The chosen build's side, if it can be played; else the space beside the control says it can't (or that
    /// there is no build), and nothing is made. It is played under the ruleset the list checked it under (the one
    /// it is made for, what a lobby they host starts on); `joining` another player's lobby, by the game's rules
    /// alone, as that lobby's ruleset is the host's and the lobby checks the build under it.
    pub(super) fn side(&self, shell: &Shell, joining: bool) -> Result<Side, UserError> {
        match self.build() {
            None => Err(UserError::NoBuild),
            Some(build) if build.usable() || (joining && build.playable()) => Ok(build.side().cloned().expect("a usable build has its side")),
            // (What is wrong, in the player's words: the editor's for each kind. The game's rules' problems come
            // before the ruleset's.)
            Some(build) => {
                let reason = builds::kit(shell).and_then(|kit| words::summary(shell, &kit, &build.problems));
                Err(UserError::BuildUnusable { reason: reason.filter(|r| !r.is_empty()) })
            }
        }
    }
}
