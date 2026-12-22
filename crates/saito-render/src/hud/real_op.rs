//! Controller 3's battlefield reticle and chip selector. A single console uses BR4J's bottom row.
//! Both consoles share the field, so each gets a column below its own HP.

use super::{BLANK_BOX, FIELD_LAYER, HudState, block, name_glyphs, on_screen, result_started};
use crate::audit::Problems;
use crate::compose::{Anchor, Layer, SpritePart};
use crate::fonts;
use crate::objects::{SpriteList, View, project, project_fine, project_hud, project_hud_fine};
use crate::seat::{Seat, Shows};
use crate::textlayer::{Align, Ink, Plane, Rect, TextItem, TextSink};
use crate::vfont::{Lettering, LetteringFont, Role};
use saito_assets::{Bundle, Hud, Palette, RealOpBar};
use saito_battle::{Battle, content::ChipClass};
use saito_battle::tactics::{TacticsPhase, is_valid_target};

const WIDTH: i32 = 80;
const HEIGHT: i32 = 16;
const COLUMN_Y: i32 = 20;
const ROW_Y: i32 = 144;

pub(super) fn bar<'a>(b: &Battle, hud: &'a Hud, seat: Seat) -> Option<&'a RealOpBar> {
    let bar = hud.real_op_bar.as_ref()?;
    // BR4J 0x0801FCC8 hides the cursor (bit 25), leaving the row (bit 24).
    // The shared columns overlap the two menus, and bottom chatboxes
    // occupy the row even when the frame extends below the dialogue.
    if result_started(b) || (seat.both() && (seat.shows != Shows::Own || b.tactics.is_some())) {
        return None;
    }
    if let Some(tactics) = &b.tactics
        && matches!(
            tactics.sides[seat.side as usize & 1].phase,
            TacticsPhase::PromptOpening
                | TacticsPhase::OpponentPrompt { .. }
                | TacticsPhase::PromptClosing { .. }
                | TacticsPhase::RunMessage { .. }
        )
    {
        return None;
    }
    Some(bar)
}

// BR4J 0x080B40FC: signed vertical offset per NaviStats +0x23 for the battlefield reticle.
const RETICLE_Y: [i8; 23] = [
    -55, -67, -59, -84, -64, -72, -60, -62, -70, -79, -60, -60,
    -77, -59, -59, -60, -88, -84, -75, -48, -78, -82, -80,
];

// BR4J 0x08016620: signed (dx, dy) per NaviStats +0x23 for the Controller-3 Atk+/Navi+ label.
const BONUS_OFFSETS: [(i8, i8); 23] = [
    (-8, -55), (-8, -67), (-8, -59), (-12, -84), (0, -64), (-5, -72),
    (-4, -72), (-1, -62), (-5, -70), (-9, -79), (-4, -60), (-6, -60),
    (-9, -77), (-8, -59), (-8, -59), (-8, -75), (-8, -88), (-8, -84),
    (-8, -75), (-4, -48), (-8, -78), (-8, -82), (-8, -80),
];

