//! Play's room browser, host controls and spectator screen.
//! Streaming, playback and replay saving live in the sibling spectate module.
use super::{
    Play, Stage, WatchViewCache, Way, code_shown, code_typed,
    REMEMBERED_SPECTATE_DELAY, REMEMBERED_SPECTATE_VISIBILITY, REMEMBERED_WATCH_INPUTS,
};
use super::spectate::{DELAY_PRESETS, HostPublisher, WatchSession, WatchUpdate};
use crate::errors::UserError;
use crate::nav::Key;
use crate::screens::Screen;
#[cfg(any(gp_editor, pon))]
use crate::screens::RoomAction;
#[cfg(gp_editor)]
use crate::screens::ScreenId;
use crate::games::EXEGP;
use crate::shell::Shell;
use crate::sound::Cue;
use saito_signaling::spectate::{RoomCard, RoomMeta, RoomStage, RoomSummary, Visibility};
use saito_ui::{PlayView, RoomEntry};
use slint::{ComponentHandle, ModelRc, VecModel};
use web_time::Instant;

impl Play {
    // ---- Spectator mode (host publisher, public directory, live watcher) ---------------------------------

    pub(super) fn parse_spectate_visibility(value: Option<&str>) -> Visibility {
        match value {
            Some("off") => Visibility::Off,
            Some("code-only") => Visibility::CodeOnly,
            _ => Visibility::Public,
        }
    }

    pub(crate) fn remembered_spectate_visibility(shell: &Shell) -> Visibility {
        Self::parse_spectate_visibility(shell.settings.remembered.get(REMEMBERED_SPECTATE_VISIBILITY).map(String::as_str))
    }

    pub(crate) fn remembered_spectate_delay(shell: &Shell) -> u16 {
        shell
            .settings
            .remembered
            .get(REMEMBERED_SPECTATE_DELAY)
            .and_then(|s| s.parse::<u16>().ok())
            .filter(|d| DELAY_PRESETS.contains(d))
            .unwrap_or(0)
    }

    pub(crate) fn visibility_int(v: Visibility) -> i32 {
        match v {
            Visibility::Off => 0,
            Visibility::CodeOnly => 1,
            Visibility::Public => 2,
        }
    }

    pub(super) fn start_host_spectate(&mut self, shell: &Shell) {
        if shell.still {
            return;
        }
        let Some(session) = &self.session else { return };
        if session.way != Way::Invite {
            return;
        }
        let Some(code) = session.code() else { return };
        let Some(server) = Play::net(shell).server else { return };
        let vis = Self::remembered_spectate_visibility(shell);
        let delay = Self::remembered_spectate_delay(shell);
        let peer = format!("host-{:016x}", saito_rtc::random_u64());
        self.host_spectate = Some(HostPublisher::start(&server, code, &peer, vis, delay));
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_spectate_visibility(Self::visibility_int(vis));
        view.set_spectate_delay(delay as i32);
        view.set_spectators(0);
    }

    pub(super) fn cycle_host_spectate_visibility(&mut self, shell: &mut Shell) {
        let Some(host) = &mut self.host_spectate else { return };
        host.set_visibility(Self::next_visibility(shell, host.visibility()));
    }

    pub(crate) fn next_visibility(shell: &mut Shell, current: Visibility) -> Visibility {
        let next = match current {
            Visibility::CodeOnly => Visibility::Public,
            Visibility::Public => Visibility::Off,
            Visibility::Off => Visibility::CodeOnly,
        };
        let key = match next {
            Visibility::Off => "off",
            Visibility::CodeOnly => "code-only",
            Visibility::Public => "public",
        };
        shell.settings.remembered.insert(REMEMBERED_SPECTATE_VISIBILITY.into(), key.into());
        shell.save_settings();
        shell.ui().global::<PlayView>().set_spectate_visibility(Self::visibility_int(next));
        next
    }

    pub(super) fn cycle_host_spectate_delay(&mut self, shell: &mut Shell) {
        let Some(host) = &mut self.host_spectate else { return };
        host.set_delay_secs(Self::next_delay(shell, host.delay_secs()));
    }

