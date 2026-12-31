//! A chip's pictures on their own, outside a frame: its icon and its
//! custom screen picture as RGBA images, for a tool that shows them (the
//! build creator). They are looked up as a frame looks them up
//! ([`crate::lookups`]: a chip's game's, under its key there) and
//! colored as a frame colors them.

use crate::audit::Problems;
use crate::compose::to_rgb;
use crate::graphics::Graphics;
use saito_assets::{Palette, Tiles};
use saito_battle::Content;
use saito_content_api::ChipHandle;

pub(crate) mod gallery;

/// An RGBA image, row by row; index 0 of a palette is see-through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// `tiles` laid out row by row, `w` by `h` tiles, in `palette`; none if
/// there are fewer tiles.
pub fn image(tiles: &Tiles, w: usize, h: usize, palette: &Palette) -> Option<Image> {
    if tiles.len() < w * h {
        return None;
    }
    let (pw, ph) = (w * 8, h * 8);
    let mut rgba = vec![0u8; pw * ph * 4];
    for t in 0..w * h {
        let tile = tiles.get(t)?;
        let (tx, ty) = (t % w * 8, t / w * 8);
        for (i, &p) in tile.iter().enumerate() {
            if p == 0 {
                continue;
            }
            let (x, y) = (tx + i % 8, ty + i / 8);
            let c = to_rgb(palette[p as usize]);
            rgba[(y * pw + x) * 4..][..4].copy_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8, 0xFF]);
        }
    }
    Some(Image { width: pw as u32, height: ph as u32, rgba })
}

/// A chip's 16x16 icon, in its game's HUD's icon palette (the slots'
/// unpicked look).
pub fn chip_icon(graphics: &Graphics, c: &Content, chip: ChipHandle) -> Option<Image> {
    let (tiles, palette) = crate::lookups::chip_icon(graphics, c, chip, &mut Problems::default())?;
    image(tiles, 2, 2, palette)
}

/// Crop height (pixels) of the artwork region inside Legacy Collection Vol. 2's 512×551 chip PNGs
/// (removing the 119px bottom element/attack bar).
pub const HD_CHIP_ART_CROP_HEIGHT: u32 = 432;

/// Bounding box `(x, y, width, height)` of the 108×108 HD element icon inside Legacy Collection
/// Vol. 2's 512×551 chip PNG bottom bar.
pub const HD_ELEMENT_ICON_RECT: (u32, u32, u32, u32) = (138, 438, 108, 108);

/// Decode a single Legacy Collection chip artwork PNG from `archive` at `(offset, size)`,
/// cropping off the bottom element/attack bar to keep the 512×432 artwork as RGBA8.
pub fn decode_hd_chip_art(archive: &std::path::Path, offset: u64, size: u32) -> Option<Image> {
    let raw = read_vol2_entry(archive, offset, size)?;
    decode_hd_chip_art_bytes(&raw)
}

/// Decode and crop a Legacy Collection gallery plate (e.g. `"bassgs"` in `vol1.dat`) into a
/// `512×432` RGBA8 chip illustration.
pub fn decode_hd_gallery_art(archive: &std::path::Path, offset: u64, size: u32, key: &str) -> Option<Image> {
    gallery::render(archive, offset, size, key)
}

/// Decode a single Legacy Collection Vol. 2 HD element icon (108×108 RGBA8 with transparent
/// rounded corners) from a chip PNG in `archive` at `(offset, size)`.
pub fn decode_hd_element_icon(archive: &std::path::Path, offset: u64, size: u32) -> Option<Image> {
    let raw = read_vol2_entry(archive, offset, size)?;
    decode_hd_element_icon_bytes(&raw)
}

fn read_vol2_entry(archive: &std::path::Path, offset: u64, size: u32) -> Option<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    if size == 0 || size > 16 * 1024 * 1024 {
        return None;
    }
    let mut file = saito_files::File::open(archive).ok()?;
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut raw = vec![0u8; size as usize];
    file.read_exact(&mut raw).ok()?;
    Some(raw)
}

/// Decode raw PNG bytes of a Legacy Collection chip artwork, cropping to [`HD_CHIP_ART_CROP_HEIGHT`].
pub fn decode_hd_chip_art_bytes(png_bytes: &[u8]) -> Option<Image> {
    let (w, h, color_type, buf) = decode_png_raw(png_bytes, None)?;
    let ch = h.min(HD_CHIP_ART_CROP_HEIGHT);
    let rgba = slice_rgba(&buf, w, color_type, 0, 0, w, ch)?;
    Some(Image { width: w, height: ch, rgba })
}

/// Decode raw PNG bytes of a Legacy Collection 512×551 chip artwork and extract its 108×108 HD
/// element icon from [`HD_ELEMENT_ICON_RECT`], clearing the dark gray bar corners outside the
/// rounded icon border to transparent.
pub fn decode_hd_element_icon_bytes(png_bytes: &[u8]) -> Option<Image> {
    let (w, h, color_type, buf) = decode_png_raw(png_bytes, None)?;
    let (rx, ry, rw, rh) = HD_ELEMENT_ICON_RECT;
    if w < rx + rw || h < ry + rh {
        return None;
    }
    let mut rgba = slice_rgba(&buf, w, color_type, rx, ry, rw, rh)?;
    clear_outer_corners(&mut rgba, rw as usize, rh as usize);
    Some(Image { width: rw, height: rh, rgba })
}

fn decode_png_raw(png_bytes: &[u8], expected: Option<(u32, u32)>) -> Option<(u32, u32, png::ColorType, Vec<u8>)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    if expected.is_some_and(|size| reader.info().size() != size) {
        return None;
    }
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    Some((info.width, info.height, info.color_type, buf))
}

