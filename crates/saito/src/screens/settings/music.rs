//! Music library & favorites, Settings' Audio subscreen (`S-135`).
//!
//! Lists every BGM track across loaded games (EXE1, EXE2, EXE3, EXE4, EXE5, EXE5DS, EXE6), lets the player preview
//! any track (including non-looping short jingles), star looping tracks for per-round battle
//! rotation, and pin a custom main-menu BGM.

use crate::input::{Action, KeyPress};
use crate::music::{self, CatalogEntry};
use crate::settings::FavoriteBgmMode;
use crate::shell::Shell;
use crate::sound::Cue;
use i_slint_backend_winit::winit::keyboard::KeyCode;
use saito_ui::{MusicTrackRow, MusicView, SettingsView, Tab};
use slint::{ComponentHandle, ModelRc, VecModel};

/// Focus view name for the music library subscreen.
const VIEW: &str = "settings.music";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Filter {
    #[default]
    All,
    Favorites,
    Exe1,
    Exe2,
    Exe3,
    Exe4,
    Exe5,
    Exe5Ds,
    Exe6,
}

impl Filter {
    const ALL: [Filter; 9] = [
        Filter::All,
        Filter::Favorites,
        Filter::Exe1,
        Filter::Exe2,
        Filter::Exe3,
        Filter::Exe4,
        Filter::Exe5,
        Filter::Exe5Ds,
        Filter::Exe6,
    ];

    fn as_index(self) -> usize {
        Self::ALL.iter().position(|&f| f == self).unwrap_or(0)
    }

    fn from_index(index: i32) -> Self {
        Self::ALL[index.rem_euclid(Self::ALL.len() as i32) as usize]
    }

    fn matches(self, entry: &CatalogEntry, shell: &Shell) -> bool {
        match self {
            Filter::All => true,
            Filter::Favorites => shell.settings.is_favorite_music(&entry.key),
            Filter::Exe1 => entry.game == "exe1" && !entry.is_ds,
            Filter::Exe2 => entry.game == "exe2" && !entry.is_ds,
            Filter::Exe3 => entry.game == "exe3" && !entry.is_ds,
            Filter::Exe4 => entry.game == "exe4" && !entry.is_ds,
            Filter::Exe5 => entry.game == "exe5" && !entry.is_ds,
            Filter::Exe5Ds => entry.game == "exe5" && entry.is_ds,
            Filter::Exe6 => entry.game == "exe6" && !entry.is_ds,
        }
    }
}

#[derive(Default)]
pub struct MusicLibrary {
    open: bool,
    filter: Filter,
    chosen: usize,
    /// Which game's main-menu BGM slot is currently being viewed/edited (`S-144`).
    menu_target_game: String,
    /// Filtered entries currently displayed in `MusicView.rows`.
    entries: Vec<CatalogEntry>,
    /// Last preview key seen on screen, so UI refreshes automatically when a short jingle finishes.
    last_preview: Option<String>,
    /// Last count of optional audio-only sound banks (EXE1/EXE2) so the list refreshes once background extraction finishes.
    last_extra_sound: usize,
}

impl MusicLibrary {
    pub fn is_open(&self) -> bool {
        self.open
    }

    fn menu_target_games(shell: &Shell) -> Vec<String> {
        let mut games = shell.games.playable();
        if games.is_empty()
            && let Some(cur) = shell.game()
        {
            games.push(cur.to_string());
        }
        games
    }

    fn resolved_menu_target(&mut self, shell: &Shell) -> String {
        let games = Self::menu_target_games(shell);
        if self.menu_target_game.is_empty() || !games.contains(&self.menu_target_game) {
            self.menu_target_game = shell
                .game()
                .map(str::to_string)
                .or_else(|| games.first().cloned())
                .unwrap_or_else(|| "exe6".to_string());
        }
        self.menu_target_game.clone()
    }