    pub(crate) fn next_delay(shell: &mut Shell, cur: u16) -> u16 {
        let pos = DELAY_PRESETS.iter().position(|&d| d == cur).unwrap_or(0);
        let next = DELAY_PRESETS[(pos + 1) % DELAY_PRESETS.len()];
        shell.settings.remembered.insert(REMEMBERED_SPECTATE_DELAY.into(), next.to_string());
        shell.save_settings();
        shell.ui().global::<PlayView>().set_spectate_delay(next as i32);
        next
    }

    pub(super) fn poll_host_spectate(&mut self, shell: &mut Shell, now: Instant) {
        let Some(host) = &mut self.host_spectate else { return };
        if let Some(b) = shell.battle.as_mut() {
            let mut round_starts = Vec::new();
            b.stage.player.take_spectate_round_starts(&mut round_starts);
            for rs in &round_starts {
                host.push_round_start(rs);
            }
        }
        let (game, content_hash) = match shell.ready() {
            Some((g, ready)) => (g, format!("{:016x}", ready.content().hash().0)),
            None => (shell.game().unwrap_or_default().to_string(), String::new()),
        };
        let stage = match self.stage {
            Stage::Match { .. } => RoomStage::Playing,
            Stage::Loading { .. } => RoomStage::Loading,
            _ => RoomStage::Lobby,
        };
        let mut score = [0, 0];
        if stage == RoomStage::Playing
            && let Some(b) = shell.battle.as_ref().and_then(|b| b.stage.player.settled_battle())
        {
            host.update_card(b);
            // Old relays publish metadata immediately, even in delayed rooms.
            if host.delay_secs() == 0 {
                score = [b.round.wins, b.round.losses];
            }
        }
        let p1 = shell.settings.name.clone();
        let p2 = if self.live.their_present { self.live.their_name.clone() } else { String::new() };
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        let rules = match self.live.random_battle {
            Some(rank) => view.invoke_random_battle_word(rank.as_u8() as i32).to_string(),
            None => view.get_ruleset().to_string(),
        };
        let meta = RoomMeta {
            visibility: host.visibility(),
            delay_secs: host.delay_secs(),
            game,
            engine: saito_frontend::replay::ENGINE.to_string(),
            content_hash,
            rules,
            names: [p1, p2],
            stage,
            score,
        };
        host.poll(now, meta);
        let count = host.spectators() as i32;
        if view.get_spectators() != count {
            view.set_spectators(count);
        }
    }

    pub(super) fn open_room_browser(&mut self, shell: &mut Shell) {
        let Some(server) = Play::net(shell).server else {
            self.problem = Some(UserError::ServerUnreachable);
            self.refuse_or_show(shell);
            return;
        };
        self.room_error.clear();
        self.spectate_dir.open(&server);
        shell.nav.open("rooms.", Key::new("rooms.code", 0));
        self.show_room_browser(shell);
    }

    pub(super) fn close_room_browser(&mut self, shell: &mut Shell) {
        if !self.spectate_dir.is_open() {
            return;
        }
        #[cfg(gp_editor)]
        { self.pending_gp = None; }
        // Cancel an in-flight code join started from the room list when dismissing the browser.
        self.pending_room_join = None;
        if self.pending_connect.as_ref().is_some_and(|(w, _, _)| matches!(w, Way::Code(_))) {
            self.pending_connect = None;
        }
        if matches!(self.stage, Stage::Meeting) && self.session.as_ref().is_some_and(|s| matches!(s.way, Way::Code(_))) {
            self.session = None;
            self.drop_session(shell);
        }
        self.spectate_dir.close();
        self.room_error.clear();
        shell.nav.close("rooms.");
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_room_browser(false);
        view.set_room_error(Default::default());
        view.set_room_quiet(false);
    }

