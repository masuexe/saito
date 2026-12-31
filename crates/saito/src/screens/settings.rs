//! Settings (docs/design/app-ui.md §6): General, Builds, Video, Battle, Audio, Controls, Online, Data & Assets,
//! About, on one scrolling page with live search and a mobile horizontal group jump bar (`S-301`).
//! Every change is applied and kept at once (`crate::settings`). The About group's SHOW LICENSES opens About in
//! the page's place (`about`), and Back there comes back to the page.
//!
//! The match menu's Settings and Controls pages (`crate::screens::play`) change some of the same in a match: they
//! show them by `SettingsView` too ([`show_values`]), change them by the same functions ([`set_language`] and the
//! rest) and bind the controls by a [`Binding`] of their own.

mod about;
mod music;
mod search;

use crate::errors::UserError;
use crate::games::{EXE45, EXEGP, EXEN1B, EXETM, EXEWS, ExtraGba, exetm_packs_dir, is_owned_exetm_pack, resolve_exetm_path};
use crate::input::{Action, Bindings, KeyPress, Scroll, bind_cap, key_name, mouse_name, pad_cap, pad_name};
use crate::screens::{Screen, ScreenId};
use crate::settings::{COLOR_SLOT_COUNT, DEFAULT_SIGNAL_SERVER, Exe3HudStylePref, FavoriteBgmMode, OpponentHpPositionPref, OpponentNameDisplayPref, PreloadGamesPref, ScreenOrientation, UI_SURFACE_SHIFT_MAX, UI_SURFACE_SHIFT_MIN, UiSurfaceTone, clean_name, clean_signaling_server, clean_signaling_server_draft};
use crate::shell::Shell;
use crate::sound::Cue;
use saito_audio::mfi::Game as Doja;
use saito_frontend::game::Enhancements;
use saito_gamepad::Button;
use saito_ui::{ColorSlotItem, ModernPresetRow, PadBinding, PadButton, SettingsView, UiGenColorItem};
use i_slint_backend_winit::winit::event::MouseButton;
use i_slint_backend_winit::winit::keyboard::KeyCode;
use slint::{ComponentHandle, Model, ModelRc, VecModel};

/// Where a font's or a package's row is in About's list (the screenshot pass reads Slint's license).
#[cfg(any(test, feature = "tour"))]
pub(crate) use about::place_of;

/// The picture sizes offered besides the largest that fits: 1 to 8 times 240 by 160.
const SIZES: u32 = 8;

/// How far past a group's title a scroll reaches before marking that group, and how close to the page's end
/// marks About (whose section is shorter than a screen).
const SCROLL_TOP_LEAD: f32 = 24.0;
const SCROLL_BOTTOM_MARGIN: f32 = 16.0;

fn laid_out(view_height: f32, content_height: f32, tops: &[f32]) -> bool {
    !tops.is_empty() && view_height > 0.0 && content_height > 0.0 && !(tops.len() > 1 && tops.last().copied().unwrap_or(0.0) <= 0.0)
}

/// Which group the list at the left marks for a scroll `scroll` down a page `view_height` tall holding
/// `content_height` with group titles at `tops`.
pub fn group_for_scroll(scroll: f32, view_height: f32, content_height: f32, tops: &[f32]) -> i32 {
    if !laid_out(view_height, content_height, tops) {
        return 0;
    }
    let max_scroll = (content_height - view_height).max(0.0);
    if max_scroll > 0.5 && scroll >= max_scroll - SCROLL_BOTTOM_MARGIN {
        return (tops.len() - 1) as i32;
    }
    tops.iter().rposition(|&top| top <= scroll + SCROLL_TOP_LEAD).unwrap_or(0) as i32
}

/// Variant of [`group_for_scroll`] that skips groups hidden by an active search filter (`S-301`).
pub fn group_for_scroll_visible(scroll: f32, view_height: f32, content_height: f32, tops: &[f32], visible: &[bool]) -> i32 {
    if tops.is_empty() || view_height <= 0.0 || content_height <= 0.0 {
        return 0;
    }
    let first_visible = visible.iter().position(|&v| v);
    let last_visible = visible.iter().rposition(|&v| v);
    let (Some(first), Some(last)) = (first_visible, last_visible) else {
        return 0;
    };
    let max_scroll = (content_height - view_height).max(0.0);
    if max_scroll > 0.5 && scroll >= max_scroll - SCROLL_BOTTOM_MARGIN {
        return last as i32;
    }
    tops.iter()
        .enumerate()
        .rev()
        .find(|&(i, &top)| visible.get(i).copied().unwrap_or(false) && top <= scroll + SCROLL_TOP_LEAD)
        .map_or(first as i32, |(i, _)| i as i32)
}

/// Update `SettingsView.group` from the page's scroll position when Settings is on screen and laid out.
pub fn scrolled(ui: &saito_ui::AppWindow, scroll: f32, view_height: f32, content_height: f32, tops: &[f32]) {
    let view = ui.global::<SettingsView>();
    if view.get_about() || view.get_music_library() || view.get_touch_editor() {
        return;
    }
    let searching = !view.get_search_query().is_empty();
    let group = if searching {
        let model = view.get_search_group_visible();
        let visible: Vec<bool> = (0..model.row_count()).map(|i| model.row_data(i).unwrap_or(false)).collect();
        group_for_scroll_visible(scroll, view_height, content_height, tops, &visible)
    } else {
        if !laid_out(view_height, content_height, tops) {
            return;
        }
        group_for_scroll(scroll, view_height, content_height, tops)
    };
    if view.get_group() != group {
        view.set_group(group);
    }
}

/// Mark the group `id` belongs to in the left list when interacting with a setting directly.
fn mark_group(shell: &Shell, id: &str) {
    if let Some(group) = group_of(id) {
        shell.ui().global::<SettingsView>().set_group(group);
    }
}

/// The group a control of the page is in (`S-301`: 9 groups).
fn group_of(id: &str) -> Option<i32> {
    Some(match id {
        "set.name"
        | "set.name-code.toggle"
        | "set.name-code.copy"
        | "set.name-code.import"
        | "set.name-code.rotate"
        | "set.name-code.input"
        | "set.name-code.apply"
        | "set.name-code.cancel"
        | "set.language"
        | "set.updates"
        | "set.check-now"
        | "set.preload-games" => 0,
        "set.search-fuzzy" | "set.search-desc" | "set.folder-merge-codes" => 1,
        "set.ui-theme" | "set.ui-theme-import" | "set.ui-color" | "set.animated-backdrop" | "set.animated-backdrop-in-battle" | "set.motion" | "set.picture" | "set.fullscreen" | "set.orientation" | "set.status-bar" | "set.performance-mode" | "set.reduce-flashes" | "set.text" | "set.hud" | "set.smooth" | "set.fill" | "set.hd-chip-art" => 2,
        "set.opponent-hp-position" | "set.opponent-name-display" | "set.tournament-intro-color" | "set.exe3-hud-style" | "set.hide-aura-number" | "set.sync-dark-buster-arm" | "set.classic-deletion-firework" | "set.same-opponent-colors" | "set.left-align-chip-names" => 3,
        "set.music" | "set.music-mute" | "set.effects" | "set.effects-mute" | "set.music-library" | "set.favorite-bgm" | "set.menu-bgm" | "set.exe4-cut-in-sfx" | "set.exe45-navi-bgm" | "set.exe5ds-music" | "set.exe5ds-voices" | "set.oss-voices" | "set.mic-shout" | "set.mic-sensitivity" | "set.mic-test" | "set.quick-shout-tier" => 4,
        "set.key" | "set.button" | "set.reset" | "set.keyboard-only" | "set.show-back-special" | "set.oss-shield-shortcut" | "set.input-display" | "set.modern-mode" | "set.modern-preset" | "set.landscape-pad" | "set.touch-layout" => 5,
        "set.delay" | "set.server" | "set.auto-upload" => 6,
        "set.collection" | "set.exe45-rom" | "set.exe45-rom-clear" | "set.exegp-rom" | "set.exegp-rom-clear" | "set.exen1b-rom" | "set.exen1b-rom-clear" | "set.exetm-rom" | "set.exetm-rom-clear" | "set.exews-rom" | "set.exews-rom-clear" | "set.pon-sp" | "set.pon-sp-clear" | "set.lon-sp" | "set.lon-sp-clear" | "set.oss-rom" | "set.oss-rom-clear" | "set.hd-chip-art-import" | "set.exe5ds-rom" | "set.exe5ds-rom-clear" | "set.nearby" | "set.nearby.send" | "set.folder" | "set.folder-move" | "set.install-folder" | "set.install-move" | "set.abd-format" | "set.abd-export" => 7,
        "set.about" => 8,
        _ => return None,
    })
}

/// The graphics enhancement a switch is of, by its control's last part (`set.text`, `menu.set.fill`).
fn enhancement<'a>(e: &'a mut Enhancements, id: &str) -> Option<&'a mut bool> {
    Some(match id.rsplit_once('.').map_or(id, |(_, last)| last) {
        "text" => &mut e.text,
        "hud" => &mut e.hud,
        "smooth" => &mut e.motion,
        "fill" => &mut e.fill,
        "reduce-flashes" => &mut e.reduce_flashes,
        "hide-aura-number" => &mut e.hide_aura_number,
        "sync-dark-buster-arm" => &mut e.sync_dark_buster_arm,
        "classic-deletion-firework" => &mut e.classic_deletion_firework,
        "left-align-chip-names" => &mut e.left_align_chip_names,
        "same-opponent-colors" => &mut e.same_opponent_colors,
        "hd-chip-art" => &mut e.hd_chip_art,
        _ => return None,
    })
}

/// Turn the graphics enhancement switch `id` is on or off (none: the other way, as Enter does), as the Settings
/// screen and the match's menu do.
pub fn set_enhancement(shell: &mut Shell, id: &str, on: Option<bool>) {
    let mut e = shell.settings.enhancements();
    if let Some(switch) = enhancement(&mut e, id) {
        *switch = on.unwrap_or(!*switch);
        shell.set_enhancements(e);
    }
}

/// Change the EXE3 HUD & Custom Screen version policy (`Auto` / `White` / `Black`),
/// applying immediately to settings and any active battle/replay renderer.
pub fn set_exe3_hud_style(shell: &mut Shell, style: Exe3HudStylePref) {
    let mut e = shell.settings.enhancements();
    e.exe3_hud_style = style.to_render();
    shell.set_enhancements(e);
}

/// Change the opponent navi HP display position (`Original` / `Above` / `Below`),
/// applying immediately to settings and any active battle/replay renderer.
pub fn set_opponent_hp_position(shell: &mut Shell, pos: OpponentHpPositionPref) {
    let mut e = shell.settings.enhancements();
    e.opponent_hp_position = pos.to_render();
    shell.set_enhancements(e);
}

/// Change the turn-1 top-right opponent name display (`Original` / `PlayerId` / `Hidden`),
/// applying immediately to settings and any active battle/replay renderer.
pub fn set_opponent_name_display(shell: &mut Shell, mode: OpponentNameDisplayPref) {
    let mut e = shell.settings.enhancements();
    e.opponent_name_display = mode.to_render();
    shell.set_enhancements(e);
}

/// Live editing state while `TournamentColorDialog` is open (`S-224`, `S-303`).
/// Keeps HSV separately so dragging saturation to 0% (white/gray) does not lose the current hue.
#[derive(Clone, Debug)]
pub(crate) struct TournamentColorDialogState {
    hue: u16,
    sat: u8,
    val: u8,
    hex_draft: String,
    hex_invalid: bool,
    selected_slot: usize,
    dirty: bool,
}

/// Sync the current tournament intro color (and open dialog state, if any) into `SettingsView`.
pub fn sync_tournament_intro_color_view(shell: &Shell) {
    let ui = shell.ui();
    let view = ui.global::<SettingsView>();
    let color = shell.settings.tournament_intro_color.to_render();
    let (hue, sat, val, hex_draft, hex_invalid, selected_slot) = match shell.tournament_color_dialog.as_ref() {
        Some(st) => (st.hue, st.sat, st.val, st.hex_draft.as_str(), st.hex_invalid, st.selected_slot),
        None => {
            let (h, s, v) = color.to_hsv();
            (if s == 0 { 120 } else { h }, s, v.max(25), "", false, 0)
        }
    };
    let hue_color = saito_frontend::game::TournamentIntroColor::from_hsv(hue, 100, 100);
    let hex = color.to_hex();
    view.set_tournament_intro_swatch(slint::Color::from_rgb_u8(color.r, color.g, color.b));
    view.set_tournament_intro_hue_color(slint::Color::from_rgb_u8(hue_color.r, hue_color.g, hue_color.b));
    view.set_tournament_intro_preset(color.preset_index().map_or(-1, |i| i as i32));
    view.set_tournament_intro_hex(hex.as_str().into());
    view.set_tournament_intro_hex_draft(if hex_draft.is_empty() && shell.tournament_color_dialog.is_none() {
        hex.as_str().into()
    } else {
        hex_draft.into()
    });
    view.set_tournament_intro_hex_invalid(hex_invalid);
    view.set_tournament_intro_hue(hue as i32);
    view.set_tournament_intro_sat(sat as i32);
    view.set_tournament_intro_val(val as i32);
    let slots: Vec<ColorSlotItem> = shell
        .settings
        .normalized_tournament_color_slots()
        .into_iter()
        .map(|entry| match entry.as_deref().and_then(saito_frontend::game::TournamentIntroColor::parse) {
            Some(c) => ColorSlotItem {
                filled: true,
                swatch: slint::Color::from_rgb_u8(c.r, c.g, c.b),
                hex: c.to_hex().into(),
            },
            None => ColorSlotItem {
                filled: false,
                swatch: slint::Color::default(),
                hex: Default::default(),
            },
        })
        .collect();
    view.set_tournament_intro_slots(ModelRc::new(VecModel::from(slots)));
    view.set_tournament_intro_slot(selected_slot as i32);
    view.set_tournament_color_dialog(shell.tournament_color_dialog.is_some());
}

/// Apply a new tournament intro color to settings and any active renderer (`S-224`).
pub fn set_tournament_intro_color(shell: &mut Shell, color: saito_frontend::game::TournamentIntroColor, save: bool) {
    let color = color.sanitized();
    let mut e = shell.settings.enhancements();
    if e.tournament_intro_color != color || save {
        e.tournament_intro_color = color;
        shell.apply_enhancements(e, save);
    }
    sync_tournament_intro_color_view(shell);
}

/// Open the shared tournament intro color picker dialog over the current screen or battle menu.
pub fn open_tournament_color_dialog(shell: &mut Shell) {
    if shell.tournament_color_dialog.is_some() {
        return;
    }
    let color = shell.settings.tournament_intro_color.to_render();
    let (h, s, v) = color.to_hsv();
    shell.tournament_color_dialog = Some(TournamentColorDialogState {
        hue: if s == 0 { 120 } else { h },
        sat: s,
        val: v.max(25),
        hex_draft: color.to_hex(),
        hex_invalid: false,
        selected_slot: 0,
        dirty: false,
    });
    let focus_preset = color.preset_index().unwrap_or(0) as i32;
    shell.nav.open("tcolor.", crate::nav::Key::new("tcolor.preset", focus_preset));
    sync_tournament_intro_color_view(shell);
}

/// Close the tournament intro color picker dialog if open, flushing any pending drag edit to disk.
pub fn close_tournament_color_dialog(shell: &mut Shell) -> bool {
    let Some(state) = shell.tournament_color_dialog.take() else {
        return false;
    };
    if state.dirty {
        shell.save_settings();
    }
    shell.nav.close("tcolor.");
    sync_tournament_intro_color_view(shell);
    true
}

fn apply_dialog_hsv(shell: &mut Shell, save: bool) {
    let Some(st) = shell.tournament_color_dialog.as_mut() else { return };
    let color = saito_frontend::game::TournamentIntroColor::from_hsv(st.hue, st.sat, st.val);
    st.hex_draft = color.to_hex();
    st.hex_invalid = false;
    st.dirty = !save;
    set_tournament_intro_color(shell, color, save);
}

pub(crate) fn activate_tournament_color(shell: &mut Shell, id: &str, index: i32) {
    match id {
        "tcolor.preset" => {
            let color = saito_frontend::game::TournamentIntroColor::from_preset_index(index);
            if let Some(st) = shell.tournament_color_dialog.as_mut() {
                let (h, s, v) = color.to_hsv();
                if s > 0 {
                    st.hue = h;
                }
                st.sat = s;
                st.val = v.max(25);
                st.hex_draft = color.to_hex();
                st.hex_invalid = false;
                st.dirty = false;
            }
            set_tournament_intro_color(shell, color, true);
        }
        "tcolor.slot" => {
            let idx = (index.clamp(0, COLOR_SLOT_COUNT as i32 - 1)) as usize;
            if let Some(st) = shell.tournament_color_dialog.as_mut() {
                st.selected_slot = idx;
            }
            let existing = shell.settings.normalized_tournament_color_slots()[idx]
                .as_deref()
                .and_then(saito_frontend::game::TournamentIntroColor::parse);
            if let Some(color) = existing {
                if let Some(st) = shell.tournament_color_dialog.as_mut() {
                    let (h, s, v) = color.to_hsv();
                    if s > 0 {
                        st.hue = h;
                    }
                    st.sat = s;
                    st.val = v.max(25);
                    st.hex_draft = color.to_hex();
                    st.hex_invalid = false;
                    st.dirty = false;
                }
                set_tournament_intro_color(shell, color, true);
            } else {
                let hex = shell.settings.tournament_intro_color.to_render().to_hex();
                shell.settings.set_tournament_color_slot(idx, Some(hex));
                shell.save_settings();
                sync_tournament_intro_color_view(shell);
            }
        }
        "tcolor.slot-save" => {
            let idx = shell.tournament_color_dialog.as_ref().map_or(0, |st| st.selected_slot);
            let hex = shell.settings.tournament_intro_color.to_render().to_hex();
            shell.settings.set_tournament_color_slot(idx, Some(hex));
            shell.save_settings();
            sync_tournament_intro_color_view(shell);
        }
        "tcolor.slot-clear" => {
            let idx = shell.tournament_color_dialog.as_ref().map_or(0, |st| st.selected_slot);
            shell.settings.set_tournament_color_slot(idx, None);
            shell.save_settings();
            sync_tournament_intro_color_view(shell);
        }
        "tcolor.reset" => {
            let color = saito_frontend::game::TournamentIntroColor::GREEN;
            if let Some(st) = shell.tournament_color_dialog.as_mut() {
                st.hue = 120;
                st.sat = 100;
                st.val = 100;
                st.hex_draft = color.to_hex();
                st.hex_invalid = false;
                st.dirty = false;
            }
            set_tournament_intro_color(shell, color, true);
        }
        "tcolor.close" => {
            close_tournament_color_dialog(shell);
        }
        _ => {}
    }
}

pub(crate) fn choose_tournament_color(shell: &mut Shell, id: &str, index: i32, choice: i32) {
    let Some(st) = shell.tournament_color_dialog.as_mut() else { return };
    match id {
        "tcolor.sv" => {
            st.sat = index.clamp(0, 100) as u8;
            st.val = choice.clamp(25, 100) as u8;
        }
        "tcolor.hue" => {
            st.hue = choice.rem_euclid(360) as u16;
        }
        "tcolor.sat" => {
            st.sat = choice.clamp(0, 100) as u8;
        }
        "tcolor.val" => {
            st.val = choice.clamp(25, 100) as u8;
        }
        _ => return,
    }
    apply_dialog_hsv(shell, false);
}

pub(crate) fn step_tournament_color(shell: &mut Shell, id: &str, by: i32) {
    let Some(st) = shell.tournament_color_dialog.as_mut() else { return };
    match id {
        "tcolor.hue" => {
            st.hue = (st.hue as i32 + by * 10).rem_euclid(360) as u16;
        }
        "tcolor.sat" => {
            st.sat = (st.sat as i32 + by * 5).clamp(0, 100) as u8;
        }
        "tcolor.val" => {
            st.val = (st.val as i32 + by * 5).clamp(25, 100) as u8;
        }
        _ => return,
    }
    apply_dialog_hsv(shell, true);
}

pub(crate) fn edit_tournament_color(shell: &mut Shell, id: &str, text: &str, done: bool) {
    if id != "tcolor.hex" {
        return;
    }
    let cleaned: String = text
        .chars()
        .filter(|c| *c == '#' || c.is_ascii_hexdigit())
        .take(7)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if let Some(color) = saito_frontend::game::TournamentIntroColor::parse(&cleaned) {
        if let Some(st) = shell.tournament_color_dialog.as_mut() {
            let (h, s, v) = color.to_hsv();
            if s > 0 {
                st.hue = h;
            }
            st.sat = s;
            st.val = v.max(25);
            st.hex_draft = if done { color.to_hex() } else { cleaned };
            st.hex_invalid = false;
            st.dirty = false;
        }
        set_tournament_intro_color(shell, color, true);
    } else {
        if let Some(st) = shell.tournament_color_dialog.as_mut() {
            if done {
                st.hex_draft = shell.settings.tournament_intro_color.to_render().to_hex();
                st.hex_invalid = false;
            } else {
                st.hex_draft = cleaned;
                st.hex_invalid = !st.hex_draft.is_empty() && st.hex_draft != "#";
            }
        }
        sync_tournament_intro_color_view(shell);
    }
}

/// A picture size as the list of sizes says it (1 to [`SIZES`]).
fn size_label(size: u32) -> String {
    format!("{size}× ({} × {})", 240 * size, 160 * size)
}

fn available_themes(shell: &Shell) -> Vec<crate::themes::ThemeSummary> {
    let ui = shell.ui();
    let view = ui.global::<SettingsView>();
    let pet_name: String = view.get_theme_pet_hd().into();
    crate::themes::discover_in(&crate::paths::themes(), &pet_name)
}

