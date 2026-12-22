//! The battle's frames as shapes, drawn by hand (each game's
//! `extract/shapes/` in its content, and its support packs' for the
//! drawings games share: SVG files in frame pixels, each shape naming its
//! palette entry; [`Drawings`]) and checked against the ROM's pictures as
//! the graphics are extracted (`saito_assets::shapes`, docs/design/text-rendering.md §13): the banners'
//! bars, the HUD's HP box, its gauge's frame and cells, the emotion window's
//! boxes and its frame apart from the faces, the enemy names' bar, and the
//! custom window's frame (each map's), its column's cells, its slots' boxes
//! and its cursors. They are the one input of extraction that isn't a
//! ROM's: their shapes are an artist's redrawing of the pictures; their
//! colors stay the ROM's palettes, at run time.
//!
//! Each picture is laid here as the screen lays it (a map's tiles as its
//! entries place and flip them, the cells something else is laid in a hole,
//! the pictures with letters off where the sharp HUD draws their
//! words), and its drawing checked: its size is the picture's, its colors
//! are entries the picture uses, and filled at the picture's pixels'
//! centers it gives about the picture's colors (each drawing's share of
//! matching pixels is noted; a drawing far off is a problem). A picture
//! with no drawing stays a picture, and that is said.

use saito_assets::shapes::{CustomShapes, Drawing, GaugeCells, HudShapes, MapDrawing, MugshotBoxFrame, MugshotFrame};
use saito_assets::{Bundle, Chatbox, CustomScreen, Hud, MapEntry, PatchList, Tiles};
use std::collections::BTreeMap;
use std::path::Path;

/// Where a pack's drawings are, in its folder (docs/design/extraction-recipes.md §2.3).
pub const SHAPES: &str = "extract/shapes";

/// The hand-drawn files a game's graphics are extracted with, by path in its bundle:
/// its own (`exe6/extract/shapes/hud/hp-box.svg`) and its support packs'
/// (`exelib/extract/shapes/banners/bar-104.svg`), the drawings games share.
/// A drawing of the game's is its `NAME.svg`, or the file a `NAME.same`
/// names by its path in the bundle.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Drawings {
    game: String,
    files: BTreeMap<String, String>,
}

impl Drawings {
    /// Game `game`'s drawings: `files`, by path in the bundle.
    pub fn new(game: &str, files: impl IntoIterator<Item = (String, String)>) -> Drawings {
        Drawings { game: game.to_string(), files: files.into_iter().collect() }
    }

    /// Game `game`'s drawings in the content directory `content` (a bundle's, or the repository's content/):
    /// the SVG files and links under its pack's `extract/shapes/` and each of its support packs'.
    pub fn of_content(content: &Path, game: &str) -> Result<Drawings, String> {
        use saito_content_api::packs;
        let all = packs::packs(content)?.into_iter().map(|p| (p.id.clone(), p)).collect();
        let mut files = BTreeMap::new();
        for pack in packs::with_depends(&all, game)? {
            let root = content.join(&pack.id).join(SHAPES);
            let mut dirs = vec![root.clone()];
            while let Some(dir) = dirs.pop() {
                let Ok(entries) = saito_files::read_dir(&dir) else { continue };
                for path in entries.flatten().map(|e| e.path()) {
                    if path.is_dir() {
                        dirs.push(path);
                    } else if path.extension().is_some_and(|x| x == "svg" || x == "same") {
                        let rel = path.strip_prefix(&root).expect("walked under the root");
                        let rel = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
                        let text = saito_files::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                        files.insert(format!("{}/{SHAPES}/{rel}", pack.id), text);
                    }
                }
            }
        }
        Ok(Drawings::new(game, files))
    }

    /// The game they are for.
    pub fn game(&self) -> &str {
        &self.game
    }

    /// The drawing of `name` for the game (`GAME/extract/shapes/NAME.svg`), else the one its
    /// `NAME.same` names: its path in the bundle and its text.
    fn file(&self, name: &str) -> Option<(String, String)> {
        let own = format!("{}/{SHAPES}/{name}", self.game);
        if let Some(t) = self.files.get(&format!("{own}.svg")) {
            return Some((format!("{own}.svg"), t.clone()));
        }
        let same = self.files.get(&format!("{own}.same"))?.trim().to_string();
        self.files.get(&same).map(|t| (same.clone(), t.clone()))
    }

    /// Each of its own SVG files (not the support packs'), by name (`hud/hp-box`): for a tool that rewrites them.
    pub fn own_svgs(&self) -> impl Iterator<Item = (&str, &str)> {
        let prefix = format!("{}/{SHAPES}/", self.game);
        self.files.iter().filter_map(move |(p, t)| Some((p.strip_prefix(&prefix)?.strip_suffix(".svg")?, t.as_str())))
    }
}

/// What a pixel of a picture is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Label {
    /// Transparent.
    Clear,
    /// Not the picture's: something else is drawn there (a chip's picture
    /// in the window); a drawing may draw there or not.
    Hole,
    /// A color: a palette row (for a picture laid in several) and an index.
    Color(u8, u8),
}

/// A picture as laid: its labels row by row.
#[derive(Clone, Debug)]
pub struct Grid {
    pub w: usize,
    pub h: usize,
    pub cells: Vec<Label>,
}

/// A picture being laid: each pixel's label.
struct Canvas {
    w: usize,
    h: usize,
    cells: Vec<Label>,
}

impl Canvas {
    fn new(w: usize, h: usize, fill: Label) -> Canvas {
        Canvas { w, h, cells: vec![fill; w * h] }
    }

    /// An 8x8 tile at (x, y), flipped, in palette row `palette`.
    fn tile(&mut self, t: &[u8], x: usize, y: usize, hflip: bool, vflip: bool, palette: u8) {
        for (i, &v) in t.iter().enumerate().take(64) {
            let (tx, ty) = (i % 8, i / 8);
            let (dx, dy) = (if hflip { 7 - tx } else { tx }, if vflip { 7 - ty } else { ty });
            let (px, py) = (x + dx, y + dy);
            if px < self.w && py < self.h {
                self.cells[py * self.w + px] = if v & 15 == 0 { Label::Clear } else { Label::Color(palette, v & 15) };
            }
        }
    }

    /// Cell (column, row) a hole.
    fn hole(&mut self, col: usize, row: usize) {
        for y in 8 * row..(8 * row + 8).min(self.h) {
            for x in 8 * col..(8 * col + 8).min(self.w) {
                self.cells[y * self.w + x] = Label::Hole;
            }
        }
    }

    fn grid(self) -> Grid {
        Grid { w: self.w, h: self.h, cells: self.cells }
    }
}

/// A drawing's share of a picture's pixels it must give at their centers,
/// under which it is a problem.
const MATCH: f32 = 0.85;

/// The drawings of one game read and checked, and what was found.
pub struct Shaper {
    drawings: Drawings,
    views: Views,
    notes: Vec<String>,
    /// (With `SAITO_SHAPES_SOURCES` set to a folder: each picture written
    /// there as an SVG of its pixels, with its drawing beside where it has
    /// one, to draw from and look at.)
    sources: Option<std::path::PathBuf>,
    kept: Vec<(String, Grid, Option<Drawing>)>,
}

impl Shaper {
    pub fn new(drawings: &Drawings, views: Views) -> Shaper {
        let sources = std::env::var_os("SAITO_SHAPES_SOURCES").map(std::path::PathBuf::from);
        Shaper { drawings: drawings.clone(), views, notes: Vec::new(), sources, kept: Vec::new() }
    }

    /// The hand-drawn file of `name` for this game ([`Drawings`]).
    fn file(&self, name: &str) -> Option<(String, String)> {
        self.drawings.file(name)
    }

    /// `name`'s drawing read, its size and colors checked against its
    /// picture `grid` (none: it has none, or it isn't the picture's).
    fn read(&mut self, name: &str, grid: &Grid) -> Option<Drawing> {
        let (path, text) = match self.file(name) {
            Some(f) => f,
            None => {
                self.notes.push(format!("no hand-drawn {name}: it stays a picture"));
                return None;
            }
        };
        // (Its fills its colors in the picture's first palette, as the
        // graphics keep it, and read so.)
        let colored = saito_assets::shapes::recolor(&text, &|p, k| self.views.color(name, p, k));
        let d = match saito_assets::shapes::from_svg(&text).and_then(|_| saito_assets::shapes::from_svg(&colored)) {
            Ok(d) => d,
            Err(e) => {
                self.notes.push(format!("{path}: {e}: it stays a picture"));
                return None;
            }
        };
        if d.size != [grid.w as u16, grid.h as u16] {
            self.notes.push(format!("{path}: {}x{}, the picture {}x{}: it stays a picture", d.size[0], d.size[1], grid.w, grid.h));
            return None;
        }
        let used: std::collections::BTreeSet<Label> = grid.cells.iter().copied().filter(|l| matches!(l, Label::Color(..))).collect();
        let words = d.words.iter().flat_map(|t| [Some(t.color), t.rim, t.shadow].into_iter().flatten().map(move |c| (t.palette, c)));
        for (p, c) in d.colors.iter().copied().chain(words) {
            if c == 0 || !used.contains(&Label::Color(p, c)) {
                self.notes.push(format!("{path}: color {p}:{c} isn't one the picture uses: it stays a picture"));
                return None;
            }
        }
        Some(d)
    }

