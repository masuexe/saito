//! Content for tests: content/exe6's definitions (and EXE5's and EXE4's:
//! [`exe5_content`], [`exe4_content`]), each game alone as a match loads it,
//! with their own strings.

use saito_battle::Content;
use std::sync::{Arc, OnceLock};

/// The repository's content directory.
const CONTENT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../content");

/// content/'s games `games` (each by its index and what it requires), with
/// their strings: defined, or why not.
pub fn defined(games: &[&str]) -> Result<Content, String> {
    let mut report = saito_content::report::Report::default();
    let games: Vec<String> = games.iter().map(|g| g.to_string()).collect();
    let read = saito_content::index::read(std::path::Path::new(CONTENT), &games, &mut report).ok_or_else(|| report.to_string())?;
    defined_of(read)
}

/// What a read of content/ read, defined as [`defined`] defines it.
fn defined_of(read: saito_content::index::Read) -> Result<Content, String> {
    let mut c = Content::default();
    c.scripts = read.scripts();
    // (Its game's backgrounds and music, as the loader reads them.)
    if let Some(game) = read.games().first() {
        c.presentation = saito_content::presentation::read(&read.dir.join(game), game)?;
    }
    c.strings = read.strings;
    c.background_pool = saito_content::locale::background_pool(&read.dir);
    c.define().map_err(|e| e.message)?;
    Ok(c)
}

/// content/'s EXE6, defined once per test process.
pub fn exe6_content() -> Arc<Content> {
    static EXE6: OnceLock<Arc<Content>> = OnceLock::new();
    EXE6.get_or_init(|| Arc::new(defined(&["exe6"]).unwrap_or_else(|e| panic!("content/exe6: {e}")))).clone()
}

/// content/'s EXE5 (its game pack and the support packs it depends on), defined
/// once per test process.
pub fn exe5_content() -> Arc<Content> {
    static EXE5: OnceLock<Arc<Content>> = OnceLock::new();
    EXE5.get_or_init(|| Arc::new(defined(&["exe5"]).unwrap_or_else(|e| panic!("content/exe5: {e}")))).clone()
}

/// content/'s EXE4, defined once per test process.
pub fn exe4_content() -> Arc<Content> {
    static EXE4: OnceLock<Arc<Content>> = OnceLock::new();
    EXE4.get_or_init(|| Arc::new(defined(&["exe4"]).unwrap_or_else(|e| panic!("content/exe4: {e}")))).clone()
}

/// content/'s EXE3, defined once per test process.
pub fn exe3_content() -> Arc<Content> {
    static EXE3: OnceLock<Arc<Content>> = OnceLock::new();
    EXE3.get_or_init(|| Arc::new(defined(&["exe3"]).unwrap_or_else(|e| panic!("content/exe3: {e}")))).clone()
}

/// content/'s EXE2, defined once per test process.
pub fn exe2_content() -> Arc<Content> {
    static EXE2: OnceLock<Arc<Content>> = OnceLock::new();
    EXE2.get_or_init(|| Arc::new(defined(&["exe2"]).unwrap_or_else(|e| panic!("content/exe2: {e}")))).clone()
}

/// content/'s EXE1, defined once per test process.
pub fn exe1_content() -> Arc<Content> {
    static EXE1: OnceLock<Arc<Content>> = OnceLock::new();
    EXE1.get_or_init(|| Arc::new(defined(&["exe1"]).unwrap_or_else(|e| panic!("content/exe1: {e}")))).clone()
}

pub fn oss_content() -> Arc<Content> {
    static OSS: OnceLock<Arc<Content>> = OnceLock::new();
    OSS.get_or_init(|| Arc::new(defined(&["oss"]).unwrap_or_else(|e| panic!("content/oss: {e}")))).clone()
}

pub fn exe45_content() -> Arc<Content> {
    static EXE45: OnceLock<Arc<Content>> = OnceLock::new();
    EXE45.get_or_init(|| Arc::new(defined(&["exe45"]).unwrap_or_else(|e| panic!("content/exe45: {e}")))).clone()
}