fn theme_label(shell: &Shell) -> String {
    let active = shell.looks.theme_id();
    available_themes(shell)
        .into_iter()
        .find(|t| t.id == active)
        .map(|t| t.name)
        .unwrap_or_else(|| active.to_string())
}

fn pick_ui_theme(shell: &mut Shell, id: &str) {
    let list = available_themes(shell);
    let active = shell.looks.theme_id();
    let chosen = list.iter().position(|t| t.id == active).unwrap_or(0);
    let options: Vec<String> = list.into_iter().map(|t| t.name).collect();
    shell.pick(id, 0, options, chosen);
}

fn step_ui_theme(shell: &mut Shell, by: i32) {
    let list = available_themes(shell);
    if list.is_empty() {
        return;
    }
    let active = shell.looks.theme_id();
    let at = list.iter().position(|t| t.id == active).unwrap_or(0) as i32;
    let next = (at + by).rem_euclid(list.len() as i32) as usize;
    shell.set_ui_theme(&list[next].id);
}

fn choose_ui_theme(shell: &mut Shell, choice: i32) {
    let list = available_themes(shell);
    if let Some(theme) = list.get(choice.max(0) as usize) {
        shell.set_ui_theme(&theme.id);
    }
}

const DEFAULT_GAME: &str = "exe6";
const UI_COLOR_GAMES: [&str; 7] = [
    exe1_compat::ROOT, exe2_compat::ROOT, exe3_compat::ROOT, exe4_compat::ROOT,
    exe5_compat::ROOT, exe6_compat::ROOT, oss_compat::ROOT,
];

/// Live editing state while `UiColorDialog` is open (`S-302`, `S-303`).
#[derive(Clone, Debug)]
pub(crate) struct UiColorDialogState {
    secondary: bool,
    gen_index: usize,
    hue: u16,
    sat: u8,
    val: u8,
    hex_draft: String,
    hex_invalid: bool,
    selected_slot: usize,
    dirty: bool,
}

fn ui_color_preset_index(spec: &str) -> i32 {
    if spec.is_empty() {
        return 0;
    }
    crate::themes::UI_COLOR_PRESETS
        .iter()
        .position(|p| p.id == spec)
        .map_or(-1, |i| i as i32)
}

fn ui_color_active_game(shell: &Shell) -> Option<&str> {
    if let Some(st) = shell.ui_color_dialog.as_ref() {
        if shell.settings.ui_color_per_game {
            return Some(UI_COLOR_GAMES[st.gen_index.min(UI_COLOR_GAMES.len() - 1)]);
        }
    }
    shell.game()
}

fn editing_secondary(shell: &Shell) -> bool {
    shell.ui_color_dialog.as_ref().is_some_and(|st| st.secondary)
}

fn ui_color_target_spec(shell: &Shell) -> &str {
    let s = &shell.settings;
    let (global, games) = if editing_secondary(shell) {
        (&s.ui_secondary_color, &s.ui_secondary_colors_by_game)
    } else {
        (&s.ui_color, &s.ui_colors_by_game)
    };
    if s.ui_color_per_game {
        games.get(ui_color_active_game(shell).unwrap_or(DEFAULT_GAME)).map(String::as_str).unwrap_or("")
    } else {
        global
    }
}

fn set_ui_color_target_spec(shell: &mut Shell, spec: String) {
    let game = ui_color_active_game(shell).unwrap_or(DEFAULT_GAME).to_owned();
    let secondary = editing_secondary(shell);
    let s = &mut shell.settings;
    let (global, games) = if secondary {
        (&mut s.ui_secondary_color, &mut s.ui_secondary_colors_by_game)
    } else {
        (&mut s.ui_color, &mut s.ui_colors_by_game)
    };
    if !s.ui_color_per_game {
        *global = spec;
    } else if spec.is_empty() {
        games.remove(&game);
    } else {
        games.insert(game, spec);
    }
}

fn ui_color_resolved_rgb(shell: &Shell, spec: &str, game: Option<&str>) -> (u8, u8, u8) {
    let fallback = if editing_secondary(shell) { shell.looks.look_of_opt(game).cursor } else { shell.looks.base_cursor_color(game) };
    let c = crate::themes::ui_color_swatch(spec, fallback);
    (c.red(), c.green(), c.blue())
}

fn load_ui_dialog_hsv_from_current(shell: &mut Shell) {
    let game = ui_color_active_game(shell).map(str::to_string);
    let spec = ui_color_target_spec(shell).to_string();
    let (r, g, b) = ui_color_resolved_rgb(shell, &spec, game.as_deref());
    let (h, s, v) = crate::themes::rgb_to_hsv(r, g, b);
    let hex = crate::themes::format_hex_rgb(r, g, b);
    if let Some(st) = shell.ui_color_dialog.as_mut() {
        st.hue = if s == 0 { 190 } else { h };
        st.sat = s;
        st.val = v.max(25);
        st.hex_draft = hex;
        st.hex_invalid = false;
    }
}

/// Sync all UI color, per-game, surface tone, and save-slot properties into `SettingsView`.
pub fn sync_ui_color_view(shell: &Shell) {
    let ui = shell.ui();
    let view = ui.global::<SettingsView>();
    let s = &shell.settings;
    let active_game = ui_color_active_game(shell);
    let spec = ui_color_target_spec(shell);
    let (r, g, b) = ui_color_resolved_rgb(shell, spec, active_game);
    let hex = crate::themes::format_hex_rgb(r, g, b);
    let preset_idx = ui_color_preset_index(spec);

    let (gen_idx, hue, sat, val, hex_draft, hex_invalid, selected_slot) = match shell.ui_color_dialog.as_ref() {
        Some(st) => (st.gen_index, st.hue, st.sat, st.val, st.hex_draft.as_str(), st.hex_invalid, st.selected_slot),
        None => {
            let (h, sv, vv) = crate::themes::rgb_to_hsv(r, g, b);
            let gi = shell
                .game()
                .and_then(|cur| UI_COLOR_GAMES.iter().position(|&k| k == cur))
                .unwrap_or(5);
            (gi, if sv == 0 { 190 } else { h }, sv, vv.max(25), "", false, 0)
        }
    };

    let (hr, hg, hb) = crate::themes::hsv_to_rgb(hue, 100, 100);
    view.set_ui_color_index(preset_idx.max(0));
    view.set_ui_color_preset(preset_idx);
    view.set_ui_color_swatch(slint::Color::from_rgb_u8(r, g, b));
    view.set_ui_color_hue_color(slint::Color::from_rgb_u8(hr, hg, hb));
    view.set_ui_color_hex(hex.as_str().into());
    view.set_ui_color_hex_draft(if hex_draft.is_empty() && shell.ui_color_dialog.is_none() {
        hex.as_str().into()
    } else {
        hex_draft.into()
    });
    view.set_ui_color_hex_invalid(hex_invalid);
    view.set_ui_color_hue(hue as i32);
    view.set_ui_color_sat(sat as i32);
    view.set_ui_color_val(val as i32);
    view.set_ui_color_secondary(editing_secondary(shell));
    view.set_ui_color_per_game(s.ui_color_per_game);
    view.set_ui_color_gen(gen_idx as i32);
    view.set_ui_light_enabled(UiSurfaceTone::LIGHT_ENABLED);
    view.set_ui_color_tone(s.ui_surface_tone.as_index());
    view.set_ui_color_shift(s.ui_surface_shift.clamp(UI_SURFACE_SHIFT_MIN, UI_SURFACE_SHIFT_MAX) as i32);

    let gens: Vec<UiGenColorItem> = UI_COLOR_GAMES
        .iter()
        .map(|&game_id| {
            let games = if editing_secondary(shell) { &s.ui_secondary_colors_by_game } else { &s.ui_colors_by_game };
            let g_spec = games.get(game_id).map(|v| v.as_str()).unwrap_or("");
            let (gr, gg, gb) = ui_color_resolved_rgb(shell, g_spec, Some(game_id));
            UiGenColorItem {
                game: game_id.to_ascii_uppercase().into(),
                swatch: slint::Color::from_rgb_u8(gr, gg, gb),
                custom: !g_spec.is_empty(),
            }
        })
        .collect();
    view.set_ui_color_gens(ModelRc::new(VecModel::from(gens)));

    let slots: Vec<ColorSlotItem> = s
        .normalized_ui_color_slots()
        .into_iter()
        .map(|entry| match entry.as_deref() {
            Some(slot_spec) => {
                let (sr, sg, sb) = ui_color_resolved_rgb(shell, slot_spec, active_game);
                ColorSlotItem {
                    filled: true,
                    swatch: slint::Color::from_rgb_u8(sr, sg, sb),
                    hex: crate::themes::format_hex_rgb(sr, sg, sb).into(),
                }
            }
            None => ColorSlotItem {
                filled: false,
                swatch: slint::Color::default(),
                hex: Default::default(),
            },
        })
        .collect();
    view.set_ui_color_slots(ModelRc::new(VecModel::from(slots)));
    view.set_ui_color_slot(selected_slot as i32);

    // Concise summary shown on the Settings page's "UI color" row.
    let color_label: String = if preset_idx >= 0 {
        view.invoke_ui_color_name(preset_idx).into()
    } else {
        hex
    };
    let mut parts = vec![color_label];
    if s.ui_surface_tone.light_active() {
        parts.push("Light".into());
    }
    if s.ui_surface_shift != 0 {
        parts.push(format!("{:+}%", s.ui_surface_shift));
    }
    view.set_ui_color_summary(parts.join(" · ").into());
    view.set_ui_color_dialog(shell.ui_color_dialog.is_some());
}

/// Open the UI theme color & surface tone picker dialog (`S-302`, `S-303`).
pub fn open_ui_color_dialog(shell: &mut Shell) {
    if shell.ui_color_dialog.is_some() {
        return;
    }
    let gen_index = shell
        .game()
        .and_then(|g| UI_COLOR_GAMES.iter().position(|&k| k == g))
        .unwrap_or(5);
    shell.ui_color_dialog = Some(UiColorDialogState {
        secondary: false,
        gen_index,
        hue: 190,
        sat: 65,
        val: 100,
        hex_draft: String::new(),
        hex_invalid: false,
        selected_slot: 0,
        dirty: false,
    });
    load_ui_dialog_hsv_from_current(shell);
    let focus_preset = ui_color_preset_index(ui_color_target_spec(shell)).max(0);
    shell.nav.open("ucolor.", crate::nav::Key::new("ucolor.preset", focus_preset));
    sync_ui_color_view(shell);
}

/// Close the UI theme color picker dialog if open, flushing any pending drag edit to disk.
pub fn close_ui_color_dialog(shell: &mut Shell) -> bool {
    let Some(state) = shell.ui_color_dialog.take() else {
        return false;
    };
    if state.dirty {
        shell.save_settings();
    }
    // Restore Looks to the actual active game (in case the user previewed another generation tab).
    shell.apply_ui_color_settings(None, false);
    shell.nav.close("ucolor.");
    sync_ui_color_view(shell);
    true
}

fn apply_ui_dialog_hsv(shell: &mut Shell, save: bool) {
    let (h, s, v) = match shell.ui_color_dialog.as_ref() {
        Some(st) => (st.hue, st.sat, st.val),
        None => return,
    };
    let (r, g, b) = crate::themes::hsv_to_rgb(h, s, v);
    let hex = crate::themes::format_hex_rgb(r, g, b);
    if let Some(st) = shell.ui_color_dialog.as_mut() {
        st.hex_draft = hex.clone();
        st.hex_invalid = false;
        st.dirty = !save;
    }
    set_ui_color_target_spec(shell, hex);
    let preview_game = ui_color_active_game(shell).map(str::to_string);
    shell.apply_ui_color_settings(preview_game.as_deref(), save);
    sync_ui_color_view(shell);
}

pub(crate) fn activate_ui_color(shell: &mut Shell, id: &str, index: i32) {
    match id {
        "ucolor.role" => choose_ui_color_dialog(shell, id, 0, i32::from(!editing_secondary(shell))),
        "ucolor.scope" => {
            shell.settings.ui_color_per_game = !shell.settings.ui_color_per_game;
            load_ui_dialog_hsv_from_current(shell);
            let preview_game = ui_color_active_game(shell).map(str::to_string);
            shell.apply_ui_color_settings(preview_game.as_deref(), true);
            sync_ui_color_view(shell);
        }
        "ucolor.gen" => {
            let idx = index.clamp(0, UI_COLOR_GAMES.len() as i32 - 1) as usize;
            if let Some(st) = shell.ui_color_dialog.as_mut() {
                st.gen_index = idx;
            }
            load_ui_dialog_hsv_from_current(shell);
            let preview_game = ui_color_active_game(shell).map(str::to_string);
            shell.apply_ui_color_settings(preview_game.as_deref(), false);
            sync_ui_color_view(shell);
        }
        "ucolor.tone" => choose_ui_color_dialog(shell, id, 0, i32::from(!shell.settings.ui_surface_tone.is_light())),
        "ucolor.preset" => {
            if let Some(preset) = crate::themes::UI_COLOR_PRESETS.get(index.max(0) as usize) {
                set_ui_color_target_spec(shell, preset.id.to_string());
                load_ui_dialog_hsv_from_current(shell);
                if let Some(st) = shell.ui_color_dialog.as_mut() {
                    st.dirty = false;
                }
                let preview_game = ui_color_active_game(shell).map(str::to_string);
                shell.apply_ui_color_settings(preview_game.as_deref(), true);
                sync_ui_color_view(shell);
            }
        }
        "ucolor.slot" => {
            let idx = index.clamp(0, COLOR_SLOT_COUNT as i32 - 1) as usize;
            if let Some(st) = shell.ui_color_dialog.as_mut() {
                st.selected_slot = idx;
            }
            let existing = shell.settings.normalized_ui_color_slots()[idx].clone();
            if let Some(saved) = existing {
                set_ui_color_target_spec(shell, saved);
                load_ui_dialog_hsv_from_current(shell);
                if let Some(st) = shell.ui_color_dialog.as_mut() {
                    st.dirty = false;
                }
                let preview_game = ui_color_active_game(shell).map(str::to_string);
                shell.apply_ui_color_settings(preview_game.as_deref(), true);
                sync_ui_color_view(shell);
            } else {
                let active_game = ui_color_active_game(shell).map(str::to_string);
                let spec = ui_color_target_spec(shell).to_string();
                let (r, g, b) = ui_color_resolved_rgb(shell, &spec, active_game.as_deref());
                let hex = crate::themes::format_hex_rgb(r, g, b);
                shell.settings.set_ui_color_slot(idx, Some(hex));
                shell.save_settings();
                sync_ui_color_view(shell);
            }
        }
        "ucolor.slot-save" => {
            let idx = shell.ui_color_dialog.as_ref().map_or(0, |st| st.selected_slot);
            let active_game = ui_color_active_game(shell).map(str::to_string);
            let spec = ui_color_target_spec(shell).to_string();
            let (r, g, b) = ui_color_resolved_rgb(shell, &spec, active_game.as_deref());
            let hex = crate::themes::format_hex_rgb(r, g, b);
            shell.settings.set_ui_color_slot(idx, Some(hex));
            shell.save_settings();
            sync_ui_color_view(shell);
        }
        "ucolor.slot-clear" => {
            let idx = shell.ui_color_dialog.as_ref().map_or(0, |st| st.selected_slot);
            shell.settings.set_ui_color_slot(idx, None);
            shell.save_settings();
            sync_ui_color_view(shell);
        }
        "ucolor.reset" => {
            set_ui_color_target_spec(shell, String::new());
            if !editing_secondary(shell) {
                if UiSurfaceTone::LIGHT_ENABLED {
                    shell.settings.ui_surface_tone = UiSurfaceTone::Dark;
                }
                shell.settings.ui_surface_shift = 0;
            }
            load_ui_dialog_hsv_from_current(shell);
            if let Some(st) = shell.ui_color_dialog.as_mut() {
                st.dirty = false;
            }
            let preview_game = ui_color_active_game(shell).map(str::to_string);
            shell.apply_ui_color_settings(preview_game.as_deref(), true);
            sync_ui_color_view(shell);
        }
        "ucolor.close" => {
            close_ui_color_dialog(shell);
        }
        _ => {}
    }
}

pub(crate) fn choose_ui_color_dialog(shell: &mut Shell, id: &str, index: i32, choice: i32) {
    if shell.ui_color_dialog.is_none() {
        return;
    }
    match id {
        "ucolor.role" => {
            if let Some(st) = shell.ui_color_dialog.as_mut() {
                st.secondary = choice == 1;
            }
            load_ui_dialog_hsv_from_current(shell);
            sync_ui_color_view(shell);
        }
        "ucolor.scope" => {
            shell.settings.ui_color_per_game = choice == 1;
            load_ui_dialog_hsv_from_current(shell);
            let preview_game = ui_color_active_game(shell).map(str::to_string);
            shell.apply_ui_color_settings(preview_game.as_deref(), true);
            sync_ui_color_view(shell);
        }
        "ucolor.tone" if UiSurfaceTone::LIGHT_ENABLED => {
            shell.settings.ui_surface_tone = UiSurfaceTone::from_index(choice);
            let preview_game = ui_color_active_game(shell).map(str::to_string);
            shell.apply_ui_color_settings(preview_game.as_deref(), true);
            sync_ui_color_view(shell);
        }
        "ucolor.shift" => {
            shell.settings.ui_surface_shift = (choice - 20).clamp(UI_SURFACE_SHIFT_MIN as i32, UI_SURFACE_SHIFT_MAX as i32) as i8;
            if let Some(st) = shell.ui_color_dialog.as_mut() {
                st.dirty = true;
            }
            let preview_game = ui_color_active_game(shell).map(str::to_string);
            shell.apply_ui_color_settings(preview_game.as_deref(), false);
            sync_ui_color_view(shell);
        }
        "ucolor.sv" => {
            if let Some(st) = shell.ui_color_dialog.as_mut() {
                st.sat = index.clamp(0, 100) as u8;
                st.val = choice.clamp(25, 100) as u8;
            }
            apply_ui_dialog_hsv(shell, false);
        }
        "ucolor.hue" => {
            if let Some(st) = shell.ui_color_dialog.as_mut() {
                st.hue = choice.rem_euclid(360) as u16;
            }
            apply_ui_dialog_hsv(shell, false);
        }
        _ => {}
    }
}

pub(crate) fn step_ui_color_dialog(shell: &mut Shell, id: &str, by: i32) {
    if shell.ui_color_dialog.is_none() {
        return;
    }
    match id {
        "ucolor.role" | "ucolor.scope" | "ucolor.tone" => choose_ui_color_dialog(shell, id, 0, i32::from(by > 0)),
        "ucolor.shift" => {
            let next = (shell.settings.ui_surface_shift as i32 + by * 2).clamp(UI_SURFACE_SHIFT_MIN as i32, UI_SURFACE_SHIFT_MAX as i32) as i8;
            shell.settings.ui_surface_shift = next;
            if let Some(st) = shell.ui_color_dialog.as_mut() {
                st.dirty = false;
            }
            let preview_game = ui_color_active_game(shell).map(str::to_string);
            shell.apply_ui_color_settings(preview_game.as_deref(), true);
            sync_ui_color_view(shell);
        }
        "ucolor.hue" => {
            if let Some(st) = shell.ui_color_dialog.as_mut() {
                st.hue = (st.hue as i32 + by * 10).rem_euclid(360) as u16;
            }
            apply_ui_dialog_hsv(shell, true);
        }
        _ => {}
    }
}

pub(crate) fn edit_ui_color(shell: &mut Shell, id: &str, text: &str, done: bool) {
    if id != "ucolor.hex" {
        return;
    }
    let cleaned: String = text
        .chars()
        .filter(|c| *c == '#' || c.is_ascii_hexdigit())
        .take(7)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let normalized = if cleaned.len() == 6 && !cleaned.starts_with('#') {
        format!("#{cleaned}")
    } else {
        cleaned.clone()
    };
    if let Some((r, g, b)) = crate::themes::parse_hex_rgb(&normalized) {
        let hex = crate::themes::format_hex_rgb(r, g, b);
        let (h, s, v) = crate::themes::rgb_to_hsv(r, g, b);
        if let Some(st) = shell.ui_color_dialog.as_mut() {
            if s > 0 {
                st.hue = h;
            }
            st.sat = s;
            st.val = v.max(25);
            st.hex_draft = if done { hex.clone() } else { cleaned };
            st.hex_invalid = false;
            st.dirty = false;
        }
        set_ui_color_target_spec(shell, hex);
        let preview_game = ui_color_active_game(shell).map(str::to_string);
        shell.apply_ui_color_settings(preview_game.as_deref(), true);
        sync_ui_color_view(shell);
    } else {
        let fallback_hex = if done {
            let active_game = ui_color_active_game(shell).map(str::to_string);
            let spec = ui_color_target_spec(shell).to_string();
            let (r, g, b) = ui_color_resolved_rgb(shell, &spec, active_game.as_deref());
            Some(crate::themes::format_hex_rgb(r, g, b))
        } else {
            None
        };
        if let Some(st) = shell.ui_color_dialog.as_mut() {
            if let Some(hex) = fallback_hex {
                st.hex_draft = hex;
                st.hex_invalid = false;
            } else {
                st.hex_draft = cleaned;
                st.hex_invalid = !st.hex_draft.is_empty() && st.hex_draft != "#";
            }
        }
        sync_ui_color_view(shell);
    }
}

fn step_ui_color(shell: &mut Shell, by: i32) {
    let count = crate::themes::UI_COLOR_PRESETS.len() as i32;
    let cur = ui_color_target_spec(shell);
    let at = ui_color_preset_index(cur).max(0);
    let next = (at + by).rem_euclid(count) as usize;
    set_ui_color_target_spec(shell, crate::themes::UI_COLOR_PRESETS[next].id.to_string());
    shell.apply_ui_color_settings(None, true);
}

