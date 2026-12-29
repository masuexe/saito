use super::{
    Screen, ScreenId, Shell,
    replay::{self, Playback, Tape},
    resources::Resources,
};
use crate::pon_net::{
    NetError, Room, TICK as FRAME,
    spectate::{Broadcast, Watch},
};
use crate::screens::play::{Play, session::Net};
use crate::{
    doja_controls::{self, Custom},
    input::{Action, KeyPress},
    screens::play::{code_shown, code_typed},
};
use doja_compat::pon::{
    Command, Direction, Outcome,
    folder::{Folder, Limits},
    session::{Control, GAUGE_MAX, Phase, Session},
};
use saito_battle::input::keys;
use saito_ui::{PonPage as Page, PonView};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::{collections::VecDeque, path::PathBuf, rc::Rc};
use web_time::Instant;
const ROWS: usize = 5;

#[derive(Default)]
pub struct Pon {
    assets: Option<Resources>,
    page: Page,
    slot: usize,
    offset: usize,
    recordings: Vec<PathBuf>,
    code: String,
    playback: Option<Playback>,
    practice: Option<Session>,
    room: Option<Room>,
    watch: Option<Watch>,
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

    fn count(&self) -> usize {
        match self.page {
            Page::Folder => 30,
            Page::Catalog => self.assets.as_ref().map_or(0, |a| a.catalog.len()),
            Page::Replays => self.recordings.len(),
            _ => 0,
        }
    }

    fn enter(&mut self, shell: &mut Shell, page: Page) {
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
        self.offset = 0;
        self.pending.clear();
        self.edges = 0;
        self.held = doja_controls::held(shell);
        if page == Page::Folder {
            self.offset = self.slot / ROWS * ROWS;
        }
        if page == Page::Replays {
            self.recordings = self
                .assets
                .as_ref()
                .map(|a| replay::list(&crate::paths::replays(), a.rules.game()))
                .unwrap_or_default();
        }
        self.sync(shell);
        let (id, index) = match page {
            Page::Folder => ("pon.row", self.slot % ROWS),
            Page::Catalog | Page::Replays if self.count() > 0 => ("pon.row", 0),
            Page::Custom => self.first_choice(shell),
            Page::Battle => ("pon.chip", 0),
            Page::Hub => ("pon.start", 0),
            Page::Playback if self.playback.is_some() => ("pon.pause", 0),
            Page::Playback => ("pon.back", 0),
            _ => ("back", 0),
        };
        shell.nav.focus(id, index as i32);
    }

