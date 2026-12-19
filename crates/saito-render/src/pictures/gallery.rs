//! Chip illustrations from the player's full-size Collection gallery.
//! Vol. 1 has standalone plates. Vol. 2 embeds art in patch-card frames.
use super::{HD_CHIP_ART_CROP_HEIGHT, Image, decode_png_raw, read_vol2_entry, slice_rgba};
use std::path::Path;

const WIDTH: usize = 672;
const HEIGHT: usize = 560;
const HD_WIDTH: usize = 512;
const HD_HEIGHT: usize = HD_CHIP_ART_CROP_HEIGHT as usize;
// 19 source rows restore the clipped tip and leave 9 of 432 output rows
// above the blue rim, matching the original one-row gap in the 56×48 card.
const HEADROOM: usize = 19;

type Pixel = [u8; 4];
type Color = [f64; 3];

pub(crate) fn render(path: &Path, offset: u64, size: u32, key: &str) -> Option<Image> {
    render_page(&read_vol2_entry(path, offset, size)?, key)
}

fn render_page(raw: &[u8], key: &str) -> Option<Image> {
    let (1920, 1080, format, page) = decode_png_raw(raw, Some((1920, 1080)))? else {
        return None;
    };
    let crop = |x, y, w, h| slice_rgba(&page, 1920, format, x, y, w, h);
    let rect = match key {
        "bass" => Some((403, 64, 1112, 952)),
        "punk" | "bassgs" => Some((405, 64, 1108, 952)),
        "leadraid" => Some((569, 319, 808, 626)),
        "chaoslrd" => Some((577, 318, 784, 630)),
        _ => None,
    };
    if let Some((x, y, w, h)) = rect {
        let mut rgba = crop(x, y, w, h)?;
        drop(page);
        let pixels = rgba.as_chunks_mut::<4>().0;
        if matches!(key, "leadraid" | "chaoslrd") {
            bridge_caption(pixels, x as usize, y as usize, w as usize, key);
        }
        return Some(resize(pixels, w as usize, h as usize));
    }
    let (left, top, extra, cuts) = match key {
        "duo" => (625, 340, 0, [15, 17, 19, 19]),
        "prixpowr" => (628, 342, HEADROOM, [17, 18, 19, 19]),
        _ => return None,
    };
    let mut rgba = crop(left, top - extra as u32, WIDTH as u32, (HEIGHT + extra) as u32)?;
    drop(page);
    let pixels = rgba.as_chunks_mut::<4>().0;
    let (margin, card) = pixels.split_at_mut(extra * WIDTH);
    repair_corners(card, cuts, key == "duo");
    if !margin.is_empty() {
        extend_helmet(margin, &card[..WIDTH]);
    }
    Some(resize(pixels, WIDTH, HEIGHT + extra))
}

// Map contours across the EXE5 footer between rows 909 and 944. On
// LeadRaid the lower row is shaded, so carry the upper colors through
// to the bottom, tapering the gold panel to a point.
fn bridge_caption(card: &mut [Pixel], left: usize, top: usize, width: usize, key: &str) {
    let raid = key == "leadraid";
    let edges: &[(usize, usize)] = if raid {
        &[
            (668, 678),
            (685, 696),
            (689, 707),
            (715, 715),
            (720, 719),
            (734, 736),
            (752, 791),
            (831, 846),
            (861, 846),
            (919, 901),
            (932, 932),
        ]
    } else {
        &[
            (577, 577),
            (610, 586),
            (687, 655),
            (736, 716),
            (851, 806),
            (868, 818),
            (875, 850),
            (885, 878),
            (906, 889),
            (932, 932),
        ]
    };
    let last = if raid { 944 } else { 943 };
    for y in 910..=last {
        let t = (y - 909) as f64 / 35.;
        let at = |(a, b): (usize, usize)| {
            let f = if raid && b == 846 { (t * 6.).min(1.) } else { t };
            a as f64 + f * (b as f64 - a as f64)
        };
        let sample = |card: &[Pixel], x: f64, row: usize| {
            let i = (row - top) * width + x.floor() as usize - left;
            mix(color(card[i]), color(card[i + 1]), x.fract())
        };
        let offset = (y - top) * width - left;
        if raid {
            let cuff = at(edges[0]);
            for x in left..cuff.ceil() as usize {
                let c = leadraid_fist(x as f64, y, cuff, |sx, sy| sample(card, sx, sy));
                card[offset + x] = pixel(c);
            }
        }
        for pair in edges.windows(2) {
            let (start, end) = (at(pair[0]), at(pair[1]));
            for x in start.ceil() as usize..end.ceil() as usize {
                let u = (x as f64 - start) / (end - start);
                let sx = |a: usize, b: usize| a as f64 + (b - a) as f64 * u;
                let a = sample(card, sx(pair[0].0, pair[1].0), 909);
                let c = if raid {
                    a
                } else {
                    mix(a, sample(card, sx(pair[0].1, pair[1].1), 944), t)
                };
                card[offset + x] = pixel(c);
            }
        }
    }
}

