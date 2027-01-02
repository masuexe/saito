use super::*;
use crate::settings::{DojaFolder, DojaLibrary};
use doja_compat::pon::{
    folder::{Chip, Class},
    session::Build,
};

#[derive(Default)]
pub(super) struct Library {
    pub data: DojaLibrary,
    pub query: String,
    pub search_open: bool,
    pub draft: String,
    pub creating: bool,
    pub deleting: Option<usize>,
    pub chips: String,
    pub controls: crate::screens::chip_library::LibraryControls,
    classes: Vec<Class>,
    pub rows: Vec<Vec<Chip>>,
}

impl Library {
    pub fn load(&mut self, shell: &Shell, a: &Resources) {
        let game = a.rules.game();
        self.data = shell
            .settings
            .doja_folders
            .get(game.id())
            .cloned()
            .unwrap_or_default();
        if self.data.folders.is_empty() {
            let old = super::super::saved(shell, game);
            let build = if old.is_empty() {
                a.build.stored()
            } else {
                old.to_vec()
            };
            self.data.folders.push(DojaFolder {
                name: format!("{} 01", game.label()),
                build,
            });
        }
        if self.data.chosen >= self.data.folders.len() {
            self.data.chosen = 0;
        }
        self.classes = [Class::Standard, Class::Mega, Class::Giga]
            .into_iter()
            .filter(|&class| {
                a.catalog.iter().any(|c| {
                    a.rules
                        .catalog()
                        .info(c.id)
                        .is_some_and(|info| info.class() == class)
                })
            })
            .collect();
        self.controls = Default::default();
        self.rows.clear();
    }
    pub fn current(&self) -> &DojaFolder {
        &self.data.folders[self.data.chosen]
    }
    pub fn visible(&self, shell: &Shell) -> Vec<usize> {
        crate::builds::search::filter_build_rows(
            self.data
                .folders
                .iter()
                .map(|item| (item.name.as_str(), "", "", "")),
            &self.query,
            shell.settings.search_fuzzy_multilang,
        )
    }
    fn unique(&self, base: &str) -> String {
        (1..)
            .map(|i| format!("{} {i:02}", base.chars().take(25).collect::<String>()))
            .find(|candidate| {
                self.data
                    .folders
                    .iter()
                    .all(|d| !d.name.eq_ignore_ascii_case(candidate))
            })
            .unwrap()
    }
    pub fn save(&self, shell: &mut Shell, a: &Resources) {
        let game = a.rules.game();
        shell
            .settings
            .doja_folders
            .insert(game.id().into(), self.data.clone());
        let old = match game {
            doja_compat::Game::Pon => &mut shell.settings.pon_build,
            doja_compat::Game::Lon => &mut shell.settings.lon_build,
        };
        old.clone_from(&self.current().build);
        shell.save_settings();
    }
    pub fn filter(&mut self, a: &Resources, shell: &Shell) {
        use crate::builds::search::{Query, SearchOptions};
        let q = Query::with_options(
            &self.chips,
            SearchOptions {
                fuzzy_multilang: shell.settings.search_fuzzy_multilang,
                match_description: shell.settings.search_match_description,
            },
        );
        let info = |c: Chip| a.rules.catalog().info(c.id).expect("validated catalog");
        let mut filtered: Vec<_> = a
            .catalog
            .iter()
            .copied()
            .filter(|&c| {
                let class = info(c).class();
                let group = self
                    .classes
                    .iter()
                    .position(|&item| item == class)
                    .expect("catalog class");
                self.controls.matches(group, self.classes.len())
                    && (q.is_empty()
                        || q.match_item(&a.chip(c), &[], Some(&super::folder::facts(info(c))), &[])
                            .is_some()
                        || c.id.to_string() == self.chips.trim())
            })
            .collect();
        filtered.sort_by(|&left, &right| {
            let (a, b) = (info(left), info(right));
            let order = match self.controls.sort {
                1 => a.name.cmp(&b.name),
                2 => (left.code % 100).cmp(&(right.code % 100)),
                3 => a.memory.cmp(&b.memory),
                4 => a.element.cmp(&b.element),
                5 => a.power.cmp(&b.power),
                _ => left.id.cmp(&right.id),
            };
            if self.controls.descending {
                order.reverse()
            } else {
                order
            }
        });
        self.rows.clear();
        let mut by_id = [None::<usize>; 256];
        for chip in filtered {
            let at = &mut by_id[chip.id as usize];
            if shell.settings.folder_merge_codes
                && let Some(i) = *at
            {
                self.rows[i].push(chip);
            } else {
                *at = Some(self.rows.len());
                self.rows.push(vec![chip]);
            }
        }
        for row in &mut self.rows {
            row.sort_by_key(|c| c.code % 100);
        }
    }

