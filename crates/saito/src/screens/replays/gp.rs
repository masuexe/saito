//! EXEGP (Battle Chip GP) list, preview still, and deterministic 240×160 viewer
//! integrated directly into Saito's unified Replays screen.

#![cfg(gp_editor)]

use super::{HUD_IDLE, SEARCH_LENGTH, VIEWER, clock, played};
use crate::gp_replay::{GpReplayFile, delete_replay, list_replays_in};
use crate::gp_runtime::{GpBattleAudio, GpRuntime, blit_gp_frame};
use crate::input::{Action, KeyPress};
use crate::nav::Key;
use crate::screens::ScreenId;
use crate::shell::{Dialog, Shell, button};
use crate::sound::Cue;
use crate::stage::Surface;
use i_slint_backend_winit::winit::keyboard::KeyCode;
use saito_gp_battle::{DecisionReason, Side, Stop};
use saito_gp_render::{CardOverlay, Frame, GpSession, Lang, ReplaySummary, card_overlay, render_scene, summarize_replay};
use saito_ui::{ButtonKind, PickMark, ReplayRow, ReplaysView};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::path::PathBuf;
use std::time::Duration;
use web_time::Instant;

const DELETE_DIALOG: &str = "gp-replay-delete";
const MORE_PICKER: &str = "gp-more";

/// Approximate GBA frames per logical GP battle step (`STEP_TICKS = 90` at 60Hz = 1.5s/step).
const SECS_PER_STEP_NUM: u64 = 3;
const SECS_PER_STEP_DEN: u64 = 2;

fn step_duration(steps: u32) -> Duration {
    let secs = (u64::from(steps) * SECS_PER_STEP_NUM) / SECS_PER_STEP_DEN;
    Duration::from_secs(secs)
}

fn stage_name(stage: u8, zh: bool) -> &'static str {
    let zh_names = ["普通场地", "岩浆场地", "冰面场地", "草地场地", "铝地场地", "空洞场地", "毒地场地"];
    let en_names = ["Normal", "Lava", "Ice", "Grass", "Metal", "Hole", "Poison"];
    let i = usize::from(stage.min(6));
    if zh { zh_names[i] } else { en_names[i] }
}

fn outcome_tone_and_label(stop: Option<Stop>, zh: bool) -> (i32, String) {
    match stop {
        Some(Stop::KnockedOut(Side::Right)) => (1, if zh { "P1 胜 (KO)".into() } else { "P1 WIN (KO)".into() }),
        Some(Stop::KnockedOut(Side::Left)) => (2, if zh { "P2 胜 (KO)".into() } else { "P2 WIN (KO)".into() }),
        Some(Stop::Decided(d)) => {
            let tone = if d.winner == Side::Left { 1 } else { 2 };
            let why = match (d.reason, zh) {
                (DecisionReason::Destroyed(_), true) => "击破判定",
                (DecisionReason::HpLost(_), true) => "HP 判定",
                (DecisionReason::Lottery, true) => "抽签判定",
                (DecisionReason::Destroyed(_), false) => "Broken",
                (DecisionReason::HpLost(_), false) => "HP",
                (DecisionReason::Lottery, false) => "Lottery",
            };
            let who = if d.winner == Side::Left { "P1" } else { "P2" };
            (tone, format!("{who} ({why})"))
        }
        _ => (0, if zh { "未决".into() } else { "—".into() }),
    }
}

struct GpReplayEntry {
    path: PathBuf,
    when: u64,
    data: Result<GpReplayFile, String>,
    summary: Option<ReplaySummary>,
}

struct GpViewer {
    replay: GpReplayFile,
    summary: ReplaySummary,
    session: GpSession,
    frame: Frame,
    card_overlay: Option<CardOverlay>,
    last_hd: bool,
    last_hd_rev: u64,
    surface: Surface,
    audio: Option<GpBattleAudio>,
    samples: Vec<[f32; 2]>,
    last: Option<Instant>,
    accum: f64,
    sim_tick_count: u64,
    playing: bool,
    speed_fast: bool,
    lang: Lang,
    woke: Instant,
    last_step: u32,
}

#[derive(Default)]
pub struct GpReplays {
    entries: Vec<GpReplayEntry>,
    rows: Vec<usize>,
    search: String,
    selected: Option<PathBuf>,
    pending_delete: Option<PathBuf>,
    still_path: Option<PathBuf>,
    still_frame: Option<Frame>,
    still_overlay: Option<CardOverlay>,
    still_hd: bool,
    still_hd_rev: u64,
    still_surface: Surface,
    sheet: bool,
    watching: Option<GpViewer>,
}

