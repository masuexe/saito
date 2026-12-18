//! Dark Sword uses the same blade and hilt as Vol. 2's Sword. Work in the
//! cropped card's pixel coordinates and sRGB palette, before any UI scaling.
//! The light and smoke come from the blade mask and deterministic noise.
use crate::pictures::{HD_CHIP_ART_CROP_HEIGHT, Image};

const W: usize = 512;
const H: usize = HD_CHIP_ART_CROP_HEIGHT as usize;
type Color = [f32; 3];

pub(super) fn render(sword: &Image) -> Option<Image> {
    if (sword.width, sword.height) != (W as u32, H as u32) || sword.rgba.len() != W * H * 4 {
        return None;
    }
    let (src, _) = sword.rgba.as_chunks::<4>();
    let mut coverage = vec![0.; W * H];
    let mut blade = vec![0.; W * H];
    let mut paint = vec![[0.; 3]; W * H];

    // Separate the cool colors of the sword and the hilt's black ink from the warm background.
    for (i, &[r, g, b, _]) in src.iter().enumerate() {
        let [r, g, b] = [r, g, b].map(f32::from);
        let x = i % W;
        let y = i / W;
        if !(14..=499).contains(&x) || !(77..=357).contains(&y) {
            continue;
        }
        let axis = (y as f32 - 220.) + 0.51 * (x as f32 - 250.);
        if axis.abs() > 86. {
            continue;
        }
        if r < g - 3. || r < b - 3. || (r < 60. && g < 60. && b < 60. && x > 277 && y < 267) {
            coverage[i] = 1.;
            let housing = x > 405 || y < 155 || (x > 398 && y > 200);
            if housing && b < 153. && g < 135. {
                let cap = if x > 450 && y < 151 {
                    218.
                } else if g > 0.48 * b {
                    202.
                } else {
                    154.
                };
                let gray = if cap > 180. { 0x464754 } else { 0x383742 };
                paint[i] = mix(rgb(0xce1a76), rgb(gray), smooth(b / cap));
            } else {
                paint[i] = recolor([r, g, b]);
            }
            if g > 155. && x < 390 {
                blade[i] = 1.;
            }
        }
    }

    if !blade.contains(&1.) {
        return None;
    }

    // Restore partly covered edge pixels without letting the new rim grow into the background.
    for i in W..W * (H - 1) {
        if coverage[i] != 0. {
            continue;
        }
        let [r, g, b, _] = src[i].map(f32::from);
        if r < 248. && [i - 1, i + 1, i - W, i + W].iter().any(|&j| coverage[j] == 1.) {
            paint[i] = rgb(0xe02287);
            coverage[i] = if g > r * 0.52 && b > r * 0.25 {
                (1. - r / 255.).clamp(0., 0.999)
            } else {
                0.
            };
        }
    }

    // Keep the thin pink seams on the hilt visible after downsampling.
    let ink = |p: &Color| smooth((p[0] - p[1] - 12.) / 120.);
    let mut scratch: Vec<_> = paint.iter().map(ink).collect();
    for i in W..W * (H - 1) {
        if coverage[i] >= 0.999 && i % W > 284 && i / W < 268 && src[i][2] < 225 {
            let near = [i - 1, i + 1, i - W, i + W].into_iter().map(|j| scratch[j]).fold(0.0f32, f32::max);
            paint[i] = mix(paint[i], rgb(0xe61880), 0.25 * near * (1. - scratch[i]));
        }
    }

    let mut halo = coverage.clone();
    blur(&mut halo, &mut scratch, 10);
    blur(&mut blade, &mut scratch, 27);
    let mut rgba = Vec::with_capacity(W * H * 4);
    for (i, mut pixel) in paint.into_iter().enumerate() {
        if coverage[i] < 1. {
            let bg = background((i % W) as f32, (i / W) as f32, halo[i], blade[i]);
            pixel = mix(bg, pixel, coverage[i]);
        }
        rgba.extend(pixel.map(|v| v.round() as u8));
        rgba.push(255);
    }
    Some(Image {
        width: sword.width,
        height: sword.height,
        rgba,
    })
}

fn rgb(c: u32) -> Color {
    [(c >> 16) as f32, ((c >> 8) & 255) as f32, (c & 255) as f32]
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0., 1.))
}

fn diff(a: Color, b: Color) -> Color {
    std::array::from_fn(|i| a[i] - b[i])
}

fn dot(a: Color, b: Color) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn smooth(t: f32) -> f32 {
    let v = t.clamp(0., 1.);
    v * v * (3. - 2. * v)
}

fn hash(x: i32, y: i32) -> f32 {
    let v = (x as u32).wrapping_mul(0xa511e9b3) ^ (y as u32).wrapping_mul(0x9e3779b9);
    let v = (v ^ (v >> 16)).wrapping_mul(0x7feb352d);
    let v = (v ^ (v >> 15)).wrapping_mul(0x846ca68b);
    (v ^ (v >> 16)) as f32 / 2147483648. - 1.
}