// BR4J actor 0x82 (0x080B401C / 0x080B4052). Each console sees its own
// committed target. Both consoles use the same field projection in spectator mode.
pub(super) fn draw_reticle<'a>(
    b: &Battle,
    assets: &'a Bundle,
    side: u8,
    view: &View,
    smooth: crate::smooth::Smooth,
    list: &mut SpriteList<'a>,
    text: &mut TextSink,
) {
    let other = side ^ 1;
    if b.round.battle_time == 0 || b.is_battle_over() || !b.sees(side, other) {
        return;
    }
    let targets = [b.real_op_tactics[side as usize].target, b.player(other)];
    let Some(r) = targets.into_iter().flatten().find(|&r| is_valid_target(b, side, r)) else { return };
    let o = b.objects.get(r);
    // BR4J 0x080B4092..0x080B40AE: player targets lift by (-0x080B40FC[idx].y - 16) << 15.
    // Keep the half pixel in Z. Nameless field objects use their own origin.
    let id = b.content.identity(o.identity);
    let y = if id.chip_icons_at.is_some() {
        RETICLE_Y.get(usize::from(id.record.ai_index)).copied().or_else(|| id.chip_icons_at.map(|(_, y)| y))
    } else {
        None
    };
    let lift = y.map_or(0, |y| (-i32::from(y) - 16) << 15);
    let pos = (o.pos.x, o.pos.y, o.pos.z.wrapping_add(lift));
    let p = project(pos, view);
    let fine = project_fine(pos, view);
    let Some(sheet) = assets.real_op_reticle() else { return };
    let Some(frames) = sheet.animations.first() else { return };
    let Some(frame) = frames.get(sheet.frame_index(0, b.round.battle_time, true)) else { return };
    let Some((parts, tiles, palettes)) = crate::lookups::frame_parts(sheet, frame) else { return };
    let Some(palette) = palettes.first() else { return };
    let palette = palette.map(|c| crate::compose::apply_fade(c, view.fade));
    // Adding 20 to both Y and Z puts the ring in front without moving it on screen.
    let bucket = p.ground + 20 + 0x40 + 2;
    list.anchor = Anchor::CENTER;
    // Both halves use the same 16x32 tiles, overlapping by one column.
    // Follow the sheet's tileset sequence (0, 1, 2, 1), including its return stroke.
    let drawing = assets.hud.tactics.as_ref()
        .and_then(|t| t.shapes.lock_on.get(frame.tileset as usize))
        .filter(|_| text.draws_shapes() && parts.iter().all(|p| (p.tile, p.width, p.height) == (0, 16, 32)));
    let tag = drawing.map(|_| text.tag());
    text.anchor = list.anchor;
    let group = parts
        .iter()
        .map(|part| {
            let x = p.x + i32::from(part.x);
            let y = p.y + i32::from(part.y);
            let mut sprite = SpritePart {
                first_tile: part.tile as usize,
                hflip: part.hflip,
                vflip: part.vflip,
                ..block(tiles, part.width, part.height, palette, x, y)
            };
            if let (Some(d), Some(tag)) = (drawing, tag) {
                let offset = if smooth.on { (fine.x, fine.y) } else { (0, 0) };
                crate::tactics::draw_control_part(text, tag, &mut sprite, d, offset);
            }
            (2, bucket, sprite, (fine.x, fine.y))
        })
        .collect();
    list.insert_tagged_group(group, tag);
}

// BR4J 0x08016570 checks the confirmed hand, independent of the three selectable chips.
// The pending bonus stays over its owner until a chip takes its place.
pub(super) fn draw_bonus<'a>(
    b: &Battle,
    bar: &'a RealOpBar,
    seat: Seat,
    view: &View,
    smooth: crate::smooth::Smooth,
    list: &mut SpriteList<'a>,
    text: &mut TextSink,
) {
    let side = seat.side as usize;
    let op = &b.sides[side];
    let (key, label, amount) = if op.special_attack_bonus != 0 {
        ("bonus.attack", 0, op.special_attack_bonus)
    } else {
        ("bonus.navi", 1, op.special_navi_bonus)
    };
    let (number, digits) = match amount {
        10 => (2, "+10"),
        20 => (3, "+20"),
        30 => (4, "+30"),
        _ => return,
    };
    if b.hands[side].next_chip().is_some() || b.round.battle_time == 0 || b.is_battle_over() {
        return;
    }
    let Some(r) = b.player(seat.side) else { return };
    let o = b.objects.get(r);
    let id = b.content.identity(o.identity);
    let Some((dx, dy)) = BONUS_OFFSETS
        .get(usize::from(id.record.ai_index))
        .copied()
        .or_else(|| id.chip_icons_at.map(|(dx, dy)| (dx - 8, dy)))
    else {
        return;
    };
    let pos = (o.pos.x, o.pos.y, o.pos.z);
    let p = project_hud(pos, view);
    if !on_screen(p) || crate::objects::combatant_parked_offscreen(b, r) {
        return;
    }
    let x = seat.about(p.x, i32::from(dx), 24);
    let y = p.y + i32::from(dy);
    let fine = project_hud_fine(pos, view);
    let pal = bar.cursor_palette;
    let title = text.strings.lettering(&b.content, key)
        .filter(|s| text.takes_lettering(s) && text.takes_lettering_in(digits, LetteringFont::Numbers));
    list.anchor = Anchor::CENTER;
    text.anchor = Anchor::CENTER;
    let tag = title.map(|title| {
        let tag = text.tag();
        // BR4J centers kana over the digits. Center Chinese over the whole
        // amount, including the six-pixel plus on the left in either seat.
        let amount = Rect::new(x, y + 8, 18, 8);
        let mut heading = Rect::new(x, y, 24, 8);
        if text.strings.language().is_some_and(|lang| lang.starts_with("zh")) {
            heading.x -= (heading.w - amount.w) / 2;
        }
        for (words, font, rect) in [(title, LetteringFont::Display, heading), (digits, LetteringFont::Numbers, amount)] {
            let role = Role::Lettering(Lettering { font, ..Lettering::wide(1, 6) });
            text.push(Plane::Sprite(tag), TextItem {
                align: Align::Center,
                fine: if smooth.on { (fine.x, fine.y) } else { (0, 0) },
                ink: Some(Ink { fill: vec![pal[7]], rim: Some(pal[8]), rim_width: 1.0, stepped: false }),
                ..TextItem::new(words, role, rect, pal[7], None)
            });
        }
        tag
    });
    // Keep both sprites for depth and OAM even with vector lettering.
    let rows = [label, number].into_iter().enumerate().map(|(i, row)| {
        let (tiles, first_tile) = if tag.is_some() { (&*BLANK_BOX, 0) } else { (&bar.bonus_rows, 4 * row) };
        SpritePart { first_tile, ..block(tiles, 32, 8, pal, x, y + 8 * i as i32) }
    }).collect();
    list.insert_placed(FIELD_LAYER, 2, rows, tag, (fine.x, fine.y));
}

