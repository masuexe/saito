//! DoJa adapter for the shared FolderTab and its mobile library sheet.
//! Practice can try a complete draft, but only Save persists it.
use super::*;
use crate::{screens::builds::editor, sound::Cue};
use doja_compat::pon::{
    folder::{Chip, Class, Folder, Info, SLOTS},
    navicust::{CAPACITY, Loadout},
    session::Build,
};
use saito_ui::{
    ChipCell, ChipDetail, ChipKind, ChipMark, CodePill, FolderCounts, FolderView, LibraryRow,
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Draft {
    slots: [Option<Chip>; SLOTS],
    regular: Option<usize>,
    hp: u16,
    attack: u8,
    navicust: Loadout,
}

#[derive(Default)]
pub(super) struct Editor {
    pub(super) tab: i32,
    pub(super) slot: usize,
    pub(super) program: usize,
    allocation: Option<usize>,
    draft: Draft,
    undo: Vec<(Draft, usize)>,
    redo: Vec<(Draft, usize)>,
    codes: std::collections::HashMap<u8, u8>,
    expanded_slot: Option<usize>,
    pub(super) expanded_row: Option<usize>,
    folder_sort: usize,
    reverse: bool,
}

pub(super) fn facts(info: &Info) -> String {
    format!(
        "#{:03}    {} MB    ATK {}    EL {:02}",
        info.id, info.memory, info.power, info.element
    )
}

fn kind(info: &Info) -> ChipKind {
    match info.class() {
        Class::Standard => ChipKind::Standard,
        Class::Mega => ChipKind::Mega,
        Class::Giga => ChipKind::Giga,
    }
}

fn meta(a: &Resources, c: Chip) -> &Info {
    a.rules.catalog().lookup(c).expect("validated DoJa chip")
}

fn code(c: Chip) -> SharedString {
    c.letter().expect("catalog code").to_string().into()
}

fn cell(a: &Resources, c: Chip, regular: bool) -> ChipCell {
    let info = meta(a, c);
    ChipCell {
        icon: a.chip_badge(c),
        there: true,
        name: info.name.as_str().into(),
        kind: kind(info),
        mark: if regular {
            ChipMark::Regular
        } else {
            ChipMark::None
        },
        code: code(c),
        megabytes: format!("{} MB", info.memory).into(),
        ..Default::default()
    }
}

impl Editor {
    fn selected_copy(&self) -> Option<usize> {
        let gear = self.draft.navicust;
        self.allocation
            .filter(|&i| gear.programs().nth(i) == Some(self.program))
            .or_else(|| {
                gear.programs()
                    .enumerate()
                    .filter_map(|(i, p)| (p == self.program).then_some(i))
                    .last()
            })
    }

    pub(super) fn new(b: &Build) -> Self {
        Self {
            draft: Draft {
                slots: b.folder.slots().map(Some),
                regular: b.folder.regular(),
                hp: b.hp,
                attack: b.attack_level,
                navicust: b.navicust,
            },
            ..Default::default()
        }
    }
    pub(super) fn build(&self, a: &Resources) -> Option<Build> {
        let mut slots = [Chip { id: 0, code: 0 }; SLOTS];
        for (slot, draft) in slots.iter_mut().zip(self.draft.slots) {
            *slot = draft?;
        }
        let folder = Folder::new(
            a.rules.catalog(),
            slots,
            self.draft.regular,
            a.rules.navicust.effects(self.draft.navicust)?.limits,
        )
        .ok()?;
        let build = Build {
            folder,
            hp: self.draft.hp,
            attack_level: self.draft.attack,
            navicust: self.draft.navicust,
        };
        a.rules.valid(&build).then_some(build)
    }
    fn active(&self, row: &[Chip]) -> usize {
        let Some(first) = row.first() else { return 0 };
        let current = self.draft.slots[self.slot]
            .filter(|c| c.id == first.id)
            .map(|c| c.code);
        let wanted = self.codes.get(&first.id).copied().or(current);
        row.iter().position(|c| Some(c.code) == wanted).unwrap_or(0)
    }
    fn detail(&self, a: &Resources, chip: Option<Chip>) -> ChipDetail {
        let Some(c) = chip else {
            return Default::default();
        };
        let info = meta(a, c);
        let count = self
            .draft
            .slots
            .iter()
            .flatten()
            .filter(|v| v.id == c.id)
            .count();
        let cap = if info.class() == Class::Standard {
            4
        } else {
            1
        };
        ChipDetail {
            art: a.chip_badge(c),
            there: true,
            name: info.name.as_str().into(),
            kind: kind(info),
            code: code(c),
            description: facts(info).into(),
            facts: model(vec![
                format!("{count} / {cap}").into(),
                info.codes
                    .iter()
                    .filter_map(|&code| Chip { id: c.id, code }.letter())
                    .map(|c| c.to_string())
                    .collect::<Vec<_>>()
                    .join("  ")
                    .into(),
            ]),
            ..Default::default()
        }
    }
}

impl Pon {
    pub(super) fn editor_focus(&self) -> (&'static str, usize) {
        match self.editor.tab {
            1 => ("slot", self.editor.slot),
            2 if self.assets.as_ref().is_some_and(|a| !a.programs.is_empty()) => {
                ("pon.program", self.editor.program)
            }
            2 => ("pon.tab", 2),
            _ => ("pon.hp", 0),
        }
    }

    pub(super) fn editor_tab(&mut self, shell: &mut Shell, tab: i32) {
        if !(0..=2).contains(&tab) {
            return;
        }
        self.close_folder_sheet(shell);
        shell.ui().global::<saito_ui::Drag>().invoke_end();
        self.editor.tab = tab;
        self.message = Default::default();
        self.sync(shell);
        let (id, i) = self.editor_focus();
        shell.nav.focus(id, i as i32);
    }

    fn row_chip(&self, i: usize) -> Option<Chip> {
        let row = self.library.rows.get(i)?;
        row.get(self.editor.active(row)).copied()
    }

    fn describe(&self, shell: &Shell, id: &str, i: usize, choice: Option<usize>) {
        let Some(a) = &self.assets else { return };
        let c = match id {
            "lib.rows" => choice
                .and_then(|n| self.library.rows.get(i)?.get(n).copied())
                .or_else(|| self.row_chip(i)),
            "slot" => self.editor.draft.slots.get(i).copied().flatten(),
            _ => self.editor.draft.slots[self.editor.slot],
        };
        shell
            .ui()
            .global::<FolderView>()
            .set_detail(self.editor.detail(a, c));
    }

    pub(super) fn sync_folder(&self, shell: &Shell, a: &Resources, pon: &PonView) {
        let ui = shell.ui();
        let v = ui.global::<FolderView>();
        let ed = &self.editor;
        let d = &ed.draft;
        pon.set_editor_tab(ed.tab);
        pon.set_regular_name(
            d.regular
                .and_then(|i| d.slots[i])
                .map_or_else(|| "—".into(), |c| a.chip(c).into()),
        );
        let effects = a
            .rules
            .navicust
            .effects(d.navicust)
            .expect("valid draft programs");
        let limits = effects.limits;
        pon.set_program(ed.program as i32);
        pon.set_allocation(ed.selected_copy().map_or(-1, |n| n as i32));
        if ed.tab == 2 {
            let mut cells = vec![-1; CAPACITY];
            let mut allocations = vec![-1; CAPACITY];
            let mut offset = 0;
            for (index, id) in d.navicust.programs().enumerate() {
                let end = offset + a.rules.navicust.cost(id).unwrap() as usize;
                cells[offset..end].fill(id as i32);
                allocations[offset..end].fill(index as i32);
                offset = end;
            }
            pon.set_cells(model(cells));
            pon.set_allocations(model(allocations));
            pon.set_skill_stats(
                format!(
                    "HP {}  ATK {}  CHG {}  C {}  M {}  G {}",
                    effects.hp(d.hp),
                    effects.attack(d.attack),
                    effects.charge,
                    effects.hand,
                    limits.mega,
                    limits.giga
                )
                .into(),
            );
        }
        pon.set_used(effects.used.into());
        pon.set_capacity(CAPACITY as i32);
        pon.set_installed(model(
            (0..a.programs.len())
                .map(|i| d.navicust.count(i) as i32)
                .collect(),
        ));
        pon.set_navi_stats(
            format!(
                "HP {}   ATK {}   CHG {}   CUSTOM {}",
                effects.hp(d.hp),
                effects.attack(d.attack),
                effects.charge,
                effects.hand
            )
            .into(),
        );
        pon.set_undo_edit(!ed.undo.is_empty());
        pon.set_redo_edit(!ed.redo.is_empty());
        pon.set_left(format!("HP  {}", d.hp).into());
        pon.set_right(format!("ATK  {}", d.attack).into());
        v.set_has_pa(false);
        v.set_pa_mode(false);
        v.set_has_chip_codes(true);
        v.set_has_align_hints(false);
        v.set_abd_count(0);
        v.set_abd_custom(Default::default());
        v.set_slot(ed.slot as i32);
        v.set_in_library(
            v.get_sheet()
                || shell
                    .nav
                    .focused()
                    .is_some_and(|k| k.id.starts_with("lib.")),
        );
        v.set_slots(model(
            d.slots
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    c.map(|c| cell(a, c, d.regular == Some(i)))
                        .unwrap_or_default()
                })
                .collect(),
        ));
        let mut counts = FolderCounts {
            size: SLOTS as i32,
            regulars: true,
            regular_limit: limits.memory.into(),
            mega_limit: limits.mega.into(),
            giga_limit: limits.giga.into(),
            ..Default::default()
        };
        let mut held = [0; 256];
        for c in d.slots.iter().flatten() {
            counts.chips += 1;
            held[c.id as usize] += 1;
            match meta(a, *c).class() {
                Class::Mega => counts.mega += 1,
                Class::Giga => counts.giga += 1,
                _ => {}
            }
        }
        counts.regular = d
            .regular
            .and_then(|i| d.slots[i])
            .map_or(0, |c| meta(a, c).memory.into());
        v.set_counts(counts);
        v.set_problems(self.message.clone());
        if ed.tab != 1 {
            return;
        }
        v.set_most_codes(self.library.rows.iter().map(Vec::len).max().unwrap_or(1) as i32);
        let rows = self
            .library
            .rows
            .iter()
            .map(|row| {
                let active = ed.active(row);
                let c = row[active];
                let info = meta(a, c);
                let mut slots = d.slots;
                slots[ed.slot] = Some(c);
                let refused =
                    Folder::validate_draft(a.rules.catalog(), &slots, d.regular, limits).is_err();
                let n = held[c.id as usize];
                LibraryRow {
                    icon: a.chip_badge(c),
                    name: info.name.as_str().into(),
                    kind: kind(info),
                    refused,
                    note: if refused {
                        pon.get_illegal()
                    } else if n > 0 {
                        format!("×{n}").into()
                    } else {
                        Default::default()
                    },
                    attack: info.power.to_string().into(),
                    megabytes: format!("{} MB", info.memory).into(),
                    code: code(c),
                    codes: if !shell.settings.folder_merge_codes {
                        Default::default()
                    } else {
                        model(
                            row.iter()
                                .map(|&chip| CodePill {
                                    text: code(chip),
                                    star: chip.code == 100,
                                    subordinate: false,
                                })
                                .collect(),
                        )
                    },
                    active_code: active as i32,
                    ..Default::default()
                }
            })
            .collect();
        v.set_rows(model(rows));
        v.set_slot_expanded(ed.expanded_slot.map_or(-1, |i| i as i32));
        v.set_slot_detail(ed.detail(a, ed.expanded_slot.and_then(|i| d.slots[i])));
        v.set_lib_expanded(ed.expanded_row.map_or(-1, |i| i as i32));
        v.set_lib_detail(ed.detail(a, ed.expanded_row.and_then(|i| self.row_chip(i))));
        let mut detail = ed.detail(a, d.slots[ed.slot]);
        detail.problem = self.message.clone();
        v.set_detail(detail);
    }

    pub(super) fn close_folder_sheet(&self, shell: &mut Shell) {
        let ui = shell.ui();
        let view = ui.global::<FolderView>();
        if view.get_sheet() {
            view.set_sheet(false);
            shell.nav.close("lib.");
        }
        view.set_in_library(false);
    }

    fn leave_library(&mut self, shell: &mut Shell) {
        self.close_folder_sheet(shell);
        self.editor.expanded_row = None;
        shell.nav.focus("slot", self.editor.slot as i32);
        self.sync(shell);
    }

    pub(super) fn folder_back(&mut self, shell: &mut Shell) -> bool {
        if self.editor.tab == 1
            && (shell.ui().global::<FolderView>().get_sheet()
                || shell
                    .nav
                    .requested_focus()
                    .is_some_and(|k| k.id.starts_with("lib.")))
        {
            self.leave_library(shell);
            true
        } else {
            false
        }
    }

    fn open_library(&mut self, shell: &mut Shell, search: bool) {
        let ui = shell.ui();
        let v = ui.global::<FolderView>();
        let pos = self.editor.draft.slots[self.editor.slot]
            .and_then(|c| self.library.rows.iter().position(|r| r.contains(&c)))
            .unwrap_or(0);
        let key = if search || self.library.rows.is_empty() {
            crate::nav::Key::new("lib.search", 0)
        } else {
            crate::nav::Key::new("lib.rows", pos as i32)
        };
        if shell.scale.phone && !v.get_sheet() {
            v.set_sheet(true);
            shell.nav.open("lib.", key);
        } else {
            shell.nav.focus(&key.id, key.index);
        }
        v.set_in_library(true);
        self.sync(shell);
        if search {
            shell.nav.focus_editing(&ui, "lib.search", 0);
        }
    }

    fn change(&mut self, shell: &mut Shell, next: Draft, slot: usize) -> bool {
        let a = self.assets.as_ref().unwrap();
        let Some(effects) = a.rules.navicust.effects(next.navicust) else {
            return false;
        };
        if Folder::validate_draft(a.rules.catalog(), &next.slots, next.regular, effects.limits)
            .is_err()
        {
            shell.sound.play(Cue::Refused);
            self.message = shell.ui().global::<PonView>().get_illegal();
            self.sync(shell);
            return false;
        }
        let ed = &mut self.editor;
        if ed.draft != next {
            ed.undo.push((ed.draft, ed.slot));
            ed.redo.clear();
            ed.draft = next;
        }
        ed.slot = slot;
        ed.expanded_slot = None;
        self.message = Default::default();
        shell.sound.play(Cue::Pick);
        self.sync(shell);
        true
    }

    fn replace_chip(&mut self, shell: &mut Shell, row: usize, slot: usize) {
        let Some(c) = self.row_chip(row) else { return };
        let mut d = self.editor.draft;
        d.slots[slot] = Some(c);
        let ui = shell.ui();
        let v = ui.global::<FolderView>();
        if self.change(shell, d, slot) {
            v.set_landed(slot as i32);
            v.set_landed_seq(v.get_landed_seq().wrapping_add(1));
            self.leave_library(shell);
        } else {
            v.set_refused(row as i32);
            v.set_refused_seq(v.get_refused_seq().wrapping_add(1));
        }
    }

    pub(super) fn clear_folder(&mut self, shell: &mut Shell) {
        let mut d = self.editor.draft;
        d.slots.fill(None);
        d.regular = None;
        self.change(shell, d, 0);
        self.leave_library(shell);
    }

    fn remove_chip(&mut self, shell: &mut Shell, i: usize) {
        let mut d = self.editor.draft;
        d.slots[i] = None;
        if d.regular == Some(i) {
            d.regular = None;
        }
        self.change(shell, d, i);
        self.leave_library(shell);
    }

    fn history(&mut self, shell: &mut Shell, redo: bool) {
        let e = &mut self.editor;
        let (from, to) = if redo {
            (&mut e.redo, &mut e.undo)
        } else {
            (&mut e.undo, &mut e.redo)
        };
        let Some((draft, slot)) = from.pop() else {
            return;
        };
        to.push((e.draft, e.slot));
        e.draft = draft;
        e.allocation = None;
        e.slot = slot;
        e.expanded_slot = None;
        self.message = Default::default();
        if self.editor.tab == 1 {
            self.leave_library(shell);
        } else {
            self.sync(shell);
        }
    }

    fn sort_slots(&mut self, shell: &mut Shell, choice: usize) {
        let ed = &mut self.editor;
        match choice {
            0..=6 => ed.folder_sort = choice,
            7 | 8 => ed.reverse = choice == 8,
            _ => return,
        }
        let a = self.assets.as_ref().unwrap();
        let mut d = ed.draft;
        let mut order: Vec<_> = d
            .slots
            .iter()
            .enumerate()
            .filter_map(|(i, c)| c.map(|c| (i, c)))
            .collect();
        let mut counts = [0; 256];
        for (_, c) in &order {
            counts[c.id as usize] += 1;
        }
        order.sort_by(|(_, x), (_, y)| {
            let (l, r) = (meta(a, *x), meta(a, *y));
            let cmp = match ed.folder_sort {
                1 => (x.code % 100).cmp(&(y.code % 100)),
                2 => l.name.cmp(&r.name),
                3 => l.power.cmp(&r.power),
                4 => l.element.cmp(&r.element),
                5 => l.memory.cmp(&r.memory),
                6 => counts[x.id as usize].cmp(&counts[y.id as usize]),
                _ => x.id.cmp(&y.id),
            };
            if ed.reverse { cmp.reverse() } else { cmp }
        });
        d.regular = d
            .regular
            .and_then(|r| order.iter().position(|(old, _)| *old == r));
        let slot = order
            .iter()
            .position(|(old, _)| *old == ed.slot)
            .unwrap_or(0);
        d.slots = std::array::from_fn(|i| order.get(i).map(|(_, c)| *c));
        self.change(shell, d, slot);
        shell.nav.focus("slot", slot as i32);
    }

    pub(super) fn folder_activate(&mut self, shell: &mut Shell, id: &str, index: i32) {
        let ui = shell.ui();
        let v = ui.global::<FolderView>();
        let i = index as usize;
        let slot = self.editor.slot;
        let mut d = self.editor.draft;
        self.message = SharedString::new();
        match id {
            "pon.tab" => self.editor_tab(shell, index),
            "pon.open-folder" => self.editor_tab(shell, 1),
            "pon.overview.slot" if i < SLOTS => {
                self.editor.slot = i;
                self.editor_tab(shell, 1);
            }
            "pon.try" => self.start(shell),
            "pon.program" => self.folder_focus(shell, id, i),
            "pon.equip" | "pon.unequip" if self.editor.tab == 2 => {
                let program = self.editor.program;
                let Some(a) = self.assets.as_ref().filter(|a| program < a.programs.len()) else {
                    return;
                };
                let next = if id == "pon.equip" {
                    a.rules.navicust.equip(d.navicust, program)
                } else {
                    self.editor
                        .selected_copy()
                        .and_then(|n| d.navicust.remove_at(n))
                };
                if let Some(next) = next {
                    self.editor.allocation = None;
                    d.navicust = next;
                    self.change(shell, d, slot);
                } else {
                    shell.sound.play(Cue::Refused);
                }
            }
            "pon.save" => self.save_folder(shell),
            "pon.hp" => {
                d.hp = (d.hp % 1000 + 100).min(1000);
                self.change(shell, d, slot);
            }
            "pon.attack" => {
                d.attack = d.attack % 5 + 1;
                self.change(shell, d, slot);
            }
            "pon.undo-edit" => self.history(shell, false),
            "pon.redo-edit" => self.history(shell, true),
            _ if self.editor.tab != 1 => return,
            "pon.reg" | "lib.regular" => {
                if d.slots[slot].is_none() {
                    return shell.sound.play(Cue::Refused);
                }
                d.regular = (d.regular != Some(slot)).then_some(slot);
                self.change(shell, d, slot);
            }
            "lib.remove" => self.remove_chip(shell, slot),
            "lib.close" => self.leave_library(shell),
            "slot" if i < SLOTS => {
                self.editor.slot = i;
                self.open_library(shell, false);
            }
            "lib.rows" => self.replace_chip(shell, i, slot),
            "clear" => editor::ask_clear(
                shell,
                v.get_clear_question(),
                d.slots.iter().all(Option::is_none),
            ),
            "folder.sort" => {
                let mut rows: Vec<_> = v
                    .get_folder_sorts()
                    .iter()
                    .enumerate()
                    .map(|(j, s)| {
                        (
                            s.to_string(),
                            saito_ui::PickMark {
                                check: j == self.editor.folder_sort,
                                ..Default::default()
                            },
                        )
                    })
                    .collect();
                for (j, s) in v.get_folder_directions().iter().enumerate() {
                    rows.push((
                        s.to_string(),
                        saito_ui::PickMark {
                            check: (j == 1) == self.editor.reverse,
                            line: j == 0,
                            ..Default::default()
                        },
                    ));
                }
                shell.pick_marked(id, 0, &crate::nav::Key::new(id, 0), rows);
            }
            "slot.detail" if i < SLOTS => {
                self.editor.expanded_slot = (self.editor.expanded_slot != Some(i)).then_some(i);
                self.sync(shell);
            }
            "lib.detail" if i < self.library.rows.len() => {
                self.editor.expanded_row = (self.editor.expanded_row != Some(i)).then_some(i);
                self.sync(shell);
            }
            "lib.filter" | "lib.filter-clear" | "lib.sort" | "lib.direction" => {
                self.library.controls.activate(
                    shell,
                    id,
                    index,
                    v.get_sorts(),
                    v.get_align_filters().row_count() as i32,
                );
                if id != "lib.sort" {
                    self.refresh_catalog(shell);
                }
            }
            "lib.merge-codes" | "lib.search-fuzzy" | "lib.search-desc" => {
                match id {
                    "lib.merge-codes" => {
                        shell.set_folder_merge_codes(!shell.settings.folder_merge_codes)
                    }
                    "lib.search-fuzzy" => {
                        shell.set_search_fuzzy_multilang(!shell.settings.search_fuzzy_multilang)
                    }
                    _ => {
                        shell.set_search_match_description(!shell.settings.search_match_description)
                    }
                }
                self.refresh_catalog(shell);
            }
            _ => {}
        }
    }

    fn drag_chip(&mut self, shell: &mut Shell, drop: bool, from: usize, at: i32) {
        let ui = shell.ui();
        let source = ui.global::<saito_ui::Drag>().get_list();
        let library = source == "lib.rows";
        let to = editor::list_row(shell, "slot", editor::pointer_at(at), SLOTS);
        let remove = !library && editor::over_library(shell, at);
        if !drop {
            if library {
                if let (Some(a), Some(c)) = (&self.assets, self.row_chip(from)) {
                    ui.global::<FolderView>().set_ghost(cell(a, c, false));
                }
                editor::show_landing(shell, "slot", to, true);
            } else if remove {
                editor::show_remove(shell)
            } else {
                editor::show_drop(shell, to, false)
            }
            return;
        }
        editor::show_drop(shell, None, false);
        if remove && from < SLOTS {
            return self.remove_chip(shell, from);
        }
        let Some(to) = to else { return };
        if library {
            return self.replace_chip(shell, from, to);
        }
        if from >= SLOTS || from == to {
            return;
        }
        let mut d = self.editor.draft;
        if from < to {
            d.slots[from..=to].rotate_left(1)
        } else {
            d.slots[to..=from].rotate_right(1)
        }
        d.regular = d.regular.map(|i| crate::builds::edit::moved(i, from, to));
        self.change(shell, d, to);
        shell.nav.focus("slot", to as i32);
    }

    fn drag_program(&mut self, shell: &mut Shell, drop: bool, index: i32, at: i32) {
        let ui = shell.ui();
        let drag = ui.global::<saito_ui::Drag>();
        let source = drag.get_list();
        let target = match source.as_str() {
            "pon.program" => "pon.rack",
            "pon.cell" => "pon.inventory",
            _ => return,
        };
        let (x, y) = editor::pointer_at(at);
        let over = shell
            .nav
            .registry()
            .borrow()
            .rect(&crate::nav::Key::new(target, 0))
            .is_some_and(|r| x >= r.x && x < r.right() && y >= r.y && y < r.bottom());
        if !drop {
            drag.set_to(if over { 0 } else { -1 });
        } else if over {
            // Dropping into the rack always adds a copy, even when one is already installed.
            self.folder_choose(shell, &source, index, 2);
        }
    }

    pub(super) fn folder_choose(&mut self, shell: &mut Shell, id: &str, index: i32, choice: i32) {
        let i = index as usize;
        let n = choice as usize;
        match id {
            "pon.cell" | "pon.program" if self.editor.tab == 2 && n <= 2 => {
                let ui = shell.ui();
                let view = ui.global::<PonView>();
                let (program, allocation) = if id == "pon.cell" {
                    let Some(copy) = view
                        .get_allocations()
                        .row_data(i)
                        .and_then(|v| usize::try_from(v).ok())
                    else {
                        return;
                    };
                    let Some(skill) = self.editor.draft.navicust.programs().nth(copy) else {
                        return;
                    };
                    (skill, Some(copy))
                } else {
                    (i, None)
                };
                if !self
                    .assets
                    .as_ref()
                    .is_some_and(|a| program < a.programs.len())
                {
                    return;
                }
                self.editor.program = program;
                self.editor.allocation = allocation;
                view.set_program(program as i32);
                view.set_allocation(self.editor.selected_copy().map_or(-1, |v| v as i32));
                if choice != 0 {
                    let action = if id == "pon.cell"
                        || (choice == 1 && self.editor.draft.navicust.count(program) > 0)
                    {
                        "pon.unequip"
                    } else {
                        "pon.equip"
                    };
                    self.folder_activate(shell, action, 0);
                }
            }
            "lib.sort" if n < shell.ui().global::<FolderView>().get_sorts().row_count() => {
                self.library.controls.sort = n;
                self.refresh_catalog(shell);
            }
            "remove" if self.editor.tab == 1 && i < SLOTS => self.remove_chip(shell, i),
            "folder.sort" => self.sort_slots(shell, n),
            "code-select" => {
                if let Some(&chip) = self.library.rows.get(i).and_then(|row| row.get(n)) {
                    self.editor.codes.insert(chip.id, chip.code);
                    self.sync(shell);
                    self.describe(shell, "lib.rows", i, None);
                }
            }
            "code-hover" => self.describe(shell, "lib.rows", i, Some(n)),
            "drag-over" | "drag-drop" if self.editor.tab == 2 && index >= 0 => {
                self.drag_program(shell, id == "drag-drop", index, choice)
            }
            "drag-over" | "drag-drop" if self.editor.tab == 1 && index >= 0 => {
                self.drag_chip(shell, id == "drag-drop", i, choice)
            }
            _ => {}
        }
    }

    pub(super) fn folder_focus(&mut self, shell: &Shell, id: &str, i: usize) {
        if id == "pon.program" && self.assets.as_ref().is_some_and(|a| i < a.programs.len()) {
            self.editor.program = i;
            self.editor.allocation = None;
            let ui = shell.ui();
            let view = ui.global::<PonView>();
            view.set_program(i as i32);
            view.set_allocation(self.editor.selected_copy().map_or(-1, |n| n as i32));
        }
        if self.editor.tab != 1 {
            return;
        }
        if id == "slot" && i < SLOTS && self.editor.slot != i {
            self.editor.slot = i;
            self.sync(shell);
        }
        shell
            .ui()
            .global::<FolderView>()
            .set_in_library(id.starts_with("lib."));
        self.describe(shell, id, i, None);
    }

    pub(super) fn folder_hover(&self, shell: &Shell, id: &str, i: usize, on: bool) {
        if on {
            self.describe(shell, id, i, None)
        } else if let Some(key) = shell.nav.focused() {
            self.describe(shell, &key.id, key.index as usize, None)
        }
    }

    pub(super) fn folder_route(&mut self, shell: &mut Shell, action: Action) -> bool {
        let Some(key) = shell.nav.focused() else {
            return false;
        };
        if key.id != "lib.rows" {
            return false;
        }
        let i = key.index;
        let Some(row) = self.library.rows.get(i as usize) else {
            return false;
        };
        let pos = self.editor.active(row);
        let next = match action {
            Action::Left if pos > 0 => pos - 1,
            Action::Right if pos + 1 < row.len() => pos + 1,
            _ => return false,
        };
        self.folder_choose(shell, "code-select", i, next as i32);
        true
    }

    pub(super) fn folder_shortcut(&mut self, shell: &mut Shell, key: &KeyPress) -> bool {
        match key.code {
            KeyCode::KeyF => {
                if self.editor.tab != 1 {
                    self.editor_tab(shell, 1);
                }
                self.open_library(shell, true)
            }
            KeyCode::KeyZ => self.history(shell, key.shift),
            KeyCode::KeyY => self.history(shell, true),
            KeyCode::KeyS => self.save_folder(shell),
            _ => return false,
        }
        true
    }
}