    pub fn summary(&self, a: &Resources, idx: usize) -> String {
        let item = &self.data.folders[idx];
        match Build::decode(&a.rules, &item.build) {
            Some(build) => {
                let e = a.rules.navicust.effects(build.navicust).unwrap();
                format!(
                    "HP {}    ATK {}    ·    {} / 30",
                    e.hp(build.hp),
                    e.attack(build.attack_level),
                    build.folder.slots().len()
                )
            }
            None => "—".into(),
        }
    }
    pub fn sync(&self, shell: &Shell, a: &Resources, v: &PonView) {
        v.set_draft(self.draft.clone().into());
        if v.get_page() == Page::Folder {
            let ui = shell.ui();
            let folder = ui.global::<saito_ui::FolderView>();
            let labels: Vec<_> = self
                .classes
                .iter()
                .map(|class| match class {
                    Class::Standard => (folder.invoke_filter_standard(), 0),
                    Class::Mega => (folder.invoke_filter_mega(), 1),
                    Class::Giga => (folder.invoke_filter_giga(), 2),
                })
                .collect();
            folder.set_search(self.chips.clone().into());
            folder.set_align_filters(self.controls.options(&labels));
            folder.set_has_active_filters(self.controls.active());
            folder.set_sort(self.controls.sort as i32);
            folder.set_descending(self.controls.descending);
            return;
        }
        let visible = self.visible(shell);
        v.set_build_names(model(
            visible
                .iter()
                .map(|&i| self.data.folders[i].name.clone().into())
                .collect(),
        ));
        v.set_build_info(model(
            visible.iter().map(|&i| self.summary(a, i).into()).collect(),
        ));
        v.set_chosen(
            visible
                .iter()
                .position(|&i| i == self.data.chosen)
                .map_or(-1, |i| i as i32),
        );
        v.set_total(self.data.folders.len() as i32);
        v.set_search_open(self.search_open);
        v.set_query(self.query.clone().into());
        v.set_build_name(self.current().name.clone().into());
        let e = a.rules.navicust.effects(a.build.navicust).unwrap();
        v.set_build_stats(
            format!(
                "HP {}     ATK {}     ·     30 / 30",
                e.hp(a.build.hp),
                e.attack(a.build.attack_level)
            )
            .into(),
        );
        v.set_deck(model(
            a.build
                .folder
                .slots()
                .iter()
                .map(|&c| a.chip(c).into())
                .collect(),
        ));
        v.set_regular(a.build.folder.regular().map_or(-1, |i| i as i32));
    }
}

impl Pon {
    pub(super) fn refresh_catalog(&mut self, shell: &mut Shell) {
        self.editor.expanded_row = None;
        self.message = Default::default();
        if let Some(a) = &self.assets {
            self.library.filter(a, shell);
        }
        self.sync(shell);
        shell.nav.list_to_top(&shell.ui(), "lib.rows");
    }