    /// `name`'s drawing, read and checked against its picture `grid`
    /// (none: it has none, or it isn't the picture's): how much of the
    /// picture it gives is noted.
    fn drawing(&mut self, name: &str, grid: Grid) -> Option<Drawing> {
        let d = self.read(name, &grid);
        if let Some(d) = &d {
            let share = matching(&grid, d);
            let line = format!("{name}: {:.1}% of its pixels", 100.0 * share);
            self.notes.push(if share < MATCH { format!("{line}, far from the picture") } else { format!("note: {line}") });
        }
        if self.sources.is_some() {
            self.kept.push((name.to_string(), grid, d.clone()));
        }
        d
    }

    /// What was found, and the pictures and their drawings written where
    /// asked, each in `view`'s colors by its name.
    pub fn finish(mut self, view: &dyn Fn(&str, u8, u8) -> u16) -> Vec<String> {
        if let Some(dir) = &self.sources {
            let _ = saito_files::create_dir_all(dir);
            for (name, g, d) in self.kept.drain(..) {
                let file = name.replace('/', "-");
                let _ = saito_files::write(dir.join(format!("{file}.svg")), beside(&name, &g, d.as_ref(), view));
                // (Its pixels as text, a character each: its palette index
                // in hex, '.' clear, '#' a hole; a row a line.)
                let text: String = g
                    .cells
                    .chunks(g.w)
                    .map(|row| {
                        row.iter()
                            .map(|l| match l {
                                Label::Clear => '.',
                                Label::Hole => '#',
                                Label::Color(_, c) => char::from_digit(*c as u32, 16).unwrap_or('?'),
                            })
                            .collect::<String>()
                            + "\n"
                    })
                    .collect();
                let _ = saito_files::write(dir.join(format!("{file}.txt")), text);
            }
        }
        self.notes
    }
}

/// `d` drawn at the centers of its pixels: each one's palette entry.
fn raster(d: &Drawing) -> Vec<Label> {
    saito_assets::shapes::labels(d).into_iter().map(|l| l.map_or(Label::Clear, |(p, c)| Label::Color(p, c))).collect()
}

/// Whether pixel `at` (its center) is under words written on `d` (their
/// box and their outline's width round it, a pixel if they have none): the picture's letters
/// there aren't the drawing's to match.
fn under_words(d: &Drawing, at: [f32; 2]) -> bool {
    let u = Drawing::UNIT;
    d.words.iter().any(|t| {
        let [x, y, w, h] = t.rect.map(|v| v as f32 / u);
        // (Slanted, the box leans right going up: wider by that.)
        let lean = (t.slant as f32 / 100.0 * h).abs();
        let m = if t.rim.is_some() { t.rim_width as f32 / 100.0 + 0.5 } else { 1.0 };
        at[0] >= x - m && at[0] <= x + w + lean + m && at[1] >= y - m && at[1] <= y + h + m
    })
}

/// The share of `grid`'s pixels in `cells` (8x8 each) that `d` gives at
/// their centers (words' boxes aside).
fn matching_in(grid: &Grid, d: &Drawing, cells: &[[u8; 2]]) -> f32 {
    let got = raster(d);
    let (mut total, mut same) = (0usize, 0usize);
    for &[cx, cy] in cells {
        for i in 0..64 {
            let k = (8 * cy as usize + i / 8) * grid.w + 8 * cx as usize + i % 8;
            if under_words(d, [(k % grid.w) as f32 + 0.5, (k / grid.w) as f32 + 0.5]) {
                continue;
            }
            total += 1;
            same += (got[k] == grid.cells[k]) as usize;
        }
    }
    if total == 0 { 1.0 } else { same as f32 / total as f32 }
}

/// The share of `grid`'s pixels (holes and words' boxes aside) that `d`,
/// filled one shape over another, gives at their centers.
pub fn matching(grid: &Grid, d: &Drawing) -> f32 {
    let got = raster(d);
    let (mut total, mut same) = (0usize, 0usize);
    for y in 0..grid.h {
        for x in 0..grid.w {
            let want = grid.cells[y * grid.w + x];
            if want == Label::Hole || under_words(d, [x as f32 + 0.5, y as f32 + 0.5]) {
                continue;
            }
            total += 1;
            same += (got.get(y * grid.w + x) == Some(&want)) as usize;
        }
    }
    if total == 0 { 1.0 } else { same as f32 / total as f32 }
}

/// A picture's pixels (holes magenta) and its drawing beside, as an SVG.
fn beside(name: &str, g: &Grid, d: Option<&Drawing>, view: &dyn Fn(&str, u8, u8) -> u16) -> String {
    let color = |p: u8, c: u8| {
        let [r, gg, b] = saito_assets::rgb(view(name, p, c));
        format!("#{r:02x}{gg:02x}{b:02x}")
    };
    let (w, h) = (g.w, g.h);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"-1 -1 {} {}\">\n<rect x=\"-1\" y=\"-1\" width=\"{}\" height=\"{}\" fill=\"#808080\"/>\n",
        (2 * w + 3) * 8,
        (h + 2) * 8,
        2 * w + 3,
        h + 2,
        2 * w + 3,
        h + 2
    );
    for y in 0..h {
        for x in 0..w {
            let fill = match g.cells[y * w + x] {
                Label::Clear => continue,
                Label::Hole => "#ff00ff".to_string(),
                Label::Color(p, c) => color(p, c),
            };
            out += &format!("<rect x=\"{x}\" y=\"{y}\" width=\"1.02\" height=\"1.02\" fill=\"{fill}\"/>\n");
        }
    }
    if let Some(d) = d {
        // (Its file's contents, in the view's colors.)
        let svg = saito_assets::shapes::recolor(&d.source, &|p, c| view(name, p, c));
        let inner = svg.find("<svg").and_then(|i| svg[i..].find('>').map(|e| i + e + 1)).zip(svg.rfind("</svg>")).map_or("", |(a, b)| &svg[a..b]);
        out += &format!("<g transform=\"translate({} 0)\">\n{inner}\n</g>\n", w + 1);
    }
    out += "</svg>\n";
    out
}

/// Tiles laid `columns` a row from tile `first`, `name`'s picture.
fn tiles_grid(tiles: &Tiles, first: usize, columns: usize, rows: usize) -> Option<Grid> {
    let mut c = Canvas::new(8 * columns, 8 * rows, Label::Clear);
    for k in 0..columns * rows {
        c.tile(tiles.get(first + k)?, 8 * (k % columns), 8 * (k / columns), false, false, 0);
    }
    Some(c.grid())
}

/// 8x16 glyphs (tile 2k its top, 2k + 1 its bottom), `cells` side by side
/// from glyph `first`.
fn glyphs_grid(tiles: &Tiles, first: usize, cells: usize) -> Option<Grid> {
    let mut c = Canvas::new(8 * cells, 16, Label::Clear);
    for k in 0..cells {
        c.tile(tiles.get(2 * (first + k))?, 8 * k, 0, false, false, 0);
        c.tile(tiles.get(2 * (first + k) + 1)?, 8 * k, 8, false, false, 0);
    }
    Some(c.grid())
}

impl Shaper {
    fn tiles(&mut self, name: &str, tiles: &Tiles, first: usize, columns: usize, rows: usize) -> Option<Drawing> {
        let g = tiles_grid(tiles, first, columns, rows)?;
        if g.cells.iter().all(|&l| l == Label::Clear) {
            return None;
        }
        self.drawing(name, g)
    }

    fn glyphs(&mut self, name: &str, tiles: &Tiles, first: usize, cells: usize) -> Option<Drawing> {
        let g = glyphs_grid(tiles, first, cells)?;
        self.drawing(name, g)
    }
}

