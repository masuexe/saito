//! EXE4.5 Real Operation Tactics screen renderer (`BR4J 0x0801FC8C..0x08021900`).
//!
//! Draws the original ROM's Tactics window (Target selection, Distance
//! selection, 8-frame vertical open/close), MegaMan portrait and emblem,
//! animated cursors, battlefield lock-on reticle, R-button Battle Chip info
//! card viewer, Link Battle opponent-join prompt, and sync waiting label.

use crate::audit::Problems;
use crate::compose::{Anchor, Layer, Size, SpritePart};
use crate::fonts;
use crate::graphics::Graphics;
use crate::objects::{self, SpriteList, View};
use crate::seat::Seat;
use crate::textlayer::{Align, Plane, Rect, TextItem, TextSink};
use crate::vfont::Role;
use saito_assets::shapes::Drawing;
use saito_assets::{Bundle, Palette, TacticsScreen, Tiles};
use saito_battle::Battle;
use saito_battle::content::{ChipClass, ChipFlags, VariableDamageShows};
use saito_battle::custom::chatbox::PortraitLook;
use saito_battle::object::ObjectRef;
use saito_battle::tactics::{MAX_DISTANCE, MIN_DISTANCE, TARGETS_PER_PAGE, TacticsPhase, TacticsSideState, WINDOW_MAX_HEIGHT};
use saito_content_api::ChipHandle;

const FRONT_LAYER: usize = 0;
const WINDOW_SPRITE_BUCKET: usize = 2;
const CURSOR_BUCKET: usize = 3;
const PORTRAIT_BUCKET: usize = 3;

/// List rows and field sprites select the same battle object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Target(ObjectRef),
    /// Step the target list by `-1` (previous page) or `+1` (next page).
    TargetPage(i8),
    Distance(u8),
    /// Link Battle opponent-join prompt (`0` = Yes, `1` = No).
    OpponentPrompt(u8),
    Chip(u8),
    CloseChip,
}

/// Front-to-back compositing order matching `compose::draw_part`:
/// lower numerical sprite `priority` wins first, then larger depth `bucket`,
/// then later `draw_seq`.
pub(crate) type MaskOrder = (std::cmp::Reverse<u8>, i32, usize);

/// Opaque sprite-pixel hit mask for a battlefield Tactics target in frame pixels.
#[derive(Clone, Debug)]
pub(crate) struct TargetMask {
    pub target: ObjectRef,
    pub order: MaskOrder,
    /// Tight bounding box of opaque drawn pixels in frame coordinates.
    pub bounds: Rect,
    /// Packed 1-bit row-major opacity bitmap (`bounds.w * bounds.h` bits).
    bits: Vec<u64>,
}

impl TargetMask {
    pub(crate) fn from_points(target: ObjectRef, order: MaskOrder, points: &[(i16, i16)]) -> Option<Self> {
        let &(x0, y0) = points.first()?;
        let (mut min_x, mut max_x, mut min_y, mut max_y) = (x0, x0, y0, y0);
        for &(x, y) in &points[1..] {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
        let w = i32::from(max_x) - i32::from(min_x) + 1;
        let h = i32::from(max_y) - i32::from(min_y) + 1;
        let mut bits = vec![0u64; ((w * h) as usize).div_ceil(64)];
        for &(x, y) in points {
            let idx = ((i32::from(y) - i32::from(min_y)) * w + (i32::from(x) - i32::from(min_x))) as usize;
            bits[idx / 64] |= 1u64 << (idx % 64);
        }
        Some(Self { target, order, bounds: Rect::new(i32::from(min_x), i32::from(min_y), w, h), bits })
    }

    pub(crate) fn contains(&self, x: i32, y: i32) -> bool {
        if x < self.bounds.x
            || x >= self.bounds.x + self.bounds.w
            || y < self.bounds.y
            || y >= self.bounds.y + self.bounds.h
        {
            return false;
        }
        let idx = ((y - self.bounds.y) * self.bounds.w + (x - self.bounds.x)) as usize;
        (self.bits[idx / 64] & (1u64 << (idx % 64))) != 0
    }
}

pub(crate) fn preview_cursor(st: &TacticsSideState, target_preview: Option<ObjectRef>) -> usize {
    target_preview
        .and_then(|obj| st.targets.iter().position(|&r| r == obj))
        .unwrap_or(st.target_cursor as usize)
}

fn target_row_y(row: usize) -> i32 {
    73 + row as i32 * 16
}

fn distance_x(distance: u8) -> i32 {
    0x58 - i32::from(distance) * 16
}

/// Local pointer previews shown while ordinary GBA button pulses catch up.
#[derive(Clone, Copy, Debug, Default)]
pub struct Previews {
    pub distance: Option<u8>,
    pub target: Option<ObjectRef>,
    pub prompt: Option<u8>,
    pub chip: Option<u8>,
}

fn preview_chip(b: &Battle, side: u8, actual: u8, preview: Option<u8>) -> u8 {
    preview
        .filter(|&p| {
            b.real_op_hud[side as usize & 1]
                .is_some_and(|h| h.slots.get(p as usize).copied().flatten().is_some())
        })
        .unwrap_or(actual)
}

/// Geometry collected alongside Tactics hitboxes in last-frame pixels.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct HitLayout {
    /// First index in `tactics_targets` that belongs to battlefield sprites.
    pub field_start: usize,
    /// Clipped battlefield region right of the Tactics menu (Target phase only).
    pub field_rect: Option<Rect>,
    /// Full last-frame viewport in frame pixels while an interactive Tactics screen is drawn.
    pub viewport: Option<Rect>,
    /// Left Tactics window body (`Target` / `Distance`), where dead space must not dismiss the menu.
    pub menu_rect: Option<Rect>,
    /// Wheel-scrollable target list region when more than four targets are present.
    pub scroll_rect: Option<Rect>,
}

/// Match the top-left menu and the centered battlefield in last-frame pixels.
#[allow(clippy::too_many_arguments)]
pub(crate) fn hit_boxes(
    b: &Battle,
    hud: &saito_assets::Hud,
    view: &View,
    size: Size,
    jitter: (i32, i32),
    target_preview: Option<ObjectRef>,
    chip_preview: Option<u8>,
    masks: &[TargetMask],
    out: &mut Vec<(Choice, Rect)>,
) -> HitLayout {
    let Some(tactics) = &b.tactics else { return HitLayout { field_start: out.len(), ..Default::default() } };
    let st = &tactics.sides[view.side() as usize];
    let displayed_chip = match st.phase {
        TacticsPhase::ChipInfo { slot, .. } => Some(preview_chip(b, view.side(), slot, chip_preview)),
        _ => None,
    };
    // The hand is bottom-centered even when the menu is at the top left.
    // Test it first so a panel actor behind it cannot take the click.
    if matches!(st.phase, TacticsPhase::Target | TacticsPhase::Distance | TacticsPhase::ChipInfo { .. })
        && let Some(hand) = b.real_op_hud[view.side() as usize]
    {
        let (x, y) = size.origin(Anchor::BOTTOM);
        for (slot, chip) in hand.slots.iter().enumerate() {
            if chip.is_none() {
                continue;
            }
            let open = displayed_chip.is_some_and(|current| current as usize == slot);
            let choice = if open { Choice::CloseChip } else { Choice::Chip(slot as u8) };
            out.push((choice, Rect::new(x + slot as i32 * 80 - jitter.0, y + 144 - jitter.1, 80, 16)));
        }
    }
    let viewport = Rect::new(0, 0, size.width as i32, size.height as i32);
    let (x, y) = size.origin(Anchor::TOP_LEFT);
    let (x, y) = (x - jitter.0, y - jitter.1);
    let menu_rect = Rect::new(x, y + 8, 116, 136);
    match st.phase {
        TacticsPhase::Target => {
            let cursor = preview_cursor(st, target_preview);
            let start = cursor / TARGETS_PER_PAGE * TARGETS_PER_PAGE;
            for (row, &obj) in st.targets.iter().skip(start).take(TARGETS_PER_PAGE).enumerate() {
                out.push((Choice::Target(obj), Rect::new(x + 8, y + target_row_y(row), 96, 16)));
            }
            let scroll_rect = if st.targets.len() > TARGETS_PER_PAGE {
                // Up/down scroll arrows sit in the right gutter (`x + 104`, `y = 74 / 128`).
                out.push((Choice::TargetPage(-1), Rect::new(x + 104, y + 70, 12, 16)));
                out.push((Choice::TargetPage(1), Rect::new(x + 104, y + 124, 12, 16)));
                Some(menu_rect)
            } else {
                None
            };
            // The body of the menu covers the first 116 pixels. Targets
            // behind it remain selectable by name. Front rows win overlaps.
            let (cx, cy) = size.origin(Anchor::CENTER);
            let field_x = (x + 116).max(0);
            let field = Rect::new(field_x, 0, (size.width as i32 - field_x).max(0), size.height as i32);
            let field_start = out.len();
            let mut field_entries: Vec<(MaskOrder, Choice, Rect)> = Vec::new();
            for &obj in &st.targets {
                if !b.objects.is_allocated(obj) {
                    continue;
                }
                let mut masked: Option<(MaskOrder, i32, i32, i32, i32)> = None;
                for mask in masks.iter().filter(|m| m.target == obj) {
                    let b = mask.bounds;
                    masked = Some(match masked {
                        None => (mask.order, b.x, b.y, b.x + b.w, b.y + b.h),
                        Some((ord, x0, y0, x1, y1)) => (
                            ord.max(mask.order),
                            x0.min(b.x),
                            y0.min(b.y),
                            x1.max(b.x + b.w),
                            y1.max(b.y + b.h),
                        ),
                    });
                }
                let (order, rect) = if let Some((order, x0, y0, x1, y1)) = masked {
                    (order, Rect::new(x0, y0, x1 - x0, y1 - y0).intersect(field))
                } else {
                    let pos = b.objects.get(obj).pos;
                    let p = objects::project((pos.x, pos.y, pos.z), view);
                    // Fallback when a target has no visible sprite pixels (e.g. invisible or headless).
                    ((std::cmp::Reverse(2), p.ground + 0x40, 0), Rect::new(cx + p.x - 20, cy + p.y - 42, 40, 54).intersect(field))
                };
                if !rect.is_empty() {
                    field_entries.push((order, Choice::Target(obj), rect));
                }
            }
            field_entries.sort_by_key(|&(order, _, _)| std::cmp::Reverse(order));
            out.extend(field_entries.into_iter().map(|(_, choice, rect)| (choice, rect)));
            HitLayout {
                field_start,
                field_rect: (!field.is_empty()).then_some(field),
                viewport: Some(viewport),
                menu_rect: Some(menu_rect),
                scroll_rect,
            }
        }
        TacticsPhase::Distance => {
            for distance in MIN_DISTANCE..=MAX_DISTANCE {
                // One column includes the numeral, arrow and panel.
                out.push((Choice::Distance(distance), Rect::new(x + distance_x(distance), y + 84, 16, 36)));
            }
            HitLayout {
                field_start: out.len(),
                field_rect: None,
                viewport: Some(viewport),
                menu_rect: Some(menu_rect),
                scroll_rect: None,
            }
        }
        TacticsPhase::OpponentPrompt { .. } => {
            let (cx, cy) = size.origin(Anchor::CENTER);
            let (tx, ty) = crate::chatbox::text_at(hud);
            let yes_x = tx + 20;
            let no_x = tx + 96;
            let opt_y = ty + 30;
            out.push((Choice::OpponentPrompt(0), Rect::new(cx + yes_x - 16, cy + opt_y - 2, 72, 16)));
            out.push((Choice::OpponentPrompt(1), Rect::new(cx + no_x - 16, cy + opt_y - 2, 76, 16)));
            HitLayout {
                field_start: out.len(),
                field_rect: None,
                viewport: Some(viewport),
                menu_rect: Some(Rect::new(cx, cy + 96, 240, 64)),
                scroll_rect: None,
            }
        }
        TacticsPhase::ChipInfo { .. } => {
            let (cx, cy) = size.origin(Anchor::CENTER);
            let menu_rect = displayed_chip.map(|slot| Rect::new(cx + i32::from(slot) * 80, cy + 8, 80, 136));
            if let Some(slot) = displayed_chip
                && let Some(hand) = b.real_op_hud[view.side() as usize]
                && hand.slots.iter().enumerate().any(|(i, s)| i != slot as usize && s.is_some())
            {
                let x0 = i32::from(slot) * 80;
                let next_in = |dir: i8| {
                    (1..=2i8)
                        .map(|step| (slot as i8 + dir * step).rem_euclid(3) as usize)
                        .find(|&cand| hand.slots[cand].is_some())
                        .map(|cand| cand as u8)
                };
                if slot < 2
                    && let Some(next) = next_in(1)
                {
                    out.push((Choice::Chip(next), Rect::new(cx + x0 + 77, cy + 64, 19, 16)));
                }
                if slot > 0
                    && let Some(prev) = next_in(-1)
                {
                    out.push((Choice::Chip(prev), Rect::new(cx + x0 - 16, cy + 64, 19, 16)));
                }
            }
            // Hand slots and card arrows win above. Clicking inside the cartridge
            // card itself (`menu_rect`) does nothing; clicking blank space outside
            // it dismisses the card via `B` without activating the menu behind it.
            HitLayout {
                field_start: out.len(),
                field_rect: None,
                viewport: Some(viewport),
                menu_rect,
                scroll_rect: None,
            }
        }
        _ => HitLayout { field_start: out.len(), ..Default::default() },
    }
}