    pub(super) fn restore_build(&mut self, shell: &Shell) {
        let Some(a) = &mut self.assets else { return };
        if let Some(build) = Build::decode(&a.rules, &self.library.current().build) {
            a.build = build;
        } else {
            a.build = a.starter();
            self.message = shell.ui().global::<PonView>().get_reset();
        }
    }
    pub(super) fn select_build(&mut self, shell: &mut Shell, index: usize) {
        if index >= self.library.data.folders.len() || index == self.library.data.chosen {
            return;
        }
        self.message = SharedString::new();
        self.library.data.chosen = index;
        self.restore_build(shell);
        self.library.save(shell, self.assets.as_ref().unwrap());
        self.sync(shell);
    }
    pub(super) fn edit_folder(&mut self, shell: &mut Shell, new: bool) {
        let a = self.assets.as_mut().unwrap();
        let lib = &mut self.library;
        // If the saved bytes no longer decode, keep the original in the list
        // and save the starter as a new entry instead.
        lib.creating = new || Build::decode(&a.rules, &lib.current().build).is_none();
        lib.draft = if lib.creating {
            a.build = a.starter();
            lib.unique(a.rules.game().label())
        } else {
            lib.current().name.clone()
        };
        self.editor = super::folder::Editor::new(&a.build);
        let ui = shell.ui();
        let view = ui.global::<PonView>();
        view.set_portrait(a.portrait.clone());
        view.set_costs(model(
            (0..a.programs.len())
                .map(|i| i32::from(a.rules.navicust.cost(i).unwrap_or(0)))
                .collect(),
        ));
        // Labels follow each title's program table, independent of the language of the imported names.
        let symbols: &[&str] = match a.rules.game() {
            doja_compat::Game::Pon => &[
                "C1", "C2", "M1", "M2", "G1", "SA", "◇", "↑", "U", "BP", "01", "02", "03", "04",
                "05", "↻", "A1", "B1", "A★", "B★", "AB", "E", "S", "50", "100", "200", "300",
                "400", "500",
            ],
            doja_compat::Game::Lon => &[
                "C1", "C2", "M1", "M2", "G1", "SA", "◇", "↑", "≈", "U", "BP", "+", "01", "02",
                "03", "04", "05", "06", "S", "A1", "B1", "A★", "B★", "AB", "T1", "50", "100",
                "200", "300", "400", "500",
            ],
        };
        view.set_symbols(model(symbols.iter().map(|&s| s.into()).collect()));
        view.set_programs(model(
            a.programs
                .iter()
                .map(|(name, _)| name.as_str().into())
                .collect(),
        ));
        view.set_descriptions(model(
            a.programs
                .iter()
                .map(|(_, text)| text.as_str().into())
                .collect(),
        ));
        lib.chips.clear();
        lib.filter(a, shell);
        self.enter(shell, Page::Folder);
    }
    pub(super) fn save_folder(&mut self, shell: &mut Shell) {
        let a = self.assets.as_mut().unwrap();
        let Some(build) = self.editor.build(a) else {
            self.message = shell.ui().global::<PonView>().get_illegal();
            self.sync(shell);
            return;
        };
        let lib = &mut self.library;
        let name = lib.draft.trim();
        if name.is_empty()
            || lib.data.folders.iter().enumerate().any(|(i, item)| {
                (lib.creating || i != lib.data.chosen) && item.name.eq_ignore_ascii_case(name)
            })
        {
            self.message = shell.ui().global::<PonView>().get_bad_name();
            self.sync(shell);
            return;
        }
        a.build = build;
        let item = DojaFolder {
            name: name.into(),
            build: a.build.stored(),
        };
        if lib.creating {
            lib.data.chosen = lib.data.folders.len();
            lib.data.folders.push(item);
        } else {
            lib.data.folders[lib.data.chosen] = item;
        }
        lib.creating = false;
        lib.query.clear();
        lib.search_open = false;
        lib.save(shell, a);
        self.enter(shell, Page::Hub);
        shell.nav.focus("pon.build", lib_index(self));
    }
    pub(super) fn duplicate(&mut self, shell: &mut Shell) {
        let lib = &mut self.library;
        let mut item = lib.current().clone();
        item.name = lib.unique(&item.name);
        lib.data.chosen = lib.data.folders.len();
        lib.data.folders.push(item);
        lib.search_open = false;
        lib.query.clear();
        lib.save(shell, self.assets.as_ref().unwrap());
        self.sync(shell);
        shell.nav.focus("pon.build", lib_index(self));
    }
    pub(super) fn confirm_delete(&mut self, shell: &mut Shell) {
        use crate::shell::{Dialog, button};
        use saito_ui::ButtonKind;
        if self.library.data.folders.len() <= 1 {
            return;
        }
        let ui = shell.ui();
        let v = ui.global::<PonView>();
        let mut del = button(v.get_delete_label().as_str(), ButtonKind::Main);
        del.danger = true;
        self.library.deleting = Some(self.library.data.chosen);
        shell.ask(Dialog {
            tag: "pon.delete",
            title: v.get_delete_label().into(),
            message: format!("{}\n{}", v.get_delete_prompt(), self.library.current().name),
            buttons: vec![del, button(v.get_cancel().as_str(), ButtonKind::Normal)],
            focus: 1,
            cancel: 1,
        });
    }
    pub(super) fn delete_folder(&mut self, shell: &mut Shell, choice: usize) {
        let Some(i) = self.library.deleting.take() else {
            return;
        };
        let lib = &mut self.library;
        if choice != 0 || lib.data.folders.len() < 2 || i >= lib.data.folders.len() {
            return;
        }
        lib.data.folders.remove(i);
        self.opponent = self
            .opponent
            .filter(|&n| n != i)
            .map(|n| if n > i { n - 1 } else { n });
        lib.data.chosen = i.min(lib.data.folders.len() - 1);
        lib.query.clear();
        lib.search_open = false;
        self.restore_build(shell);
        self.library.save(shell, self.assets.as_ref().unwrap());
        self.sync(shell);
        shell.nav.focus("pon.build", lib_index(self));
    }
}
fn lib_index(pon: &Pon) -> i32 {
    pon.library.data.chosen as i32
}

#[test]
fn generated_names_follow_the_same_case_rule_as_save() {
    let mut library = Library::default();
    library.data.folders.push(DojaFolder {
        name: "alpha 01".into(),
        build: vec![],
    });
    assert_eq!(library.unique("Alpha"), "Alpha 02");
}
