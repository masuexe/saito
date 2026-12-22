//! The custom screen's graphics: the chip selection window the original
//! draws on the HUD layer between turns, with its sprites.
//!
//! The window is a 15x20 tile map whose tiles come from blocks the battle
//! loads at fixed tile numbers of the HUD layer's character block (the
//! window frame from tile 1, ...) and from what the screen copies there as
//! it runs (the chip under the cursor: its art, name, code, element and
//! damage; the dealt chips' icons and codes; the picked chips' icons). The
//! frontend's custom screen (saito-render `custom`) composes those tile
//! numbers itself, so the blocks here keep the tile numbers they load at.

use crate::{MapEntry, Palette, Tiles, Versioned};

/// One run of a window map's patch list (`sub_8027CCC`): a `width` x
/// `height` block at column `x`, row `y` of the 15-column map takes
/// consecutive tile numbers, row by row (`by_column`: column by column), in
/// `palette`. The numbers run on from one patch to the next, from the
/// list's first tile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MapPatch {
    pub x: u8,
    pub y: u8,
    pub width: u8,
    pub height: u8,
    pub palette: u8,
    pub by_column: bool,
}

/// A 15x20 window map and the patches the screen lays over it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PatchList {
    pub first_tile: u16,
    pub patches: Vec<MapPatch>,
}

/// A picture in the chip window (7x6 = 42 tiles / 56x48 px in EXE4–6, or
/// 8x7 = 56 tiles / 64x56 px in EXE3, row by row) with its palette.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picture {
    pub tiles: Tiles,
    pub palette: Palette,
}

impl Picture {
    /// Tile grid dimensions `(columns, rows)` of this picture: `8x7` (56 tiles, `64x56` px)
    /// when `tiles.len() == CustomScreen::WIDE_PICTURE_TILES`, else `7x6` (42 tiles, `56x48` px).
    pub fn tile_dims(&self) -> (usize, usize) {
        if self.tiles.len() == CustomScreen::WIDE_PICTURE_TILES {
            (CustomScreen::WIDE_PICTURE_COLUMNS, CustomScreen::WIDE_PICTURE_TILES / CustomScreen::WIDE_PICTURE_COLUMNS)
        } else {
            (CustomScreen::PICTURE_COLUMNS, CustomScreen::PICTURE_TILES / CustomScreen::PICTURE_COLUMNS)
        }
    }

    /// Tile count of this picture's grid (56 for 8x7, 42 for 7x6).
    pub fn tile_count(&self) -> usize {
        let (cols, rows) = self.tile_dims();
        cols * rows
    }
}

/// A navi's emblem over the picked column (`sub_8029C08`), under its navi's
/// key: its 2x2 tiles and its palette, which is sprite palette 11 while
/// the navi's console has the screen up (the cursor and the Regular chip's
/// frame are drawn in it too: `sub_802812C`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Emblem {
    pub navi: String,
    pub tiles: Tiles,
    pub palette: Palette,
}

/// On-demand index into Battle Network Legacy Collection Vol. 2's `launcher/data/vol2.dat`
/// for official high-resolution (512×432 cropped) chip artwork and (108×108) element icons.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HdChipArtIndex {
    pub archive: std::path::PathBuf,
    /// Native PNG entries by local chip key, as (byte offset, byte length) in `archive`.
    /// Their bottom bars can also supply this game's element icons.
    pub entries: std::collections::BTreeMap<String, (u64, u32)>,
    /// Matching illustrations from other games in the same archive. Only the cropped
    /// picture is shared: the bottom bar can represent a different chip family.
    pub shared_pictures: std::collections::BTreeMap<String, (u64, u32)>,
    /// Full gallery pages used to derive individual illustrations. These
    /// have no chip icon bar and must never enter the native PNG lookup.
    pub gallery_pictures: std::collections::BTreeMap<String, (u64, u32)>,
    /// Chip family id (`ChipFamily.0`) -> `(byte offset, byte length)` of a representative
    /// 512×551 PNG entry in `archive` whose bottom bar holds that family's 108×108 HD element icon.
    pub elements: std::collections::BTreeMap<u8, (u64, u32)>,
}

