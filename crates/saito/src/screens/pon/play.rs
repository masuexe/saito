mod folder;
mod library;
mod recordings;
mod rooms;
use super::{
    Screen, ScreenId, Shell,
    replay::{self, Playback, Tape},
    resources::Resources,
};
use crate::pon_net::{
    NetError, Room, TICK as FRAME,
    spectate::{Broadcast, Watch},
};
use crate::screens::RoomAction;
use crate::screens::play::{Play, session::Net};
use crate::{
    doja_controls::{self, Custom},
    input::{Action, KeyPress},
    screens::play::{code_shown, code_typed},
};
use doja_compat::pon::{
    Command, Direction, Outcome,
    session::{Control, GAUGE_MAX, Phase, Session},
};
use i_slint_backend_winit::winit::keyboard::KeyCode;
use saito_battle::input::keys;
use saito_ui::{PonPage as Page, PonView};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::{collections::VecDeque, path::PathBuf, rc::Rc};
use web_time::Instant;

#[derive(Default)]
pub struct Pon {
    assets: Option<Resources>,
    page: Page,
    editor: folder::Editor,
    library: library::Library,
    browser: rooms::Browser,
    recordings: recordings::List,
    opponent: Option<usize>,
    dummy: bool,
    speed: usize,
    music: Vec<(String, String)>,
    track: usize,
    menu: bool,
    code: String,
    playback: Option<Playback>,
    practice: Option<Session>,
    trying_draft: bool,
    room: Option<Room>,
    watch: Option<Watch>,
    spectator: Spectator,
    viewed: Option<Session>,
    tape: Option<Tape>,
    player: usize,
    pending: VecDeque<Control>,
    held: u16,
    edges: u16,
    tick: usize,
    due: Option<Instant>,
    message: SharedString,
}

#[derive(Default)]
struct Spectator {
    last: Watched,
    hide_hp: bool,
    chip_side: i32,
}

#[derive(Default)]
enum Watched {
    #[default]
    Empty,
    Complete {
        tape: Tape,
        failed: bool,
    },
    Saved,
}

const FORM_NAMES: [&str; 7] = [
    "", "Flame", "Aqua", "Thunder", "Tomahawk", "Blues", "Search",
];
fn model<T: Clone + 'static>(rows: Vec<T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(VecModel::from(rows)))
}

impl Pon {
    fn game(&self) -> Option<&Session> {
        self.room
            .as_ref()
            .and_then(|room| {
                if room.done() {
                    room.settled_game()
                } else {
                    room.game()
                }
            })
            .or(self.viewed.as_ref())
            .or(self.practice.as_ref())
            .or_else(|| self.playback.as_ref().map(|p| &p.game))
    }

    fn enter(&mut self, shell: &mut Shell, page: Page) {
        if self.menu {
            self.toggle_menu(shell);
        }
        if self.page == Page::Folder && page != Page::Folder {
            self.close_folder_sheet(shell);
            shell.ui().global::<saito_ui::Drag>().invoke_end();
        }
        self.page = page;
        let ui = shell.ui();
        let view = ui.global::<PonView>();
        view.set_firing(false);
        view.set_tapped(false);
        let key = |bit| crate::input::bind_cap(shell.bindings.key(bit));
        view.set_key_trance(key(keys::R).into());
        view.set_key_a(key(keys::A).into());
        view.set_key_b(key(keys::B).into());
        view.set_key_custom(format!("{} / {}", key(keys::L), key(keys::R)).into());
        self.message = SharedString::default();
        self.pending.clear();
        self.edges = 0;
        self.held = doja_controls::held(shell);
        if page == Page::Replays {
            self.load_recordings(shell);
        }
        shell.set_watching_replay(self.playback.is_some());
        self.sync(shell);
        let (id, index) = match page {
            Page::Folder => self.editor_focus(),
            Page::Custom => self.first_choice(shell),
            Page::Battle => ("pon.chip", 0),
            Page::Hub if !shell.scale.phone => (
                "pon.build",
                self.library
                    .visible(shell)
                    .iter()
                    .position(|&i| i == self.library.data.chosen)
                    .unwrap_or(0),
            ),
            Page::Hub => ("pon.pick", 0),
            Page::Setup => ("pon.setup.opponent", 0),
            Page::Replays if !self.recordings.rows.is_empty() => ("list", self.recordings.chosen),
            Page::Room => ("pon.back", 0),
            Page::Result => ("pon.back", 0),
            Page::Playback if self.playback.is_some() => ("pon.pause", 0),
            Page::Playback => ("pon.watch.settings", 0),
            _ => ("back", 0),
        };
        shell.nav.focus(id, index as i32);
    }

    fn sync(&self, shell: &Shell) {
        let ui = shell.ui();
        let view = ui.global::<PonView>();
        let lon = shell.game() == Some("exelon");
        view.set_lon(lon);
        view.set_battle_menu(self.menu);
        view.set_practice(self.practice.is_some());
        view.set_page(self.page);
        view.set_loaded(self.assets.is_some());
        view.set_note(self.message.clone());
        view.set_stamp("".into());
        view.set_selected(-1);
        view.set_code(code_shown(&self.code).into());
        view.set_left("".into());
        view.set_right("".into());
        view.set_gauge(0.);
        view.set_chip("".into());
        view.set_watching(self.watch.is_some());
        view.set_watch_finished(self.watch.as_ref().is_some_and(Watch::finished));
        view.set_watch_has_replay(!matches!(self.spectator.last, Watched::Empty));
        view.set_watch_saved(matches!(self.spectator.last, Watched::Saved));
        view.set_watch_save_failed(matches!(
            self.spectator.last,
            Watched::Complete { failed: true, .. }
        ));
        view.set_watch_hide_hp(self.spectator.hide_hp);
        view.set_watch_chip_side(self.spectator.chip_side);
        view.set_rematch(self.room.is_some() || self.practice.is_some());
        if let Some(r) = &self.room {
            let (local, remote) = r.rematch_status();
            view.set_requested(local);
            view.set_offered(remote);
        } else {
            view.set_requested(false);
            view.set_offered(false);
        }
        if self.page == Page::Room {
            self.sync_room(shell);
        }
        view.set_subtitle(match self.page {
            Page::Folder => view.get_folder_title(),
            Page::Playback if self.watch.is_some() => view.get_watch_title(),
            Page::Replays | Page::Playback => view.get_replay_title(),
            Page::Custom => view.get_custom_title(),
            Page::Battle if self.practice.is_some() => view.get_training(),
            _ => if lon { "EXELoN" } else { "EXEPoN" }.into(),
        });
        let Some(a) = &self.assets else {
            view.set_note(view.get_invalid());
            view.set_scene(Default::default());
            return;
        };
        if matches!(
            self.page,
            Page::Hub | Page::Folder | Page::Room | Page::Setup
        ) {
            self.library.sync(shell, a, &view);
            view.set_dummy(self.dummy);
            view.set_opponent(
                self.opponent
                    .and_then(|i| self.library.data.folders.get(i))
                    .unwrap_or_else(|| self.library.current())
                    .name
                    .clone()
                    .into(),
            );
            view.set_speed(["1×", "½×", "2×"][self.speed].into());
            view.set_music(
                self.music
                    .get(self.track)
                    .map_or("—", |m| m.1.as_str())
                    .into(),
            );
        }
        view.set_rows(ModelRc::default());
        view.set_enabled(ModelRc::default());
        if self.page == Page::Folder {
            self.sync_folder(shell, a, &view);
            return;
        }
        let game = self.game();
        if game.is_some() {
            view.set_scene(a.scene(game, self.tick));
        }
        if let Some(g) = game {
            let [left, right] = g.duel().hp();
            let forms = g.duel().forms();
            let status = |side: usize| {
                let f = forms[side];
                if f.element == 0 {
                    return String::new();
                }
                format!("{} ×{}", FORM_NAMES[f.element as usize], f.turns)
            };
            view.set_left(format!("1P   {left}  {}", status(0)).into());
            view.set_right(format!("{}  {right}   2P", status(1)).into());
            view.set_gauge(f32::from(g.gauge()) / f32::from(GAUGE_MAX));
            let p = self.player;
            let (charges, _) = g.duel().charges();
            let full = forms[p].charge_ticks();
            view.set_charge(f32::from(charges[p]) / f32::from(full));
            if self.watch.is_some() {
                let side = self.spectator.chip_side as usize;
                if let Some(Some(id)) = g.duel().next_chips().get(side) {
                    view.set_chip(format!("{}P   {}", side + 1, a.name(*id)).into());
                }
            } else if let Some(id) = g.duel().next_chips()[p] {
                view.set_chip(a.name(id).into());
            }
            if self.page == Page::Custom {
                let sel = &g.selections()[p];
                let mut rows = vec![];
                let mut enabled = vec![];
                for (i, c) in sel.hand.slots().iter().enumerate() {
                    let n = sel.order().iter().position(|&j| j == i);
                    let text = c.map_or_else(
                        || "—".to_string(),
                        |c| {
                            if sel.trance() && (sel.order().is_empty() || n == Some(0)) {
                                let element = a.rules.catalog().lookup(c).unwrap().element as usize;
                                if let Some(name) =
                                    FORM_NAMES.get(element).filter(|s| !s.is_empty())
                                {
                                    return format!("◆ {name}  {}", a.chip(c));
                                }
                            }
                            a.chip(c)
                        },
                    );
                    rows.push(
                        n.map_or(text.clone(), |j| format!("{}. {text}", j + 1))
                            .into(),
                    );
                    enabled.push(sel.can_pick(i));
                }
                view.set_rows(model(rows));
                view.set_enabled(model(enabled));
                let preview = sel.preview(g.programs());
                let supported = preview.iter().all(|&id| a.rules.supports(id));
                view.set_can_trance(sel.can_trance());
                view.set_trance(sel.trance());
                view.set_can_confirm(
                    !sel.ready() && supported && (!sel.trance() || !sel.order().is_empty()),
                );
                view.set_can_undo(!sel.ready() && (sel.trance() || !sel.order().is_empty()));
                view.set_can_add(if lon {
                    sel.can_shuffle()
                } else {
                    sel.can_add()
                });
                view.set_shuffles(forms[p].shuffles.into());
                if sel.ready() {
                    view.set_note(view.get_ready());
                } else if sel.trance() && sel.order().is_empty() {
                    view.set_note(view.get_sacrifice());
                } else if !supported {
                    view.set_note(view.get_unsupported());
                } else {
                    view.set_note(
                        format!(
                            "{}P    {} / 5   {}",
                            p + 1,
                            sel.order().len(),
                            preview
                                .into_iter()
                                .map(|id| a.name(id))
                                .collect::<Vec<_>>()
                                .join(" › ")
                        )
                        .into(),
                    );
                }
                let key = |bit| crate::input::bind_cap(shell.bindings.key(bit));
                view.set_stamp(
                    format!("{} → OK     × {}", key(keys::START), sel.hand.remaining()).into(),
                );
            } else if let Phase::Finished(winner) = g.phase()
                && self.room.as_ref().is_none_or(Room::done)
            {
                debug_assert!(
                    self.room
                        .as_ref()
                        .is_none_or(|r| r.outcome() == Some(winner))
                );
                let who = if winner == Outcome::Left { 1 } else { 2 };
                view.set_note(format!("{}  {who}P    {}", view.get_win(), self.message).into());
            } else if self.page == Page::Battle {
                view.set_note(
                    format!(
                        "{}P    •    CUSTOM   {}%",
                        p + 1,
                        u32::from(g.gauge()) * 100 / 128
                    )
                    .into(),
                );
            }
        }
        if let Some(room) = &self.room {
            view.set_stamp(room.info().into());
        }
        if let Some(pb) = &self.playback {
            view.set_paused(pb.paused);
            let clock = |n| crate::screens::replays::clock(FRAME * n, false);
            view.set_stamp(
                format!(
                    "{} / {}",
                    clock(pb.cursor as u32),
                    clock(pb.rows.len() as u32)
                )
                .into(),
            );
            if !matches!(pb.game.phase(), Phase::Finished(_)) {
                view.set_note(if pb.game.phase() == Phase::Custom {
                    view.get_custom_title()
                } else {
                    view.get_replay_title()
                });
            }
        }
    }

