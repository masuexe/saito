//! State for LibraryHead and AlignFilterBar. Games supply their own chip metadata.
use crate::shell::Shell;
use saito_ui::{AlignFilterOption, ChipAlign};
use slint::{Model, ModelRc, SharedString, VecModel};

#[derive(Default)]
pub(super) struct LibraryControls {
    pub sort: usize,
    pub descending: bool,
    selected: std::collections::BTreeSet<usize>,
}

impl LibraryControls {
    pub fn active(&self) -> bool {
        !self.selected.is_empty()
    }

    pub fn selected(&self, index: usize) -> bool {
        self.selected.contains(&index)
    }

    // Choices within a group are alternatives. Independent constraints (GP's
    // capacity check) still apply when the player selects no group members.
    pub fn matches(&self, index: usize, groups: usize) -> bool {
        self.selected.range(..groups).next().is_none() || (index < groups && self.selected(index))
    }

    pub fn options(&self, labels: &[(SharedString, i32)]) -> ModelRc<AlignFilterOption> {
        let rows: Vec<_> = labels
            .iter()
            .enumerate()
            .map(|(i, (label, tone))| AlignFilterOption {
                label: label.clone(),
                align: ChipAlign::None,
                tone: *tone,
                active: self.selected(i),
            })
            .collect();
        ModelRc::new(VecModel::from(rows))
    }

    pub fn activate(
        &mut self,
        shell: &mut Shell,
        id: &str,
        index: i32,
        sorts: ModelRc<SharedString>,
        filters: i32,
    ) {
        match id {
            "lib.sort" => shell.pick(
                id,
                0,
                sorts.iter().map(|s| s.to_string()).collect(),
                self.sort,
            ),
            "lib.direction" => self.descending = !self.descending,
            "lib.filter" if (0..filters).contains(&index) => {
                let i = index as usize;
                if !self.selected.remove(&i) {
                    self.selected.insert(i);
                }
            }
            "lib.filter-clear" => {
                self.selected.clear();
                shell.nav.focus("lib.filter", 0);
            }
            _ => {}
        }
    }

    pub fn step(&mut self, by: i32, sorts: ModelRc<SharedString>) {
        self.sort = (self.sort as i32 + by).rem_euclid(sorts.row_count() as i32) as usize;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiple_groups_and_fit_are_independent() {
        let mut state = LibraryControls::default();
        assert!((0..5).all(|i| state.matches(i, 5)));
        state.selected.insert(5);
        assert!((0..5).all(|i| state.matches(i, 5)));
        state.selected.extend([1, 2]);
        assert_eq!(
            (0..5).filter(|&i| state.matches(i, 5)).collect::<Vec<_>>(),
            [1, 2]
        );
        assert!(state.selected(5));
    }
}