/// Pre-extracted EXE6 Legacy Collection HD Cross-selection bars (288×64 RGBA8 each) for one
/// `(version, lang)` sheet (`exe6/data/ui/cross_*.pak` or `exe6f/data/ui/cross_*.pak`).
/// Indexed as `state * 5 + number` where `state` is `0` = selected (color), `1` = unselected (grey), `2` = marked/used (cyan).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HdCrossSheet {
    pub bars: std::sync::Arc<[Vec<u8>; 15]>,
}

/// EXE6 Legacy Collection HD Cross-selection bars indexed by `(version, lang)`, with the active
/// UI language updated by `Bundle::for_language`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HdCrossArt {
    pub sheets: std::collections::BTreeMap<(String, String), HdCrossSheet>,
    pub lang: String,
}

/// A chip's picture, under its chip's key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChipArt {
    pub key: String,
    pub picture: Picture,
    /// The game version whose ROM the chip's picture and icon are from,
    /// for a chip only its own version's ROM draws: a version's own chip
    /// (EXE6's and EXE5's version Giga chips, EXE5's Phoenix and DethPhnx),
    /// which the other version's ROM draws as its counterpart. A console of
    /// the other version shows another picture there.
    pub version: Option<String>,
}

/// The chip window's pictures for the slots that are neither chips nor
/// buttons (a button's is its own: `ButtonPictures::picture`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SlotPictures {
    /// OK with nothing picked yet, and with chips picked ("sending").
    pub ok: Picture,
    pub ok_picked: Picture,
    /// The slot kind battle mode 1 has (a Beast Out without the button's
    /// art).
    pub other: Picture,
}

/// What a game version's custom screen shows of its own: its buttons (its
/// Beast's) and its Crosses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VersionPictures {
    /// The buttons the version has its own look of, by name (EXE6's
    /// "beast_out": the version's Beast).
    pub buttons: Vec<(String, ButtonPictures)>,
    /// The form list window's names (9x2 each): the version's forms on the
    /// cursor's row, then on the others' (EXE6's Cross window's five
    /// Crosses, `dword_86E7DCC`).
    pub form_names: Tiles,
    /// Background palette 10 in the form list window: the form under the
    /// cursor's, then a used one's (EXE6's, `dword_86E944C`).
    pub form_name_palettes: Vec<Palette>,
    /// Optional per-version custom-screen frame palettes (when non-empty,
    /// overrides `CustomScreen::frame_palettes`, e.g. EXE3 Black's monochrome frame).
    pub frame_palettes: Vec<Palette>,
    /// Optional per-version slot icon & grayed-out palettes (e.g. EXE3 Black's silver border).
    pub icon_palette: Option<Palette>,
    pub gray_palette: Option<Palette>,
}

impl VersionPictures {
    /// The version's own look of the button named `name`.
    pub fn button(&self, name: &str) -> Option<&ButtonPictures> {
        self.buttons.iter().find(|(n, _)| n == name).map(|(_, b)| b)
    }
}