/// A track change only affects these labels. Avoid re-reading ABD history,
/// probing ROMs and enumerating input devices for each left/right press.
fn show_menu_bgm(shell: &Shell) {
    let ui = shell.ui();
    let view = ui.global::<SettingsView>();
    let active_game = shell.game().unwrap_or(DEFAULT_GAME);
    view.set_menu_bgm_game(Shell::game_name(active_game).into());
    view.set_menu_bgm(
        shell.settings.menu_bgm_for(active_game)
            .and_then(crate::music::parse_track_key)
            .map(|(g, song)| crate::music::track_full_name(g, song))
            .unwrap_or_default()
            .into(),
    );
}

fn asset_name(path: &std::path::Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

pub(crate) fn show_extra_gba(shell: &Shell) {
    let ui = shell.ui();
    let view = ui.global::<SettingsView>();
    let images = &shell.settings.extra_gba_roms;
    let describe = |title: ExtraGba| -> slint::SharedString {
        let saved = images.get(title.code);
        let configured = shell.games.extra_gba_file(title);
        let loaded = shell.games.extra_sound(title.game).is_some();
        let env = std::env::var_os(title.env).map(std::path::PathBuf::from);
        let status = view.get_asset_loaded();
        if let Some(path) = saved.or(env.as_ref()) {
            let file = asset_name(path);
            let origin = if saved.is_none() { format!(" ({})", title.env) } else { String::new() };
            if configured.is_none() || (!loaded && !shell.games.extra_sound_loading()) {
                return format!("{} · {} ({file})", view.get_asset_failed(), view.get_asset_invalid()).into();
            }
            let status = if loaded { status } else { view.get_asset_loading() };
            format!("{status} · {file}{origin}").into()
        } else if loaded {
            // The settings key alone cannot identify an auto-detected GP region.
            let name = if title.code == EXEGP.code { "EXEGP" } else { title.code };
            format!("{status} · {name}").into()
        } else {
            Default::default()
        }
    };
    view.set_exe45_rom(describe(EXE45));
    view.set_exegp_rom(describe(EXEGP));
    view.set_exe45_rom_clearable(images.contains_key(EXE45.code));
    view.set_exegp_rom_clearable(images.contains_key(EXEGP.code));

    let exen1b_saved = shell.settings.exen1b_rom.as_ref();
    let exen1b_env = std::env::var_os(EXEN1B.env).map(std::path::PathBuf::from);
    let exen1b_configured = shell.games.exen1b_file();
    let exen1b_loaded = shell.games.extra_sound(EXEN1B.game).is_some();
    let exen1b_status: slint::SharedString = if let Some(path) = exen1b_saved.or(exen1b_env.as_ref()) {
        let file = asset_name(path);
        let origin = if exen1b_saved.is_none() { format!(" ({})", EXEN1B.env) } else { String::new() };
        if exen1b_configured.is_none() || (!exen1b_loaded && !shell.games.extra_sound_loading()) {
            format!("{} · {} ({file})", view.get_asset_failed(), view.get_asset_invalid()).into()
        } else {
            let status = if exen1b_loaded { view.get_asset_loaded() } else { view.get_asset_loading() };
            format!("{status} · {file}{origin}").into()
        }
    } else if exen1b_loaded {
        format!("{} · EXEN1B", view.get_asset_loaded()).into()
    } else {
        Default::default()
    };
    view.set_exen1b_rom(exen1b_status);
    view.set_exen1b_rom_clearable(exen1b_saved.is_some());

    let exetm_saved = shell.settings.exetm_rom.as_ref();
    let exetm_env = std::env::var_os(EXETM.env).map(std::path::PathBuf::from);
    let exetm_configured = shell.games.exetm_file();
    let exetm_loaded = shell.games.extra_sound(EXETM.game).is_some();
    let exetm_importing = EXETM_IMPORTING.load(std::sync::atomic::Ordering::Acquire);
    let exetm_status: slint::SharedString = if exetm_importing {
        view.get_asset_loading()
    } else if let Some(path) = exetm_saved.or(exetm_env.as_ref()) {
        let file = asset_name(path);
        let origin = if exetm_saved.is_none() { format!(" ({})", EXETM.env) } else { String::new() };
        if exetm_configured.is_none() || (!exetm_loaded && !shell.games.extra_sound_loading()) {
            format!("{} · {} ({file})", view.get_asset_failed(), view.get_asset_invalid()).into()
        } else {
            let status = if exetm_loaded { view.get_asset_loaded() } else { view.get_asset_loading() };
            format!("{status} · {file}{origin}").into()
        }
    } else if exetm_loaded {
        format!("{} · EXETM", view.get_asset_loaded()).into()
    } else {
        Default::default()
    };
    view.set_exetm_rom(exetm_status);
    view.set_exetm_rom_clearable(exetm_saved.is_some() && !exetm_importing);

    let exews_saved = shell.settings.exews_rom.as_ref();
    let exews_env = std::env::var_os(EXEWS.env).map(std::path::PathBuf::from);
    let exews_configured = shell.games.exews_file();
    let exews_loaded = shell.games.extra_sound(EXEWS.game).is_some();
    let exews_status: slint::SharedString = if let Some(path) = exews_saved.or(exews_env.as_ref()) {
        let file = asset_name(path);
        let origin = if exews_saved.is_none() { format!(" ({})", EXEWS.env) } else { String::new() };
        if exews_configured.is_none() || (!exews_loaded && !shell.games.extra_sound_loading()) {
            format!("{} · {} ({file})", view.get_asset_failed(), view.get_asset_invalid()).into()
        } else {
            let status = if exews_loaded { view.get_asset_loaded() } else { view.get_asset_loading() };
            format!("{status} · {file}{origin}").into()
        }
    } else if exews_loaded {
        format!("{} · EXEWS", view.get_asset_loaded()).into()
    } else {
        Default::default()
    };
    view.set_exews_rom(exews_status);
    view.set_exews_rom_clearable(exews_saved.is_some());
    for game in [Doja::Pon, Doja::Lon] {
        let saved = shell.settings.doja_sp.get(game.id());
        let fallback = shell.games.doja_default(game);
        let loaded = shell.games.extra_sound(game.id()).is_some();
        let state = if loaded { view.get_asset_loaded() } else { view.get_asset_failed() };
        let status = match (saved, fallback) {
            (Some(path), _) => format!("{state} · {}", asset_name(path)).into(),
            (None, Some((path, key))) => format!("{state} · {key} · {}", path.display()).into(),
            (None, None) if loaded => state,
            _ => Default::default(),
        };
        let clearable = saved.is_some() || (loaded && fallback.is_none());
        match game {
            Doja::Pon => {
                view.set_pon_sp(status);
                view.set_pon_sp_clearable(clearable);
            }
            Doja::Lon => {
                view.set_lon_sp(status);
                view.set_lon_sp_clearable(clearable);
            }
        }
    }
}

pub(crate) fn remember_extra_gba(shell: &mut Shell, title: ExtraGba, path: std::path::PathBuf) {
    shell.settings.extra_gba_roms.insert(title.code.to_owned(), path);
    shell.save_settings();
    shell.sync_menu_bgm();
    shell.sound.play(Cue::Pick);
}

/// What the settings' controls show of the settings (`SettingsView`), and the bindings as `binding` asks.
pub fn show_values(shell: &Shell, binding: &Binding) {
    let ui = shell.ui();
    let view = ui.global::<SettingsView>();
    let s = &shell.settings;
    view.set_name(s.name.as_str().into());
    view.set_language(crate::lang::name(shell.i18n.code).into());
    view.set_custom_themes_allowed(shell.custom_themes_allowed);
    view.set_ui_theme(if shell.custom_themes_allowed { theme_label(shell).into() } else { Default::default() });
    sync_ui_color_view(shell);
    view.set_animated_backdrop(s.animated_backdrop);
    view.set_animated_backdrop_in_battle(s.animated_backdrop_in_battle);
    view.set_animated_backdrop_available(shell.looks.has_animated_backdrop() || shell.games.backdrop_source().is_some());
    view.set_picture_size(if s.picture_size == 0 { Default::default() } else { size_label(s.picture_size).into() });
    view.set_full_screen(s.full_screen);
    view.set_is_android(cfg!(target_os = "android"));
    view.set_hide_landscape_status_bar(s.hide_landscape_status_bar);
    view.set_screen_orientation(s.screen_orientation.as_index() as i32);
    view.set_reduce_motion(shell.reduces_motion());
    view.set_performance_mode(s.performance_mode);
    view.set_reduce_flashes(s.reduce_flashes);
    view.set_hide_aura_number(s.hide_aura_number);
    view.set_sync_dark_buster_arm(s.sync_dark_buster_arm);
    view.set_classic_deletion_firework(s.classic_deletion_firework);
    view.set_left_align_chip_names(s.left_align_chip_names);
    view.set_same_opponent_colors(s.same_opponent_colors);
    view.set_show_exe1_oss_settings(crate::contents::exe1_enabled() || crate::contents::oss_enabled());
    view.set_show_exe3_settings(crate::contents::exe3_enabled());
    view.set_exe3_hud_style(s.exe3_hud_style.as_index() as i32);
    view.set_opponent_hp_position(s.opponent_hp_position.as_index() as i32);
    view.set_opponent_name_display(s.opponent_name_display.as_index() as i32);
    sync_tournament_intro_color_view(shell);
    view.set_check_updates(s.check_updates);
    view.set_preload_games(s.preload_games.as_index() as i32);
    let ui_shell = ui.global::<saito_ui::Shell>();
    ui_shell.set_search_fuzzy_multilang(s.search_fuzzy_multilang);
    ui_shell.set_search_match_description(s.search_match_description);
    ui_shell.set_folder_merge_codes(s.folder_merge_codes);
    view.set_can_update(saito_updater::supported());
    view.set_keyboard_only_custom(s.keyboard_only_custom);
    view.set_show_back_special(s.show_back_special);
    view.set_oss_shield_shortcut(s.oss_shield_shortcut);
    view.set_input_display(s.input_display.as_index() as i32);
    view.set_modern_enabled(s.modern_enabled);
    let modern_rows: Vec<ModernPresetRow> = MODERN_GAMES
        .iter()
        .map(|&game| ModernPresetRow {
            game: Shell::game_name(game).into(),
            preset: s
                .modern_preset_for(game)
                .map(|p| crate::modern::preset_label(shell, p))
                .unwrap_or_default()
                .into(),
        })
        .collect();
    view.set_modern_presets(ModelRc::new(VecModel::from(modern_rows)));
    view.set_landscape_touch_pad(s.landscape_touch_pad);
    view.set_sharp_text(s.sharp_text);
    view.set_sharp_hud(s.sharp_hud);
    view.set_smooth_motion(s.smooth_motion);
    view.set_fill_window(s.fill_window);
    view.set_hd_chip_art(s.hd_chip_art);
    view.set_has_hd_art(shell.games.has_all_hd_art());
    show_extra_gba(shell);
    let loaded = view.get_asset_loaded();
    let failed = view.get_asset_failed();
    let invalid = |path: &std::path::Path| format!("{failed} · {} ({})", view.get_asset_invalid(), asset_name(path));
    let folders = s.legacy_collection_paths();
    let collection = shell.games.rom_source().and_then(|src| src.install());
    let collection_status = if let Some(install) = collection {
        let names = folders.iter().filter(|p| install.data.starts_with(p) || install.archives.iter().any(|a| a.starts_with(p)))
            .map(|p| asset_name(p)).collect::<Vec<_>>();
        let name = if names.is_empty() {
            let data = install.data.as_path();
            let root = data.parent().and_then(|p| p.parent()).filter(|_| data.ends_with("exe/data"));
            asset_name(root.unwrap_or(data))
        } else {
            names.join(" / ")
        };
        format!("{loaded} · {name}")
    } else if let Some(volumes) = shell.games.copied_volumes() {
        format!("{loaded} · {volumes}")
    } else if let Some(folder) = folders.first() {
        format!("{failed} · {} ({})", view.get_folder_missing(), asset_name(folder))
    } else {
        String::new()
    };
    view.set_collection_status(collection_status.into());

    use crate::games::State;
    let oss = shell.games.get(oss_compat::ROOT);
    let copy = shell.games.mobile_oss_name();
    let file = shell.games.oss_file().map(asset_name).or_else(|| copy.clone());
    let available = oss.is_some_and(|game| matches!(game.state, State::NotLoaded | State::Loading(_) | State::Ready(_)))
        || shell.games.ready(exe1_compat::ROOT).is_some_and(|ready| ready.loaded.has_ds_voices());
    view.set_oss_loaded(available);
    let oss_status = if oss.is_some_and(|game| matches!(game.state, State::Failed)) {
        format!("{failed} · {}", file.unwrap_or_else(|| "B6XJ".into()))
    } else if let Some(name) = file {
        format!("{loaded} · {name}")
    } else if available {
        format!("{loaded} · B6XJ")
    } else {
        s.oss_rom.as_deref().map(invalid).unwrap_or_default()
    };
    view.set_oss_rom(oss_status.into());
    view.set_oss_rom_clearable(s.oss_rom.is_some() || copy.is_some());

    let display_name = |p: &std::path::Path| match saito_extract::nds::exe5ds_rom_region(p) {
        Some(region) => format!("{loaded} · {} [{}]", asset_name(p), region.voice_tag()),
        None => invalid(p),
    };
    let rom_name = if let Some(p) = s.exe5ds_rom.as_ref() {
        display_name(p)
    } else if let Some(p) = saito_extract::nds::exe5ds_rom_path() {
        format!("{} (SAITO_EXE5DS_ROM)", display_name(&p))
    } else {
        String::new()
    };
    view.set_exe5ds_rom(rom_name.into());
    view.set_exe5ds_rom_clearable(s.exe5ds_rom.is_some());
    view.set_exe4_cut_in_sfx(s.exe4_cut_in_sfx);
    view.set_exe45_navi_bgm(s.exe45_navi_bgm);
    view.set_exe5ds_music(s.exe5ds_music);
    view.set_exe5ds_voices(s.exe5ds_voices);
    view.set_oss_voices(s.oss_voices);
    view.set_music(s.music as i32);
    view.set_effects(s.effects as i32);
    view.set_music_muted(s.music_muted);
    view.set_effects_muted(s.effects_muted);
    let fav_count = s.favorite_music.len();
    view.set_music_favorites_note(if fav_count == 0 {
        view.get_music_favorites_empty()
    } else {
        view.invoke_music_favorites_count(fav_count as i32)
    });
    view.set_favorite_battle_bgm(s.favorite_battle_bgm.as_index() as i32);
    show_menu_bgm(shell);
    view.set_mic_supported(saito_audio::MicMonitor::is_supported());
    view.set_mic_shout_enabled(s.mic_shout_enabled);
    view.set_mic_sensitivity((s.mic_sensitivity * 100.0).round().clamp(25.0, 400.0) as i32);
    view.set_quick_shout_tier(s.quick_shout_tier.clamp(1, 3) as i32);
    view.set_input_delay(s.input_delay as i32);
    view.set_auto_input_delay(s.auto_input_delay);
    view.set_signaling_server(s.signaling_server.as_str().into());
    view.set_default_signaling_server(DEFAULT_SIGNAL_SERVER.into());
    view.set_auto_upload_replays(s.auto_upload_replays);
    view.set_data_folder(crate::paths::data().display().to_string().into());
    view.set_can_move_data(!cfg!(any(target_os = "ios", target_os = "android", target_arch = "wasm32")) && !crate::paths::data_overridden_by_env());
    let install_root = crate::storage::detect_windows_install_root();
    view.set_can_move_install(install_root.is_some());
    view.set_install_folder(install_root.map(|p| p.display().to_string()).unwrap_or_default().into());
    view.set_can_send_nearby(saito_nearby::can_offer() && shell.games.rom_source().is_some());
    binding.show(shell);
}

/// The language's choices for its select (control `id`), the one shown marked.
pub fn pick_language(shell: &mut Shell, id: &str) {
    let offered = crate::lang::offered(shell.i18n.code);
    let options: Vec<String> = offered.iter().map(|(_, name)| name.to_string()).collect();
    let chosen = offered.iter().position(|(code, _)| *code == shell.i18n.code).unwrap_or(0);
    shell.pick(id, 0, options, chosen);
}

/// The language chosen from [`pick_language`]'s choices.
pub fn choose_language(shell: &mut Shell, choice: i32) {
    if let Some((code, _)) = crate::lang::offered(shell.i18n.code).get(choice.max(0) as usize) {
        set_language(shell, code);
    }
}

pub fn set_language(shell: &mut Shell, code: &'static str) {
    shell.settings.language = Some(code.to_string());
    shell.save_settings();
    shell.set_language(code);
}

/// The picture sizes for their select (control `id`): the largest that fits, then 1 to [`SIZES`] times.
pub fn pick_picture_size(shell: &mut Shell, id: &str) {
    let largest = shell.ui().global::<SettingsView>().get_largest().to_string();
    let options = std::iter::once(largest).chain((1..=SIZES).map(size_label)).collect();
    shell.pick(id, 0, options, shell.settings.picture_size as usize);
}

/// The picture size a step on from the one set, around from the largest to the last.
pub fn step_picture_size(shell: &mut Shell, by: i32) {
    set_picture_size(shell, (shell.settings.picture_size as i32 + by).rem_euclid(SIZES as i32 + 1) as u32);
}

pub fn set_picture_size(shell: &mut Shell, size: u32) {
    shell.settings.picture_size = size.min(SIZES);
    shell.save_settings();
    // (The picture on screen is fitted again at the next frame.)
    if let Some(b) = &mut shell.battle {
        b.stage.surface.stale = true;
    }
}

pub fn set_full_screen(shell: &mut Shell, on: bool) {
    shell.settings.full_screen = on;
    shell.save_settings();
    shell.ui().window().set_fullscreen(on);
}

pub fn pick_screen_orientation(shell: &mut Shell, id: &str) {
    let ui = shell.ui();
    let view = ui.global::<SettingsView>();
    let options: Vec<String> = (0..ScreenOrientation::COUNT as i32)
        .map(|i| view.invoke_orientation_name(i).to_string())
        .collect();
    shell.pick(id, 0, options, shell.settings.screen_orientation.as_index());
}

pub fn step_screen_orientation(shell: &mut Shell, by: i32) {
    let next = ScreenOrientation::from_index(shell.settings.screen_orientation.as_index() as i32 + by);
    shell.set_screen_orientation(next);
}

pub fn set_keyboard_only_custom(shell: &mut Shell, on: bool) {
    shell.settings.keyboard_only_custom = on;
    shell.save_settings();
    if on {
        let ui = shell.ui();
        let s = ui.global::<saito_ui::Shell>();
        s.set_screen_pointer(false);
        s.set_picture_hand(false);
    }
}

pub fn set_input_display(shell: &mut Shell, pref: crate::settings::InputDisplayPref) {
    shell.settings.input_display = pref;
    shell.save_settings();
    shell.ui().global::<SettingsView>().set_input_display(pref.as_index() as i32);
}

const MODERN_GAMES: [&str; 5] = ["exe2", "exe3", "exe4", "exe5", "exe6"];

fn modern_game_at(index: i32) -> Option<&'static str> {
    usize::try_from(index).ok().and_then(|i| MODERN_GAMES.get(i).copied())
}

fn pick_modern_preset(shell: &mut Shell, id: &str, index: i32) {
    let Some(game) = modern_game_at(index) else {
        return;
    };
    let presets = saito_frontend::modern::presets_for_game(game);
    if presets.is_empty() {
        return;
    }
    let current = shell.settings.modern_preset_for(game).map(|p| p.id);
    let chosen = current.and_then(|id| presets.iter().position(|p| p.id == id)).unwrap_or(0);
    let options: Vec<String> = presets.iter().map(|p| crate::modern::preset_label(shell, p)).collect();
    shell.pick(id, index, options, chosen);
}

fn step_modern_preset(shell: &mut Shell, index: i32, by: i32) {
    let Some(game) = modern_game_at(index) else {
        return;
    };
    let presets = saito_frontend::modern::presets_for_game(game);
    if presets.is_empty() {
        return;
    }
    let current = shell.settings.modern_preset_for(game).map(|p| p.id);
    let at = current.and_then(|id| presets.iter().position(|p| p.id == id)).unwrap_or(0) as i32;
    let next = (at + by).rem_euclid(presets.len() as i32) as usize;
    shell.settings.set_modern_preset_for(game, presets[next].id);
    shell.save_settings();
}

fn choose_modern_preset(shell: &mut Shell, index: i32, choice: i32) {
    let Some(game) = modern_game_at(index) else {
        return;
    };
    let presets = saito_frontend::modern::presets_for_game(game);
    if let Some(preset) = presets.get(choice.max(0) as usize) {
        shell.settings.set_modern_preset_for(game, preset.id);
        shell.save_settings();
    }
}

/// The controls' bindings being changed: the button whose key or pad button is asked for, its box saying so. Enter
/// on a box asks; the next key (or pad button) pressed is bound to it, taking it from the button that had it, which
/// takes the one this had (`Bindings::bind_key`); Esc, a pad's button for a key or a key for a pad's button, or the
/// focus moving, asks no more.
#[derive(Default)]
pub struct Binding {
    /// The button whose key (false) or pad button (true) is being asked for.
    asking: Option<(usize, bool)>,
}

impl Binding {
    /// Ask for the key (`pad`: the pad's button) of the button at `index`.
    pub fn ask(&mut self, shell: &Shell, index: i32, pad: bool) {
        self.asking = Some((asked(index), pad));
        self.show(shell);
    }

