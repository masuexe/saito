//! The pictures the builds' screens show of a game's definitions, from its graphics as a frame draws them
//! (`saito_render::pictures`): a chip's icon and its picture in the chip window, a chip family's element
//! icon, a form's face (a Cross's, a soul's), a navi's, and the face a round starts a navi with. Each is made
//! the first time it is asked for, and kept.

use crate::games::Ready;
use saito_battle::content::{ChipClass, ChipFamily};
use saito_content_api::{AssetKind, ChipHandle, FormHandle, NaviHandle, SpriteId};
use saito_match::build::{BattlePreview, Face};
use saito_match::capabilities;
use saito_render::graphics::GameGraphics;
use saito_render::pictures::{self, IdleLayer, Image};
use slint::{ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// A battle preview with an optional independently animated weapon.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct IdlePose {
    pub sprite: SpriteId,
    pub blade: Option<SpriteId>,
    pub anim: u8,
    pub palette: u8,
    pub flip: bool,
    pub ground_shadow: bool,
    pub min_height: usize,
}

/// A game's pictures, made as they are asked for.
pub struct Pictures {
    ready: Rc<Ready>,
    graphics: GameGraphics,
    icons: RefCell<HashMap<ChipHandle, slint::Image>>,
    art: RefCell<HashMap<ChipHandle, slint::Image>>,
    hd_art: Cell<bool>,
    elements: RefCell<HashMap<ChipFamily, slint::Image>>,
    hd_elements: Cell<bool>,
    faces: RefCell<HashMap<FormHandle, slint::Image>>,
    navis: RefCell<HashMap<NaviHandle, slint::Image>>,
    portraits: RefCell<HashMap<NaviHandle, slint::Image>>,
    portrait_idle: RefCell<HashMap<NaviHandle, ModelRc<slint::Image>>>,
    sharp_emblems: Cell<bool>,
    shown: RefCell<HashMap<Face, slint::Image>>,
    preview_height: Cell<Option<usize>>,
    idle: RefCell<HashMap<IdlePose, ModelRc<slint::Image>>>,
    battle_idle: RefCell<HashMap<(BattlePreview, bool), ModelRc<slint::Image>>>,
    exe45_idle: RefCell<HashMap<NaviHandle, ModelRc<slint::Image>>>,
}

/// An RGBA picture as the window shows one (none: an empty image).
fn image(p: Option<Image>) -> slint::Image {
    let Some(p) = p else { return slint::Image::default() };
    let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&p.rgba, p.width, p.height);
    slint::Image::from_rgba8(buffer)
}

/// Battle-panel anchor box for EXE4.5 idle previews: fixes battle panel center
/// `(0, 0)` at a shared ground plane (`y ∈ [-74, +10]` -> 84 px height for 19
/// regular navis) while keeping horizontal center `x = 0` aligned inside the
/// desktop `108×110` slot without shrinking scale.
#[derive(Clone, Copy)]
struct PanelAnchor {
    top: i32,
    bottom: i32,
    slot_w: usize,
    slot_h: usize,
}

const EXE45_PANEL_ANCHOR: PanelAnchor = PanelAnchor { top: -74, bottom: 10, slot_w: 108, slot_h: 110 };

/// Additional battle idle layers worn by EXE4.5 operators (`content/exe45/navis/init.luau`
/// and `content/exe45/objects/idle_layers/init.luau`): `(sprite_key, dy, behind_body)`.
fn exe45_idle_overlays(navi_key: &str) -> &'static [(&'static str, i32, bool)] {
    match navi_key {
        "fireman" => &[("fireman-flame", 0, false)],
        "knightman" => &[("knightman-ball", 0, false)],
        "bass" => &[("bass-cape", 0, false)],
        "numberman" => &[("numberman-face", 0, false)],
        "aquaman" => &[("aquaman-spout", 0, false)],
        "windman" => &[("windman-swirl", 0, false), ("windman-rotors", 0, false)],
        "metalman" => &[("metalman-fist", -1, true)],
        _ => &[],
    }
}

/// Cap precomputed multi-layer idle cycles so custom `sprites.toml` timings
/// with large coprime periods cannot explode frame memory (10 s at 60 Hz).
const MAX_IDLE_TICKS: usize = 600;

