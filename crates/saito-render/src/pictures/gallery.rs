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
        "beastout-gregar" => Some((833, 423, 250, 212)),
        "beastout-falzar" => Some((881, 431, 284, 240)),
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

// Map contours across the EXE5 footer. LeadRaid has usable artwork
// between the letters, including a short piece of the knuckle outline.
fn bridge_caption(card: &mut [Pixel], left: usize, top: usize, width: usize, key: &str) {
    let raid = key == "leadraid";
    let index = |x: usize, y: usize| (y - top) * width + x - left;
    let mask = raid.then(|| leadraid_mask(card, index));
    let edges: &[(usize, usize)] = if raid {
        &[
            (661, 663),
            (666, 674),
            (669, 677),
            (669, 689),
            (684, 694),
            (689, 707),
            (715, 716),
            (720, 720),
            (734, 734),
            (750, 791),
            (755, 804),
            (831, 846),
            (861, 846),
            (913, 876),
            (918, 912),
            (919, 917),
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
    let bottom = if raid { 938 } else { 944 };
    for y in 910..bottom {
        let t = (y - 909) as f64 / (bottom - 909) as f64;
        let at = |(a, b): (usize, usize)| {
            let f = match (raid, b) {
                // The red cuff flares out below the Ls. The white gap
                // closes more abruptly beneath the R, at the elbow.
                (true, 674 | 677) => t * (0.42 + 0.58 * t),
                (true, 846) => (t * 6.).min(1.),
                (true, 707) => 0.62 * t + 0.38 * smooth(t, 0.88, 1.),
                (true, 791) => (t * 1.32).min(1.),
                (true, 876) => t * (0.63 + 0.37 * t),
                _ => t,
            };
            a as f64 + f * (b as f64 - a as f64)
        };
        let sample = |card: &[Pixel], x: f64, row: usize| {
            let i = index(x.floor() as usize, row);
            mix(color(card[i]), color(card[i + 1]), x.fract())
        };
        if let Some(mask) = &mask {
            for x in left..at(edges[0]).ceil() as usize {
                if mask[index(x, y)] {
                    card[index(x, y)] = pixel(leadraid_fist(x as f64, y, |sx, sy| sample(card, sx, sy)));
                }
            }
        }
        for pair in edges.windows(2) {
            let (start, end) = (at(pair[0]), at(pair[1]));
            for x in start.ceil() as usize..end.ceil() as usize {
                if mask.as_ref().is_some_and(|mask| !mask[index(x, y)]) {
                    continue;
                }
                let u = (x as f64 - start) / (end - start);
                let sx = |a: usize, b: usize| a as f64 + (b - a) as f64 * u;
                let a = sample(card, sx(pair[0].0, pair[1].0), 909);
                let b = sample(card, sx(pair[0].1, pair[1].1), bottom);
                // Keep the two shades of red separate along the cuff.
                let blend = match (raid, pair[0].1) {
                    (true, 677) => 1.,
                    (true, 689) => 0.,
                    (true, 694 | 707) => smooth(t, 0.81, 1.),
                    (true, 791) => smooth(t, 0.72, 1.),
                    _ => t,
                };
                card[index(x, y)] = pixel(mix(a, b, blend));
            }
        }
    }
    if let Some(mask) = mask {
        // Smooth the joins from both sides, keeping all original pixels fixed.
        for y in 910..bottom {
            for x in left..932 {
                let i = index(x, y);
                if mask[i] {
                    let adjacent = [i - width, i + width, i + 1, if x == left { i } else { i - 1 }];
                    for k in 0..3 {
                        let sum = adjacent.iter().map(|&j| u16::from(card[j][k])).sum::<u16>();
                        card[i][k] = ((sum + 4 * u16::from(card[i][k]) + 4) / 8) as u8;
                    }
                }
            }
        }
    }
}

// White type with a dark stroke covers only part of the lower-left corner.
// Include the antialiased stroke, leaving visible artwork in the gaps.
fn leadraid_mask(card: &[Pixel], index: impl Fn(usize, usize) -> usize) -> Vec<bool> {
    let mut mask = vec![false; card.len()];
    for y in 913usize..=934 {
        for x in 569usize..=927 {
            let [r, g, b, _] = card[index(x, y)];
            // The white gap between the red cuff and the chest is not lettering.
            if (689..=696).contains(&x) || r.min(g).min(b) < 128 || r.max(g).max(b) - r.min(g).min(b) > 9 {
                continue;
            }
            for v in (y - 4).max(910)..=(y + 4).min(937) {
                for u in (x - 4).max(569)..=x + 4 {
                    let d2 = u.abs_diff(x).pow(2) + v.abs_diff(y).pow(2);
                    if d2 <= 13 || (d2 <= 17 && !(914..=927).contains(&v)) {
                        mask[index(u, v)] = true;
                    }
                }
            }
        }
    }
    // The first vertical stroke extends past the left edge of the crop.
    if mask[index(569, 915)] && mask[index(569, 932)] {
        for y in 915..=932 {
            mask[index(569, y)..index(571, y)].fill(true);
        }
    }
    mask
}

// The lower profile gives the direction and width of each finger seam.
// Continue the two halves of the knuckle up to the ridge between 5 and A.
fn leadraid_fist(x: f64, y: usize, sample: impl Fn(f64, usize) -> Color) -> Color {
    let dy = (y - 909) as f64;
    let t = dy / 29.;
    let base = mix(sample(610., 909), sample(632., 938), t);
    if x < 600. {
        // The seam exits the left edge just below the gap inside the D.
        let u = x + (1.46 + 0.017 * dy) * dy;
        return mix(sample(u.min(605.), 909), sample(x, 938), t * smooth(u, 592., 600.));
    }
    let above = mix(sample((x - 0.23 * dy).min(643.), 909), base, smooth(x, 643., 645.));
    if y <= 915 {
        return above;
    }
    let h = (938 - y) as f64;
    let right = 658. - 0.47 * h - 0.014 * h * h;
    // Run the lower diagonal straight to the junction at (639, 917).
    let left = 611. + 1.325 * h;
    let side = sample((658. + (x - right) * (1. - 0.15 * smooth(h, 6., 14.))).clamp(649., 663.), 938);
    let ridge = sample((611. + x - left).clamp(602., 622.), 938);
    let join = (right + left) / 2.;
    let finger = mix(ridge, side, smooth(x, join - 1., join + 3.));
    let tone = sample(632., 938);
    let finger = std::array::from_fn(|i| finger[i] + base[i] - tone[i]);
    let tip = smooth(h, 19., 21.) * smooth(x, 636., 641.) * smooth(x, 644., 642.);
    let edge = mix(finger, sample(642., 909), tip);
    mix(above, edge, smooth(y as f64, 915., 917.))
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
            // Shift the gallery's edge profiles along the two bevel slopes.
            // Ease the join into the original row while keeping the one-row GBA gap.
            let rise = y + 0.7 * smooth(-y, 0., 6.);
            let u = (x + rise / 0.19).max(311.);
            let v = (x - rise / 0.69).min(404.);
            let sample = |s: f64| mix(color(first[s.floor() as usize]), color(first[s.ceil() as usize]), s.fract());
            let edge = mix(sample(u), sample(v), smooth(x, 377., 381.));
            let alpha = smooth(u, 311., 332.) * smooth(v, 400., 392.) * smooth(y, -11., -6.);
            pixel(mix(bg, edge, alpha))
        } else {
            pixel(bg)
        };
    }
}