/// Where the screen's blocks go among the HUD layer's tile numbers, which
/// its window map and patch list count with: a game's own (EXE5's smaller
/// frame puts everything after it lower than EXE6's). A pack says its
/// game's; the default is no layout (zeros: an empty bundle's), never a
/// game's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CustomLayout {
    /// The picked-chip column's cells and the late turns' block.
    pub column_cells: u16,
    pub turn_limit: u16,
    /// The late turns' block's palette ("FINAL TURN": EXE6's and EXE5's 9,
    /// `sub_8029D34`'s map; EXE4's 14, 0x0801EE9C's).
    pub turn_limit_palette: u8,
    /// The chip window's name (8 cells of 2 tiles), picture (7x6), code
    /// (1x2), element icon (2x2) and damage (3 cells): the patch list's
    /// first runs.
    pub name: u16,
    pub art: u16,
    pub code: u16,
    pub element: u16,
    pub digits: u16,
    /// The slots (6 tiles each, as their kinds take them) and the special
    /// button after them (slot 11's: Beast Out's 4x2 in EXE6, the soul
    /// button's 3x2 in EXE5), then the picked column's icons.
    pub slots: u16,
    pub column_icons: u16,
    /// The enemy names' bar, and the form list window's names.
    pub name_bar: u16,
    pub form_names: u16,
    /// The color a hidden slot's tiles and a slot's blank code are filled
    /// with (EXE6's `byte_802A700`: 1).
    pub slot_blank: u8,
    /// The color the chip window's blank code and damage cells are filled
    /// with (EXE6's `sub_802869E` and EXE5's: 8; EXE4's 0x08020E5C: 7).
    pub detail_blank: u8,
    /// The palette the empty icon is drawn in where a slot or a cell of
    /// the picked column has no chip: an empty or picked slot's, an empty
    /// cell's (EXE4's 9: 0x0801FB00's and 0x0801FB6E's tables). None: the
    /// patch list's (EXE6's and EXE5's).
    pub empty_palette: Option<u8>,
    /// Replace a picked chip's code with the empty slot's plate.
    pub hide_picked_code: bool,
    /// Chip cursor relative to the icon's top left. Defaults to the GBA corners.
    pub slot_cursor: Option<CursorPlace>,
    /// Number of corner tiles to cycle through, normally two. The two
    /// sets of corner positions alternate independently of the tile count.
    pub cursor_frames: Option<u8>,
    /// The cursor over OK (a button's is its own: `ButtonPictures::cursor`).
    pub ok_cursor: CursorPlace,
    /// Where the Regular chip's frame is drawn, a 32x32 sprite around the
    /// first slot ((2, 100) in EXE1–3, EXE5, EXE6, and corrected from EXE4's
    /// off-by-one 0x0801EF28 `(1, 100)`).
    pub regular: (i16, i16),
    /// Where the screen lays the picked column's cells on the window's map
    /// (EXE6's `sub_8029CD4`): its two columns (the second's cells flipped)
    /// and its first row, a cell two rows, five of them.
    pub column_columns: [u8; 2],
    pub column_row: u8,
    /// First tile row of the hand slots on the window's map. Defaults to 13
    /// (GBA 15x20 custom screens); DS OSS 15x22 lays the hand from row 15.
    pub slot_row: Option<u8>,
    /// Where it lays the form list window's names (EXE6's `sub_802794A`):
    /// the first's column and row, each 9x2, one under another.
    pub form_names_at: [u8; 2],
    /// The chip window's name renders with the 8x16 `DialogueFont` at palette
    /// shift 0 (EXE2 `0x0800C5FC` US / `0x0800C4B4` JP: thin charcoal ink on
    /// the warm cream plate in BG9) rather than `Hud::font` at `NAME_SHIFT = 8`.
    pub name_uses_dialogue_font: bool,
}

/// Where the cursor's corners go over a slot (`sub_8028820`): the slot's
/// place (`jt_802886C`'s routines) and the four 8x8 corners of each of its
/// two frames, each (y, x, hflip, vflip) from the place less 3.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CursorPlace {
    pub x: i16,
    pub y: i16,
    pub corners: [[(i8, i8, bool, bool); 4]; 2],
}

/// Which of a button's tile sets a slot in a state shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonSets {
    /// One a state: selectable, unavailable, picked (EXE6's re-deal and
    /// scrap buttons).
    #[default]
    Each,
    /// The second for unavailable and picked alike (EXE6's Beast Out
    /// button, EXE5's soul button).
    Other,
    /// The second for unavailable alone (EXE5's Arm Change, 0x0802415A:
    /// picked, it looks on offer, the chip it holds drawn over it).
    Unavailable,
    /// The second while the selection is nonempty (OSS's ADD, 0x02067A78).
    WithPicks,
}

