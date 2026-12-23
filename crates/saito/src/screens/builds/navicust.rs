//! The NaviCust tab of a build's editor (docs/design/app-ui.md §6, "NaviCust"; §2 item 10).
//!
//! What the board is, what a program's shape is, where a piece fits and how it turns and compresses is the game's
//! data, read by `crate::builds::grid` (the boards and the command line from its rules/navicust/board module, each
//! program's shape, colors and plus mark from its definition). What the NaviCust comes to is the game's rules'
//! (saito-match's `Checked::overview`): what it does and the bugs it brings are the build's overview without its
//! patch cards (`own_overview`; a card's bugs are the Patch cards tab's and the build overview's: the user,
//! "navicust shouldn't display patch card bugs").
//!
//! **The list has each program once** (the user: "deduppe navicust program parts in the list and then have you select
//! by color"): a program's colors are its definition's (`GridData::colors`), and its row offers them where there is more
//! than one. Left and Right on the row (the pad's too) choose the color whose part Enter takes (past the first or the
//! last, the focus moves on as ever); a click or a tap on one of them chooses it and takes its part, as Enter would (the
//! user: "selecting the color in the ncp editor should also pick up the ncp"). It starts at the color of the copy the
//! build has placed first, else the first. What the row says (placed, how many copies, out of bounds) is that color's part's;
//! the strip shows that part.
//!
//! **The cursor goes over the board cell by cell.** Enter on a placed piece picks it up by that cell; Enter on a
//! program of the list takes a new copy of it in hand, its middle on the board's, however many copies are placed
//! already (no game's rules limit them: the user, "you should allow a navicust part to be placed multiple times").
//! While a piece is in hand it is where the cursor is on the board: the arrows move it (the cursor goes to the next
//! cell), the keys bound to L and R (A and S) and the pad's shoulders turn it about the cell held, C (the pad's
//! north button) compresses it in place (its other shape turned as it is, about the same middle, held by the same
//! cell where it still has it), Confirm (Enter, A) puts it down where it fits (else it shakes and the strip says why
//! at its top right, typed as the rules say it, as every tab's strip says a refusal; a phone's line under the key),
//! and Back (Esc, B) puts it away into the list, as the game's B does: so a placed program is taken off by picking it
//! up and putting it away. Del takes the piece under the cursor off at
//! once, or a program's last copy from the list, or puts the piece in hand away. The strip across the top describes
//! the program under the cursor: its shape and, where it compresses into another, its compressed shape, its name in
//! its color, the game's words for it and the colors it comes in; while the pointer is on a row of the list (and no
//! piece is in hand), that row's (docs/design/app-ui.md §2.64). The piece in hand is outlined white where it could be
//! put down, red where it can't. The board's pane's header has the color bar after its title, as the game's NaviCust
//! screen has it over its board (docs/design/app-ui.md §2.76): its slots (the game's rules/navicust/board's
//! `COLOR_BAR`, the colors placed without a bug) each a color placed, in the order placed, or empty, then each color
//! past them spilling out of its frame (the color bug, which the bugs list names). **CLEAR** at the header's right
//! end (where the game draws no board, the programs' title's line's; or **X**, with no piece in hand;
//! docs/design/app-ui.md §2.71, §2.72) takes every placed program off the board, as one change, asked first
//! (`editor::ask_clear`).
//!
//! **The mouse carries a piece by clicks** (the view's pointer areas, told here as `Tab::choose`'s "drag"; the user:
//! "dragging navicust piece is confusing because usually it's click to drop"). A click on a placed piece picks it up,
//! one on a program's row takes a new copy of it; the piece in hand follows the pointer over the board with no button
//! held, cell by cell (off the board it stays at the last cell it was over), and the wheel turns it. The next click on
//! the board puts it down (or it shakes and stays in hand); a click on the list puts it away into it ("drag it back to
//! where it came from"), the list showing so while the pointer is over it (`over-list`); a click anywhere else off
//! the board puts it back where it was (a new copy, which had no place, goes away). Each click acts as the button goes
//! down: a press that moves before it is let go is the same click, and nothing follows the held button (let go, the
//! piece comes under the pointer). A right click puts the piece in hand away, however it was taken, or takes off the
//! piece under the pointer. A key moves the piece in hand from where it is, and the pointer's next move takes it back
//! under the pointer.
//!
//! **On a phone the list is a sheet** (the user: "the navicust part selection gets cut off on smaller screens"): the
//! board, its key, the line of why a piece wasn't put down (else what the rules have against the NaviCust) and the
//! effects' and bugs' lines keep the tab, its cells smaller on a phone too short for them all, and under them PROGRAMS
//! (`open-programs`) opens the list, its search and its title as a sheet from the bottom (`NavicustOverlay`), the keys
//! held to them while it is open (its controls' names begin with `programs`). A program taken from it shuts it, the
//! piece in hand over the board, which taps put down as before; a tap on the shade or Back shuts it with nothing
//! taken. With a piece in hand PROGRAMS is PUT AWAY, which puts it away into the list, as a click on the list does.
//!
//! **A phone's buttons turn and compress the piece in hand** (a touch screen has no wheel, keys or shoulders): while
//! one is in hand, two turns (`turn-back`, `turn`) and COMPRESS where it has two shapes (`compress`), upright before
//! PUT AWAY, sideways in the column beside the board where the effects and the bugs were. They do what L, R and C do.

use crate::builds::grid::{self, Edit, GridData, Held, tone};
use crate::builds::overview;
use crate::builds::search::{MAX_QUERY_LEN, Query, Tier};
use crate::input::{Action, KeyPress};
use crate::screens::builds::editor::{self, Draft, Tab};
use crate::shell::Shell;
use crate::sound::Cue;
use saito_battle::Content;
use saito_battle::input::keys;
use saito_content_api::{EntryHandle, Registry};
use saito_match::Side;
use saito_match::build::{Checked, Overview, Stat};
use saito_match::ruleset::Item;
use saito_ui::{
    AllowedColor, BuildWords, CellKind, ColorSlot, Crossing, EditorTab, EffectKind, EffectLine, ExCodeRow, GridCell, NavicustView, PieceCell, ProgramColor, ProgramDetail, ProgramRow, ProgramState,
    StyleChoiceRow,
};
use i_slint_backend_winit::winit::keyboard::KeyCode;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::collections::HashMap;
use std::sync::Arc;

/// The lines each of the effects' and the bugs' panels has room for under its title.
const LINES: usize = 10;

/// What the view's pointer areas tell (`Nav.choose("drag", phase, value)`): the left button down on a row of the list
/// (`value` its place) or on the board, let go (`value` where the pointer is: x * 65536 + y, the window's logical
/// pixels), the wheel (`value` its delta); with a piece in hand, the pointer moved with no button held (`value`
/// where), a right click (on the board, `value` where), and the left button down off the board and the list's rows
/// (`value` where).
const PRESS_ROW: i32 = 0;
const PRESS_BOARD: i32 = 1;
const RELEASE: i32 = 3;
const WHEEL: i32 = 4;
const HOVER: i32 = 7;
const RIGHT_CLICK: i32 = 8;
const PRESS_OFF: i32 = 9;

/// How far the wheel goes for a quarter turn (a mouse's notch is more).
const NOTCH: i32 = 40;

/// The most letters the programs' search has.
const SEARCH_LENGTH: usize = MAX_QUERY_LEN;

/// A phone's sheet of the programs: what its controls' names begin with (the list's `programs`, its search's
/// `programs.search`), and the tab's button that opens it.
const SHEET: &str = "programs";
const OPEN: &str = "open-programs";
const EX_SHEET: &str = "ex";
const STYLE_SHEET: &str = "style";

/// A phone's buttons for the piece in hand: a quarter turn back and one clockwise, and compressing it.
const TURN_BACK: &str = "turn-back";
const TURN: &str = "turn";
const COMPRESS: &str = "compress";

#[derive(Default)]
pub struct Navicust {
    /// The game's grid, read once (`Some(None)`: its data draw no board).
    data: Option<Option<GridData>>,
    /// The drawn grid: its first row and column on the engine's grid, and how many cells a side.
    first: i32,
    columns: i32,
    /// The game's programs, each once, in its library's order; the list, those of them whose names hold the search;
    /// the row the cursor was last on (or picked from) so reopening the phone sheet returns there;
    /// and the color chosen for each, by its place among the program's (one not chosen yet: `color`).
    programs: Vec<u16>,
    search: String,
    rows: Vec<u16>,
    row: usize,
    chosen: HashMap<u16, u8>,
    /// The piece in hand, and the cell of the grid the cursor holds it by.
    held: Option<Held>,
    at: (i32, i32),
    /// The cursor is in the list.
    in_list: bool,
    /// The list's row the pointer is on, which the strip describes in place of what the cursor is on
    /// (`editor::hover`).
    hovered: Option<usize>,
    /// The motion's counts: pieces taken up, quarter turns and the last one's way, pieces that couldn't be put
    /// down.
    lifted: i32,
    turned: i32,
    turn_way: i32,
    refused: i32,
    /// The piece in hand was moved last (it glides to the cell), not taken up (it is there at once).
    glide: bool,
    /// Why the last piece couldn't be put down, until it moves.
    notice: Option<String>,
    /// The bugs shown last (one that wasn't there pulses).
    bugs: Option<Vec<String>>,
    /// The wheel's way toward the next quarter turn.
    wheel: i32,
    /// The pointer is over the list with a piece in hand: a click there puts it away.
    over_list: bool,
    /// ModTools EX codes in library order, active search & bug-category filter, and currently shown rows (`None` = clear).
    ex_codes: Vec<u16>,
    ex_search: String,
    ex_filter: i32,
    ex_rows: Vec<Option<u16>>,
}

/// What `board` has at a place of the engine's grid: `o` a cell, `f` its frame, `.` none.
fn kind_at(board: &[Vec<u8>], x: i32, y: i32) -> u8 {
    if x < 0 || y < 0 {
        return b'.';
    }
    board.get(y as usize).and_then(|r| r.get(x as usize)).copied().unwrap_or(b'.')
}

/// The part of the engine's grid drawn: its first row and column, and how many a side, the square any of the game's
/// boards has a cell in (EXE6's 7x7; EXE5's and EXE4's 5x5, in its middle).
fn drawn(d: &GridData) -> (i32, i32) {
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for board in &d.boards {
        for (y, row) in board.iter().enumerate() {
            for (x, &c) in row.iter().enumerate() {
                if c != b'.' {
                    lo = lo.min(x.min(y) as i32);
                    hi = hi.max(x.max(y) as i32);
                }
            }
        }
    }
    if lo <= hi { (lo, hi - lo + 1) } else { (0, 0) }
}

/// The overview's numbers, in the order of the stats' words (`NavicustView.stat`).
fn stats(o: &Overview) -> [Stat; 8] {
    [o.hp, o.attack, o.rapid, o.charge, o.custom, o.mega, o.giga, o.regular_memory]
}

/// What the NaviCust comes to: the overview of `side` (a build of `game`) without its patch cards, so the numbers
/// the NaviCust changes, the abilities its programs give and the bugs it brings, not a card's (the user: "navicust
/// shouldn't display patch card bugs"). `checked` is the whole build's, which is its own where the build has no
/// cards (or its game none). None: the round doesn't start.
fn own_overview(content: &Arc<Content>, game: &str, side: &Side, checked: &mut Checked) -> Option<Overview> {
    let bare = side.without_patch_cards(content);
    if bare == *side { checked.overview(content, side) } else { Checked::of(content, game, &bare).overview(content, &bare) }
}