fn slice_rgba(bytes: &[u8], src_w: u32, color_type: png::ColorType, rx: u32, ry: u32, rw: u32, rh: u32) -> Option<Vec<u8>> {
    let bpp = match color_type {
        png::ColorType::Rgba => 4usize,
        png::ColorType::Rgb => 3usize,
        _ => return None,
    };
    let mut out = Vec::with_capacity((rw * rh * 4) as usize);
    let stride = src_w as usize * bpp;
    for y in ry..ry + rh {
        let row_start = y as usize * stride + rx as usize * bpp;
        let row = bytes.get(row_start..row_start + rw as usize * bpp)?;
        if bpp == 4 {
            out.extend_from_slice(row);
        } else {
            for px in row.chunks_exact(3) {
                out.extend_from_slice(&[px[0], px[1], px[2], 0xFF]);
            }
        }
    }
    Some(out)
}

/// Flood-fill from the four corners of the cropped 108×108 element icon to clear the `(40,40,40)`
/// bottom-bar background pixels outside the rounded grey frame to transparent.
fn clear_outer_corners(rgba: &mut [u8], w: usize, h: usize) {
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return;
    }
    let bg = [rgba[0], rgba[1], rgba[2]];
    let is_bg = |rgba: &[u8], idx: usize| -> bool {
        let p = &rgba[idx * 4..idx * 4 + 4];
        p[3] != 0
            && p[0].abs_diff(bg[0]) <= 12
            && p[1].abs_diff(bg[1]) <= 12
            && p[2].abs_diff(bg[2]) <= 12
    };
    // EXE1 has no ring separating the dark plate from the bar. Flooding
    // would erase the plate. Clip one pixel per corner at the ROM's 14×14 scale.
    let midpoints = [w / 2, (h - 1) * w + w / 2, (h / 2) * w, (h / 2 + 1) * w - 1];
    if midpoints.into_iter().all(|i| is_bg(rgba, i)) {
        let cut = w.min(h).div_ceil(14);
        for y in 0..cut {
            for x in 0..cut {
                for i in [y * w + x, y * w + w - 1 - x, (h - 1 - y) * w + x, (h - y) * w - 1 - x] {
                    if is_bg(rgba, i) {
                        rgba[i * 4 + 3] = 0;
                    }
                }
            }
        }
        return;
    }
    let mut visited = vec![false; w * h];
    let mut stack = Vec::with_capacity(256);
    for (sx, sy) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
        let idx = sy * w + sx;
        if !visited[idx] && is_bg(rgba, idx) {
            visited[idx] = true;
            stack.push((sx, sy));
        }
    }
    while let Some((x, y)) = stack.pop() {
        let idx = y * w + x;
        rgba[idx * 4 + 3] = 0;
        let neighbors = [
            x.checked_sub(1).map(|nx| (nx, y)),
            (x + 1 < w).then_some((x + 1, y)),
            y.checked_sub(1).map(|ny| (x, ny)),
            (y + 1 < h).then_some((x, y + 1)),
        ];
        for (nx, ny) in neighbors.into_iter().flatten() {
            let nidx = ny * w + nx;
            if !visited[nidx] && is_bg(rgba, nidx) {
                visited[nidx] = true;
                stack.push((nx, ny));
            }
        }
    }
}

/// A chip's picture in the chip window (`56x48` for 7x6 EXE4–6 pictures, or
/// `64x56` for 8x7 EXE3 pictures), in its definition's `art_palette` where it
/// has one (a chip whose palette no ROM holds), else its own.
pub fn chip_art(graphics: &Graphics, c: &Content, chip: ChipHandle) -> Option<Image> {
    let art = crate::lookups::chip_art(graphics, c, chip, &mut Problems::default())?;
    let (w, h) = art.picture.tile_dims();
    image(&art.picture.tiles, w, h, &c.chip(chip).art_palette.unwrap_or(art.picture.palette))
}

/// Like [`chip_art`], preferring the Legacy Collection HD artwork when `hd` is true and available,
/// falling back to the original 56x48 ROM picture otherwise.
pub fn chip_art_with_hd(graphics: &Graphics, c: &Content, chip: ChipHandle, hd: bool) -> Option<Image> {
    if hd {
        let key = saito_content_api::keys::local(&c.defs.chip(chip).key);
        if let Some(img) = graphics.hd_chip_art(key) {
            return Some((*img).clone());
        }
    }
    chip_art(graphics, c, chip)
}

/// Whether the custom screen's element icon patch is drawn with the frame palette (palette 9,
/// as in EXE1 and DS OSS) rather than `icon_palette` + `element_colors`.
fn element_uses_frame_palette(a: &saito_assets::CustomScreen) -> bool {
    let mut tile = a.window_patches.first_tile;
    for p in &a.window_patches.patches {
        let count = u16::from(p.width) * u16::from(p.height);
        if a.layout.element >= tile && a.layout.element < tile.saturating_add(count) {
            return p.palette == 9;
        }
        tile = tile.saturating_add(count);
    }
    false
}

/// The palette a chip family's element icon is drawn in: the icons' with
/// the family's six colors from color 10, the frame palette where the
/// window draws element icons on palette 9 (EXE1 / DS OSS), or the icon's
/// own where the game's graphics draws it as a sprite. None: the game's
/// graphics have no icon for the family.
fn element_palette(a: &saito_assets::CustomScreen, family: usize) -> Option<Palette> {
    match &a.element_sprite {
        Some(sprite) => Some(sprite.palette),
        None => {
            let colors = a.element_colors.get(family)?;
            if element_uses_frame_palette(a) {
                return a.frame_palettes.first().copied();
            }
            let mut palette = a.icon_palette;
            palette[10..].copy_from_slice(colors);
            Some(palette)
        }
    }
}

/// A chip family's 16x16 element icon, as the game's chip window
/// shows it for a chip of the family: its frame with its symbol over it
/// (`CustomScreen::element_icon`), in its palette. None: the game's graphics
/// have no icon for the family.
pub fn element_icon(graphics: &Graphics, family: saito_battle::content::ChipFamily) -> Option<Image> {
    let a = &graphics.bundle().custom;
    let family = family.0 as usize;
    let palette = element_palette(a, family)?;
    image(&a.element_icon(family)?, 2, 2, &palette)
}