    #[cfg(gp_editor)]
    fn request_gp(&mut self, shell: &mut Shell, code: String, action: RoomAction) {
        if self.pending_connect.is_some() || self.session.is_some() { return; }
        self.pending_room_join = None;
        self.room_error.clear();
        self.pending_gp = Some((code, action));
        shell.gp_ensure_runtime();
        if shell.gp_loading() {
            self.show_room_browser(shell);
        } else {
            self.finish_gp_load(shell);
        }
    }

    #[cfg(gp_editor)]
    pub(super) fn finish_gp_load(&mut self, shell: &mut Shell) {
        let Some((code, action)) = self.pending_gp.take() else { return };
        if !self.spectate_dir.is_open() || shell.screen() != ScreenId::Play { return; }
        if shell.gp_runtime_mut().is_none() {
            self.room_error = UserError::OtherGame { game: Shell::game_name(EXEGP.game) }.line(&shell.ui());
            shell.sound.play(Cue::Refused);
            self.show_room_browser(shell);
            return;
        }
        self.close_room_browser(shell);
        shell.switch_room(EXEGP.game.into(), code, action);
    }

    #[cfg(pon)]
    fn request_pon(&mut self, shell: &mut Shell, game: &str, code: String, action: RoomAction) {
        if self.pending_connect.is_some() || self.session.is_some() { return; }
        #[cfg(gp_editor)]
        { self.pending_gp = None; }
        self.pending_room_join = None;
        if !shell.pon_available(game) {
            self.room_error = UserError::OtherGame { game: Shell::game_name(game) }.line(&shell.ui());
            shell.sound.play(Cue::Refused);
            self.show_room_browser(shell);
            return;
        }
        self.room_error.clear();
        self.close_room_browser(shell);
        shell.switch_room(game.into(), code, action);
    }

    pub(super) fn join_from_rooms(&mut self, shell: &mut Shell, raw_code: &str, known_game: Option<&str>) {
        // A newer selection supersedes a GP ROM load still in flight.
        #[cfg(gp_editor)]
        { self.pending_gp = None; }
        let code = code_typed(raw_code);
        self.code = code.clone();
        if code.is_empty() {
            self.room_error = shell.ui().global::<PlayView>().get_enter_room_code().into();
            shell.sound.play(Cue::Refused);
            self.show_room_browser(shell);
            return;
        }
        // Ignore duplicate clicks while already joining the same room so a second
        // attempt doesn't race ahead of the first socket's `leave` and get RoomFull.
        if (matches!(self.stage, Stage::Meeting)
            && self.session.as_ref().is_some_and(|s| matches!(&s.way, Way::Code(c) if c == &code)))
            || self.pending_room_join.as_ref().is_some_and(|(_, c)| c == &code)
            || self.pending_connect.as_ref().is_some_and(|(w, _, _)| matches!(w, Way::Code(c) if c == &code))
        {
            return;
        }
        let target_game = resolve_room_game(known_game, &code, self.spectate_dir.rooms()).map(str::to_string);
        #[cfg(gp_editor)]
        if target_game.as_deref() == Some(EXEGP.game) {
            return self.request_gp(shell, code, RoomAction::Join);
        }
        #[cfg(pon)]
        if let Some(game) = target_game.as_deref()
            && matches!(game, "exepon" | "exelon")
        {
            return self.request_pon(shell, game, code, RoomAction::Join);
        }
        if let Some(game) = target_game.as_deref()
            && (shell.game() != Some(game) || shell.ready().is_none())
        {
            if !shell.games.playable().iter().any(|g| g == game) {
                self.room_error = UserError::OtherGame { game: Shell::game_name(game) }.line(&shell.ui());
                shell.sound.play(Cue::Refused);
                self.show_room_browser(shell);
                return;
            }
            // Auto-switch to the public room's generation before joining (`S-320`).
            self.pending_room_join = None;
            self.pending_connect = None;
            self.drop_session(shell);
            self.room_error.clear();
            self.notice.clear();
            shell.select_game(game);
            if shell.ready().is_some_and(|(g, _)| g == game) {
                self.read_builds(shell, game);
            } else {
                self.builds.clear();
                self.builds_of = None;
                self.builds_lang = None;
                self.pending_room_join = Some((game.to_string(), code));
                self.show(shell);
                return;
            }
        }
        self.pending_room_join = None;
        self.room_error.clear();
        if let Err(err) = self.connect(shell, Way::Code(code)) {
            self.room_error = err.line(&shell.ui());
            shell.sound.play(Cue::Refused);
        }
        self.show(shell);
    }