    /// Ask no more. Whether it was asking.
    pub fn stop(&mut self, shell: &Shell) -> bool {
        let was = self.asking.take().is_some();
        if was {
            self.show(shell);
        }
        was
    }

    /// The bindings back to their defaults.
    pub fn reset(&mut self, shell: &mut Shell) {
        self.asking = None;
        shell.set_bindings(Bindings::default());
        self.show(shell);
    }

    /// The bindings, as the controls' boxes show them.
    pub fn show(&self, shell: &Shell) {
        let ui = shell.ui();
        let view = ui.global::<SettingsView>();
        let keys: Vec<slint::SharedString> = shell.bindings.keys.iter().map(|k| bind_cap(*k).into()).collect();
        let buttons: Vec<PadBinding> = shell
            .bindings
            .pad
            .iter()
            .map(|b| {
                let face = match b {
                    Button::South => PadButton::South,
                    Button::East => PadButton::East,
                    Button::West => PadButton::West,
                    Button::North => PadButton::North,
                    _ => PadButton::None,
                };
                PadBinding { face, text: pad_cap(*b).into() }
            })
            .collect();
        view.set_keys(ModelRc::new(VecModel::from(keys)));
        view.set_buttons(ModelRc::new(VecModel::from(buttons)));
        view.set_asking_key(self.asking.filter(|a| !a.1).map_or(-1, |a| a.0 as i32));
        view.set_asking_button(self.asking.filter(|a| a.1).map_or(-1, |a| a.0 as i32));
    }

    /// A key pressed while asking: bound, or the asking given up. False: it isn't asking.
    pub fn key(&mut self, shell: &mut Shell, key: &KeyPress) -> bool {
        let Some((button, pad)) = self.asking else { return false };
        if key.repeat {
            return true;
        }
        if key.code == KeyCode::Escape || pad {
            self.asking = None;
        } else if key_name(key.code).is_some() {
            let mut bindings = shell.bindings.clone();
            bindings.bind_key(button, key.code);
            shell.set_bindings(bindings);
            self.asking = None;
            shell.sound.play(Cue::Pick);
        } else {
            // (A key that can't be bound: the question stands.)
            shell.sound.play(Cue::Refused);
        }
        self.show(shell);
        true
    }

    /// A mouse button pressed while asking: bound, or asks no more if asking for a pad button.
    pub fn mouse(&mut self, shell: &mut Shell, button: MouseButton) -> bool {
        let Some((at, pad)) = self.asking else { return false };
        if pad {
            self.asking = None;
            self.show(shell);
            return false;
        }
        if mouse_name(button).is_some() {
            let mut bindings = shell.bindings.clone();
            bindings.bind_key(at, button);
            shell.set_bindings(bindings);
            self.asking = None;
            shell.sound.play(Cue::Pick);
        } else {
            shell.sound.play(Cue::Refused);
        }
        self.show(shell);
        true
    }

    /// A pad's button pressed while asking: bound, or the asking given up. False: it isn't asking.
    pub fn button(&mut self, shell: &mut Shell, button: Button) -> bool {
        let Some((at, pad)) = self.asking else { return false };
        if pad && pad_name(button).is_some() {
            let mut bindings = shell.bindings.clone();
            bindings.bind_pad(at, button);
            shell.set_bindings(bindings);
            shell.sound.play(Cue::Pick);
        }
        self.asking = None;
        self.show(shell);
        true
    }
}

