//! Reconstruct missing EXE5 Team Navi and EXE6 Link Navi own-chip pictures
//! from the player's local Legacy Collection Navi and SP artwork.
//!
//! Each own chip reuses its Navi chip's exact 56×48 GBA tiles under a gold or
//! warm-amber monochrome palette. Comparing the Collection's base and SP HD
//! pictures separates the foreground Navi from the background with sub-pixel
//! anti-aliasing, then maps each region along a convex, strictly monotone
//! projection and isotonic color ramp fitted to the cartridge's GBA palettes.
use super::Graphics;
use crate::compose::to_rgb;
use crate::pictures::{HD_CHIP_ART_CROP_HEIGHT, Image};
use saito_assets::{Bundle, CustomScreen, Palette, Tiles};

type Color = [f64; 3];

const WIDTH: usize = 512;
const HEIGHT: usize = HD_CHIP_ART_CROP_HEIGHT as usize;
const GBA_W: usize = 56;
const GBA_H: usize = 48;
const GBA_PIXELS: usize = CustomScreen::PICTURE_TILES * Tiles::TILE;

/// `(own_key, base_navi_key, sp_navi_key)` for EXE5 Team Navi and EXE6 Link
/// Navi own chips. Every entry is additionally gated by [`matches_bundle`] so
/// colliding keys in other games (such as EXE2/3/6 `stepswrd` or EXE6 unused
/// `numtrap`) never derive a Navi illustration.
pub(super) const CARDS: &[(&str, &str, &str)] = &[
    // EXE5 Team ProtoMan & Team Colonel own chips
    ("stepswrd", "protoman", "protomn-sp"),
    ("airforce", "gyroman", "gyroman-sp"),
    ("satelity", "serchman", "serchmn-sp"),
    ("napalm", "napalmmn", "naplmmn-sp"),
    ("nstackle", "magnetmn", "magntmn-sp"),
    ("meddycap", "meddy", "meddy-sp"),
    ("c-cannon", "colonel", "colonel-sp"),
    ("splitup", "shadoman", "shadomn-sp"),
    ("numtrap", "numbrman", "numbrmn-sp"),
    ("t-swing", "tmhwkman", "tmhwkmn-sp"),
    ("kcrusher", "knightmn", "knigtmn-sp"),
    ("s-melody", "toadman", "toadman-sp"),
    // EXE6 Link Navi & ProtoMan own chips
    ("heatpres", "heatman", "heatman-sp"),
    ("delecswd", "elecman", "elecman-sp"),
    ("rslash", "slashman", "slashmn-sp"),
    ("edeletbm", "eraseman", "erasemn-sp"),
    ("volcchrg", "chrgeman", "chrgemn-sp"),
    ("dripshwr", "spoutman", "spoutmn-sp"),
    ("etomahwk", "tmhkman", "tmhkman-sp"),
    ("ftornado", "tenguman", "tengumn-sp"),
    ("rc-brakr", "grndman", "grndman-sp"),
    ("dustbrk", "dustman", "dustman-sp"),
    ("stepswrd-protoman", "protoman", "protomn-sp"),
];

fn lookup(key: &str) -> Option<(&'static str, &'static str)> {
    CARDS.iter().find(|&&(own, _, _)| own == key).map(|&(_, base, sp)| (base, sp))
}

/// True only when this bundle's cartridge art for `key` actually shares its
/// exact 56×48 tiles with the paired Navi chip under a distinct palette.
pub(super) fn matches_bundle(bundle: &Bundle, key: &str) -> bool {
    let Some((base_key, sp_key)) = lookup(key) else {
        return false;
    };
    let (Some(own), Some(base), Some(_sp)) = (
        bundle.custom.chip_art(key),
        bundle.custom.chip_art(base_key),
        bundle.custom.chip_art(sp_key),
    ) else {
        return false;
    };
    own.picture.tiles.pixels.len() == GBA_PIXELS
        && own.picture.tiles == base.picture.tiles
        && own.picture.palette != base.picture.palette
}