    pub(super) fn show_room_browser(&self, shell: &mut Shell) {
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        let open = self.spectate_dir.is_open();
        view.set_room_browser(open);
        if !open {
            return;
        }
        let meeting = (matches!(self.stage, Stage::Meeting)
            && self.session.as_ref().is_some_and(|s| matches!(s.way, Way::Code(_))))
            || self.pending_room_join.is_some()
            || self.pending_connect.as_ref().is_some_and(|(w, _, _)| matches!(w, Way::Code(_)));
        #[cfg(gp_editor)]
        let meeting = meeting || self.pending_gp.is_some();
        view.set_room_loading(self.spectate_dir.loading());
        view.set_room_filter_current(self.room_filter_current);
        view.set_room_code(code_shown(&self.code).into());
        view.set_room_error(if !self.room_error.is_empty() {
            self.room_error.as_str().into()
        } else if meeting {
            view.get_connecting()
        } else {
            Default::default()
        });
        view.set_room_quiet(self.room_error.is_empty() && meeting);
        let current = shell.game().map(str::to_owned);
        view.set_room_entries(room_entries(shell, &self.spectate_dir, current.as_deref(), self.room_filter_current));
    }

    pub(super) fn start_watching(&mut self, shell: &mut Shell, raw_code: &str, known_game: Option<&str>) {
        // A newer selection supersedes a GP ROM load still in flight.
        #[cfg(gp_editor)]
        { self.pending_gp = None; }
        let code = code_typed(raw_code);
        self.code = code.clone();
        if code.is_empty() {
            self.room_error = shell.ui().global::<PlayView>().get_enter_room_code().into();
            shell.sound.play(Cue::Refused);
            self.show_room_browser(shell);
            return;
        }
        #[cfg(any(gp_editor, pon))]
        if let Some(game) = resolve_room_game(known_game, &code, self.spectate_dir.rooms()).map(str::to_string) {
            #[cfg(gp_editor)]
            if game == EXEGP.game {
                return self.request_gp(shell, code, RoomAction::Watch);
            }
            #[cfg(pon)]
            if matches!(game.as_str(), "exepon" | "exelon") {
                return self.request_pon(shell, &game, code, RoomAction::Watch);
            }
        }
        let Some(server) = Play::net(shell).server else {
            self.room_error = UserError::ServerUnreachable.line(&shell.ui());
            shell.sound.play(Cue::Refused);
            self.show_room_browser(shell);
            return;
        };
        let peer = format!("watch-{:016x}", saito_rtc::random_u64());
        match WatchSession::connect(&server, &code, &peer) {
            Ok(watch) => {
                self.close_room_browser(shell);
                self.watch_view_cache = None;
                self.watch_inputs = shell.settings.remembered.get(REMEMBERED_WATCH_INPUTS).is_some_and(|v| v == "1");
                self.watch_held = [0, 0];
                let ui = shell.ui();
                let view = ui.global::<PlayView>();
                view.set_watch_inputs(self.watch_inputs);
                view.set_watch_held_top(0);
                view.set_watch_held_bottom(0);
                self.watch_return_game = shell.game().map(str::to_string);
                self.watching = Some(watch);
                self.stage = Stage::Spectating;
                shell.stay_awake = true;
                shell.set_spectating(true);
                if let Some(game) = known_game.filter(|g| !g.is_empty())
                    && shell.game() != Some(game)
                    && shell.games.playable().iter().any(|g| g == game)
                {
                    shell.select_game(game);
                }
                self.sync_watch_view(shell, Instant::now());
                self.show(shell);
            }
            Err(err) => {
                self.room_error = UserError::of_signaling("watching a room", &err).line(&shell.ui());
                shell.sound.play(Cue::Refused);
                self.show_room_browser(shell);
            }
        }
    }