/// The rulesets of `game` on its content above, read
/// once per test process.
pub fn rulesets(game: &str) -> Arc<crate::ruleset::Rulesets> {
    static ALL: OnceLock<std::sync::Mutex<std::collections::HashMap<String, Arc<crate::ruleset::Rulesets>>>> = OnceLock::new();
    let content = match game {
        "exe1" => exe1_content(),
        "oss" => oss_content(),
        "exe2" => exe2_content(),
        "exe3" => exe3_content(),
        "exe4" => exe4_content(),
        "exe45" => exe45_content(),
        "exe5" => exe5_content(),
        "exe6" => exe6_content(),
        other => panic!("no test content of {other}"),
    };
    let mut all = ALL.get_or_init(Default::default).lock().unwrap_or_else(|p| p.into_inner());
    all.entry(game.to_string()).or_insert_with(|| Arc::new(crate::ruleset::Rulesets::of(&content, game).unwrap_or_else(|e| panic!("{game}'s rulesets: {e}")))).clone()
}

/// A program on a NaviCust, for a test: which, in which of its colors (its
/// place in the definition's `colors`), its center, its quarter turns,
/// compressed or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacedProgram {
    pub program: saito_content_api::EntryHandle,
    pub color: u8,
    pub x: u8,
    pub y: u8,
    pub rotation: u8,
    pub compressed: bool,
}

/// NaviCust program `program`'s colors, in its variants' order (its data's
/// `colors`).
pub fn program_colors(content: &Content, program: saito_content_api::EntryHandle) -> Vec<&str> {
    use saito_content_api::{Data, Registry};
    match content.defs.definitions.get(Registry::Entry, &content.defs.entry(program).key).map(|d| d.spec.field("colors")) {
        Some(Data::List(colors)) => colors.iter().filter_map(|c| c.str()).collect(),
        _ => Vec::new(),
    }
}

/// NaviCust program `program`'s shape as placed (its data's `shape`, or
/// `compressed` where it has one), turned.
pub fn program_shape(content: &Content, program: saito_content_api::EntryHandle, compressed: bool, rotation: u8) -> Shape {
    use saito_content_api::Registry;
    let d = content.defs.definitions.get(Registry::Entry, &content.defs.entry(program).key).expect("the program's definition");
    let field = if compressed && !d.spec.field("compressed").is_nil() { "compressed" } else { "shape" };
    let shape = read_shape(d.spec.field(field)).expect("a program's shape");
    rotate(&shape, rotation)
}

// ---- A NaviCust program's shape, for tests of the games' NaviCusts ------------------------

/// The NaviCust's grid is this many cells a side, and so is a program's
/// shape, centered on its middle cell.
pub const SIZE: usize = 7;

/// A program's cells on a 7x7 grid, by row then column; its center is
/// (3, 3).
pub type Shape = [[bool; SIZE]; SIZE];

/// `shape` turned a quarter clockwise `rotation` times, as EXE6 turns a
/// program (`sub_813B7A0`'s four copies: as it is, `sub_813B7FC` a quarter
/// clockwise, `sub_813B818` a half, `sub_813B830` a quarter back).
pub fn rotate(shape: &Shape, rotation: u8) -> Shape {
    let n = SIZE - 1;
    let mut out = [[false; SIZE]; SIZE];
    for (y, row) in shape.iter().enumerate() {
        for (x, &cell) in row.iter().enumerate() {
            let (oy, ox) = match rotation & 3 {
                0 => (y, x),
                1 => (x, n - y),
                2 => (n - y, n - x),
                _ => (n - x, y),
            };
            out[oy][ox] = cell;
        }
    }
    out
}

/// The grid cells a program's shape covers placed with its center at
/// `(x, y)` (those inside the grid), as (column, row).
pub fn cells(shape: &Shape, x: u8, y: u8) -> impl Iterator<Item = (i32, i32)> + '_ {
    let c = (SIZE / 2) as i32;
    shape.iter().enumerate().flat_map(move |(j, row)| {
        row.iter().enumerate().filter(|&(_, &on)| on).map(move |(i, _)| (x as i32 - c + i as i32, y as i32 - c + j as i32))
    })
}

