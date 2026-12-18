//! The pictures the builds' screens show of a game's definitions, from its graphics as a frame draws them
//! (`saito_render::pictures`): a chip's icon and its picture in the chip window, a chip family's element
//! icon, a form's face (a Cross's, a soul's), a navi's, and the face a round starts a navi with. Each is made
//! the first time it is asked for, and kept.

use crate::games::Ready;
use saito_battle::content::{ChipClass, ChipFamily};
use saito_content_api::{ChipHandle, FormHandle, NaviHandle, SpriteId};
use saito_match::build::Face;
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
    shown: RefCell<HashMap<Face, slint::Image>>,
    preview_height: Cell<Option<usize>>,
    idle: RefCell<HashMap<IdlePose, ModelRc<slint::Image>>>,
}

/// An RGBA picture as the window shows one (none: an empty image).
fn image(p: Option<Image>) -> slint::Image {
    let Some(p) = p else { return slint::Image::default() };
    let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&p.rgba, p.width, p.height);
    slint::Image::from_rgba8(buffer)
}

/// Use one canvas for the entire cycle, including the weapon. Cropping
/// each frame separately would make the sprite jump or change scale.
fn compose_idle(body: &[IdleLayer], blade: &[IdleLayer], flip: bool, min_height: usize) -> Vec<slint::Image> {
    let layers = body.iter().chain(blade);
    let left = layers.clone().map(|p| p.x).min().unwrap();
    let top = layers.clone().map(|p| p.y).min().unwrap();
    let right = layers.clone().map(|p| p.x + p.image.width as i32).max().unwrap();
    let bottom = layers.map(|p| p.y + p.image.height as i32).max().unwrap();
    let width = (right - left) as usize;
    let height = min_height.max((bottom - top) as usize);
    // Swordy's body holds still while its blade loops. A single pose
    // lasts the entire cycle of the other layer.
    let duration = |parts: &[IdleLayer]| if parts.len() <= 1 { 1 } else { parts.iter().map(|p| p.ticks).sum() };
    let ticks = duration(body).max(duration(blade));
    let mut frames = Vec::with_capacity(ticks);
    while frames.len() < ticks {
        let mut hold = ticks - frames.len();
        let mut rgba = vec![0; width * height * 4];
        for parts in [body, blade] {
            let mut at = frames.len() % duration(parts);
            for part in parts {
                if parts.len() > 1 {
                    if at >= part.ticks {
                        at -= part.ticks;
                        continue;
                    }
                    hold = hold.min(part.ticks - at);
                }
                let w = part.image.width as usize;
                let x = (part.x - left) as usize;
                let y = height - (bottom - part.y) as usize;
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
            shown: Default::default(),
            preview_height: Cell::new(None),
            idle: Default::default(),
        }
    }

    /// The editor animates only the selected navi's battle preview. Other
    /// portraits and the overview continue to use their ordinary still image.
    pub fn navi_idle(&self, face: &Face) -> ModelRc<slint::Image> {
        let &Face::Sprite(sprite, anim, palette) = face else {
            return ModelRc::new(VecModel::from(vec![self.shown(face)]));
        };
        self.idle(IdlePose {
            sprite, anim, palette, blade: None, flip: false, ground_shadow: true,
            min_height: self.sprite_preview_height().unwrap_or(0),
        })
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
                compose_idle(&body, &blade, pose.flip, pose.min_height)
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
            if let Some(img) = pictures::sprite_frame(&graphics, content, f.sprite, f.idle_anim, f.palette) {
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
        let content = self.ready.content();
        kept(&self.navis, navi, || {
            let graphics = self.graphics.view();
            if content.game() == "exe45"
                && let Some(emblem) = graphics.bundle().custom.emblem(&content.defs.navi(navi).key)
                && let Some(image) = pictures::image(&emblem.tiles, 2, 2, &emblem.palette)
            {
                return Some(image);
            }
            let own = saito_render::lookups::navi_face(&graphics, content, navi, &mut Default::default());
            own.and_then(|(tiles, palettes, _)| pictures::image(tiles, 4, 2, palettes.first()?)).or_else(|| {
                let form_handle = saito_match::Side::fresh_stats(content, navi).starting_form;
                self.plain_face(form_handle).or_else(|| {
                    let form = content.form(form_handle);
                    pictures::sprite_frame_anchored(&graphics, content, form.sprite, form.idle_anim, form.palette, self.sprite_preview_height())
                })
            })
        })
    }

    /// The face the emotion window shows as a round starts (`saito_match::build::Checked::face`): a form's
    /// for an emotion, a navi's own, or its battle sprite preview.
    pub fn shown(&self, face: &Face) -> slint::Image {
        match face {
            Face::Navi(n) => self.navi(*n),
            Face::Form(form, emotion, 0) if emotion == self.ready.content().rules().emotion.name(Default::default()) => self.face(*form),
            Face::Form(form, emotion, variant) => kept(&self.shown, face.clone(), || pictures::face(&self.graphics.view(), self.ready.content(), *form, emotion, *variant)),
            Face::Sprite(sprite, anim, palette) => kept(&self.shown, face.clone(), || {
                pictures::sprite_frame_anchored(&self.graphics.view(), self.ready.content(), *sprite, *anim, *palette, self.sprite_preview_height())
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
        let frames = compose_idle(&[pixel(1, 0, 1, 1)], &[pixel(-1, -1, 2, 2), pixel(0, -1, 3, 1)], true, 3);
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
    fn exe45_builds_use_the_selected_operators_emblem() {
        use saito_frontend::game;
        if std::env::var_os("SAITO_EXE45_ROM").is_none() {
            return;
        }
        let loaded = game::load("exe45", &game::Options { sound: false, ..Default::default() }).unwrap();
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
        }
    }

    #[test]
    #[ignore = "requires EXE1, EXE2 and OSS in SAITO_ROMS"]
    fn navi_idle_plays_the_rom_blinks_and_holds_single_pose_styles() {
        use saito_frontend::game;
        use slint::Model;
        for id in ["exe1", "exe2", "oss"] {
            let loaded = game::load(id, &game::Options { sound: false, ..Default::default() }).unwrap();
            let games = crate::games::Games::read_of(vec![(id, loaded)]);
            let pictures = Pictures::new(games.read(id).unwrap());
            for form in &pictures.ready.content().defs.forms {
                let f = &form.record;
                let face = Face::Sprite(f.sprite, f.idle_anim, f.palette);
                let frames = pictures.navi_idle(&face);
                let blink = id != "exe2" || f.idle_anim == 0;
                assert_eq!(frames.row_count(), if blink { 148 } else { 1 }, "{id} {face:?}");
                let at = |t| frames.row_data(t).unwrap().to_rgba8().unwrap();
                let open = at(0);
                assert_eq!(open.as_bytes(), pictures.shown(&face).to_rgba8().unwrap().as_bytes());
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