    pub(super) fn poll_watching(&mut self, shell: &mut Shell, now: Instant) {
        let Some(mut watch) = self.watching.take() else {
            self.stage = Stage::Idle;
            self.show(shell);
            return;
        };
        match watch.poll(shell, now) {
            WatchUpdate::Active => {
                self.watching = Some(watch);
                self.sync_watch_view(shell, now);
            }
            WatchUpdate::Closed(reason) => {
                let ui = shell.ui();
                let view = ui.global::<PlayView>();
                let notice: String = if reason == "disabled" {
                    view.get_watch_disabled().into()
                } else {
                    view.get_watch_room_closed().into()
                };
                self.stop_watching(shell, Some(notice));
            }
            WatchUpdate::Failed(err) => {
                let user_err = UserError::of_signaling("watching a room", &err);
                self.problem = Some(user_err);
                self.stop_watching(shell, None);
            }
        }
    }

    pub(super) fn sync_watch_view(&mut self, shell: &Shell, now: Instant) {
        self.sync_watch_inputs(shell);
        let Some(w) = &self.watching else { return };
        let lang = shell.i18n.code;
        let in_battle = w.in_battle();
        let live_state = w.live_state(now);
        let view_mode = if w.both() { 2 } else { w.view() as i32 };
        let problem = w.problem();
        let save_state = w.save_state();
        let unchanged = self.watch_view_cache.as_ref().is_some_and(|c| {
            c.lang == lang
                && c.code == w.code()
                && c.in_battle == in_battle
                && c.live_state == live_state
                && c.view == view_mode
                && c.problem.as_deref() == problem
                && c.save_state == save_state
                && match w.room() {
                    Some(room) => {
                        c.connected
                            && c.game == room.meta.game
                            && c.names == room.meta.names
                            && c.stage == room.meta.stage
                            && c.spectators == room.spectators
                            && c.delay_secs == room.meta.delay_secs
                    }
                    None => !c.connected,
                }
        });
        if unchanged {
            return;
        }
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_watch_extra_buttons(w.extra_buttons());
        view.set_watch_code(code_shown(w.code()).into());
        let cache = if let Some(room) = w.room() {
            let p1 = if room.meta.names[0].is_empty() { "P1" } else { &room.meta.names[0] };
            let p2 = if room.meta.names[1].is_empty() { "…" } else { &room.meta.names[1] };
            view.set_watch_game(room.meta.game.to_uppercase().into());
            view.set_watch_players(format!("{p1} vs {p2}").into());
            let stage_text = match room.meta.stage {
                RoomStage::Lobby => view.get_watch_stage_lobby(),
                RoomStage::Loading => view.get_watch_stage_loading(),
                RoomStage::Playing => view.get_watch_stage_playing(),
            };
            view.set_watch_stage(stage_text);
            view.set_watch_spectators(room.spectators as i32);
            view.set_watch_delay(room.meta.delay_secs as i32);
            WatchViewCache {
                lang,
                code: w.code().to_string(),
                connected: true,
                game: room.meta.game.clone(),
                names: room.meta.names.clone(),
                stage: room.meta.stage,
                spectators: room.spectators,
                delay_secs: room.meta.delay_secs,
                in_battle,
                live_state,
                view: view_mode,
                problem: problem.map(str::to_string),
                save_state,
            }
        } else {
            view.set_watch_game(Default::default());
            view.set_watch_players(Default::default());
            view.set_watch_stage(view.get_connecting());
            view.set_watch_spectators(0);
            view.set_watch_delay(0);
            WatchViewCache {
                lang,
                code: w.code().to_string(),
                connected: false,
                game: String::new(),
                names: [String::new(), String::new()],
                stage: RoomStage::Lobby,
                spectators: 0,
                delay_secs: 0,
                in_battle,
                live_state,
                view: view_mode,
                problem: problem.map(str::to_string),
                save_state,
            }
        };
        view.set_watch_in_battle(in_battle);
        view.set_watch_live_state(live_state);
        view.set_watch_view(view_mode);
        view.set_watch_problem(problem.unwrap_or_default().into());
        view.set_watch_save_state(save_state);
        self.watch_view_cache = Some(cache);
    }