    pub fn open(&mut self, shell: &mut Shell) {
        self.open = true;
        self.menu_target_game = shell.game().unwrap_or("exe6").to_string();
        if let Some((game, _)) = Self::bg_picker_game(shell) {
            crate::screens::practice::want_background_thumbs(shell, &game);
        }
        shell.ui().global::<SettingsView>().set_music_library(true);
        shell.nav.enter(VIEW, "music.list");
        self.show(shell);
        let ui = shell.ui();
        shell.nav.list_to_top(&ui, "music.list");
        if !self.entries.is_empty() {
            shell.nav.focus("music.list", self.chosen as i32);
        } else {
            shell.nav.focus("music.tab", self.filter.as_index() as i32);
        }
    }

    fn bg_picker_game(shell: &Shell) -> Option<(String, std::rc::Rc<crate::games::Ready>)> {
        shell.ready().or_else(|| {
            shell
                .games
                .list
                .iter()
                .find_map(|e| shell.games.ready(&e.id).map(|r| (e.id.clone(), r)))
        })
    }

    pub fn close(&mut self, shell: &mut Shell) {
        if self.open {
            shell.sound.stop_preview();
            self.last_preview = None;
            self.open = false;
            shell.ui().global::<SettingsView>().set_music_library(false);
        }
    }

