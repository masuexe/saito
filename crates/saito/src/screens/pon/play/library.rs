use super::*;
use crate::settings::{DojaFolder, DojaLibrary};
use doja_compat::pon::session::Build;

#[derive(Default)]
pub(super) struct Library {
    pub data: DojaLibrary,
    pub query: String,
    pub search_open: bool,
    pub draft: String,
    pub creating: bool,
    pub deleting: Option<usize>,
    pub chips: String,
    pub filtered: Vec<doja_compat::pon::folder::Chip>,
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
                a.build.encode().to_vec()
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
        self.filtered = a.catalog.clone();
    }
    pub fn current(&self) -> &DojaFolder {
        &self.data.folders[self.data.chosen]
    }
    pub fn visible(&self) -> Vec<usize> {
        let search = self.query.trim().to_lowercase();
        self.data
            .folders
            .iter()
            .enumerate()
            .filter(|(_, item)| item.name.to_lowercase().contains(&search))
            .map(|(i, _)| i)
            .collect()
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
    pub fn filter(&mut self, a: &Resources) {
        let q = self.chips.trim().to_lowercase();
        self.filtered = a
            .catalog
            .iter()
            .copied()
            .filter(|&c| {
                q.is_empty() || a.chip(c).to_lowercase().contains(&q) || c.id.to_string() == q
            })
            .collect();
    }
    pub fn summary(&self, a: &Resources, idx: usize) -> String {
        let item = &self.data.folders[idx];
        match Build::decode(&a.rules, &item.build) {
            Some(build) => format!(
                "HP {}    ATK {}    ·    {} / 30",
                build.hp,
                build.attack_level,
                build.folder.slots().len()
            ),
            None => "—".into(),
        }
    }
    pub fn sync(&self, a: &Resources, v: &PonView) {
        let visible = self.visible();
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
        v.set_draft(self.draft.clone().into());
        v.set_chip_query(self.chips.clone().into());
        v.set_build_stats(
            format!(
                "HP {}     ATK {}     ·     30 / 30",
                a.build.hp, a.build.attack_level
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
        self.slot = 0;
        self.enter(shell, Page::Folder);
    }
    pub(super) fn save_folder(&mut self, shell: &mut Shell) {
        let a = self.assets.as_ref().unwrap();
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
        let item = DojaFolder {
            name: name.into(),
            build: a.build.encode().to_vec(),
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