/// The EFFECTS and BUGS panels' lines (NaviCust's, and Patch cards' of the cards: `effect_panels`), each under its
/// title, and on a phone a line each (their items, which the line lists: `I18n.join`).
pub(super) struct Panels {
    pub effects: Vec<EffectLine>,
    pub bugs: Vec<EffectLine>,
    pub effect_items: ModelRc<SharedString>,
    pub bug_items: ModelRc<SharedString>,
}

/// What overview `alone` comes to, as the EFFECTS and BUGS panels say it: each number it changes, the rules' own
/// stats among them ("Soul time +1"), what gives an ability, each bug by its full name and its level or amount. A bug
/// not among `was` (the bugs said last, which this sets) pulses.
pub(super) fn effect_panels(shell: &Shell, draft: &Draft, alone: Option<&Overview>, was: &mut Option<Vec<String>>) -> Panels {
    let ui = shell.ui();
    let view = ui.global::<NavicustView>();
    let say = ui.global::<BuildWords>();
    let (effects, bugs) = draft.with_words(shell, |words| {
        let mut effects: Vec<String> = alone
            .iter()
            .flat_map(|o| stats(o).into_iter().enumerate())
            .filter(|(_, s)| s.added() != 0)
            .map(|(i, s)| {
                // (The Regular memory's is in MB.)
                let n = s.added();
                let by = if i == 7 { format!("{}{}", if n > 0 { "+" } else { "" }, say.invoke_megabytes(n)) } else { format!("{n:+}") };
                view.invoke_stat(i as i32, by.into()).to_string()
            })
            .collect();
        effects.extend(alone.iter().flat_map(|o| o.stats.iter()).filter(|s| s.stat.added() != 0).map(|s| format!("{} {:+}", overview::stat_name(words, s), s.stat.added())));
        if let Some(o) = alone {
            effects.extend(overview::ability_list(words, &o.abilities));
        }
        let bugs: Vec<(String, String, String)> = alone
            .iter()
            .flat_map(|o| {
                o.bugs.iter().map(move |b| {
                    let (name, extent) = overview::bug(words, b);
                    let note = overview::bug_note(words, o, b);
                    let row_text = crate::lang::format_bug_with_note(&name, note.as_deref(), words.i18n.code);
                    let full_line = overview::bug_line(words, o, b);
                    (row_text, extent, full_line)
                })
            })
            .collect();
        (effects, bugs)
    });
    let before = was.replace(bugs.iter().map(|b| b.2.clone()).collect());
    let effect_lines: Vec<EffectLine> = effects.iter().map(|e| EffectLine { kind: EffectKind::Effect, text: e.into(), ..Default::default() }).collect();
    let bug_lines: Vec<EffectLine> = bugs
        .iter()
        .map(|b| EffectLine { kind: EffectKind::Bug, text: b.0.as_str().into(), extent: b.1.as_str().into(), fresh: before.as_ref().is_some_and(|was| !was.contains(&b.2)) })
        .collect();
    let more = |n: i32| say.invoke_more(n);
    Panels {
        effects: fitted(EffectKind::Effects, effect_lines, more),
        bugs: fitted(EffectKind::Bugs, bug_lines, more),
        effect_items: overview::items(effects),
        bug_items: overview::items(bugs.into_iter().map(|b| b.2)),
    }
}

/// A color by its name, as the app draws a program in it.
/// A shape's cells' box, row by row, and how many cells a row (none: a shape with no cells).
fn boxed(shape: &grid::Shape) -> (Vec<bool>, i32) {
    let cells: Vec<(usize, usize)> = shape.iter().enumerate().flat_map(|(y, r)| r.iter().enumerate().filter(|(_, c)| **c).map(move |(x, _)| (x, y))).collect();
    let (Some(left), Some(right)) = (cells.iter().map(|c| c.0).min(), cells.iter().map(|c| c.0).max()) else { return (Vec::new(), 0) };
    let (top, bottom) = (cells.iter().map(|c| c.1).min().unwrap_or(0), cells.iter().map(|c| c.1).max().unwrap_or(0));
    ((top..=bottom).flat_map(|y| (left..=right).map(move |x| shape[y][x])).collect(), (right - left + 1) as i32)
}

/// A piece's cells, each from (dx, dy), with the sides of it that are the piece's edge and whether the crossing at
/// its lower right corner is within it.
fn piece(cells: &[(i32, i32)], (dx, dy): (i32, i32)) -> Vec<PieceCell> {
    let has = |x: i32, y: i32| cells.contains(&(x, y));
    cells
        .iter()
        .map(|&(x, y)| PieceCell {
            x: x - dx,
            y: y - dy,
            top: !has(x, y - 1),
            right: !has(x + 1, y),
            bottom: !has(x, y + 1),
            left: !has(x - 1, y),
            corner: has(x + 1, y) && has(x, y + 1) && has(x + 1, y + 1),
        })
        .collect()
}

/// The color bar's boxes: `slots` of them, each one of `colors` (the colors placed, in the order placed) or empty, then
/// one for each color past them, which spills out of the bar (the color bug's).
fn color_bar(colors: &[String], slots: usize) -> Vec<ColorSlot> {
    (0..slots.max(colors.len())).map(|i| ColorSlot { tone: colors.get(i).map_or_else(Default::default, |c| tone(Some(c))), filled: i < colors.len() }).collect()
}

/// `items` under their title, in the panel's room: all of them, or as many as fit less one with how many more there
/// are; none as one line that says so.
fn fitted(title: EffectKind, items: Vec<EffectLine>, more: impl Fn(i32) -> slint::SharedString) -> Vec<EffectLine> {
    let mut out = vec![EffectLine { kind: title, ..Default::default() }];
    if items.is_empty() {
        out.push(EffectLine { kind: EffectKind::Nothing, ..Default::default() });
    } else if items.len() <= LINES {
        out.extend(items);
    } else {
        let n = items.len() - (LINES - 1);
        out.extend(items.into_iter().take(LINES - 1));
        out.push(EffectLine { kind: EffectKind::More, text: more(n as i32), ..Default::default() });
    }
    out
}

impl Navicust {
    /// The game's grid, read the first time it is asked for, and the part of the engine's grid drawn: what any of
    /// the game's boards has a cell on (EXE6's 7x7, EXE5's and EXE4's 5x5 in its middle).
    fn grid(&mut self, draft: &Draft) -> Option<&GridData> {
        if self.data.is_none() {
            let content = draft.content();
            let module = crate::builds::module_data(content, &draft.kit.game, grid::MODULE);
            let data = grid::read(content, module.as_ref());
            if let Some(d) = &data {
                (self.first, self.columns) = drawn(d);
            }
            self.data = Some(data);
        }
        self.data.as_ref().and_then(Option::as_ref)
    }

    /// A drawn cell's place on the engine's grid, by its index in the drawn grid.
    fn cell_at(&self, index: i32) -> (i32, i32) {
        let n = self.columns.max(1);
        (self.first + index.max(0) % n, self.first + index.max(0) / n)
    }

    /// The drawn cell's index of a place on the engine's grid.
    fn index_of(&self, (x, y): (i32, i32)) -> i32 {
        (y - self.first) * self.columns + (x - self.first)
    }

    /// Indices into `d.colors[piece]` that are legally pickable under the build's ruleset.
    fn legal_colors(&self, draft: &Draft, piece: u16) -> Vec<u8> {
        let Some(Some(d)) = &self.data else { return Vec::new() };
        d.colors
            .get(&piece)
            .map(|colors| {
                colors
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| draft.navicust_color_allowed(EntryHandle(piece), c))
                    .map(|(i, _)| i as u8)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The game's programs in its library's order, each once (hiding programs with no legally pickable colors),
    /// and its ModTools EX codes if the game defines them.
    fn list(&mut self, draft: &Draft) {
        let Some(d) = self.grid(draft).cloned() else {
            self.programs.clear();
            self.ex_codes.clear();
            return;
        };
        let content = draft.content();
        let mut programs: Vec<((), EntryHandle)> = content.defs.entries_of(&d.collection).into_iter().map(|h| ((), h)).collect();
        draft.kit.order.entries(content, &d.collection, &mut programs);
        self.programs = programs.iter().map(|&(_, h)| h.0).filter(|&p| !self.legal_colors(draft, p).is_empty()).collect();
        if let Some(ex_coll) = &d.ex_code_collection {
            let mut exs: Vec<((), EntryHandle)> = content.defs.entries_of(ex_coll).into_iter().map(|h| ((), h)).collect();
            draft.kit.order.entries(content, ex_coll, &mut exs);
            self.ex_codes = exs.into_iter().map(|(_, h)| h.0).collect();
        } else {
            self.ex_codes.clear();
        }
    }

    /// Filter the EX code list by side-effect category (`ex_filter`) and search query (`ex_search`).
    fn search_ex_list(&mut self, shell: &Shell, draft: &Draft) {
        let Some(Some(d)) = &self.data else {
            self.ex_rows.clear();
            return;
        };
        let query = Query::with_options(&self.ex_search, shell.settings.search_options());
        let filter = self.ex_filter;
        let matches_filter = |h: u16| -> bool {
            let bug = d.ex_codes.get(&h).and_then(|info| info.ex_bug.as_deref());
            match filter {
                1 => bug.is_none(),
                2 => bug == Some("custom_1"),
                3 => bug == Some("custom_2"),
                4 => bug == Some("poison_trail"),
                _ => true,
            }
        };
        let matched: Vec<u16> = draft.with_words(shell, |words| {
            let extra = if query.is_empty() { &[] } else { words.kit.extra_locales() };
            let mut hits: Vec<(Tier, u16)> = self
                .ex_codes
                .iter()
                .copied()
                .filter(|&h| matches_filter(h))
                .filter_map(|h| {
                    if let Some(tier) = query.match_entry(words.names, extra, EntryHandle(h), None, None) {
                        return Some((tier, h));
                    }
                    // Also allow matching by the classic 8-char EX code string.
                    if !query.is_empty()
                        && let Some(info) = d.ex_codes.get(&h)
                        && info.code.to_ascii_lowercase().contains(&self.ex_search.trim().to_ascii_lowercase())
                    {
                        return Some((Tier::Description, h));
                    }
                    None
                })
                .collect();
            if !query.is_empty() {
                hits.sort_by_key(|(tier, _)| *tier);
            }
            hits.into_iter().map(|(_, h)| h).collect()
        });
        self.ex_rows.clear();
        if query.is_empty() && filter == 0 {
            self.ex_rows.push(None);
        }
        self.ex_rows.extend(matched.into_iter().map(Some));
    }

    /// The list's rows: the programs matched by the search (name, pinyin/romaji, English/key, or description),
    /// ranked by match tier while preserving library order within each tier.
    fn search_list(&mut self, shell: &Shell, draft: &Draft) {
        let query = Query::with_options(&self.search, shell.settings.search_options());
        self.rows = draft.with_words(shell, |words| {
            let extra = if query.is_empty() { &[] } else { words.kit.extra_locales() };
            let mut matched: Vec<(Tier, u16)> = self
                .programs
                .iter()
                .copied()
                .filter_map(|piece| query.match_entry(words.names, extra, EntryHandle(piece), None, None).map(|tier| (tier, piece)))
                .collect();
            if !query.is_empty() {
                matched.sort_by_key(|(tier, _)| *tier);
            }
            matched.into_iter().map(|(_, piece)| piece).collect()
        });
    }

    /// The color chosen for `piece` (its place among `d.colors[piece]`): the one chosen on its row if still legal,
    /// else that of the copy the build has placed first if legal, else its first legal color.
    fn color(&self, draft: &Draft, piece: u16) -> u8 {
        let legal = self.legal_colors(draft, piece);
        if let Some(&c) = self.chosen.get(&piece)
            && (legal.is_empty() || legal.contains(&c))
        {
            return c;
        }
        let Some(Some(d)) = &self.data else { return 0 };
        let placed = grid::placed(draft.content(), draft.side()).into_iter().find(|p| p.piece == piece).and_then(|p| p.color);
        if let Some(idx) = placed.and_then(|name| d.colors.get(&piece)?.iter().position(|c| *c == name)).map(|i| i as u8)
            && (legal.is_empty() || legal.contains(&idx))
        {
            return idx;
        }
        legal.first().copied().unwrap_or(0)
    }

    /// Row `row`'s program in its color chosen.
    fn row(&self, draft: &Draft, row: usize) -> Option<(u16, u8)> {
        self.rows.get(row).map(|&piece| (piece, self.color(draft, piece)))
    }

    /// How many legally pickable colors `piece` comes in.
    fn colors(&self, draft: &Draft, piece: u16) -> usize {
        self.legal_colors(draft, piece).len().max(1)
    }

    /// Choose legal swatch `color` for row `row`'s program: its row and the strip show it, and the next copy taken is of it.
    fn choose_color(&mut self, shell: &mut Shell, draft: &Draft, row: usize, color: usize) {
        let Some(&piece) = self.rows.get(row) else { return };
        let legal = self.legal_colors(draft, piece);
        let Some(&real) = legal.get(color) else { return };
        self.row = row;
        self.chosen.insert(piece, real);
        self.show_list(shell, draft);
        self.show_strip(shell, draft);
    }

    /// The board of the build, as the game's data have it.
    fn board<'d>(d: &'d GridData, draft: &Draft) -> Option<&'d Vec<Vec<u8>>> {
        d.board_of(draft.content(), draft.side()).and_then(|b| d.boards.get(b))
    }