impl GpReplays {
    pub fn is_watching(&self) -> bool {
        self.watching.is_some()
    }

    fn is_zh(shell: &Shell) -> bool {
        shell.i18n.code.starts_with("zh")
    }

    pub fn show(&mut self, shell: &mut Shell) {
        shell.gp_sync_hd_art();
        if shell.gp_runtime_mut().is_none() {
            shell.go(ScreenId::Menu);
            return;
        }
        shell.lock_game(true);
        if let Some(v) = &mut self.watching {
            v.surface.stale = true;
            shell.nav.enter(VIEWER, "seek");
            shell.nav.bare();
            shell.set_gp_in_battle(true);
            shell.set_watching_replay(true);
            self.sync_viewer_ui(shell);
            return;
        }
        self.still_surface.stale = true;

        shell.set_gp_in_battle(false);
        shell.set_watching_replay(false);
        self.refresh_entries(shell);
        self.sync_list_ui(shell);
    }

    pub fn hide(&mut self, shell: &mut Shell) {
        self.watching = None;
        self.close_sheet(shell);
        self.pending_delete = None;
        self.still_path = None;
        self.still_frame = None;
        shell.set_gp_in_battle(false);
        shell.stay_awake = false;
        shell.set_watching_replay(false);
        shell.lock_game(false);
        shell.ui().global::<ReplaysView>().set_watching(false);
    }

    fn refresh_entries(&mut self, shell: &mut Shell) {
        let Some(rt) = shell.gp_runtime_mut() else {
            self.entries.clear();
            return;
        };
        let catalog = rt.catalog.clone();
        let listed = list_replays_in(&crate::paths::replays());
        self.entries = listed
            .into_iter()
            .map(|item| {
                let summary = item.data.as_ref().ok().and_then(|rep| {
                    let inputs = rep.replay_inputs();
                    summarize_replay(&catalog, rep.decks, rep.seed, rep.stage, rep.pvp, &inputs).ok()
                });
                GpReplayEntry {
                    path: item.path,
                    when: item.when,
                    data: item.data,
                    summary,
                }
            })
            .collect();
        self.still_path = None;
        self.still_frame = None;
    }

