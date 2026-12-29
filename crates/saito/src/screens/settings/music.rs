//! Music library & favorites, Settings' Audio subscreen (`S-135`).
//!
//! Lists BGM tracks from loaded games and optional ROMs, lets the player preview
//! any track (including non-looping short jingles), star looping tracks for per-round battle
//! rotation, and pin a custom main-menu BGM.

use crate::input::{Action, KeyPress};
use crate::music::{self, CatalogEntry};
use crate::screens::ScreenId;
use crate::settings::FavoriteBgmMode;
use crate::shell::Shell;
use crate::sound::Cue;
use i_slint_backend_winit::winit::keyboard::KeyCode;
use saito_ui::{MusicTrackRow, MusicView, SettingsView, Tab};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Focus view name for the music library subscreen.
const VIEW: &str = "settings.music";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SceneSlot {
    MenuGlobal,
    MenuTitle,
    MenuSub,
    EscNormal,
    EscMatchPoint,
    EscFinal,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Filter {
    #[default]
    All,
    Favorites,
    DrawPool,
    Exe1,
    Exe2,
    Exe3,
    Exe4,
    Exe45,
    Exe5,
    Exe5Ds,
    Exe6,
    Oss,
    ExeGp,
    ExeN1B,
    ExeTm,
    ExeWs,
    Doja(saito_audio::mfi::Game),
}

impl Filter {
    const ALL: [Filter; 18] = [
        Filter::All,
        Filter::Favorites,
        Filter::DrawPool,
        Filter::Exe1,
        Filter::Exe2,
        Filter::Exe3,
        Filter::Exe4,
        Filter::Exe45,
        Filter::Exe5,
        Filter::Exe5Ds,
        Filter::Exe6,
        Filter::Oss,
        Filter::ExeGp,
        Filter::ExeN1B,
        Filter::ExeTm,
        Filter::ExeWs,
        Filter::Doja(saito_audio::mfi::Game::Pon),
        Filter::Doja(saito_audio::mfi::Game::Lon),
    ];

    fn matches(self, entry: &CatalogEntry, shell: &Shell) -> bool {
        match self {
            Filter::All => true,
            Filter::Favorites => shell.settings.is_favorite_music(&entry.key),
            Filter::DrawPool => {
                shell.settings.is_favorite_music(&entry.key) && shell.settings.is_in_favorite_pool(&entry.key)
            }
            Filter::Exe1 => entry.game == "exe1" && !entry.is_ds,
            Filter::Exe2 => entry.game == "exe2" && !entry.is_ds,
            Filter::Exe3 => entry.game == "exe3" && !entry.is_ds,
            Filter::Exe45 => entry.game == "exe45",
            Filter::ExeGp => entry.game == "exegp",
            Filter::ExeN1B => entry.game == saito_extract::EXEN1B_GAME,
            Filter::ExeTm => entry.game == saito_extract::EXETM_GAME,
            Filter::ExeWs => entry.game == saito_extract::EXEWS_GAME,
            Filter::Doja(game) => entry.game == game.id(),
            Filter::Exe4 => entry.game == "exe4" && !entry.is_ds,
            Filter::Exe5 => entry.game == "exe5" && !entry.is_ds,
            Filter::Exe5Ds => entry.game == "exe5" && entry.is_ds,
            Filter::Exe6 => entry.game == "exe6" && !entry.is_ds,
            Filter::Oss => entry.game == oss_compat::ROOT,
        }
    }
}

#[derive(Default)]
pub struct MusicLibrary {
    open: bool,
    filter: Filter,
    // Index the tabs actually displayed, including independently imported games.
    filters: Vec<Filter>,
    chosen: usize,
    /// Which game's main-menu BGM slot is currently being viewed/edited (`S-144`).
    menu_target_game: String,
    /// Filtered entries currently displayed in `MusicView.rows`.
    entries: Vec<CatalogEntry>,
    bound_backgrounds: Vec<String>,
    /// Last preview key seen on screen, so UI refreshes automatically when a short jingle finishes.
    last_preview: Option<String>,
    /// Generation counter canceling stale async GCN preview preloads when the player switches tracks or closes the screen.
    preview_seq: Arc<AtomicU64>,
    /// Tracks both playable games and optional ROMs, including replacements.
    music_revision: u64,
}

impl MusicLibrary {
    fn filter_index(&self) -> i32 {
        self.filters.iter().position(|&f| f == self.filter).unwrap_or(0) as i32
    }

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
            shell.nav.focus("music.tab", self.filter_index());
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
            self.preview_seq.fetch_add(1, Ordering::AcqRel);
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
        let pool_count = count_for(Filter::DrawPool);
        let tab_all = view.get_tab_all().to_string();
        let tab_fav = view.get_tab_favorites().to_string();
        let tab_pool = view.get_tab_pool().to_string();
        let lang = shell.i18n.code;
        self.filters = Filter::ALL.into_iter().filter(|&f| match f {
            Filter::Oss => shell.games.get(oss_compat::ROOT).is_some(),
            Filter::Exe45 | Filter::ExeGp | Filter::ExeN1B | Filter::ExeTm | Filter::ExeWs | Filter::Doja(_) => count_for(f) > 0,
            _ => true,
        }).collect();
        let tabs: Vec<Tab> = self.filters.iter()
            .map(|&f| {
                let n = count_for(f);
                let n_str = n.to_string();
                let label = match f {
                    Filter::All => crate::lang::format_parens(&tab_all, &n_str, lang),
                    Filter::Favorites => crate::lang::format_parens(&format!("★ {tab_fav}"), &n_str, lang),
                    Filter::DrawPool => crate::lang::format_parens(&tab_pool, &n_str, lang),
                    Filter::Exe1 => crate::lang::format_parens(&music::game_badge("exe1", false), &n_str, lang),
                    Filter::Exe2 => crate::lang::format_parens(&music::game_badge("exe2", false), &n_str, lang),
                    Filter::Exe3 => crate::lang::format_parens(&music::game_badge("exe3", false), &n_str, lang),
                    Filter::Exe45 => crate::lang::format_parens(&music::game_badge("exe45", false), &n_str, lang),
                    Filter::ExeGp => crate::lang::format_parens(&music::game_badge("exegp", false), &n_str, lang),
                    Filter::ExeN1B => crate::lang::format_parens(&music::game_badge(saito_extract::EXEN1B_GAME, false), &n_str, lang),
                    Filter::ExeTm => crate::lang::format_parens(&music::game_badge(saito_extract::EXETM_GAME, false), &n_str, lang),
                    Filter::ExeWs => crate::lang::format_parens(&music::game_badge(saito_extract::EXEWS_GAME, false), &n_str, lang),
                    Filter::Doja(game) => crate::lang::format_parens(game.label(), &n_str, lang),
                    Filter::Exe4 => crate::lang::format_parens(&music::game_badge("exe4", false), &n_str, lang),
                    Filter::Exe5 => crate::lang::format_parens(&music::game_badge("exe5", false), &n_str, lang),
                    Filter::Exe5Ds => crate::lang::format_parens(&music::game_badge("exe5", true), &n_str, lang),
                    Filter::Exe6 => crate::lang::format_parens(&music::game_badge("exe6", false), &n_str, lang),
                    Filter::Oss => crate::lang::format_parens(&music::game_badge(oss_compat::ROOT, false), &n_str, lang),
                };
                let enabled = matches!(f, Filter::All | Filter::Favorites | Filter::DrawPool) || n > 0;
                Tab { text: label.into(), enabled, flagged: false }
            })
            .collect();

        // If current game filter has no loaded tracks, fall back to All.
        if !matches!(self.filter, Filter::All | Filter::Favorites | Filter::DrawPool) && count_for(self.filter) == 0 {
            self.filter = Filter::All;
        }

        let entries = all.iter().filter(|e| self.filter.matches(e, shell)).cloned().collect();
        self.update_entries(entries, shell.games.music_revision);

        let preview_key = shell.sound.preview_key().map(str::to_string);
        self.last_preview = preview_key.clone();
        let target_games = Self::menu_target_games(shell);
        let target_game = self.resolved_menu_target(shell);
        let split_menu = shell.settings.split_menu_bgm;
        let custom_menu_key = shell.settings.menu_bgm_for(&target_game);
        let default_menu_key = music::default_menu_bgm_key(&target_game);
        let effective_menu_key = music::effective_menu_bgm_key(&target_game, custom_menu_key);
        let is_custom_menu = custom_menu_key.is_some_and(|k| k != default_menu_key);

        let custom_sub_key = shell.settings.submenu_bgm_for(&target_game);
        let default_sub_key = music::default_submenu_bgm_key(&target_game);
        let effective_sub_key = music::effective_submenu_bgm_key(&target_game, custom_sub_key);
        let is_custom_sub = custom_sub_key.is_some_and(|k| k != default_sub_key);

        let esc_custom = [
            shell.settings.escalating_bgm_for(&target_game, 0),
            shell.settings.escalating_bgm_for(&target_game, 1),
            shell.settings.escalating_bgm_for(&target_game, 2),
        ];

        let tag_menu = view.get_tag_menu().to_string();
        let tag_title = view.get_tag_title().to_string();
        let tag_submenu = view.get_tag_submenu().to_string();
        let tag_esc = [
            view.get_tag_esc1().to_string(),
            view.get_tag_esc2().to_string(),
            view.get_tag_esc3().to_string(),
        ];

        let scene_tag_for = |key: &str| -> String {
            let mut tags = Vec::new();
            if split_menu {
                if key == effective_menu_key {
                    tags.push(tag_title.as_str());
                }
                if key == effective_sub_key {
                    tags.push(tag_submenu.as_str());
                }
            } else if key == effective_menu_key {
                tags.push(tag_menu.as_str());
            }
            for (i, custom) in esc_custom.iter().enumerate() {
                if *custom == Some(key) {
                    tags.push(tag_esc[i].as_str());
                }
            }
            tags.join(" · ")
        };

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
                in_pool: shell.settings.is_in_favorite_pool(&e.key),
                playing: preview_key.as_deref() == Some(e.key.as_str()),
                scene_tag: scene_tag_for(&e.key).into(),
            })
            .collect();

        let format_slot = |key: &str| -> String {
            music::parse_track_key(key)
                .map(|(g, s)| music::track_full_name(g, s))
                .unwrap_or_default()
        };
        let default_word = view.get_slot_default_word().to_string();
        let esc_label = |tier: usize| -> String {
            match esc_custom[tier] {
                Some(k) => format_slot(k),
                None => format!(
                    "{default_word} ({})",
                    format_slot(&music::default_escalating_bgm_key(&target_game, tier))
                ),
            }
        };

        view.set_tabs(ModelRc::new(VecModel::from(tabs)));
        view.set_filter(self.filter_index());
        view.set_rows(ModelRc::new(VecModel::from(rows)));
        view.set_total_count(all.len() as i32);
        view.set_favorite_count(fav_count as i32);
        view.set_pool_count(pool_count as i32);
        view.set_has_saved_pool(!shell.settings.favorite_pool.is_empty());
        view.set_favorite_battle_bgm(shell.settings.favorite_battle_bgm.as_index() as i32);
        view.set_split_menu_bgm(split_menu);
        view.set_menu_target_game(Shell::game_name(&target_game).into());
        view.set_menu_target_multi(target_games.len() > 1);
        view.set_has_custom_scene_bgm(shell.settings.has_custom_scene_bgm_for(&target_game));
        view.set_slot_menu_label(format_slot(&effective_menu_key).into());
        view.set_slot_menu_custom(is_custom_menu);
        view.set_slot_submenu_label(format_slot(&effective_sub_key).into());
        view.set_slot_submenu_custom(is_custom_sub);
        view.set_slot_esc1_label(esc_label(0).into());
        view.set_slot_esc1_custom(esc_custom[0].is_some());
        view.set_slot_esc2_label(esc_label(1).into());
        view.set_slot_esc2_custom(esc_custom[1].is_some());
        view.set_slot_esc3_label(esc_label(2).into());
        view.set_slot_esc3_custom(esc_custom[2].is_some());

        view.set_is_playing(preview_key.is_some());
        view.set_playing_label(
            preview_key
                .as_deref()
                .and_then(music::parse_track_key)
                .map(|(g, s)| music::track_full_name(g, s))
                .unwrap_or_default()
                .into(),
        );

        self.show_selection(shell);
    }

    // Pointer down moves focus before the click arrives. Replacing the list
    // model here would discard the pressed row before pointer up.
    fn show_selection(&self, shell: &Shell) {
        let ui = shell.ui();
        let view = ui.global::<MusicView>();
        view.set_chosen(if self.entries.is_empty() { -1 } else { self.chosen as i32 });
        if let Some(sel) = self.entries.get(self.chosen)
            && let Some(row) = view.get_rows().row_data(self.chosen)
        {
            view.set_has_selected(true);
            view.set_selected_game(row.game);
            view.set_selected_title(row.title);
            view.set_selected_looping(row.looping);
            view.set_selected_favorite(row.favorite);
            view.set_selected_in_pool(row.in_pool);
            view.set_selected_has_scene(!row.scene_tag.is_empty());
            view.set_selected_playing(row.playing);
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
            view.set_selected_in_pool(false);
            view.set_selected_has_scene(false);
            view.set_selected_playing(false);
            view.set_selected_bound_bg(Default::default());
        }
    }

    fn update_entries(&mut self, entries: Vec<CatalogEntry>, revision: u64) {
        if self.music_revision != revision {
            self.music_revision = revision;
            // Earlier albums can arrive while a track is selected or previewing.
            if let Some(previous) = self.entries.get(self.chosen) {
                self.chosen = entries.iter().position(|e| e.key == previous.key).unwrap_or(0);
            }
        }
        self.chosen = self.chosen.min(entries.len().saturating_sub(1));
        self.entries = entries;
    }

    fn start_preview_resolved(&mut self, shell: &mut Shell, key: &str, theme: saito_audio::Theme, looping: bool) {
        let seq = self.preview_seq.fetch_add(1, Ordering::AcqRel) + 1;
        if let saito_audio::AudioBank::Gcn(ref bank) = theme.bank {
            let song_id = saito_audio::gcn::SongId(theme.song);
            if bank.try_get_loaded(song_id).is_none() {
                let bank = bank.clone();
                let key = key.to_string();
                let song = theme.song;
                let seq_ref = self.preview_seq.clone();
                let _ = saito_threads::spawn("preloading EXETM preview", move || {
                    if bank.preload(song_id) {
                        let _ = slint::invoke_from_event_loop(move || {
                            crate::with_app(|app| {
                                if seq_ref.load(Ordering::Acquire) == seq && app.shell.screen() == ScreenId::Settings {
                                    app.shell.sound.start_preview(&key, saito_audio::Theme::gcn(bank, song), looping);
                                }
                            });
                        });
                    }
                });
                return;
            }
        }
        shell.sound.start_preview(key, theme, looping);
    }

    fn toggle_play_at(&mut self, shell: &mut Shell, index: usize) {
        let Some(entry) = self.entries.get(index).cloned() else { return };
        self.chosen = index;
        if shell.sound.preview_key() == Some(entry.key.as_str()) {
            self.preview_seq.fetch_add(1, Ordering::AcqRel);
            shell.sound.stop_preview();
        } else if let Some((theme, looping)) = music::resolve_preview(&shell.games, &entry.key) {
            self.start_preview_resolved(shell, &entry.key, theme, looping);
        } else {
            shell.sound.play(Cue::Refused);
        }
        self.show(shell);
    }

    fn play_at(&mut self, shell: &mut Shell, index: usize) {
        let Some(entry) = self.entries.get(index).cloned() else { return };
        self.chosen = index;
        if let Some((theme, looping)) = music::resolve_preview(&shell.games, &entry.key) {
            self.start_preview_resolved(shell, &entry.key, theme, looping);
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

    fn toggle_pool_at(&mut self, shell: &mut Shell, index: usize) {
        let Some(entry) = self.entries.get(index).cloned() else { return };
        self.chosen = index;
        if !entry.looping || !shell.settings.is_favorite_music(&entry.key) {
            shell.sound.play(Cue::Refused);
            return;
        }
        shell.settings.toggle_favorite_pool(&entry.key);
        shell.save_settings();
        shell.sound.play(Cue::Pick);
        self.show(shell);
    }

    fn scene_slots(split_menu: bool) -> &'static [SceneSlot] {
        if split_menu {
            &[
                SceneSlot::MenuTitle,
                SceneSlot::MenuSub,
                SceneSlot::EscNormal,
                SceneSlot::EscMatchPoint,
                SceneSlot::EscFinal,
            ]
        } else {
            &[
                SceneSlot::MenuGlobal,
                SceneSlot::EscNormal,
                SceneSlot::EscMatchPoint,
                SceneSlot::EscFinal,
            ]
        }
    }

    fn open_scene_bgm_picker(&mut self, shell: &mut Shell) {
        let Some(entry) = self.entries.get(self.chosen).cloned() else { return };
        if !entry.looping {
            shell.sound.play(Cue::Refused);
            return;
        }
        let target_game = self.resolved_menu_target(shell);
        let split_menu = shell.settings.split_menu_bgm;
        let slots = Self::scene_slots(split_menu);
        let ui = shell.ui();
        let view = ui.global::<MusicView>();
        let default_word = view.get_slot_default_word().to_string();

        let format_track = |key: &str| -> String {
            music::parse_track_key(key)
                .map(|(g, s)| music::track_full_name(g, s))
                .unwrap_or_default()
        };

        let mut labels = Vec::with_capacity(slots.len());
        let mut chosen = 0usize;
        for (idx, &slot) in slots.iter().enumerate() {
            let (name, is_cur, cur_label) = match slot {
                SceneSlot::MenuGlobal | SceneSlot::MenuTitle => {
                    let cur = shell.settings.menu_bgm_for(&target_game);
                    let eff = music::effective_menu_bgm_key(&target_game, cur);
                    let name = if matches!(slot, SceneSlot::MenuTitle) {
                        view.get_slot_title_name().to_string()
                    } else {
                        view.get_slot_menu_name().to_string()
                    };
                    let label = if cur.is_some() {
                        format_track(&eff)
                    } else {
                        crate::lang::format_parens(&default_word, &format_track(&eff), shell.i18n.code)
                    };
                    (name, eff == entry.key, label)
                }
                SceneSlot::MenuSub => {
                    let cur = shell.settings.submenu_bgm_for(&target_game);
                    let eff = music::effective_submenu_bgm_key(&target_game, cur);
                    let label = if cur.is_some() {
                        format_track(&eff)
                    } else {
                        crate::lang::format_parens(&default_word, &format_track(&eff), shell.i18n.code)
                    };
                    (view.get_slot_submenu_name().to_string(), eff == entry.key, label)
                }
                SceneSlot::EscNormal | SceneSlot::EscMatchPoint | SceneSlot::EscFinal => {
                    let tier = match slot {
                        SceneSlot::EscNormal => 0,
                        SceneSlot::EscMatchPoint => 1,
                        _ => 2,
                    };
                    let cur = shell.settings.escalating_bgm_for(&target_game, tier);
                    let name = match tier {
                        0 => view.get_slot_esc1_name().to_string(),
                        1 => view.get_slot_esc2_name().to_string(),
                        _ => view.get_slot_esc3_name().to_string(),
                    };
                    let label = match cur {
                        Some(k) => format_track(k),
                        None => format!(
                            "{default_word} ({})",
                            format_track(&music::default_escalating_bgm_key(&target_game, tier))
                        ),
                    };
                    (name, cur == Some(entry.key.as_str()), label)
                }
            };
            if is_cur {
                chosen = idx;
                labels.push(format!("✓ {name} — {cur_label}"));
            } else {
                labels.push(format!("{name} — {cur_label}"));
            }
        }
        shell.pick("music.panel.scene-bgm", 0, labels, chosen);
    }

    fn apply_scene_bgm_choice(&mut self, shell: &mut Shell, choice: usize) {
        let Some(entry) = self.entries.get(self.chosen).cloned() else { return };
        if !entry.looping {
            shell.sound.play(Cue::Refused);
            return;
        }
        let target_game = self.resolved_menu_target(shell);
        let slots = Self::scene_slots(shell.settings.split_menu_bgm);
        let Some(&slot) = slots.get(choice) else { return };
        match slot {
            SceneSlot::MenuGlobal | SceneSlot::MenuTitle => {
                let default_key = music::default_menu_bgm_key(&target_game);
                let current = shell.settings.menu_bgm_for(&target_game);
                if entry.key == default_key || current == Some(entry.key.as_str()) {
                    shell.settings.set_menu_bgm_for(&target_game, None);
                } else {
                    shell.settings.set_menu_bgm_for(&target_game, Some(entry.key));
                }
                shell.sync_menu_bgm();
            }
            SceneSlot::MenuSub => {
                let default_key = music::default_submenu_bgm_key(&target_game);
                let current = shell.settings.submenu_bgm_for(&target_game);
                if entry.key == default_key || current == Some(entry.key.as_str()) {
                    shell.settings.set_submenu_bgm_for(&target_game, None);
                } else {
                    shell.settings.set_submenu_bgm_for(&target_game, Some(entry.key));
                }
                shell.sync_menu_bgm();
            }
            SceneSlot::EscNormal | SceneSlot::EscMatchPoint | SceneSlot::EscFinal => {
                let tier = match slot {
                    SceneSlot::EscNormal => 0,
                    SceneSlot::EscMatchPoint => 1,
                    _ => 2,
                };
                let current = shell.settings.escalating_bgm_for(&target_game, tier);
                if current == Some(entry.key.as_str()) {
                    shell.settings.set_escalating_bgm_for(&target_game, tier, None);
                } else {
                    shell.settings.set_escalating_bgm_for(&target_game, tier, Some(entry.key));
                }
            }
        }
        shell.save_settings();
        shell.sound.play(Cue::Pick);
        self.show(shell);
    }

    fn set_split_menu_bgm(&mut self, shell: &mut Shell, split: bool) {
        if shell.settings.split_menu_bgm == split {
            return;
        }
        shell.settings.split_menu_bgm = split;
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
        let enabled = matches!(filter, Filter::All | Filter::Favorites | Filter::DrawPool)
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
        let cur = self.filter_index();
        let count = self.filters.len() as i32;
        for step in 1..=count {
            let candidate = self.filters[(cur + by.signum() * step).rem_euclid(count) as usize];
            let enabled = matches!(candidate, Filter::All | Filter::Favorites | Filter::DrawPool)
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
        self.bound_backgrounds = list;
        let none_label = shell.ui().global::<MusicView>().get_bound_bg_none().to_string();
        crate::screens::practice::open_background_grid_with_first(shell, "music.panel.bound-bg", 0, &game, at, none_label);
    }

    fn set_bound_bg_choice(&mut self, shell: &mut Shell, choice: usize) {
        let Some(entry) = self.entries.get(self.chosen).cloned() else { return };
        if !entry.looping {
            return;
        }
        let Some((game, ready)) = Self::bg_picker_game(shell) else { return };
        let bg = match crate::screens::play::stage::round_bg_from_list_index(ready.content(), &game, &self.bound_backgrounds, choice) {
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
        self.bound_backgrounds = list;
        self.set_bound_bg_choice(shell, next);
    }

    pub fn activate(&mut self, shell: &mut Shell, id: &str, index: i32) {
        match id {
            "music.tab" => {
                if let Some(&next) = self.filters.get(index as usize) {
                    self.set_filter(shell, next);
                }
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
            "music.panel.pool" => {
                if !self.entries.is_empty() {
                    self.toggle_pool_at(shell, self.chosen);
                }
            }
            "music.panel.clear-pool" => {
                if shell.settings.clear_favorite_pool() {
                    shell.save_settings();
                    shell.sound.play(Cue::Pick);
                }
                self.show(shell);
            }
            "music.panel.scene-bgm" => self.open_scene_bgm_picker(shell),
            "music.panel.split-menu" => self.set_split_menu_bgm(shell, !shell.settings.split_menu_bgm),
            "music.panel.bound-bg" => self.open_bound_bg_picker(shell),
            "music.panel.menu-game" => self.step_menu_target_game(shell, 1),
            "music.panel.reset-menu" => {
                let target_game = self.resolved_menu_target(shell);
                shell.settings.reset_scene_bgms_for(&target_game);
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
                if !shell.settings.favorite_music.is_empty() || !shell.settings.favorite_pool.is_empty() {
                    shell.settings.favorite_music.clear();
                    shell.settings.favorite_pool.clear();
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
            "music.panel.split-menu" => self.set_split_menu_bgm(shell, by > 0),
            "music.panel.menu-game" => self.step_menu_target_game(shell, by),
            "music.panel.bound-bg" => self.step_bound_bg(shell, by),
            _ => {}
        }
    }

    pub fn choose(&mut self, shell: &mut Shell, id: &str, _index: i32, choice: i32) {
        match id {
            "music.panel.battle-mode" => self.set_battle_mode(shell, FavoriteBgmMode::from_index(choice)),
            "music.panel.split-menu" => self.set_split_menu_bgm(shell, choice == 1),
            "music.panel.scene-bgm" if choice >= 0 => self.apply_scene_bgm_choice(shell, choice as usize),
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
            self.show_selection(shell);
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
        if key.code == KeyCode::KeyP && !self.entries.is_empty() {
            self.toggle_pool_at(shell, self.chosen);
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
        if self.music_revision != shell.games.music_revision {
            let focus = shell.nav.focused().cloned();
            let tab = focus.as_ref().filter(|k| k.id == "music.tab").and_then(|k| self.filters.get(k.index as usize)).copied();
            self.show(shell);
            if let Some(key) = focus {
                match key.id.as_str() {
                    // Stars only exist for visible looping rows. The list can reveal any track.
                    "music.list" | "music.star" if !self.entries.is_empty() => shell.nav.focus("music.list", self.chosen as i32),
                    "music.tab" | "music.list" | "music.star" => {
                        let index = tab.and_then(|old| self.filters.iter().position(|&f| f == old));
                        shell.nav.focus("music.tab", index.map_or_else(|| self.filter_index(), |i| i as i32));
                    }
                    _ => {}
                }
            }
        } else if self.last_preview.as_deref() != shell.sound.preview_key() {
            self.show(shell);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(all(target_os = "linux", pon))]
    #[test]
    #[ignore = "requires a display, fresh SAITO_DATA and both DoJa ScratchPads"]
    fn library_pointer_preview() {
        use slint::platform::{PointerEventButton as Button, WindowEvent as W};
        use std::{cell::RefCell, rc::Rc, time::{Duration, Instant}};

        crate::select_backend(true).unwrap();
        crate::lang::register_fonts();
        let ui = saito_ui::AppWindow::new().unwrap();
        let app = Rc::new(RefCell::new(crate::shell::App::new(&ui, true)));
        crate::wire(&ui, &app);
        app.borrow_mut().shell.select_game("exepon");
        // Also exercise the shared list with any locally available GBA banks.
        let mut games = vec!["exelon", "exepon"];
        if let Some(source) = crate::games::Games::test_extra_gba_source() {
            for game in ["exe45", "exegp", "exe1", "exe2"] {
                if let Some(bank) = saito_extract::extract_extra_bgm_bank(&source, game) {
                    app.borrow_mut().shell.games.insert_extra_sound(game, Arc::new(bank));
                    games.push(game);
                }
            }
        }
        app.borrow_mut().go_now(ScreenId::Settings);
        app.borrow_mut().with_screen(ScreenId::Settings, |screen, shell| screen.activate(shell, "set.music-library", 0));
        let view = ui.global::<MusicView>();
        let catalog = music::catalog(&app.borrow().shell.games);
        let mut actions = Vec::new();
        let mut expected = Vec::new();
        for game in games {
            let badge = music::game_badge(game, false);
            let index = view.get_tabs().iter().position(|tab| tab.text.starts_with(&badge)).unwrap();
            actions.push(("music.tab", index as i32));
            let entries: Vec<_> = catalog.iter().filter(|e| e.game == game).collect();
            let count = entries.len().min(11);
            // Start off the selected row and keep the clicks inside the visible viewport.
            for row in (1..count).chain([0]) {
                actions.push(("music.list", row as i32));
                expected.push((Some(entries[row].key.clone()), false));
            }
            actions.push(("music.list", 0));
            expected.push((None, false));
            let star = entries.iter().enumerate().skip(1).find(|(_, e)| e.looping).unwrap();
            actions.push(("music.star", star.0 as i32));
            expected.push((None, true));
        }
        ui.global::<saito_ui::Shell>().set_loading(false);
        ui.window().set_size(slint::LogicalSize::new(1120., 820.));
        ui.show().unwrap();
        let mut actions = actions.into_iter();
        let mut pressed = None;
        let mut settling = 6; // Let the screen entrance animation finish.
        let results = Rc::new(RefCell::new(Vec::new()));
        let out = results.clone();
        let timer = slint::Timer::default();
        // Focus changes on a frame between press and release, as in the desktop app.
        timer.start(slint::TimerMode::Repeated, Duration::from_millis(70), move || {
            app.borrow_mut().frame(Instant::now());
            if settling > 0 {
                settling -= 1;
                return;
            }
            if let Some(position) = pressed.take() {
                ui.window().dispatch_event(W::PointerReleased { position, button: Button::Left });
                let key = app.borrow().shell.sound.preview_key().map(str::to_owned);
                let view = ui.global::<MusicView>();
                out.borrow_mut().push((key, view.get_selected_favorite()));
                return;
            }
            let Some((id, row)) = actions.next() else {
                slint::quit_event_loop().unwrap();
                return;
            };
            if id == "music.tab" {
                app.borrow_mut().with_screen(ScreenId::Settings, |screen, shell| screen.activate(shell, id, row));
                return;
            }
            let registry = app.borrow().shell.nav.registry();
            let Some(rect) = registry.borrow().rect(&crate::nav::Key::new(id, row)) else {
                slint::quit_event_loop().unwrap();
                return;
            };
            // Preview-only rows also accept a click where the star would be.
            let track = ui.global::<MusicView>().get_rows().row_data(row as usize).unwrap();
            let x = rect.x + if track.looping { rect.w / 2. } else { rect.w - 10. };
            let position = slint::LogicalPosition::new(x, rect.y + rect.h / 2.);
            ui.window().dispatch_event(W::PointerMoved { position });
            ui.window().dispatch_event(W::PointerPressed { position, button: Button::Left });
            pressed = Some(position);
        });
        slint::run_event_loop().unwrap();
        assert_eq!(*results.borrow(), expected);
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "requires a display and both DoJa ScratchPad fixtures"]
    fn doja_settings_preview() {
        crate::select_backend(true).unwrap();
        crate::lang::register_fonts();
        let ui = saito_ui::AppWindow::new().unwrap();
        let mut app = crate::shell::App::new(&ui, true);
        app.go_now(ScreenId::Settings);
        let env = ui.global::<SettingsView>();
        assert!(env.get_pon_sp().contains("SAITO_PON_SP"));
        assert!(env.get_lon_sp().contains("SAITO_LON_SP"));
        assert!(!env.get_pon_sp_clearable() && !env.get_lon_sp_clearable());
        assert!(app.shell.games.extra_sound("exepon").is_some());
        assert!(app.shell.games.extra_sound("exelon").is_some());
        for (purpose, var) in [("pon-sp", "SAITO_PON_SP"), ("lon-sp", "SAITO_LON_SP")] {
            let path = std::path::PathBuf::from(std::env::var_os(var).unwrap());
            app.with_screen(ScreenId::Settings, |screen, shell| screen.chosen(shell, purpose, &[path]));
        }
        let settings = ui.global::<SettingsView>();
        assert!(settings.get_pon_sp_clearable() && settings.get_lon_sp_clearable());
        // Clearing a manual file reloads the environment bank under the same track key.
        let key = "exepon/mld-00";
        app.shell.set_screen_bgm_override(Some(key.into()));
        let Some(saito_audio::AudioBank::Mfi(bank)) = app.shell.games.extra_sound("exepon") else { panic!() };
        let manual = Arc::downgrade(bank);
        app.with_screen(ScreenId::Settings, |screen, shell| screen.activate(shell, "set.pon-sp-clear", 0));
        app.input(crate::shell::NavInput::Activate("dialog.button".into(), 1));
        assert!(!settings.get_pon_sp_clearable() && settings.get_pon_sp().contains("SAITO_PON_SP"));
        assert_eq!(app.shell.sound.custom_menu_music_key(), Some(key));
        assert!(manual.upgrade().is_none(), "menu music still holds the manual bank");
        app.shell.set_screen_bgm_override(None);
        app.with_screen(ScreenId::Settings, |screen, shell| screen.activate(shell, "set.music-library", 0));
        let view = ui.global::<MusicView>();
        for (name, key) in [("EXEPoN", "exepon/mld-00"), ("EXELoN", "exelon/mld-00")] {
            let index = view.get_tabs().iter().position(|tab| tab.text.starts_with(name)).unwrap();
            app.with_screen(ScreenId::Settings, |screen, shell| screen.activate(shell, "music.tab", index as i32));
            assert_eq!(view.get_rows().row_count(), if name == "EXEPoN" { 11 } else { 10 });
            app.with_screen(ScreenId::Settings, |screen, shell| screen.activate(shell, "music.list", 0));
            assert_eq!(app.shell.sound.preview_key(), Some(key));
            app.with_screen(ScreenId::Settings, |screen, shell| screen.activate(shell, "music.star", 0));
            assert!(app.shell.settings.is_favorite_music(key));
            if name == "EXEPoN" {
                app.with_screen(ScreenId::Settings, |screen, shell| screen.activate(shell, "music.list", 5));
                assert_eq!(app.shell.sound.preview_key(), Some("exepon/mld-05"));
                assert!(!view.get_selected_looping());
                app.with_screen(ScreenId::Settings, |screen, shell| screen.activate(shell, "music.star", 5));
                assert!(!app.shell.settings.is_favorite_music("exepon/mld-05"));
                app.shell.sound.frame(std::time::Instant::now(), Some(600), &mut vec![]);
                assert_eq!(app.shell.sound.preview_key(), None);
            }
        }
    }

    #[test]
    fn extra_gba_refresh_keeps_the_selected_track_when_albums_change() {
        let track = |game: &str| CatalogEntry {
            key: music::track_key(game, "title-screen"),
            game: game.into(),
            song: "title-screen".into(),
            is_ds: false,
            looping: game != "exegp",
            is_battle_theme: false,
        };
        let mut library = MusicLibrary::default();
        library.update_entries(vec![track("exe6")], 1);
        library.update_entries(vec![track("exe45"), track("exe6")], 2);
        assert_eq!(library.chosen, 1);
        library.update_entries(vec![track("exe45"), track("exegp"), track("exe6")], 3);
        assert_eq!(library.chosen, 2);
        library.update_entries(vec![track("exegp"), track("exe6")], 4);
        assert_eq!(library.entries[library.chosen].game, "exe6");
        library.update_entries(vec![], 5);
        assert_eq!(library.chosen, 0);
    }
}