// The footer crosses two glove seams. The first runs off the left edge;
// the next curls back around the knuckle, ending at the red cuff.
fn leadraid_fist(x: f64, y: usize, cuff: f64, sample: impl Fn(f64, usize) -> Color) -> Color {
    let dy = (y - 909) as f64;
    let crease = 641.5 + 0.48 * dy;
    if y >= 915 && x >= 595. && x < crease + 3. {
        // The intact knuckle's ridge at (624, 885) repeats at (640, 916).
        // Fit the new curve to the seam visible just below the caption.
        let sy = 885. + (y as f64 - 916.) * 24. / 28.;
        let sx = 624. + (x - 640.) * 1.09;
        let finger = mix(sample(sx, sy.floor() as usize), sample(sx, sy.ceil() as usize), sy.fract());
        let shadow = mix(sample(654., 909), sample(660., 909), smooth(x, crease + 0.5, crease + 3.));
        mix(finger, shadow, smooth(x, crease - 2., crease))
    } else if x < 610. {
        sample((x + 1.43 * dy).min(610.), 909)
    } else if x < crease + 1. {
        sample((x - 0.48 * dy).max(610.), 909)
    } else {
        // The short crease under the thumb closes against the curled fingers.
        let thumb = sample((x + 4. * dy).min(660.), 909);
        mix(thumb, sample(668. + x - cuff, 909), smooth(cuff - x, 7., 3.))
    }
}

fn color([r, g, b, _]: Pixel) -> Color {
    [r, g, b].map(f64::from)
}

fn pixel(rgb: Color) -> Pixel {
    let [r, g, b] = rgb.map(|v| v.round() as u8);
    [r, g, b, 255]
}

fn mix(a: Color, b: Color, t: f64) -> Color {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0., 1.))
}