// BR4J 0x080166CC and 0x080166E4. Other classes use the first pair.
fn frame(class: ChipClass, gauge: u16) -> (usize, usize) {
    let index = match class {
        ChipClass::Mega => 1,
        ChipClass::Giga => 2,
        _ => 0,
    };
    (index, if saito_battle::hud::operation_gauge_level(gauge) > index { 0 } else { 20 })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw<'a>(
    b: &Battle,
    hud: &'a Hud,
    seat: Seat,
    state: &HudState,
    (hud_layer, names): (&mut Layer, &mut Layer),
    list: &mut SpriteList<'a>,
    text: &mut TextSink,
    problems: &mut Problems,
) -> Option<Rect> {
    let bar = bar(b, hud, seat)?;
    let hand = b.real_op_hud[seat.side as usize & 1]?;
    let (layer, anchor, plane) = if seat.both() {
        // At the field's priority sprites win ties, including over sharp
        // text. Only the opaque parts of a Navi obscure the column.
        names.priority = 2;
        (names, seat.edge(Anchor::TOP_LEFT), Plane::Bg0)
    } else {
        (hud_layer, Anchor::BOTTOM, Plane::Hud)
    };
    layer.keep_to(anchor);
    list.anchor = anchor;
    text.anchor = anchor;
    let gauge = b.gauge_for(seat.side);
    for (i, slot) in hand.slots.iter().enumerate() {
        let Some(chip) = *slot else { continue };
        let (x, y) = if seat.both() {
            (seat.x(0, WIDTH), COLUMN_Y + i as i32 * HEIGHT)
        } else {
            (i as i32 * WIDTH, ROW_Y)
        };
        let (class, start) = frame(b.content.chip(chip).class, gauge);
        let words = text.strings.chip_name(&b.content, chip);
        // BR4J uses the same two plates in three class colors. The Standard
        // plate uses indices 9..12, Mega 1..4, Giga 5..8. The metal ends stay.
        let plate = hud.tactics.as_ref().and_then(|t| t.shapes.hand.get(start / 20));
        let drawn_plate = plate.filter(|_| text.draws_shapes());
        let mark = text.mark();
        let hidden = b.tactics.is_some() && state.inspected_chip.is_some_and(|(slot, tick)| slot as usize == i && tick & 32 != 0);
        if let Some(d) = drawn_plate {
            let color = |_: u8, c: u8| {
                let index = match (class, c) {
                    (1 | 2, 9..=12) => (class - 1) * 4 + usize::from(c - 8).min(if start == 0 { 2 } else { 4 }),
                    _ => c as usize,
                };
                bar.palette[index]
            };
            let drawn = crate::shapes::drawn(d, color, (false, false), None);
            text.push(plane, crate::shapes::item(drawn, (x, y), (WIDTH, HEIGHT)));
        } else {
            for k in 0..20 {
                if let Some(tile) = bar.frames[class].get(start + k) {
                    layer.draw_tile(tile, &bar.palette, x + (k % 10) as i32 * 8, y + (k / 10) as i32 * 8, false, false);
                }
            }
        }

        // 0x08016484 clears only the name while bit 5 of the timer is set.
        if hidden {
            continue;
        }

        // The name has eight cells between the cursor caps. Keep localized
        // names inside that same box, including SP and DS suffixes.
        let pal = &hud.hp_palettes[0];
        let mut drew_foreground = false;
        if text.takes(words, Role::FittedCell) {
            let rect = Rect::new(x + 8, y, 64, HEIGHT);
            let item = TextItem {
                align: if text.left_align_chip_names { Align::Left } else { Align::Center },
                // Leave one pixel for the outline of an eight-cell name.
                clip: Rect::new(x + 7, y, 66, HEIGHT),
                ink: Some(Ink { fill: vec![pal[1]], rim: Some(pal[2]), rim_width: 1.0, stepped: true }),
                ..TextItem::new(words, Role::FittedCell, rect, pal[1], Some(pal[2]))
            };
            text.push(plane, item);
        } else {
            let glyphs = name_glyphs(b, hud, words, chip, problems);
            let left = if seat.both() { (WIDTH - glyphs.len() as i32 * 8) / 2 } else { 8 };
            for (col, glyph) in glyphs.into_iter().enumerate() {
                for half in 0..2 {
                    if let Some(tile) = bar.font.get(2 * glyph as usize + half) {
                        layer.draw_tile(tile, pal, x + left + col as i32 * 8, y + half as i32 * 8, false, false);
                    }
                }
            }
            drew_foreground = true;
        }
        if b.tactics.is_none() && i == hand.cursor as usize && !hand.shuffling {
            let phase = state.real_op_tick / 6;
            if seat.both() {
                drew_foreground |= column_mark(layer, text, bar, hud.tactics.as_ref(), (x, y), seat.mirrored(), phase as usize % 2);
            } else {
                cursor(bar, hud.tactics.as_ref(), list, text, x, phase);
            }
        }
        if drawn_plate.is_some() && drew_foreground && let Some((_, item)) = text.since(mark).next() {
            crate::tactics::keep_foreground(item, layer, y);
        }
    }
    // The menu owns all input and the space above the row.
    if b.tactics.is_some() {
        return None;
    }

    // BR4J 0x0801731E starts the label immediately. 0x08015802 hides it
    // at 32 remaining and restores it at 16. Keep both hands visible.
    if hand.shuffling && !(17..=32).contains(&state.shuffle_remaining) {
        let pos = if seat.both() {
            // Stagger the two notices in the gap between the columns so
            // they never cover a chip or each other, even at 240 pixels.
            (seat.x(WIDTH + 2, 64), COLUMN_Y + if seat.mirrored() { 2 * HEIGHT } else { 0 })
        } else {
            (88, ROW_Y - HEIGHT)
        };
        let (glyphs, _) = hud.glyphs("SHUFFLE!");
        fonts::layer_line(text, plane, layer, hud, &glyphs, &hud.hp_palettes[0], pos);
    }

    // Only the local bottom row accepts clicks. The renderer applies the
    // same anchor and jitter as the tiles after drawing the HUD.
    (!seat.both() && !hand.shuffling && hand.slots.iter().any(Option::is_some)).then_some(Rect::new(0, ROW_Y, 3 * WIDTH, HEIGHT))
}