fn noise(x: f32, y: f32) -> f32 {
    let u = x.floor() as i32;
    let v = y.floor() as i32;
    let fx = smooth(x - u as f32);
    let fy = smooth(y - v as f32);
    let row = |i| hash(u, i) * (1. - fx) + hash(u + 1, i) * fx;
    row(v) * (1. - fy) + row(v + 1) * fy
}

fn clouds(mut x: f32, mut y: f32) -> f32 {
    let mut f = 0.;
    let mut a = 0.7;
    for _ in 0..7 {
        f += a * noise(x, y);
        (x, y) = (1.65 * x + 1.19 * y + 30.26, 1.65 * y - 1.19 * x + 11.7);
        a *= 0.63;
    }
    f
}

// Separate the blade and the housing, including the ink and the narrow reflective strips.
// For antialiased edges we interpolate between anchors in the source palette.
const INK: [(u32, u32); 17] = [
    (0x7afbcf, 0xffafdd),
    (0xd7f7ff, 0xffefe6),
    (0xf1ffd6, 0xfffffa),
    (0x00bad0, 0xe11c87),
    (0x00b7d0, 0xdc1b82),
    (0x37aed1, 0xd62784),
    (0x003f9e, 0x383742),
    (0x0070d3, 0x464754),
    (0x3969f5, 0x505161),
    (0x001cc4, 0x2c2b36),
    (0x000000, 0xce1a76),
    (0x8badd5, 0x666676),
    (0x2e3561, 0x211f27),
    (0x121844, 0x141319),
    (0x60697f, 0x39373e),
    (0x74fbcc, 0xffafdd),
    (0x81ffcf, 0xffb1de),
];

fn recolor(p: Color) -> Color {
    let mut error = f32::MAX;
    let mut best = [0.; 3];
    for (i, &(a, target)) in INK.iter().enumerate() {
        let from = rgb(a);
        let delta = diff(p, from);
        let d = dot(delta, delta);
        if d <= 2.0 {
            return rgb(target);
        }
        if d < error {
            error = d;
            best = rgb(target);
        }
        // Penalize long spans so edge pixels favor nearby pairs of colors.
        for &(b, to) in &INK[..i] {
            let axis = diff(rgb(b), from);
            let t = dot(delta, axis) / dot(axis, axis);
            if !(0.0..1.0).contains(&t) {
                continue;
            }
            let e = diff(p, mix(from, rgb(b), t));
            let cost = dot(e, e) + 0.003 * dot(axis, axis) * t * (1. - t);
            if cost < error {
                error = cost;
                best = mix(rgb(target), rgb(to), t);
            }
        }
    }
    best
}

// Three box passes approximate a soft glow. Each row uses a sliding sum.
fn blur(a: &mut [f32], buf: &mut [f32], radius: usize) {
    for _ in 0..3 {
        for (stride, length, lines) in [(1, W, H), (W, H, W)] {
            let (src, dst) = if stride == 1 { (&a[..], &mut buf[..]) } else { (&buf[..], &mut a[..]) };
            for row in 0..lines {
                let base = if stride == 1 { row * W } else { row };
                let get = |x| src[base + x * stride];
                let mut sum = (0..radius).map(get).sum::<f32>();
                for x in 0..length {
                    if x + radius < length {
                        sum += get(x + radius);
                    }
                    if x > radius {
                        sum -= get(x - radius - 1);
                    }
                    dst[base + x * stride] = sum / (2 * radius + 1) as f32;
                }
            }
        }
    }
}

// Align the smoke, rays and beveled corners with the diagonal of the original card.
fn background(x: f32, y: f32, halo: f32, light: f32) -> Color {
    let dx = x - 226.;
    let dy = y - 220.;
    let u = (0.89 * dx - 0.46 * dy) / 169.;
    let v = (0.46 * dx + 0.89 * dy) / 123.;
    let fog = clouds(x / 39. + 13., y / 39. - 23.);
    let intensity = 0.51 + 0.43 * fog;
    let dark = mix(rgb(0x20151d), rgb(0x755859), intensity * 1.9);
    let mist = mix(dark, rgb(0xcbaaaa), (intensity - 0.52) * 1.85);
    let rays = noise(u * 24. / (v.abs() + 0.48), v * 0.75);
    let glow = (-u * u - v * v).exp() * (1.28 + 0.11 * rays + 0.18 * fog);
    let pink = mix(mist, rgb(0xf778df), glow);
    let core = mix(pink, rgb(0xffedfc), glow * glow * 0.21 + light * 1.02);
    let lit = mix(core, rgb(0xfffaff), halo * 1.53);
    let dist = (y + 0.18 * x - 60.).min((y + 0.72 * x - 668.) * (-0.81));
    let bevel = mix(rgb(0x192327), rgb(0x76818c), ((dist / 17.).min(0.)).exp());
    let merged = mix(bevel, lit, smooth((dist + 6.) / 12.));
    mix(merged, rgb(0xcecee3), 0.67 * (-dist.abs() / 8.).exp())
}