/// A chip family's Legacy Collection HD element icon (108×108 RGBA8) when `hd` is true and
/// available from `vol2.dat`; `None` otherwise so callers can fall back to SVG/pixel icons.
pub fn hd_element_icon(graphics: &Graphics, family: saito_battle::content::ChipFamily, hd: bool) -> Option<Image> {
    if !hd {
        return None;
    }
    graphics.hd_element_icon(family.0).map(|img| (*img).clone())
}

/// A chip family's element icon as an SVG of 16x16 frame pixels: the frame
/// the game's graphics draw (`shapes.element_frame`) in the family's colors, smooth
/// at any size, with the symbol over it as its pixels, square-edged (the
/// icon's pixels inside the frame's ring: `CustomScreen::element_inside`).
/// The user: "you should draw the element icons in the ui with the smooth
/// frame as well". None: the graphics have no drawing of the frame, or no icon
/// for the family ([`element_icon`] is the picture).
pub fn element_icon_svg(graphics: &Graphics, family: saito_battle::content::ChipFamily) -> Option<String> {
    let a = &graphics.bundle().custom;
    let family = family.0 as usize;
    let d = a.shapes.element_frame.as_ref().filter(|d| d.size == [16, 16])?;
    let palette = element_palette(a, family)?;
    let inside = a.element_inside()?;
    let icon = a.elements.pixels.get(4 * family * Tiles::TILE..4 * (family + 1) * Tiles::TILE)?;
    let hex = |c: u16| format!("#{:06x}", to_rgb(c));
    // (A pixel's index in the icon, by x and y; a symbol's pixel's index,
    // none outside the ring.)
    let at = |x: usize, y: usize| (2 * (y / 8) + x / 8) * Tiles::TILE + 8 * (y % 8) + x % 8;
    let symbol = |x: usize, y: usize| Some(icon[at(x, y)]).filter(|&p| p != 0 && inside[at(x, y)]);
    // (Each row's runs of one color, a rectangle each.)
    let mut rects = String::new();
    for y in 0..16 {
        let mut x = 0;
        while x < 16 {
            let Some(p) = symbol(x, y) else {
                x += 1;
                continue;
            };
            let end = (x + 1..16).find(|&e| symbol(e, y) != Some(p)).unwrap_or(16);
            rects += &format!("<rect x=\"{x}\" y=\"{y}\" width=\"{}\" height=\"1\" fill=\"{}\"/>", end - x, hex(palette[p as usize & 15]));
            x = end;
        }
    }
    let frame = saito_assets::shapes::recolor(&d.source, &|_, k| palette[k as usize & 15]);
    let end = frame.rfind("</svg>")?;
    Some(format!("{}<g shape-rendering=\"crispEdges\">{rects}</g>\n{}", &frame[..end], &frame[end..]))
}

/// An EXE4.5 tactics emblem as an SVG of 16x16 frame pixels, recolored in the
/// navi's own emblem palette so it stays smooth at any UI scale when sharp HUD
/// graphics are enabled. None when no vectorized emblem or palette exists.
pub fn emblem_svg(graphics: &Graphics, navi_key: &str) -> Option<String> {
    let emblem = graphics.bundle().custom.emblem(navi_key)?;
    let tactics = graphics.bundle().hud.tactics.as_ref()?;
    let (_, drawing) = tactics.shapes.emblems.iter().find(|(k, _)| k == navi_key)?;
    Some(saito_assets::shapes::recolor(&drawing.source, &|_, k| emblem.palette[k as usize & 15]))
}

/// A form's face in the emotion window (its definition's mugshot, the
/// plain emotion's), 32x16, in its first palette: a soul's or a Cross's
/// picture for a tool.
pub fn form_face(graphics: &Graphics, c: &Content, form: saito_content_api::FormHandle) -> Option<Image> {
    // (The emotion when nothing else holds: the plain one.)
    let (_, face) = crate::lookups::form_face(graphics, c, form, saito_battle::content::Emotion::default(), 0, &mut Problems::default());
    let (tiles, palettes) = face?;
    image(tiles, 4, 2, palettes.first()?)
}

/// A form's face in the emotion window for `emotion` (by its name in the
/// game's rules), of its variant set `variant`, 32x16, in its first
/// palette: what a round shows of a navi, for a tool.
pub fn face(graphics: &Graphics, c: &Content, form: saito_content_api::FormHandle, emotion: &str, variant: u8) -> Option<Image> {
    let emotion = c.rules().emotion.by_name(emotion)?;
    let (_, face) = crate::lookups::form_face(graphics, c, form, emotion, variant, &mut Problems::default());
    let (tiles, palettes) = face?;
    image(tiles, 4, 2, palettes.first()?)
}

/// A battle sprite's first frame of animation `anim` in `palette_index`,
/// cropped to its opaque pixels (skipping part 0 when the frame has multiple
/// parts, as battle sprites keep their ground shadow in part 0). Used to
/// preview a navi/form in games whose forms have no emotion-window mugshot.
pub fn sprite_frame(
    graphics: &Graphics,
    c: &Content,
    sprite: saito_battle::content::SpriteId,
    anim: u8,
    palette_index: u8,
) -> Option<Image> {
    sprite_frame_anchored(graphics, c, sprite, anim, palette_index, None)
}