/// A button the screen draws by its name (a button of the rules,
/// docs/design/rules-in-luau.md §4.8: the name its content registers it
/// under). Its tiles among the slots': `width` x `height` a cell (a slot's
/// 2x3, its icon then its code; the special slot's own size), a set its
/// cells', set after set (selectable, unavailable, then the game's others;
/// `sets` says which a state shows). And its picture in the chip window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ButtonPictures {
    pub width: u8,
    pub height: u8,
    pub tiles: Tiles,
    pub sets: ButtonSets,
    /// The set its slot shows while the button isn't there (EXE6's Beast
    /// Out button's fourth); none: the window's fill.
    pub hidden: Option<u8>,
    /// The cursor over it (`sub_8028820`).
    pub cursor: CursorPlace,
    /// Its picture in the chip window, and that picture's palettes: its
    /// own first, then the others its game has for it (EXE5's soul
    /// button's second is a Chaos Unison's).
    pub picture: Picture,
    pub palettes: Vec<Palette>,
    /// Whether the chip window shows its uses left, a digit in the
    /// damage's last cell (EXE5's Shuffle, 0x080245F2; EXE6's
    /// `sub_80287A4` reads the count and draws nothing).
    pub uses_digit: bool,
    /// Where the icon of the chip it holds is drawn, a sprite over it
    /// (EXE5's Arm Change, 0x080254F4).
    pub held_at: Option<(i16, i16)>,
    /// The icons (2x2 each) the picked column shows for what the button
    /// gives, by its number (EXE5's souls by their number, 13 Chaos Unison's:
    /// 0x08024010's table), and the palette of the sprite the icon flies as
    /// (EXE5's state 9).
    pub icons: Tiles,
    pub icon_palette: Palette,
    /// The flying icon's palette on a console of another game version,
    /// where it differs, by version (EXE5: Team Colonel's has another
    /// outline color, its ROM's 0x0874BDBC).
    pub icon_palettes: Vec<(String, Palette)>,
    /// Where the button is drawn when no patch of the window's places it:
    /// its cells on the window's map at a column and row, from its own
    /// tile numbers, in a palette of the window's (EXE4's UNITE button,
    /// 0x0801FF14: 3x2 at column 11, row 17, from tile 0x52, in palette 9).
    /// None: the patch list's place in the slots' run, its tiles among the
    /// slots'.
    pub place: Option<ButtonPlace>,
}

/// A button's own place on the window (`ButtonPictures::place`): the
/// column and row of its first cell, the tile number its tiles load at,
/// and the window's palette its cells are in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ButtonPlace {
    pub x: u8,
    pub y: u8,
    pub first_tile: u16,
    pub palette: u8,
}

/// The chip window's element icon drawn as a sprite (EXE4's, 0x0801EECC: a
/// 16x16 sprite at the window's column 3, row 10, in a palette of its
/// own), rather than as tiles of the window's map (EXE6's and EXE5's, in
/// the window's palette 11 with each element's colors).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ElementSprite {
    /// Its place from the window's left edge (which slides with it) and
    /// the screen's top.
    pub x: i16,
    pub y: i16,
    pub palette: Palette,
}

/// An emblem the screen draws on the window's map (EXE4's, 0x08020028:
/// the orb over the picked column, 2x3 cells at column 12, row 0), by
/// frames: its tiles from `first_tile`, its frames' map entries (`width`
/// x `height` each, row by row), and the steps its turn goes through after
/// a pick (`Screen::look`'s step: a frame, or a step that holds the last;
/// the first frame at rest).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowEmblem {
    pub x: u8,
    pub y: u8,
    pub width: u8,
    pub height: u8,
    pub first_tile: u16,
    pub tiles: Tiles,
    pub frames: Vec<Vec<MapEntry>>,
    pub steps: Vec<Option<u8>>,
}