    fn start(&mut self, shell: &mut Shell) {
        let Some(a) = &self.assets else { return };
        let trying_draft = self.page == Page::Folder || self.trying_draft;
        let build = if trying_draft {
            let Some(draft) = self.editor.build(a) else {
                self.message = shell.ui().global::<PonView>().get_illegal();
                self.sync(shell);
                return;
            };
            draft
        } else {
            a.build.clone()
        };
        let opp = self
            .opponent
            .and_then(|i| self.library.data.folders.get(i))
            .and_then(|b| doja_compat::pon::session::Build::decode(&a.rules, &b.build));
        if self.opponent.is_some() && opp.is_none() {
            self.opponent = None;
            if !trying_draft {
                self.enter(shell, Page::Hub);
            }
            self.message = shell.ui().global::<PonView>().get_reset();
            self.sync(shell);
            return;
        }
        let builds = [build.clone(), opp.unwrap_or(build)];
        let seeds = [
            getrandom::u64().unwrap_or(721),
            getrandom::u64().unwrap_or(722),
        ];
        let Ok(game) = a.rules.start(builds.clone(), seeds) else {
            return;
        };
        self.tape = Some(Tape::new(&a.rules, &builds, seeds));
        shell.set_screen_bgm_override(self.music.get(self.track).map(|m| m.0.clone()));
        self.trying_draft = trying_draft;
        self.practice = Some(game);
        self.player = 0;
        self.due = None;
        shell.stay_awake = true;
        self.enter(shell, Page::Custom);
    }

    fn finish(&mut self, shell: &mut Shell) {
        if self.page == Page::Result {
            return;
        }
        self.enter(shell, Page::Result);
        if let Some(tape) = self.tape.take() {
            let ui = shell.ui();
            let view = ui.global::<PonView>();
            self.message = if tape.save(&crate::paths::replays()).is_ok() {
                view.get_saved()
            } else {
                view.get_write_error()
            };
        }
        shell.stay_awake = false;
        self.sync(shell);
    }

    fn first_choice(&self, shell: &Shell) -> (&'static str, usize) {
        if let Some(game) = self.game() {
            let sel = &game.selections()[self.player];
            if let Some(i) = (0..sel.hand.slots().len()).find(|&i| sel.can_pick(i)) {
                return ("pon.row", i);
            }
        }
        let ui = shell.ui();
        let view = ui.global::<PonView>();
        if !view.get_can_confirm() && view.get_can_undo() {
            ("pon.undo", 0)
        } else {
            ("pon.confirm", 0)
        }
    }

    fn toggle_menu(&mut self, shell: &mut Shell) {
        self.menu = !self.menu;
        self.edges = 0;
        self.held = 0;
        self.pending.clear();
        let ui = shell.ui();
        let v = ui.global::<PonView>();
        v.set_battle_menu(self.menu);
        v.set_tapped(false);
        v.set_firing(false);
        if self.practice.is_some() {
            self.due = None;
        }
        if self.menu {
            shell
                .nav
                .open("pon.menu.", crate::nav::Key::new("pon.menu.resume", 0));
        } else {
            shell.nav.close("pon.menu.");
        }
    }

    fn gba(&mut self, shell: &mut Shell, bit: u16, repeat: bool) -> bool {
        if self.menu {
            return false;
        }
        if self.page == Page::Battle && bit == keys::START {
            if !repeat {
                self.toggle_menu(shell);
            }
            return true;
        }
        if bit == 0 {
            return false;
        }
        match self.page {
            Page::Battle => {
                if !repeat {
                    self.edges |= bit;
                }
            }
            Page::Custom
                if bit == keys::R && !repeat && shell.ui().global::<PonView>().get_can_trance() =>
            {
                self.activate(shell, "pon.trance", 0)
            }
            Page::Custom => match doja_controls::custom(bit, repeat) {
                Some(Custom::Move(dir)) => {
                    shell.nav.go(&shell.ui(), dir);
                }
                Some(Custom::Choose) => {
                    if let Some(key) = shell.nav.requested_focus().cloned()
                        && matches!(
                            key.id.as_str(),
                            "pon.trance" | "pon.row" | "pon.undo" | "pon.add" | "pon.confirm"
                        )
                    {
                        self.activate(shell, &key.id, key.index);
                    }
                }
                Some(Custom::Undo) => self.activate(shell, "pon.undo", 0),
                Some(Custom::JumpToOk) => {
                    if shell.ui().global::<PonView>().get_can_confirm() {
                        shell.nav.focus("pon.confirm", 0);
                    }
                }
                None => {}
            },
            _ => return false,
        }
        true
    }

    // A stalled room has not consumed an input. Keep taps, but sample the
    // current held state again when the simulation can advance.
    fn command(&self) -> Control {
        if self.page != Page::Battle {
            return self.pending.front().copied().unwrap_or(Control::Wait);
        }
        let edges = self.edges;
        if edges & (keys::L | keys::R) != 0
            && self.game().is_some_and(|game| game.gauge() == GAUGE_MAX)
        {
            return Control::Custom;
        }
        let direction = [
            (keys::UP, Direction::Up),
            (keys::DOWN, Direction::Down),
            (keys::LEFT, Direction::Left),
            (keys::RIGHT, Direction::Right),
        ]
        .into_iter()
        .find_map(|(key, dir)| (edges & key != 0).then_some(dir));
        Control::Play(Command {
            direction,
            buster_held: (self.held | edges) & keys::B != 0,
            use_chip: edges & keys::A != 0,
        })
    }

    fn connect(&mut self, shell: &mut Shell, id: &str) -> Result<(), NetError> {
        let a = self.assets.as_ref().ok_or(NetError::Unavailable)?;
        if id != "pon.host" && self.code.len() != saito_signaling::CODE_LENGTH {
            return Err(NetError::InvalidCode);
        }
        let net = Net::resolve(&shell.settings.signaling_server);
        let server = net.server.ok_or(NetError::Unavailable)?;
        if id == "pon.watch" {
            self.watch = Some(Watch::connect(&server, &self.code)?);
            shell.set_spectating(true);
        } else {
            let guest = id == "pon.join";
            let link = if guest {
                saito_rtc::Link::join_room(&server, &self.code, net.config)?
            } else {
                saito_rtc::Link::create_room(&server, net.config)
            };
            let room = Room::new(link, a.rules.clone(), a.build.clone(), guest)?;
            self.player = room.slot();
            self.room = Some(room);
        }
        shell.stay_awake = true;
        self.close_browser(shell);
        self.enter(shell, Page::Room);
        Ok(())
    }

    fn disconnected(&mut self, shell: &mut Shell, why: NetError) {
        log::warn!("DoJa room closed: {why:?}");
        let return_game = self.browser.return_game.take();
        if self.menu {
            self.toggle_menu(shell);
        }
        if self.page != Page::Hub {
            self.back(shell);
        }
        let ui = shell.ui();
        let v = ui.global::<PonView>();
        self.message = match why {
            NetError::WatchClosed(true) => ui.global::<saito_ui::PlayView>().get_watch_disabled(),
            NetError::WatchClosed(false) => {
                ui.global::<saito_ui::PlayView>().get_watch_room_closed()
            }
            NetError::Incompatible | NetError::BadBuild => v.get_bad_rules(),
            _ => v.get_disconnected(),
        };
        if let Some(game) = return_game {
            shell.return_from_watch(game, Some(self.message.to_string()));
        }
        self.sync(shell);
    }

    fn save_watched(&mut self, shell: &mut Shell) {
        use crate::sound::Cue;
        let Watched::Complete { tape, failed } = &mut self.spectator.last else {
            return;
        };
        // Keep the unsealed tape for a retry if writing the copy fails.
        if tape.clone().save(&crate::paths::replays()).is_ok() {
            self.spectator.last = Watched::Saved;
            shell.nav.focus("pon.watch.settings", 0);
            shell.sound.play(Cue::Pick);
        } else {
            *failed = true;
            shell.sound.play(Cue::Refused);
        }
        self.sync(shell);
    }

    fn close_watch(&mut self, shell: &mut Shell) {
        let ui = shell.ui();
        let play = ui.global::<saito_ui::PlayView>();
        if self.room.is_some() || self.watch.is_some() {
            play.set_spectators(0);
        }
        if let Some(mut watch) = self.watch.take() {
            watch.close();
            self.spectator = Spectator::default();
            play.set_watch_delay(0);
            play.set_watch_live_state(0);
        }
    }

    fn record_confirmed(&mut self) {
        if let Some(room) = &mut self.room
            && let Some(tape) = &mut self.tape
        {
            for pair in room.drain_confirmed() {
                tape.push(pair);
            }
        }
    }