/// Localized UI strings for the EXE4.5 Tactics screen.
struct TacticsStrings<'a> {
    target_prompt: [&'static str; 2],
    distance_prompt: [&'static str; 2],
    opponent_prompt: [&'a str; 2],
    yes: &'static str,
    no: &'static str,
}

fn tactics_strings(lang: Option<&str>) -> TacticsStrings<'static> {
    match lang {
        Some(l) if l.starts_with("zh") => TacticsStrings {
            target_prompt: ["要攻击", "哪个敌人？"],
            distance_prompt: ["与敌人的", "距离是？"],
            opponent_prompt: ["对手正在调整作战策略", "我们是不是也要调整呢？"],
            yes: "确定",
            no: "取消",
        },
        Some(l) if l.starts_with("en") => TacticsStrings {
            target_prompt: ["Target", "which foe?"],
            distance_prompt: ["Distance", "to target?"],
            opponent_prompt: ["Opponent is setting tactics!", "Change our tactics too?"],
            yes: "Yes",
            no: "No",
        },
        Some(l) if l.starts_with("ko") => TacticsStrings {
            target_prompt: ["어느 적을", "노릴까?"],
            distance_prompt: ["적과의", "거리는?"],
            opponent_prompt: ["상대가 작전을 변경 중이야!", "우리도 작전을 변경할까?"],
            yes: "예",
            no: "아니오",
        },
        _ => TacticsStrings {
            target_prompt: ["どのてきを", "ねらう?"],
            distance_prompt: ["てきとの", "まあいは?"],
            opponent_prompt: ["あいては作戦へんこう中だね", "ボクらも 作戦へんこうする?"],
            yes: "はい",
            no: "いいえ",
        },
    }
}

/// Localized display name for a targetable object in the Tactics target list (`BR4J 0x080218F8`).
fn target_display_name(b: &Battle, r: ObjectRef, sink: &TextSink) -> String {
    for side in 0..2u8 {
        if b.player(side) == Some(r) {
            return sink.strings.navi_name(&b.content, b.stats[side as usize].navi).to_string();
        }
    }
    let key = b.local_kind_key(r);
    let o = b.objects.get(r);
    let palette = b.objects.sprite(r).look.palette;
    let lang = sink.strings.language();
    let is_zh = lang.is_some_and(|l| l.starts_with("zh"));
    let is_en = lang.is_some_and(|l| l.starts_with("en"));
    let is_ko = lang.is_some_and(|l| l.starts_with("ko"));
    let pick = |zh: &'static str, en: &'static str, ko: &'static str, ja: &'static str| {
        if is_zh { zh } else if is_en { en } else if is_ko { ko } else { ja }
    };
    let chip_or = |chip_key: &str, zh: &'static str, en: &'static str, ko: &'static str, ja: &'static str| {
        sink.strings.chip_name_by_key(&b.content, chip_key).unwrap_or_else(|| pick(zh, en, ko, ja))
    };

    let name = match key {
        "instrument" => match palette {
            0 => chip_or("fanfare", "加油歌", "Fanfare", "팡파르", "オウエンカ"),
            2 => chip_or("discord", "噪音", "Discord", "디스코드", "ディスコード"),
            4 => chip_or("timpani", "定音鼓", "Timpani", "팀파니", "ティンパニー"),
            6 => chip_or("silence", "沉默", "Silence", "사일런스", "サイレンス"),
            _ => pick("乐器", "Instrument", "악기", "ガッキ"),
        },
        "wind/fan" => {
            if palette == 1 {
                chip_or("fan", "抽风机", "Fan", "흡입", "スイコミ")
            } else {
                chip_or("wind", "突风", "Wind", "돌풍", "トップウ")
            }
        }
        "blkbomb/bomb" => chip_or("blkbomb", "黑色炸弹", "BlkBomb", "블랙봄", "ブラックボム"),
        "bighamr1/hammer" => chip_or("bighamr1", "大槌1", "BigHamr1", "빅해머1", "ビッグハンマー1"),
        "bighamr2/hammer" => chip_or("bighamr2", "大槌2", "BigHamr2", "빅해머2", "ビッグハンマー2"),
        "bighamr3/hammer" => chip_or("bighamr3", "大槌3", "BigHamr3", "빅해머3", "ビッグハンマー3"),
        "godhammr/hammer" => chip_or("godhammr", "神之锤", "GodHammr", "갓해머", "ゴッドハンマー"),
        "timebomb/countdown" => {
            if o.anim >= 2 || o.max_hp >= 300 {
                chip_or("timebom", "GIGA定时炸弹", "TimeBom+", "기가타임봄", "ギガカウントボム")
            } else {
                chip_or("timebomb", "定时炸弹", "TimeBomb", "타임봄", "カウントボム")
            }
        }
        "anubis/statue" => {
            if o.anim == 1 || o.max_hp >= 300 {
                chip_or("poisphar", "毒气法老王", "PoisPhar", "포이즌파라오", "ポイズンファラオ")
            } else {
                chip_or("anubis", "毒气阿努比斯", "Anubis", "포이즌아누비스", "ポイズンアヌビス")
            }
        }
        "rock" if (o.element & 0x0F) == saito_battle::content::Element::Aqua as u8 || o.anim == 2 => {
            pick("冰块", "IceCube", "아이스큐브", "アイスキューブ")
        }
        "rock-cube" | "rock" => chip_or("rockcube", "石头方块", "RockCube", "록큐브", "ストーンキューブ"),
        "ice-cube" | "ice-block" => pick("冰块", "IceCube", "아이스큐브", "アイスキューブ"),
        "signlred/signal" => chip_or("signlred", "红色信号", "SignlRed", "시그널레드", "シグナルレッド"),
        "boybomb/bomb" => pick("炸弹小子", "BoyBomb", "보이즈봄", "ボーイズボム"),
        "bomb-cube" => pick("炸弹方块", "BombCube", "봄큐브", "バクダン"),
        "boulder" => pick("巨岩", "Boulder", "바위", "イワ"),
        "guardian/statue" | "guardian" => chip_or("guardian", "地藏像", "Guardian", "가디언", "オジゾウサン"),
        "vdoll/doll" | "voodoo-doll" | "vdoll" => chip_or("vdoll", "稻草人", "VDoll", "짚인형", "ワラニンギョウ"),
        "gear" | "metal-gear" => pick("钢铁齿轮", "MetalGear", "메탈기어", "メタルギア"),
        "flag" => pick("旗帜", "Flag", "깃발", "フラッグ"),
        other => other,
    };
    // BR4J 08020C88 selects イワ1 or イワ2 by the original stage
    // slot. Keep the number stable if the other boulder is destroyed.
    if key == "boulder" {
        if let Some(i) = b.field.objects.slots[6..].iter().position(|&slot| slot == Some(r)) {
            return format!("{name}{}", i + 1);
        }
    }
    name.to_string()
}

/// The menu content ends at x=117. On a shared screen the decorative
/// arrow tip can run past the midpoint, but neither player's text may do so.
#[derive(Clone, Copy)]
struct Menu {
    x: i32,
    width: i32,
    anchor: Anchor,
    side: u8,
    window: Palette,
    cursor: Palette,
}

impl Menu {
    fn new(seat: Seat, size: Size, sharp: bool, window: Palette, cursor: Palette) -> Self {
        let width = (TacticsScreen::WINDOW_COLS * 8) as i32;
        let width = if seat.both() && sharp { width.min(size.middle()) } else { width };
        Self { x: seat.x(0, width), width, anchor: seat.edge(Anchor::TOP_LEFT), side: seat.side, window, cursor }
    }
}

/// Draw `side`'s Tactics screen for `seat` onto `hud_layer`, `dialogue_layer`,
/// `list`, and `text`.
#[allow(clippy::too_many_arguments)]
pub fn draw<'a>(
    b: &Battle,
    assets: &'a Bundle,
    graphics: &Graphics<'a>,
    seat: Seat,
    previews: Previews,
    view: &View,
    hud_layer: &mut Layer,
    dialogue_layer: &mut Layer,
    list: &mut SpriteList<'a>,
    text: &mut TextSink,
    problems: &mut Problems,
) {
    let Some(tactics_state) = b.tactics.as_ref() else { return };
    let Some(gfx) = assets.hud.tactics.as_ref().filter(|t| !t.is_empty()) else { return };

    let st = &tactics_state.sides[seat.side as usize & 1];
    let strings = tactics_strings(text.strings.language());

    let key = &b.content.defs.navi(b.stats[seat.side as usize & 1].navi).key;
    // BR4J 0876C944 provides two lines for each prompt, per operator.
    // Use the local seat's navi even when the target is another player.
    let prompt = |action: &str, fallback| {
        if text.strings.language().is_some_and(|lang| lang.starts_with("en") || lang.starts_with("ko")) {
            return fallback;
        }
        let id = format!("tactics.{key}.{action}");
        let lines = |id: &str| text.strings.lettering(&b.content, id).and_then(|s| s.split_once('\n'));
        let Some((top, bottom)) = lines(&id) else { return fallback };
        // The pixel font cannot narrow a line like the sharp font can.
        if matches!(action, "target" | "distance") && needs_compact_prompt(text, [top, bottom])
            && let Some((a, b)) = lines(&format!("{id}.pixel"))
        {
            return [a, b];
        }
        [top, bottom]
    };
    let target = prompt("target", strings.target_prompt);
    let distance = prompt("distance", strings.distance_prompt);
    let window = gfx.window_palettes.iter().find(|(navi, _)| navi == key).map_or(gfx.window_palette, |(_, p)| *p);
    let cursor = assets.custom.emblem(key).map_or(gfx.obj_palette, |e| e.palette);
    let menu = Menu::new(seat, hud_layer.size(), text.draws_shapes(), window, cursor);
    let panels = text.mark();
    match st.phase {
        TacticsPhase::PromptOpening | TacticsPhase::PromptClosing { .. } => {
            if !seat.draws_shared() {
                return;
            }
            if let Some(step) = st.prompt_box_step() {
                draw_opponent_prompt_box(assets, step, dialogue_layer, list, text);
            }
        }
        TacticsPhase::OpponentPrompt { choice } => {
            if !seat.draws_shared() {
                return;
            }
            let strings = TacticsStrings { opponent_prompt: prompt("opponent", strings.opponent_prompt), ..strings };
            let choice = if seat.both() { choice } else { previews.prompt.map_or(choice, |p| p.min(1)) };
            draw_opponent_prompt(b, assets, graphics, gfx, menu, choice, st.cursor_frame(), st.portrait_tick.0, &strings, dialogue_layer, list, text, problems);
        }
        TacticsPhase::Opening { to_target } => {
            draw_window_frame(gfx, menu, to_target, st.window_height, hud_layer, text);
        }
        TacticsPhase::Closing { from_target, .. } => {
            draw_window_frame(gfx, menu, from_target, st.window_height, hud_layer, text);
        }
        TacticsPhase::Target => {
            let target_cursor = if seat.both() { st.target_cursor as usize } else { preview_cursor(st, previews.target) };
            draw_window_frame(gfx, menu, true, WINDOW_MAX_HEIGHT, hud_layer, text);
            draw_window_header_sprites(b, assets, graphics, gfx, menu, st.portrait_tick.0, list, text, problems);
            draw_prompt_text(assets, gfx, menu, &target, hud_layer, text);
            draw_target_list(b, assets, gfx, menu, st, target_cursor, hud_layer, list, text);
            // A field arrow must not cover the other player's choices.
            let other = &tactics_state.sides[(seat.side ^ 1) as usize];
            let edge = if seat.both() && text.draws_shapes() {
                let w = match other.phase {
                    TacticsPhase::ChipInfo { .. } => 80,
                    TacticsPhase::Waiting
                    | TacticsPhase::PromptOpening
                    | TacticsPhase::OpponentPrompt { .. }
                    | TacticsPhase::PromptClosing { .. } => 0,
                    _ => menu.width,
                };
                hud_layer.width as i32 - hud_layer.size().columns_left() - w
            } else {
                i32::MAX
            };
            if !seat.mirrored() {
                draw_battlefield_reticle(b, gfx, menu, edge, st, target_cursor, view, list, text);
            }
        }
        TacticsPhase::Distance => {
            draw_window_frame(gfx, menu, false, WINDOW_MAX_HEIGHT, hud_layer, text);
            draw_window_header_sprites(b, assets, graphics, gfx, menu, st.portrait_tick.0, list, text, problems);
            draw_prompt_text(assets, gfx, menu, &distance, hud_layer, text);
            let distance = if seat.both() { st.distance } else { previews.distance.unwrap_or(st.distance) };
            draw_distance_cursor(gfx, menu, distance, st.cursor_frame(), list, text);
        }
        TacticsPhase::RunMessage { return_to_target } => {
            // Keep the top half of the Tactics window visible behind the chatbox (`BR4J 0x080205DC`).
            draw_window_frame(gfx, menu, return_to_target, WINDOW_MAX_HEIGHT, hud_layer, text);
            draw_window_header_sprites(b, assets, graphics, gfx, menu, st.portrait_tick.0, list, text, problems);
            let prompt = if return_to_target { &target } else { &distance };
            draw_prompt_text(assets, gfx, menu, prompt, hud_layer, text);
        }
        TacticsPhase::ChipInfo { slot, .. } => {
            let slot = if seat.both() { slot } else { preview_chip(b, seat.side, slot, previews.chip) };
            draw_chip_info_card(b, assets, graphics, gfx, seat, st, slot, hud_layer, list, text, problems);
        }
        TacticsPhase::Waiting => {
            draw_waiting(b, assets, seat, st.waiting_tick.0, hud_layer, text, problems);
        }
    }
    // The chip illustration and any text still using the game's own font
    // are tiles on the same layer. Leave their ink visible through the panel.
    let top = match st.phase {
        TacticsPhase::ChipInfo { .. } => 16,
        TacticsPhase::Target | TacticsPhase::Distance | TacticsPhase::RunMessage { .. } => PROMPT_Y,
        _ => return,
    };
    for (plane, item) in text.since(panels) {
        if matches!(plane, Plane::Hud) && item.drawn.is_some() {
            keep_foreground(item, hud_layer, top);
        }
    }
}

/// Keep the nontransparent pixels drawn over a Tactics panel or hand
/// slot. Above `top` the layer contains the gauge and HP beneath the panel.
pub(crate) fn keep_foreground(item: &mut TextItem, layer: &Layer, top: i32) {
    let Some(drawn) = &mut item.drawn else { return };
    let r = item.rect;
    let (ox, oy) = layer.origin;
    let bounds = Rect::new(-ox, -oy, layer.width as i32, layer.height as i32);
    let visible = r.intersect(bounds);
    if visible.is_empty() {
        return;
    }
    for y in top.max(visible.y)..visible.y + visible.h {
        let start = (y + oy) as usize * layer.width + (visible.x + ox) as usize;
        for (i, &pixel) in layer.pixels[start..start + visible.w as usize].iter().enumerate() {
            if pixel != crate::compose::CLEAR {
                let (_, mask) = drawn.off.get_or_insert_with(|| (r.w as usize, vec![false; (r.w * r.h) as usize]));
                mask[((y - r.y) * r.w + visible.x - r.x) as usize + i] = true;
            }
        }
    }
}

/// Draw a horizontal slice at its destination, without scaling the artwork.
fn panel(text: &mut TextSink, d: &Drawing, palette: &Palette, dst: Rect, from: i32) {
    let [w, h] = d.size.map(i32::from);
    let (x, y) = (dst.x, dst.y);
    let clip = dst.intersect(Rect::new(x, y - from, w, h));
    if !clip.is_empty() {
        let drawn = crate::shapes::drawn(d, |_, c| palette[c as usize], (false, false), None);
        let item = crate::shapes::item(drawn, (x, y - from), (w, h));
        text.push(Plane::Hud, TextItem { clip, ..item });
    }
}

/// Draw the 18-tile-wide Tactics window frame with vertical open/close height `h` (`0..=16`).
fn draw_window_frame(gfx: &TacticsScreen, menu: Menu, is_target: bool, height: u8, layer: &mut Layer, text: &mut TextSink) {
    if height == 0 {
        return;
    }
    let h = height.min(WINDOW_MAX_HEIGHT) as usize;
    let x0 = menu.x;
    let y_header = 1 + (WINDOW_MAX_HEIGHT as usize - h) / 2;
    layer.keep_to(menu.anchor);

    let bottom_row = if is_target { 15 } else { 14 };
    let lower = if is_target { &gfx.shapes.target } else { &gfx.shapes.distance };
    if text.draws_shapes() && let (Some(header), Some(body)) = (&gfx.shapes.header, lower) {
        text.anchor = menu.anchor;
        let y = (y_header * 8) as i32;
        let full = h == TacticsScreen::WINDOW_ROWS;
        let visible = 8 * (h + usize::from(full)) as i32;
        // Each piece has one row of overlap for the resampling filter.
        panel(text, header, &menu.window, Rect::new(x0, y, menu.width, visible.min(64)), 0);
        panel(text, body, &menu.window, Rect::new(x0, y + 64, menu.width, visible - 64), 1);
        if !full {
            // The last row follows the lip even before the lower pane opens.
            panel(text, body, &menu.window, Rect::new(x0, y + visible, menu.width, 8), (bottom_row as i32 - 7) * 8 + 1);
        }
        return;
    }

    // Top lip header (`0x087258F0`, 18x1).
    draw_map_row(&gfx.window_tiles, &gfx.header_map, 0, TacticsScreen::WINDOW_COLS, &menu.window, x0, (y_header * 8) as i32, layer);

    let body = if is_target { &gfx.target_map } else { &gfx.distance_map };

    if h >= WINDOW_MAX_HEIGHT as usize {
        for r in 0..TacticsScreen::WINDOW_ROWS {
            draw_map_row(&gfx.window_tiles, body, r, TacticsScreen::WINDOW_COLS, &menu.window, x0, ((y_header + 1 + r) * 8) as i32, layer);
        }
    } else {
        for r in 0..h.saturating_sub(1) {
            draw_map_row(&gfx.window_tiles, body, r, TacticsScreen::WINDOW_COLS, &menu.window, x0, ((y_header + 1 + r) * 8) as i32, layer);
        }
        draw_map_row(&gfx.window_tiles, body, bottom_row, TacticsScreen::WINDOW_COLS, &menu.window, x0, ((y_header + h) * 8) as i32, layer);
    }
}

fn draw_map_row(tiles: &Tiles, map: &[saito_assets::MapEntry], row: usize, cols: usize, palette: &Palette, x0: i32, y: i32, layer: &mut Layer) {
    let start = row * cols;
    let Some(slice) = map.get(start..start + cols) else { return };
    for (c, e) in slice.iter().enumerate() {
        let Some(t) = tiles.get(e.tile as usize) else { continue };
        layer.draw_tile(t, palette, x0 + (c * 8) as i32, y, e.hflip, e.vflip);
    }
}

// Retain the sprite's place in the OAM queue, so a vector cursor has
// exactly the same priority, clip and anchor as the pixel cursor.
pub(crate) fn control<'a>(list: &mut SpriteList<'a>, text: &mut TextSink, bucket: usize, mut part: SpritePart<'a>, drawing: Option<&Drawing>) {
    let Some(d) = drawing.filter(|_| text.draws_shapes()) else {
        list.insert_at(FRONT_LAYER, bucket, vec![part]);
        return;
    };
    let tag = text.tag();
    text.anchor = list.anchor;
    draw_control_part(text, tag, &mut part, d, (0, 0));
    list.insert_tagged(FRONT_LAYER, bucket, vec![part], Some(tag));
}

pub(crate) fn draw_control_part(text: &mut TextSink, tag: u32, part: &mut SpritePart, d: &Drawing, fine: objects::Fine) {
    static BLANK: std::sync::LazyLock<Tiles> = std::sync::LazyLock::new(|| Tiles { pixels: vec![0; 8 * Tiles::TILE] });
    let drawn = crate::shapes::drawn(d, |_, c| part.palette[c as usize], (part.hflip, part.vflip), None);
    let mut item = crate::shapes::item(drawn, (part.x, part.y), (part.width.into(), part.height.into()));
    item.fine = fine;
    let x0 = part.x + fine.0.div_euclid(65536);
    let y0 = part.y + fine.1.div_euclid(65536);
    let x1 = part.x + i32::from(part.width) + (fine.0 + 65535).div_euclid(65536);
    let y1 = part.y + i32::from(part.height) + (fine.1 + 65535).div_euclid(65536);
    item.clip = Rect::new(x0, y0, x1 - x0, y1 - y0);
    text.push(Plane::Sprite(tag), item);
    part.tiles = &BLANK;
    part.first_tile = 0;
}

/// Draw the animated idle portrait (`BR4J 0x08020AB2` sets animation 1; `0x08020B08`
/// advances it each frame while visible).
#[allow(clippy::too_many_arguments)]
fn draw_portrait<'a>(
    b: &Battle,
    graphics: &Graphics<'a>,
    navi: saito_content_api::NaviHandle,
    portrait_tick: u32,
    at: (i32, i32),
    bucket: usize,
    who: &dyn Fn() -> String,
    list: &mut SpriteList<'a>,
    problems: &mut Problems,
) {
    if let Some(portrait_id) = b.content.navi(navi).run_message.portrait
        && let Some(sheet) = crate::lookups::sprite(graphics, &b.content, portrait_id, who, problems)
    {
        let anim = u8::from(sheet.animations.len() > 1);
        let frame = sheet.frame_index(anim, portrait_tick, true);
        let look = PortraitLook { anim, updates: portrait_tick as u16, tint: 0 };
        let parts = crate::chatbox::portrait_parts_at(sheet, look, frame, at);
        if !parts.is_empty() {
            list.insert_at(FRONT_LAYER, bucket, parts);
        }
    }
}

/// Draw the per-Navi 16x16 emblem at `(48, 16)` and portrait at `(28, 46)` inside the open Tactics window.
#[allow(clippy::too_many_arguments)]
fn draw_window_header_sprites<'a>(
    b: &Battle,
    assets: &'a Bundle,
    graphics: &Graphics<'a>,
    gfx: &TacticsScreen,
    menu: Menu,
    portrait_tick: u32,
    list: &mut SpriteList<'a>,
    text: &mut TextSink,
    problems: &mut Problems,
) {
    let x0 = menu.x;
    list.anchor = menu.anchor;

    let navi = b.stats[menu.side as usize & 1].navi;
    if let Some(emblem) = crate::lookups::emblem(&assets.custom, &b.content, navi, problems)
        && emblem.tiles.len() >= 4
    {
        let part = sprite_part(&emblem.tiles, 0, (x0 + 48, 16), (16, 16), emblem.palette, false);
        let drawing = gfx.shapes.emblems.iter().find(|(key, _)| key == &emblem.navi).map(|(_, d)| d);
        control(list, text, WINDOW_SPRITE_BUCKET, part, drawing);
    }

    draw_portrait(b, graphics, navi, portrait_tick, (x0 + 28, 46), PORTRAIT_BUCKET, &|| "(tactics portrait)".to_string(), list, problems);
}

// BR4J 0x08020B48 draws five 8x16 cells per row at BG3 column 7, row 4.
// The map at 0x08021840 uses palette A, the active operator's window palette.
const PROMPT_X: i32 = 56;
const PROMPT_Y: i32 = 32;
const PROMPT_CELLS: usize = 5;
const PROMPT_WIDTH: i32 = PROMPT_CELLS as i32 * 8;

fn needs_compact_prompt(text: &TextSink, lines: [&str; 2]) -> bool {
    text.uses_pixel_font() && lines.into_iter().any(|line| line.chars().count() > PROMPT_CELLS)
}

fn draw_prompt_text(assets: &Bundle, gfx: &TacticsScreen, menu: Menu, lines: &[&str; 2], layer: &mut Layer, text: &mut TextSink) {
    let x0 = menu.x;
    let anchor = menu.anchor;
    layer.keep_to(anchor);
    text.anchor = anchor;
    let font = &gfx.chip_card_font;
    let original = !text.lays_out_strings() && !font.is_empty() && text.strings.language().is_none_or(|l| l.starts_with("ja"));
    if original || text.uses_pixel_font() {
        for (row, &line) in lines.iter().enumerate() {
            let x = x0 + PROMPT_X;
            let y = PROMPT_Y + 16 * row as i32;
            if text.takes(line, Role::Cell) {
                let rect = Rect::new(x, y, PROMPT_WIDTH, 16);
                let item = TextItem::new(line, Role::Cell, rect, menu.window[3], Some(menu.window[4]));
                text.push(Plane::Hud, TextItem { clip: rect, ..item });
                continue;
            }
            let (glyphs, _) = font.glyphs(line);
            for (col, &glyph) in glyphs.iter().take(PROMPT_CELLS).enumerate() {
                let Some(pixels) = font.glyph(glyph as usize) else { continue };
                for (half, tile) in pixels.as_chunks::<{ Tiles::TILE }>().0.iter().enumerate() {
                    // Leave the window visible through the glyph's ground.
                    let tile = tile.map(|v| if v == 1 { 0 } else { v });
                    layer.draw_tile(&tile, &menu.window, x + 8 * col as i32, y + 8 * half as i32, false, false);
                }
            }
        }
        return;
    }

    // White ink + dark shadow over the medium-blue Tactics speech box (ground plate stripped).
    let mut white_pal = assets.hud.chatbox.text_palette;
    let ink_idx = assets.hud.dialogue_font.ink() as usize;
    white_pal[ink_idx] = 0x7FFF;
    // The portrait ends at x=48 and the inner right bevel starts at x=105.
    // Keep ink within x=103 so the 1px drop shadow stays inside the speech box.
    const SHARP_PROMPT_RIGHT: i32 = 103;
    let left = if text.strings.language().is_some_and(|lang| lang.starts_with("zh")) {
        let wide = lines.iter().any(|s| {
            text.fitted_width(s, Role::Dialogue, i32::MAX)
                .is_some_and(|w| w > (SHARP_PROMPT_RIGHT - 52) as f32)
        });
        if wide { 50 } else { 52 }
    } else {
        50
    };
    let room = SHARP_PROMPT_RIGHT - left;
    let hscale = text.shared_hscale(lines, Role::Dialogue, room);
    for (k, &line) in lines.iter().enumerate() {
        draw_dialogue_line(layer, &assets.hud, line, x0 + left, 34 + (k as i32) * 14, room, &white_pal, 0x7FFF, Some(0x2108), true, hscale, Plane::Hud, text);
    }
}

