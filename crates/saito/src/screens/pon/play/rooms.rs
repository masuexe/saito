//! Use the shared directory and invite card while keeping the DoJa wire format.
use super::*;
use crate::{
    nav::Key,
    screens::{
        RoomAction,
        play::{
            spectate::DirectoryClient,
            watch::{resolve_room_game, room_entries, room_is_joinable, visible_rooms},
        },
    },
    sound::Cue,
};
use saito_ui::PlayView;

#[derive(Default)]
pub(super) struct Browser {
    pub directory: DirectoryClient,
    current: bool,
    pub return_game: Option<String>,
    #[cfg(gp_editor)]
    pub pending: Option<(String, RoomAction)>,
}
impl Pon {
    pub(super) fn open_browser(&mut self, shell: &mut Shell) {
        let Some(server) = Net::resolve(&shell.settings.signaling_server).server else {
            return self.disconnected(shell, NetError::Unavailable);
        };
        self.code.clear();
        self.browser.directory.open(&server);
        shell.nav.open("rooms.", Key::new("rooms.code", 0));
        self.sync_browser(shell);
    }
    pub(super) fn sync_browser(&self, shell: &mut Shell) {
        let ui = shell.ui();
        let v = ui.global::<PlayView>();
        let b = &self.browser;
        v.set_room_browser(true);
        v.set_room_filter_current(b.current);
        v.set_room_loading(b.directory.loading());
        v.set_room_code(code_shown(&self.code).into());
        v.set_room_quiet(false);
        v.set_room_error(self.message.clone());
        let current = shell.game().map(str::to_owned);
        v.set_room_entries(room_entries(
            shell,
            &b.directory,
            current.as_deref(),
            b.current,
        ));
    }
    pub(super) fn close_browser(&mut self, shell: &mut Shell) {
        if self.browser.directory.is_open() {
            self.browser.directory.close();
            shell.nav.close("rooms.");
            shell.ui().global::<PlayView>().set_room_browser(false);
            self.message = Default::default();
        }
        #[cfg(gp_editor)]
        {
            self.browser.pending = None;
        }
    }
    pub(super) fn poll_browser(&mut self, shell: &mut Shell, now: Instant) {
        if self.browser.directory.poll(now) {
            self.sync_browser(shell);
        }
        #[cfg(gp_editor)]
        if !shell.gp_loading()
            && let Some((code, action)) = self.browser.pending.take()
        {
            self.switch_to(shell, "exegp", code, action);
        }
    }
    fn switch_to(&mut self, shell: &mut Shell, game: &str, code: String, action: RoomAction) {
        let available = match game {
            "exepon" | "exelon" => shell.pon_available(game),
            #[cfg(gp_editor)]
            "exegp" => shell.gp_runtime_mut().is_some(),
            _ => shell.games.playable().iter().any(|g| g == game),
        };
        if !available {
            self.message = crate::errors::UserError::OtherGame {
                game: Shell::game_name(game),
            }
            .line(&shell.ui())
            .into();
            shell.sound.play(Cue::Refused);
            self.sync_browser(shell);
            return;
        }
        self.close_browser(shell);
        shell.switch_room(game.to_owned(), code, action);
    }
    pub(super) fn browser_action(&mut self, shell: &mut Shell, id: &str, index: i32) {
        #[cfg(gp_editor)]
        {
            self.browser.pending = None;
        }
        let b = &mut self.browser;
        match id {
            "rooms.close" => return self.close_browser(shell),
            "rooms.filter" | "rooms.refresh" => {
                if id == "rooms.filter" {
                    b.current = !b.current;
                } else {
                    b.directory.refresh();
                }
                self.sync_browser(shell);
                shell.nav.page_to_top(&shell.ui(), "rooms.list.");
                return;
            }
            "rooms.list.watch" | "rooms.list.join" => {
                let Some(entry) = visible_rooms(b.directory.rooms(), shell.game(), b.current)
                    .get(index as usize)
                    .copied()
                else {
                    return;
                };
                if id == "rooms.list.join" && !room_is_joinable(entry) {
                    return;
                }
                self.code = entry.code.clone();
            }
            "rooms.watch-code" | "rooms.join-code" => {}
            _ => return,
        }
        let Some(code) = saito_signaling::normalize_code(&self.code) else {
            self.message = shell.ui().global::<PlayView>().get_enter_room_code();
            self.sync_browser(shell);
            return;
        };
        let action = if matches!(id, "rooms.list.watch" | "rooms.watch-code") {
            RoomAction::Watch
        } else {
            RoomAction::Join
        };
        if let Some(game) = resolve_room_game(None, &code, b.directory.rooms())
            .filter(|&g| Some(g) != shell.game())
            .map(str::to_owned)
        {
            #[cfg(gp_editor)]
            if game == "exegp" {
                shell.gp_ensure_runtime();
                if shell.gp_loading() {
                    b.pending = Some((code, action));
                    self.message = shell.ui().global::<PlayView>().get_connecting();
                    self.sync_browser(shell);
                    return;
                }
            }
            self.switch_to(shell, &game, code, action);
        } else {
            self.enter_listed_room(shell, code, action, String::new());
        }
    }
    pub(super) fn sync_room(&self, shell: &Shell) {
        let ui = shell.ui();
        let v = ui.global::<PonView>();
        let play = ui.global::<PlayView>();
        v.set_guest(self.room.as_ref().is_some_and(Room::guest));
        if let Some(w) = &self.watch {
            play.set_spectators(w.room.as_ref().map_or(0, |r| r.spectators as i32));
            v.set_note(match &w.room {
                None => play.get_connecting(),
                Some(r) if r.meta.stage == saito_signaling::spectate::RoomStage::Lobby => {
                    play.get_watch_stage_lobby()
                }
                Some(_) => play.get_watch_stage_loading(),
            });
        } else if let Some(r) = &self.room {
            if r.guest() {
                v.set_note(play.get_connecting());
            }
            play.set_invite_direct(false);
            play.set_invite(
                r.code()
                    .map_or_else(|| "···-···".into(), |c| code_shown(c).into()),
            );
            play.set_spectators(r.broadcast.as_ref().map_or(0, |h| h.count as i32));
            play.set_spectate_visibility(Play::visibility_int(
                Play::remembered_spectate_visibility(shell),
            ));
            play.set_spectate_delay(Play::remembered_spectate_delay(shell) as i32);
        }
    }
    pub(super) fn lobby_action(&mut self, shell: &mut Shell, id: &str) {
        let Some(r) = self.room.as_mut().filter(|r| !r.guest()) else {
            return;
        };
        let mut visibility = Play::remembered_spectate_visibility(shell);
        let mut delay = Play::remembered_spectate_delay(shell);
        match id {
            "wait.copy" => {
                if let Some(code) = r.code() {
                    shell.copy(&code_shown(code));
                    let ui = shell.ui();
                    let play = ui.global::<PlayView>();
                    play.set_copied_seq(play.get_copied_seq().wrapping_add(1));
                    shell.sound.play(Cue::Pick);
                }
                return;
            }
            "lobby.spectate" => visibility = Play::next_visibility(shell, visibility),
            "lobby.spectate-delay" => delay = Play::next_delay(shell, delay),
            _ => return,
        }
        if let Some(host) = &mut r.broadcast {
            host.configure(visibility, delay);
        }
        self.sync_room(shell);
    }
}