impl WindowEmblem {
    /// The frame shown at a turn's step (from 1; 0: at rest): the step's
    /// own, or the last a step before it showed.
    pub fn frame(&self, step: usize) -> usize {
        if step == 0 {
            return 0;
        }
        self.steps.iter().take(step).rev().find_map(|f| *f).map_or(0, |f| f as usize)
    }
}

/// A label the window's tiles draw ([`CustomScreen::labels`]): its name
/// (the content's strings say its words, `window.NAME`), the tiles that
/// draw it (`first..=last`, as the window's maps number them), the rows of
/// those tiles its letters are on (`top..=bottom`, of the eight), and the
/// colors of its letters there: every other pixel is the window's own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowLabel {
    pub name: String,
    pub first: u16,
    pub last: u16,
    pub top: u8,
    pub bottom: u8,
    pub letters: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomScreen {
    /// Where the blocks below go among the layer's tile numbers.
    pub layout: CustomLayout,
    /// The window's labels: words drawn into its tiles (BATTLE CHIP on the
    /// frame, CHIP SELECT over the slots), which the enhanced graphics draw
    /// in a font in their place.
    pub labels: Vec<WindowLabel>,
    /// The buttons, by name (a version's own look of one is its
    /// `VersionPictures`').
    pub buttons: Vec<(String, ButtonPictures)>,
    // ---- The HUD layer's tiles, by the tile number they load at.
    /// The window frame, from tile 1.
    pub window_tiles: Tiles,
    /// The picked column's left edges (empty, filled, 1x2 each), optionally
    /// followed by distinct right edges. Otherwise mirror the left ones.
    pub column_cells: Tiles,
    /// The late turns' block (7x2), from tile 0x8D.
    pub turn_limit: Tiles,
    /// OSS NetBattle remaining-turns strip (`B6XJ OV210 0x022B2174`: 8 base
    /// strip tiles + 10 digit tiles `0..9`, drawn at BG3 `(1, 2)` under the HP box).
    pub remaining_turns: Tiles,
    /// The bar behind the enemy names (its slanted end, then the bar; 1x2
    /// each), from tile 0x1D6.
    pub name_bar: Tiles,
    /// The window's map (15x20): without and with the Cross tab.
    pub window_maps: Vec<Vec<MapEntry>>,
    pub window_patches: PatchList,
    /// The form list window's maps: its opening steps, then the window
    /// with one to five forms (EXE6's Cross window); and its patches.
    pub form_list_maps: Vec<Vec<MapEntry>>,
    pub form_list_patches: PatchList,
    // ---- Background palettes.
    /// The window's palette (9) by the chip under the cursor: standard,
    /// mega, giga, dark.
    pub frame_palettes: Vec<Palette>,
    /// The slot icons' palette (11), grayed out (12), and palette 14.
    pub icon_palette: Palette,
    pub gray_palette: Palette,
    pub other_palette: Palette,
    // ---- The chip window.
    pub chip_art: Vec<ChipArt>,
    /// Optional on-demand index into Legacy Collection Vol. 2's `vol2.dat` for official HD chip art.
    pub hd_chip_art: Option<HdChipArtIndex>,
    /// Optional EXE6 Legacy Collection HD Cross-selection bars (`cross_*.pak`).
    pub hd_cross_art: Option<HdCrossArt>,
    pub pictures: SlotPictures,
    /// Chip codes as 8x16 glyphs (A..Z, '*', then one no chip has).
    pub codes: Tiles,
    /// Element icons (2x2) and the six colors each puts in palette 11
    /// from color 10: each icon's symbol alone, clear elsewhere, where the
    /// icons share a frame (`element_frame`); an icon whose own pixels of
    /// the frame aren't the frame's keeps them, so the frame with the icon
    /// over it is the game's icon.
    pub elements: Tiles,
    pub element_colors: Vec<[u16; 6]>,
    /// The frame the icons share (2x2, its ground in it), in their
    /// palettes; none: each icon is whole.
    pub element_frame: Tiles,
    /// Damage digits as 8x16 glyphs: 0-9, then '?'.
    pub digits: Tiles,
    // ---- The slots.
    /// A slot's code under its icon (2x1 tiles each), by code; the last is
    /// the empty slot's.
    pub slot_codes: Tiles,
    /// The icon of an empty or picked slot (2x2).
    pub empty_icon: Tiles,
    /// The picked column's empty cell, when different from the hand's.
    pub empty_column_icon: Option<Tiles>,
    /// The pictures by game version.
    pub versioned: Versioned<VersionPictures>,
    // ---- Sprites.
    /// The cursor's corner (8x8 per frame).
    pub cursor: Tiles,
    /// The form list window's cursor: its corner and its edge, in two frames
    /// (8x8 each; `dword_86E57FC`, sprite tile 0x392), and its palette
    /// (sprite palette 14, the battle's).
    pub form_list_cursor: Tiles,
    pub form_list_cursor_palette: Palette,
    /// The navis' emblems, by navi key.
    pub emblems: Vec<Emblem>,
    /// The Regular chip's frame (two frames of 4x4).
    pub regular: Tiles,
    /// The Program Advance animation's names' first four colors
    /// (background palette 10), three sets it steps through
    /// (`byte_802BA48`).
    pub advance_name_colors: Vec<[u16; 4]>,
    /// The other languages' pictures with words (`crate::lettering`).
    pub languages: Vec<(String, crate::CustomLettering)>,
    /// How its pictures' letters and digits look (`crate::letters`), the
    /// lettered pictures' in the language the pictures above are in.
    pub letters: crate::letters::CustomLetters,
    /// The chip window's element icon as a sprite (EXE4's); none: as the
    /// window's tiles (`layout.element`).
    pub element_sprite: Option<ElementSprite>,
    /// The palette of the cursor and the Regular chip's frame where it is
    /// their own (EXE4's sprite palette 13, 0x0870C360); none: the navi's
    /// emblem's (EXE6's and EXE5's sprite palette 11).
    pub cursor_palette: Option<Palette>,
    /// The emblem the screen draws on its window by frames (EXE4's), in
    /// place of a navi's emblem sprite (`emblems`).
    pub window_emblem: Option<WindowEmblem>,
    /// Its frames as shapes (`crate::shapes`).
    pub shapes: crate::shapes::CustomShapes,
}

