//! Reuse the local replay list. DoJa tapes contain inputs and builds, but
//! no player names or final scores. Decode only the highlighted recording.
use super::*;
use crate::{
    screens::replays::{clock, played},
    shell::{Dialog, button},
};
use saito_ui::{ButtonKind, ReplayRow, ReplaysView};

#[derive(Default)]
pub(super) struct List {
    pub rows: Vec<PathBuf>,
    pub chosen: usize,
    pub query: String,
    pub sheet: bool,
    deleting: Option<PathBuf>,
}

impl Pon {
    pub(super) fn load_recordings(&mut self, shell: &mut Shell) {
        let Some(a) = self.assets.as_ref() else {
            return;
        };
        let ui = shell.ui();
        let view = ui.global::<ReplaysView>();
        view.set_watching(false);
        view.set_listed(true);
        view.set_tab(0);
        view.set_kinds(false);
        view.set_queued(false);
        view.set_up_next_open(false);
        view.set_builds_open(false);
        view.set_builds_shown(false);
        view.set_inputs(false);
        view.set_inset_on(false);
        view.set_notice("".into());
        view.set_detail(false);
        let list = &mut self.recordings;
        view.set_search(list.query.clone().into());
        let game = a.rules.game();
        let paths = replay::list(&crate::paths::replays(), game);
        view.set_count(paths.len() as i32);
        let q = list.query.trim().to_lowercase();
        let selected = list.rows.get(list.chosen).cloned();
        list.rows = paths
            .into_iter()
            .filter(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().to_lowercase().contains(&q))
            })
            .collect();
        let rows = list
            .rows
            .iter()
            .map(|path| {
                let when = path
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs());
                let at = played(&view, when);
                ReplayRow {
                    day: at.day.into(),
                    time: at.time.into(),
                    opponent: path
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .as_ref()
                        .into(),
                    ..Default::default()
                }
            })
            .collect();
        view.set_rows(model(rows));
        list.chosen = list
            .rows
            .iter()
            .position(|p| Some(p) == selected.as_ref())
            .unwrap_or(0);
        view.set_chosen(-1);
        view.set_selected(false);
        view.set_still(false);
        view.set_playable(false);
        self.select_recording(shell, self.recordings.chosen as i32);
    }
    pub(super) fn select_recording(&mut self, shell: &Shell, index: i32) {
        let Some(path) = self.recordings.rows.get(index as usize) else {
            return;
        };
        let Some(a) = self.assets.as_ref() else {
            return;
        };
        let ui = shell.ui();
        let v = ui.global::<ReplaysView>();
        if v.get_chosen() == index {
            return;
        }
        self.recordings.chosen = index as usize;
        v.set_chosen(index);
        v.set_selected(true);
        v.set_notice("".into());
        v.set_played(
            path.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .as_ref()
                .into(),
        );
        v.set_left_name("1P".into());
        v.set_right_name("2P".into());
        v.set_result("".into());
        v.set_result_tone(0);
        if let Some(mut pb) = Playback::read(&a.rules, path) {
            v.set_length(clock(FRAME * pb.rows.len() as u32, false).into());
            let [l, r] = pb.game.duel().hp();
            v.set_settings(format!("{}    ·    HP  {l} / {r}", a.rules.game().label()).into());
            v.set_reason("".into());
            pb.seek(16);
            // A Trance cut-in can cover the field with a full-screen flash.
            // Use the initial formation instead of freezing that transition.
            if pb.game.duel().forms().iter().any(|form| form.frame != 0) {
                pb.seek(0);
            }
            v.set_doja_still(a.scene(Some(&pb.game), pb.cursor));
            v.set_still(true);
            v.set_playable(true);
        } else {
            v.set_still(false);
            v.set_playable(false);
            v.set_reason(ui.global::<PonView>().get_bad_replay());
            v.set_length("".into());
            v.set_settings("".into());
        }
    }
    pub(super) fn close_sheet(&mut self, shell: &mut Shell) {
        if self.recordings.sheet {
            self.recordings.sheet = false;
            shell.ui().global::<ReplaysView>().set_detail(false);
            shell.nav.close("sheet.");
        }
    }
    pub(super) fn replay_action(&mut self, shell: &mut Shell, id: &str, index: i32) {
        if id == "sheet.close" {
            return self.close_sheet(shell);
        }
        let ui = shell.ui();
        let v = ui.global::<ReplaysView>();
        if id == "list" {
            if index as usize >= self.recordings.rows.len() {
                return;
            }
            self.select_recording(shell, index);
            if shell.scale.phone {
                self.recordings.sheet = true;
                v.set_detail(true);
                shell.nav.open(
                    "sheet.",
                    crate::nav::Key::new(
                        if v.get_playable() {
                            "sheet.watch"
                        } else {
                            "sheet.file"
                        },
                        0,
                    ),
                );
                return;
            }
        }
        let Some(path) = self.recordings.rows.get(self.recordings.chosen).cloned() else {
            return;
        };
        match id {
            "list" | "watch" | "sheet.watch" => {
                self.close_sheet(shell);
                if let Some(pb) = Playback::read(&self.assets.as_ref().unwrap().rules, &path) {
                    self.playback = Some(pb);
                    self.due = None;
                    shell.stay_awake = true;
                    self.enter(shell, Page::Playback);
                } else {
                    v.set_notice(ui.global::<PonView>().get_bad_replay());
                }
            }
            "file" | "sheet.file" => saito_dialogs::show_file(&path),
            "delete" | "sheet.delete" => {
                self.close_sheet(shell);
                let mut del = button(&v.get_delete(), ButtonKind::Normal);
                del.danger = true;
                shell.ask(Dialog {
                    tag: "pon.delete-replay",
                    title: v.get_delete_title().into(),
                    message: path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    buttons: vec![button(&v.get_cancel(), ButtonKind::Normal), del],
                    focus: 0,
                    cancel: 0,
                });
                self.recordings.deleting = Some(path);
            }
            _ => {}
        }
    }
    pub(super) fn delete_recording(&mut self, shell: &mut Shell, choice: usize) {
        let Some(path) = self.recordings.deleting.take() else {
            return;
        };
        if choice != 1 {
            return;
        }
        match std::fs::remove_file(path) {
            Ok(()) => self.load_recordings(shell),
            Err(e) => shell
                .ui()
                .global::<ReplaysView>()
                .set_notice(e.to_string().into()),
        }
    }
}