    pub(super) fn stop_watching(&mut self, shell: &mut Shell, notice: Option<String>) {
        self.close_watch_menu(shell);
        self.watch_view_cache = None;
        self.watch_held = [0, 0];
        if let Some(mut watch) = self.watching.take() {
            watch.close();
        }
        self.stage = Stage::Idle;
        shell.stay_awake = false;
        shell.set_spectating(false);
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_watch_in_battle(false);
        view.set_watch_live_state(0);
        view.set_watch_spectators(0);
        view.set_watch_held_top(0);
        view.set_watch_held_bottom(0);
        #[cfg(any(gp_editor, pon))]
        if let Some(prev) = self.watch_return_game.clone()
            && should_return_from_watch(shell, &prev)
        {
            self.watch_return_game = None;
            let notice = notice.or_else(|| self.problem.take().map(|err| err.line(&ui)));
            shell.return_from_watch(prev, notice);
            return;
        }
        if let Some(msg) = notice {
            self.notice = msg;
        }
        if let Some(prev) = self.watch_return_game.take()
            && shell.game() != Some(prev.as_str())
            && shell.games.ready(&prev).is_some()
        {
            shell.select_game(&prev);
        }
        self.show(shell);
    }
}

fn room_faces(shell: &mut Shell, _dir: &super::spectate::DirectoryClient, room: &RoomSummary, card: RoomCard) -> Option<[slint::Image; 2]> {
    #[cfg(any(pon, gp_editor))]
    let game = room.meta.game.as_str();
    #[cfg(pon)]
    if matches!(game, "exepon" | "exelon") {
        let bytes = shell.games.doja.get(game)?;
        let poses = _dir.poses[usize::from(game == "exelon")].get_or_init(|| crate::screens::pon::room_portraits(bytes).unwrap_or_default());
        return Some(poses.clone());
    }
    let keys = card.faces?;
    #[cfg(gp_editor)]
    if game == EXEGP.game {
        let hd = shell.settings.hd_chip_art;
        let rt = shell.gp_runtime_mut()?;
        return Some(keys.map(|key| {
            u8::try_from(key.navi).ok().filter(|id| exegp_compat::NAVIS.contains(id))
                .map(|id| rt.card_image(id, hd).0).unwrap_or_default()
        }));
    }
    exe_faces(&shell.games, room, keys)
}

pub(super) fn exe_faces(games: &crate::games::Games, room: &RoomSummary, keys: [saito_signaling::spectate::RoomFace; 2]) -> Option<[slint::Image; 2]> {
    use saito_content_api::{FormHandle, NaviHandle};
    use saito_match::build::Face;
    let game = room.meta.game.as_str();
    let ready = games.read(game)?;
    let content = ready.content();
    if room.meta.content_hash != format!("{:016x}", content.hash().0) {
        return None;
    }
    let kit = crate::builds::kit_of(game, &ready)?;
    let dialogue_portraits = game == exe45_compat::ROOT;
    let mut faces = keys.map(|key| {
        // Never pass unchecked peer indices to Content's trusted handle lookups.
        if key.navi as usize >= content.defs.navis.len() {
            return Default::default();
        }
        let navi = NaviHandle(key.navi);
        let face = if dialogue_portraits || !content.navi(navi).changes_form() || key.form as usize >= content.defs.forms.len() {
            Face::Navi(navi)
        } else {
            let id = FormHandle(key.form);
            let form = content.form(id);
            if form.mugshot.is_none() {
                Face::Sprite(form.sprite, form.idle_anim, key.palette)
            } else {
                let emotion = content.rules().emotion.name(saito_battle::content::Emotion(key.emotion));
                Face::Form(id, emotion.into(), key.variant)
            }
        };
        kit.pictures.shown(&face)
    });
    // Mirror the right-hand copy after ordering. The build overview shares the original image.
    if !dialogue_portraits
        && let Some(mut pixels) = faces[1].to_rgba8()
        && pixels.width() > 0
    {
        let width = pixels.width() as usize;
        for row in pixels.make_mut_slice().chunks_exact_mut(width) {
            row.reverse();
        }
        faces[1] = slint::Image::from_rgba8(pixels);
    }
    Some(faces)
}