impl CustomScreen {
    /// Element icon `family`'s tiles as the game draws them: the frame
    /// with the icon over it (`elements`, `element_frame`).
    pub fn element_icon(&self, family: usize) -> Option<Tiles> {
        let icon = self.elements.pixels.get(4 * family * Tiles::TILE..4 * (family + 1) * Tiles::TILE)?;
        let pixels = match self.element_frame.pixels.get(..4 * Tiles::TILE) {
            Some(frame) => icon.iter().zip(frame).map(|(&p, &f)| if p != 0 { p } else { f }).collect(),
            None => icon.to_vec(),
        };
        Some(Tiles { pixels })
    }

    /// Which of an element icon's pixels (as its tiles hold them) are inside
    /// the frame's ring: its ground there, not joined to the frame's edge
    /// by ground (where the enhanced graphics show a symbol, over the
    /// frame's drawing); none without a frame.
    pub fn element_inside(&self) -> Option<Vec<bool>> {
        let (ground, outside) = self.element_outside()?;
        Some(self.element_frame.pixels.iter().zip(&outside).map(|(&p, &o)| p == ground && !o).collect())
    }

    /// The element frame's ground (its most common index), and which of its
    /// pixels are that ground outside its ring (joined to its edge by ground:
    /// the square round the ring, which the frame's drawing doesn't fill).
    pub fn element_outside(&self) -> Option<(u8, Vec<bool>)> {
        let frame = self.element_frame.pixels.get(..4 * Tiles::TILE)?;
        // (A pixel's place in the tiles, by x and y.)
        let at = |x: usize, y: usize| (2 * (y / 8) + x / 8) * Tiles::TILE + 8 * (y % 8) + x % 8;
        let mut n = [0usize; 16];
        for &p in frame {
            n[p as usize & 15] += 1;
        }
        let ground = (0..16u8).max_by_key(|&k| (n[k as usize], std::cmp::Reverse(k)))?;
        let mut outside = vec![false; 4 * Tiles::TILE];
        let mut stack: Vec<(usize, usize)> = (0..16).flat_map(|k| [(k, 0), (k, 15), (0, k), (15, k)]).collect();
        while let Some((x, y)) = stack.pop() {
            let i = at(x, y);
            if outside[i] || frame[i] != ground {
                continue;
            }
            outside[i] = true;
            stack.extend([(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)].into_iter().filter(|&(x, y)| x < 16 && y < 16));
        }
        Some((ground, outside))
    }