    fn filtered_indices(&self, catalog: &exegp_compat::Catalog) -> Vec<usize> {
        let q = self.search.trim().to_lowercase();
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                if q.is_empty() {
                    return true;
                }
                let Ok(rep) = &e.data else { return false };
                if rep.names.iter().any(|n| n.to_lowercase().contains(&q)) {
                    return true;
                }
                rep.decks.iter().any(|d| {
                    catalog.get(d.slots()[0]).is_some_and(|c| {
                        c.display_name().to_lowercase().contains(&q)
                            || c.name.to_lowercase().contains(&q)
                    })
                })
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn sync_list_ui(&mut self, shell: &mut Shell) {
        let zh = Self::is_zh(shell);
        let ui = shell.ui();
        let view = ui.global::<ReplaysView>();

        let Some(rt) = shell.gp_runtime_mut() else { return };
        let catalog = rt.catalog.clone();
        self.rows = self.filtered_indices(&catalog);

        // Keep selection stable if still visible, else select first visible row.
        let chosen_row = self
            .selected
            .as_ref()
            .and_then(|sel| self.rows.iter().position(|&idx| self.entries[idx].path == *sel))
            .or_else(|| (!self.rows.is_empty()).then_some(0));
        self.selected = chosen_row.map(|r| self.entries[self.rows[r]].path.clone());

        let row_models: Vec<ReplayRow> = self
            .rows
            .iter()
            .map(|&idx| {
                let e = &self.entries[idx];
                let when = played(&view, e.when);
                match (&e.data, &e.summary) {
                    (Ok(rep), Some(sum)) => {
                        let (tone, score) = outcome_tone_and_label(sum.stop, zh);
                        ReplayRow {
                            day: when.day.into(),
                            time: when.time.into(),
                            opponent: format!("{} vs {}", rep.names[0], rep.names[1]).into(),
                            score: score.into(),
                            tone,
                            escaped: false,
                            length: clock(step_duration(sum.total_steps), false).into(),
                            reason: "".into(),
                        }
                    }
                    _ => ReplayRow {
                        day: when.day.into(),
                        time: when.time.into(),
                        opponent: "".into(),
                        score: "".into(),
                        tone: 0,
                        escaped: false,
                        length: "".into(),
                        reason: if zh { "无法读取 GP 录像".into() } else { "Unreadable GP replay".into() },
                    },
                }
            })
            .collect();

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
        view.set_viewer_notice("".into());
        view.set_search(self.search.as_str().into());
        view.set_count(self.entries.len() as i32);
        view.set_rows(ModelRc::new(VecModel::from(row_models)));
        view.set_chosen(chosen_row.map_or(-1, |r| r as i32));

        self.sync_selected_ui(shell);
    }

    fn sync_selected_ui(&mut self, shell: &mut Shell) {
        let zh = Self::is_zh(shell);
        let ui = shell.ui();
        let view = ui.global::<ReplaysView>();

        let entry_idx = self
            .selected
            .as_ref()
            .and_then(|sel| self.entries.iter().position(|e| e.path == *sel));
        let Some(idx) = entry_idx else {
            view.set_selected(false);
            view.set_playable(false);
            view.set_still(false);
            self.still_path = None;
            self.still_frame = None;
            return;
        };

        let entry = &self.entries[idx];
        let when = played(&view, entry.when);
        view.set_selected(true);
        view.set_played(format!("{}  {}", when.full, when.time).into());
        view.set_notice("".into());

        match (&entry.data, &entry.summary) {
            (Ok(rep), Some(sum)) => {
                let (tone, result) = outcome_tone_and_label(sum.stop, zh);
                let mode = if rep.pvp {
                    if zh { "本地 2P PvP" } else { "Local 2P PvP" }
                } else if zh {
                    "单人 CPU"
                } else {
                    "vs CPU"
                };
                let settings = format!(
                    "{mode} · {} · BG {:02} · {} {}",
                    stage_name(rep.stage, zh),
                    rep.bg_id,
                    sum.final_turn,
                    if zh { "回合" } else { "Turns" }
                );
                view.set_playable(true);
                view.set_left_name(rep.names[0].clone().into());
                view.set_right_name(rep.names[1].clone().into());
                view.set_result(result.into());
                view.set_result_tone(tone);
                view.set_length(clock(step_duration(sum.total_steps), false).into());
                view.set_settings(settings.into());
                view.set_reason("".into());
                self.ensure_still(shell, idx);
                view.set_still(self.still_frame.is_some());
            }
            _ => {
                view.set_playable(false);
                view.set_left_name("".into());
                view.set_right_name("".into());
                view.set_result("".into());
                view.set_result_tone(0);
                view.set_length("".into());
                view.set_settings("".into());
                view.set_reason(
                    if zh {
                        "该 GP 录像文件已损坏或格式不兼容。"
                    } else {
                        "This GP replay file is corrupted or incompatible."
                    }
                    .into(),
                );
                view.set_still(false);
                self.still_path = None;
                self.still_frame = None;
            }
        }
    }

    fn ensure_still(&mut self, shell: &mut Shell, entry_idx: usize) {
        let path = self.entries[entry_idx].path.clone();
        if self.still_path.as_ref() == Some(&path) && self.still_frame.is_some() {
            return;
        }
        let Ok(rep) = self.entries[entry_idx].data.clone() else {
            self.still_path = None;
            self.still_frame = None;
            return;
        };
        let Some(sum) = self.entries[entry_idx].summary.clone() else {
            self.still_path = None;
            self.still_frame = None;
            return;
        };
        let lang = GpRuntime::render_lang(shell.i18n.code);
        let Some(rt) = shell.gp_runtime_mut() else { return };
        let Ok(mut sess) = GpSession::replay(
            rt.catalog.clone(),
            rep.decks,
            rep.seed,
            rep.stage,
            rep.bg_id,
            rep.pvp,
            lang,
            rep.replay_inputs(),
        ) else {
            return;
        };
        sess.set_rom_vfx(rt.assets.rom_vfx.clone());
        // Seek to an action-filled mid-battle step (around 35% through) for the preview thumbnail.
        let target = ((sum.total_steps as usize * 35) / 100).max(1).min(sum.total_steps as usize) as u32;
        let _ = sess.seek_to_step(target);
        let mut frame = Frame::new();
        let scene = sess.scene(&mut rt.assets);
        render_scene(&mut rt.assets, &mut rt.font, &scene, &mut frame);
        let hd_rev = rt.poll_hd_art();
        self.still_path = Some(path);
        self.still_frame = Some(frame);
        self.still_overlay = card_overlay(&scene);
        self.still_hd = shell.settings.hd_chip_art;
        self.still_hd_rev = hd_rev;
        self.still_surface.stale = true;
    }

    fn start_watching(&mut self, shell: &mut Shell) {
        let Some(sel_path) = self.selected.clone() else {
            shell.sound.play(Cue::Refused);
            return;
        };
        let Some(entry) = self.entries.iter().find(|e| e.path == sel_path) else {
            shell.sound.play(Cue::Refused);
            return;
        };
        let (Ok(rep), Some(sum)) = (entry.data.clone(), entry.summary.clone()) else {
            shell.sound.play(Cue::Refused);
            return;
        };
        let lang = GpRuntime::render_lang(shell.i18n.code);
        let levels = shell.sound.battle_levels();
        let Some(rt) = shell.gp_runtime_mut() else { return };
        let Ok(mut session) = GpSession::replay(
            rt.catalog.clone(),
            rep.decks,
            rep.seed,
            rep.stage,
            rep.bg_id,
            rep.pvp,
            lang,
            rep.replay_inputs(),
        ) else {
            shell.sound.play(Cue::Refused);
            return;
        };
        session.set_rom_vfx(rt.assets.rom_vfx.clone());
        let mut audio = rt
            .sound_bank
            .as_ref()
            .map(|(bank, count)| GpBattleAudio::new(bank.clone(), *count, levels));
        let cues = session.take_cues();
        if let Some(a) = &mut audio {
            a.push_cues(&cues);
        }
        let mut frame = Frame::new();
        let scene = session.scene(&mut rt.assets);
        render_scene(&mut rt.assets, &mut rt.font, &scene, &mut frame);
        let overlay = card_overlay(&scene);
        let hd_rev = rt.poll_hd_art();

        let now = Instant::now();
        self.watching = Some(GpViewer {
            replay: rep,
            summary: sum,
            session,
            frame,
            card_overlay: overlay,
            last_hd: shell.settings.hd_chip_art,
            last_hd_rev: hd_rev,
            surface: Surface::new(),
            audio,
            samples: Vec::new(),
            last: Some(now),
            accum: 0.0,
            sim_tick_count: 0,
            playing: true,
            speed_fast: false,
            lang,
            woke: now,
            last_step: 0,
        });
        shell.set_gp_in_battle(true);
        shell.set_watching_replay(true);
        shell.nav.enter(VIEWER, "seek");
        shell.nav.bare();
        shell.lock_game(true);
        shell.sound.play(Cue::JackIn);
        self.sync_viewer_ui(shell);
    }

    fn stop_watching(&mut self, shell: &mut Shell) {
        self.watching = None;
        shell.set_gp_in_battle(false);
        shell.stay_awake = false;
        shell.set_watching_replay(false);
        shell.ui().global::<ReplaysView>().set_watching(false);
        shell.nav.enter(ScreenId::Replays.name(), "list");
        self.sync_list_ui(shell);
        if let Some(pos) = self
            .selected
            .as_ref()
            .and_then(|sel| self.rows.iter().position(|&idx| self.entries[idx].path == *sel))
        {
            shell.nav.focus("list", pos as i32);
        }
    }

    fn sync_viewer_ui(&self, shell: &mut Shell) {
        let Some(v) = &self.watching else { return };
        let ui = shell.ui();
        let view = ui.global::<ReplaysView>();
        let when = played(&view, v.replay.when);
        let total_steps = v.summary.total_steps.max(1);
        let step = v.session.step_index().min(total_steps);
        let pos = step as f32 / total_steps as f32;
        let marks: Vec<f32> = v
            .summary
            .turn_starts
            .iter()
            .skip(1)
            .map(|&s| (s as f32 / total_steps as f32).clamp(0.0, 1.0))
            .collect();
        let cur_turn = v.session.battle().state().turn.max(1) as i32;
        let total_turns = v.summary.final_turn.max(1) as i32;

        view.set_watching(true);
        view.set_title(format!("{} vs {}", v.replay.names[0], v.replay.names[1]).into());
        view.set_when(format!("{}  {}", when.full, when.time).into());
        view.set_indexed(1.0);
        view.set_position(pos);
        view.set_marks(ModelRc::new(VecModel::from(marks)));
        view.set_time(clock(step_duration(step), true).into());
        view.set_total(clock(step_duration(total_steps), true).into());
        view.set_round(cur_turn.min(total_turns));
        view.set_rounds(total_turns);
        view.set_playing(v.playing && !v.session.outro_done());
        view.set_speed(if v.speed_fast { "2×" } else { "" }.into());
        view.set_queued(false);
        view.set_up_next_open(false);
        view.set_builds_open(false);
        view.set_builds_shown(false);
        view.set_inputs(false);
        view.set_inset_on(false);
        view.set_thumb_shown(false);
        view.set_viewer_notice("".into());
    }

    fn wake_hud(&mut self, shell: &mut Shell) {
        if let Some(v) = &mut self.watching {
            v.woke = Instant::now();
            shell.ui().global::<ReplaysView>().set_hud(true);
        }
    }

    fn open_sheet(&mut self, shell: &mut Shell) {
        self.sheet = true;
        shell.ui().global::<ReplaysView>().set_detail(true);
        let first = if shell.ui().global::<ReplaysView>().get_playable() {
            "sheet.watch"
        } else {
            "sheet.file"
        };
        shell.nav.open("sheet.", Key::new(first, 0));
    }

    fn close_sheet(&mut self, shell: &mut Shell) {
        if self.sheet {
            self.sheet = false;
            shell.ui().global::<ReplaysView>().set_detail(false);
            shell.nav.close("sheet.");
        }
    }

    fn reset_viewer_audio(&mut self, shell: &mut Shell) {
        let levels = shell.sound.battle_levels();
        let fresh = shell
            .gp_runtime_mut()
            .and_then(|rt| rt.sound_bank.as_ref().map(|(b, c)| GpBattleAudio::new(b.clone(), *c, levels)));
        if let Some(v) = &mut self.watching {
            v.audio = fresh;
            v.samples.clear();
        }
    }

    fn seek_viewer(&mut self, shell: &mut Shell, target_step: u32) {
        let Some(v) = &mut self.watching else { return };
        let clamped = target_step.min(v.summary.total_steps);
        if v.session.seek_to_step(clamped).is_ok() {
            v.last_step = v.session.step_index();
            v.accum = 0.0;
            v.last = Some(Instant::now());
            v.surface.stale = true;
        }
        self.reset_viewer_audio(shell);
        self.wake_hud(shell);
        self.sync_viewer_ui(shell);
    }

    fn toggle_play(&mut self, shell: &mut Shell) {
        let mut restarted = false;
        if let Some(v) = &mut self.watching {
            if v.session.outro_done() {
                let _ = v.session.seek_to_step(0);
                v.last_step = 0;
                v.playing = true;
                v.surface.stale = true;
                restarted = true;
            } else {
                v.playing = !v.playing;
            }
            v.last = Some(Instant::now());
            v.accum = 0.0;
        }
        if restarted {
            self.reset_viewer_audio(shell);
        }
        self.wake_hud(shell);
        self.sync_viewer_ui(shell);
    }

    fn jump_turn(&mut self, shell: &mut Shell, dir: i32) {
        let Some(v) = &self.watching else { return };
        let cur = v.session.step_index();
        let target = if dir < 0 {
            v.summary
                .turn_starts
                .iter()
                .rev()
                .find(|&&s| s < cur)
                .copied()
                .unwrap_or(0)
        } else {
            v.summary
                .turn_starts
                .iter()
                .find(|&&s| s > cur)
                .copied()
                .unwrap_or(v.summary.total_steps)
        };
        self.seek_viewer(shell, target);
    }

    fn open_more(&mut self, shell: &mut Shell) {
        let Some(v) = &self.watching else { return };
        let zh = Self::is_zh(shell);
        let speed_val = if v.speed_fast { "2×" } else { "1×" };
        let lang_val = match v.lang {
            Lang::ZhHans => "简体中文",
            Lang::Native => "ROM 原文",
        };
        let rows = vec![
            (
                if zh { "播放速度".into() } else { "Playback speed".into() },
                PickMark {
                    check: false,
                    dim: false,
                    line: false,
                    value: speed_val.into(),
                },
            ),
            (
                if zh { "对话语言".into() } else { "Dialogue language".into() },
                PickMark {
                    check: false,
                    dim: false,
                    line: false,
                    value: lang_val.into(),
                },
            ),
            (
                if zh { "从头重播".into() } else { "Restart".into() },
                PickMark {
                    check: false,
                    dim: false,
                    line: true,
                    value: "".into(),
                },
            ),
        ];
        self.wake_hud(shell);
        shell.pick_marked(MORE_PICKER, 0, &Key::new("more", 0), rows);
    }

    fn ask_delete(&mut self, shell: &mut Shell) {
        let Some(path) = self.selected.clone() else { return };
        let zh = Self::is_zh(shell);
        self.pending_delete = Some(path);
        let title = if zh { "删除 GP 录像" } else { "Delete GP Replay" };
        let message = if zh {
            "确定删除这条 GP 录像吗？此操作无法撤销。"
        } else {
            "Delete this GP replay? This cannot be undone."
        };
        let cancel = if zh { "取消" } else { "Cancel" };
        let del = if zh { "删除" } else { "Delete" };
        let mut del_btn = button(del, ButtonKind::Main);
        del_btn.danger = true;
        shell.ask(Dialog {
            tag: DELETE_DIALOG,
            title: title.into(),
            message: message.into(),
            buttons: vec![button(cancel, ButtonKind::Normal), del_btn],
            focus: 0,
            cancel: 0,
        });
    }

    pub fn activate(&mut self, shell: &mut Shell, id: &str, index: i32) {
        if self.watching.is_some() {
            match id {
                "play" | "seek" => self.toggle_play(shell),
                "round-start" => self.jump_turn(shell, -1),
                "next-round" => self.jump_turn(shell, 1),
                "more" => self.open_more(shell),
                _ => {}
            }
            return;
        }
        match id {
            "sheet.close" => self.close_sheet(shell),
            "list" => {
                let row = index.max(0) as usize;
                if let Some(&entry_idx) = self.rows.get(row) {
                    self.selected = Some(self.entries[entry_idx].path.clone());
                    shell.ui().global::<ReplaysView>().set_chosen(index);
                    self.sync_selected_ui(shell);
                    if shell.scale.phone {
                        self.open_sheet(shell);
                    } else {
                        self.start_watching(shell);
                    }
                }
            }
            "watch" | "sheet.watch" => {
                self.close_sheet(shell);
                self.start_watching(shell);
            }
            "file" | "sheet.file" => {
                if let Some(path) = &self.selected {
                    saito_dialogs::show_file(path);
                }
            }
            "delete" | "sheet.delete" => {
                self.close_sheet(shell);
                self.ask_delete(shell);
            }
            _ => {}
        }
    }

    pub fn step(&mut self, shell: &mut Shell, id: &str, by: i32) {
        if self.watching.is_some() && id == "seek" {
            let cur = self.watching.as_ref().map_or(0, |v| v.session.step_index());
            let next = cur.saturating_add_signed(by * 2);
            self.seek_viewer(shell, next);
        }
    }

    pub fn choose(&mut self, shell: &mut Shell, id: &str, _index: i32, choice: i32) {
        if self.watching.is_none() {
            return;
        }
        match id {
            "seek" => {
                let total = self.watching.as_ref().map_or(0, |v| v.summary.total_steps);
                let bp = choice.clamp(0, 10_000) as u32;
                let target = (bp * total) / 10_000;
                self.seek_viewer(shell, target);
            }
            MORE_PICKER => {
                match choice {
                    0 => {
                        if let Some(v) = &mut self.watching {
                            v.speed_fast = !v.speed_fast;
                        }
                        self.wake_hud(shell);
                        self.sync_viewer_ui(shell);
                    }
                    1 => {
                        if let Some(v) = &mut self.watching {
                            v.lang = match v.lang {
                                Lang::ZhHans => Lang::Native,
                                Lang::Native => Lang::ZhHans,
                            };
                            v.session.set_lang(v.lang);
                            v.surface.stale = true;
                        }
                        self.wake_hud(shell);
                        self.sync_viewer_ui(shell);
                    }
                    2 => self.seek_viewer(shell, 0),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    pub fn edit(&mut self, shell: &mut Shell, id: &str, text: &str) {
        if id != "search" || self.watching.is_some() {
            return;
        }
        self.search = text.chars().filter(|c| !c.is_control()).take(SEARCH_LENGTH).collect();
        self.sync_list_ui(shell);
        let ui = shell.ui();
        shell.nav.list_to_top(&ui, "list");
    }

    pub fn focused(&mut self, shell: &mut Shell, id: &str, index: i32) {
        if self.watching.is_some() || id != "list" {
            return;
        }
        let Some(&entry_idx) = self.rows.get(index.max(0) as usize) else { return };
        let path = self.entries[entry_idx].path.clone();
        if self.selected.as_ref() != Some(&path) {
            self.selected = Some(path);
            shell.ui().global::<ReplaysView>().set_chosen(index);
            self.sync_selected_ui(shell);
        }
    }

    pub fn route(&mut self, shell: &mut Shell, action: Action) -> bool {
        if action != Action::Right || self.watching.is_some() || shell.scale.phone {
            return false;
        }
        if shell.nav.focused().map(|k| k.id.as_str()) == Some("list") {
            return shell.nav.focus_first(&shell.ui(), &["watch", "file", "delete"]);
        }
        false
    }

    pub fn key(&mut self, shell: &mut Shell, key: &KeyPress) -> bool {
        if self.watching.is_none() {
            return false;
        }
        match key.code {
            KeyCode::Space if !key.repeat => self.toggle_play(shell),
            KeyCode::Comma => {
                let cur = self.watching.as_ref().map_or(0, |v| v.session.step_index());
                self.seek_viewer(shell, cur.saturating_sub(1));
            }
            KeyCode::Period => {
                let cur = self.watching.as_ref().map_or(0, |v| v.session.step_index());
                self.seek_viewer(shell, cur.saturating_add(1));
            }
            KeyCode::BracketLeft if !key.repeat => self.jump_turn(shell, -1),
            KeyCode::BracketRight if !key.repeat => self.jump_turn(shell, 1),
            KeyCode::Tab | KeyCode::KeyF if !key.repeat => {
                if let Some(v) = &mut self.watching {
                    v.speed_fast = !v.speed_fast;
                }
                self.wake_hud(shell);
                self.sync_viewer_ui(shell);
            }
            KeyCode::KeyT if !key.repeat => {
                if let Some(v) = &mut self.watching {
                    v.lang = match v.lang {
                        Lang::ZhHans => Lang::Native,
                        Lang::Native => Lang::ZhHans,
                    };
                    v.session.set_lang(v.lang);
                    v.surface.stale = true;
                }
                self.wake_hud(shell);
                self.sync_viewer_ui(shell);
            }
            KeyCode::KeyM if !key.repeat => self.open_more(shell),
            _ => return false,
        }
        true
    }

    pub fn action(&mut self, shell: &mut Shell, action: Action) -> bool {
        if self.watching.is_some() {
            return false;
        }
        if action == Action::Delete && !shell.nav.on_field() && self.selected.is_some() {
            self.ask_delete(shell);
            return true;
        }
        false
    }

    pub fn claim(&mut self, shell: &mut Shell, action: Action) -> bool {
        if self.watching.is_none() {
            return false;
        }
        match action {
            Action::Back => return false,
            Action::Confirm | Action::Alternate => self.toggle_play(shell),
            Action::Left => {
                let cur = self.watching.as_ref().map_or(0, |v| v.session.step_index());
                self.seek_viewer(shell, cur.saturating_sub(2));
            }
            Action::Right => {
                let cur = self.watching.as_ref().map_or(0, |v| v.session.step_index());
                self.seek_viewer(shell, cur.saturating_add(2));
            }
            Action::Previous => self.jump_turn(shell, -1),
            Action::Next => self.jump_turn(shell, 1),
            Action::Up | Action::Down => {
                if let Some(v) = &mut self.watching {
                    v.speed_fast = !v.speed_fast;
                }
                self.wake_hud(shell);
                self.sync_viewer_ui(shell);
            }
            Action::Menu => self.open_more(shell),
            _ => {}
        }
        true
    }

    pub fn back(&mut self, shell: &mut Shell) -> bool {
        if self.sheet {
            self.close_sheet(shell);
            return true;
        }
        if self.watching.is_some() {
            self.stop_watching(shell);
            return true;
        }
        false
    }

    pub fn answered(&mut self, shell: &mut Shell, tag: &str, choice: usize) {
        if tag != DELETE_DIALOG {
            return;
        }
        let target = self.pending_delete.take();
        if choice == 1
            && let Some(path) = target
        {
            if let Err(why) = delete_replay(&path) {
                crate::errors::log("deleting GP replay", &why);
                shell.fail(crate::errors::UserError::Other);
            } else {
                self.refresh_entries(shell);
                self.sync_list_ui(shell);
            }
        }
    }

    pub fn frame(&mut self, shell: &mut Shell, now: Instant, shown: bool) {
        let busy = shell.drawing
            && self
                .watching
                .as_ref()
                .is_some_and(|v| v.playing && !v.session.outro_done());
        shell.stay_awake = busy;

        if !shown {
            return;
        }

        if self.watching.is_some() {
            let (music_lvl, sfx_lvl) = shell.sound.battle_levels();
            let last_input = shell.last_input;
            let picker_open = shell.ui().global::<saito_ui::Shell>().get_picker();
            let phone = shell.scale.phone;
            let drawing = shell.drawing;

            let Some(v) = &mut self.watching else { return };
            if let Some(a) = &mut v.audio {
                a.set_levels(music_lvl, sfx_lvl);
            }

            let mut stepped = false;
            let mut audio_ticks = 0u32;
            let running = drawing && v.playing && !v.session.outro_done();
            if running {
                let dt = v
                    .last
                    .map_or(0.0, |prev| now.saturating_duration_since(prev).as_secs_f64().min(0.1));
                v.last = Some(now);
                let rate = if v.speed_fast { 120.0 } else { 60.0 };
                v.accum += dt * rate;
                let max_steps = if v.speed_fast { 8 } else { 4 };
                let ticks = (v.accum.floor() as u32).min(max_steps);
                v.accum -= f64::from(ticks);

                for _ in 0..ticks {
                    v.session.tick();
                    v.sim_tick_count = v.sim_tick_count.wrapping_add(1);
                    let cues = v.session.take_cues();
                    if let Some(a) = &mut v.audio {
                        a.push_cues(&cues);
                        if !v.speed_fast || v.sim_tick_count.is_multiple_of(2) {
                            a.tick(&mut v.samples);
                            audio_ticks += 1;
                        }
                    }
                    stepped = true;
                    if v.session.outro_done() {
                        break;
                    }
                }
            } else {
                v.last = Some(now);
            }

            if audio_ticks > 0 && !v.samples.is_empty() {
                shell.play_samples(&mut v.samples, audio_ticks);
            }

            let cur_step = v.session.step_index();
            let step_changed = cur_step != v.last_step || v.session.outro_done();
            v.last_step = cur_step;

            let hd = shell.settings.hd_chip_art;
            let hd_rev = shell.gp_runtime_mut().map_or(v.last_hd_rev, |rt| {
                if !hd && v.last_hd {
                    rt.clear_hd_cache();
                }
                rt.poll_hd_art()
            });
            if v.last_hd != hd || v.last_hd_rev != hd_rev {
                v.last_hd = hd;
                v.last_hd_rev = hd_rev;
                v.surface.stale = true;
            }
            if (stepped || v.surface.stale)
                && let Some(rt) = shell.gp_runtime_mut()
            {
                let scene = v.session.scene(&mut rt.assets);
                render_scene(&mut rt.assets, &mut rt.font, &scene, &mut v.frame);
                v.card_overlay = card_overlay(&scene);
                v.surface.stale = true;
            }

            let hd_card = hd
                .then_some(v.card_overlay)
                .flatten()
                .and_then(|ov| shell.gp_runtime_mut()?.hd_card_pixels(ov.chip_id).map(|img| (ov, img)));
            let frame = &v.frame;
            shell.show_surface(&mut v.surface, false, |_, out, w, h| {
                blit_gp_frame(frame, hd_card.as_ref().map(|(ov, img)| (*ov, img.as_ref())), out, w, h);
            });

            let recent = last_input.is_some_and(|t| now.saturating_duration_since(t) < HUD_IDLE)
                || now.saturating_duration_since(v.woke) < HUD_IDLE;
            let show_hud = phone || picker_open || !v.playing || v.session.outro_done() || recent;
            shell.ui().global::<ReplaysView>().set_hud(show_hud);

            if step_changed {
                self.sync_viewer_ui(shell);
            }
            return;
        }

        // List view: render the selected GP replay's mid-battle 240×160 still into the preview box.
        if (!shell.scale.phone || self.sheet)
            && self.still_frame.is_some()
        {
            let hd = shell.settings.hd_chip_art;
            let hd_rev = shell.gp_runtime_mut().map_or(self.still_hd_rev, |rt| {
                if !hd && self.still_hd {
                    rt.clear_hd_cache();
                }
                rt.poll_hd_art()
            });
            if self.still_hd != hd || self.still_hd_rev != hd_rev {
                self.still_hd = hd;
                self.still_hd_rev = hd_rev;
                self.still_surface.stale = true;
            }
            let hd_card = hd
                .then_some(self.still_overlay)
                .flatten()
                .and_then(|ov| shell.gp_runtime_mut()?.hd_card_pixels(ov.chip_id).map(|img| (ov, img)));
            let frame = self.still_frame.as_ref().expect("checked above");
            shell.show_surface(&mut self.still_surface, false, |_, out, w, h| {
                blit_gp_frame(frame, hd_card.as_ref().map(|(ov, img)| (*ov, img.as_ref())), out, w, h);
            });
        }
    }
}
