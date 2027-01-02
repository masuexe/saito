//! In-window Battle Chip GP (EXEGP) screen: Deck Hub, 12-socket Program Deck Editor,
//! and full-viewport 240×160 live battle player.

use crate::input::{Action, KeyPress};
use crate::screens::{Screen, ScreenId};
use crate::shell::Shell;
use web_time::Instant;

#[cfg(not(gp_editor))]
#[derive(Default)]
pub struct Gp;

#[cfg(not(gp_editor))]
impl Screen for Gp {
    fn show(&mut self, shell: &mut Shell) {
        shell.go(ScreenId::Menu);
    }
}

#[cfg(gp_editor)]
mod inner {
    use super::*;
    use crate::gp_net::{NetError, Room, Setup};
    use crate::gp_net::spectate::{Broadcast, Watch, GAME};
    use crate::screens::RoomAction;
    use crate::screens::play::{Play, code_shown, code_typed, session::Net, spectate::DirectoryClient, watch::{room_entries, visible_rooms, room_is_joinable, resolve_room_game}};
    use saito_signaling::spectate::RoomStage;
    use saito_ui::PlayView;
    use crate::gp_runtime::{
        DECK_NAME_MAX, GpBattleAudio, GpRuntime, PRESET_OPPONENTS, SavedDeck,
        blit_gp_frame, clean_deck_name, create_new_deck_in, decks_dir, delete_deck,
        load_or_init_decks_in, preset_opponent_deck, rename_existing_deck, save_existing_deck,
        starter_deck, unique_deck_name,
    };
    use crate::input::{Bindings, bind_cap, pad_cap};
    use crate::nav::Key;
    use crate::shell::{Dialog, button};
    use crate::sound::Cue;
    use crate::stage::Surface;
    use exegp_compat::{Catalog, Chip, Deck, Error, L, NAVIS, R};
    use i_slint_backend_winit::winit::{event::MouseButton, keyboard::KeyCode};
    use saito_gamepad::Button as PadButton;
    use crate::builds::search::{Query, SearchOptions, clean_search_query};
    use saito_battle::input::keys;
    use saito_gp_battle::{DecisionReason, Side, Socket, Stop};
    use saito_gp_render::{CardOverlay, Frame, GpSession, Lang, card_overlay, render_scene};
    use saito_ui::{ButtonKind, GpCatalogRow, GpDeckRow, GpPart, GpSlotItem, GpView};
    use slint::{ComponentHandle, Model, ModelRc, VecModel};
    use std::path::PathBuf;

    const IMPORT_SAV: &str = "gp.import-sav";
    const CONFIRM_DELETE: &str = "gp.delete-confirm";

    const SLOT_TAGS: [&str; 12] = [
        "NAVI", "01", "02", "03", "04", "05", "06", "07", "08", "09", "R", "L",
    ];

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    enum Control {
        Confirm,
        Auto,
        Slot(Side, Socket),
        Menu,
        Speed,
        Language,
    }

    impl Control {
        fn gba(bit: u16) -> Option<Self> {
            match bit {
                keys::A => Some(Self::Confirm),
                keys::B => Some(Self::Auto),
                keys::R => Some(Self::Slot(Side::Left, Socket::R)),
                keys::L => Some(Self::Slot(Side::Left, Socket::L)),
                keys::START => Some(Self::Menu),
                _ => None,
            }
        }

        fn keyboard(bindings: &Bindings, code: KeyCode, local_p2: bool) -> Option<Self> {
            if let Some(bit) = bindings.of_key(code) {
                // F doubles as the default B+Left shortcut in games that support it.
                if !(code == KeyCode::KeyF && bit == crate::input::BACK_SPECIAL) {
                    return Self::gba(bit);
                }
            }
            match code {
                KeyCode::KeyU if local_p2 => Some(Self::Slot(Side::Right, Socket::R)),
                KeyCode::KeyI if local_p2 => Some(Self::Slot(Side::Right, Socket::L)),
                KeyCode::Space => Some(Self::Menu),
                KeyCode::Tab | KeyCode::KeyF => Some(Self::Speed),
                KeyCode::KeyT => Some(Self::Language),
                KeyCode::Escape => Some(Self::Menu),
                _ => None,
            }
        }

        fn pad(bindings: &Bindings, button: PadButton) -> Option<Self> {
            if button == PadButton::Guide {
                Some(Self::Menu)
            } else {
                Self::gba(bindings.of_pad(button))
            }
        }
    }

