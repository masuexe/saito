//! The two numeric cards need new lettering as well as palette changes.
//! Distances are in pixels of the cropped Collection picture.
use super::{Color, Image, amount, brightness, color, mix, paint, ramp, rgb, shade, smooth};

type Point = (f64, f64);

fn segment(x: f64, y: f64, (a, b): Point, (c, d): Point) -> f64 {
    let (dx, dy) = (c - a, d - b);
    let t = (((x - a) * dx + (y - b) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
    (x - a - dx * t).hypot(y - b - dy * t)
}

fn glow(d: f64) -> f64 {
    (-d.powi(2)).exp()
}

pub(super) fn recovery(p: Color, x: f64, y: f64) -> Color {
    let (x, y) = (x - 254., y - 163.);
    let d = x.hypot(y);
    let bg = ramp(
        brightness(p),
        &[
            (0., 0x232039),
            (135., 0x242943),
            (178., 0x333959),
            (199., 0x505272),
            (222., 0x7d6396),
            (235., 0x9673ae),
            (252., 0xb8b0d7),
            (255., 0xc4bbdd),
        ],
    );
    let bg = mix(bg, rgb(0xfffbff), smooth(p[2], 211., 253.));
    if d >= 151. {
        return bg;
    }

    // Redraw the medallion over the old value, keeping the original sky.
    let rim = shade(0x371f3c, 0xd999bd, smooth(-0.48 * x - y, 40., 166.));
    let gold = ramp(
        -0.52 * x - 0.87 * y,
        &[(-152., 0xee9bc4), (-128., 0xb3396b), (-60., 0xd55183), (0., 0x903e69), (68., 0xc34c7e), (109., 0xfb9ec4), (150., 0xfab3dc)],
    );
    let gold = mix(gold, rgb(0xffddf0), smooth(-x - y, 130., 215.) * 0.72);
    let mut ring = mix(rim, gold, smooth(d, 146., 144.7));
    let mut pink = ramp(y * 0.87 + x * 0.49, &[(-123., 0xff86cc), (-87., 0xe743a4), (82., 0xe23ba9), (123., 0xff78c3)]);
    // Two square corners joined by a narrow diagonal.
    let dark = (x - 53.).min(-y - 53.).max((-x - 53.).min(y - 53.));
    let seam = (2.7 - (x + y).abs() * std::f64::consts::FRAC_1_SQRT_2).min(55. - x.abs().max(y.abs()));
    pink = mix(pink, rgb(0xffb2de), 0.38 * glow((x + y - 5.3) / 2.35));
    pink = mix(pink, rgb(0x131a39), smooth(seam, -0.8, 0.8));
    pink = mix(pink, rgb(0x071932), smooth(dark, -0.75, 0.75));
    ring = mix(ring, rgb(0x482242), smooth(d, 121., 119.8));
    ring = mix(ring, pink, smooth(d, 119.5, 118.));
    ring = mix(ring, bg, smooth(d, 148.8, 150.6));

    // +1000, with rounded strokes and a soft outer glow.
    let plus = segment(x, y, (-104., 2.), (-76., 2.)).min(segment(x, y, (-90., -15.), (-90., 19.))) - 6.9;
    let one = segment(x, y, (-57., -57.), (-57., 56.)).min(segment(x, y, (-65., -54.), (-57., -57.))) - 7.8;
    let mut dist = plus.min(one);
    for cx in [-21., 27., 75.] {
        let dx = ((x - cx).abs() - 2.).max(0.) / 12.;
        let dy = (y.abs() - 38.).max(0.) / 18.;
        let q = (dx.powf(2.5) + dy.powf(2.5)).powf(0.4);
        dist = dist.min((q - 1.).abs() * 12. - 6.55);
    }
    ring = mix(ring, rgb(0xffcbe7), 0.69 * (-dist.max(0.) * 0.16).exp());
    mix(ring, rgb(0xfffefd), smooth(dist, 0.85, -0.85))
}

// A single perimeter keeps the lower leading edge continuous between the
// rounded tip and the first long ray. Close the path with the tip's arc.
fn burst() -> Vec<Point> {
    let mut path = vec![
        (19., 186.),
        (262., 13.),
        (167., 124.),
        (275., 70.),
        (201., 139.),
        (451., 70.),
        (262., 170.),
        (242., 188.),
        (540., 188.),
        (540., 244.),
        (220., 244.),
        (396., 342.),
        (229., 285.),
        (311., 374.),
        (202., 310.),
        (269., 420.),
        (118., 311.),
        (179., 397.),
        (19., 248.),
    ];
    for i in 1..=40 {
        let theta = (134.55 + 90.90 * f64::from(i) / 40.).to_radians();
        path.push((50. + 44. * theta.cos(), 217. + 44. * theta.sin()));
    }
    path.push(path[0]);
    path
}

fn silhouette(edges: &[(Point, Point)], x: f64, y: f64) -> f64 {
    let mut inside = false;
    let mut dist = 14_f64;
    for &((a, b), (u, v)) in edges {
        if (b > y) != (v > y) && x < (u - a) * (y - b) / (v - b) + a {
            inside = !inside;
        }
        if x <= a.max(u) + 14. && x >= a.min(u) - 14. {
            dist = dist.min(segment(x, y, (a, b), (u, v)));
        }
    }
    let d = if inside { dist } else { -dist };
    0.81 * smooth(d, -0.85, 0.85) + 0.19 * smooth(d, -13., 1.5)
}

fn question(x: i32, y: i32) -> bool {
    ((0..16).contains(&y) && x.abs() < 24.min(9 + y))
        || ((14..32).contains(&y) && (-24..-8).contains(&x))
        || ((14..37).contains(&y) && (8..24).contains(&x))
        || ((32..57).contains(&y) && (-8).max(40 - y) <= x && x < 24.min(72 - y))
        || (((49..63).contains(&y) || (72..88).contains(&y)) && (-8..8).contains(&x))
}

fn lettering(pixel: [u8; 4], x: f64, y: f64, bg: Color) -> Color {
    let ink = rgb(0x395aff);
    let white = rgb(0xd2d4f6);
    let dx = (x - 307.).abs();
    let dy = (y - 297.).abs();
    if (dx < 8. && dy <= 24.) || (dy < 8. && dx <= 24.) {
        return white;
    }
    let mut d = (dx - 39.).max(dy - 24.).min((dx - 24.).max(dy - 40.));
    for cx in [384, 460] {
        if question(x as i32 - cx, y as i32 - 253) {
            return white;
        }
        let dx = (x - f64::from(cx)).abs();
        d = d.min((dx - 40.).max(dy - 60.).max(dx + dy - 83.));
    }
    let out = mix(bg, rgb(0x473ce4), (-d.max(0.) / 6.).exp() * 0.54);
    let out = mix(out, ink, smooth(d, 0.6, -0.6));

    // Keep the ATTACK wordmark and its antialiased edge from Attack+10.
    if x > 16. && x < 442. && (93.0..235.).contains(&y) {
        let [r, g, b] = color(pixel);
        if (32.0..424.).contains(&x) && (109.0..229.).contains(&y) && pixel[..3] == [248, 248, 248] {
            return white;
        }
        if (360.0..408.).contains(&x) && (125.0..213.).contains(&y) && (r - b).abs() < 11. && ((g - 192.) - (r - 24.) * 0.25).abs() < 4. {
            return mix(ink, white, amount(r, 24., 248.));
        }
        if pixel[..3] == [24, 192, 32] {
            return ink;
        }
        return mix(out, ink, smooth(g - r.max(b), -12., 105.) * 0.74);
    }
    out
}

pub(super) fn attack(data: &[[u8; 4]]) -> Image {
    const ROWS: [i32; 26] =
        [0, 24, 50, 74, 95, 114, 132, 148, 162, 175, 187, 198, 208, 218, 228, 239, 251, 264, 278, 294, 311, 330, 351, 375, 401, 430];
    let path = burst();
    let mut edges = Vec::new();
    let mut row_distance = 0.;
    paint(|i, x, y| {
        if x == 0. {
            // Only edges within glow range can contribute to this scanline.
            edges.clear();
            for &[a, b] in path.array_windows() {
                if y <= a.1.max(b.1) + 14. && y >= a.1.min(b.1) - 14. {
                    edges.push((a, b));
                }
            }
            row_distance = ROWS.iter().map(|&row| (y - f64::from(row)).abs()).fold(f64::INFINITY, f64::min);
        }
        let spacing = 29. + 0.101 * (y - 216.).abs();
        let column = ((x - 253.) / spacing).round();
        let grid = row_distance.min((x - 253. - column * spacing).abs());
        let bg = shade(0x180050, 0x5226a1, smooth(grid, 2., 0.5));
        let beam = shade(0x944aef, 0xdc77e6, glow((y - 216.) / 14.) * smooth(x, 141., 255.));
        let beam = mix(beam, rgb(0xffc5fa), glow((x - 131.).hypot(y - 211.) / 64.));
        lettering(data[i], x, y, mix(bg, beam, silhouette(&edges, x, y)))
    })
}