    /// The board, the pieces on it and the piece in hand.
    fn show_board(&self, shell: &Shell, draft: &Draft) {
        let ui = shell.ui();
        let view = ui.global::<NavicustView>();
        let Some(Some(d)) = &self.data else { return view.set_board(false) };
        let Some(board) = Navicust::board(d, draft) else { return view.set_board(false) };
        let parts = grid::placed(draft.content(), draft.side());
        let taken = d.occupied(&parts);
        let style = d.current_style(draft.content(), draft.side());
        let off_indices: Vec<usize> = parts
            .iter()
            .enumerate()
            .filter(|(_, p)| p.color.as_deref().is_some_and(|c| !d.is_color_compatible(style.as_deref(), c)))
            .map(|(i, _)| i)
            .collect();
        let bypass_idx = (d.error_bypass_limit.unwrap_or(0) >= 1 && off_indices.len() == 1 && d.ex_code(draft.content(), draft.side()).is_none()).then(|| off_indices[0]);
        let flagged_parts: Vec<bool> = (0..parts.len()).map(|i| Navicust::placed_flagged(draft, &parts, i)).collect();
        let mut badged = vec![false; parts.len()];
        let mut mod_badged = false;
        let (first, n) = (self.first, self.columns);
        let mut cells = Vec::with_capacity((n * n).max(0) as usize);
        for y in first..first + n {
            for x in first..first + n {
                let kind = match kind_at(board, x, y) {
                    b'o' => CellKind::Board,
                    b'f' => CellKind::Out,
                    _ => CellKind::None,
                };
                let here = taken.get(&(x, y));
                let on = here.and_then(|&i| parts.get(i));
                let flagged = here.is_some_and(|&i| flagged_parts.get(i).copied().unwrap_or(false));
                let flagged_badge = flagged
                    && here.is_some_and(|&i| {
                        let first_cell = !badged[i];
                        badged[i] = true;
                        first_cell
                    });
                let mod_bypass = !flagged && here.is_some_and(|&i| bypass_idx == Some(i));
                let mod_bypass_badge = mod_bypass && !mod_badged;
                if mod_bypass_badge {
                    mod_badged = true;
                }
                // A side is the piece's edge where the cell past it isn't of the same piece; a corner's crossing is
                // within the piece where its four cells are all of it, else on its edge.
                let edge = |dx: i32, dy: i32| taken.get(&(x + dx, y + dy)) != here;
                let crossing = |dx: i32, dy: i32| match here {
                    None => Crossing::None,
                    Some(_) if !edge(dx, 0) && !edge(0, dy) && !edge(dx, dy) => Crossing::Within,
                    Some(_) => Crossing::Edge,
                };
                cells.push(GridCell {
                    kind,
                    filled: on.is_some(),
                    tone: on.map_or_else(Default::default, |p| tone(p.color.as_deref())),
                    plus: on.is_some_and(|p| d.plus.contains(&p.piece)),
                    flagged,
                    flagged_badge,
                    mod_bypass,
                    mod_bypass_badge,
                    top: edge(0, -1),
                    right: edge(1, 0),
                    bottom: edge(0, 1),
                    left: edge(-1, 0),
                    top_left: crossing(-1, -1),
                    top_right: crossing(1, -1),
                    bottom_left: crossing(-1, 1),
                    bottom_right: crossing(1, 1),
                });
            }
        }
        // The board's own cells, which a white line goes around where a ring of out-of-bounds cells is round them.
        let size = board.len() as i32;
        let own: Vec<(i32, i32)> = (0..size).flat_map(|y| (0..size).map(move |x| (x, y))).filter(|&(x, y)| kind_at(board, x, y) == b'o').collect();
        let low = |f: fn(&(i32, i32)) -> i32| own.iter().map(f).min().unwrap_or(0);
        let high = |f: fn(&(i32, i32)) -> i32| own.iter().map(f).max().unwrap_or(0);
        view.set_board(true);
        view.set_columns(n);
        view.set_cells(ModelRc::new(VecModel::from(cells)));
        view.set_command(d.command_line.map_or(-1, |r| r as i32 - first));
        view.set_ring(board.iter().any(|r| r.contains(&b'f')));
        view.set_board_x(low(|c| c.0) - first);
        view.set_board_y(low(|c| c.1) - first);
        view.set_board_columns(high(|c| c.0) - low(|c| c.0) + 1);
        view.set_board_rows(high(|c| c.1) - low(|c| c.1) + 1);
        view.set_placed(parts.len() as i32);
        view.set_clearable(!self.empty(draft));
        // The color bar, as the game's NaviCust screen has it (docs/design/app-ui.md §2.76): its slots each a color
        // placed, in the order placed, or empty; then each color past them, spilling out of it (the color bug).
        let (bar, slots) = match d.color_bar {
            Some(slots) => (color_bar(&grid::colors_placed(&parts), slots), slots),
            None => (Vec::new(), 0),
        };
        view.set_color_bar(ModelRc::new(VecModel::from(bar)));
        view.set_bar_slots(slots as i32);
        view.set_bar_room(slots.max(d.colors_in_all()) as i32);
        // The piece in hand, by its cells from the cell it is held by.
        match &self.held {
            Some(h) => {
                let shape = d.shape(h.piece, h.compressed, h.rotation);
                let (cx, cy) = (self.at.0 - h.grab.0, self.at.1 - h.grab.1);
                let held = piece(&grid::cells(&shape, cx, cy), self.at);
                let color = d.colors.get(&h.piece).and_then(|c| c.get(h.color as usize)).cloned();
                view.set_held_fits(d.misfit(board, &parts, &shape, cx, cy).is_none());
                view.set_held(ModelRc::new(VecModel::from(held)));
                view.set_held_tone(tone(color.as_deref()));
                view.set_held_plus(d.plus.contains(&h.piece));
                // (C's hint: Uncompress where it can be: the user, "compress key on the navicust view should say
                // uncompress if uncompress is possible".)
                view.set_held_compresses(d.compresses(h.piece));
                view.set_held_compressed(h.compressed && d.compresses(h.piece));
                view.set_glide(self.glide);
                view.set_grab_x(self.at.0 - first);
                view.set_grab_y(self.at.1 - first);
                view.set_holding(true);
            }
            None => view.set_holding(false),
        }
        view.set_over_list(self.held.is_some() && self.over_list);
        view.set_lifted(self.lifted);
        view.set_turned(self.turned);
        view.set_turn_way(self.turn_way);
        view.set_refused_seq(self.refused);
        view.set_notice(self.notice.clone().unwrap_or_default().into());
    }

    /// Whether placed NaviCust piece `entry` (its index in `parts`) has any build/ruleset problem attached to it
    /// (e.g. unobtainable color/program, DS-only under GBA rules, disallowed, overlap, or version mixing, S-167).
    fn placed_flagged(draft: &Draft, parts: &[grid::Placed], entry: usize) -> bool {
        let own = piece_entry_flagged(&draft.checked.problems, entry);
        let mixed = parts.get(entry).and_then(|p| draft.mixing(Registry::Entry, &Item::of(p.piece))).is_some();
        own || mixed
    }