fn gcd(mut a: usize, mut b: usize) -> usize {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

fn bounded_cycle(durations: impl IntoIterator<Item = usize>) -> usize {
    let mut max_d = 1usize;
    let mut cycle: Option<usize> = Some(1);
    for d in durations {
        let d = d.max(1);
        max_d = max_d.max(d);
        cycle = cycle.and_then(|c| {
            let next = (c / gcd(c, d)).checked_mul(d)?;
            (next <= MAX_IDLE_TICKS).then_some(next)
        });
    }
    cycle.unwrap_or_else(|| max_d.min(MAX_IDLE_TICKS))
}

/// Use one canvas for the entire cycle, including overlay layers drawn in
/// back-to-front order. Cropping each frame separately would make the sprite
/// jump or change scale. When `anchor` is set, frames align to the battle
/// panel origin `(0, 0)` instead of cropping tightly to the lowest pixel.
fn compose_idle(stacks: &[&[IdleLayer]], flip: bool, min_height: usize, anchor: Option<PanelAnchor>) -> Vec<slint::Image> {
    let mut non_empty = stacks.iter().copied().filter(|s| !s.is_empty());
    let Some(first) = non_empty.next() else {
        return vec![slint::Image::default()];
    };
    let all_layers: Vec<&[IdleLayer]> = std::iter::once(first).chain(non_empty).collect();
    let bounds = all_layers
        .iter()
        .flat_map(|s| s.iter())
        .filter(|p| p.image.width > 0 && p.image.height > 0);
    let Some(min_x) = bounds.clone().map(|p| p.x).min() else {
        return vec![slint::Image::default()];
    };
    let min_y = bounds.clone().map(|p| p.y).min().unwrap();
    let max_x = bounds.clone().map(|p| p.x + p.image.width as i32).max().unwrap();
    let max_y = bounds.map(|p| p.y + p.image.height as i32).max().unwrap();
    let (left, top, width, height) = match anchor {
        Some(a) => {
            let top = a.top.min(min_y);
            let bottom = a.bottom.max(max_y);
            let height = (bottom - top) as usize;
            let max_w = ((height * a.slot_w) / a.slot_h) as i32;
            let need_half = (-min_x).max(max_x);
            let (left, right) = if 2 * need_half <= max_w {
                (-need_half, need_half)
            } else {
                let w_box = max_w.max(max_x - min_x);
                let left = (-(w_box / 2)).clamp(max_x - w_box, min_x);
                (left, left + w_box)
            };
            (left, top, (right - left) as usize, height)
        }
        None => {
            let width = (max_x - min_x) as usize;
            let height = min_height.max((max_y - min_y) as usize);
            (min_x, max_y - height as i32, width, height)
        }
    };
    // A single-pose layer holds still across the entire cycle of any animated layers.
    let duration = |parts: &[IdleLayer]| if parts.len() <= 1 { 1 } else { parts.iter().map(|p| p.ticks).sum::<usize>().max(1) };
    let ticks = bounded_cycle(all_layers.iter().map(|s| duration(s)));
    let mut frames = Vec::with_capacity(ticks);
    while frames.len() < ticks {
        let mut hold = ticks - frames.len();
        let mut rgba = vec![0; width * height * 4];
        for &parts in &all_layers {
            let mut at = frames.len() % duration(parts);
            for part in parts {
                if parts.len() > 1 {
                    if at >= part.ticks {
                        at -= part.ticks;
                        continue;
                    }
                    hold = hold.min(part.ticks - at);
                }
                if part.image.width == 0 || part.image.height == 0 {
                    break;
                }
                let w = part.image.width as usize;
                let x = (part.x - left) as usize;
                let y = (part.y - top) as usize;
                for (i, pixel) in part.image.rgba.chunks_exact(4).enumerate() {
                    if pixel[3] != 0 {
                        let col = x + i % w;
                        let col = if flip { width - 1 - col } else { col };
                        let dst = ((y + i / w) * width + col) * 4;
                        rgba[dst..dst + 4].copy_from_slice(pixel);
                    }
                }
                break;
            }
        }
        // Repeated handles share the same pixels for the ROM frame's duration.
        let picture = image(Some(Image { width: width as u32, height: height as u32, rgba }));
        frames.extend(std::iter::repeat_n(picture, hold));
    }
    frames
}

/// Close the open right edge of 32×16 emotion-window mugshots when displayed
/// standalone in UI (in-battle the 16×16 counter box abuts column 31, so ROM
/// mugshots leave the right border open). When transparent left margin exists
/// (`left >= 1`), shifts the tile 1 px left so no portrait pixels are lost and
/// mirrors column `left` onto column 31.
fn close_mugshot_right_border(face: &mut Image) {
    if (face.width, face.height) != (32, 16) {
        return;
    }
    let (pixels, _) = face.rgba.as_chunks_mut::<4>();
    let col_opaque = |x: usize| (0..16).any(|y| pixels[y * 32 + x][3] != 0);
    let Some(left) = (0..32).find(|&x| col_opaque(x)) else { return };
    let Some(right) = (0..32).rfind(|&x| col_opaque(x)) else { return };
    if right != 31 {
        return;
    }
    let border = pixels[2 * 32 + left];
    if border[3] == 0 {
        return;
    }
    // Confirm `left` is a solid vertical frame border across the interior rows.
    if !(2..14).all(|y| pixels[y * 32 + left] == border) {
        return;
    }
    // Skip if the right edge already has a matching vertical frame border.
    if (2..14).all(|y| pixels[y * 32 + 31] == border) {
        return;
    }
    for row in pixels.chunks_exact_mut(32) {
        let edge = row[left];
        if left >= 1 {
            row.copy_within(left..32, left - 1);
        }
        row[31] = edge;
    }
}

/// Match EXE5's normal mugshot even when only EXE6 is installed. The two
/// 32×16 tiles differ in the crop inside the frame and one highlight color.
fn match_exe5_face(face: &mut Image) {
    let (pixels, _) = face.rgba.as_chunks_mut::<4>();
    for (y, row) in pixels.chunks_exact_mut(32).enumerate().skip(1).take(14) {
        row.copy_within(3..31, 4);
        // EXE6 crops off the first column of the earpiece. Restore its edge.
        row[3] = match y {
            2 => [24, 90, 189, 255],
            3 | 4 | 9 => [255, 198, 16, 255],
            5 => [222, 41, 8, 255],
            10 => [198, 107, 57, 255],
            11 => [16, 16, 24, 255],
            13 => [24, 49, 107, 255],
            _ => row[3],
        };
        for pixel in &mut row[3..] {
            if *pixel == [255, 255, 231, 255] {
                *pixel = [255, 239, 198, 255];
            }
        }
    }
}

/// What `make` makes of `key`, made once.
fn kept<K: std::hash::Hash + Eq>(map: &RefCell<HashMap<K, slint::Image>>, key: K, make: impl FnOnce() -> Option<Image>) -> slint::Image {
    if let Some(i) = map.borrow().get(&key) {
        return i.clone();
    }
    let i = image(make());
    map.borrow_mut().insert(key, i.clone());
    i
}

// (The form's own face is the tabs' to come: the NaviCust's and the cards' lists show none yet.)
#[allow(dead_code)]
impl Pictures {
    pub fn new(ready: Rc<Ready>) -> Pictures {
        let graphics = ready.loaded.graphics.game_graphics();
        Pictures {
            ready,
            graphics,
            icons: Default::default(),
            art: Default::default(),
            hd_art: Cell::new(false),
            elements: Default::default(),
            hd_elements: Cell::new(false),
            faces: Default::default(),
            navis: Default::default(),
            portraits: Default::default(),
            portrait_idle: Default::default(),
            sharp_emblems: Cell::new(false),
            shown: Default::default(),
            preview_height: Cell::new(None),
            idle: Default::default(),
            battle_idle: Default::default(),
            exe45_idle: Default::default(),
        }
    }

    /// Multi-layer battle idle animation for a build's starting battle pose
    /// (body + any visible attached overlays). When `anchored` is true, frames
    /// share the [`EXE45_PANEL_ANCHOR`] ground plane (`108×110` desktop slot)
    /// so multi-navi rosters stay bottom-aligned; otherwise frames use a
    /// compact `min_height = 50` canvas matching EXE1–3/OSS and handheld headers.
    pub fn battle_idle(&self, preview: &BattlePreview, anchored: bool) -> ModelRc<slint::Image> {
        let key = (preview.clone(), anchored);
        if let Some(frames) = self.battle_idle.borrow().get(&key) {
            return frames.clone();
        }
        let content = self.ready.content();
        let graphics = self.graphics.view();
        let mut behind: Vec<Vec<IdleLayer>> = Vec::new();
        let mut front: Vec<Vec<IdleLayer>> = Vec::new();
        for ov in &preview.overlays {
            let Some(mut layers) = pictures::idle_layers(&graphics, content, ov.sprite, ov.anim, ov.palette, false) else {
                continue;
            };
            if ov.dx != 0 || ov.dy != 0 {
                for layer in &mut layers {
                    layer.x += ov.dx;
                    layer.y += ov.dy;
                }
            }
            if ov.behind {
                behind.push(layers);
            } else {
                front.push(layers);
            }
        }
        let has_behind = !behind.is_empty();
        let body = preview.body;
        let shadow = if has_behind {
            pictures::shadow_layers(&graphics, content, body.sprite, body.anim, body.palette).unwrap_or_default()
        } else {
            Vec::new()
        };
        let frames = match pictures::idle_layers(&graphics, content, body.sprite, body.anim, body.palette, has_behind) {
            Some(body_layers) => {
                let mut stacks: Vec<&[IdleLayer]> = Vec::with_capacity(usize::from(!shadow.is_empty()) + behind.len() + 1 + front.len());
                if !shadow.is_empty() {
                    stacks.push(&shadow);
                }
                stacks.extend(behind.iter().map(Vec::as_slice));
                stacks.push(&body_layers);
                stacks.extend(front.iter().map(Vec::as_slice));
                let (min_height, anchor) = if anchored {
                    (0, Some(EXE45_PANEL_ANCHOR))
                } else {
                    (self.sprite_preview_height().unwrap_or(50).max(50), None)
                };
                compose_idle(&stacks, false, min_height, anchor)
            }
            None => vec![slint::Image::default()],
        };
        let frames = ModelRc::new(VecModel::from(frames));
        self.battle_idle.borrow_mut().insert(key, frames.clone());
        frames
    }

    /// The editor animates only the selected navi's battle preview. Other
    /// portraits and the overview continue to use their ordinary still image.
    pub fn navi_idle(&self, face: &Face) -> ModelRc<slint::Image> {
        if self.ready.content().game() == "exe45"
            && let &Face::Navi(navi) = face
        {
            return self.exe45_navi_idle(navi);
        }
        let &Face::Sprite(sprite, anim, palette) = face else {
            return ModelRc::new(VecModel::from(vec![self.shown(face)]));
        };
        self.idle(IdlePose {
            sprite, anim, palette, blade: None, flip: false, ground_shadow: false,
            min_height: self.sprite_preview_height().unwrap_or(0),
        })
    }

    /// Full multi-layer battle idle animation for an EXE4.5 operator, including
    /// its ground shadow and anchored to [`EXE45_PANEL_ANCHOR`] so feet,
    /// hovering height, and horizontal centers match battle panel positions.
    fn exe45_navi_idle(&self, navi: NaviHandle) -> ModelRc<slint::Image> {
        if let Some(frames) = self.exe45_idle.borrow().get(&navi) {
            return frames.clone();
        }
        let content = self.ready.content();
        let graphics = self.graphics.view();
        let body_sprite = content.navi(navi).sprite;
        let key = &content.defs.navi(navi).key;
        let mut behind: Vec<Vec<IdleLayer>> = Vec::new();
        let mut front: Vec<Vec<IdleLayer>> = Vec::new();
        for &(sprite_key, dy, is_behind) in exe45_idle_overlays(key) {
            let Some(id) = content.assets.handle(AssetKind::Sprite, sprite_key).map(SpriteId) else {
                continue;
            };
            let Some(mut layers) = pictures::idle_layers(&graphics, content, id, 0, 0, false) else {
                continue;
            };
            if dy != 0 {
                for layer in &mut layers {
                    layer.y += dy;
                }
            }
            if is_behind {
                behind.push(layers);
            } else {
                front.push(layers);
            }
        }
        let has_behind = !behind.is_empty();
        let shadow = if has_behind {
            pictures::shadow_layers(&graphics, content, body_sprite, 0, 0).unwrap_or_default()
        } else {
            Vec::new()
        };
        let frames = match pictures::idle_layers(&graphics, content, body_sprite, 0, 0, has_behind) {
            Some(body) => {
                let mut stacks: Vec<&[IdleLayer]> = Vec::with_capacity(usize::from(!shadow.is_empty()) + behind.len() + 1 + front.len());
                if !shadow.is_empty() {
                    stacks.push(&shadow);
                }
                stacks.extend(behind.iter().map(Vec::as_slice));
                stacks.push(&body);
                stacks.extend(front.iter().map(Vec::as_slice));
                compose_idle(&stacks, false, 0, Some(EXE45_PANEL_ANCHOR))
            }
            None => vec![self.navi(navi)],
        };
        let frames = ModelRc::new(VecModel::from(frames));
        self.exe45_idle.borrow_mut().insert(navi, frames.clone());
        frames
    }

    pub fn idle(&self, pose: IdlePose) -> ModelRc<slint::Image> {
        if let Some(frames) = self.idle.borrow().get(&pose) {
            return frames.clone();
        }
        let graphics = self.graphics.view();
        let layers = |sprite, shadow| pictures::idle_layers(&graphics, self.ready.content(), sprite, pose.anim, pose.palette, shadow);
        let frames = match layers(pose.sprite, pose.ground_shadow) {
            Some(body) => {
                let blade = pose.blade.and_then(|s| layers(s, false)).unwrap_or_default();
                compose_idle(&[&body, &blade], pose.flip, pose.min_height, None)
            }
            None => vec![slint::Image::default()],
        };
        let frames = ModelRc::new(VecModel::from(frames));
        self.idle.borrow_mut().insert(pose, frames.clone());
        frames
    }

    /// Keep all forms on a common baseline. EXE1–3 and OSS share a canvas
    /// tall enough for Star MegaMan, so fractional display scales round the
    /// same way when switching games.
    fn sprite_preview_height(&self) -> Option<usize> {
        if let Some(h) = self.preview_height.get() {
            return (h > 0).then_some(h);
        }
        let content = self.ready.content();
        let graphics = self.graphics.view();
        let mut max_h = capabilities::for_game(content.game()).min_sprite_preview_height;
        for f in &content.defs.forms {
            let f = &f.record;
            if let Some(img) = pictures::sprite_frame_with_shadow_anchored(&graphics, content, f.sprite, f.idle_anim, f.palette, None) {
                max_h = max_h.max(img.height as usize);
            }
        }
        self.preview_height.set(Some(max_h));
        (max_h > 0).then_some(max_h)
    }

    /// A chip's 16x16 icon.
    pub fn icon(&self, chip: ChipHandle) -> slint::Image {
        kept(&self.icons, chip, || pictures::chip_icon(&self.graphics.view(), self.ready.content(), chip))
    }

    /// A chip's picture (Legacy Collection HD when `hd` is true and available, else the 56x48 ROM art). A Program
    /// Advance has none (what its game's graphics hold in the place of one is no picture of it): an empty image.
    pub fn art(&self, chip: ChipHandle, hd: bool) -> slint::Image {
        if self.ready.content().chip(chip).class == ChipClass::ProgramAdvance {
            return slint::Image::default();
        }
        if self.hd_art.get() != hd {
            self.art.borrow_mut().clear();
            self.hd_art.set(hd);
        }
        kept(&self.art, chip, || pictures::chip_art_with_hd(&self.graphics.view(), self.ready.content(), chip, hd))
    }

    /// A chip's element icon: its family's, as the game's chip window shows it. A Program Advance has no element: an
    /// empty image.
    pub fn chip_element(&self, chip: ChipHandle, hd: bool) -> slint::Image {
        let record = self.ready.content().chip(chip);
        if record.class == ChipClass::ProgramAdvance {
            return slint::Image::default();
        }
        self.element(self.ready.content().chip_icon_family(chip), hd)
    }

    /// A chip family's element icon: Legacy Collection HD (108×108) when `hd` is true and available,
    /// else its frame smooth at any size drawn from the game's drawing (`pictures::element_icon_svg`),
    /// falling back to the 16×16 pixel picture.
    pub fn element(&self, family: ChipFamily, hd: bool) -> slint::Image {
        if self.hd_elements.get() != hd {
            self.elements.borrow_mut().clear();
            self.hd_elements.set(hd);
        }
        if let Some(i) = self.elements.borrow().get(&family) {
            return i.clone();
        }
        let graphics = self.graphics.view();
        let i = if let Some(hd_img) = pictures::hd_element_icon(&graphics, family, hd) {
            image(Some(hd_img))
        } else {
            let svg = pictures::element_icon_svg(&graphics, family).and_then(|s| slint::Image::load_from_svg_data(s.as_bytes()).ok());
            svg.unwrap_or_else(|| image(pictures::element_icon(&graphics, family)))
        };
        self.elements.borrow_mut().insert(family, i.clone());
        i
    }

    fn plain_face(&self, form: FormHandle) -> Option<Image> {
        let content = self.ready.content();
        let mut face = pictures::form_face(&self.graphics.view(), content, form)?;
        if capabilities::for_game(content.game()).correct_base_portrait && content.form(form).base {
            match_exe5_face(&mut face);
        }
        close_mugshot_right_border(&mut face);
        Some(face)
    }

    /// A form's 32x16 face.
    pub fn face(&self, form: FormHandle) -> slint::Image {
        kept(&self.faces, form, || self.plain_face(form))
    }

    /// The operator selection is authoritative even while the editor is
    /// rebuilding its preview battle. BR4J uses a fixed emblem per navi.
    pub fn build_face(&self, navi: NaviHandle, checked: &saito_match::build::Checked) -> Face {
        if self.ready.content().game() == "exe45" {
            Face::Navi(navi)
        } else {
            checked.face().unwrap_or(Face::Navi(navi))
        }
    }

    /// A navi's emblem in EXE4.5, otherwise its 32x16 face: its own, else its starting form's mugshot, else its
    /// starting form's battle sprite frame (for games without emotion-window mugshots).
    pub fn navi(&self, navi: NaviHandle) -> slint::Image {
        self.navi_with_sharp(navi, false)
    }

    /// Like [`navi`], using vectorized tactics emblem SVGs in EXE4.5 when `sharp` is true.
    pub fn navi_with_sharp(&self, navi: NaviHandle, sharp: bool) -> slint::Image {
        let content = self.ready.content();
        if content.game() == "exe45" && self.sharp_emblems.get() != sharp {
            self.navis.borrow_mut().clear();
            self.sharp_emblems.set(sharp);
        }
        if let Some(i) = self.navis.borrow().get(&navi) {
            return i.clone();
        }
        let graphics = self.graphics.view();
        let img = if content.game() == "exe45" {
            let key = &content.defs.navi(navi).key;
            let vector = sharp
                .then(|| pictures::emblem_svg(&graphics, key))
                .flatten()
                .and_then(|svg| slint::Image::load_from_svg_data(svg.as_bytes()).ok());
            vector.unwrap_or_else(|| {
                image(
                    graphics
                        .bundle()
                        .custom
                        .emblem(key)
                        .and_then(|emblem| pictures::image(&emblem.tiles, 2, 2, &emblem.palette)),
                )
            })
        } else {
            let own = saito_render::lookups::navi_face(&graphics, content, navi, &mut Default::default());
            image(own.and_then(|(tiles, palettes, _)| {
                let mut img = pictures::image(tiles, 4, 2, palettes.first()?)?;
                close_mugshot_right_border(&mut img);
                Some(img)
            }).or_else(|| {
                let form_handle = saito_match::Side::fresh_stats(content, navi).starting_form;
                self.plain_face(form_handle).or_else(|| {
                    let form = content.form(form_handle);
                    pictures::sprite_frame_with_shadow_anchored(&graphics, content, form.sprite, form.idle_anim, form.palette, self.sprite_preview_height())
                })
            }))
        };
        self.navis.borrow_mut().insert(navi, img.clone());
        img
    }

    /// A navi's dialogue portrait (`40×48` in EXE4.5), falling back to its emblem/face.
    pub fn navi_portrait(&self, navi: NaviHandle) -> slint::Image {
        if let Some(i) = self.portraits.borrow().get(&navi) {
            return i.clone();
        }
        let img = pictures::navi_portrait(&self.graphics.view(), self.ready.content(), navi)
            .map(|p| image(Some(p)))
            .unwrap_or_else(|| self.navi(navi));
        self.portraits.borrow_mut().insert(navi, img.clone());
        img
    }

    /// Looping idle blink animation for a navi's dialogue portrait (`40×48` in EXE4.5).
    pub fn navi_portrait_idle(&self, navi: NaviHandle) -> ModelRc<slint::Image> {
        if let Some(frames) = self.portrait_idle.borrow().get(&navi) {
            return frames.clone();
        }
        let frames = match pictures::navi_portrait_layers(&self.graphics.view(), self.ready.content(), navi) {
            Some(layers) => compose_idle(&[&layers], false, 0, None),
            None => vec![self.navi_portrait(navi)],
        };
        let frames = ModelRc::new(VecModel::from(frames));
        self.portrait_idle.borrow_mut().insert(navi, frames.clone());
        frames
    }

    /// The face the emotion window shows as a round starts (`saito_match::build::Checked::face`): a form's
    /// for an emotion, a navi's own (`40×48` dialogue portrait in EXE4.5), or its battle sprite preview.
    pub fn shown(&self, face: &Face) -> slint::Image {
        match face {
            Face::Navi(n) if self.ready.content().game() == "exe45" => self.navi_portrait(*n),
            Face::Navi(n) => self.navi(*n),
            Face::Form(form, emotion, 0) if emotion == self.ready.content().rules().emotion.name(Default::default()) => self.face(*form),
            Face::Form(form, emotion, variant) => kept(&self.shown, face.clone(), || {
                let mut img = pictures::face(&self.graphics.view(), self.ready.content(), *form, emotion, *variant)?;
                close_mugshot_right_border(&mut img);
                Some(img)
            }),
            Face::Sprite(sprite, anim, palette) => kept(&self.shown, face.clone(), || {
                pictures::sprite_frame_with_shadow_anchored(&self.graphics.view(), self.ready.content(), *sprite, *anim, *palette, self.sprite_preview_height())
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_uses_one_canvas_and_keeps_the_weapon_on_its_own_clock() {
        let pixel = |x, y, color, ticks| IdleLayer {
            x, y, ticks, image: Image { width: 1, height: 1, rgba: vec![color, 0, 0, 255] },
        };
        let frames = compose_idle(&[&[pixel(1, 0, 1, 1)], &[pixel(-1, -1, 2, 2), pixel(0, -1, 3, 1)]], true, 3, None);
        assert_eq!(frames.len(), 3);
        for (tick, frame) in frames.iter().enumerate() {
            let rgba = frame.to_rgba8().unwrap();
            assert_eq!((rgba.width(), rgba.height()), (3, 3));
            let pixels = rgba.as_slice();
            assert_eq!(pixels[6].r, 1);
            assert_eq!((pixels[4].r, pixels[5].r), if tick < 2 { (0, 2) } else { (3, 0) });
        }
    }

    #[test]
    fn idle_lcm_syncs_multiple_animated_layers_and_respects_back_to_front_order() {
        let pixel = |x, y, color, ticks| IdleLayer {
            x, y, ticks, image: Image { width: 1, height: 1, rgba: vec![color, 0, 0, 255] },
        };
        let back = [pixel(0, 0, 10, 2), pixel(0, 0, 20, 2)]; // 4 ticks
        let body = [pixel(0, 0, 99, 1)]; // static, covers back at (0, 0)
        let front = [pixel(0, -1, 30, 3), pixel(0, -1, 40, 3)]; // 6 ticks
        let frames = compose_idle(&[&back, &body, &front], false, 2, None);
        // lcm(4, 6) = 12 ticks
        assert_eq!(frames.len(), 12);
        for (tick, frame) in frames.iter().enumerate() {
            let rgba = frame.to_rgba8().unwrap();
            assert_eq!((rgba.width(), rgba.height()), (1, 2));
            let pixels = rgba.as_slice();
            assert_eq!(pixels[0].r, if (tick % 6) < 3 { 30 } else { 40 });
            // Body is drawn after `back`, so body color 99 wins over back at (0, 1).
            assert_eq!(pixels[1].r, 99);
        }
    }

    #[test]
    fn idle_cycle_is_bounded_for_large_coprime_periods() {
        assert_eq!(bounded_cycle([44, 12]), 132);
        assert_eq!(bounded_cycle([97, 101, 103]), 103);
        assert_eq!(bounded_cycle([1000, 3]), MAX_IDLE_TICKS);
    }

    #[test]
    fn panel_anchor_aligns_ground_plane_and_centers_battle_origin() {
        let pixel = |x, y, color| IdleLayer {
            x,
            y,
            ticks: 1,
            image: Image { width: 1, height: 1, rgba: vec![color, 0, 0, 255] },
        };
        let anchor = PanelAnchor { top: -20, bottom: 5, slot_w: 108, slot_h: 110 };
        // Asymmetric sprite (left overhang x = -8, right x = 2) still centers battle origin x = 0.
        let frames = compose_idle(&[&[pixel(-8, -10, 11), pixel(2, 0, 22)][..1], &[pixel(2, 0, 22)]], false, 0, Some(anchor));
        let rgba = frames[0].to_rgba8().unwrap();
        assert_eq!((rgba.width(), rgba.height()), (16, 25));
        // Battle origin y = 0 sits at row (0 - top) = 20; x = 2 sits at col (2 - (-8)) = 10.
        assert_eq!(rgba.as_slice()[20 * 16 + 10].r, 22);
        // x = -8, y = -10 sits at row 10, col 0.
        assert_eq!(rgba.as_slice()[10 * 16].r, 11);
    }

    #[test]
    fn exe45_builds_use_the_selected_operators_emblem() {
        use saito_frontend::game;
        use slint::Model;
        let Some(path) = std::env::var_os("SAITO_EXE45_ROM") else { return };
        let roms = saito_extract::RomSource::Files(vec![path.into()]);
        let loaded = game::load("exe45", &game::Options { roms: Some(roms), sound: false, ..Default::default() }).unwrap();
        let games = crate::games::Games::read_of(vec![("exe45", loaded)]);
        let pictures = Pictures::new(games.read("exe45").unwrap());
        let content = pictures.ready.content();
        let operators = saito_match::navis(content, "exe45");
        assert_eq!(operators.len(), 21);
        for navi in operators {
            let key = &content.defs.navi(navi).key;
            let emblem = pictures.graphics.view().bundle().custom.emblem(key).unwrap();
            let expected = pictures::image(&emblem.tiles, 2, 2, &emblem.palette).unwrap();
            let actual = pictures.navi(navi).to_rgba8().unwrap();
            assert_eq!((actual.width(), actual.height()), (16, 16), "{key}");
            assert_eq!(actual.as_bytes(), expected.rgba.as_slice(), "{key}");

            // Sharp mode loads vectorized 128×128 emblem SVG for every operator.
            let sharp = pictures.navi_with_sharp(navi, true);
            assert_eq!((sharp.size().width, sharp.size().height), (128, 128), "{key}");

            // Build overviews / PortraitPlate show the original 40×48 dialogue portrait (+ idle blink frames).
            let portrait = pictures.shown(&Face::Navi(navi)).to_rgba8().unwrap();
            assert_eq!((portrait.width(), portrait.height()), (40, 48), "{key}");
            let portrait_idle = pictures.navi_portrait_idle(navi);
            assert!(portrait_idle.row_count() >= 1, "{key}");
            let first_portrait = portrait_idle.row_data(0).unwrap().to_rgba8().unwrap();
            assert_eq!((first_portrait.width(), first_portrait.height()), (40, 48), "{key}");
            if key == "megaman" {
                assert!(portrait_idle.row_count() > 49, "megaman portrait must include idle blink loop");
                let closed = portrait_idle.row_data(42).unwrap().to_rgba8().unwrap();
                let reopened = portrait_idle.row_data(49).unwrap().to_rgba8().unwrap();
                assert_ne!(first_portrait.as_bytes(), closed.as_bytes(), "megaman portrait must blink at tick 42");
                assert_eq!(first_portrait.as_bytes(), reopened.as_bytes(), "megaman portrait must reopen by tick 49");
            }

            // Battle idle preview covers all 21 operators with baseline >= 74 and multi-layer overlays.
            let idle = pictures.navi_idle(&Face::Navi(navi));
            assert!(idle.row_count() >= 1, "{key}");
            let first = idle.row_data(0).unwrap();
            let baseline = (EXE45_PANEL_ANCHOR.bottom - EXE45_PANEL_ANCHOR.top) as u32;
            assert!(first.size().height >= baseline, "{key}: {:?}", first.size());
            if key == "aquaman" {
                assert_eq!(idle.row_count(), 132, "aquaman body(44) + spout(12) LCM");
            }
            if key == "numberman" {
                assert_eq!(idle.row_count(), 93, "numberman face blink animation (including empty frame 0)");
            }
            if key == "fireman" {
                assert!(first.size().height >= 90, "fireman must include head flame");
            }
            if key == "knightman" {
                assert!(first.size().width >= 70 && first.size().height >= 90, "knightman must include ball");
            }
        }
    }

    #[test]
    #[ignore = "requires EXE1, EXE2 and OSS in SAITO_ROMS"]
    fn navi_idle_plays_the_rom_blinks_and_holds_single_pose_styles() {
        use saito_frontend::game;
        use slint::Model;
        for id in ["exe1", "exe2", "exe3", "oss"] {
            let loaded = game::load(id, &game::Options { sound: false, ..Default::default() }).unwrap();
            let games = crate::games::Games::read_of(vec![(id, loaded)]);
            let pictures = Pictures::new(games.read(id).unwrap());
            assert_eq!(pictures.sprite_preview_height(), Some(50), "{id}");
            for form in &pictures.ready.content().defs.forms {
                let f = &form.record;
                let face = Face::Sprite(f.sprite, f.idle_anim, f.palette);
                let frames = pictures.navi_idle(&face);
                let blink = id == "exe1" || id == "oss" || (id == "exe2" && f.idle_anim == 0);
                if id != "exe3" {
                    assert_eq!(frames.row_count(), if blink { 148 } else { 1 }, "{id} {face:?}");
                }
                let at = |t| frames.row_data(t).unwrap().to_rgba8().unwrap();
                let open = at(0);
                assert_eq!(open.as_bytes(), pictures.shown(&face).to_rgba8().unwrap().as_bytes(), "{id} {face:?}");
                if blink {
                    assert_eq!(open.as_bytes(), at(79).as_bytes());
                    assert_ne!(open.as_bytes(), at(82).as_bytes());
                    assert_eq!(open.as_bytes(), at(90).as_bytes());
                    assert_eq!(at(82).as_bytes(), at(137).as_bytes());
                    assert!(frames.iter().all(|frame| frame.size() == frames.row_data(0).unwrap().size()));
                }
            }
        }
    }

    #[test]
    #[ignore = "requires EXE5 and EXE6 in SAITO_ROMS"]
    fn normal_megaman_previews_match_exe5_pixel_for_pixel() {
        use saito_frontend::game;

        let preview = |id: &str| {
            let loaded = game::load(id, &game::Options { sound: false, ..Default::default() }).unwrap();
            let games = crate::games::Games::read_of(vec![(id, loaded)]);
            let ready = games.read(id).unwrap();
            let base = ready.content().defs.form_by_key("base").unwrap();
            let megaman = ready.content().defs.navi_by_key("megaman").unwrap();
            let pictures = Pictures::new(ready);
            let normal = pictures.shown(&Face::Form(base, "normal".into(), 0)).to_rgba8().unwrap();
            assert_eq!((normal.width(), normal.height()), (32, 16));
            assert_eq!(pictures.navi(megaman).to_rgba8().unwrap().as_bytes(), normal.as_bytes());
            normal
        };
        assert_eq!(preview("exe6").as_bytes(), preview("exe5").as_bytes());
    }

    #[test]
    fn close_mugshot_right_border_shifts_and_mirrors_open_frame() {
        let border = [32, 64, 200, 255];
        let art = [240, 180, 40, 255];
        let mut rgba = vec![0u8; 32 * 16 * 4];
        for y in 0..16 {
            for x in 2..32 {
                let px = if y == 0 || y == 15 || x == 2 { border } else { art };
                rgba[(y * 32 + x) * 4..][..4].copy_from_slice(&px);
            }
        }
        let mut img = Image { width: 32, height: 16, rgba };
        close_mugshot_right_border(&mut img);
        // Shifted 1 px left (col 1 is now the left border), col 31 mirrors the border, no art lost.
        for y in 0..16 {
            assert_eq!(&img.rgba[(y * 32 + 0) * 4..][..4], &[0, 0, 0, 0]);
            assert_eq!(&img.rgba[(y * 32 + 1) * 4..][..4], &border);
            assert_eq!(&img.rgba[(y * 32 + 31) * 4..][..4], &border);
            if (1..15).contains(&y) {
                assert_eq!(&img.rgba[(y * 32 + 2) * 4..][..4], &art);
                assert_eq!(&img.rgba[(y * 32 + 30) * 4..][..4], &art);
            }
        }
        // Calling a second time is a no-op since col 31 now has the border.
        let closed = img.rgba.clone();
        close_mugshot_right_border(&mut img);
        assert_eq!(img.rgba, closed);
    }

    #[test]
    fn exe6_preview_preserves_the_frame_and_restores_the_earpiece_and_highlights() {
        let mut face = Image { width: 32, height: 16, rgba: (0..32 * 16).flat_map(|i| [i as u8; 4]).collect() };
        let highlight = (5 * 32 + 14) * 4;
        face.rgba[highlight..highlight + 4].copy_from_slice(&[255, 255, 231, 255]);
        let before = face.clone();
        match_exe5_face(&mut face);
        for (i, pixel) in face.rgba.chunks_exact(4).enumerate() {
            let (x, y) = (i % 32, i / 32);
            if x < 3 || y == 0 || y == 15 {
                assert_eq!(pixel, &before.rgba[i * 4..i * 4 + 4]);
            }
        }
        let edge = (5 * 32 + 3) * 4;
        assert_eq!(&face.rgba[edge..edge + 4], &[222, 41, 8, 255]);
        assert_eq!(&face.rgba[highlight + 4..highlight + 8], &[255, 239, 198, 255]);
    }
}