// Mitchell-Netravali (B = C = 1/3), evaluated at pixel centers. Truncate
// and normalize each footprint at the image boundary, never sampling the frame.
fn weights(input: usize, output: usize) -> Vec<Vec<(usize, f64)>> {
    let scale = input as f64 / output as f64;
    let support = scale.max(1.0);
    (0..output)
        .map(|i| {
            let center = (i as f64 + 0.5) * scale - 0.5;
            let start = (center - 2. * support).ceil().max(0.0) as usize;
            let end = ((center + 2. * support).floor() as isize + 1).clamp(0, input as isize) as usize;
            let mut taps: Vec<_> = (start..end)
                .map(|j| {
                    let x = (j as f64 - center).abs() / support;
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
            ("beastout-gregar", 833, 423, 250, 212),
            ("beastout-falzar", 881, 431, 284, 240),
        ] {
            let mut page = vec![0; 1920 * 1080 * 3];
            for row in y..y + h {
                let start = if key == "chaoslrd" && (910..944).contains(&row) { 932 } else { x };
                page[(1920 * row + start) * 3..(1920 * row + x + w) * 3].fill(200);
                if key == "leadraid" && (914..=933).contains(&row) {
                    page[(1920 * row + 627) * 3..(1920 * row + 634) * 3].fill(30);
                    page[(1920 * row + 629) * 3..(1920 * row + 632) * 3].fill(255);
                }
            }
            let image = render_page(&png(1920, 1080, &page), key).unwrap();
            assert_eq!((image.width, image.height), (512, 432));
            assert!(image.rgba.chunks_exact(4).all(|p| p == [200, 200, 200, 255]), "{key}");
        }
    }

    #[test]
    fn upscaling_gallery_crops_interpolates_smoothly() {
        let mut ramp = vec![[0, 0, 0, 255]; 250 * 212];
        for y in 0..212 {
            for x in 0..250 {
                let v = (x * 255 / 249) as u8;
                ramp[y * 250 + x] = [v, v, v, 255];
            }
        }
        let out = resize(&ramp, 250, 212);
        assert_eq!((out.width, out.height), (512, 432));
        let row = &out.rgba[216 * 512 * 4..217 * 512 * 4];
        let mut diffs = 0usize;
        for pair in row.chunks_exact(4).collect::<Vec<_>>().windows(2) {
            assert_eq!(pair[0][3], 255);
            assert!(pair[1][0] >= pair[0][0], "monotonic ramp: {} -> {}", pair[0][0], pair[1][0]);
            assert!(pair[1][0] - pair[0][0] <= 2, "no staircasing jump: {} -> {}", pair[0][0], pair[1][0]);
            if pair[1][0] > pair[0][0] {
                diffs += 1;
            }
        }
        assert!(diffs >= 200, "smoothly interpolated across output width (steps={diffs})");
    }

    #[test]
    fn leadraid_preserves_thumb_and_artwork_between_letters() {
        let index = |x: usize, y: usize| (y - 319) * 808 + x - 569;
        let base = [52, 39, 49, 255];
        let mut card = vec![base; 808 * 626];
        let ink = [35, 24, 21, 255];
        for y in 914..=933 {
            for x in [636, 652, 665, 679] {
                card[index(x - 2, y)..=index(x + 2, y)].fill(ink);
                card[index(x, y)] = [255; 4];
            }
        }
        let highlight = [118, 109, 104, 255];
        card[index(645, 880)] = highlight;
        card[index(644, 922)] = highlight;
        card[index(672, 923)] = [230, 25, 30, 255];
        card[index(693, 919)] = [255; 4];
        let original = card.clone();
        let mask = leadraid_mask(&card, index);
        bridge_caption(&mut card, 569, 319, 808, "leadraid");
        for (x, y) in [(645, 880), (644, 922), (672, 923), (693, 919)] {
            assert!(!mask[index(x, y)]);
        }
        for (i, &masked) in mask.iter().enumerate() {
            if !masked {
                assert_eq!(card[i], original[i]);
            }
        }
        assert_eq!(card[index(652, 923)], base);
        assert_eq!(card[index(654, 923)], base);
    }

    #[test]
    fn leadraid_does_not_patch_an_unlettered_page() {
        let mut card = vec![[52, 39, 49, 255]; 808 * 626];
        card[(922 - 319) * 808] = [17, 13, 10, 255];
        let original = card.clone();
        bridge_caption(&mut card, 569, 319, 808, "leadraid");
        assert_eq!(card, original);
    }

    #[test]
    fn chaoslrd_keeps_the_gallery_hand_intact() {
        // Use a contrasting pattern around the glove and a flat footer so
        // the entire rendered picture must match a plain crop and resize.
        let mut page = [48, 27, 17].repeat(1920 * 1080);
        let mut crop = vec![[48, 27, 17, 255]; 784 * 630];
        for y in 735..810 {
            for x in 1120..1190 {
                let rgb = [x as u8, y as u8, (x + y) as u8];
                let i = (1920 * y + x) * 3;
                page[i..i + 3].copy_from_slice(&rgb);
                crop[(y - 318) * 784 + x - 577][..3].copy_from_slice(&rgb);
            }
        }
        let image = render_page(&png(1920, 1080, &page), "chaoslrd").unwrap();
        assert!(image == resize(&crop, 784, 630));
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
            if key == "prixpowr" {
                // The extension follows the blue bevel visible in the first intact row.
                for x in 330..400 {
                    let i = (1920 * top + left + x) * 3;
                    let strength = smooth(x as f64, 331., 355.) * smooth(x as f64, 394., 385.);
                    let rim = pixel(mix([242., 174., 203.], [43., 84., 164.], strength));
                    page[i..i + 3].copy_from_slice(&rim[..3]);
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