pub(super) fn render(g: &Graphics<'_>, key: &str) -> Option<Image> {
    let (base_key, sp_key) = lookup(key)?;
    let (own_art, base_art, sp_art) = (g.chip_art(key)?, g.chip_art(base_key)?, g.chip_art(sp_key)?);
    if own_art.picture.tiles.pixels.len() != GBA_PIXELS
        || own_art.picture.tiles != base_art.picture.tiles
        || own_art.picture.palette == base_art.picture.palette
    {
        return None;
    }
    let hd_base = g.hd_chip_art(base_key)?;
    let hd_sp = g.hd_chip_art(sp_key)?;
    let base_px = pixels(&hd_base)?;
    let sp_px = pixels(&hd_sp)?;
    Some(recolor(
        base_px,
        sp_px,
        &own_art.picture.tiles,
        &base_art.picture.palette,
        &own_art.picture.palette,
        &sp_art.picture.palette,
    ))
}

fn pixels(image: &Image) -> Option<&[[u8; 4]]> {
    if image.width != WIDTH as u32 || image.height != HEIGHT as u32 || image.rgba.len() != WIDTH * HEIGHT * 4 {
        return None;
    }
    Some(image.rgba.as_chunks::<4>().0)
}

fn bgr555(c: u16) -> Color {
    let rgb = to_rgb(c);
    [((rgb >> 16) & 0xFF) as f64, ((rgb >> 8) & 0xFF) as f64, (rgb & 0xFF) as f64]
}

fn px_color([r, g, b, _]: [u8; 4]) -> Color {
    [r as f64, g as f64, b as f64]
}

fn luma([r, g, b]: Color) -> f64 {
    0.299 * r + 0.587 * g + 0.114 * b
}

fn dist3(a: Color, b: Color) -> f64 {
    let (dr, dg, db) = (a[0] - b[0], a[1] - b[1], a[2] - b[2]);
    (dr * dr + dg * dg + db * db).sqrt()
}