/// Read the frames of `bundle` as shapes into its `shapes`, with its
/// game's `drawings` (the banners' bars into their layouts, by their names
/// in `banner_name`; and the emotion window's frame apart from its faces:
/// `Hud::mugshot_frame`, and the faces' boxes' apart from the boxes:
/// `Hud::mugshot_box_frame`), and say what was found.
pub fn read(bundle: &mut Bundle, drawings: &Drawings, banner_name: &dyn Fn(usize) -> String) -> Vec<String> {
    let mut sh = Shaper::new(drawings, Views::of(bundle));
    let mut problems = Vec::new();
    if !bundle.hud.tiles.is_empty() {
        // The banners' bars, in each language's pictures (a bar the same as
        // one drawn already is that one's).
        let mut done: Vec<(Grid, Option<Drawing>)> = Vec::new();
        let mut bar = |sh: &mut Shaper, name: String, b: &saito_assets::BannerLayout| -> Option<Drawing> {
            let g = banner_grid(b)?;
            if let Some((_, d)) = done.iter().find(|(o, _)| o.cells == g.cells && o.w == g.w) {
                return d.clone();
            }
            let d = sh.drawing(&format!("banners/{name}"), g.clone());
            done.push((g, d.clone()));
            d
        };
        // (A whole-picture banner drawing, a logo: Program Advance, or a
        // self-contained banner like DRAW whose SVG includes its lettering.)
        let logo = |sh: &mut Shaper, name: String, b: &saito_assets::BannerLayout| -> Option<Drawing> {
            let file = format!("banners/{name}");
            if b.glyphs.is_empty() || b.bar.is_some() || sh.file(&file).is_none() {
                return None;
            }
            let picture = crate::letters::Picture::glyphs(&b.glyphs, 0, b.glyphs.len() / 2);
            let mut c = Canvas::new(picture.w, picture.h, Label::Clear);
            for (i, &v) in picture.pixels.iter().enumerate() {
                c.cells[i] = if v != 0 { Label::Color(0, v) } else { Label::Clear };
            }
            sh.drawing(&file, c.grid())
        };
        for (i, b) in bundle.hud.banners.iter_mut().enumerate() {
            let notes_before = sh.notes.len();
            b.bar = bar(&mut sh, banner_name(i), b);
            b.logo = logo(&mut sh, banner_name(i), b);
            if b.logo.is_some() && sh.notes.len() > notes_before + 1 {
                // Drop the bar-attempt note when the file succeeded as a full logo (e.g. DRAW).
                sh.notes.remove(notes_before);
            }
        }
        for (lang, l) in &mut bundle.hud.languages {
            let file = format!("hud/waiting-{lang}");
            if sh.file(&file).is_some() && !l.waiting.is_empty() {
                l.waiting_shape = sh.tiles(&file, &l.waiting, 0, l.waiting.len() / 2, 2);
            }
            for (i, b) in l.banners.iter_mut().enumerate() {
                if let Some(b) = b {
                    let notes_before = sh.notes.len();
                    b.bar = bar(&mut sh, format!("{}-{lang}", banner_name(i)), b);
                    b.logo = logo(&mut sh, format!("{}-{lang}", banner_name(i)), b);
                    if b.logo.is_some() && sh.notes.len() > notes_before + 1 {
                        sh.notes.remove(notes_before);
                    }
                }
            }
        }
        let (shapes, frame, box_frame) = hud_shapes(&bundle.hud, &mut sh, &mut |p| problems.push(p));
        bundle.hud.shapes = shapes;
        if let Some(t) = &bundle.hud.tactics {
            let shapes = tactics_shapes(t, bundle, &mut sh);
            *bundle.hud.tactics.as_mut().unwrap().shapes = shapes;
        }
        bundle.hud.mugshot_frame = frame;
        bundle.hud.mugshot_box_frame = box_frame;
    }
    if !bundle.custom.is_empty() {
        bundle.custom.shapes = custom_shapes(&bundle.custom, &mut sh, &mut |p| problems.push(p));
    }
    // (The colors each is looked at in: its picture's first palette.)
    let views = Views::of(bundle);
    problems.extend(sh.finish(&|name, p, k| views.color(name, p, k)));
    problems
}

/// The colors the drawings are looked at in, by their names: each
/// picture's first palette.
pub struct Views {
    emblems: BTreeMap<String, saito_assets::Palette>,
    tactics: saito_assets::Palette,
    controls: saito_assets::Palette,
    card: saito_assets::Palette,
    hand: saito_assets::Palette,
    hand_cursor: saito_assets::Palette,
    lock_on: saito_assets::Palette,
    banner: saito_assets::Palette,
    waiting: saito_assets::Palette,
    gauge: saito_assets::Palette,
    hp: saito_assets::Palette,
    face: saito_assets::Palette,
    navi: saito_assets::Palette,
    icon: saito_assets::Palette,
    element: saito_assets::Palette,
    cursor: saito_assets::Palette,
    form_cursor: saito_assets::Palette,
    picture: saito_assets::Palette,
    form_name: saito_assets::Palette,
    chatbox: saito_assets::Palette,
    chatbox_text: saito_assets::Palette,
    frame: saito_assets::Palette,
    other: saito_assets::Palette,
}

impl Views {
    pub fn of(bundle: &Bundle) -> Views {
        let (h, c) = (&bundle.hud, &bundle.custom);
        Views {
            emblems: c.emblems.iter().map(|e| (e.navi.clone(), e.palette)).collect(),
            tactics: h.tactics.as_ref().map(|t| t.window_palette).unwrap_or_default(),
            controls: h.tactics.as_ref().map(|t| t.obj_palette).unwrap_or_default(),
            card: h.tactics.as_ref().map(|t| t.chip_card_palettes[0]).unwrap_or_default(),
            hand: h.real_op_bar.as_ref().map(|bar| bar.palette).unwrap_or_default(),
            hand_cursor: h.real_op_bar.as_ref().map(|bar| bar.cursor_palette).unwrap_or_default(),
            lock_on: bundle.real_op_reticle().and_then(|s| s.palette_sets.first()?.first()).copied().unwrap_or_default(),
            banner: h.banner_palette,
            waiting: h.waiting_palette,
            gauge: h.gauge_palette,
            hp: h.hp_palettes[0],
            face: h.mugshots.first().map(|m| m.1).unwrap_or_default(),
            navi: h.navi_mugshots.first().map(|m| m.palettes[0]).unwrap_or_default(),
            icon: c.icon_palette,
            // (The first element's colors, or its sprite's.)
            element: c.element_sprite.map(|e| e.palette).unwrap_or_else(|| {
                let mut p = c.icon_palette;
                if let Some(e) = c.element_colors.first() {
                    p[10..].copy_from_slice(e);
                }
                p
            }),
            cursor: c.cursor_palette.or_else(|| c.emblems.first().map(|e| e.palette)).unwrap_or_default(),
            form_cursor: c.form_list_cursor_palette,
            picture: c.pictures.ok.palette,
            chatbox: h.chatbox.palette,
            chatbox_text: h.chatbox.text_palette,
            form_name: c.versioned.base.form_name_palettes.first().copied().unwrap_or_default(),
            frame: c.frame_palettes.first().copied().unwrap_or_default(),
            other: c.other_palette,
        }
    }

    /// The color drawing `name` (`hud/hp-box`, `banners/battle-start`...)
    /// shows its palette entry (row `p`, index `k`) in.
    pub fn color(&self, name: &str, p: u8, k: u8) -> u16 {
        let k = k as usize & 15;
        match name {
            "tactics/header" | "tactics/target" | "tactics/distance" => self.tactics[k],
            "tactics/card" => self.card[k],
            n if n.starts_with("tactics/emblem-") => self.emblems.get(&n["tactics/emblem-".len()..]).unwrap_or(&self.cursor)[k],
            n if n.starts_with("tactics/element-") || n.starts_with("tactics/chip-arrow-") => self.element[k],
            n if n.starts_with("tactics/cursor-") => self.hand_cursor[k],
            n if n.starts_with("tactics/lock-on-") => self.lock_on[k],
            n if n.starts_with("tactics/hand-") => self.hand[k],
            n if n.starts_with("tactics/") => self.controls[k],
            n if n.starts_with("banner") => self.banner[k],
            n if n.starts_with("hud/gauge") => self.gauge[k],
            n if n.starts_with("hud/waiting") => self.waiting[k],
            "hud/hp-box" | "custom/name-bar-0" | "custom/name-bar-1" => self.hp[k],
            "hud/navi-box" => self.navi[k],
            n if n.starts_with("hud/count") || n.starts_with("hud/mugshot") => self.face[k],
            n if n.starts_with("hud/chatbox-arrow") => self.chatbox_text[k],
            n if n.starts_with("hud/chatbox") => self.chatbox[k],
            n if n.starts_with("custom/emblem-") => self.emblems.get(&n["custom/emblem-".len()..]).unwrap_or(&self.cursor)[k],
            n if n.starts_with("custom/cursor") || n.starts_with("custom/regular") => self.cursor[k],
            n if n.starts_with("custom/form-list-cursor") => self.form_cursor[k],
            n if n.starts_with("custom/picture") => self.picture[k],
            "custom/form-name-bar" => self.form_name[k],
            "custom/element-frame" => self.element[k],
            _ => match p {
                11 => self.icon[k],
                13 => self.hp[k],
                14 | 15 => self.other[k],
                _ => self.frame[k],
            },
        }
    }
}

