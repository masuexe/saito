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
use saito_render::pictures::{self, Image};
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// The same pose, weapon and palette that the summon uses during battle.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct VirusPose {
    pub sprite: SpriteId,
    pub blade: Option<SpriteId>,
    pub anim: u8,
    pub palette: u8,
    pub flip: bool,
    pub ground_shadow: bool,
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
    viruses: RefCell<HashMap<VirusPose, slint::Image>>,
}

/// An RGBA picture as the window shows one (none: an empty image).
fn image(p: Option<Image>) -> slint::Image {
    let Some(p) = p else { return slint::Image::default() };
    let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&p.rgba, p.width, p.height);
    slint::Image::from_rgba8(buffer)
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
            viruses: Default::default(),
        }
    }

    /// Compose the parts at their battle origins, facing the left of the editor.
    pub fn virus(&self, pose: VirusPose) -> slint::Image {
        kept(&self.viruses, pose, || {
            let graphics = self.graphics.view();
            let layer = |sprite, shadow| pictures::sprite_layer(&graphics, self.ready.content(), sprite, pose.anim, pose.palette, shadow);
            let (mut body, x, y) = layer(pose.sprite, pose.ground_shadow)?;
            if let Some((blade, bx, by)) = pose.blade.and_then(|s| layer(s, false)) {
                let (left, top) = (x.min(bx), y.min(by));
                let width = ((x - left) as u32 + body.width).max((bx - left) as u32 + blade.width);
                let height = ((y - top) as u32 + body.height).max((by - top) as u32 + blade.height);
                let mut rgba = vec![0; (width * height * 4) as usize];
                for (part, px, py) in [(&body, x, y), (&blade, bx, by)] {
                    for (i, pixel) in part.rgba.chunks_exact(4).enumerate() {
                        if pixel[3] != 0 {
                            let col = (px - left) as u32 + i as u32 % part.width;
                            let row = (py - top) as u32 + i as u32 / part.width;
                            let at = ((row * width + col) * 4) as usize;
                            rgba[at..at + 4].copy_from_slice(pixel);
                        }
                    }
                }
                body = Image { width, height, rgba };
            }
            if pose.flip {
                for row in body.rgba.as_chunks_mut::<4>().0.chunks_exact_mut(body.width as usize) {
                    row.reverse();
                }
            }
            Some(body)
        })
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

    /// A navi's 32x16 face: its own, else its starting form's mugshot, else its
    /// starting form's battle sprite frame (for games without emotion-window mugshots).
    pub fn navi(&self, navi: NaviHandle) -> slint::Image {
        let content = self.ready.content();
        kept(&self.navis, navi, || {
            let graphics = self.graphics.view();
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