/// A shape from a program's data: seven rows of seven cells, `#` a cell it
/// covers and `.` one it doesn't.
pub fn read_shape(d: &saito_content_api::Data) -> Result<Shape, String> {
    use saito_content_api::Data;
    let Data::List(rows) = d else { return Err(format!("a shape is {SIZE} rows of {SIZE} cells (strings of `#` and `.`)")) };
    if rows.len() != SIZE {
        return Err(format!("a shape is {SIZE} rows, not {}", rows.len()));
    }
    let mut shape = [[false; SIZE]; SIZE];
    for (y, row) in rows.iter().enumerate() {
        let Some(row) = row.str() else { return Err(format!("row {} is not a string", y + 1)) };
        if row.len() != SIZE || !row.bytes().all(|b| b == b'#' || b == b'.') {
            return Err(format!("row {} is not {SIZE} cells of `#` and `.`: {row:?}", y + 1));
        }
        for (x, b) in row.bytes().enumerate() {
            shape[y][x] = b == b'#';
        }
    }
    if !shape.iter().flatten().any(|&c| c) {
        return Err("a shape covers no cell".into());
    }
    Ok(shape)
}


/// State `side`'s NaviCust (its rules' `navicust_expansions` and
/// `navicust_programs`): `parts` on the board of `expansions`.
pub fn set_navicust(content: &Content, side: &mut crate::Side, parts: &[PlacedProgram], expansions: u8) {
    use saito_battle::rules::Fact;
    use saito_content_api::{Registry, Value};
    let records: Vec<Fact> = parts
        .iter()
        .map(|p| {
            let color = program_colors(content, p.program)[p.color as usize];
            Fact::Record(vec![
                ("program", Fact::Value(Value::Def(Registry::Entry, p.program.0))),
                ("color", Fact::Name(color)),
                ("x", Fact::Value(Value::Int(p.x as i64))),
                ("y", Fact::Value(Value::Int(p.y as i64))),
                ("rotation", Fact::Value(Value::Int(p.rotation as i64))),
                ("compressed", Fact::Value(Value::Bool(p.compressed))),
            ])
        })
        .collect();
    side.set_fact(content, "navicust_programs", &records).unwrap();
    if side.facts.fact(content, "navicust_expansions").is_some() {
        side.set_fact(content, "navicust_expansions", &[Fact::Value(Value::Int(expansions as i64))]).unwrap();
    }
}

/// `side`'s NaviCust's expansions (its `navicust_expansions`); none: no
/// NaviCust.
pub fn navicust_expansions(content: &Content, side: &crate::Side) -> Option<u8> {
    match side.facts.fact(content, "navicust_expansions")?.value() {
        saito_content_api::FieldValue::OptionalU8(n) => n,
        _ => None,
    }
}

/// Patch cards of `game` from a list of their names, comma-separated, in
/// the order they apply (`canodumb,shadow`; a card's variant after its
/// name, `bass-cross-megaman/gregar`), as the rules' `patch_cards` take
/// them: a record of each card and its variant (none said: none).
pub fn patch_cards<'a>(content: &Content, game: &str, list: &'a str) -> Vec<saito_battle::rules::Fact<'a>> {
    use saito_battle::rules::Fact;
    use saito_content_api::{Registry, Value};
    list.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|named| {
            let (name, variant) = match named.split_once('/') {
                Some((n, v)) => (n, Some(v)),
                None => (named, None),
            };
            let card = crate::ids::entry(content, game, "patch_cards", name).unwrap_or_else(|| panic!("no patch card {name:?} in {game}"));
            let mut record = vec![("card", Fact::Value(Value::Def(Registry::Entry, card.0)))];
            if let Some(v) = variant {
                record.push((crate::ruleset::VARIANT, Fact::Name(v)));
            }
            Fact::Record(record)
        })
        .collect()
}

/// A side's SP navi deletion times, by their chips' names, in the list's
/// order: the setup field `sp_times`'s `{ chip, frames }` records, as the
/// generic facts read them (none where the rules take no such field).
pub fn sp_times(content: &Content, facts: &crate::Facts) -> Vec<(String, u16)> {
    use crate::facts::Stated;
    let Some(Stated::List(items)) = facts.get(content, "sp_times") else { return Vec::new() };
    items
        .iter()
        .filter_map(|item| {
            let Stated::Record(fields) = item else { return None };
            let chip = fields.iter().find_map(|(n, v)| match (n.as_str(), v) {
                ("chip", Stated::Def(saito_content_api::Registry::Chip, Some(h))) => Some(*h),
                _ => None,
            })?;
            let frames = fields.iter().find_map(|(n, v)| match (n.as_str(), v) {
                ("frames", Stated::Number(f)) => Some(*f as u16),
                _ => None,
            })?;
            Some((crate::ids::local(&content.defs.chip(saito_content_api::ChipHandle(chip)).key).to_string(), frames))
        })
        .collect()
}