/// The color drawing `name` is looked at in for its palette entry (row `p`,
/// index `k`): its picture's first palette's.
pub fn view(bundle: &Bundle, name: &str, p: u8, k: u8) -> u16 {
    Views::of(bundle).color(name, p, k)
}

/// A banner's bar's picture ([`crate::letters::bar_colors`]: none
/// where its picture has none): its picture with its letters off, each
/// letter pixel the bar's color nearest it on its row.
fn banner_grid(b: &saito_assets::BannerLayout) -> Option<Grid> {
    use crate::letters::{Picture, bar_colors, bar_rows, bar_shared_rim, erased};
    if b.glyphs.is_empty() {
        return None;
    }
    let cells = b.glyphs.len() / 2;
    let picture = Picture::glyphs(&b.glyphs, 0, cells);
    let colors = bar_colors(&picture)?;
    let (top, bottom) = bar_rows(&picture, &colors)?;
    let shared = bar_shared_rim(&picture, &colors, top, bottom);
    let bar = if shared.is_empty() {
        erased(&picture, |v| v == 0 || colors.contains(&v))
    } else {
        // When the bar's border color is shared with the letters' rim (EXE2),
        // clear rows outside the bar and erase interior letter rims alongside
        // letter faces so only the bar remains.
        let is_face = |x: i32, y: i32| picture.at(x, y).is_some_and(|v| v != 0 && !colors.contains(&v));
        let mut stripped = picture.clone();
        for y in 0..picture.h as i32 {
            for x in 0..picture.w as i32 {
                let idx = y as usize * picture.w + x as usize;
                let v = picture.pixels[idx];
                if y < top || y > bottom {
                    stripped.pixels[idx] = 0;
                } else if y > top && y < bottom && shared.contains(&v) && (-1..=1).any(|dy| (-1..=1).any(|dx| is_face(x + dx, y + dy))) {
                    stripped.pixels[idx] = 0xFF;
                }
            }
        }
        erased(&stripped, |v| v == 0 || colors.contains(&v))
    };
    let mut c = Canvas::new(bar.w, bar.h, Label::Clear);
    for (i, &v) in bar.pixels.iter().enumerate() {
        c.cells[i] = if v != 0 && colors.contains(&v) { Label::Color(0, v) } else { Label::Clear };
    }
    Some(c.grid())
}

fn tactics_shapes(t: &saito_assets::TacticsScreen, bundle: &Bundle, sh: &mut Shaper) -> saito_assets::shapes::TacticsShapes {
    let custom = &bundle.custom;
    use saito_assets::{TacticsScreen as T, shapes::TacticsShapes};
    let mut s = TacticsShapes::default();
    let mut panel = |name: &str, tiles: &Tiles, map: &[MapEntry], cols: usize, rows: std::ops::Range<usize>| {
        let mut canvas = Canvas::new(cols * 8, map.len() / cols * 8, Label::Clear);
        for (i, e) in map.iter().enumerate() {
            if let Some(tile) = tiles.get(e.tile as usize) {
                canvas.tile(tile, i % cols * 8, i / cols * 8, e.hflip, e.vflip, 0);
            }
        }
        let w = canvas.w;
        let cells = canvas.cells.get(rows.start * w..rows.end * w)?.to_vec();
        sh.drawing(name, Grid { w, h: rows.len(), cells })
    };
    // The lip and the first seven body rows are common to both menus.
    let split = 7 * T::WINDOW_COLS;
    if t.header_map.len() == T::WINDOW_COLS && t.target_map.len() == T::WINDOW_ROWS * T::WINDOW_COLS
        && t.target_map.len() == t.distance_map.len() && t.target_map[..split] == t.distance_map[..split]
    {
        // Include one adjacent scanline on each side of the seam. The
        // renderer clips it after filtering the two rasters at display scale.
        let top = [t.header_map.as_slice(), &t.target_map[..split + T::WINDOW_COLS]].concat();
        s.header = panel("tactics/header", &t.window_tiles, &top, T::WINDOW_COLS, 0..65);
        s.target = panel("tactics/target", &t.window_tiles, &t.target_map, T::WINDOW_COLS, 55..128);
        s.distance = panel("tactics/distance", &t.window_tiles, &t.distance_map, T::WINDOW_COLS, 55..128);
    }
    if t.chip_card_map.len() == T::CHIP_CARD_COLS * T::CHIP_CARD_ROWS {
        s.card = panel("tactics/card", &t.chip_card_tiles, &t.chip_card_map, T::CHIP_CARD_COLS, 0..8 * T::CHIP_CARD_ROWS);
    }
    for emblem in &custom.emblems {
        let file = format!("tactics/emblem-{}", emblem.navi);
        if sh.file(&file).is_some()
            && let Some(d) = sh.tiles(&file, &emblem.tiles, 0, 2, 2)
        {
            s.emblems.push((emblem.navi.clone(), d));
        }
    }
    s.reticle = sh.tiles("tactics/reticle", &t.reticle, 0, 2, 2);
    let mut frames = |name: &str, tiles: &Tiles, w: usize, h: usize, count: usize| {
        all((0..count).map(|i| sh.tiles(&format!("tactics/{name}-{i}"), tiles, i * w * h, w, h)).collect())
    };
    s.target_cursor = frames("target-cursor", &t.target_cursor, 2, 2, 3);
    s.distance_cursor = frames("distance-cursor", &t.distance_cursor, 2, 2, 3);
    s.chip_arrow = frames("chip-arrow", &t.chip_arrow, 2, 2, 2);
    s.scroll = frames("scroll", &t.scroll_arrows, 1, 1, 2);
    if let Some(bar) = &bundle.hud.real_op_bar {
        s.hand = frames("hand", &bar.frames[0], 10, 2, 2);
        s.cursor_top = frames("cursor-top", &bar.cursor_top, 4, 2, 3);
        s.cursor_sides = frames("cursor-sides", &bar.cursor_sides, 1, 2, 2);
        if let Some(sheet) = bundle.real_op_reticle() {
            s.lock_on = all(sheet.tilesets.iter().enumerate()
                .map(|(i, tiles)| sh.tiles(&format!("tactics/lock-on-{i}"), tiles, 0, 2, 4)).collect());
        }
    }
    // BR4J has thirteen distinct icon families. Its remaining entries
    // repeat the last (neutral) icon.
    s.element_frame = sh.tiles("tactics/element-frame", &custom.element_frame, 0, 2, 2);
    s.elements = (0..13).map(|i| sh.tiles(&format!("tactics/element-{i}"), &custom.elements, 4 * i, 2, 2)).collect();
    if custom.digits.len() >= 20 {
        s.damage = crate::letters::digits(&custom.digits, 0, 10, |px| px == 7);
    }
    s
}