/// Draw the 4-row target list, animated right-arrow cursor, and page scroll arrows.
#[allow(clippy::too_many_arguments)]
fn draw_target_list<'a>(
    b: &Battle,
    assets: &'a Bundle,
    gfx: &'a TacticsScreen,
    menu: Menu,
    st: &TacticsSideState,
    target_cursor: usize,
    layer: &mut Layer,
    list: &mut SpriteList<'a>,
    text: &mut TextSink,
) {
    let x0 = menu.x;
    let anchor = menu.anchor;
    layer.keep_to(anchor);
    list.anchor = anchor;
    text.anchor = anchor;

    let page = target_cursor / TARGETS_PER_PAGE;
    let page_start = page * TARGETS_PER_PAGE;
    let page_end = (page_start + TARGETS_PER_PAGE).min(st.targets.len());
    let name_pal = assets.hud.hp_palettes[0];

    for (row, &obj) in st.targets[page_start..page_end].iter().enumerate() {
        let name = target_display_name(b, obj, text);
        let (glyphs, _) = fonts::cell_glyphs(&assets.hud, &name);
        let y = target_row_y(row);
        fonts::layer_text(text, Plane::Hud, layer, &assets.hud, &name, &glyphs, 10, &name_pal, (x0 + 24, y), (Role::Cell, Align::Left));
    }

    // 3-frame animated right-arrow cursor (`BR4J 0x08020EF4`: x = 8, y = 0x49 + row * 16).
    if !st.targets.is_empty() {
        let row = target_cursor % TARGETS_PER_PAGE;
        let frame = st.cursor_frame() as usize;
        let part = sprite_part(&gfx.target_cursor, frame * 4, (x0 + 8, target_row_y(row)), (16, 16), menu.cursor, false);
        control(list, text, CURSOR_BUCKET, part, gfx.shapes.target_cursor.get(frame));
    }

    // Scroll arrows (`0x08723C7C`) when targets span multiple pages.
    if st.targets.len() > TARGETS_PER_PAGE {
        for (i, y) in [74, 128].into_iter().enumerate().rev() {
            let part = sprite_part(&gfx.scroll_arrows, i, (x0 + 104, y), (8, 8), menu.cursor, false);
            control(list, text, CURSOR_BUCKET, part, gfx.shapes.scroll.get(i));
        }
    }
}

/// Draw the 16x16 lock-on reticle over the currently highlighted target on the battlefield (`BR4J 0x08020F30`).
#[allow(clippy::too_many_arguments)]
fn draw_battlefield_reticle<'a>(b: &Battle, gfx: &'a TacticsScreen, menu: Menu, edge: i32, st: &TacticsSideState, target_cursor: usize, view: &View, list: &mut SpriteList<'a>, text: &mut TextSink) {
    let Some(&r) = st.targets.get(target_cursor) else { return };
    if !b.objects.is_allocated(r) {
        return;
    }
    let o = b.objects.get(r);
    let p = objects::project_hud((o.pos.x, o.pos.y, o.pos.z), view);
    // BR4J 0x08020F8E..0x08020FA0: place 16x16 reticle at `(x - 32, max(y - 16, 0))` pointing right
    // at the target; if `rx <= 96` (behind the Tactics window), flip horizontally at `x = 128`.
    let mut rx = p.x - 32;
    let ry = (p.y - 16).max(0);
    let hflip = if rx <= 96 {
        rx = 128;
        true
    } else {
        false
    };
    if rx + 16 > edge {
        return;
    }
    list.anchor = Anchor::CENTER;
    let part = sprite_part(&gfx.reticle, 0, (rx, ry), (16, 16), menu.cursor, hflip);
    control(list, text, CURSOR_BUCKET, part, gfx.shapes.reticle.as_ref());
}

/// Draw the 3-frame animated down-arrow cursor over the `5 4 3 2 1` panel ruler (`BR4J 0x080211F6`).
fn draw_distance_cursor<'a>(gfx: &'a TacticsScreen, menu: Menu, distance: u8, frame: u8, list: &mut SpriteList<'a>, text: &mut TextSink) {
    let x0 = menu.x;
    list.anchor = menu.anchor;
    let cx = x0 + distance_x(distance.clamp(MIN_DISTANCE, MAX_DISTANCE));
    let part = sprite_part(&gfx.distance_cursor, frame as usize * 4, (cx, 0x62), (16, 16), menu.cursor, false);
    control(list, text, CURSOR_BUCKET, part, gfx.shapes.distance_cursor.get(frame as usize));
}

/// Draw the R-button 10x17 Battle Chip info card (`BR4J 0x0802168A`).
#[allow(clippy::too_many_arguments)]
fn draw_chip_info_card<'a>(
    b: &Battle,
    assets: &'a Bundle,
    graphics: &Graphics<'a>,
    gfx: &'a TacticsScreen,
    seat: Seat,
    st: &TacticsSideState,
    slot: u8,
    layer: &mut Layer,
    list: &mut SpriteList<'a>,
    text: &mut TextSink,
    problems: &mut Problems,
) {
    let Some(hud_ro) = b.real_op_hud[seat.side as usize & 1] else { return };
    let slot_idx = (slot as usize).min(2);
    let Some(chip) = hud_ro.slots[slot_idx] else { return };

    // In dual-console spectator view (`seat.both()`), keep each player's 80px card
    // pinned to its own outer edge (`0` / `160`) so two players viewing `slot == 1`
    // never overlap in the center column.
    let (x0, anchor) = if seat.both() {
        (seat.x(0, 80), seat.edge(Anchor::TOP_LEFT))
    } else {
        (seat.x((slot_idx as i32) * 80, 80), seat.edge(Anchor::CENTER))
    };
    layer.keep_to(anchor);
    list.anchor = anchor;
    text.anchor = anchor;

    let def = b.content.chip(chip);
    let class_pal_idx = match def.class {
        ChipClass::Mega => 1,
        ChipClass::Giga => 2,
        _ => 0,
    };
    let card_pal = gfx.chip_card_palettes[class_pal_idx];

    // 10x17 cartridge card background at `(x0, 8)`.
    if let Some(card) = gfx.shapes.card.as_ref().filter(|_| text.draws_shapes()) {
        panel(text, card, &card_pal, Rect::new(x0, 8, 80, 136), 0);
    } else {
        for r in 0..TacticsScreen::CHIP_CARD_ROWS {
            draw_map_row(&gfx.chip_card_tiles, &gfx.chip_card_map, r, TacticsScreen::CHIP_CARD_COLS, &card_pal, x0, 8 + (r * 8) as i32, layer);
        }
    }

    // 56x48 (7x6 tiles) chip art inside `r01..r06` at `(x0 + 12, 16)`.
    if let Some(art) = crate::lookups::chip_art(graphics, &b.content, chip, problems)
        && !art.picture.tiles.is_empty()
    {
        for ty in 0..6usize {
            for tx in 0..7usize {
                if let Some(t) = art.picture.tiles.get(ty * 7 + tx) {
                    layer.draw_tile(t, &art.picture.palette, x0 + 12 + (tx * 8) as i32, 16 + (ty * 8) as i32, false, false);
                }
            }
        }
    }

    if text.draws_hd_chip_art() && let Some(image) = graphics.hd_chip_art(&b.content.defs.chip(chip).key) {
        text.push(Plane::Hud, TextItem::raster(image, Rect::new(x0 + 12, 16, 56, 48)));
    }

    // The element and both page arrows share the card's OBJ palette (BR4J 0x080214C4).
    let elem_pal = assets.custom.element_sprite.as_ref().map_or(assets.hud.icon_palette, |e| e.palette);
    // Element icon (`16x16`) at `(x0 + 24, 64)` (`BR4J 0x08021690`: `0x40180040 + slot * 80`).
    let elem_idx = chip_element_index(b, chip);
    if !assets.custom.elements.is_empty() {
        let first_tile = elem_idx * 4;
        if assets.custom.elements.get(first_tile + 3).is_some() {
            // Extraction separates the shared rim from each symbol.
            if let Some(frame) = gfx.shapes.element_frame.as_ref().filter(|_| text.draws_shapes()) {
                panel(text, frame, &elem_pal, Rect::new(x0 + 24, 64, 16, 16), 0);
            } else {
                for i in 0..4 {
                    if let Some(tile) = assets.custom.element_frame.get(i) {
                        layer.draw_tile(tile, &elem_pal, x0 + 24 + 8 * (i % 2) as i32, 64 + 8 * (i / 2) as i32, false, false);
                    }
                }
            }
            let part = sprite_part(&assets.custom.elements, first_tile, (x0 + 24, 64), (16, 16), elem_pal, false);
            let icon = gfx.shapes.elements.get(elem_idx.min(12)).and_then(Option::as_ref);
            control(list, text, WINDOW_SPRITE_BUCKET, part, icon);
        }
    }

    // Damage digits (8x16) at `(x0 + 40, 64)` (`BR4J 0x080216C2`: `x_tile = slot*10 + 5, y_tile = 8`,
    // BG palette 14 = `OTHER_PAL` `0x087236BC`). Follow the same display flags & dynamic damage
    // evaluation as `custom.rs` so non-damaging chips (e.g. Recov) stay blank while formula chips
    // (e.g. RollDS) show their live damage.
    let shows_damage = def.flags.0 & (ChipFlags::HAS_DAMAGE | ChipFlags::DAMAGE_SHOWN_VARIABLE) != 0;
    if shows_damage && !assets.custom.digits.is_empty() {
        const DIGIT_UNKNOWN: usize = 10;
        let digits: Vec<usize> = if def.flags.0 & ChipFlags::DAMAGE_SHOWN_VARIABLE != 0
            && b.content.rules().custom_screen.variable_damage_shows == VariableDamageShows::QuestionMarks
        {
            vec![DIGIT_UNKNOWN; 3]
        } else {
            let dmg = saito_battle::hand::chip_damage(b, Some(chip), seat.side);
            if dmg == 0 {
                Vec::new()
            } else {
                dmg.min(9999).to_string().bytes().map(|ch| (ch - b'0') as usize).collect()
            }
        };
        let pal = assets.custom.other_palette;
        let start_x = x0 + 40 + (4i32.saturating_sub(digits.len() as i32)) * 8;
        let numbers = gfx.shapes.damage.as_ref().filter(|_| text.draws_numbers() && !digits.is_empty()).and_then(|damage| {
            let set = crate::numbers::NumberSet::of(damage, &pal);
            let end = crate::numbers::picture_span(&set, x0 + 64, 1).1;
            let words = digits.iter().map(|&d| if d == DIGIT_UNKNOWN { '?' } else { (b'0' + d as u8) as char }).collect();
            crate::numbers::laid(text, &[(words, &set)], 64, crate::numbers::Anchor::Right(end))
        });
        if let Some((items, _)) = numbers {
            for item in items {
                text.push(Plane::Hud, item);
            }
        } else {
            for (i, &d) in digits.iter().enumerate() {
                for half in 0..2 {
                    if let Some(src) = assets.custom.digits.get(2 * d + half) {
                        let mut tile = [0u8; 64];
                        for (dst, &px) in tile.iter_mut().zip(src.iter()) {
                            *dst = if px == 7 { 0 } else { px };
                        }
                        layer.draw_tile(&tile, &pal, start_x + (i * 8) as i32, 64 + (half * 8) as i32, false, false);
                    }
                }
            }
        }
    }

    // The description uses nine fixed cells per row. Center translated
    // 12px dialogue in the same rows and leave the name on the hand.
    if let Some(desc) = text.strings.chip_description(&b.content, chip) {
        let text_pal = assets.hud.chatbox.text_palette;
        let ink = text_pal[assets.hud.dialogue_font.ink() as usize];
        let desc_lines: Vec<&str> = desc.text.lines().take(3).map(|l| l.trim_end_matches(' ')).collect();
        let hscale = text.shared_hscale(&desc_lines, Role::Dialogue, 72);
        for (y, line) in [80, 96, 112].into_iter().zip(desc_lines) {
            let font = &gfx.chip_card_font;
            if font.is_empty() || text.takes(line, Role::Dialogue) {
                draw_dialogue_line(layer, &assets.hud, line, x0 + 4, y + 2, 72, &text_pal, ink, None, true, hscale, Plane::Hud, text);
                continue;
            }
            let (glyphs, _) = font.glyphs(line);
            for (column, &glyph) in glyphs.iter().take(9).enumerate() {
                if let Some(pixels) = font.glyph(glyph as usize) {
                    for (half, tile) in pixels.as_chunks::<{ Tiles::TILE }>().0.iter().enumerate() {
                        layer.draw_tile(tile, &card_pal, x0 + 4 + 8 * column as i32, y + 8 * half as i32, false, false);
                    }
                }
            }
        }
    }

    // Animated left/right arrows (`BR4J 0x0802125A`) if other occupied slots exist.
    let has_other = hud_ro.slots.iter().enumerate().any(|(i, s)| i != slot_idx && s.is_some());
    if has_other {
        let frame = st.chip_arrow_frame() as usize;
        let bounce = ((st.anim_tick / 4) % 4) as i32;
        let mut arrow = |x, flip| {
            let part = sprite_part(&gfx.chip_arrow, frame * 4, (x, 64), (16, 16), elem_pal, flip);
            control(list, text, CURSOR_BUCKET, part, gfx.shapes.chip_arrow.get(frame));
        };
        if slot_idx < 2 {
            arrow(x0 + 80 - bounce, false);
        }
        if slot_idx > 0 {
            arrow(x0 - 16 + bounce, true);
        }
    }
}

fn chip_element_index(b: &Battle, chip: ChipHandle) -> usize {
    let icon = b.content.chip_icon_family(chip).0 as usize;
    if icon < 16 { icon } else { 12 }
}

/// Draw the expanding/collapsing Link Battle opponent-join prompt chatbox frame (`step` in `0..=3`).
fn draw_opponent_prompt_box<'a>(
    assets: &'a Bundle,
    step: u8,
    dialogue_layer: &mut Layer,
    list: &mut SpriteList<'a>,
    text: &mut TextSink,
) {
    let g = &assets.hud.chatbox;
    if g.is_empty() {
        return;
    }
    dialogue_layer.keep_to(Anchor::CENTER);
    list.anchor = Anchor::CENTER;
    text.anchor = Anchor::CENTER;
    crate::chatbox::draw_box(g, &assets.hud.shapes.chatbox, 0, step, dialogue_layer, text);
}

/// Draw the Link Battle opponent-join prompt chatbox (`BR4J 0x0801FEA2`).
#[allow(clippy::too_many_arguments)]
fn draw_opponent_prompt<'a>(
    b: &Battle,
    assets: &'a Bundle,
    graphics: &Graphics<'a>,
    gfx: &'a TacticsScreen,
    menu: Menu,
    choice: u8,
    cursor_frame: u8,
    portrait_tick: u32,
    strings: &TacticsStrings<'_>,
    dialogue_layer: &mut Layer,
    list: &mut SpriteList<'a>,
    text: &mut TextSink,
    problems: &mut Problems,
) {
    let side = menu.side;
    let g = &assets.hud.chatbox;
    if g.is_empty() {
        return;
    }
    dialogue_layer.keep_to(Anchor::CENTER);
    list.anchor = Anchor::CENTER;
    text.anchor = Anchor::CENTER;

    let panel = text.mark();
    crate::chatbox::draw_box(g, &assets.hud.shapes.chatbox, 0, 3, dialogue_layer, text);

    let navi = b.stats[side as usize & 1].navi;
    draw_portrait(b, graphics, navi, portrait_tick, (0x19, 0x80), 4, &|| "(tactics prompt portrait)".to_string(), list, problems);

    let (tx, ty) = crate::chatbox::text_at(&assets.hud);
    let ink = g.text_palette[assets.hud.dialogue_font.ink() as usize];
    // Leave two extra pixels between the question and the choices.
    let yes_x = tx + 20;
    let no_x = tx + 96;
    let opt_y = ty + 30;
    let lines = [
        (strings.opponent_prompt[0], tx, ty, 180),
        (strings.opponent_prompt[1], tx, ty + 14, 180),
        (strings.yes, yes_x, opt_y, 64),
        (strings.no, no_x, opt_y, 64),
    ];
    // Unlike a normal chatbox, the prompt writes ROM glyphs onto BG0 itself.
    // Leave the flat interior tiles visible under them, keeping the vector rim.
    if text.draws_shapes() && lines.iter().any(|(line, ..)| !text.takes(line, Role::Dialogue)) {
        for (_, item) in text.since(panel) {
            if let Some(cells) = item.drawn.as_mut().and_then(|d| d.cells.as_mut()) {
                cells.retain(|&[x, y]| {
                    x == 0 || y == 0 || x as usize + 1 == saito_assets::Chatbox::COLUMNS || y as usize + 1 == saito_assets::Chatbox::ROWS
                });
            }
        }
    }
    let prompt_hscale = text.shared_hscale(&strings.opponent_prompt, Role::Dialogue, 180);
    for (idx, (line, x, y, width)) in lines.into_iter().enumerate() {
        let hscale = if idx < 2 { prompt_hscale } else { None };
        draw_dialogue_line(dialogue_layer, &assets.hud, line, x, y, width, &g.text_palette, ink, None, false, hscale, Plane::Bg0, text);
    }

    let cursor_x = if choice == 0 { yes_x - 16 } else { no_x - 16 };
    let part = sprite_part(&gfx.target_cursor, (cursor_frame as usize) * 4, (cursor_x, opt_y - 2), (16, 16), menu.cursor, false);
    control(list, text, 4, part, gfx.shapes.target_cursor.get(cursor_frame as usize));
}

/// BR4J 0x080163BC draws the tactics sync label at BG column 19, row 4.
/// When sharing one battlefield, keep the label on the waiting player's side,
/// clear of the other player's 18-column tactics window.
fn draw_waiting(b: &Battle, assets: &Bundle, seat: Seat, tick: u8, layer: &mut Layer, text: &mut TextSink, problems: &mut Problems) {
    let hud = &assets.hud;
    let cols = hud.waiting.len() / 2;
    if tick >= 32 || cols == 0 {
        return;
    }
    let (x, anchor) = if seat.both() {
        (seat.x(8, (cols * 8) as i32), seat.edge(Anchor::TOP_LEFT))
    } else {
        (19 * 8, Anchor::TOP_RIGHT)
    };
    if let Some((words, look)) = crate::hud::lettered_word(
        b, text, "waiting", hud.letters.words.waiting.as_ref(), &hud.waiting_palette, crate::vfont::Lettering::display, problems,
    ) {
        text.anchor = anchor;
        text.push(Plane::Hud, look.in_place(words, (x, 32), 16));
        return;
    }
    layer.keep_to(anchor);
    for i in 0..2 * cols {
        if let Some(tile) = hud.waiting.get(i) {
            layer.draw_tile(tile, &hud.waiting_palette, x + (i % cols * 8) as i32, 32 + (i / cols * 8) as i32, false, false);
        }
    }
}