// BR4J 0x080164CC. Three top frames and two end frames run in parallel.
fn cursor<'a>(
    bar: &'a RealOpBar,
    tactics: Option<&saito_assets::TacticsScreen>,
    list: &mut SpriteList<'a>,
    text: &mut TextSink,
    x: i32,
    phase: u8,
) {
    let pal = bar.cursor_palette;
    let (arrow, sides) = (phase as usize % 3, phase as usize % 2);
    let top = SpritePart {
        priority: 0,
        first_tile: 8 * arrow,
        ..block(&bar.cursor_top, 32, 16, pal, x + 24, ROW_Y - 16)
    };
    let cap = |dx, hflip| SpritePart {
        priority: 0,
        hflip,
        first_tile: 2 * sides,
        ..block(&bar.cursor_sides, 8, 16, pal, x + dx, ROW_Y)
    };
    // Direct inserts go to the front. Keep the original order even at the sprite limit.
    let ends = tactics.and_then(|t| t.shapes.cursor_sides.get(sides));
    crate::tactics::control(list, text, 3, cap(72, true), ends);
    crate::tactics::control(list, text, 3, cap(0, false), ends);
    crate::tactics::control(list, text, 3, top, tactics.and_then(|t| t.shapes.cursor_top.get(arrow)));
}