fn smoothstep(x: f64, a: f64, b: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Non-negative convex brightness projection `wr*r + wg*g + wb*b + wm*max(r,g,b)`.
#[derive(Clone, Copy)]
struct Proj {
    wr: f64,
    wg: f64,
    wb: f64,
    wm: f64,
}

impl Proj {
    fn eval(self, [r, g, b]: Color) -> f64 {
        let m = r.max(g).max(b);
        self.wr * r + self.wg * g + self.wb * b + self.wm * m
    }
}

/// Strictly monotone 1D gold/amber color curve over projected scalar `s ∈ [0, 255]`.
struct ToneMap {
    proj: Proj,
    stops: Vec<(f64, Color)>,
}

impl ToneMap {
    fn fit(pairs: &[(Color, Color)], weights: &[f64], ink: Color, hi: Color, optimize_proj: bool) -> Self {
        let proj = fit_proj(pairs, weights, optimize_proj);
        let mut pts: Vec<(f64, Color, f64)> = Vec::with_capacity(pairs.len() + 2);
        pts.push((0.0, ink, 4.0));
        for (&(src, dst), &w) in pairs.iter().zip(weights) {
            pts.push((proj.eval(src), dst, w.max(1.0)));
        }
        pts.push((255.0, hi, 3.0));
        pts.sort_by(|a, b| a.0.total_cmp(&b.0));

        // Merge nearby stops so gradients stay gentle while preserving endpoints.
        let mut merged: Vec<(f64, Color, f64)> = Vec::with_capacity(pts.len());
        let mut i = 0;
        while i < pts.len() {
            let mut j = i + 1;
            let mut ws = pts[i].2;
            let mut ss = pts[i].0 * ws;
            let mut sc = [pts[i].1[0] * ws, pts[i].1[1] * ws, pts[i].1[2] * ws];
            while j < pts.len()
                && pts[j].0 - pts[i].0 < 12.0
                && !(i == 0 && pts[j].0 > 8.0)
                && !(pts[j].0 >= 254.9 && pts[i].0 < 245.0)
            {
                let w = pts[j].2;
                ws += w;
                ss += pts[j].0 * w;
                for k in 0..3 {
                    sc[k] += pts[j].1[k] * w;
                }
                j += 1;
            }
            merged.push((ss / ws, [sc[0] / ws, sc[1] / ws, sc[2] / ws], ws));
            i = j;
        }

        let wvec: Vec<f64> = merged.iter().map(|p| p.2).collect();
        let mut ch = [
            merged.iter().map(|p| p.1[0]).collect::<Vec<_>>(),
            merged.iter().map(|p| p.1[1]).collect::<Vec<_>>(),
            merged.iter().map(|p| p.1[2]).collect::<Vec<_>>(),
        ];
        for c in &mut ch {
            isotonic_pav(c, &wvec);
        }

        let mut stops: Vec<(f64, Color)> = merged
            .iter()
            .enumerate()
            .map(|(idx, p)| (p.0, [ch[0][idx], ch[1][idx], ch[2][idx]]))
            .collect();
        if stops.first().is_none_or(|s| s.0 > 0.0) {
            stops.insert(0, (0.0, ink));
        }
        if stops.last().is_none_or(|s| s.0 < 255.0) {
            stops.push((255.0, hi));
        }
        Self { proj, stops }
    }

    fn eval(&self, c: Color) -> Color {
        let s = self.proj.eval(c).clamp(0.0, 255.0);
        if s <= self.stops[0].0 {
            return self.stops[0].1;
        }
        let last = self.stops.len() - 1;
        if s >= self.stops[last].0 {
            return self.stops[last].1;
        }
        for pair in self.stops.windows(2) {
            if s <= pair[1].0 {
                let t = (s - pair[0].0) / (pair[1].0 - pair[0].0).max(1e-6);
                return std::array::from_fn(|k| pair[0].1[k] + (pair[1].1[k] - pair[0].1[k]) * t);
            }
        }
        self.stops[last].1
    }
}

fn fit_proj(pairs: &[(Color, Color)], weights: &[f64], optimize: bool) -> Proj {
    let default = Proj { wr: 0.25, wg: 0.45, wb: 0.15, wm: 0.15 };
    if optimize && pairs.len() >= 4 {
        let mut best_loss = f64::INFINITY;
        let mut best = default;
        let sw: f64 = weights.iter().sum();
        if sw <= 0.0 {
            return default;
        }
        let ys: Vec<f64> = pairs.iter().map(|&(_, dst)| luma(dst)).collect();
        let my = pairs.iter().zip(weights).map(|(&(_, dst), &w)| w * luma(dst)).sum::<f64>() / sw;
        for ir in 1..=16 {
            for ig in 1..=17 - ir {
                for ib in 0..=18 - ir - ig {
                    let im = 20 - ir - ig - ib;
                    if im < 0 {
                        continue;
                    }
                    let p = Proj {
                        wr: ir as f64 * 0.05,
                        wg: ig as f64 * 0.05,
                        wb: ib as f64 * 0.05,
                        wm: im as f64 * 0.05,
                    };
                    let xs: Vec<f64> = pairs.iter().map(|&(src, _)| p.eval(src)).collect();
                    let mx = xs.iter().zip(weights).map(|(&x, &w)| w * x).sum::<f64>() / sw;
                    let (mut cov, mut varx) = (0.0, 0.0);
                    for i in 0..pairs.len() {
                        let dx = xs[i] - mx;
                        let dy = ys[i] - my;
                        cov += weights[i] * dx * dy;
                        varx += weights[i] * dx * dx;
                    }
                    let slope = if varx > 1e-6 { (cov / varx).max(0.3) } else { 1.0 };
                    let intercept = my - slope * mx;
                    let mut loss = 0.0;
                    for i in 0..pairs.len() {
                        let pred = (intercept + slope * xs[i]).clamp(0.0, 255.0);
                        let e = pred - ys[i];
                        loss += weights[i] * e * e;
                    }
                    loss /= sw;
                    let mut inv_pen = 0.0;
                    for i in 0..pairs.len() {
                        for j in i + 1..pairs.len() {
                            if (xs[i] - xs[j]) * (ys[i] - ys[j]) < 0.0 {
                                inv_pen += (ys[i] - ys[j]).abs() * (weights[i] * weights[j]).sqrt() / sw;
                            }
                        }
                    }
                    let prior = 120.0
                        * ((p.wr - 0.28).powi(2)
                            + (p.wg - 0.44).powi(2)
                            + (p.wb - 0.13).powi(2)
                            + (p.wm - 0.15).powi(2));
                    let total = loss + 35.0 * inv_pen + prior;
                    if total < best_loss {
                        best_loss = total;
                        best = p;
                    }
                }
            }
        }
        return best;
    }
    if pairs.len() >= 2 {
        let presets = [
            Proj { wr: 0.30, wg: 0.58, wb: 0.12, wm: 0.00 },
            Proj { wr: 0.25, wg: 0.40, wb: 0.15, wm: 0.20 },
            Proj { wr: 0.15, wg: 0.15, wb: 0.10, wm: 0.60 },
            Proj { wr: 0.33, wg: 0.34, wb: 0.33, wm: 0.00 },
        ];
        let mut best_loss = f64::INFINITY;
        let mut best = default;
        for p in presets {
            let mut inv = 0.0;
            for i in 0..pairs.len() {
                for j in i + 1..pairs.len() {
                    let dx = p.eval(pairs[i].0) - p.eval(pairs[j].0);
                    let dy = luma(pairs[i].1) - luma(pairs[j].1);
                    if dx * dy < 0.0 {
                        inv += dy.abs();
                    }
                }
            }
            if inv < best_loss {
                best_loss = inv;
                best = p;
            }
        }
        return best;
    }
    default
}

/// Pool Adjacent Violators isotonic regression ensuring non-decreasing output.
fn isotonic_pav(y: &mut [f64], w: &[f64]) {
    struct Block {
        l: usize,
        r: usize,
        val: f64,
        wt: f64,
    }
    let mut stack: Vec<Block> = Vec::with_capacity(y.len());
    for i in 0..y.len() {
        stack.push(Block { l: i, r: i, val: y[i], wt: w[i] });
        while stack.len() >= 2 && stack[stack.len() - 2].val > stack[stack.len() - 1].val {
            let b = stack.pop().unwrap();
            let a = stack.last_mut().unwrap();
            a.val = (a.val * a.wt + b.val * b.wt) / (a.wt + b.wt);
            a.wt += b.wt;
            a.r = b.r;
        }
    }
    for blk in stack {
        y[blk.l..=blk.r].fill(blk.val);
    }
}

fn recolor(
    hd_base: &[[u8; 4]],
    hd_sp: &[[u8; 4]],
    tiles: &Tiles,
    pal_base: &Palette,
    pal_own: &Palette,
    pal_sp: &Palette,
) -> Image {
    let base_rgb: [Color; 16] = std::array::from_fn(|i| bgr555(pal_base[i]));
    let own_rgb: [Color; 16] = std::array::from_fn(|i| bgr555(pal_own[i]));
    let sp_rgb: [Color; 16] = std::array::from_fn(|i| bgr555(pal_sp[i]));

    // Measure each GBA palette index's usage count and average HD base-vs-SP
    // difference at its corresponding screen locations to separate FG vs BG.
    let mut counts = [0u32; 16];
    let mut diff_sum = [0.0f64; 16];
    for t in 0..CustomScreen::PICTURE_TILES {
        let Some(tile) = tiles.get(t) else { continue };
        let (tx, ty) = ((t % 7) * 8, (t / 7) * 8);
        for (i, &p) in tile.iter().enumerate() {
            let k = p as usize;
            if k == 0 || k >= 16 {
                continue;
            }
            let (gx, gy) = (tx + i % 8, ty + i / 8);
            let hx = (((gx as f64 + 0.5) * WIDTH as f64 / GBA_W as f64) as usize).min(WIDTH - 1);
            let hy = (((gy as f64 + 0.5) * HEIGHT as f64 / GBA_H as f64) as usize).min(HEIGHT - 1);
            let hi = hy * WIDTH + hx;
            counts[k] += 1;
            diff_sum[k] += dist3(px_color(hd_base[hi]), px_color(hd_sp[hi]));
        }
    }

    let mut fg_pairs = Vec::new();
    let mut bg_pairs = Vec::new();
    let mut fg_w = Vec::new();
    let mut bg_w = Vec::new();
    let mut fg_darkest = [255.0; 3];
    let mut fg_brightest = [0.0; 3];
    let mut bg_darkest = [255.0; 3];
    let mut bg_brightest = [0.0; 3];

    for k in 1..16 {
        if counts[k] == 0 {
            continue;
        }
        let avg_hd_diff = diff_sum[k] / counts[k] as f64;
        let pal_sp_diff = dist3(base_rgb[k], sp_rgb[k]);
        let is_bg = avg_hd_diff > 28.0 && pal_sp_diff > 18.0;
        let wt = (counts[k] as f64).sqrt();
        if is_bg {
            bg_pairs.push((base_rgb[k], own_rgb[k]));
            bg_w.push(wt);
            if luma(own_rgb[k]) < luma(bg_darkest) {
                bg_darkest = own_rgb[k];
            }
            if luma(own_rgb[k]) > luma(bg_brightest) {
                bg_brightest = own_rgb[k];
            }
        } else {
            fg_pairs.push((base_rgb[k], own_rgb[k]));
            fg_w.push(wt);
            if luma(own_rgb[k]) < luma(fg_darkest) {
                fg_darkest = own_rgb[k];
            }
            if luma(own_rgb[k]) > luma(fg_brightest) {
                fg_brightest = own_rgb[k];
            }
        }
    }

    // Warm olive-brown ink anchor for crisp vector outlines in the HD artwork.
    let mut fg_ink = [fg_darkest[0] * 0.62, fg_darkest[1] * 0.56, fg_darkest[2] * 0.45];
    let ink_y = luma(fg_ink);
    if ink_y > 46.0 {
        let sc = 46.0 / ink_y;
        fg_ink = fg_ink.map(|v| v * sc);
    } else if ink_y < 26.0 {
        let sc = 26.0 / ink_y.max(1.0);
        fg_ink = fg_ink.map(|v| (v * sc).min(255.0));
    }
    let fg_hi = if luma(fg_brightest) < 235.0 {
        [255.0, 255.0, fg_brightest[2].max(150.0)]
    } else {
        fg_brightest
    };
    let fg_map = ToneMap::fit(&fg_pairs, &fg_w, fg_ink, fg_hi, true);

    let bg_map = (!bg_pairs.is_empty()).then(|| {
        let bg_ink = [bg_darkest[0] * 0.78, bg_darkest[1] * 0.74, bg_darkest[2] * 0.55];
        let bg_hi = if luma(bg_brightest) < 235.0 {
            [255.0, 255.0, bg_brightest[2].max(130.0)]
        } else {
            bg_brightest
        };
        ToneMap::fit(&bg_pairs, &bg_w, bg_ink, bg_hi, false)
    });

    // Adaptive anti-aliased transition threshold from the 25th percentile of
    // non-trivial HD base-vs-SP pixel differences.
    let bg_hi_thr = if bg_map.is_some() {
        let mut diffs: Vec<f64> = hd_base
            .iter()
            .zip(hd_sp)
            .filter_map(|(&b, &s)| {
                let d = dist3(px_color(b), px_color(s));
                (d > 22.0).then_some(d)
            })
            .collect();
        if diffs.is_empty() {
            60.0
        } else {
            let q = diffs.len() / 4;
            let (_, nth, _) = diffs.select_nth_unstable_by(q, f64::total_cmp);
            (*nth * 0.75).clamp(22.0, 85.0)
        }
    } else {
        60.0
    };

    let mut rgba = Vec::with_capacity(WIDTH * HEIGHT * 4);
    for (&b, &s) in hd_base.iter().zip(hd_sp) {
        let pb = px_color(b);
        let c_fg = fg_map.eval(pb);
        let c = if let Some(ref bg_map) = bg_map {
            let wbg = smoothstep(dist3(pb, px_color(s)), 5.0, bg_hi_thr);
            if wbg > 0.0 {
                let c_bg = bg_map.eval(pb);
                std::array::from_fn(|k| c_fg[k] + (c_bg[k] - c_fg[k]) * wbg)
            } else {
                c_fg
            }
        } else {
            c_fg
        };
        for v in c {
            rgba.push(v.round().clamp(0.0, 255.0) as u8);
        }
        rgba.push(255);
    }
    Image { width: WIDTH as u32, height: HEIGHT as u32, rgba }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graphics::GameGraphics;
    use saito_assets::ChipArt;
    use std::sync::Arc;

    fn rgb_to_bgr555(r: u8, g: u8, b: u8) -> u16 {
        ((u16::from(b) >> 3) << 10) | ((u16::from(g) >> 3) << 5) | (u16::from(r) >> 3)
    }

    fn make_tiles(fg: u8, bg: u8) -> Tiles {
        let mut pixels = vec![0u8; GBA_PIXELS];
        for t in 0..CustomScreen::PICTURE_TILES {
            let is_bg = t < 14;
            pixels[t * Tiles::TILE..(t + 1) * Tiles::TILE].fill(if is_bg { bg } else { fg });
        }
        Tiles { pixels }
    }

    #[test]
    fn guards_colliding_keys_with_distinct_tiles() {
        let mut bundle = Bundle::default();
        bundle.custom.hd_chip_art = Some(Default::default());
        let proto_tiles = make_tiles(1, 2);
        let mut sword_tiles = proto_tiles.clone();
        sword_tiles.pixels[0] = 3;
        let mut pal_base = [0u16; 16];
        pal_base[1] = rgb_to_bgr555(200, 32, 32);
        pal_base[2] = rgb_to_bgr555(40, 20, 120);
        let mut pal_own = [0u16; 16];
        pal_own[1] = rgb_to_bgr555(232, 224, 0);
        pal_own[2] = rgb_to_bgr555(248, 240, 0);

        bundle.custom.chip_art.push(ChipArt {
            key: "stepswrd".into(),
            picture: saito_assets::Picture { tiles: sword_tiles, palette: pal_own },
            version: None,
        });
        bundle.custom.chip_art.push(ChipArt {
            key: "protoman".into(),
            picture: saito_assets::Picture { tiles: proto_tiles.clone(), palette: pal_base },
            version: None,
        });
        bundle.custom.chip_art.push(ChipArt {
            key: "protomn-sp".into(),
            picture: saito_assets::Picture { tiles: proto_tiles, palette: pal_base },
            version: None,
        });

        assert!(!matches_bundle(&bundle, "stepswrd"), "EXE2/3/6 StepSwrd must not match ProtoMan");
        let graphics = GameGraphics::new(Arc::new(bundle));
        assert!(graphics.view().hd_chip_art("stepswrd").is_none());
    }

    #[test]
    fn separates_foreground_and_background_and_caches_in_derived() {
        let mut bundle = Bundle::default();
        bundle.custom.hd_chip_art = Some(Default::default());
        let tiles = make_tiles(1, 2);
        let mut pal_base = [0u16; 16];
        pal_base[1] = rgb_to_bgr555(48, 48, 48); // dark foreground
        pal_base[2] = rgb_to_bgr555(40, 16, 104); // dark purple background
        let mut pal_sp = pal_base;
        pal_sp[2] = rgb_to_bgr555(168, 232, 0); // SP changes background
        let mut pal_own = [0u16; 16];
        pal_own[1] = rgb_to_bgr555(96, 80, 0); // dark olive foreground
        pal_own[2] = rgb_to_bgr555(240, 232, 0); // bright gold background

        bundle.custom.chip_art.push(ChipArt {
            key: "c-cannon".into(),
            picture: saito_assets::Picture { tiles: tiles.clone(), palette: pal_own },
            version: None,
        });
        bundle.custom.chip_art.push(ChipArt {
            key: "colonel".into(),
            picture: saito_assets::Picture { tiles: tiles.clone(), palette: pal_base },
            version: None,
        });
        bundle.custom.chip_art.push(ChipArt {
            key: "colonel-sp".into(),
            picture: saito_assets::Picture { tiles, palette: pal_sp },
            version: None,
        });
        assert!(matches_bundle(&bundle, "c-cannon"));

        let graphics = GameGraphics::new(Arc::new(bundle));
        // Missing HD sources fall back cleanly to None.
        assert!(graphics.view().hd_chip_art("c-cannon").is_none());

        let graphics = GameGraphics::new(graphics.bundle.clone());
        let mut base_rgba = vec![0u8; WIDTH * HEIGHT * 4];
        let mut sp_rgba = vec![0u8; WIDTH * HEIGHT * 4];
        for y in 0..HEIGHT {
            let is_bg = y < HEIGHT / 3;
            for x in 0..WIDTH {
                let i = (y * WIDTH + x) * 4;
                if is_bg {
                    base_rgba[i..i + 4].copy_from_slice(&[40, 16, 104, 255]);
                    sp_rgba[i..i + 4].copy_from_slice(&[168, 232, 0, 255]);
                } else {
                    base_rgba[i..i + 4].copy_from_slice(&[48, 48, 48, 255]);
                    sp_rgba[i..i + 4].copy_from_slice(&[48, 48, 48, 255]);
                }
            }
        }
        graphics.hd_art.lock().unwrap().insert(
            "colonel".into(),
            Some(Arc::new(Image { width: WIDTH as u32, height: HEIGHT as u32, rgba: base_rgba })),
        );
        graphics.hd_art.lock().unwrap().insert(
            "colonel-sp".into(),
            Some(Arc::new(Image { width: WIDTH as u32, height: HEIGHT as u32, rgba: sp_rgba })),
        );

        graphics.warm_derived_art();
        let cached = graphics.derived.pictures.lock().unwrap()["c-cannon"].clone().unwrap();
        let derived = graphics.view().hd_chip_art("exe5:c-cannon").expect("derives c-cannon");
        assert!(Arc::ptr_eq(&derived, &cached));

        let px = pixels(&derived).unwrap();
        let bg_px = px[10 * WIDTH + 10];
        let fg_px = px[300 * WIDTH + 256];
        // Background lifted to bright gold; foreground kept dark olive.
        assert!(bg_px[0] > 210 && bg_px[1] > 200 && bg_px[2] < 30, "bg={bg_px:?}");
        assert!(fg_px[0] < 130 && fg_px[1] < 120 && fg_px[2] < 30, "fg={fg_px:?}");
        assert!(bg_px[0] > fg_px[0] + 80);
    }

    #[test]
    fn real_rom_derives_all_exe5_and_exe6_navi_own_chips_without_collisions() {
        use std::path::Path;
        let Ok(source) = saito_extract::RomSource::from_env() else {
            return;
        };
        let content_dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content"));
        let cases: &[(&str, &[&str], &[&str])] = &[
            (
                "exe5",
                &[
                    "stepswrd", "airforce", "satelity", "napalm", "nstackle", "meddycap",
                    "c-cannon", "splitup", "numtrap", "t-swing", "kcrusher", "s-melody",
                ],
                &[],
            ),
            (
                "exe6",
                &[
                    "heatpres", "delecswd", "rslash", "edeletbm", "volcchrg", "dripshwr",
                    "etomahwk", "ftornado", "rc-brakr", "dustbrk", "stepswrd-protoman",
                ],
                &["numtrap"],
            ),
        ];
        for &(game, expected, absent) in cases {
            let (loaded, _) = saito_content::load::load_battle(content_dir, game).unwrap_or_else(|e| panic!("{e}"));
            let recipe = saito_content::load::recipe(&loaded).expect("extraction recipe");
            let Ok(roms) = source.read(&recipe) else {
                continue;
            };
            let mut extracted = recipe.extract(&roms).expect("ROM extraction succeeds");
            extracted.attach_hd_chip_art(&source);
            if extracted.graphics.custom.hd_chip_art.is_none() {
                continue;
            }
            let graphics = GameGraphics::new(Arc::new(extracted.graphics));
            let t0 = std::time::Instant::now();
            graphics.warm_derived_art();
            let elapsed = t0.elapsed();
            let view = graphics.view();
            for &key in expected {
                let cached = graphics
                    .derived
                    .pictures
                    .lock()
                    .unwrap()
                    .get(key)
                    .and_then(|v| v.clone())
                    .unwrap_or_else(|| panic!("{game}:{key} must be preloaded in derived"));
                let img = view.hd_chip_art(key).unwrap_or_else(|| panic!("{game}:{key} missing derived HD art"));
                assert!(Arc::ptr_eq(&img, &cached), "{game}:{key} must reuse preloaded cache");
                assert_eq!((img.width, img.height), (WIDTH as u32, HEIGHT as u32), "{game}:{key}");
                let handle = loaded.defs.chip_by_key(key).unwrap_or_else(|| panic!("missing chip {game}:{key}"));
                let gba = crate::pictures::chip_art_with_hd(&view, &loaded, handle, false).expect("GBA fallback");
                assert_eq!((gba.width, gba.height), (GBA_W as u32, GBA_H as u32), "{game}:{key} fallback");
            }
            for &key in absent {
                assert!(view.hd_chip_art(key).is_none(), "{game}:{key} must not derive Navi art");
            }
            if game == "exe6" {
                assert!(!matches_bundle(&graphics.bundle, "stepswrd"), "EXE6 standard StepSwrd must not match ProtoMan");
                assert!(!graphics.derived.pictures.lock().unwrap().contains_key("stepswrd"));
                assert!(view.hd_chip_art("stepswrd").is_some(), "EXE6 native StepSwrd HD art stays intact");
            }
            eprintln!("[navi_chips] {game}: verified {} own chips in {elapsed:?}", expected.len());
        }
    }
}