/// Like [`sprite_frame`], optionally bottom-anchoring the cropped sprite inside
/// a canvas of at least `min_height` pixels (padding transparent rows at the top).
/// Used when comparing multiple playable navis/forms in the same UI slot so taller
/// silhouettes (e.g. SF MegaMan's antenna) do not scale down relative to shorter ones.
pub fn sprite_frame_anchored(
    graphics: &Graphics,
    c: &Content,
    sprite: saito_battle::content::SpriteId,
    anim: u8,
    palette_index: u8,
    min_height: Option<usize>,
) -> Option<Image> {
    let (mut frame, _, _) = sprite_layer(graphics, c, sprite, anim, palette_index, true)?;
    if let Some(h) = min_height.filter(|&h| h > frame.height as usize) {
        let mut padded = vec![0; frame.width as usize * h * 4];
        let start = padded.len() - frame.rgba.len();
        padded[start..].copy_from_slice(&frame.rgba);
        frame.height = h as u32;
        frame.rgba = padded;
    }
    Some(frame)
}

/// Like [`sprite_frame_anchored`], keeping part 0 (the ground shadow) in the
/// rendered frame so idle previews match the battle/status-screen look.
pub fn sprite_frame_with_shadow_anchored(
    graphics: &Graphics,
    c: &Content,
    sprite: saito_battle::content::SpriteId,
    anim: u8,
    palette_index: u8,
    min_height: Option<usize>,
) -> Option<Image> {
    let (mut frame, _, _) = sprite_layer(graphics, c, sprite, anim, palette_index, false)?;
    if let Some(h) = min_height.filter(|&h| h > frame.height as usize) {
        let mut padded = vec![0; frame.width as usize * h * 4];
        let start = padded.len() - frame.rgba.len();
        padded[start..].copy_from_slice(&frame.rgba);
        frame.height = h as u32;
        frame.rgba = padded;
    }
    Some(frame)
}

/// The opaque part of a pose, positioned relative to its battle anchor.
pub struct IdleLayer {
    pub image: Image,
    pub x: i32,
    pub y: i32,
    pub ticks: usize,
}

#[derive(Clone, Copy)]
enum PartSlice {
    All,
    WithoutShadow,
    ShadowOnly,
}

/// Only loop when the animation itself loops. A preview pose may also be
/// frame zero of a one-shot action, in which case the action must not play.
pub fn idle_layers(
    graphics: &Graphics,
    c: &Content,
    sprite: saito_battle::content::SpriteId,
    anim: u8,
    palette_index: u8,
    ground_shadow: bool,
) -> Option<Vec<IdleLayer>> {
    let slice = if ground_shadow { PartSlice::WithoutShadow } else { PartSlice::All };
    idle_layers_slice(graphics, c, sprite, anim, palette_index, slice)
}

/// Only the ground-shadow part (part 0) of a multi-part battle sprite, so
/// previews with behind-body overlays (e.g. MetalMan's back fist) can draw the
/// shadow behind every body/overlay layer just like battle rendering does.
pub fn shadow_layers(
    graphics: &Graphics,
    c: &Content,
    sprite: saito_battle::content::SpriteId,
    anim: u8,
    palette_index: u8,
) -> Option<Vec<IdleLayer>> {
    idle_layers_slice(graphics, c, sprite, anim, palette_index, PartSlice::ShadowOnly)
}

fn idle_layers_slice(
    graphics: &Graphics,
    c: &Content,
    sprite: saito_battle::content::SpriteId,
    anim: u8,
    palette_index: u8,
    slice: PartSlice,
) -> Option<Vec<IdleLayer>> {
    let sheet = graphics.sprite(sprite)?;
    let frames = sheet.animations.get(anim as usize)?;
    let draw = |frame: &saito_assets::SpriteFrame| {
        let (image, x, y) = draw_layer(c, sheet, frame, palette_index, slice)?;
        Some(IdleLayer { image, x, y, ticks: frame.duration.into() })
    };
    let last = frames.last()?;
    if frames.len() > 1 && last.flags & saito_assets::FRAME_LOOP != 0 {
        let layers: Vec<_> = frames
            .iter()
            .filter(|f| f.duration > 0)
            .map(|f| {
                draw(f).unwrap_or(IdleLayer {
                    image: Image { width: 0, height: 0, rgba: Vec::new() },
                    x: 0,
                    y: 0,
                    ticks: f.duration.into(),
                })
            })
            .collect();
        if layers.iter().any(|l| l.image.width > 0 && l.image.height > 0) {
            return Some(layers);
        }
    }
    Some(vec![draw(frames.first()?)?])
}

/// A navi's dialogue portrait (`run_message.portrait`, 40×48 in EXE4.5), still
/// frame 0 in exact portrait painter's order (first part behind, last part in front).
pub fn navi_portrait(graphics: &Graphics, c: &Content, navi: saito_content_api::NaviHandle) -> Option<Image> {
    let sprite = c.navi(navi).run_message.portrait?;
    let sheet = crate::lookups::sprite(graphics, c, sprite, &|| "for a portrait preview".into(), &mut Problems::default())?;
    let frame = sheet.animations.first().and_then(|a| a.first())?;
    draw_portrait_frame(sheet, frame).map(|(img, _, _)| img)
}

/// All frames of a navi's looping idle portrait animation (`anim 1` when present,
/// matching `tactics.rs` / `BR4J 0x08020AB2`), for animated UI headers.
pub fn navi_portrait_layers(graphics: &Graphics, c: &Content, navi: saito_content_api::NaviHandle) -> Option<Vec<IdleLayer>> {
    let sprite = c.navi(navi).run_message.portrait?;
    let sheet = crate::lookups::sprite(graphics, c, sprite, &|| "for a portrait preview".into(), &mut Problems::default())?;
    let anim = usize::from(sheet.animations.len() > 1);
    let frames = sheet.animations.get(anim)?;
    let layers: Vec<IdleLayer> = frames
        .iter()
        .filter(|f| f.duration > 0)
        .filter_map(|f| {
            let (image, x, y) = draw_portrait_frame(sheet, f)?;
            Some(IdleLayer { image, x, y, ticks: f.duration.into() })
        })
        .collect();
    if !layers.is_empty() {
        return Some(layers);
    }
    let (image, x, y) = draw_portrait_frame(sheet, frames.first()?)?;
    Some(vec![IdleLayer { image, x, y, ticks: 1 }])
}