/// The HUD's frames ([`HudShapes`]), and the emotion window's frame apart
/// from its faces.
pub fn hud_shapes(h: &Hud, sh: &mut Shaper, say: &mut dyn FnMut(String)) -> (HudShapes, Option<MugshotFrame>, Option<MugshotBoxFrame>) {
    let mut s = HudShapes::default();
    if sh.file("hud/waiting").is_some() && !h.waiting.is_empty() {
        s.waiting = sh.tiles("hud/waiting", &h.waiting, 0, h.waiting.len() / 2, 2);
    }
    // A HUD layer's tile by its number, the gauge's with its letters off.
    let gauge_base = crate::letters::gauge_base(&h.gauge_tiles, h.gauge_first_tile, &h.gauge_frame, &h.letters.words);
    let layer_tile = |tile: u16| -> Option<&[u8]> {
        match tile.checked_sub(h.gauge_first_tile).filter(|&i| (i as usize) < gauge_base.len()) {
            Some(i) => gauge_base.get(i as usize),
            None => h.layer_tile(tile),
        }
    };
    // The HP box, its digits' cells the box's blank glyph.
    if h.hp_box.len() == 12 {
        let mut c = Canvas::new(48, 16, Label::Clear);
        let mut ok = true;
        for (i, e) in h.hp_box.iter().enumerate() {
            let (col, row) = (i % 6, i / 6);
            let tile = if (1..5).contains(&col) { Some(h.first_tile + 2 * Hud::HP_BLANK as u16 + row as u16) } else { Some(e.tile) };
            match tile.and_then(layer_tile) {
                Some(t) => c.tile(t, 8 * col, 8 * row, e.hflip && !(1..5).contains(&col), e.vflip && !(1..5).contains(&col), 0),
                None => ok = false,
            }
        }
        if ok {
            s.hp_box = sh.drawing("hud/hp-box", c.grid());
        } else {
            say("the HP box has tiles the HUD layer lacks: it stays a picture".into());
        }
    }
    // The gauge's frame, its fill's cells holes.
    let columns = Hud::GAUGE_COLUMNS;
    if h.gauge_frame.len() == 2 * columns {
        let mut c = Canvas::new(8 * columns, 16, Label::Clear);
        let mut cells = Vec::new();
        for (i, e) in h.gauge_frame.iter().enumerate() {
            let (col, row) = (i % columns, i / columns);
            if row == Hud::GAUGE_FILL_ROW && (Hud::GAUGE_FILL_COLUMN..Hud::GAUGE_FILL_COLUMN + Hud::GAUGE_FILL_CELLS).contains(&col) {
                c.hole(col, row);
                continue;
            }
            if let Some(t) = layer_tile(e.tile) {
                c.tile(t, 8 * col, 8 * row, e.hflip, e.vflip, 0);
            }
            cells.push([col as u8, row as u8]);
        }
        s.gauge_frame = sh.drawing("hud/gauge-frame", c.grid()).map(|drawing| MapDrawing { parts: vec![saito_assets::shapes::MapPart { name: "gauge-frame".into(), drawing, cells, plain: Vec::new() }] });
    }
    s.gauge_cells = gauge_cells(h, &gauge_base, sh, say);
    // The emotion window's boxes beside the face.
    s.count_blank = sh.tiles("hud/count-blank", &h.letters.counts.blank, 0, 2, 2);
    s.count_box = sh.tiles("hud/count-box", &h.count_box, 0, 2, 2);
    s.navi_box = sh.tiles("hud/navi-box", &h.navi_box, 0, 2, 2);
    s.mugshot_boxes = h.mugshot_boxes.iter().enumerate().map(|(k, b)| sh.tiles(&format!("hud/mugshot-box-{k}"), b, 0, 2, 2)).collect();
    if s.mugshot_boxes.iter().all(Option::is_none) {
        s.mugshot_boxes.clear();
    }
    let frame = mugshot_frame(h, say);
    if let Some(f) = &frame {
        // (The ring alone, the faces' pixels holes.)
        let mut c = Canvas::new(32, 16, Label::Clear);
        let faces: Vec<&Tiles> = h.mugshots.iter().map(|(t, _)| t).chain(h.navi_mugshots.iter().map(|m| &m.tiles)).collect();
        for k in 0..8 {
            let (x0, y0) = (8 * (k % 4), 8 * (k / 4));
            for i in 0..64 {
                let (x, y) = (x0 + i % 8, y0 + i / 8);
                let ring = f.ring.pixels[k * 64 + i] != 0;
                let drawn = faces.iter().any(|t| t.pixels.get(k * 64 + i).is_some_and(|&v| v != 0));
                c.cells[y * 32 + x] = if ring { Label::Color(0, 1) } else if drawn { Label::Hole } else { Label::Clear };
            }
        }
        s.mugshot_frame = sh.drawing("hud/mugshot-frame", c.grid());
    }
    let box_frame = mugshot_box_frame(h, say);
    if let Some(f) = &box_frame {
        // (The ring alone, the boxes' pixels holes.)
        let mut c = Canvas::new(16, 16, Label::Clear);
        for k in 0..4 {
            let (x0, y0) = (8 * (k % 2), 8 * (k / 2));
            for i in 0..64 {
                let (x, y) = (x0 + i % 8, y0 + i / 8);
                let ring = f.ring.pixels[k * 64 + i] != 0;
                let drawn = h.mugshot_boxes.iter().any(|t| t.pixels.get(k * 64 + i).is_some_and(|&v| v != 0));
                c.cells[y * 16 + x] = if ring { Label::Color(0, 1) } else if drawn { Label::Hole } else { Label::Clear };
            }
        }
        s.mugshot_box_frame = sh.drawing("hud/mugshot-box-frame", c.grid());
    }
    // The chatbox's box, each of its maps: its kinds' (the message box,
    // the description box), each at its opening steps.
    let g = &h.chatbox;
    let mut maps: Vec<NamedMap> = Vec::new();
    for (kind, steps) in g.boxes.iter().enumerate() {
        for (step, map) in steps.iter().enumerate() {
            let name = format!("hud/chatbox-{kind}-{step}");
            if map.len() != Chatbox::COLUMNS * Chatbox::ROWS {
                maps.push((name, None));
                continue;
            }
            let mut c = Canvas::new(8 * Chatbox::COLUMNS, 8 * Chatbox::ROWS, Label::Clear);
            let mut cells = Vec::new();
            for (i, e) in map.iter().enumerate() {
                let (x, y) = (i % Chatbox::COLUMNS, i / Chatbox::COLUMNS);
                if let Some(t) = g.tiles.get(e.tile as usize) {
                    c.tile(t, 8 * x, 8 * y, e.hflip, e.vflip, 0);
                    cells.push([x as u8, y as u8]);
                }
            }
            maps.push((name, Some((c.grid(), cells))));
        }
    }
    if maps.iter().any(|(n, _)| sh.file(n).is_some()) {
        s.chatbox = map_drawings(&maps, sh);
    }
    // Its key-wait arrow, its frames (2x2 tiles each).
    let arrow: Vec<Option<Drawing>> = (0..g.arrow.len() / 4).map(|k| sh.tiles(&format!("hud/chatbox-arrow-{k}"), &g.arrow, 4 * k, 2, 2)).collect();
    s.chatbox_arrow = all(arrow);
    (s, frame, box_frame)
}

/// The gauge's cells ([`GaugeCells`]): all of them drawn, or none.
fn gauge_cells(h: &Hud, base: &Tiles, sh: &mut Shaper, say: &mut dyn FnMut(String)) -> Option<GaugeCells> {
    let solid = h.real_op_bar.is_some();
    let required = if solid { Hud::GAUGE_FILLED + 1 } else { Hud::GAUGE_L_OR_R + 8 };
    if base.len() < required as usize {
        say("the gauge has too few tiles for its cells: they stay pictures".into());
        return None;
    }
    let empty = sh.tiles("hud/gauge-empty", base, 0, 1, 1);
    let filled = sh.tiles("hud/gauge-filled", base, Hud::GAUGE_FILLED as usize, 1, 1);
    // Whether each cell filled by eighths is the filled cell to that column
    // and the empty one past it.
    let (empty_tile, full_cell) = (base.get(0)?, base.get(Hud::GAUGE_FILLED as usize)?);
    let cut = (1..8usize).all(|k| base.get(k).is_some_and(|t| (0..64).all(|i| t[i] == if i % 8 < k { full_cell[i] } else { empty_tile[i] })));
    if !cut {
        say("the gauge's cells filled by eighths aren't its filled cell cut short: its fill ends on whole pixels".into());
    }
    // Real Operation keeps the filled cell at full charge, with no shimmer or prompt.
    if solid {
        return Some(GaugeCells { empty: empty?, filled: filled?, cut, ..Default::default() });
    }
    let full: Vec<Option<Drawing>> = (0..4).map(|k| sh.tiles(&format!("hud/gauge-full-{k}"), base, (Hud::GAUGE_FULL + k) as usize, 1, 1)).collect();
    // L or R: its letters off where the graphics have them.
    let l_or_r: Vec<Option<Drawing>> = (0..2)
        .map(|f| {
            let blank = h.letters.words.l_or_r[f].as_ref().map(|w| w.blank.clone());
            let first = (Hud::GAUGE_L_OR_R + 4 * f as u16) as usize;
            let tiles = blank.unwrap_or_else(|| Tiles { pixels: base.pixels[first * Tiles::TILE..(first + 4) * Tiles::TILE].to_vec() });
            sh.tiles(&format!("hud/gauge-l-or-r-{f}"), &tiles, 0, 4, 1)
        })
        .collect();
    let full: Option<Vec<Drawing>> = full.into_iter().collect();
    let l_or_r: Option<Vec<Drawing>> = l_or_r.into_iter().collect();
    Some(GaugeCells { empty: empty?, filled: filled?, full: full?, l_or_r: l_or_r?, cut })
}