// All browsers in this app session agree on the same local ordering for a room.
fn swap_for_display(code: &str) -> bool {
    use std::{hash::{BuildHasher, RandomState}, sync::LazyLock};
    static ORDER: LazyLock<RandomState> = LazyLock::new(RandomState::new);
    ORDER.hash_one(code) & 1 != 0
}

// Keep wire order intact for joining, playback and recordings. GP and DoJa
// send a synthetic "P2" when the guest's name is unavailable.
fn display_pair(room: &RoomSummary, swap: bool) -> ([&str; 2], Option<RoomCard>) {
    let mut names = room.meta.names.each_ref().map(|name| match name.trim() {
        "" | "P1" | "P2" => "—",
        name => name,
    });
    let mut card = room.card.filter(|_| room.meta.stage == RoomStage::Playing);
    if swap && !room_is_joinable(room) {
        names.reverse();
        if let Some(c) = &mut card {
            c.hp.reverse();
            if let Some(score) = &mut c.score {
                score.reverse();
            }
            if let Some(faces) = &mut c.faces {
                faces.reverse();
            }
        }
    }
    (names, card)
}

pub(crate) fn room_entries(shell: &mut Shell, dir: &super::spectate::DirectoryClient, current: Option<&str>, only_current: bool) -> ModelRc<RoomEntry> {
    let mut live_count = 0;
    let entries: Vec<RoomEntry> = visible_rooms(dir.rooms(), current, only_current)
        .into_iter()
        .map(|r| {
            let ([left, right], card) = if crate::canary::IS_CANARY {
                display_pair(r, swap_for_display(&r.code))
            } else {
                let [a, b] = r.meta.names.each_ref().map(String::as_str);
                ([if a.is_empty() { "P1" } else { a }, if b.is_empty() { "?" } else { b }], None)
            };
            let joinable = room_is_joinable(r);
            let stage = match r.meta.stage {
                RoomStage::Lobby if joinable => 0,
                RoomStage::Lobby => 1,
                RoomStage::Loading => 2,
                RoomStage::Playing => 3,
            };
            let [left_face, right_face] = card.and_then(|c| room_faces(shell, dir, r, c)).unwrap_or_default();
            let live_before = live_count;
            live_count += i32::from(card.is_some());
            RoomEntry {
                live: card.is_some(),
                live_before,
                opponent: right.into(),
                left_face,
                right_face,
                left_hp: card.map_or(0, |c| c.hp[0].into()),
                right_hp: card.map_or(0, |c| c.hp[1].into()),
                round: card.and_then(|c| c.round).and_then(|n| n.try_into().ok()).unwrap_or(0),
                score: card.and_then(|c| c.score).map(|[a, b]| format!("{a} – {b}").into()).unwrap_or_default(),
                code: code_shown(&r.code).into(),
                game: Shell::game_name(&r.meta.game).into(),
                same_game: current.is_some_and(|g| g == r.meta.game),
                host: left.into(),
                players: format!("{left} vs {right}").into(),
                rules: r.meta.rules.as_str().into(),
                stage,
                joinable,
                spectators: r.spectators as i32,
                delay: r.meta.delay_secs as i32,
            }
        })
        .collect();
    ModelRc::new(VecModel::from(entries))
}

/// Whether a public room is currently waiting for a second player to join.
pub(crate) fn room_is_joinable(room: &RoomSummary) -> bool {
    room.meta.stage == RoomStage::Lobby && room.meta.names[1].trim().is_empty()
}