fn draw_portrait_frame(sheet: &saito_assets::SpriteSheet, frame: &saito_assets::SpriteFrame) -> Option<(Image, i32, i32)> {
    let (parts, tiles, palette_set) = crate::lookups::frame_parts(sheet, frame)?;
    let first_palette = parts.first().map_or(0, |p| p.palette) as usize;
    let palette = palette_set.get(first_palette).or_else(|| palette_set.first())?;
    // Portrait sheets store parts back-to-front (last part in front, e.g. blink
    // overlays; `chatbox::portrait_parts_at` reverses them for front-first OAM).
    rasterize_parts(parts, tiles, palette)
}

/// A cropped sprite and its top-left corner relative to the battle anchor.
/// Keeping that origin lets a preview align separate layers such as a held weapon.
pub fn sprite_layer(
    graphics: &Graphics,
    c: &Content,
    sprite: saito_battle::content::SpriteId,
    anim: u8,
    palette_index: u8,
    ground_shadow: bool,
) -> Option<(Image, i32, i32)> {
    let sheet = crate::lookups::sprite(graphics, c, sprite, &|| "for a preview".into(), &mut Problems::default())?;
    let frame = sheet.animations.get(anim as usize)?.first()?;
    let slice = if ground_shadow { PartSlice::WithoutShadow } else { PartSlice::All };
    draw_layer(c, sheet, frame, palette_index, slice)
}

fn draw_layer(
    c: &Content,
    sheet: &saito_assets::SpriteSheet,
    frame: &saito_assets::SpriteFrame,
    palette_index: u8,
    slice: PartSlice,
) -> Option<(Image, i32, i32)> {
    let (parts, tiles, palette_set) = crate::lookups::frame_parts(sheet, frame)?;
    // Match battle sprite rendering (`crate::objects::queue_objects`): a sprite draws all of its parts in one palette,
    // adding part 0's palette offset when the game's rules set `load_sets_part_palette` (EXE3 sets it true so Bug
    // Style's OAM parts carrying nibble 0xF shift Elec/Heat/Aqua/Wood palettes 3/6/9/12 -> 18/21/24/27 from frame 0).
    let first_palette = if c.rules().effects.load_sets_part_palette {
        parts.first().map_or(0, |p| p.palette)
    } else {
        0
    };
    let resolved = palette_index.wrapping_add(first_palette) as usize;
    let palette = palette_set.get(resolved).or_else(|| palette_set.first())?;
    let drawn: &[saito_assets::SpritePart] = match slice {
        PartSlice::All => parts,
        PartSlice::WithoutShadow => if parts.len() > 1 { &parts[1..] } else { parts },
        PartSlice::ShadowOnly => if parts.len() > 1 { &parts[..1] } else { &[] },
    };
    rasterize_parts(drawn, tiles, palette)
}