/// The emotion window's frame apart from its faces: the pixels every face
/// shows in its frame's color (the color most of its pictures' edge pixels
/// are), where nearly all of them do; each face apart from it where all its
/// ring is that color. What a face keeps is said.
fn mugshot_frame(h: &Hud, say: &mut dyn FnMut(String)) -> Option<MugshotFrame> {
    let faces: Vec<&Tiles> = h.mugshots.iter().map(|(t, _)| t).chain(h.navi_mugshots.iter().map(|m| &m.tiles)).filter(|t| t.len() == 8).collect();
    if faces.len() < 2 {
        return None;
    }
    // (A face's pixel at (x, y) of its 32x16, tiles row by row.)
    let at = |t: &Tiles, x: usize, y: usize| t.pixels[((y / 8) * 4 + x / 8) * 64 + (y % 8) * 8 + x % 8];
    let frame_color = |t: &Tiles| -> Option<u8> {
        let mut count = [0usize; 16];
        for x in 0..32 {
            for y in [0, 15] {
                count[at(t, x, y) as usize & 15] += 1;
            }
        }
        for y in 0..16 {
            for x in [0, 31] {
                count[at(t, x, y) as usize & 15] += 1;
            }
        }
        (1..16).max_by_key(|&c| (count[c], c)).filter(|&c| count[c] > 0).map(|c| c as u8)
    };
    let colors: Vec<Option<u8>> = faces.iter().map(|t| frame_color(t)).collect();
    let mut ring = Tiles { pixels: vec![0; 8 * Tiles::TILE] };
    let mut any = false;
    for y in 0..16 {
        for x in 0..32 {
            let n = faces.iter().zip(&colors).filter(|(t, c)| c.is_some_and(|c| at(t, x, y) == c)).count();
            if n * 10 >= faces.len() * 9 {
                ring.pixels[((y / 8) * 4 + x / 8) * 64 + (y % 8) * 8 + x % 8] = 1;
                any = true;
            }
        }
    }
    if !any {
        say("the emotion window's faces share no frame: it stays in each face".into());
        return None;
    }
    let mut frame = MugshotFrame { ring, ..MugshotFrame::default() };
    let mut kept = Vec::new();
    frame.faces = h.mugshots.iter().enumerate().map(|(i, (t, _))| frame.split(t).or_else(|| {
        kept.push(format!("{i:#04x}"));
        None
    })).collect();
    frame.navi_faces = h.navi_mugshots.iter().enumerate().map(|(i, m)| frame.split(&m.tiles).or_else(|| {
        kept.push(format!("{:#04x}", saito_assets::NAVI_MUGSHOTS as usize + i));
        None
    })).collect();
    if !kept.is_empty() {
        say(format!("note: the emotion window's faces {} cover its frame in places and keep it (drawn as their pictures)", kept.join(", ")));
    }
    Some(frame)
}

/// The frame of the boxes the faces bring beside them (EXE4's and EXE5's), apart from what each shows: the pixels
/// every box shows in its frame's color (the color most of its edge pixels are), where nearly all of them do; each box
/// apart from it where all its ring is that color. What a box keeps is said.
fn mugshot_box_frame(h: &Hud, say: &mut dyn FnMut(String)) -> Option<MugshotBoxFrame> {
    let boxes: Vec<&Tiles> = h.mugshot_boxes.iter().filter(|t| t.len() == 4).collect();
    if boxes.len() < 2 {
        return None;
    }
    // (A box's pixel at (x, y) of its 16x16, tiles row by row.)
    let at = |t: &Tiles, x: usize, y: usize| t.pixels[((y / 8) * 2 + x / 8) * 64 + (y % 8) * 8 + x % 8];
    let frame_color = |t: &Tiles| -> Option<u8> {
        let mut count = [0usize; 16];
        for i in 0..16 {
            for (x, y) in [(i, 0), (i, 15), (0, i), (15, i)] {
                count[at(t, x, y) as usize & 15] += 1;
            }
        }
        (1..16).max_by_key(|&c| (count[c], c)).filter(|&c| count[c] > 0).map(|c| c as u8)
    };
    let colors: Vec<Option<u8>> = boxes.iter().map(|t| frame_color(t)).collect();
    let mut ring = Tiles { pixels: vec![0; 4 * Tiles::TILE] };
    let mut any = false;
    for y in 0..16 {
        for x in 0..16 {
            let n = boxes.iter().zip(&colors).filter(|(t, c)| c.is_some_and(|c| at(t, x, y) == c)).count();
            if n * 10 >= boxes.len() * 9 {
                ring.pixels[((y / 8) * 2 + x / 8) * 64 + (y % 8) * 8 + x % 8] = 1;
                any = true;
            }
        }
    }
    if !any {
        say("the faces' boxes share no frame: it stays in each box".into());
        return None;
    }
    let mut frame = MugshotBoxFrame { ring, ..MugshotBoxFrame::default() };
    let mut kept = Vec::new();
    frame.boxes = h
        .mugshot_boxes
        .iter()
        .enumerate()
        .map(|(i, t)| {
            if t.is_empty() {
                return None;
            }
            frame.split(t).or_else(|| {
                kept.push(format!("{i:#04x}"));
                None
            })
        })
        .collect();
    if !kept.is_empty() {
        say(format!("note: the faces' boxes {} cover their frame in places and keep it (drawn as their pictures)", kept.join(", ")));
    }
    Some(frame)
}