    /// The build's problems about a placed copy of program `piece` (its place in the list, from 0), the ruleset's among
    /// them (a program it holds back, or a version's in a build that mixes versions under one version per build).
    fn problems<'d>(draft: &'d Draft, piece: u16) -> Vec<&'d saito_match::check::Problem> {
        let parts = grid::placed(draft.content(), draft.side());
        let at: Vec<usize> = parts.iter().enumerate().filter(|(_, p)| p.piece == piece).map(|(i, _)| i).collect();
        let mixed = draft.mixing(Registry::Entry, &Item::of(piece)).filter(|_| !at.is_empty());
        let own = draft.checked.problems.iter().filter(|p| p.field.as_deref() == Some(grid::PIECES_FIELD) && at.iter().any(|&e| p.at(e)));
        own.chain(mixed).collect()
    }

    /// The NaviCust's problems about no placed program (its board's size, a NaviCust on a navi that compiles none, a
    /// fact of it a build made by hand states wrong): every program's strip says them after its own
    /// (docs/design/app-ui.md §2.66).
    fn unplaced<'d>(&self, draft: &'d Draft) -> Vec<&'d saito_match::check::Problem> {
        let placed = grid::placed(draft.content(), draft.side()).len();
        let on_a_piece = |p: &saito_match::check::Problem| {
            matches!(p.what, saito_match::Wrong::Mixed { .. }) || (p.field.as_deref() == Some(grid::PIECES_FIELD) && p.entry.is_some_and(|e| e < placed))
        };
        draft.pane_problems(&self.fields(draft.content()), false).into_iter().filter(|p| !on_a_piece(p)).collect()
    }

    /// The list: each program in its color chosen, its colors, where that color's part is and how many copies of it
    /// are placed, its name red where the build's problems are about a placed copy; over it, on a phone, what the game's
    /// rules have against the NaviCust, a placed program or the whole (docs/design/app-ui.md §2.66).
    fn show_list(&self, shell: &Shell, draft: &Draft) {
        let ui = shell.ui();
        let view = ui.global::<NavicustView>();
        view.set_in_list(self.in_list);
        let Some(Some(d)) = &self.data else { return view.set_programs(ModelRc::default()) };
        let parts = grid::placed(draft.content(), draft.side());
        let board = Navicust::board(d, draft);
        let style = d.current_style(draft.content(), draft.side());
        let off_count = parts.iter().filter(|p| p.color.as_deref().is_some_and(|c| !d.is_color_compatible(style.as_deref(), c))).count();
        let has_ex = d.ex_code(draft.content(), draft.side()).is_some();
        let bypass_limit = d.error_bypass_limit.unwrap_or(1);
        let slot_occupied = has_ex || off_count >= bypass_limit;
        let rows: Vec<ProgramRow> = draft.with_words(shell, |words| {
            self.rows
                .iter()
                .map(|&piece| {
                    let color = self.color(draft, piece);
                    let legal = self.legal_colors(draft, piece);
                    let name = d.colors.get(&piece).and_then(|c| c.get(color as usize)).cloned();
                    // (The ruleset holds a program back whole: each of its colors' parts with it.)
                    let allowed = draft.allows(grid::PIECES_FIELD, piece);
                    let colors: Vec<ProgramColor> = legal
                        .iter()
                        .filter_map(|&idx| d.colors.get(&piece)?.get(idx as usize))
                        .map(|c| {
                            let off = !d.is_color_compatible(style.as_deref(), c);
                            ProgramColor { tone: tone(Some(c)), off_color: off, off_color_conflict: off && slot_occupied }
                        })
                        .collect();
                    let swatch = legal.iter().position(|&idx| idx == color).unwrap_or(0) as i32;
                    let copies: Vec<&grid::Placed> = parts.iter().filter(|p| p.piece == piece && p.color == name).collect();
                    // (The build's problems are about a placed copy of it: the game's rules', or the ruleset holds it back.)
                    let flagged = !Navicust::problems(draft, piece).is_empty();
                    let off_color = name.as_deref().is_some_and(|c| !d.is_color_compatible(style.as_deref(), c));
                    let mod_bypass = off_color && !copies.is_empty() && !flagged && !has_ex && off_count == 1;
                    let off_color_conflict = off_color && (flagged || (!mod_bypass && slot_occupied));
                    // (A copy over the ring is out of bounds: no error, the rules bug it.)
                    let out = copies.iter().any(|p| board.is_some_and(|b| grid::cells(&d.shape(p.piece, p.compressed, p.rotation), p.x, p.y).iter().any(|&(x, y)| kind_at(b, x, y) == b'f')));
                    let state = match &self.held {
                        Some(h) if h.piece == piece => ProgramState::Held,
                        _ if out => ProgramState::Out,
                        _ if !copies.is_empty() => ProgramState::Placed,
                        // (One the build's ruleset doesn't allow says so in the error red where it isn't
                        // placed, the row dimmed: it can't be taken. A build that has it placed all the same says
                        // where, its name in the error red.)
                        _ if !allowed => ProgramState::NotAllowed,
                        _ => ProgramState::None,
                    };
                    ProgramRow {
                        name: words.names.entry(EntryHandle(piece)).into(),
                        tone: tone(name.as_deref()),
                        plus: d.plus.contains(&piece),
                        state,
                        copies: copies.len() as i32,
                        colors: ModelRc::new(VecModel::from(colors)),
                        color: swatch,
                        flagged,
                        off_color,
                        off_color_conflict,
                        mod_bypass,
                    }
                })
                .collect()
        });
        view.set_programs(ModelRc::new(VecModel::from(rows)));
        view.set_problems(draft.pane_line(shell, &self.fields(draft.content()), false).into());
        // (The rows' colors' column is as wide as the most of them, so their states line up.)
        view.set_most_colors(self.rows.iter().map(|&piece| self.colors(draft, piece)).max().unwrap_or(1) as i32);
    }

    /// What the NaviCust does and the bugs it brings (`own_overview`: each number it changes, the rules' own stats
    /// among them ("Soul time +1"), the programs at work that give an ability, each bug by its full name and its
    /// level or amount); a patch card's bugs aren't its. A bug that wasn't there before pulses.
    fn show_effects(&mut self, shell: &Shell, draft: &mut Draft) {
        let content = draft.content().clone();
        let side = draft.side().clone();
        let game = draft.kit.game.clone();
        let alone = own_overview(&content, &game, &side, &mut draft.checked);
        let panels = effect_panels(shell, draft, alone.as_ref(), &mut self.bugs);
        let ui = shell.ui();
        let view = ui.global::<NavicustView>();
        view.set_effects(ModelRc::new(VecModel::from(panels.effects)));
        view.set_bugs(ModelRc::new(VecModel::from(panels.bugs)));
        view.set_effect_items(panels.effect_items);
        view.set_bug_items(panels.bug_items);
    }

    /// Style quick-switcher bar and ModTools single-slot card (populated purely from game board data).
    fn show_modtools(&self, shell: &Shell, draft: &Draft) {
        let ui = shell.ui();
        let view = ui.global::<NavicustView>();
        let Some(Some(d)) = &self.data else {
            view.set_has_style_bar(false);
            view.set_has_modtools(false);
            return;
        };
        let content = draft.content();
        let side = draft.side();
        let style = d.current_style(content, side);
        let has_style = d.has_style_colors();
        view.set_has_style_bar(has_style);
        if has_style {
            let bonus = d.style_bonus_color(style.as_deref());
            let style_choice_id = d.style_fact.as_deref().unwrap_or("");
            let style_label = draft.with_words(shell, |words| {
                if let Some(st) = style.as_deref() {
                    words.names.text("builds", &format!("{style_choice_id}.{st}")).unwrap_or_else(|| st.to_string())
                } else {
                    String::new()
                }
            });
            view.set_style_name(style_label.into());
            view.set_style_has_bonus(bonus.is_some());
            view.set_style_tone(tone(bonus));
            let allowed: Vec<AllowedColor> = d
                .allowed_colors_for(style.as_deref())
                .into_iter()
                .map(|c| {
                    let is_bonus = bonus == Some(c.as_str());
                    AllowedColor { tone: tone(Some(&c)), bonus: is_bonus }
                })
                .collect();
            view.set_allowed_colors(ModelRc::new(VecModel::from(allowed)));
        } else {
            view.set_allowed_colors(ModelRc::default());
        }

        let has_mod = d.has_modtools();
        view.set_has_modtools(has_mod);
        if !has_mod {
            view.set_ex_warn(SharedString::default());
            return;
        }

        let parts = grid::placed(content, side);
        let off_parts: Vec<&grid::Placed> = parts
            .iter()
            .filter(|p| p.color.as_deref().is_some_and(|c| !d.is_color_compatible(style.as_deref(), c)))
            .collect();
        let ex_entry = d.ex_code(content, side);
        let limit = d.error_bypass_limit.unwrap_or(1);
        let used = off_parts.len() + usize::from(ex_entry.is_some());
        let ex_field = d.ex_code_field.as_deref().unwrap_or(grid::EX_CODE_FIELD);
        let ex_banned = ex_entry.is_some_and(|h| !draft.allows(ex_field, h));

        let ex_bug_text = |h: u16| -> (String, bool) {
            match d.ex_codes.get(&h).and_then(|i| i.ex_bug.as_deref()) {
                Some("custom_1") => (view.invoke_ex_bug_label(1).to_string(), true),
                Some("custom_2") => (view.invoke_ex_bug_label(2).to_string(), true),
                Some("poison_trail") => (view.invoke_ex_bug_label(3).to_string(), true),
                _ => (view.invoke_ex_bug_label(0).to_string(), false),
            }
        };

        let (ex_name, ex_bug, ex_has_bug) = match ex_entry {
            Some(h) => {
                let name = draft.with_words(shell, |words| words.names.entry(EntryHandle(h)));
                let (bug, has) = ex_bug_text(h);
                (name, bug, has)
            }
            None => (String::new(), String::new(), false),
        };
        let (bypass_name, bypass_tone, bypass_code) = match off_parts.first() {
            Some(p) => {
                let name = draft.with_words(shell, |words| words.names.entry(EntryHandle(p.piece)));
                let code = d.error_code_for(content, p.piece, style.as_deref()).unwrap_or_default();
                (name, tone(p.color.as_deref()), code)
            }
            None => (String::new(), Default::default(), String::new()),
        };

        let (mod_state, summary, hint) = if off_parts.len() > limit {
            (4, view.invoke_mod_summary_over(off_parts.len() as i32, limit as i32), view.invoke_mod_hint_over(limit as i32))
        } else if !off_parts.is_empty() && ex_entry.is_some() {
            (3, view.invoke_mod_summary_conflict(bypass_name.as_str().into(), ex_name.as_str().into()), view.invoke_mod_hint_conflict())
        } else if !off_parts.is_empty() {
            (2, view.invoke_mod_summary_bypass(bypass_name.as_str().into(), bypass_code.as_str().into()), view.invoke_mod_hint_bypass())
        } else if ex_entry.is_some() {
            if ex_banned {
                (5, view.invoke_mod_summary_ex(ex_name.as_str().into()), view.invoke_mod_hint_banned())
            } else {
                let h = if ex_has_bug { view.invoke_mod_hint_ex_bug(ex_bug.as_str().into()) } else { view.invoke_mod_hint_ex_clean() };
                (1, view.invoke_mod_summary_ex(ex_name.as_str().into()), h)
            }
        } else {
            (0, view.invoke_mod_summary_idle(), view.invoke_mod_hint_idle())
        };

        view.set_mod_state(mod_state);
        view.set_mod_used(used as i32);
        view.set_mod_limit(limit as i32);
        view.set_mod_has_ex(ex_entry.is_some());
        view.set_mod_ex_name(ex_name.into());
        view.set_mod_ex_bug(ex_bug.into());
        view.set_mod_ex_has_bug(ex_has_bug);
        view.set_mod_has_bypass(!off_parts.is_empty());
        view.set_mod_bypass_name(bypass_name.into());
        view.set_mod_bypass_tone(bypass_tone);
        view.set_mod_bypass_code(bypass_code.into());
        view.set_mod_summary(summary);
        view.set_mod_hint(hint);

        let warn = if off_parts.is_empty() {
            SharedString::default()
        } else {
            let names: Vec<String> = draft.with_words(shell, |words| off_parts.iter().map(|p| words.names.entry(EntryHandle(p.piece))).collect());
            view.invoke_ex_warn_text(names.join(", ").into())
        };
        view.set_ex_warn(warn);
    }

    /// Populate the ModTools EX Code picker list.
    fn show_ex_list(&self, shell: &Shell, draft: &Draft) {
        let ui = shell.ui();
        let view = ui.global::<NavicustView>();
        view.set_ex_search(self.ex_search.as_str().into());
        view.set_ex_filter(self.ex_filter);
        let Some(Some(d)) = &self.data else {
            view.set_ex_rows(ModelRc::default());
            return;
        };
        let active = d.ex_code(draft.content(), draft.side());
        let ex_field = d.ex_code_field.as_deref().unwrap_or(grid::EX_CODE_FIELD);
        let rows: Vec<ExCodeRow> = draft.with_words(shell, |words| {
            self.ex_rows
                .iter()
                .map(|item| match item {
                    None => ExCodeRow {
                        name: view.invoke_ex_none_name(),
                        code: SharedString::default(),
                        description: view.invoke_ex_none_desc(),
                        bug_text: SharedString::default(),
                        has_bug: false,
                        selected: active.is_none(),
                        allowed: true,
                    },
                    Some(h) => {
                        let info = d.ex_codes.get(h);
                        let (bug_text, has_bug) = match info.and_then(|i| i.ex_bug.as_deref()) {
                            Some("custom_1") => (view.invoke_ex_bug_label(1), true),
                            Some("custom_2") => (view.invoke_ex_bug_label(2), true),
                            Some("poison_trail") => (view.invoke_ex_bug_label(3), true),
                            _ => (view.invoke_ex_bug_label(0), false),
                        };
                        ExCodeRow {
                            name: words.names.entry(EntryHandle(*h)).into(),
                            code: info.map(|i| i.code.as_str()).unwrap_or("").into(),
                            description: words.names.description(EntryHandle(*h)).map(|t| crate::games::one_line(&t)).unwrap_or_default().into(),
                            bug_text,
                            has_bug,
                            selected: active == Some(*h),
                            allowed: draft.allows(ex_field, *h),
                        }
                    }
                })
                .collect()
        });
        view.set_ex_rows(ModelRc::new(VecModel::from(rows)));
    }

    /// Populate the Style quick-switcher choices from `Builds::choices`.
    fn show_style_list(&self, shell: &Shell, draft: &Draft) {
        let ui = shell.ui();
        let view = ui.global::<NavicustView>();
        let Some(Some(d)) = &self.data else {
            view.set_style_rows(ModelRc::default());
            return;
        };
        let Some(style_fact) = d.style_fact.as_deref() else {
            view.set_style_rows(ModelRc::default());
            return;
        };
        let Some(choice) = draft.kit.builds.choices.iter().find(|c| c.id == style_fact || c.facts().contains(&style_fact)) else {
            view.set_style_rows(ModelRc::default());
            return;
        };
        let current = d.current_style(draft.content(), draft.side());
        let rows: Vec<StyleChoiceRow> = draft.with_words(shell, |words| {
            choice
                .presets
                .iter()
                .map(|preset| {
                    let bonus = d.style_bonus_color(Some(&preset.id));
                    let colors: Vec<AllowedColor> = d
                        .allowed_colors_for(Some(&preset.id))
                        .into_iter()
                        .map(|c| AllowedColor { tone: tone(Some(&c)), bonus: bonus == Some(c.as_str()) })
                        .collect();
                    let label = words.names.text("builds", &format!("{}.{}", choice.id, preset.id)).unwrap_or_else(|| preset.id.clone());
                    StyleChoiceRow {
                        name: label.into(),
                        selected: current.as_deref() == Some(preset.id.as_str()),
                        has_bonus: bonus.is_some(),
                        bonus_tone: tone(bonus),
                        colors: ModelRc::new(VecModel::from(colors)),
                    }
                })
                .collect()
        });
        view.set_style_rows(ModelRc::new(VecModel::from(rows)));
    }

    fn open_ex_sheet(&mut self, shell: &mut Shell, draft: &Draft) {
        self.search_ex_list(shell, draft);
        self.show_ex_list(shell, draft);
        let ui = shell.ui();
        let view = ui.global::<NavicustView>();
        let to = if self.ex_rows.is_empty() { crate::nav::Key::new("ex.search", 0) } else { crate::nav::Key::new("ex.list", 0) };
        view.set_ex_sheet(true);
        shell.nav.open(EX_SHEET, to);
        shell.sound.play(Cue::Pick);
    }

    fn close_ex_sheet(&mut self, shell: &mut Shell) -> bool {
        let ui = shell.ui();
        let view = ui.global::<NavicustView>();
        if !view.get_ex_sheet() {
            return false;
        }
        view.set_ex_sheet(false);
        shell.nav.close(EX_SHEET);
        true
    }

    fn open_style_sheet(&mut self, shell: &mut Shell, draft: &Draft) {
        self.show_style_list(shell, draft);
        let ui = shell.ui();
        let view = ui.global::<NavicustView>();
        let selected = (0..view.get_style_rows().row_count())
            .find(|&i| view.get_style_rows().row_data(i).is_some_and(|r| r.selected))
            .unwrap_or(0) as i32;
        view.set_style_sheet(true);
        shell.nav.open(STYLE_SHEET, crate::nav::Key::new("style.choice", selected));
        shell.sound.play(Cue::Pick);
    }

    fn close_style_sheet(&mut self, shell: &mut Shell) -> bool {
        let ui = shell.ui();
        let view = ui.global::<NavicustView>();
        if !view.get_style_sheet() {
            return false;
        }
        view.set_style_sheet(false);
        shell.nav.close(STYLE_SHEET);
        true
    }

    fn pick_ex_code(&mut self, shell: &mut Shell, draft: &mut Draft, row: usize) {
        let Some(&entry) = self.ex_rows.get(row) else { return };
        let Some(Some(d)) = self.data.clone() else { return };
        let ex_field = d.ex_code_field.as_deref().unwrap_or(grid::EX_CODE_FIELD);
        if let Some(h) = entry
            && !draft.allows(ex_field, h)
        {
            shell.sound.play(Cue::Refused);
            return;
        }
        let changed = draft.edit(|content, side| d.set_ex_code(content, side, entry));
        self.close_ex_sheet(shell);
        shell.sound.play(if entry.is_some() { Cue::Pick } else { Cue::Back });
        if changed {
            self.changed(shell, draft);
        }
    }

    fn clear_ex_code(&mut self, shell: &mut Shell, draft: &mut Draft) {
        let Some(Some(d)) = self.data.clone() else { return };
        if draft.edit(|content, side| d.set_ex_code(content, side, None)) {
            shell.sound.play(Cue::Back);
            self.changed(shell, draft);
        }
    }

    fn pick_style(&mut self, shell: &mut Shell, draft: &mut Draft, idx: usize) {
        let Some(Some(d)) = self.data.clone() else { return };
        let Some(style_fact) = d.style_fact.as_deref() else { return };
        let Some((choice_id, preset_id)) = draft
            .kit
            .builds
            .choices
            .iter()
            .find(|c| c.id == style_fact || c.facts().contains(&style_fact))
            .and_then(|c| c.presets.get(idx).map(|p| (c.id.clone(), p.id.clone())))
        else {
            return;
        };
        let kit = draft.kit.clone();
        let changed = draft.edit(|content, side| {
            let before = side.clone();
            if kit.builds.take_preset(content, side, &choice_id, &preset_id).is_err() {
                return false;
            }
            // If switching from normal to a Style Change while style_element is null, settle it cleanly.
            kit.builds.settle(content, side);
            *side != before
        });
        self.close_style_sheet(shell);
        shell.sound.play(Cue::Pick);
        if changed {
            self.changed(shell, draft);
        }
    }

    /// Everything shown anew: the build changed.
    fn changed(&mut self, shell: &Shell, draft: &mut Draft) {
        self.show_board(shell, draft);
        self.show_list(shell, draft);
        self.show_modtools(shell, draft);
        self.show_effects(shell, draft);
        self.show_strip(shell, draft);
    }

    /// Apply a grid edit to the build (and the piece in hand): whether the build changed.
    fn edit(&mut self, draft: &mut Draft, edit: Edit) -> bool {
        let Some(Some(d)) = &self.data else { return false };
        let held = &mut self.held;
        draft.edit(|content, side| grid::edit(d, content, side, held, edit))
    }

    /// Take a new copy of row `row`'s program in hand, its middle on the board's, whether or not copies of it are
    /// placed: compressed where it compresses, unless a copy already placed in its color says otherwise (a save
    /// compresses every copy of a program in one color alike).
    fn take(&mut self, shell: &mut Shell, draft: &mut Draft, row: usize) {
        let Some((piece, color)) = self.row(draft, row) else { return };
        self.row = row;
        // (One the build's ruleset holds back isn't taken: the strip says so, docs/design/app-ui.md §2.68.)
        if !draft.allows(grid::PIECES_FIELD, piece) {
            self.notice = Some(shell.ui().global::<BuildWords>().invoke_not_allowed_here().to_string());
            shell.sound.play(Cue::Refused);
            self.show_board(shell, draft);
            return;
        }
        let Some(Some(d)) = &self.data else { return };
        let name = d.colors.get(&piece).and_then(|c| c.get(color as usize)).cloned();
        // (Compressed, where it compresses (the user: "navicust pieces should default to compressed in the
        // editor"), unless a copy in its color is placed uncompressed: a save compresses every copy alike.)
        let copies: Vec<bool> = grid::placed(draft.content(), draft.side()).iter().filter(|p| p.piece == piece && p.color == name).map(|p| p.compressed).collect();
        let compressed = copies.first().copied().unwrap_or_else(|| d.compresses(piece));
        // (A piece already in hand from the board goes back where it was.)
        let changed = self.edit(draft, Edit::Hold(piece, color, compressed));
        let Some(board) = self.data.as_ref().and_then(Option::as_ref).and_then(|d| Navicust::board(d, draft)) else { return };
        let middle = board.len() as i32 / 2;
        self.at = (middle, middle);
        // (Where the pointer is, the mouse's next move says.)
        self.over_list = false;
        self.lifted += 1;
        self.glide = false;
        self.notice = None;
        shell.sound.play(Cue::Pick);
        if changed {
            self.changed(shell, draft);
        } else {
            self.show_board(shell, draft);
            self.show_list(shell, draft);
        }
        // (A phone's sheet shuts: the piece in hand is over the board.)
        self.close_sheet(shell);
        shell.nav.focus("cell", self.index_of(self.at));
    }

    /// Enter on cell (x, y): the piece in hand put down there (by the cell it is held by), or the piece there
    /// picked up by it. Whether the piece in hand couldn't be put down (it shakes, and the line says why).
    fn press(&mut self, shell: &mut Shell, draft: &mut Draft, at: (i32, i32)) -> bool {
        let Some(Some(d)) = &self.data else { return false };
        let parts = grid::placed(draft.content(), draft.side());
        match &self.held {
            Some(h) => {
                let (cx, cy) = (at.0 - h.grab.0, at.1 - h.grab.1);
                let shape = d.shape(h.piece, h.compressed, h.rotation);
                let misfit = Navicust::board(d, draft).and_then(|b| d.misfit(b, &parts, &shape, cx, cy));
                if let Some(wrong) = misfit {
                    self.refused += 1;
                    self.notice = Some(draft.with_words(shell, |words| words.wrong(&wrong)));
                    shell.sound.play(Cue::Refused);
                    self.show_board(shell, draft);
                    return true;
                }
                let dropped = piece(&grid::cells(&shape, cx, cy), (self.first, self.first));
                if self.edit(draft, Edit::Place(cx, cy)) {
                    self.notice = None;
                    shell.sound.play(Cue::Pick);
                    let ui = shell.ui();
                    let view = ui.global::<NavicustView>();
                    view.set_dropped(ModelRc::new(VecModel::from(dropped)));
                    view.set_dropped_seq(view.get_dropped_seq() + 1);
                    self.changed(shell, draft);
                }
            }
            None => {
                let Some(&i) = d.occupied(&parts).get(&at) else { return false };
                if self.edit(draft, Edit::PickUp(i, at.0, at.1)) {
                    self.at = at;
                    self.over_list = false;
                    self.lifted += 1;
                    self.glide = false;
                    shell.sound.play(Cue::Pick);
                    self.changed(shell, draft);
                }
            }
        }
        false
    }

    /// The placed piece at `i` taken off (Del or a right click on it, or on its program's row: its last copy).
    fn take_off(&mut self, shell: &mut Shell, draft: &mut Draft, i: Option<usize>) {
        match i {
            Some(i) if self.edit(draft, Edit::Remove(i)) => {
                shell.sound.play(Cue::Back);
                self.changed(shell, draft);
            }
            _ => shell.sound.play(Cue::Refused),
        }
    }

    /// Nothing is placed, nor picked up off the board, nor equipped as an EX code: CLEAR has nothing to take off.
    fn empty(&self, draft: &Draft) -> bool {
        let has_ex = self.data.as_ref().and_then(Option::as_ref).is_some_and(|d| d.ex_code(draft.content(), draft.side()).is_some());
        grid::placed(draft.content(), draft.side()).is_empty() && self.held.as_ref().is_none_or(|h| h.origin.is_none()) && !has_ex
    }

    /// CLEAR, answered: every placed program taken off the board (the board kept), any EX code cleared, and the piece in hand dropped, as
    /// one change. The cursor goes to the list.
    fn clear(&mut self, shell: &mut Shell, draft: &mut Draft) {
        let mut changed = self.edit(draft, Edit::Clear);
        if let Some(Some(d)) = self.data.clone()
            && draft.edit(|content, side| d.set_ex_code(content, side, None))
        {
            changed = true;
        }
        self.notice = None;
        self.over_list = false;
        if changed {
            shell.sound.play(Cue::Back);
        }
        self.changed(shell, draft);
        if shell.scale.phone {
            shell.nav.focus(OPEN, 0);
        } else {
            shell.nav.focus("programs", 0);
        }
    }

    /// The last copy on the board of row `row`'s program, in its color.
    fn last_copy(&self, draft: &Draft, row: usize) -> Option<usize> {
        let Some(Some(d)) = &self.data else { return None };
        let (piece, color) = self.row(draft, row)?;
        let name = d.colors.get(&piece).and_then(|c| c.get(color as usize)).cloned();
        grid::placed(draft.content(), draft.side()).iter().rposition(|p| p.piece == piece && p.color == name)
    }

    /// The piece in hand back where it came from, nothing shown: one picked up off the board goes back on it, one
    /// taken from the list back into it. Whether the build changed.
    fn let_go(&mut self, draft: &mut Draft) -> bool {
        let Some(from_board) = self.held.as_ref().map(|h| h.origin.is_some()) else { return false };
        let changed = self.edit(draft, if from_board { Edit::PutBack } else { Edit::Drop });
        self.held = None;
        changed
    }

    /// The piece in hand back where it came from (a click off the board and the list).
    fn put_back(&mut self, shell: &mut Shell, draft: &mut Draft) {
        if self.held.is_none() {
            return;
        }
        self.let_go(draft);
        shell.sound.play(Cue::Back);
        self.changed(shell, draft);
    }

    /// The piece in hand over cell `at`, as the mouse takes it (the cursor goes there where it is a cell).
    fn follow(&mut self, shell: &mut Shell, draft: &Draft, at: (i32, i32)) {
        self.at = at;
        self.glide = true;
        self.notice = None;
        self.focus_cell(shell, at);
        self.show_board(shell, draft);
    }

    /// The cursor to cell `at`, where it is one (EXE6's corners aren't).
    fn focus_cell(&self, shell: &mut Shell, at: (i32, i32)) {
        let index = self.index_of(at);
        let real = shell.nav.registry().borrow().rect(&crate::nav::Key::new("cell", index)).is_some();
        if real {
            shell.nav.focus("cell", index);
        }
    }

    /// The drawn grid's cell under window point `at` (`x * 65536 + y`), from where the view lays its cells out;
    /// none off the grid.
    fn cell_under(&self, shell: &Shell, at: i32) -> Option<(i32, i32)> {
        let (x, y) = ((at >> 16) as f32, (at & 0xFFFF) as f32);
        let n = self.columns;
        let registry = shell.nav.registry();
        let registry = registry.borrow();
        let rect = |i: i32| registry.rect(&crate::nav::Key::new("cell", i));
        // (Two cells side by side give the grid's pitch: EXE6's corners are no cells.)
        let (i, a, b) = (0..n * n).filter(|i| i % n + 1 < n).find_map(|i| Some((i, rect(i)?, rect(i + 1)?)))?;
        let pitch = b.x - a.x;
        if pitch <= 0.0 {
            return None;
        }
        let (x0, y0) = (a.x - (i % n) as f32 * pitch, a.y - (i / n) as f32 * pitch);
        let (cx, cy) = (((x - x0) / pitch).floor() as i32, ((y - y0) / pitch).floor() as i32);
        ((0..n).contains(&cx) && (0..n).contains(&cy)).then_some((self.first + cx, self.first + cy))
    }

    /// Whether window point `at` (`x * 65536 + y`) is over the list (its rows and the room under them): a click
    /// there with a piece in hand puts it away into it.
    fn on_list(shell: &Shell, at: i32) -> bool {
        editor::over(shell, &["programs"], editor::pointer_at(at))
    }

    /// The pointer at `at` with no button held (or just let go), a piece in hand: over the board, the piece follows
    /// it from cell to cell (off the board it stays at the last cell it was over); over the list, the list shows that
    /// a click there puts it away.
    fn hover(&mut self, shell: &mut Shell, draft: &Draft, at: i32) {
        let cell = self.cell_under(shell, at);
        let over_list = cell.is_none() && Navicust::on_list(shell, at);
        let moved = cell.filter(|&c| c != self.at);
        let shown = over_list != self.over_list;
        self.over_list = over_list;
        match moved {
            Some(c) => self.follow(shell, draft, c),
            None if shown => self.show_board(shell, draft),
            None => {}
        }
    }

    /// What the mouse did (`PRESS_ROW` and the rest). A click acts as the button goes down, so a press that moves
    /// before it is let go is the same click, and the held button carries nothing.
    fn pointed(&mut self, shell: &mut Shell, draft: &mut Draft, phase: i32, value: i32) {
        match phase {
            // (A click on a program's row takes a new copy of it; with a piece in hand, it puts that away into the
            // list: "drag it back to where it came from".)
            PRESS_ROW => {
                shell.nav.used_pointer();
                self.wheel = 0;
                if self.held.is_some() {
                    self.put_away(shell, draft);
                } else {
                    self.activate(shell, draft, "programs", value);
                }
            }
            // (A click on the board puts the piece in hand down on the cell clicked, or it shakes and stays in hand;
            // with none, it picks up the placed piece there. One beside the cells puts the piece in hand back.)
            PRESS_BOARD => {
                shell.nav.used_pointer();
                self.wheel = 0;
                match (self.held.is_some(), self.cell_under(shell, value)) {
                    (true, Some(at)) => {
                        self.follow(shell, draft, at);
                        self.press(shell, draft, at);
                    }
                    (true, None) => self.put_back(shell, draft),
                    (false, Some(at)) => {
                        self.press(shell, draft, at);
                        self.focus_cell(shell, at);
                    }
                    (false, None) => {}
                }
            }
            // (Let go, the piece in hand comes under the pointer, and follows it.)
            RELEASE | HOVER if self.held.is_some() => self.hover(shell, draft, value),
            // (A notch turns it a quarter; a trackpad's small steps add up to one.)
            WHEEL if self.held.is_some() => {
                self.wheel += value;
                if self.wheel.abs() >= NOTCH {
                    self.turn(shell, draft, self.wheel < 0);
                    self.wheel = 0;
                }
            }
            // (A right click puts the piece in hand away into the list, whoever took it and from where: off the
            // board, never back where it was.)
            RIGHT_CLICK if self.held.is_some() => self.put_away(shell, draft),
            // (A click off the board and the list's rows with a piece in hand: on the list (the room under its rows),
            // it is put away into it; anywhere else, it goes back where it was, and a new copy, which had no place,
            // goes away.)
            PRESS_OFF if self.held.is_some() => {
                if Navicust::on_list(shell, value) {
                    self.put_away(shell, draft);
                } else {
                    self.put_back(shell, draft);
                }
            }
            // (With nothing in hand, a right click on a placed piece takes it off, as Del does; the cursor comes to
            // it first, as a click's does.)
            RIGHT_CLICK => {
                let Some(at) = self.cell_under(shell, value) else { return };
                shell.nav.used_pointer();
                self.focus_cell(shell, at);
                let Some(Some(d)) = &self.data else { return };
                let parts = grid::placed(draft.content(), draft.side());
                if let Some(&i) = d.occupied(&parts).get(&at) {
                    self.take_off(shell, draft, Some(i));
                }
            }
            _ => {}
        }
    }

    /// The piece in hand turned a quarter (`clockwise`, or back), about the cell it is held by.
    fn turn(&mut self, shell: &mut Shell, draft: &mut Draft, clockwise: bool) {
        self.edit(draft, Edit::Turn(clockwise));
        self.turned += 1;
        self.turn_way = if clockwise { 1 } else { -1 };
        self.notice = None;
        shell.sound.play(Cue::Cursor);
        self.show_board(shell, draft);
    }

    /// The piece in hand compressed, or not: refused where it has one shape alone.
    fn compress(&mut self, shell: &mut Shell, draft: &mut Draft) {
        let compresses = matches!((&self.data, &self.held), (Some(Some(d)), Some(h)) if d.compresses(h.piece));
        if !compresses {
            return shell.sound.play(Cue::Refused);
        }
        // (Its other shape is turned as it is and about the same middle, so it doesn't move: the cursor goes to the
        // cell it is held by, which is the one it was held by where the shape still has it.)
        let before = self.held.as_ref().map(|h| h.grab).unwrap_or_default();
        self.edit(draft, Edit::Compress);
        let after = self.held.as_ref().map(|h| h.grab).unwrap_or_default();
        self.at = (self.at.0 - before.0 + after.0, self.at.1 - before.1 + after.1);
        self.glide = false;
        self.notice = None;
        shell.sound.play(Cue::Cursor);
        self.show_board(shell, draft);
        if after != before {
            shell.nav.focus("cell", self.index_of(self.at));
        }
    }

    /// The piece in hand put away into the list (as the game's NaviCust does with B): one picked up off the board
    /// is taken off it.
    fn put_away(&mut self, shell: &mut Shell, draft: &mut Draft) {
        self.edit(draft, Edit::Drop);
        self.held = None;
        self.notice = None;
        shell.sound.play(Cue::Back);
        self.show_board(shell, draft);
        self.show_list(shell, draft);
        self.show_strip(shell, draft);
    }

    /// The focus target when opening a phone's programs sheet: the row the cursor was last on (clamped to the
    /// current filtered list), or the search field when the list is empty.
    fn sheet_focus(&self) -> crate::nav::Key {
        if self.rows.is_empty() {
            crate::nav::Key::new("programs.search", 0)
        } else {
            let row = self.row.min(self.rows.len().saturating_sub(1)) as i32;
            crate::nav::Key::new("programs", row)
        }
    }

    /// A phone's sheet of the programs opens, the focus on the row the cursor was last on (on its search, where the
    /// list is empty).
    fn open_sheet(&mut self, shell: &mut Shell) {
        let ui = shell.ui();
        let view = ui.global::<NavicustView>();
        let to = self.sheet_focus();
        view.set_sheet(true);
        shell.nav.open(SHEET, to);
    }

    /// The sheet shuts, if it is open (the focus back where it was under it): whether it was.
    fn close_sheet(&mut self, shell: &mut Shell) -> bool {
        let ui = shell.ui();
        let view = ui.global::<NavicustView>();
        if !view.get_sheet() {
            return false;
        }
        view.set_sheet(false);
        shell.nav.close(SHEET);
        true
    }

    /// The list's row the cursor is on, if it is on one.
    fn focused_row(&self, shell: &Shell) -> Option<usize> {
        shell.nav.focused().filter(|k| k.id == "programs").map(|k| k.index.max(0) as usize)
    }

    /// The cell the cursor is on, if it is on one.
    fn focused_cell(&self, shell: &Shell) -> Option<(i32, i32)> {
        shell.nav.focused().filter(|k| k.id == "cell").map(|k| self.cell_at(k.index))
    }

    /// The program under the cursor, in its color (its place among the program's): the piece in hand, the piece
    /// placed on the cell the cursor is on, or the list's row; and whether it is a placed piece the cursor is on, or
    /// a placed program's row (Del takes it off, or its last copy).
    fn under_cursor(&self, shell: &Shell, draft: &Draft) -> (Option<(u16, u8)>, bool) {
        let Some(Some(d)) = &self.data else { return (None, false) };
        if let Some(h) = &self.held {
            return (Some((h.piece, h.color)), false);
        }
        let color_of = |piece: u16, name: &Option<String>| name.as_ref().and_then(|n| d.colors.get(&piece)?.iter().position(|c| c == n)).unwrap_or(0) as u8;
        let parts = grid::placed(draft.content(), draft.side());
        match shell.nav.focused() {
            Some(k) if k.id == "cell" => match d.occupied(&parts).get(&self.cell_at(k.index)).and_then(|&i| parts.get(i)) {
                Some(p) => (Some((p.piece, color_of(p.piece, &p.color))), true),
                None => (None, false),
            },
            Some(k) if k.id == "programs" => {
                let row = self.row(draft, k.index.max(0) as usize);
                let placed = row.is_some_and(|(piece, color)| {
                    let name = d.colors.get(&piece).and_then(|c| c.get(color as usize)).cloned();
                    parts.iter().any(|p| p.piece == piece && p.color == name)
                });
                (row, placed)
            }
            _ => (None, false),
        }
    }

    /// The strip across the top: the program under the cursor (while the pointer is on a row of the list and no piece
    /// is in hand, that row's), by its shape and compressed shape, its name in its color, the game's description of it
    /// and the colors it comes in, and at its top right where nothing was refused what the build's problems have against
    /// a placed copy of it, the ruleset's among them, then what is against the NaviCust and about no placed program
    /// (docs/design/app-ui.md §2.66); and the footer's hints
    /// for a placed piece (or a placed program's row) under the cursor.
    fn show_strip(&self, shell: &Shell, draft: &Draft) {
        let (program, on_piece) = self.under_cursor(shell, draft);
        let hovered = self.hovered.filter(|_| self.held.is_none()).and_then(|r| self.row(draft, r));
        let program = hovered.or(program);
        let ui = shell.ui();
        let view = ui.global::<NavicustView>();
        view.set_on_piece(on_piece);
        view.set_on_colors(self.held.is_none() && self.focused_row(shell).and_then(|r| self.rows.get(r)).is_some_and(|&p| self.colors(draft, p) > 1));
        let fault = program.map(|(piece, _)| draft.line(shell, Navicust::problems(draft, piece).into_iter().chain(self.unplaced(draft)))).unwrap_or_default();
        view.set_fault(fault.into());
        let Some((Some(d), (piece, color))) = self.data.as_ref().zip(program) else { return view.set_detail(ProgramDetail::default()) };
        let legal = self.legal_colors(draft, piece);
        let detail = draft.with_words(shell, |words| {
            let all_colors = d.colors.get(&piece).cloned().unwrap_or_default();
            let (shown_colors, shown_idx): (Vec<String>, i32) = if let Some(pos) = legal.iter().position(|&idx| idx == color) {
                (legal.iter().filter_map(|&idx| all_colors.get(idx as usize).cloned()).collect(), pos as i32)
            } else {
                // Already-placed illegal color on the board: show its own color so the strip still describes it.
                (all_colors.get(color as usize).cloned().into_iter().collect(), 0)
            };
            let (shape, columns) = boxed(&d.shape(piece, false, 0));
            // (A program of one shape alone has no compressed shape: "there's only one form of it".)
            let (compressed, compressed_columns) = if d.compresses(piece) { boxed(&d.shape(piece, true, 0)) } else { (Vec::new(), 0) };
            let chosen_color = all_colors.get(color as usize).map(String::as_str);
            let (compat_kind, compat_text) = if d.has_style_colors() {
                let style = d.current_style(draft.content(), draft.side());
                if chosen_color.is_none_or(|c| d.is_color_compatible(style.as_deref(), c)) {
                    let style_fact = d.style_fact.as_deref().unwrap_or("");
                    let st_name = style
                        .as_deref()
                        .and_then(|s| words.names.text("builds", &format!("{style_fact}.{s}")))
                        .or(style)
                        .unwrap_or_default();
                    (1, view.invoke_compat_ok(st_name.into()))
                } else {
                    let parts = grid::placed(draft.content(), draft.side());
                    let off_count = parts.iter().filter(|p| p.color.as_deref().is_some_and(|c| !d.is_color_compatible(style.as_deref(), c))).count();
                    let occupied = d.ex_code(draft.content(), draft.side()).is_some() || off_count >= d.error_bypass_limit.unwrap_or(1);
                    let code = d.error_code_for(draft.content(), piece, style.as_deref()).unwrap_or_default();
                    if occupied {
                        (3, view.invoke_compat_conflict(code.into()))
                    } else {
                        (2, view.invoke_compat_mod(code.into()))
                    }
                }
            } else {
                (0, SharedString::default())
            };
            ProgramDetail {
                there: true,
                name: words.names.entry(EntryHandle(piece)).into(),
                tone: tone(chosen_color),
                plus: d.plus.contains(&piece),
                description: words.names.description(EntryHandle(piece)).map(|t| crate::games::one_line(&t)).unwrap_or_default().into(),
                shape: ModelRc::new(VecModel::from(shape)),
                columns,
                compressed: ModelRc::new(VecModel::from(compressed)),
                compressed_columns,
                colors: ModelRc::new(VecModel::from(shown_colors.iter().map(|c| tone(Some(c))).collect::<Vec<_>>())),
                color: shown_idx,
                compat_kind,
                compat_text,
            }
        });
        view.set_detail(detail);
    }
}