    fn control_cap(bindings: &Bindings, bit: u16, pad: bool, zh: bool) -> &'static str {
        if !pad {
            return bind_cap(bindings.key(bit));
        }
        // Face buttons have no text cap in the settings UI. Use physical positions
        // here so Xbox and Nintendo button lettering cannot disagree.
        match bindings.pad_button(bit) {
            PadButton::East => if zh { "右面键" } else { "East" },
            PadButton::West => if zh { "左面键" } else { "West" },
            PadButton::North => if zh { "上面键" } else { "North" },
            PadButton::South => if zh { "下面键" } else { "South" },
            button => pad_cap(button),
        }
    }

    fn route_chord(held: u16) -> bool {
        held & (keys::L | keys::R) == (keys::L | keys::R)
    }

    // Opening a local menu stops the clock. A live peer or spectator must
    // still consume the normal stream regardless of local UI state.
    fn battle_rate(online: bool, pvp: bool, menu: bool, fast: bool) -> u32 {
        if online {
            60
        } else if menu {
            0
        } else if fast && !pvp {
            120
        } else {
            60
        }
    }

    struct LiveBattle {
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
        menu: bool,
        result_shown: bool,
        end_hold: u32,
        pvp: bool,
        speed_fast: bool,
        stage: u8,
        bg_id: u8,
        lang: Lang,
        catalog: Catalog,
        decks: [Deck; 2],
        names: [String; 2],
        replay_saved: bool,
        last_ready: [bool; 4],
        pad_hints: bool,
        phone_hints: bool,
    }

    impl LiveBattle {
        fn replay(&self) -> crate::gp_replay::GpReplayFile {
            crate::gp_replay::GpReplayFile::new(
                crate::gp_replay::now_unix_secs(),
                self.names.clone(),
                self.pvp,
                self.session.seed(),
                self.stage,
                self.bg_id,
                self.decks,
                self.session.recorded_inputs(),
            )
        }
    }

    #[derive(Default)]
    struct UndoStack {
        past: Vec<(Deck, usize)>,
        future: Vec<(Deck, usize)>,
    }

    impl UndoStack {
        fn clear(&mut self) {
            self.past.clear();
            self.future.clear();
        }
        fn push(&mut self, snap: (Deck, usize)) {
            self.past.push(snap);
            self.future.clear();
        }
        fn peek_undo(&self) -> Option<(Deck, usize)> {
            self.past.last().copied()
        }
        fn commit_undo(&mut self, cur: (Deck, usize)) {
            if self.past.pop().is_some() {
                self.future.push(cur);
            }
        }
        fn peek_redo(&self) -> Option<(Deck, usize)> {
            self.future.last().copied()
        }
        fn commit_redo(&mut self, cur: (Deck, usize)) {
            if self.future.pop().is_some() {
                self.past.push(cur);
            }
        }
    }

    #[derive(Default)]
    pub struct Gp {
        part: GpPart,
        deck_search: String,
        search_open: bool,
        visible_decks: Vec<usize>,
        editor_tab: usize,
        decks: Vec<SavedDeck>,
        chosen: usize,
        // Match setup
        opponent_idx: usize,
        pvp: bool,
        stage: u8,
        bg_id: u8,
        status_note: String,
        status_error: bool,
        // Editor state
        active_slot: usize,
        trying_deck: bool,
        undo: UndoStack,
        undo_path: Option<PathBuf>,
        pending_delete: Option<PathBuf>,
        name_draft: String,
        search: String,
        library: crate::screens::chip_library::LibraryControls,
        catalog_ids: Vec<u8>,
        inspected_id: u8,
        last_hd_rev: u64,
        // Live battle state
        battle: Option<LiveBattle>,
        battle_round_seq: u32,
        room: Option<Room>,
        room_code: String,
        directory: DirectoryClient,
        room_filter_current: bool,
        watch_return_game: Option<String>,
        watch: Option<Watch>,
        empty_since: Option<Instant>,
        // A rematch may arrive on the very next poll. Keep one complete, local
        // recording for the immediately following match in the same room.
        last_watched: Option<crate::gp_replay::GpReplayFile>,
    }

    impl Gp {
        fn is_zh(shell: &Shell) -> bool {
            shell.i18n.code.starts_with("zh")
        }

        fn active_deck(&self) -> Option<&SavedDeck> {
            self.decks.get(self.chosen)
        }

        fn reload_after_change(&mut self, catalog: &Catalog, name: Option<&str>) {
            self.search_open = false;
            self.deck_search.clear();
            self.reload_decks(catalog, name);
        }

        fn reload_decks(&mut self, catalog: &Catalog, keep_name: Option<&str>) {
            let prev_path = self.active_deck().map(|d| d.path.clone());
            self.decks = load_or_init_decks_in(&decks_dir(), catalog);
            if let Some(name) = keep_name
                && let Some(pos) = self.decks.iter().position(|d| d.name == name)
            {
                self.chosen = pos;
            } else if self.chosen >= self.decks.len() {
                self.chosen = self.decks.len().saturating_sub(1);
            }
            let cur_path = self.active_deck().map(|d| d.path.clone());
            if cur_path != prev_path {
                self.undo.clear();
                self.undo_path = cur_path;
                self.name_draft = self.active_deck().map_or_else(String::new, |d| d.name.clone());
            }
        }

        fn total_opponents(&self) -> usize {
            // 0 = Mirror, 1..=PRESET_OPPONENTS.len() = Presets, rest = Saved player decks.
            1 + PRESET_OPPONENTS.len() + self.decks.len()
        }

        fn opponent_deck(&self, catalog: &Catalog, left: Deck) -> Deck {
            let total = self.total_opponents().max(1);
            let idx = self.opponent_idx % total;
            if idx == 0 {
                left
            } else if idx <= PRESET_OPPONENTS.len() {
                preset_opponent_deck(catalog, idx - 1)
            } else {
                let d_idx = idx - 1 - PRESET_OPPONENTS.len();
                self.decks.get(d_idx).map_or(left, |d| d.deck)
            }
        }

        fn opponent_label(&self, zh: bool) -> String {
            let total = self.total_opponents().max(1);
            let idx = self.opponent_idx % total;
            if idx == 0 {
                if zh { "镜像对战".into() } else { "Mirror Match".into() }
            } else if idx <= PRESET_OPPONENTS.len() {
                let p = &PRESET_OPPONENTS[idx - 1];
                if zh { p.label_zh.into() } else { p.label_en.into() }
            } else {
                let d_idx = idx - 1 - PRESET_OPPONENTS.len();
                let name = self.decks.get(d_idx).map_or("Deck", |d| d.name.as_str());
                if zh { format!("卡组: {name}") } else { format!("Deck: {name}") }
            }
        }

        fn stage_label(stage: u8, zh: bool) -> String {
            let names_zh = ["普通场地", "岩浆场地", "冰面场地", "草地场地", "铝地场地", "空洞场地", "毒地场地"];
            let names_en = ["Normal", "Lava", "Ice", "Grass", "Metal", "Hole", "Poison"];
            let i = usize::from(stage.min(6));
            if zh { names_zh[i].into() } else { names_en[i].into() }
        }

        fn elem_name(elem: u8, zh: bool) -> &'static str {
            let zh_names = ["无", "火", "水", "木", "电"];
            let en_names = ["None", "Fire", "Aqua", "Wood", "Elec"];
            let i = usize::from(elem.min(4));
            if zh { zh_names[i] } else { en_names[i] }
        }

        fn refresh_catalog(&mut self, shell: &mut Shell) {
            self.sync_editor(shell);
            shell.nav.list_to_top(&shell.ui(), "gp.catalog");
        }

        fn chip_label(chip: &Chip, zh: bool) -> String {
            if zh {
                chip.display_name().to_string()
            } else {
                chip.name.clone()
            }
        }

        fn build_slot_items(&self, rt: &mut GpRuntime, deck: Deck, zh: bool) -> Vec<GpSlotItem> {
            let slots = deck.slots();
            (0..12)
                .map(|i| {
                    let id = slots[i];
                    let chip = (id != 0).then(|| rt.catalog.get(id)).flatten();
                    let chip_name = chip.map_or_else(String::new, |c| Self::chip_label(c, zh));
                    let mb_text = match chip {
                        Some(c) => format!("{}MB", c.mb),
                        None => String::new(),
                    };
                    let icon = if id != 0 { rt.icon_image(id) } else { slint::Image::default() };
                    GpSlotItem {
                        tag: SLOT_TAGS[i].into(),
                        chip_name: chip_name.into(),
                        icon,
                        mb_text: mb_text.into(),
                        filled: id != 0,
                        is_navi: i == 0,
                        is_socket: i == R || i == L,
                        selected: self.part == GpPart::Editor && self.active_slot == i,
                    }
                })
                .collect()
        }

        fn filter_rows(&mut self, rows: &[GpDeckRow], fuzzy: bool) {
            // Filter only the displayed rows. Opponents and file operations use the full collection.
            self.visible_decks = crate::builds::search::filter_build_rows(
                rows.iter().map(|row| (row.name.as_str(), row.navi_name.as_str(), "", "")),
                &self.deck_search,
                fuzzy,
            );
        }

        fn visible_chosen(&self) -> Option<usize> {
            self.visible_decks.iter().position(|&i| i == self.chosen)
        }

        fn select_deck(&mut self, shell: &mut Shell, index: usize) {
            if index < self.decks.len() {
                self.chosen = index;
                self.status_note.clear();
                self.status_error = false;
                self.sync_hub(shell);
            }
        }

        fn close_search(&mut self, shell: &mut Shell) {
            self.search_open = false;
            self.deck_search.clear();
            self.sync_hub(shell);
            shell.nav.focus("gp.deck", self.chosen as i32);
        }

        fn sync_hub(&mut self, shell: &mut Shell) {
            let zh = Self::is_zh(shell);
            let ui = shell.ui();
            let view = ui.global::<GpView>();
            view.set_part(self.part);
            view.set_online(self.room.is_some() || self.watch.is_some());
            view.set_watching(self.watch.is_some());
            let fuzzy = shell.settings.search_fuzzy_multilang;
            let hd = shell.settings.hd_chip_art;
            view.set_search_open(self.search_open);
            view.set_deck_search(self.deck_search.as_str().into());
            view.set_total_decks(self.decks.len() as i32);

            let Some(rt) = shell.gp_runtime_mut() else {
                return;
            };
            self.last_hd_rev = rt.poll_hd_art();
            let rows: Vec<GpDeckRow> = self
                .decks
                .iter()
                .map(|saved| {
                    let navi_id = saved.deck.slots()[0];
                    let navi = rt.catalog.get(navi_id);
                    let navi_name = navi.map_or_else(|| format!("#{navi_id}"), |c| Self::chip_label(c, zh));
                    let navi_icon = rt.icon_image(navi_id);
                    let used = saved.deck.used(&rt.catalog);
                    let max = saved.deck.capacity(&rt.catalog);
                    let chips = saved.deck.slots()[1..].iter().filter(|&&id| id != 0).count() as i32;
                    GpDeckRow {
                        name: saved.name.clone().into(),
                        navi_name: navi_name.into(),
                        navi_icon,
                        mb_text: format!("{used}/{max}").into(),
                        chip_count: chips,
                    }
                })
                .collect();
            self.filter_rows(&rows, fuzzy);
            let visible: Vec<_> = self.visible_decks.iter().map(|&i| rows[i].clone()).collect();
            view.set_decks(ModelRc::new(VecModel::from(visible)));
            view.set_chosen_deck(self.visible_chosen().map_or(-1, |row| row as i32));

            if let Some(saved) = self.decks.get(self.chosen).cloned() {
                let navi_id = saved.deck.slots()[0];
                let navi_name = rt
                    .catalog
                    .get(navi_id)
                    .map_or_else(|| format!("#{navi_id}"), |c| Self::chip_label(c, zh));
                let (navi_art, navi_art_hd) = rt.card_image(navi_id, hd);
                let used = saved.deck.used(&rt.catalog);
                let max = saved.deck.capacity(&rt.catalog);
                let r_name = rt
                    .catalog
                    .get(saved.deck.slots()[R])
                    .map_or_else(|| "—".to_string(), |c| Self::chip_label(c, zh));
                let l_name = rt
                    .catalog
                    .get(saved.deck.slots()[L])
                    .map_or_else(|| "—".to_string(), |c| Self::chip_label(c, zh));
                let slot_items = self.build_slot_items(rt, saved.deck, zh);

                view.set_deck_name(saved.name.into());
                view.set_deck_navi_name(navi_name.into());
                view.set_deck_navi_art(navi_art);
                view.set_deck_navi_art_hd(navi_art_hd);
                view.set_deck_mb_summary(format!("{used} / {max} MB").into());
                view.set_deck_slot_summary(format!("R: {r_name}   ·   L: {l_name}").into());
                view.set_slots(ModelRc::new(VecModel::from(slot_items)));
            } else {
                view.set_deck_name("".into());
                view.set_deck_navi_name("".into());
                view.set_deck_navi_art(slint::Image::default());
                view.set_deck_navi_art_hd(false);
                view.set_deck_mb_summary("".into());
                view.set_deck_slot_summary("".into());
                view.set_slots(ModelRc::new(VecModel::from(Vec::new())));
            }

            shell.nav.set_row("gp.deck", self.visible_chosen().unwrap_or(0) as i32);
            if self.part == GpPart::Setup {
                self.sync_setup(shell);
            }
            view.set_status_note(self.status_note.clone().into());
            view.set_status_error(self.status_error);
        }

        fn sync_setup(&self, shell: &Shell) {
            let zh = Self::is_zh(shell);
            let ui = shell.ui();
            let view = ui.global::<GpView>();
            view.set_pvp(self.pvp);
            view.set_opponent_label(self.opponent_label(zh).into());
            view.set_field_label(Self::stage_label(self.stage, zh).into());
            view.set_bg_label(format!("BG {:02}", self.bg_id).into());
        }

        fn open_catalog(&mut self, shell: &mut Shell) {
            self.editor_tab = 1;
            self.sync_editor(shell);
            if self.catalog_ids.is_empty() {
                shell.nav.focus("lib.search", 0);
            } else {
                let row = self.active_deck().and_then(|d| {
                    self.catalog_ids.iter().position(|&id| id == d.deck.slots()[self.active_slot])
                }).unwrap_or(0);
                shell.nav.focus("gp.catalog", row as i32);
            }
        }

        fn return_to_slot(&mut self, shell: &mut Shell) {
            self.editor_tab = 0;
            self.sync_editor(shell);
            shell.nav.focus("gp.slot", self.active_slot as i32);
        }

        fn sync_inspector(&mut self, shell: &mut Shell, chip_id: u8) {
            self.inspected_id = chip_id;
            let zh = Self::is_zh(shell);
            let hd = shell.settings.hd_chip_art;
            let ui = shell.ui();
            let view = ui.global::<GpView>();
            let Some(rt) = shell.gp_runtime_mut() else {
                return;
            };
            self.last_hd_rev = rt.poll_hd_art();
            let Some(chip) = rt.catalog.get(chip_id) else {
                view.set_inspect_art(slint::Image::default());
                view.set_inspect_art_hd(false);
                view.set_inspect_name("".into());
                view.set_inspect_original("".into());
                view.set_inspect_stats("".into());
                view.set_inspect_effect("".into());
                return;
            };
            let name = Self::chip_label(chip, zh);
            let orig = if zh && chip.name != name { chip.name.clone() } else { String::new() };
            let is_navi = NAVIS.contains(&chip.id);
            let stats = if is_navi {
                format!("HP {}   AP {}   CAP {}MB", chip.hp, chip.ap, chip.mb)
            } else {
                format!(
                    "HP {}   SP {}   AP {}   {}MB   {}",
                    chip.hp,
                    chip.sp,
                    chip.ap,
                    chip.mb,
                    Self::elem_name(chip.element, zh)
                )
            };
            let effect = chip
                .zh_hans()
                .map(|t| {
                    if let Some(act) = &t.action {
                        format!("{}  ·  {}", t.effect, act)
                    } else {
                        t.effect.clone()
                    }
                })
                .unwrap_or_default();
            let (art, art_hd) = rt.card_image(chip_id, hd);
            view.set_inspect_art(art);
            view.set_inspect_art_hd(art_hd);
            view.set_inspect_name(name.into());
            view.set_inspect_original(orig.into());
            view.set_inspect_stats(stats.into());
            view.set_inspect_effect(effect.into());
        }

        fn sync_editor(&mut self, shell: &mut Shell) {
            let zh = Self::is_zh(shell);
            let ui = shell.ui();
            let view = ui.global::<GpView>();
            let query = Query::with_options(&self.search, SearchOptions {
                fuzzy_multilang: shell.settings.search_fuzzy_multilang,
                match_description: false,
            });
            view.set_part(GpPart::Editor);
            view.set_editor_tab(self.editor_tab as i32);

            let Some(saved) = self.decks.get(self.chosen).cloned() else {
                self.part = GpPart::Hub;
                self.sync_hub(shell);
                return;
            };
            let Some(rt) = shell.gp_runtime_mut() else {
                return;
            };

            let deck = saved.deck;
            let used = deck.used(&rt.catalog);
            let max = deck.capacity(&rt.catalog);
            let slot_limit = deck.limit();
            let mb_text = format!("{used} / {max} MB  (R/L ≤ {slot_limit}MB)");
            let slot_items = self.build_slot_items(rt, deck, zh);

            view.set_deck_name(
                if self.name_draft.is_empty() {
                    saved.name.clone()
                } else {
                    self.name_draft.clone()
                }
                .into(),
            );
            view.set_status_note(self.status_note.clone().into());
            view.set_status_error(self.status_error);
            view.set_active_slot(self.active_slot as i32);
            view.set_editor_mb_text(mb_text.into());
            view.set_editor_mb_over(used > max);
            view.set_can_undo(!self.undo.past.is_empty());
            view.set_can_redo(!self.undo.future.is_empty());
            view.set_can_clear_slot(self.active_slot != 0 && deck.slots()[self.active_slot] != 0);
            view.set_search(self.search.clone().into());
            view.set_sort(self.library.sort as i32);
            view.set_descending(self.library.descending);
            let mut filters: Vec<_> = (0..5).map(|i| (Self::elem_name(i, zh).into(), 0)).collect();
            filters.push((view.get_fits_label(), 0));
            view.set_filters(self.library.options(&filters));
            view.set_has_filters(self.library.active());
            view.set_slots(ModelRc::new(VecModel::from(slot_items)));

            let editing_navi = self.active_slot == 0;
            let cur_id = deck.slots()[self.active_slot];
            let slot_tag = SLOT_TAGS[self.active_slot];
            let active_summary = match (cur_id != 0).then(|| rt.catalog.get(cur_id)).flatten() {
                Some(c) => format!("{slot_tag} · {} ({}MB)", Self::chip_label(c, zh), c.mb),
                None => format!("{slot_tag} · —"),
            };
            view.set_active_slot_summary(active_summary.into());
            view.set_active_slot_filled(cur_id != 0);
            let mut entries: Vec<&Chip> = rt
                .catalog
                .entries()
                .filter(|c| NAVIS.contains(&c.id) == editing_navi)
                .filter(|c| self.library.matches(c.element.into(), 5))
                .filter(|c| {
                    let (name, other) = if zh { (c.display_name(), c.name.as_str()) } else { (c.name.as_str(), c.display_name()) };
                    query.match_item(name, &[other], None, &[]).is_some()
                })
                .collect();

            entries.sort_by(|a, b| {
                let order = match self.library.sort {
                    1 if zh => a.display_name().cmp(b.display_name()),
                    1 => a.name.cmp(&b.name),
                    2 => a.mb.cmp(&b.mb),
                    3 => a.element.cmp(&b.element),
                    4 => a.ap.cmp(&b.ap),
                    5 => a.hp.cmp(&b.hp),
                    6 => a.sp.cmp(&b.sp),
                    _ => a.id.cmp(&b.id),
                };
                let order = if self.library.descending { order.reverse() } else { order };
                order.then_with(|| a.id.cmp(&b.id))
            });

            let mut rows = Vec::with_capacity(entries.len());
            let mut ids = Vec::with_capacity(entries.len());
            struct CatMeta {
                id: u8,
                name: String,
                original: String,
                mb_text: String,
                stats_short: String,
                element: String,
                equipped: bool,
                fits: bool,
            }
            // Collect metadata first to avoid holding immutable borrow on `rt.catalog` while fetching icons.
            let collected: Vec<CatMeta> = entries
                .into_iter()
                .filter_map(|c| {
                    let fits = deck.replacing(&rt.catalog, self.active_slot, c.id).is_ok();
                    if self.library.selected(5) && !fits {
                        return None;
                    }
                    let mb_text = format!("{}MB", c.mb);
                    let stats_short = if editing_navi {
                        format!("HP {}  AP {}", c.hp, c.ap)
                    } else {
                        format!("HP {}  SP {}  AP {}", c.hp, c.sp, c.ap)
                    };
                    Some(CatMeta {
                        id: c.id,
                        name: Self::chip_label(c, zh),
                        original: c.name.clone(),
                        mb_text,
                        stats_short,
                        element: Self::elem_name(c.element, zh).to_string(),
                        equipped: c.id == cur_id,
                        fits,
                    })
                })
                .collect();

            for m in collected {
                let icon = rt.icon_image(m.id);
                ids.push(m.id);
                rows.push(GpCatalogRow {
                    id: i32::from(m.id),
                    name: m.name.into(),
                    original: m.original.into(),
                    icon,
                    mb_text: m.mb_text.into(),
                    stats_short: m.stats_short.into(),
                    element: m.element.into(),
                    equipped: m.equipped,
                    fits: m.fits,
                });
            }
            self.catalog_ids = ids;
            view.set_catalog(ModelRc::new(VecModel::from(rows)));

            let inspect = if (shell.scale.phone && self.editor_tab == 0)
                || (cur_id != 0 && self.catalog_ids.contains(&cur_id))
            {
                cur_id
            } else {
                self.catalog_ids.first().copied().unwrap_or(0)
            };
            self.sync_inspector(shell, inspect);
        }

        fn open_browser(&mut self, shell: &mut Shell) -> Result<(), NetError> {
            let server = Net::resolve(&shell.settings.signaling_server).server.ok_or(NetError::Unavailable)?;
            self.directory.open(&server);
            shell.nav.open("rooms.", Key::new("rooms.code", 0));
            self.sync_browser(shell);
            Ok(())
        }

        fn sync_browser(&self, shell: &Shell) {
            let ui = shell.ui();
            let view = ui.global::<PlayView>();
            view.set_room_browser(true);
            view.set_room_filter_current(self.room_filter_current);
            view.set_room_loading(self.directory.loading());
            view.set_room_code(code_shown(&self.room_code).into());
            view.set_room_quiet(self.room.is_some());
            view.set_room_error(if self.room.is_some() { view.get_connecting() } else { self.status_note.as_str().into() });
            view.set_room_entries(room_entries(self.directory.rooms(), Some(GAME), self.room_filter_current));
        }

        fn close_browser(&mut self, shell: &mut Shell) {
            if self.directory.is_open() {
                self.directory.close();
                shell.nav.close("rooms.");
                shell.ui().global::<PlayView>().set_room_browser(false);
                self.status_note.clear();
                self.status_error = false;
            }
        }

        fn room_target_available(shell: &Shell, game: &str) -> bool {
            if matches!(game, "exepon" | "exelon") {
                shell.pon_available(game)
            } else {
                shell.games.playable().iter().any(|g| g == game)
            }
        }

        fn enter_room(&mut self, shell: &mut Shell, id: &str, index: i32) -> Result<(), NetError> {
            if self.room.is_some() { return Ok(()); }
            if id.starts_with("rooms.list.") {
                let Some(entry) = visible_rooms(self.directory.rooms(), Some(GAME), self.room_filter_current).get(index as usize).copied() else {
                    return Ok(());
                };
                if id == "rooms.list.join" && !room_is_joinable(entry) { return Ok(()); }
                self.room_code = entry.code.clone();
            }
            let code = saito_signaling::normalize_code(&self.room_code).ok_or(NetError::InvalidCode)?;
            let action = if matches!(id, "rooms.watch-code" | "rooms.list.watch") { RoomAction::Watch } else { RoomAction::Join };
            if let Some(game) = resolve_room_game(None, &code, self.directory.rooms()).filter(|&g| g != GAME) {
                if !Self::room_target_available(shell, game) {
                    self.status_note = crate::errors::UserError::OtherGame { game: Shell::game_name(game) }.line(&shell.ui());
                    self.status_error = true;
                    shell.sound.play(Cue::Refused);
                    self.sync_browser(shell);
                    return Ok(());
                }
                let game = game.to_owned();
                self.close_browser(shell);
                shell.switch_room(game, code, action);
                return Ok(());
            }
            self.connect_gp(shell, action)
        }

        fn connect_gp(&mut self, shell: &mut Shell, action: RoomAction) -> Result<(), NetError> {
            if action == RoomAction::Watch {
                let server = Net::resolve(&shell.settings.signaling_server).server.ok_or(NetError::Unavailable)?;
                self.watch = Some(Watch::connect(&server, &self.room_code)?);
                shell.stay_awake = true;
                self.close_browser(shell);
                self.part = GpPart::Room;
                shell.set_spectating(true);
                self.sync_room(shell);
                shell.nav.focus("gp.watch.leave", 0);
                Ok(())
            } else {
                self.open_room(shell, true)
            }
        }

        fn open_room(&mut self, shell: &mut Shell, guest: bool) -> Result<(), NetError> {
            let deck = self.active_deck().ok_or(NetError::Unavailable)?.deck;
            let net = Net::resolve(&shell.settings.signaling_server);
            let server = net.server.ok_or(NetError::Unavailable)?;
            let link = if guest {
                saito_rtc::Link::join_room(&server, &self.room_code, net.config)?
            } else {
                saito_rtc::Link::create_room(&server, net.config)
            };
            let catalog = shell.gp_runtime_mut().ok_or(NetError::Unavailable)?.catalog.clone();
            self.room = Some(Room::new(link, catalog, deck, guest)?);
            shell.stay_awake = true;
            if guest {
                self.sync_browser(shell);
            } else {
                self.part = GpPart::Room;
                self.sync_room(shell);
                shell.nav.focus("wait.copy", 0);
            }
            Ok(())
        }

        fn sync_room(&self, shell: &Shell) {
            let ui = shell.ui();
            let view = ui.global::<GpView>();
            let play = ui.global::<PlayView>();
            view.set_part(GpPart::Room);
            view.set_watching(self.watch.is_some());
            if let Some(watch) = &self.watch {
                view.set_room_code(code_shown(&self.room_code).into());
                play.set_watch_live_state(crate::spectate::live_state(watch.is_reconnecting(), false, None, Instant::now()));
                play.set_watch_delay(watch.room.as_ref().map_or(0, |r| r.meta.delay_secs as i32));
                play.set_spectators(watch.room.as_ref().map_or(0, |r| r.spectators as i32));
                view.set_net_status(match &watch.room {
                    None => play.get_connecting(),
                    Some(r) if r.meta.stage == RoomStage::Lobby => play.get_watch_stage_lobby(),
                    Some(_) => play.get_watch_stage_loading(),
                });
            } else if let Some(room) = &self.room {
                play.set_invite_direct(false);
                play.set_invite(room.code().map_or_else(|| "···-···".into(), |c| code_shown(c).into()));
                play.set_spectators(room.broadcast.as_ref().map_or(0, |h| h.count as i32));
                play.set_spectate_visibility(Play::visibility_int(Play::remembered_spectate_visibility(shell)));
                play.set_spectate_delay(Play::remembered_spectate_delay(shell) as i32);
            }
        }

        fn poll_watch(&mut self, shell: &mut Shell, now: Instant) {
            let Some(watch) = &mut self.watch else { return };
            let Some(rt) = shell.gp_runtime_mut() else { return };
            let previous_set = watch.stream.set;
            match watch.poll(&rt.catalog, now) {
                Err(why) => self.network_error(shell, why),
                Ok(Some(setup)) => {
                    self.empty_since = None;
                    let names = std::array::from_fn(|i| watch.room.as_ref()
                        .map(|r| &r.meta.names[i]).filter(|name| !name.is_empty()).cloned()
                        .unwrap_or_else(|| format!("P{}", i + 1)));
                    // A delayed tail can be cut short or the relay can skip a set.
                    // Never offer an older recording as the previous match.
                    if watch.stream.set != previous_set.wrapping_add(1).max(1)
                        || !self.battle.as_ref().is_some_and(|b| b.result_shown)
                    {
                        self.clear_watched(shell);
                    }
                    self.begin_battle(shell, setup, 0, true, names);
                    if self.watch.is_some() {
                        shell.nav.focus("gp.watch.settings", 0);
                    }
                }
                Ok(None) if self.part == GpPart::Room => self.sync_room(shell),
                Ok(None) => {}
            }
            let Some(watch) = &self.watch else { return };
            if self.part != GpPart::Battle { return; }
            let ui = shell.ui();
            let play = ui.global::<PlayView>();
            if let Some(r) = &watch.room {
                play.set_spectators(r.spectators as i32);
                play.set_watch_delay(r.meta.delay_secs as i32);
            }
            if watch.stream.frames.is_empty() && !watch.stream.finished {
                self.empty_since.get_or_insert(now);
            } else {
                self.empty_since = None;
            }
            play.set_watch_live_state(crate::spectate::live_state(
                watch.is_reconnecting(), watch.stream.catching_up(), self.empty_since, now,
            ));
        }

        fn save_watched(&mut self, shell: &mut Shell) {
            let Some(replay) = &self.last_watched else { return };
            let ui = shell.ui();
            let view = ui.global::<GpView>();
            if view.get_watch_saved() { return; }
            match crate::gp_replay::save_replay(replay) {
                Ok(_) => {
                    view.set_watch_save_failed(false);
                    view.set_watch_saved(true);
                    shell.nav.focus("gp.watch.settings", 0);
                    shell.sound.play(Cue::Pick);
                }
                Err(why) => {
                    crate::errors::log("saving watched GP replay", &why);
                    view.set_watch_save_failed(true);
                    shell.sound.play(Cue::Refused);
                }
            }
        }

        fn network_error(&mut self, shell: &mut Shell, why: NetError) {
            use crate::errors::UserError;
            let ui = shell.ui();
            let label = |zh: &str, en: &str| if Self::is_zh(shell) { zh.to_owned() } else { en.to_owned() };
            self.status_note = match why {
                NetError::Signal(err) => UserError::of_signaling("watching GP", &err).line(&ui),
                NetError::WatchClosed(true) => ui.global::<PlayView>().get_watch_disabled().into(),
                NetError::WatchClosed(false) => ui.global::<PlayView>().get_watch_room_closed().into(),
                NetError::Rtc(err) => UserError::of_link("EXEGP room", &err).line(&ui),
                NetError::Timeout => UserError::ConnectionLost.line(&ui),
                NetError::Left => UserError::OpponentLeft.line(&ui),
                NetError::InvalidCode => label("请输入有效的六位房间码", "Enter a valid six-character room code"),
                NetError::BadDeck => label("构筑超出联机标准容量（额外 160 MB，R/L 各 80 MB）", "Deck exceeds standard GP limits (+160 MB, 80 MB per R/L slot)"),
                NetError::Incompatible => label("双方需使用相同版本的 EXEGP 和同地区镜像", "Incompatible EXEGP version or ROM region"),
                NetError::Desync => label("双方战斗结果不一致，已中止结算", "Battle results do not match"),
                NetError::Invalid | NetError::Unavailable => label("无法建立或继续 EXEGP 联机对战", "Cannot start or continue this EXEGP match"),
            };
            self.status_error = true;
            if self.directory.is_open() {
                self.disconnect(shell);
                self.sync_browser(shell);
            } else {
                self.leave_battle(shell, GpPart::Hub);
            }
            shell.sound.play(Cue::Refused);
        }

        fn poll_room(&mut self, shell: &mut Shell, now: Instant) {
            let Some(room) = self.room.as_mut() else { return };
            if !room.guest() && room.broadcast.is_none()
                && let Some(code) = room.code()
                && let Some(server) = Net::resolve(&shell.settings.signaling_server).server
                && let Some(region) = shell.gp_runtime_mut().map(|rt| rt.catalog.region().code())
            {
                room.broadcast = Some(Broadcast::new(&server, code, &shell.settings.name, region,
                    Play::remembered_spectate_visibility(shell), Play::remembered_spectate_delay(shell)));
            }
            match room.poll(now) {
                Err(why) => self.network_error(shell, why),
                Ok(Some(setup)) => {
                    self.close_browser(shell);
                    self.begin_battle(shell, setup, 0, true, ["P1".into(), "P2".into()]);
                }
                Ok(None) if self.part == GpPart::Room => self.sync_room(shell),
                Ok(None) => {
                    let ui = shell.ui();
                    let view = ui.global::<GpView>();
                    view.set_net_status(room.info().into());
                    if self.battle.as_ref().is_some_and(|b| b.result_shown) {
                        let zh = Self::is_zh(shell);
                        let msg = match room.rematch_status() {
                            (true, _) => if zh { "等待对手同意再来一局…" } else { "Waiting for opponent…" },
                            (_, true) => if zh { "对手想再来一局" } else { "Opponent wants a rematch" },
                            _ => return,
                        };
                        view.set_result_sub(msg.into());
                    }
                }
            }
        }

        fn start_battle(&mut self, shell: &mut Shell, pvp: bool) {
            let Some(saved) = self.decks.get(self.chosen).cloned() else {
                shell.sound.play(Cue::Refused);
                return;
            };
            let round = self.battle_round_seq;
            self.battle_round_seq = round.wrapping_add(1);
            let seed = (crate::screens::menu::clock_seed() as u16)
                ^ (round as u16).wrapping_mul(0x9e37);
            let Some(rt) = shell.gp_runtime_mut() else { return };
            let right = self.opponent_deck(&rt.catalog, saved.deck);
            let names = [saved.name, self.opponent_label(Self::is_zh(shell))];
            self.begin_battle(shell, Setup { decks: [saved.deck, right], seed }, self.stage, pvp, names);
        }

        fn begin_battle(&mut self, shell: &mut Shell, setup: Setup, stage: u8, pvp: bool, names: [String; 2]) {
            let Setup { decks, seed } = setup;
            // Keep spectator display choices for this room only, including rematches.
            let (lang, bg_id) = self.battle.as_ref().filter(|_| self.watch.is_some())
                .map(|b| (b.lang, b.bg_id))
                .unwrap_or_else(|| (GpRuntime::render_lang(shell.i18n.code), self.bg_id));
            let audio_levels = shell.sound.battle_levels();
            let Some(rt) = shell.gp_runtime_mut() else { return };
            let Ok(mut session) = GpSession::new(
                rt.catalog.clone(),
                decks,
                seed,
                stage,
                bg_id,
                pvp,
                lang,
            ) else {
                if self.room.is_some() || self.watch.is_some() {
                    self.network_error(shell, NetError::BadDeck);
                } else {
                    shell.sound.play(Cue::Refused);
                }
                return;
            };
            session.set_rom_vfx(rt.assets.rom_vfx.clone());
            session.enable_route_input(self.room.is_some() || self.watch.is_some());
            if let Some(room) = &mut self.room {
                room.start(session.clone());
            }
            let mut audio = rt
                .sound_bank
                .as_ref()
                .map(|(bank, count)| GpBattleAudio::new(bank.clone(), *count, audio_levels));
            let cues = session.take_cues();
            if let Some(a) = &mut audio {
                a.push_cues(&cues);
            }
            let mut frame = Frame::new();
            let scene = session.scene(&mut rt.assets);
            render_scene(&mut rt.assets, &mut rt.font, &scene, &mut frame);
            let overlay = card_overlay(&scene);
            let catalog = rt.catalog.clone();
            let hd_rev = rt.poll_hd_art();
            let hd = shell.settings.hd_chip_art;

            shell.nav.close("gp.menu.");
            shell.nav.close("gp.res.");
            self.battle = Some(LiveBattle {
                session,
                frame,
                card_overlay: overlay,
                last_hd: hd,
                last_hd_rev: hd_rev,
                surface: Surface::new(),
                audio,
                samples: Vec::new(),
                last: Some(Instant::now()),
                accum: 0.0,
                sim_tick_count: 0,
                menu: false,
                result_shown: false,
                end_hold: 0,
                pvp,
                speed_fast: false,
                stage,
                bg_id,
                lang,
                catalog,
                decks,
                names,
                replay_saved: false,
                last_ready: [false; 4],
                pad_hints: shell.nav.pad(),
                phone_hints: shell.scale.phone,
            });
            self.part = GpPart::Battle;
            shell.set_gp_in_battle(true);
            shell.lock_game(true);
            shell.sound.play(Cue::JackIn);
            self.sync_battle_ui(shell);
        }

        fn clear_watched(&mut self, shell: &Shell) {
            self.last_watched = None;
            let ui = shell.ui();
            let view = ui.global::<GpView>();
            view.set_watch_has_replay(false);
            view.set_watch_saved(false);
            view.set_watch_save_failed(false);
            view.set_watch_finished(false);
        }

        fn disconnect(&mut self, shell: &mut Shell) {
            let ui = shell.ui();
            let play = ui.global::<PlayView>();
            if self.watch.is_some() || self.room.is_some() {
                play.set_spectators(0);
            }
            if self.watch.take().is_some() {
                self.empty_since = None;
                self.clear_watched(shell);
                play.set_watch_delay(0);
                play.set_watch_live_state(0);
                shell.set_spectating(false);
            }
            self.room = None;
            shell.stay_awake = false;
        }

        fn leave_battle(&mut self, shell: &mut Shell, dest: GpPart) {
            shell.nav.close("gp.menu.");
            shell.nav.close("gp.res.");
            self.close_browser(shell);
            self.disconnect(shell);
            self.battle = None;
            let resume_editor = std::mem::take(&mut self.trying_deck)
                && self.active_deck().is_some_and(|d| self.undo_path.as_ref() == Some(&d.path));
            self.part = dest;
            shell.set_gp_in_battle(false);
            if let Some(previous) = self.watch_return_game.take()
                && Self::room_target_available(shell, &previous)
            {
                let notice = self.status_error.then(|| std::mem::take(&mut self.status_note));
                shell.return_from_watch(previous, notice);
                return;
            }
            shell.lock_game(true);
            if dest == GpPart::Editor {
                self.editor_tab = 0;
                if !resume_editor {
                    self.undo.clear();
                    self.undo_path = self.active_deck().map(|d| d.path.clone());
                    self.active_slot = 0;
                    self.search.clear();
                    self.name_draft = self.active_deck().map_or_else(String::new, |d| d.name.clone());
                }
                self.status_note.clear();
                self.status_error = false;
                self.sync_editor(shell);
                shell.nav.focus("gp.slot", self.active_slot as i32);
            } else {
                self.sync_hub(shell);
                shell.nav.focus("gp.hub.local", 0);
            }
        }

        fn sync_battle_ui(&self, shell: &mut Shell) {
            let Some(b) = &self.battle else { return };
            let zh = Self::is_zh(shell);
            let ui = shell.ui();
            let view = ui.global::<GpView>();
            view.set_part(GpPart::Battle);
            view.set_auto_confirm(b.session.auto_confirm() && (b.menu || !b.session.route_waiting()));
            view.set_route_open(b.session.route_open());
            view.set_battle_menu(b.menu);
            view.set_result_shown(b.result_shown && self.watch.is_none());
            view.set_watch_finished(b.result_shown && self.watch.is_some());
            view.set_online(self.room.is_some() || self.watch.is_some());
            if !view.get_online() {
                view.set_net_status(Default::default());
            }
            view.set_watching(self.watch.is_some());
            view.set_pvp(b.pvp && self.room.is_none() && self.watch.is_none());
            let guest = self.room.as_ref().is_some_and(Room::guest);
            let seat = usize::from(guest);
            view.set_speed_fast(b.speed_fast);
            view.set_lang_label(match b.lang {
                Lang::ZhHans => "简体中文",
                Lang::Native => "ROM 原文",
            }
            .into());
            let bg = format!("BG {:02}", b.bg_id);
            view.set_battle_bg_label(format!("{bg}  ·  {}", Self::stage_label(b.stage, zh)).into());
            view.set_bg_label(bg.into());

            let chip_name = |side: usize, slot: usize| -> String {
                let id = b.decks[side].slots()[slot];
                if id == 0 {
                    "—".into()
                } else {
                    b.catalog
                        .get(id)
                        .map_or_else(|| format!("#{id}"), |c| Self::chip_label(c, zh))
                }
            };
            let touch = shell.scale.phone || ui.global::<saito_ui::Theme>().get_phone_app();
            let cap = |bit| control_cap(&shell.bindings, bit, shell.nav.pad(), zh);
            let p2_r = shell.bindings.of_key(KeyCode::KeyU).is_none().then_some("U");
            let p2_l = shell.bindings.of_key(KeyCode::KeyI).is_none().then_some("I");
            let slot_label = |side, slot, key: Option<&str>| {
                let name = chip_name(side, slot);
                match key {
                    Some(key) if !touch => format!("[{key}] {name}"),
                    _ => name,
                }
            };
            view.set_p1_r_label(slot_label(seat, R, Some(cap(keys::R))).into());
            view.set_p1_l_label(slot_label(seat, L, Some(cap(keys::L))).into());
            view.set_p2_r_label(slot_label(1, R, p2_r).into());
            view.set_p2_l_label(slot_label(1, L, p2_l).into());

            if b.session.route_open() {
                let labels = |side: Side| {
                    let asking = b.session.route_asking(side);
                    let ready = b.session.route_ready(side);
                    let redraw = b.session.can_request_path(side);
                    let waiting = b.session.route_waiting() && !ready;
                    let (a, b) = if touch { ("A", "B") } else { (cap(keys::A), cap(keys::B)) };
                    let (r, l) = if ready {
                        if zh { ("已确认".to_owned(), "等待对方".to_owned()) } else { ("Ready".to_owned(), "Waiting".to_owned()) }
                    } else if asking {
                        if zh { (format!("{a} 确定重选"), format!("{b} 取消")) } else { (format!("{a} Redraw"), format!("{b} Cancel")) }
                    } else {
                        let chord = if touch {
                            String::new()
                        } else if side == Side::Right && self.room.is_none() {
                            if p2_r.is_some() && p2_l.is_some() { "U+I ".to_owned() } else { String::new() }
                        } else {
                            format!("{}+{} ", cap(keys::L), cap(keys::R))
                        };
                        if zh { (format!("{chord}重选 ≥50%"), format!("{a} 确认")) }
                        else { (format!("{chord}Redraw ≥50%"), format!("{a} Confirm")) }
                    };
                    (r, l, redraw || (asking && waiting), waiting)
                };
                let (r, l, first, second) = labels(if guest { Side::Right } else { Side::Left });
                view.set_p1_r_label(r.into());
                view.set_p1_l_label(l.into());
                view.set_p1_r_ready(first);
                view.set_p1_l_ready(second);
                let (r, l, first, second) = labels(Side::Right);
                view.set_p2_r_label(r.into());
                view.set_p2_l_label(l.into());
                view.set_p2_r_ready(first);
                view.set_p2_l_ready(second);
                return;
            }
            let session = &b.session;
            let ready = [
                session.can_queue_slot(Side::Left, Socket::R),
                session.can_queue_slot(Side::Left, Socket::L),
                b.pvp && session.can_queue_slot(Side::Right, Socket::R),
                b.pvp && session.can_queue_slot(Side::Right, Socket::L),
            ];
            view.set_p1_r_ready(ready[seat * 2]);
            view.set_p1_l_ready(ready[seat * 2 + 1]);
            view.set_p2_r_ready(ready[2]);
            view.set_p2_l_ready(ready[3]);
        }

        fn update_result_banner(&self, shell: &mut Shell, stop: Stop) {
            let Some(b) = &self.battle else { return };
            let zh = Self::is_zh(shell);
            let catalog = &b.catalog;
            let navi_name = |side: Side| {
                let id = b.decks[side as usize].slots()[0];
                catalog.get(id).map_or_else(|| format!("#{id}"), |c| Self::chip_label(c, zh))
            };
            let (title, sub) = match stop {
                Stop::KnockedOut(loser) => {
                    let winner = if loser == Side::Left { Side::Right } else { Side::Left };
                    let wname = navi_name(winner);
                    let side_tag = match (winner, zh) {
                        (Side::Left, true) => "P1 获胜",
                        (Side::Right, true) => "P2 获胜",
                        (Side::Left, false) => "P1 WINS",
                        (Side::Right, false) => "P2 WINS",
                    };
                    (
                        format!("{side_tag} · {wname}"),
                        if zh {
                            format!("第 {} 回合 KO 决胜", b.session.battle().state().turn)
                        } else {
                            format!("KO on Turn {}", b.session.battle().state().turn)
                        },
                    )
                }
                Stop::Decided(d) => {
                    let wname = navi_name(d.winner);
                    let why = match (d.reason, zh) {
                        (DecisionReason::Destroyed([l, r]), true) => format!("击破芯片 {l}/{r}"),
                        (DecisionReason::HpLost([l, r]), true) => format!("损失 HP {l}/{r}"),
                        (DecisionReason::Lottery, true) => "抽签决胜".into(),
                        (DecisionReason::Destroyed([l, r]), false) => format!("Broken {l}/{r}"),
                        (DecisionReason::HpLost([l, r]), false) => format!("HP Lost {l}/{r}"),
                        (DecisionReason::Lottery, false) => "Lottery".into(),
                    };
                    let who = if self.room.is_some() || self.watch.is_some() {
                        format!("P{} · {wname}", d.winner as usize + 1)
                    } else { wname };
                    (
                        if zh { format!("判定胜出 · {who}") } else { format!("DECISION · {who}") },
                        why,
                    )
                }
                _ => (if zh { "战斗结束".into() } else { "BATTLE END".into() }, String::new()),
            };
            let ui = shell.ui();
            let view = ui.global::<GpView>();
            view.set_result_title(title.into());
            view.set_result_sub(sub.into());
            if self.watch.is_some() {
                view.set_net_status(view.get_result_title());
            } else {
                view.set_result_shown(true);
            }
        }

        fn controls_active(&self) -> bool {
            self.part == GpPart::Battle && !self.directory.is_open() && self.watch.is_none()
                && self.battle.as_ref().is_some_and(|b| !b.menu && !b.result_shown)
        }

        fn control(&mut self, shell: &mut Shell, control: Control) {
            match control {
                Control::Confirm => self.activate(shell, "gp.act.confirm", 0),
                Control::Auto => self.activate(shell, "gp.act.auto", 0),
                Control::Slot(side, socket) => { self.press_slot(shell, side, socket); }
                Control::Menu => self.activate(shell, "gp.act.menu", 0),
                Control::Speed => self.activate(shell, "gp.act.speed", 0),
                Control::Language => self.step(shell, "gp.menu.lang", 0, 1),
            }
        }

        fn route_control(&mut self, side: Side, first: bool) {
            let Some(b) = &mut self.battle else { return };
            if b.menu || b.result_shown || self.watch.is_some() || !b.session.route_open() {
                return;
            }
            let side = if self.room.as_ref().is_some_and(Room::guest) { Side::Right } else { side };
            let asking = b.session.route_asking(side);
            if first && !asking {
                if !b.session.can_request_path(side) { return; }
                if let Some(room) = &mut self.room { room.request_path(); } else { b.session.request_path(side); }
            } else if let Some(room) = &mut self.room {
                if asking && !first { room.toggle_auto(); } else { room.confirm(); }
            } else {
                b.session.answer_route(side, first);
            }
        }

        fn press_slot(&mut self, shell: &mut Shell, side: Side, socket: Socket) -> bool {
            let Some(b) = &mut self.battle else { return false };
            if b.menu || b.result_shown {
                return false;
            }
            if side == Side::Right && !b.pvp {
                return false;
            }
            if self.watch.is_some() { return false; }
            if b.session.route_open() {
                let held = if side == Side::Left {
                    shell.keys.held | shell.keys.mouse_held | shell.pad.held(&shell.bindings) | shell.touch.held()
                } else {
                    shell.keys.gp_p2_held
                };
                if route_chord(held) {
                    let seat = if self.room.as_ref().is_some_and(Room::guest) { Side::Right } else { side };
                    if b.session.can_request_path(seat) {
                        self.route_control(side, true);
                        self.sync_battle_ui(shell);
                        return true;
                    }
                    shell.sound.play(Cue::Refused);
                }
                return false;
            }
            if !b.session.slot_window_open() {
                shell.sound.play(Cue::Refused);
                return false;
            }
            let pressed = if let Some(room) = &mut self.room {
                let local = if room.guest() { Side::Right } else { Side::Left };
                side == Side::Left && b.session.can_queue_slot(local, socket) && room.press(socket)
            } else {
                b.session.press(side, socket)
            };
            if pressed {
                shell.sound.play(Cue::Pick);
                self.sync_battle_ui(shell);
                true
            } else {
                shell.sound.play(Cue::Refused);
                false
            }
        }

        fn save_current_deck(&mut self, deck: Deck) -> Result<(), String> {
            let Some(cur) = self.decks.get_mut(self.chosen) else {
                return Err("no deck selected".into());
            };
            save_existing_deck(cur, deck)
        }

        fn reason_text(err: Error, zh: bool) -> String {
            match (err, zh) {
                (Error::Capacity { used, max }, true) => format!("主槽容量超限：{used} / {max} MB"),
                (Error::SlotIn { used, max }, true) => format!("R/L 插槽超限：{used} / {max} MB"),
                (Error::MissingNavi, true) => "需要有效的领航员".into(),
                (Error::Capacity { used, max }, false) => format!("Deck capacity exceeded: {used} / {max} MB"),
                (Error::SlotIn { used, max }, false) => format!("Slot-In cap exceeded: {used} / {max} MB"),
                (Error::MissingNavi, false) => "Valid Navi required".into(),
                _ => "Invalid placement".into(),
            }
        }
    }

    impl Screen for Gp {
        fn enter_listed_room(&mut self, shell: &mut Shell, code: String, action: RoomAction, from: String) {
            self.room_code = code;
            if let Err(why) = self.open_browser(shell).and_then(|()| self.connect_gp(shell, action)) {
                self.network_error(shell, why);
            } else if action == RoomAction::Watch {
                self.watch_return_game = Some(from);
            }
        }

        fn main(&self) -> &'static str {
            if self.watch.is_some() { return "gp.watch.leave"; }
            if self.directory.is_open() { return "rooms.code"; }
            match self.part {
                GpPart::Hub => "gp.hub.host",
                GpPart::Room => "wait.copy",
                GpPart::Setup => "gp.setup.mode",
                GpPart::Editor => "gp.slot",
                GpPart::Battle => "gp.act.menu",
            }
        }

        fn show(&mut self, shell: &mut Shell) {
            shell.gp_sync_hd_art();
            let hd = shell.settings.hd_chip_art;
            let catalog = match shell.gp_runtime_mut() {
                Some(rt) => {
                    if !hd {
                        rt.clear_hd_cache();
                    }
                    rt.catalog.clone()
                }
                None => {
                    shell.go(ScreenId::Menu);
                    return;
                }
            };
            let keep = self.active_deck().map(|d| d.name.clone());
            self.reload_decks(&catalog, keep.as_deref());
            match self.part {
                GpPart::Room => self.sync_room(shell),
                GpPart::Hub | GpPart::Setup => {
                    shell.set_gp_in_battle(false);
                    shell.lock_game(true);
                    self.sync_hub(shell);
                }
                GpPart::Editor => {
                    shell.set_gp_in_battle(false);
                    shell.lock_game(true);
                    self.sync_editor(shell);
                }
                GpPart::Battle => {
                    if let Some(b) = &mut self.battle {
                        b.surface.stale = true;
                        shell.set_gp_in_battle(true);
                        shell.lock_game(true);
                        self.sync_battle_ui(shell);
                    } else {
                        self.part = GpPart::Hub;
                        shell.set_gp_in_battle(false);
                        self.sync_hub(shell);
                    }
                }
            }
        }

        fn hide(&mut self, shell: &mut Shell) {
            self.watch_return_game = None;
            shell.nav.close("gp.menu.");
            shell.nav.close("gp.res.");
            self.close_browser(shell);
            self.disconnect(shell);
            self.battle = None;
            self.trying_deck = false;
            self.part = GpPart::Hub;
            self.search_open = false;
            self.deck_search.clear();
            self.editor_tab = 0;
            self.undo.clear();
            self.undo_path = None;
            self.pending_delete = None;
            self.name_draft.clear();
            self.status_note.clear();
            self.status_error = false;
            shell.set_gp_in_battle(false);
            shell.lock_game(false);
        }

        fn activate(&mut self, shell: &mut Shell, id: &str, index: i32) {
            if self.watch.is_some() {
                match id {
                    "gp.watch.leave" => { self.back(shell); return; }
                    "gp.watch.save" => { self.save_watched(shell); return; }
                    "gp.watch.settings" | "gp.menu.resume" => {}
                    _ => return,
                }
            }
            if self.directory.is_open() {
                match id {
                    "rooms.close" => { self.back(shell); }
                    "rooms.filter" | "rooms.refresh" => {
                        if id == "rooms.filter" {
                            self.room_filter_current = !self.room_filter_current;
                        } else {
                            self.directory.refresh();
                        }
                        self.sync_browser(shell);
                        shell.nav.page_to_top(&shell.ui(), "rooms.list.");
                    }
                    "rooms.join-code" | "rooms.watch-code" | "rooms.list.join" | "rooms.list.watch" => {
                        if let Err(why) = self.enter_room(shell, id, index) { self.network_error(shell, why); }
                    }
                    _ => {}
                }
                return;
            }
            let zh = Self::is_zh(shell);
            match id {
                // ---- Hub ----
                "gp.pick" => {
                    let names = self.decks.iter().map(|deck| deck.name.clone()).collect();
                    shell.pick("gp.pick", 0, names, self.chosen);
                }
                "gp.hub.search.open" => {
                    self.search_open = true;
                    self.sync_hub(shell);
                    shell.nav.focus_editing(&shell.ui(), "gp.hub.search", 0);
                }
                "gp.hub.search.close" => self.close_search(shell),
                "gp.deck" => {
                    if let Some(&idx) = self.visible_decks.get(index as usize) {
                        self.select_deck(shell, idx);
                        shell.nav.focus("gp.hub.host", 0);
                    }
                }
                "gp.hub.new" => {
                    let Some(rt) = shell.gp_runtime_mut() else { return };
                    let catalog = rt.catalog.clone();
                    let dir = decks_dir();
                    let name = unique_deck_name(&dir, "MegaMan");
                    let deck = starter_deck(&catalog);
                    match create_new_deck_in(&dir, &name, deck) {
                        Ok(saved) => {
                            self.reload_after_change(&catalog, Some(&saved.name));
                            self.active_slot = 0;
                            self.undo.clear();
                            self.undo_path = Some(saved.path);
                            self.name_draft = saved.name;
                            self.search.clear();
                            self.status_note.clear();
                            self.status_error = false;
                            self.editor_tab = 0;
                            self.part = GpPart::Editor;
                            shell.lock_game(true);
                            self.sync_editor(shell);
                            shell.nav.focus("gp.slot", 0);
                        }
                        Err(e) => {
                            self.status_note = e;
                            self.status_error = true;
                            self.sync_hub(shell);
                        }
                    }
                }
                "gp.import" => {
                    let label = if zh { "GBA 存档 (.sav)" } else { "GBA Save (.sav)" };
                    shell.choose_files(label, &["sav", "srm"], IMPORT_SAV);
                }
                "gp.hub.duplicate" => {
                    let Some(cur) = self.active_deck().cloned() else { return };
                    let Some(rt) = shell.gp_runtime_mut() else { return };
                    let catalog = rt.catalog.clone();
                    let dir = decks_dir();
                    let name = unique_deck_name(&dir, &cur.name);
                    if let Ok(saved) = create_new_deck_in(&dir, &name, cur.deck) {
                        self.reload_after_change(&catalog, Some(&saved.name));
                        self.status_note = if zh {
                            format!("已复制卡组「{}」", saved.name)
                        } else {
                            format!("Duplicated as \"{}\"", saved.name)
                        };
                        self.status_error = false;
                        self.sync_hub(shell);
                    }
                }
                "gp.hub.delete" => {
                    if self.decks.len() <= 1 {
                        shell.sound.play(Cue::Refused);
                        return;
                    }
                    let Some(cur) = self.active_deck().cloned() else { return };
                    self.pending_delete = Some(cur.path.clone());
                    let title = if zh { "删除卡组" } else { "Delete Deck" };
                    let msg = if zh {
                        format!("确定删除卡组「{}」吗？此操作无法撤销。", cur.name)
                    } else {
                        format!("Delete deck \"{}\"? This cannot be undone.", cur.name)
                    };
                    let ok = if zh { "删除" } else { "Delete" };
                    let cancel = if zh { "取消" } else { "Cancel" };
                    let mut del_btn = button(ok, ButtonKind::Main);
                    del_btn.danger = true;
                    shell.ask(Dialog {
                        tag: CONFIRM_DELETE,
                        title: title.into(),
                        message: msg,
                        buttons: vec![del_btn, button(cancel, ButtonKind::Normal)],
                        focus: 1,
                        cancel: 1,
                    });
                }
                "gp.hub.edit" => {
                    let Some(cur) = self.active_deck().cloned() else {
                        return;
                    };
                    self.active_slot = 0;
                    self.undo.clear();
                    self.undo_path = Some(cur.path.clone());
                    self.name_draft = cur.name;
                    self.search.clear();
                    self.status_note.clear();
                    self.status_error = false;
                    self.editor_tab = 0;
                    self.part = GpPart::Editor;
                    shell.lock_game(true);
                    self.sync_editor(shell);
                    shell.nav.focus("gp.slot", 0);
                }
                "gp.hub.host" | "gp.hub.join" if self.part == GpPart::Hub => {
                    self.status_note.clear();
                    self.status_error = false;
                    self.room_code.clear();
                    let result = if id == "gp.hub.join" { self.open_browser(shell) } else { self.open_room(shell, false) };
                    if let Err(why) = result { self.network_error(shell, why); }
                }
                "wait.copy" => {
                    if let Some(code) = self.room.as_ref().and_then(Room::code) {
                        shell.copy(&code_shown(code));
                        let ui = shell.ui();
                        let view = ui.global::<PlayView>();
                        view.set_copied_seq(view.get_copied_seq().wrapping_add(1));
                        shell.sound.play(Cue::Pick);
                    }
                }
                "lobby.spectate" | "lobby.spectate-delay" if self.part == GpPart::Room => {
                    let mut visibility = Play::remembered_spectate_visibility(shell);
                    let mut delay = Play::remembered_spectate_delay(shell);
                    if id == "lobby.spectate" {
                        visibility = Play::next_visibility(shell, visibility);
                    } else {
                        delay = Play::next_delay(shell, delay);
                    }
                    if let Some(host) = self.room.as_mut().and_then(|r| r.broadcast.as_mut()) {
                        host.configure(visibility, delay);
                    }
                }
                "gp.room.cancel" => { self.back(shell); }
                "gp.hub.practice" => self.start_battle(shell, false),
                "gp.hub.local" if self.active_deck().is_some() => {
                    self.part = GpPart::Setup;
                    self.sync_hub(shell);
                    shell.nav.focus("gp.setup.mode", 0);
                }
                "gp.setup.start" => self.start_battle(shell, self.pvp),
                "gp.battle" if self.part == GpPart::Editor => {
                    self.start_battle(shell, false);
                    self.trying_deck = self.part == GpPart::Battle;
                }

                // ---- Editor ----
                "gp.operator" if self.part == GpPart::Editor => {
                    self.active_slot = 0;
                    self.open_catalog(shell);
                }
                "gp.tab.edit" if index == 0 => self.return_to_slot(shell),
                "gp.edit.pick" | "gp.tab.edit" => self.open_catalog(shell),
                "gp.slot" if (0..12).contains(&index) => {
                    let previous = self.active_slot;
                    self.active_slot = index as usize;
                    if !shell.scale.phone || previous == self.active_slot {
                        self.open_catalog(shell);
                    } else {
                        self.sync_editor(shell);
                    }
                }
                "lib.filter" | "lib.filter-clear" | "lib.direction" | "lib.sort" if self.part == GpPart::Editor => {
                    let ui = shell.ui();
                    let view = ui.global::<GpView>();
                    self.library.activate(shell, id, index, view.get_sorts(), view.get_filters().row_count() as i32);
                    if id != "lib.sort" { self.refresh_catalog(shell); }
                }
                "gp.clear" => {
                    if self.active_slot == 0 {
                        shell.sound.play(Cue::Refused);
                        return;
                    }
                    let Some(cur) = self.active_deck().cloned() else { return };
                    let Some(rt) = shell.gp_runtime_mut() else { return };
                    if cur.deck.slots()[self.active_slot] == 0 {
                        return;
                    }
                    if let Ok(next) = cur.deck.replacing(&rt.catalog, self.active_slot, 0) {
                        match self.save_current_deck(next) {
                            Ok(()) => {
                                self.undo.push((cur.deck, self.active_slot));
                                self.status_note.clear();
                                self.status_error = false;
                            }
                            Err(e) => {
                                shell.sound.play(Cue::Refused);
                                self.status_note = e;
                                self.status_error = true;
                            }
                        }
                        self.sync_editor(shell);
                    }
                }
                "gp.undo" => {
                    let Some(cur) = self.active_deck().cloned() else { return };
                    if self.undo_path.as_deref() != Some(cur.path.as_path()) {
                        self.undo.clear();
                        self.undo_path = Some(cur.path);
                        self.sync_editor(shell);
                        return;
                    }
                    if let Some((prev, slot)) = self.undo.peek_undo() {
                        match self.save_current_deck(prev) {
                            Ok(()) => {
                                self.undo.commit_undo((cur.deck, self.active_slot));
                                self.active_slot = slot;
                                self.status_note.clear();
                                self.status_error = false;
                            }
                            Err(e) => {
                                shell.sound.play(Cue::Refused);
                                self.status_note = e;
                                self.status_error = true;
                            }
                        }
                        self.sync_editor(shell);
                    }
                }
                "gp.redo" => {
                    let Some(cur) = self.active_deck().cloned() else { return };
                    if self.undo_path.as_deref() != Some(cur.path.as_path()) {
                        self.undo.clear();
                        self.undo_path = Some(cur.path);
                        self.sync_editor(shell);
                        return;
                    }
                    if let Some((next, slot)) = self.undo.peek_redo() {
                        match self.save_current_deck(next) {
                            Ok(()) => {
                                self.undo.commit_redo((cur.deck, self.active_slot));
                                self.active_slot = slot;
                                self.status_note.clear();
                                self.status_error = false;
                            }
                            Err(e) => {
                                shell.sound.play(Cue::Refused);
                                self.status_note = e;
                                self.status_error = true;
                            }
                        }
                        self.sync_editor(shell);
                    }
                }
                "gp.catalog" => {
                    let idx = index.max(0) as usize;
                    let Some(&chip_id) = self.catalog_ids.get(idx) else { return };
                    let Some(cur) = self.active_deck().cloned() else { return };
                    let Some(rt) = shell.gp_runtime_mut() else { return };
                    match cur.deck.replacing(&rt.catalog, self.active_slot, chip_id) {
                        Ok(next) => {
                            if next != cur.deck {
                                match self.save_current_deck(next) {
                                    Ok(()) => {
                                        self.undo.push((cur.deck, self.active_slot));
                                        self.status_note.clear();
                                        self.status_error = false;
                                    }
                                    Err(e) => {
                                        shell.sound.play(Cue::Refused);
                                        self.status_note = e;
                                        self.status_error = true;
                                    }
                                }
                            } else {
                                self.status_note.clear();
                                self.status_error = false;
                            }
                            if self.status_error {
                                self.sync_editor(shell);
                            } else {
                                shell.sound.play(Cue::Pick);
                                self.return_to_slot(shell);
                            }
                        }
                        Err(err) => {
                            shell.sound.play(Cue::Refused);
                            self.status_note = Self::reason_text(err, zh);
                            self.status_error = true;
                            self.sync_editor(shell);
                        }
                    }
                }

                // ---- Live Battle controls & overlays ----
                "gp.route.p1r" | "gp.route.p1l" | "gp.route.p2r" | "gp.route.p2l" => {
                    self.route_control(if id.contains("p2") { Side::Right } else { Side::Left }, id.ends_with('r'));
                    self.sync_battle_ui(shell);
                }
                "gp.touch" if self.controls_active() => {
                    if let Some(control) = Control::gba(index as u16) {
                        self.control(shell, control);
                    }
                }
                "gp.act.p1r" => {
                    self.press_slot(shell, Side::Left, Socket::R);
                }
                "gp.act.p1l" => {
                    self.press_slot(shell, Side::Left, Socket::L);
                }
                "gp.act.p2r" => {
                    self.press_slot(shell, Side::Right, Socket::R);
                }
                "gp.act.p2l" => {
                    self.press_slot(shell, Side::Right, Socket::L);
                }
                "gp.act.auto" => {
                    if let Some(b) = &mut self.battle
                        && !b.menu && !b.result_shown
                    {
                        if let Some(room) = &mut self.room {
                            room.toggle_auto();
                        } else if !b.session.local_route_button(false) {
                            b.session.set_auto_confirm(!b.session.auto_confirm());
                        }
                        b.surface.stale = true;
                        self.sync_battle_ui(shell);
                    }
                }
                "gp.act.confirm" => {
                    if let Some(b) = &mut self.battle
                        && !b.menu && !b.result_shown
                    {
                        if let Some(room) = &mut self.room {
                            room.confirm();
                        } else if b.session.local_route_button(true) {
                            self.sync_battle_ui(shell);
                        } else {
                            b.session.confirm();
                        }
                    }
                }
                "gp.act.speed" => self.step(shell, "gp.menu.speed", 0, 1),
                "gp.act.rotate" => {
                    shell.toggle_battle_orientation();
                }
                "gp.act.menu" | "gp.watch.settings" => {
                    let open = if let Some(b) = &mut self.battle {
                        if b.result_shown && self.watch.is_none() {
                            return;
                        }
                        b.menu = !b.menu;
                        if self.room.is_none() && self.watch.is_none() {
                            b.last = Some(Instant::now());
                        }
                        b.menu
                    } else {
                        false
                    };
                    self.sync_battle_ui(shell);
                    if open {
                        shell.nav.open("gp.menu.", Key::new("gp.menu.resume", 0));
                    } else {
                        shell.nav.close("gp.menu.");
                    }
                }
                "gp.menu.resume" => {
                    if let Some(b) = &mut self.battle {
                        b.menu = false;
                        if self.room.is_none() && self.watch.is_none() {
                            b.last = Some(Instant::now());
                        }
                    }
                    shell.nav.close("gp.menu.");
                    self.sync_battle_ui(shell);
                }
                "gp.menu.rematch" | "gp.res.rematch" => {
                    if let Some(room) = &mut self.room {
                        room.rematch();
                    } else if let Some(battle) = &self.battle {
                        self.start_battle(shell, battle.pvp);
                    }
                }
                "gp.menu.edit" | "gp.res.edit" => {
                    self.leave_battle(shell, GpPart::Editor);
                }
                "gp.menu.hub" | "gp.res.hub" => {
                    self.leave_battle(shell, GpPart::Hub);
                }
                _ => {}
            }
        }

        fn choose(&mut self, shell: &mut Shell, id: &str, _index: i32, choice: i32) {
            if id == "gp.pick" {
                self.select_deck(shell, choice as usize);
            } else if id == "lib.sort" && self.part == GpPart::Editor
                && (choice as usize) < shell.ui().global::<GpView>().get_sorts().row_count()
            {
                self.library.sort = choice as usize;
                self.refresh_catalog(shell);
            }
        }

        fn step(&mut self, shell: &mut Shell, id: &str, _index: i32, by: i32) {
            if self.watch.is_some() && !(matches!(id, "gp.menu.lang" | "gp.menu.bg")
                && self.battle.as_ref().is_some_and(|b| b.menu)) {
                return;
            }
            match id {
                "gp.setup.opp" => {
                    let n = self.total_opponents().max(1) as i32;
                    self.opponent_idx = (self.opponent_idx as i32 + by).rem_euclid(n) as usize;
                    self.sync_setup(shell);
                }
                "gp.setup.mode" => {
                    self.pvp = !self.pvp;
                    self.sync_setup(shell);
                }
                "gp.setup.field" => {
                    self.stage = (i32::from(self.stage) + by).rem_euclid(7) as u8;
                    self.sync_setup(shell);
                }
                "gp.setup.bg" => {
                    self.bg_id = (i32::from(self.bg_id) + by).rem_euclid(57) as u8;
                    self.sync_setup(shell);
                }
                "lib.sort" if self.part == GpPart::Editor => {
                    self.library.step(by, shell.ui().global::<GpView>().get_sorts());
                    self.refresh_catalog(shell);
                }
                "gp.menu.auto" => {
                    if let Some(b) = &mut self.battle && !b.result_shown {
                        if let Some(room) = &mut self.room {
                            // During route selection the wire bit means B, which answers the prompt.
                            if b.session.route_open() { return; }
                            room.toggle_auto();
                        } else {
                            b.session.set_auto_confirm(!b.session.auto_confirm());
                        }
                        b.surface.stale = true;
                    }
                    self.sync_battle_ui(shell);
                }
                "gp.menu.speed" if self.room.is_none() && self.watch.is_none() => {
                    if let Some(b) = &mut self.battle && !b.pvp && !b.result_shown {
                        b.speed_fast = !b.speed_fast;
                    }
                    self.sync_battle_ui(shell);
                }
                "gp.menu.lang" => {
                    if let Some(b) = &mut self.battle {
                        b.lang = match b.lang {
                            Lang::ZhHans => Lang::Native,
                            Lang::Native => Lang::ZhHans,
                        };
                        b.session.set_lang(b.lang);
                        b.surface.stale = true;
                    }
                    self.sync_battle_ui(shell);
                }
                "gp.menu.bg" => {
                    if let Some(b) = &mut self.battle {
                        b.bg_id = (i32::from(b.bg_id) + by).rem_euclid(57) as u8;
                        if self.watch.is_none() { self.bg_id = b.bg_id; }
                        b.session.set_bg_id(b.bg_id);
                        b.surface.stale = true;
                    }
                    self.sync_battle_ui(shell);
                }
                _ => {}
            }
        }

        fn edit(&mut self, shell: &mut Shell, id: &str, _index: i32, text: &str, done: bool) {
            match id {
                "rooms.code" if self.directory.is_open() && self.room.is_none() => {
                    self.room_code = code_typed(text);
                    self.status_note.clear();
                    self.sync_browser(shell);
                }
                "gp.hub.search" => {
                    self.deck_search = crate::builds::search::clean_search_query(text);
                    self.sync_hub(shell);
                }
                "lib.search" => {
                    self.search = clean_search_query(text);
                    self.refresh_catalog(shell);
                }
                "gp.name" if !done => {
                    self.name_draft = text.chars().take(DECK_NAME_MAX).collect();
                    shell.ui().global::<GpView>().set_deck_name(self.name_draft.clone().into());
                }
                "gp.name" if done => {
                    let Some(cur) = self.active_deck().cloned() else { return };
                    let new_name = clean_deck_name(text);
                    if new_name == cur.name {
                        self.name_draft = cur.name;
                        self.sync_editor(shell);
                        return;
                    }
                    let dir = decks_dir();
                    match rename_existing_deck(&dir, &cur, &new_name) {
                        Ok(saved) => {
                            self.undo_path = Some(saved.path.clone());
                            self.name_draft = saved.name.clone();
                            self.status_note.clear();
                            self.status_error = false;
                            if let Some(rt) = shell.gp_runtime_mut() {
                                let catalog = rt.catalog.clone();
                                self.reload_after_change(&catalog, Some(&saved.name));
                            }
                        }
                        Err(e) => {
                            shell.sound.play(Cue::Refused);
                            self.name_draft = cur.name;
                            self.status_note = e;
                            self.status_error = true;
                        }
                    }
                    self.sync_editor(shell);
                }
                _ => {}
            }
        }

        fn submitted(&mut self, shell: &mut Shell, id: &str, _index: i32) {
            if id == "rooms.code" {
                self.activate(shell, "rooms.join-code", 0);
            } else if id == "lib.search" && !self.catalog_ids.is_empty() {
                shell.nav.focus("gp.catalog", 0);
            } else if id == "gp.hub.search" && !self.visible_decks.is_empty() {
                shell.nav.focus("gp.deck", self.visible_chosen().unwrap_or(0) as i32);
            }
        }

        fn focused(&mut self, shell: &mut Shell, id: &str, index: i32) {
            match id {
                "gp.deck" if self.part == GpPart::Hub => {
                    if let Some(&idx) = self.visible_decks.get(index as usize)
                        && idx != self.chosen
                    {
                        self.select_deck(shell, idx);
                    }
                }
                "gp.catalog" if self.part == GpPart::Editor => {
                    if let Some(&chip_id) = self.catalog_ids.get(index.max(0) as usize)
                        && chip_id != self.inspected_id
                    {
                        self.sync_inspector(shell, chip_id);
                    }
                }
                "gp.slot" if self.part == GpPart::Editor => {
                    if !shell.scale.phone && (0..12).contains(&index) {
                        self.editor_tab = 0;
                        if self.active_slot != index as usize {
                            self.active_slot = index as usize;
                            self.sync_editor(shell);
                        }
                    }
                    if let Some(saved) = self.decks.get(self.chosen) {
                        let id = saved.deck.slots()[(index.max(0) as usize).min(11)];
                        if id != 0 && id != self.inspected_id {
                            self.sync_inspector(shell, id);
                        }
                    }
                }
                _ => {}
            }
        }

        fn hovered(&mut self, shell: &mut Shell, id: &str, index: i32, on: bool) {
            if on
                && id == "gp.catalog"
                && self.part == GpPart::Editor
                && let Some(&chip_id) = self.catalog_ids.get(index.max(0) as usize)
                && chip_id != self.inspected_id
            {
                self.sync_inspector(shell, chip_id);
            }
        }

        fn shortcut(&mut self, shell: &mut Shell, key: &KeyPress) -> bool {
            if self.directory.is_open() || self.watch.is_some() { return false; }
            if self.part == GpPart::Room && key.code == KeyCode::KeyC && !key.repeat {
                self.activate(shell, "wait.copy", 0);
                return true;
            }
            if self.part == GpPart::Hub && key.code == KeyCode::KeyF && !key.repeat && !shell.scale.phone && !self.decks.is_empty() {
                self.activate(shell, "gp.hub.search.open", 0);
                return true;
            }
            if self.part != GpPart::Editor {
                return false;
            }
            match key.code {
                KeyCode::KeyF if !key.repeat && (!shell.scale.phone || self.editor_tab == 1) => {
                    shell.nav.focus_editing(&shell.ui(), "lib.search", 0);
                    true
                }
                KeyCode::KeyZ => {
                    self.activate(shell, "gp.undo", 0);
                    true
                }
                KeyCode::KeyY => {
                    self.activate(shell, "gp.redo", 0);
                    true
                }
                _ => false,
            }
        }

        fn action(&mut self, shell: &mut Shell, action: Action) -> bool {
            if self.directory.is_open() || self.watch.is_some() { return false; }
            if self.part == GpPart::Hub && action == Action::Delete
                && shell.nav.focused().is_some_and(|k| k.id == "gp.deck" || k.id == "gp.pick")
            {
                self.activate(shell, "gp.hub.delete", 0);
                return true;
            }
            if self.part == GpPart::Setup && matches!(action, Action::Previous | Action::Next) {
                shell.nav.tab(&shell.ui(), action == Action::Previous);
                shell.sound.play(Cue::Cursor);
                return true;
            }
            if self.part == GpPart::Editor && action == Action::Delete {
                self.activate(shell, "gp.clear", 0);
                return true;
            }
            false
        }

        fn route(&mut self, shell: &mut Shell, action: Action) -> bool {
            if self.directory.is_open() || self.watch.is_some() { return false; }
            if self.part != GpPart::Hub || shell.scale.phone {
                return false;
            }
            let ui = shell.ui();
            match action {
                Action::Right if shell.nav.focused().is_some_and(|k| k.id == "gp.deck") => {
                    shell.nav.focus_first(&ui, &["gp.hub.edit"])
                }
                Action::NextFocus | Action::PreviousFocus => {
                    shell.nav.tab_in(&ui, action == Action::PreviousFocus, &[
                        "gp.hub.new", "gp.hub.search.open", "gp.hub.search", "gp.hub.search.close",
                        "gp.deck", "gp.import", "gp.hub.edit", "gp.hub.practice", "gp.hub.duplicate",
                        "gp.hub.delete", "gp.hub.host", "gp.hub.join", "gp.hub.local",
                    ]);
                    true
                }
                _ => false,
            }
        }

        fn key(&mut self, shell: &mut Shell, key: &KeyPress) -> bool {
            if self.directory.is_open() || self.watch.is_some() { return false; }
            if self.part == GpPart::Hub && !shell.scale.phone && !self.decks.is_empty() && !key.repeat
                && !shell.nav.editing() && key.text.as_deref() == Some("/")
            {
                self.activate(shell, "gp.hub.search.open", 0);
                return true;
            }
            if !self.controls_active() {
                return false;
            }
            let p2 = self.room.is_none() && self.battle.as_ref().is_some_and(|b| b.pvp);
            let Some(control) = Control::keyboard(&shell.bindings, key.code, p2) else {
                // A binding with no GP action must not fall through to menu navigation.
                return shell.bindings.of_key(key.code).is_some() || matches!(key.code, KeyCode::Enter | KeyCode::NumpadEnter);
            };
            if !key.repeat {
                self.control(shell, control);
            }
            true
        }

        fn button(&mut self, shell: &mut Shell, button: PadButton) -> bool {
            if !self.controls_active() {
                return false;
            }
            if let Some(control) = Control::pad(&shell.bindings, button) {
                self.control(shell, control);
                return true;
            }
            shell.bindings.of_pad(button) != 0
        }

        fn mouse(&mut self, shell: &mut Shell, button: MouseButton) -> bool {
            if !self.controls_active() || !shell.in_battle_picture() {
                return false;
            }
            let Some(control) = shell.bindings.of_mouse(button).and_then(Control::gba) else {
                return false;
            };
            if shell.keys.mouse(&shell.bindings, button, true, Instant::now()).is_some() {
                shell.nav.show_cursor(false, false);
                self.control(shell, control);
            }
            true
        }

        fn back(&mut self, shell: &mut Shell) -> bool {
            if self.watch.is_some() && self.battle.as_ref().is_some_and(|b| b.menu) {
                self.activate(shell, "gp.menu.resume", 0);
                return true;
            }
            if self.directory.is_open() || self.watch.is_some() {
                self.leave_battle(shell, GpPart::Hub);
                shell.nav.focus("gp.hub.join", 0);
                return true;
            }
            match self.part {
                GpPart::Hub if self.search_open => {
                    self.close_search(shell);
                    true
                }
                GpPart::Hub => false,
                GpPart::Room => {
                    self.disconnect(shell);
                    self.part = GpPart::Hub;
                    self.sync_hub(shell);
                    shell.nav.focus("gp.hub.host", 0);
                    true
                }
                GpPart::Setup => {
                    self.part = GpPart::Hub;
                    self.sync_hub(shell);
                    shell.nav.focus("gp.hub.local", 0);
                    true
                }
                GpPart::Editor => {
                    if self.editor_tab != 0 || shell.nav.focused().is_some_and(|k|
                        k.id == "gp.catalog" || k.id.starts_with("lib."))
                    {
                        self.return_to_slot(shell);
                        return true;
                    }
                    self.part = GpPart::Hub;
                    shell.lock_game(true);
                    self.sync_hub(shell);
                    shell.nav.focus("gp.hub.edit", 0);
                    true
                }
                GpPart::Battle => {
                    if self.battle.as_ref().is_some_and(|b| !b.result_shown) {
                        self.activate(shell, "gp.act.menu", 0);
                    } else {
                        self.leave_battle(shell, if self.trying_deck { GpPart::Editor } else { GpPart::Hub });
                    }
                    true
                }
            }
        }

        fn answered(&mut self, shell: &mut Shell, tag: &str, choice: usize) {
            if tag == CONFIRM_DELETE {
                let target = self.pending_delete.take();
                if choice == 0
                    && self.decks.len() > 1
                    && let Some(path) = target
                    && self.decks.iter().any(|d| d.path == path)
                {
                    let _ = delete_deck(&path);
                    if let Some(rt) = shell.gp_runtime_mut() {
                        let catalog = rt.catalog.clone();
                        self.reload_after_change(&catalog, None);
                    }
                    self.sync_hub(shell);
                }
            }
        }

        fn chosen(&mut self, shell: &mut Shell, purpose: &str, paths: &[PathBuf]) {
            if purpose != IMPORT_SAV {
                return;
            }
            let cleanup = || {
                if !saito_dialogs::FOLDERS_READ_AGAIN && !paths.is_empty() {
                    let root = saito_files::folders::temporary().unwrap_or_else(|| "/".into()).join("picked");
                    crate::shell::discard_extra_gba_picks(&root, paths);
                }
            };
            if self.part != GpPart::Hub {
                cleanup();
                return;
            }
            let Some(path) = paths.first() else { return };
            let zh = Self::is_zh(shell);
            let bytes = saito_files::read(path);
            cleanup();
            let Ok(bytes) = bytes else {
                self.status_note = if zh { "无法读取存档文件".into() } else { "Failed to read save file".into() };
                self.status_error = true;
                self.sync_hub(shell);
                return;
            };
            let Some(rt) = shell.gp_runtime_mut() else { return };
            let catalog = rt.catalog.clone();
            let dir = decks_dir();
            let mut imported = 0usize;
            let mut first_name: Option<String> = None;
            for file_idx in 0..2u8 {
                for deck_idx in 0..3u8 {
                    if let Ok(deck) = Deck::import_sram_deck(&catalog, &bytes, file_idx, Some(deck_idx)) {
                        let navi_id = deck.slots()[0];
                        let navi_label = catalog
                            .get(navi_id)
                            .map_or_else(|| format!("F{}D{}", file_idx + 1, deck_idx + 1), |c| Self::chip_label(c, zh));
                        let name = unique_deck_name(&dir, &format!("{navi_label} (SAV)"));
                        if let Ok(saved) = create_new_deck_in(&dir, &name, deck) {
                            if first_name.is_none() {
                                first_name = Some(saved.name);
                            }
                            imported += 1;
                        }
                    }
                }
            }
            if let Some(name) = first_name {
                self.reload_after_change(&catalog, Some(&name));
                shell.sound.play(Cue::Pick);
                self.status_note = if zh {
                    format!("已从存档导入 {imported} 套卡组")
                } else {
                    format!("Imported {imported} deck(s) from save")
                };
                self.status_error = false;
            } else {
                shell.sound.play(Cue::Refused);
                self.status_note = if zh { "存档中没有可导入的有效卡组".into() } else { "No valid decks found in save".into() };
                self.status_error = true;
            }
            self.sync_hub(shell);
        }

        fn frame(&mut self, shell: &mut Shell, now: Instant, shown: bool) {
            if self.directory.poll(now) { self.sync_browser(shell); }
            self.poll_watch(shell, now);
            self.poll_room(shell, now);
            if shown
                && let Some(rev) = shell.gp_runtime_mut().map(GpRuntime::poll_hd_art)
                && rev != self.last_hd_rev
            {
                self.last_hd_rev = rev;
                match self.part {
                    GpPart::Hub | GpPart::Setup => self.sync_hub(shell),
                    GpPart::Editor => self.sync_inspector(shell, self.inspected_id),
                    _ => {}
                }
            }
            if (!shown && self.room.is_none() && self.watch.is_none()) || self.part != GpPart::Battle {
                return;
            }
            let (music_lvl, sfx_lvl) = shell.sound.battle_levels();
            let Some(b) = &mut self.battle else { return };
            if let Some(a) = &mut b.audio {
                a.set_levels(music_lvl, sfx_lvl);
            }

            let online = self.room.is_some() || self.watch.is_some();
            let rate = battle_rate(online, b.pvp, b.menu, b.speed_fast);
            let running = !b.result_shown && rate != 0;
            let auto_before = b.session.auto_confirm();
            let route_state = |s: &GpSession| (s.route_open(), s.route_waiting(), s.slot_window_open(),
                [Side::Left, Side::Right].map(|side| (s.route_asking(side), s.route_ready(side), s.can_request_path(side))));
            let route_before = route_state(&b.session);
            let mut stepped = false;
            let mut audio_ticks = 0u32;
            let mut newly_finished: Option<Stop> = None;

            if running {
                let dt = b
                    .last
                    .map_or(0.0, |prev| now.saturating_duration_since(prev).as_secs_f64().min(0.1));
                b.last = Some(now);
                let fast = rate == 120;
                b.accum += dt * f64::from(rate);
                let max_steps = if fast { 8 } else { 4 };
                let ticks = (b.accum.floor() as u32).min(max_steps);
                b.accum -= f64::from(ticks);

                for _ in 0..ticks {
                    let cues = if let Some(room) = self.room.as_mut() {
                        match room.tick(&mut b.session, now) {
                            Err(why) => { self.network_error(shell, why); return; }
                            Ok(false) if !room.done() => break,
                            Ok(_) => {}
                        }
                        b.session.set_lang(b.lang);
                        b.session.set_bg_id(b.bg_id);
                        b.session.take_cues()
                    } else if let Some(watch) = &mut self.watch {
                        let Some(cues) = watch.tick(&mut b.session, b.lang) else { break };
                        cues
                    } else {
                        b.session.tick();
                        b.session.take_cues()
                    };
                    b.sim_tick_count = b.sim_tick_count.wrapping_add(1);
                    if let Some(a) = &mut b.audio {
                        a.push_cues(&cues);
                        // Mix audio strictly at 60Hz (every 2nd sim tick at 2x) regardless of monitor refresh rate.
                        if !fast || b.sim_tick_count.is_multiple_of(2) {
                            a.tick(&mut b.samples);
                            audio_ticks += 1;
                        }
                    }
                    if self.watch.is_some() && b.session.outro_done() && !b.result_shown {
                        b.result_shown = true;
                        newly_finished = b.session.finished();
                        if newly_finished.is_some() {
                            self.last_watched = Some(b.replay());
                            let ui = shell.ui();
                            let view = ui.global::<GpView>();
                            view.set_watch_finished(true);
                            view.set_watch_has_replay(true);
                            view.set_watch_save_failed(false);
                            view.set_watch_saved(false);
                        }
                    }
                    if self.watch.is_none() && self.room.as_ref().is_none_or(Room::done)
                        && let Some(stop) = b.session.finished() {
                        if !b.replay_saved {
                            b.replay_saved = true;
                            let replay = b.replay();
                            if let Err(why) = crate::gp_replay::save_replay(&replay) {
                                crate::errors::log("saving GP replay", &why);
                            }
                        }
                        if b.session.outro_done() {
                            b.end_hold = b.end_hold.saturating_add(1);
                            if b.end_hold >= 15 && !b.result_shown {
                                b.menu = false;
                                b.result_shown = true;
                                newly_finished = Some(stop);
                            }
                        }
                    }
                    stepped = true;
                }
            } else {
                b.last = Some(now);
            }

            if audio_ticks > 0 && !b.samples.is_empty() {
                shell.play_samples(&mut b.samples, audio_ticks);
            }

            // The cartridge polls held shoulders on the first deck frame too.
            // A pair held across the transition has no new key-down to dispatch.
            if shown && running && !b.menu && self.watch.is_none()
                && !route_before.0 && b.session.route_open()
            {
                let held = shell.keys.held | shell.keys.mouse_held | shell.pad.held(&shell.bindings) | shell.touch.held();
                if let Some(room) = &mut self.room {
                    let seat = if room.guest() { Side::Right } else { Side::Left };
                    if route_chord(held) && b.session.can_request_path(seat) {
                        room.request_path();
                    }
                } else if route_chord(held) {
                    b.session.request_path(Side::Left);
                } else if b.pvp && route_chord(shell.keys.gp_p2_held) {
                    b.session.request_path(Side::Right);
                }
            }

            let cur_ready = {
                let session = &b.session;
                [
                    session.can_queue_slot(Side::Left, Socket::R),
                    session.can_queue_slot(Side::Left, Socket::L),
                    b.pvp && session.can_queue_slot(Side::Right, Socket::R),
                    b.pvp && session.can_queue_slot(Side::Right, Socket::L),
                ]
            };
            let ready_changed = cur_ready != b.last_ready || b.pad_hints != shell.nav.pad() || b.phone_hints != shell.scale.phone;
            b.phone_hints = shell.scale.phone;
            b.last_ready = cur_ready;
            b.pad_hints = shell.nav.pad();

            let hd = shell.settings.hd_chip_art;
            let hd_rev = shell.gp_runtime_mut().map_or(b.last_hd_rev, |rt| {
                if !hd && b.last_hd {
                    rt.clear_hd_cache();
                }
                rt.poll_hd_art()
            });
            if b.last_hd != hd || b.last_hd_rev != hd_rev {
                b.last_hd = hd;
                b.last_hd_rev = hd_rev;
                b.surface.stale = true;
            }
            if (stepped || b.surface.stale)
                && let Some(rt) = shell.gp_runtime_mut()
            {
                let seat = self.room.as_ref().map(|room| if room.guest() { Side::Right } else { Side::Left });
                let scene = b.session.scene_for(&mut rt.assets, seat);
                render_scene(&mut rt.assets, &mut rt.font, &scene, &mut b.frame);
                b.card_overlay = card_overlay(&scene);
                b.surface.stale = true;
            }

            let hd_card = hd
                .then_some(b.card_overlay)
                .flatten()
                .and_then(|ov| shell.gp_runtime_mut()?.hd_card_pixels(ov.chip_id).map(|img| (ov, img)));
            let frame = &b.frame;
            shell.show_surface(&mut b.surface, false, |_, out, w, h| {
                blit_gp_frame(frame, hd_card.as_ref().map(|(ov, img)| (*ov, img.as_ref())), out, w, h);
            });

            if ready_changed || auto_before != b.session.auto_confirm() || route_before != route_state(&b.session) {
                self.sync_battle_ui(shell);
            }
            if let Some(stop) = newly_finished {
                self.update_result_banner(shell, stop);
                if self.watch.is_some() { return; }
                shell.nav.close("gp.menu.");
                shell.nav.open("gp.res.", Key::new("gp.res.rematch", 0));
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        use crate::input::{Keys, button_index};

        #[test]
        fn only_local_menus_stop_the_battle_clock() {
            for pvp in [false, true] {
                for fast in [false, true] {
                    assert_eq!(battle_rate(true, pvp, true, fast), 60);
                    assert_eq!(battle_rate(true, pvp, false, fast), 60);
                    assert_eq!(battle_rate(false, pvp, true, fast), 0);
                }
            }
            assert_eq!(battle_rate(false, true, false, true), 60);
            assert_eq!(battle_rate(false, false, false, true), 120);
            assert_eq!(battle_rate(false, false, false, false), 60);
        }

        #[test]
        fn gp_touch_pad_uses_two_held_shoulders_and_one_press_per_edge() {
            use crate::{input::TouchPad, nav::Rect};
            let mut pad = TouchPad::default();
            for (bit, x) in [(9, 16.), (8, 242.)] {
                pad.place(bit, Rect { x, y: 450., w: 132., h: 56. });
            }
            assert!(pad.down(1, 60., 475.));
            assert_eq!(Control::gba(pad.held()), Some(Control::Slot(Side::Left, Socket::L)));
            assert!(!route_chord(pad.held()));
            let before = pad.held();
            assert!(pad.down(2, 300., 475.));
            assert_eq!(Control::gba(pad.held() & !before), Some(Control::Slot(Side::Left, Socket::R)));
            assert!(route_chord(pad.held()));
            pad.up(1);
            assert!(!route_chord(pad.held()));
            pad.forget();
            assert_eq!(pad.held(), 0);
        }

        #[test]
        fn gp_key_bindings_override_shortcuts_and_unbound_aliases() {
            let mut bindings = Bindings::default();
            let key = Control::keyboard;
            assert_eq!(key(&bindings, KeyCode::KeyR, false), None);
            assert_eq!(key(&bindings, KeyCode::KeyL, false), None);
            assert_eq!(key(&bindings, KeyCode::KeyA, false), Some(Control::Slot(Side::Left, Socket::L)));
            assert_eq!(key(&bindings, KeyCode::KeyS, false), Some(Control::Slot(Side::Left, Socket::R)));
            assert_eq!(key(&bindings, KeyCode::KeyU, true), Some(Control::Slot(Side::Right, Socket::R)));
            assert_eq!(key(&bindings, KeyCode::KeyU, false), None);
            assert_eq!(key(&bindings, KeyCode::KeyF, false), Some(Control::Speed));
            for (bit, code, expected) in [
                (keys::START, KeyCode::Space, Control::Menu),
                (keys::A, KeyCode::KeyT, Control::Confirm),
                (keys::B, KeyCode::KeyF, Control::Auto),
                (keys::R, KeyCode::KeyU, Control::Slot(Side::Left, Socket::R)),
                (keys::L, KeyCode::KeyI, Control::Slot(Side::Left, Socket::L)),
            ] {
                bindings.bind_key(button_index(bit), code);
                assert_eq!(key(&bindings, code, true), Some(expected));
            }
            assert_eq!(key(&bindings, KeyCode::Enter, true), None);
            assert_eq!(control_cap(&bindings, keys::R, false, false), "U");
            assert_eq!(key(&bindings, KeyCode::Escape, false), Some(Control::Menu));
        }

        #[test]
        fn gp_mixed_mouse_chord_and_local_second_player_are_independent() {
            let mut bindings = Bindings::default();
            bindings.bind_key(button_index(keys::L), MouseButton::Back);
            bindings.bind_key(button_index(keys::R), KeyCode::KeyU);
            let now = Instant::now();
            let mut held = Keys::default();
            held.key(&bindings, KeyCode::KeyU, true, false, now);
            held.key(&bindings, KeyCode::KeyI, true, false, now);
            assert_eq!(held.gp_p2_held, keys::L);
            assert_eq!(held.mouse(&bindings, MouseButton::Back, true, now).and_then(Control::gba),
                Some(Control::Slot(Side::Left, Socket::L)));
            assert_eq!(control_cap(&bindings, keys::L, false, false), "M4");
            assert_eq!(held.held | held.mouse_held, keys::L | keys::R);
            held.mouse(&bindings, MouseButton::Back, false, now);
            assert_eq!(held.held | held.mouse_held, keys::R);
            held.release();
            assert_eq!(held.gp_p2_held | held.held | held.mouse_held, 0);
        }

        #[test]
        fn gp_pad_start_and_shoulders_follow_swaps() {
            let mut bindings = Bindings::default();
            bindings.bind_pad(button_index(keys::START), PadButton::LeftShoulder);
            bindings.bind_pad(button_index(keys::R), PadButton::RightTrigger);
            assert_eq!(Control::pad(&bindings, PadButton::LeftShoulder), Some(Control::Menu));
            assert_eq!(Control::pad(&bindings, PadButton::Start), Some(Control::Slot(Side::Left, Socket::L)));
            assert_eq!(Control::pad(&bindings, PadButton::RightTrigger), Some(Control::Slot(Side::Left, Socket::R)));
            assert_eq!(Control::pad(&bindings, PadButton::Guide), Some(Control::Menu));
            assert_eq!(control_cap(&bindings, keys::R, true, false), "R2");
            assert!(!control_cap(&bindings, keys::A, true, true).is_empty());
        }

        #[test]
        fn search_maps_ranked_rows_to_the_original_decks() {
            let rows = [
                GpDeckRow { name: "Alpha".into(), navi_name: "洛克人".into(), ..Default::default() },
                GpDeckRow { name: "Beta".into(), navi_name: "布鲁斯".into(), ..Default::default() },
                GpDeckRow { name: "洛克人练习".into(), navi_name: "洛克人".into(), ..Default::default() },
            ];
            let mut gp = Gp { deck_search: "洛克人".into(), ..Default::default() };
            gp.filter_rows(&rows, true);
            assert_eq!(gp.visible_decks, [2, 0]);
            assert_eq!(gp.visible_chosen(), Some(1));
            gp.chosen = 1;
            assert_eq!(gp.visible_chosen(), None);
            gp.deck_search = "lkr".into();
            gp.filter_rows(&rows, false);
            assert!(gp.visible_decks.is_empty());
            gp.filter_rows(&rows, true);
            assert_eq!(gp.visible_decks, [2, 0]);
            gp.deck_search.clear();
            gp.filter_rows(&rows, true);
            assert_eq!(gp.visible_chosen(), Some(1));
        }
    }
}

#[cfg(gp_editor)]
pub use inner::Gp;