/// The custom screen's frames ([`CustomShapes`]).
pub fn custom_shapes(c: &CustomScreen, sh: &mut Shaper, say: &mut dyn FnMut(String)) -> CustomShapes {
    let mut s = CustomShapes::default();
    if c.window_emblem.is_none() {
        for emblem in &c.emblems {
            let file = format!("custom/emblem-{}", emblem.navi);
            if sh.file(&file).is_some() && let Some(d) = sh.tiles(&file, &emblem.tiles, 0, 2, 2) {
                s.emblems.push((emblem.navi.clone(), d));
            }
        }
    }
    if c.remaining_turns.len() >= 18 {
        // Check the drawing against a populated strip so the digit ink is present.
        let mut strip = c.remaining_turns.clone();
        strip.pixels.copy_within(9 * Tiles::TILE..11 * Tiles::TILE, 2 * Tiles::TILE);
        s.remaining_turns = sh.tiles("custom/remaining-turns", &strip, 0, 8, 1);
    }
    let window = if c.letters.window_blank.len() == c.window_tiles.len() { &c.letters.window_blank } else { &c.window_tiles };
    let mut maps: Vec<NamedMap> = Vec::new();
    for (k, m) in c.window_maps.iter().enumerate() {
        maps.push((format!("custom/window-{k}"), window_grid(c, window, m, &c.window_patches, &|_, _| false, say)));
    }
    // (The opening steps lay no names: where the names go they show the
    // panel's empty bars, and above it the chip window's frame, which is
    // the window's with the form list's tab, the last, as that lays and
    // draws it: drawn as it is there.)
    let tab = c.window_maps.last().zip(maps.last().and_then(|(_, m)| m.as_ref()).map(|(_, cells)| cells.clone()));
    for (k, m) in c.form_list_maps.iter().enumerate() {
        let opening = k < CustomScreen::FORM_LIST_OPENING_MAPS;
        let chips = |x: usize, y: usize| tab.as_ref().is_some_and(|(t, cells)| t.get(y * 15 + x) == m.get(y * 15 + x) && cells.contains(&[x as u8, y as u8]));
        let names = |x: usize, y: usize| !opening || !chips(x, y);
        maps.push((format!("custom/form-list-{k}"), window_grid(c, window, m, &c.form_list_patches, &names, say)));
    }
    let mut drawn = map_drawings(&maps, sh);
    s.form_list_maps = drawn.split_off(c.window_maps.len());
    s.window_maps = drawn;
    if let Some(e) = &c.window_emblem {
        let frames = e.frames.iter().enumerate().map(|(i, frame)| {
            // The middle 16x16 of the 2x3 tiles turns. The surrounding
            // metalwork belongs to the static window drawing.
            if (e.width, e.height) != (2, 3) || frame.len() != 6 {
                return None;
            }
            let mut canvas = Canvas::new(16, 24, Label::Clear);
            for (k, cell) in frame.iter().enumerate() {
                let tile = e.tiles.get(cell.tile.checked_sub(e.first_tile)? as usize)?;
                canvas.tile(tile, k % 2 * 8, k / 2 * 8, cell.hflip, cell.vflip, cell.palette);
            }
            let mut cells = canvas.cells[4 * 16..20 * 16].to_vec();
            for (j, pixel) in cells.iter_mut().enumerate() {
                let dx = (j % 16) as i32 * 2 - 15;
                let dy = (j / 16) as i32 * 2 - 15;
                if dx * dx + dy * dy > 16 * 16 {
                    *pixel = Label::Clear;
                }
            }
            sh.drawing(&format!("custom/emblem-{i}"), Grid { w: 16, h: 16, cells })
        });
        s.window_emblem = all(frames.collect());
    }
    // The column's cells, both looks; an empty slot's box; a code's plate.
    let count = if c.column_cells.len() >= 8 { 4 } else { 2 };
    let column: Vec<Option<Drawing>> = (0..count).map(|k| sh.glyphs(&format!("custom/column-cell-{k}"), &c.column_cells, k, 1)).collect();
    s.column_cells = all(column);
    s.empty_icon = sh.tiles("custom/empty-icon", &c.empty_icon, 0, 2, 2);
    s.empty_column_icon = c.empty_column_icon.as_ref().and_then(|tiles| sh.tiles("custom/empty-column-icon", tiles, 0, 2, 2));
    // The frame the element icons share (`elements::split`), but for its
    // ground round the ring, which the drawing leaves out (the user: "don't
    // draw the square background under the element icon since it just looks
    // awkward, only the icon frame should be filled in").
    if let Some((_, outside)) = c.element_outside() {
        let pixels = c.element_frame.pixels.iter().zip(&outside).map(|(&p, &o)| if o { 0 } else { p }).collect();
        s.element_frame = sh.tiles("custom/element-frame", &Tiles { pixels }, 0, 2, 2);
    }
    s.slot_code = slot_code(c, sh, say);
    // The cursors, their corners alone (the chip cursor's) or meeting each
    // other (the form list's).
    let cursor: Vec<Option<Drawing>> = (0..c.cursor.len()).map(|k| sh.tiles(&format!("custom/cursor-{k}"), &c.cursor, k, 1, 1)).collect();
    s.cursor = all(cursor);
    let tiles: Vec<Option<Drawing>> = (0..c.form_list_cursor.len()).map(|k| sh.tiles(&format!("custom/form-list-cursor-{k}"), &c.form_list_cursor, k, 1, 1)).collect();
    s.form_list_cursor = all(tiles);
    // The buttons' looks, each set's as its drawing's file has it (as many
    // cells side by side as its width takes), while the files go on.
    let versions = std::iter::once((&c.versioned.base_version, &c.versioned.base))
        .chain(c.versioned.versions.iter().map(|(key, v)| (key, v)));
    let own = versions.flat_map(|(key, v)| v.buttons.iter().map(move |(name, b)| (c.versioned.name(name, Some(key)), b)));
    for (name, b) in c.buttons.iter().map(|(name, b)| (name.clone(), b)).chain(own) {
        let (w, h) = (b.width as usize, b.height as usize);
        if w == 0 || h == 0 {
            continue;
        }
        let mut sets = Vec::new();
        for k in 0.. {
            let file = format!("custom/button-{name}-{k}");
            let Some((_, text)) = sh.file(&file) else { break };
            let cells = saito_assets::shapes::from_svg(&text).map_or(1, |d| (d.size[0] as usize / (8 * w)).max(1));
            let mut canvas = Canvas::new(8 * w * cells, 8 * h, Label::Clear);
            let mut whole = true;
            for j in 0..cells {
                for t in 0..w * h {
                    match b.tiles.get((k * cells + j) * w * h + t) {
                        Some(tile) => canvas.tile(tile, 8 * (j * w + t % w), 8 * (t / w), false, false, 0),
                        None => whole = false,
                    }
                }
            }
            if !whole {
                say(format!("{file}: its button's pictures have no such set: its looks stay pictures"));
                sets.clear();
                break;
            }
            match sh.drawing(&file, canvas.grid()) {
                Some(d) => sets.push(d),
                // (Why is said where it is read.)
                None => {
                    sets.clear();
                    break;
                }
            }
        }
        if !sets.is_empty() {
            s.buttons.push((name, sets));
        }
    }
    // The chip window's pictures with their letters off, the graphics' own
    // language's and each other language's.
    let columns = c.picture_columns();
    let rows = c.picture_tiles() / columns;
    let langs = std::iter::once((String::new(), &c.letters.pictures)).chain(c.languages.iter().map(|(l, x)| (format!("-{l}"), &x.letters)));
    for (suffix, p) in langs {
        let named = [("ok", p.ok.as_ref()), ("ok-picked", p.ok_picked.as_ref()), ("other", p.other.as_ref())].into_iter().map(|(n, l)| (n.to_string(), l)).chain(p.buttons.iter().map(|(n, l)| (n.clone(), l.as_ref())));
        for (name, letters) in named {
            let Some(l) = letters else { continue };
            let file = format!("custom/picture-{name}{suffix}");
            if sh.file(&file).is_none() {
                continue;
            }
            if let Some(d) = tiles_grid(&l.blank, 0, columns, rows).and_then(|g| sh.drawing(&file, g)) {
                s.pictures.push((format!("{name}{suffix}"), d));
            }
        }
    }
    // The bar the form list's names lie on (every version's, where the
    // names come apart into it, their portraits and their letters).
    if let Some((_, layers)) = crate::letters::form_names_layered(c).0.first() {
        s.form_name_bar = tiles_grid(&layers.bar, 0, CustomScreen::FORM_NAME_COLUMNS, CustomScreen::FORM_NAME_TILES / CustomScreen::FORM_NAME_COLUMNS).and_then(|g| sh.drawing("custom/form-name-bar", g));
    }
    // The Regular chip's frame, its frames (32x32 each).
    let regular: Vec<Option<Drawing>> = (0..c.regular.len() / 16).map(|k| sh.tiles(&format!("custom/regular-{k}"), &c.regular, 16 * k, 4, 4)).collect();
    s.regular = all(regular);
    // (By name.)
    s.buttons.sort_by(|a, b| a.0.cmp(&b.0));
    s.pictures.sort_by(|a, b| a.0.cmp(&b.0));
    // The enemy names' bar: its end (the bar's cells right of it), its
    // cell (more of them either side).
    if c.name_bar.len() >= 4 {
        let end = sh.glyphs("custom/name-bar-0", &c.name_bar, 0, 1);
        let cell = sh.glyphs("custom/name-bar-1", &c.name_bar, 1, 1);
        if let (Some(end), Some(cell)) = (end, cell) {
            s.name_bar = vec![end, cell];
        }
    }
    s
}

/// Every one of a set of drawings, or none (a set is drawn whole or as its
/// pictures).
fn all(set: Vec<Option<Drawing>>) -> Vec<Drawing> {
    set.into_iter().collect::<Option<Vec<_>>>().unwrap_or_default()
}

/// A slot's code's plate: the blank of every lettered code (A to Z, `*`),
/// which must be one; none if they differ.
fn slot_code(c: &CustomScreen, sh: &mut Shaper, say: &mut dyn FnMut(String)) -> Option<Drawing> {
    let set = &c.letters.slot_codes;
    let blanks: Vec<&[u8]> = (0..27).filter(|&k| set.glyphs.get(k).is_some_and(Option::is_some)).filter_map(|k| set.blank.pixels.get(2 * k * Tiles::TILE..(2 * k + 2) * Tiles::TILE)).collect();
    let first = *blanks.first()?;
    if blanks.iter().any(|b| *b != first) {
        say("the slots' codes' plates differ with their letters off: they stay pictures".into());
        return None;
    }
    sh.tiles("custom/slot-code", &Tiles { pixels: first.to_vec() }, 0, 2, 1)
}