    fn sync(&self, shell: &Shell) {
        let ui = shell.ui();
        let view = ui.global::<PonView>();
        let lon = shell.game() == Some("exelon");
        view.set_lon(lon);
        view.set_page(self.page);
        view.set_loaded(self.assets.is_some());
        view.set_note(self.message.clone());
        view.set_stamp("".into());
        view.set_selected(-1);
        view.set_pager("".into());
        view.set_code(code_shown(&self.code).into());
        view.set_left("".into());
        view.set_right("".into());
        view.set_gauge(0.);
        view.set_chip("".into());
        view.set_watching(self.watch.is_some());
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
            view.set_note(
                self.room
                    .as_ref()
                    .and_then(Room::code)
                    .map(|c| format!("{}   {}", code_shown(c), view.get_ready()).into())
                    .unwrap_or_else(|| view.get_waiting()),
            );
        }
        view.set_subtitle(match self.page {
            Page::Folder => view.get_folder_title(),
            Page::Catalog => view.get_deck_title(),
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
        let count = self.count();
        if count > 0 {
            let mut rows = Vec::new();
            for i in self.offset..(self.offset + ROWS).min(count) {
                let text = match self.page {
                    Page::Folder => {
                        if i == self.slot {
                            view.set_selected((i - self.offset) as i32);
                        }
                        let reg = if a.build.folder.regular() == Some(i) {
                            "★"
                        } else {
                            "  "
                        };
                        format!("{:02}  {reg}  {}", i + 1, a.chip(a.build.folder.slots()[i]))
                    }
                    Page::Catalog => a.chip(a.catalog[i]),
                    _ => self.recordings[i]
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                };
                rows.push(text.into());
            }
            view.set_enabled(model(vec![true; rows.len()]));
            view.set_rows(model(rows));
            view.set_pager(format!("{} / {}", self.offset / ROWS + 1, count.div_ceil(ROWS)).into());
        } else {
            view.set_rows(ModelRc::default());
            view.set_enabled(ModelRc::default());
        }
        if self.page == Page::Replays && count == 0 {
            view.set_note(view.get_empty());
        }
        if self.page == Page::Hub || self.page == Page::Folder {
            if self.page == Page::Folder {
                view.set_left(format!("HP  {}", a.build.hp).into());
            }
            view.set_right(format!("ATK  {}", a.build.attack_level).into());
            if self.message.is_empty() {
                view.set_note(
                    if self.page == Page::Hub {
                        format!(
                            "30 / 30     •     HP {}     •     ATK {}",
                            a.build.hp, a.build.attack_level
                        )
                    } else {
                        format!(
                            "#{:02}   {}",
                            self.slot + 1,
                            a.chip(a.build.folder.slots()[self.slot])
                        )
                    }
                    .into(),
                );
            }
        }
        if self.page == Page::Catalog && self.message.is_empty() {
            view.set_note(
                format!(
                    "#{:02}   {}   →",
                    self.slot + 1,
                    a.chip(a.build.folder.slots()[self.slot])
                )
                .into(),
            );
        }
        let game = self.game();
        view.set_scene(a.scene(game, self.tick));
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
            if let Some(id) = g.duel().next_chips()[p] {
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
                    view.get_can_undo() && sel.hand.slots().len() < 10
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
        if let Some(watch) = &self.watch {
            view.set_stamp(format!("{}   +{}", view.get_watch_title(), watch.buffered()).into());
        }
        if let Some(pb) = &self.playback {
            view.set_paused(pb.paused);
            view.set_stamp(format!("{} / {}", pb.cursor, pb.rows.len()).into());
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
        let builds = [a.build.clone(), a.build.clone()];
        let seeds = [
            getrandom::u64().unwrap_or(721),
            getrandom::u64().unwrap_or(722),
        ];
        let Ok(game) = a.rules.start(builds.clone(), seeds) else {
            return;
        };
        self.tape = Some(Tape::new(&a.rules, &builds, seeds));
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

    fn gba(&mut self, shell: &mut Shell, bit: u16, repeat: bool) -> bool {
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
        self.enter(shell, Page::Room);
        Ok(())
    }

    fn disconnected(&mut self, shell: &mut Shell, why: NetError) {
        log::warn!("PoN room closed: {why:?}");
        if self.page != Page::Hub {
            self.back(shell);
        }
        let ui = shell.ui();
        let v = ui.global::<PonView>();
        self.message = match why {
            NetError::Incompatible | NetError::BadBuild => v.get_bad_rules(),
            _ => v.get_disconnected(),
        };
        self.sync(shell);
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
            if let Some(setup) = watch.poll(&a.rules, now)? {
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
                // Invite-only rooms never publish a name or a public listing.
                use saito_signaling::spectate::Visibility;
                let visibility = if Play::remembered_spectate_visibility(shell) == Visibility::Off {
                    Visibility::Off
                } else {
                    Visibility::CodeOnly
                };
                room.broadcast = Some(Broadcast::new(
                    &server,
                    code,
                    "1P",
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
            if watch.tick(game) {
                if watch.finished() {
                    self.finish(shell);
                } else {
                    self.sync(shell);
                }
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
            let other = practice_input(game, self.tick);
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
        "pon.start"
    }

    fn answered(&mut self, _: &mut Shell, tag: &str, _: usize) {
        if tag == "replays" {
            self.page = Page::Replays;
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
                self.assets = Some(a);
                self.enter(shell, self.page);
                if reset {
                    self.message = shell.ui().global::<PonView>().get_reset();
                }
            }
        }
        self.sync(shell);
    }

    fn hide(&mut self, shell: &mut Shell) {
        shell.lock_game(false);
        shell.stay_awake = false;
        *self = Self::default();
        shell.ui().global::<PonView>().set_over_stage(false);
        shell.ui().global::<PonView>().set_scene(Default::default());
    }

    fn back(&mut self, shell: &mut Shell) -> bool {
        if self.page == Page::Hub {
            return false;
        }
        let page = match self.page {
            Page::Catalog => Page::Folder,
            Page::Playback if self.playback.is_some() => Page::Replays,
            _ => Page::Hub,
        };
        if self.page == Page::Folder
            && let Some(a) = &mut self.assets
        {
            if let Some(saved) = doja_compat::pon::session::Build::decode(
                &a.rules,
                super::saved(shell, a.rules.game()),
            ) {
                a.build = saved;
            } else if let Ok(folder) = a.rules.catalog().starter() {
                a.build = doja_compat::pon::session::Build {
                    folder,
                    hp: 500,
                    attack_level: 3,
                };
            }
        }
        if let Some(room) = &mut self.room
            && let Some(bc) = &mut room.broadcast
        {
            bc.close();
        }
        self.room = None;
        if let Some(mut w) = self.watch.take() {
            w.close();
        }
        self.viewed = None;
        self.practice = None;
        self.playback = None;
        self.tape = None;
        self.player = 0;
        shell.stay_awake = false;
        self.enter(shell, page);
        true
    }

    fn activate(&mut self, shell: &mut Shell, id: &str, index: i32) {
        if id == "pon.back" {
            self.back(shell);
            return;
        }
        let ui = shell.ui();
        let view = ui.global::<PonView>();
        self.message = SharedString::default();
        let count = self.count();
        let Some(a) = self.assets.as_mut() else {
            return;
        };
        match (self.page, id) {
            (Page::Hub, "pon.host" | "pon.join" | "pon.watch") => {
                if let Err(e) = self.connect(shell, id) {
                    self.disconnected(shell, e);
                }
                return;
            }
            (Page::Hub, "pon.start") => return self.start(shell),
            (Page::Result, "pon.rematch") => {
                if let Some(r) = &mut self.room {
                    r.rematch();
                    view.set_requested(true);
                } else if self.practice.is_some() {
                    return self.start(shell);
                }
                return;
            }
            (Page::Hub, "pon.folder") => return self.enter(shell, Page::Folder),
            (Page::Hub, "pon.replays") => return self.enter(shell, Page::Replays),
            (Page::Folder, "pon.save") => {
                let saved = match a.rules.game() {
                    doja_compat::Game::Pon => &mut shell.settings.pon_build,
                    doja_compat::Game::Lon => &mut shell.settings.lon_build,
                };
                *saved = a.build.encode().to_vec();
                shell.save_settings();
                return self.enter(shell, Page::Hub);
            }
            (Page::Folder, "pon.hp") => a.build.hp = (a.build.hp % 1000 + 100).min(1000),
            (Page::Folder, "pon.attack") => a.build.attack_level = a.build.attack_level % 5 + 1,
            (Page::Folder, "pon.reg") => {
                let regular = (a.build.folder.regular() != Some(self.slot)).then_some(self.slot);
                if let Ok(folder) = Folder::new(
                    a.rules.catalog(),
                    *a.build.folder.slots(),
                    regular,
                    Limits {
                        memory: 99,
                        ..Default::default()
                    },
                ) {
                    a.build.folder = folder;
                } else {
                    self.message = view.get_illegal();
                }
            }
            (_, "pon.prev" | "pon.next") if count > 0 => {
                let pages = count.div_ceil(ROWS);
                self.offset = ((self.offset / ROWS + if id == "pon.next" { 1 } else { pages - 1 })
                    % pages)
                    * ROWS;
                if self.page == Page::Folder {
                    self.slot = self.offset;
                }
            }
            (_, "pon.row")
                if (0..ROWS as i32).contains(&index) && self.offset + (index as usize) < count =>
            {
                let i = self.offset + index as usize;
                match self.page {
                    Page::Folder => {
                        self.slot = i;
                        let old = a.build.folder.slots()[i];
                        let position = a.catalog.iter().position(|&c| c == old).unwrap_or(0);
                        self.enter(shell, Page::Catalog);
                        self.offset = position / ROWS * ROWS;
                        shell.nav.focus("pon.row", (position % ROWS) as i32);
                    }
                    Page::Catalog => {
                        let mut slots = *a.build.folder.slots();
                        slots[self.slot] = a.catalog[i];
                        if let Ok(folder) = Folder::new(
                            a.rules.catalog(),
                            slots,
                            a.build.folder.regular(),
                            Limits {
                                memory: 99,
                                ..Default::default()
                            },
                        ) {
                            a.build.folder = folder;
                            return self.enter(shell, Page::Folder);
                        }
                        self.message = view.get_illegal();
                    }
                    Page::Replays => {
                        if let Some(pb) = Playback::read(&a.rules, &self.recordings[i]) {
                            self.playback = Some(pb);
                            self.due = None;
                            return self.enter(shell, Page::Playback);
                        }
                        self.message = view.get_bad_replay();
                    }
                    _ => {}
                }
            }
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
        if self.page == Page::Folder && id == "pon.row" && (0..ROWS as i32).contains(&index) {
            self.slot = self.offset + index as usize;
            self.sync(shell);
        }
    }

    fn edit(&mut self, shell: &mut Shell, id: &str, _: i32, text: &str, _: bool) {
        if id == "pon.code" {
            self.code = code_typed(text);
            shell
                .ui()
                .global::<PonView>()
                .set_code(code_shown(&self.code).into());
        }
    }

    fn claim(&mut self, shell: &mut Shell, action: Action) -> bool {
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
        if self.page != Page::Battle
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
        if !shown {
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
            } else if self.watch.is_some() && self.poll(shell, now).is_err() {
                self.watch = None;
            }
            return;
        }
        if let Err(e) = self.poll(shell, now) {
            self.disconnected(shell, e);
            return;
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
        self.held = held;
        let mut due = self.due.unwrap_or(now);
        for _ in 0..4 {
            if due > now || self.page == Page::Result {
                break;
            }
            self.step(shell, now);
            due += FRAME;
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
    use slint::Model;
    let dir = PathBuf::from(std::env::var_os("SAITO_DATA").unwrap());
    assert!(dir.read_dir().unwrap().next().is_none());
    crate::select_backend(true).unwrap();
    crate::lang::register_fonts();
    let ui = saito_ui::AppWindow::new().unwrap();
    let mut app = crate::shell::App::new(&ui, true);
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
    app.with_screen(ScreenId::Menu, |m, s| m.activate(s, "play", 0));
    let v = ui.global::<PonView>();
    assert!(v.get_loaded());
    assert_eq!(v.get_page(), Page::Hub);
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
    press(&mut app, "pon.folder", 0);
    assert_eq!(v.get_rows().row_count(), 5);
    press(&mut app, "pon.row", 0);
    assert_eq!(v.get_page(), Page::Catalog);
    press(&mut app, "pon.row", 1);
    press(&mut app, "pon.reg", 0);
    press(&mut app, "pon.attack", 0);
    press(&mut app, "pon.save", 0);
    assert_eq!(app.shell.settings.pon_build[2..4], [4, 0]);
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
    press(&mut app, "pon.start", 0);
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
    press(&mut app, "pon.row", 0);
    assert_eq!(v.get_page(), Page::Playback);
    press(&mut app, "pon.pause", 0);
    assert!(v.get_paused());
    press(&mut app, "pon.skip", 0);
    assert!(v.get_stamp().starts_with("81 / "));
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
    press(&mut app, "pon.folder", 0);
    for _ in 0..regular / ROWS {
        press(&mut app, "pon.next", 0);
    }
    assert_eq!(regular % ROWS, 0);
    press(&mut app, "pon.reg", 0);
    press(&mut app, "pon.save", 0);
    assert_eq!(app.shell.settings.lon_build[3] as usize, regular);
    assert!(app.shell.settings.pon_build.is_empty());
    assert_eq!(
        super::load(&app.shell).unwrap().0.build.folder.regular(),
        Some(regular)
    );
    press(&mut app, "pon.start", 0);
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
    playback.seek(0);
    assert_eq!(playback.game.duel().forms()[0].element, 0);
    app.go_now(ScreenId::Menu);
    if let Some(pon) = app.shell.games.doja.get("exepon") {
        let (other, _) = Resources::read(pon, &[]).unwrap();
        assert_ne!(other.rules.fingerprint(), a.rules.fingerprint());
        assert!(Playback::read(&other.rules, &files[0]).is_none());
    }
    app.shell.games.clear_doja(Game::Lon);
    app.shell.leave_removed_pon();
    assert_ne!(app.shell.game(), Some("exelon"));
    assert_eq!(app.shell.settings.lon_build[3] as usize, regular);
    ui.hide().unwrap();
}