impl Tab for Navicust {
    fn id(&self) -> EditorTab {
        EditorTab::Navicust
    }

    /// The pieces placed, the board they are on, and any ModTools EX code.
    fn fields(&self, _content: &Content) -> Vec<String> {
        vec![grid::PIECES_FIELD.into(), grid::SIZE_FIELD.into(), grid::EX_CODE_FIELD.into()]
    }

    fn own_navi_only(&self) -> bool {
        true
    }

    fn main(&self) -> &'static str {
        "programs"
    }

    fn show(&mut self, shell: &mut Shell, draft: &mut Draft) {
        // (A phone turned sideways has the programs beside the board: their sheet shuts.)
        if !shell.scale.phone {
            self.close_sheet(shell);
        }
        self.grid(draft);
        self.list(draft);
        self.search_list(shell, draft);
        self.search_ex_list(shell, draft);
        shell.ui().global::<NavicustView>().set_search(self.search.as_str().into());
        self.changed(shell, draft);
    }

    /// A piece in hand isn't lost: one picked up off the board goes back where it was. Any open overlay shuts.
    fn hide(&mut self, shell: &mut Shell, draft: &mut Draft) {
        self.let_go(draft);
        self.notice = None;
        self.hovered = None;
        self.close_ex_sheet(shell);
        self.close_style_sheet(shell);
        self.close_sheet(shell);
    }

    /// Enter on a program's row takes a new copy of it in hand, however many are placed (Del takes the last one
    /// off); on a cell, see `press`.
    fn activate(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, index: i32) {
        match id {
            "programs" => self.take(shell, draft, index.max(0) as usize),
            "cell" => {
                let at = self.cell_at(index);
                self.press(shell, draft, at);
            }
            "clear" => {
                let question = shell.ui().global::<NavicustView>().get_clear_question();
                editor::ask_clear(shell, question, self.empty(draft));
            }
            "open-ex" => self.open_ex_sheet(shell, draft),
            "clear-ex" => self.clear_ex_code(shell, draft),
            "ex.close" => {
                self.close_ex_sheet(shell);
            }
            "ex.filter" => {
                self.ex_filter = index.clamp(0, 4);
                self.search_ex_list(shell, draft);
                self.show_ex_list(shell, draft);
                shell.sound.play(Cue::Cursor);
                let ui = shell.ui();
                shell.nav.list_to_top(&ui, "ex.list");
            }
            "ex.search-fuzzy" | "ex.search-desc" => {
                if id == "ex.search-fuzzy" {
                    shell.set_search_fuzzy_multilang(!shell.settings.search_fuzzy_multilang);
                } else {
                    shell.set_search_match_description(!shell.settings.search_match_description);
                }
                self.search_ex_list(shell, draft);
                self.show_ex_list(shell, draft);
                shell.sound.play(Cue::Pick);
                let ui = shell.ui();
                shell.nav.list_to_top(&ui, "ex.list");
            }
            "programs.search-fuzzy" | "programs.search-desc" => {
                if id == "programs.search-fuzzy" {
                    shell.set_search_fuzzy_multilang(!shell.settings.search_fuzzy_multilang);
                } else {
                    shell.set_search_match_description(!shell.settings.search_match_description);
                }
                self.row = 0;
                self.search_list(shell, draft);
                self.show_list(shell, draft);
                shell.sound.play(Cue::Pick);
                let ui = shell.ui();
                shell.nav.list_to_top(&ui, "programs");
            }
            "ex.list" => self.pick_ex_code(shell, draft, index.max(0) as usize),
            "open-style" => self.open_style_sheet(shell, draft),
            "style.close" => {
                self.close_style_sheet(shell);
            }
            "style.choice" => self.pick_style(shell, draft, index.max(0) as usize),
            // (A phone's PROGRAMS: the list's sheet; with a piece in hand, PUT AWAY. A tap on the sheet's shade shuts
            // it.)
            OPEN if self.held.is_some() => self.put_away(shell, draft),
            OPEN => self.open_sheet(shell),
            // (A phone's buttons for the piece in hand, there only while one is: L, R and C's.)
            TURN_BACK if self.held.is_some() => self.turn(shell, draft, false),
            TURN if self.held.is_some() => self.turn(shell, draft, true),
            COMPRESS if self.held.is_some() => self.compress(shell, draft),
            "programs.close" => {
                self.close_sheet(shell);
            }
            _ => {}
        }
    }

    /// The mouse's clicks and moves (the view's pointer areas).
    fn choose(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, index: i32, choice: i32) {
        match id {
            "drag" => self.pointed(shell, draft, index, choice),
            // (A click or a tap on one of a row's colors chooses it alone, as Left and Right do; a click on the row
            // takes the part. The user first asked that it take the part too, "selecting the color in the ncp editor
            // should also pick up the ncp", then: "selecting a color on the palette shouldn't pick up the navicust
            // part actually".)
            "color" => self.choose_color(shell, draft, index.max(0) as usize, choice.max(0) as usize),
            _ => {}
        }
    }

    /// Left and Right on a program's row with colors to choose from choose the one before or after; past the first or
    /// the last, the focus moves on as ever.
    fn route(&mut self, shell: &mut Shell, draft: &mut Draft, action: Action) -> bool {
        let (Some(row), None) = (self.focused_row(shell), &self.held) else { return false };
        let Some(&piece) = self.rows.get(row) else { return false };
        let legal = self.legal_colors(draft, piece);
        let cur = self.color(draft, piece);
        let pos = legal.iter().position(|&c| c == cur).unwrap_or(0);
        let to = match action {
            Action::Left => pos.checked_sub(1),
            Action::Right => Some(pos + 1),
            _ => None,
        };
        let Some(to) = to.filter(|&c| c < legal.len()) else { return false };
        self.choose_color(shell, draft, row, to);
        true
    }

    /// The pointer on a row of the list: the strip describes its program.
    fn hovered(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, index: i32, on: bool) {
        if id == "programs" && editor::hover(&mut self.hovered, index.max(0) as usize, on) {
            self.show_strip(shell, draft);
        }
    }

    /// The cursor on a cell: the piece in hand is there. In the list, its title is lit. The strip describes the
    /// program under the cursor (the focus is the last thing moved, until the pointer goes onto another row).
    fn focused(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, index: i32) {
        self.hovered = None;
        // (Why a program wasn't taken is said until the cursor moves.)
        if self.held.is_none() && self.notice.take().is_some() {
            self.show_board(shell, draft);
        }
        let in_list = id == "programs" || id == "programs.search";
        if id == "programs" {
            self.row = index.max(0) as usize;
        }
        if in_list != self.in_list {
            self.in_list = in_list;
            shell.ui().global::<NavicustView>().set_in_list(in_list);
        }
        // (A cursor that comes where the piece is already, as after the mouse picks one up, doesn't move it.)
        if id == "cell" && self.held.is_some() && self.cell_at(index) != self.at {
            self.at = self.cell_at(index);
            self.glide = true;
            self.notice = None;
            self.show_board(shell, draft);
        }
        self.show_strip(shell, draft);
    }

    /// The piece in hand: A and S (the keys bound to L and R) turn it, C compresses it. With none, X is CLEAR.
    /// The programs' search typed in: the list is those it finds, from its top.
    fn edit(&mut self, shell: &mut Shell, draft: &mut Draft, id: &str, _index: i32, text: &str, _done: bool) {
        if id == "ex.search" {
            self.ex_search = text.chars().filter(|c| !c.is_control()).take(SEARCH_LENGTH).collect();
            self.search_ex_list(shell, draft);
            self.show_ex_list(shell, draft);
            let ui = shell.ui();
            shell.nav.list_to_top(&ui, "ex.list");
            return;
        }
        if id != "programs.search" {
            return;
        }
        self.search = text.chars().filter(|c| !c.is_control()).take(SEARCH_LENGTH).collect();
        self.row = 0;
        self.search_list(shell, draft);
        self.hovered = None;
        self.show_list(shell, draft);
        self.show_strip(shell, draft);
        let ui = shell.ui();
        ui.global::<NavicustView>().set_search(self.search.as_str().into());
        shell.nav.list_to_top(&ui, "programs");
    }

    fn key(&mut self, shell: &mut Shell, draft: &mut Draft, key: &KeyPress) -> bool {
        if self.held.is_none() {
            if editor::clear_key(shell, key) {
                self.activate(shell, draft, "clear", 0);
                return true;
            }
            return false;
        }
        match (key.code, shell.bindings.of_key(key.code)) {
            (_, Some(keys::L)) => self.turn(shell, draft, false),
            (_, Some(keys::R)) => self.turn(shell, draft, true),
            (KeyCode::KeyC, _) if !key.repeat => self.compress(shell, draft),
            (KeyCode::KeyC, _) => {}
            _ => return false,
        }
        true
    }

    /// The piece in hand: the pad's shoulders turn it, its north button compresses it.
    fn button(&mut self, shell: &mut Shell, draft: &mut Draft, button: saito_gamepad::Button) -> bool {
        if self.held.is_none() {
            return false;
        }
        match button {
            saito_gamepad::Button::LeftShoulder => self.turn(shell, draft, false),
            saito_gamepad::Button::RightShoulder => self.turn(shell, draft, true),
            saito_gamepad::Button::North => self.compress(shell, draft),
            _ => return false,
        }
        true
    }

    /// Delete: the piece in hand put away, the piece under the cursor taken off, or a program's last copy.
    fn action(&mut self, shell: &mut Shell, draft: &mut Draft, action: Action) -> bool {
        if action != Action::Delete {
            return false;
        }
        if self.held.is_some() {
            self.put_away(shell, draft);
            return true;
        }
        let Some(Some(d)) = &self.data else { return false };
        let parts = grid::placed(draft.content(), draft.side());
        let at = match (self.focused_cell(shell), shell.nav.focused()) {
            (Some(cell), _) => d.occupied(&parts).get(&cell).copied(),
            (None, Some(k)) if k.id == "programs" => self.last_copy(draft, k.index.max(0) as usize),
            _ => None,
        };
        self.take_off(shell, draft, at);
        true
    }

    /// Back (Esc, the pad's east button) shuts any open overlay; with a piece in hand it puts it away into the list.
    fn back(&mut self, shell: &mut Shell, draft: &mut Draft) -> bool {
        if self.close_ex_sheet(shell) || self.close_style_sheet(shell) || self.close_sheet(shell) {
            return true;
        }
        if self.held.is_none() {
            return false;
        }
        self.put_away(shell, draft);
        true
    }

    fn answered(&mut self, shell: &mut Shell, draft: &mut Draft, tag: &str, choice: usize) {
        if editor::cleared(tag, choice) {
            self.clear(shell, draft);
        }
    }
}