/// Draw a single dialogue-font line either onto the sharp/pixeltext `TextSink` or directly onto `layer`.
#[allow(clippy::too_many_arguments)]
fn draw_dialogue_line(
    layer: &mut Layer,
    hud: &saito_assets::Hud,
    line: &str,
    x: i32,
    y: i32,
    width: i32,
    palette: &Palette,
    ink: u16,
    shadow: Option<u16>,
    strip_ground: bool,
    hscale: Option<f32>,
    plane: Plane,
    sink: &mut TextSink,
) {
    if line.is_empty() {
        return;
    }
    if sink.takes(line, Role::Dialogue) {
        let rect = Rect::new(x, y, width, 12);
        sink.push(plane, TextItem { hscale, ..TextItem::new(line, Role::Dialogue, rect, ink, shadow) });
        return;
    }
    let font = &hud.dialogue_font;
    if font.pixels.is_empty() {
        return;
    }
    let ground = font.ground();
    let (glyphs, _) = fonts::dialogue_glyphs(font, line);
    let (gw, gh) = font.glyph_size();
    let max_w = width.max(8) as usize;
    let stride = max_w.div_ceil(8) * 8;
    let rows = gh.div_ceil(8) * 8;
    let mut image = vec![0u8; stride * rows];
    let glyph_adv = |g: u16| font.advances.get(g as usize).copied().unwrap_or(gw as u8) as usize;
    let total_adv: usize = glyphs.iter().map(|&g| glyph_adv(g)).sum();
    if total_adv <= max_w && !strip_ground {
        fonts::dialogue_text(font, &glyphs, &mut image, stride, 0);
    } else if !glyphs.is_empty() {
        // When stripping `ground` or fitting a narrow card (e.g. 9-tile ChipInfo),
        // blit non-ground pixels directly and tighten step proportionally if needed.
        let n = glyphs.len();
        let tight = total_adv > max_w;
        let mut pen = 0usize;
        for (i, &g) in glyphs.iter().enumerate() {
            let adv = glyph_adv(g);
            let px_x = if tight {
                let avail = max_w.saturating_sub(8);
                if n > 1 { (i * avail) / (n - 1) } else { 0 }
            } else {
                pen
            };
            let blit_w = adv.min(gw);
            if let Some(src) = font.glyph(g as usize) {
                for gy in 0..gh {
                    for gx in 0..blit_w {
                        let v = src[gy * gw + gx];
                        if v == 0 || (strip_ground && v == ground) {
                            continue;
                        }
                        let dx = px_x + gx;
                        if dx < max_w {
                            image[gy * stride + dx] = v;
                        }
                    }
                }
            }
            pen += adv;
        }
    }
    for ty in 0..rows / 8 {
        for tx in 0..stride / 8 {
            let mut tile = [0u8; 64];
            let mut any = false;
            for py in 0..8 {
                for px in 0..8 {
                    let v = image[(ty * 8 + py) * stride + tx * 8 + px];
                    if v != 0 && (!strip_ground || v != ground) {
                        tile[py * 8 + px] = v;
                        any = true;
                    }
                }
            }
            if any {
                layer.draw_tile(&tile, palette, x + (tx * 8) as i32, y + (ty * 8) as i32, false, false);
            }
        }
    }
}