    fn poll(&mut self, shell: &mut Shell, now: Instant) -> Result<(), NetError> {
        let Some(a) = &self.assets else {
            return Ok(());
        };
        if let Some(watch) = &mut self.watch {
            let previous = watch.stream.set;
            let complete = watch.finished();
            let setup = watch.poll(&a.rules, now)?;
            let ui = shell.ui();
            let play = ui.global::<saito_ui::PlayView>();
            play.set_watch_live_state(watch.live_state(now));
            play.set_watch_delay(watch.room.as_ref().map_or(0, |r| r.meta.delay_secs.into()));
            play.set_spectators(watch.room.as_ref().map_or(0, |r| r.spectators as i32));
            if let Some(setup) = setup {
                if !complete || watch.stream.set != previous.wrapping_add(1).max(1) {
                    self.spectator.last = Watched::Empty;
                }
                self.tape = Some(Tape::new(&a.rules, &setup.builds, setup.seeds));
                self.viewed = Some(
                    a.rules
                        .start(setup.builds, setup.seeds)
                        .map_err(|_| NetError::BadBuild)?,
                );
                self.due = None;
                shell.stay_awake = true;
                self.enter(shell, Page::Playback);
            }
        } else if let Some(room) = &mut self.room {
            if !room.guest()
                && room.broadcast.is_none()
                && let Some(code) = room.code()
                && let Some(server) = Net::resolve(&shell.settings.signaling_server).server
            {
                let visibility = Play::remembered_spectate_visibility(shell);
                room.broadcast = Some(Broadcast::new(
                    &server,
                    code,
                    if shell.settings.name.trim().is_empty() {
                        "1P"
                    } else {
                        &shell.settings.name
                    },
                    visibility,
                    Play::remembered_spectate_delay(shell),
                    a.rules.game(),
                ));
            }
            let before = room.code().map(str::to_owned);
            let setup = room.poll(now)?;
            if let Some(setup) = setup {
                debug_assert_eq!(room.setup(), Some(&setup));
                self.tape = Some(Tape::new(&a.rules, &setup.builds, setup.seeds));
                self.due = None;
                self.enter(shell, Page::Custom);
            } else if self.page == Page::Room && room.code() != before.as_deref() {
                self.sync(shell);
            }
            self.record_confirmed();
            if self.room.as_ref().is_some_and(Room::done) {
                self.finish(shell);
            }
        }
        Ok(())
    }

    fn step(&mut self, shell: &mut Shell, now: Instant) {
        self.tick = self.tick.wrapping_add(1);
        if let Some(pb) = &mut self.playback {
            if pb.paused {
                return;
            }
            pb.advance();
            self.sync(shell);
            return;
        }
        if let (Some(watch), Some(game)) = (&mut self.watch, &mut self.viewed) {
            if let Some(tape) = &mut self.tape
                && watch.tick(game, |pair| tape.push(pair))
            {
                // Stay on the live page for rematches. Player results auto-save.
                if watch.finished() {
                    self.spectator.last =
                        self.tape
                            .take()
                            .map_or(Watched::Empty, |tape| Watched::Complete {
                                tape,
                                failed: false,
                            });
                }
                self.sync(shell);
            }
            return;
        }
        let selection = self
            .game()
            .filter(|g| g.phase() == Phase::Custom)
            .map(|g| g.selections()[self.player].clone());
        let control = self.command();
        if let Some(room) = &mut self.room {
            match room.tick(control, now) {
                Err(e) => return self.disconnected(shell, e),
                Ok(false) => return,
                Ok(true) => self.record_confirmed(),
            }
        }
        self.edges = 0;
        self.pending.pop_front();
        if let Some(game) = self.practice.as_mut() {
            let other = if self.dummy {
                if game.phase() == Phase::Custom {
                    Control::Confirm
                } else {
                    Control::Wait
                }
            } else {
                practice_input(game, self.tick)
            };
            let pair = [control, other];
            if let Some(t) = &mut self.tape {
                t.push(pair);
            }
            game.step(pair);
        }
        if let Some(game) = self.game() {
            match game.phase() {
                Phase::Finished(_) if self.room.as_ref().is_some_and(|r| !r.done()) => {
                    self.sync(shell)
                }
                Phase::Finished(_) => self.finish(shell),
                Phase::Custom if self.page != Page::Custom => self.enter(shell, Page::Custom),
                Phase::Battle if self.page != Page::Battle => self.enter(shell, Page::Battle),
                Phase::Custom if selection.as_ref() == Some(&game.selections()[self.player]) => {}
                Phase::Custom => {
                    let sel = &game.selections()[self.player];
                    self.sync(shell);
                    if let Some(previous) = selection.as_ref()
                        && !sel.ready()
                        && previous.order().len() == sel.order().len() + 1
                        && let Some(&slot) = previous.order().last()
                        && sel.can_pick(slot)
                    {
                        // Undo can re-enable a chip after the cursor moved to OK.
                        shell.nav.focus("pon.row", slot as i32);
                    } else if !sel.ready()
                        && shell.nav.requested_focus().is_some_and(|key| {
                            (key.id == "pon.trance" && !sel.can_trance())
                                || (key.id == "pon.confirm"
                                    && sel.trance()
                                    && sel.order().is_empty())
                                || (key.id == "pon.row" && !sel.can_pick(key.index as usize))
                                || (key.id == "pon.add"
                                    && !shell.ui().global::<PonView>().get_can_add())
                                || (key.id == "pon.undo"
                                    && !shell.ui().global::<PonView>().get_can_undo())
                        })
                    {
                        let (id, index) = self.first_choice(shell);
                        shell.nav.focus(id, index as i32);
                    }
                }
                _ => self.sync(shell),
            }
        }
    }
}

// A sparring partner that uses exactly the same controls as a player.
// Record its choices so a later CPU change cannot affect old replays.
fn practice_input(g: &Session, tick: usize) -> Control {
    if g.phase() == Phase::Custom {
        let sel = &g.selections()[1];
        return if sel.order().is_empty() && sel.can_pick(0) {
            Control::Pick(0)
        } else {
            Control::Confirm
        };
    }
    let cells = g
        .last()
        .map(|u| u.frames.map(|f| f.cell.coordinates()))
        .unwrap_or([[1, 1], [4, 1]]);
    let direction = if tick.is_multiple_of(15) {
        match cells[0][1].cmp(&cells[1][1]) {
            std::cmp::Ordering::Less => Some(Direction::Up),
            std::cmp::Ordering::Greater => Some(Direction::Down),
            _ if cells[1][0] > 3 => Some(Direction::Left),
            _ => None,
        }
    } else {
        None
    };
    Control::Play(Command {
        direction,
        buster_held: matches!(tick % 100, 0..=44 | 59..=61 | 79..=81),
        use_chip: tick.is_multiple_of(40),
    })
}