/// Rasterize `drawn` OAM parts back-to-front in `palette` and crop transparent
/// margins, returning `(image, anchor_x, anchor_y)`.
fn rasterize_parts(drawn: &[saito_assets::SpritePart], tiles: &Tiles, palette: &Palette) -> Option<(Image, i32, i32)> {
    if drawn.is_empty() {
        return None;
    }
    let min_x = drawn.iter().map(|p| i32::from(p.x)).min()?;
    let min_y = drawn.iter().map(|p| i32::from(p.y)).min()?;
    let max_x = drawn.iter().map(|p| i32::from(p.x) + i32::from(p.width)).max()?;
    let max_y = drawn.iter().map(|p| i32::from(p.y) + i32::from(p.height)).max()?;
    let (w, h) = (usize::try_from(max_x - min_x).ok()?, usize::try_from(max_y - min_y).ok()?);
    if w == 0 || h == 0 {
        return None;
    }
    let mut rgba = vec![0u8; w * h * 4];
    for part in drawn {
        let (pw, ph) = (part.width as usize, part.height as usize);
        let tiles_per_row = pw / 8;
        let ox = (i32::from(part.x) - min_x) as usize;
        let oy = (i32::from(part.y) - min_y) as usize;
        for row in 0..ph {
            let ty = if part.vflip { ph - 1 - row } else { row };
            for col in 0..pw {
                let tx = if part.hflip { pw - 1 - col } else { col };
                let t = part.tile as usize + (ty / 8) * tiles_per_row + tx / 8;
                let Some(tile) = tiles.get(t) else { continue };
                let idx = tile[(ty % 8) * 8 + tx % 8];
                if idx == 0 {
                    continue;
                }
                let rgb = to_rgb(palette[idx as usize]);
                let dst = ((oy + row) * w + (ox + col)) * 4;
                rgba[dst..dst + 4].copy_from_slice(&[(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 0xFF]);
            }
        }
    }
    // Crop away fully transparent OAM margins so previews sit centered and crisp.
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0usize, 0usize);
    for y in 0..h {
        for x in 0..w {
            if rgba[(y * w + x) * 4 + 3] != 0 {
                left = left.min(x);
                top = top.min(y);
                right = right.max(x + 1);
                bottom = bottom.max(y + 1);
            }
        }
    }
    if left >= right || top >= bottom {
        return None;
    }
    let (cw, ch) = (right - left, bottom - top);
    let mut cropped = vec![0u8; cw * ch * 4];
    for y in 0..ch {
        let src = ((top + y) * w + left) * 4;
        let dst = y * cw * 4;
        cropped[dst..dst + cw * 4].copy_from_slice(&rgba[src..src + cw * 4]);
    }
    Some((Image { width: cw as u32, height: ch as u32, rgba: cropped }, min_x + left as i32, min_y + top as i32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_hd_chip_art_crops_bottom_bar() {
        let (w, h) = (2u32, 551u32);
        let mut raw = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h {
            let color = if y < HD_CHIP_ART_CROP_HEIGHT { [200u8, 100, 50] } else { [40, 40, 40] };
            for _ in 0..w {
                raw.extend_from_slice(&color);
            }
        }
        let mut png_bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut png_bytes, w, h);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header().unwrap();
            writer.write_image_data(&raw).unwrap();
        }
        let img = decode_hd_chip_art_bytes(&png_bytes).expect("decodes HD PNG");
        assert_eq!((img.width, img.height), (w, HD_CHIP_ART_CROP_HEIGHT));
        assert_eq!(img.rgba.len(), (w * HD_CHIP_ART_CROP_HEIGHT * 4) as usize);
        assert_eq!(&img.rgba[..4], &[200, 100, 50, 255]);
        assert_eq!(&img.rgba[img.rgba.len() - 4..], &[200, 100, 50, 255]);
    }

    #[test]
    fn frameless_hd_element_keeps_its_dark_plate() {
        let mut pixels = [40, 40, 40, 255].repeat(108 * 108);
        let center = (54 * 108 + 54) * 4;
        pixels[center..center + 4].copy_from_slice(&[176, 168, 168, 255]);
        clear_outer_corners(&mut pixels, 108, 108);
        assert_eq!(&pixels[center..center + 4], &[176, 168, 168, 255]);
        for (i, pixel) in pixels.chunks_exact(4).enumerate() {
            let corner = !(8..100).contains(&(i % 108)) && !(8..100).contains(&(i / 108));
            assert_eq!(pixel[3], if corner { 0 } else { 255 });
        }
    }

    #[test]
    fn decode_hd_element_icon_crops_and_clears_outer_corners() {
        let (w, h) = (512u32, 551u32);
        let (rx, ry, rw, rh) = HD_ELEMENT_ICON_RECT;
        let mut raw = vec![40u8; (w * h * 3) as usize];
        // Draw a bright border ring inset by 4px at corners, with a dark interior that must NOT be cleared.
        for y in 0..rh {
            for x in 0..rw {
                let in_corner = (x < 4 || x >= rw - 4) && (y < 4 || y >= rh - 4);
                let on_border = !in_corner && (x < 8 || x >= rw - 8 || y < 8 || y >= rh - 8);
                let color = if on_border { [170u8, 170, 170] } else { [40, 40, 40] };
                let idx = (((ry + y) * w + (rx + x)) * 3) as usize;
                raw[idx..idx + 3].copy_from_slice(&color);
            }
        }
        let mut png_bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut png_bytes, w, h);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header().unwrap();
            writer.write_image_data(&raw).unwrap();
        }
        let icon = decode_hd_element_icon_bytes(&png_bytes).expect("decodes HD element icon");
        assert_eq!((icon.width, icon.height), (rw, rh));
        // Outer corner must be transparent.
        assert_eq!(icon.rgba[3], 0);
        // Border pixel must be opaque.
        let border_idx = ((6 * rw + 50) * 4) as usize;
        assert_eq!(icon.rgba[border_idx + 3], 255);
        // Dark interior pixel behind the border must stay opaque (not flood-filled).
        let center_idx = (((rh / 2) * rw + (rw / 2)) * 4) as usize;
        assert_eq!(icon.rgba[center_idx + 3], 255);
    }

    #[test]
    fn wide_8x7_picture_renders_at_64x56() {
        let mut pixels = vec![0u8; saito_assets::CustomScreen::WIDE_PICTURE_TILES * Tiles::TILE];
        // Mark the top-right tile (col 7, row 0 = tile index 7) pixel (0, 0) with color 1.
        pixels[7 * Tiles::TILE] = 1;
        let pic = saito_assets::Picture { tiles: Tiles { pixels }, palette: [0, 0x001F, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0] };
        let (w, h) = pic.tile_dims();
        assert_eq!((w, h), (8, 7));
        let img = image(&pic.tiles, w, h, &pic.palette).expect("8x7 image");
        assert_eq!((img.width, img.height), (64, 56));
        // Tile (7, 0) pixel (0, 0) lands at x = 56, y = 0 (NOT wrapped onto row 1 as 7x6 would).
        let at_top_right = (56 * 4) as usize;
        assert_eq!(img.rgba[at_top_right + 3], 0xFF);
        assert_eq!(img.rgba[(8 * 64 * 4) + 3], 0x00);
    }

    #[test]
    fn sprite_frame_skips_shadow_uses_palette_and_crops_margins() {
        use saito_assets::{Bundle, SpriteFrame, SpritePart, SpriteSheet};
        use saito_battle::content::testing;
        let mut c = testing::build();
        c.define().unwrap();
        let sprite = testing::sprite_named(&c, "test-navi");
        let assets = testing::asset_numbers(&c);

        // Two 8x8 tiles: tile 0 is shadow (color 1 everywhere), tile 1 has a single opaque pixel at (2, 3) with color 2.
        let mut pixels = vec![1u8; Tiles::TILE];
        let mut body = vec![0u8; Tiles::TILE];
        body[3 * 8 + 2] = 2;
        pixels.extend_from_slice(&body);
        let mut pal0 = [0u16; 16];
        pal0[2] = 0x001F; // red
        let mut pal1 = [0u16; 16];
        pal1[2] = 0x03E0; // green

        let sheet = SpriteSheet {
            category: testing::NAVI_SPRITE.category,
            index: testing::NAVI_SPRITE.index,
            animations: vec![vec![SpriteFrame { tileset: 0, palette_set: 0, parts: 0, duration: 1, flags: 0 }]],
            tilesets: vec![Tiles { pixels }],
            palette_sets: vec![vec![pal0, pal1]],
            part_lists: vec![vec![
                SpritePart { tile: 0, x: -4, y: 0, width: 8, height: 8, hflip: false, vflip: false, palette: 0 },
                SpritePart { tile: 1, x: -4, y: -8, width: 8, height: 8, hflip: false, vflip: false, palette: 0 },
            ]],
        };
        let bundle = Bundle { sprites: vec![sheet], ..Bundle::default() };
        let graphics = Graphics::of(&bundle).with_numbers(&assets);

        let img = sprite_frame(&graphics, &c, sprite, 0, 1).expect("renders cropped body sprite");
        // Shadow (part 0) was skipped and transparent margins cropped down to the single 1x1 body pixel in palette 1 (green).
        assert_eq!((img.width, img.height), (1, 1));
        assert_eq!(img.rgba, [0, 0xFF, 0, 0xFF]);

        // When `load_sets_part_palette` is false, `sprite_frame` must not shift `palette_index` by `part.palette`
        // (matching frame-0 battle rendering in games where animation load leaves `part_palette` unset).
        c.rules.as_mut().unwrap().effects.load_sets_part_palette = false;
        let mut pal16 = [0u16; 16];
        pal16[2] = 0x7C00; // blue (wrong palette if 1 + 15 were used)
        let mut palettes = vec![pal0, pal1];
        palettes.resize(16, pal0);
        palettes.push(pal16);
        let bug_sheet = SpriteSheet {
            category: testing::NAVI_SPRITE.category,
            index: testing::NAVI_SPRITE.index,
            animations: vec![vec![SpriteFrame { tileset: 0, palette_set: 0, parts: 0, duration: 1, flags: 0 }]],
            tilesets: vec![Tiles { pixels: bundle.sprites[0].tilesets[0].pixels.clone() }],
            palette_sets: vec![palettes],
            part_lists: vec![vec![
                SpritePart { tile: 0, x: -4, y: 0, width: 8, height: 8, hflip: false, vflip: false, palette: 15 },
                SpritePart { tile: 1, x: -4, y: -8, width: 8, height: 8, hflip: false, vflip: false, palette: 15 },
            ]],
        };
        let bug_bundle = Bundle { sprites: vec![bug_sheet], ..Bundle::default() };
        let bug_graphics = Graphics::of(&bug_bundle).with_numbers(&assets);
        let bug_img = sprite_frame(&bug_graphics, &c, sprite, 0, 1).expect("renders bug-style sprite in exact palette");
        assert_eq!(bug_img.rgba, [0, 0xFF, 0, 0xFF]);

        // When `load_sets_part_palette` is true, part 0's palette offset applies once to the whole sprite.
        c.rules.as_mut().unwrap().effects.load_sets_part_palette = true;
        let shifted_img = sprite_frame(&bug_graphics, &c, sprite, 0, 1).expect("renders shifted palette");
        assert_eq!(shifted_img.rgba, [0, 0, 0xFF, 0xFF]);

        // Bottom-anchoring a shorter sprite inside a taller shared preview height pads transparent rows on top
        // so both sprites render at identical pixel scale and share a ground baseline (`S-345`).
        let anchored = sprite_frame_anchored(&graphics, &c, sprite, 0, 1, Some(6)).expect("renders anchored sprite");
        assert_eq!((anchored.width, anchored.height), (1, 6));
        assert!(anchored.rgba[..5 * 4].iter().all(|&b| b == 0), "top padding rows must stay transparent");
        assert_eq!(&anchored.rgba[5 * 4..], &[0, 0xFF, 0, 0xFF], "sprite body must sit on the bottom baseline");

        // The same pose can be the start of a one-shot attack or a looping idle.
        let mut motion = bundle;
        let frames = &mut motion.sprites[0].animations;
        let first = SpriteFrame { duration: 8, ..frames[0][0] };
        let last = SpriteFrame { duration: 3, flags: saito_assets::FRAME_LAST, ..first };
        frames.push(vec![first, last]);
        frames.push(vec![first, SpriteFrame { flags: last.flags | saito_assets::FRAME_LOOP, ..last }]);
        let view = Graphics::of(&motion).with_numbers(&assets);
        assert_eq!(idle_layers(&view, &c, sprite, 1, 1, true).unwrap().len(), 1);
        let idle = idle_layers(&view, &c, sprite, 2, 1, true).unwrap();
        assert_eq!(idle.iter().map(|p| p.ticks).collect::<Vec<_>>(), [8, 3]);
        assert_eq!(idle[0].image, img);

        // Including ground shadow keeps part 0 (color 1 -> transparent? pal1[1] is 0 -> test with opaque shadow).
        let mut pal1_with_shadow = pal1;
        pal1_with_shadow[1] = 0x001F; // red shadow in palette 1
        let mut shadow_bundle = motion;
        shadow_bundle.sprites[0].palette_sets[0][1] = pal1_with_shadow;
        let shadow_view = Graphics::of(&shadow_bundle).with_numbers(&assets);
        let with_shadow = sprite_frame_with_shadow_anchored(&shadow_view, &c, sprite, 0, 1, None).expect("with shadow");
        assert!(with_shadow.height > img.height, "shadow extends frame below body");
        let sh_only = shadow_layers(&shadow_view, &c, sprite, 0, 1).expect("shadow only");
        assert_eq!(sh_only.len(), 1);
        assert_eq!((sh_only[0].image.width, sh_only[0].image.height), (8, 8));
    }

    #[test]
    fn element_icon_uses_frame_palette_when_patch_is_palette_9() {
        use saito_assets::{Bundle, CustomLayout, CustomScreen, MapPatch, PatchList};
        use saito_battle::content::ChipFamily;

        // EXE1/OSS draw element icons on palette 9 (frame_palettes[0]), whereas icon_palette
        // holds unrelated chip-icon colors (e.g. slot 7 is blue in FRAME_PAL vs bright red in ICON_PAL).
        let mut frame_pal = [0u16; 16];
        frame_pal[7] = 0x7C00; // blue in BGR555
        let mut icon_pal = [0u16; 16];
        icon_pal[7] = 0x001F; // red in BGR555
        let custom = CustomScreen {
            layout: CustomLayout { element: 0x150, ..CustomLayout::default() },
            window_patches: PatchList {
                first_tile: 0x150,
                patches: vec![MapPatch { x: 3, y: 10, width: 2, height: 2, palette: 9, by_column: false }],
            },
            frame_palettes: vec![frame_pal],
            icon_palette: icon_pal,
            elements: Tiles { pixels: vec![7u8; 4 * Tiles::TILE] },
            element_colors: vec![[0u16; 6]],
            ..CustomScreen::default()
        };
        let bundle = Bundle { custom, ..Bundle::default() };
        let graphics = Graphics::of(&bundle);
        let img = element_icon(&graphics, ChipFamily(0)).expect("renders palette-9 element icon");
        assert_eq!(&img.rgba[..4], &[0, 0, 0xFF, 0xFF], "must sample frame_palettes[0], not icon_palette");

        // Games drawing element icons on palette 11 keep using icon_palette + element_colors.
        let mut pal11_custom = bundle.custom.clone();
        pal11_custom.window_patches.patches[0].palette = 11;
        let pal11_bundle = Bundle { custom: pal11_custom, ..Bundle::default() };
        let pal11_graphics = Graphics::of(&pal11_bundle);
        let pal11_img = element_icon(&pal11_graphics, ChipFamily(0)).expect("renders palette-11 element icon");
        assert_eq!(&pal11_img.rgba[..4], &[0xFF, 0, 0, 0xFF], "palette-11 element icon keeps icon_palette");
    }

    #[test]
    fn emblem_svg_recolors_tactics_drawing_with_navi_palette() {
        use saito_assets::{Bundle, CustomScreen, Emblem, Hud, TacticsScreen, shapes};

        let mut palette = [0u16; 16];
        palette[4] = 0x001F; // pure red in BGR555 -> #ff0000
        let drawing = shapes::from_svg(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128" viewBox="0 0 16 16"><circle cx="8" cy="8" r="7" fill="#000000" data-color="4"/></svg>"##,
        )
        .expect("valid emblem svg");
        let mut tactics = TacticsScreen::default();
        tactics.shapes.emblems.push(("megaman".into(), drawing));
        let bundle = Bundle {
            custom: CustomScreen {
                emblems: vec![Emblem { navi: "megaman".into(), tiles: Tiles::default(), palette }],
                ..CustomScreen::default()
            },
            hud: Hud { tactics: Some(tactics), ..Hud::default() },
            ..Bundle::default()
        };
        let graphics = Graphics::of(&bundle);
        let svg = emblem_svg(&graphics, "megaman").expect("recolored emblem svg");
        assert!(svg.contains(r##"fill="#ff0000""##), "expected palette color in SVG: {svg}");
        assert!(emblem_svg(&graphics, "missing").is_none());
    }

    #[test]
    fn navi_portrait_draws_back_to_front_with_first_part_palette() {
        use saito_assets::{Bundle, SpriteFrame, SpritePart, SpriteSheet};
        use saito_battle::content::testing;
        let mut c = testing::build();
        c.define().unwrap();
        let sprite = testing::sprite_named(&c, "test-navi");
        let navi = saito_content_api::NaviHandle(0);
        c.defs.navis[navi.0 as usize].record.run_message.portrait = Some(sprite);
        let assets = testing::asset_numbers(&c);

        // Tile 0 (back, part 0): solid green 8x8; tile 1 (front, part 1): single red pixel at (0,0).
        let back_tile = vec![2u8; Tiles::TILE];
        let mut front_tile = vec![0u8; Tiles::TILE];
        front_tile[0] = 1;
        let mut pixels = back_tile;
        pixels.extend_from_slice(&front_tile);

        let pal0 = [0u16; 16];
        let mut pal1 = [0u16; 16];
        pal1[1] = 0x001F; // red
        pal1[2] = 0x03E0; // green
        let sheet = SpriteSheet {
            category: testing::NAVI_SPRITE.category,
            index: testing::NAVI_SPRITE.index,
            animations: vec![
                vec![SpriteFrame { tileset: 0, palette_set: 0, parts: 0, duration: 1, flags: 0x80 }],
                vec![
                    SpriteFrame { tileset: 0, palette_set: 0, parts: 0, duration: 40, flags: 0 },
                    SpriteFrame { tileset: 0, palette_set: 0, parts: 1, duration: 6, flags: 0x80 },
                ],
            ],
            tilesets: vec![Tiles { pixels }],
            palette_sets: vec![vec![pal0, pal1]],
            part_lists: vec![
                vec![
                    SpritePart { tile: 0, x: -4, y: -4, width: 8, height: 8, hflip: false, vflip: false, palette: 1 },
                    SpritePart { tile: 1, x: -4, y: -4, width: 8, height: 8, hflip: false, vflip: false, palette: 0 },
                ],
                vec![SpritePart { tile: 0, x: -4, y: -4, width: 8, height: 8, hflip: false, vflip: false, palette: 1 }],
            ],
        };
        let bundle = Bundle { sprites: vec![sheet], ..Bundle::default() };
        let graphics = Graphics::of(&bundle).with_numbers(&assets);

        let still = navi_portrait(&graphics, &c, navi).expect("still portrait");
        assert_eq!((still.width, still.height), (8, 8));
        // Last part (part 1) sits in front of part 0; pixel (1,0) falls through to part 0.
        assert_eq!(&still.rgba[0..4], &[0xFF, 0, 0, 0xFF]);
        assert_eq!(&still.rgba[4..8], &[0, 0xFF, 0, 0xFF]);

        let layers = navi_portrait_layers(&graphics, &c, navi).expect("blink layers");
        assert_eq!(layers.iter().map(|l| l.ticks).collect::<Vec<_>>(), [40, 6]);
        assert_eq!(&layers[1].image.rgba[0..4], &[0, 0xFF, 0, 0xFF]);
    }
}