    /// The window frame's first tile number (`window_tiles`).
    pub const WINDOW_TILE: u16 = 0x01;
    /// A form list name's tiles (9x2, `VersionPictures::form_names`).
    pub const FORM_NAME_COLUMNS: usize = 9;
    pub const FORM_NAME_TILES: usize = 18;
    /// The form list window's maps (`form_list_maps`) that open it, before
    /// those with its forms' names (EXE6's Cross window's three steps).
    pub const FORM_LIST_OPENING_MAPS: usize = 3;
    /// The form list names' looks: a version's forms on the cursor's row
    /// (from the first), then on the others' (from this).
    pub const FORM_NAMES_UNDER_CURSOR: usize = 5;
    /// A chip window picture's tiles (7x6 in EXE4–6; 8x7 = 56 tiles in EXE3, row by row).
    pub const PICTURE_COLUMNS: usize = 7;
    pub const PICTURE_TILES: usize = 42;
    pub const WIDE_PICTURE_COLUMNS: usize = 8;
    pub const WIDE_PICTURE_TILES: usize = 56;

    /// Tile count of the chip window's picture block (56 for 8x7, 42 for 7x6),
    /// inferred from the screen's OK picture or chip art.
    pub fn picture_tiles(&self) -> usize {
        if self.pictures.ok.tiles.len() == Self::WIDE_PICTURE_TILES
            || self.pictures.ok_picked.tiles.len() == Self::WIDE_PICTURE_TILES
            || self.chip_art.iter().any(|a| a.picture.tiles.len() == Self::WIDE_PICTURE_TILES)
        {
            Self::WIDE_PICTURE_TILES
        } else {
            Self::PICTURE_TILES
        }
    }

    /// Tile columns of the chip window's picture block (8 for 8x7, 7 for 7x6).
    pub fn picture_columns(&self) -> usize {
        if self.picture_tiles() == Self::WIDE_PICTURE_TILES {
            Self::WIDE_PICTURE_COLUMNS
        } else {
            Self::PICTURE_COLUMNS
        }
    }

    /// A chip's picture by its key.
    pub fn chip_art(&self, key: &str) -> Option<&ChipArt> {
        self.chip_art.iter().find(|a| a.key == key).filter(|a| !a.picture.tiles.is_empty())
    }

    /// Whether the bundle has no custom screen graphics (a game's graphics always
    /// have them; a bundle made in a test may not).
    pub fn is_empty(&self) -> bool {
        self.window_tiles.is_empty()
    }

    /// Number of tile rows in this custom screen's window map (20 for GBA 15x20
    /// screens, 22 for DS OSS 15x22).
    pub fn rows(&self) -> usize {
        self.window_maps.first().map_or(20, |m| (m.len() / 15).max(20))
    }

    /// The button named `name` (`buttons`).
    pub fn button(&self, name: &str) -> Option<&ButtonPictures> {
        self.buttons.iter().find(|(n, _)| n == name).map(|(_, b)| b)
    }

    /// The emblem of the navi with key `navi`.
    pub fn emblem(&self, navi: &str) -> Option<&Emblem> {
        self.emblems.iter().find(|e| e.navi == navi)
    }
}