/// A window map's frame: its own tiles (the window's, letters off), each
/// cell something else is laid in a hole: the patches, the column's cells,
/// the form list's names (where `names` says), a button at its own place, the
/// screen's emblem, OK (the cells its cursor's corners take half of or
/// more), and any tile not the window's.
fn window_grid(c: &CustomScreen, window: &Tiles, map: &[MapEntry], patches: &PatchList, names: &dyn Fn(usize, usize) -> bool, say: &mut dyn FnMut(String)) -> Option<(Grid, Vec<[u8; 2]>)> {
    const COLUMNS: usize = 15;
    let rows = c.rows();
    if map.len() != COLUMNS * rows {
        say(format!("a window map has {} cells, not 15x{rows}: it stays a picture", map.len()));
        return None;
    }
    let mut hole = vec![false; COLUMNS * rows];
    let mark = |x: usize, y: usize, hole: &mut Vec<bool>| {
        if x < COLUMNS && y < rows {
            hole[y * COLUMNS + x] = true;
        }
    };
    for p in &patches.patches {
        for y in p.y as usize..(p.y + p.height) as usize {
            for x in p.x as usize..(p.x + p.width) as usize {
                mark(x, y, &mut hole);
            }
        }
    }
    let l = &c.layout;
    for i in 0..5 {
        for &x in &l.column_columns {
            mark(x as usize, l.column_row as usize + 2 * i, &mut hole);
            mark(x as usize, l.column_row as usize + 2 * i + 1, &mut hole);
        }
    }
    let [x0, y0] = l.form_names_at.map(usize::from);
    for slot in 0..5 {
        for i in 0..CustomScreen::FORM_NAME_TILES {
            let (x, y) = (x0 + i % CustomScreen::FORM_NAME_COLUMNS, y0 + 2 * slot + i / CustomScreen::FORM_NAME_COLUMNS);
            if names(x, y) {
                mark(x, y, &mut hole);
            }
        }
    }
    let buttons = c.buttons.iter().map(|(_, b)| b).chain(c.versioned.versions.iter().flat_map(|(_, v)| v.buttons.iter().map(|(_, b)| b)));
    for b in buttons.chain(c.versioned.base.buttons.iter().map(|(_, b)| b)) {
        if let Some(p) = b.place {
            for y in p.y as usize..p.y as usize + b.height as usize {
                for x in p.x as usize..p.x as usize + b.width as usize {
                    mark(x, y, &mut hole);
                }
            }
        }
    }
    if let Some(e) = &c.window_emblem {
        for y in e.y as usize..(e.y + e.height) as usize {
            for x in e.x as usize..(e.x + e.width) as usize {
                mark(x, y, &mut hole);
            }
        }
    }
    let mut canvas = Canvas::new(8 * COLUMNS, 8 * rows, Label::Clear);
    let mut cells = Vec::new();
    for (i, e) in map.iter().enumerate() {
        let (x, y) = (i % COLUMNS, i / COLUMNS);
        let own = e.tile.checked_sub(CustomScreen::WINDOW_TILE).and_then(|k| window.get(k as usize));
        match own {
            Some(t) if !hole[i] => {
                canvas.tile(t, 8 * x, 8 * y, e.hflip, e.vflip, e.palette & 15);
                cells.push([x as u8, y as u8]);
            }
            _ => canvas.hole(x, y),
        }
    }
    Some((canvas.grid(), cells))
}

/// A map by its drawing's name: its picture and the cells of its own, if it
/// can be read as one.
type NamedMap = (String, Option<(Grid, Vec<[u8; 2]>)>);

/// The maps' frames ([`MapDrawing`]), from the drawings of maps that have
/// one: each map's cells, each of the first drawing (the map's own, then
/// the others in order) that draws something there and was drawn for the
/// same pixels there.
fn map_drawings(maps: &[NamedMap], sh: &mut Shaper) -> Vec<Option<MapDrawing>> {
    // Each map's own drawing, with its pixels at their centers.
    let drawn: Vec<Option<(Drawing, Vec<Label>)>> = maps
        .iter()
        .map(|(name, m)| {
            let (grid, _) = m.as_ref()?;
            // (A map need not have its own: another's may draw all its cells.)
            sh.file(name)?;
            let d = sh.read(name, grid)?;
            let raster = raster(&d);
            Some((d, raster))
        })
        .collect();
    maps.iter()
        .enumerate()
        .map(|(k, (name, m))| {
            let (grid, cells) = m.as_ref()?;
            // (The map's own drawing first, then the others by how many of
            // their cells are this map's: the window most like it.)
            let alike = |o: usize| -> usize {
                let Some((other, other_cells)) = &maps[o].1 else { return 0 };
                cells.iter().filter(|c| other_cells.contains(c)).filter(|&&[cx, cy]| (0..64).all(|i| {
                    let at = (8 * cy as usize + i / 8) * grid.w + 8 * cx as usize + i % 8;
                    other.cells[at] == grid.cells[at]
                })).count()
            };
            let mut others: Vec<usize> = (0..maps.len()).filter(|&o| o != k).collect();
            others.sort_by_key(|&o| (std::cmp::Reverse(alike(o)), o));
            let order: Vec<usize> = std::iter::once(k).chain(others).collect();
            let mut parts: Vec<(usize, Vec<[u8; 2]>)> = Vec::new();
            let mut missing = 0;
            let mut missed: Vec<String> = Vec::new();
            for &[cx, cy] in cells {
                let cell = |g: &Grid| -> Vec<Label> { (0..64).map(|i| g.cells[(8 * cy as usize + i / 8) * g.w + 8 * cx as usize + i % 8]).collect() };
                let want = cell(grid);
                if want.iter().all(|&l| l == Label::Clear) {
                    continue;
                }
                let found = order.iter().copied().find(|&o| {
                    let (Some((_, raster)), Some((other, _))) = (&drawn[o], &maps[o].1) else { return false };
                    let draws = (0..64).any(|i| raster[(8 * cy as usize + i / 8) * grid.w + 8 * cx as usize + i % 8] != Label::Clear);
                    draws && cell(other) == want
                });
                match found {
                    Some(o) => match parts.iter_mut().find(|p| p.0 == o) {
                        Some(p) => p.1.push([cx, cy]),
                        None => parts.push((o, vec![[cx, cy]])),
                    },
                    None => {
                        missing += 1;
                        missed.push(format!("({cx}, {cy})"));
                    }
                }
            }
            if missing > 0 {
                let more = if missed.len() > 12 { format!(" and {} more", missed.len() - 12) } else { String::new() };
                sh.notes.push(format!("{name}: {missing} cells no drawing draws stay pictures: {}{more}", missed.iter().take(12).cloned().collect::<Vec<_>>().join(" ")));
            }
            // (Its holes a part's drawing paints one color over, at its
            // pixels' centers, but where it rounds or cuts an edge (at
            // least the share a drawing must give a picture): where the
            // screen lays that plain color there (the chip window's box with
            // no name in it), the drawing stands in for the cell, so a
            // corner it rounds across the cell is whole. Each with the first
            // of the parts' drawings in the order above that does.)
            let mut plain: Vec<(usize, ([u8; 2], [u8; 2]))> = Vec::new();
            for cy in 0..grid.h / 8 {
                for cx in 0..grid.w / 8 {
                    let at = |i: usize| (8 * cy + i / 8) * grid.w + 8 * cx + i % 8;
                    if !(0..64).all(|i| grid.cells[at(i)] == Label::Hole) {
                        continue;
                    }
                    let found = order.iter().copied().filter(|&o| parts.iter().any(|p| p.0 == o)).find_map(|o| {
                        let (_, raster) = drawn[o].as_ref()?;
                        let colors: Vec<[u8; 2]> = (0..64).filter_map(|i| match raster[at(i)] { Label::Color(p, c) => Some([p, c]), _ => None }).collect();
                        let most = colors.iter().copied().max_by_key(|&k| (colors.iter().filter(|&&c| c == k).count(), std::cmp::Reverse(k)))?;
                        let share = colors.iter().filter(|&&c| c == most).count() as f32 / 64.0;
                        (share >= MATCH).then_some((o, most))
                    });
                    if let Some((o, color)) = found {
                        plain.push((o, ([cx as u8, cy as u8], color)));
                    }
                }
            }
            let parts: Vec<saito_assets::shapes::MapPart> = parts
                .into_iter()
                .filter_map(|(o, cells)| {
                    let (d, _) = drawn[o].as_ref()?;
                    let share = matching_in(grid, d, &cells);
                    let line = format!("{name}: {} for {} cells: {:.1}% of their pixels", maps[o].0, cells.len(), 100.0 * share);
                    sh.notes.push(if share < MATCH { format!("{line}, far from the picture") } else { format!("note: {line}") });
                    let plain = plain.iter().filter(|(q, _)| *q == o).map(|&(_, c)| c).collect();
                    Some(saito_assets::shapes::MapPart { name: maps[o].0.trim_start_matches("custom/").trim_start_matches("hud/").to_string(), drawing: d.clone(), cells, plain })
                })
                .collect();
            if sh.sources.is_some() {
                let own = drawn[k].as_ref().map(|(d, _)| d.clone());
                sh.kept.push((name.clone(), grid.clone(), own));
            }
            (!parts.is_empty()).then_some(MapDrawing { parts })
        })
        .collect()
}