// The columns share the hand cursor's ends but stay on BG0 behind field
// sprites. Return whether the plate needs a cutout for foreground tiles.
fn column_mark(
    layer: &mut Layer,
    text: &mut TextSink,
    bar: &RealOpBar,
    tactics: Option<&saito_assets::TacticsScreen>,
    (x, y): (i32, i32),
    right: bool,
    frame: usize,
) -> bool {
    // Retain the screen-side colors even when the spectator swaps players.
    let mut pal: Palette = [0; 16];
    (pal[9], pal[2]) = if right { (0x7EE8, 0x5502) } else { (0x2D9F, 0x1493) };
    pal[11] = 0x7FFF;
    let ends = tactics.and_then(|t| t.shapes.cursor_sides.get(frame)).filter(|_| text.draws_shapes());
    for (left, flip) in [(x, false), (x + WIDTH - 8, true)] {
        if let Some(d) = ends {
            let drawn = crate::shapes::drawn(d, |_, c| pal[c as usize], (flip, false), None);
            text.push(Plane::Bg0, crate::shapes::item(drawn, (left, y), (8, HEIGHT)));
        } else {
            for half in 0..2 {
                if let Some(tile) = bar.cursor_sides.get(2 * frame + half) {
                    layer.draw_tile(tile, &pal, left, y + 8 * half as i32, flip, false);
                }
            }
        }
    }
    ends.is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_battle::content::testing;
    use saito_content_api::RealOpHud;

    fn battle() -> Battle {
        Battle::new(testing::round_setup(testing::LINK_BATTLE, testing::stats(100)), testing::content())
    }

    #[test]
    fn frames_switch_at_each_gauge_threshold() {
        for (class, index, cost) in [
            (ChipClass::Standard, 0, 0x1500),
            (ChipClass::Mega, 1, 0x2A00),
            (ChipClass::Giga, 2, 0x4000),
            (ChipClass::Special, 0, 0x1500),
        ] {
            assert_eq!(frame(class, cost - 1), (index, 20));
            assert_eq!(frame(class, cost), (index, 0));
        }
    }

    #[test]
    fn single_cursor_cycles_both_parts_without_a_full_gauge_and_stops_on_pause() {
        let mut b = battle();
        b.real_op_hud[0] = Some(RealOpHud::default());
        b.paused = false;
        let bar = RealOpBar::default();
        let mut state = HudState::default();
        for tick in 0..=36 {
            let mut list = SpriteList::default();
            let mut text = TextSink::new(crate::textlayer::Enhancements::NONE, None);
            cursor(&bar, None, &mut list, &mut text, 80, state.real_op_tick / 6);
            let parts = list.into_parts();
            assert_eq!(parts.len(), 3);
            assert_eq!((parts[0].x, parts[0].y, parts[0].first_tile), (104, 128, tick / 6 % 3 * 8));
            assert_eq!((parts[1].x, parts[1].first_tile), (80, tick / 6 % 2 * 2));
            assert_eq!((parts[2].x, parts[2].hflip), (152, true));
            state.tick(&b, 0);
        }
        b.paused = true;
        state.tick(&b, 0);
        assert_eq!(state.real_op_tick, 1);
    }

    #[test]
    fn battle_hand_plate_stays_vector_and_preserves_column_mark() {
        use crate::compose::Layer;
        use crate::seat::At;
        use crate::textlayer::Enhancements;
        use crate::vfont::VectorFont;
        use saito_assets::shapes::{Drawing, TacticsShapes};
        use saito_assets::{TacticsScreen, Tiles};

        let mut b = battle();
        let chip = saito_content_api::ChipHandle(0);
        b.real_op_hud[0] = Some(RealOpHud { slots: [Some(chip), None, None], cursor: 0, ..RealOpHud::default() });
        assert!(b.tactics.is_none());

        let mut bar = RealOpBar::default();
        bar.palette[1] = 0x7FFF;
        bar.frames[0] = Tiles { pixels: vec![1; 40 * Tiles::TILE] };
        bar.cursor_sides = Tiles { pixels: vec![9; 4 * Tiles::TILE] };

        let plate = Drawing { size: [WIDTH as u16, HEIGHT as u16], ..Drawing::default() };
        let hud = Hud {
            real_op_bar: Some(bar),
            tactics: Some(TacticsScreen {
                shapes: Box::new(TacticsShapes { hand: vec![plate.clone(), plate], ..TacticsShapes::default() }),
                ..TacticsScreen::default()
            }),
            ..Hud::default()
        };

        let font = VectorFont::bundled();
        let state = HudState::default();

        // Single-console battle: hand plate is queued as a vector drawing instead of pixel tiles.
        let mut hud_layer = Layer::new(0, 3);
        let mut names = Layer::new(0, 0);
        let mut list = SpriteList::default();
        let mut text = TextSink::new(Enhancements::ALL, Some(&font));
        let mut problems = Problems::default();
        let row = draw(&b, &hud, Seat::alone(0), &state, (&mut hud_layer, &mut names), &mut list, &mut text, &mut problems);
        assert_eq!(row, Some(Rect::new(0, ROW_Y, 3 * WIDTH, HEIGHT)));
        assert!(hud_layer.pixels.iter().all(|&px| px == crate::compose::CLEAR));
        let items = text.into_items();
        assert!(items.iter().any(|(plane, item)| *plane == Plane::Hud && item.drawn.is_some() && item.rect == Rect::new(0, ROW_Y, WIDTH, HEIGHT)));

        // Dual-console battle: vector hand plate keeps column_mark pixels visible through `drawn.off`.
        let mut hud_layer = Layer::new(0, 3);
        let mut names = Layer::new(0, 0);
        let mut list = SpriteList::default();
        let mut text = TextSink::new(Enhancements::ALL, Some(&font));
        let mut problems = Problems::default();
        let seat = Seat { side: 0, at: At::Left, shows: Shows::Own };
        draw(&b, &hud, seat, &state, (&mut hud_layer, &mut names), &mut list, &mut text, &mut problems);
        let items = text.into_items();
        let (_, plate_item) = items
            .iter()
            .find(|(plane, item)| *plane == Plane::Bg0 && item.drawn.is_some())
            .expect("vector hand plate in dual-console battle");
        let off = plate_item.drawn.as_ref().and_then(|d| d.off.as_ref()).expect("column_mark cutout mask");
        assert!(off.1.iter().any(|&keep| keep));
    }

    #[test]
    fn lr_and_select_draw_no_hud_indicator_pips() {
        use crate::compose::{CLEAR, Layer};
        use crate::seat::At;
        use crate::textlayer::Enhancements;

        let mut b = battle();
        let chip = saito_content_api::ChipHandle(0);
        let mut bar = RealOpBar::default();
        bar.palette[1] = 0x7FFF;
        bar.frames[0] = saito_assets::Tiles { pixels: vec![1; 40 * saito_assets::Tiles::TILE] };
        let hud = Hud { real_op_bar: Some(bar), ..Hud::default() };
        let state = HudState::default();

        for (pa_mode, pa_count, stance) in [(true, 3, 0), (false, 0, 1), (false, 0, 2)] {
            b.real_op_hud[0] = Some(RealOpHud {
                slots: [Some(chip), Some(chip), Some(chip)],
                cursor: 0,
                pa_mode,
                pa_count,
                stance,
                ..RealOpHud::default()
            });

            // Single-console row: nothing drawn in the band above ROW_Y (y = 140..144).
            let mut hud_layer = Layer::new(0, 3);
            let mut names = Layer::new(0, 0);
            let mut list = SpriteList::default();
            let mut text = TextSink::new(Enhancements::NONE, None);
            let mut problems = Problems::default();
            draw(&b, &hud, Seat::alone(0), &state, (&mut hud_layer, &mut names), &mut list, &mut text, &mut problems);
            for y in (ROW_Y - 4)..ROW_Y {
                let row = &hud_layer.pixels[(y as usize * 240)..((y as usize + 1) * 240)];
                assert!(row.iter().all(|&px| px == CLEAR), "unexpected indicator pixel at y={y} for pa={pa_mode} stance={stance}");
            }

            // Dual-console column: nothing drawn in the band above COLUMN_Y (y = 16..20).
            let mut hud_layer = Layer::new(0, 3);
            let mut names = Layer::new(0, 0);
            let mut list = SpriteList::default();
            let mut text = TextSink::new(Enhancements::NONE, None);
            let mut problems = Problems::default();
            let seat = Seat { side: 0, at: At::Left, shows: Shows::Own };
            draw(&b, &hud, seat, &state, (&mut hud_layer, &mut names), &mut list, &mut text, &mut problems);
            for y in (COLUMN_Y - 4)..COLUMN_Y {
                let row = &names.pixels[(y as usize * 240)..((y as usize + 1) * 240)];
                assert!(row.iter().all(|&px| px == CLEAR), "unexpected dual indicator pixel at y={y} for pa={pa_mode} stance={stance}");
            }
        }
    }
}