/// The button a controls' row asks for: its place in [`crate::input::BUTTONS`], every one of them (the navi changes
/// after SELECT: the user, "changing the navi change buttons ends up changing the select button??", when the place
/// was kept to the GBA's ten).
fn asked(index: i32) -> usize {
    index.clamp(0, crate::input::BUTTONS.len() as i32 - 1) as usize
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MigrationKind {
    Data,
    Install,
}

struct PendingMigration {
    kind: MigrationKind,
    source: std::path::PathBuf,
    target: std::path::PathBuf,
}

enum MigrationEvent {
    Progress(f32),
    Done(Result<crate::storage::CopySummary, crate::storage::MigrationError>),
}

enum RecoveryPendingKind {
    Restore { code: String, origin: String },
    Rotate { new_code: String, origin: String },
    Reconcile { pending_code: String, origin: String },
}

struct PendingNameClaim {
    token: Option<String>,
    origin: Option<String>,
    was_unregistered: bool,
    slot: std::rc::Rc<std::cell::RefCell<Option<crate::moderation::NameCheckOutcome>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PendingRomClear {
    Oss,
    Exe45,
    ExeGp,
    ExeN1B,
    ExeTm,
    ExeWs,
    Exe5Ds,
    Doja(Doja),
}

impl PendingRomClear {
    fn label(self) -> &'static str {
        match self {
            Self::Oss => "EXEOSS (.nds)",
            Self::Exe45 => "EXE4.5 (.gba)",
            Self::ExeGp => "EXEGP (.gba)",
            Self::ExeN1B => "EXEN1B (.wsc)",
            Self::ExeTm => EXETM.label,
            Self::ExeWs => EXEWS.label,
            Self::Doja(game) => game.label(),
            Self::Exe5Ds => "EXE5DS (.nds)",
        }
    }
}

static EXETM_IMPORTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

const CONTROLS_RESET_DIALOG: &str = "controls.reset";
const ROM_CLEAR_DIALOG: &str = "rom.clear";
const TOUCH_RESET_LANDSCAPE_DIALOG: &str = "touch.reset.landscape";
const TOUCH_RESET_PORTRAIT_DIALOG: &str = "touch.reset.portrait";

fn is_managed_exe5ds_copy(path: &std::path::Path) -> bool {
    path == crate::games::copies().join("exe5ds.nds")
}

/// Ask for confirmation before resetting the virtual touch pad layout for an orientation.
pub(crate) fn ask_reset_touch_layout(shell: &mut Shell, landscape: bool) {
    let ui = shell.ui();
    let view = ui.global::<SettingsView>();
    let mut reset = crate::shell::button(&view.get_dialog_reset_word(), saito_ui::ButtonKind::Ghost);
    reset.danger = true;
    shell.ask(crate::shell::Dialog {
        tag: if landscape { TOUCH_RESET_LANDSCAPE_DIALOG } else { TOUCH_RESET_PORTRAIT_DIALOG },
        title: view.invoke_touch_reset_title(landscape).into(),
        message: view.get_touch_reset_body().into(),
        buttons: vec![crate::shell::button(&view.get_dialog_cancel_word(), saito_ui::ButtonKind::Ghost), reset],
        focus: 0,
        cancel: 0,
    });
}

#[derive(Default)]
pub struct Settings {
    /// The controls' bindings being changed.
    binding: Binding,
    /// About, shown in the page's place while it is open.
    about: about::About,
    /// Music library & favorites, shown in the page's place while it is open (`S-135`).
    music: music::MusicLibrary,
    /// The exact choices shown to the user. Other games may finish loading
    /// while the picker is open, shifting indices in the current catalog.
    menu_bgm_picker: Option<(String, Vec<Option<String>>)>,
    /// Interactive virtual touch pad layout editor, shown in the page's place while it is open.
    touch_editor: bool,
    /// Target `IP:port` entered for manual nearby transfer.
    nearby_target: String,
    /// Background `vol2.dat` compaction job started from Settings.
    importing_hd_art: Option<std::sync::mpsc::Receiver<Result<usize, String>>>,
    /// Folder picked asynchronously for data or installation migration (`S-283`).
    picked_migration: Option<std::rc::Rc<std::cell::RefCell<Option<(MigrationKind, std::path::PathBuf)>>>>,
    /// Migration awaiting user confirmation, currently running, or awaiting delete-old choice (`S-283`).
    pending_migration: Option<PendingMigration>,
    /// ROM clear action awaiting user confirmation in Settings → Game assets.
    pending_rom_clear: Option<PendingRomClear>,
    /// Background file-copy worker for an active migration (`S-283`).
    running_migration: Option<std::sync::mpsc::Receiver<MigrationEvent>>,
    /// Selected export format for persistent ABD usage stats (`LOG` / `CSV` / `JSONL`).
    abd_format: crate::abd_stats::AbdExportFormat,
    /// Live microphone test monitor in Settings (always disarmed when leaving Settings).
    test_mic: saito_audio::MicMonitor,
    /// Last peak shout tier detected during live mic test (`0..=3`).
    test_last_tier: u8,
    /// Diagnostic error from probing/requesting microphone permission when enabling Danger mic.
    mic_probe_error: Option<String>,
    /// In-flight strict online player-name moderation/claim check.
    name_check: Option<PendingNameClaim>,
    /// In-flight release of a registered player ID back to `"Player"`.
    name_release: Option<std::rc::Rc<std::cell::RefCell<Option<Result<bool, String>>>>>,
    /// Whether the Name field is currently showing an error border.
    name_error: bool,
    /// Transient status/error note under the Name field (empty shows the default note).
    name_note: String,
    /// Whether the 2FA-style ID recovery code is currently revealed in plaintext (always reset on screen hide).
    code_revealed: bool,
    /// Whether the inline recovery-code import box is open.
    code_importing: bool,
    /// Draft text typed into the recovery-code import field.
    code_import_draft: String,
    /// Whether the recovery-code row is currently showing an error border/state.
    code_error: bool,
    /// Transient status/error note on the recovery-code row.
    code_note: String,
    /// In-flight recovery code restore/rotate request.
    code_action: Option<(RecoveryPendingKind, std::rc::Rc<std::cell::RefCell<Option<crate::moderation::RecoveryActionOutcome>>>)>,
    /// Live search query filtering the Settings page (`S-301`).
    search_query: String,
    /// Last evaluated search filter result (`S-301`).
    search_result: search::SearchResult,
}

impl Settings {
    fn availability(shell: &Shell) -> search::Availability {
        let ui = shell.ui();
        let theme = ui.global::<saito_ui::Theme>();
        search::Availability {
            can_update: saito_updater::supported(),
            custom_themes_allowed: shell.custom_themes_allowed,
            has_chip_codes: shell.game().is_none_or(|id| !saito_match::capabilities::for_game(id).no_chip_codes),
            is_android: cfg!(target_os = "android"),
            show_exe1_oss_settings: crate::contents::exe1_enabled() || crate::contents::oss_enabled(),
            show_exe3_settings: crate::contents::exe3_enabled(),
            show_oss: shell.games.get(oss_compat::ROOT).is_some()
                || crate::contents::exe1_enabled()
                || crate::contents::oss_enabled(),
            is_phone_app: theme.get_phone_app(),
            is_phone: theme.get_phone(),
            has_hd_art: shell.games.has_all_hd_art(),
            can_send_nearby: saito_nearby::can_offer() && shell.games.rom_source().is_some(),
            can_move_install: crate::storage::detect_windows_install_root().is_some(),
        }
    }

    fn sync_search(&mut self, shell: &Shell) {
        let avail = Self::availability(shell);
        self.search_result = search::evaluate(&self.search_query, &avail);
        let ui = shell.ui();
        let view = ui.global::<SettingsView>();
        view.set_has_chip_codes(avail.has_chip_codes);
        view.set_search_query(self.search_query.as_str().into());
        view.set_search_row_visible(ModelRc::new(VecModel::from(self.search_result.row_visible.to_vec())));
        view.set_search_group_visible(ModelRc::new(VecModel::from(self.search_result.group_visible.to_vec())));
        view.set_search_group_counts(ModelRc::new(VecModel::from(self.search_result.group_counts.to_vec())));
        view.set_search_total(self.search_result.total);
        if !self.search_query.trim().is_empty() {
            if let Some(first_group) = self.search_result.group_visible.iter().position(|&v| v) {
                view.set_group(first_group as i32);
            }
        }
    }

    fn clear_search(&mut self, shell: &mut Shell) {
        if self.search_query.is_empty() {
            return;
        }
        self.search_query.clear();
        self.sync_search(shell);
        shell.ui().global::<SettingsView>().set_group(0);
    }

    fn jump_to_group(&self, shell: &mut Shell, index: i32, focus_control: bool) {
        let group = index.clamp(0, search::GROUP_COUNT as i32 - 1) as usize;
        let avail = Self::availability(shell);
        let active_search = (!self.search_query.trim().is_empty()).then_some(&self.search_result);
        let Some((first, room)) = search::first_anchor(group, &avail, active_search) else {
            return;
        };
        let ui = shell.ui();
        ui.global::<SettingsView>().set_group(group as i32);
        shell.nav.reveal_at_top(&ui, first, 0, room);
        if focus_control {
            shell.nav.focus(first, 0);
        }
    }
    fn open_touch_editor(&mut self, shell: &mut Shell) {
        self.touch_editor = true;
        let ui = shell.ui();
        let view = ui.global::<SettingsView>();
        view.set_touch_selected(0);
        view.set_touch_editor(true);
        shell.nav.enter("settings.touch", "");
    }

    fn close_touch_editor(&mut self, shell: &mut Shell) {
        if std::mem::take(&mut self.touch_editor) {
            shell.ui().global::<SettingsView>().set_touch_editor(false);
            shell.clear_editor_orientation();
        }
    }

    fn try_send_nearby(&self, shell: &mut Shell) {
        if !crate::nearby::send_to(shell, &self.nearby_target) {
            shell.sound.play(Cue::Refused);
        }
    }

    fn set_reduce_motion(&mut self, shell: &mut Shell, reduce: bool) {
        shell.set_reduce_motion(reduce);
        self.show(shell);
    }

    /// The check for updates on or off: turned on, both game content and app updates are checked right away.
    fn set_check_updates(&mut self, shell: &mut Shell, on: bool) {
        shell.settings.check_updates = on;
        shell.save_settings();
        if on {
            shell.games.download(true);
            shell.check_updates_now(true);
        }
        self.show(shell);
    }

    fn set_enhancement(&mut self, shell: &mut Shell, id: &str, on: Option<bool>) {
        set_enhancement(shell, id, on);
        self.show(shell);
    }

    fn set_levels(&mut self, shell: &mut Shell, music: u32, effects: u32) {
        (shell.settings.music, shell.settings.effects) = (music.min(100), effects.min(100));
        shell.set_sound_levels(shell.settings.effective_music(), shell.settings.effective_effects());
        shell.save_settings();
        self.show(shell);
    }

    fn toggle_mute(&mut self, shell: &mut Shell, music: bool) {
        if music {
            shell.settings.music_muted = !shell.settings.music_muted;
        } else {
            shell.settings.effects_muted = !shell.settings.effects_muted;
        }
        shell.set_sound_levels(shell.settings.effective_music(), shell.settings.effective_effects());
        shell.save_settings();
        if !shell.settings.effects_muted {
            shell.sound.play(Cue::Pick);
        }
        self.show(shell);
    }

    fn set_show_back_special(&mut self, shell: &mut Shell, show: bool) {
        shell.settings.show_back_special = show;
        shell.save_settings();
        self.show(shell);
    }

    fn set_mic_shout_enabled(&mut self, shell: &mut Shell, on: bool) {
        let enabled = on && saito_audio::MicMonitor::is_supported();
        shell.settings.mic_shout_enabled = enabled;
        if enabled {
            crate::mic_permission::reset_attempt();
            match saito_audio::MicMonitor::probe_access() {
                Ok(_) => self.mic_probe_error = None,
                Err(why) => {
                    crate::errors::log("probing microphone permission", &why);
                    self.mic_probe_error = Some(why);
                }
            }
        } else {
            self.mic_probe_error = None;
        }
        shell.save_settings();
        self.show(shell);
    }

    fn set_mic_sensitivity_pct(&mut self, shell: &mut Shell, pct: i32) {
        let clamped = pct.clamp(25, 400);
        shell.settings.mic_sensitivity = (clamped as f32 / 100.0).clamp(crate::settings::MIC_SENSITIVITY_MIN, crate::settings::MIC_SENSITIVITY_MAX);
        shell.save_settings();
        self.show(shell);
    }

    fn set_quick_shout_tier(&mut self, shell: &mut Shell, tier: u8) {
        shell.settings.quick_shout_tier = tier.clamp(1, 3);
        shell.save_settings();
        self.show(shell);
    }

    fn ask_reset_controls(&mut self, shell: &mut Shell) {
        self.binding.stop(shell);
        let ui = shell.ui();
        let view = ui.global::<SettingsView>();
        let mut reset = crate::shell::button(&view.get_dialog_reset_word(), saito_ui::ButtonKind::Ghost);
        reset.danger = true;
        shell.ask(crate::shell::Dialog {
            tag: CONTROLS_RESET_DIALOG,
            title: view.get_reset_controls_title().into(),
            message: view.get_reset_controls_body().into(),
            buttons: vec![crate::shell::button(&view.get_dialog_cancel_word(), saito_ui::ButtonKind::Ghost), reset],
            focus: 0,
            cancel: 0,
        });
    }

    fn ask_clear_rom(&mut self, shell: &mut Shell, kind: PendingRomClear) {
        let configured = match kind {
            PendingRomClear::Oss => shell.settings.oss_rom.is_some() || shell.games.mobile_oss_name().is_some(),
            PendingRomClear::Exe45 => shell.settings.extra_gba_roms.contains_key(EXE45.code),
            PendingRomClear::ExeGp => shell.settings.extra_gba_roms.contains_key(EXEGP.code),
            PendingRomClear::ExeN1B => shell.settings.exen1b_rom.is_some(),
            PendingRomClear::ExeTm => shell.settings.exetm_rom.is_some(),
            PendingRomClear::ExeWs => shell.settings.exews_rom.is_some(),
            PendingRomClear::Doja(game) => shell.settings.doja_sp.contains_key(game.id())
                || (shell.games.doja_default(game).is_none() && shell.games.extra_sound(game.id()).is_some()),
            PendingRomClear::Exe5Ds => shell.settings.exe5ds_rom.is_some(),
        };
        if !configured {
            return;
        }
        self.pending_rom_clear = Some(kind);
        let deletes_copy = (kind == PendingRomClear::Oss && shell.settings.oss_rom.is_none())
            || (kind == PendingRomClear::ExeTm
                && shell
                    .settings
                    .exetm_rom
                    .as_deref()
                    .is_some_and(|p| is_owned_exetm_pack(p, shell.settings.exetm_rom_managed)))
            || (kind == PendingRomClear::Exe5Ds && shell.settings.exe5ds_rom.as_deref().is_some_and(is_managed_exe5ds_copy));
        let ui = shell.ui();
        let view = ui.global::<SettingsView>();
        let mut remove = crate::shell::button(&view.get_dialog_remove_word(), saito_ui::ButtonKind::Ghost);
        remove.danger = true;
        shell.ask(crate::shell::Dialog {
            tag: ROM_CLEAR_DIALOG,
            title: view.invoke_rom_clear_title(kind.label().into()).into(),
            message: view.invoke_rom_clear_body(deletes_copy).into(),
            buttons: vec![crate::shell::button(&view.get_dialog_cancel_word(), saito_ui::ButtonKind::Ghost), remove],
            focus: 0,
            cancel: 0,
        });
    }

    fn refresh_doja_bgm(shell: &mut Shell, game: Doja) {
        // A different ScratchPad can supply the same menu track key.
        if shell.sound.custom_menu_music_key().and_then(crate::music::parse_track_key).is_some_and(|(id, _)| id == game.id()) {
            shell.sound.set_custom_menu_music(None, None);
        }
        shell.sync_menu_bgm();
    }

    fn clear_rom(&mut self, shell: &mut Shell, kind: PendingRomClear) {
        match kind {
            PendingRomClear::Oss => {
                if let Some(path) = shell.settings.oss_rom.take() {
                    shell.games.clear_oss(&path);
                    shell.save_settings();
                } else if let Err(why) = shell.games.remove_mobile_oss() {
                    crate::errors::log("removing the imported OSS copy", &why);
                    shell.fail(crate::errors::UserError::Other);
                    return;
                }
                shell.sync_menu_bgm();
                self.show(shell);
            }
            PendingRomClear::Exe45 | PendingRomClear::ExeGp => {
                let title = if kind == PendingRomClear::Exe45 { EXE45 } else { EXEGP };
                if shell.settings.extra_gba_roms.remove(title.code).is_some() {
                    shell.games.clear_extra_gba(title);
                    shell.save_settings();
                    shell.sync_menu_bgm();
                    self.show(shell);
                }
            }
            PendingRomClear::ExeN1B => {
                if shell.settings.exen1b_rom.take().is_some() {
                    shell.games.clear_exen1b();
                    shell.save_settings();
                    shell.sync_menu_bgm();
                    self.show(shell);
                }
            }
            PendingRomClear::Doja(game) => {
                shell.settings.doja_sp.remove(game.id());
                shell.games.configure_doja(game, None);
                if shell.game() == Some(game.id()) && shell.games.extra_sound(game.id()).is_none() {
                    shell.leave_removed_pon();
                }
                shell.save_settings();
                Self::refresh_doja_bgm(shell, game);
                self.show(shell);
            }
            PendingRomClear::ExeWs => {
                if shell.settings.exews_rom.take().is_some() {
                    shell.games.clear_exews();
                    shell.save_settings();
                    shell.sync_menu_bgm();
                    self.show(shell);
                }
            }
            PendingRomClear::ExeTm => {
                if let Some(prev) = shell.settings.exetm_rom.take() {
                    let prev_managed = std::mem::take(&mut shell.settings.exetm_rom_managed);
                    shell.games.clear_exetm();
                    shell.sound.stop_preview();
                    shell.sync_menu_bgm();
                    if shell.try_save_settings().is_ok() && is_owned_exetm_pack(&prev, prev_managed) {
                        let _ = saito_files::remove_stowed(&resolve_exetm_path(&prev));
                    }
                    self.show(shell);
                }
            }
            PendingRomClear::Exe5Ds => {
                if let Some(prev) = shell.settings.exe5ds_rom.take() {
                    if is_managed_exe5ds_copy(&prev) {
                        let _ = std::fs::remove_file(&prev);
                    }
                }
                shell.save_settings();
                saito_extract::nds::set_exe5ds_rom_path(None);
                shell.games.reload_where(|id| saito_match::capabilities::for_game(id).ds_shout_toggle);
                self.show(shell);
            }
        }
    }

    fn toggle_mic_test(&mut self, shell: &mut Shell) {
        let next = !self.test_mic.is_armed();
        self.test_last_tier = 0;
        self.mic_probe_error = None;
        if next {
            crate::mic_permission::reset_attempt();
        }
        self.test_mic.set_armed(next);
        if next && !self.test_mic.is_active() && !self.test_mic.is_pending_permission() {
            // Keep error visible, but disarm so the button returns to idle state.
            let err = self.test_mic.error().unwrap_or_default().to_string();
            if !err.is_empty() {
                crate::errors::log("starting microphone test", &err);
                self.mic_probe_error = Some(err.clone());
            }
            self.test_mic.set_armed(false);
            let ui = shell.ui();
            let view = ui.global::<SettingsView>();
            view.set_mic_testing(false);
            view.set_mic_level(0.0);
            view.set_mic_tier(0);
            view.set_mic_last_tier(0);
            view.set_mic_error(err.into());
            shell.sound.play(Cue::Refused);
            return;
        }
        self.sync_mic_test_ui(shell);
    }

    fn stop_mic_test(&mut self, shell: &Shell) {
        self.test_mic.set_armed(false);
        self.test_last_tier = 0;
        self.sync_mic_test_ui(shell);
    }

    fn sync_mic_test_ui(&self, shell: &Shell) {
        let ui = shell.ui();
        let view = ui.global::<SettingsView>();
        let active = self.test_mic.is_active();
        let testing = active || self.test_mic.is_pending_permission();
        let sens = shell.settings.mic_sensitivity;
        let scaled = if active { (self.test_mic.level() * sens).clamp(0.0, 1.0) } else { 0.0 };
        view.set_mic_testing(testing);
        view.set_mic_level(scaled);
        view.set_mic_tier(if active { self.test_mic.current_tier(sens) as i32 } else { 0 });
        view.set_mic_last_tier(self.test_last_tier as i32);
        let err = self.test_mic.error().or(self.mic_probe_error.as_deref()).unwrap_or_default();
        view.set_mic_error(err.into());
    }

    fn show_abd_stats(&self, shell: &Shell) {
        let ui = shell.ui();
        let view = ui.global::<SettingsView>();
        let records = crate::abd_stats::load_all();
        let (total, gba, lc, nds) = crate::abd_stats::counts_summary(&records);
        view.set_abd_stats_format(self.abd_format.as_index());
        view.set_abd_stats_has_records(total > 0);
        let summary = if total == 0 {
            view.get_abd_stats_empty()
        } else {
            view.invoke_abd_stats_note(total as i32, gba as i32, lc as i32, nds as i32)
        };
        view.set_abd_stats_summary(summary);
    }

    fn menu_bgm_options(shell: &Shell) -> Vec<Option<String>> {
        std::iter::once(None)
            .chain(
                crate::music::catalog(&shell.games)
                    .into_iter()
                    .filter(|e| e.looping)
                    .map(|e| Some(e.key)),
            )
            .collect()
    }

    fn pick_menu_bgm(&mut self, shell: &mut Shell, id: &str) {
        let options = Self::menu_bgm_options(shell);
        let default_label = shell.ui().global::<SettingsView>().get_menu_bgm_default().to_string();
        let labels: Vec<String> = options
            .iter()
            .map(|opt| match opt.as_deref().and_then(crate::music::parse_track_key) {
                Some((g, s)) => crate::music::track_full_name(g, s),
                None => default_label.clone(),
            })
            .collect();
        let active_game = shell.game().unwrap_or(DEFAULT_GAME);
        let cur = shell.settings.menu_bgm_for(active_game);
        let chosen = options.iter().position(|o| o.as_deref() == cur).unwrap_or(0);
        self.menu_bgm_picker = Some((active_game.to_owned(), options));
        shell.pick(id, 0, labels, chosen);
    }

    fn set_menu_bgm_choice(&mut self, shell: &mut Shell, choice: i32) {
        let Some((active_game, options)) = self.menu_bgm_picker.take() else { return };
        if active_game != shell.game().unwrap_or(DEFAULT_GAME) {
            return;
        }
        if let Some(picked) = options.get(choice as usize) {
            shell.settings.set_menu_bgm_for(&active_game, picked.clone());
            shell.save_settings();
            shell.sync_menu_bgm();
            show_menu_bgm(shell);
        }
    }

    fn step_menu_bgm(&mut self, shell: &mut Shell, by: i32) {
        let options = Self::menu_bgm_options(shell);
        let active_game = shell.game().unwrap_or(DEFAULT_GAME).to_string();
        let cur_key = shell.settings.menu_bgm_for(&active_game);
        let cur = options.iter().position(|o| o.as_deref() == cur_key).unwrap_or(0);
        let next = (cur as i32 + by).rem_euclid(options.len() as i32) as usize;
        shell.settings.set_menu_bgm_for(&active_game, options[next].clone());
        shell.save_settings();
        shell.sync_menu_bgm();
        show_menu_bgm(shell);
    }

    fn set_favorite_battle_bgm(&mut self, shell: &mut Shell, mode: FavoriteBgmMode) {
        shell.settings.favorite_battle_bgm = mode;
        shell.save_settings();
        self.show(shell);
    }

    fn export_abd_stats(&self, shell: &mut Shell) {
        let fmt = self.abd_format;
        let kind = shell.ui().global::<SettingsView>().get_abd_stats_files().to_string();
        let Some(path) = shell.choose_save(&kind, &[fmt.extension()], fmt.default_filename()) else { return };
        match crate::abd_stats::export_to(&path, fmt) {
            Ok(_) => shell.saved(&path),
            Err(why) => {
                crate::errors::log("exporting ABD usage stats", &why);
                shell.fail(crate::errors::UserError::Other);
            }
        }
    }

    fn pick_migration_target(&mut self, shell: &mut Shell, kind: MigrationKind) {
        #[cfg(gp_editor)]
        if shell.gp_blocks_restart() {
            return;
        }
        if self.running_migration.is_some() {
            shell.sound.play(Cue::Refused);
            return;
        }
        let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
        self.picked_migration = Some(slot.clone());
        saito_dialogs::open_folder(&[], move |picked| {
            if let Some(dir) = picked {
                *slot.borrow_mut() = Some((kind, dir));
            }
        });
    }

    fn show_migration_error(&self, shell: &mut Shell, err: &crate::storage::MigrationError) {
        let ui = shell.ui();
        let view = ui.global::<SettingsView>();
        let title = view.get_migrate_err_title().to_string();
        let message = match err {
            crate::storage::MigrationError::SameFolder => view.get_migrate_err_same().to_string(),
            crate::storage::MigrationError::InsideCurrent | crate::storage::MigrationError::ContainsCurrent => {
                view.get_migrate_err_nested().to_string()
            }
            crate::storage::MigrationError::ProtectedFolder => view.get_migrate_err_protected().to_string(),
            crate::storage::MigrationError::NotWritable(_) | crate::storage::MigrationError::NotAbsolute => {
                view.get_migrate_err_writable().to_string()
            }
            _ => view.get_migrate_err_copy().to_string(),
        };
        let ok = ui.global::<saito_ui::Errors>().invoke_ok().to_string();
        shell.sound.play(Cue::Refused);
        shell.ask(crate::shell::Dialog {
            tag: "migrate.error",
            title,
            message,
            buttons: vec![crate::shell::button(&ok, saito_ui::ButtonKind::Main)],
            focus: 0,
            cancel: 0,
        });
    }

    fn start_migration(&mut self, shell: &mut Shell) {
        // The folder picker is asynchronous. Recheck before starting the worker.
        #[cfg(gp_editor)]
        if shell.gp_blocks_restart() {
            self.pending_migration = None;
            return;
        }
        let Some(pending) = self.pending_migration.as_ref() else { return };
        let kind = pending.kind;
        let source = pending.source.clone();
        let target = pending.target.clone();
        let default_dir = crate::paths::default_data();
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new().name("saito-migrate".into()).spawn(move || {
            let result = match kind {
                MigrationKind::Data => crate::storage::migrate_data_folder(&source, &target, &default_dir, |p| {
                    let _ = tx.send(MigrationEvent::Progress(p.fraction()));
                }),
                MigrationKind::Install => crate::storage::migrate_windows_install(&source, &target, |p| {
                    let _ = tx.send(MigrationEvent::Progress(p.fraction()));
                }),
            };
            let _ = tx.send(MigrationEvent::Done(result));
        });
        match spawned {
            Ok(_) => {
                self.running_migration = Some(rx);
                let ui = shell.ui();
                let view = ui.global::<SettingsView>();
                let (title, message) = match kind {
                    MigrationKind::Data => (
                        view.get_migrate_data_title().to_string(),
                        view.get_migrate_data_progress().to_string(),
                    ),
                    MigrationKind::Install => (
                        view.get_migrate_install_title().to_string(),
                        view.get_migrate_install_progress().to_string(),
                    ),
                };
                shell.ask(crate::shell::Dialog {
                    tag: "migrate.progress",
                    title,
                    message,
                    buttons: Vec::new(),
                    focus: 0,
                    cancel: 0,
                });
                let shell_ui = ui.global::<saito_ui::Shell>();
                shell_ui.set_dialog_bar(true);
                shell_ui.set_dialog_progress(0.0);
                self.show(shell);
            }
            Err(why) => {
                crate::errors::log("starting folder migration", &why);
                self.pending_migration = None;
                self.show_migration_error(shell, &crate::storage::MigrationError::CopyFailed(why.to_string()));
            }
        }
    }

    fn poll_migration(&mut self, shell: &mut Shell, shown: bool) {
        let picked = self.picked_migration.as_ref().and_then(|slot| slot.borrow_mut().take());
        if let Some((kind, picked)) = picked {
            self.picked_migration = None;
            let source = match kind {
                MigrationKind::Data => crate::paths::data(),
                MigrationKind::Install => match crate::storage::detect_windows_install_root() {
                    Some(root) => root,
                    None => {
                        self.show_migration_error(shell, &crate::storage::MigrationError::InstallNotDetected);
                        return;
                    }
                },
            };
            let target = crate::storage::resolve_subfolder_target(&picked);
            if let Err(err) = crate::storage::validate_target_dir(&source, &target) {
                crate::errors::log("validating migration target", &err);
                self.show_migration_error(shell, &err);
                return;
            }
            self.pending_migration = Some(PendingMigration { kind, source: source.clone(), target: target.clone() });
            let ui = shell.ui();
            let view = ui.global::<SettingsView>();
            let old_s = source.display().to_string();
            let new_s = target.display().to_string();
            let (title, message) = match kind {
                MigrationKind::Data => (
                    view.get_migrate_data_title().to_string(),
                    view.invoke_migrate_data_confirm(old_s.into(), new_s.into()).to_string(),
                ),
                MigrationKind::Install => (
                    view.get_migrate_install_title().to_string(),
                    view.invoke_migrate_install_confirm(old_s.into(), new_s.into()).to_string(),
                ),
            };
            let cancel_txt = view.get_migrate_btn_cancel().to_string();
            let move_txt = view.get_migrate_btn_move().to_string();
            shell.ask(crate::shell::Dialog {
                tag: "migrate.confirm",
                title,
                message,
                buttons: vec![
                    crate::shell::button(&cancel_txt, saito_ui::ButtonKind::Normal),
                    crate::shell::button(&move_txt, saito_ui::ButtonKind::Main),
                ],
                focus: 1,
                cancel: 0,
            });
        }

        let Some(rx) = &self.running_migration else { return };
        let mut finished = None;
        loop {
            match rx.try_recv() {
                Ok(MigrationEvent::Progress(frac)) => {
                    let ui = shell.ui();
                    let shell_ui = ui.global::<saito_ui::Shell>();
                    shell_ui.set_dialog_bar(true);
                    shell_ui.set_dialog_progress(frac);
                }
                Ok(MigrationEvent::Done(res)) => {
                    finished = Some(res);
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    finished = Some(Err(crate::storage::MigrationError::CopyFailed("worker disconnected".into())));
                    break;
                }
            }
        }
        let Some(result) = finished else { return };
        self.running_migration = None;
        shell.close_dialog();
        if shown {
            self.show(shell);
        }
        match result {
            Ok(_) => {
                let Some(pending) = self.pending_migration.as_ref() else { return };
                let ui = shell.ui();
                let view = ui.global::<SettingsView>();
                let old_s = pending.source.display().to_string();
                let new_s = pending.target.display().to_string();
                let (title, message) = match pending.kind {
                    MigrationKind::Data => (
                        view.get_migrate_data_done_title().to_string(),
                        view.invoke_migrate_data_done(old_s.into(), new_s.into()).to_string(),
                    ),
                    MigrationKind::Install => (
                        view.get_migrate_install_done_title().to_string(),
                        view.invoke_migrate_install_done(old_s.into(), new_s.into()).to_string(),
                    ),
                };
                let keep_txt = view.get_migrate_btn_keep_restart().to_string();
                let del_txt = view.get_migrate_btn_delete_restart().to_string();
                shell.sound.play(Cue::Pick);
                shell.ask(crate::shell::Dialog {
                    tag: "migrate.done",
                    title,
                    message,
                    buttons: vec![
                        crate::shell::button(&keep_txt, saito_ui::ButtonKind::Normal),
                        crate::shell::button(&del_txt, saito_ui::ButtonKind::Main),
                    ],
                    focus: 1,
                    cancel: 0,
                });
            }
            Err(err) => {
                crate::errors::log("migrating folder", &err);
                self.pending_migration = None;
                self.show_migration_error(shell, &err);
            }
        }
    }
    fn identity_busy(&self) -> bool {
        self.name_check.is_some() || self.code_action.is_some() || self.name_release.is_some()
    }

    fn has_registered_code(&self, shell: &Shell) -> bool {
        shell.has_registered_recovery_code_for_current_server()
    }

    fn sync_recovery_ui(&self, shell: &Shell) {
        let ui = shell.ui();
        let view = ui.global::<SettingsView>();
        let has_code = self.has_registered_code(shell);
        let revealed = has_code && self.code_revealed;
        let display = if !has_code {
            String::new()
        } else if revealed {
            shell.settings.name_recovery_code.clone()
        } else {
            crate::moderation::mask_recovery_code(&shell.settings.name_recovery_code)
        };
        view.set_has_recovery_code(has_code);
        view.set_recovery_revealed(revealed);
        view.set_recovery_importing(self.code_importing);
        view.set_recovery_busy(self.identity_busy());
        view.set_recovery_error(self.code_error);
        view.set_recovery_display(display.into());
        view.set_recovery_note(self.code_note.as_str().into());
        view.set_recovery_import_draft(self.code_import_draft.as_str().into());
    }

    fn maybe_reconcile_pending_rotation(&mut self, shell: &Shell) {
        if self.identity_busy() || shell.settings.name_recovery_pending.is_empty() {
            return;
        }
        let Some(base) = crate::replays::feed::server_http_base(&shell.settings.signaling_server) else {
            return;
        };
        let Some(origin) = crate::moderation::registry_origin(&base) else {
            return;
        };
        if !shell.settings.name_recovery_origin.is_empty() && shell.settings.name_recovery_origin != origin {
            return;
        }
        let pending_code = shell.settings.name_recovery_pending.clone();
        let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
        let slot_bg = slot.clone();
        let code_bg = pending_code.clone();
        self.code_action = Some((RecoveryPendingKind::Reconcile { pending_code, origin }, slot));
        let _ = slint::spawn_local(async move {
            let outcome = crate::moderation::restore_name_online(&base, &code_bg).await;
            *slot_bg.borrow_mut() = Some(outcome);
        });
    }

    fn start_recovery_restore(&mut self, shell: &mut Shell) {
        if self.identity_busy() {
            shell.sound.play(Cue::Refused);
            return;
        }
        let ui = shell.ui();
        let view = ui.global::<SettingsView>();
        let Some(canonical) = crate::moderation::canonicalize_recovery_code(&self.code_import_draft) else {
            self.code_error = true;
            self.code_note = view.get_recovery_invalid_text().to_string();
            self.sync_recovery_ui(shell);
            shell.sound.play(Cue::Refused);
            return;
        };
        let Some(base) = crate::replays::feed::server_http_base(&shell.settings.signaling_server) else {
            self.code_error = true;
            self.code_note = view.get_recovery_offline_text().to_string();
            self.sync_recovery_ui(shell);
            shell.sound.play(Cue::Refused);
            return;
        };
        let Some(origin) = crate::moderation::registry_origin(&base) else {
            self.code_error = true;
            self.code_note = view.get_recovery_offline_text().to_string();
            self.sync_recovery_ui(shell);
            shell.sound.play(Cue::Refused);
            return;
        };
        self.code_error = false;
        self.code_note = view.get_recovery_checking_text().to_string();
        let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
        let slot_bg = slot.clone();
        let code_bg = canonical.clone();
        self.code_action = Some((RecoveryPendingKind::Restore { code: canonical, origin }, slot));
        self.sync_recovery_ui(shell);
        let _ = slint::spawn_local(async move {
            let outcome = crate::moderation::restore_name_online(&base, &code_bg).await;
            *slot_bg.borrow_mut() = Some(outcome);
        });
    }

    fn start_recovery_rotate(&mut self, shell: &mut Shell) {
        if self.identity_busy() || !self.has_registered_code(shell) {
            shell.sound.play(Cue::Refused);
            return;
        }
        let ui = shell.ui();
        let view = ui.global::<SettingsView>();
        let Some(base) = crate::replays::feed::server_http_base(&shell.settings.signaling_server) else {
            self.code_error = true;
            self.code_note = view.get_recovery_offline_text().to_string();
            self.sync_recovery_ui(shell);
            shell.sound.play(Cue::Refused);
            return;
        };
        let Some(origin) = crate::moderation::registry_origin(&base) else {
            self.code_error = true;
            self.code_note = view.get_recovery_offline_text().to_string();
            self.sync_recovery_ui(shell);
            shell.sound.play(Cue::Refused);
            return;
        };
        let old_code = shell.settings.name_recovery_code.clone();
        let mut new_code = match crate::moderation::generate_recovery_code() {
            Ok(code) => code,
            Err(why) => {
                crate::errors::log("generating replacement ID recovery code", &why);
                self.code_error = true;
                self.code_note = view.get_recovery_offline_text().to_string();
                self.sync_recovery_ui(shell);
                shell.sound.play(Cue::Refused);
                return;
            }
        };
        if new_code == old_code {
            let Ok(retry) = crate::moderation::generate_recovery_code() else {
                self.code_error = true;
                self.code_note = view.get_recovery_offline_text().to_string();
                self.sync_recovery_ui(shell);
                shell.sound.play(Cue::Refused);
                return;
            };
            new_code = retry;
        }
        // Durably persist the replacement code BEFORE calling /api/name/rotate so an interrupted rotation can recover.
        shell.set_pending_recovery_rotation(&new_code);
        self.code_error = false;
        self.code_note = view.get_recovery_checking_text().to_string();
        let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
        let slot_bg = slot.clone();
        let new_code_bg = new_code.clone();
        self.code_action = Some((RecoveryPendingKind::Rotate { new_code, origin }, slot));
        self.sync_recovery_ui(shell);
        let _ = slint::spawn_local(async move {
            let outcome = crate::moderation::rotate_recovery_code_online(&base, &old_code, &new_code_bg).await;
            *slot_bg.borrow_mut() = Some(outcome);
        });
    }
}

impl Screen for Settings {
    fn main(&self) -> &'static str {
        "set.name"
    }

    fn show(&mut self, shell: &mut Shell) {
        show_values(shell, &self.binding);
        let ui = shell.ui();
        let view = ui.global::<SettingsView>();
        view.set_nearby_target(self.nearby_target.as_str().into());
        view.set_importing_hd_art(self.importing_hd_art.is_some());
        view.set_migration_busy(self.running_migration.is_some());
        self.sync_mic_test_ui(shell);
        self.maybe_reconcile_pending_rotation(shell);
        self.sync_recovery_ui(shell);
        self.show_abd_stats(shell);
        self.sync_search(shell);
        if self.about.is_open() {
            self.about.show(shell);
        }
        if self.music.is_open() {
            self.music.show(shell);
        }
    }

    fn hide(&mut self, shell: &mut Shell) {
        self.stop_mic_test(shell);
        self.binding.stop(shell);
        self.close_touch_editor(shell);
        // (Shown again, Settings show their page, the focus on SHOW LICENSES.)
        if self.about.is_open() {
            self.about.close(shell);
        }
        if self.music.is_open() {
            self.music.close(shell);
        }
        self.code_revealed = false;
        self.code_importing = false;
        self.code_import_draft.clear();
        self.code_error = false;
        self.code_note.clear();
        self.pending_rom_clear = None;
        self.clear_search(shell);
        shell.ui().global::<SettingsView>().set_group(0);
    }

    fn activate(&mut self, shell: &mut Shell, id: &str, index: i32) {
        if self.touch_editor {
            return;
        }
        if self.about.is_open() {
            return self.about.activate(shell, id, index);
        }
        if self.music.is_open() {
            return self.music.activate(shell, id, index);
        }
        mark_group(shell, id);
        match id {
            "group" => self.jump_to_group(shell, index, true),
            "set.search-clear" => {
                self.clear_search(shell);
                shell.nav.focus("set.search", 0);
            }
            "set.name-code.toggle" => {
                if self.has_registered_code(shell) {
                    self.code_revealed = !self.code_revealed;
                    self.code_error = false;
                    self.code_note.clear();
                    self.sync_recovery_ui(shell);
                    shell.sound.play(Cue::Pick);
                }
            }
            "set.name-code.copy" => {
                if self.has_registered_code(shell) {
                    shell.copy(&shell.settings.name_recovery_code);
                    let ui = shell.ui();
                    let view = ui.global::<SettingsView>();
                    self.code_error = false;
                    self.code_note = view.get_recovery_copied_text().to_string();
                    self.sync_recovery_ui(shell);
                    shell.sound.play(Cue::Pick);
                }
            }
            "set.name-code.import" => {
                if self.identity_busy() {
                    shell.sound.play(Cue::Refused);
                    return;
                }
                self.code_importing = true;
                self.code_revealed = false;
                self.code_import_draft.clear();
                self.code_error = false;
                self.code_note.clear();
                self.sync_recovery_ui(shell);
                let ui = shell.ui();
                shell.nav.focus_editing(&ui, "set.name-code.input", 0);
                shell.sound.play(Cue::Pick);
            }
            "set.name-code.apply" => self.start_recovery_restore(shell),
            "set.name-code.cancel" => {
                if self.identity_busy() {
                    shell.sound.play(Cue::Refused);
                    return;
                }
                self.code_importing = false;
                self.code_import_draft.clear();
                self.code_error = false;
                self.code_note.clear();
                self.sync_recovery_ui(shell);
                shell.nav.focus("set.name-code.import", 0);
                shell.sound.play(Cue::Pick);
            }
            "set.name-code.rotate" => {
                if self.has_registered_code(shell) && !self.identity_busy() {
                    let ui = shell.ui();
                    let view = ui.global::<SettingsView>();
                    let title = view.get_recovery_rotate_title().to_string();
                    let message = view.get_recovery_rotate_body().to_string();
                    let cancel_txt = view.get_recovery_rotate_cancel().to_string();
                    let confirm_txt = view.get_recovery_rotate_confirm().to_string();
                    shell.ask(crate::shell::Dialog {
                        tag: "name-code.rotate",
                        title,
                        message,
                        buttons: vec![
                            crate::shell::button(&cancel_txt, saito_ui::ButtonKind::Normal),
                            crate::shell::button(&confirm_txt, saito_ui::ButtonKind::Main),
                        ],
                        focus: 0,
                        cancel: 0,
                    });
                }
            }
            "set.language" => pick_language(shell, id),
            "set.ui-theme" if shell.custom_themes_allowed => pick_ui_theme(shell, id),
            "set.ui-theme-import" if shell.custom_themes_allowed => {
                shell.choose_files("saito theme (*.saitotheme)", &[crate::themes::EXTENSION], "ui-theme");
            }
            "set.ui-color" => open_ui_color_dialog(shell),
            "set.animated-backdrop" => {
                shell.set_animated_backdrop(!shell.settings.animated_backdrop);
                self.show(shell);
            }
            "set.animated-backdrop-in-battle" => {
                shell.set_animated_backdrop_in_battle(!shell.settings.animated_backdrop_in_battle);
                self.show(shell);
            }
            "set.picture" => pick_picture_size(shell, id),
            "set.fullscreen" => {
                set_full_screen(shell, !shell.settings.full_screen);
                self.show(shell);
            }
            "set.status-bar" => {
                shell.set_hide_landscape_status_bar(!shell.settings.hide_landscape_status_bar);
                self.show(shell);
            }
            "set.orientation" => pick_screen_orientation(shell, id),
            "set.motion" => self.set_reduce_motion(shell, !shell.reduces_motion()),
            "set.performance-mode" => {
                shell.set_performance_mode(!shell.settings.performance_mode);
                self.show(shell);
            }
            "set.updates" => self.set_check_updates(shell, !shell.settings.check_updates),
            "set.preload-games" => {
                let next = PreloadGamesPref::from_index(shell.settings.preload_games.as_index() as i32 + 1);
                shell.set_preload_games(next);
                self.show(shell);
            }
            "set.search-fuzzy" => {
                shell.set_search_fuzzy_multilang(!shell.settings.search_fuzzy_multilang);
                self.show(shell);
            }
            "set.search-desc" => {
                shell.set_search_match_description(!shell.settings.search_match_description);
                self.show(shell);
            }
            "set.folder-merge-codes" => {
                shell.set_folder_merge_codes(!shell.settings.folder_merge_codes);
                self.show(shell);
            }
            "set.auto-upload" => {
                shell.settings.auto_upload_replays = !shell.settings.auto_upload_replays;
                shell.save_settings();
                self.show(shell);
            }
            "set.check-now" => {
                shell.games.download(true);
                shell.check_updates_now(true);
            }
            "set.reduce-flashes" | "set.hide-aura-number" | "set.sync-dark-buster-arm" | "set.classic-deletion-firework" | "set.same-opponent-colors" | "set.left-align-chip-names" | "set.text" | "set.hud" | "set.smooth" | "set.fill" | "set.hd-chip-art" => self.set_enhancement(shell, id, None),
            "set.exe3-hud-style" => {
                let next = Exe3HudStylePref::from_index(shell.settings.exe3_hud_style.as_index() as i32 + 1);
                set_exe3_hud_style(shell, next);
                self.show(shell);
            }
            "set.opponent-hp-position" => {
                let next = OpponentHpPositionPref::from_index(shell.settings.opponent_hp_position.as_index() as i32 + 1);
                set_opponent_hp_position(shell, next);
                self.show(shell);
            }
            "set.opponent-name-display" => {
                let next = OpponentNameDisplayPref::from_index(shell.settings.opponent_name_display.as_index() as i32 + 1);
                set_opponent_name_display(shell, next);
                self.show(shell);
            }
            "set.tournament-intro-color" => open_tournament_color_dialog(shell),
            "set.hd-chip-art-import" => {
                if self.importing_hd_art.is_none() {
                    shell.choose_files("vol1.dat / vol2.dat / exe6.dat / exe6f.dat", &["dat"], "hd-art");
                }
            }
            "set.oss-rom-clear" => self.ask_clear_rom(shell, PendingRomClear::Oss),
            "set.exe45-rom" => shell.choose_files(EXE45.label, &["gba"], "exe45-rom"),
            "set.exegp-rom" => shell.choose_files(EXEGP.label, &["gba"], "exegp-rom"),
            "set.exen1b-rom" => shell.choose_files(EXEN1B.label, &["wsc"], "exen1b-rom"),
            "set.exetm-rom" => shell.choose_files(EXETM.label, &["rvz", "iso", "gcm", "zip", "gcnbgm"], "exetm-rom"),
            "set.exews-rom" => shell.choose_files(EXEWS.label, &["wsc"], "exews-rom"),
            "set.pon-sp" => shell.choose_files("EXEPoN (.sp)", &["sp"], "pon-sp"),
            "set.lon-sp" => shell.choose_files("EXELoN (.sp)", &["sp"], "lon-sp"),
            "set.pon-sp-clear" => self.ask_clear_rom(shell, PendingRomClear::Doja(Doja::Pon)),
            "set.lon-sp-clear" => self.ask_clear_rom(shell, PendingRomClear::Doja(Doja::Lon)),
            "set.exe45-rom-clear" => self.ask_clear_rom(shell, PendingRomClear::Exe45),
            "set.exegp-rom-clear" => self.ask_clear_rom(shell, PendingRomClear::ExeGp),
            "set.exen1b-rom-clear" => self.ask_clear_rom(shell, PendingRomClear::ExeN1B),
            "set.exetm-rom-clear" => self.ask_clear_rom(shell, PendingRomClear::ExeTm),
            "set.exews-rom-clear" => self.ask_clear_rom(shell, PendingRomClear::ExeWs),
            "set.exe5ds-rom" => {
                shell.choose_files("EXE5DS / BN5DS ROM (*.nds)", &["nds"], "exe5ds-rom");
            }
            "set.exe5ds-rom-clear" => self.ask_clear_rom(shell, PendingRomClear::Exe5Ds),
            "set.music-mute" => self.toggle_mute(shell, true),
            "set.effects-mute" => self.toggle_mute(shell, false),
            "set.exe4-cut-in-sfx" => {
                shell.settings.exe4_cut_in_sfx = !shell.settings.exe4_cut_in_sfx;
                saito_frontend::session::set_exe4_cut_in_sfx(shell.settings.exe4_cut_in_sfx);
                shell.save_settings();
                self.show(shell);
            }
            "set.exe45-navi-bgm" => {
                shell.settings.exe45_navi_bgm = !shell.settings.exe45_navi_bgm;
                shell.save_settings();
                self.show(shell);
            }
            "set.exe5ds-music" => {
                shell.settings.exe5ds_music = !shell.settings.exe5ds_music;
                crate::music::set_prefer_ds_music(shell.settings.exe5ds_music);
                shell.save_settings();
                self.show(shell);
            }
            "set.exe5ds-voices" => {
                shell.settings.exe5ds_voices = !shell.settings.exe5ds_voices;
                saito_frontend::ds_voices::set_enabled(shell.settings.exe5ds_voices);
                shell.save_settings();
                self.show(shell);
            }
            "set.oss-voices" => {
                shell.settings.oss_voices = !shell.settings.oss_voices;
                saito_frontend::ds_voices::set_oss_enabled(shell.settings.oss_voices);
                shell.save_settings();
                self.show(shell);
            }
            "set.music-library" => {
                shell.nav.focus(id, 0);
                self.music.open(shell);
            }
            "set.favorite-bgm" => {
                let next = FavoriteBgmMode::from_index(shell.settings.favorite_battle_bgm.as_index() as i32 + 1);
                self.set_favorite_battle_bgm(shell, next);
            }
            "set.menu-bgm" => self.pick_menu_bgm(shell, id),
            "set.mic-shout" => self.set_mic_shout_enabled(shell, !shell.settings.mic_shout_enabled),
            "set.mic-test" => self.toggle_mic_test(shell),
            "set.quick-shout-tier" => {
                let next = (shell.settings.quick_shout_tier % 3) + 1;
                self.set_quick_shout_tier(shell, next);
            }
            "set.key" | "set.button" => self.binding.ask(shell, index, id == "set.button"),
            "set.reset" => self.ask_reset_controls(shell),
            "set.show-back-special" => self.set_show_back_special(shell, !shell.settings.show_back_special),
            "set.oss-shield-shortcut" => {
                shell.settings.oss_shield_shortcut = !shell.settings.oss_shield_shortcut;
                shell.save_settings();
                self.show(shell);
            }
            "set.keyboard-only" => {
                set_keyboard_only_custom(shell, !shell.settings.keyboard_only_custom);
                self.show(shell);
            }
            "set.input-display" => {
                let next = crate::settings::InputDisplayPref::from_index(shell.settings.input_display.as_index() as i32 + 1);
                set_input_display(shell, next);
                self.show(shell);
            }
            "set.modern-mode" => {
                shell.settings.modern_enabled = !shell.settings.modern_enabled;
                shell.save_settings();
                self.show(shell);
            }
            "set.modern-preset" => pick_modern_preset(shell, id, index),
            "set.landscape-pad" => {
                shell.set_landscape_touch_pad(!shell.settings.landscape_touch_pad);
                self.show(shell);
            }
            "set.touch-layout" => {
                shell.nav.focus(id, 0);
                self.open_touch_editor(shell);
            }
            "set.folder" => show_folder(&crate::paths::data()),
            "set.folder-move" => self.pick_migration_target(shell, MigrationKind::Data),
            "set.install-folder" => {
                if let Some(root) = crate::storage::detect_windows_install_root() {
                    show_folder(&root);
                }
            }
            "set.install-move" => self.pick_migration_target(shell, MigrationKind::Install),
            "set.abd-format" => {
                self.abd_format = crate::abd_stats::AbdExportFormat::from_index((self.abd_format.as_index() + 1) % 3);
                self.show_abd_stats(shell);
            }
            "set.abd-export" => self.export_abd_stats(shell),
            "set.nearby.send" => self.try_send_nearby(shell),
            "set.about" => {
                shell.nav.focus(id, 0);
                self.about.open(shell);
            }
            _ => {}
        }
    }

    fn step(&mut self, shell: &mut Shell, id: &str, index: i32, by: i32) {
        if self.music.is_open() {
            return self.music.step(shell, id, index, by);
        }
        mark_group(shell, id);
        match id {
            "set.language" => set_language(shell, crate::lang::step(shell.i18n.code, by)),
            "set.ui-theme" if shell.custom_themes_allowed => {
                step_ui_theme(shell, by);
                self.show(shell);
            }
            "set.ui-color" => {
                step_ui_color(shell, by);
                self.show(shell);
            }
            "set.animated-backdrop" => {
                shell.set_animated_backdrop(by > 0);
                self.show(shell);
            }
            "set.animated-backdrop-in-battle" => {
                shell.set_animated_backdrop_in_battle(by > 0);
                self.show(shell);
            }
            "set.picture" => {
                step_picture_size(shell, by);
                self.show(shell);
            }
            "set.fullscreen" => {
                set_full_screen(shell, by > 0);
                self.show(shell);
            }
            "set.status-bar" => {
                shell.set_hide_landscape_status_bar(by > 0);
                self.show(shell);
            }
            "set.orientation" => {
                step_screen_orientation(shell, by);
                self.show(shell);
            }
            "set.motion" => self.set_reduce_motion(shell, by > 0),
            "set.performance-mode" => {
                shell.set_performance_mode(by > 0);
                self.show(shell);
            }
            "set.updates" => self.set_check_updates(shell, by > 0),
            "set.preload-games" => {
                let next = PreloadGamesPref::from_index(shell.settings.preload_games.as_index() as i32 + by);
                shell.set_preload_games(next);
                self.show(shell);
            }
            "set.search-fuzzy" => {
                shell.set_search_fuzzy_multilang(by > 0);
                self.show(shell);
            }
            "set.search-desc" => {
                shell.set_search_match_description(by > 0);
                self.show(shell);
            }
            "set.folder-merge-codes" => {
                shell.set_folder_merge_codes(by > 0);
                self.show(shell);
            }
            "set.auto-upload" => {
                shell.settings.auto_upload_replays = by > 0;
                shell.save_settings();
                self.show(shell);
            }
            "set.reduce-flashes" | "set.hide-aura-number" | "set.sync-dark-buster-arm" | "set.classic-deletion-firework" | "set.same-opponent-colors" | "set.left-align-chip-names" | "set.text" | "set.hud" | "set.smooth" | "set.fill" | "set.hd-chip-art" => self.set_enhancement(shell, id, Some(by > 0)),
            "set.exe3-hud-style" => {
                let next = Exe3HudStylePref::from_index(shell.settings.exe3_hud_style.as_index() as i32 + by);
                set_exe3_hud_style(shell, next);
                self.show(shell);
            }
            "set.opponent-hp-position" => {
                let next = OpponentHpPositionPref::from_index(shell.settings.opponent_hp_position.as_index() as i32 + by);
                set_opponent_hp_position(shell, next);
                self.show(shell);
            }
            "set.opponent-name-display" => {
                let next = OpponentNameDisplayPref::from_index(shell.settings.opponent_name_display.as_index() as i32 + by);
                set_opponent_name_display(shell, next);
                self.show(shell);
            }
            "set.music" => self.set_levels(shell, (shell.settings.music as i32 + 5 * by).clamp(0, 100) as u32, shell.settings.effects),
            "set.effects" => {
                self.set_levels(shell, shell.settings.music, (shell.settings.effects as i32 + 5 * by).clamp(0, 100) as u32);
                shell.sound.play(Cue::Cursor);
            }
            "set.exe4-cut-in-sfx" => {
                shell.settings.exe4_cut_in_sfx = by > 0;
                saito_frontend::session::set_exe4_cut_in_sfx(shell.settings.exe4_cut_in_sfx);
                shell.save_settings();
                self.show(shell);
            }
            "set.exe45-navi-bgm" => {
                shell.settings.exe45_navi_bgm = by > 0;
                shell.save_settings();
                self.show(shell);
            }
            "set.exe5ds-music" => {
                shell.settings.exe5ds_music = by > 0;
                crate::music::set_prefer_ds_music(shell.settings.exe5ds_music);
                shell.save_settings();
                self.show(shell);
            }
            "set.exe5ds-voices" => {
                shell.settings.exe5ds_voices = by > 0;
                saito_frontend::ds_voices::set_enabled(shell.settings.exe5ds_voices);
                shell.save_settings();
                self.show(shell);
            }
            "set.oss-voices" => {
                shell.settings.oss_voices = by > 0;
                saito_frontend::ds_voices::set_oss_enabled(shell.settings.oss_voices);
                shell.save_settings();
                self.show(shell);
            }
            "set.favorite-bgm" => {
                let next = FavoriteBgmMode::from_index(shell.settings.favorite_battle_bgm.as_index() as i32 + by);
                self.set_favorite_battle_bgm(shell, next);
            }
            "set.menu-bgm" => self.step_menu_bgm(shell, by),
            "set.mic-shout" => self.set_mic_shout_enabled(shell, by > 0),
            "set.mic-sensitivity" => {
                let cur = (shell.settings.mic_sensitivity * 100.0).round() as i32;
                self.set_mic_sensitivity_pct(shell, cur + 10 * by);
            }
            "set.quick-shout-tier" => {
                let next = (shell.settings.quick_shout_tier as i32 + by).clamp(1, 3) as u8;
                self.set_quick_shout_tier(shell, next);
            }
            "set.delay" => {
                shell.settings.step_input_delay(by);
                shell.save_settings();
                self.show(shell);
            }
            "set.show-back-special" => self.set_show_back_special(shell, by > 0),
            "set.oss-shield-shortcut" => {
                shell.settings.oss_shield_shortcut = by > 0;
                shell.save_settings();
                self.show(shell);
            }
            "set.keyboard-only" => {
                set_keyboard_only_custom(shell, by > 0);
                self.show(shell);
            }
            "set.input-display" => {
                let next = crate::settings::InputDisplayPref::from_index(shell.settings.input_display.as_index() as i32 + by);
                set_input_display(shell, next);
                self.show(shell);
            }
            "set.modern-mode" => {
                shell.settings.modern_enabled = by > 0;
                shell.save_settings();
                self.show(shell);
            }
            "set.modern-preset" => {
                step_modern_preset(shell, index, by);
                self.show(shell);
            }
            "set.landscape-pad" => {
                shell.set_landscape_touch_pad(by > 0);
                self.show(shell);
            }
            "set.abd-format" => {
                self.abd_format = crate::abd_stats::AbdExportFormat::from_index((self.abd_format.as_index() + by).rem_euclid(3));
                self.show_abd_stats(shell);
            }
            _ => {}
        }
    }

    fn choose(&mut self, shell: &mut Shell, id: &str, index: i32, choice: i32) {
        if self.music.is_open() {
            return self.music.choose(shell, id, index, choice);
        }
        mark_group(shell, id);
        match id {
            "set.language" => choose_language(shell, choice),
            "set.ui-theme" if shell.custom_themes_allowed => {
                choose_ui_theme(shell, choice);
                self.show(shell);
            }
            "set.animated-backdrop" => {
                shell.set_animated_backdrop(choice == 1);
                self.show(shell);
            }
            "set.animated-backdrop-in-battle" => {
                shell.set_animated_backdrop_in_battle(choice == 1);
                self.show(shell);
            }
            "set.picture" => {
                set_picture_size(shell, choice.max(0) as u32);
                self.show(shell);
            }
            "set.fullscreen" => {
                set_full_screen(shell, choice == 1);
                self.show(shell);
            }
            "set.status-bar" => {
                shell.set_hide_landscape_status_bar(choice == 1);
                self.show(shell);
            }
            "set.orientation" => {
                shell.set_screen_orientation(ScreenOrientation::from_index(choice));
                self.show(shell);
            }
            "set.motion" => self.set_reduce_motion(shell, choice == 1),
            "set.performance-mode" => {
                shell.set_performance_mode(choice == 1);
                self.show(shell);
            }
            "set.updates" => self.set_check_updates(shell, choice == 1),
            "set.preload-games" => {
                shell.set_preload_games(PreloadGamesPref::from_index(choice));
                self.show(shell);
            }
            "set.search-fuzzy" => {
                shell.set_search_fuzzy_multilang(choice == 1);
                self.show(shell);
            }
            "set.search-desc" => {
                shell.set_search_match_description(choice == 1);
                self.show(shell);
            }
            "set.folder-merge-codes" => {
                shell.set_folder_merge_codes(choice == 1);
                self.show(shell);
            }
            "set.auto-upload" => {
                shell.settings.auto_upload_replays = choice == 1;
                shell.save_settings();
                self.show(shell);
            }
            "set.reduce-flashes" | "set.hide-aura-number" | "set.sync-dark-buster-arm" | "set.classic-deletion-firework" | "set.same-opponent-colors" | "set.left-align-chip-names" | "set.text" | "set.hud" | "set.smooth" | "set.fill" | "set.hd-chip-art" => self.set_enhancement(shell, id, Some(choice == 1)),
            "set.exe3-hud-style" => {
                set_exe3_hud_style(shell, Exe3HudStylePref::from_index(choice));
                self.show(shell);
            }
            "set.opponent-hp-position" => {
                set_opponent_hp_position(shell, OpponentHpPositionPref::from_index(choice));
                self.show(shell);
            }
            "set.opponent-name-display" => {
                set_opponent_name_display(shell, OpponentNameDisplayPref::from_index(choice));
                self.show(shell);
            }
            "set.music" => self.set_levels(shell, choice.clamp(0, 100) as u32, shell.settings.effects),
            "set.effects" => self.set_levels(shell, shell.settings.music, choice.clamp(0, 100) as u32),
            "set.exe4-cut-in-sfx" => {
                shell.settings.exe4_cut_in_sfx = choice == 1;
                saito_frontend::session::set_exe4_cut_in_sfx(shell.settings.exe4_cut_in_sfx);
                shell.save_settings();
                self.show(shell);
            }
            "set.exe45-navi-bgm" => {
                shell.settings.exe45_navi_bgm = choice == 1;
                shell.save_settings();
                self.show(shell);
            }
            "set.exe5ds-music" => {
                shell.settings.exe5ds_music = choice == 1;
                crate::music::set_prefer_ds_music(shell.settings.exe5ds_music);
                shell.save_settings();
                self.show(shell);
            }
            "set.exe5ds-voices" => {
                shell.settings.exe5ds_voices = choice == 1;
                saito_frontend::ds_voices::set_enabled(shell.settings.exe5ds_voices);
                shell.save_settings();
                self.show(shell);
            }
            "set.oss-voices" => {
                shell.settings.oss_voices = choice == 1;
                saito_frontend::ds_voices::set_oss_enabled(shell.settings.oss_voices);
                shell.save_settings();
                self.show(shell);
            }
            "set.favorite-bgm" => self.set_favorite_battle_bgm(shell, FavoriteBgmMode::from_index(choice)),
            "set.menu-bgm" => self.set_menu_bgm_choice(shell, choice),
            "set.mic-shout" => self.set_mic_shout_enabled(shell, choice == 1),
            "set.mic-sensitivity" => self.set_mic_sensitivity_pct(shell, choice),
            "set.quick-shout-tier" => self.set_quick_shout_tier(shell, (choice + 1).clamp(1, 3) as u8),
            "set.show-back-special" => self.set_show_back_special(shell, choice == 1),
            "set.oss-shield-shortcut" => {
                shell.settings.oss_shield_shortcut = choice == 1;
                shell.save_settings();
                self.show(shell);
            }
            "set.keyboard-only" => {
                set_keyboard_only_custom(shell, choice == 1);
                self.show(shell);
            }
            "set.input-display" => {
                set_input_display(shell, crate::settings::InputDisplayPref::from_index(choice));
                self.show(shell);
            }
            "set.modern-mode" => {
                shell.settings.modern_enabled = choice == 1;
                shell.save_settings();
                self.show(shell);
            }
            "set.modern-preset" => {
                choose_modern_preset(shell, index, choice);
                self.show(shell);
            }
            "set.landscape-pad" => {
                shell.set_landscape_touch_pad(choice == 1);
                self.show(shell);
            }
            "set.abd-format" => {
                self.abd_format = crate::abd_stats::AbdExportFormat::from_index(choice);
                self.show_abd_stats(shell);
            }
            _ => {}
        }
    }

    fn edit(&mut self, shell: &mut Shell, id: &str, _index: i32, text: &str, done: bool) {
        mark_group(shell, id);
        let ui = shell.ui();
        let view = ui.global::<SettingsView>();
        match id {
            "set.name" => {
                let name = clean_name(text);
                view.set_name(name.as_str().into());
                if !done {
                    if self.name_error || !self.name_note.is_empty() {
                        self.name_error = false;
                        self.name_note.clear();
                        view.set_name_error(false);
                        view.set_name_note(Default::default());
                    }
                    return;
                }
                let trimmed = name.trim();
                if self.identity_busy() {
                    view.set_name(shell.settings.name.as_str().into());
                    shell.sound.play(Cue::Refused);
                    return;
                }
                if crate::moderation::is_safe_default(trimmed) {
                    if self.has_registered_code(shell) {
                        let Some(base) = crate::replays::feed::server_http_base(&shell.settings.signaling_server) else {
                            self.name_error = true;
                            self.name_note = view.get_name_offline_text().to_string();
                            view.set_name(shell.settings.name.as_str().into());
                            view.set_name_error(true);
                            view.set_name_note(self.name_note.as_str().into());
                            shell.sound.play(Cue::Refused);
                            return;
                        };
                        self.name_error = false;
                        self.name_note = view.get_name_checking_text().to_string();
                        view.set_name(shell.settings.name.as_str().into());
                        view.set_name_error(false);
                        view.set_name_note(self.name_note.as_str().into());
                        let token_bg = shell.settings.name_recovery_code.clone();
                        let expected_name = shell.settings.name.clone();
                        let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
                        let slot_bg = slot.clone();
                        self.name_release = Some(slot);
                        self.sync_recovery_ui(shell);
                        let _ = slint::spawn_local(async move {
                            let res = crate::moderation::release_name_online(&base, &token_bg, &expected_name).await;
                            *slot_bg.borrow_mut() = Some(res);
                        });
                        return;
                    }
                    self.name_error = false;
                    self.name_note.clear();
                    shell.set_name(crate::moderation::DEFAULT_PLAYER_NAME);
                    view.set_name(shell.settings.name.as_str().into());
                    view.set_name_error(false);
                    view.set_name_note(Default::default());
                    self.code_revealed = false;
                    self.code_note.clear();
                    self.sync_recovery_ui(shell);
                    return;
                }
                if trimmed == shell.settings.name && self.has_registered_code(shell) {
                    self.name_error = false;
                    self.name_note.clear();
                    view.set_name(shell.settings.name.as_str().into());
                    view.set_name_error(false);
                    view.set_name_note(Default::default());
                    return;
                }
                if crate::moderation::is_locally_blocked(trimmed) {
                    self.name_error = true;
                    self.name_note = view.get_name_blocked_text().to_string();
                    view.set_name(shell.settings.name.as_str().into());
                    view.set_name_error(true);
                    view.set_name_note(self.name_note.as_str().into());
                    shell.sound.play(Cue::Refused);
                    return;
                }
                let Some(base) = crate::replays::feed::server_http_base(&shell.settings.signaling_server) else {
                    self.name_error = true;
                    self.name_note = view.get_name_offline_text().to_string();
                    view.set_name(shell.settings.name.as_str().into());
                    view.set_name_error(true);
                    view.set_name_note(self.name_note.as_str().into());
                    shell.sound.play(Cue::Refused);
                    return;
                };
                let was_unregistered = !self.has_registered_code(shell);
                let mut claim_token: Option<String> = None;
                let mut claim_origin: Option<String> = None;
                if let Some(origin) = crate::moderation::registry_origin(&base) {
                    match shell.ensure_name_recovery_code_for_origin(&origin) {
                        Ok(Some((token, _))) => {
                            claim_token = Some(token);
                            claim_origin = Some(origin);
                        }
                        Ok(None) => {
                            // Local code belongs to a different server: run moderation-only without disclosing it.
                        }
                        Err(why) => {
                            crate::errors::log("generating ID recovery code", &why);
                            self.name_error = true;
                            self.name_note = view.get_name_offline_text().to_string();
                            view.set_name(shell.settings.name.as_str().into());
                            view.set_name_error(true);
                            view.set_name_note(self.name_note.as_str().into());
                            shell.sound.play(Cue::Refused);
                            return;
                        }
                    }
                }
                self.name_error = false;
                self.name_note = view.get_name_checking_text().to_string();
                view.set_name_error(false);
                view.set_name_note(self.name_note.as_str().into());
                let candidate = trimmed.to_string();
                let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
                let slot_bg = slot.clone();
                let candidate_bg = candidate.clone();
                let token_bg = claim_token.clone();
                self.name_check = Some(PendingNameClaim {
                    token: claim_token,
                    origin: claim_origin,
                    was_unregistered,
                    slot,
                });
                self.sync_recovery_ui(shell);
                let _ = slint::spawn_local(async move {
                    let outcome = match token_bg {
                        Some(tok) => crate::moderation::claim_name_online(&base, &candidate_bg, &tok).await,
                        None => match crate::moderation::check_name_online(&base, &candidate_bg).await {
                            crate::moderation::NameCheckOutcome::Allowed(n) => {
                                crate::moderation::NameCheckOutcome::AllowedUnregistered(n)
                            }
                            other => other,
                        },
                    };
                    *slot_bg.borrow_mut() = Some(outcome);
                });
            }
            "set.name-code.input" => {
                // Only update the draft here; `done: true` also fires on focus loss / Cancel.
                // Actual submission happens in `submitted()` (Enter) or `"set.name-code.apply"`.
                let clean: String = text.chars().filter(|c| !c.is_control()).take(32).collect();
                self.code_import_draft = clean;
                if !done && (self.code_error || !self.code_note.is_empty()) {
                    self.code_error = false;
                    self.code_note.clear();
                }
                self.sync_recovery_ui(shell);
            }
            "set.server" => {
                let server = if done { clean_signaling_server(text) } else { clean_signaling_server_draft(text) };
                view.set_signaling_server(server.as_str().into());
                if done {
                    shell.settings.signaling_server = server;
                    shell.save_settings();
                    self.code_revealed = false;
                    self.sync_recovery_ui(shell);
                }
            }
            "set.search" => {
                let clean: String = text
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(crate::builds::search::MAX_QUERY_LEN)
                    .collect();
                self.search_query = clean;
                self.sync_search(shell);
                if let Some(first_group) = self.search_result.group_visible.iter().position(|&v| v) {
                    let avail = Self::availability(shell);
                    let active = (!self.search_query.trim().is_empty()).then_some(&self.search_result);
                    if let Some((first, room)) = search::first_anchor(first_group, &avail, active) {
                        shell.nav.reveal_at_top(&ui, first, 0, room);
                    }
                }
            }
            "set.nearby" => {
                let clean: String = text.chars().filter(|c| !c.is_control() && !c.is_whitespace()).collect();
                self.nearby_target = clean;
                view.set_nearby_target(self.nearby_target.as_str().into());
            }
            _ => {}
        }
    }

    fn submitted(&mut self, shell: &mut Shell, id: &str, _index: i32) {
        if id == "set.nearby" {
            self.try_send_nearby(shell);
        } else if id == "set.name-code.input" {
            self.start_recovery_restore(shell);
        }
    }

    fn focused(&mut self, shell: &mut Shell, id: &str, index: i32) {
        if self.touch_editor {
            return;
        }
        if self.about.is_open() {
            return self.about.focused(shell, id, index);
        }
        if self.music.is_open() {
            return self.music.focused(shell, id, index);
        }
        let ui = shell.ui();
        let view = ui.global::<SettingsView>();
        if id == "group" {
            // The list's row under the cursor: its group comes to the page's top.
            self.jump_to_group(shell, index, false);
        } else if let Some(group) = group_of(id) {
            view.set_group(group);
        }
        self.binding.stop(shell);
    }

    fn key(&mut self, shell: &mut Shell, key: &KeyPress) -> bool {
        if self.music.is_open() {
            return self.music.key(shell, key);
        }
        self.binding.key(shell, key)
    }

    fn action(&mut self, shell: &mut Shell, action: Action) -> bool {
        self.music.is_open() && self.music.action(shell, action)
    }

    fn mouse(&mut self, shell: &mut Shell, button: MouseButton) -> bool {
        self.binding.mouse(shell, button)
    }

    fn scroll(&mut self, shell: &mut Shell, action: Action) -> bool {
        self.about.is_open() && self.about.scroll(shell, action)
    }

    fn scroll_view(&mut self, shell: &mut Shell, by: Scroll) -> Option<bool> {
        self.about.is_open().then(|| self.about.scroll_view(shell, by)).flatten()
    }

    /// Back in About, MusicLibrary, or TouchLayoutEditor: within it, else to the settings.
    fn back(&mut self, shell: &mut Shell) -> bool {
        if self.touch_editor {
            self.close_touch_editor(shell);
            shell.save_settings();
            shell.nav.enter(ScreenId::Settings.name(), self.main());
            return true;
        }
        if self.music.is_open() {
            self.music.close(shell);
            shell.nav.enter(ScreenId::Settings.name(), self.main());
            self.show(shell);
            return true;
        }
        if !self.about.is_open() {
            if !self.search_query.is_empty() {
                self.clear_search(shell);
                return true;
            }
            return false;
        }
        if !self.about.back(shell) {
            self.about.close(shell);
            shell.nav.enter(ScreenId::Settings.name(), self.main());
        }
        true
    }

    fn button(&mut self, shell: &mut Shell, button: Button) -> bool {
        self.binding.button(shell, button)
    }

    fn chosen(&mut self, shell: &mut Shell, purpose: &str, paths: &[std::path::PathBuf]) {
        if purpose == "exetm-rom" {
            let paths_owned = paths.to_vec();
            let cleanup_picked = !saito_dialogs::FOLDERS_READ_AGAIN;
            let discard = move |picked: &[std::path::PathBuf]| {
                if cleanup_picked {
                    let root = saito_files::folders::temporary().unwrap_or_else(|| "/".into()).join("picked");
                    crate::shell::discard_extra_gba_picks(&root, picked);
                }
            };
            let picked = match paths_owned.as_slice() {
                [path] => path.clone(),
                [] => return,
                _ => {
                    discard(&paths_owned);
                    crate::errors::log("selecting a GameCube image", &"choose one EXETM (.rvz / .iso / .gcm / .zip) image");
                    shell.fail(UserError::LoadFailed { game: EXETM.label.into() });
                    return;
                }
            };
            if EXETM_IMPORTING.swap(true, std::sync::atomic::Ordering::AcqRel) {
                discard(&paths_owned);
                shell.sound.play(Cue::Refused);
                return;
            }
            if shell.screen() == ScreenId::Settings {
                show_extra_gba(shell);
            }
            let packs_dir = exetm_packs_dir();
            let started = saito_threads::spawn("importing EXETM audio", move || {
                let result = EXETM.open_or_pack(&picked, &packs_dir);
                discard(&paths_owned);
                let _ = slint::invoke_from_event_loop(move || {
                    EXETM_IMPORTING.store(false, std::sync::atomic::Ordering::Release);
                    crate::with_app(|app| match result {
                        Ok(imported) => {
                            let prev = app.shell.settings.exetm_rom.replace(imported.stored_path.clone());
                            let prev_managed = std::mem::replace(&mut app.shell.settings.exetm_rom_managed, imported.managed);
                            app.shell.games.install_exetm(&imported.stored_path, imported.bank);
                            app.shell.sound.stop_preview();
                            app.shell.sync_menu_bgm();
                            if app.shell.try_save_settings().is_ok()
                                && let Some(prev) = prev
                                && is_owned_exetm_pack(&prev, prev_managed)
                                && resolve_exetm_path(&prev) != resolve_exetm_path(&imported.stored_path)
                            {
                                let _ = saito_files::remove_stowed(&resolve_exetm_path(&prev));
                            }
                            app.shell.sound.play(Cue::Pick);
                            if app.shell.screen() == ScreenId::Settings {
                                show_extra_gba(&app.shell);
                            }
                        }
                        Err(why) => {
                            crate::errors::log("selecting a GameCube image", &why);
                            app.shell.fail(UserError::LoadFailed { game: EXETM.label.into() });
                        }
                    });
                });
            });
            if let Err(why) = started {
                EXETM_IMPORTING.store(false, std::sync::atomic::Ordering::Release);
                crate::errors::log("starting EXETM import", &why);
                shell.fail(UserError::LoadFailed { game: EXETM.label.into() });
            }
            return;
        }
        if purpose == "exen1b-rom" {
            let result = match paths {
                [path] => shell.games.choose_exen1b(path),
                [] => return,
                _ => Err("choose one EXEN1B (.wsc) image".into()),
            };
            match result {
                Ok(path) => {
                    shell.settings.exen1b_rom = Some(path);
                    shell.save_settings();
                    shell.sync_menu_bgm();
                    shell.sound.play(Cue::Pick);
                    if shell.screen() == ScreenId::Settings {
                        self.show(shell);
                    }
                }
                Err(why) => {
                    crate::errors::log("selecting a WSC image", &why);
                    shell.fail(UserError::LoadFailed { game: EXEN1B.label.into() });
                }
            }
            return;
        }
        if matches!(purpose, "pon-sp" | "lon-sp") {
            let game = if purpose == "pon-sp" { Doja::Pon } else { Doja::Lon };
            let result = match paths {
                [path] => shell.games.load_doja(game, path),
                [] => return,
                _ => Err("choose one ScratchPad (.sp)".into()),
            };
            if let Err(why) = result {
                crate::errors::log("selecting DoJa music", &why);
                shell.fail(UserError::LoadFailed { game: game.label().into() });
                return;
            }
            if saito_dialogs::FOLDERS_READ_AGAIN {
                shell.settings.doja_sp.insert(game.id().into(), paths[0].clone());
                shell.save_settings();
            }
            Self::refresh_doja_bgm(shell, game);
            shell.sound.play(Cue::Pick);
            if shell.screen() == ScreenId::Settings {
                self.show(shell);
            }
            return;
        }
        if purpose == "exews-rom" {
            let result = match paths {
                [path] => shell.games.choose_exews(path),
                [] => return,
                _ => Err("choose one EXEWS (.wsc) image".into()),
            };
            match result {
                Ok(path) => {
                    shell.settings.exews_rom = Some(path);
                    shell.save_settings();
                    shell.sync_menu_bgm();
                    shell.sound.play(Cue::Pick);
                    if shell.screen() == ScreenId::Settings {
                        self.show(shell);
                    }
                }
                Err(why) => {
                    crate::errors::log("selecting a WSC image", &why);
                    shell.fail(UserError::LoadFailed { game: EXEWS.label.into() });
                }
            }
            return;
        }
        if matches!(purpose, "exe45-rom" | "exegp-rom") {
            let title = if purpose == "exe45-rom" { EXE45 } else { EXEGP };
            let result = match paths {
                [path] => shell.games.choose_extra_gba(title, path),
                [] => return,
                _ => Err(format!("choose one {} image", title.label)),
            };
            match result {
                Ok(path) => {
                    remember_extra_gba(shell, title, path);
                    if shell.screen() == ScreenId::Settings {
                        self.show(shell);
                    }
                }
                Err(why) => {
                    crate::errors::log("selecting a GBA image", &why);
                    shell.fail(UserError::LoadFailed { game: title.label.into() });
                }
            }
            return;
        }
        if purpose == "exe5ds-rom" {
            let Some(path) = paths.first().cloned() else { return };
            let cleanup_picked = !saito_dialogs::FOLDERS_READ_AGAIN;
            if !saito_extract::nds::is_exe5ds_rom(&path) {
                crate::errors::log("selecting EXE5DS ROM", &format!("{} is not a Mega Man Battle Network 5 Double Team DS ROM", path.display()));
                if cleanup_picked {
                    let _ = std::fs::remove_file(&path);
                }
                shell.fail(UserError::LoadFailed { game: "EXE5DS (.nds)".into() });
                return;
            }
            // On mobile platforms where picker paths live in ephemeral cache, stow a persistent copy
            // inside `games::copies()` so the ROM survives app restarts and cache eviction.
            let stored = if cleanup_picked {
                let copies_dir = crate::games::copies();
                let dst = copies_dir.join("exe5ds.nds");
                if let Err(e) = std::fs::create_dir_all(&copies_dir).and_then(|()| std::fs::copy(&path, &dst).map(|_| ())) {
                    crate::errors::log("storing EXE5DS ROM copy", &e);
                    let _ = std::fs::remove_file(&path);
                    shell.sound.play(Cue::Refused);
                    self.show(shell);
                    return;
                }
                let _ = std::fs::remove_file(&path);
                if let Some(parent) = path.parent() {
                    let _ = std::fs::remove_dir(parent);
                }
                dst
            } else {
                path
            };
            saito_extract::nds::set_exe5ds_rom_path(Some(stored.clone()));
            shell.settings.exe5ds_rom = Some(stored);
            shell.save_settings();
            shell.games.reload_where(|id| saito_match::capabilities::for_game(id).ds_shout_toggle);
            shell.sound.play(Cue::Pick);
            self.show(shell);
            return;
        }
        if purpose == "ui-theme" {
            if !shell.custom_themes_allowed {
                return;
            }
            let Some(path) = paths.first() else {
                return;
            };
            match crate::themes::import_archive_into(path, &crate::paths::themes()) {
                Ok(id) => {
                    shell.set_ui_theme(&id);
                    shell.sound.play(Cue::Pick);
                    self.show(shell);
                }
                Err(why) => {
                    crate::errors::log("importing UI theme", &why);
                    shell.fail(UserError::NotATheme);
                }
            }
            return;
        }
        if purpose != "hd-art" || self.importing_hd_art.is_some() || paths.is_empty() {
            return;
        }
        let picked: Vec<std::path::PathBuf> = paths.to_vec();
        let copies_dir = crate::games::copies();
        let cleanup_picked = !saito_dialogs::FOLDERS_READ_AGAIN;
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = saito_threads::spawn("importing HD art archives", move || {
            let mut imported = 0usize;
            let mut last_err: Option<String> = None;
            let mut cleanup_dirs = std::collections::BTreeSet::new();
            for src in &picked {
                if saito_extract::hd_art::is_valid_vol1(src) {
                    let dst = copies_dir.join(saito_extract::hd_art::VOL1_FILE);
                    match saito_extract::hd_art::compact_vol1(src, &dst) {
                        Ok(n) => imported += n,
                        Err(e) => last_err = Some(e.to_string()),
                    }
                } else if saito_extract::hd_art::is_valid_vol2(src) {
                    let dst = copies_dir.join(saito_extract::hd_art::VOL2_FILE);
                    match saito_extract::hd_art::compact_vol2(src, &dst) {
                        Ok(n) => imported += n,
                        Err(e) => last_err = Some(e.to_string()),
                    }
                } else if saito_extract::backdrop::find_backdrop_in_v_dat(src).ok().flatten().is_some() {
                    let source = saito_extract::BackdropSource::VDat(src.clone());
                    match saito_extract::backdrop::stow_backdrop(&source, &copies_dir) {
                        Ok(_) => imported += 1,
                        Err(e) => last_err = Some(e.to_string()),
                    }
                } else {
                    match saito_extract::hd_art::stow_cross_archive(src, &copies_dir) {
                        Ok(n) => imported += n,
                        Err(e) => last_err = Some(e.to_string()),
                    }
                }
                if cleanup_picked {
                    let _ = std::fs::remove_file(src);
                    if let Some(parent) = src.parent() {
                        cleanup_dirs.insert(parent.to_path_buf());
                    }
                }
            }
            if cleanup_picked {
                for dir in cleanup_dirs {
                    let _ = std::fs::remove_dir_all(&dir);
                }
            }
            let result = if imported > 0 {
                Ok(imported)
            } else {
                Err(last_err.unwrap_or_else(|| "no valid HD art archive selected".to_string()))
            };
            let _ = tx.send(result);
        });
        match spawned {
            Ok(_) => {
                self.importing_hd_art = Some(rx);
                self.show(shell);
            }
            Err(why) => {
                crate::errors::log("importing HD art archives", &why);
                shell.sound.play(Cue::Refused);
            }
        }
    }

    fn frame(&mut self, shell: &mut Shell, _now: web_time::Instant, shown: bool) {
        if let Some(pending) = &self.name_check {
            let arrived = pending.slot.borrow_mut().take();
            if let Some(outcome) = arrived {
                let pending = self.name_check.take().expect("checked above");
                let ui = shell.ui();
                let view = ui.global::<SettingsView>();
                match outcome {
                    crate::moderation::NameCheckOutcome::Allowed(clean) => {
                        self.name_error = false;
                        self.name_note.clear();
                        if let (Some(tok), Some(origin)) = (pending.token.as_deref(), pending.origin.as_deref()) {
                            shell.confirm_name_recovery_registration(tok, origin);
                        }
                        shell.set_name(&clean);
                        view.set_name(shell.settings.name.as_str().into());
                        view.set_name_error(false);
                        view.set_name_note(Default::default());
                        if pending.was_unregistered && self.has_registered_code(shell) {
                            self.code_error = false;
                            self.code_note = view.get_recovery_saved_hint().to_string();
                        }
                        self.sync_recovery_ui(shell);
                        shell.sound.play(Cue::Pick);
                    }
                    crate::moderation::NameCheckOutcome::AllowedUnregistered(clean) => {
                        self.name_error = false;
                        self.name_note.clear();
                        shell.set_name(&clean);
                        view.set_name(shell.settings.name.as_str().into());
                        view.set_name_error(false);
                        view.set_name_note(Default::default());
                        self.sync_recovery_ui(shell);
                        shell.sound.play(Cue::Pick);
                    }
                    crate::moderation::NameCheckOutcome::Blocked => {
                        self.name_error = true;
                        self.name_note = view.get_name_blocked_text().to_string();
                        view.set_name(shell.settings.name.as_str().into());
                        view.set_name_error(true);
                        view.set_name_note(self.name_note.as_str().into());
                        self.sync_recovery_ui(shell);
                        shell.sound.play(Cue::Refused);
                    }
                    crate::moderation::NameCheckOutcome::Taken => {
                        self.name_error = true;
                        self.name_note = view.get_name_taken_text().to_string();
                        view.set_name(shell.settings.name.as_str().into());
                        view.set_name_error(true);
                        view.set_name_note(self.name_note.as_str().into());
                        self.sync_recovery_ui(shell);
                        shell.sound.play(Cue::Refused);
                    }
                    crate::moderation::NameCheckOutcome::RateLimited => {
                        self.name_error = true;
                        self.name_note = view.get_name_rate_limited_text().to_string();
                        view.set_name(shell.settings.name.as_str().into());
                        view.set_name_error(true);
                        view.set_name_note(self.name_note.as_str().into());
                        self.sync_recovery_ui(shell);
                        shell.sound.play(Cue::Refused);
                    }
                    crate::moderation::NameCheckOutcome::Unavailable(why) => {
                        crate::errors::log("checking player name", &why);
                        self.name_error = true;
                        self.name_note = view.get_name_offline_text().to_string();
                        view.set_name(shell.settings.name.as_str().into());
                        view.set_name_error(true);
                        view.set_name_note(self.name_note.as_str().into());
                        self.sync_recovery_ui(shell);
                        shell.sound.play(Cue::Refused);
                    }
                }
            }
        }
        if let Some(slot) = &self.name_release {
            let arrived = slot.borrow_mut().take();
            if let Some(result) = arrived {
                self.name_release = None;
                let ui = shell.ui();
                let view = ui.global::<SettingsView>();
                match result {
                    Ok(_) => {
                        self.name_error = false;
                        self.name_note.clear();
                        shell.clear_name_recovery_registration();
                        shell.set_name(crate::moderation::DEFAULT_PLAYER_NAME);
                        view.set_name(shell.settings.name.as_str().into());
                        view.set_name_error(false);
                        view.set_name_note(Default::default());
                        self.code_revealed = false;
                        self.code_note.clear();
                        self.sync_recovery_ui(shell);
                        shell.sound.play(Cue::Pick);
                    }
                    Err(why) => {
                        crate::errors::log("releasing player name", &why);
                        self.name_error = true;
                        self.name_note = view.get_name_offline_text().to_string();
                        view.set_name(shell.settings.name.as_str().into());
                        view.set_name_error(true);
                        view.set_name_note(self.name_note.as_str().into());
                        self.sync_recovery_ui(shell);
                        shell.sound.play(Cue::Refused);
                    }
                }
            }
        }
        if let Some((_, slot)) = &self.code_action {
            let arrived = slot.borrow_mut().take();
            if let Some(outcome) = arrived {
                let (kind, _) = self.code_action.take().expect("checked above");
                let ui = shell.ui();
                let view = ui.global::<SettingsView>();
                match (kind, outcome) {
                    (RecoveryPendingKind::Restore { code, origin }, crate::moderation::RecoveryActionOutcome::Ok(name)) => {
                        shell.confirm_name_recovery_registration(&code, &origin);
                        shell.set_name(&name);
                        view.set_name(shell.settings.name.as_str().into());
                        self.name_error = false;
                        self.name_note.clear();
                        view.set_name_error(false);
                        view.set_name_note(Default::default());
                        self.code_importing = false;
                        self.code_import_draft.clear();
                        self.code_revealed = false;
                        self.code_error = false;
                        self.code_note = view.get_recovery_restored_text().to_string();
                        self.sync_recovery_ui(shell);
                        shell.sound.play(Cue::Pick);
                    }
                    (RecoveryPendingKind::Rotate { new_code, origin }, crate::moderation::RecoveryActionOutcome::Ok(_)) => {
                        shell.confirm_name_recovery_registration(&new_code, &origin);
                        self.code_revealed = false;
                        self.code_error = false;
                        self.code_note = view.get_recovery_rotated_text().to_string();
                        self.sync_recovery_ui(shell);
                        shell.sound.play(Cue::Pick);
                    }
                    (RecoveryPendingKind::Reconcile { pending_code, origin }, crate::moderation::RecoveryActionOutcome::Ok(name)) => {
                        shell.confirm_name_recovery_registration(&pending_code, &origin);
                        if !name.is_empty() && name != shell.settings.name {
                            shell.set_name(&name);
                            view.set_name(shell.settings.name.as_str().into());
                        }
                        self.code_error = false;
                        self.code_note = view.get_recovery_rotated_text().to_string();
                        self.sync_recovery_ui(shell);
                    }
                    (RecoveryPendingKind::Reconcile { .. }, crate::moderation::RecoveryActionOutcome::NotFound) => {
                        shell.clear_pending_recovery_rotation();
                        self.sync_recovery_ui(shell);
                    }
                    (RecoveryPendingKind::Reconcile { .. }, _) => {
                        // Ambiguous error while reconciling: keep pending code on disk for next attempt.
                        self.sync_recovery_ui(shell);
                    }
                    (kind, crate::moderation::RecoveryActionOutcome::InvalidCode) => {
                        if matches!(kind, RecoveryPendingKind::Rotate { .. }) {
                            shell.clear_pending_recovery_rotation();
                        }
                        self.code_error = true;
                        self.code_note = view.get_recovery_invalid_text().to_string();
                        self.sync_recovery_ui(shell);
                        shell.sound.play(Cue::Refused);
                    }
                    (kind, crate::moderation::RecoveryActionOutcome::NotFound) => {
                        if matches!(kind, RecoveryPendingKind::Rotate { .. }) {
                            shell.clear_pending_recovery_rotation();
                        }
                        self.code_error = true;
                        self.code_note = view.get_recovery_not_found_text().to_string();
                        self.sync_recovery_ui(shell);
                        shell.sound.play(Cue::Refused);
                    }
                    (kind, crate::moderation::RecoveryActionOutcome::RateLimited) => {
                        if matches!(kind, RecoveryPendingKind::Rotate { .. }) {
                            shell.clear_pending_recovery_rotation();
                        }
                        self.code_error = true;
                        self.code_note = view.get_name_rate_limited_text().to_string();
                        self.sync_recovery_ui(shell);
                        shell.sound.play(Cue::Refused);
                    }
                    (kind, crate::moderation::RecoveryActionOutcome::Conflict) => {
                        if matches!(kind, RecoveryPendingKind::Rotate { .. }) {
                            shell.clear_pending_recovery_rotation();
                        }
                        self.code_error = true;
                        self.code_note = view.get_recovery_offline_text().to_string();
                        self.sync_recovery_ui(shell);
                        shell.sound.play(Cue::Refused);
                    }
                    (_, crate::moderation::RecoveryActionOutcome::Unavailable(why)) => {
                        // Keep any pending rotation on disk so a future session can reconcile if server committed.
                        crate::errors::log("managing ID recovery code", &why);
                        self.code_error = true;
                        self.code_note = view.get_recovery_offline_text().to_string();
                        self.sync_recovery_ui(shell);
                        shell.sound.play(Cue::Refused);
                    }
                }
            }
        }
        if shown && self.music.is_open() {
            self.music.frame(shell);
        }
        self.poll_migration(shell, shown);
        if self.test_mic.is_armed() {
            if !shown {
                self.stop_mic_test(shell);
            } else {
                self.test_mic.refresh();
                if !self.test_mic.is_active() && !self.test_mic.is_pending_permission() {
                    let err = self.test_mic.error().unwrap_or_default().to_string();
                    if !err.is_empty() {
                        crate::errors::log("starting microphone test", &err);
                        self.mic_probe_error = Some(err.clone());
                    }
                    self.test_mic.set_armed(false);
                    let ui = shell.ui();
                    let view = ui.global::<SettingsView>();
                    view.set_mic_testing(false);
                    view.set_mic_level(0.0);
                    view.set_mic_tier(0);
                    view.set_mic_last_tier(0);
                    view.set_mic_error(err.into());
                    shell.sound.play(Cue::Refused);
                } else {
                    let tier = self.test_mic.poll_tier(shell.settings.mic_sensitivity);
                    if tier > 0 {
                        self.test_last_tier = tier;
                    }
                    self.sync_mic_test_ui(shell);
                }
            }
        }
        let Some(rx) = &self.importing_hd_art else { return };
        match rx.try_recv() {
            Ok(Ok(count)) => {
                self.importing_hd_art = None;
                crate::errors::log("importing HD art archives", &format_args!("imported {count} HD art entries"));
                shell.games.reload_all();
                #[cfg(gp_editor)]
                shell.gp_reload_hd_art();
                shell.looks.reset_backdrop_retry();
                if !shell.still {
                    let source = shell.games.backdrop_source();
                    shell.looks.sync_backdrop_source(&shell.ui(), source);
                }
                shell.sound.play(Cue::Pick);
                if shown {
                    self.show(shell);
                }
            }
            Ok(Err(why)) => {
                self.importing_hd_art = None;
                crate::errors::log("importing HD art archives", &why);
                shell.sound.play(Cue::Refused);
                if shown {
                    self.show(shell);
                }
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.importing_hd_art = None;
                shell.sound.play(Cue::Refused);
                if shown {
                    self.show(shell);
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }

    fn answered(&mut self, shell: &mut Shell, tag: &str, choice: usize) {
        match tag {
            CONTROLS_RESET_DIALOG => {
                if choice == 1 {
                    self.binding.reset(shell);
                }
            }
            ROM_CLEAR_DIALOG => {
                if let Some(kind) = self.pending_rom_clear.take()
                    && choice == 1
                {
                    self.clear_rom(shell, kind);
                }
            }
            TOUCH_RESET_LANDSCAPE_DIALOG | TOUCH_RESET_PORTRAIT_DIALOG => {
                if choice == 1 {
                    let landscape = tag == TOUCH_RESET_LANDSCAPE_DIALOG;
                    *shell.settings.touch_pad_layout.for_orientation_mut(landscape) = crate::settings::TouchPadLayout::default();
                    shell.apply_touch_pad_layout();
                    shell.save_settings();
                    shell.sound.play(Cue::Pick);
                    crate::haptics::tap();
                }
            }
            "name-code.rotate" => {
                if choice == 1 {
                    self.start_recovery_rotate(shell);
                }
            }
            "migrate.confirm" => {
                if choice == 1 {
                    self.start_migration(shell);
                } else {
                    self.pending_migration = None;
                }
            }
            "migrate.done" => {
                let delete_old = choice == 1;
                let Some(pending) = self.pending_migration.take() else { return };
                match pending.kind {
                    MigrationKind::Data => {
                        if delete_old
                            && let Err(why) = crate::storage::remove_old_data_dir(&pending.source, &crate::paths::default_data())
                        {
                            crate::errors::log("removing old data folder", &why);
                        }
                        if let Err(why) = crate::storage::relaunch_current() {
                            crate::errors::log("relaunching after data move", &why);
                            return;
                        }
                        std::process::exit(0);
                    }
                    MigrationKind::Install => {
                        let cleanup = delete_old.then_some(pending.source.as_path());
                        if let Err(why) = crate::storage::relaunch_moved_install(&pending.target, cleanup) {
                            crate::errors::log("relaunching after install move", &why);
                            return;
                        }
                        std::process::exit(0);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Show a folder in the system's file manager.
fn show_folder(path: &std::path::Path) {
    let _ = saito_files::create_dir_all(path);
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    if let Err(why) = std::process::Command::new(program).arg(path).spawn() {
        crate::errors::log("showing the data folder", &why);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{BACK_SPECIAL, BUTTONS, MODERN, SHOUT, SWITCH_LEFT, SWITCH_RIGHT, button_index};
    use saito_battle::input::keys;

    /// Each controls' row asks for its own button: the navi changes and Quick-Shout theirs, not SELECT's.
    #[test]
    fn each_row_asks_for_its_own_button() {
        for (i, (bit, _)) in BUTTONS.iter().enumerate() {
            assert_eq!(asked(i as i32), button_index(*bit));
        }
        assert_eq!(BUTTONS[asked(10)].0, SWITCH_LEFT);
        assert_eq!(BUTTONS[asked(11)].0, SWITCH_RIGHT);
        assert_eq!(BUTTONS[asked(12)].0, SHOUT);
        assert_eq!(BUTTONS[asked(13)].0, MODERN);
        assert_eq!(BUTTONS[asked(14)].0, BACK_SPECIAL);
        assert_eq!(BUTTONS[asked(9)].0, keys::SELECT);
    }

    const SAMPLE_TOPS: [f32; 6] = [0.0, 234.0, 818.0, 962.0, 1106.0, 1882.0];
    const SAMPLE_CONTENT: f32 = 2120.0;

    #[test]
    fn scroll_spy_tracks_group_transitions() {
        let view = 650.0;
        assert_eq!(group_for_scroll(0.0, view, SAMPLE_CONTENT, &SAMPLE_TOPS), 0);
        assert_eq!(group_for_scroll(209.0, view, SAMPLE_CONTENT, &SAMPLE_TOPS), 0);
        assert_eq!(group_for_scroll(210.0, view, SAMPLE_CONTENT, &SAMPLE_TOPS), 1);
        assert_eq!(group_for_scroll(793.0, view, SAMPLE_CONTENT, &SAMPLE_TOPS), 1);
        assert_eq!(group_for_scroll(794.0, view, SAMPLE_CONTENT, &SAMPLE_TOPS), 2);
        assert_eq!(group_for_scroll(938.0, view, SAMPLE_CONTENT, &SAMPLE_TOPS), 3);
        assert_eq!(group_for_scroll(1082.0, view, SAMPLE_CONTENT, &SAMPLE_TOPS), 4);
    }

    #[test]
    fn scroll_spy_marks_about_at_bottom_and_restores_controls_above_it() {
        let view = 650.0;
        let max_scroll = SAMPLE_CONTENT - view;
        assert_eq!(group_for_scroll(max_scroll - 20.0, view, SAMPLE_CONTENT, &SAMPLE_TOPS), 4);
        assert_eq!(group_for_scroll(max_scroll - SCROLL_BOTTOM_MARGIN, view, SAMPLE_CONTENT, &SAMPLE_TOPS), 5);
        assert_eq!(group_for_scroll(max_scroll, view, SAMPLE_CONTENT, &SAMPLE_TOPS), 5);
        // Short landscape viewport where About's title itself reaches top before the bottom margin.
        assert_eq!(group_for_scroll(1860.0, 200.0, SAMPLE_CONTENT, &SAMPLE_TOPS), 5);
    }

    #[test]
    fn scroll_spy_handles_non_scrollable_overscroll_and_unlaid_out_pages() {
        assert_eq!(group_for_scroll(0.0, 2500.0, SAMPLE_CONTENT, &SAMPLE_TOPS), 0);
        assert_eq!(group_for_scroll(-12.0, 650.0, SAMPLE_CONTENT, &SAMPLE_TOPS), 0);
        assert_eq!(group_for_scroll(3000.0, 650.0, SAMPLE_CONTENT, &SAMPLE_TOPS), 5);
        assert_eq!(group_for_scroll(0.0, 0.0, SAMPLE_CONTENT, &SAMPLE_TOPS), 0);
        assert_eq!(group_for_scroll(100.0, 650.0, 0.0, &SAMPLE_TOPS), 0);
        assert_eq!(group_for_scroll(100.0, 650.0, SAMPLE_CONTENT, &[0.0, 0.0, 0.0]), 0);
        assert_eq!(group_for_scroll(100.0, 650.0, SAMPLE_CONTENT, &[]), 0);
    }

    #[test]
    fn scroll_spy_visible_skips_hidden_groups_when_searching() {
        let tops = [0.0, 120.0, 120.0, 240.0, 240.0, 360.0, 360.0, 480.0, 480.0];
        let visible = [false, true, false, true, false, false, false, true, false];
        assert_eq!(group_for_scroll_visible(0.0, 300.0, 700.0, &tops, &visible), 1);
        assert_eq!(group_for_scroll_visible(220.0, 300.0, 700.0, &tops, &visible), 3);
        assert_eq!(group_for_scroll_visible(400.0, 300.0, 700.0, &tops, &visible), 7);
    }

    #[test]
    fn group_of_maps_all_nine_groups() {
        assert_eq!(group_of("set.name"), Some(0));
        assert_eq!(group_of("set.folder-merge-codes"), Some(1));
        assert_eq!(group_of("set.ui-color"), Some(2));
        assert_eq!(group_of("set.tournament-intro-color"), Some(3));
        assert_eq!(group_of("set.music"), Some(4));
        assert_eq!(group_of("set.show-back-special"), Some(5));
        assert_eq!(group_of("set.modern-mode"), Some(5));
        assert_eq!(group_of("set.delay"), Some(6));
        assert_eq!(group_of("set.collection"), Some(7));
        assert_eq!(group_of("set.folder"), Some(7));
        assert_eq!(group_of("set.about"), Some(8));
    }

    #[test]
    fn modern_games_cover_exe2_through_exe6_in_order() {
        assert_eq!(MODERN_GAMES, ["exe2", "exe3", "exe4", "exe5", "exe6"]);
        assert_eq!(modern_game_at(-1), None);
        assert_eq!(modern_game_at(5), None);
        for (i, &game) in MODERN_GAMES.iter().enumerate() {
            assert_eq!(modern_game_at(i as i32), Some(game));
            assert!(
                !saito_frontend::modern::presets_for_game(game).is_empty(),
                "{game} should have built-in Modern presets"
            );
        }
    }

    #[test]
    fn confirmation_dialog_tags_and_rom_labels_are_distinct() {
        let tags = [CONTROLS_RESET_DIALOG, ROM_CLEAR_DIALOG, TOUCH_RESET_LANDSCAPE_DIALOG, TOUCH_RESET_PORTRAIT_DIALOG];
        let unique: std::collections::BTreeSet<&str> = tags.into_iter().collect();
        assert_eq!(unique.len(), tags.len());
        assert_eq!(PendingRomClear::Oss.label(), "EXEOSS (.nds)");
        assert_eq!(PendingRomClear::Exe45.label(), "EXE4.5 (.gba)");
        assert_eq!(PendingRomClear::ExeGp.label(), "EXEGP (.gba)");
        assert_eq!(PendingRomClear::ExeN1B.label(), "EXEN1B (.wsc)");
        assert_eq!(PendingRomClear::ExeTm.label(), EXETM.label);
        assert_eq!(PendingRomClear::ExeWs.label(), EXEWS.label);
        assert_eq!(PendingRomClear::Exe5Ds.label(), "EXE5DS (.nds)");
        assert!(is_owned_exetm_pack(std::path::Path::new(".stowed/exetm/exetm.gcnbgm"), true));
        assert!(!is_owned_exetm_pack(std::path::Path::new(".stowed/exetm/exetm.gcnbgm"), false));
        assert!(!is_owned_exetm_pack(&crate::games::copies().join("exetm.gcnbgm"), true));
        assert!(!is_owned_exetm_pack(std::path::Path::new("/tmp/exetm.gcnbgm"), true));
        assert!(is_managed_exe5ds_copy(&crate::games::copies().join("exe5ds.nds")));
        assert!(!is_managed_exe5ds_copy(&crate::games::copies().join("custom.nds")));
        assert!(!is_managed_exe5ds_copy(std::path::Path::new("/tmp/exe5ds.nds")));
    }
}