fn smooth(x: f64, from: f64, to: f64) -> f64 {
    let t = ((x - from) / (to - from)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Measure x and y inward from each corner (TL, TR, BL, BR). Each donor
// lies outside the triangular mask, so the original can be repaired in place.
fn repair_corners(card: &mut [Pixel], cuts: [usize; 4], duo: bool) {
    for (corner, n) in cuts.into_iter().enumerate() {
        let index = |x: usize, y: usize| {
            let x = if corner & 1 == 0 { x } else { WIDTH - 1 - x };
            let y = if corner & 2 == 0 { y } else { HEIGHT - 1 - y };
            y * WIDTH + x
        };
        for y in 0..n {
            for x in 0..n - y {
                let sample = |u, v| color(card[index(u, v)]);
                let value = match (duo, corner) {
                    (false, 0 | 1) => sample(x + 24, y),
                    (false, 2) => sample(6 + x / 3, 18 + y / 2),
                    (false, _) => sample(25 + x, y),
                    (true, 0) => sample(10 + x / 3, 10 + y / 3),
                    (true, 1) => mix(sample(5 + x, 13 + y), [68., 91., 123.], 0.75 - 0.02 * (x + y) as f64),
                    (true, _) => {
                        // Follow the two different slopes of Duo's pauldrons.
                        let slope = if corner == 2 { 0.211 } else { 0.53 };
                        let u = x as f64 + slope * (21 - y) as f64;
                        let edge = mix(sample(u.floor() as usize, 21), sample(u.ceil() as usize, 21), u.fract());
                        if corner == 2 {
                            edge
                        } else {
                            let shade = mix([10., 12., 34.], [14., 18., 45.], (x + y) as f64 / 19.);
                            mix(color(pixel(edge)), color(pixel(shade)), (u - 4.) / 2.4)
                        }
                    }
                };
                card[index(x, y)] = pixel(value);
            }
        }
    }
}

fn extend_helmet(margin: &mut [Pixel], first: &[Pixel]) {
    for (i, dest) in margin.iter_mut().enumerate() {
        let x = (i % WIDTH) as f64;
        let y = (i / WIDTH) as f64 - HEADROOM as f64;
        let original = color(first[i % WIDTH]);
        // Continue the vertical pink light rays, removing only the helmet's
        // footprint in the first row before drawing its two sloping edges.
        let glow = mix([253., 249., 250.], [249., 225., 234.], smooth(x, 344., 399.));
        let bg = mix(original, glow, smooth(x, 312., 327.) * smooth(x, 402., 392.));
        let rose = mix([236., 115., 167.], [242., 174., 203.], smooth(x, 290., 418.));
        let bg = mix(bg, rose, smooth(-y, 0., 22.) * smooth(x, 287., 325.) * smooth(x, 440., 408.) * 0.79);
        *dest = if x > 306. && x < 405. {
            let d = y - (-0.187 * (x - 355.)).max(0.69 * (x - 385.5));
            let top = mix([153., 187., 222.], [177., 207., 235.], smooth(x, 345., 373.));
            let top = mix(top, [97., 152., 211.], smooth(x, 374., 381.));
            let enamel = mix([44., 84., 165.], top, smooth(d, 0., 4.4));
            pixel(mix(mix(bg, enamel, smooth(d, -5.9, 0.23)), original, smooth(y, -4., 0.) * 0.43))
        } else {
            pixel(bg)
        };
    }
}

// Mitchell-Netravali (B = C = 1/3), evaluated at pixel centers. Truncate
// and normalize each footprint at the image boundary, never sampling the frame.
fn weights(input: usize, output: usize) -> Vec<Vec<(usize, f64)>> {
    let scale = input as f64 / output as f64;
    (0..output)
        .map(|i| {
            let center = (i as f64 + 0.5) * scale - 0.5;
            let start = (center - 2. * scale).ceil() as usize;
            let end = ((center + 2. * scale).floor() as usize + 1).min(input);
            let mut taps: Vec<_> = (start..end)
                .map(|j| {
                    let x = (j as f64 - center).abs() / scale;
                    let w = if x < 1. {
                        (21. * x - 36.) * x * x + 16.
                    } else {
                        ((-7. * x + 36.) * x - 60.) * x + 32.
                    };
                    (j, w)
                })
                .collect();
            let sum: f64 = taps.iter().map(|(_, w)| w).sum();
            for (_, w) in &mut taps {
                *w /= sum;
            }
            taps
        })
        .collect()
}

fn resize(card: &[Pixel], width: usize, height: usize) -> Image {
    let horizontal = weights(width, HD_WIDTH);
    let vertical = weights(height, HD_HEIGHT);
    let mut rgba = Vec::with_capacity(HD_WIDTH * HD_HEIGHT * 4);
    // Filter the axis with less reduction first. The intermediate image
    // retains 16-bit sample precision, as in the approved previews.
    let horizontal_first = HD_WIDTH * height > HD_HEIGHT * width;
    let (first, second, outer) = if horizontal_first {
        (&horizontal, &vertical, height)
    } else {
        (&vertical, &horizontal, width)
    };
    let mut temp = vec![[0u16; 3]; outer * first.len()];
    for a in 0..outer {
        for (i, taps) in first.iter().enumerate() {
            let mut sum = [0.; 3];
            for &(b, w) in taps {
                let p = card[if horizontal_first { a * width + b } else { b * width + a }];
                for k in 0..3 {
                    sum[k] += p[k] as f64 * w;
                }
            }
            temp[a * first.len() + i] = sum.map(|v| (v * 257.).round() as u16);
        }
    }
    for y in 0..HD_HEIGHT {
        for x in 0..HD_WIDTH {
            let (i, j) = if horizontal_first { (x, y) } else { (y, x) };
            let mut sum = [0.; 3];
            for &(b, w) in &second[j] {
                let p = temp[b * first.len() + i];
                for k in 0..3 {
                    sum[k] += p[k] as f64 * w;
                }
            }
            // Match the preview's truncation when reducing 16-bit samples to 8 bits.
            rgba.extend(sum.map(|v| (v.round() / 257.) as u8));
            rgba.push(255);
        }
    }
    Image {
        width: HD_WIDTH as u32,
        height: HD_HEIGHT as u32,
        rgba,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.write_header().unwrap().write_image_data(rgb).unwrap();
        bytes
    }

    #[test]
    fn reject_invalid_pages_and_thumbnails() {
        assert!(render_page(b"bad", "duo").is_none());
        assert!(render_page(&png(1, 1, &[0; 3]), "prixpowr").is_none());
    }

    #[test]
    fn standalone_and_patch_card_crops_exclude_borders_and_footer() {
        for (key, x, y, w, h) in [
            ("bass", 403, 64, 1112, 952),
            ("punk", 405, 64, 1108, 952),
            ("bassgs", 405, 64, 1108, 952),
            ("leadraid", 569, 319, 808, 626),
            ("chaoslrd", 577, 318, 784, 630),
        ] {
            let mut page = vec![0; 1920 * 1080 * 3];
            for row in y..y + h {
                let start = if y > 300 && (910..944).contains(&row) { 932 } else { x };
                page[(1920 * row + start) * 3..(1920 * row + x + w) * 3].fill(200);
            }
            let image = render_page(&png(1920, 1080, &page), key).unwrap();
            assert_eq!((image.width, image.height), (512, 432));
            assert!(image.rgba.chunks_exact(4).all(|p| p == [200, 200, 200, 255]), "{key}");
        }
    }

    #[test]
    fn leadraid_repeats_the_glove_ridge_below_the_thumb_only() {
        let mut card = vec![[52, 39, 49, 255]; 808 * 626];
        let index = |x: usize, y: usize| (y - 319) * 808 + x - 569;
        let highlight = [118, 109, 104, 255];
        for y in 884..=889 {
            for x in 621..=626 {
                card[index(x, y)] = highlight;
            }
        }
        let cuff = [230, 25, 30, 255];
        card[index(668, 909)..index(686, 909)].fill(cuff);
        bridge_caption(&mut card, 569, 319, 808, "leadraid");
        assert_eq!(card[index(640, 917)], highlight);
        assert_eq!(card[index(640, 928)], [52, 39, 49, 255]);
        assert_eq!(card[index(682, 917)], cuff);
        assert_eq!(card[index(624, 885)], highlight);
    }

    #[test]
    fn remove_the_frame_and_leave_one_gba_row_above_the_helmet() {
        // Bright green stands for the frame and its clipped corners.
        for (key, left, top, cuts) in [("duo", 625, 340, [15, 17, 19, 19]), ("prixpowr", 628, 342, [17, 18, 19, 19])] {
            let mut page = [0, 255, 0].repeat(1920 * 1080);
            for y in 0..HEIGHT {
                for x in 0..WIDTH {
                    let corner = usize::from(x >= WIDTH / 2) + 2 * usize::from(y >= HEIGHT / 2);
                    if x.min(WIDTH - 1 - x) + y.min(HEIGHT - 1 - y) >= cuts[corner] {
                        let i = ((top + y) * 1920 + left + x) * 3;
                        page[i..i + 3].copy_from_slice(&[242, 174, 203]);
                    }
                }
            }
            let image = render_page(&png(1920, 1080, &page), key).unwrap();
            assert_eq!((image.width, image.height), (512, 432));
            assert!(image.rgba.chunks_exact(4).all(|p| p[1] <= p[2] && p[3] == 255));
            let rim = image
                .rgba
                .chunks_exact(512 * 4)
                .position(|row| row[242 * 4..322 * 4].chunks_exact(4).any(|p| p[2].saturating_sub(p[0]) > 52));
            assert_eq!(rim, (key == "prixpowr").then_some(9));
        }
    }
}