fn sprite_part(tiles: &Tiles, first_tile: usize, (x, y): (i32, i32), (width, height): (u8, u8), palette: Palette, hflip: bool) -> SpritePart<'_> {
    SpritePart {
        x,
        y,
        width,
        height,
        tiles,
        first_tile,
        hflip,
        vflip: false,
        palette,
        priority: 0,
        alpha: None,
        mosaic: None,
        vscale: None,
        affine: None,
        fade: None,
        clip: None,
        anchor: Anchor::CENTER,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{Enhancements, Renderer};
    use saito_battle::battle::{Battle, TickEvents, fight, mode};
    use saito_battle::input::{PlayerTick, keys};
    use std::path::Path;
    use std::sync::Arc;

    #[test]
    fn tactics_portrait_plays_idle_animation_and_loops() {
        use saito_assets::{FRAME_LAST, FRAME_LOOP, SpriteFrame, SpritePart as AssetPart, SpriteSheet};
        use saito_battle::content::{AssetNumbers, SpriteId, testing};
        use saito_content_api::SpriteNumber;

        let mut content = (*testing::content()).clone();
        let navi = content.defs.navi_by_key("megaman").unwrap();
        content.defs.navis[navi.0 as usize].record.run_message.portrait = Some(SpriteId(0));
        let content = Arc::new(content);
        let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::stats(100));
        testing::on(&mut setup, &content);
        let b = Battle::new(setup, content);

        let part = |tile| vec![AssetPart { tile, x: 0, y: 0, width: 8, height: 8, hflip: false, vflip: false, palette: 0 }];
        let frame = |parts, duration, flags| SpriteFrame { tileset: 0, palette_set: 0, parts, duration, flags };
        let sheet = SpriteSheet {
            category: 0x20,
            index: 0x17,
            tilesets: vec![Tiles { pixels: vec![1; 3 * Tiles::TILE] }],
            palette_sets: vec![vec![[0x7FFF; 16]]],
            part_lists: vec![part(0), part(1), part(2)],
            animations: vec![
                vec![frame(0, 6, FRAME_LAST)],
                vec![frame(1, 2, 0), frame(2, 2, FRAME_LAST | FRAME_LOOP)],
            ],
        };
        let mut bundle = Bundle::default();
        bundle.sprites.push(sheet);
        let numbers = AssetNumbers { sprites: vec![SpriteNumber { category: 0x20, index: 0x17 }], ..Default::default() };
        let graphics = crate::graphics::GameGraphics::new(Arc::new(bundle)).with_numbers(Arc::new(numbers));
        let gfx = graphics.view();

        let tile_at = |tick: u32| {
            let mut list = SpriteList::default();
            let mut problems = Problems::default();
            draw_portrait(&b, &gfx, navi, tick, (28, 46), PORTRAIT_BUCKET, &|| "test".to_string(), &mut list, &mut problems);
            let parts = list.into_parts();
            assert_eq!(parts.len(), 1);
            parts[0].first_tile
        };
        // Anim 1 (not static anim 0): tile 1 for ticks 1..=2, tile 2 for ticks 3..=4, then loops to tile 1 on tick 5.
        assert_eq!([1, 2, 3, 4, 5, 6, 7].map(tile_at), [1, 1, 2, 2, 1, 1, 2]);
    }

    #[test]
    fn tactics_strings_cover_ja_zh_en_ko() {
        assert_eq!(tactics_strings(None).target_prompt, ["どのてきを", "ねらう?"]);
        assert_eq!(tactics_strings(Some("ja")).distance_prompt, ["てきとの", "まあいは?"]);
        assert_eq!(tactics_strings(Some("zh-Hans")).yes, "确定");
        assert_eq!(tactics_strings(Some("en")).no, "No");
        assert_eq!(tactics_strings(Some("ko")).yes, "예");
    }

    #[test]
    fn chinese_questions_fit_the_shared_tactics_window() {
        let path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/exe45"));
        let zh = saito_content::locale::load(path, "zh-Hans").unwrap().unwrap();
        let pixels = std::cell::RefCell::new(crate::pixeltext::PixelText::new(crate::vfont::Cut::Simplified).unwrap());
        let font = Arc::new(crate::vfont::VectorFont::bundled_for("zh-Hans"));
        let measure = std::cell::RefCell::new(crate::vfont::TextRenderer::new(font.clone()));
        let pixel = TextSink::original().with_pixels(Some(&pixels));
        let sharp = TextSink::new(Enhancements::ALL, Some(&font)).measuring(Some(&measure));
        let assets = Bundle::default();
        let gfx = TacticsScreen::default();
        let menu = Menu::new(Seat::alone(0), Size::new(240, 160), false, [0; 16], [0; 16]);
        let mut layer = Layer::new(1, 3);
        let mut checked = 0;
        for key in zh.navis.keys() {
            for page in ["target", "distance"] {
                let id = format!("tactics.{key}.{page}");
                let Some(full) = zh.text("lettering", &id) else { continue };
                let (a, b) = full.split_once('\n').unwrap();
                assert!(!needs_compact_prompt(&sharp, [a, b]), "{id}");
                let shown = if needs_compact_prompt(&pixel, [a, b]) {
                    zh.text("lettering", &format!("{id}.pixel")).unwrap_or_else(|| panic!("{id}"))
                } else {
                    full
                };
                let (top, bottom) = shown.split_once('\n').unwrap();
                let mut sink = TextSink::original().with_pixels(Some(&pixels));
                draw_prompt_text(&assets, &gfx, menu, &[top, bottom], &mut layer, &mut sink);
                let items = sink.into_items();
                assert_eq!(items.len(), 2, "{id}");
                for ((_, item), y) in items.iter().zip([32, 48]) {
                    assert_eq!(item.role, Role::Cell, "{id}");
                    assert_eq!(item.rect, Rect::new(56, y, 40, 16), "{id}");
                    assert_eq!(item.clip, item.rect, "{id}");
                    let line = &item.text;
                    assert!(pixel.fitted_width(line, Role::Cell, PROMPT_WIDTH).unwrap() <= 40.0, "{id}: {line}");
                    let (start, end) = pixel.ink_extent(line, Role::Cell, PROMPT_WIDTH).unwrap();
                    assert!(start >= 0.0 && end <= 40.0, "{id}: {line} {start}..{end}");
                }
                let mut sharp_sink = TextSink::new(Enhancements::ALL, Some(&font))
                    .measuring(Some(&measure))
                    .with_language(Some(&zh));
                draw_prompt_text(&assets, &gfx, menu, &[a, b], &mut layer, &mut sharp_sink);
                let sharp_items = sharp_sink.into_items();
                assert_eq!(sharp_items.len(), 2, "{id} (sharp)");
                assert_eq!(sharp_items[0].1.hscale, sharp_items[1].1.hscale, "{id} (sharp): sibling hscale mismatch");
                for ((_, item), y) in sharp_items.iter().zip([34, 48]) {
                    assert_eq!(item.role, Role::Dialogue, "{id} (sharp)");
                    assert_eq!(item.rect.y, y, "{id} (sharp)");
                    assert!(item.rect.x >= 50 && item.rect.x + item.rect.w <= 103, "{id} (sharp): {:?}", item.rect);
                    let (start, end) = sharp.ink_extent(&item.text, item.role, item.rect.w).unwrap();
                    let left = item.rect.x as f32 + start;
                    let right = item.rect.x as f32 + end;
                    assert!(left >= 48.0 && right + 1.0 <= 105.0, "{id} (sharp): {} {left}..{right}", item.text);
                }
                checked += 1;
            }
        }
        assert_eq!(checked, 42);
    }

    #[test]
    fn waiting_blinks_at_the_top_right_with_an_eight_pixel_margin() {
        use crate::compose::{CLEAR, Size};
        use saito_battle::content::testing;
        let b = Battle::new(testing::round_setup(testing::LINK_BATTLE, testing::stats(100)), testing::content());
        let mut text = TextSink::new(Enhancements::NONE, None);
        let mut problems = Problems::default();
        let mut assets = Bundle::default();
        assets.hud.waiting.pixels = vec![1; 20 * Tiles::TILE];
        assets.hud.waiting_palette[1] = 0x7FFF;
        let mut layer = Layer::new(1, 3);
        for width in [240, 320] {
            layer.set_size(Size::new(width, 160));
            for tick in [0, 31, 32, 63] {
                layer.clear();
                draw_waiting(&b, &assets, Seat::alone(0), tick, &mut layer, &mut text, &mut problems);
                let ink = layer.pixels.iter().enumerate().filter(|(_, px)| **px != CLEAR);
                let count = ink.inspect(|(i, _)| {
                    assert!((width - 88..width - 8).contains(&(i % width)));
                    assert!((32..48).contains(&(i / width)));
                }).count();
                assert_eq!(count, if tick < 32 { 80 * 16 } else { 0 });
            }
        }
    }

    #[test]
    fn real_rom_extracts_tactics_and_renders_all_screens_cleanly() {
        let Ok(source) = saito_extract::RomSource::from_env() else {
            return;
        };
        let content_dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content"));
        let (loaded, _) = saito_content::load::load_battle(content_dir, "exe45").unwrap_or_else(|report| panic!("{report}"));
        let recipe = saito_content::load::recipe(&loaded).expect("BR4J extraction recipe");
        let Ok(roms) = source.read(&recipe) else {
            return;
        };
        let mut extracted = recipe.extract(&roms).expect("exe45 ROM extraction succeeds");
        extracted.attach_hd_chip_art(&source);
        let has_roll_art = extracted.graphics.custom.hd_chip_art.as_ref().is_some_and(|a| a.entries.contains_key("roll"));
        let has_delta_art = extracted.graphics.custom.hd_chip_art.as_ref().is_some_and(|a| {
            a.entries.contains_key("deltaray") || a.shared_pictures.contains_key("deltaray")
        });
        // BR4J centers each bar on x=120. The two Program Advance logos have no bar.
        for (index, banner) in extracted.graphics.hud.banners.iter().enumerate() {
            let id = index * 4;
            if matches!(id, 0x24 | 0x34) {
                assert!(banner.bar.is_none());
                continue;
            }
            let bar = banner.bar.as_ref().unwrap_or_else(|| panic!("BR4J banner {id:#04x} is missing its sharp HUD bar"));
            let coverage = crate::shapes::coverage(bar);
            // Each slanted end occupies one tile. The center is solid up to the last tile.
            let width = 240 - 2 * usize::from(banner.x);
            let row = &coverage[8 * 160..9 * 160];
            assert!(row[8..width - 8].iter().all(|&pixel| pixel), "short BR4J bar {id:#04x}");
            assert!(row[width..].iter().all(|&pixel| !pixel), "long BR4J bar {id:#04x}");
        }
        assert_eq!(extracted.graphics.hud.waiting.len(), 20, "BR4J tactics wait uses two rows of ten tiles");
        let gauge = &extracted.graphics.hud.shapes;
        let gauge_frame = gauge.gauge_frame.as_ref().expect("BR4J gauge frame").parts[0].drawing.clone();
        let gauge_cells = gauge.gauge_cells.clone().expect("BR4J gauge fill");
        assert!(gauge_cells.cut && gauge_cells.full.is_empty() && gauge_cells.l_or_r.is_empty());
        let boxes = &extracted.graphics.hud.shapes.chatbox;
        for (step, rows) in [2, 4, 6, 8].into_iter().enumerate() {
            let map = boxes[step].as_ref().expect("BR4J chatbox opening step");
            assert_eq!(map.parts.iter().map(|p| p.cells.len()).sum::<usize>(), rows * saito_assets::Chatbox::COLUMNS);
        }
        let prompt_box = boxes[3].as_ref().unwrap().parts[0].drawing.clone();
        let bar = extracted.graphics.hud.real_op_bar.as_ref().expect("BR4J chip bar");
        assert!(bar.frames.iter().all(|pair| pair.len() == 40));
        assert_eq!((bar.cursor_top.len(), bar.cursor_sides.len()), (24, 4));
        assert_eq!(bar.bonus_rows.len(), 20);
        let bonus_rows = bar.bonus_rows.clone();
        let bonus_palette = bar.cursor_palette;
        assert_eq!(bar.font.len(), extracted.graphics.hud.font.len());
        let tactics = extracted.graphics.hud.tactics.as_ref().expect("exe45 extracts hud.tactics");
        assert_eq!(tactics.window_tiles.len(), 78);
        assert_eq!(tactics.header_map.len(), 18);
        assert_eq!(tactics.target_map.len(), 18 * 16);
        assert_eq!(tactics.distance_map.len(), 18 * 16);
        assert_eq!(tactics.chip_card_tiles.len(), 20);
        assert_eq!(tactics.chip_card_map.len(), 10 * 17);
        let art = tactics.shapes.clone();
        assert_eq!(tactics.chip_card_font.glyph_size(), (8, 16));
        let ja = saito_content::locale::load(&content_dir.join("exe45"), "ja").unwrap().unwrap();
        for key in ja.navis.keys() {
            for page in ["target", "distance"] {
                let id = format!("tactics.{key}.{page}");
                let Some(prompt) = ja.text("lettering", &id) else { continue };
                assert_eq!(prompt.lines().count(), 2, "{id}");
                for line in prompt.lines() {
                    let (glyphs, missing) = tactics.chip_card_font.glyphs(line);
                    assert!(missing.is_empty(), "{id}: {missing:?}");
                    assert!((1..=5).contains(&glyphs.len()), "{id}: {line}");
                }
            }
        }
        assert_eq!(art.emblems.len(), 21);
        assert_eq!((art.cursor_top.len(), art.cursor_sides.len(), art.lock_on.len()), (3, 2, 3));
        assert_eq!(art.drawings().count(), 60);
        assert!(art.damage.is_some());
        let shows = |f: &crate::render::Frame, d: &Drawing| {
            f.text.iter().any(|item| item.drawn.as_ref().is_some_and(|drawn| drawn.pieces.iter().any(|p| p.drawing.hash == d.hash)))
        };
        assert!(extracted.graphics.sprite(0x20, 0x17).is_some(), "BR4J RockMan portrait 20-17 must be extracted");

        // Build a real exe45 battle and render every Tactics screen state.
        let content = Arc::new(loaded);
        let megaman = content.defs.navi_by_key("megaman").unwrap();
        let cannon = content.defs.chip_by_key("cannon").unwrap();
        let sword = content.defs.chip_by_key("sword").unwrap();
        let roll = content.defs.chip_by_key("roll").unwrap();
        let mut setup = saito_battle::content::testing::round_setup(
            saito_battle::content::testing::LINK_BATTLE,
            saito_battle::content::testing::megaman_on(&content),
        );
        saito_battle::content::testing::on(&mut setup, &content);
        setup.settings.effects |= saito_battle::setup::effects::SET;
        for side in 0..2 {
            setup.navi_stats[side].navi = megaman;
            // Match EXE4.5's normal build. A zero trail deletes the panel
            // under a dodging target before PlantMan's vine can emerge.
            setup.navi_stats[side].bugs.panel_trail_kind = 0xFF;
            setup.navi_stats[side].hp = 800;
            setup.navi_stats[side].max_hp = 800;
            for i in 0..30 {
                let chip = match i % 3 {
                    0 => cannon,
                    1 => sword,
                    _ => roll,
                };
                setup.players[side].folder.chips[i] = Some(saito_battle::custom::FolderChip::new(chip, saito_battle::content::ChipCode(0)));
            }
        }

        let mut b = Battle::new(setup.clone(), content.clone());
        let step = |b: &mut Battle, l: u16, r: u16| b.tick(&[PlayerTick::buttons(l), PlayerTick::buttons(r)], TickEvents::default());
        let dump_dir = std::env::var("SAITO_TACTICS_DUMP_DIR").ok();
        let (numbers, _) = saito_content::load::asset_numbers(&b.content, &extracted.index).expect("asset numbers");
        use saito_battle::content::SoundRole::{GaugeFull, GaugeMega, GaugeStandard};
        let songs = [GaugeStandard, GaugeMega, GaugeFull].map(|role| numbers.sounds[b.roles().sound(role).0 as usize]);
        assert_eq!(songs, [0x1E2, 0x1E3, 0x1E4]);
        let graphics = crate::graphics::GameGraphics::new(Arc::new(extracted.graphics)).with_numbers(Arc::new(numbers));
        let mut renderer = Renderer::with_graphics(graphics);
        let zh = saito_content::locale::load(&content_dir.join("exe45"), "zh-Hans").unwrap().map(Arc::new);
        let vfont = Arc::new(crate::vfont::VectorFont::bundled_for("zh-Hans"));
        let mut tr = crate::vfont::TextRenderer::new(vfont.clone());
        let mut tr4 = dump_dir.as_ref().map(|_| crate::vfont::TextRenderer::new(vfont.clone()));

        let mut dump = |renderer: &mut Renderer, b: &Battle, name: &str| {
            let frame = renderer.render(b, [None, None]);
            assert!(!frame.pixels.is_empty(), "{name}: rendered frame must be non-empty");
            if name == "tactics_waiting_sharp" {
                assert!(frame.text.iter().any(|item| item.text == "战术调整中…" && item.rect.y == 32));
            } else if name.ends_with("_sharp") {
                if name == "rockman_deleted_sharp" {
                    assert!(frame.text.iter().any(|item| item.text == "ROCKMAN DELETED"));
                }
                assert!(frame.text.iter().any(|item| item.vscale.is_some() && item.drawn.is_some()), "{name}: missing bar behind letters");
            }
            if let Some(dir) = dump_dir.as_deref() {
                let path = Path::new(dir).join(format!("{name}.png"));
                crate::present::write_png(&path, &frame, 2, Some(&mut tr)).expect("write png");
                if name.ends_with("_hd") || name.ends_with("_zh") || name.ends_with("_hud") {
                    let path = Path::new(dir).join(format!("{name}_4x.png"));
                    crate::present::write_png(&path, &frame, 4, tr4.as_mut()).expect("write png");
                }
            }
        };

        let hd = Enhancements { hud: true, text: true, ..Enhancements::NONE };

        // A stage boulder can be visible and targetable without ACTIVE.
        let mut rocks = setup.clone();
        rocks.settings.stage = content.stage_by_key("netbattle-25");
        for stats in &mut rocks.navi_stats {
            stats.navi = content.defs.navi_by_key("protoman").unwrap();
        }
        let mut stage = Battle::new(rocks, content.clone());
        let mut saw_rocks = false;
        for _ in 0..400 {
            step(&mut stage, 0, 0);
            let Some(menu) = stage.tactics.as_mut() else { continue };
            if menu.sides[0].phase != TacticsPhase::Target { continue }
            assert_eq!(menu.sides[0].targets.len(), 3);
            menu.sides[0].target_cursor = 2;
            let Some((target, 0)) = stage.tactics_highlighted_target(0) else { continue };
            assert_eq!(Some(target), stage.field.objects.slots[7]);
            renderer.set_strings(zh.clone());
            renderer.set_enhancements(hd, Some(vfont.clone()));
            dump(&mut renderer, &stage, "target_boulders");
            renderer.set_enhancements(Enhancements::NONE, None);
            renderer.set_strings(None);
            saw_rocks = true;
            break;
        }
        assert!(saw_rocks);

        // In the target menu a navi's extra layer flashes with its body.
        // Compare against the same frame with only that layer hidden.
        for key in ["bass", "fireman", "knightman", "numberman", "aquaman", "windman", "metalman"] {
            let mut round = setup.clone();
            let navi = content.defs.navi_by_key(key).unwrap();
            for stats in &mut round.navi_stats {
                stats.navi = navi;
                stats.hp = content.navi(navi).fresh.unwrap().hp;
                stats.max_hp = stats.hp;
            }
            let mut game = Battle::new(round, content.clone());
            renderer.problems.recheck();
            let mut seen = [false; 3];
            for _ in 0..400 {
                step(&mut game, 0, 0);
                let Some((target, shader)) = game.tactics_highlighted_target(0) else { continue };
                if dump_dir.is_some() && key == "bass" && shader != 0 {
                    renderer.set_strings(zh.clone());
                    renderer.set_enhancements(Enhancements { text: true, ..Enhancements::NONE }, Some(vfont.clone()));
                    dump(&mut renderer, &game, &format!("target_bass_level_{:02}", shader & 31));
                    renderer.set_enhancements(Enhancements::NONE, None);
                    renderer.set_strings(None);
                }
                let (index, phase) = match shader {
                    0 => (0, "normal"),
                    0x4210 => (1, "fade"),
                    0x7fff => (2, "flash"),
                    _ => continue,
                };
                if seen[index] || game.tactics.as_ref().unwrap().sides[0].phase != TacticsPhase::Target {
                    continue;
                }
                assert_eq!(Some(target), game.player(1));
                let overlay = game.objects.get(target).related[1].expect("navi overlay");
                assert_eq!(game.objects.get(overlay).related[0], Some(target));
                let mut hidden = game.clone();
                hidden.objects.get_mut(overlay).set_visible(false);
                let normal = renderer.render(&game, [None, None]).pixels;
                let bare = renderer.render(&hidden, [None, None]).pixels;
                let mut changed = normal.iter().zip(bare).filter_map(|(&a, b)| (a != b).then_some(a)).peekable();
                // 10-06 starts with a blank frame for 25 ticks. NumberMan's
                // first digits appear only after the menu closes.
                if key != "numberman" {
                    assert!(changed.peek().is_some(), "{key}: missing layer");
                    let level = shader & 31;
                    let mut has_detail = false;
                    for pixel in changed {
                        has_detail |= pixel & 0x7fff != 0x7fff;
                        assert!([0, 5, 10].iter().all(|shift| (pixel >> shift) & 31 >= level), "{key}: target shade");
                    }
                    assert_eq!(has_detail, shader != 0x7fff, "{key}: target detail");
                }
                renderer.set_strings(zh.clone());
                renderer.set_enhancements(Enhancements { text: true, ..Enhancements::NONE }, Some(vfont.clone()));
                dump(&mut renderer, &game, &format!("target_{key}_{phase}"));
                renderer.set_enhancements(Enhancements::NONE, None);
                renderer.set_strings(None);
                seen[index] = true;
                if seen == [true; 3] {
                    break;
                }
            }
            assert_eq!(seen, [true; 3], "{key}: tactics highlight");
            assert!(renderer.problems.is_empty(), "{key}: {:?}", renderer.problems.lines());
        }

        // Exercise the actual navi sheets, portraits, emblems and weapon animations.
        // IDs 13 and 14 have no playable sprite in BR4J.
        for key in [
            "megaman", "roll", "gutsman", "windman", "searchman", "fireman", "thunderman", "protoman", "numberman", "metalman",
            "junkman", "aquaman", "woodman", "starman", "shadowman", "knightman", "napalmman", "iceman", "elecman", "plantman", "bass",
        ] {
            let navi = content.defs.navi_by_key(key).unwrap();
            let mut round = setup.clone();
            round.navi_stats[0].navi = navi;
            if matches!(key, "aquaman" | "knightman" | "plantman" | "woodman" | "iceman" | "junkman" | "napalmman" | "numberman") {
                // Solid panels for jump landings, vines and the water splash.
                round.settings.stage = content.stage_by_key("netbattle-1");
            }
            if matches!(key, "bass" | "knightman" | "woodman" | "napalmman") {
                // Equip the first special on L alongside the default R attack.
                let schema = content.defs.schema(content.defs.rules().unwrap().setup);
                let place = schema.place(schema.index_of("action_l").unwrap());
                let saito_content_api::FieldType::Enum(names) = place.ty() else { unreachable!() };
                let shield = names.iter().position(|name| name == "shield").unwrap();
                round.players[0].rules.as_mut().unwrap().set_at(place, saito_content_api::FieldValue::Enum(shield as _).load()).unwrap();
            }
            let mut game = Battle::new(round, content.clone());
            renderer.problems.recheck();
            let mut shown = false;
            let mut captured = None;
            for _ in 0..400 {
                if game.round.battle_time > 0 {
                    break;
                }
                if dump_dir.is_some()
                    && let Some(phase) = game.tactics.as_ref().map(|t| t.sides[0].phase)
                    && matches!(phase, TacticsPhase::Target | TacticsPhase::Distance)
                    && captured != Some(phase)
                {
                    captured = Some(phase);
                    let page = if phase == TacticsPhase::Target { "target" } else { "distance" };
                    renderer.set_strings(zh.clone());
                    dump(&mut renderer, &game, &format!("pixel_{key}_{page}"));
                    renderer.set_enhancements(Enhancements { hud: true, ..Enhancements::NONE }, Some(vfont.clone()));
                    dump(&mut renderer, &game, &format!("pixel_hud_{key}_{page}"));
                    renderer.set_enhancements(Enhancements { text: true, ..Enhancements::NONE }, Some(vfont.clone()));
                    dump(&mut renderer, &game, &format!("zh_{key}_{page}"));
                    renderer.set_enhancements(Enhancements::NONE, None);
                    renderer.set_strings(None);
                }
                if !shown && game.tactics.as_ref().is_some_and(|t| t.sides[0].phase == TacticsPhase::Distance) {
                    dump(&mut renderer, &game, &format!("tactics_{key}"));
                    shown = true;
                }
                let input = [0, 1].map(|side| game.tactics_auto_dismiss_keys(side).unwrap_or(0));
                step(&mut game, input[0], input[1]);
            }
            assert!(shown, "{key}: opening tactics");
            let player = game.player(0).unwrap();
            if key == "numberman" {
                let mut idle = game.clone();
                let face = idle.objects.get(player).related[1].unwrap();
                for _ in 0..28 {
                    step(&mut idle, 0, 0);
                }
                let mut blank = idle.clone();
                blank.objects.get_mut(face).set_visible(false);
                let shown = renderer.render(&idle, [None, None]).pixels;
                assert!(shown != renderer.render(&blank, [None, None]).pixels, "missing NumberMan digits");
                dump(&mut renderer, &idle, "numberman_digits");
            }

            if key == "woodman" {
                let mut volley = game.clone();
                let mut visible = false;
                for t in 0..180 {
                    step(&mut volley, if t == 0 { keys::L } else { 0 }, 0);
                    let mut hidden = volley.clone();
                    let mut count = 0;
                    for r in volley.objects.in_order().filter(|&r| volley.local_kind_key(r) == "flying-shot") {
                        assert_eq!(volley.objects.sprite(r).look.shadow, saito_battle::object::sprite::Shadow::Ground);
                        hidden.objects.get_mut(r).set_visible(false);
                        count += 1;
                    }
                    if count == 2 && renderer.render(&volley, [None, None]).pixels != renderer.render(&hidden, [None, None]).pixels {
                        dump(&mut renderer, &volley, "woodman_volley");
                        visible = true;
                        break;
                    }
                }
                assert!(visible, "WoodMan volley");
            }
            if key == "knightman" {
                let mut throw = game.clone();
                for t in 0..160 {
                    step(&mut throw, if t == 0 { keys::L } else { 0 }, 0);
                    if throw.objects.in_order().any(|r| throw.local_kind_key(r) == "operator/knight-ball") {
                        dump(&mut renderer, &throw, "knightman_throw");
                        break;
                    }
                }
                assert!(throw.objects.in_order().any(|r| throw.local_kind_key(r) == "operator/knight-ball"));
            }
            if key == "bass" {
                let mut rapid = game.clone();
                let mut frames = 0;
                for t in 0..194 {
                    step(&mut rapid, if t == 0 { keys::L } else { 0 }, 0);
                    if rapid.objects.get(player).anim == 17 {
                        frames += 1;
                        if matches!(frames, 1 | 3 | 7 | 11 | 15 | 18) {
                            dump(&mut renderer, &rapid, &format!("rapid_{frames}"));
                        }
                    }
                }
                assert!(frames >= 60, "Forte shooting");
            }
            let mut guarding = game.clone();
            let guard = content.defs.chip_by_key("guard1").unwrap();
            assert!(guarding.hands[0].push_real_op(guard, 10, 0, 0));
            let mut raised = false;
            for _ in 0..180 {
                step(&mut guarding, 0, 0);
                let Some(shield) = guarding.objects.get(player).related[0] else { continue };
                if guarding.local_kind_key(shield) != "guard-shield" || guarding.objects.sprite(shield).id.is_none() {
                    continue;
                }
                dump(&mut renderer, &guarding, &format!("guard_{key}"));
                raised = true;
                break;
            }
            assert!(raised, "{key} shield");

            let mut firing = game.clone();
            let vulcan = content.defs.chip_by_key("vulcan1").unwrap();
            assert!(firing.hands[0].push_real_op(vulcan, 10, 0, 0));
            let mut phases = [false; 3];
            for _ in 0..180 {
                step(&mut firing, 0, 0);
                let Some(gun) = firing.objects.get(player).related[0] else { continue };
                let sprite = firing.objects.sprite(gun);
                if sprite.id.is_none() {
                    continue;
                }
                assert_eq!(sprite.anim / 3, content.identity(content.navi(navi).identity).record.ai_index, "{key} Vulcan");
                let phase = usize::from(sprite.anim % 3);
                if !phases[phase] {
                    dump(&mut renderer, &firing, &format!("vulcan_{key}_{phase}"));
                    phases[phase] = true;
                }
                if phases == [true; 3] {
                    break;
                }
            }
            assert_eq!(phases, [true; 3], "{key}: Vulcan phases");
            let mut saw_charge = false;
            let mut saw_full = false;
            if key == "napalmman" {
                let mut light = game.clone();
                let mut both = false;
                for t in 0..180 {
                    step(&mut light, if t == 0 { keys::L } else { 0 }, 0);
                    if light.objects.in_order().filter(|&r| light.local_kind_key(r) == "operator/fire-bomb").count() == 2 {
                        dump(&mut renderer, &light, "napalmman_double");
                        both = true;
                        break;
                    }
                }
                assert!(both);
            }
            let projectile = match key {
                "searchman" => Some("operator/scope-mark"),
                "iceman" => Some("operator/ice-bomb"),
                "napalmman" => Some("operator/napalm-bomb"),
                "numberman" => Some("dice"),
                "elecman" => Some("thunder/ball"),
                "thunderman" => Some("operator/thunder-cloud"),
                "knightman" => Some("operator/knight-spin"),
                "plantman" => Some("operator/plant-vine"),
                "woodman" => Some("woodman/tower"),
                "starman" => Some("operator/star"),
                "aquaman" => Some("operator/aqua-shot"),
                "metalman" => Some("operator/metal-blade"),
                "junkman" => Some("operator/junk-press"),
                "shadowman" => Some("antidmg/shuriken"),
                _ => None,
            };
            let mut projectile_frames = 0;
            let mut beam = 0;
            if key == "aquaman" {
                use saito_battle::collision::{f1, timer};
                let c = game.objects.get(game.player(1).unwrap()).collision.unwrap();
                game.collision.get_mut(c).f1 |= f1::IMMOBILIZED;
                game.collision.get_mut(c).status_timers[timer::IMMOBILIZE] = 160;
            }
            if matches!(key, "knightman" | "woodman") {
                let mut jump = game.clone();
                jump.real_op_tactics[0].distance = 1;
                for _ in 0..60 {
                    step(&mut jump, 0, 0);
                    if jump.objects.get(player).pos.z >= 0x28_0000 {
                        dump(&mut renderer, &jump, &format!("jump_{key}"));
                        break;
                    }
                }
                assert!(jump.objects.get(player).pos.z > 0, "{key} jump");
            }
            let mut water = 0;
            for tick in 0..304 {
                step(&mut game, match tick { 0 => keys::R, 235 if key != "knightman" => keys::L, _ => 0 }, 0);
                if key == "woodman" && game.objects.get(player).anim == 15 && game.objects.get(player).pos.z == 0x35_0000 {
                    dump(&mut renderer, &game, "woodman_descending");
                }
                if key == "junkman" && tick == 13 {
                    dump(&mut renderer, &game, "junkman_trash");
                }
                if key == "iceman" && game.objects.in_order().any(|r| game.local_kind_key(r) == "operator/ice-pillar" && game.objects.get(r).timer == 10) {
                    dump(&mut renderer, &game, "iceman_pillars");
                }
                if key == "thunderman" && tick == 114 {
                    dump(&mut renderer, &game, "thunderman_patrol");
                }
                if key == "aquaman" && (water > 0 || game.objects.get(player).anim == 7) {
                    water += 1;
                    match water {
                        6 => dump(&mut renderer, &game, "aqua_launch"),
                        26 => dump(&mut renderer, &game, "aqua_landing"),
                        _ => {}
                    }
                }
                if key == "bass" && game.objects.get(player).anim == 15 {
                    beam += 1;
                    if beam == 19 {
                        dump(&mut renderer, &game, "bass_burst");
                    }
                }
                if let Some(kind) = projectile.filter(|_| projectile_frames < if key == "junkman" { 40 } else { 14 }) {
                    for r in game.objects.in_order().filter(|&r| game.local_kind_key(r) == kind) {
                        let mut hidden = game.clone();
                        hidden.objects.get_mut(r).set_visible(false);
                        if renderer.render(&game, [None, None]).pixels != renderer.render(&hidden, [None, None]).pixels {
                            projectile_frames += 1;
                            if key == "junkman" && projectile_frames == 40 {
                                dump(&mut renderer, &game, "junkman_extended");
                            }
                            if matches!(key, "starman" | "aquaman" | "junkman" | "knightman" | "plantman") {
                                assert_eq!(game.objects.sprite(r).look.shadow, saito_battle::object::sprite::Shadow::WithSprite, "{key}: first piece is artwork");
                            }
                            if projectile_frames == (if key == "shadowman" { 5 } else { 14 }) {
                                dump(&mut renderer, &game, &format!("attack_{key}"));
                            }
                        }
                    }
                }
                if tick % 3 == 0 {
                    renderer.render(&game, [None, None]);
                }
                if let Some(glow) = game.actors.get(game.player_actor(0).unwrap()).charge_glow {
                    let full = game.objects.sprite(glow).anim == 2;
                    let seen = if full { &mut saw_full } else { &mut saw_charge };
                    if !*seen {
                        let mut hidden = game.clone();
                        hidden.objects.get_mut(glow).set_visible(false);
                        let shown = renderer.render(&game, [None, None]).pixels;
                        if shown != renderer.render(&hidden, [None, None]).pixels {
                            let phase = if full { "full" } else { "start" };
                            dump(&mut renderer, &game, &format!("charge_{key}_{phase}"));
                            *seen = true;
                        }
                    }
                }
            }
            if key == "junkman" { assert_eq!(projectile_frames, 40); }
            assert_eq!(projectile_frames > 0, projectile.is_some(), "{key} attack pixels");
            assert_eq!(saw_charge, key != "windman", "{key} charging pixels");
            assert_eq!(saw_full, key != "windman", "{key} full-charge pixels");
            assert!(renderer.problems.is_empty(), "{key}: {:?}", renderer.problems.lines());
        }

        // Capture both openings from the same round, including the wait for the slower side.
        let mut seen = Vec::new();
        let mut waiting_frames = 0;
        for _ in 0..400 {
            if b.banner.active && b.banner.step == 4 && b.banner.timer == 0 {
                let name = if b.round.mode == mode::BANNER { "round_start" } else { "battle_start" };
                seen.push(name);
                dump(&mut renderer, &b, name);
                renderer.set_strings(zh.clone());
                renderer.set_enhancements(Enhancements { hud: true, text: true, ..Enhancements::NONE }, Some(vfont.clone()));
                dump(&mut renderer, &b, &format!("{name}_sharp"));
                renderer.set_strings(None);
                renderer.set_enhancements(Enhancements::NONE, None);
            }
            if b.round.battle_time > 0 {
                break;
            }
            let left = b.tactics_auto_dismiss_keys(0).unwrap_or(0);
            let mut right = 0;
            if let Some(t) = &b.tactics {
                match t.sides[0].phase {
                    TacticsPhase::Opening { to_target: true } if t.sides[0].window_height == saito_battle::tactics::WINDOW_STEP => {
                        dump(&mut renderer, &b, "opening_first_frame");
                        renderer.hide_tactics = true;
                        dump(&mut renderer, &b, "practice_preview");
                        renderer.hide_tactics = false;
                    }
                    TacticsPhase::Target => dump(&mut renderer, &b, "opening_target"),
                    TacticsPhase::Distance => dump(&mut renderer, &b, "opening_distance"),
                    TacticsPhase::Waiting => {
                        assert_eq!(t.sides[0].waiting_tick.0 as usize, waiting_frames % 64);
                        if waiting_frames == 0 {
                            dump(&mut renderer, &b, "tactics_waiting");
                            renderer.consoles = crate::seat::Consoles::Both;
                            dump(&mut renderer, &b, "tactics_waiting_both");
                            renderer.consoles = crate::seat::Consoles::One;
                            renderer.set_strings(zh.clone());
                            renderer.set_enhancements(Enhancements { hud: true, ..Enhancements::NONE }, Some(vfont.clone()));
                            dump(&mut renderer, &b, "tactics_waiting_sharp");
                            renderer.set_strings(None);
                            renderer.set_enhancements(Enhancements::NONE, None);
                        }
                        // Keep the opponent on Target for one full blink cycle.
                        if waiting_frames >= 64 {
                            right = b.tactics_auto_dismiss_keys(1).unwrap_or(0);
                        }
                        waiting_frames += 1;
                    }
                    _ => {}
                }
            }
            step(&mut b, left, right);
        }
        assert!(waiting_frames > 64);
        assert_eq!(seen, ["round_start", "battle_start"]);
        assert!(b.round.battle_time > 0);

        // The pending bonus belongs to the local Navi. The selectable row may be full,
        // but a confirmed chip replaces the label immediately, even before its action.
        for (key, name, translated, digits, rows) in [
            ("atk-10", "アタック", "攻击", "+10", [0, 2]),
            ("atk-30", "アタック", "攻击", "+30", [0, 4]),
            ("navi-20", "ナビ", "领航员", "+20", [1, 3]),
        ] {
            let mut live = b.clone();
            let chip = live.content.defs.chip_by_key(key).unwrap();
            assert!(live.hands[0].push_real_op(chip, live.content.chip(chip).damage, 0, 0));
            for _ in 0..100 {
                step(&mut live, 0, 0);
                if live.sides[0].special_attack_bonus + live.sides[0].special_navi_bonus > 0 {
                    break;
                }
            }
            assert!(live.real_op_hud[0].as_ref().unwrap().slots.iter().all(Option::is_some));
            let pixels = renderer.render(&live, [None, None]);
            // RockMan starts at (60, 108). Check the two OBJ rows at (-8, -55).
            for (line, row) in rows.into_iter().enumerate() {
                for x in 0..24 {
                    for y in 0..8 {
                        let index = bonus_rows.get(row * 4 + x / 8).unwrap()[y * 8 + x % 8];
                        if index != 0 {
                            let at = (53 + line * 8 + y) * pixels.size.width + 52 + x;
                            assert_eq!(pixels.pixels[at], bonus_palette[index as usize], "{key} row {line} at {x},{y}");
                        }
                    }
                }
            }
            dump(&mut renderer, &live, &format!("bonus_{key}_pixel"));
            renderer.set_enhancements(Enhancements { hud: true, ..Enhancements::NONE }, Some(vfont.clone()));
            let frame = renderer.render(&live, [None, None]);
            let label = frame.text.iter().find(|t| t.text == name).expect("sharp HUD without sharp text").rect;
            let number = frame.text.iter().find(|t| t.text == digits).unwrap().rect;
            assert_eq!(label, Rect::new(52, 53, 24, 8));
            assert_eq!(number, Rect::new(52, 61, 18, 8));
            dump(&mut renderer, &live, &format!("bonus_{key}_hud"));
            renderer.set_enhancements(hd, Some(vfont.clone()));
            renderer.set_strings(zh.clone());
            dump(&mut renderer, &live, &format!("bonus_{key}_zh"));
            let owner = live.player(0).unwrap();
            live.objects.get_mut(owner).pos.z += 5 << 16;
            let frame = renderer.render(&live, [None, None]);
            let zh_title = frame.text.iter().find(|t| t.text == translated).unwrap().rect;
            let zh_amount = frame.text.iter().find(|t| t.text == digits).unwrap().rect;
            assert_eq!(zh_title, Rect::new(label.x - 3, label.y - 5, 24, 8));
            assert_eq!(zh_amount, Rect::new(number.x, number.y - 5, 18, 8));
            live.setup.local_side = 1;
            assert!(!renderer.render(&live, [None, None]).text.iter().any(|t| t.text == digits));
            renderer.consoles = crate::seat::Consoles::Both;
            let both = renderer.render(&live, [None, None]);
            let mut amounts = both.text.iter().filter(|t| t.text == digits);
            let amount = amounts.next().unwrap().rect;
            assert!(amounts.next().is_none());
            let title = both.text.iter().find(|t| t.text == translated).unwrap().rect;
            assert_eq!(title.x + title.w / 2, amount.x + amount.w / 2);
            renderer.set_strings(None);
            let jp = renderer.render(&live, [None, None]);
            let kana = jp.text.iter().find(|t| t.text == name).unwrap().rect;
            assert_eq!(kana.x, amount.x);
            renderer.set_strings(zh.clone());
            renderer.consoles = crate::seat::Consoles::One;
            live.setup.local_side = 0;
            assert!(live.hands[0].push_real_op(cannon, 40, 0, 0));
            assert!(!renderer.render(&live, [None, None]).text.iter().any(|t| t.text == digits || t.text == translated));
            renderer.set_strings(None);
            renderer.set_enhancements(Enhancements::NONE, None);
        }

        // The losing console uses its own Navi's deletion banner.
        {
            let mut loss = b.clone();
            loss.fight.state = fight::LOSE;
            loss.round.winner = 1;
            assert!(loss.start_banner(loss.result_banner(0, false)));
            loss.banner.step = 4;
            dump(&mut renderer, &loss, "rockman_deleted");
            renderer.set_strings(zh.clone());
            renderer.set_enhancements(Enhancements { hud: true, text: true, ..Enhancements::NONE }, Some(vfont.clone()));
            dump(&mut renderer, &loss, "rockman_deleted_sharp");
            renderer.set_strings(None);
            renderer.set_enhancements(Enhancements::NONE, None);
        }

        // BR4J 0x080161B8. The full bar stays solid. Check both sides of
        // the marks, including the last partial cell before full charge.
        {
            let mut live = b.clone();
            for (g, color, empty) in [
                (0, 0x7FBC, 0x4108),
                (0x0B40, 0x7FBC, 0x4108),
                (0x14FF, 0x7FBC, 0x4108),
                (0x1500, 0x037F, 0x292A),
                (0x1E40, 0x037F, 0x292A),
                (0x29FF, 0x037F, 0x292A),
                (0x2A00, 0x7E47, 0x38E8),
                (0x32C0, 0x7E47, 0x38E8),
                (0x3FFF, 0x7E47, 0x38E8),
                (0x4000, 0x151F, 0x206B),
            ] {
                live.sides[0].gauge = g;
                let frame = renderer.render(&live, [None, None]);
                for x in [55, 98, 141, 184] {
                    assert_eq!(frame.pixels[4 * frame.size.width + x], 0x7FBC, "mark at {x}");
                }
                for x in 0..128 {
                    let expected = if x < usize::from(g >> 7) { color } else { empty };
                    assert_eq!(frame.pixels[10 * frame.size.width + 56 + x], expected, "gauge {g:#x}, pixel {x}");
                }
                dump(&mut renderer, &live, &format!("gauge_{g:04x}"));

                renderer.set_enhancements(Enhancements { motion: true, ..hd }, Some(vfont.clone()));
                let sharp = renderer.render(&live, [None, None]);
                assert!(shows(&sharp, &gauge_frame));
                assert!(sharp.text.iter().any(|t| t.text == "CUSTOM"));
                let mut widths = [0.0; 2];
                for p in sharp.text.iter().filter_map(|t| t.drawn.as_ref()).flat_map(|d| &d.pieces) {
                    let (index, ink) = if p.drawing.hash == gauge_cells.filled.hash {
                        (1, color)
                    } else if p.drawing.hash == gauge_cells.empty.hash {
                        (0, empty)
                    } else {
                        continue;
                    };
                    assert!(p.colors.contains(&ink), "gauge {g:#x} palette");
                    let (left, right) = p.cut.unwrap();
                    widths[index] += right - left;
                }
                let filled = f32::from(g) / 128.0;
                assert_eq!(widths, [128.0 - filled, filled], "sharp gauge {g:#x}");
                dump(&mut renderer, &live, &format!("gauge_{g:04x}_hd"));
                renderer.set_enhancements(Enhancements::NONE, None);
            }
        }

        // BR4J 10-55 has two greens. On the first frame the mirrored halves
        // overlap by a pixel, with the top arc 19 + 16 px above MegaMan's feet.
        let ring = |frame: &crate::render::Frame| {
            frame.pixels.iter().enumerate()
                .filter_map(|(i, &c)| matches!(c, 0x03C1 | 0x1B02).then_some((i % frame.size.width, i / frame.size.width)))
                .collect::<Vec<_>>()
        };
        {
            let mut live = b.clone();
            let mut render = |b: &Battle| ring(&renderer.render(b, [None, None]));
            live.round.battle_time = 1;
            let first = render(&live);
            assert_eq!(first.len(), 184);
            assert!(first.contains(&(179, 73)));
            assert!(first.iter().all(|&(x, y)| (164..=194).contains(&x) && (73..=104).contains(&y)));
            live.round.battle_time = 6;
            assert_eq!(render(&live), first);
            live.round.battle_time = 7;
            assert_ne!(render(&live), first);
            live.round.battle_time = 25;
            assert_eq!(render(&live), first);

            let cube = saito_battle::behavior::spawn_kind(&mut live, "rock", Default::default()).unwrap();
            live.create_collision(cube);
            live.field.objects.slots[3] = Some(cube);
            live.objects.get_mut(cube).hp = 200;
            live.real_op_tactics[0].target = Some(cube);
            assert!(render(&live).contains(&(119, 64)));
            live.objects.get_mut(cube).hp = 0;
            assert_eq!(render(&live), first);

            live.setup.local_side = 1;
            let enemy = live.player(0).unwrap();
            live.objects.get_mut(enemy).pos.z += 5 << 16;
            assert_eq!(render(&live), first.iter().map(|&(x, y)| (x, y - 5)).collect::<Vec<_>>());
            let viewer = live.player(1).unwrap();
            let collision = live.objects.get(viewer).collision.unwrap();
            live.collision.get_mut(collision).f1 |= saito_battle::collision::f1::BLIND;
            assert!(render(&live).is_empty());
        }

        // The same live hand as a single bottom row and as two spectator
        // columns. Give the shared star icons distinct, unselected names.
        {
            let mut live = b.clone();
            let blues = live.content.defs.chip_by_key("protoman").unwrap();
            let hand = |chips: [ChipHandle; 3]| Some(saito_content_api::RealOpHud {
                slots: chips.map(Some),
                cursor: 1,
                ..Default::default()
            });
            live.real_op_hud = [hand([roll, cannon, sword]), hand([sword, cannon, blues])];
            renderer.set_strings(zh.clone());
            renderer.set_enhancements(Enhancements { text: true, fill: true, ..Enhancements::NONE }, Some(vfont.clone()));
            let single = renderer.render(&live, [None, None]);
            assert!(single.text.iter().any(|t| t.text == "萝露" && t.rect == Rect::new(8, 144, 64, 16)));
            assert!(!single.text.iter().any(|t| t.text == "布鲁斯"));
            dump(&mut renderer, &live, "real_op_row");
            assert!(!art.cursor_top.iter().chain(&art.cursor_sides).chain(&art.lock_on).any(|d| shows(&single, d)));

            // One complete cycle of the arrow, end caps and mirrored battlefield ring.
            renderer.set_enhancements(hd, Some(vfont.clone()));
            let saved = std::mem::take(&mut renderer.hud_state);
            let mut animated = live.clone();
            for phase in 0..12 {
                animated.round.battle_time = 1 + phase as u32 * 6;
                let frame = renderer.render(&animated, [None, None]);
                let check = |drawing: &Drawing, x: i32, y: i32, flip: bool| {
                    assert!(frame.text.iter().any(|item| {
                        item.rect.x == x && item.rect.y == y && item.drawn.as_ref().is_some_and(|d|
                            d.pieces.iter().any(|p| p.drawing.hash == drawing.hash && p.flip == (flip, false)))
                    }), "missing control at ({x}, {y}) in phase {phase}");
                };
                check(&art.cursor_top[phase % 3], 104, 128, false);
                check(&art.cursor_sides[phase % 2], 80, 144, false);
                check(&art.cursor_sides[phase % 2], 152, 144, true);
                let half = &art.lock_on[[0, 1, 2, 1][phase % 4]];
                check(half, 164, 73, false);
                check(half, 179, 73, true);
                assert!(ring(&frame).is_empty(), "pixel ring under vector reticle");
                for _ in 0..6 {
                    renderer.hud_state.tick(&animated, 0);
                }
            }
            dump(&mut renderer, &live, "real_op_row_hud");
            renderer.hud_state = saved;
            renderer.set_enhancements(Enhancements { text: true, fill: true, ..Enhancements::NONE }, Some(vfont.clone()));
            assert_eq!(renderer.real_op_row(), Some(Rect::new(0, 144, 240, 16)));
            renderer.size = crate::compose::Size::new(320, 200);
            renderer.render(&live, [None, None]);
            assert_eq!(renderer.real_op_row(), Some(Rect::new(40, 184, 240, 16)));
            renderer.size = crate::compose::Size::ORIGINAL;
            live.real_op_hud[0].as_mut().unwrap().shuffling = true;
            for remaining in (1..=50).rev() {
                renderer.observe(&live);
                if matches!(remaining, 50 | 33 | 32 | 17 | 16 | 1) {
                    let frame = renderer.render(&live, [None, None]);
                    assert!(renderer.real_op_row().is_none());
                    let shown = frame.text.iter().any(|t| t.text == "SHUFFLE!" && t.rect == Rect::new(88, 128, 64, 16));
                    assert_eq!(shown, !(17..=32).contains(&remaining), "remaining {remaining}");
                    assert!(frame.text.iter().any(|t| t.text == "加农炮"));
                }
            }
            dump(&mut renderer, &live, "shuffle_row");
            renderer.consoles = crate::seat::Consoles::Both;
            let frame = renderer.render(&live, [None, None]);
            assert_eq!(frame.text.iter().filter(|t| t.text == "SHUFFLE!").count(), 1);
            live.real_op_hud[1].as_mut().unwrap().shuffling = true;
            let frame = renderer.render(&live, [None, None]);
            let notices = frame.text.iter().filter(|t| t.text == "SHUFFLE!").map(|t| t.rect).collect::<Vec<_>>();
            assert_eq!(notices.len(), 2);
            assert!(notices[0].intersect(notices[1]).is_empty());
            dump(&mut renderer, &live, "shuffle_columns");
            live.real_op_hud[1].as_mut().unwrap().shuffling = false;
            live.real_op_hud[0].as_mut().unwrap().shuffling = false;
            renderer.observe(&live);
            for width in [240, 284, 400] {
                renderer.size = crate::compose::Size::new(width, 160);
                let both = renderer.render(&live, [None, None]);
                assert!(renderer.real_op_row().is_none());
                assert!(!both.text.iter().any(|t| t.text == "SHUFFLE!"));
                let rings = ring(&both);
                assert!(rings.contains(&(width / 2 - 61, 73)) && rings.contains(&(width / 2 + 59, 73)));
                let labels = both.text.iter().filter(|t| t.role == Role::FittedCell).map(|t| (t.text.as_str(), t.rect)).collect::<Vec<_>>();
                for (side, names) in [["萝露", "加农炮", "剑"], ["剑", "加农炮", "布鲁斯"]].into_iter().enumerate() {
                    let x = if side == 0 { 8 } else { width as i32 - 72 };
                    let edge = if side == 0 { 0 } else { width - 2 };
                    let fill = if side == 0 { 0x2D9F } else { 0x7EE8 };
                    for (i, name) in names.into_iter().enumerate() {
                        assert!(labels.contains(&(name, Rect::new(x, 20 + 16 * i as i32, 64, 16))), "{labels:?}");
                        if i != 1 {
                            let at = (28 + 16 * i) * width + edge;
                            assert!(!both.pixels[at..at + 2].contains(&fill), "stripe on unselected chip");
                        }
                    }
                }
                dump(&mut renderer, &live, &format!("real_op_columns_{width}"));
            }
            renderer.size = crate::compose::Size::ORIGINAL;

            // Different selections on each side, including the bottom edge of the hand.
            let mut columns = live.clone();
            let recov = content.defs.chip_by_key("recov10").unwrap();
            let air = content.defs.chip_by_key("airshot").unwrap();
            columns.real_op_hud[1] = hand([recov, blues, air]);
            columns.real_op_hud[1].as_mut().unwrap().cursor = 2;
            columns.sides[0].gauge = 0x3400;
            columns.sides[1].gauge = 0x3400;
            let saved = (std::mem::take(&mut renderer.hud_state), std::mem::take(&mut renderer.other_hud));
            for _ in 0..36 {
                renderer.observe(&columns);
            }
            renderer.set_enhancements(hd, Some(vfont.clone()));
            for phase in 0..2 {
                let frame = renderer.render(&columns, [None, None]);
                assert!(!art.cursor_top.iter().any(|d| shows(&frame, d)));
                for (x, y, fill, rim) in [(0, 36, 0x2D9F, 0x1493), (160, 52, 0x7EE8, 0x5502)] {
                    for row in [20, 36, 52] {
                        if row != y {
                            let plate = frame.text.iter().find(|t| t.rect == Rect::new(x, row, 80, 16))
                                .and_then(|t| t.drawn.as_ref()).expect("unselected plate");
                            assert!(plate.off.is_none(), "unselected plate should have no stripe cutout");
                        }
                    }
                    for (dx, flip) in [(0, false), (72, true)] {
                        let cap = frame.text.iter().find(|t| t.rect == Rect::new(x + dx, y, 8, 16))
                            .and_then(|t| t.drawn.as_ref()).expect("column cursor");
                        let piece = &cap.pieces[0];
                        assert_eq!(piece.drawing.hash, art.cursor_sides[phase].hash);
                        assert_eq!(piece.flip, (flip, false));
                        assert_eq!(piece.colors, [rim, fill, 0x7FFF]);
                    }
                }
                dump(&mut renderer, &columns, &format!("columns_{phase}_hud"));
                for _ in 0..6 {
                    renderer.observe(&columns);
                }
            }
            (renderer.hud_state, renderer.other_hud) = saved;
            renderer.set_enhancements(Enhancements { text: true, fill: true, ..Enhancements::NONE }, Some(vfont.clone()));

            // A Navi on either top panel must win over both the tiles and
            // the sharp text, with the columns still at their usual height.
            for side in 0..2 {
                let player = live.player(side).unwrap();
                let obj = live.objects.get_mut(player);
                obj.panel.y = 1;
                obj.pos.y = 4 << 16;
            }
            let top = renderer.render(&live, [None, None]);
            dump(&mut renderer, &live, "real_op_top");
            let hands = std::mem::take(&mut live.real_op_hud);
            let bare = renderer.render(&live, [None, None]);
            live.real_op_hud = hands;
            for x in [8, 168] {
                let label = top.text.iter().find(|t| t.rect == Rect::new(x, 52, 64, 16)).unwrap();
                let mut overlap = 0;
                for y in 52..68 {
                    for i in y * 240 + x as usize..y * 240 + x as usize + 64 {
                        if bare.depth[i] < crate::compose::depth_key(2, 1, 0) {
                            assert!(bare.depth[i] < label.depth);
                            assert_eq!(top.pixels[i], bare.pixels[i]);
                            overlap += 1;
                        }
                    }
                }
                assert!(overlap > 0);
            }
            live.real_op_hud[0].as_mut().unwrap().slots = [None; 3];
            live.used_chips[0] = Some(saito_battle::hud::UsedChip { chip: cannon, damage: 40, bonus: 0, doubled: false, ticks: 30 });
            let both = renderer.render(&live, [None, None]);
            assert!(!both.text.iter().any(|t| t.text == "萝露"));
            assert!(both.text.iter().any(|t| t.text == "加农炮" && t.rect.y == 144));
            renderer.consoles = crate::seat::Consoles::One;
            renderer.set_strings(None);
            renderer.set_enhancements(Enhancements::NONE, None);
        }

        // 1. Target selection (side 0) + OpponentPrompt (if side 1 opened -> check side 0 prompt too).
        step(&mut b, keys::UP, 0);
        assert_eq!(b.fight.state, fight::TACTICS);
        for _ in 0..6 {
            step(&mut b, 0, 0);
        }
        for i in 0..10 {
            step(&mut b, 0, if i == 1 { keys::B } else { 0 });
        }
        // MegaMan's Tactics portrait (20-17) runs idle anim 1: open eyes at tick 1, closed at tick 42, open again at tick 49.
        {
            let portrait_box = |frame: &crate::render::Frame| -> Vec<u16> {
                (22..70).flat_map(|y| (8..48).map(move |x| frame.pixels[y * frame.size.width + x])).collect()
            };
            let mut anim = b.clone();
            anim.tactics.as_mut().unwrap().sides[0].portrait_tick.0 = 1;
            let open = portrait_box(&renderer.render(&anim, [None, None]));
            anim.tactics.as_mut().unwrap().sides[0].portrait_tick.0 = 42;
            let closed = portrait_box(&renderer.render(&anim, [None, None]));
            anim.tactics.as_mut().unwrap().sides[0].portrait_tick.0 = 49;
            let reopened = portrait_box(&renderer.render(&anim, [None, None]));
            assert_ne!(open, closed, "MegaMan Tactics portrait must blink in anim 1");
            assert_eq!(open, reopened, "MegaMan Tactics portrait must return to open eyes after blinking");
        }
        dump(&mut renderer, &b, "tactics_target_ja");
        renderer.set_enhancements(Enhancements { hud: true, ..Enhancements::NONE }, Some(vfont.clone()));
        dump(&mut renderer, &b, "tactics_target_hud");
        let hud_only = renderer.render(&b, [None, None]);
        assert!(hud_only.text.iter().any(|t| t.drawn.as_ref().is_some_and(|d| {
            d.pieces.iter().any(|p| p.drawing.hash == art.header.as_ref().unwrap().hash) && d.off.is_some()
        })), "keep Japanese prompt pixels on top of the sharp menu");

        // Also test zh-Hans Sharp Text rendering of Target screen.
        renderer.set_strings(zh.clone());
        renderer.set_enhancements(Enhancements { text: true, hud: false, motion: false, fill: false, ..Enhancements::NONE }, Some(vfont.clone()));
        dump(&mut renderer, &b, "tactics_target_zh");
        renderer.set_enhancements(hd, Some(vfont.clone()));
        dump(&mut renderer, &b, "tactics_target_hd");
        for (left, expected) in [(true, Align::Left), (false, Align::Center)] {
            renderer.set_enhancements(Enhancements { left_align_chip_names: left, ..hd }, Some(vfont.clone()));
            let frame = renderer.render(&b, [None, None]);
            let names: Vec<_> = frame.text.iter().filter(|t| t.role == Role::FittedCell && t.rect.y == 144).collect();
            assert_eq!(names.len(), 3);
            assert!(names.iter().all(|t| t.align == expected));
            if left {
                dump(&mut renderer, &b, "tactics_left_hd");
            }
        }
        // Resampling at a new display scale must not blend the field
        // through the pale blue join between the two panels.
        let joined = renderer.render(&b, [None, None]);
        let mut scaled = crate::vfont::TextRenderer::new(vfont.clone());
        for scale in [2, 4, 3, 5] {
            let (w, h) = (240 * scale, 160 * scale);
            let mut out = vec![0; w * h];
            crate::present::present(&joined, Some(&mut scaled), &mut out, w, h);
            for y in 72 * scale - 1..=72 * scale {
                let rgb = out[y * w + 21 * scale];
                assert!(rgb & 255 >= 228, "seam at {scale}x, y={y}: {rgb:x}");
            }
        }
        let mut sample = b.clone();
        for target in [true, false] {
            let lower = if target { &art.target } else { &art.distance };
            for height in (2..=WINDOW_MAX_HEIGHT).step_by(2) {
                let st = &mut sample.tactics.as_mut().unwrap().sides[0];
                st.phase = TacticsPhase::Opening { to_target: target };
                st.window_height = height;
                let f = renderer.render(&sample, [None, None]);
                let top = 8 + 4 * i32::from(WINDOW_MAX_HEIGHT - height);
                let mut spans = Vec::new();
                for t in &f.text {
                    let Some(d) = &t.drawn else { continue };
                    if d.pieces.iter().any(|p| [&art.header, lower].iter().any(|a| a.as_ref().unwrap().hash == p.drawing.hash)) {
                        spans.push((t.clip.y, t.clip.y + t.clip.h));
                    }
                }
                spans.sort_unstable();
                let mut end = top;
                for (y0, y1) in spans {
                    assert_eq!(y0, end, "gap in opening at height {height}");
                    end = y1;
                }
                assert_eq!(end, top + 8 * (i32::from(height) + 1));
                if dump_dir.is_some() {
                    dump(&mut renderer, &sample, &format!("open_{target}_{height:02}"));
                }
            }
            for i in 0..3 {
                let st = &mut sample.tactics.as_mut().unwrap().sides[0];
                st.phase = if target { TacticsPhase::Target } else { TacticsPhase::Distance };
                st.cursor_tick = i * 6;
                let f = renderer.render(&sample, [None, None]);
                let cursors = if target { &art.target_cursor } else { &art.distance_cursor };
                assert!(shows(&f, &cursors[i as usize]));
                let megaman_emblem = art.emblems.iter().find(|(k, _)| k == "megaman").map(|(_, d)| d).unwrap();
                assert!(shows(&f, megaman_emblem));
                assert!(shows(&f, lower.as_ref().unwrap()));
            }
        }
        let mut both = b.clone();
        let t = both.tactics.as_mut().unwrap();
        t.sides[1].phase = TacticsPhase::Distance;
        renderer.consoles = crate::seat::Consoles::Both;
        dump(&mut renderer, &both, "tactics_both_hd");
        for width in [240, 268, 320] {
            renderer.size = Size::new(width, 160);
            renderer.set_enhancements(Enhancements { fill: true, ..hd }, Some(vfont.clone()));
            let f = renderer.render(&both, [None, None]);
            let mut titles: Vec<_> = f.text.iter().filter(|t| {
                t.drawn.as_ref().is_some_and(|d| d.pieces.iter().any(|p| p.drawing.hash == art.header.as_ref().unwrap().hash))
            }).map(|t| t.clip).collect();
            titles.sort_by_key(|r| r.x);
            assert_eq!(titles.len(), 2);
            assert!(titles[0].intersect(titles[1]).is_empty(), "{width}: {titles:?}");
            assert_eq!(titles[1].x + titles[1].w, width as i32);
            assert_eq!(titles[0].w, (width as i32 / 2).min(144));
        }
        renderer.size = Size::ORIGINAL;
        renderer.consoles = crate::seat::Consoles::One;
        renderer.set_enhancements(Enhancements { text: true, ..Enhancements::NONE }, Some(vfont.clone()));
        // Tactics allows inspection but never plays a chip. Labels stay at the
        // bottom of the frame even though the menu stays at the top.
        let row_names = |renderer: &mut Renderer, b: &Battle| {
            let frame = renderer.render(b, [None, None]);
            assert!(renderer.real_op_row().is_none());
            let (x, y) = frame.size.origin(Anchor::BOTTOM);
            [0, 1, 2].map(|slot| {
                let rect = Rect::new(x + 8 + 80 * slot, y + 144, 64, 16);
                frame.text.iter().any(|t| t.rect == rect && t.role == Role::FittedCell)
            })
        };
        assert_eq!(row_names(&mut renderer, &b), [true; 3]);
        renderer.size = crate::compose::Size::new(320, 200);
        renderer.set_enhancements(Enhancements { text: true, fill: true, ..Enhancements::NONE }, Some(vfont.clone()));
        assert_eq!(row_names(&mut renderer, &b), [true; 3]);
        dump(&mut renderer, &b, "tactics_target_wide");
        renderer.consoles = crate::seat::Consoles::Both;
        assert_eq!(row_names(&mut renderer, &b), [false; 3]);
        renderer.consoles = crate::seat::Consoles::One;
        renderer.size = crate::compose::Size::ORIGINAL;

        // Switch back to ja pixel-art for remaining screens.
        renderer.set_strings(None);
        renderer.set_enhancements(Enhancements::NONE, None);

        // 2. ChipInfo viewer (R).
        step(&mut b, keys::R, 0);
        step(&mut b, 0, 0);
        dump(&mut renderer, &b, "tactics_chipinfo_ja");
        let mut vulcan = b.clone();
        vulcan.real_op_hud[0].as_mut().unwrap().slots[0] = Some(b.content.defs.chip_by_key("vulcan1").unwrap());
        dump(&mut renderer, &vulcan, "vulcan_ja");
        renderer.set_strings(zh.clone());
        renderer.set_enhancements(Enhancements { text: true, ..Enhancements::NONE }, Some(vfont.clone()));
        dump(&mut renderer, &b, "tactics_chipinfo_zh");
        renderer.set_enhancements(hd, Some(vfont.clone()));
        dump(&mut renderer, &b, "tactics_chipinfo_hd");
        let f = renderer.render(&b, [None, None]);
        assert!(shows(&f, art.card.as_ref().unwrap()));
        assert!(art.chip_arrow.iter().any(|d| shows(&f, d)));
        // BR4J: the card arrows share the element OBJ palette even when the
        // operator's emblem would turn their yellow center dark green.
        let mut arrows = b.clone();
        arrows.stats[0].navi = content.defs.navi_by_key("searchman").unwrap();
        arrows.tactics.as_mut().unwrap().sides[0].phase = TacticsPhase::ChipInfo { slot: 1, return_to_target: true };
        for (i, colors) in [[0x24D4, 0x027F, 0x17DF], [0x24D4, 0x1DB8, 0x027F]].into_iter().enumerate() {
            arrows.tactics.as_mut().unwrap().sides[0].anim_tick = i as u8 * 8;
            renderer.set_enhancements(Enhancements::NONE, None);
            let pixels = renderer.render(&arrows, [None, None]);
            renderer.set_enhancements(hd, Some(vfont.clone()));
            let sharp = renderer.render(&arrows, [None, None]);
            dump(&mut renderer, &arrows, &format!("chip_arrows_{i}_hd"));
            for (x, flip) in [(64 + 2 * i, true), (160 - 2 * i, false)] {
                let row = 67 * pixels.size.width + x;
                assert_eq!([2, 3, 4].map(|dx| pixels.pixels[row + if flip { 15 - dx } else { dx }]), colors);
                let piece = sharp.text.iter().filter(|t| t.rect.x == x as i32 && t.rect.y == 64)
                    .filter_map(|t| t.drawn.as_ref()).flat_map(|d| &d.pieces)
                    .find(|p| p.drawing.hash == art.chip_arrow[i].hash && p.flip == (flip, false)).unwrap();
                assert_eq!(piece.colors, colors);
            }
        }
        assert!(art.elements.iter().flatten().any(|d| shows(&f, d)));
        assert!(f.text.iter().any(|t| t.text == "20"));
        let card = f.text.iter().find(|t| t.drawn.is_some() && t.rect.w == 80 && t.rect.h == 136).unwrap();
        let description = f.text.iter()
            .filter(|t| t.role == Role::Dialogue && t.rect.x == card.rect.x + 4)
            .map(|t| (t.rect.y, t.text.as_str()))
            .collect::<Vec<_>>();
        let roll_text = zh.as_ref().unwrap().chip("roll").unwrap();
        let lines = roll_text.description.as_deref().unwrap().lines();
        assert_eq!(description, [82, 98, 114].into_iter().zip(lines).collect::<Vec<_>>());
        assert!(f.text.iter().any(|t| t.role == Role::FittedCell && t.text == "萝露" && t.rect.y == 144));
        let (width, off) = card.drawn.as_ref().unwrap().off.as_ref().unwrap();
        assert!(off[32 * width + 40], "do not paint over the chip illustration");
        assert!(!off[32 * width + 3], "keep the cartridge rim");
        assert!(shows(&f, art.element_frame.as_ref().unwrap()));
        let picture = Rect::new(card.rect.x + 12, 16, 56, 48);
        assert!(!f.text.iter().any(|t| t.raster.is_some() && t.rect == picture));
        renderer.set_enhancements(Enhancements { hd_chip_art: true, ..hd }, Some(vfont.clone()));
        dump(&mut renderer, &b, "roll_art_hd");
        dump(&mut renderer, &vulcan, "vulcan_art_hd");
        let art_frame = renderer.render(&b, [None, None]);
        assert_eq!(art_frame.text.iter().any(|t| t.raster.is_some() && t.rect == picture), has_roll_art);
        let mut delta = b.clone();
        delta.real_op_hud[0].as_mut().unwrap().slots[0] = Some(b.content.defs.chip_by_key("deltaray").unwrap());
        let frame = renderer.render(&delta, [None, None]);
        assert_eq!(frame.text.iter().any(|t| t.raster.is_some() && t.rect == picture), has_delta_art);
        assert!(frame.text.iter().any(|t| t.text == "260"));
        dump(&mut renderer, &delta, "deltaray_art_hd");
        renderer.set_enhancements(hd, Some(vfont.clone()));
        let frame = renderer.render(&delta, [None, None]);
        assert!(!frame.text.iter().any(|t| t.raster.is_some() && t.rect == picture));
        dump(&mut renderer, &delta, "deltaray_pixel_hd");
        renderer.set_enhancements(Enhancements { text: true, ..Enhancements::NONE }, Some(vfont.clone()));
        let mut inspecting = b.clone();
        let TacticsPhase::ChipInfo { slot, .. } = inspecting.tactics.as_ref().unwrap().sides[0].phase else { panic!("R opens chip info") };
        for _ in 0..31 {
            step(&mut inspecting, 0, 0);
            renderer.observe(&inspecting);
        }
        assert_eq!(row_names(&mut renderer, &inspecting), [true; 3]);
        // Navigation reads joypad repeat, which fires on the first held
        // frame after the initial press. The old name blinks off first.
        step(&mut inspecting, keys::RIGHT, 0);
        renderer.observe(&inspecting);
        assert_eq!(row_names(&mut renderer, &inspecting), [0, 1, 2].map(|i| i != slot));
        step(&mut inspecting, keys::RIGHT, 0);
        renderer.observe(&inspecting);
        assert!(matches!(inspecting.tactics.as_ref().unwrap().sides[0].phase, TacticsPhase::ChipInfo { slot: next, .. } if next != slot));
        assert_eq!(row_names(&mut renderer, &inspecting), [true; 3]);
        renderer.set_strings(None);
        renderer.set_enhancements(Enhancements::NONE, None);
        step(&mut b, keys::B, 0);
        step(&mut b, 0, 0);

        // 3. RunMessage chatbox (L).
        step(&mut b, keys::L, 0);
        for _ in 0..35 {
            step(&mut b, 0, 0);
        }
        dump(&mut renderer, &b, "tactics_runmsg_ja");
        for i in 0..60 {
            if b.tactics.as_ref().unwrap().sides[0].phase == TacticsPhase::Target {
                break;
            }
            step(&mut b, if i % 4 == 1 { keys::A } else { 0 }, 0);
        }

        // Close Target and open Distance.
        step(&mut b, keys::B, 0);
        for _ in 0..12 {
            step(&mut b, 0, 0);
        }
        step(&mut b, keys::DOWN, 0);
        for _ in 0..6 {
            step(&mut b, 0, 0);
        }
        for i in 0..10 {
            step(&mut b, 0, if i == 1 { keys::B } else { 0 });
        }
        dump(&mut renderer, &b, "tactics_distance_ja");
        renderer.set_strings(zh.clone());
        renderer.set_enhancements(Enhancements { text: true, ..Enhancements::NONE }, Some(vfont.clone()));
        dump(&mut renderer, &b, "tactics_distance_zh");
        renderer.set_enhancements(hd, Some(vfont.clone()));
        dump(&mut renderer, &b, "tactics_distance_hd");
        renderer.set_enhancements(Enhancements { text: true, ..Enhancements::NONE }, Some(vfont.clone()));
        assert_eq!(row_names(&mut renderer, &b), [true; 3]);
        renderer.set_strings(None);
        renderer.set_enhancements(Enhancements::NONE, None);

        // Close Distance, then have side 1 open Tactics so side 0 sees OpponentPrompt.
        step(&mut b, keys::B, 0);
        for _ in 0..12 {
            step(&mut b, 0, 0);
        }
        step(&mut b, 0, keys::UP);
        for _ in 0..10 {
            step(&mut b, 0, 0);
        }
        {
            let prompt_portrait = |frame: &crate::render::Frame| -> Vec<u16> {
                (104..152).flat_map(|y| (5..45).map(move |x| frame.pixels[y * frame.size.width + x])).collect()
            };
            let mut anim = b.clone();
            anim.tactics.as_mut().unwrap().sides[0].portrait_tick.0 = 1;
            let open = prompt_portrait(&renderer.render(&anim, [None, None]));
            anim.tactics.as_mut().unwrap().sides[0].portrait_tick.0 = 42;
            let closed = prompt_portrait(&renderer.render(&anim, [None, None]));
            anim.tactics.as_mut().unwrap().sides[0].portrait_tick.0 = 49;
            let reopened = prompt_portrait(&renderer.render(&anim, [None, None]));
            assert_ne!(open, closed, "MegaMan OpponentPrompt portrait must blink in anim 1");
            assert_eq!(open, reopened, "MegaMan OpponentPrompt portrait must return to open eyes after blinking");
        }
        dump(&mut renderer, &b, "tactics_prompt_ja");
        let original = renderer.render(&b, [None, None]);
        renderer.set_enhancements(Enhancements { hud: true, ..Enhancements::NONE }, Some(vfont.clone()));
        dump(&mut renderer, &b, "tactics_prompt_ja_hud");
        // Check the composited picture: BG0 can still hold the ROM glyphs
        // even if the enhanced box paints over every one of them.
        let hud_only = renderer.render(&b, [None, None]);
        assert!(shows(&hud_only, &prompt_box));
        let mut output = vec![0; 480 * 320];
        let mut scaled = crate::vfont::TextRenderer::new(vfont.clone());
        crate::present::present(&hud_only, Some(&mut scaled), &mut output, 480, 320);
        for y in 108..152 {
            // Skip the independently drawn arrow before the first choice.
            for x in (if y < 136 { 51 } else { 71 })..231 {
                assert_eq!(output[2 * y * 480 + 2 * x], crate::compose::to_rgb(original.pixels[y * 240 + x]), "prompt text at {x},{y}");
            }
        }
        renderer.set_strings(zh);
        renderer.set_enhancements(Enhancements { text: true, ..Enhancements::NONE }, Some(vfont.clone()));
        dump(&mut renderer, &b, "tactics_prompt_zh");
        renderer.set_enhancements(hd, Some(vfont.clone()));
        dump(&mut renderer, &b, "tactics_prompt_hd");
        let mut cancel = b.clone();
        step(&mut cancel, keys::RIGHT, 0);
        step(&mut cancel, keys::RIGHT, 0);
        dump(&mut renderer, &cancel, "tactics_prompt_cancel_hd");
        let mut aqua = b.clone();
        aqua.stats[0].navi = content.defs.navi_by_key("aquaman").unwrap();
        let question = renderer.render(&aqua, [None, None]);
        assert!(question.text.iter().any(|t| t.text == "我们也要调整吧漂？"));
        dump(&mut renderer, &aqua, "zh_aquaman_opponent");
        let prompt = renderer.render(&b, [None, None]);
        let strings = tactics_strings(Some("zh-Hans"));
        let row = |word: &str| prompt.text.iter().find(|t| t.text == word).unwrap().rect.y;
        assert_eq!(row(strings.yes), row(strings.opponent_prompt[1]) + 16);
        assert_eq!(row(strings.no), row(strings.yes));
        let other = renderer.render(&cancel, [None, None]);
        for (frame, label) in [(&prompt, strings.yes), (&other, strings.no)] {
            assert!(shows(frame, &prompt_box));
            let option = frame.text.iter().find(|t| t.text == label).unwrap();
            let cursor = Rect::new(option.rect.x - 16, option.rect.y - 2, 16, 16);
            assert!(frame.text.iter().any(|t| t.rect == cursor && t.drawn.is_some()), "cursor at {label}");
        }
        renderer.set_enhancements(Enhancements { text: true, ..Enhancements::NONE }, Some(vfont.clone()));
        assert_eq!(row_names(&mut renderer, &b), [false; 3]);
    }

    #[test]
    fn field_hit_test_prefers_opaque_pixels_and_tight_bounds_for_stacked_targets() {
        use saito_assets::{FRAME_LAST, SpriteFrame, SpritePart as AssetPart, SpriteSheet};
        use saito_battle::content::{AssetNumbers, SpriteId, testing};
        use saito_battle::kinds::Vars;
        use saito_battle::object::{New, Pool, Vec3, flags};
        use saito_battle::tactics::{TacticsPhase, TacticsScreenState};
        use saito_content_api::SpriteNumber;

        let content = testing::content();
        let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::stats(100));
        testing::on(&mut setup, &content);
        let mut b = Battle::new(setup, content.clone());
        b.round.mode = mode::FIGHTING;
        b.round.intro_bits = 1;
        b.spawn_actors();
        let navi = b.player(1).unwrap();
        let boulder_kind = b.objects.get(navi).kind;
        let boulder = b
            .objects
            .spawn(New { pool: Pool::Actor, kind: boulder_kind, vars: Vars::None, state_size: 0, pos: Vec3::px(60, 24, 0), params: [0; 4] })
            .unwrap();
        let behind_menu = b
            .objects
            .spawn(New { pool: Pool::Actor, kind: boulder_kind, vars: Vars::None, state_size: 0, pos: Vec3::px(-80, 0, 0), params: [0; 4] })
            .unwrap();
        for &r in &[navi, boulder, behind_menu] {
            let o = b.objects.get_mut(r);
            o.flags = (o.flags | flags::ACTIVE) & !flags::NO_SPRITE_UPDATE;
            o.set_visible(true);
            let s = b.objects.sprite_mut(r);
            s.anim = 0;
            s.look.shadow = saito_battle::object::sprite::Shadow::WithSprite;
        }
        b.objects.sprite_mut(navi).id = Some(SpriteId(0));
        b.objects.sprite_mut(boulder).id = Some(SpriteId(1));
        b.objects.sprite_mut(behind_menu).id = Some(SpriteId(1));

        // Navi sprite (id 0): narrow 16x24 head (y = -48..-24) + wide 32x24 body (y = -24..0)
        // with one transparent tile gap between boots at tile (row 2, col 1) -> screen x = -8..0, y = -8..0.
        let mut navi_tiles = vec![1u8; (6 + 12) * Tiles::TILE];
        let gap_tile = 6 + 2 * 4 + 1;
        navi_tiles[gap_tile * Tiles::TILE..(gap_tile + 1) * Tiles::TILE].fill(0);
        let navi_sheet = SpriteSheet {
            category: 0x20,
            index: 0x01,
            tilesets: vec![Tiles { pixels: navi_tiles }],
            palette_sets: vec![vec![[0x7FFF; 16]]],
            part_lists: vec![vec![
                AssetPart { tile: 0, x: -8, y: -48, width: 16, height: 24, hflip: false, vflip: false, palette: 0 },
                AssetPart { tile: 6, x: -16, y: -24, width: 32, height: 24, hflip: false, vflip: false, palette: 0 },
            ]],
            animations: vec![vec![SpriteFrame { tileset: 0, palette_set: 0, parts: 0, duration: 1, flags: FRAME_LAST }]],
        };
        // Short boulder sprite (id 1): solid 32x24 (y = -24..0).
        let boulder_sheet = SpriteSheet {
            category: 0x20,
            index: 0x02,
            tilesets: vec![Tiles { pixels: vec![1u8; 12 * Tiles::TILE] }],
            palette_sets: vec![vec![[0x7FFF; 16]]],
            part_lists: vec![vec![
                AssetPart { tile: 0, x: -16, y: -24, width: 32, height: 24, hflip: false, vflip: false, palette: 0 },
            ]],
            animations: vec![vec![SpriteFrame { tileset: 0, palette_set: 0, parts: 0, duration: 1, flags: FRAME_LAST }]],
        };

        let mut bundle = Bundle::default();
        bundle.sprites.push(navi_sheet);
        bundle.sprites.push(boulder_sheet);
        let mut tactics_gfx = TacticsScreen::default();
        tactics_gfx.window_tiles.pixels = vec![0; 64];
        bundle.hud.tactics = Some(tactics_gfx);
        let numbers = AssetNumbers {
            sprites: vec![
                SpriteNumber { category: 0x20, index: 0x01 },
                SpriteNumber { category: 0x20, index: 0x02 },
            ],
            ..Default::default()
        };
        let graphics = crate::graphics::GameGraphics::new(Arc::new(bundle)).with_numbers(Arc::new(numbers));
        let mut renderer = Renderer::with_graphics(graphics);

        let mut menu = TacticsScreenState::open(&b, 0b0010);
        menu.sides[0].phase = TacticsPhase::Target;
        menu.sides[0].targets = vec![navi, boulder, behind_menu];
        b.tactics = Some(menu);

        // Case 1: Boulder on bottom row (y=+24 -> screen 80..104) below tall Navi (y=0 -> screen 32..80).
        b.objects.get_mut(navi).pos = Vec3::px(60, 0, 0);
        b.objects.get_mut(boulder).pos = Vec3::px(60, 24, 0);
        renderer.render(&b, [None, None]);
        // Boulder's field hitbox must match its tight 32x24 sprite, not extend 42px up onto Navi.
        let boulder_rect = renderer
            .tactics_targets()
            .iter()
            .find_map(|&(c, r)| (c == Choice::Target(boulder) && r.x >= 116).then_some(r))
            .expect("boulder field rect");
        assert_eq!(boulder_rect, Rect::new(164, 80, 32, 24));
        // Navi's boots (y=76) sit above the boulder; must select Navi, not the boulder below.
        assert_eq!(renderer.tactics_at(184, 76), Some(Choice::Target(navi)));
        // Transparent gap between Navi's boots still falls back to Navi's tight bbox.
        assert_eq!(renderer.tactics_at(176, 76), Some(Choice::Target(navi)));
        // Opaque boulder body selects the boulder.
        assert_eq!(renderer.tactics_at(180, 92), Some(Choice::Target(boulder)));
        // Target hidden behind the left Tactics menu must not leak through blank menu pixels.
        assert_eq!(renderer.tactics_at(40, 50), None);

        // Case 2: Boulder on top row (y=-24 -> screen 32..56) behind tall Navi (y=0 -> screen 32..80).
        b.objects.get_mut(boulder).pos = Vec3::px(60, -24, 0);
        renderer.render(&b, [None, None]);
        // Front-row Navi's opaque head (x=172..188, y=32..56) wins over the boulder behind it.
        assert_eq!(renderer.tactics_at(180, 44), Some(Choice::Target(navi)));
        // Boulder pixels peeking out in Navi's transparent top-left / top-right corners hit the boulder.
        assert_eq!(renderer.tactics_at(168, 44), Some(Choice::Target(boulder)));
        assert_eq!(renderer.tactics_at(192, 44), Some(Choice::Target(boulder)));

        // Case 3: Lower numerical sprite priority wins over a later/front-row higher priority,
        // matching `compose::draw_part` (`priority 1` boulder beats `priority 2` Navi at overlap).
        b.objects.sprite_mut(navi).look.priority = 2;
        b.objects.sprite_mut(boulder).look.priority = 1;
        renderer.render(&b, [None, None]);
        assert_eq!(renderer.tactics_at(180, 44), Some(Choice::Target(boulder)));
    }

    #[test]
    fn hover_target_highlight_fades_once_without_reflashing_when_cursor_arrives() {
        use saito_assets::{FRAME_LAST, SpriteFrame, SpritePart as AssetPart, SpriteSheet};
        use saito_battle::content::{AssetNumbers, SpriteId, testing};
        use saito_battle::kinds::Vars;
        use saito_battle::object::{New, Pool, Vec3, flags};
        use saito_battle::tactics::{TacticsPhase, TacticsScreenState};
        use saito_content_api::SpriteNumber;

        let content = testing::content();
        let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::stats(100));
        testing::on(&mut setup, &content);
        let mut b = Battle::new(setup, content.clone());
        b.round.mode = mode::FIGHTING;
        b.round.intro_bits = 1;
        b.spawn_actors();
        let navi = b.player(1).unwrap();
        let boulder_kind = b.objects.get(navi).kind;
        let boulder = b
            .objects
            .spawn(New { pool: Pool::Actor, kind: boulder_kind, vars: Vars::None, state_size: 0, pos: Vec3::px(60, 24, 0), params: [0; 4] })
            .unwrap();
        b.objects.get_mut(navi).pos = Vec3::px(20, 0, 0);
        for &r in &[navi, boulder] {
            let o = b.objects.get_mut(r);
            o.flags = (o.flags | flags::ACTIVE) & !flags::NO_SPRITE_UPDATE;
            o.set_visible(true);
            let s = b.objects.sprite_mut(r);
            s.id = Some(SpriteId(0));
            s.anim = 0;
            s.look.shadow = saito_battle::object::sprite::Shadow::WithSprite;
        }

        // Base color 0x0000 (black) so additive RGB555 shading directly exposes the 0..=31 flash level.
        let sheet = SpriteSheet {
            category: 0x20,
            index: 0x01,
            tilesets: vec![Tiles { pixels: vec![1u8; 4 * Tiles::TILE] }],
            palette_sets: vec![vec![[0x0000; 16]]],
            part_lists: vec![vec![
                AssetPart { tile: 0, x: -8, y: -16, width: 16, height: 16, hflip: false, vflip: false, palette: 0 },
            ]],
            animations: vec![vec![SpriteFrame { tileset: 0, palette_set: 0, parts: 0, duration: 1, flags: FRAME_LAST }]],
        };
        let mut bundle = Bundle::default();
        bundle.sprites.push(sheet);
        let mut tactics_gfx = TacticsScreen::default();
        tactics_gfx.window_tiles.pixels = vec![0; 64];
        bundle.hud.tactics = Some(tactics_gfx);
        let numbers = AssetNumbers {
            sprites: vec![SpriteNumber { category: 0x20, index: 0x01 }],
            ..Default::default()
        };
        let mut renderer = Renderer::with_graphics(crate::graphics::GameGraphics::new(Arc::new(bundle)).with_numbers(Arc::new(numbers)));

        let mut menu = TacticsScreenState::open(&b, 0b0010);
        menu.sides[0].phase = TacticsPhase::Target;
        menu.sides[0].targets = vec![navi, boulder];
        menu.sides[0].target_cursor = 0;
        menu.sides[0].elapsed_ticks = 10;
        menu.sides[0].target_shader.0 = 15 * 0x0421;
        b.tactics = Some(menu);

        let level_at = |renderer: &mut Renderer, b: &Battle, x: usize, y: usize| -> u16 {
            let frame = renderer.render(b, [None, None]);
            frame.pixels[y * frame.size.width + x] & 31
        };

        // Start hovering boulder while underlying cursor is still on navi (elapsed_ticks = 10).
        renderer.set_tactics_target_preview(Some(boulder));
        assert_eq!(level_at(&mut renderer, &b, 180, 96), 30);

        // Next tick (elapsed_ticks = 11), cursor still catching up.
        b.tactics.as_mut().unwrap().sides[0].elapsed_ticks = 11;
        b.tactics.as_mut().unwrap().sides[0].target_shader.0 = 14 * 0x0421;
        assert_eq!(level_at(&mut renderer, &b, 180, 96), 29);

        // Underlying cursor lands on boulder and `tick_tactics` resets `target_shader` to 30;
        // preview clears to `None`. Boulder must keep fading smoothly (28, then 27) with no re-flash.
        {
            let st = &mut b.tactics.as_mut().unwrap().sides[0];
            st.elapsed_ticks = 12;
            st.target_cursor = 1;
            st.target_shader.0 = 30 * 0x0421;
        }
        renderer.set_tactics_target_preview(None);
        assert_eq!(level_at(&mut renderer, &b, 180, 96), 28);

        {
            let st = &mut b.tactics.as_mut().unwrap().sides[0];
            st.elapsed_ticks = 13;
            st.target_shader.0 = 29 * 0x0421;
        }
        assert_eq!(level_at(&mut renderer, &b, 180, 96), 27);

        // Keyboard moves back to navi: boulder unshades and navi starts its fresh vanilla flash.
        {
            let st = &mut b.tactics.as_mut().unwrap().sides[0];
            st.elapsed_ticks = 14;
            st.target_cursor = 0;
            st.target_shader.0 = 30 * 0x0421;
        }
        assert_eq!(level_at(&mut renderer, &b, 180, 96), 0);
        assert_eq!(level_at(&mut renderer, &b, 140, 72), 30);
    }

    #[test]
    fn draw_control_part_expands_clip_for_subpixel_fine_offset() {
        use crate::textlayer::Enhancements;
        use crate::vfont::{TextRenderer, VectorFont};

        let drawing = saito_assets::shapes::from_svg(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 16 32\">\
             <rect x=\"0\" y=\"0\" width=\"16\" height=\"1\" data-color=\"2\"/>\
             <rect x=\"0\" y=\"1\" width=\"16\" height=\"30\" data-color=\"1\"/>\
             <rect x=\"0\" y=\"31\" width=\"16\" height=\"1\" data-color=\"2\"/>\
             </svg>",
        )
        .unwrap();
        let mut pal = [0u16; 16];
        pal[1] = 0x03E0; // bright green
        pal[2] = 0x0260; // dark green rim
        let tiles = Tiles { pixels: vec![0; 8 * Tiles::TILE] };

        let run = |fine: objects::Fine| {
            let mut text = TextSink::new(Enhancements::ALL, None);
            let mut part = sprite_part(&tiles, 0, (40, 20), (16, 32), pal, false);
            let tag = text.tag();
            draw_control_part(&mut text, tag, &mut part, &drawing, fine);
            text.into_items().pop().unwrap().1
        };

        // Zero fine keeps the exact sprite rect as clip.
        assert_eq!(run((0, 0)).clip, Rect::new(40, 20, 16, 32));
        // Negative half-pixel Y lift (as in real_op::draw_reticle) extends clip upward by 1px.
        let shifted = run((0, -32768));
        assert_eq!(shifted.clip, Rect::new(40, 19, 16, 33));
        // Positive sub-pixel offsets extend right/bottom by 1px.
        assert_eq!(run((32768, 32768)).clip, Rect::new(40, 20, 17, 33));

        // Render `shifted` at 4x scale and confirm the top dark-green rim at y = 19.5..20.5 is intact.
        let scale = 4usize;
        let (cols, rows) = (240usize, 160usize);
        let (out_w, out_h) = (cols * scale, rows * scale);
        let place = crate::present::Placement::fit(cols, rows, out_w, out_h);
        let depth = vec![u32::MAX; cols * rows];
        let mut out = vec![0u32; out_w * out_h];
        let mut tr = TextRenderer::new(std::sync::Arc::new(VectorFont::bundled()));
        tr.draw(&[shifted], &depth, &place, &mut out, out_w);
        let dark_green = crate::compose::to_rgb(pal[2]);
        // At 4x scale, y = 19.5..20.5 maps to output rows 78..82; before the fix rows 78..80 were clipped.
        for row in [78, 79, 80, 81] {
            assert_eq!(out[row * out_w + 48 * scale], dark_green, "top rim clipped at output row {row}");
        }
    }

    #[test]
    fn exe45_obstacle_tactics_names_and_target_filter() {
        use std::path::Path;
        use std::sync::Arc;
        use saito_battle::content::Element;
        use saito_battle::tactics::is_valid_target;
        use crate::textlayer::Enhancements;

        let content_dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content"));
        let (loaded, _) = saito_content::load::load_battle(content_dir, "exe45")
            .unwrap_or_else(|report| panic!("{report}"));
        let content = Arc::new(loaded);
        let ja = Arc::new(saito_content::locale::load(&content_dir.join("exe45"), "ja").unwrap().unwrap());
        let zh = Arc::new(saito_content::locale::load(&content_dir.join("exe45"), "zh-Hans").unwrap().unwrap());

        let mut setup = saito_battle::content::testing::round_setup(
            saito_battle::content::testing::LINK_BATTLE,
            saito_battle::content::testing::megaman_on(&content),
        );
        saito_battle::content::testing::on(&mut setup, &content);
        let mut b = Battle::new(setup, content.clone());
        let mut sink_zh = TextSink::new(Enhancements::NONE, None);
        sink_zh.strings = crate::strings::DisplayText::new(Some(&zh));
        let mut sink_ja = TextSink::new(Enhancements::NONE, None);
        sink_ja.strings = crate::strings::DisplayText::new(Some(&ja));

        let spawn_obstacle = |b: &mut Battle, key: &str, palette: u8, anim: u8, max_hp: u16, element: u8| {
            let r = saito_battle::behavior::spawn_kind(b, key, Default::default())
                .unwrap_or_else(|| panic!("failed to spawn exe45 obstacle kind `{key}`"));
            b.create_collision(r);
            let o = b.objects.get_mut(r);
            o.hp = max_hp;
            o.max_hp = max_hp;
            o.anim = anim;
            o.element = element;
            b.objects.sprite_mut(r).look.palette = palette;
            b.field.objects.slots[0] = Some(r);
            r
        };

        let cases: &[(&str, u8, u8, u16, u8, &str, &str)] = &[
            ("instrument", 0, 0, 50, 0, "加油歌", "オウエンカ"),
            ("instrument", 2, 0, 40, 0, "噪音", "ディスコード"),
            ("instrument", 4, 0, 40, 0, "定音鼓", "ティンパニー"),
            ("instrument", 6, 0, 40, 0, "沉默", "サイレンス"),
            ("wind/fan", 0, 0, 100, 0, "突风", "トップウ"),
            ("wind/fan", 1, 0, 100, 0, "抽风机", "スイコミ"),
            ("blkbomb/bomb", 0, 0, 100, 0, "黑色炸弹", "ブラックボム"),
            ("bighamr1/hammer", 0, 0, 100, 0, "大槌1", "ビッグハンマー1"),
            ("bighamr2/hammer", 4, 0, 100, 0, "大槌2", "ビッグハンマー2"),
            ("bighamr3/hammer", 8, 0, 100, 0, "大槌3", "ビッグハンマー3"),
            ("godhammr/hammer", 10, 0, 100, 0, "神之锤", "ゴッドハンマー"),
            ("timebomb/countdown", 0, 1, 50, 0, "定时炸弹", "カウントボム"),
            ("timebomb/countdown", 0, 3, 300, 0, "GIGA定时炸弹", "ギガカウントボム"),
            ("anubis/statue", 0, 0, 100, 0, "毒气阿努比斯", "ポイズンアヌビス"),
            ("anubis/statue", 0, 1, 300, 0, "毒气法老王", "ポイズンファラオ"),
            ("rock", 0, 1, 200, Element::Null as u8, "石头方块", "ストーンキューブ"),
            ("rock", 0, 0, 100, Element::Aqua as u8, "冰块", "アイスキューブ"),
            ("signlred/signal", 0, 0, 100, 0, "红色信号", "シグナルレッド"),
            ("boybomb/bomb", 0, 0, 100, 0, "炸弹小子", "ボーイズボム"),
            ("vdoll/doll", 0, 0, 100, 0, "稻草人", "ワラニンギョウ"),
            ("guardian/statue", 0, 0, 100, 0, "地藏像", "オジゾウサン"),
            ("gear", 0, 0, 100, 0, "钢铁齿轮", "メタルギア"),
        ];

        for &(key, pal, anim, hp, elem, want_zh, want_ja) in cases {
            let r = spawn_obstacle(&mut b, key, pal, anim, hp, elem);
            assert!(is_valid_target(&b, 0, r), "{key} (pal={pal}, anim={anim}) should be targetable");
            assert_eq!(target_display_name(&b, r, &sink_zh), want_zh, "zh name for {key} (pal={pal}, anim={anim})");
            assert_eq!(target_display_name(&b, r, &sink_ja), want_ja, "ja name for {key} (pal={pal}, anim={anim})");
        }

        // Stage boulders keep slot-based 1/2 numbering.
        let b1 = spawn_obstacle(&mut b, "boulder", 0, 0, 500, 0);
        let b2 = spawn_obstacle(&mut b, "boulder", 0, 0, 500, 0);
        b.field.objects.slots[6] = Some(b1);
        b.field.objects.slots[7] = Some(b2);
        assert_eq!(target_display_name(&b, b1, &sink_zh), "巨岩1");
        assert_eq!(target_display_name(&b, b2, &sink_zh), "巨岩2");
        assert_eq!(target_display_name(&b, b1, &sink_ja), "イワ1");
        assert_eq!(target_display_name(&b, b2, &sink_ja), "イワ2");

        // Hidden mines and flying propeller bombs are not in BR4J 0x080218F8 and must not appear as targets.
        for excluded in ["mine/land-mine", "propbom/bomb"] {
            let r = spawn_obstacle(&mut b, excluded, 0, 0, 100, 0);
            assert!(!is_valid_target(&b, 0, r), "{excluded} must not be targetable in Tactics");
        }
    }
}