impl Screen for Pon {
    fn main(&self) -> &'static str {
        "pon.build"
    }
    fn enter_listed_room(
        &mut self,
        shell: &mut Shell,
        code: String,
        action: RoomAction,
        from: String,
    ) {
        self.code = code;
        let watch = action == RoomAction::Watch;
        if let Err(e) = self.connect(shell, if watch { "pon.watch" } else { "pon.join" }) {
            self.disconnected(shell, e);
            if self.browser.directory.is_open() {
                self.sync_browser(shell);
            }
            if watch && !from.is_empty() {
                shell.return_from_watch(from, Some(self.message.to_string()));
            }
        } else if watch && !from.is_empty() {
            self.browser.return_game = Some(from);
        }
    }
    fn answered(&mut self, shell: &mut Shell, tag: &str, choice: usize) {
        if self.page == Page::Folder && crate::screens::builds::editor::cleared(tag, choice) {
            return self.clear_folder(shell);
        }
        match tag {
            "replays" => self.page = Page::Replays,
            "pon.delete" => self.delete_folder(shell, choice),
            "pon.delete-replay" => self.delete_recording(shell, choice),
            _ => {}
        }
    }
    fn show(&mut self, shell: &mut Shell) {
        if !shell.pon_section() {
            shell.go(ScreenId::Menu);
            return;
        }
        shell.lock_game(true);
        if self.assets.is_none() {
            let loaded = super::load(shell);
            if let Some((a, reset)) = loaded {
                self.library.load(shell, &a);
                self.music = crate::music::catalog(&shell.games)
                    .into_iter()
                    .filter(|m| m.looping && m.game == a.rules.game().id())
                    .map(|m| (m.key, crate::music::track_title(&m.game, &m.song)))
                    .collect();
                self.assets = Some(a);
                self.enter(shell, self.page);
                if reset {
                    self.message = shell.ui().global::<PonView>().get_reset();
                }
            } else {
                // The menu can request Replays before the battle data is loaded.
                // Keep the resource error visible instead of mounting the shared list.
                self.page = Page::Hub;
            }
        }
        self.sync(shell);
    }

    fn hide(&mut self, shell: &mut Shell) {
        if self.page == Page::Folder {
            self.close_folder_sheet(shell);
            shell.ui().global::<saito_ui::Drag>().invoke_end();
        }
        self.close_browser(shell);
        self.close_sheet(shell);
        if self.menu {
            self.toggle_menu(shell);
        }
        self.close_watch(shell);
        if let Some(b) = self.room.as_mut().and_then(|r| r.broadcast.as_mut()) {
            b.close();
        }
        shell.set_screen_bgm_override(None);
        shell.set_watching_replay(false);
        shell.set_spectating(false);
        shell.lock_game(false);
        shell.stay_awake = false;
        *self = Self::default();
        shell.ui().global::<PonView>().set_over_stage(false);
        shell.ui().global::<PonView>().set_scene(Default::default());
    }

    fn back(&mut self, shell: &mut Shell) -> bool {
        if self.menu {
            self.toggle_menu(shell);
            return true;
        }
        if self.browser.directory.is_open() {
            self.close_browser(shell);
            return true;
        }
        if self.recordings.sheet {
            self.close_sheet(shell);
            return true;
        }
        if self.page == Page::Hub {
            if self.library.search_open {
                self.activate(shell, "pon.search.close", 0);
                return true;
            }
            return false;
        }
        if self.page == Page::Folder && self.folder_back(shell) {
            return true;
        }
        let page = if self.playback.is_some() && self.page == Page::Playback {
            Page::Replays
        } else if self.trying_draft {
            Page::Folder
        } else {
            Page::Hub
        };
        self.trying_draft = false;
        if self.page == Page::Folder {
            self.restore_build(shell);
        }
        shell.set_screen_bgm_override(None);
        shell.set_spectating(false);
        if let Some(room) = &mut self.room
            && let Some(bc) = &mut room.broadcast
        {
            bc.close();
        }
        self.close_watch(shell);
        self.room = None;
        self.viewed = None;
        self.practice = None;
        self.playback = None;
        self.tape = None;
        self.player = 0;
        shell.stay_awake = false;
        self.enter(shell, page);
        if let Some(game) = self.browser.return_game.take() {
            shell.return_from_watch(game, None);
        }
        true
    }

    fn activate(&mut self, shell: &mut Shell, id: &str, index: i32) {
        if self.browser.directory.is_open() {
            return self.browser_action(shell, id, index);
        }
        if self.watch.is_some() {
            match id {
                "pon.back" | "pon.watch.leave" => {
                    self.back(shell);
                }
                "pon.menu.resume" if self.menu => self.toggle_menu(shell),
                "pon.watch.settings" if !self.menu && self.page == Page::Playback => {
                    self.toggle_menu(shell)
                }
                "pon.watch.save" if !self.menu => self.save_watched(shell),
                _ => {}
            }
            return;
        }
        if self.menu {
            match id {
                "pon.menu.resume" => self.toggle_menu(shell),
                "pon.menu.restart" if self.practice.is_some() => self.start(shell),
                "pon.menu.leave" => {
                    self.toggle_menu(shell);
                    self.back(shell);
                }
                _ => {}
            }
            return;
        }
        if self.page == Page::Replays {
            return self.replay_action(shell, id, index);
        }
        if id == "pon.back" {
            self.back(shell);
            return;
        }
        let ui = shell.ui();
        let view = ui.global::<PonView>();
        self.message = SharedString::default();
        if self.page == Page::Folder {
            return self.folder_activate(shell, id, index);
        }
        let Some(a) = self.assets.as_mut() else {
            return;
        };
        match (self.page, id) {
            (Page::Hub, "pon.host") => {
                self.code.clear();
                if let Err(e) = self.connect(shell, id) {
                    self.disconnected(shell, e);
                }
                return;
            }
            (Page::Hub, "pon.browse") => return self.open_browser(shell),
            (Page::Room, _) => return self.lobby_action(shell, id),
            (Page::Hub, "pon.practice") | (Page::Setup, "pon.start") => return self.start(shell),
            (Page::Hub, "pon.setup") => return self.enter(shell, Page::Setup),
            (Page::Setup, "pon.setup.mode") => self.dummy = !self.dummy,
            (Page::Setup, "pon.setup.speed") => self.speed = (self.speed + 1) % 3,
            (Page::Setup, "pon.setup.music") if !self.music.is_empty() => {
                return shell.pick(
                    id,
                    0,
                    self.music.iter().map(|m| m.1.clone()).collect(),
                    self.track,
                );
            }
            (Page::Setup, "pon.setup.opponent") | (Page::Hub, "pon.pick") => {
                let l = &self.library.data;
                return shell.pick(
                    id,
                    0,
                    l.folders.iter().map(|f| f.name.clone()).collect(),
                    if self.page == Page::Hub {
                        l.chosen
                    } else {
                        self.opponent.unwrap_or(l.chosen)
                    },
                );
            }
            (Page::Hub, "pon.build") => {
                if let Some(&i) = self.library.visible(shell).get(index as usize) {
                    self.select_build(shell, i);
                }
                return;
            }
            (Page::Hub, "pon.search.open" | "pon.search.close") => {
                self.library.search_open = id == "pon.search.open";
                self.library.query.clear();
                shell.nav.focus(
                    if self.library.search_open {
                        "pon.search"
                    } else {
                        "pon.build"
                    },
                    if self.library.search_open {
                        0
                    } else {
                        self.library.data.chosen as i32
                    },
                );
            }
            (Page::Hub, "pon.duplicate") => return self.duplicate(shell),
            (Page::Hub, "pon.delete") => return self.confirm_delete(shell),
            (Page::Hub, "pon.edit" | "pon.new") => return self.edit_folder(shell, id == "pon.new"),
            (Page::Battle, "pon.menu") => return self.toggle_menu(shell),
            (Page::Result, "pon.rematch") => {
                if let Some(r) = &mut self.room {
                    r.rematch();
                    view.set_requested(true);
                } else if self.practice.is_some() {
                    return self.start(shell);
                }
                return;
            }
            (Page::Hub, "pon.replays") => return self.enter(shell, Page::Replays),
            (Page::Custom, _) if self.pending.len() < 8 => {
                let c = match id {
                    "pon.row" if (0..10).contains(&index) => Control::Pick(index as u8),
                    "pon.undo" => Control::Undo,
                    "pon.confirm" => Control::Confirm,
                    "pon.add" if a.rules.game() == doja_compat::Game::Lon => Control::Shuffle,
                    "pon.add" => Control::Add,
                    "pon.trance" => Control::Trance,
                    _ => return,
                };
                self.pending.push_back(c);
            }
            (Page::Battle, _) => {
                self.edges |= match id {
                    "pon.chip" => keys::A,
                    "pon.fire" => keys::B,
                    "pon.custom" => keys::L,
                    "pon.up" => keys::UP,
                    "pon.down" => keys::DOWN,
                    "pon.left" => keys::LEFT,
                    "pon.right" => keys::RIGHT,
                    _ => 0,
                };
            }
            (Page::Playback, _) => {
                let Some(pb) = &mut self.playback else { return };
                match id {
                    "pon.rewind" => pb.seek(pb.cursor.saturating_sub(81)),
                    "pon.skip" => pb.seek(pb.cursor + 81),
                    "pon.pause" => {
                        if pb.cursor == pb.rows.len()
                            || matches!(pb.game.phase(), Phase::Finished(_))
                        {
                            pb.seek(0);
                        }
                        pb.paused = !pb.paused;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        self.sync(shell);
    }

    fn focused(&mut self, shell: &mut Shell, id: &str, index: i32) {
        if self.page == Page::Replays && id == "list" {
            return self.select_recording(shell, index);
        }
        if self.page == Page::Hub
            && id == "pon.build"
            && !self.browser.directory.is_open()
            && let Some(&i) = self.library.visible(shell).get(index as usize)
        {
            return self.select_build(shell, i);
        }
        if self.page == Page::Folder {
            self.folder_focus(shell, id, index as usize);
        }
    }

    fn hovered(&mut self, shell: &mut Shell, id: &str, index: i32, on: bool) {
        if self.page == Page::Folder && matches!(id, "slot" | "lib.rows") {
            self.folder_hover(shell, id, index as usize, on);
        }
    }

    fn route(&mut self, shell: &mut Shell, action: Action) -> bool {
        self.page == Page::Folder && self.editor.tab == 1 && self.folder_route(shell, action)
    }

    fn submitted(&mut self, shell: &mut Shell, id: &str, _: i32) {
        if self.page == Page::Folder && id == "lib.search" && !self.library.rows.is_empty() {
            shell.nav.focus("lib.rows", 0);
        }
    }

    fn edit(&mut self, shell: &mut Shell, id: &str, _: i32, text: &str, _: bool) {
        let clean = || crate::builds::search::clean_search_query(text);
        match id {
            "rooms.code" if self.browser.directory.is_open() => {
                self.code = code_typed(text);
                #[cfg(gp_editor)]
                {
                    self.browser.pending = None;
                }
                self.message = Default::default();
                return self.sync_browser(shell);
            }
            "pon.name" => {
                self.library.draft = text.chars().filter(|c| !c.is_control()).take(32).collect()
            }
            "lib.search" if self.page == Page::Folder => {
                self.library.chips = clean();
                return self.refresh_catalog(shell);
            }
            "pon.search" => {
                self.library.query = clean();
                shell.nav.list_to_top(&shell.ui(), "pon.build");
            }
            "search" if self.page == Page::Replays => {
                self.recordings.query = clean();
                self.load_recordings(shell);
                shell.nav.list_to_top(&shell.ui(), "list");
                return;
            }
            _ => return,
        }
        self.sync(shell);
    }

    fn step(&mut self, shell: &mut Shell, id: &str, _: i32, by: i32) {
        if self.watch.is_some() && self.menu {
            match id {
                "pon.menu.hp" => self.spectator.hide_hp = !self.spectator.hide_hp,
                "pon.menu.chip" => {
                    self.spectator.chip_side = (self.spectator.chip_side + by).rem_euclid(3)
                }
                _ => return,
            }
            self.sync(shell);
            return;
        }
        if self.page == Page::Folder && id == "lib.sort" {
            self.library
                .controls
                .step(by, shell.ui().global::<saito_ui::FolderView>().get_sorts());
            self.refresh_catalog(shell);
        }
    }

    fn choose(&mut self, shell: &mut Shell, id: &str, index: i32, choice: i32) {
        if self.watch.is_some() {
            return;
        }
        if self.page == Page::Folder {
            return self.folder_choose(shell, id, index, choice);
        }
        let i = choice as usize;
        match id {
            "pon.pick" => return self.select_build(shell, i),
            "pon.setup.opponent" if i < self.library.data.folders.len() => self.opponent = Some(i),
            "pon.setup.music" if i < self.music.len() => self.track = i,
            _ => return,
        }
        self.sync(shell);
    }
    fn shortcut(&mut self, shell: &mut Shell, key: &KeyPress) -> bool {
        if self.browser.directory.is_open() || key.repeat {
            return false;
        }
        match (self.page, key.code) {
            (Page::Hub, KeyCode::KeyF) if !shell.scale.phone => {
                self.activate(shell, "pon.search.open", 0)
            }
            (Page::Folder, _) => return self.folder_shortcut(shell, key),
            (Page::Room, KeyCode::KeyC) => self.activate(shell, "wait.copy", 0),
            _ => return false,
        }
        true
    }
    fn action(&mut self, shell: &mut Shell, action: Action) -> bool {
        if self.page == Page::Folder && matches!(action, Action::Previous | Action::Next) {
            if shell.ui().global::<saito_ui::FolderView>().get_sheet() {
                return false;
            }
            let by = if action == Action::Previous { -1 } else { 1 };
            self.editor_tab(shell, (self.editor.tab + by).rem_euclid(3));
            return true;
        }
        if self.page == Page::Folder
            && self.editor.tab == 1
            && shell.nav.focused().is_some_and(|k| k.id == "slot")
        {
            match action {
                Action::Alternate => self.folder_activate(shell, "pon.reg", 0),
                Action::Delete => self.folder_activate(shell, "lib.remove", 0),
                _ => return false,
            }
            return true;
        }
        if self.browser.directory.is_open() || action != Action::Delete {
            return false;
        }
        match self.page {
            Page::Hub
                if shell
                    .nav
                    .focused()
                    .is_some_and(|k| matches!(k.id.as_str(), "pon.build" | "pon.pick")) =>
            {
                self.confirm_delete(shell)
            }
            Page::Replays => self.replay_action(shell, "delete", 0),
            _ => return false,
        }
        true
    }
    fn claim(&mut self, shell: &mut Shell, action: Action) -> bool {
        if self.menu {
            return false;
        }
        if self.page == Page::Battle && action == Action::Back {
            self.toggle_menu(shell);
            return true;
        }
        match self.page {
            Page::Battle => action != Action::Back,
            Page::Playback if self.playback.is_some() => {
                let id = match action {
                    Action::Left => "pon.rewind",
                    Action::Right => "pon.skip",
                    Action::Confirm => "pon.pause",
                    _ => return false,
                };
                self.activate(shell, id, 0);
                true
            }
            _ => false,
        }
    }

    fn key(&mut self, shell: &mut Shell, key: &KeyPress) -> bool {
        if self.page == Page::Folder && self.editor.tab == 1 && !key.primary {
            let id = if crate::screens::builds::editor::clear_key(shell, key) {
                "clear"
            } else if shell.nav.focused().is_some_and(|k| k.id == "slot") {
                match key.code {
                    KeyCode::KeyR => "pon.reg",
                    KeyCode::KeyS
                        if crate::input::menu_action(key.code, key.shift, &shell.bindings)
                            .is_none() =>
                    {
                        "folder.sort"
                    }
                    _ => return false,
                }
            } else {
                return false;
            };
            if !key.repeat {
                self.folder_activate(shell, id, 0);
            }
            return true;
        }
        shell
            .bindings
            .of_key(key.code)
            .is_some_and(|bit| self.gba(shell, bit, key.repeat))
    }

    fn button(&mut self, shell: &mut Shell, button: saito_gamepad::Button) -> bool {
        self.gba(shell, shell.bindings.of_pad(button), false)
    }

    fn mouse(
        &mut self,
        shell: &mut Shell,
        button: i_slint_backend_winit::winit::event::MouseButton,
    ) -> bool {
        use i_slint_backend_winit::winit::event::MouseButton;
        if self.page == Page::Custom && !matches!(button, MouseButton::Left | MouseButton::Right) {
            return shell
                .bindings
                .of_mouse(button)
                .is_some_and(|bit| self.gba(shell, bit, false));
        }
        if self.menu
            || self.page != Page::Battle
            || (matches!(button, MouseButton::Left | MouseButton::Right)
                && !shell.ui().global::<PonView>().get_over_stage())
            || shell.bindings.of_mouse(button).is_none()
        {
            return false;
        }
        if let Some(bit) = shell
            .keys
            .mouse(&shell.bindings, button, true, Instant::now())
        {
            self.edges |= bit;
        }
        true
    }

    fn frame(&mut self, shell: &mut Shell, now: Instant, shown: bool) {
        if !shown && self.watch.is_none() {
            return;
        }
        if self.browser.directory.is_open() {
            self.poll_browser(shell, now);
            return;
        }
        if self.page == Page::Folder {
            if !shell.scale.phone && shell.ui().global::<saito_ui::FolderView>().get_sheet() {
                self.close_folder_sheet(shell);
            }
            return;
        }
        if self.menu && self.practice.is_some() {
            return;
        }
        if self.page == Page::Result {
            let ui = shell.ui();
            let view = ui.global::<PonView>();
            if let Some(room) = self.room.as_mut() {
                match room.poll(now) {
                    Ok(Some(setup)) => {
                        self.tape = Some(Tape::new(
                            &self.assets.as_ref().unwrap().rules,
                            &setup.builds,
                            setup.seeds,
                        ));
                        self.due = None;
                        shell.stay_awake = true;
                        self.enter(shell, Page::Custom);
                    }
                    Ok(None) => {
                        let (local, remote) = room.rematch_status();
                        view.set_requested(local || !room.done());
                        view.set_offered(remote);
                    }
                    Err(_) => {
                        view.set_rematch(false);
                        self.room = None;
                    }
                }
            }
            return;
        }
        if let Err(e) = self.poll(shell, now) {
            self.disconnected(shell, e);
            return;
        }
        if self.page == Page::Room {
            self.sync_room(shell);
        }
        if !matches!(self.page, Page::Custom | Page::Battle | Page::Playback) {
            return;
        }
        let mut held = doja_controls::held(shell);
        let ui = shell.ui();
        let view = ui.global::<PonView>();
        if view.get_firing() {
            held |= keys::B;
        }
        if view.get_tapped() {
            self.edges |= keys::B;
            view.set_tapped(false);
        }
        if self.page == Page::Battle {
            self.edges |= held & !self.held;
        }
        if self.menu {
            held = 0;
            self.edges = 0;
        }
        self.held = held;
        let mut due = self.due.unwrap_or(now);
        for _ in 0..4 {
            if due > now || self.page == Page::Result {
                break;
            }
            self.step(shell, now);
            due += match (self.practice.is_some(), self.speed) {
                (true, 1) => FRAME * 2,
                (true, 2) => FRAME / 2,
                _ => FRAME,
            };
        }
        self.due = Some(if due <= now { now + FRAME } else { due });
    }
}

#[test]
fn stalled_input_keeps_taps_and_resamples_holds() {
    let mut pon = Pon {
        page: Page::Custom,
        pending: [Control::Pick(2)].into(),
        ..Default::default()
    };
    assert_eq!(pon.command(), Control::Pick(2));
    assert_eq!(pon.command(), Control::Pick(2));
    pon.pending.clear();
    use crate::pon_net::tests::{starter_build, synthetic_rules};
    let rules = synthetic_rules("JP", 50, 0);
    let build = starter_build(&rules, 500, 1);
    let mut game = rules.start([build.clone(), build], [10, 20]).unwrap();
    game.step([Control::Confirm; 2]);
    pon.practice = Some(game);
    pon.page = Page::Battle;
    pon.held = keys::B;
    pon.edges = keys::L | keys::A;
    let mut cmd = Command {
        buster_held: true,
        use_chip: true,
        direction: None,
    };
    assert_eq!(pon.command(), Control::Play(cmd));
    pon.held = 0;
    pon.edges |= keys::UP;
    cmd.buster_held = false;
    cmd.direction = Some(Direction::Up);
    assert_eq!(pon.command(), Control::Play(cmd));
    for _ in 0..GAUGE_MAX {
        pon.practice.as_mut().unwrap().step([Control::Wait; 2]);
    }
    assert_eq!(pon.command(), Control::Custom);
}

#[cfg(all(test, target_os = "linux"))]
#[test]
#[ignore = "requires display, SAITO_PON_SP and disposable SAITO_DATA"]
fn pon_window_workflow() {
    use crate::shell::NavInput;
    use slint::Model;
    let dir = PathBuf::from(std::env::var_os("SAITO_DATA").unwrap());
    assert!(dir.read_dir().unwrap().next().is_none());
    crate::select_backend(true).unwrap();
    crate::lang::register_fonts();
    let ui = saito_ui::AppWindow::new().unwrap();
    let mut app = crate::shell::App::new(&ui, true);
    let nav = ui.global::<saito_ui::Nav>();
    let r = app.shell.nav.registry();
    nav.on_place(move |id, index, x, y, w, h, enabled| {
        r.borrow_mut()
            .place(&id, index, crate::nav::Rect { x, y, w, h }, enabled)
    });
    let r = app.shell.nav.registry();
    nav.on_page(move |id, x, y, w, h, content, scroll| {
        r.borrow_mut()
            .page(&id, crate::nav::Rect { x, y, w, h }, content, scroll)
    });
    let r = app.shell.nav.registry();
    nav.on_list(move |id, rows, pitch, height, scroll, width| {
        r.borrow_mut().list(&id, rows, pitch, height, scroll, width)
    });
    let registry = app.shell.nav.registry();
    ui.global::<saito_ui::Nav>()
        .on_register(move |id, index, kind| {
            crate::nav::Registry::register(&registry, &id, index, kind)
        });
    let render = || {
        slint::Timer::single_shot(std::time::Duration::from_millis(80), || {
            slint::quit_event_loop().unwrap()
        });
        slint::run_event_loop_until_quit().unwrap();
    };
    let (path, source) = app
        .shell
        .games
        .doja_default(doja_compat::Game::Pon)
        .unwrap();
    let path = path.to_owned();
    assert!(app.shell.settings.doja_sp.is_empty());
    assert!(app.shell.games.doja.contains_key("exepon"));
    assert!(app.shell.games.sections(true).iter().any(|s| s == "exepon"));
    app.shell.select_game("exepon");
    let resources = super::load(&app.shell).unwrap().0;
    let legacy = resources.build.stored();
    app.shell.settings.pon_build = legacy.clone();
    app.with_screen(ScreenId::Menu, |m, s| m.activate(s, "play", 0));
    let v = ui.global::<PonView>();
    assert!(v.get_loaded());
    assert_eq!(v.get_page(), Page::Hub);
    assert_eq!(v.get_total(), 1);
    assert!(app.shell.settings.doja_folders.is_empty());
    assert_eq!(app.shell.settings.pon_build, legacy);
    let press = |app: &mut crate::shell::App, id: &str, i: i32| {
        app.with_screen(ScreenId::Pon, |screen, shell| screen.activate(shell, id, i))
    };
    ui.global::<saito_ui::Shell>().set_loading(false);
    ui.window().set_size(slint::LogicalSize::new(1120., 720.));
    ui.show().unwrap();
    app.frame(Instant::now() + std::time::Duration::from_secs(1));
    assert_eq!(
        ui.global::<saito_ui::Shell>().get_screen(),
        saito_ui::Screen::Pon
    );
    press(&mut app, "pon.edit", 0);
    let folder = ui.global::<saito_ui::FolderView>();
    render();
    assert_eq!(v.get_editor_tab(), 0);
    assert_eq!(v.get_programs().row_count(), 29);
    assert!(!v.get_descriptions().row_data(28).unwrap().is_empty());
    assert!(v.get_portrait().size().width > 0);
    press(&mut app, "pon.hp", 0);
    assert_eq!(v.get_left(), "HP  600");
    press(&mut app, "pon.try", 0);
    assert_eq!(v.get_page(), Page::Custom);
    assert!(v.get_left().contains("600"));
    assert_eq!(app.shell.settings.pon_build, legacy);
    press(&mut app, "pon.back", 0);
    assert_eq!(v.get_page(), Page::Folder);
    assert_eq!(v.get_left(), "HP  600");
    press(&mut app, "pon.tab", 2);
    render();
    assert_eq!(v.get_editor_tab(), 2);
    // Exercise actual Slint pointer releases. A single click only selects,
    // and a second click toggles one copy through the normal edit path.
    let state = Rc::new(std::cell::RefCell::new(app));
    let events = state.clone();
    nav.on_choose(move |id, row, choice| {
        events
            .borrow_mut()
            .input(NavInput::Choose(id.into(), row, choice))
    });
    let rect = |id, index| {
        state
            .borrow()
            .shell
            .nav
            .registry()
            .borrow()
            .rect(&crate::nav::Key::new(id, index))
            .unwrap()
    };
    let row_center = |row| {
        let r = rect("pon.program", row);
        assert!(r.h > 0.);
        slint::LogicalPosition::new(r.x + r.w / 2., r.y + r.h / 2.)
    };
    let gesture = |position, end| {
        use slint::platform::{PointerEventButton, WindowEvent};
        let button = PointerEventButton::Left;
        ui.window()
            .dispatch_event(WindowEvent::PointerMoved { position });
        ui.window()
            .dispatch_event(WindowEvent::PointerPressed { position, button });
        if position != end {
            ui.window()
                .dispatch_event(WindowEvent::PointerMoved { position: end });
            assert!(ui.global::<saito_ui::Drag>().get_on());
        }
        ui.window().dispatch_event(WindowEvent::PointerReleased {
            position: end,
            button,
        });
        assert!(!ui.global::<saito_ui::Drag>().get_on());
    };
    let click_program = |row| gesture(row_center(row), row_center(row));
    click_program(1);
    assert_eq!(v.get_program(), 1);
    assert_eq!(v.get_used(), 0);
    click_program(1);
    assert_eq!(v.get_used(), 5);
    click_program(0);
    assert_eq!(v.get_used(), 5);
    click_program(0);
    assert_eq!(v.get_used(), 8);
    let rack = rect("pon.rack", 0);
    let slot = slint::LogicalPosition::new(rack.x + rack.w / 2., rack.y + rack.h * 0.36);
    gesture(row_center(0), row_center(1));
    assert_eq!(v.get_used(), 8);
    gesture(row_center(0), slot);
    assert_eq!(v.get_used(), 11);
    gesture(row_center(1), slot);
    assert_eq!(v.get_used(), 11);
    render();
    click_program(0);
    click_program(0);
    assert_eq!(v.get_used(), 8);
    assert_eq!(v.get_installed().row_data(0), Some(1));
    gesture(slot, row_center(0));
    assert_eq!(v.get_used(), 3);
    // The first button click after a drop must not be swallowed as part of the drag.
    let events = state.clone();
    nav.on_activate(move |id, row| {
        events
            .borrow_mut()
            .input(NavInput::Activate(id.into(), row))
    });
    let undo = rect("pon.undo-edit", 0);
    let position = slint::LogicalPosition::new(undo.x + undo.w / 2., undo.y + undo.h / 2.);
    gesture(position, position);
    assert_eq!(v.get_used(), 8);
    nav.on_activate(|_, _| {});
    nav.on_choose(|_, _, _| {});
    let mut app = Rc::into_inner(state).unwrap().into_inner();
    app.input(NavInput::Choose("pon.cell".into(), 2, 0));
    assert_eq!(v.get_program(), 1);
    app.input(NavInput::Choose("pon.cell".into(), 2, 1));
    assert_eq!(v.get_used(), 3);
    assert_eq!(v.get_cells().row_data(0), Some(0));
    assert_eq!(v.get_cells().row_data(3), Some(-1));
    for _ in 0..5 {
        press(&mut app, "pon.undo-edit", 0);
    }
    assert_eq!(v.get_used(), 0);
    press(&mut app, "pon.program", 28);
    press(&mut app, "pon.equip", 0);
    render();
    assert_eq!(v.get_used(), 7);
    assert!(v.get_navi_stats().contains("1100"));
    press(&mut app, "pon.equip", 0);
    assert_eq!(v.get_used(), 7);
    press(&mut app, "pon.unequip", 0);
    assert_eq!(v.get_used(), 0);
    press(&mut app, "pon.undo-edit", 0);
    assert_eq!(v.get_used(), 7);
    press(&mut app, "pon.tab", 0);
    press(&mut app, "pon.try", 0);
    assert!(v.get_left().contains("1100"));
    press(&mut app, "pon.back", 0);
    press(&mut app, "pon.undo-edit", 0);
    assert_eq!(v.get_used(), 0);
    press(&mut app, "pon.undo-edit", 0);
    assert_eq!(v.get_left(), "HP  500");
    press(&mut app, "pon.tab", 0);
    render();
    app.input(NavInput::Activate("pon.overview.slot".into(), 19));
    render();
    assert_eq!(v.get_editor_tab(), 1);
    assert_eq!(folder.get_slot(), 19);
    assert_eq!(folder.get_slots().row_count(), 30);
    assert_eq!(folder.get_sorts().row_count(), 6);
    assert!(folder.get_rows().row_count() > 5);
    assert_eq!(folder.get_counts().chips, 30);
    press(&mut app, "slot", 0);
    let first = folder.get_rows().row_data(0).unwrap().name;
    press(&mut app, "lib.filter", 1);
    let expected: std::collections::BTreeSet<_> = resources
        .catalog
        .iter()
        .filter_map(|&c| {
            let info = resources.rules.catalog().lookup(c).unwrap();
            (info.class() == doja_compat::pon::folder::Class::Mega).then_some(info.name.clone())
        })
        .collect();
    assert!(!expected.is_empty());
    assert_eq!(
        folder
            .get_rows()
            .iter()
            .map(|r| r.name.to_string())
            .collect::<std::collections::BTreeSet<_>>(),
        expected
    );
    press(&mut app, "lib.filter", 0);
    assert_eq!(folder.get_rows().row_data(0).unwrap().name, first);
    assert!(folder.get_has_active_filters());
    press(&mut app, "lib.filter-clear", 0);
    assert!(!folder.get_has_active_filters());
    app.with_screen(ScreenId::Pon, |p, s| p.choose(s, "lib.sort", 0, 5));
    press(&mut app, "lib.direction", 0);
    assert!(folder.get_descending());
    let power: Vec<u16> = folder
        .get_rows()
        .iter()
        .map(|r| r.attack.parse().unwrap())
        .collect();
    assert!(power.windows(2).all(|pair| pair[0] >= pair[1]));
    app.with_screen(ScreenId::Pon, |p, s| p.step(s, "lib.sort", 0, 1));
    press(&mut app, "lib.direction", 0);
    assert_eq!(folder.get_sort(), 0);
    if !folder.get_merge_codes() {
        press(&mut app, "lib.merge-codes", 0);
    }
    let merged = folder.get_rows().row_count();
    press(&mut app, "lib.merge-codes", 0);
    assert_eq!(folder.get_rows().row_count(), resources.catalog.len());
    assert!(folder.get_rows().row_count() > merged);
    assert!(
        folder
            .get_rows()
            .iter()
            .all(|row| row.codes.row_count() == 0)
    );
    press(&mut app, "lib.merge-codes", 0);
    assert_eq!(folder.get_rows().row_count(), merged);
    assert_eq!(folder.get_detail().art.size().width, 16);
    let i = folder
        .get_rows()
        .iter()
        .position(|r| r.codes.row_count() >= 2 && !r.refused)
        .unwrap();
    let selected = folder
        .get_rows()
        .row_data(i)
        .unwrap()
        .codes
        .row_data(1)
        .unwrap()
        .text;
    app.with_screen(ScreenId::Pon, |p, s| {
        p.choose(s, "code-select", i as i32, 1)
    });
    press(&mut app, "lib.rows", i as i32);
    assert_eq!(folder.get_slots().row_data(0).unwrap().code, selected);
    app.with_screen(ScreenId::Pon, |p, s| p.choose(s, "remove", 1, 0));
    assert_eq!(folder.get_counts().chips, 29);
    press(&mut app, "pon.undo-edit", 0);
    assert_eq!(folder.get_counts().chips, 30);
    press(&mut app, "lib.remove", 0);
    assert_eq!(folder.get_counts().chips, 29);
    press(&mut app, "pon.tab", 0);
    press(&mut app, "pon.try", 0);
    assert_eq!(v.get_page(), Page::Folder);
    assert!(!v.get_practice());
    press(&mut app, "pon.tab", 1);
    press(&mut app, "pon.save", 0);
    assert_eq!(v.get_page(), Page::Folder);
    assert_eq!(app.shell.settings.pon_build, legacy);
    press(&mut app, "pon.undo-edit", 0);
    assert_eq!(folder.get_counts().chips, 30);
    press(&mut app, "pon.redo-edit", 0);
    assert_eq!(folder.get_counts().chips, 29);
    press(&mut app, "pon.undo-edit", 0);
    assert_eq!(folder.get_slots().row_data(0).unwrap().code, selected);
    app.with_screen(ScreenId::Pon, |p, s| {
        p.answered(s, crate::screens::builds::editor::CLEAR, 1)
    });
    assert_eq!(folder.get_counts().chips, 0);
    press(&mut app, "pon.undo-edit", 0);
    assert_eq!(folder.get_counts().chips, 30);
    render();
    press(&mut app, "pon.reg", 0);
    press(&mut app, "pon.tab", 0);
    assert_ne!(v.get_regular_name(), "—");
    press(&mut app, "pon.attack", 0);
    press(&mut app, "pon.save", 0);
    assert_eq!(app.shell.settings.pon_build[2..4], [4, 0]);
    let saved = app.shell.settings.pon_build.clone();
    let edit = |app: &mut crate::shell::App, id: &str, text: &str| {
        app.with_screen(ScreenId::Pon, |p, s| p.edit(s, id, 0, text, false))
    };
    press(&mut app, "pon.duplicate", 0);
    assert_eq!(v.get_total(), 2);
    press(&mut app, "pon.edit", 0);
    edit(&mut app, "pon.name", "Alpha");
    press(&mut app, "pon.hp", 0);
    press(&mut app, "pon.save", 0);
    assert_ne!(saved, app.shell.settings.pon_build);
    press(&mut app, "pon.search.open", 0);
    edit(&mut app, "pon.search", "ALP");
    assert_eq!(v.get_build_names().row_count(), 1);
    assert_eq!(v.get_chosen(), 0);
    press(&mut app, "pon.search.close", 0);
    press(&mut app, "pon.build", 0);
    assert_eq!(saved, app.shell.settings.pon_build);
    press(&mut app, "pon.new", 0);
    edit(&mut app, "pon.name", "alpha");
    press(&mut app, "pon.save", 0);
    assert_eq!(v.get_page(), Page::Folder);
    assert_eq!(v.get_note(), v.get_bad_name());
    // Let Slint mount the name field before entering the chip catalog.
    render();
    app.input(NavInput::Activate("pon.name".into(), 0));
    assert!(app.shell.nav.editing());
    app.input(NavInput::EditDone("Draft".into()));
    press(&mut app, "pon.open-folder", 0);
    render();
    press(&mut app, "slot", 20);
    render();
    app.input(NavInput::Activate("lib.search".into(), 0));
    assert!(app.shell.nav.editing());
    app.input(NavInput::Edited("no chip matches this".into()));
    assert_eq!(folder.get_rows().row_count(), 0);
    assert_eq!(v.get_draft(), "Draft");
    app.input(NavInput::EditDone(String::new()));
    assert!(folder.get_rows().row_count() > 5);
    press(&mut app, "pon.back", 0);
    assert_eq!(folder.get_slot(), 20);
    assert_eq!(
        app.shell.nav.requested_focus().unwrap(),
        &crate::nav::Key::new("slot", 20)
    );
    press(&mut app, "pon.back", 0);
    assert_eq!(v.get_page(), Page::Hub);
    assert_eq!(saved, app.shell.settings.pon_build);
    assert_eq!(app.shell.settings.doja_folders["exepon"].folders.len(), 2);
    press(&mut app, "pon.setup", 0);
    assert_eq!(v.get_page(), Page::Setup);
    app.with_screen(ScreenId::Pon, |p, s| {
        p.choose(s, "pon.setup.opponent", 0, 1)
    });
    assert_eq!(v.get_opponent(), "Alpha");
    press(&mut app, "pon.setup.mode", 0);
    assert!(v.get_dummy());
    press(&mut app, "pon.setup.speed", 0);
    assert_eq!(v.get_speed(), "½×");
    press(&mut app, "pon.start", 0);
    assert!(v.get_right().contains("600"));
    press(&mut app, "pon.back", 0);
    app.go_now(ScreenId::Menu);
    app.go_now(ScreenId::Pon);
    assert_eq!(v.get_total(), 2);
    assert_eq!(v.get_chosen(), 0);
    let loaded: crate::settings::Settings =
        toml::from_str(&toml::to_string(&app.shell.settings).unwrap()).unwrap();
    assert_eq!(loaded.doja_folders, app.shell.settings.doja_folders);
    assert_eq!(loaded.pon_build, saved);
    // Exercise both answers without writing anything outside this test profile.
    press(&mut app, "pon.build", 1);
    for choice in [1, 0] {
        press(&mut app, "pon.delete", 0);
        assert!(ui.global::<saito_ui::Shell>().get_dialog());
        app.input(crate::shell::NavInput::Activate(
            "dialog.button".into(),
            choice,
        ));
        assert!(!ui.global::<saito_ui::Shell>().get_dialog());
        assert_eq!(v.get_total(), choice as i32 + 1);
    }
    assert_eq!(saved, app.shell.settings.pon_build);
    assert_eq!(app.shell.settings.doja_folders["exepon"].folders.len(), 1);
    use crate::input::button_index;
    use i_slint_backend_winit::winit::keyboard::KeyCode;
    app.shell
        .bindings
        .bind_key(button_index(keys::A), KeyCode::KeyJ);
    app.shell
        .bindings
        .bind_key(button_index(keys::B), KeyCode::KeyK);
    app.shell
        .bindings
        .bind_key(button_index(keys::START), KeyCode::KeyP);
    press(&mut app, "pon.practice", 0);
    assert_eq!(v.get_page(), Page::Custom);
    let tap = |app: &mut crate::shell::App, code| {
        assert!(app.key_of(code, true, None, false));
        app.key_of(code, true, None, true);
        app.key_of(code, false, None, false);
    };
    let mut now = Instant::now();
    let advance = |app: &mut crate::shell::App, now: &mut Instant| {
        app.with_screen(ScreenId::Pon, |screen, shell| {
            screen.frame(shell, *now, true)
        });
        *now += FRAME;
    };
    tap(&mut app, KeyCode::KeyJ);
    advance(&mut app, &mut now);
    assert!(v.get_can_undo());
    tap(&mut app, KeyCode::KeyP);
    tap(&mut app, KeyCode::KeyK);
    advance(&mut app, &mut now);
    assert!(!v.get_can_undo());
    assert_eq!(v.get_page(), Page::Custom);
    assert_eq!(
        app.shell.nav.requested_focus().unwrap(),
        &crate::nav::Key::new("pon.row", 0)
    );
    let pad = saito_gamepad::Button::North;
    app.shell.bindings.bind_pad(button_index(keys::A), pad);
    app.with_screen(ScreenId::Pon, |screen, shell| {
        assert!(screen.button(shell, pad));
    });
    tap(&mut app, KeyCode::KeyP);
    advance(&mut app, &mut now);
    advance(&mut app, &mut now);
    assert_eq!(v.get_page(), Page::Custom);
    assert!(v.get_can_undo());
    assert_eq!(app.shell.nav.requested_focus().unwrap().id, "pon.confirm");
    tap(&mut app, KeyCode::KeyJ);
    for n in 0..3000 {
        app.with_screen(ScreenId::Pon, |screen, shell| {
            screen.frame(shell, now, true)
        });
        if n == 3 {
            assert_eq!(v.get_page(), Page::Battle);
            tap(&mut app, KeyCode::KeyP);
            assert!(v.get_battle_menu());
            let gauge = v.get_gauge();
            advance(&mut app, &mut now);
            assert_eq!(v.get_gauge(), gauge);
            press(&mut app, "pon.menu.resume", 0);
            assert!(!v.get_battle_menu());
            tap(&mut app, KeyCode::KeyJ);
        }
        if n == 23 {
            use i_slint_backend_winit::winit::event::{ElementState, MouseButton};
            app.shell
                .bindings
                .bind_key(button_index(keys::UP), MouseButton::Left);
            // The screenshot harness normally suppresses all window pointer events.
            app.shell.still = false;
            v.set_over_stage(false);
            assert!(!app.mouse_input(MouseButton::Left, ElementState::Pressed));
            assert_eq!(app.shell.keys.mouse_held, 0);
            app.mouse_input(MouseButton::Left, ElementState::Released);
            v.set_over_stage(true);
            assert!(app.mouse_input(MouseButton::Left, ElementState::Pressed));
            assert_eq!(app.shell.keys.mouse_held, keys::UP);
            assert!(app.mouse_input(MouseButton::Left, ElementState::Released));
            app.shell.still = true;
            assert_eq!(app.shell.keys.mouse_held, 0);
        }
        if n == 30 {
            press(&mut app, "pon.down", 0);
        }
        if n == 48 {
            app.key_of(KeyCode::KeyK, true, None, false);
        }
        if n == 90 {
            app.key_of(KeyCode::KeyK, false, None, false);
        }
        if n == 132 {
            tap(&mut app, KeyCode::KeyS);
        }
        if n == 134 {
            assert_eq!(v.get_page(), Page::Custom);
            press(&mut app, "pon.confirm", 0);
        }
        if v.get_page() == Page::Result {
            break;
        }
        now += FRAME;
    }
    assert_eq!(v.get_page(), Page::Result);
    assert_eq!(
        replay::list(&crate::paths::replays(), doja_compat::Game::Pon).len(),
        1
    );
    press(&mut app, "pon.back", 0);
    app.go_now(ScreenId::Menu);
    app.with_screen(ScreenId::Menu, |m, s| m.activate(s, "replays", 0));
    assert_eq!(v.get_page(), Page::Replays);
    let rv = ui.global::<saito_ui::ReplaysView>();
    assert_eq!(rv.get_rows().row_count(), 1);
    assert!(rv.get_still() && rv.get_playable());
    edit(&mut app, "search", "nothing matches");
    assert_eq!(rv.get_rows().row_count(), 0);
    edit(&mut app, "search", "");
    press(&mut app, "list", 0);
    assert_eq!(v.get_page(), Page::Playback);
    press(&mut app, "pon.pause", 0);
    assert!(v.get_paused());
    press(&mut app, "pon.skip", 0);
    assert!(v.get_stamp().starts_with("0:05 / "));
    press(&mut app, "pon.back", 0);
    for choice in [0, 1] {
        press(&mut app, "delete", 0);
        assert!(ui.global::<saito_ui::Shell>().get_dialog());
        app.input(crate::shell::NavInput::Activate(
            "dialog.button".into(),
            choice,
        ));
        assert_eq!(rv.get_rows().row_count(), 1 - choice as usize);
    }
    // Releasing the active ScratchPad must not strand the menu on PoN
    // or discard a previously saved build.
    let mut spectator = Pon {
        page: Page::Playback,
        ..Default::default()
    };
    assert!(!spectator.claim(&mut app.shell, Action::Confirm));
    let saved = app.shell.settings.pon_build.clone();
    v.set_over_stage(true);
    app.go_now(ScreenId::Settings);
    assert!(!v.get_over_stage());
    let settings = ui.global::<saito_ui::SettingsView>();
    assert!(settings.get_pon_sp().contains(source));
    assert!(settings.get_pon_sp().contains(path.to_str().unwrap()));
    assert!(!settings.get_pon_sp_clearable());
    let manual = dir.join("manual.sp");
    std::fs::copy(&path, &manual).unwrap();
    app.with_screen(ScreenId::Settings, |screen, shell| {
        screen.chosen(shell, "pon-sp", std::slice::from_ref(&manual));
        assert!(settings.get_pon_sp().contains("manual.sp"));
        assert!(settings.get_pon_sp_clearable());
        screen.activate(shell, "set.pon-sp-clear", 0);
        assert!(shell.close_dialog().is_some());
        screen.answered(shell, "rom.clear", 1);
    });
    assert!(app.shell.pon_section());
    assert!(app.shell.games.doja.contains_key("exepon"));
    assert!(app.shell.settings.doja_sp.is_empty());
    assert!(settings.get_pon_sp().contains(source));
    assert!(manual.exists());
    // Without a fallback the removed game must disappear from the menu.
    app.shell.games.clear_doja(doja_compat::Game::Pon);
    app.shell.leave_removed_pon();
    assert_ne!(app.shell.game(), Some("exepon"));
    assert_eq!(
        ui.global::<saito_ui::Shell>().get_pon_section(),
        app.shell.pon_section()
    );
    assert_eq!(app.shell.settings.pon_build, saved);
    assert!(path.exists());
    ui.hide().unwrap();
}

#[cfg(all(test, target_os = "linux"))]
#[test]
#[ignore = "requires display, SAITO_LON_SP and disposable SAITO_DATA"]
fn lon_window_workflow() {
    use doja_compat::Game;
    use i_slint_backend_winit::winit::keyboard::KeyCode;
    use slint::Model;
    let dir = PathBuf::from(std::env::var_os("SAITO_DATA").unwrap());
    assert!(dir.read_dir().unwrap().next().is_none());
    crate::select_backend(true).unwrap();
    crate::lang::register_fonts();
    let ui = saito_ui::AppWindow::new().unwrap();
    let mut app = crate::shell::App::new(&ui, true);
    let shell = &mut app.shell;
    assert_eq!(
        shell.games.first_section(Some("exelon")).as_deref(),
        Some("exelon")
    );
    assert!(shell.games.sections(true).iter().any(|s| s == "exelon"));
    shell.select_game("exelon");
    let (a, _) = super::load(shell).unwrap();
    let regular = a
        .build
        .folder
        .slots()
        .iter()
        .position(|c| c.id == 12)
        .unwrap();
    app.with_screen(ScreenId::Menu, |m, s| m.activate(s, "play", 0));
    let v = ui.global::<PonView>();
    ui.global::<saito_ui::Shell>().set_loading(false);
    ui.window().set_size(slint::LogicalSize::new(1120., 720.));
    ui.show().unwrap();
    app.frame(Instant::now() + std::time::Duration::from_secs(1));
    assert!(v.get_loaded() && v.get_lon());
    assert_eq!(v.get_subtitle(), "EXELoN");
    let press = |app: &mut crate::shell::App, id: &str, i: i32| {
        app.with_screen(ScreenId::Pon, |screen, s| screen.activate(s, id, i))
    };
    // Exercise the real browser and the same-screen switch between DoJa games.
    // No process-wide server override or public network is needed.
    let server = saito_signaling::testing::Server::start();
    app.shell.settings.signaling_server = server.url();
    assert_eq!(
        Net::resolve(&app.shell.settings.signaling_server)
            .server
            .as_deref(),
        Some(server.url().as_str())
    );
    let play = ui.global::<saito_ui::PlayView>();
    press(&mut app, "pon.browse", 0);
    assert!(play.get_room_browser());
    press(&mut app, "rooms.filter", 0);
    assert!(play.get_room_filter_current());
    press(&mut app, "rooms.close", 0);
    assert!(!play.get_room_browser());
    press(&mut app, "pon.host", 0);
    assert_eq!(v.get_page(), Page::Room);
    let was = play.get_spectate_visibility();
    press(&mut app, "lobby.spectate", 0);
    assert_ne!(was, play.get_spectate_visibility());
    press(&mut app, "pon.back", 0);
    if app.shell.games.doja.contains_key("exepon") {
        let (other, _) = Resources::read(&app.shell.games.doja["exepon"], &[]).unwrap();
        let mut host = Room::new(
            saito_rtc::Link::create_room(
                &server.url(),
                saito_rtc::Config {
                    loopback: true,
                    ..Default::default()
                },
            ),
            other.rules,
            other.build,
            false,
        )
        .unwrap();
        press(&mut app, "pon.browse", 0);
        press(&mut app, "rooms.filter", 0);
        assert!(!play.get_room_filter_current());
        let start = Instant::now();
        loop {
            let now = Instant::now();
            host.poll(now).unwrap();
            if host.broadcast.is_none()
                && let Some(code) = host.code()
            {
                host.broadcast = Some(Broadcast::new(
                    &server.url(),
                    code,
                    "Lan",
                    saito_signaling::spectate::Visibility::Public,
                    0,
                    Game::Pon,
                ));
            }
            app.with_screen(ScreenId::Pon, |p, s| p.frame(s, now, true));
            if play.get_room_entries().row_count() == 1 {
                break;
            }
            assert!(start.elapsed() < std::time::Duration::from_secs(10));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        press(&mut app, "rooms.list.watch", 0);
        assert!(!play.get_room_browser());
        assert_eq!(app.shell.game(), Some("exepon"));
        assert!(!v.get_lon() && v.get_watching());
        press(&mut app, "pon.back", 0);
        assert_eq!(app.shell.game(), Some("exelon"));
        assert!(v.get_lon() && !v.get_watching());
        assert_eq!(v.get_page(), Page::Hub);
    }
    press(&mut app, "pon.edit", 0);
    let folder = ui.global::<saito_ui::FolderView>();
    assert_eq!(v.get_programs().row_count(), 31);
    assert!(!v.get_descriptions().row_data(30).unwrap().is_empty());
    press(&mut app, "pon.tab", 2);
    press(&mut app, "pon.program", 24);
    assert_eq!(v.get_program(), 24);
    app.input(crate::shell::NavInput::Choose("pon.program".into(), 24, 1));
    assert_eq!(v.get_used(), 2);
    app.input(crate::shell::NavInput::Choose("pon.program".into(), 11, 1));
    assert_eq!(v.get_used(), 2);
    app.with_screen(ScreenId::Pon, |p, s| assert!(p.action(s, Action::Previous)));
    assert_eq!(v.get_editor_tab(), 1);
    assert_eq!(folder.get_slots().row_count(), 30);
    press(&mut app, "lib.filter", 1);
    assert!(folder.get_has_active_filters() && folder.get_rows().row_count() > 0);
    press(&mut app, "lib.filter-clear", 0);
    app.with_screen(ScreenId::Pon, |p, s| p.choose(s, "lib.sort", 0, 2));
    assert_eq!(folder.get_sort(), 2);
    app.with_screen(ScreenId::Pon, |p, s| p.focused(s, "slot", regular as i32));
    assert_eq!(folder.get_slot(), regular as i32);
    press(&mut app, "pon.reg", 0);
    press(&mut app, "pon.save", 0);
    assert_eq!(app.shell.settings.lon_build[3] as usize, regular);
    assert!(app.shell.settings.pon_build.is_empty());
    assert_eq!(
        super::load(&app.shell).unwrap().0.build.navicust.count(24),
        1
    );
    assert_eq!(
        super::load(&app.shell).unwrap().0.build.folder.regular(),
        Some(regular)
    );
    press(&mut app, "pon.practice", 0);
    let mut now = Instant::now();
    let mut advance = |app: &mut crate::shell::App| {
        app.with_screen(ScreenId::Pon, |screen, s| screen.frame(s, now, true));
        now += FRAME;
    };
    assert!(v.get_can_trance());
    assert!(app.key_of(KeyCode::KeyS, true, None, false));
    app.key_of(KeyCode::KeyS, false, None, false);
    advance(&mut app);
    assert!(v.get_trance() && !v.get_can_confirm());
    assert!(v.get_rows().row_data(0).unwrap().contains("Flame"));
    press(&mut app, "pon.row", 0);
    advance(&mut app);
    assert!(v.get_can_confirm() && !v.get_can_add());
    press(&mut app, "pon.confirm", 0);
    for _ in 0..60 {
        advance(&mut app);
    }
    assert_eq!(v.get_page(), Page::Battle);
    assert!(v.get_left().contains("Flame"));
    for _ in 0..4000 {
        if v.get_page() == Page::Result {
            break;
        }
        advance(&mut app);
    }
    assert_eq!(v.get_page(), Page::Result);
    assert!(replay::list(&crate::paths::replays(), Game::Pon).is_empty());
    let files = replay::list(&crate::paths::replays(), Game::Lon);
    assert_eq!(files.len(), 1);
    let mut playback = Playback::read(&a.rules, &files[0]).unwrap();
    playback.seek(50);
    assert_eq!(playback.game.duel().forms()[0].element, 1);
    assert_eq!(playback.game.duel().forms()[0].turns, 4);
    playback.seek(0);
    assert_eq!(playback.game.duel().forms()[0].element, 0);
    app.go_now(ScreenId::Menu);
    if let Some(pon) = app.shell.games.doja.get("exepon") {
        let (other, _) = Resources::read(pon, &[]).unwrap();
        assert_ne!(other.rules.fingerprint(), a.rules.fingerprint());
        assert!(Playback::read(&other.rules, &files[0]).is_none());
    }
    // An unreadable legacy entry is kept intact when editing the fallback.
    let original = app.shell.settings.doja_folders["exelon"].clone();
    let lib = app.shell.settings.doja_folders.get_mut("exelon").unwrap();
    lib.folders[0].build = vec![0xff, 0x01];
    app.go_now(ScreenId::Pon);
    assert_eq!(v.get_note(), v.get_reset());
    press(&mut app, "pon.edit", 0);
    press(&mut app, "pon.save", 0);
    assert_eq!(v.get_total(), 2);
    assert_eq!(
        app.shell.settings.doja_folders["exelon"].folders[0].build,
        [0xff, 0x01]
    );
    app.go_now(ScreenId::Menu);
    app.shell.settings.lon_build = original.folders[0].build.clone();
    app.shell
        .settings
        .doja_folders
        .insert("exelon".into(), original);
    // The audio bank can be present even when the battle tables fail to load.
    app.shell
        .games
        .doja
        .insert("exelon".into(), Vec::new().into());
    app.with_screen(ScreenId::Menu, |m, s| m.activate(s, "replays", 0));
    assert!(!v.get_loaded());
    assert_eq!(v.get_page(), Page::Hub);
    assert_eq!(v.get_note(), v.get_invalid());
    app.go_now(ScreenId::Menu);
    app.shell.games.clear_doja(Game::Lon);
    app.shell.leave_removed_pon();
    assert_ne!(app.shell.game(), Some("exelon"));
    assert_eq!(app.shell.settings.lon_build[3] as usize, regular);
    ui.hide().unwrap();
}
