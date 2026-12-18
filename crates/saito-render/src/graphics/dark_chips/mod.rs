//! Reconstruct missing DarkChip pictures from the player's cropped Collection art.
//! Coordinates and palette ramps are in the original 512×432 sRGB space.
use super::{Graphics, dark_sword};
use crate::pictures::{HD_CHIP_ART_CROP_HEIGHT, Image};

mod numbers;
mod palette;

type Recipe = fn(&Graphics<'_>) -> Option<Image>;
type Color = [f64; 3];

// Only use ordinary chip keys as inputs. All lookups share the game's normal
// image cache. An unavailable input leaves the original cartridge art visible.
pub(super) const CARDS: &[(&str, Recipe)] = &[
    ("drksword", |g| dark_sword::render(&*g.hd_chip_art("sword")?)),
    ("drkcanon", |g| recolor(g, "cannon", palette::cannon)),
    ("darkbomb", |g| recolor(g, "minibomb", palette::bomb)),
    ("drkvulcn", |g| recolor(g, "vulcan1", palette::vulcan)),
    ("drkspred", |g| recolor(g, "spreader", palette::spreader)),
    ("drkstage", |g| recolor(g, "pnlretrn", palette::stage)),
    ("drklance", |g| recolor(g, "lance", palette::lance)),
    ("darkcirc", |g| recolor(g, "circgun", palette::circle)),
    ("darkdril", |g| recolor(g, "drilarm1", palette::drill)),
    ("darkinvs", |g| recolor(g, "invisibl", palette::invisible)),
    ("darkmetr", meteor),
    ("darkthnd", |g| recolor(g, "thunder", palette::thunder)),
    ("darktorn", |g| recolor(g, "tornado", palette::tornado)),
    ("darkwide", |g| recolor(g, "widesht1", palette::wide)),
    ("drksonic", |g| recolor(g, "discord", palette::sonic)),
    ("drkrecov", |g| recolor(g, "recov300", numbers::recovery)),
    ("darkplus", |g| {
        let attack = g.hd_chip_art("attck-10").or_else(|| g.hd_chip_art("atk-10"))?;
        Some(numbers::attack(pixels(&attack)?))
    }),
];

const WIDTH: usize = 512;
const HEIGHT: usize = HD_CHIP_ART_CROP_HEIGHT as usize;

fn pixels(image: &Image) -> Option<&[[u8; 4]]> {
    if image.width != WIDTH as u32 || image.height != HEIGHT as u32 || image.rgba.len() != WIDTH * HEIGHT * 4 {
        return None;
    }
    Some(image.rgba.as_chunks::<4>().0)
}

fn rgb(c: u32) -> Color {
    [(c >> 16) as f64, ((c >> 8) & 255) as f64, (c & 255) as f64]
}

fn amount(x: f64, from: f64, to: f64) -> f64 {
    ((x - from) / (to - from)).clamp(0., 1.)
}

fn smooth(x: f64, from: f64, to: f64) -> f64 {
    let t = amount(x, from, to);
    t * t * (3. - 2. * t)
}

fn mix(a: Color, b: Color, t: f64) -> Color {
    let t = t.clamp(0., 1.);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn shade(a: u32, b: u32, t: f64) -> Color {
    mix(rgb(a), rgb(b), t)
}

fn ramp(value: f64, stops: &[(f64, u32)]) -> Color {
    let (mut low, mut color) = stops[0];
    for &(high, next) in &stops[1..] {
        if value < high {
            return shade(color, next, amount(value, low, high));
        }
        (low, color) = (high, next);
    }
    rgb(color)
}

fn brightness([r, g, b]: Color) -> f64 {
    r * 0.28 + g * 0.56 + b * 0.16
}

fn paint(mut pixel: impl FnMut(usize, f64, f64) -> Color) -> Image {
    let mut rgba = Vec::with_capacity(WIDTH * HEIGHT * 4);
    for i in 0..WIDTH * HEIGHT {
        let color = pixel(i, (i % WIDTH) as f64, (i / WIDTH) as f64);
        rgba.extend(color.map(|c| c.round() as u8));
        rgba.push(255);
    }
    Image { width: WIDTH as u32, height: HEIGHT as u32, rgba }
}

fn color([r, g, b, _]: [u8; 4]) -> Color {
    [r, g, b].map(f64::from)
}

fn recolor(g: &Graphics<'_>, source: &str, map: impl Fn(Color, f64, f64) -> Color) -> Option<Image> {
    let source = g.hd_chip_art(source)?;
    let data = pixels(&source)?;
    Some(paint(|i, x, y| map(color(data[i]), x, y)))
}

fn meteor(g: &Graphics<'_>) -> Option<Image> {
    let first = g.hd_chip_art("astroid1")?;
    let second = g.hd_chip_art("astroid2")?;
    let third = g.hd_chip_art("astroid3")?;
    let (a, b, c) = (pixels(&first)?, pixels(&second)?, pixels(&third)?);
    Some(paint(|i, x, y| palette::meteor(color(a[i]), color(b[i]), color(c[i]), x, y)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graphics::GameGraphics;
    use saito_assets::{Bundle, ChipArt};
    use std::sync::Arc;

    fn fixture(keys: &[&str], inputs: &[&str]) -> GameGraphics {
        let mut bundle = Bundle::default();
        bundle.custom.hd_chip_art = Some(Default::default());
        for &key in keys {
            let mut art = ChipArt { key: key.into(), ..Default::default() };
            art.picture.tiles.pixels = vec![1; 56 * 48];
            bundle.custom.chip_art.push(art);
        }
        let graphics = GameGraphics::new(Arc::new(bundle));
        let image = Arc::new(Image { width: WIDTH as u32, height: HEIGHT as u32, rgba: [0, 0, 0, 255].repeat(WIDTH * HEIGHT) });
        for &key in inputs {
            graphics.hd_art.lock().unwrap().insert(key.into(), Some(image.clone()));
        }
        graphics
    }

    #[test]
    fn require_the_local_card_and_complete_cropped_sources() {
        let graphics = fixture(&["darkmetr", "darkbomb"], &["cannon", "astroid1", "astroid3"]);
        let short = Image { width: WIDTH as u32, height: HEIGHT as u32, rgba: vec![0; 4] };
        graphics.hd_art.lock().unwrap().insert("minibomb".into(), Some(Arc::new(short)));
        graphics.warm_derived_art();
        assert!(!graphics.derived.pictures.lock().unwrap().contains_key("drkcanon"));
        let view = graphics.view();
        assert!(view.hd_chip_art("drkcanon").is_none());
        assert!(view.hd_chip_art("darkmetr").is_none());
        assert!(view.hd_chip_art("darkbomb").is_none());
    }

    #[test]
    fn preloads_derived_art_including_the_alternate_attack_key() {
        let graphics = fixture(
            &["darkmetr", "darkplus", "drkrecov", "drkcanon"],
            &["astroid1", "astroid2", "astroid3", "atk-10", "recov300", "cannon"],
        );
        graphics.warm_derived_art();
        let pixel = |key: &str, x: usize, y: usize| {
            let cached = graphics.derived.pictures.lock().unwrap()[key].clone().unwrap();
            assert!(Arc::ptr_eq(&cached, &graphics.view().hd_chip_art(key).unwrap()));
            pixels(&cached).unwrap()[y * WIDTH + x]
        };
        assert_eq!(pixel("darkmetr", 250, 160), [5, 5, 44, 255]);
        assert_eq!(pixel("darkplus", 384, 330), [210, 212, 246, 255]); // question mark dot
        assert_eq!(pixel("darkplus", 460, 320), [57, 90, 255, 255]); // gap above dot
        assert_eq!(pixel("drkrecov", 164, 165), [255, 254, 253, 255]); // plus
        assert_eq!(pixel("drkcanon", 0, 0), [66, 24, 70, 255]);
        assert_eq!(pixels(&graphics.view().hd_chip_art("cannon").unwrap()).unwrap()[0], [0, 0, 0, 255]);
    }
}