/// Whether `problems` contains a NaviCust-piece problem targeting placed entry `entry` (S-167).
fn piece_entry_flagged(problems: &[saito_match::check::Problem], entry: usize) -> bool {
    problems.iter().any(|p| {
        p.field.as_deref() == Some(grid::PIECES_FIELD)
            && (p.at(entry) || matches!(p.what, saito_match::Wrong::Overlap { other } if other == entry))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each game's grid is drawn as the design has it: EXE6's 7x7 (its ring round the board), EXE5's and EXE4's
    /// 5x5 in the engine's grid's middle, with the command line on its row.
    #[test]
    fn each_games_grid_is_drawn_whole() {
        for (content, game, first, columns) in [
            (saito_match::testing::exe6_content(), "exe6", 0, 7),
            (saito_match::testing::exe5_content(), "exe5", 1, 5),
            (saito_match::testing::exe4_content(), "exe4", 1, 5),
        ] {
            let module = crate::builds::module_data(&content, game, grid::MODULE);
            let data = grid::read(&content, module.as_ref()).unwrap();
            assert_eq!(drawn(&data), (first, columns), "{game}");
            let last = data.boards.last().unwrap();
            assert_eq!(last.iter().any(|r| r.contains(&b'f')), game == "exe6", "{game}: a ring");
        }
    }

    /// The color bar: its four slots filled in the order the colors were first placed, the rest empty; a fifth and
    /// a sixth color spill past them.
    #[test]
    fn the_color_bar_fills_its_slots_and_spills_past_them() {
        let content = saito_match::testing::exe6_content();
        let data = grid::read(&content, crate::builds::module_data(&content, "exe6", grid::MODULE).as_ref()).unwrap();
        let part = |color: &str| grid::Placed { piece: 0, x: 0, y: 0, rotation: 0, color: Some(color.into()), compressed: false, record: saito_match::facts::Stated::Record(Vec::new()) };
        let parts: Vec<grid::Placed> = ["pink", "white", "pink", "blue"].into_iter().map(part).collect();
        let slots = data.color_bar.unwrap();
        let placed = grid::colors_placed(&parts);
        assert_eq!(placed, ["pink", "white", "blue"]);
        let filled = |bar: &[ColorSlot]| bar.iter().map(|s| s.filled).collect::<Vec<_>>();
        assert_eq!(filled(&color_bar(&placed, slots)), [true, true, true, false]);
        let more: Vec<String> = ["pink", "white", "blue", "red", "green", "yellow"].map(String::from).into();
        assert_eq!(filled(&color_bar(&more, slots)), [true; 6], "two past the four slots");
    }

    /// The bugs the tab lists are the NaviCust's own: UnderSht off the command line brings the Movement Bug, and
    /// Kettle's card the Custom Damage, which the whole build's overview has and the NaviCust's doesn't.
    #[test]
    fn the_bugs_are_the_navicusts_own() {
        use saito_match::build::Bug;
        use saito_match::testing::{PlacedProgram, patch_cards, program_colors, set_navicust};
        let content = saito_match::testing::exe6_content();
        let builds = saito_match::build::Builds::of(&content, "exe6").unwrap();
        let mut side = builds.new_build(&content, "falzar").unwrap();
        let undersht = saito_match::ids::entry(&content, "exe6", "navicust_programs", "undersht").unwrap();
        let white = program_colors(&content, undersht).iter().position(|c| *c == "white").unwrap() as u8;
        set_navicust(&content, &mut side, &[PlacedProgram { program: undersht, color: white, x: 1, y: 2, rotation: 0, compressed: false }], 2);
        let bugs = |o: Option<Overview>| o.unwrap().bugs.into_iter().filter_map(|b| if let Bug::Named { key, .. } = b { Some(key) } else { None }).collect::<Vec<_>>();
        let own = |side: &Side| bugs(own_overview(&content, "exe6", side, &mut Checked::of(&content, "exe6", side)));
        assert_eq!(own(&side), ["step_bug"], "no cards: the build's bugs are the NaviCust's");
        side.set_fact(&content, "patch_cards", &patch_cards(&content, "exe6", "kettle")).unwrap();
        assert_eq!(bugs(Checked::of(&content, "exe6", &side).overview(&content, &side)), ["step_bug", "custom_damage"], "the whole build's");
        assert_eq!(own(&side), ["step_bug"], "Kettle's isn't the NaviCust's");
    }

    /// Only the offending placed NaviCust block(s) are flagged on the grid, leaving legal blocks unmarked (S-167).
    #[test]
    fn illegal_placed_pieces_are_flagged_individually() {
        use saito_match::ruleset::Rulesets;
        use saito_match::testing::{PlacedProgram, program_colors, set_navicust};
        let content = saito_match::testing::exe5_content();
        let rulesets = Rulesets::of(&content, "exe5").unwrap();
        let builds = saito_match::build::Builds::of(&content, "exe5").unwrap();
        let undersht = saito_match::ids::entry(&content, "exe5", "navicust_programs", "undersht").unwrap();
        let white = program_colors(&content, undersht).iter().position(|c| *c == "white").unwrap() as u8;
        let hubbatc = saito_match::ids::entry(&content, "exe5", "navicust_programs", "hubbatc").unwrap();
        let hp500 = saito_match::ids::entry(&content, "exe5", "navicust_programs", "hp-500").unwrap();
        let yellow = program_colors(&content, hp500).iter().position(|c| *c == "yellow").unwrap() as u8;

        // Legal 1x1 compressed UnderSht at (1, 1) beside unobtainable HubBatc diamond at (3, 3).
        let mut unobtainable_side = builds.new_build(&content, "protoman").unwrap();
        set_navicust(
            &content,
            &mut unobtainable_side,
            &[
                PlacedProgram { program: undersht, color: white, x: 1, y: 1, rotation: 0, compressed: true },
                PlacedProgram { program: hubbatc, color: 0, x: 3, y: 3, rotation: 0, compressed: false },
            ],
            2,
        );
        let checked = Checked::under(&content, "exe5", &unobtainable_side, &rulesets, rulesets.preset("masters_5ds").unwrap());
        assert!(!piece_entry_flagged(&checked.problems, 0), "legal UnderSht is not flagged: {:?}", checked.problems);
        assert!(piece_entry_flagged(&checked.problems, 1), "unobtainable HubBatc is flagged: {:?}", checked.problems);

        // Legal UnderSht at (1, 1) beside DS-only HP+500 yellow (5x2 bar centered at (3, 4) -> rows 3..=4).
        let mut ds_side = builds.new_build(&content, "protoman").unwrap();
        set_navicust(
            &content,
            &mut ds_side,
            &[
                PlacedProgram { program: undersht, color: white, x: 1, y: 1, rotation: 0, compressed: true },
                PlacedProgram { program: hp500, color: yellow, x: 3, y: 4, rotation: 0, compressed: false },
            ],
            2,
        );
        let under_gba = Checked::under(&content, "exe5", &ds_side, &rulesets, rulesets.preset("masters").unwrap());
        assert!(!piece_entry_flagged(&under_gba.problems, 0), "legal UnderSht is not flagged: {:?}", under_gba.problems);
        assert!(piece_entry_flagged(&under_gba.problems, 1), "DS-only HP+500 yellow is flagged under GBA rules: {:?}", under_gba.problems);

        let under_5ds = Checked::under(&content, "exe5", &ds_side, &rulesets, rulesets.preset("masters_5ds").unwrap());
        assert!(!piece_entry_flagged(&under_5ds.problems, 0));
        assert!(!piece_entry_flagged(&under_5ds.problems, 1), "DS-only HP+500 yellow is legal under 5DS: {:?}", under_5ds.problems);
    }

    /// Reopening the NaviCust program sheet restores the last selected row, clamping to the filtered list and
    /// falling back to the search field when empty (S-400).
    #[test]
    fn program_sheet_focus_remembers_last_row() {
        let mut nav = Navicust::default();
        assert_eq!(nav.sheet_focus(), crate::nav::Key::new("programs.search", 0));

        nav.rows = vec![10, 20, 30, 40];
        assert_eq!(nav.sheet_focus(), crate::nav::Key::new("programs", 0));

        nav.row = 2;
        assert_eq!(nav.sheet_focus(), crate::nav::Key::new("programs", 2));

        // Shrinking the filtered list clamps the remembered row to the last available entry.
        nav.rows = vec![10, 20];
        assert_eq!(nav.sheet_focus(), crate::nav::Key::new("programs", 1));

        nav.rows.clear();
        assert_eq!(nav.sheet_focus(), crate::nav::Key::new("programs.search", 0));
    }
}