    pub fn show(&mut self, shell: &Shell) {
        let all = music::catalog(&shell.games);
        let ui = shell.ui();
        let view = ui.global::<MusicView>();

        let count_for = |f: Filter| all.iter().filter(|e| f.matches(e, shell)).count();
        let fav_count = count_for(Filter::Favorites);
        let tab_all = view.get_tab_all().to_string();
        let tab_fav = view.get_tab_favorites().to_string();
        let tabs: Vec<Tab> = Filter::ALL
            .iter()
            .map(|&f| {
                let n = count_for(f);
                let label = match f {
                    Filter::All => format!("{tab_all} ({n})"),
                    Filter::Favorites => format!("★ {tab_fav} ({n})"),
                    Filter::Exe1 => format!("{} ({n})", music::game_badge("exe1", false)),
                    Filter::Exe2 => format!("{} ({n})", music::game_badge("exe2", false)),
                    Filter::Exe3 => format!("{} ({n})", music::game_badge("exe3", false)),
                    Filter::Exe4 => format!("{} ({n})", music::game_badge("exe4", false)),
                    Filter::Exe5 => format!("{} ({n})", music::game_badge("exe5", false)),
                    Filter::Exe5Ds => format!("{} ({n})", music::game_badge("exe5", true)),
                    Filter::Exe6 => format!("{} ({n})", music::game_badge("exe6", false)),
                };
                let enabled = matches!(f, Filter::All | Filter::Favorites) || n > 0;
                Tab { text: label.into(), enabled, flagged: false }
            })
            .collect();

        // If current game filter has no loaded tracks, fall back to All.
        if !matches!(self.filter, Filter::All | Filter::Favorites) && count_for(self.filter) == 0 {
            self.filter = Filter::All;
        }

        self.entries = all.iter().filter(|e| self.filter.matches(e, shell)).cloned().collect();
        if self.entries.is_empty() {
            self.chosen = 0;
        } else {
            self.chosen = self.chosen.min(self.entries.len() - 1);
        }

        let preview_key = shell.sound.preview_key().map(str::to_string);
        self.last_preview = preview_key.clone();
        self.last_extra_sound = shell.games.extra_sound_count();
        let target_games = Self::menu_target_games(shell);
        let target_game = self.resolved_menu_target(shell);
        let custom_menu_key = shell.settings.menu_bgm_for(&target_game);
        let default_menu_key = music::default_menu_bgm_key(&target_game);
        let effective_menu_key = music::effective_menu_bgm_key(&target_game, custom_menu_key);
        let is_custom_menu = custom_menu_key.is_some_and(|k| k != default_menu_key);

        let rows: Vec<MusicTrackRow> = self
            .entries
            .iter()
            .enumerate()
            .map(|(i, e)| MusicTrackRow {
                number: format!("{:02}", i + 1).into(),
                game: music::game_badge(&e.game, e.is_ds).into(),
                title: music::track_title(&e.game, &e.song).into(),
                looping: e.looping,
                favorite: shell.settings.is_favorite_music(&e.key),
                playing: preview_key.as_deref() == Some(e.key.as_str()),
                menu_bgm: e.key == effective_menu_key,
            })
            .collect();

        view.set_tabs(ModelRc::new(VecModel::from(tabs)));
        view.set_filter(self.filter.as_index() as i32);
        view.set_rows(ModelRc::new(VecModel::from(rows)));
        view.set_chosen(if self.entries.is_empty() { -1 } else { self.chosen as i32 });
        view.set_total_count(all.len() as i32);
        view.set_favorite_count(fav_count as i32);
        view.set_favorite_battle_bgm(shell.settings.favorite_battle_bgm.as_index() as i32);
        view.set_menu_target_game(Shell::game_name(&target_game).into());
        view.set_menu_target_multi(target_games.len() > 1);
        view.set_has_custom_menu_bgm(is_custom_menu);
        view.set_menu_bgm_label(
            music::parse_track_key(&effective_menu_key)
                .map(|(g, s)| music::track_full_name(g, s))
                .unwrap_or_default()
                .into(),
        );

        view.set_is_playing(preview_key.is_some());
        view.set_playing_label(
            preview_key
                .as_deref()
                .and_then(music::parse_track_key)
                .map(|(g, s)| music::track_full_name(g, s))
                .unwrap_or_default()
                .into(),
        );

        if let Some(sel) = self.entries.get(self.chosen) {
            let sel_is_menu = sel.key == effective_menu_key;
            view.set_has_selected(true);
            view.set_selected_game(music::game_badge(&sel.game, sel.is_ds).into());
            view.set_selected_title(music::track_title(&sel.game, &sel.song).into());
            view.set_selected_looping(sel.looping);
            view.set_selected_favorite(shell.settings.is_favorite_music(&sel.key));
            view.set_selected_menu_bgm(sel_is_menu);
            view.set_selected_default_menu_bgm(sel_is_menu && !is_custom_menu);
            view.set_selected_playing(preview_key.as_deref() == Some(sel.key.as_str()));
            let bound_label = if sel.looping {
                shell
                    .settings
                    .bound_background(&sel.key)
                    .and_then(|canonical| canonical.split_once(':'))
                    .map(|(g, n)| crate::backgrounds::name(g, n))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            view.set_selected_bound_bg(bound_label.into());
        } else {
            view.set_has_selected(false);
            view.set_selected_game(Default::default());
            view.set_selected_title(Default::default());
            view.set_selected_looping(false);
            view.set_selected_favorite(false);
            view.set_selected_menu_bgm(false);
            view.set_selected_default_menu_bgm(false);
            view.set_selected_playing(false);
            view.set_selected_bound_bg(Default::default());
        }
    }

    fn toggle_play_at(&mut self, shell: &mut Shell, index: usize) {
        let Some(entry) = self.entries.get(index).cloned() else { return };
        self.chosen = index;
        if shell.sound.preview_key() == Some(entry.key.as_str()) {
            shell.sound.stop_preview();
        } else if let Some((theme, looping)) = music::resolve_preview(&shell.games, &entry.key) {
            shell.sound.start_preview(&entry.key, theme, looping);
        } else {
            shell.sound.play(Cue::Refused);
        }
        self.show(shell);
    }

    fn play_at(&mut self, shell: &mut Shell, index: usize) {
        let Some(entry) = self.entries.get(index).cloned() else { return };
        self.chosen = index;
        if let Some((theme, looping)) = music::resolve_preview(&shell.games, &entry.key) {
            shell.sound.start_preview(&entry.key, theme, looping);
        } else {
            shell.sound.play(Cue::Refused);
        }
        self.show(shell);
    }

    fn toggle_favorite_at(&mut self, shell: &mut Shell, index: usize) {
        let Some(entry) = self.entries.get(index).cloned() else { return };
        self.chosen = index;
        if !entry.looping {
            shell.sound.play(Cue::Refused);
            return;
        }
        shell.settings.toggle_favorite_music(&entry.key);
        shell.save_settings();
        shell.sound.play(Cue::Pick);
        self.show(shell);
    }

    fn toggle_menu_bgm_selected(&mut self, shell: &mut Shell) {
        let Some(entry) = self.entries.get(self.chosen).cloned() else { return };
        let target_game = self.resolved_menu_target(shell);
        let default_key = music::default_menu_bgm_key(&target_game);
        let current = shell.settings.menu_bgm_for(&target_game);
        if entry.key == default_key {
            if current.is_some() {
                shell.settings.set_menu_bgm_for(&target_game, None);
                shell.save_settings();
                shell.sync_menu_bgm();
                shell.sound.play(Cue::Pick);
                self.show(shell);
            } else {
                shell.sound.play(Cue::Refused);
            }
            return;
        }
        if current == Some(entry.key.as_str()) {
            shell.settings.set_menu_bgm_for(&target_game, None);
            shell.save_settings();
            shell.sync_menu_bgm();
            shell.sound.play(Cue::Pick);
            self.show(shell);
            return;
        }
        if !entry.looping {
            shell.sound.play(Cue::Refused);
            return;
        }
        shell.settings.set_menu_bgm_for(&target_game, Some(entry.key));
        shell.save_settings();
        shell.sync_menu_bgm();
        shell.sound.play(Cue::Pick);
        self.show(shell);
    }

    fn step_menu_target_game(&mut self, shell: &mut Shell, by: i32) {
        let games = Self::menu_target_games(shell);
        if games.len() <= 1 {
            return;
        }
        let cur = self.resolved_menu_target(shell);
        let at = games.iter().position(|g| g == &cur).unwrap_or(0) as i32;
        let next = (at + by).rem_euclid(games.len() as i32) as usize;
        self.menu_target_game = games[next].clone();
        self.show(shell);
    }

    fn set_filter(&mut self, shell: &mut Shell, filter: Filter) {
        let all = music::catalog(&shell.games);
        let enabled = matches!(filter, Filter::All | Filter::Favorites)
            || all.iter().any(|e| filter.matches(e, shell));
        if !enabled {
            shell.sound.play(Cue::Refused);
            return;
        }
        self.filter = filter;
        self.chosen = 0;
        self.show(shell);
        let ui = shell.ui();
        shell.nav.list_to_top(&ui, "music.list");
    }

    fn step_filter(&mut self, shell: &mut Shell, by: i32) {
        let all = music::catalog(&shell.games);
        let cur = self.filter.as_index() as i32;
        for step in 1..=Filter::ALL.len() as i32 {
            let candidate = Filter::from_index(cur + by.signum() * step);
            let enabled = matches!(candidate, Filter::All | Filter::Favorites)
                || all.iter().any(|e| candidate.matches(e, shell));
            if enabled {
                self.filter = candidate;
                self.chosen = 0;
                shell.sound.play(Cue::Cursor);
                self.show(shell);
                let ui = shell.ui();
                shell.nav.list_to_top(&ui, "music.list");
                if !self.entries.is_empty() {
                    shell.nav.focus("music.list", 0);
                }
                return;
            }
        }
    }

    fn set_battle_mode(&mut self, shell: &mut Shell, mode: FavoriteBgmMode) {
        shell.settings.favorite_battle_bgm = mode;
        shell.save_settings();
        shell.sound.play(Cue::Pick);
        self.show(shell);
    }

    fn open_bound_bg_picker(&mut self, shell: &mut Shell) {
        let Some(entry) = self.entries.get(self.chosen).cloned() else { return };
        if !entry.looping {
            shell.sound.play(Cue::Refused);
            return;
        }
        let Some((game, ready)) = Self::bg_picker_game(shell) else {
            shell.sound.play(Cue::Refused);
            return;
        };
        crate::screens::practice::want_background_thumbs(shell, &game);
        let list = crate::screens::practice::background_list(&ready, &game);
        let at = shell
            .settings
            .bound_background(&entry.key)
            .map(|canonical| {
                crate::screens::play::stage::list_index_for_round_bg(
                    ready.content(),
                    &game,
                    &list,
                    &crate::screens::play::stage::RoundBg::Named(canonical.to_string()),
                )
            })
            .unwrap_or(0);
        let none_label = shell.ui().global::<MusicView>().get_bound_bg_none().to_string();
        crate::screens::practice::open_background_grid_with_first(shell, "music.panel.bound-bg", 0, &game, at, none_label);
    }

    fn set_bound_bg_choice(&mut self, shell: &mut Shell, choice: usize) {
        let Some(entry) = self.entries.get(self.chosen).cloned() else { return };
        if !entry.looping {
            return;
        }
        let Some((game, ready)) = Self::bg_picker_game(shell) else { return };
        let list = crate::screens::practice::background_list(&ready, &game);
        let bg = match crate::screens::play::stage::round_bg_from_list_index(ready.content(), &game, &list, choice) {
            crate::screens::play::stage::RoundBg::Named(canonical) => Some(canonical),
            _ => None,
        };
        shell.settings.set_bound_background(&entry.key, bg);
        shell.save_settings();
        shell.sound.play(Cue::Pick);
        self.show(shell);
    }

    fn step_bound_bg(&mut self, shell: &mut Shell, by: i32) {
        let Some(entry) = self.entries.get(self.chosen).cloned() else { return };
        if !entry.looping {
            return;
        }
        let Some((game, ready)) = Self::bg_picker_game(shell) else { return };
        let list = crate::screens::practice::background_list(&ready, &game);
        let count = 1 + list.len();
        let now = shell
            .settings
            .bound_background(&entry.key)
            .map(|canonical| {
                crate::screens::play::stage::list_index_for_round_bg(
                    ready.content(),
                    &game,
                    &list,
                    &crate::screens::play::stage::RoundBg::Named(canonical.to_string()),
                )
            })
            .unwrap_or(0);
        let next = (now as i32 + by).rem_euclid(count as i32) as usize;
        self.set_bound_bg_choice(shell, next);
    }

    pub fn activate(&mut self, shell: &mut Shell, id: &str, index: i32) {
        match id {
            "music.tab" => {
                let next = Filter::from_index(index);
                self.set_filter(shell, next);
            }
            "music.list" => {
                if let Ok(idx) = usize::try_from(index) {
                    self.toggle_play_at(shell, idx);
                }
            }
            "music.star" => {
                if let Ok(idx) = usize::try_from(index) {
                    self.toggle_favorite_at(shell, idx);
                }
            }
            "music.panel.play" => {
                if !self.entries.is_empty() {
                    self.toggle_play_at(shell, self.chosen);
                }
            }
            "music.panel.prev" => {
                if !self.entries.is_empty() {
                    let prev = (self.chosen + self.entries.len() - 1) % self.entries.len();
                    self.play_at(shell, prev);
                    shell.nav.focus("music.list", prev as i32);
                }
            }
            "music.panel.next" => {
                if !self.entries.is_empty() {
                    let next = (self.chosen + 1) % self.entries.len();
                    self.play_at(shell, next);
                    shell.nav.focus("music.list", next as i32);
                }
            }
            "music.panel.fav" => {
                if !self.entries.is_empty() {
                    self.toggle_favorite_at(shell, self.chosen);
                }
            }
            "music.panel.menu-bgm" => self.toggle_menu_bgm_selected(shell),
            "music.panel.bound-bg" => self.open_bound_bg_picker(shell),
            "music.panel.menu-game" => self.step_menu_target_game(shell, 1),
            "music.panel.reset-menu" => {
                let target_game = self.resolved_menu_target(shell);
                shell.settings.set_menu_bgm_for(&target_game, None);
                shell.save_settings();
                shell.sync_menu_bgm();
                shell.sound.play(Cue::Pick);
                self.show(shell);
            }
            "music.panel.battle-mode" => {
                let next = FavoriteBgmMode::from_index(shell.settings.favorite_battle_bgm.as_index() as i32 + 1);
                self.set_battle_mode(shell, next);
            }
            "music.panel.fav-battles" => {
                let all = music::catalog(&shell.games);
                let mut added = false;
                for entry in all {
                    if entry.is_battle_theme && entry.looping && !shell.settings.is_favorite_music(&entry.key) {
                        shell.settings.favorite_music.push(entry.key);
                        added = true;
                    }
                }
                if added {
                    shell.save_settings();
                    shell.sound.play(Cue::Pick);
                } else {
                    shell.sound.play(Cue::Refused);
                }
                self.show(shell);
            }
            "music.panel.clear-favs" => {
                if !shell.settings.favorite_music.is_empty() {
                    shell.settings.favorite_music.clear();
                    shell.save_settings();
                    shell.sound.play(Cue::Pick);
                }
                self.show(shell);
            }
            _ => {}
        }
    }

    pub fn step(&mut self, shell: &mut Shell, id: &str, _index: i32, by: i32) {
        match id {
            "music.panel.battle-mode" => {
                let next = FavoriteBgmMode::from_index(shell.settings.favorite_battle_bgm.as_index() as i32 + by);
                self.set_battle_mode(shell, next);
            }
            "music.panel.menu-game" => self.step_menu_target_game(shell, by),
            "music.panel.bound-bg" => self.step_bound_bg(shell, by),
            _ => {}
        }
    }

    pub fn choose(&mut self, shell: &mut Shell, id: &str, _index: i32, choice: i32) {
        match id {
            "music.panel.battle-mode" => self.set_battle_mode(shell, FavoriteBgmMode::from_index(choice)),
            "music.panel.bound-bg" if choice >= 0 => self.set_bound_bg_choice(shell, choice as usize),
            _ => {}
        }
    }

    pub fn focused(&mut self, shell: &mut Shell, id: &str, index: i32) {
        if (id == "music.list" || id == "music.star")
            && let Ok(at) = usize::try_from(index)
            && at < self.entries.len()
            && at != self.chosen
        {
            self.chosen = at;
            self.show(shell);
        }
    }

    pub fn key(&mut self, shell: &mut Shell, key: &KeyPress) -> bool {
        if key.repeat {
            return false;
        }
        if key.code == KeyCode::KeyF && !self.entries.is_empty() {
            self.toggle_favorite_at(shell, self.chosen);
            return true;
        }
        false
    }

    pub fn action(&mut self, shell: &mut Shell, action: Action) -> bool {
        match action {
            Action::Previous => {
                self.step_filter(shell, -1);
                true
            }
            Action::Next => {
                self.step_filter(shell, 1);
                true
            }
            Action::Alternate => {
                if !self.entries.is_empty() {
                    self.toggle_favorite_at(shell, self.chosen);
                }
                true
            }
            _ => false,
        }
    }

    pub fn frame(&mut self, shell: &mut Shell) {
        if !self.open {
            return;
        }
        crate::screens::practice::poll_background_thumbs(shell);
        if self.last_preview.as_deref() != shell.sound.preview_key()
            || self.last_extra_sound != shell.games.extra_sound_count()
        {
            self.show(shell);
        }
    }
}