/// Filters and sorts public rooms for the unified Room List browser:
/// waiting (same game) > waiting (other game) > playing > loading > full lobby,
/// then descending spectator count and ascending room code.
pub(crate) fn visible_rooms<'a>(rooms: &'a [RoomSummary], current_game: Option<&str>, only_current_game: bool) -> Vec<&'a RoomSummary> {
    let mut out: Vec<&RoomSummary> = rooms
        .iter()
        .filter(|r| saito_frontend::lobby::is_canary_version(&r.meta.engine) == crate::canary::IS_CANARY)
        .filter(|r| cfg!(gp_editor) || r.meta.game != EXEGP.game)
        .filter(|r| cfg!(pon) || !matches!(r.meta.game.as_str(), "exepon" | "exelon"))
        .filter(|r| !only_current_game || current_game.is_none_or(|g| r.meta.game == g))
        .collect();
    out.sort_by(|a, b| {
        let rank = |r: &RoomSummary| match (r.meta.stage, room_is_joinable(r)) {
            (RoomStage::Lobby, true) => {
                if current_game.is_some_and(|g| g == r.meta.game) {
                    0
                } else {
                    1
                }
            }
            (RoomStage::Playing, _) => 2,
            (RoomStage::Loading, _) => 3,
            (RoomStage::Lobby, false) => 4,
        };
        rank(a)
            .cmp(&rank(b))
            .then_with(|| b.spectators.cmp(&a.spectators))
            .then_with(|| a.code.cmp(&b.code))
    });
    out
}

/// Resolve the target game ID for a room join from an explicit room entry or by matching `code`
/// against the cached public room directory (`S-320`).
pub(crate) fn resolve_room_game<'a>(known_game: Option<&'a str>, code: &str, rooms: &'a [RoomSummary]) -> Option<&'a str> {
    known_game
        .filter(|g| !g.is_empty())
        .or_else(|| rooms.iter().find(|r| r.code == code).map(|r| r.meta.game.as_str()).filter(|g| !g.is_empty()))
}

#[cfg(any(gp_editor, pon))]
fn should_return_from_watch(shell: &mut Shell, prev: &str) -> bool {
    #[cfg(gp_editor)]
    if prev == EXEGP.game && shell.gp_runtime_mut().is_some() {
        return true;
    }
    matches!(prev, "exepon" | "exelon") && shell.pon_available(prev)
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_signaling::spectate::RoomFace;

    #[test]
    fn spectate_directory_keeps_each_players_details_together() {
        let mut room = RoomSummary::default();
        room.meta.stage = RoomStage::Playing;
        room.meta.names = ["Alpha".into(), "Beta".into()];
        let card = RoomCard {
            hp: [900, 420],
            round: Some(3),
            score: Some([1, 0]),
            faces: Some([2, 7].map(|navi| RoomFace { navi, ..Default::default() })),
        };
        room.card = Some(card);

        let (names, shown) = display_pair(&room, true);
        let shown = shown.unwrap();
        assert_eq!(names, ["Beta", "Alpha"]);
        assert_eq!(shown.hp, [420, 900]);
        assert_eq!(shown.score, Some([0, 1]));
        assert_eq!(shown.faces.unwrap().map(|face| face.navi), [7, 2]);
        assert_eq!(shown.round, Some(3));
        assert_eq!(display_pair(&room, false), (["Alpha", "Beta"], Some(card)));
    }

    #[test]
    fn spectate_directory_hides_seat_labels_and_keeps_the_waiting_host_visible() {
        let mut room = RoomSummary::default();
        room.meta.stage = RoomStage::Lobby;
        room.meta.names[0] = "Alpha".into();
        assert_eq!(display_pair(&room, true), (["Alpha", "—"], None));
        room.meta.stage = RoomStage::Playing;
        room.meta.names[1] = "P2".into();
        assert_eq!(display_pair(&room, true), (["—", "Alpha"], None));
        room.meta.names[0] = " P1 ".into();
        assert_eq!(display_pair(&room, false), (["—", "—"], None));
    }
}
