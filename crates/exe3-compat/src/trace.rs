//! EXE3 mGBA differential trace recordings: JSONL lines (`setup`, `exchange`,
//! per-frame snapshots) read from EXE3's RAM (`docs/design/exe3-map.md`),
//! decoding into engine terms ([`codec`](crate::codec)), [`RoundSetup`]
//! construction ([`setup_of`]), and frame-by-frame replay comparison
//! ([`run_round`], [`compare_frame`]).

use crate::codec::{self, HAND_BLOCK, HandBlock, NAVI_STATS, NaviStats, Panel};
use crate::{Compat, Style, Version, pool_of_type, pool_slots, type_of_pool};
use saito_battle::console::ConsoleSetup;
use saito_battle::content::ChipCode;
use saito_battle::custom::{BattleFolder, FolderChip, PlayerSetup};
use saito_battle::rules::Fact;
use saito_battle::{Battle, Content, NaviStats as EngineNaviStats, PlayerTick, RoundSetup, TickEvents};
use saito_content_api::{Pool, Registry, StageHandle, Value};
use serde::Deserialize;
use std::fmt;
use std::io::BufRead;
use std::sync::Arc;

/// A battle folder in EXE3's RAM: 30 chips × 4 bytes (`id: u16`, `code: u8`,
/// padding `u8`), `0x78` bytes total.
pub const FOLDER: usize = 0x78;
/// BattleState snapshot size in bytes.
pub const BATTLE_STATE: usize = 0xF0;
/// EXE3's 5×5 NaviCust grid size in bytes (`save 0x1D90`).
pub const NAVICUST_GRID: usize = crate::save::NAVICUST_SIZE * crate::save::NAVICUST_SIZE;

/// Link battle effects bitmask added to a stage's effects (same as EXE4–6).
const LINK_BATTLE_EFFECTS: u32 = 0x600;
/// Set-battle bit within `LINK_BATTLE_EFFECTS`.
const SET: u32 = saito_battle::setup::effects::SET;
/// Emulated link cable delay in frames.
const LINK_DELAY: u8 = 4;
/// Maximum RNG1 draws checked per frame for drift detection.
const RNG1_PICKS_A_FRAME: u32 = 8;

/// Static inputs of an EXE3 round from a trace's `setup` line.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    pub frame: u32,
    /// Must be `"exe3"`.
    pub game: String,
    /// Both sides' `0x40`-byte NaviStats blocks (`0x02037920 + 0x40 * side`), hex.
    pub navi_stats: [String; 2],
    /// Both sides' `0x78`-byte folders (30 × 4 bytes), hex.
    pub folders: [String; 2],
    /// Both sides' equipped Style bytes `(style_type << 3) | element` (`save 0x1881`).
    pub styles: [u8; 2],
    /// Both sides' Regular chip slot indices (`0..=29`, or `0xFF` none).
    pub regular: [u8; 2],
    /// Recording console's RNG1 (visual/folder) and shared RNG2 (battle).
    pub rng1: u32,
    pub rng2: u32,
    /// Optional per-side RNG1 seeds when captured on both consoles.
    #[serde(default)]
    pub rng1s: Option<[u32; 2]>,
    /// BattleState snapshot (`0xF0` bytes), hex.
    pub battle_state: String,
    /// Both sides' game versions (`"white"` or `"blue"` / `"black"`).
    pub game_versions: [String; 2],
    /// Both sides' regions (`"us"` or `"jp"`).
    pub game_regions: [String; 2],
    /// Stage background id (`0..=29`; NetBattle stages use `[0, 4, 5, 6, 23, 16, 2, 10]`).
    pub background: u8,
    /// Both sides' NaviCust placements as held in RAM/save.
    pub navicusts: [NaviCustSetup; 2],
    /// Recording console's frame counter on the setup frame.
    pub frame_counter: u16,
    /// Both consoles' joypad repeat phases on the setup frame.
    pub joypad_phases: [u8; 2],
    /// Optional explicit base max HP per side (overrides `navi_stats[s].base_hp_units * 5`).
    #[serde(default)]
    pub base_hp: Option<[u16; 2]>,
}

/// A console's NaviCust as EXE3 stores it (`0x1300` list + `0x1D90` 5×5 grid).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NaviCustSetup {
    /// 25 parts × 8 bytes (`0xC8` bytes), hex.
    pub parts: String,
    /// 5×5 grid (`0x19` = 25 bytes), hex.
    pub grid: String,
}

/// A battle object captured from EXE3's pools (8 actors / 32 attacks / 32 effects).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Object {
    #[serde(rename = "type")]
    pub kind: u8,
    pub index: u8,
    pub flags: u8,
    pub params: u32,
    pub state: [u8; 4],
    pub panel: [u8; 2],
    pub alliance: u8,
    #[serde(alias = "flip")]
    pub element: u8,
    pub hp: u16,
    pub max_hp: u16,
    pub pos: [i32; 3],
    pub timer: u16,
    pub anim: u8,
    pub status: u32,
    pub f1: u32,
    #[serde(default)]
    pub sprite: [u32; 3],
}

/// One battle frame captured from EXE3's RAM.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub frame: u32,
    pub state: [u8; 4],
    #[serde(default)]
    pub link: u8,
    pub rng1: u32,
    pub rng2: u32,
    #[serde(default)]
    pub bs: String,
    #[serde(default)]
    pub fight: String,
    pub gauge: u16,
    pub gauge_rate: u16,
    pub paused: u8,
    #[serde(default)]
    pub hud_tasks: u32,
    #[serde(default)]
    pub banner: String,
    /// Both sides' `0x40`-byte NaviStats blocks this frame, hex.
    pub navi_stats: [String; 2],
    /// Per-side joypad inputs `[held, pressed, repeated]`.
    pub input: [[u16; 3]; 2],
    /// Live objects across EXE3's Actor/Attack/Effect pools.
    pub objects: Vec<Object>,
    /// The 18 field panels (6×3 row-major) as `[panel_type, alliance]`.
    pub panels: Vec<[u8; 2]>,
    /// Both sides' `0x24`-byte chip hand blocks (`0x02034060 + 0x24 * side`), hex.
    pub chip_blocks: [String; 2],
}

/// An exchange line: both sides' `0x40`-byte NaviStats after a link sync.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exchange {
    pub frame: u32,
    pub navi_stats: [String; 2],
}

/// A parsed line of an EXE3 JSONL trace.
#[derive(Clone, Debug)]
pub enum Line {
    Setup(Box<Setup>),
    Exchange(Exchange),
    Frame(Box<Frame>),
}

#[derive(Deserialize)]
struct SetupLine {
    setup: Setup,
}

#[derive(Deserialize)]
struct ExchangeLine {
    exchange: Exchange,
}

/// Parse one JSONL line of an EXE3 trace.
pub fn parse_line(l: &str) -> Result<Line, String> {
    let l = l.trim();
    if l.starts_with("{\"setup\"") {
        Ok(Line::Setup(Box::new(
            serde_json::from_str::<SetupLine>(l).map_err(|e| format!("setup: {e}"))?.setup,
        )))
    } else if l.starts_with("{\"exchange\"") {
        Ok(Line::Exchange(
            serde_json::from_str::<ExchangeLine>(l).map_err(|e| format!("exchange: {e}"))?.exchange,
        ))
    } else {
        Ok(Line::Frame(Box::new(serde_json::from_str(l).map_err(|e| format!("frame: {e}"))?)))
    }
}

/// Read all lines of an EXE3 JSONL trace file from disk.
pub fn read(path: impl AsRef<std::path::Path>) -> Result<Vec<Line>, String> {
    let path = path.as_ref();
    let f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    std::io::BufReader::new(f)
        .lines()
        .enumerate()
        .filter_map(|(n, l)| match l {
            Ok(s) if s.trim().is_empty() => None,
            Ok(s) => Some(parse_line(&s).map_err(|e| format!("{}:{}: {e}", path.display(), n + 1))),
            Err(e) => Some(Err(format!("{}: {e}", path.display()))),
        })
        .collect()
}

/// Parse all non-empty lines of an EXE3 JSONL trace from an in-memory string.
pub fn read_str(text: &str) -> Result<Vec<Line>, String> {
    text.lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(n, l)| parse_line(l).map_err(|e| format!("line {}: {e}", n + 1)))
        .collect()
}

/// Decode a hex string into bytes.
pub fn unhex(s: &str) -> Result<Vec<u8>, String> {
    if !s.len().is_multiple_of(2) {
        return Err(format!("odd hex string of {} digits", s.len()));
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|e| format!("hex {s:.16}: {e}")))
        .collect()
}

fn navi_stats_hex(s: &str) -> Result<NaviStats, String> {
    let b: [u8; NAVI_STATS] = unhex(s)?
        .try_into()
        .map_err(|b: Vec<u8>| format!("a NaviStats block of {:#x} bytes, not {NAVI_STATS:#x}", b.len()))?;
    Ok(codec::navi_stats(&b))
}

/// Decode a `0x78`-byte EXE3 folder (30 × 4 bytes: `id: u16`, `code: u8`, pad).
fn folder_entries(b: &[u8]) -> Result<[Option<(u16, u8)>; 30], String> {
    if b.len() != FOLDER {
        return Err(format!("an EXE3 folder of {:#x} bytes, not {FOLDER:#x}", b.len()));
    }
    Ok(std::array::from_fn(|i| {
        let at = 4 * i;
        let id = u16::from_le_bytes([b[at], b[at + 1]]);
        let code = b[at + 2];
        (id != 0 && code <= 26).then_some((id, code))
    }))
}

/// A decoded EXE3 trace [`Setup`].
#[derive(Clone, Debug)]
pub struct DecodedSetup {
    pub navi_stats: [NaviStats; 2],
    pub styles: [Style; 2],
    pub versions: [Version; 2],
    pub japanese: [bool; 2],
    pub battle_state: Vec<u8>,
    pub folders: [[Option<(u16, u8)>; 30]; 2],
}

impl DecodedSetup {
    /// The recording console's side (`BattleState +0x0D & 1`).
    pub fn local(&self) -> usize {
        self.battle_state.get(0x0D).copied().unwrap_or(0) as usize & 1
    }
}

/// Validate and decode an EXE3 trace [`Setup`].
pub fn decode_setup(s: &Setup) -> Result<DecodedSetup, String> {
    if s.game != crate::ROOT {
        return Err(format!("expected an {} recording, got {:?}", crate::ROOT, s.game));
    }
    let version = |v: &str| Version::named(v).ok_or_else(|| format!("unknown EXE3 version {v:?}"));
    let region = |r: &str| match r {
        "us" => Ok(false),
        "jp" => Ok(true),
        r => Err(format!("unknown region {r:?}")),
    };
    let style = |side: usize, byte: u8| {
        Style::unpack(byte).ok_or_else(|| format!("side {side}: invalid EXE3 style byte {byte:#04x}"))
    };
    let battle_state = unhex(&s.battle_state)?;
    if battle_state.len() != BATTLE_STATE {
        return Err(format!("a BattleState of {:#x} bytes, not {BATTLE_STATE:#x}", battle_state.len()));
    }
    let folders = [
        folder_entries(&unhex(&s.folders[0])?)?,
        folder_entries(&unhex(&s.folders[1])?)?,
    ];
    for (side, c) in s.navicusts.iter().enumerate() {
        let (parts, grid) = (unhex(&c.parts)?, unhex(&c.grid)?);
        if parts.len() != crate::save::NAVICUST_PARTS * 8 || grid.len() != NAVICUST_GRID {
            return Err(format!(
                "side {side}: NaviCust has {:#x} part bytes and {:#x} grid bytes (expected {:#x} and {:#x})",
                parts.len(),
                grid.len(),
                crate::save::NAVICUST_PARTS * 8,
                NAVICUST_GRID,
            ));
        }
    }
    Ok(DecodedSetup {
        navi_stats: [navi_stats_hex(&s.navi_stats[0])?, navi_stats_hex(&s.navi_stats[1])?],
        styles: [style(0, s.styles[0])?, style(1, s.styles[1])?],
        versions: [version(&s.game_versions[0])?, version(&s.game_versions[1])?],
        japanese: [region(&s.game_regions[0])?, region(&s.game_regions[1])?],
        battle_state,
        folders,
    })
}

/// A decoded battle object from a trace frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedObject {
    pub pool: Pool,
    pub kind: u8,
    pub element: u8,
    pub object: Object,
}

/// A decoded battle frame from an EXE3 trace.
#[derive(Clone, Debug)]
pub struct DecodedFrame {
    pub frame: u32,
    pub panels: Vec<Panel>,
    pub objects: Vec<DecodedObject>,
    pub hands: [HandBlock; 2],
    pub navi_stats: [NaviStats; 2],
}

/// Validate and decode a trace [`Frame`].
pub fn decode_frame(compat: &Compat, f: &Frame) -> Result<DecodedFrame, String> {
    if f.panels.len() != 18 {
        return Err(format!("frame {}: {} panels (expected 18)", f.frame, f.panels.len()));
    }
    let panels = f
        .panels
        .iter()
        .map(|&[t, a]| codec::panel(t, a))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("frame {}: {e}", f.frame))?;
    let mut counts = [0usize; 3];
    let mut objects = Vec::with_capacity(f.objects.len());
    for o in &f.objects {
        let pool = pool_of_type(o.kind).ok_or_else(|| format!("frame {}: invalid EXE3 object type {}", f.frame, o.kind))?;
        let slot = &mut counts[match pool {
            Pool::Actor => 0,
            Pool::Attack => 1,
            Pool::Effect => 2,
        }];
        *slot += 1;
        if *slot > pool_slots(pool) {
            return Err(format!("frame {}: more {pool:?} objects than EXE3's {} slots", f.frame, pool_slots(pool)));
        }
        objects.push(DecodedObject { pool, kind: o.index, element: o.element, object: o.clone() });
    }
    let hand = |s: &str| codec::hand_block(compat, &unhex(s)?);
    Ok(DecodedFrame {
        frame: f.frame,
        panels,
        objects,
        hands: [hand(&f.chip_blocks[0])?, hand(&f.chip_blocks[1])?],
        navi_stats: [navi_stats_hex(&f.navi_stats[0])?, navi_stats_hex(&f.navi_stats[1])?],
    })
}

/// Decode an [`Exchange`] line.
pub fn decode_exchange(e: &Exchange) -> Result<[NaviStats; 2], String> {
    Ok([navi_stats_hex(&e.navi_stats[0])?, navi_stats_hex(&e.navi_stats[1])?])
}

// ---- Rounds & Setup Construction --------------------------------------------

/// One round of an EXE3 trace recording: its setup, exchanges, and frames.
#[derive(Clone, Debug)]
pub struct Round {
    pub setup: Setup,
    pub exchanges: Vec<Exchange>,
    pub frames: Vec<Frame>,
}

/// Group parsed trace lines into rounds (each `Setup` begins a new round).
pub fn rounds_from_lines(lines: Vec<Line>) -> Vec<Round> {
    let mut out: Vec<Round> = Vec::new();
    let mut pending = Vec::new();
    for line in lines {
        match line {
            Line::Setup(s) => out.push(Round {
                setup: *s,
                exchanges: std::mem::take(&mut pending),
                frames: Vec::new(),
            }),
            Line::Exchange(e) => match out.last_mut() {
                Some(r) => r.exchanges.push(e),
                None => pending.push(e),
            },
            Line::Frame(f) => {
                if let Some(r) = out.last_mut() {
                    r.frames.push(*f);
                }
            }
        }
    }
    out
}

/// Read an EXE3 JSONL trace file and group its lines into rounds.
pub fn rounds(path: impl AsRef<std::path::Path>) -> Result<Vec<Round>, String> {
    Ok(rounds_from_lines(read(path)?))
}

impl Round {
    /// Frames the engine simulates (top state `4` running or `8` end, from
    /// `setup.frame` onward).
    pub fn battle_frames(&self) -> impl Iterator<Item = &Frame> {
        self.frames
            .iter()
            .filter(|f| f.frame >= self.setup.frame)
            .take_while(|f| f.state[0] == 4 || f.state[0] == 8)
    }

    /// Emulated cable link delay in frames.
    pub fn link_delay(&self) -> u8 {
        LINK_DELAY
    }

    /// Inputs and link events for frame index `i` in `frames`.
    pub fn tick_inputs(&self, i: usize, frames: &[&Frame]) -> ([PlayerTick; 2], TickEvents) {
        let f = frames[i];
        let input = std::array::from_fn(|p| PlayerTick::buttons(f.input[p][0] & 0x3FF));
        let mut events = TickEvents::default();
        if i > 0 && f.state[0] == 8 && f.state[1] == 4 && frames[i - 1].state[1] == 0 {
            events.link_closed = true;
        }
        (input, events)
    }

    /// Build a [`RoundSetup`] for this round against `content` and `compat`.
    pub fn round_setup(&self, content: &Content, compat: &Compat) -> Result<RoundSetup, String> {
        setup_of(&self.setup, content, compat)
    }

    /// Construct a fresh [`Battle`] ready to tick this round.
    pub fn start(&self, content: Arc<Content>, compat: &Compat) -> Result<Battle, String> {
        let setup = setup_of(&self.setup, &content, compat)?;
        Ok(Battle::new(setup, content))
    }
}

fn triple_battle(battle_type: u8) -> bool {
    matches!(battle_type, 0x48..=0x4A)
}

fn resolve_stage(content: &Content, compat: &Compat, background: u8) -> Result<StageHandle, String> {
    if let Some((_, entry)) = compat.stage_by_background(background) {
        let candidates = match entry.name.as_str() {
            "sci-lab-net" => [entry.name.as_str(), "scilab-net"],
            "lan-hp" => [entry.name.as_str(), "lans-hp"],
            other => [other, other],
        };
        for key in candidates {
            if let Some(h) = content.defs.stage_by_key(key) {
                return Ok(h);
            }
        }
    }
    content
        .defs
        .stage_by_key("acdc-net")
        .ok_or_else(|| format!("EXE3 content has no stage for background {background:#04x}"))
}

fn battle_folder(
    content: &Content,
    compat: &Compat,
    entries: &[Option<(u16, u8)>; 30],
    regular: u8,
) -> Result<BattleFolder, String> {
    let mut chips = [None; saito_battle::custom::folder::FOLDER_SIZE];
    for (slot, entry) in chips.iter_mut().zip(entries) {
        let Some((id, code)) = *entry else { continue };
        let key = compat.chip_key(id).ok_or_else(|| format!("chip {id:#05x} has no key in EXE3 compat"))?;
        let handle = content
            .defs
            .chip_by_key(key)
            .ok_or_else(|| format!("EXE3 content has no chip {key} ({id:#05x})"))?;
        *slot = Some(FolderChip::new(handle, ChipCode(code)));
    }
    // EXE3 stores folders unrotated; BattleFolder expects the Regular chip at slot 0.
    let regular_pending = if (regular as usize) < chips.len() && chips[regular as usize].is_some() {
        let reg = chips[regular as usize];
        chips.copy_within(0..regular as usize, 1);
        chips[0] = reg;
        true
    } else {
        false
    };
    Ok(BattleFolder { chips, regular_pending })
}

fn reset_stats(content: &Content, base_hp: u16) -> Result<EngineNaviStats, String> {
    let navi = content
        .defs
        .navi_by_key("megaman")
        .ok_or_else(|| "EXE3 content has no megaman navi".to_string())?;
    let mut stats = EngineNaviStats::fresh(navi, content).ok_or_else(|| "megaman has no fresh stats".to_string())?;
    stats.max_base_hp = base_hp;
    stats.hp = base_hp;
    stats.max_hp = base_hp;
    Ok(stats)
}

/// Build a [`RoundSetup`] for [`saito_battle::Battle`] from an EXE3 trace [`Setup`].
pub fn setup_of(setup: &Setup, content: &Content, compat: &Compat) -> Result<RoundSetup, String> {
    if content.game() != crate::ROOT {
        return Err(format!("expected {} content, got {}", crate::ROOT, content.game()));
    }
    if content.defs.rules().is_none() {
        return Err("the content has no rules (EXE3's)".into());
    }
    let d = decode_setup(setup)?;
    let bs = &d.battle_state;

    let bg_name = compat
        .assets
        .backgrounds
        .iter()
        .find(|&(_, n)| n.all().contains(&setup.background))
        .map(|(name, _)| name.as_str())
        .ok_or_else(|| format!("EXE3 compat has no background {:#04x}", setup.background))?;
    let background = content
        .background_handle(crate::ROOT, bg_name)
        .ok_or_else(|| format!("EXE3 content has no background {bg_name:?} ({:#04x})", setup.background))?;
    let stage = resolve_stage(content, compat, setup.background)?;
    let effects = content.stage(stage).effects | LINK_BATTLE_EFFECTS & !if triple_battle(bs[0x0F]) { 0 } else { SET };
    let settings = saito_battle::BattleSettings { stage, background, effects };

    let local = d.local();
    let base_hp_of = |side: usize| -> u16 {
        if let Some(explicit) = setup.base_hp {
            return explicit[side];
        }
        let units = d.navi_stats[side].base_hp_units;
        if units > 0 { units.saturating_mul(5) } else { 1000 }
    };

    let stats0 = reset_stats(content, base_hp_of(0))?;
    let stats1 = reset_stats(content, base_hp_of(1))?;

    let players = [0usize, 1].map(|side| -> Result<PlayerSetup, String> {
        let folder = battle_folder(content, compat, &d.folders[side], setup.regular[side])?;
        let frames = (setup.frame_counter as u32).wrapping_sub(1) & 0xFFFF;
        let rng = if side == local {
            setup.rng1
        } else {
            setup.rng1s.map_or(0, |r| r[side])
        };
        let mut player = PlayerSetup {
            folder,
            joypad_phase: setup.joypad_phases[side],
            console: ConsoleSetup { rng, tag_pair: None, frames },
            rules: None,
        };
        let navi = content.defs.navi_by_key("megaman").expect("checked in reset_stats");
        player.set_fact(content, "navi", &[Fact::Value(Value::Def(Registry::Navi, navi.0))])?;
        player.set_fact(content, "hp", &[Fact::Value(Value::Int(base_hp_of(side) as i64))])?;
        player.set_fact(content, "style_type", &[Fact::Name(d.styles[side].kind.name())])?;
        player.set_fact(content, "style_element", &[Fact::Name(d.styles[side].element.name())])?;

        let list = unhex(&setup.navicusts[side].parts)?;
        let programs = crate::setup::navicust(content, compat, &crate::save::parts(&list))?;
        player.set_fact(content, "navicust_programs", &programs)?;
        Ok(player)
    });
    let [p0, p1] = players;

    Ok(RoundSetup {
        content: content.hash(),
        settings,
        navi_stats: [stats0, stats1],
        rng: setup.rng2,
        local_side: local as u8,
        score: saito_battle::SetScore {
            wins: bs[0x18],
            losses: bs[0x19],
            round: bs[0x1A],
            max_combo: bs[0x1B],
        },
        later_stages: vec![saito_battle::Stage { stage, background }; 2],
        low_hp_music_latched: false,
        host_keys: saito_battle::setup::HostKeys::NONE,
        custom_screen_limit: None,
        cs_prob_fix: 0,
        players: [p0?, p1?],
    })
}

// ---- Frame-by-Frame Differential Comparison ---------------------------------

/// One field-level discrepancy between the engine and a recorded EXE3 frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diff {
    pub frame: u32,
    pub field: String,
    pub ours: String,
    pub theirs: String,
}

impl fmt::Display for Diff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "frame {} {}: ours {} theirs {}", self.frame, self.field, self.ours, self.theirs)
    }
}

/// Why a round replay stopped before matching all frames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    Setup(String),
    Panic { frame: u32, message: String },
    Differs { frame: u32, diffs: Vec<Diff> },
}

/// Outcome of replaying a recorded EXE3 round via [`run_round`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// Total battle frames in the round.
    pub frames: usize,
    /// Number of consecutive frames that matched with zero diffs.
    pub matched: usize,
    /// Diffs recorded at the stopping frame (empty if all frames matched).
    pub diffs: Vec<Diff>,
    /// Stopping reason, or `None` if every frame matched cleanly.
    pub stopped: Option<Stop>,
}

impl Report {
    /// Whether every frame of the round matched with no diffs or errors.
    pub fn is_ok(&self) -> bool {
        self.stopped.is_none() && self.diffs.is_empty()
    }
}

fn compiled_engine_stats(b: &Battle, s: &EngineNaviStats) -> String {
    let buster_mult = match s.game_stat(&b.content, "buster_mult") {
        Some(saito_content_api::FieldValue::U8(n)) => n,
        _ => 1,
    };
    format!(
        "sa={} fs={} as={} us={} atk={} rpd={} chg={} cust={} mega={} giga={} bmult={} fb={}",
        s.super_armor as u8,
        s.float_shoes as u8,
        s.air_shoes as u8,
        s.undershirt as u8,
        s.attack,
        s.rapid,
        s.charge,
        s.custom_level,
        s.mega_level,
        s.giga_level,
        buster_mult,
        s.first_barrier.is_some() as u8,
    )
}

fn compiled_trace_stats(s: &NaviStats) -> String {
    format!(
        "sa={} fs={} as={} us={} atk={} rpd={} chg={} cust={} mega={} giga={} bmult={} fb={}",
        s.super_armor as u8,
        s.float_shoes as u8,
        s.air_shoes as u8,
        s.undershirt as u8,
        s.attack,
        s.rapid,
        s.charge,
        s.custom_level,
        s.mega_level,
        s.giga_level,
        s.buster_mult,
        s.first_barrier as u8,
    )
}

fn engine_hand_block(b: &Battle, compat: &Compat, h: &saito_battle::hand::ChipHand) -> HandBlock {
    let chip = |c: saito_content_api::ChipHandle| {
        let key = saito_match::ids::local(&b.content.defs.chip(c).key).to_string();
        codec::Chip {
            id: compat.chip_entry(&key).map_or(0xFFFF, |e| e.id),
            key: Some(key),
        }
    };
    HandBlock {
        ids: h.ids.map(|c| c.map(chip)),
        damage: h.damage,
        bonus: h.attack_bonus,
    }
}

fn format_hand_ids(h: &HandBlock) -> String {
    h.ids
        .iter()
        .map(|c| match c {
            Some(c) => match &c.key {
                Some(k) => format!("{k}({:#05x})", c.id),
                None => format!("{:#05x}", c.id),
            },
            None => "-".to_string(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Compare [`Battle`] state against a recorded EXE3 [`Frame`], returning all
/// field-level [`Diff`]s.
pub fn compare_frame(b: &Battle, f: &Frame, compat: &Compat) -> Vec<Diff> {
    let mut diffs = Vec::new();
    let mut check = |field: &str, ours: String, theirs: String| {
        if ours != theirs {
            diffs.push(Diff { frame: f.frame, field: field.to_string(), ours, theirs });
        }
    };

    let r = &b.round;
    check("state", format!("{:?}", [r.top, r.mode, r.sub, r.init]), format!("{:?}", f.state));
    check("rng2", format!("{:#010x}", b.rng.state), format!("{:#010x}", f.rng2));
    check("paused", (b.paused as u8).to_string(), f.paused.to_string());
    check("gauge", format!("{:#x}", b.gauge_for(r.local_side)), format!("{:#x}", f.gauge));
    check("gauge_rate", format!("{:#x}", b.gauge.rate), format!("{:#x}", f.gauge_rate));

    // Optional BattleState bytes when present in the frame.
    if !f.bs.is_empty() {
        if let Ok(bs) = unhex(&f.bs) {
            if bs.len() >= BATTLE_STATE {
                check("actors", format!("{:?}", r.actor_count), format!("{:?}", [bs[0x04], bs[0x05]]));
                check("turn", r.turn.to_string(), bs[0x08].to_string());
                check("time_up", r.time_up.to_string(), bs[0x0B].to_string());
                check("winner", r.winner.to_string(), bs[0x10].to_string());
                check("alive", format!("{:?}", r.alive), format!("{:?}", [bs[0x12], bs[0x13]]));
                check("score", format!("{:?}", [r.wins, r.losses]), format!("{:?}", [bs[0x18], bs[0x19]]));
                check("round", r.round.to_string(), bs[0x1A].to_string());
                check("delay", r.delay.to_string(), i16::from_le_bytes([bs[0x28], bs[0x29]]).to_string());
                check(
                    "battle_time",
                    r.battle_time.to_string(),
                    u32::from_le_bytes([bs[0x40], bs[0x41], bs[0x42], bs[0x43]]).to_string(),
                );
                check("intro_bits", format!("{:#x}", r.intro_bits & 0x0F), format!("{:#x}", bs[0x64]));
            }
        }
    }

    // 18 panels (6x3 row-major).
    let our_panels: Vec<String> = (1..=3)
        .flat_map(|y| (1..=6).map(move |x| (x, y)))
        .map(|(x, y)| {
            let p = b.field.panel(x, y).expect("a field panel");
            format!("[{}, {}]", p.kind.0, p.alliance)
        })
        .collect();
    let their_panels: Vec<String> = f.panels.iter().map(|[t, a]| format!("[{t}, {a}]")).collect();
    check("panels", our_panels.join(", "), their_panels.join(", "));

    // Both sides' 0x24-byte chip hand blocks.
    for (side, hex) in f.chip_blocks.iter().enumerate() {
        match unhex(hex).and_then(|raw| codec::hand_block(compat, &raw)) {
            Ok(theirs) => {
                let ours = engine_hand_block(b, compat, &b.hands[side]);
                check(&format!("hand[{side}].ids"), format_hand_ids(&ours), format_hand_ids(&theirs));
                check(&format!("hand[{side}].damage"), format!("{:?}", ours.damage), format!("{:?}", theirs.damage));
                check(&format!("hand[{side}].bonus"), format!("{:?}", ours.bonus), format!("{:?}", theirs.bonus));
            }
            Err(e) => check(&format!("hand[{side}]"), format!("{HAND_BLOCK:#x} bytes"), e),
        }
    }

    // Both sides' 0x40-byte NaviStats blocks (if non-empty).
    for (side, hex) in f.navi_stats.iter().enumerate() {
        if hex.is_empty() {
            continue;
        }
        match navi_stats_hex(hex) {
            Ok(theirs) => {
                check(
                    &format!("navi_stats[{side}]"),
                    compiled_engine_stats(b, &b.stats[side]),
                    compiled_trace_stats(&theirs),
                );
            }
            Err(e) => check(&format!("navi_stats[{side}]"), format!("{NAVI_STATS:#x} bytes"), e),
        }
    }

    // Objects across EXE3's Actor / Attack / Effect pools.
    type ObjFields = Vec<(&'static str, String)>;
    let ours: Vec<ObjFields> = b
        .objects
        .in_order()
        .map(|o| {
            let x = b.objects.get(o);
            let key = &b.content.defs.kind(x.kind).key;
            let kind = match compat.kinds.get(key) {
                Some(k) => format!("type {} #{:#04x}", type_of_pool(o.pool), k.index),
                None => format!("type {} {key}", type_of_pool(o.pool)),
            };
            let action = compat.navi_action(b, o);
            let status = x.collision.map(|c| b.collision.get(c).acc.hit_flags).unwrap_or(0);
            let f1 = x.collision.map(|c| b.collision.get(c).f1).unwrap_or(0);
            vec![
                ("kind", kind),
                ("flags", format!("{:#04x}", x.flags)),
                ("state", format!("{:#04x}", x.state)),
                ("action", format!("{action:#04x}")),
                ("phase", format!("{:#04x}", x.phase)),
                ("phase_init", format!("{:#04x}", x.phase_init)),
                ("panel", format!("{:?}", [x.panel.x, x.panel.y])),
                ("alliance", x.alliance.to_string()),
                ("element", format!("{:#04x}", x.element)),
                ("hp", format!("{}/{}", x.hp, x.max_hp)),
                ("pos", format!("{},{},{}", x.pos.x, x.pos.y, x.pos.z)),
                ("timer", x.timer.to_string()),
                ("anim", x.anim.to_string()),
                ("status", format!("{status:#x}")),
                ("f1", format!("{f1:#x}")),
            ]
        })
        .collect();
    let theirs: Vec<ObjFields> = f
        .objects
        .iter()
        .map(|o| {
            vec![
                ("kind", format!("type {} #{:#04x}", o.kind, o.index)),
                ("flags", format!("{:#04x}", o.flags)),
                ("state", format!("{:#04x}", o.state[0])),
                ("action", format!("{:#04x}", o.state[1])),
                ("phase", format!("{:#04x}", o.state[2])),
                ("phase_init", format!("{:#04x}", o.state[3])),
                ("panel", format!("{:?}", o.panel)),
                ("alliance", o.alliance.to_string()),
                ("element", format!("{:#04x}", o.element)),
                ("hp", format!("{}/{}", o.hp, o.max_hp)),
                ("pos", format!("{},{},{}", o.pos[0], o.pos[1], o.pos[2])),
                ("timer", o.timer.to_string()),
                ("anim", o.anim.to_string()),
                ("status", format!("{:#x}", o.status)),
                ("f1", format!("{:#x}", o.f1)),
            ]
        })
        .collect();

    let kinds_of = |list: &[ObjFields]| list.iter().map(|o| o[0].1.clone()).collect::<Vec<_>>();
    if kinds_of(&ours) != kinds_of(&theirs) {
        check("objects", format!("{:?}", kinds_of(&ours)), format!("{:?}", kinds_of(&theirs)));
    } else {
        for (i, (a, t)) in ours.iter().zip(&theirs).enumerate() {
            for ((name, x), (_, y)) in a.iter().zip(t).skip(1) {
                if x != y {
                    check(&format!("object[{i}].{name}"), x.clone(), y.clone());
                }
            }
        }
    }

    diffs
}

/// Replay a recorded EXE3 [`Round`] against `content` and `compat`, comparing
/// each frame and returning a structured [`Report`].
pub fn run_round(round: &Round, content: &Arc<Content>, compat: &Compat) -> Report {
    let frames: Vec<&Frame> = round.battle_frames().collect();
    let mut report = Report { frames: frames.len(), matched: 0, diffs: Vec::new(), stopped: None };

    let mut b = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| round.start(content.clone(), compat))) {
        Ok(Ok(b)) => b,
        Ok(Err(e)) => {
            report.stopped = Some(Stop::Setup(e));
            return report;
        }
        Err(e) => {
            report.stopped = Some(Stop::Panic { frame: round.setup.frame, message: panic_message(&*e) });
            return report;
        }
    };

    let local = b.setup.local_side as usize & 1;
    let mut rng1_since: Option<(u32, u32, u32)> = None;
    let mut layers = saito_battle::custom::Lockstep::new(&b);
    let mut strays = saito_battle::collision::StrayWatch::default();

    for i in 0..frames.len() {
        let (input, events) = round.tick_inputs(i, &frames);
        let input = layers.input(&b, &input);
        if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| b.tick(&input, events))) {
            report.stopped = Some(Stop::Panic { frame: frames[i].frame, message: panic_message(&*e) });
            return report;
        }
        layers.follow(&b);

        let mut diffs = compare_frame(&b, frames[i], compat);
        if let Some(stray) = strays.difference(&b, &[]) {
            diffs.push(Diff {
                frame: frames[i].frame,
                field: "collision_stray".into(),
                ours: stray,
                theirs: "none".into(),
            });
        }
        if !diffs.is_empty() {
            report.diffs = diffs.clone();
            report.stopped = Some(Stop::Differs { frame: frames[i].frame, diffs });
            return report;
        }

        if let Some(next) = frames.get(i + 1) {
            let engine = b.consoles[local].rng.state;
            if saito_battle::rng::Rng::new(frames[i].rng1).passes(engine, next.rng1, RNG1_PICKS_A_FRAME) {
                rng1_since = None;
            } else if rng1_since.is_none() {
                rng1_since = Some((frames[i].frame, engine, next.rng1));
            }
        }
        report.matched += 1;
    }

    let last_compared = frames.len().checked_sub(2).map(|i| frames[i].frame);
    if let Some((frame, engine, trace)) = rng1_since.filter(|&(frame, _, _)| Some(frame) != last_compared) {
        let diff = Diff {
            frame,
            field: "rng1".into(),
            ours: format!("{engine:#010x}"),
            theirs: format!("{trace:#010x}"),
        };
        report.diffs = vec![diff.clone()];
        report.stopped = Some(Stop::Differs { frame, diffs: vec![diff] });
    }
    report
}

fn panic_message(e: &(dyn std::any::Any + Send)) -> String {
    e.downcast_ref::<String>()
        .cloned()
        .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Element, StyleType};
    use std::sync::OnceLock;

    fn exe3_content() -> Arc<Content> {
        static EXE3: OnceLock<Arc<Content>> = OnceLock::new();
        EXE3.get_or_init(|| Arc::new(saito_match::testing::defined(&["exe3"]).unwrap_or_else(|e| panic!("content/exe3: {e}")))).clone()
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn make_folder_hex(compat: &Compat) -> String {
        let mut raw = vec![0u8; FOLDER];
        let cannon = compat.chip_entry("cannon").unwrap().id;
        let sword = compat.chip_entry("sword").unwrap().id;
        let airshot1 = compat.chip_entry("airshot1").unwrap().id;
        for slot in 0..30 {
            let (id, code) = match slot {
                0 => (cannon, 0u8),
                1 => (sword, 11u8),
                _ => (airshot1, 26u8),
            };
            raw[4 * slot..4 * slot + 2].copy_from_slice(&id.to_le_bytes());
            raw[4 * slot + 2] = code;
        }
        hex(&raw)
    }

    fn make_navicust_hex() -> (String, String) {
        let mut parts = vec![0u8; crate::save::NAVICUST_PARTS * 8];
        // UnderSht (program 30, variant 0 => id 120) at col 2, row 2.
        parts[0..8].copy_from_slice(&[30 * 4, 0, 2, 2, 0, 0, 0, 0]);
        let mut grid = vec![0u8; NAVICUST_GRID];
        grid[5 * 2 + 2] = 1;
        (hex(&parts), hex(&grid))
    }

    fn make_navi_stats_hex(base_hp: u16, custom_level: u8, buster_mult: u8, undershirt: bool) -> String {
        let mut raw = [0u8; NAVI_STATS];
        raw[0x04] = undershirt as u8;
        raw[0x13] = custom_level;
        raw[0x14] = 5;
        raw[0x15] = 1;
        raw[0x1B] = 0xFF;
        raw[0x26] = buster_mult;
        raw[0x2C..0x2E].copy_from_slice(&(base_hp / 5).to_le_bytes());
        hex(&raw)
    }

    fn make_hand_hex(ids: [u16; 6], damage: [u16; 6], bonus: [u16; 6]) -> String {
        let mut raw = [0u8; HAND_BLOCK];
        for i in 0..6 {
            raw[2 * i..2 * i + 2].copy_from_slice(&ids[i].to_le_bytes());
            raw[0x0C + 2 * i..0x0C + 2 * i + 2].copy_from_slice(&damage[i].to_le_bytes());
            raw[0x18 + 2 * i..0x18 + 2 * i + 2].copy_from_slice(&bonus[i].to_le_bytes());
        }
        hex(&raw)
    }

    fn snapshot_frame(b: &Battle, compat: &Compat, frame: u32, rng1: u32) -> String {
        let r = &b.round;
        let panels: Vec<[u8; 2]> = (1..=3)
            .flat_map(|y| (1..=6).map(move |x| (x, y)))
            .map(|(x, y)| {
                let p = b.field.panel(x, y).unwrap();
                [p.kind.0, p.alliance]
            })
            .collect();
        let chip_blocks: [String; 2] = std::array::from_fn(|side| {
            let h = &b.hands[side];
            let ids = h.ids.map(|c| {
                c.and_then(|c| {
                    let key = saito_match::ids::local(&b.content.defs.chip(c).key);
                    compat.chip_entry(key).map(|e| e.id)
                })
                .unwrap_or(0xFFFF)
            });
            make_hand_hex(ids, h.damage, h.attack_bonus)
        });
        let navi_stats: [String; 2] = std::array::from_fn(|side| {
            let s = &b.stats[side];
            let mut raw = [0u8; NAVI_STATS];
            raw[0x01] = s.super_armor as u8;
            raw[0x02] = s.float_shoes as u8;
            raw[0x03] = s.air_shoes as u8;
            raw[0x04] = s.undershirt as u8;
            raw[0x08] = s.attack;
            raw[0x09] = s.rapid;
            raw[0x0A] = s.charge;
            raw[0x13] = s.custom_level;
            raw[0x14] = s.mega_level;
            raw[0x15] = s.giga_level;
            raw[0x1B] = 0xFF;
            raw[0x26] = match s.game_stat(&b.content, "buster_mult") {
                Some(saito_content_api::FieldValue::U8(n)) => n,
                _ => 1,
            };
            raw[0x2A] = s.first_barrier.is_some() as u8;
            raw[0x2C..0x2E].copy_from_slice(&(s.max_base_hp / 5).to_le_bytes());
            hex(&raw)
        });
        let objects: Vec<serde_json::Value> = b
            .objects
            .in_order()
            .map(|o| {
                let x = b.objects.get(o);
                let idx = compat.kinds.get(&b.content.defs.kind(x.kind).key).map_or(0, |k| k.index);
                let action = compat.navi_action(b, o);
                let status = x.collision.map(|c| b.collision.get(c).acc.hit_flags).unwrap_or(0);
                let f1 = x.collision.map(|c| b.collision.get(c).f1).unwrap_or(0);
                serde_json::json!({
                    "type": type_of_pool(o.pool),
                    "index": idx,
                    "flags": x.flags,
                    "params": u32::from_le_bytes(x.params),
                    "state": [x.state, action, x.phase, x.phase_init],
                    "panel": [x.panel.x, x.panel.y],
                    "alliance": x.alliance,
                    "element": x.element,
                    "hp": x.hp,
                    "max_hp": x.max_hp,
                    "pos": [x.pos.x, x.pos.y, x.pos.z],
                    "timer": x.timer,
                    "anim": x.anim,
                    "status": status,
                    "f1": f1,
                    "sprite": [0, 0, 0],
                })
            })
            .collect();
        serde_json::json!({
            "frame": frame,
            "state": [r.top, r.mode, r.sub, r.init],
            "link": 0,
            "rng1": rng1,
            "rng2": b.rng.state,
            "gauge": b.gauge_for(r.local_side),
            "gauge_rate": b.gauge.rate,
            "paused": b.paused as u8,
            "navi_stats": navi_stats,
            "input": [[0, 0, 0], [0, 0, 0]],
            "objects": objects,
            "panels": panels,
            "chip_blocks": chip_blocks,
        })
        .to_string()
    }

    fn build_setup_line(compat: &Compat) -> String {
        let folder = make_folder_hex(compat);
        let (parts, grid) = make_navicust_hex();
        let ns0 = make_navi_stats_hex(1000, 5, 2, true);
        let ns1 = make_navi_stats_hex(1000, 6, 1, true);
        let bs = hex(&[0u8; BATTLE_STATE]);
        let s0 = Style { kind: StyleType::Guts, element: Element::Heat }.pack();
        let s1 = Style { kind: StyleType::Custom, element: Element::Aqua }.pack();
        serde_json::json!({
            "setup": {
                "frame": 100,
                "game": "exe3",
                "navi_stats": [ns0, ns1],
                "folders": [folder, folder],
                "styles": [s0, s1],
                "regular": [1, 255],
                "rng1": 0x1234_5678u32,
                "rng2": 0x9ABC_DEF0u32,
                "battle_state": bs,
                "game_versions": ["white", "blue"],
                "game_regions": ["us", "jp"],
                "background": 0,
                "navicusts": [
                    { "parts": parts, "grid": grid },
                    { "parts": parts, "grid": grid },
                ],
                "frame_counter": 100,
                "joypad_phases": [0, 0],
            }
        })
        .to_string()
    }

    #[test]
    fn parses_synthetic_jsonl_runs_deterministically_and_reports_diffs() {
        let content = exe3_content();
        let mut compat = Compat::exe3().clone();
        // Register the intro effect kind for synthetic round-trip testing.
        compat
            .kinds
            .entry("engine/intro".to_string())
            .or_insert(crate::KindEntry { pool: "effect".into(), index: 0 });
        let compat = &compat;
        let setup_line = build_setup_line(compat);
        let Line::Setup(setup) = parse_line(&setup_line).unwrap() else { panic!("expected setup") };

        // Build RoundSetup and verify compiled style + NaviCust stats.
        let round_setup = setup_of(&setup, &content, compat).unwrap();
        assert_eq!(round_setup.rng, 0x9ABC_DEF0);
        assert!(round_setup.players[0].folder.regular_pending);
        assert!(!round_setup.players[1].folder.regular_pending);
        // Side 0 Regular chip (slot 1: Sword) was moved to slot 0 in BattleFolder.
        let reg_chip = round_setup.players[0].folder.chips[0].unwrap();
        assert_eq!(saito_match::ids::local(&content.defs.chip(reg_chip.id).key), "sword");

        // Record 12 frames from a reference Battle run into a JSONL trace.
        let mut ref_battle = Battle::new(round_setup, content.clone());
        assert!(
            !ref_battle.stats[0].super_armor,
            "EXE3 Guts Style does not grant innate SuperArmor (requires SprArmor NCP)"
        );
        assert_eq!(
            ref_battle.stats[0].game_stat(&content, "buster_mult"),
            Some(saito_content_api::FieldValue::U8(2)),
            "Guts Style doubles normal buster damage"
        );
        assert!(ref_battle.stats[0].undershirt, "NaviCust UnderSht compiled");
        assert_eq!(ref_battle.stats[1].custom_level, 6, "Custom Style sets custom_level = 6");

        let mut layers = saito_battle::custom::Lockstep::new(&ref_battle);
        let mut jsonl_lines = vec![setup_line.clone()];
        let exchange_line = serde_json::json!({
            "exchange": {
                "frame": 99,
                "navi_stats": [
                    make_navi_stats_hex(1000, 5, 2, true),
                    make_navi_stats_hex(1000, 6, 1, true),
                ],
            }
        })
        .to_string();
        jsonl_lines.insert(0, exchange_line);

        for tick in 0..12u32 {
            let input = layers.input(&ref_battle, &[PlayerTick::default(), PlayerTick::default()]);
            ref_battle.tick(&input, TickEvents::default());
            layers.follow(&ref_battle);
            let rng1 = ref_battle.consoles[0].rng.state;
            jsonl_lines.push(snapshot_frame(&ref_battle, compat, 100 + tick, rng1));
        }
        let trace_text = jsonl_lines.join("\n");

        // Parse JSONL, group into rounds, and replay deterministically.
        let parsed = read_str(&trace_text).unwrap();
        let rounds = rounds_from_lines(parsed);
        assert_eq!(rounds.len(), 1);
        assert_eq!(rounds[0].exchanges.len(), 1);
        assert!(decode_exchange(&rounds[0].exchanges[0]).is_ok());

        let report = run_round(&rounds[0], &content, compat);
        assert!(report.is_ok(), "unexpected diffs: {report:?}");
        assert_eq!(report.frames, 12);
        assert_eq!(report.matched, 12);

        // Perturb frame 5's rng2 and gauge in the trace and verify diff reporting catches it at frame 105.
        let mut mutated = rounds[0].clone();
        mutated.frames[5].rng2 ^= 0x1;
        mutated.frames[5].gauge = 0x1234;
        let diff_report = run_round(&mutated, &content, compat);
        assert!(!diff_report.is_ok());
        assert_eq!(diff_report.matched, 5);
        assert!(diff_report.diffs.iter().any(|d| d.frame == 105 && d.field == "rng2"), "{:?}", diff_report.diffs);
        assert!(diff_report.diffs.iter().any(|d| d.frame == 105 && d.field == "gauge"), "{:?}", diff_report.diffs);
    }

    #[test]
    fn decode_frame_rejects_wrong_panel_count_and_invalid_pool_type() {
        let compat = Compat::exe3();
        let bad = Frame {
            frame: 1,
            state: [4, 0, 0, 0],
            link: 0,
            rng1: 0,
            rng2: 0,
            bs: String::new(),
            fight: String::new(),
            gauge: 0,
            gauge_rate: 0x20,
            paused: 0,
            hud_tasks: 0,
            banner: String::new(),
            navi_stats: [hex(&[0u8; NAVI_STATS]), hex(&[0u8; NAVI_STATS])],
            input: [[0; 3]; 2],
            objects: Vec::new(),
            panels: vec![[2, 0]; 17],
            chip_blocks: [hex(&[0xFFu8; HAND_BLOCK]), hex(&[0xFFu8; HAND_BLOCK])],
        };
        assert!(decode_frame(compat, &bad).unwrap_err().contains("17 panels"));
    }

    #[test]
    fn exe3_rook_mine_plasma3_and_navis_run_without_softlock() {
        use saito_battle::input::keys;
        use saito_battle::object::flags as obj_flags;
        let content = exe3_content();
        let compat = Compat::exe3();
        let chip_id = |name: &str| {
            content
                .defs
                .chip_by_key(&format!("exe3/{name}"))
                .or_else(|| content.defs.chip_by_key(name))
                .unwrap_or_else(|| panic!("missing chip {name}"))
        };

        let run_chip = |chip_name: &str, ticks: usize| -> (Battle, bool, bool, bool) {
            let setup_line = build_setup_line(compat);
            let Line::Setup(setup) = parse_line(&setup_line).unwrap() else { panic!("expected setup") };
            let round_setup = setup_of(&setup, &content, compat).unwrap();
            let mut b = Battle::new(round_setup, content.clone());
            let mut layers = saito_battle::custom::Lockstep::new(&b);
            // Advance past intro/custom into active fighting.
            for t in 0..400 {
                let mut raw = [PlayerTick::default(); 2];
                if b.round.mode == saito_battle::battle::mode::CUSTOM {
                    if t % 8 == 0 {
                        raw[0].held = keys::START;
                        raw[1].held = keys::START;
                    } else if t % 8 == 4 {
                        raw[0].held = keys::A;
                        raw[1].held = keys::A;
                    }
                }
                let input = layers.input(&b, &raw);
                b.tick(&input, TickEvents::default());
                layers.follow(&b);
                if b.round.mode == saito_battle::battle::mode::FIGHTING
                    && b.fight.state == saito_battle::battle::fight::FIGHTING
                {
                    break;
                }
            }
            assert_eq!(b.fight.state, saito_battle::battle::fight::FIGHTING, "{chip_name}: never became active");
            // Dark Giga chips (`bass`, `serenade`, `bass-137`) require DarkHole or DarkLicense (ROM 0x080B595C).
            // Open a real DarkHole first so their summon animation & teardown are exercised end-to-end.
            if matches!(chip_name, "bass" | "serenade" | "bass-137") {
                let hole_id = chip_id("hole");
                b.hands[0].ids = [Some(hole_id), None, None, None, None, None];
                b.hands[0].damage = [0; 6];
                b.hands[0].cursor = 0;
                for t in 0..500 {
                    let mut raw = [PlayerTick::default(); 2];
                    if t == 2 {
                        raw[0].held = keys::A;
                    }
                    let input = layers.input(&b, &raw);
                    b.tick(&input, TickEvents::default());
                    layers.follow(&b);
                }
            }

            // Directly load the chip into P0's hand and press A.
            let cid = chip_id(chip_name);
            let dmg = content.defs.chip(cid).record.damage;
            b.hands[0].ids = [Some(cid), None, None, None, None, None];
            b.hands[0].damage = [dmg, 0, 0, 0, 0, 0];
            b.hands[0].cursor = 0;

            let mut saw_dim = false;
            let mut saw_visible_ctrl = false;
            let mut saw_user_hidden = false;
            for t in 0..ticks {
                let mut raw = [PlayerTick::default(); 2];
                if t == 2 {
                    raw[0].held = keys::A;
                }
                let input = layers.input(&b, &raw);
                b.tick(&input, TickEvents::default());
                layers.follow(&b);
                if b.is_dimmed() {
                    saw_dim = true;
                }
                if let Some(p0) = b.player(0) {
                    if b.objects.get(p0).flags & obj_flags::VISIBLE == 0 {
                        saw_user_hidden = true;
                    }
                }
                for oref in b.objects.in_order() {
                    let o = b.objects.get(oref);
                    let k = &content.defs.kind(o.kind).key;
                    if k.contains("-controller") && (o.flags & obj_flags::VISIBLE != 0) {
                        saw_visible_ctrl = true;
                    }
                }
            }
            (b, saw_dim, saw_visible_ctrl, saw_user_hidden)
        };

        // 1. Rook: dims, exits dimming (no softlock!), spawns 500-HP chess rook (anim 4).
        let (b, saw_dim, _, _) = run_chip("rook", 220);
        assert!(saw_dim, "rook must dim");
        assert!(!b.is_dimmed(), "rook must NOT softlock time-freeze");
        let rook = b
            .objects
            .in_order()
            .into_iter()
            .map(|r| b.objects.get(r))
            .find(|o| saito_match::ids::local(&content.defs.kind(o.kind).key) == "trap/rook-obstacle")
            .expect("rook obstacle must be on field");
        assert_eq!(rook.hp, 500, "rook HP matches EXE3 ROM (500)");
        assert_eq!(rook.anim, 4, "rook uses chess sprite anim 4");

        // 2. All dimming trap & utility chips exit dimming cleanly (no u16 timer softlock!).
        for dim_chip in ["mine", "timebomb", "pawn", "hole", "repair", "nrthwind", "fanfare", "team1", "sensor1"] {
            // A6BE 0x080F9CEC..0x080F9D20: Mine dimming runs 120t hop + 60t post-arm hold + banner (~256t).
            let (b, saw_dim, _, _) = run_chip(dim_chip, 280);
            assert!(saw_dim, "{dim_chip} must dim");
            assert!(!b.is_dimmed(), "{dim_chip} must NOT softlock time-freeze");
        }

        // 2b. ROM non-dimming chips (ChipData+0x0B bit 0x40 == 0) must NEVER dim.
        for non_dim in [
            "barrier", "barr100", "barr200", "aura", "lifeaura", "darkaura", "500barr",
            "invis", "fullcust", "spice1", "zeushamr",
            "standout", "salamndr", "watrline", "fountain", "ligtning", "bolt",
            "h-burst", "evilcut", "hyperrat", "evercrse",
        ] {
            let (b, saw_dim, _, _) = run_chip(non_dim, 60);
            assert!(!saw_dim, "{non_dim} must NOT dim (ROM b11 bit 0x40 == 0)");
            assert!(!b.is_dimmed(), "{non_dim} must leave battle unpaused");
        }

        // 2c. FoldrBak: non-dimming white flash, restores all 30 chips, fills gauge, and immediately opens Custom Screen!
        {
            let (b, saw_dim, _, _) = run_chip("foldrbak", 220);
            assert!(saw_dim, "foldrbak must freeze battle action during white flash");
            assert!(!b.is_dimmed(), "foldrbak must finish time-freeze");
            assert_eq!(
                b.round.mode,
                saito_battle::battle::mode::CUSTOM,
                "foldrbak must immediately open the Custom Screen without pressing L or R (A3XE 0x080FC5CE)"
            );
            assert_eq!(
                b.custom.sides[0].folder.chips.iter().filter(|c| c.is_some()).count(),
                30,
                "foldrbak must restore all 30 chips back into the folder"
            );
        }

        // 3. All 17 Navi chips & 4 Navi Giga chips: show Navi sprite, hide & restore user, exit dimming!
        for navi in [
            "flashman", "plantman", "protoman", "bowlman", "mistman", "roll", "gutsman", "beastman", "bubblman",
            "desrtman", "flamman", "drillman", "metalman", "kingman", "darkman", "japanman", "punk",
            "bass", "serenade", "deltaray", "bass-137",
        ] {
            let (b, saw_dim, saw_navi, saw_hidden) = run_chip(navi, 580);
            assert!(saw_dim, "{navi} must dim");
            assert!(saw_navi, "{navi} must render visible Navi sprite during dimming");
            assert!(saw_hidden, "{navi} must hide user while summoned");
            assert!(!b.is_dimmed(), "{navi} must finish dimming cleanly");
            let p0 = b.objects.get(b.player(0).unwrap());
            assert!(p0.flags & obj_flags::VISIBLE != 0, "{navi} must restore user visibility after leaving");
            let p1 = b.objects.get(b.player(1).unwrap());
            if matches!(navi, "flashman" | "protoman" | "beastman") {
                assert!(p1.hp < 1000, "{navi} must damage opponent (hp={})", p1.hp);
            }
        }

        // 4. Plasma1-3: spawns EleBall 1 panel ahead with ROM HP (10/30/50) and fires sparks around it!
        for (name, expected_hp) in [("plasma1", 10u16), ("plasma2", 30), ("plasma3", 50)] {
            let (b, _, _, _) = run_chip(name, 70);
            let ball = b
                .objects
                .in_order()
                .into_iter()
                .map(|r| b.objects.get(r))
                .find(|o| saito_match::ids::local(&content.defs.kind(o.kind).key) == "elec/plasma-ball")
                .unwrap_or_else(|| panic!("{name} EleBall must spawn"));
            assert_eq!(ball.max_hp, expected_hp, "{name} HP matches EXE3 ROM");
            let p0 = b.objects.get(b.player(0).unwrap());
            assert_eq!(ball.panel.x, p0.panel.x + 1, "{name} spawns 1 panel ahead");
            assert_eq!(ball.panel.y, p0.panel.y);
        }
    }

    #[test]
    fn exe3_batch1_obstacles_traps_and_anti_counters() {
        use saito_battle::field::PanelType;
        use saito_battle::input::keys;
        use saito_battle::object::flags as obj_flags;

        let content = exe3_content();
        let compat = Compat::exe3();
        let chip_id = |name: &str| {
            content
                .defs
                .chip_by_key(&format!("exe3/{name}"))
                .or_else(|| content.defs.chip_by_key(name))
                .unwrap_or_else(|| panic!("missing chip {name}"))
        };
        let panel_of = |name: &str| {
            let idx = content
                .rules()
                .panels
                .names
                .iter()
                .position(|n| n == name)
                .unwrap_or_else(|| panic!("missing panel {name}"));
            PanelType(idx as u8)
        };
        let new_fight = || -> (Battle, saito_battle::custom::Lockstep) {
            let setup_line = build_setup_line(compat);
            let Line::Setup(setup) = parse_line(&setup_line).unwrap() else { panic!("expected setup") };
            let round_setup = setup_of(&setup, &content, compat).unwrap();
            let mut b = Battle::new(round_setup, content.clone());
            let mut layers = saito_battle::custom::Lockstep::new(&b);
            for t in 0..400 {
                let mut raw = [PlayerTick::default(); 2];
                if b.round.mode == saito_battle::battle::mode::CUSTOM {
                    if t % 8 == 0 {
                        raw[0].held = keys::START;
                        raw[1].held = keys::START;
                    } else if t % 8 == 4 {
                        raw[0].held = keys::A;
                        raw[1].held = keys::A;
                    }
                }
                let input = layers.input(&b, &raw);
                b.tick(&input, TickEvents::default());
                layers.follow(&b);
                if b.round.mode == saito_battle::battle::mode::FIGHTING
                    && b.fight.state == saito_battle::battle::fight::FIGHTING
                {
                    break;
                }
            }
            assert_eq!(b.fight.state, saito_battle::battle::fight::FIGHTING);
            (b, layers)
        };
        let load_hand = |b: &mut Battle, side: usize, chips: &[&str]| {
            let mut ids = [None; 6];
            let mut dmg = [0u16; 6];
            for (i, &name) in chips.iter().enumerate().take(5) {
                let cid = chip_id(name);
                ids[i] = Some(cid);
                dmg[i] = content.defs.chip(cid).record.damage;
            }
            b.hands[side].ids = ids;
            b.hands[side].damage = dmg;
            b.hands[side].cursor = 0;
        };
        let step = |b: &mut Battle, layers: &mut saito_battle::custom::Lockstep, p0: u16, p1: u16| {
            let raw = [
                PlayerTick { held: p0, ..Default::default() },
                PlayerTick { held: p1, ..Default::default() },
            ];
            let input = layers.input(b, &raw);
            b.tick(&input, TickEvents::default());
            layers.follow(b);
        };
        let find_obj = |b: &Battle, local_kind: &str| -> Option<saito_battle::object::ObjectRef> {
            b.objects
                .in_order()
                .into_iter()
                .find(|&r| saito_match::ids::local(&content.defs.kind(b.objects.get(r).kind).key) == local_kind)
        };

        // 1. AntiNavi: steals and REVERSES ProtoMan back against the original caster!
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["protoman"]);
            load_hand(&mut b, 1, &["antinavi"]);
            for t in 0..140 {
                step(&mut b, &mut layers, 0, if t == 2 { keys::A } else { 0 });
            }
            assert!(!b.is_dimmed(), "antinavi arm must finish dimming");
            for t in 0..420 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b.is_dimmed(), "reversed protoman must finish dimming");
            let p0 = b.objects.get(b.player(0).unwrap());
            let p1 = b.objects.get(b.player(1).unwrap());
            assert!(p0.hp < 1000, "AntiNavi must reverse ProtoMan onto caster P0 (hp={})", p0.hp);
            assert_eq!(p1.hp, 1000, "AntiNavi defender P1 must take 0 dmg (hp={})", p1.hp);
        }

        // 2. AntiRecv: hooks Recov200 and deals 2x heal amount (400 dmg) directly to healer!
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["recov200"]);
            load_hand(&mut b, 1, &["antirecv"]);
            for t in 0..140 {
                step(&mut b, &mut layers, 0, if t == 2 { keys::A } else { 0 });
            }
            for t in 0..220 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b.is_dimmed(), "antirecv counter must finish dimming");
            let p0 = b.objects.get(b.player(0).unwrap());
            assert_eq!(p0.hp, 600, "AntiRecv must deal 2x Recov200 = 400 dmg to P0 (hp={})", p0.hp);
        }

        // 3. AntiSwrd: swallows Sword hit and fires 3 sequential SonicBoom waves!
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["sword"]);
            load_hand(&mut b, 1, &["antiswrd"]);
            for t in 0..140 {
                step(&mut b, &mut layers, 0, if t == 2 { keys::A } else { 0 });
            }
            // Walk P0 forward to (3, 2) and P1 forward to (4, 2) so Sword reaches P1 cleanly.
            for t in 0..24 {
                step(
                    &mut b,
                    &mut layers,
                    if t == 2 { keys::RIGHT } else { 0 },
                    if t == 2 { keys::RIGHT } else { 0 },
                );
            }
            let mut saw_sonic_boom = false;
            for t in 0..140 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
                if find_obj(&b, "sonic-boom").is_some() {
                    saw_sonic_boom = true;
                }
            }
            assert!(saw_sonic_boom, "AntiSwrd must fire SonicBoom waves");
            let p0 = b.objects.get(b.player(0).unwrap());
            let p1 = b.objects.get(b.player(1).unwrap());
            assert_eq!(p1.hp, 1000, "AntiSwrd must swallow the Sword hit on P1");
            assert!(p0.hp < 1000, "AntiSwrd SonicBoom waves must damage P0 (hp={})", p0.hp);
        }

        // 4. AntiDmg: swallows Cannon hit, throws shuriken, does NOT grant 90t flash!
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["cannon"]);
            load_hand(&mut b, 1, &["antidmg"]);
            for t in 0..140 {
                step(&mut b, &mut layers, 0, if t == 2 { keys::A } else { 0 });
            }
            let mut saw_shuriken = false;
            for t in 0..120 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
                if find_obj(&b, "shuriken").is_some() {
                    saw_shuriken = true;
                }
            }
            assert!(saw_shuriken, "AntiDmg must spawn diving shuriken");
            let p0 = b.objects.get(b.player(0).unwrap());
            let p1_ref = b.player(1).unwrap();
            let p1 = b.objects.get(p1_ref);
            assert_eq!(p1.hp, 1000, "AntiDmg must swallow Cannon hit");
            assert_eq!(p0.hp, 700, "AntiDmg chip throws 3 shurikens = 300 dmg to P0 (A6BE 0x080B5084, hp={})", p0.hp);
            let flash = b.collision.get(p1.collision.unwrap()).status_timers[saito_battle::collision::timer::FLASH];
            assert_eq!(flash, 0, "AntiDmg must NOT leave bogus post-counter flash timer");
        }

        // 5. TimeBomb (50 HP) & Mine (visible banner -> arms invisible).
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["timebomb"]);
            for t in 0..120 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            let tb = b.objects.get(find_obj(&b, "trap/timebomb").expect("timebomb obstacle must exist"));
            assert_eq!(tb.max_hp, 50, "TimeBomb HP matches ROM (50)");
            for _ in 0..240 {
                step(&mut b, &mut layers, 0, 0);
            }
            let p1 = b.objects.get(b.player(1).unwrap());
            assert_eq!(p1.hp, 850, "TimeBomb must explode across enemy area for 150 dmg (hp={})", p1.hp);
        }
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["mine"]);
            for t in 0..280 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b.is_dimmed(), "mine must finish dimming");
            let m = b.objects.get(find_obj(&b, "trap/mine").expect("mine must remain armed on field"));
            assert_eq!(m.flags & obj_flags::VISIBLE, 0, "armed mine must be hidden after hopping");
        }

        // 6. BlkBomb1 (100 HP, NEVER auto-detonates on timer without Fire; detonates on Fire hit!).
        {
            let (mut b, mut layers) = new_fight();
            // Step P1 up to (5, 1) so (5, 2) is open for BlkBomb1 to land, and P1 is inside its 3x3 blast!
            for t in 0..24 {
                step(&mut b, &mut layers, 0, if t == 2 { keys::UP } else { 0 });
            }
            load_hand(&mut b, 0, &["blkbomb1", "heatshot"]);
            for t in 0..340 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            let bb = b.objects.get(find_obj(&b, "trap/blkbomb").expect("BlkBomb1 must stay intact without Fire past 200t"));
            assert_eq!(bb.max_hp, 100, "BlkBomb1 HP matches ROM (100)");
            let p1 = b.objects.get(b.player(1).unwrap());
            assert_eq!(p1.hp, 1000, "BlkBomb1 must NOT auto-detonate without Fire");
            // Now hit BlkBomb1 with Fire (`heatshot`): must detonate 3x3 Fire blast hitting P1 at (5, 1)!
            for t in 0..45 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(find_obj(&b, "trap/blkbomb").is_none(), "BlkBomb1 must detonate when hit by Fire");
            let p1 = b.objects.get(b.player(1).unwrap());
            assert_eq!(p1.hp, 880, "BlkBomb1 Fire blast must deal 120 dmg to P1 at (5,1) (hp={})", p1.hp);
        }

        // 7. Prism (0xFFFF HP, refracts owner's Cannon onto adjacent enemy!).
        {
            let (mut b, mut layers) = new_fight();
            // P0 at (2, 2) throws Prism 3 panels ahead to (5, 2); walk P1 to (5, 1) adjacent!
            for t in 0..24 {
                step(&mut b, &mut layers, 0, if t == 2 { keys::UP } else { 0 });
            }
            load_hand(&mut b, 0, &["prism", "cannon"]);
            for t in 0..90 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            let pr = b.objects.get(find_obj(&b, "trap/prism").expect("Prism obstacle must land at (5,2)"));
            assert_eq!(pr.max_hp, 0xFFFF, "Prism is indestructible (0xFFFF HP)");
            for t in 0..45 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            let p1 = b.objects.get(b.player(1).unwrap());
            assert_eq!(p1.hp, 960, "Prism must refract 40-dmg Cannon onto adjacent P1 (hp={})", p1.hp);
            assert!(find_obj(&b, "trap/prism").is_some(), "Prism must survive after refracting");
        }

        // 8. Pawn (10 HP, attacks ONLY on A-press) & Knight (300 HP obstacle).
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["pawn"]);
            for t in 0..160 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            let pawn = b.objects.get(find_obj(&b, "trap/pawn").expect("Pawn obstacle must exist"));
            assert_eq!(pawn.max_hp, 10, "Pawn HP matches ROM (10)");
            // Walk P1 forward to (4, 2) right in front of Pawn and wait 60t with NO A press: must NOT auto-slash!
            for t in 0..24 {
                step(&mut b, &mut layers, 0, if t == 2 { keys::RIGHT } else { 0 });
            }
            for _ in 0..60 {
                step(&mut b, &mut layers, 0, 0);
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 1000, "Pawn must NOT auto-slash without A-press");
            // Press A: Pawn slashes P1 for 90 dmg!
            for t in 0..20 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 910, "Pawn must slash on owner A-press for 90 dmg");
        }
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["knight"]);
            for t in 0..120 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            let kn = b.objects.get(find_obj(&b, "trap/knight").expect("Knight 300-HP obstacle must spawn"));
            assert_eq!(kn.max_hp, 300, "Knight HP matches ROM (300)");
        }

        // 9. Snake (0 holes = 0 damage!) & Hole (1 HP DarkHole obstacle) & Repair (resets Lava + Broken).
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["snake"]);
            for t in 0..160 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 1000, "Snake with 0 holes must deal 0 damage");
        }
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["hole"]);
            for t in 0..120 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            let dh = b.objects.get(find_obj(&b, "trap/dark-hole").expect("Hole must spawn 1-HP DarkHole obstacle"));
            assert_eq!(dh.max_hp, 1, "DarkHole HP matches ROM (1)");
        }
        {
            let (mut b, mut layers) = new_fight();
            let lava = panel_of("lava");
            let broken = panel_of("broken");
            let normal = panel_of("normal");
            b.set_panel_type(1, 1, lava);
            b.set_panel_type(1, 3, broken);
            load_hand(&mut b, 0, &["repair"]);
            for t in 0..200 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.field.panel(1, 1).unwrap().kind, normal, "Repair must reset own Lava panels to Normal");
            assert_eq!(b.field.panel(1, 3).unwrap().kind, normal, "Repair must reset own Broken panels to Normal");
        }

        // 10. Sensor1..3 (40/60/80 HP), Anubis (300 HP + drain), Wind (80 HP + barrier strip).
        for (name, hp) in [("sensor1", 40u16), ("sensor2", 60), ("sensor3", 80)] {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &[name]);
            for t in 0..120 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            let sen = b.objects.get(find_obj(&b, "elec/sensor-turret").unwrap_or_else(|| panic!("{name} obstacle must spawn")));
            assert_eq!(sen.max_hp, hp, "{name} HP matches ROM ({hp})");
        }
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["anubis"]);
            for t in 0..220 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            let anu = b.objects.get(find_obj(&b, "poison/anubis-statue").expect("Anubis statue must land"));
            assert_eq!(anu.max_hp, 50, "Anubis HP matches ROM (50)");
            assert!(b.objects.get(b.player(1).unwrap()).hp < 1000, "Anubis must drain opponent HP");
        }
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["wind"]);
            load_hand(&mut b, 1, &["barrier"]);
            for t in 0..20 {
                step(&mut b, &mut layers, 0, if t == 2 { keys::A } else { 0 });
            }
            for t in 0..160 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            let w = b.objects.get(find_obj(&b, "wind/fan-object").expect("Wind 80-HP obstacle must spawn"));
            assert_eq!(w.max_hp, 80, "Wind HP matches ROM (80)");
            let p1 = b.objects.get(b.player(1).unwrap());
            assert!(
                b.collision.get(p1.collision.unwrap()).barrier > 0,
                "Wind must NOT strip opponent's Barrier (A6BE 0x080D9104)"
            );
            assert_eq!(p1.panel.x, 5, "Barrier must block Wind push");
        }

        // 11. Instruments (40 HP), Meteor Rocks (40/60/80 HP, HoleMetr NEVER breaks panels!),
        //     Totem1 (50 HP, 120 HP heal), Needler1..3 (10/50/100 HP), Team1/Team2 (40 HP, Team2 500 HP heal).
        for inst in ["fanfare", "discord", "timpani"] {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &[inst]);
            for t in 0..120 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            let o = b.objects.get(find_obj(&b, "instruments/instrument-obstacle").unwrap_or_else(|| panic!("{inst} obstacle must spawn")));
            assert_eq!(o.max_hp, 40, "{inst} HP matches ROM (40)");
        }
        {
            let (mut b, mut layers) = new_fight();
            let broken = panel_of("broken");
            let missing = panel_of("missing");
            load_hand(&mut b, 0, &["holemetr"]);
            for t in 0..220 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            let rock = b.objects.get(find_obj(&b, "meteor/meteor-rock").expect("HoleMetr 60-HP rock must spawn"));
            assert_eq!(rock.max_hp, 60, "HoleMetr rock HP matches ROM (60)");
            for y in 1..=3 {
                for x in 1..=6 {
                    let k: PanelType = b.field.panel(x, y).unwrap().kind;
                    assert!(k != broken && k != missing, "HoleMetr must NEVER break panels ({x},{y})");
                }
            }
        }
        {
            let (mut b, mut layers) = new_fight();
            b.objects.get_mut(b.player(0).unwrap()).hp = 500;
            load_hand(&mut b, 0, &["totem1"]);
            for t in 0..100 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            let tot = b.objects.get(find_obj(&b, "totem/totem").expect("Totem1 50-HP obstacle must spawn"));
            assert_eq!(tot.max_hp, 50, "Totem1 HP matches ROM (50)");
            assert_eq!(b.objects.get(b.player(0).unwrap()).hp, 620, "Totem1 must heal 120 HP (ROM 0x78)");
        }
        for (name, hp) in [("needler1", 10u16), ("needler2", 50), ("needler3", 100)] {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &[name]);
            for t in 0..120 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            let nd = b.objects.get(find_obj(&b, "needler/needler-turret").unwrap_or_else(|| panic!("{name} turret must spawn")));
            assert_eq!(nd.max_hp, hp, "{name} HP matches ROM ({hp})");
        }
        {
            // ROM 0x080E8FB0 + 0x080E9048: Team2 heals 500 HP when owner TAKES DAMAGE while Team2 is active
            // and drops to <= 25% of max HP (never passively without taking damage).
            let (mut b, mut layers) = new_fight();
            b.objects.get_mut(b.player(0).unwrap()).hp = 260;
            load_hand(&mut b, 0, &["team2"]);
            load_hand(&mut b, 1, &["minibomb"]); // arcs 3 panels from (5,2) over Team2 at (3,2) onto P0 at (2,2) for 50 dmg!
            for t in 0..140 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            let ally = b.objects.get(find_obj(&b, "team/team-ally").expect("Team2 40-HP ally must spawn"));
            assert_eq!(ally.max_hp, 40, "Team2 HP matches ROM (40)");
            assert_eq!(b.objects.get(b.player(0).unwrap()).hp, 260, "Team2 must wait until owner takes damage into <=25% HP");
            for t in 0..70 {
                step(&mut b, &mut layers, 0, if t == 2 { keys::A } else { 0 });
            }
            assert_eq!(b.objects.get(b.player(0).unwrap()).hp, 710, "Team2 must heal 500 HP (260 - 50 + 500 = 710) when owner drops <= 25% max HP");
        }
    }

    #[test]
    fn exe3_batch2_navi_chips_rom_mechanics() {
        use saito_battle::field::PanelType;
        use saito_battle::input::keys;
        use saito_battle::object::flags as obj_flags;

        let content = exe3_content();
        let compat = Compat::exe3();
        let chip_id = |name: &str| {
            content
                .defs
                .chip_by_key(&format!("exe3/{name}"))
                .or_else(|| content.defs.chip_by_key(name))
                .unwrap_or_else(|| panic!("missing chip {name}"))
        };
        let panel_of = |name: &str| {
            let idx = content
                .rules()
                .panels
                .names
                .iter()
                .position(|n| n == name)
                .unwrap_or_else(|| panic!("missing panel {name}"));
            PanelType(idx as u8)
        };
        let new_fight = || -> (Battle, saito_battle::custom::Lockstep) {
            let setup_line = build_setup_line(compat);
            let Line::Setup(setup) = parse_line(&setup_line).unwrap() else { panic!("expected setup") };
            let round_setup = setup_of(&setup, &content, compat).unwrap();
            let mut b = Battle::new(round_setup, content.clone());
            let mut layers = saito_battle::custom::Lockstep::new(&b);
            for t in 0..400 {
                let mut raw = [PlayerTick::default(); 2];
                if b.round.mode == saito_battle::battle::mode::CUSTOM {
                    if t % 8 == 0 {
                        raw[0].held = keys::START;
                        raw[1].held = keys::START;
                    } else if t % 8 == 4 {
                        raw[0].held = keys::A;
                        raw[1].held = keys::A;
                    }
                }
                let input = layers.input(&b, &raw);
                b.tick(&input, TickEvents::default());
                layers.follow(&b);
                if b.round.mode == saito_battle::battle::mode::FIGHTING
                    && b.fight.state == saito_battle::battle::fight::FIGHTING
                {
                    break;
                }
            }
            assert_eq!(b.fight.state, saito_battle::battle::fight::FIGHTING);
            (b, layers)
        };
        let load_hand = |b: &mut Battle, side: usize, chips: &[&str]| {
            let mut ids = [None; 6];
            let mut dmg = [0u16; 6];
            for (i, &name) in chips.iter().enumerate().take(5) {
                let cid = chip_id(name);
                ids[i] = Some(cid);
                dmg[i] = content.defs.chip(cid).record.damage;
            }
            b.hands[side].ids = ids;
            b.hands[side].damage = dmg;
            b.hands[side].cursor = 0;
        };
        let step = |b: &mut Battle, layers: &mut saito_battle::custom::Lockstep, p0: u16, p1: u16| {
            let raw = [
                PlayerTick { held: p0, ..Default::default() },
                PlayerTick { held: p1, ..Default::default() },
            ];
            let input = layers.input(b, &raw);
            b.tick(&input, TickEvents::default());
            layers.follow(b);
        };
        let status_timer = |b: &Battle, side: u8, idx: usize| -> u16 {
            let o = b.objects.get(b.player(side).unwrap());
            o.collision.map(|c| b.collision.get(c).status_timers[idx]).unwrap_or(0)
        };
        let count_kind = |b: &Battle, suffix: &str| -> usize {
            b.objects
                .in_order()
                .into_iter()
                .filter(|&r| saito_match::ids::local(&content.defs.kind(b.objects.get(r).kind).key) == suffix)
                .count()
        };
        let missing = panel_of("missing");
        let cracked = panel_of("cracked");
        let sand = panel_of("sand");
        let make_hole = |b: &mut Battle, x: u8, y: u8| {
            let p = b.field.panel_mut(x, y).unwrap();
            p.kind = missing;
            p.display_kind = missing;
            p.flags &= !0x10;
        };

        // 1. FlashMan V1/V3: hit_mod=0 (NO mercy flash), scaled Paralyze (90 vs 190), aborts on user hole.
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["flashman"]);
            let mut max_flash = 0u16;
            let mut max_para = 0u16;
            for t in 0..280 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
                max_flash = max_flash.max(status_timer(&b, 1, saito_battle::collision::timer::FLASH));
                max_para = max_para.max(status_timer(&b, 1, saito_battle::collision::timer::PARALYZE));
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 900, "FlashMan V1 deals 50x2=100 (Elec vs Aqua)");
            assert_eq!(max_flash, 0, "FlashMan hit_mod=0 must NOT grant mercy flash i-frames");
            assert!(max_para >= 80 && max_para <= 90, "FlashMan V1 Paralyze timer ~90f (got {max_para})");

            let (mut b3, mut l3) = new_fight();
            load_hand(&mut b3, 0, &["flashmnv3"]);
            let mut max_para3 = 0u16;
            for t in 0..280 {
                step(&mut b3, &mut l3, if t == 2 { keys::A } else { 0 }, 0);
                max_para3 = max_para3.max(status_timer(&b3, 1, saito_battle::collision::timer::PARALYZE));
            }
            assert_eq!(b3.objects.get(b3.player(1).unwrap()).hp, 820, "FlashMan V3 deals 90x2=180 (Elec vs Aqua)");
            assert!(max_para3 >= 180 && max_para3 <= 190, "FlashMan V3 Paralyze timer ~190f (got {max_para3})");

            // User standing on missing hole -> aborts with 0 damage.
            let (mut b2, mut layers2) = new_fight();
            make_hole(&mut b2, 2, 2);
            load_hand(&mut b2, 0, &["flashmnv3"]);
            for t in 0..220 {
                step(&mut b2, &mut layers2, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 1000, "FlashMan must abort on user hole");
        }

        // 2. PlantMan V1: hits solid enemy panels 3x with hit_mod=0 (3x20 = 60 dmg at undim, NO mercy flash),
        //    inflicts 120f Vine Bind, and deals +30 Null periodic damage every 60 undimmed ticks (2x30 = 60 -> 880 HP).
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["plantman"]);
            let mut max_flash = 0u16;
            let mut max_para = 0u16;
            let mut hp_at_undim = None;
            let mut saw_dim = false;
            for t in 0..480 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
                saw_dim |= b.is_dimmed();
                if saw_dim && !b.is_dimmed() && hp_at_undim.is_none() {
                    hp_at_undim = Some(b.objects.get(b.player(1).unwrap()).hp);
                }
                max_flash = max_flash.max(status_timer(&b, 1, saito_battle::collision::timer::FLASH));
                max_para = max_para.max(status_timer(&b, 1, saito_battle::collision::timer::PARALYZE));
            }
            assert_eq!(hp_at_undim, Some(940), "PlantMan V1 must land 3x20=60 hit dmg by undim");
            assert_eq!(
                status_timer(&b, 1, saito_battle::collision::timer::PARALYZE),
                0,
                "PlantMan V1 120f Vine Bind must finish within 480 ticks"
            );
            assert_eq!(
                b.objects.get(b.player(1).unwrap()).hp,
                880,
                "PlantMan V1 must deal 60 hit + 2x30 Vine Bind periodic dmg = 120 total (880 HP)"
            );
            assert_eq!(max_flash, 0, "PlantMan hit_mod=0 must NOT grant mercy flash i-frames");
            assert!(max_para >= 110 && max_para <= 120, "PlantMan V1 Bind/Paralyze timer ~120f (got {max_para})");
        }

        // 3. ProtoMan V1: warps & slashes when (tx-1, ty) open, aborts with 0 dmg when (tx-1, ty) is a hole.
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["protoman"]);
            for t in 0..380 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 840, "ProtoMan V1 deals 160 piercing slash dmg");

            let (mut b2, mut layers2) = new_fight();
            make_hole(&mut b2, 4, 2);
            load_hand(&mut b2, 0, &["protoman"]);
            for t in 0..380 {
                step(&mut b2, &mut layers2, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 1000, "ProtoMan must abort if landing panel is hole");
        }

        // 4. BowlMan V1: spawns pins, ball, and flying pins; damages P1; leaves 0 lingering pins.
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["bowlman"]);
            let (mut saw_pin, mut saw_ball, mut saw_fly) = (false, false, false);
            for t in 0..340 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
                saw_pin |= count_kind(&b, "navis/bowlman-pin") > 0;
                saw_ball |= count_kind(&b, "navis/bowlman-ball") > 0;
                saw_fly |= count_kind(&b, "navis/bowlman-fly-pin") > 0;
            }
            assert!(saw_pin && saw_ball && saw_fly, "BowlMan must spawn pin, ball, and flying pin entities");
            assert!(b.objects.get(b.player(1).unwrap()).hp < 1000, "BowlMan must damage opponent");
            assert_eq!(count_kind(&b, "navis/bowlman-pin"), 0, "BowlMan must leave 0 lingering pins after dimming");
        }

        // 5. MistMan V1: spawns MistMan Ghosts on valid solid front+back enemy panels (2x90=180; 0 if boxed).
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["mistman"]);
            let mut saw_ghost = false;
            for t in 0..320 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
                saw_ghost |= count_kind(&b, "navis/mistman-ghost") > 0;
            }
            assert!(saw_ghost, "MistMan must spawn mistman-ghost entities");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 820, "MistMan V1 deals 2x90=180 dmg when front & back open");

            let (mut b2, mut layers2) = new_fight();
            make_hole(&mut b2, 4, 2);
            make_hole(&mut b2, 6, 2);
            load_hand(&mut b2, 0, &["mistman"]);
            for t in 0..280 {
                step(&mut b2, &mut layers2, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 1000, "MistMan deals 0 dmg when front & back are holes");
        }

        // 6. Roll V1 & Roll V3 vs AntiRecv: sky-teleports, whips 3x FIRST, then drops RollHeart
        //    healing fixed 30/50/80 HP via raw `object_addHP` (`0x080ADA0C`, bypassing AntiRecv!).
        {
            let (mut b, mut layers) = new_fight();
            b.objects.get_mut(b.player(0).unwrap()).hp = 500;
            load_hand(&mut b, 0, &["roll"]);
            for t in 0..450 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b.is_dimmed(), "Roll V1 must finish dimming cleanly");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 940, "Roll V1 deals 3x20=60 dmg");
            assert_eq!(b.objects.get(b.player(0).unwrap()).hp, 530, "Roll V1 heals 30 HP after attacking");

            // Roll V3 vs opponent's AntiRecv: in BN3 (`0x080D825C -> 0x080ADA0C`), RollHeart calls
            // raw `object_addHP` so Roll heals 500 -> 580 and leaves opponent's AntiRecv armed!
            let (mut b2, mut layers2) = new_fight();
            b2.objects.get_mut(b2.player(0).unwrap()).hp = 500;
            load_hand(&mut b2, 1, &["antirecv"]);
            load_hand(&mut b2, 0, &["rollv3", "recov80"]);
            for t in 0..140 {
                step(&mut b2, &mut layers2, 0, if t == 2 { keys::A } else { 0 });
            }
            for t in 0..450 {
                step(&mut b2, &mut layers2, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b2.is_dimmed(), "Roll V3 + AntiRecv must finish dimming cleanly");
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 880, "Roll V3 hits 3x40=120");
            assert_eq!(b2.objects.get(b2.player(0).unwrap()).hp, 580, "Roll V3 raw-heals 80 HP bypassing AntiRecv");
            assert!(
                b2.objects.get(b2.player(0).unwrap()).flags & obj_flags::VISIBLE != 0,
                "Roll V3 must restore MegaMan visibility"
            );
            // Opponent's AntiRecv remained armed and punishes a subsequent Recov80 chip!
            for t in 0..180 {
                step(&mut b2, &mut layers2, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b2.objects.get(b2.player(0).unwrap()).hp, 420, "Armed AntiRecv punishes Recov80 for 160 dmg");
        }

        // 7. GutsMan V1: spawns 3 GutsWave shockwaves cracking panels and stopping at holes.
        {
            let (mut b, mut layers) = new_fight();
            make_hole(&mut b, 4, 2);
            load_hand(&mut b, 0, &["gutsman"]);
            let mut saw_wave = false;
            let mut max_simultaneous_waves = 0usize;
            for t in 0..450 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
                let n = count_kind(&b, "navis/gutsman-wave");
                saw_wave |= n > 0;
                max_simultaneous_waves = max_simultaneous_waves.max(n);
                for r in b.objects.in_order() {
                    if saito_match::ids::local(&content.defs.kind(b.objects.get(r).kind).key) == "navis/gutsman-wave" {
                        let spr = b.objects.sprite(r);
                        assert_eq!(
                            spr.look.shadow,
                            saito_battle::object::sprite::Shadow::WithSprite,
                            "GutsWave must use Shadow::WithSprite so 32x32 wave body is not stripped"
                        );
                        assert!(spr.look.hflip, "Side-0 GutsWave must hflip `10-00` to face right");
                        assert_eq!(b.objects.get(r).anim, 0, "GutsWave must play 28f `10-00` anim 0");
                    }
                }
            }
            assert!(saw_wave, "GutsMan must spawn gutsman-wave shockwaves");
            assert!(
                max_simultaneous_waves >= 4,
                "GutsWave must form overlapping multi-panel wave trains (max={max_simultaneous_waves})"
            );
            assert!(!b.is_dimmed(), "GutsMan must exit dimming cleanly");
            assert_eq!(b.field.panel(3, 2).unwrap().kind, cracked, "GutsWave must crack panels before hole");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 1000, "Center GutsWave must stop on broken hole (4,2)");
        }

        // 8. BeastMan V1: 3 continuous claw/head sweeps converge on fixed focal (x+3, y) = (5, 2) -> 3x40=120;
        //    claws keep 32x32 body (`WithSprite`), Claw 2 vflips, Head uses `Ground` shadow, A/B mash deals bonus hits!
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 1, &["antiswrd"]);
            load_hand(&mut b, 0, &["beastman"]);
            for t in 0..140 {
                step(&mut b, &mut layers, 0, if t == 2 { keys::A } else { 0 });
            }
            let mut saw_claw = false;
            let mut saw_vflip_claw = false;
            let mut saw_head = false;
            let mut saw_afterimage = false;
            for t in 0..340 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
                saw_claw |= count_kind(&b, "navis/beastman-claw") > 0;
                for r in b.objects.in_order() {
                    let o = b.objects.get(r);
                    if matches!(o.vars, saito_battle::kinds::Vars::Afterimage(_)) {
                        saw_afterimage = true;
                    }
                    if saito_match::ids::local(&content.defs.kind(o.kind).key) == "navis/beastman-claw" {
                        let look = &b.objects.sprite(r).look;
                        if o.anim == 9 {
                            assert_eq!(
                                look.shadow,
                                saito_battle::object::sprite::Shadow::WithSprite,
                                "BeastClaw anim 9 must use Shadow::WithSprite so 32x32 claw is visible"
                            );
                            if look.vflip {
                                saw_vflip_claw = true;
                            }
                        } else if o.anim == 8 {
                            assert_eq!(
                                look.shadow,
                                saito_battle::object::sprite::Shadow::Ground,
                                "BeastClaw flying head anim 8 must use Shadow::Ground"
                            );
                            saw_head = true;
                        }
                    }
                }
            }
            assert!(saw_claw, "BeastMan must spawn beastman-claw sweeps");
            assert!(saw_vflip_claw, "BeastMan Strike 2 must vertically flip `08-01` anim 9");
            assert!(saw_head, "BeastMan Strike 3 must launch flying head `08-01` anim 8");
            assert!(saw_afterimage, "BeastMan strikes must leave blinking 0x814A afterimages");
            assert!(!b.is_dimmed(), "BeastMan must exit dimming cleanly");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 880, "BeastMan V1 deals 3x40=120 at focal (5,2)");
            assert_eq!(b.objects.get(b.player(0).unwrap()).hp, 1000, "BeastMan is non-sword and must NOT trigger AntiSwrd");

            // Mashing A while dimmed grants extra BeastMan hits (`0x080D984E..0x080D9860`)!
            let (mut bm, mut lm) = new_fight();
            load_hand(&mut bm, 0, &["beastman"]);
            for t in 0..340 {
                let p0 = if t == 2 || (t >= 150 && t % 2 == 0) { keys::A } else { 0 };
                step(&mut bm, &mut lm, p0, 0);
            }
            assert!(
                bm.objects.get(bm.player(1).unwrap()).hp < 880,
                "BeastMan A-mashing must land extra hits beyond 3x40=120 (got hp={})",
                bm.objects.get(bm.player(1).unwrap()).hp
            );
        }

        // 9. BubblMan V1: fires fixed 6 shots (NO low-HP scaling!) down MegaMan's row.
        {
            let (mut b, mut layers) = new_fight();
            b.objects.get_mut(b.player(0).unwrap()).hp = 100; // 10% HP: must STILL fire exactly 6 shots!
            load_hand(&mut b, 0, &["bubblman"]);
            let mut saw_shot = false;
            for t in 0..320 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
                saw_shot |= count_kind(&b, "navis/bubblman-shot") > 0;
            }
            assert!(saw_shot, "BubblMan must fire bubblman-shot projectiles");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 880, "BubblMan V1 deals fixed 6x20=120 dmg even at 10% HP");
        }

        // 10. DesrtMan V1: spawns 2 desert fists converting traversed solid panels to sand.
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["desrtman"]);
            let mut saw_fist = false;
            for t in 0..300 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
                saw_fist |= count_kind(&b, "navis/desrtman-fist") > 0;
            }
            assert!(saw_fist, "DesrtMan must spawn desrtman-fist entities");
            assert_eq!(b.field.panel(4, 1).unwrap().kind, sand, "DesrtMan top fist must convert (4,1) to sand");
            assert_eq!(b.field.panel(4, 3).unwrap().kind, sand, "DesrtMan bottom fist must convert (4,3) to sand");
        }

        // 11. FlamMan V1: spawns fire pillars advancing along row and stopping at holes.
        {
            let (mut b, mut layers) = new_fight();
            make_hole(&mut b, 4, 2);
            load_hand(&mut b, 0, &["flamman"]);
            let mut saw_pillar = false;
            for t in 0..340 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
                saw_pillar |= count_kind(&b, "navis/flamman-pillar") > 0;
            }
            assert!(saw_pillar, "FlamMan must spawn flamman-pillar");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 1000, "FlamMan trail must stop at hole (4,2)");
        }

        // 12. DrillMan V1: runs all 3 phases (horizontal drills, vertical cracking drills, falling boulders).
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["drillman"]);
            let (mut saw_h, mut saw_v, mut saw_b) = (false, false, false);
            for t in 0..320 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
                saw_h |= count_kind(&b, "navis/drillman-horiz") > 0;
                saw_v |= count_kind(&b, "navis/drillman-vert") > 0;
                saw_b |= count_kind(&b, "navis/drillman-boulder") > 0;
            }
            assert!(saw_h && saw_v && saw_b, "DrillMan must execute all 3 phases (horiz, vert, boulder)");
            assert!(b.objects.get(b.player(1).unwrap()).hp < 1000, "DrillMan must damage opponent");
        }

        // 13. MetalMan V1: interactive A+Right aim shifts smash onto P1 (5,2), cracking occupied panel + dealing 100 dmg!
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["metalman"]);
            let mut aim_ticks = 0u32;
            for t in 0..340 {
                let metal_visible = b.objects.in_order().into_iter().any(|r| {
                    let o = b.objects.get(r);
                    saito_match::ids::local(&content.defs.kind(o.kind).key) == "navis/metalman-controller"
                        && (o.flags & obj_flags::VISIBLE != 0)
                });
                if metal_visible {
                    aim_ticks += 1;
                }
                // ROM 0x080BE3E2 starts reticle at user's `(2, 2)`; two rising-edge taps of A+RIGHT shift `2 -> 3 -> 4` -> smash `(5, 2)`!
                let p0 = if t == 2 {
                    keys::A
                } else if aim_ticks == 2 || aim_ticks == 6 {
                    keys::A | keys::RIGHT
                } else if (3..=5).contains(&aim_ticks) {
                    keys::A
                } else {
                    0
                };
                step(&mut b, &mut layers, p0, 0);
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 900, "MetalMan V1 aimed smash deals 100 dmg to P1");
            assert_eq!(b.field.panel(5, 2).unwrap().kind, cracked, "MetalMan smash cracks occupied panel (5,2)");
        }

        // 14. KingMan V1: fizzles with 0 dmg when (5,2) is occupied by P1; hits via CheckMate when P1 moves to (5,1)!
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["kingman"]);
            for t in 0..300 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 1000, "KingMan must fizzle when (5,2) is occupied");

            let (mut b2, mut layers2) = new_fight();
            load_hand(&mut b2, 0, &["kingman"]);
            for t in 0..340 {
                // P1 steps UP from (5,2) to (5,1) first, then P0 casts KingMan onto open (5,2)!
                step(&mut b2, &mut layers2, if t == 24 { keys::A } else { 0 }, if (2..10).contains(&t) { keys::UP } else { 0 });
            }
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 860, "KingMan V1 CheckMate wave deals 140 dmg to adjacent P1");
        }

        // 15. DarkMan V1: spawns dimmed bat swarm (16 bats) + post-dim 1-HP DarkHole obstacle on (3,2).
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["darkman"]);
            let (mut saw_swarm, mut saw_bat, mut saw_hole) = (false, false, false);
            for t in 0..540 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
                saw_swarm |= count_kind(&b, "navis/darkman-swarm") > 0;
                saw_bat |= count_kind(&b, "navis/darkman-bat") > 0;
                if !b.is_dimmed() {
                    if let Some(hr) = b.objects.in_order().into_iter().find(|&r| {
                        saito_match::ids::local(&content.defs.kind(b.objects.get(r).kind).key) == "navis/darkman-hole"
                    }) {
                        if b.objects.get(hr).max_hp > 0 {
                            assert_eq!(b.objects.get(hr).max_hp, 1, "DarkMan's DarkHole has 1 HP");
                            saw_hole = true;
                        }
                    }
                }
            }
            assert!(saw_swarm && saw_bat && saw_hole, "DarkMan must spawn bat swarm, bats, and 1-HP DarkHole");
        }

        // 16. JapanMan V1: undefended P1 at (5,2) takes 40 dmg per finisher hit, AND AntiSwrd counters JapanMan's row-0x2B slash (A6BE 0x080D3C98 / 0x080B5160)!
        {
            let (mut b0, mut l0) = new_fight();
            load_hand(&mut b0, 0, &["japanman"]);
            for t in 0..360 {
                step(&mut b0, &mut l0, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b0.objects.get(b0.player(1).unwrap()).hp, 960, "JapanMan V1 finisher deals 40 dmg to undefended P1 at (5,2)");

            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 1, &["antiswrd"]);
            load_hand(&mut b, 0, &["japanman"]);
            for t in 0..140 {
                step(&mut b, &mut layers, 0, if t == 2 { keys::A } else { 0 });
            }
            for t in 0..460 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 1000, "AntiSwrd must trigger on JapanMan V1 slash (A6BE 0x080B5160, sword_spares=0)");
            assert!(b.objects.get(b.player(0).unwrap()).hp < 1000, "AntiSwrd SonicBoom counter must damage P0");
        }

        // 17. Punk: PvP WrstBand default Sine-Wave Roll (360) and B+Left Giant Ball (400)!
        {
            // PvP WrstBand default Sine-Wave Roll -> 360 dmg
            let (mut b1, mut l1) = new_fight();
            load_hand(&mut b1, 0, &["punk"]);
            for t in 0..300 {
                step(&mut b1, &mut l1, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b1.objects.get(b1.player(1).unwrap()).hp, 640, "Punk PvP WrstBand default Sine-Wave Roll deals 360 dmg");

            // Low-HP (<= 25%) Sine-Wave Roll -> 360 dmg
            let (mut b2, mut l2) = new_fight();
            b2.objects.get_mut(b2.player(0).unwrap()).hp = 200;
            load_hand(&mut b2, 0, &["punk"]);
            for t in 0..300 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 640, "Punk low-HP Sine-Wave Roll deals 360 dmg");

            // Command input B+Left -> Giant Ball (400 dmg)
            let (mut b3, mut l3) = new_fight();
            load_hand(&mut b3, 0, &["punk"]);
            let mut saw_ball = false;
            for t in 0..300 {
                let punk_visible = b3.objects.in_order().into_iter().any(|r| {
                    let o = b3.objects.get(r);
                    saito_match::ids::local(&content.defs.kind(o.kind).key) == "navis/punk-controller"
                        && (o.flags & obj_flags::VISIBLE != 0)
                });
                let p0 = if t == 2 {
                    keys::A
                } else if punk_visible {
                    keys::B | keys::LEFT
                } else {
                    0
                };
                step(&mut b3, &mut l3, p0, 0);
                saw_ball |= count_kind(&b3, "navis/punk-ball") > 0;
            }
            assert!(saw_ball, "Punk B+Left command must spawn punk-ball");
            assert_eq!(b3.objects.get(b3.player(1).unwrap()).hp, 600, "Punk Giant Ball deals 400 dmg");
        }
    }

    #[test]
    fn exe3_batch3_standard_attack_chips_rom_mechanics() {
        use saito_battle::field::PanelType;
        use saito_battle::input::keys;

        let content = exe3_content();
        let compat = Compat::exe3();
        let chip_id = |name: &str| {
            content
                .defs
                .chip_by_key(&format!("exe3/{name}"))
                .or_else(|| content.defs.chip_by_key(name))
                .unwrap_or_else(|| panic!("missing chip {name}"))
        };
        let panel_of = |name: &str| {
            let idx = content
                .rules()
                .panels
                .names
                .iter()
                .position(|n| n == name)
                .unwrap_or_else(|| panic!("missing panel {name}"));
            PanelType(idx as u8)
        };
        let new_fight = || -> (Battle, saito_battle::custom::Lockstep) {
            let setup_line = build_setup_line(compat);
            let Line::Setup(setup) = parse_line(&setup_line).unwrap() else { panic!("expected setup") };
            let round_setup = setup_of(&setup, &content, compat).unwrap();
            let mut b = Battle::new(round_setup, content.clone());
            let mut layers = saito_battle::custom::Lockstep::new(&b);
            for t in 0..400 {
                let mut raw = [PlayerTick::default(); 2];
                if b.round.mode == saito_battle::battle::mode::CUSTOM {
                    if t % 8 == 0 {
                        raw[0].held = keys::START;
                        raw[1].held = keys::START;
                    } else if t % 8 == 4 {
                        raw[0].held = keys::A;
                        raw[1].held = keys::A;
                    }
                }
                let input = layers.input(&b, &raw);
                b.tick(&input, TickEvents::default());
                layers.follow(&b);
                if b.round.mode == saito_battle::battle::mode::FIGHTING
                    && b.fight.state == saito_battle::battle::fight::FIGHTING
                {
                    break;
                }
            }
            assert_eq!(b.fight.state, saito_battle::battle::fight::FIGHTING);
            (b, layers)
        };
        let load_hand = |b: &mut Battle, side: usize, chips: &[&str]| {
            let mut ids = [None; 6];
            let mut dmg = [0u16; 6];
            for (i, &name) in chips.iter().enumerate().take(5) {
                let cid = chip_id(name);
                ids[i] = Some(cid);
                dmg[i] = content.defs.chip(cid).record.damage;
            }
            b.hands[side].ids = ids;
            b.hands[side].damage = dmg;
            b.hands[side].cursor = 0;
        };
        let step = |b: &mut Battle, layers: &mut saito_battle::custom::Lockstep, p0: u16, p1: u16| {
            let raw = [
                PlayerTick { held: p0, ..Default::default() },
                PlayerTick { held: p1, ..Default::default() },
            ];
            let input = layers.input(b, &raw);
            b.tick(&input, TickEvents::default());
            layers.follow(b);
        };
        let status_timer = |b: &Battle, side: u8, idx: usize| -> u16 {
            let o = b.objects.get(b.player(side).unwrap());
            o.collision.map(|c| b.collision.get(c).status_timers[idx]).unwrap_or(0)
        };
        let count_kind = |b: &Battle, suffix: &str| -> usize {
            b.objects
                .in_order()
                .into_iter()
                .filter(|&r| saito_match::ids::local(&content.defs.kind(b.objects.get(r).kind).key) == suffix)
                .count()
        };

        let normal = panel_of("normal");
        let cracked = panel_of("cracked");
        let broken = panel_of("broken");
        let missing = panel_of("missing");
        let lava = panel_of("lava");
        let ice = panel_of("ice");
        let sand = panel_of("sand");

        let make_hole = |b: &mut Battle, x: u8, y: u8| {
            let p = b.field.panel_mut(x, y).unwrap();
            p.kind = missing;
            p.display_kind = missing;
            p.flags &= !0x10;
        };
        let set_panel = |b: &mut Battle, x: u8, y: u8, k: PanelType| {
            let p = b.field.panel_mut(x, y).unwrap();
            p.kind = k;
            p.display_kind = k;
        };

        // 1. AirShot1: traveling Null projectile, hit_mod=4 (NO flash), pushes P1 (5,2)->(6,2).
        {
            let (mut b, mut layers) = new_fight();
            load_hand(&mut b, 0, &["airshot1"]);
            let mut max_flash = 0u16;
            for t in 0..40 {
                step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
                max_flash = max_flash.max(status_timer(&b, 1, saito_battle::collision::timer::FLASH));
            }
            let p1 = b.objects.get(b.player(1).unwrap());
            assert_eq!(p1.hp, 980, "AirShot1 deals 20 dmg");
            assert_eq!(p1.panel.x, 6, "AirShot1 pushes P1 back from col 5 to col 6");
            assert_eq!(max_flash, 0, "AirShot1 hit_mod=4 must NOT grant mercy flash");
        }

        // 2. DublBomb (2x50=100), TrplBomb (3x50=150), CannBall (160 + breaks/cracks panel).
        {
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &["dublbomb"]);
            for t in 0..100 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 900, "DublBomb throws 2 wide bombs (2x50=100)");

            let (mut b2, mut l2) = new_fight();
            load_hand(&mut b2, 0, &["trplbomb"]);
            for t in 0..130 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 850, "TrplBomb throws 3 wide bombs (3x50=150)");

            let (mut b3, mut l3) = new_fight();
            load_hand(&mut b3, 0, &["cannball"]);
            for t in 0..80 {
                step(&mut b3, &mut l3, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b3.objects.get(b3.player(1).unwrap()).hp, 840, "CannBall deals 160 breaking dmg");
            assert_eq!(b3.field.panel(5, 2).unwrap().kind, cracked, "CannBall cracks occupied panel (5,2)");
        }

        // 3. AirSwrd: 3 traveling wind gusts push P1 (5,2)->(6,2) and clear Sand on spawn col (3,1) (`0x080D911A`)!
        {
            let (mut b, mut l) = new_fight();
            set_panel(&mut b, 3, 1, sand);
            load_hand(&mut b, 0, &["airswrd"]);
            let mut saw_gust = false;
            for t in 0..60 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                saw_gust |= count_kind(&b, "punch/air-gust") > 0;
            }
            assert!(saw_gust, "AirSwrd must spawn traveling punch/air-gust projectiles");
            assert_eq!(b.objects.get(b.player(1).unwrap()).panel.x, 6, "AirSwrd gust pushes P1 to back col 6");
            assert_eq!(b.field.panel(3, 1).unwrap().kind, normal, "AirSwrd gust clears Sand panel on (3,1) back to Normal");
        }

        // 4. GutPunch Hold-A Rocket Fist command + DashAtk intangible dash + Hammer no panel crack.
        {
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &["gutpunch"]);
            let mut saw_fist = false;
            for t in 0..80 {
                let p0 = if (2..=4).contains(&t) {
                    keys::A | keys::DOWN
                } else if (5..=7).contains(&t) {
                    keys::A | keys::DOWN | keys::RIGHT
                } else if (8..=11).contains(&t) {
                    keys::A | keys::RIGHT
                } else {
                    0
                };
                step(&mut b, &mut l, p0, 0);
                saw_fist |= count_kind(&b, "punch/guts-fist") > 0;
            }
            assert!(saw_fist, "GutPunch Hold-A Down->Fwd command must fire punch/guts-fist");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 920, "GutPunch rocket fist reaches P1 for 80 dmg");

            let (mut b2, mut l2) = new_fight();
            load_hand(&mut b2, 0, &["dashatk"]);
            for t in 0..90 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 910, "DashAtk deals 90 dmg across row");
            assert_eq!(b2.objects.get(b2.player(0).unwrap()).panel.x, 2, "DashAtk returns P0 to origin col 2");

            let (mut b3, mut l3) = new_fight();
            load_hand(&mut b3, 0, &["hammer"]);
            for t in 0..60 {
                step(&mut b3, &mut l3, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b3.field.panel(3, 2).unwrap().kind, normal, "Hammer must NOT crack panel (3,2)");
        }

        // 5. BigWave (1 single row cracking panels!), RedWave (NO lava!), MudWave (NO break, hit_mod=1!).
        {
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &["bigwave"]);
            for t in 0..80 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 810, "BigWave deals 190 dmg on row 2");
            assert_eq!(b.field.panel(3, 2).unwrap().kind, cracked, "BigWave cracks row 2 panel (3,2)");
            assert_eq!(b.field.panel(3, 1).unwrap().kind, normal, "BigWave is 1-row ONLY (row 1 untouched)");
            assert_eq!(b.field.panel(3, 3).unwrap().kind, normal, "BigWave is 1-row ONLY (row 3 untouched)");

            let (mut b2, mut l2) = new_fight();
            load_hand(&mut b2, 0, &["redwave"]);
            for t in 0..100 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 910, "RedWave deals 90 Fire dmg");
            for y in 1..=3 {
                for x in 1..=6 {
                    assert_ne!(b2.field.panel(x, y).unwrap().kind, lava, "RedWave must NEVER create Lava panels");
                }
            }

            let (mut b3, mut l3) = new_fight();
            load_hand(&mut b3, 0, &["mudwave"]);
            let mut max_flash = 0u16;
            for t in 0..100 {
                step(&mut b3, &mut l3, if t == 2 { keys::A } else { 0 }, 0);
                max_flash = max_flash.max(status_timer(&b3, 1, saito_battle::collision::timer::FLASH));
            }
            assert_eq!(b3.objects.get(b3.player(1).unwrap()).hp, 900, "MudWave deals 100 Wood dmg");
            assert_eq!(max_flash, 0, "MudWave hit_mod=1 must NOT grant mercy flash");
            assert_eq!(b3.field.panel(3, 2).unwrap().kind, normal, "MudWave must NEVER break panels");
        }

        // 6. PanlOut3: aborts ALL 3 panels if center panel `(3, 2)` is a missing hole!
        {
            let (mut b, mut l) = new_fight();
            make_hole(&mut b, 3, 2);
            load_hand(&mut b, 0, &["panlout3"]);
            for t in 0..60 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.field.panel(3, 1).unwrap().kind, normal, "PanlOut3 must abort (3,1) if center (3,2) is hole");
            assert_eq!(b.field.panel(3, 3).unwrap().kind, normal, "PanlOut3 must abort (3,3) if center (3,2) is hole");
        }

        // 7. VarSwrd: 6th sequence ElemSonic (A+B, A, A+B, Left, Down, Up) lands all 4 waves (800 dmg vs Aqua P1)!
        {
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &["varswrd"]);
            let seq = [
                keys::A | keys::B,
                keys::A,
                keys::A | keys::B,
                keys::A | keys::LEFT,
                keys::A | keys::DOWN,
                keys::A | keys::UP,
                keys::A,
            ];
            for t in 0..110 {
                let p0 = if t == 2 {
                    keys::A
                } else if t >= 3 && (t - 3) < seq.len() {
                    seq[t - 3]
                } else {
                    0
                };
                step(&mut b, &mut l, p0, 0);
            }
            // Fire(160) + Aqua(160) + Elec(160*2=320 vs Aqua) + Wood(160) = 800 dmg -> 200 HP!
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 200, "VarSwrd 6th cmd ElemSonic lands 4 waves (800 dmg vs Aqua)");
        }

        // 8. ZapRing1 (hit_mod=0 + Paralyze) + Tornado Sand Combo (16x20=320 Plus, NO flash!).
        {
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &["zapring1"]);
            let (mut max_flash, mut max_para) = (0u16, 0u16);
            for t in 0..60 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                max_flash = max_flash.max(status_timer(&b, 1, saito_battle::collision::timer::FLASH));
                max_para = max_para.max(status_timer(&b, 1, saito_battle::collision::timer::PARALYZE));
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 960, "ZapRing1 deals 20x2=40 (Elec vs Aqua)");
            assert_eq!(max_flash, 0, "ZapRing1 hit_mod=0 must NOT grant mercy flash");
            assert!(max_para > 0, "ZapRing1 must paralyze opponent");

            // A6BE 0x080DD75E: BN3 Tornado on Sand deals 16x20=320 on that single 1x1 panel (NO BN5/6 Plus expansion!).
            let (mut b2, mut l2) = new_fight();
            set_panel(&mut b2, 4, 2, sand);
            load_hand(&mut b2, 0, &["tornado"]);
            for t in 0..80 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 1000, "BN3 Tornado on Sand (4,2) stays 1x1 and must NOT hit P1 at (5,2)");

            let (mut b3, mut l3) = new_fight();
            set_panel(&mut b3, 4, 2, sand);
            for t in 0..10 {
                step(&mut b3, &mut l3, 0, if t == 2 { keys::RIGHT } else { 0 });
            }
            assert_eq!(b3.objects.get(b3.player(1).unwrap()).panel.x, 4, "P1 must step onto (4,2) Sand");
            load_hand(&mut b3, 0, &["tornado"]);
            let mut max_flash3 = 0u16;
            for t in 0..80 {
                step(&mut b3, &mut l3, if t == 2 { keys::A } else { 0 }, 0);
                max_flash3 = max_flash3.max(status_timer(&b3, 1, saito_battle::collision::timer::FLASH));
            }
            assert_eq!(b3.objects.get(b3.player(1).unwrap()).hp, 680, "Tornado on Sand (4,2) hits 1x1 for 16x20=320");
            assert_eq!(max_flash3, 0, "Tornado hit_mod=1 on ALL hits must NOT grant mercy flash");
        }

        // 9. Yo-Yo1 (3 tip hits = 120 dmg, NO mercy flash!) + NoBeam1 strict behind check (0 dmg dud when empty!).
        {
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &["yo-yo1"]);
            let mut max_flash = 0u16;
            for t in 0..90 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                max_flash = max_flash.max(status_timer(&b, 1, saito_battle::collision::timer::FLASH));
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 880, "Yo-Yo1 deals exactly 3x40=120 dmg at tip (5,2)");
            assert_eq!(max_flash, 0, "Yo-Yo1 hit_mod=1 on ALL hits must NOT grant mercy flash");

            let (mut b2, mut l2) = new_fight();
            load_hand(&mut b2, 0, &["nobeam1"]);
            for t in 0..60 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 1000, "NoBeam1 must DUD (0 dmg) when panel behind is empty");
        }

        // 10. IceWave3 (single oscillating wave, NEVER freezes panels!) + Arrow1 (single diagonal arrow).
        {
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &["icewave3"]);
            let mut max_count = 0usize;
            for t in 0..80 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                max_count = max_count.max(count_kind(&b, "magnum/icewave"));
            }
            assert_eq!(max_count, 1, "IceWave3 spawns 1 SINGLE oscillating wave (NOT 3!)");
            for y in 1..=3 {
                for x in 1..=6 {
                    assert_ne!(b.field.panel(x, y).unwrap().kind, ice, "IceWave3 must NEVER create Ice panels");
                }
            }

            let (mut b2, mut l2) = new_fight();
            load_hand(&mut b2, 0, &["arrow3"]);
            let mut max_arrows = 0usize;
            for t in 0..80 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
                max_arrows = max_arrows.max(count_kind(&b2, "magnum/arrow"));
            }
            assert_eq!(max_arrows, 1, "Arrow3 spawns 1 SINGLE diagonal-turning arrow (NOT 3!)");
        }

        // 11. Magnum3 (vertical col R->L, exits dimming cleanly, breaks unoccupied panels only).
        {
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &["magnum3"]);
            for t in 0..420 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b.is_dimmed(), "Magnum3 must finish dimming cleanly");
            // Occupied panel (5,2) must NEVER be broken by Magnum!
            assert_ne!(b.field.panel(5, 2).unwrap().kind, broken, "Magnum3 must NOT break occupied panel (5,2)");
        }

        // 12. GrabBack (NO panel reclaim!), Panic (whiffs when not confused), LavaCan1 (absorbs own Lava),
        //     IceBall (sets ice, NO freeze status!), Geyser (hole precondition!), FireRatn (200 HP), RockArm1 (wave)!
        {
            // GrabBack: 2 stolen home panels -> 2x40=80 dmg AND panels stay enemy alliance!
            let (mut b, mut l) = new_fight();
            b.field.panel_mut(3, 1).unwrap().alliance = 1;
            b.field.panel_mut(3, 2).unwrap().alliance = 1;
            load_hand(&mut b, 0, &["grabback"]);
            for t in 0..180 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 920, "GrabBack deals 2x40=80 for 2 stolen panels");
            assert_eq!(b.field.panel(3, 1).unwrap().alliance, 1, "GrabBack must NOT reclaim stolen panels");

            // Panic: whiffs when user is NOT confused!
            let (mut b2, mut l2) = new_fight();
            load_hand(&mut b2, 0, &["panic"]);
            let mut max_conf = 0u16;
            for t in 0..40 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
                max_conf = max_conf.max(status_timer(&b2, 1, saito_battle::collision::timer::CONFUSE));
            }
            assert_eq!(max_conf, 0, "Panic must whiff when user is not Confused");

            // LavaCan1: consumes 2 own-side Lava panels (+20 dmg -> 110 dmg), reverts them to Normal!
            let (mut b3, mut l3) = new_fight();
            set_panel(&mut b3, 1, 1, lava);
            set_panel(&mut b3, 1, 3, lava);
            load_hand(&mut b3, 0, &["lavacan1"]);
            for t in 0..60 {
                step(&mut b3, &mut l3, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b3.objects.get(b3.player(1).unwrap()).hp, 890, "LavaCan1 + 2 Lava panels = 110 dmg");
            assert_eq!(b3.field.panel(1, 1).unwrap().kind, normal, "LavaCan1 consumes own Lava (1,1)");
            assert_eq!(b3.field.panel(5, 2).unwrap().kind, normal, "LavaCan1 must NOT create Lava on enemy");

            // IceBall: converts (5,2) to ice, deals 120 Aqua, does NOT directly inflict Freeze!
            let (mut b4, mut l4) = new_fight();
            load_hand(&mut b4, 0, &["iceball"]);
            let mut max_frz = 0u16;
            for t in 0..60 {
                step(&mut b4, &mut l4, if t == 2 { keys::A } else { 0 }, 0);
                max_frz = max_frz.max(status_timer(&b4, 1, saito_battle::collision::timer::FREEZE));
            }
            assert_eq!(b4.objects.get(b4.player(1).unwrap()).hp, 880, "IceBall deals 120 Aqua dmg");
            assert_eq!(b4.field.panel(5, 2).unwrap().kind, ice, "IceBall converts (5,2) to Ice");
            assert_eq!(max_frz, 0, "IceBall must NOT directly inflict Freeze status");

            // Geyser: fizzles on solid (5,2); erupts for 200 Aqua when (5,2) is a missing hole!
            let (mut b5, mut l5) = new_fight();
            load_hand(&mut b5, 0, &["geyser"]);
            for t in 0..60 {
                step(&mut b5, &mut l5, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b5.objects.get(b5.player(1).unwrap()).hp, 1000, "Geyser must FIZZLE when landing panel is solid");

            let (mut b6, mut l6) = new_fight();
            make_hole(&mut b6, 5, 2);
            load_hand(&mut b6, 0, &["geyser"]);
            for t in 0..120 {
                // Move P1 to adjacent (5,1) first, then P0 throws Geyser into hole (5,2)!
                step(&mut b6, &mut l6, if t == 20 { keys::A } else { 0 }, if (2..10).contains(&t) { keys::UP } else { 0 });
            }
            assert_eq!(b6.objects.get(b6.player(1).unwrap()).hp, 800, "Geyser landing in Hole (5,2) erupts for 200 Aqua");

            // FireRatn (200 HP stationary obstacle) + RockArm1 (NEVER breaks landing panel (3,2); shockwave hits P1 for 100!).
            let (mut b7, mut l7) = new_fight();
            load_hand(&mut b7, 0, &["fireratn"]);
            for t in 0..30 {
                step(&mut b7, &mut l7, if t == 2 { keys::A } else { 0 }, 0);
            }
            let rat = b7
                .objects
                .in_order()
                .into_iter()
                .map(|r| b7.objects.get(r))
                .find(|o| saito_match::ids::local(&content.defs.kind(o.kind).key) == "fireratn/fireratn-obstacle")
                .expect("FireRatn 200-HP obstacle must spawn");
            assert_eq!(rat.max_hp, 200, "FireRatn obstacle has 200 HP");

            let (mut b8, mut l8) = new_fight();
            load_hand(&mut b8, 0, &["rockarm1"]);
            for t in 0..80 {
                step(&mut b8, &mut l8, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b8.field.panel(3, 2).unwrap().kind, normal, "RockArm1 must NOT break landing panel (3,2) (A6BE 0x080F9BC0)");
            assert_eq!(b8.objects.get(b8.player(1).unwrap()).hp, 900, "RockArm1 shockwave hits P1 for 100 dmg");
        }
    }

    #[test]
    fn exe3_batch4_mega_giga_pa_and_virus_rom_mechanics() {
        use saito_battle::field::PanelType;
        use saito_battle::input::keys;
        use saito_battle::object::flags as obj_flags;

        let content = exe3_content();
        let compat = Compat::exe3();
        let chip_id = |name: &str| {
            content
                .defs
                .chip_by_key(&format!("exe3/{name}"))
                .or_else(|| content.defs.chip_by_key(name))
                .unwrap_or_else(|| panic!("missing chip {name}"))
        };
        let panel_of = |name: &str| {
            let idx = content
                .rules()
                .panels
                .names
                .iter()
                .position(|n| n == name)
                .unwrap_or_else(|| panic!("missing panel {name}"));
            PanelType(idx as u8)
        };
        let missing = panel_of("missing");
        let cracked = panel_of("cracked");
        let broken = panel_of("broken");

        let new_fight = || -> (Battle, saito_battle::custom::Lockstep) {
            let setup_line = build_setup_line(compat);
            let Line::Setup(setup) = parse_line(&setup_line).unwrap() else { panic!("expected setup") };
            let round_setup = setup_of(&setup, &content, compat).unwrap();
            let mut b = Battle::new(round_setup, content.clone());
            let mut layers = saito_battle::custom::Lockstep::new(&b);
            for t in 0..400 {
                let mut raw = [PlayerTick::default(); 2];
                if b.round.mode == saito_battle::battle::mode::CUSTOM {
                    if t % 8 == 0 {
                        raw[0].held = keys::START;
                        raw[1].held = keys::START;
                    } else if t % 8 == 4 {
                        raw[0].held = keys::A;
                        raw[1].held = keys::A;
                    }
                }
                let input = layers.input(&b, &raw);
                b.tick(&input, TickEvents::default());
                layers.follow(&b);
                if b.round.mode == saito_battle::battle::mode::FIGHTING
                    && b.fight.state == saito_battle::battle::fight::FIGHTING
                {
                    break;
                }
            }
            assert_eq!(b.fight.state, saito_battle::battle::fight::FIGHTING);
            (b, layers)
        };

        let load_hand = |b: &mut Battle, side: usize, chips: &[&str]| {
            let mut ids = [None; 6];
            let mut dmg = [0u16; 6];
            for (i, &name) in chips.iter().enumerate().take(5) {
                let cid = chip_id(name);
                ids[i] = Some(cid);
                dmg[i] = content.defs.chip(cid).record.damage;
            }
            b.hands[side].ids = ids;
            b.hands[side].damage = dmg;
            b.hands[side].attack_bonus = [0; 6];
            b.hands[side].charge_bonus = [0; 6];
            b.hands[side].cursor = 0;
        };

        let step = |b: &mut Battle, layers: &mut saito_battle::custom::Lockstep, p0_keys: u16, p1_keys: u16| {
            let raw = [
                PlayerTick { held: p0_keys, ..Default::default() },
                PlayerTick { held: p1_keys, ..Default::default() },
            ];
            let input = layers.input(b, &raw);
            b.tick(&input, TickEvents::default());
            layers.follow(b);
        };

        let make_hole = |b: &mut Battle, x: usize, y: usize| {
            if let Some(p) = b.field.panel_mut(x as u8, y as u8) {
                p.kind = missing;
                p.display_kind = missing;
                p.flags &= !0x10;
            }
        };

        // 1. Guardian: retaliation deals Elec element (2x vs P1 AquaCustom = 400 dmg)!
        {
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &["guardian"]);
            load_hand(&mut b, 1, &["cannon"]);
            for t in 0..380 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, if t == 140 { keys::A } else { 0 });
            }
            assert!(!b.is_dimmed());
            assert_eq!(
                b.objects.get(b.player(1).unwrap()).hp,
                600,
                "Guardian retaliation must be Elec element (200 * 2x vs AquaCustom = 400 dmg)"
            );
        }

        // 2. ZeusHamr: solid ahead hits BOTH sides via normal collision (Barr200 absorbs P0 self-hit!);
        //    hole ahead -> NO earthquake (P0 takes 0 dmg)!
        {
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &["barr200", "zeushamr"]);
            for t in 0..80 {
                step(&mut b, &mut l, if t == 2 || t == 25 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.objects.get(b.player(0).unwrap()).hp, 1000, "Barr200 must absorb ZeusHamr self-hit via normal collision");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 750, "ZeusHamr deals 250 breaking to grounded opponent");

            let (mut b2, mut l2) = new_fight();
            make_hole(&mut b2, 3, 2);
            load_hand(&mut b2, 0, &["zeushamr"]);
            for t in 0..60 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b2.objects.get(b2.player(0).unwrap()).hp, 1000, "ZeusHamr over hole must NOT earthquake self");
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 1000, "ZeusHamr over hole must NOT earthquake distant opponent");
        }

        // 3. GodStone & OldWood: strict unoccupied hole at (x+facing, y); fizzle on solid, summon on hole!
        {
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &["godstone"]);
            for t in 0..160 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            let has_gs = b.objects.in_order().into_iter().any(|r| {
                saito_match::ids::local(&content.defs.kind(b.objects.get(r).kind).key) == "mega/godstone-statue"
            });
            assert!(!has_gs, "GodStone must fizzle when (x+facing,y) is solid");

            let (mut b2, mut l2) = new_fight();
            make_hole(&mut b2, 3, 2);
            load_hand(&mut b2, 0, &["oldwood"]);
            let mut saw_ow = false;
            for t in 0..420 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
                if b2.objects.in_order().into_iter().any(|r| {
                    saito_match::ids::local(&content.defs.kind(b2.objects.get(r).kind).key) == "mega/oldwood-statue"
                }) {
                    saw_ow = true;
                }
            }
            assert!(saw_ow, "OldWood must summon on empty front hole (3,2)");
            assert!(b2.objects.get(b2.player(1).unwrap()).hp < 1000, "OldWood spikes must hit opponent");
        }

        // 4. Poltrgst (throws enemy-side RockCube for 150!) & Jealousy (destroys opponent hand!).
        {
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 1, &["rockcube"]);
            load_hand(&mut b, 0, &["poltrgst"]);
            for t in 0..380 {
                step(&mut b, &mut l, if t == 180 { keys::A } else { 0 }, if t == 2 { keys::A } else { 0 });
            }
            assert!(!b.is_dimmed());
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 850, "Poltrgst must throw opponent's RockCube for 150 dmg");

            let (mut b2, mut l2) = new_fight();
            load_hand(&mut b2, 0, &["jealousy"]);
            load_hand(&mut b2, 1, &["cannon", "sword", "recov10"]);
            for t in 0..220 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b2.is_dimmed());
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 700, "Jealousy deals 3x100 = 300 dmg for 3 chips");
            assert!(b2.hands[1].ids[..5].iter().all(|c| c.is_none()), "Jealousy must DESTROY opponent's hand chips!");
        }

        // 5. Elemental Style-gating + WatrLine (AquaCustom P1) front-hole check & panel cracking!
        {
            // P0 is HeatGuts: WatrLine must fizzle!
            let (mut b, mut l) = new_fight();
            make_hole(&mut b, 3, 2);
            load_hand(&mut b, 0, &["watrline"]);
            for t in 0..80 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 1000, "WatrLine must fizzle for HeatGuts P0");

            // P1 is AquaCustom: WatrLine with empty hole ahead at (4,2) sends wave cracking solid panels & deals 2x vs HeatGuts (360)!
            let (mut b2, mut l2) = new_fight();
            make_hole(&mut b2, 4, 2);
            load_hand(&mut b2, 1, &["watrline"]);
            for t in 0..80 {
                step(&mut b2, &mut l2, 0, if t == 2 { keys::A } else { 0 });
            }
            assert_eq!(b2.objects.get(b2.player(0).unwrap()).hp, 640, "AquaCustom WatrLine deals 180*2x = 360 to HeatGuts P0");
            assert_eq!(b2.field.panel(3, 2).unwrap().kind, cracked, "WatrLine cracks solid panels along its path");
        }

        // 6. Dark Giga requirement (DarkAura / Bass fizzle without DarkHole; BassGS works without DarkHole!).
        {
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &["darkaura", "bass"]);
            let mut saw_dim = false;
            for t in 0..80 {
                step(&mut b, &mut l, if t == 2 || t == 30 { keys::A } else { 0 }, 0);
                if b.is_dimmed() {
                    saw_dim = true;
                }
            }
            assert!(!saw_dim, "Bass must fizzle non-dimmed without DarkHole/DarkLicense");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 1000, "Bass must deal 0 dmg without DarkHole/DarkLicense");
            let p0_coll = b.collision.get(b.objects.get(b.player(0).unwrap()).collision.unwrap());
            assert_eq!(p0_coll.barrier, 0, "DarkAura must fizzle without DarkHole/DarkLicense");

            // BassGS: works WITHOUT DarkHole, hides MegaMan, deals 700 in 8-panel diamond (P0 at (2,2), P1 at (5,2) -> dx=+3, dy=0)!
            let (mut b2, mut l2) = new_fight();
            load_hand(&mut b2, 0, &["bassgs"]);
            let mut saw_hidden = false;
            for t in 0..460 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
                if b2.objects.get(b2.player(0).unwrap()).flags & obj_flags::VISIBLE == 0 {
                    saw_hidden = true;
                }
            }
            assert!(saw_hidden, "BassGS must hide MegaMan while Bass is summoned");
            assert!(!b2.is_dimmed());
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 300, "BassGS deals 700 Null without DarkHole");
        }

        // 7. NavRcycl: fizzles non-dimmed when empty; ignores non-Navi Mega; replays opponent P1's Navi globally!
        {
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &["navrcycl"]);
            let mut saw_dim = false;
            for t in 0..60 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                if b.is_dimmed() {
                    saw_dim = true;
                }
            }
            assert!(!saw_dim, "NavRcycl must fizzle non-dimmed when no Navi chip has been used");

            // P1 uses ProtoMan -> P0 uses NavRcycl -> replays ProtoMan back against P1!
            let (mut b2, mut l2) = new_fight();
            load_hand(&mut b2, 1, &["protoman"]);
            load_hand(&mut b2, 0, &["navrcycl"]);
            for t in 0..760 {
                step(&mut b2, &mut l2, if t == 300 { keys::A } else { 0 }, if t == 2 { keys::A } else { 0 });
            }
            assert!(!b2.is_dimmed());
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 840, "Global NavRcycl must replay opponent's ProtoMan (160 dmg)");
        }

        // 8. DeltaRay: 1 slash (220) without A-press; 3 slashes (660) with timed A-presses during 10-tick windows!
        {
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &["deltaray"]);
            for t in 0..390 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b.is_dimmed());
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 780, "DeltaRay without A-press executes 1 slash (220 dmg)");

            let (mut b2, mut l2) = new_fight();
            load_hand(&mut b2, 0, &["deltaray"]);
            let mut prev_hp = 1000u16;
            let mut press_next = false;
            for t in 0..460 {
                // Press A right inside the 10-tick post-hit window (`sub_tick 12..21`) after Slash 1 and Slash 2 land!
                let p0 = if t == 2 || press_next { keys::A } else { 0 };
                step(&mut b2, &mut l2, p0, 0);
                let cur_hp = b2.objects.get(b2.player(1).unwrap()).hp;
                press_next = cur_hp < prev_hp && cur_hp > 400;
                prev_hp = cur_hp;
            }
            assert!(!b2.is_dimmed());
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 340, "DeltaRay with timed A-presses chains all 3 slashes (660 dmg)");
        }

        // 9. Balance (ceiling half on odd HP) + AlphArmΣ & AlphArmΩ (render Alpha Arm + damage)!
        {
            let (mut b, mut l) = new_fight();
            b.objects.get_mut(b.player(0).unwrap()).hp = 101;
            b.objects.get_mut(b.player(1).unwrap()).hp = 3;
            load_hand(&mut b, 0, &["balance"]);
            for t in 0..340 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b.is_dimmed(), "Balance must finish dimming cleanly");
            assert_eq!(b.objects.get(b.player(0).unwrap()).hp, 51, "Balance ceiling-halves 101 -> 51");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 2, "Balance ceiling-halves 3 -> 2");

            for giga in ["alpharmsg", "alpharmom"] {
                let (mut bg, mut lg) = new_fight();
                load_hand(&mut bg, 0, &[giga]);
                let mut saw_arm = false;
                for t in 0..600 {
                    step(&mut bg, &mut lg, if t == 2 { keys::A } else { 0 }, 0);
                    if bg.objects.in_order().into_iter().any(|r| {
                        let o = bg.objects.get(r);
                        content.defs.kind(o.kind).key.contains(giga) && (o.flags & obj_flags::VISIBLE != 0)
                    }) {
                        saw_arm = true;
                    }
                }
                assert!(saw_arm, "{giga} must display visible Alpha Arm sprite");
                assert!(!bg.is_dimmed(), "{giga} must finish dimming cleanly");
                assert!(bg.objects.get(bg.player(1).unwrap()).hp < 1000, "{giga} must damage opponent");
                assert!(bg.objects.get(bg.player(0).unwrap()).flags & obj_flags::VISIBLE != 0, "{giga} restores MegaMan");
            }
        }

        // 10. Zeta PA (`Z-Canon1`): 300t Invis, MegaMan FREE TO MOVE, 3-hit (120 dmg) per trigger,
        //     and pressing A again re-fires WITHOUT consuming next chip in hand!
        {
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &["z-canon1", "recov10"]);
            let mut moved_to_row1 = false;
            for t in 0..210 {
                let mut p0 = 0u16;
                if t == 2 {
                    p0 = keys::A; // Activate Z-Canon1 (fires 1st 3-hit 40x3 = 120 dmg; hit 3 flashes P1 for 120t)
                } else if (28..36).contains(&t) {
                    p0 = keys::UP; // Move freely while in Zeta state!
                } else if (44..52).contains(&t) {
                    p0 = keys::DOWN; // Move back to row 2
                } else if t == 165 {
                    p0 = keys::A; // Re-fire Z-Canon1 after P1's flash ends, WITHOUT consuming recov10!
                }
                step(&mut b, &mut l, p0, 0);
                if b.objects.get(b.player(0).unwrap()).panel.y == 1 {
                    moved_to_row1 = true;
                }
            }
            assert!(moved_to_row1, "MegaMan must be FREE TO MOVE during Zeta PA state!");
            assert_eq!(b.hands[0].cursor, 1, "Z-Canon1 re-fire must NOT consume next chip (recov10) in hand");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 760, "2 triggers of Z-Canon1 (40x3 each) = 240 dmg");
            let flash = b.collision.get(b.objects.get(b.player(0).unwrap()).collision.unwrap()).status_timers
                [saito_battle::collision::timer::FLASH];
            assert!(flash > 50, "Zeta PA must grant 300-tick true Invis (remaining={flash})");
        }

        // 11. PA Recipes (ROM verification): BubSprd code-run, GelRain no sequence, PrixPowr V5-only!
        {
            let bub_pa = &content.defs.chip(chip_id("bubsprd")).record.program_advances;
            assert_eq!(bub_pa.len(), 4, "BubSprd must have 1 sequence + 3 code-run recipes");
            let heat_pa = &content.defs.chip(chip_id("heatsprd")).record.program_advances;
            assert_eq!(heat_pa.len(), 4, "HeatSprd must have 1 sequence + 3 code-run recipes");
            let gel_pa = &content.defs.chip(chip_id("gelrain")).record.program_advances;
            assert_eq!(gel_pa.len(), 3, "GelRain must have ONLY 3 code-run recipes (no MetaGel1+2+3 sequence)");
            let prix_pa = &content.defs.chip(chip_id("prixpowr")).record.program_advances;
            assert_eq!(prix_pa.len(), 3, "PrixPowr must have ONLY 3 V5 recipes (KingManV5/MistManV5/BowlManV5)");
        }

        // 12. Key PAs: TimeBom+ (200-HP obstacle), BigHeart (450 dmg + 300 heal AFTER + AntiNavi),
        //     DeuxHero (7x70=490) vs 2xHero (10x70=700), MstrStyl (9x100=900 ALL Null), MomQuake (no cracks)!
        {
            // TimeBom+: spawns 200-HP destructible obstacle!
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &["timebom"]);
            for t in 0..120 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            let bomb = b
                .objects
                .in_order()
                .into_iter()
                .map(|r| b.objects.get(r))
                .find(|o| saito_match::ids::local(&content.defs.kind(o.kind).key) == "pa/timebom-plus-bomb")
                .expect("TimeBom+ 200-HP obstacle must spawn");
            assert_eq!(bomb.max_hp, 200, "TimeBom+ obstacle has 200 HP");

            // BigHeart: deals 9x50=450 (`collision.attack`) and drops `10-17` heart healing 300 HP AFTER attacking!
            let (mut b2, mut l2) = new_fight();
            b2.objects.get_mut(b2.player(0).unwrap()).hp = 200;
            load_hand(&mut b2, 0, &["bigheart"]);
            for t in 0..500 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b2.is_dimmed(), "BigHeart must finish dimming cleanly");
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 550, "BigHeart deals 9x50 = 450 dmg");
            assert_eq!(b2.objects.get(b2.player(0).unwrap()).hp, 500, "BigHeart heals 300 HP (200 -> 500), NOT full max_hp");

            // DeuxHero (490) vs 2xHero (700) vs MstrStyl (900 Null — NOT doubled vs AquaCustom P1!).
            for (pa, expected_hp) in [("deuxhero", 510u16), ("2xhero", 300), ("mstrstyl", 100)] {
                let (mut bp, mut lp) = new_fight();
                load_hand(&mut bp, 0, &[pa]);
                for t in 0..700 {
                    step(&mut bp, &mut lp, if t == 2 { keys::A } else { 0 }, 0);
                }
                assert!(!bp.is_dimmed(), "{pa} must finish dimming");
                assert_eq!(bp.objects.get(bp.player(1).unwrap()).hp, expected_hp, "{pa} ROM exact damage");
            }

            // MomQuake: undims cleanly, spawns boulder spawner, NEVER cracks panels!
            let (mut bq, mut lq) = new_fight();
            load_hand(&mut bq, 0, &["momquake"]);
            for t in 0..160 {
                step(&mut bq, &mut lq, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!bq.is_dimmed(), "MomQuake must undim after 30t");
            for x in 4..=6 {
                for y in 1..=3 {
                    let k = bq.field.panel(x, y).unwrap().kind;
                    assert!(k != cracked && k != broken, "MomQuake boulders must NOT crack panels");
                }
            }
        }

        // 13. All 9 Virus Chips: render visible virus sprite, keep MegaMan visible, exit dimming, deal damage!
        for virus in ["mettaur", "bunny", "spikey", "swordy", "jelly", "mushy", "momogra", "killreye", "scuttlst"] {
            let (mut b, mut l) = new_fight();
            // In bn3.gba, all 9 viruses spawn 1 panel ahead `(ux + facing, uy)`, so place P1 at `(4, 2)` in melee range of `(3, 2)`!
            {
                let p1 = b.player(1).unwrap();
                let (px, py) = saito_battle::kinds::player::panel_coordinates(4, 2);
                let o = b.objects.get_mut(p1);
                o.panel.x = 4;
                o.panel.y = 2;
                o.future_panel = o.panel;
                o.pos.x = px;
                o.pos.y = py;
                b.update_collision_panels(p1);
            }
            load_hand(&mut b, 0, &[virus]);
            let mut saw_virus = false;
            let mut saw_hidden = false;
            // Let the 300-tick tier selection time out without a second press.
            for t in 0..700 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                if b.objects.get(b.player(0).unwrap()).flags & obj_flags::VISIBLE == 0 {
                    saw_hidden = true;
                }
                if b.objects.in_order().into_iter().any(|r| {
                    let o = b.objects.get(r);
                    saito_match::ids::local(&content.defs.kind(o.kind).key) == "viruses/virus-controller"
                        && (o.flags & obj_flags::VISIBLE != 0)
                }) {
                    saw_virus = true;
                }
            }
            assert!(saw_virus, "{virus} must summon visible virus sprite");
            assert!(!saw_hidden, "{virus} must keep MegaMan visible while summoned (A6BE 0x080F994C)");
            assert!(!b.is_dimmed(), "{virus} must finish dimming cleanly");
            assert!(b.objects.get(b.player(0).unwrap()).flags & obj_flags::VISIBLE != 0, "{virus} restores MegaMan");
            assert!(b.objects.get(b.player(1).unwrap()).hp < 1000, "{virus} must damage opponent");
        }
    }

    #[test]
    fn exe3_navi_summon_timing_and_instrument_blowing_rom_behavior() {
        use saito_battle::input::keys;
        use saito_battle::object::flags as obj_flags;

        let content = exe3_content();
        let compat = Compat::exe3();
        let chip_id = |name: &str| {
            content
                .defs
                .chip_by_key(&format!("exe3/{name}"))
                .or_else(|| content.defs.chip_by_key(name))
                .unwrap_or_else(|| panic!("missing chip {name}"))
        };
        let new_fight = || -> (Battle, saito_battle::custom::Lockstep) {
            let setup_line = build_setup_line(compat);
            let Line::Setup(setup) = parse_line(&setup_line).unwrap() else { panic!("expected setup") };
            let round_setup = setup_of(&setup, &content, compat).unwrap();
            let mut b = Battle::new(round_setup, content.clone());
            let mut layers = saito_battle::custom::Lockstep::new(&b);
            for t in 0..400 {
                let mut raw = [PlayerTick::default(); 2];
                if b.round.mode == saito_battle::battle::mode::CUSTOM {
                    if t % 8 == 0 {
                        raw[0].held = keys::START;
                        raw[1].held = keys::START;
                    } else if t % 8 == 4 {
                        raw[0].held = keys::A;
                        raw[1].held = keys::A;
                    }
                }
                let input = layers.input(&b, &raw);
                b.tick(&input, TickEvents::default());
                layers.follow(&b);
                if b.round.mode == saito_battle::battle::mode::FIGHTING
                    && b.fight.state == saito_battle::battle::fight::FIGHTING
                {
                    break;
                }
            }
            assert_eq!(b.fight.state, saito_battle::battle::fight::FIGHTING);
            (b, layers)
        };
        let load_hand = |b: &mut Battle, side: usize, chips: &[&str]| {
            let mut ids = [None; 6];
            let mut dmg = [0u16; 6];
            for (i, &name) in chips.iter().enumerate().take(5) {
                let cid = chip_id(name);
                ids[i] = Some(cid);
                dmg[i] = content.defs.chip(cid).record.damage;
            }
            b.hands[side].ids = ids;
            b.hands[side].damage = dmg;
            b.hands[side].cursor = 0;
        };
        let step = |b: &mut Battle, layers: &mut saito_battle::custom::Lockstep, p0: u16, p1: u16| {
            let raw = [
                PlayerTick { held: p0, ..Default::default() },
                PlayerTick { held: p1, ..Default::default() },
            ];
            let input = layers.input(b, &raw);
            b.tick(&input, TickEvents::default());
            layers.follow(b);
        };
        let find_obj = |b: &Battle, local_kind: &str| -> Option<saito_battle::object::ObjectRef> {
            b.objects
                .in_order()
                .into_iter()
                .find(|&r| saito_match::ids::local(&content.defs.kind(b.objects.get(r).kind).key) == local_kind)
        };

        // 1. Navi Summon Timing (BN3 ROM: WarpOut + 30f empty-panel wait -> Navi Appear/Settle -> Attack -> Leave -> 30f wait + WarpIn).
        for (navi, ctrl_kind, min_settle_before_hit) in [
            ("flashman", "navis/flashman-controller", 55u32),
            ("protoman", "navis/protoman-controller", 44),
            ("bowlman", "navis/bowlman-controller", 95),
            ("plantman", "navis/plantman-controller", 50),
        ] {
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &[navi]);
            let mut first_user_hidden: Option<u32> = None;
            let mut first_navi_visible: Option<u32> = None;
            let mut last_navi_visible: Option<u32> = None;
            let mut first_damage_tick: Option<u32> = None;
            let mut user_reappeared: Option<u32> = None;
            let mut warp_out_frames = 0u32;
            let mut saw_white_alpha_in = false;
            let mut saw_solid_white_in = false;
            let mut saw_bulb_palette = false;
            let mut saw_white_alpha_out = false;
            let mut saw_plain_alpha = false;
            let mut saw_shader_alpha_out = false;
            let mut saw_hit_spark_on_enemy = false;

            for t in 0..420u32 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                let p1_pos = b.objects.get(b.player(1).unwrap()).pos;
                for r in b.objects.in_order() {
                    let obj = b.objects.get(r);
                    if matches!(obj.vars, saito_battle::kinds::Vars::Spark(_)) {
                        saw_hit_spark_on_enemy = true;
                        // `spark::jitter(0xF)` offsets x by -7..+8 px, flinching shakes `p1_pos.x` by ±2 px, and
                        // continuous projectiles like BowlMan's ball enter panel 5 (`+40..+80px`) ~17px before center
                        // (so |spark.x - p1.x| <= 28 px on the 40px-wide enemy panel, vs ~120 px on the caster's panel!).
                        assert!(
                            obj.pos.x > 0 && (obj.pos.x - p1_pos.x).abs() <= (28 << 16) && obj.pos.y == p1_pos.y,
                            "{navi} at tick {t} spawned hit spark at ({:#x}, {:#x}) instead of enemy panel ({:#x}, {:#x})",
                            obj.pos.x,
                            obj.pos.y,
                            p1_pos.x,
                            p1_pos.y
                        );
                    }
                }
                let p0_vis = b.objects.get(b.player(0).unwrap()).flags & obj_flags::VISIBLE != 0;
                if !p0_vis && first_user_hidden.is_none() {
                    first_user_hidden = Some(t);
                }
                if p0_vis && first_user_hidden.is_some() && user_reappeared.is_none() {
                    user_reappeared = Some(t);
                }
                if let Some(wr) = find_obj(&b, "navis/megaman-warp") {
                    let wo = b.objects.get(wr);
                    if wo.flags & obj_flags::VISIBLE != 0 && wo.anim == 0x0A {
                        warp_out_frames += 1;
                    }
                }
                if let Some(nr) = find_obj(&b, ctrl_kind) {
                    let look = &b.objects.sprite(nr).look;
                    assert!(
                        look.mosaic.is_none(),
                        "{navi} at tick {t} must NOT apply OAM mosaic (got {:?})",
                        look.mosaic
                    );
                    if b.objects.get(nr).flags & obj_flags::VISIBLE != 0 {
                        if first_navi_visible.is_none() {
                            first_navi_visible = Some(t);
                        }
                        last_navi_visible = Some(t);
                        if first_damage_tick.is_none() {
                            if look.white && look.alpha.is_some() {
                                saw_white_alpha_in = true;
                            } else if look.white && look.alpha.is_none() {
                                saw_solid_white_in = true;
                            }
                            if !look.white && look.palette != 0 {
                                saw_bulb_palette = true;
                            }
                        } else if look.white && look.alpha.is_some() {
                            saw_white_alpha_out = true;
                        }
                        if !look.white && look.color_shader == 0 && look.alpha.is_some() {
                            saw_plain_alpha = true;
                        }
                        if look.color_shader != 0 && look.alpha.is_some() {
                            saw_shader_alpha_out = true;
                        }
                    }
                }
                if b.objects.get(b.player(1).unwrap()).hp < 1000 && first_damage_tick.is_none() {
                    first_damage_tick = Some(t);
                }
            }

            let t_hide = first_user_hidden.unwrap_or_else(|| panic!("{navi}: user never warped out"));
            let t_vis = first_navi_visible.unwrap_or_else(|| panic!("{navi}: Navi never materialized"));
            let t_last_vis = last_navi_visible.unwrap();
            let t_hit = first_damage_tick.unwrap_or_else(|| panic!("{navi}: never damaged opponent"));
            let t_reappear = user_reappeared.unwrap_or_else(|| panic!("{navi}: user never warped back in"));

            assert_eq!(
                warp_out_frames, 3,
                "{navi} must play 3 visible frames of MegaMan warp-out (Effect #0 row 0x1A anim 0x0A)"
            );
            // ROM 0x080D1B68 (`0x2B2CFE04`): ProtoMan uses spark byte `0xFE` (sparkless, showing `0c-0c` slash FX instead).
            if navi != "protoman" {
                assert!(
                    saw_hit_spark_on_enemy,
                    "{navi} must spawn its hit spark on the struck enemy"
                );
            }
            if navi == "flashman" {
                assert!(saw_white_alpha_in, "FlashMan must fade in as translucent white silhouette");
                assert!(saw_solid_white_in, "FlashMan must hold solid white silhouette before full color");
                assert!(saw_bulb_palette, "FlashMan must cycle neon bulb palettes while standing");
                assert!(saw_white_alpha_out, "FlashMan must fade out as translucent white silhouette");
            } else if navi == "bowlman" {
                assert!(saw_plain_alpha, "BowlMan must fade in/out via semi-transparent alpha");
            } else if navi == "plantman" {
                assert!(saw_shader_alpha_out, "PlantMan must fade out via green shader + semi-transparent alpha");
            }
            assert!(
                t_vis >= t_hide + 30,
                "{navi} must NOT pop out instantaneously! Expected >=30f pre-summon wait (hide={t_hide}, vis={t_vis})"
            );
            assert!(
                t_hit >= t_vis + min_settle_before_hit,
                "{navi} must complete materialization & settle before striking (vis={t_vis}, hit={t_hit})"
            );
            assert!(
                t_reappear >= t_last_vis + 28,
                "{navi} must wait ~30f after Navi leaves before MegaMan warps back in (leave_end={t_last_vis}, reappear={t_reappear})"
            );
            assert!(!b.is_dimmed(), "{navi} must finish dimming cleanly");
        }

        // 2. Fanfare (`04-1f` pal 0): materializes while dimmed (`anim 0`), cycles `anim 3` (30t rest) ->
        //    `anim 4` (170t blowing loop) -> `anim 0` (80t pause) -> `anim 3`; blocks player from stepping onto
        //    own Fanfare (`own_body`); grants invulnerability ONLY while blowing (`anim == 4`), NOT during rest/pause,
        //    and drops invulnerability within 2t if destroyed mid-song!
        {
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &["fanfare"]);
            load_hand(&mut b, 1, &["cannon", "cannon", "cannon"]);

            let mut saw_visible_while_dimmed = false;
            let mut undim_tick: Option<u32> = None;
            let mut saw_anim3_rest = false;
            let mut saw_anim4_play = false;
            let mut saw_anim0_pause = false;
            let mut saw_second_rest = false;

            for t in 0..560u32 {
                let mut p0 = 0u16;
                let mut p1 = 0u16;
                if t == 2 {
                    p0 = keys::A; // Cast Fanfare -> spawns on (3, 2)
                }
                if let Some(ut) = undim_tick {
                    let dt = t - ut;
                    // Try walking RIGHT onto (3, 2): `own_body` must block MegaMan from crushing his own Fanfare!
                    if (4..12).contains(&dt) {
                        p0 = keys::RIGHT;
                    } else if (14..22).contains(&dt) {
                        // Both players step UP to row 1 (`(2,1)` and `(5,1)`) for clear line of sight past `(3,2)`.
                        p0 = keys::UP;
                        p1 = keys::UP;
                    } else if dt == 55 {
                        // 1st Cannon during Fanfare's `Play` (`anim 4`): P0 at (2,1) must be invulnerable (0 dmg)!
                        p1 = keys::A;
                    } else if dt == 220 {
                        // 2nd Cannon during Fanfare's silent `Pause` (`anim 0`): P0 at (2,1) must take 40 dmg!
                        p1 = keys::A;
                    } else if (320..328).contains(&dt) {
                        // Step P1 back DOWN to row 2 (`(5,2)`) to shoot Fanfare on `(3,2)` mid-song!
                        p1 = keys::DOWN;
                    } else if dt == 340 {
                        // 3rd Cannon destroys 40-HP Fanfare on `(3,2)` during its 2nd Play cycle!
                        p1 = keys::A;
                    }
                }

                step(&mut b, &mut l, p0, p1);

                if b.is_dimmed() {
                    if let Some(ir) = find_obj(&b, "instruments/instrument-obstacle") {
                        let io = b.objects.get(ir);
                        if io.flags & obj_flags::VISIBLE != 0 {
                            saw_visible_while_dimmed = true;
                            assert_eq!(io.anim, 0, "Fanfare must stand in anim 0 while dimmed");
                        }
                    }
                } else if undim_tick.is_none() && t > 20 {
                    undim_tick = Some(t);
                }

                if let Some(ut) = undim_tick {
                    let dt = t - ut;
                    let p0_invuln = b.collision.get(b.objects.get(b.player(0).unwrap()).collision.unwrap()).status_timers
                        [saito_battle::collision::timer::INVULNERABLE];

                    if dt == 12 {
                        let io = b.objects.get(find_obj(&b, "instruments/instrument-obstacle").expect("Fanfare must stay alive"));
                        assert_eq!(io.hp, 40, "MegaMan stepping RIGHT must NOT crush his own 40-HP Fanfare");
                        assert_eq!(b.objects.get(b.player(0).unwrap()).panel.x, 2, "MegaMan must be blocked from stepping onto (3,2)");
                    }

                    if dt < 330 {
                        let io = b.objects.get(find_obj(&b, "instruments/instrument-obstacle").expect("Fanfare must stay alive before 3rd Cannon"));
                        if (2..28).contains(&dt) {
                            if io.anim == 3 {
                                saw_anim3_rest = true;
                            }
                            assert_eq!(p0_invuln, 0, "Fanfare must NOT grant invulnerability during 30t Rest (dt={dt})");
                        } else if (35..195).contains(&dt) {
                            if io.anim == 4 {
                                saw_anim4_play = true;
                            }
                            assert!(p0_invuln > 0, "Fanfare MUST grant invulnerability while blowing in anim 4 (dt={dt})");
                            assert_eq!(b.objects.get(b.player(0).unwrap()).hp, 1000, "Cannon during Fanfare Play must deal 0 dmg");
                        } else if (210..275).contains(&dt) {
                            if io.anim == 0 {
                                saw_anim0_pause = true;
                            }
                            assert_eq!(p0_invuln, 0, "Fanfare invulnerability must turn OFF during 80t silent Pause (dt={dt})");
                        } else if (285..310).contains(&dt) && io.anim == 3 {
                            saw_second_rest = true;
                        }
                    } else if dt == 375 {
                        assert!(find_obj(&b, "instruments/instrument-obstacle").is_none(), "3rd Cannon (40 dmg) must destroy 40-HP Fanfare");
                        assert_eq!(p0_invuln, 0, "Invulnerability must end immediately once Fanfare is destroyed mid-song");
                    }
                }
            }

            assert!(saw_visible_while_dimmed, "Fanfare must materialize while dimmed (`run_while_dimmed = true`)");
            assert!(saw_anim3_rest, "Fanfare must play anim 3 bounce during 30t Rest");
            assert!(saw_anim4_play, "Fanfare must play anim 4 blowing loop during 170t Play");
            assert!(saw_anim0_pause, "Fanfare must return to anim 0 standing during 80t Pause");
            assert!(saw_second_rest, "Fanfare must loop back to anim 3 Rest after 80t Pause");
            assert_eq!(
                b.objects.get(b.player(0).unwrap()).hp,
                960,
                "1st Cannon blocked during Play (0 dmg), 2nd Cannon hits during silent Pause (40 dmg)"
            );
        }

        // 3. Discord & Timpani: blow in `anim 4`, apply 4t Confuse / 60t Immobilize while playing, and stop during Pause!
        {
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &["discord"]);
            let mut undim_tick: Option<u32> = None;
            let mut saw_confuse_while_playing = false;
            for t in 0..340u32 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                if !b.is_dimmed() && t > 20 && undim_tick.is_none() {
                    undim_tick = Some(t);
                }
                if let Some(ut) = undim_tick {
                    let dt = t - ut;
                    let conf = b.collision.get(b.objects.get(b.player(1).unwrap()).collision.unwrap()).status_timers
                        [saito_battle::collision::timer::CONFUSE];
                    if (40..195).contains(&dt) && conf > 0 {
                        assert!(conf <= 4, "Discord must apply 4-tick Confuse (not 480t!), got {conf}");
                        saw_confuse_while_playing = true;
                    }
                    if dt == 215 {
                        assert_eq!(conf, 0, "Discord Confuse must expire within 4t once blowing stops");
                    }
                }
            }
            assert!(saw_confuse_while_playing, "Discord must confuse opponent while blowing in anim 4");

            let (mut b2, mut l2) = new_fight();
            load_hand(&mut b2, 0, &["timpani"]);
            let mut undim2: Option<u32> = None;
            let mut saw_immob_while_playing = false;
            for t in 0..380u32 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
                if !b2.is_dimmed() && t > 20 && undim2.is_none() {
                    undim2 = Some(t);
                }
                if let Some(ut) = undim2 {
                    let dt = t - ut;
                    let immob = b2.collision.get(b2.objects.get(b2.player(1).unwrap()).collision.unwrap()).status_timers
                        [saito_battle::collision::timer::IMMOBILIZE];
                    if (35..195).contains(&dt) && immob > 0 {
                        assert!(immob <= 60, "Timpani must apply 60-tick Immobilize (not 120t!), got {immob}");
                        saw_immob_while_playing = true;
                    }
                    if dt == 250 {
                        assert_eq!(immob, 0, "Timpani Immobilize must expire during 120t Pause");
                    }
                }
            }
            assert!(saw_immob_while_playing, "Timpani must immobilize opponent while playing in anim 4");
        }
    }

    #[test]
    fn exe3_plasma_shadow_modes_and_roll_rom_fidelity() {
        use saito_battle::input::keys;
        use saito_battle::object::flags as obj_flags;
        use saito_battle::object::sprite::Shadow;
        use saito_content_api::AssetKind;

        let content = exe3_content();
        let compat = Compat::exe3();
        let chip_id = |name: &str| {
            content
                .defs
                .chip_by_key(&format!("exe3/{name}"))
                .or_else(|| content.defs.chip_by_key(name))
                .unwrap_or_else(|| panic!("missing chip {name}"))
        };
        let new_fight = || -> (Battle, saito_battle::custom::Lockstep) {
            let setup_line = build_setup_line(compat);
            let Line::Setup(setup) = parse_line(&setup_line).unwrap() else { panic!("expected setup") };
            let round_setup = setup_of(&setup, &content, compat).unwrap();
            let mut b = Battle::new(round_setup, content.clone());
            let mut layers = saito_battle::custom::Lockstep::new(&b);
            for t in 0..400 {
                let mut raw = [PlayerTick::default(); 2];
                if b.round.mode == saito_battle::battle::mode::CUSTOM {
                    if t % 8 == 0 {
                        raw[0].held = keys::START;
                        raw[1].held = keys::START;
                    } else if t % 8 == 4 {
                        raw[0].held = keys::A;
                        raw[1].held = keys::A;
                    }
                }
                let input = layers.input(&b, &raw);
                b.tick(&input, TickEvents::default());
                layers.follow(&b);
                if b.round.mode == saito_battle::battle::mode::FIGHTING
                    && b.fight.state == saito_battle::battle::fight::FIGHTING
                {
                    break;
                }
            }
            assert_eq!(b.fight.state, saito_battle::battle::fight::FIGHTING);
            (b, layers)
        };
        let load_hand = |b: &mut Battle, side: usize, chips: &[&str]| {
            let mut ids = [None; 6];
            let mut dmg = [0u16; 6];
            for (i, &name) in chips.iter().enumerate().take(5) {
                let cid = chip_id(name);
                ids[i] = Some(cid);
                dmg[i] = content.defs.chip(cid).record.damage;
            }
            b.hands[side].ids = ids;
            b.hands[side].damage = dmg;
            b.hands[side].cursor = 0;
        };
        let step = |b: &mut Battle, layers: &mut saito_battle::custom::Lockstep, p0: u16, p1: u16| {
            let raw = [
                PlayerTick { held: p0, ..Default::default() },
                PlayerTick { held: p1, ..Default::default() },
            ];
            let input = layers.input(b, &raw);
            b.tick(&input, TickEvents::default());
            layers.follow(b);
        };
        let sprite_local = |b: &Battle, r: saito_battle::object::ObjectRef| -> Option<&str> {
            let h = b.objects.sprite(r).id?;
            let full = content.assets.name(AssetKind::Sprite, h.0)?;
            Some(saito_match::ids::local(full))
        };

        // 1. Plasma3 (`04-23` + `10-07`):
        //    - EleBall uses `Shadow::Ground`, immediate `anim == 1`, `element == 0` (Null body),
        //      and Class-1 obstacle eviction.
        //    - Electric sparks (`10-07`) use `Shadow::WithSprite` (full 32x32 sphere, NOT cut in half!),
        //      `pos.z == 0`, highlight in-bounds panels, and spawn visual off-grid border sparks on row 0!
        {
            let (mut b, mut l) = new_fight();
            for _ in 0..12 {
                step(&mut b, &mut l, keys::UP, 0);
            }
            assert_eq!(b.objects.get(b.player(0).unwrap()).panel.y, 1);
            load_hand(&mut b, 0, &["plasma3", "plasma1"]);

            let mut saw_ball_immediate_anim1 = false;
            let mut saw_spark_with_sprite_z0 = false;
            let mut saw_offgrid_border_spark = false;
            let mut saw_panel_highlight = false;

            for t in 0..95 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                for r in b.objects.in_order() {
                    let o = b.objects.get(r);
                    let k = saito_match::ids::local(&content.defs.kind(o.kind).key);
                    if k == "elec/plasma-ball" {
                        assert_eq!(b.objects.sprite(r).look.shadow, Shadow::Ground, "Plasma EleBall must use Shadow::Ground");
                        assert_eq!(o.element, 0, "Plasma EleBall body must be Null element (0)");
                        if t <= 10 && o.anim == 1 {
                            saw_ball_immediate_anim1 = true;
                        }
                    } else if k == "elec/plasma-spark" && (o.flags & obj_flags::VISIBLE != 0) {
                        assert_eq!(
                            b.objects.sprite(r).look.shadow,
                            Shadow::WithSprite,
                            "Plasma spark (`10-07`) MUST use Shadow::WithSprite so Part 0 left half is drawn"
                        );
                        assert_eq!(o.pos.z, 0, "Plasma spark (`10-07`) MUST sit at pos.z == 0");
                        saw_spark_with_sprite_z0 = true;
                        if o.panel.y == 0 {
                            saw_offgrid_border_spark = true;
                        } else if let Some(p) = b.field.panel(o.panel.x, o.panel.y)
                            && p.highlight != 0
                        {
                            saw_panel_highlight = true;
                        }
                    }
                }
            }
            assert!(saw_ball_immediate_anim1, "Plasma EleBall must switch to anim 1 immediately on placement");
            assert!(saw_spark_with_sprite_z0, "Plasma must spawn visible `10-07` sparks with Shadow::WithSprite at z=0");
            assert!(saw_offgrid_border_spark, "Plasma on row 1 must also render off-grid border spark at y=0");
            assert!(saw_panel_highlight, "Plasma sparks must highlight their in-bounds panels");

            // Using a second Class-1 obstacle (`plasma1`) on another row evicts the old `plasma3`!
            for _ in 0..12 {
                step(&mut b, &mut l, keys::DOWN, 0);
            }
            for t in 0..25 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            let balls: Vec<_> = b
                .objects
                .in_order()
                .into_iter()
                .map(|r| b.objects.get(r))
                .filter(|o| saito_match::ids::local(&content.defs.kind(o.kind).key) == "elec/plasma-ball")
                .collect();
            assert_eq!(balls.len(), 1, "Second Plasma must evict prior Class-1 obstacle");
            assert_eq!(balls[0].max_hp, 10, "Remaining EleBall must be the newly placed Plasma1");

            // Verify Plasma spark hitting an adjacent opponent deals damage ONCE and NEVER spams `Vars::Spark`!
            let (mut bp, mut lp) = new_fight();
            // Move P0 to (3, 2) and P1 to (5, 2) -> Plasma3 spawns at (4, 2), right next to P1 at (5, 2)!
            for _ in 0..12 {
                step(&mut bp, &mut lp, keys::RIGHT, 0);
            }
            load_hand(&mut bp, 0, &["plasma3"]);
            let mut total_hit_sparks = 0u32;
            for t in 0..110 {
                step(&mut bp, &mut lp, if t == 2 { keys::A } else { 0 }, 0);
                for r in bp.objects.in_order() {
                    let o = bp.objects.get(r);
                    if matches!(o.vars, saito_battle::kinds::Vars::Spark(_)) {
                        total_hit_sparks += 1;
                    }
                }
            }
            assert!(bp.objects.get(bp.player(1).unwrap()).hp < 1000, "Plasma3 adjacent to opponent must deal Elec damage");
            assert_eq!(total_hit_sparks, 0, "Plasma3 (`0x080D9324`) must NOT spawn `Vars::Spark` hit sparks on hit");

            // Also verify lingering single-hit collision objects (`shockwav`) spawn at most 1 hit spark (never 10+ spam!).
            let (mut bs, mut ls) = new_fight();
            load_hand(&mut bs, 0, &["shockwav"]);
            let mut max_simultaneous_sparks = 0usize;
            let mut saw_shock_spark = false;
            for t in 0..90 {
                step(&mut bs, &mut ls, if t == 2 { keys::A } else { 0 }, 0);
                let active_sparks = bs
                    .objects
                    .in_order()
                    .into_iter()
                    .filter(|&r| matches!(bs.objects.get(r).vars, saito_battle::kinds::Vars::Spark(_)))
                    .count();
                if active_sparks > 0 {
                    saw_shock_spark = true;
                }
                max_simultaneous_sparks = max_simultaneous_sparks.max(active_sparks);
            }
            assert_eq!(bs.objects.get(bs.player(1).unwrap()).hp, 940);
            assert!(saw_shock_spark, "ShockWav must spawn its hit spark on hit");
            assert_eq!(max_simultaneous_sparks, 1, "ShockWav must spawn 1 hit spark on hit, NOT spam multiple sparks");
        }

        // 2. Roll V1 & BigHeart ROM choreography:
        //    - Sky-teleports invisible above `z >= 160`, lands at `(4, 2)`, plays `anim 3`, plays all 24 steps
        //      of `anim 4` uninterrupted (`steps >= 20`), plays `anim 5` retract, spawns `10-15` (`roll-attack`)
        //      at Roll's own `pos.x` (NOT enemy's!), drops visible `navis/roll-heart` (`Shadow::WithSprite`)
        //      from `z == 160`, and uses `collision.attack` (blocked by `Invis`!).
        {
            let (mut b, mut l) = new_fight();
            b.objects.get_mut(b.player(0).unwrap()).hp = 400;
            load_hand(&mut b, 0, &["roll"]);

            let mut saw_invisible_sky_warp = false;
            let mut saw_anim3 = false;
            let mut max_anim4_step = 0u32;
            let mut saw_anim5 = false;
            let mut saw_ribbon_on_roll = false;
            let mut saw_falling_heart = false;

            for t in 0..450 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                let mut roll_x: Option<i32> = None;
                let p1_x = b.objects.get(b.player(1).unwrap()).pos.x;
                for r in b.objects.in_order() {
                    let o = b.objects.get(r);
                    let k = saito_match::ids::local(&content.defs.kind(o.kind).key);
                    if k == "navis/roll-controller" {
                        roll_x = Some(o.pos.x);
                        if (o.flags & obj_flags::VISIBLE == 0) && o.pos.z >= 0xA0_0000 {
                            saw_invisible_sky_warp = true;
                        }
                        if o.flags & obj_flags::VISIBLE != 0 {
                            if o.anim == 3 {
                                saw_anim3 = true;
                            } else if o.anim == 4 {
                                max_anim4_step = max_anim4_step.max(b.objects.sprite(r).steps);
                            } else if o.anim == 5 {
                                saw_anim5 = true;
                            }
                        }
                    } else if k == "navis/roll-heart" && (o.flags & obj_flags::VISIBLE != 0) {
                        assert_eq!(b.objects.sprite(r).look.shadow, Shadow::WithSprite);
                        if o.pos.z >= 0x90_0000 {
                            saw_falling_heart = true;
                        }
                    }
                }
                if let Some(rx) = roll_x {
                    for r in b.objects.in_order() {
                        if sprite_local(&b, r) == Some("roll-attack") {
                            let fx_x = b.objects.get(r).pos.x;
                            assert_eq!(fx_x, rx, "`10-15` roll-attack must spawn on Roll's pos, NOT enemy's");
                            assert_ne!(fx_x, p1_x, "`10-15` roll-attack must NOT spawn on enemy's pos");
                            saw_ribbon_on_roll = true;
                        }
                    }
                }
            }
            assert!(saw_invisible_sky_warp, "Roll must sky-teleport invisibly up to z >= 160");
            assert!(saw_anim3, "Roll must play anim 3 wind-up before whipping");
            assert!(max_anim4_step >= 20, "Roll anim 4 (24f) must play uninterrupted without resetting at t=10/20 (got {max_anim4_step})");
            assert!(saw_anim5, "Roll must play anim 5 whip-retract after whipping");
            assert!(saw_ribbon_on_roll, "Roll must spawn `10-15` antenna/ribbon glow on Roll's own pos");
            assert!(saw_falling_heart, "Roll must drop visible `navis/roll-heart` from z=160");
            assert_eq!(b.objects.get(b.player(0).unwrap()).hp, 430);

            // BigHeart spawns `10-17` (`roll-bigheart`) AND uses `collision.attack` (blocked by opponent's `Invis`!).
            let (mut b2, mut l2) = new_fight();
            b2.objects.get_mut(b2.player(0).unwrap()).hp = 200;
            load_hand(&mut b2, 1, &["invis"]);
            load_hand(&mut b2, 0, &["bigheart"]);
            for t in 0..30 {
                step(&mut b2, &mut l2, 0, if t == 2 { keys::A } else { 0 });
            }
            let mut saw_giant_bigheart_sprite = false;
            for t in 0..500 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
                for r in b2.objects.in_order() {
                    if saito_match::ids::local(&content.defs.kind(b2.objects.get(r).kind).key) == "navis/roll-heart"
                        && sprite_local(&b2, r) == Some("roll-bigheart")
                    {
                        saw_giant_bigheart_sprite = true;
                    }
                }
            }
            assert!(saw_giant_bigheart_sprite, "BigHeart must drop giant `10-17` (`roll-bigheart`) sprite");
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 1000, "BigHeart uses collision.attack so Invis blocks it");
            assert_eq!(b2.objects.get(b2.player(0).unwrap()).hp, 500, "BigHeart still heals 300 HP even if hits miss Invis");
        }
    }

    #[test]
    fn exe3_guts_machine_gun_rom_fidelity() {
        use saito_battle::collision::{f1, timer};
        use saito_battle::input::{ScreenChoice, keys};
        use saito_battle::kinds::player::running_content_action;
        use saito_battle::object::{ObjectRef, flags as obj_flags};

        let content = saito_match::testing::exe3_content();
        let builds = saito_match::build::Builds::of(&content, "exe3").unwrap();
        let start_guts_fight = |p0_sa: bool, p1_sa: bool, atk: u8| -> Battle {
            let make = || {
                let mut side = builds.new_build(&content, "white").unwrap();
                builds.take_preset(&content, &mut side, "style_type", "guts").unwrap();
                builds.take_preset(&content, &mut side, "style_element", "wood").unwrap();
                side
            };
            let m = saito_match::Match { sides: [make(), make()], ..saito_match::Match::empty(&content, "exe3").unwrap() };
            let mut b = Battle::new(m.round(&content, 1), content.clone());
            b.stats[0].super_armor = p0_sa;
            b.stats[1].super_armor = p1_sa;
            b.stats[0].attack = atk;
            b.stats[1].attack = atk;
            let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };
            let idle = PlayerTick::default();
            for _ in 0..400 {
                b.tick(&[ok.clone(), ok.clone()], TickEvents::default());
                if !b.paused && b.round.battle_time > 15 {
                    b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
                    break;
                }
            }
            for (side, sa) in [(0usize, p0_sa), (1usize, p1_sa)] {
                let r = b.player(side as u8).unwrap();
                b.objects.get_mut(r).hp = 480;
                if let Some(cid) = b.objects.get(r).collision {
                    if sa {
                        b.collision.get_mut(cid).f1 |= f1::SUPERARMOR;
                    } else {
                        b.collision.get_mut(cid).f1 &= !f1::SUPERARMOR;
                    }
                }
            }
            b
        };

        let press_b = [PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()];
        let release = [PlayerTick::default(), PlayerTick::default()];

        // 1. WoodGuts (Attack Lv 2 -> 4 dmg/shot) vs SuperArmor target:
        //    - 5 B presses spaced 10 ticks apart trigger Guts Machine Gun (A6BE 0x080B55FA window=10).
        //    - Immediately enters anim 0x0D on first action tick (no wasted START idle tick).
        //    - Fires 6 shots at exact 5-tick intervals (shots 1..5 hit_mod=1, shot 6 hit_mod=3).
        //    - Target takes all 6 hits without flinching, then enters 120t mercy invulnerability:
        //      first 60t stays visible with 2t white flash (`battle_time & 2`), last 60t blinks 1t off / 1t on.
        {
            let mut b = start_guts_fight(true, true, 1);
            let p0 = b.player(0).unwrap();
            let p1 = b.player(1).unwrap();
            let mut mg_start: Option<u32> = None;
            let mut mg_first_anim: Option<u8> = None;
            let mut shot_ticks: Vec<(u32, u8, u16)> = Vec::new();
            let mut prev_projs: Vec<ObjectRef> = Vec::new();
            let mut white_phase_ticks = 0u32;
            let mut white_phase_white = 0u32;
            let mut white_phase_hidden = 0u32;
            let mut blink_phase_ticks = 0u32;
            let mut blink_phase_hidden = 0u32;
            let mut blink_phase_white = 0u32;
            let mut p1_hp_at_mg_start = 480u16;

            for t in 0..240u32 {
                // 5 presses spaced 10 ticks apart (t=0, 10, 20, 30, 40) to verify full 10-tick ROM window.
                let press = t <= 40 && (t % 10 == 0);
                let inp = if press { &press_b } else { &release };
                b.tick(inp, TickEvents::default());

                let in_mg = running_content_action(&b, p0)
                    .is_some_and(|h| content.defs.action(h).key == "guts/machine-gun");
                if in_mg && mg_start.is_none() {
                    mg_start = Some(t);
                    p1_hp_at_mg_start = b.objects.get(p1).hp;
                    // On the first tick `guts/machine-gun` actually executes (next tick after set_attack),
                    // or same tick if already executing: capture after first execution tick below.
                }
                if let Some(st) = mg_start && t == st + 1 {
                    mg_first_anim = Some(b.objects.get(p0).anim);
                }

                // Track newly spawned projectiles during Guts Machine Gun.
                let mut cur_projs = Vec::new();
                for r in b.objects.in_order() {
                    let o = b.objects.get(r);
                    if saito_match::ids::local(&content.defs.kind(o.kind).key) == "projectile" {
                        cur_projs.push(r);
                        if in_mg && !prev_projs.contains(&r) {
                            let hm = o.collision.map(|cid| b.collision.get(cid).hit_mod_base).unwrap_or(0);
                            shot_ticks.push((t, hm, o.damage));
                        }
                    }
                }
                prev_projs = cur_projs;

                let o1 = b.objects.get(p1);
                let c1 = b.collision.get(o1.collision.unwrap());
                let rem = c1.status_timers[timer::FLASH];
                if rem > 0 {
                    let vis = (o1.flags & obj_flags::VISIBLE) != 0;
                    let w = b.objects.sprite(p1).look.white;
                    if rem > 60 {
                        white_phase_ticks += 1;
                        if w {
                            white_phase_white += 1;
                        }
                        if !vis {
                            white_phase_hidden += 1;
                        }
                    } else {
                        blink_phase_ticks += 1;
                        if !vis {
                            blink_phase_hidden += 1;
                        }
                        if w {
                            blink_phase_white += 1;
                        }
                    }
                }
            }

            assert!(mg_start.is_some(), "5 B presses spaced 10t apart must trigger Guts Machine Gun");
            assert_eq!(mg_first_anim, Some(0x0D), "Guts Machine Gun START must immediately load anim 0x0D without idle frame");
            assert_eq!(shot_ticks.len(), 6, "Guts Machine Gun must fire exactly 6 shots: {shot_ticks:?}");
            for i in 0..5 {
                assert_eq!(shot_ticks[i + 1].0 - shot_ticks[i].0, 5, "shots must fire every 5 ticks: {shot_ticks:?}");
                assert_eq!(shot_ticks[i].1, 1, "shots 1..5 must use hit_mod=1");
                assert_eq!(shot_ticks[i].2, 4, "each shot at Attack Lv2 WoodGuts must deal 4 dmg");
            }
            assert_eq!(shot_ticks[5].1, 3, "shot 6 must use hit_mod=3");
            assert_eq!(shot_ticks[5].2, 4, "shot 6 must deal 4 dmg");
            assert_eq!(p1_hp_at_mg_start - b.objects.get(p1).hp, 24, "all 6 MG shots must hit SuperArmor target for 24 total dmg");
            assert_eq!(white_phase_ticks, 59, "first 60t mercy phase (rem 119..61) should run 59 ticks");
            assert_eq!(white_phase_hidden, 0, "first 60t mercy phase must stay visible (white flash, not hidden)");
            assert!(white_phase_white >= 28 && white_phase_white <= 32, "white phase must toggle white 2t on/2t off (got {white_phase_white})");
            assert_eq!(blink_phase_ticks, 60, "second 60t mercy phase (rem 60..1) should run 60 ticks");
            assert_eq!(blink_phase_hidden, 30, "second 60t mercy phase must hide 1t off / 1t on (30 hidden ticks)");
            assert_eq!(blink_phase_white, 0, "second 60t mercy phase must not force white palette");
        }

        // 2. Non-SuperArmor target:
        //    - All 6 shots connect (shots 1..5 hit_mod=1, shot 6 hit_mod=3).
        //    - A6BE 0x080B0B08..0x080B0B36 (`flinch_restarts = false`): shots 2..5 arriving while already flinching
        //      must NOT reset anim 0x08 or extend the 23t flinch; flinch #1 completes cleanly at +23t (returning to
        //      idle for 2 ticks at +23t..+24t), and shot 6 at +25t starts flinch #2 + 120t mercy flash.
        {
            let mut b = start_guts_fight(false, false, 1);
            let p0 = b.player(0).unwrap();
            let p1 = b.player(1).unwrap();
            let mut hp_at_mg_start = 480u16;
            let mut saw_mg = false;
            let mut flinch1_start: Option<u32> = None;
            let mut flinch1_steps: Vec<u32> = Vec::new();
            let mut idle_between_flinches = 0u32;
            let mut flinch2_start: Option<u32> = None;
            let mut saw_flash = false;
            for t in 0..100u32 {
                let inp = if t < 20 && (t % 4) < 2 { &press_b } else { &release };
                b.tick(inp, TickEvents::default());
                let in_mg = running_content_action(&b, p0)
                    .is_some_and(|h| content.defs.action(h).key == "guts/machine-gun");
                if in_mg && !saw_mg {
                    saw_mg = true;
                    hp_at_mg_start = b.objects.get(p1).hp;
                }
                let o1 = b.objects.get(p1);
                let c1 = b.collision.get(o1.collision.unwrap());
                let flinching = (c1.f1 & f1::FLINCHING) != 0;
                let sp1 = b.objects.sprite(p1);
                if saw_mg {
                    if flinching && flinch1_start.is_none() {
                        flinch1_start = Some(t);
                    }
                    if let Some(f1s) = flinch1_start {
                        if flinch2_start.is_none() {
                            if flinching && idle_between_flinches == 0 {
                                flinch1_steps.push(sp1.steps);
                            } else if !flinching {
                                idle_between_flinches += 1;
                            } else {
                                flinch2_start = Some(t);
                                assert_eq!(t - f1s, 25, "shot 6 must start flinch #2 at +25t after shot 1");
                                assert_eq!(sp1.steps, 1, "flinch #2 must start cleanly at anim 0x08 step 1");
                            }
                        }
                    }
                }
                if c1.status_timers[timer::FLASH] > 0 {
                    saw_flash = true;
                }
            }
            assert!(saw_mg, "Guts Machine Gun must start");
            assert!(flinch1_start.is_some(), "non-SuperArmor target must flinch on shot 1");
            assert_eq!(
                flinch1_steps,
                (1..=23).collect::<Vec<u32>>(),
                "flinch #1 anim 0x08 must play 23 continuous steps without resetting on shots 2..5"
            );
            assert_eq!(idle_between_flinches, 2, "target must briefly return to idle for 2 ticks between flinch #1 (23t) and shot 6 (+25t)");
            assert!(flinch2_start.is_some(), "shot 6 must start flinch #2 after flinch #1 ended");
            assert!(saw_flash, "shot 6 must inflict mercy flash");
            assert_eq!(hp_at_mg_start - b.objects.get(p1).hp, 24, "all 6 shots must connect on non-SuperArmor target");
        }

        // 3. Temporary action SuperArmor (A6BE 0x080B1EDE `0x80`): shooter WITHOUT SprArmor NCP cannot be
        //    flinched during Guts Machine Gun, and loses temporary SuperArmor cleanly after exiting.
        {
            let mut b = start_guts_fight(false, true, 1);
            let p0 = b.player(0).unwrap();
            let p1 = b.player(1).unwrap();
            // Give p1 a Cannon in hand to shoot p0 mid-Machine Gun.
            let cannon = saito_match::ids::chip(&content, "exe3", "cannon").unwrap();
            b.hands[1].ids[0] = Some(cannon);
            b.hands[1].damage[0] = content.defs.chip(cannon).record.damage;
            b.hands[1].cursor = 0;
            b.objects.get_mut(p1).chips_held = 1;

            let mut mg_started = false;
            let mut p0_saw_sa_during_mg = false;
            let mut p0_hp_dropped_during_mg = false;
            let mut p0_flinched_during_mg = false;
            let mut p1_fired = false;
            let p0_hp_init = b.objects.get(p0).hp;

            for t in 0..100u32 {
                let mut p0_in = PlayerTick::default();
                let mut p1_in = PlayerTick::default();
                if t < 20 && (t % 4) < 2 {
                    p0_in.held = keys::B;
                }
                let in_mg_before = running_content_action(&b, p0)
                    .is_some_and(|h| content.defs.action(h).key == "guts/machine-gun");
                if in_mg_before && !p1_fired {
                    p1_in.held = keys::A;
                    p1_fired = true;
                }
                b.tick(&[p0_in, p1_in], TickEvents::default());

                let in_mg = running_content_action(&b, p0)
                    .is_some_and(|h| content.defs.action(h).key == "guts/machine-gun");
                let c0 = b.collision.get(b.objects.get(p0).collision.unwrap());
                if in_mg {
                    mg_started = true;
                    if c0.f1 & f1::SUPERARMOR != 0 {
                        p0_saw_sa_during_mg = true;
                    }
                    if b.objects.get(p0).hp < p0_hp_init {
                        p0_hp_dropped_during_mg = true;
                    }
                    if c0.f1 & f1::FLINCHING != 0 {
                        p0_flinched_during_mg = true;
                    }
                }
            }
            let c0_end = b.collision.get(b.objects.get(p0).collision.unwrap());
            assert!(mg_started, "Guts Machine Gun must start");
            assert!(p0_saw_sa_during_mg, "Guts Machine Gun must grant temporary SuperArmor while firing");
            assert!(p0_hp_dropped_during_mg, "p1 Cannon must hit p0 during Guts Machine Gun");
            assert!(!p0_flinched_during_mg, "shooter must NOT flinch while firing Guts Machine Gun");
            assert_eq!(c0_end.f1 & f1::SUPERARMOR, 0, "temporary SuperArmor must be cleared after Guts Machine Gun ends");
        }
    }

    #[test]
    fn exe3_poison_mask_face_and_yoyo_rom_fidelity() {
        use saito_battle::collision::f1;
        use saito_battle::input::keys;
        use saito_battle::object::sprite::Shadow;

        let content = exe3_content();
        let compat = Compat::exe3();
        let chip_id = |name: &str| {
            content
                .defs
                .chip_by_key(&format!("exe3/{name}"))
                .or_else(|| content.defs.chip_by_key(name))
                .unwrap_or_else(|| panic!("missing chip {name}"))
        };
        let new_fight = || -> (Battle, saito_battle::custom::Lockstep) {
            let setup_line = build_setup_line(compat);
            let Line::Setup(setup) = parse_line(&setup_line).unwrap() else { panic!("expected setup") };
            let round_setup = setup_of(&setup, &content, compat).unwrap();
            let mut b = Battle::new(round_setup, content.clone());
            let mut layers = saito_battle::custom::Lockstep::new(&b);
            for t in 0..400 {
                let mut raw = [PlayerTick::default(); 2];
                if b.round.mode == saito_battle::battle::mode::CUSTOM {
                    if t % 8 == 0 {
                        raw[0].held = keys::START;
                        raw[1].held = keys::START;
                    } else if t % 8 == 4 {
                        raw[0].held = keys::A;
                        raw[1].held = keys::A;
                    }
                }
                let input = layers.input(&b, &raw);
                b.tick(&input, TickEvents::default());
                layers.follow(&b);
                if b.round.mode == saito_battle::battle::mode::FIGHTING
                    && b.fight.state == saito_battle::battle::fight::FIGHTING
                {
                    break;
                }
            }
            assert_eq!(b.fight.state, saito_battle::battle::fight::FIGHTING);
            (b, layers)
        };
        let load_hand = |b: &mut Battle, side: usize, chips: &[&str]| {
            let mut ids = [None; 6];
            let mut dmg = [0u16; 6];
            let mut count = 0u8;
            for (i, &name) in chips.iter().enumerate().take(5) {
                let cid = chip_id(name);
                ids[i] = Some(cid);
                dmg[i] = content.defs.chip(cid).record.damage;
                count += 1;
            }
            b.hands[side].ids = ids;
            b.hands[side].damage = dmg;
            b.hands[side].cursor = 0;
            if let Some(p) = b.player(side as u8) {
                b.objects.get_mut(p).chips_held = count;
            }
        };
        let step = |b: &mut Battle, layers: &mut saito_battle::custom::Lockstep, p0: u16, p1: u16| {
            let raw = [
                PlayerTick { held: p0, ..Default::default() },
                PlayerTick { held: p1, ..Default::default() },
            ];
            let input = layers.input(b, &raw);
            b.tick(&input, TickEvents::default());
            layers.follow(b);
        };
        let find_obj = |b: &Battle, local_kind: &str| -> Option<saito_battle::object::ObjectRef> {
            b.objects
                .in_order()
                .into_iter()
                .find(|&r| saito_match::ids::local(&content.defs.kind(b.objects.get(r).kind).key) == local_kind)
        };
        let warp_player = |b: &mut Battle, side: u8, x: u8, y: u8| {
            let p = b.player(side).unwrap();
            let (px, py) = saito_battle::kinds::player::panel_coordinates(x, y);
            let o = b.objects.get_mut(p);
            o.panel.x = x;
            o.panel.y = y;
            o.future_panel = o.panel;
            o.pos.x = px;
            o.pos.y = py;
            b.update_collision_panels(p);
        };

        // 1. PoisFace visual & 2-stage intro + 2x3 (`wide_long`) range + purple rising bubble + 1-HP hurtbox.
        {
            let (mut b, mut l) = new_fight();
            // Default p0 at (2, 2); place p1 at (5, 2) first: col 5 is OUTSIDE PoisFace's 2x3 ahead (cols 3..=4)!
            load_hand(&mut b, 0, &["poisface"]);
            load_hand(&mut b, 1, &["cannon"]);
            let mut saw_stage0_on_owner = false;
            let mut saw_stage1_ahead = false;
            let mut saw_purple_rising_bubble = false;

            for t in 0..95u32 {
                step(&mut b, &mut l, if t >= 2 { keys::A } else { 0 }, 0);
                let p0 = b.player(0).unwrap();
                assert_ne!(
                    b.objects.get(p0).anim,
                    0x36,
                    "PoisFace must keep MegaMan in Style idle pose, never buster pose 0x36"
                );
                if let Some(mr) = find_obj(&b, "poison/mask-visual") {
                    let mo = b.objects.get(mr);
                    let sp = b.objects.sprite(mr);
                    assert_eq!(mo.pos.z, 0, "PoisFace mask must sit at z = 0");
                    assert_eq!(sp.look.shadow, Shadow::WithSprite);
                    assert_eq!(sp.look.palette, 1, "PoisFace uses palette 1");
                    assert!(sp.look.hflip, "10-10 raw art faces left, so Side 0 mask must hflip right");
                    if mo.anim == 1 {
                        assert_eq!(mo.panel.x, 2, "Stage 0 anim 1 plays on owner's panel (2,2)");
                        assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 1000, "Stage 0 must not drain HP yet");
                        saw_stage0_on_owner = true;
                    } else if mo.anim == 2 {
                        assert_eq!(mo.panel.x, 3, "Stage 1 anim 2 steps 1 panel ahead to (3,2)");
                        saw_stage1_ahead = true;
                    }
                }
                for r in b.objects.in_order() {
                    if saito_match::ids::local(&content.defs.kind(b.objects.get(r).kind).key) == "rising-bubble" {
                        let sp = b.objects.sprite(r);
                        assert_eq!(sp.look.palette, 1, "PoisFace gas must use purple poison palette 1");
                        if b.objects.get(r).pos.z > 0 {
                            saw_purple_rising_bubble = true;
                        }
                    }
                }
            }
            assert!(saw_stage0_on_owner, "PoisFace must play Stage 0 anim 1 on owner's panel");
            assert!(saw_stage1_ahead, "PoisFace must step ahead into Stage 1 anim 2 after 53t");
            assert!(saw_purple_rising_bubble, "PoisFace must spawn rising purple poison puffs");
            assert_eq!(
                b.objects.get(b.player(1).unwrap()).hp,
                1000,
                "PoisFace anchored at (3,2) covers 2x3 cols 3..=4 and must NOT drain col 5"
            );

            // Move p1 into (4, 1) (inside 2x3 cols 3..=4 x rows 1..=3): must drain HP!
            warp_player(&mut b, 1, 4, 1);
            for _ in 0..15 {
                step(&mut b, &mut l, keys::A, 0);
            }
            let hp_after_drain = b.objects.get(b.player(1).unwrap()).hp;
            assert!(hp_after_drain < 1000, "PoisFace must drain opponent inside 2x3 ahead at (4,1)");

            // A6BE 0x080DC3B4: PoisFace mask has Guard — non-breaking Cannon clangs harmlessly; Breaking Hammer shatters it!
            warp_player(&mut b, 1, 5, 2);
            for t in 0..35 {
                step(&mut b, &mut l, keys::A, if t == 0 { keys::A } else { 0 });
            }
            assert!(find_obj(&b, "poison/mask-visual").is_some(), "PoisFace Guard must block non-breaking Cannon");

            warp_player(&mut b, 1, 4, 2);
            load_hand(&mut b, 1, &["hammer"]);
            for t in 0..35 {
                step(&mut b, &mut l, keys::A, if t == 2 { keys::A } else { 0 });
            }
            assert!(find_obj(&b, "poison/mask-visual").is_none(), "1-HP PoisFace mask must break when hit by Breaking Hammer");
            let p0_c = b.collision.get(b.objects.get(b.player(0).unwrap()).collision.unwrap());
            assert_eq!(p0_c.f1 & f1::USING_ACTION, 0, "MegaMan must exit PoisFace channel immediately when mask breaks");
        }

        // 2. PoisMask (`regions.row` 1x6 ahead): drains same row `(5, 2)`, does NOT drain `(4, 1)`.
        {
            let (mut b, mut l) = new_fight();
            warp_player(&mut b, 1, 4, 1);
            load_hand(&mut b, 0, &["poismask"]);
            for t in 0..80 {
                step(&mut b, &mut l, if t >= 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 1000, "PoisMask row 2 must NOT drain row 1");
            warp_player(&mut b, 1, 5, 2);
            for _ in 0..15 {
                step(&mut b, &mut l, keys::A, 0);
            }
            assert!(b.objects.get(b.player(1).unwrap()).hp < 1000, "PoisMask row 2 must drain opponent at (5,2)");
        }

        // 3. Yo-Yo1..3: spawns on tick 1 at `z = +8px`, `Shadow::Ground`, unflipped, highlights panel,
        //    does NOT clamp off-grid tip to col 6, hits submerged targets, and explodes on RockCube!
        {
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &["yo-yo1"]);
            let mut action_start_tick: Option<u32> = None;
            let mut spawn_tick: Option<u32> = None;
            let mut saw_highlight = false;

            for t in 0..80u32 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                let p0 = b.player(0).unwrap();
                if b.objects.get(p0).anim == 0x36 && action_start_tick.is_none() {
                    action_start_tick = Some(t);
                }
                if let Some(yr) = find_obj(&b, "yoyo/spinner") {
                    if spawn_tick.is_none() {
                        spawn_tick = Some(t);
                        let yo = b.objects.get(yr);
                        let ysp = b.objects.sprite(yr);
                        assert_eq!(yo.pos.z, 0x08_0000, "Yo-Yo must spawn at z = +8px to align with 0x36 launcher barrel");
                        assert_eq!(ysp.look.shadow, Shadow::Ground, "Yo-Yo must use ground shadow");
                        assert!(!ysp.look.hflip, "Yo-Yo wheel must be unflipped on Side 0");
                    }
                }
                for x in 1..=6u8 {
                    if b.field.panel(x, 2).unwrap().highlight != 0 {
                        saw_highlight = true;
                    }
                }
            }
            assert_eq!(
                spawn_tick.unwrap() - action_start_tick.unwrap(),
                1,
                "Yo-Yo must spawn 1 tick after pose 0x36 starts (ROM 0x080B32D2, no 5-tick delay)"
            );
            assert!(saw_highlight, "Yo-Yo must highlight panels while its hitbox is armed");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 880, "Yo-Yo1 from (2,2) deals 3x40=120 at tip (5,2)");
        }

        // Off-grid trajectory check: thrown from (3, 2) with enemy at (5, 2) -> only 2 pass-through hits (80 dmg)!
        // Thrown from (4, 2) with enemy at (6, 2) -> tip is off-grid col 7 (NO clamp to col 6!), so col 6 takes 2x40=80!
        {
            let (mut b, mut l) = new_fight();
            warp_player(&mut b, 0, 3, 2);
            warp_player(&mut b, 1, 5, 2);
            load_hand(&mut b, 0, &["yo-yo1"]);
            for t in 0..80 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 920, "Yo-Yo1 passing through (5,2) deals 2x40=80 (out + back)");

            let (mut b2, mut l2) = new_fight();
            warp_player(&mut b2, 0, 4, 2);
            warp_player(&mut b2, 1, 6, 2);
            load_hand(&mut b2, 0, &["yo-yo1"]);
            for t in 0..80 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 920, "Yo-Yo1 from (4,2) spins at off-grid col 7, dealing 2x40=80 at (6,2)");
        }

        // Submerged miss + Shadow pierce + Guard disarm (`0x1`) without exploding Yo-Yo (`CLASH_HIT_FLAGS = 0x2` Breaking ONLY).
        {
            // Yo-Yo uses `slash_object` (NO `thrown` bit 0x8) -> misses real `mole1` submerged target.
            let (mut b, mut l) = new_fight();
            let p1 = b.player(1).unwrap();
            load_hand(&mut b, 1, &["mole1"]);
            for t in 0..160 {
                step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
                let c1 = b.objects.get(p1).collision.unwrap();
                if !b.is_dimmed() && b.collision.get(c1).status_timers[saito_battle::collision::timer::SUBMERGED] > 0 {
                    break;
                }
            }
            load_hand(&mut b, 0, &["yo-yo2"]);
            for t in 0..80 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.objects.get(p1).hp, 1000, "Yo-Yo2 (`slash_object`) must miss submerged Mole target");

            // Yo-Yo (`slash_object`) DOES pierce Shadow (3x50 = 150 dmg).
            let (mut bs, mut ls) = new_fight();
            let p1s = bs.player(1).unwrap();
            load_hand(&mut bs, 1, &["shadow"]);
            for t in 0..160 {
                step(&mut bs, &mut ls, 0, if t == 2 { keys::A } else { 0 });
                if !bs.is_dimmed() && bs.objects.sprite(p1s).look.color_shader == 0xFFFF {
                    break;
                }
            }
            load_hand(&mut bs, 0, &["yo-yo2"]);
            for t in 0..80 {
                step(&mut bs, &mut ls, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(bs.objects.get(p1s).hp, 850, "Yo-Yo2 (`slash_object`) must pierce Shadow for 3x50=150");

            // Guard check: warp p1 to (3, 2) with f1::GUARD set -> Yo-Yo3 deals 0 dmg and disarms without exploding (`A6BE 0x080DD280`)!
            let (mut b2, mut l2) = new_fight();
            warp_player(&mut b2, 1, 3, 2);
            let p1_2 = b2.player(1).unwrap();
            let c1_2 = b2.objects.get(p1_2).collision.unwrap();
            b2.collision.get_mut(c1_2).f1 |= f1::GUARD;
            load_hand(&mut b2, 0, &["yo-yo3"]);
            let mut saw_yoyo_spawn = false;
            for t in 0..15 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
                if find_obj(&b2, "yoyo/spinner").is_some() {
                    saw_yoyo_spawn = true;
                }
            }
            assert!(saw_yoyo_spawn, "Yo-Yo3 must spawn onto (3,2)");
            assert!(find_obj(&b2, "yoyo/spinner").is_some(), "Guarded target must disarm Yo-Yo3 without exploding it (Breaking 0x2 only)");
            assert_eq!(b2.objects.get(p1_2).hp, 1000, "Guarded Yo-Yo3 must deal 0 HP damage");
        }

        // 4. IceWave1..3: continuous sine-wave trajectory (`z = +24px`, `Shadow::Ground`, 2.0 px/t X step,
        //    smooth <= 3px/t Y sine step — NEVER 24px/40px broken-line panel warps!), sweeps both rows per col,
        //    and shatters on hit.
        {
            let (mut b, mut l) = new_fight();
            // Place p0 at (2, 1) (row 1 -> deterministic downward sine wave across rows 1 & 2) and p1 out of the way at (6, 3).
            warp_player(&mut b, 0, 2, 1);
            warp_player(&mut b, 1, 6, 3);
            load_hand(&mut b, 0, &["icewave1"]);
            let mut action_start: Option<u32> = None;
            let mut spawn_tick: Option<u32> = None;
            let mut prev_pos: Option<(i32, i32)> = None;
            let mut min_y = i32::MAX;
            let mut max_y = i32::MIN;
            let mut visited_3_2 = false;
            let mut visited_4_2 = false;
            let mut saw_highlight = false;

            for t in 0..120u32 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                let p0 = b.player(0).unwrap();
                if b.objects.get(p0).anim == 0x36 && action_start.is_none() {
                    action_start = Some(t);
                }
                if let Some(ir) = find_obj(&b, "magnum/icewave") {
                    let io = b.objects.get(ir);
                    let isp = b.objects.sprite(ir);
                    assert_eq!(io.pos.z, 0x18_0000, "IceWave must float at z = +24px");
                    assert_eq!(isp.look.shadow, Shadow::Ground, "IceWave must project ground shadow");
                    if spawn_tick.is_none() {
                        spawn_tick = Some(t);
                    }
                    if let Some((px, py)) = prev_pos {
                        assert_eq!(
                            io.pos.x - px,
                            0x02_0000,
                            "IceWave1 must advance smoothly at +2.0 px/tick (no 40px teleports)"
                        );
                        let dy = (io.pos.y - py).abs();
                        assert!(
                            dy <= 0x03_0000,
                            "IceWave1 Y must vary smoothly along sine wave (got jump of {:#x})",
                            dy
                        );
                    }
                    prev_pos = Some((io.pos.x, io.pos.y));
                    min_y = min_y.min(io.pos.y);
                    max_y = max_y.max(io.pos.y);
                    if (io.panel.x, io.panel.y) == (3, 2) {
                        visited_3_2 = true;
                    }
                    if (io.panel.x, io.panel.y) == (4, 2) {
                        visited_4_2 = true;
                    }
                }
                for y in 1..=2u8 {
                    for x in 3..=6u8 {
                        if b.field.panel(x, y).unwrap().highlight != 0 {
                            saw_highlight = true;
                        }
                    }
                }
            }
            assert_eq!(spawn_tick.unwrap() - action_start.unwrap(), 1, "IceWave spawns 1 tick after pose 0x36");
            assert_eq!(min_y, 4 << 16, "Sine wave from row 1 starts at row 1 center (y = 4px)");
            assert_eq!(
                max_y,
                (16 << 16) + 255 * 0x0C00,
                "Sine wave from row 1 peaks at GBA fixed-point sin[63]=255 (27.953125px)"
            );
            assert!(visited_3_2 && visited_4_2, "Continuous sine wave from (2,1) sweeps through (3,2) and (4,2)");
            assert!(saw_highlight, "IceWave highlights active panel");

            // Verify hitting opponent at (4, 2) when fired from (2, 1) (previously skipped by diagonal teleport!)
            let (mut b2, mut l2) = new_fight();
            warp_player(&mut b2, 0, 2, 1);
            warp_player(&mut b2, 1, 4, 2);
            load_hand(&mut b2, 0, &["icewave2"]);
            for t in 0..60 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 900, "IceWave2 from (2,1) must hit opponent at (4,2) for 100 dmg");
            assert!(find_obj(&b2, "magnum/icewave").is_none(), "IceWave2 must shatter and destroy upon hitting Navi");
        }
    }

    #[test]
    fn exe3_priority1_sensor_bombs_totem_spice_rom_fidelity() {
        use saito_battle::collision::{f1, timer};
        use saito_battle::field::PanelType;
        use saito_battle::input::keys;
        use saito_battle::object::flags as obj_flags;
        use saito_battle::object::sprite::Shadow;
        use saito_content_api::AssetKind;

        let content = exe3_content();
        let compat = Compat::exe3();
        let chip_id = |name: &str| {
            content
                .defs
                .chip_by_key(&format!("exe3/{name}"))
                .or_else(|| content.defs.chip_by_key(name))
                .unwrap_or_else(|| panic!("missing chip {name}"))
        };
        let panel_of = |name: &str| {
            let idx = content
                .rules()
                .panels
                .names
                .iter()
                .position(|n| n == name)
                .unwrap_or_else(|| panic!("missing panel {name}"));
            PanelType(idx as u8)
        };
        let sprite_local = |b: &Battle, r: saito_battle::object::ObjectRef| -> Option<&str> {
            let h = b.objects.sprite(r).id?;
            let full = content.assets.name(AssetKind::Sprite, h.0)?;
            Some(saito_match::ids::local(full))
        };
        let new_fight = || -> (Battle, saito_battle::custom::Lockstep) {
            let setup_line = build_setup_line(compat);
            let Line::Setup(setup) = parse_line(&setup_line).unwrap() else { panic!("expected setup") };
            let round_setup = setup_of(&setup, &content, compat).unwrap();
            let mut b = Battle::new(round_setup, content.clone());
            let mut layers = saito_battle::custom::Lockstep::new(&b);
            for t in 0..400 {
                let mut raw = [PlayerTick::default(); 2];
                if b.round.mode == saito_battle::battle::mode::CUSTOM {
                    if t % 8 == 0 {
                        raw[0].held = keys::START;
                        raw[1].held = keys::START;
                    } else if t % 8 == 4 {
                        raw[0].held = keys::A;
                        raw[1].held = keys::A;
                    }
                }
                let input = layers.input(&b, &raw);
                b.tick(&input, TickEvents::default());
                layers.follow(&b);
                if b.round.mode == saito_battle::battle::mode::FIGHTING
                    && b.fight.state == saito_battle::battle::fight::FIGHTING
                {
                    break;
                }
            }
            assert_eq!(b.fight.state, saito_battle::battle::fight::FIGHTING);
            (b, layers)
        };
        let load_hand = |b: &mut Battle, side: usize, chips: &[&str]| {
            let mut ids = [None; 6];
            let mut dmg = [0u16; 6];
            let mut count = 0u8;
            for (i, &name) in chips.iter().enumerate().take(5) {
                let cid = chip_id(name);
                ids[i] = Some(cid);
                dmg[i] = content.defs.chip(cid).record.damage;
                count += 1;
            }
            b.hands[side].ids = ids;
            b.hands[side].damage = dmg;
            b.hands[side].cursor = 0;
            if let Some(p) = b.player(side as u8) {
                b.objects.get_mut(p).chips_held = count;
            }
        };
        let step = |b: &mut Battle, layers: &mut saito_battle::custom::Lockstep, p0: u16, p1: u16| {
            let raw = [
                PlayerTick { held: p0, ..Default::default() },
                PlayerTick { held: p1, ..Default::default() },
            ];
            let input = layers.input(b, &raw);
            b.tick(&input, TickEvents::default());
            layers.follow(b);
        };
        let find_obj = |b: &Battle, local_kind: &str| -> Option<saito_battle::object::ObjectRef> {
            b.objects
                .in_order()
                .into_iter()
                .find(|&r| saito_match::ids::local(&content.defs.kind(b.objects.get(r).kind).key) == local_kind)
        };
        let warp_player = |b: &mut Battle, side: u8, x: u8, y: u8| {
            let p = b.player(side).unwrap();
            let (px, py) = saito_battle::kinds::player::panel_coordinates(x, y);
            let o = b.objects.get_mut(p);
            o.panel.x = x;
            o.panel.y = y;
            o.future_panel = o.panel;
            o.pos.x = px;
            o.pos.y = py;
            b.update_collision_panels(p);
        };

        // 1. Sensor1..3: single-hit per beam segment (NEVER multi-tick instant kill!), 14-09 warp-in ring,
        //    piercing_break + 90t Paralyze, diagonal anims for Sensor2/3, and Sensor3 re-arm!
        {
            let (mut b, mut l) = new_fight();
            // Put P1 on Guard + mercy flash at (5, 2) right in Sensor1's straight line: Sensor1 must pierce both and hit ONCE for 100!
            let p1 = b.player(1).unwrap();
            let c1 = b.objects.get(p1).collision.unwrap();
            b.collision.get_mut(c1).f1 |= f1::GUARD | f1::FLASHING;
            b.collision.get_mut(c1).status_timers[timer::FLASH] = 120;
            load_hand(&mut b, 0, &["sensor1"]);
            let mut saw_warp_in_ring = false;
            let mut max_paralyze = 0u16;
            for t in 0..290u32 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                for r in b.objects.in_order() {
                    if sprite_local(&b, r) == Some("immobilized") && b.objects.get(r).anim == 1 {
                        saw_warp_in_ring = true;
                    }
                }
                max_paralyze = max_paralyze.max(b.collision.get(c1).status_timers[timer::PARALYZE]);
            }
            assert!(saw_warp_in_ring, "Sensor dimming controller must spawn 14-09 anim 1 warp-in ring");
            // Note: P1 in `build_setup_line` is Aqua Custom Style, so 100 Elec deals 200 once (never multi-tick instant kill!).
            assert_eq!(
                b.objects.get(p1).hp,
                800,
                "Sensor1 must deal 100x2=200 damage ONCE to Aqua P1 (not multi-hit instant kill!) and pierce Guard+Flash"
            );
            assert!(max_paralyze > 0 && max_paralyze <= 90, "Sensor1 must inflict 90-tick Paralyze (got {max_paralyze})");
            assert!(find_obj(&b, "elec/sensor-turret").is_none(), "Sensor1 must despawn after 64t beam + 60t cooldown");

            // Sensor2 on row 1 `(3, 1)` uses angled idle anim 5, fires anim 6 -> beam anim 2 diagonally onto `(5, 3)`.
            let (mut b2, mut l2) = new_fight();
            warp_player(&mut b2, 0, 2, 1);
            warp_player(&mut b2, 1, 5, 1); // out of diagonal ray first
            load_hand(&mut b2, 0, &["sensor2"]);
            for t in 0..130 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
            }
            let sr = find_obj(&b2, "elec/sensor-turret").expect("Sensor2 turret at (3,1)");
            assert_eq!(b2.objects.get(sr).anim, 5, "Sensor2 on row 1 must use down-diagonal idle anim 5");
            assert_eq!(b2.objects.sprite(sr).look.shadow, Shadow::Ground);
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 1000, "Sensor2 at (3,1) must NOT scan straight row 1");
            // Move P1 onto diagonal `(5, 3)`: `(3,1) -> (4,2) -> (5,3)` triggers Sensor2 once for 130x2=260 dmg vs Aqua P1!
            warp_player(&mut b2, 1, 5, 3);
            for _ in 0..70 {
                step(&mut b2, &mut l2, 0, 0);
            }
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 740, "Sensor2 diagonal beam must hit (5,3) once for 130x2=260");

            // Sensor3 re-arms after firing + cooldown and hits a second time!
            let (mut b3, mut l3) = new_fight();
            warp_player(&mut b3, 0, 2, 2);
            warp_player(&mut b3, 1, 5, 2);
            load_hand(&mut b3, 0, &["sensor3"]);
            for t in 0..350 {
                step(&mut b3, &mut l3, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(find_obj(&b3, "elec/sensor-turret").is_some(), "Sensor3 must survive and re-arm");
            assert_eq!(
                b3.objects.get(b3.player(1).unwrap()).hp,
                480,
                "Sensor3 must hit once for 130x2=260, wait 64t beam + 60t cooldown, re-arm, and hit a second time for 2x260=520"
            );
        }

        // 2. MiniBomb / TrplBomb / CannBall / BlkBomb1: exact X release (`pos.x + facing*4px`, `pos.z + 48px`)
        //    and 100% 1P/2P horizontal mirror symmetry!
        {
            let record_minibomb_arc = |side: usize| -> Vec<(i32, i32)> {
                let (mut b, mut l) = new_fight();
                warp_player(&mut b, 0, 2, 2);
                warp_player(&mut b, 1, 5, 2);
                load_hand(&mut b, side, &["minibomb"]);
                let mut pts = Vec::new();
                for t in 0..65 {
                    let p0_k = if side == 0 && t == 2 { keys::A } else { 0 };
                    let p1_k = if side == 1 && t == 2 { keys::A } else { 0 };
                    step(&mut b, &mut l, p0_k, p1_k);
                    if let Some(br) = find_obj(&b, "bomb") {
                        let bo = b.objects.get(br);
                        if bo.flags & obj_flags::VISIBLE != 0 {
                            pts.push((bo.pos.x, bo.pos.z));
                        }
                    }
                }
                let victim = b.player((side ^ 1) as u8).unwrap();
                assert_eq!(b.objects.get(victim).hp, 950, "MiniBomb from side {side} must hit 3 panels ahead for 50");
                pts
            };
            let arc0 = record_minibomb_arc(0);
            let arc1 = record_minibomb_arc(1);
            assert_eq!(arc0.len(), 42, "MiniBomb is visible for 2t flight_delay + 40t arc = 42 frames (A6BE 0x080B1604 / 0x080D600C)");
            assert_eq!(arc0.len(), arc1.len(), "1P and 2P MiniBomb flight frame counts must match");
            assert_eq!(arc0[0].0, -56 * 0x10000, "Side 0 MiniBomb holds +4px ahead of MegaMan during flight_delay");
            assert_eq!(
                arc0.iter().find(|&&(x, _)| x != -56 * 0x10000).map(|&(x, _)| x),
                Some((-56 * 0x10000) + 0x2E666),
                "Side 0 MiniBomb first arc step must move from +4px ahead (-56px + vel.x), never shifted left!"
            );
            for (i, ((x0, z0), (x1, z1))) in arc0.iter().zip(arc1.iter()).enumerate() {
                assert_eq!(*x0, -*x1, "1P vs 2P MiniBomb X must be exact mirror at flight tick {i}");
                assert_eq!(*z0, *z1, "1P vs 2P MiniBomb Z must be identical at flight tick {i}");
            }

            // TrplBomb: 3x50 = 150 (`hit_mod = 0` wide blast).
            let (mut b, mut l) = new_fight();
            warp_player(&mut b, 1, 5, 1);
            load_hand(&mut b, 0, &["trplbomb"]);
            for t in 0..120 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 850, "TrplBomb wide blast deals 3x50=150 to (5,1)");

            // CannBall off-grid check: thrown from (4, 2) with enemy at (6, 2) -> flies to col 7 off-grid (NO clamp to col 6!).
            let (mut b2, mut l2) = new_fight();
            warp_player(&mut b2, 0, 4, 2);
            warp_player(&mut b2, 1, 6, 2);
            load_hand(&mut b2, 0, &["cannball"]);
            for t in 0..70 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 1000, "CannBall from (4,2) must fly off-grid to col 7, not clamp to (6,2)");

            // BlkBomb1 area-wide Fire detonation (`0x82` enemy area): BlkBomb at (4, 2) ignited by Fire hits P1 at (6, 3) outside 3x3!
            let (mut b3, mut l3) = new_fight();
            warp_player(&mut b3, 0, 1, 2);
            warp_player(&mut b3, 1, 6, 3);
            load_hand(&mut b3, 0, &["blkbomb1", "heatshot"]);
            for t in 0..80 {
                step(&mut b3, &mut l3, if t == 2 { keys::A } else { 0 }, 0);
            }
            let bb = find_obj(&b3, "trap/blkbomb").expect("BlkBomb1 at (4,2)");
            assert_eq!(b3.objects.get(bb).panel.x, 4);
            assert_eq!(b3.objects.sprite(bb).look.shadow, Shadow::Ground);
            for t in 0..45 {
                step(&mut b3, &mut l3, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(
                b3.objects.get(b3.player(1).unwrap()).hp,
                880,
                "BlkBomb1 at (4,2) ignited by Fire must blast the entire enemy area (`0x82`), hitting P1 at (6,3) outside 3x3!"
            );
        }

        // 3. Totem2: instant non-buster placement, `Shadow::Ground`, Wood body, `-16px`/`-20px` continuous flame stream,
        //    and `anim 0 -> 1 -> 2 -> 3` rotation + 120 HP heal!
        {
            let (mut b, mut l) = new_fight();
            let p0 = b.player(0).unwrap();
            b.objects.get_mut(p0).hp = 500;
            load_hand(&mut b, 0, &["totem2"]);
            let mut saw_anim1_spin = false;
            let mut saw_anim2_heal_face = false;
            let mut saw_anim3_spin_back = false;
            let mut saw_flame_offset = false;
            let (p4_cx, _) = saito_battle::kinds::player::panel_coordinates(4, 2);

            for t in 0..240u32 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                assert!(
                    !(0x0C..=0x13).contains(&b.objects.get(p0).anim),
                    "Totem placement must NEVER put MegaMan into buster_shoot pose"
                );
                if let Some(tr) = find_obj(&b, "totem/totem") {
                    let to = b.objects.get(tr);
                    assert_eq!(b.objects.sprite(tr).look.shadow, Shadow::Ground, "Totem must use ground shadow");
                    assert_eq!(to.element, 4, "Totem body must be Wood element (4)");
                    if to.anim == 1 {
                        saw_anim1_spin = true;
                    } else if to.anim == 2 {
                        saw_anim2_heal_face = true;
                    } else if to.anim == 3 {
                        saw_anim3_spin_back = true;
                    }
                }
                if let Some(fr) = find_obj(&b, "totem/totem-flame") {
                    let fo = b.objects.get(fr);
                    if fo.panel.x == 4 {
                        assert_eq!(fo.pos.x, p4_cx - 0x10_0000, "Totem flame at (4,2) must shift 16px back toward Totem");
                        assert_eq!(fo.pos.z, -0x14_0000, "Totem flame must spawn at z = -20px to align with Totem mouth");
                        saw_flame_offset = true;
                    }
                }
            }
            assert!(saw_flame_offset, "Totem must spawn shifted mouth-height flame segments");
            assert!(saw_anim1_spin && saw_anim3_spin_back && !saw_anim2_heal_face, "Totem2 must play anim 1 -> anim 3 rotation without anim 2 (A6BE 0x080E8D28..0x080E8DA8)");
            assert_eq!(b.objects.get(p0).hp, 620, "Totem2 first cycle must heal owner +120 HP (500 -> 620)");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 720, "Totem2 two fire cycles deal 2x140=280 to (5,2)");
        }

        // 4. Spice1: `10-11` (`spice-powder`) sprite, 0-tick skip over grassless columns 1..4, and 480t Confuse!
        {
            let (mut b, mut l) = new_fight();
            let grass = panel_of("grass");
            {
                let p = b.field.panel_mut(5, 2).unwrap();
                p.kind = grass;
                p.display_kind = grass;
            }
            load_hand(&mut b, 0, &["spice1"]);
            let p1 = b.player(1).unwrap();
            let c1 = b.objects.get(p1).collision.unwrap();
            let mut hit_tick: Option<u32> = None;
            let mut saw_10_11_fx = false;
            let mut max_confuse = 0u16;
            for t in 0..10u32 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                for r in b.objects.in_order() {
                    if sprite_local(&b, r) == Some("spice-powder") {
                        saw_10_11_fx = true;
                    }
                }
                if b.objects.get(p1).hp < 1000 && hit_tick.is_none() {
                    hit_tick = Some(t);
                }
                max_confuse = max_confuse.max(b.collision.get(c1).status_timers[timer::CONFUSE]);
            }
            assert!(saw_10_11_fx, "Spice1 must spawn sprite 10-11 (`spice-powder`)");
            let ht = hit_tick.expect("Spice1 must hit col 5 within 2 ticks by skipping grassless cols 1..4 in 0 ticks");
            assert!(ht <= 4, "Spice1 must skip grassless cols 1..4 in 0 ticks (hit at tick {ht})");
            assert!(max_confuse > 400, "Spice1 must inflict 480-tick Confuse status (got {max_confuse})");
        }
    }

    #[test]
    fn exe3_full_audit_rom_fidelity_regressions() {
        use saito_battle::battle::Battle;
        use saito_battle::collision::{f1, timer};
        use saito_battle::field::PanelType;
        use saito_battle::input::keys;
        use saito_battle::object::flags as obj_flags;
        use saito_battle::object::sprite::Shadow;
        use saito_battle::{PlayerTick, TickEvents};

        let content = exe3_content();
        let compat = Compat::exe3();
        let chip_id = |name: &str| {
            content
                .defs
                .chip_by_key(&format!("exe3/{name}"))
                .or_else(|| content.defs.chip_by_key(name))
                .unwrap_or_else(|| panic!("missing chip {name}"))
        };
        let panel_of = |name: &str| {
            let idx = content
                .rules()
                .panels
                .names
                .iter()
                .position(|n| n == name)
                .unwrap_or_else(|| panic!("missing panel {name}"));
            PanelType(idx as u8)
        };

        let new_fight = || -> (Battle, saito_battle::custom::Lockstep) {
            let setup_line = build_setup_line(compat);
            let Line::Setup(setup) = parse_line(&setup_line).unwrap() else { panic!("expected setup") };
            let round_setup = setup_of(&setup, &content, compat).unwrap();
            let mut b = Battle::new(round_setup, content.clone());
            let mut layers = saito_battle::custom::Lockstep::new(&b);
            for t in 0..400 {
                let mut raw = [PlayerTick::default(); 2];
                if b.round.mode == saito_battle::battle::mode::CUSTOM {
                    if t % 8 == 0 {
                        raw[0].held = keys::START;
                        raw[1].held = keys::START;
                    } else if t % 8 == 4 {
                        raw[0].held = keys::A;
                        raw[1].held = keys::A;
                    }
                }
                let input = layers.input(&b, &raw);
                b.tick(&input, TickEvents::default());
                layers.follow(&b);
                if b.round.mode == saito_battle::battle::mode::FIGHTING
                    && b.fight.state == saito_battle::battle::fight::FIGHTING
                {
                    break;
                }
            }
            assert_eq!(b.fight.state, saito_battle::battle::fight::FIGHTING);
            (b, layers)
        };
        let load_hand = |b: &mut Battle, side: usize, chips: &[&str]| {
            let mut ids = [None; 6];
            let mut dmg = [0u16; 6];
            let mut count = 0u8;
            for (i, &name) in chips.iter().enumerate().take(5) {
                let cid = chip_id(name);
                ids[i] = Some(cid);
                dmg[i] = content.defs.chip(cid).record.damage;
                count += 1;
            }
            b.hands[side].ids = ids;
            b.hands[side].damage = dmg;
            b.hands[side].attack_bonus = [0; 6];
            b.hands[side].cursor = 0;
            if let Some(p) = b.player(side as u8) {
                b.objects.get_mut(p).chips_held = count;
            }
        };
        let step = |b: &mut Battle, layers: &mut saito_battle::custom::Lockstep, p0: u16, p1: u16| {
            let raw = [
                PlayerTick { held: p0, ..Default::default() },
                PlayerTick { held: p1, ..Default::default() },
            ];
            let input = layers.input(b, &raw);
            b.tick(&input, TickEvents::default());
            layers.follow(b);
        };
        let find_obj = |b: &Battle, local_kind: &str| -> Option<saito_battle::object::ObjectRef> {
            b.objects
                .in_order()
                .into_iter()
                .find(|&r| saito_match::ids::local(&content.defs.kind(b.objects.get(r).kind).key) == local_kind)
        };
        let warp_player = |b: &mut Battle, side: u8, x: u8, y: u8| {
            let p = b.player(side).unwrap();
            let (px, py) = saito_battle::kinds::player::panel_coordinates(x, y);
            let o = b.objects.get_mut(p);
            o.panel.x = x;
            o.panel.y = y;
            o.future_panel = o.panel;
            o.pos.x = px;
            o.pos.y = py;
            b.update_collision_panels(p);
        };

        // 1. Spreader family (`0x080B2FC0`): uses CHIP's intrinsic `attack_element`, NOT MegaMan's Style `element`!
        //    (`P0` = Heat Guts [Fire], `P1` = Aqua Custom [Aqua]):
        //    - P0 firing `Bubbler` (Aqua, 60) vs Aqua P1 deals 60 (1x Aqua, NOT 30 half-Fire!).
        //    - P1 firing `HeatShot` (Fire, 80) vs Fire P0 deals 80 (1x Fire, NOT 160 2x-Aqua!).
        {
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &["bubbler"]);
            load_hand(&mut b, 1, &["heatshot"]);
            for t in 0..40 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 940, "HeatGuts P0 Bubbler must carry Aqua element (60 vs Aqua P1)");
            for t in 0..40 {
                step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
            }
            assert_eq!(b.objects.get(b.player(0).unwrap()).hp, 960, "AquaCustom P1 HeatShot must carry Fire element (40 vs Fire P0, NOT 80 2x-Aqua)");
        }

        // 2. PanlOut3 (`0x080B2344`): front-solid precondition + `field.break_empty` spares occupied panels completely!
        {
            let broken = panel_of("broken");
            let missing = panel_of("missing");
            let normal = panel_of("normal");
            let (mut b, mut l) = new_fight();
            {
                let p = b.field.panel_mut(3, 2).unwrap();
                p.kind = missing;
                p.display_kind = missing;
                p.flags &= !0x10;
            }
            load_hand(&mut b, 0, &["panlout3"]);
            for t in 0..30 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.field.panel(3, 1).unwrap().kind, normal, "PanlOut3 must dud when front panel (3,2) is broken");

            let (mut b2, mut l2) = new_fight();
            b2.field.panel_mut(3, 1).unwrap().alliance = 1;
            warp_player(&mut b2, 1, 3, 1);
            load_hand(&mut b2, 0, &["panlout3"]);
            let mut break_fx = std::collections::BTreeSet::new();
            let mut saw_wrong_puff = false;
            for t in 0..35 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
                for r in b2.objects.in_order() {
                    if r.pool == saito_battle::object::Pool::Effect
                        && let Some(h) = b2.objects.sprite(r).id
                    {
                        let name = b2.content.assets.name(saito_content_api::AssetKind::Sprite, h.0).map(saito_match::ids::local);
                        if name == Some("puff") {
                            saw_wrong_puff = true;
                        }
                        if name == Some("small-puff") {
                            let sp = b2.objects.sprite(r);
                            let o = b2.objects.get(r);
                            let px = ((o.pos.x >> 16) + 140) / 40;
                            let py = ((o.pos.y >> 16) + 20) / 24;
                            break_fx.insert((px, py, sp.anim, sp.look.palette));
                        }
                    }
                }
            }
            assert_eq!(b2.field.panel(3, 1).unwrap().kind, normal, "PanlOut3 must leave occupied (3,1) Normal (never cracked)");
            assert_eq!(b2.field.panel(3, 2).unwrap().kind, broken, "PanlOut3 breaks unoccupied (3,2)");
            assert_eq!(b2.field.panel(3, 3).unwrap().kind, broken, "PanlOut3 breaks unoccupied (3,3)");
            assert!(!saw_wrong_puff, "PanlOut must not spawn 14-0d (`puff`)");
            assert_eq!(
                break_fx.into_iter().collect::<Vec<_>>(),
                vec![(3, 2, 1, 0), (3, 3, 1, 0)],
                "PanlOut break FX must be `small-puff` (14-02) anim 1 pal 0 on each broken panel (ROM SE 0x15)"
            );
        }

        // 3. GutImpct Hold-A 5-hit combo (`0x080B26CE`: `4 x 100 + 160 = 560` breaking + push!) & Rope1 `120t` Immobilize!
        {
            let (mut b, mut l) = new_fight();
            warp_player(&mut b, 0, 3, 2);
            warp_player(&mut b, 1, 4, 2);
            load_hand(&mut b, 0, &["gutimpct"]);
            for t in 0..100 {
                let p0 = match t {
                    2..=3 => keys::A | keys::LEFT,
                    4..=5 => keys::A | keys::B,
                    6..=7 => keys::A | keys::DOWN,
                    8..=9 => keys::A | keys::B,
                    10..=11 => keys::A | keys::DOWN,
                    12..=14 => keys::A | keys::B,
                    _ => 0,
                };
                step(&mut b, &mut l, p0, 0);
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 440, "GutImpct Hold-A combo deals 4x100 + 160 = 560 dmg");
            assert_eq!(b.objects.get(b.player(1).unwrap()).panel.x, 5, "GutImpct 5th finisher pushes P1 1 panel back to (5,2)");

            let (mut b2, mut l2) = new_fight();
            warp_player(&mut b2, 0, 3, 2);
            warp_player(&mut b2, 1, 4, 2);
            load_hand(&mut b2, 0, &["rope1"]);
            let c1 = b2.objects.get(b2.player(1).unwrap()).collision.unwrap();
            let mut max_bind = 0u16;
            let mut saw_vine_flag = false;
            let mut saw_vine_visual = false;
            for t in 0..70 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
                let c = b2.collision.get(c1);
                if c.f1 & saito_battle::collision::f1::VINE_BOUND != 0 {
                    saw_vine_flag = true;
                    max_bind = max_bind.max(c.status_timers[timer::PARALYZE]);
                }
                saw_vine_visual |= find_obj(&b2, "vine-visual").is_some();
            }
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 950, "Rope1 deals 50 Wood damage");
            assert!(saw_vine_flag, "Rope1 must set VINE_BOUND (0x30, A6BE 0x080B4EF8)");
            assert!(saw_vine_visual, "Rope1 must spawn wood-vines overlay (EffectObj 0x16)");
            assert!(max_bind > 100 && max_bind <= 120, "Rope1 inflicts 120-tick Vine Bind (got {max_bind})");
        }

        // 4. Boomer1 (`Shadow::Ground`, continuous perimeter sweep) & Lance (0t spawn + 64px slide-in)!
        {
            let (mut b, mut l) = new_fight();
            warp_player(&mut b, 1, 5, 3);
            load_hand(&mut b, 0, &["boomer1"]);
            let mut saw_ground = false;
            for t in 0..100 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                if let Some(br) = find_obj(&b, "yoyo/boomerang") {
                    assert_eq!(b.objects.sprite(br).look.shadow, Shadow::Ground);
                    saw_ground = true;
                }
            }
            assert!(saw_ground, "Boomer1 must spawn yoyo/boomer with ground shadow");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 940, "Boomer1 perimeter sweep hits P1 on bottom row (5,3) for 60");

            let (mut b2, mut l2) = new_fight();
            warp_player(&mut b2, 1, 6, 2);
            load_hand(&mut b2, 0, &["lance"]);
            for t in 0..35 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 870, "Lance hits back-col P1 at (6,2) for 130 Wood");
        }

        // 5. RockCube + AirShot1 = 200 slide collision damage (`0x080DD320`) on BOTH 1P & 2P,
        //    Wind + Sand = 50-dmg sandstorm (`0x080D9206`), AntiRecv = 2x heal damage, FstGauge permanence!
        {
            for side in [0usize, 1usize] {
                let (mut b, mut l) = new_fight();
                load_hand(&mut b, side, &["rockcube", "airshot1"]);
                for t in 0..220 {
                    let k = if t == 2 || t == 160 { keys::A } else { 0 };
                    step(&mut b, &mut l, if side == 0 { k } else { 0 }, if side == 1 { k } else { 0 });
                }
                let victim = b.player((side ^ 1) as u8).unwrap();
                assert_eq!(
                    b.objects.get(victim).hp,
                    800,
                    "Side {side}: AirShot1 forgets its 20 dmg on RockCube (`0x080AFC7E`) and slides RockCube into opponent for 200 (1000 -> 800)!"
                );
            }

            // Wind + Sand panel -> 50 Null sandstorm damage (and does NOT Wind-push P1 to col 6)!
            let sand = panel_of("sand");
            let normal = panel_of("normal");
            let (mut b, mut l) = new_fight();
            b.field.panel_mut(4, 2).unwrap().kind = sand;
            b.field.panel_mut(4, 2).unwrap().display_kind = sand;
            load_hand(&mut b, 0, &["wind"]);
            for t in 0..160 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.field.panel(4, 2).unwrap().kind, normal, "Wind converts Sand panel (4,2) back to Normal");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 950, "Sand-upgraded Wind gust deals 50 Null damage");
            assert_eq!(b.objects.get(b.player(1).unwrap()).panel.x, 5, "Sandstorm gust must NOT Wind-push P1");

            // AntiRecv deals 2 * heal_amount (`Recov80` -> `160` dmg)!
            let (mut b2, mut l2) = new_fight();
            load_hand(&mut b2, 0, &["antirecv"]);
            load_hand(&mut b2, 1, &["recov80"]);
            for t in 0..340 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, if t == 150 { keys::A } else { 0 });
            }
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 840, "AntiRecv must punish Recov80 for 2x80 = 160 damage");

            // FstGauge permanence (`0x080FC2BC`): gauge speed stays fast (`rate > 0x10`) past 650 ticks!
            let (mut b3, mut l3) = new_fight();
            let base_rate = b3.gauge.rate;
            load_hand(&mut b3, 0, &["fstgauge"]);
            for t in 0..700 {
                step(&mut b3, &mut l3, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(
                b3.gauge.rate > base_rate,
                "FstGauge must stay permanent past 600 ticks (rate={}, base={})",
                b3.gauge.rate,
                base_rate
            );
        }

        // 6. CrsShld1 counter-bite (`160` dmg) & Needler2 mercy flash.
        {
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &["crsshld1"]);
            load_hand(&mut b, 1, &["cannon"]);
            for t in 0..90 {
                let p0 = if (2..=40).contains(&t) { keys::A } else { 0 };
                let p1 = if t == 8 { keys::A } else { 0 };
                step(&mut b, &mut l, p0, p1);
            }
            assert_eq!(b.objects.get(b.player(0).unwrap()).hp, 1000, "CrsShld1 guard blocks Cannon");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 840, "CrsShld1 counter-bite deals 160 to attacker");

            let (mut b2, mut l2) = new_fight();
            load_hand(&mut b2, 0, &["needler2"]);
            let c1 = b2.objects.get(b2.player(1).unwrap()).collision.unwrap();
            let mut max_flash = 0u16;
            for t in 0..190 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
                max_flash = max_flash.max(b2.collision.get(c1).status_timers[timer::FLASH]);
            }
            assert!(b2.objects.get(b2.player(1).unwrap()).hp < 1000, "Needler2 darts must hit P1");
            assert_eq!(max_flash, 119, "Needler2 volley variants 0..=2 all use hit_mod=3");
        }

        // 7. Dimmed Sword Navis (`ProtoMan`) pierce `Shadow` (`0x2B` `piercing_slash`), AND trigger `AntiSwrd` (`0x080B5160` `sword_spares=0`),
        //    plus `DesrtMan` diagonal `A+Right+Down` chord + Sand conversion & `FlamMan` `B+Up x2` command!
        {
            // (a) ProtoMan vs Shadow alone -> piercing_slash pierces Shadow for 160 dmg.
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 1, &["shadow"]);
            load_hand(&mut b, 0, &["protoman"]);
            for t in 0..150 {
                step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
            }
            for t in 0..280 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 840, "ProtoMan piercing_slash must hit through Shadow for 160");

            // (b) ProtoMan vs Shadow + AntiSwrd -> triggers AntiSwrd (`0x080B5160`, sword_spares=0), swallows 160 dmg, counters with SonicBooms.
            let (mut b1, mut l1) = new_fight();
            load_hand(&mut b1, 1, &["shadow", "antiswrd"]);
            load_hand(&mut b1, 0, &["protoman"]);
            for t in 0..300 {
                step(&mut b1, &mut l1, 0, if t == 2 || t == 150 { keys::A } else { 0 });
            }
            for t in 0..380 {
                step(&mut b1, &mut l1, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b1.objects.get(b1.player(1).unwrap()).hp, 1000, "Dimmed ProtoMan slash must trigger AntiSwrd (sword_spares=0)");
            assert!(b1.objects.get(b1.player(0).unwrap()).hp < 1000, "AntiSwrd SonicBoom counter must damage P0 after ProtoMan");

            // DesrtMan: P1 at (5,3), P0 holds A+RIGHT+DOWN -> steers upper fist diagonally onto (5,3) & converts to Sand!
            let sand = panel_of("sand");
            let (mut b2, mut l2) = new_fight();
            warp_player(&mut b2, 1, 5, 3);
            load_hand(&mut b2, 0, &["desrtman"]);
            for t in 0..380 {
                let p0 = if t == 2 {
                    keys::A
                } else if (120..260).contains(&t) {
                    keys::A | keys::RIGHT | keys::DOWN
                } else {
                    0
                };
                step(&mut b2, &mut l2, p0, 0);
            }
            assert_eq!(b2.objects.get(b2.player(1).unwrap()).hp, 880, "DesrtMan diagonal chord hits P1 at (5,3) for 120");
            assert_eq!(b2.field.panel(5, 3).unwrap().kind, sand, "DesrtMan sand fist converts solid panel (5,3) to Sand");

            // FlamMan: P1 at (4,1), P0 inputs B+Up twice during appear -> spawns pillars at (3,1) & (4,1)!
            let (mut b3, mut l3) = new_fight();
            warp_player(&mut b3, 1, 4, 1);
            load_hand(&mut b3, 0, &["flamman"]);
            for t in 0..380 {
                let vis = find_obj(&b3, "navis/flamman-controller")
                    .map(|r| b3.objects.get(r).flags & obj_flags::VISIBLE != 0)
                    .unwrap_or(false);
                let p0 = if t == 2 {
                    keys::A
                } else if vis {
                    match (t / 4) % 3 {
                        0 | 2 => keys::B | keys::UP,
                        _ => keys::B,
                    }
                } else {
                    0
                };
                step(&mut b3, &mut l3, p0, 0);
            }
            assert!(b3.objects.get(b3.player(1).unwrap()).hp < 1000, "FlamMan B+Up x2 command hits P1 at (4,1)");
        }

        // 8. ZeusHamr both-sides quake (`0x080FDAC8`), AlphArmΣ `Navi+20` + `NavRcycl`,
        //    Z-Canon1 + Atk+10 initial-shot-only bonus (`0x080B1250`), EvilCut, H-Burst (5x100), & EverCrse!
        {
            // ZeusHamr hits BOTH solid-panel user P0 (250) and Aqua P1 (250*2 = 500)!
            let (mut b, mut l) = new_fight();
            load_hand(&mut b, 0, &["zeushamr"]);
            for t in 0..80 {
                step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.objects.get(b.player(0).unwrap()).hp, 750, "ZeusHamr damages own-side MegaMan on solid panel for 250 Null");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 750, "ZeusHamr damages Aqua P1 on solid panel for 250 Null (not Elec!)");

            // AlphArmΣ carries `navi` flag -> boosted by `Navi+20` AND replayed by `NavRcycl`!
            let (mut b2, mut l2) = new_fight();
            load_hand(&mut b2, 0, &["alpharmsg", "navrcycl"]);
            b2.hands[0].attack_bonus[0] = 20; // Navi+20 applied
            for t in 0..720 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b2.is_dimmed(), "AlphArmΣ must finish dimming within 600t before NavRcycl");
            let hp_after_first = b2.objects.get(b2.player(1).unwrap()).hp;
            let dealt_first = 1000 - hp_after_first;
            assert!(dealt_first > 0 && dealt_first % 70 == 0, "AlphArmΣ +20 must hit in multiples of 70 (dealt={dealt_first})");
            let mut saw_holo = false;
            let mut saw_alpha2 = false;
            let mut saw_beam2 = false;
            for t in 0..760 {
                step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
                for r in b2.objects.in_order() {
                    let k = content.defs.kind(b2.objects.get(r).kind).key.as_str();
                    if k.contains("navrcycl-holo") {
                        saw_holo = true;
                    } else if k.contains("alpharmsg-controller") {
                        saw_alpha2 = true;
                    } else if k.contains("alpha-shot") {
                        saw_beam2 = true;
                    }
                }
            }
            let hp_after_second = b2.objects.get(b2.player(1).unwrap()).hp;
            assert!(
                hp_after_second < hp_after_first,
                "NavRcycl must replay AlphArmΣ (`navi` flag) [hp1={hp_after_first}, hp2={hp_after_second}, dimmed={}, cursor={}, holo={saw_holo}, alpha={saw_alpha2}, beam={saw_beam2}]",
                b2.is_dimmed(),
                b2.hands[0].cursor,
            );

            // Z-Canon1 +10 bonus applies ONLY to initial activation (50x3=150), NOT subsequent A-press re-fire (40x3=120)!
            let (mut b3, mut l3) = new_fight();
            load_hand(&mut b3, 0, &["z-canon1"]);
            b3.hands[0].attack_bonus[0] = 10;
            for t in 0..210 {
                step(&mut b3, &mut l3, if t == 2 || t == 165 { keys::A } else { 0 }, 0);
            }
            assert_eq!(
                b3.objects.get(b3.player(1).unwrap()).hp,
                730,
                "Z-Canon1 +10 must deal 50x3=150 on initial cast and 40x3=120 on A-press re-fire (150+120=270 -> 730 HP)"
            );

            // EvilCut: steps 2 panels forward `(2,2)->(4,2)` and lands `WideSwrd -> HeroSwrd -> StepCros` = 4x150 at the crossing on `(5,2)`
            // (and fizzles in place if `(4,2)` is occupied!).
            let (mut b4, mut l4) = new_fight();
            load_hand(&mut b4, 0, &["evilcut"]);
            for t in 0..100 {
                step(&mut b4, &mut l4, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b4.objects.get(b4.player(1).unwrap()).hp, 400, "EvilCut hits (5,2) with both diagonals after its first two slashes");
            assert_eq!(b4.objects.get(b4.player(0).unwrap()).panel.x, 2, "EvilCut returns MegaMan to home panel (2,2)");

            // H-Burst (`5 x 100 = 500` Fire X/Plus bursts, 0-dmg probe)!
            let (mut b5, mut l5) = new_fight();
            load_hand(&mut b5, 0, &["h-burst"]);
            for t in 0..140 {
                step(&mut b5, &mut l5, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b5.objects.get(b5.player(1).unwrap()).hp, 500, "H-Burst lands 5x100 = 500 Fire damage");

            // EverCrse (`26t` shield -> `100` initial bite + `600t` haunting curse)!
            let (mut b6, mut l6) = new_fight();
            load_hand(&mut b6, 0, &["evercrse"]);
            load_hand(&mut b6, 1, &["cannon"]);
            for t in 0..340 {
                let p0 = if (2..=28).contains(&t) { keys::A } else { 0 };
                let p1 = if t == 8 { keys::A } else { 0 };
                step(&mut b6, &mut l6, p0, p1);
            }
            assert_eq!(b6.objects.get(b6.player(0).unwrap()).hp, 1000, "EverCrse shield blocks Cannon");
            assert!(
                b6.objects.get(b6.player(1).unwrap()).hp < 900,
                "EverCrse must deal 100 initial bite PLUS periodic haunting curse ticks (hp={})",
                b6.objects.get(b6.player(1).unwrap()).hp
            );
            assert!(
                b6.collision.get(b6.objects.get(b6.player(1).unwrap()).collision.unwrap()).f1 & f1::FLASHING == 0
                    || b6.objects.get(b6.player(1).unwrap()).hp <= 800
            );

            // Back-column (6,2) Bub-V after AirShot1 push: no stale collision mask on (5,2),
            // and Bub-V bursts strictly on (6,2) with out-of-bounds (7,1)/(7,3) clipped!
            let (mut b7, mut l7) = new_fight();
            load_hand(&mut b7, 0, &["airshot1", "bub-v"]);
            for t in 0..50 {
                step(&mut b7, &mut l7, if t == 2 { keys::A } else { 0 }, 0);
            }
            let p1_7 = b7.player(1).unwrap();
            assert_eq!(b7.objects.get(p1_7).panel.x, 6, "AirShot1 pushes P1 to (6,2)");
            assert_eq!(b7.collision.masks[2 * 8 + 5], 0, "no ghost hurtbox mask left on (5,2) after push");
            assert_ne!(b7.collision.masks[2 * 8 + 6], 0, "P1 hurtbox mask registered on (6,2)");
            let hp_before_bubv = b7.objects.get(p1_7).hp;
            let mut bubble_panels = std::collections::BTreeSet::new();
            for t in 0..35 {
                step(&mut b7, &mut l7, if t == 0 { keys::A } else { 0 }, 0);
                for r in b7.objects.in_order() {
                    if r.pool == saito_battle::object::Pool::Effect
                        && let Some(h) = b7.objects.sprite(r).id
                        && b7.content.assets.name(saito_content_api::AssetKind::Sprite, h.0).map(saito_match::ids::local) == Some("bubble-splash")
                    {
                        let o = b7.objects.get(r);
                        let px = ((o.pos.x >> 16) + 140) / 40;
                        let py = ((o.pos.y >> 16) + 20) / 24;
                        bubble_panels.insert((px, py));
                    }
                }
            }
            assert_eq!(b7.objects.get(p1_7).hp, hp_before_bubv - 60, "Bub-V deals 60 Aqua damage on (6,2)");
            assert_eq!(
                bubble_panels.into_iter().collect::<Vec<_>>(),
                vec![(6, 2)],
                "Bub-V against stationary back-column (6,2) target spawns ONLY on (6,2), clipping (7,1)/(7,3)"
            );
        }
    }

    #[test]
    fn exe3_timing_guard_and_cut_in_modes() {
        use saito_battle::battle::{Battle, fight, mode};
        use saito_battle::input::{PlayerTick, keys};
        use saito_battle::object::Pool;
        use saito_match::DimmingCounterMode;

        let content = exe3_content();
        let chip = |name: &str| saito_match::ids::chip(&content, "exe3", name).unwrap();

        let make_fight = |dimming_mode: DimmingCounterMode| -> (Battle, [Option<saito_battle::input::ScreenChoice>; 2]) {
            let mut m = saito_match::pick::live(&content, "exe3", 0xBEEF, None).unwrap();
            m.dimming_counter = dimming_mode;
            let mut b = Battle::new(m.round(&content, 0xBEEF), content.clone());
            let mut last = [None; 2];
            for _ in 0..3000 {
                if b.round.mode == mode::FIGHTING && b.fight.state == fight::FIGHTING {
                    break;
                }
                let input = [0, 1].map(|side| {
                    last[side] = saito_battle::scenario::custom_choice(&b, side, last[side]);
                    PlayerTick::buttons(0).with_choice(last[side])
                });
                b.tick(&input, Default::default());
            }
            for s in 0..2 {
                let p = b.player(s).unwrap();
                b.objects.get_mut(p).hp = 1000;
                b.objects.get_mut(p).max_hp = 1000;
            }
            (b, last)
        };

        let load_hand = |b: &mut Battle, side: usize, names: &[&str]| {
            b.hands[side].ids = [None; 6];
            b.hands[side].damage = [0; 6];
            b.hands[side].attack_bonus = [0; 6];
            for (i, n) in names.iter().enumerate() {
                let id = chip(n);
                b.hands[side].ids[i] = Some(id);
                b.hands[side].damage[i] = content.defs.chip(id).record.damage;
            }
            b.hands[side].cursor = 0;
        };

        let step = |b: &mut Battle, p0: u16, p1: u16| {
            b.tick(&[PlayerTick::buttons(p0), PlayerTick::buttons(p1)], Default::default());
        };

        // 1. Find exact tick where ProtoMan hits P1 (unmodified 160 damage) in CutIn mode.
        let hit_tick = {
            let (mut b, _) = make_fight(DimmingCounterMode::CutIn);
            load_hand(&mut b, 0, &["protoman"]);
            load_hand(&mut b, 1, &[]);
            let mut found = None;
            for t in 0..380 {
                step(&mut b, if t == 2 { keys::A } else { 0 }, 0);
                if b.objects.get(b.player(1).unwrap()).hp < 1000 {
                    assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 840, "unmodified ProtoMan deals 160");
                    found = Some(t);
                    break;
                }
            }
            found.expect("ProtoMan must hit P1")
        };

        // 2. Press Back (`keys::LEFT`) 2 ticks before impact across all 3 modes:
        //    - TimingGuard & Both: damage halved 160 -> 80 AND Timing Guard VFX (`hit-sparks` anim 10) spawns!
        //    - CutIn: full 160 damage, NO Timing Guard VFX!
        for (dm, expect_halved) in [
            (DimmingCounterMode::TimingGuard, true),
            (DimmingCounterMode::CutIn, false),
            (DimmingCounterMode::Both, true),
        ] {
            let (mut b, _) = make_fight(dm);
            load_hand(&mut b, 0, &["protoman"]);
            load_hand(&mut b, 1, &[]);
            let mut saw_tg_fx = false;
            for t in 0..=hit_tick + 2 {
                let p0 = if t == 2 { keys::A } else { 0 };
                let p1 = if t == hit_tick - 2 { keys::LEFT } else { 0 };
                step(&mut b, p0, p1);
                for r in b.objects.in_order() {
                    if r.pool == Pool::Effect
                        && b.objects.get(r).anim == 10
                        && let Some(h) = b.objects.sprite(r).id
                        && b.content.assets.name(saito_content_api::AssetKind::Sprite, h.0).map(saito_match::ids::local)
                            == Some("hit-sparks")
                    {
                        saw_tg_fx = true;
                    }
                }
            }
            let expected_hp = if expect_halved { 920 } else { 840 };
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, expected_hp, "mode={dm:?} ProtoMan HP after Back press");
            assert_eq!(saw_tg_fx, expect_halved, "mode={dm:?} Timing Guard VFX (`14-05` anim 10)");
        }

        // 3. Cut-In check across all 3 modes: P0 uses ProtoMan, P1 presses A with AreaGrab during telop.
        //    - TimingGuard: Cut-In blocked (P1 hand cursor stays 0, P1 takes full 160).
        //    - CutIn & Both: Cut-In succeeds (P1 hand cursor advances to 1 and AreaGrab runs).
        for (dm, expect_cut_in) in [
            (DimmingCounterMode::TimingGuard, false),
            (DimmingCounterMode::CutIn, true),
            (DimmingCounterMode::Both, true),
        ] {
            let (mut b, _) = make_fight(dm);
            load_hand(&mut b, 0, &["protoman"]);
            load_hand(&mut b, 1, &["areagrab"]);
            let mut tried = false;
            for t in 0..80 {
                let p0 = if t == 2 { keys::A } else { 0 };
                let p1 = if !tried && b.dimming[0].state == saito_battle::dimming::DimmingState::ShowingName {
                    tried = true;
                    keys::A
                } else {
                    0
                };
                step(&mut b, p0, p1);
            }
            assert!(tried, "P0 dimming must enter ShowingName");
            assert_eq!(
                b.hands[1].cursor,
                u8::from(expect_cut_in),
                "mode={dm:?} P1 Cut-In consumption"
            );
        }
    }

    /// S-185: EXE3 `Shadow` (`0x0A5`) is a dimming chip that applies `f1::SHADOW` (`0x00800000`) and
    /// solid-black color shader `0xFFFF` (A6BE `0x080B530C -> 0x08002D18`), makes MegaMan immune to
    /// non-sword attacks at collision time, stays vulnerable to Sword attacks (which also clear Shadow
    /// per A6BE `0x080B4F96`), and expires cleanly after 360 undimmed fight ticks.
    #[test]
    fn exe3_shadow_black_shader_blocks_non_sword_and_breaks_on_sword() {
        use saito_battle::battle::{Battle, fight, mode};
        use saito_battle::collision::f1;
        use saito_battle::input::{PlayerTick, keys};

        let content = exe3_content();
        let compat = Compat::exe3();
        let chip = |name: &str| saito_match::ids::chip(&content, "exe3", name).unwrap();

        let make_fight = || -> Battle {
            let setup_line = build_setup_line(compat);
            let Line::Setup(setup) = parse_line(&setup_line).unwrap() else { panic!("expected setup") };
            let round_setup = setup_of(&setup, &content, compat).unwrap();
            let mut b = Battle::new(round_setup, content.clone());
            let mut last = [None; 2];
            for _ in 0..3000 {
                if b.round.mode == mode::FIGHTING && b.fight.state == fight::FIGHTING {
                    break;
                }
                let input = [0, 1].map(|side| {
                    last[side] = saito_battle::scenario::custom_choice(&b, side, last[side]);
                    PlayerTick::buttons(0).with_choice(last[side])
                });
                b.tick(&input, Default::default());
            }
            for s in 0..2 {
                let p = b.player(s).unwrap();
                b.objects.get_mut(p).hp = 1000;
                b.objects.get_mut(p).max_hp = 1000;
            }
            b
        };

        let load_hand = |b: &mut Battle, side: usize, names: &[&str]| {
            b.hands[side].ids = [None; 6];
            b.hands[side].damage = [0; 6];
            b.hands[side].attack_bonus = [0; 6];
            for (i, n) in names.iter().enumerate() {
                let id = chip(n);
                b.hands[side].ids[i] = Some(id);
                b.hands[side].damage[i] = content.defs.chip(id).record.damage;
            }
            b.hands[side].cursor = 0;
        };

        let step = |b: &mut Battle, p0: u16, p1: u16| {
            b.tick(&[PlayerTick::buttons(p0), PlayerTick::buttons(p1)], Default::default());
        };

        // 1. Activate Shadow on P1: verify dimming, solid-black color_shader (0xFFFF), and f1::SHADOW.
        //    Then P0 fires Cannon (non-sword): P1 must take 0 damage and stay shadowed + black.
        let mut b = make_fight();
        load_hand(&mut b, 0, &["cannon", "protoman"]);
        load_hand(&mut b, 1, &["shadow"]);
        let mut saw_dim = false;
        let mut shadow_active = false;
        for t in 0..160 {
            step(&mut b, 0, if t == 2 { keys::A } else { 0 });
            if b.is_dimmed() {
                saw_dim = true;
            }
            let p1 = b.player(1).unwrap();
            if b.objects.sprite(p1).look.color_shader == 0xFFFF {
                shadow_active = true;
            }
            if shadow_active && !b.is_dimmed() {
                break;
            }
        }
        assert!(saw_dim, "EXE3 Shadow (0x0A5) must be a dimming chip");
        assert!(shadow_active, "EXE3 Shadow must apply 0xFFFF solid-black color shader");
        let p1 = b.player(1).unwrap();
        let c1 = b.objects.get(p1).collision.unwrap();
        assert_ne!(b.collision.get(c1).f1 & f1::SHADOW, 0, "f1::SHADOW must be set on P1");
        assert_eq!(b.objects.sprite(p1).look.color_shader, 0xFFFF, "P1 must remain solid black after undimming");

        // Fire Cannon from P0 (non-sword): must deal 0 damage and leave Shadow active.
        for t in 0..45 {
            step(&mut b, if t == 2 { keys::A } else { 0 }, 0);
        }
        let p1 = b.player(1).unwrap();
        assert_eq!(b.objects.get(p1).hp, 1000, "Cannon (non-sword) must not damage Shadowed P1");
        let c1 = b.objects.get(p1).collision.unwrap();
        assert_ne!(b.collision.get(c1).f1 & f1::SHADOW, 0, "Cannon must not clear Shadow");
        assert_eq!(b.objects.sprite(p1).look.color_shader, 0xFFFF, "P1 must stay solid black after Cannon");

        // Fire ProtoMan from P0 (Sword / SLASH_BIT): must deal 160 damage AND clear Shadow + black shader.
        for t in 0..240 {
            step(&mut b, if t == 2 { keys::A } else { 0 }, 0);
        }
        let p1 = b.player(1).unwrap();
        assert_eq!(b.objects.get(p1).hp, 840, "ProtoMan (Sword) must hit through Shadow for 160");
        let c1 = b.objects.get(p1).collision.unwrap();
        assert_eq!(b.collision.get(c1).f1 & f1::SHADOW, 0, "Sword hit must clear f1::SHADOW");
        assert_eq!(b.objects.sprite(p1).look.color_shader, 0, "Sword hit must clear 0xFFFF black shader");

        // 2. Natural 360-tick expiry clears f1::SHADOW and restores normal shader.
        let mut b2 = make_fight();
        load_hand(&mut b2, 0, &[]);
        load_hand(&mut b2, 1, &["shadow"]);
        for t in 0..160 {
            step(&mut b2, 0, if t == 2 { keys::A } else { 0 });
            let p1 = b2.player(1).unwrap();
            if b2.objects.sprite(p1).look.color_shader == 0xFFFF && !b2.is_dimmed() {
                break;
            }
        }
        // Still black after 350 ticks, cleared by 365 ticks.
        for _ in 0..350 {
            step(&mut b2, 0, 0);
        }
        let p1 = b2.player(1).unwrap();
        assert_eq!(b2.objects.sprite(p1).look.color_shader, 0xFFFF, "Shadow must last full 360 undimmed ticks");
        for _ in 0..20 {
            step(&mut b2, 0, 0);
        }
        let p1 = b2.player(1).unwrap();
        let c1 = b2.objects.get(p1).collision.unwrap();
        assert_eq!(b2.collision.get(c1).f1 & f1::SHADOW, 0, "Shadow must clear after 360 ticks");
        assert_eq!(b2.objects.sprite(p1).look.color_shader, 0, "Black shader must clear after 360 ticks");
    }

    #[test]
    fn exe3_weight_class_stage_gimmicks_all_run_cleanly() {
        use saito_battle::battle::{Battle, fight, mode};
        use saito_battle::input::{PlayerTick, keys};

        let content = exe3_content();
        let compat = Compat::exe3();
        let chip = |name: &str| saito_match::ids::chip(&content, "exe3", name).unwrap();

        let make_on_stage = |stage_key: &str| -> Battle {
            let setup_line = build_setup_line(compat);
            let Line::Setup(setup) = parse_line(&setup_line).unwrap() else { panic!("expected setup") };
            let mut round_setup = setup_of(&setup, &content, compat).unwrap();
            round_setup.settings.stage = saito_match::ids::stage(&content, "exe3", stage_key)
                .unwrap_or_else(|| panic!("missing EXE3 stage {stage_key}"));
            let mut b = Battle::new(round_setup, content.clone());
            let mut last = [None; 2];
            for _ in 0..3000 {
                if b.round.mode == mode::FIGHTING && b.fight.state == fight::FIGHTING {
                    break;
                }
                let input = [0, 1].map(|side| {
                    last[side] = saito_battle::scenario::custom_choice(&b, side, last[side]);
                    PlayerTick::buttons(0).with_choice(last[side])
                });
                b.tick(&input, Default::default());
            }
            assert_eq!(b.round.mode, mode::FIGHTING, "{stage_key} must enter FIGHTING");
            b
        };

        let step = |b: &mut Battle, p0: u16, p1: u16| {
            b.tick(&[PlayerTick::buttons(p0), PlayerTick::buttons(p1)], Default::default());
        };

        let count_kind = |b: &Battle, local_kind: &str| -> usize {
            b.objects
                .in_order()
                .into_iter()
                .filter(|&r| saito_match::ids::local(&content.defs.kind(b.objects.get(r).kind).key) == local_kind)
                .count()
        };

        let make_at_custom = |stage_key: &str| -> Battle {
            let setup_line = build_setup_line(compat);
            let Line::Setup(setup) = parse_line(&setup_line).unwrap() else { panic!("expected setup") };
            let mut round_setup = setup_of(&setup, &content, compat).unwrap();
            round_setup.settings.stage = saito_match::ids::stage(&content, "exe3", stage_key)
                .unwrap_or_else(|| panic!("missing EXE3 stage {stage_key}"));
            let mut b = Battle::new(round_setup, content.clone());
            for _ in 0..300 {
                if b.round.mode == mode::CUSTOM {
                    break;
                }
                b.tick(&[PlayerTick::buttons(0), PlayerTick::buttons(0)], Default::default());
            }
            assert_eq!(b.round.mode, mode::CUSTOM, "{stage_key} must reach CUSTOM");
            b
        };

        // 1. Light RockCube (`light-7`), Middle Boulder (`middle-3`), Middle IceCube (`middle-5`), Heavy MetalCube (`heavy-7`), Heavy BlkBomb (`heavy-25`):
        //    Stage-placed obstacles must finish rising / be fully rendered BEFORE Custom Screen 1 opens!
        for (stage_key, kind_key, expected_anim) in [
            ("light-7", "rockcube/rock", 2u8),
            ("heavy-7", "rockcube/metal", 3u8),
            ("middle-5", "rockcube/ice", 4u8),
            ("heavy-25", "trap/blkbomb", 0u8),
        ] {
            let b_pre = make_at_custom(stage_key);
            let mut found = 0;
            for h in b_pre.objects.in_order() {
                let o = b_pre.objects.get(h);
                if saito_match::ids::local(&content.defs.kind(o.kind).key) == kind_key {
                    let spr = b_pre.objects.sprite(h);
                    assert!(spr.started, "{stage_key} {kind_key} must start sprite before Custom Screen opens");
                    assert_eq!(
                        spr.anim, expected_anim,
                        "{stage_key} {kind_key} must finish rising to standing anim {expected_anim} before Custom Screen opens"
                    );
                    found += 1;
                }
            }
            assert_eq!(found, 2, "{stage_key} must have 2 {kind_key} objects at Custom Screen");
        }

        let b_light = make_on_stage("light-7");
        assert_eq!(count_kind(&b_light, "rockcube/rock"), 2, "light-7 spawns 2 RockCubes");

        let b_boulder = make_on_stage("middle-3");
        assert_eq!(count_kind(&b_boulder, "boulder"), 2, "middle-3 spawns 2 500-HP Boulders");

        let b_ice = make_on_stage("middle-5");
        assert_eq!(count_kind(&b_ice, "rockcube/ice"), 2, "middle-5 spawns 2 IceCubes");

        // 1b. Heavy Wind stages (`heavy-1`, `heavy-3`, `heavy-7`): Eff 0x0A (`stage/wind`) spawns 0-dmg `wind/air-gust`
        // (Atk 0x1E) blowing both Navis forward toward the center (NOT PlasmaSparks!).
        let mut b_wind = make_on_stage("heavy-1");
        assert_eq!(count_kind(&b_wind, "stage/wind"), 2, "heavy-1 spawns 2 StageWind controllers");
        let p0_start_x = b_wind.objects.get(b_wind.player(0).unwrap()).panel.x;
        let p1_start_x = b_wind.objects.get(b_wind.player(1).unwrap()).panel.x;
        assert_eq!((p0_start_x, p1_start_x), (2, 5));
        let mut saw_gust = false;
        for _ in 0..40 {
            step(&mut b_wind, 0, 0);
            if count_kind(&b_wind, "wind/air-gust") > 0 {
                saw_gust = true;
            }
        }
        assert!(saw_gust, "StageWind must periodically spawn wind/air-gust (Atk 0x1E)");
        assert_eq!(
            b_wind.objects.get(b_wind.player(0).unwrap()).panel.x,
            3,
            "StageWind on heavy-1 must blow P0 forward from col 2 to col 3"
        );
        assert_eq!(
            b_wind.objects.get(b_wind.player(1).unwrap()).panel.x,
            4,
            "StageWind on heavy-1 must blow P1 forward from col 5 to col 4"
        );

        let mut b_wind2 = make_on_stage("heavy-3");
        let hp0 = b_wind2.objects.get(b_wind2.player(0).unwrap()).hp;
        let hp1 = b_wind2.objects.get(b_wind2.player(1).unwrap()).hp;
        for _ in 0..60 {
            step(&mut b_wind2, 0, 0);
        }
        assert_eq!(
            (
                b_wind2.objects.get(b_wind2.player(0).unwrap()).hp,
                b_wind2.objects.get(b_wind2.player(1).unwrap()).hp,
            ),
            (hp0, hp1),
            "StageWind on heavy-3 (non-sand) must deal 0 direct damage"
        );

        let mut b_metal = make_on_stage("heavy-7");
        assert_eq!(count_kind(&b_metal, "rockcube/metal"), 2, "heavy-7 spawns 2 500-HP MetalCubes");
        assert_eq!(count_kind(&b_metal, "stage/wind"), 2, "heavy-7 spawns 2 StageWind controllers");
        // Hitting a MetalCube directly in front of P0 ((2, 2)) must play SFX `hit` (0x6F), NOT `damage` (0x80 flame)!
        let mut saw_obstacle_hit_sfx = false;
        for t in 0..25 {
            step(&mut b_metal, if t == 2 { keys::B } else { 0 }, 0);
            for cue in b_metal.sound_cues() {
                if let saito_battle::sound::SoundCue::Effect(sid) = cue
                    && let Some(name) = content.assets.sounds.get(sid.0 as usize)
                {
                    let local = saito_match::ids::local(name);
                    assert_ne!(local, "damage", "Obstacle hit must NOT play flame SFX 0x80 (`damage`)");
                    if local == "hit" {
                        saw_obstacle_hit_sfx = true;
                    }
                }
            }
        }
        assert!(saw_obstacle_hit_sfx, "Hitting an obstacle must play SFX `hit` (0x6F)");

        // 2. Heavy Flag stage (`heavy-11`): 2 × 1000-HP flags; destroying side 1's flag immediately ends the round!
        let mut b_flag = make_on_stage("heavy-11");
        assert_eq!(count_kind(&b_flag, "flag"), 2, "heavy-11 spawns 2 Flags");
        let mut flag1 = None;
        for h in b_flag.objects.in_order() {
            let o = b_flag.objects.get(h);
            if saito_match::ids::local(&content.defs.kind(o.kind).key) == "flag" {
                assert_eq!(o.max_hp, 1000, "Stage Flag must have 1000 HP");
                if o.alliance == 1 {
                    flag1 = Some(h);
                }
            }
        }
        let flag1 = flag1.expect("side 1 Flag must exist");
        b_flag.objects.get_mut(flag1).hp = 1;
        // Move side 1 Navi up off row 2 so Cannon hits the Flag at (6, 2) cleanly!
        for t in 0..16 {
            step(&mut b_flag, 0, if t == 1 { keys::UP } else { 0 });
        }
        let cannon = chip("cannon");
        b_flag.hands[0].ids = [None; 6];
        b_flag.hands[0].ids[0] = Some(cannon);
        b_flag.hands[0].damage[0] = 40;
        b_flag.hands[0].cursor = 0;
        for t in 0..80 {
            step(&mut b_flag, if t == 2 { keys::A } else { 0 }, 0);
            if b_flag.is_battle_over() {
                break;
            }
        }
        assert!(b_flag.is_battle_over(), "Destroying opponent's Flag must end the round immediately");

        // 3. Heavy Gear + TurnGuardian stage (`heavy-29`) and Heavy BlkBomb/Guardian stages (`heavy-25`, `heavy-27`).
        let restock_chip = chip("restock");
        let punisher_chip = chip("punisher");
        let sprite_key = |id: Option<saito_battle::content::SpriteId>| -> Option<&str> {
            id.and_then(|s| content.assets.sprites.get(s.0 as usize).map(|k| saito_match::ids::local(k)))
        };

        let mut b_gear = make_on_stage("heavy-29");
        assert_eq!(count_kind(&b_gear, "gear"), 2, "heavy-29 spawns 2 80-HP Gears");
        assert_eq!(count_kind(&b_gear, "stage/turn-guardian"), 1, "heavy-29 spawns TurnGuardian controller");
        let mut gear_x_before = Vec::new();
        for h in b_gear.objects.in_order() {
            let o = b_gear.objects.get(h);
            if saito_match::ids::local(&content.defs.kind(o.kind).key) == "gear" {
                assert_eq!(o.max_hp, 80, "Stage Gear must have 80 HP");
                gear_x_before.push((h, o.pos.x));
            }
        }
        let mut saw_restock_telop = false;
        let mut saw_guardian_arrival_flash = false;
        let mut max_guardians = 0usize;
        for _ in 0..120 {
            step(&mut b_gear, 0, 0);
            max_guardians = max_guardians.max(count_kind(&b_gear, "mega/guardian-statue"));
            for telop in [b_gear.banner.telop, b_gear.remote_telop.telop].into_iter().flatten() {
                if telop.chip == Some(restock_chip) {
                    assert_eq!(telop.damage, 0, "TurnGuardian Restock telop must not show damage");
                    assert!(telop.centered, "TurnGuardian Restock telop (banner 0x0F) must be centered");
                    saw_restock_telop = true;
                }
            }
            for h in b_gear.objects.in_order() {
                let spr = b_gear.objects.sprite(h);
                let sk = sprite_key(spr.id);
                assert_ne!(sk, Some("pink-flash"), "Guardian arrival must NOT spawn pink-flash (14-04)");
                if sk == Some("immobilized") && spr.anim == 3 {
                    saw_guardian_arrival_flash = true;
                }
            }
        }
        assert!(saw_restock_telop, "TurnGuardian dimming must show Restock (0x176) telop");
        assert!(saw_guardian_arrival_flash, "TurnGuardian Guardian spawn must show 14-09 anim 3 arrival flash");
        assert!(
            gear_x_before.iter().any(|&(h, x0)| b_gear.objects.get(h).pos.x != x0),
            "Stage Gears must roll horizontally during fight"
        );
        assert_eq!(max_guardians, 2, "TurnGuardian must spawn Guardians for both sides on Turn 1");

        let b_bomb = make_on_stage("heavy-25");
        assert_eq!(count_kind(&b_bomb, "trap/blkbomb"), 2, "heavy-25 spawns 2 BlkBombs");

        let mut b_guard = make_on_stage("heavy-31");
        assert_eq!(count_kind(&b_guard, "mega/guardian-statue"), 2, "heavy-31 starts with 2 Guardians");
        for h in b_guard.objects.in_order() {
            let spr = b_guard.objects.sprite(h);
            let sk = sprite_key(spr.id);
            assert_ne!(sk, Some("pink-flash"), "Stage-placed Guardian must NOT spawn pink-flash");
            assert_ne!(sk, Some("immobilized"), "Stage-placed Guardian must NOT leave arrival flash frozen at start");
        }
        for _ in 0..60 {
            step(&mut b_guard, 0, 0);
        }
        assert_eq!(count_kind(&b_guard, "mega/guardian-statue"), 2, "TurnGuardian must not evict existing Guardians on Turn 1");
        // Using a Guardian chip on side 0 evicts the existing stage Guardian via destroy_statue() -> rising_bubble.spawn().
        let guard_chip = chip("guardian");
        b_guard.hands[0].ids = [None; 6];
        b_guard.hands[0].ids[0] = Some(guard_chip);
        b_guard.hands[0].damage[0] = 200;
        b_guard.hands[0].cursor = 0;
        for t in 0..160 {
            step(&mut b_guard, if t == 2 { keys::A } else { 0 }, 0);
            for h in b_guard.objects.in_order() {
                let spr = b_guard.objects.sprite(h);
                assert_ne!(sprite_key(spr.id), Some("pink-flash"), "Guardian chip must NOT spawn pink-flash (14-04)");
            }
        }
        assert_eq!(count_kind(&b_guard, "mega/guardian-statue"), 2, "Guardian chip eviction must run cleanly without error");
        // Now P0 moves to row 1 and fires Cannon at the enemy Guardian on (6, 1) -> triggers Punisher (0x175) 200 dmg telop!
        b_guard.hands[0].ids = [None; 6];
        b_guard.hands[0].ids[0] = Some(cannon);
        b_guard.hands[0].damage[0] = 40;
        b_guard.hands[0].cursor = 0;
        let mut saw_punisher_telop = false;
        for t in 0..180 {
            let k0 = if t == 2 {
                keys::UP
            } else if t == 16 {
                keys::A
            } else {
                0
            };
            step(&mut b_guard, k0, 0);
            for telop in [b_guard.banner.telop, b_guard.remote_telop.telop].into_iter().flatten() {
                if telop.chip == Some(punisher_chip) {
                    assert_eq!(telop.damage, 0, "EXE3 Punisher dimming telop (0x080F9538 -> 0x08010690) must not show damage");
                    assert!(!telop.centered, "Guardian retaliation Punisher telop (banner 0x0D/0x0E) must be sided");
                    saw_punisher_telop = true;
                }
            }
        }
        assert!(saw_punisher_telop, "Breaking a Guardian must show Punisher (0x175) telop with 200 damage");

        // 4. Smoke-test ALL 106 EXE3 NetBattle stages through Custom Screen OK -> 120 ticks of Fighting!
        for &stage_h in &content.rules().link_pick.match_stages {
            let key = saito_match::ids::local(&content.defs.stage(stage_h).key);
            let mut b = make_on_stage(key);
            for _ in 0..120 {
                step(&mut b, 0, 0);
            }
        }
    }

    struct Exe3Harness {
        content: Arc<Content>,
        compat: &'static Compat,
    }

    impl Exe3Harness {
        fn new() -> Self {
            Self { content: exe3_content(), compat: Compat::exe3() }
        }

        fn chip(&self, name: &str) -> saito_content_api::ChipHandle {
            self.content
                .defs
                .chip_by_key(&format!("exe3/{name}"))
                .or_else(|| self.content.defs.chip_by_key(name))
                .unwrap_or_else(|| panic!("missing chip {name}"))
        }

        fn panel(&self, name: &str) -> saito_battle::field::PanelType {
            let idx = self
                .content
                .rules()
                .panels
                .names
                .iter()
                .position(|n| n == name)
                .unwrap_or_else(|| panic!("missing panel {name}"));
            saito_battle::field::PanelType(idx as u8)
        }

        fn fight(&self) -> (Battle, saito_battle::custom::Lockstep) {
            self.fight_on_stage_opt(None)
        }

        fn fight_on_stage(&self, stage_key: &str) -> (Battle, saito_battle::custom::Lockstep) {
            self.fight_on_stage_opt(Some(stage_key))
        }

        fn fight_on_stage_opt(&self, stage_key: Option<&str>) -> (Battle, saito_battle::custom::Lockstep) {
            use saito_battle::input::keys;
            let setup_line = build_setup_line(self.compat);
            let Line::Setup(setup) = parse_line(&setup_line).unwrap() else { panic!("expected setup") };
            let mut round_setup = setup_of(&setup, &self.content, self.compat).unwrap();
            if let Some(key) = stage_key {
                round_setup.settings.stage = self.content.defs.stage_by_key(&format!("exe3/{key}"))
                    .or_else(|| self.content.defs.stage_by_key(key))
                    .unwrap_or_else(|| panic!("missing stage {key}"));
            }
            let mut b = Battle::new(round_setup, self.content.clone());
            let mut layers = saito_battle::custom::Lockstep::new(&b);
            for t in 0..400 {
                let mut raw = [PlayerTick::default(); 2];
                if b.round.mode == saito_battle::battle::mode::CUSTOM {
                    if t % 8 == 0 {
                        raw[0].held = keys::START;
                        raw[1].held = keys::START;
                    } else if t % 8 == 4 {
                        raw[0].held = keys::A;
                        raw[1].held = keys::A;
                    }
                }
                let input = layers.input(&b, &raw);
                b.tick(&input, TickEvents::default());
                layers.follow(&b);
                if b.round.mode == saito_battle::battle::mode::FIGHTING
                    && b.fight.state == saito_battle::battle::fight::FIGHTING
                {
                    break;
                }
            }
            assert_eq!(b.fight.state, saito_battle::battle::fight::FIGHTING);
            (b, layers)
        }

        fn load_hand(&self, b: &mut Battle, side: usize, chips: &[&str]) {
            let mut ids = [None; 6];
            let mut dmg = [0u16; 6];
            for (i, &name) in chips.iter().enumerate().take(5) {
                let cid = self.chip(name);
                ids[i] = Some(cid);
                dmg[i] = self.content.defs.chip(cid).record.damage;
            }
            b.hands[side].ids = ids;
            b.hands[side].damage = dmg;
            b.hands[side].attack_bonus = [0; 6];
            b.hands[side].charge_bonus = [0; 6];
            b.hands[side].cursor = 0;
        }

        fn step(b: &mut Battle, layers: &mut saito_battle::custom::Lockstep, p0: u16, p1: u16) {
            let raw = [
                PlayerTick { held: p0, ..Default::default() },
                PlayerTick { held: p1, ..Default::default() },
            ];
            let input = layers.input(b, &raw);
            b.tick(&input, TickEvents::default());
            layers.follow(b);
        }

        fn count_kind(&self, b: &Battle, local_key: &str) -> usize {
            b.objects
                .in_order()
                .into_iter()
                .filter(|&r| saito_match::ids::local(&self.content.defs.kind(b.objects.get(r).kind).key) == local_key)
                .count()
        }

        fn sprite_key<'a>(b: &'a Battle, r: saito_battle::object::ObjectRef) -> Option<&'a str> {
            b.objects
                .sprite(r)
                .id
                .and_then(|h| b.content.assets.name(saito_content_api::AssetKind::Sprite, h.0))
                .map(saito_match::ids::local)
        }

        fn warp(&self, b: &mut Battle, side: u8, x: u8, y: u8) {
            let p = b.player(side).unwrap();
            let c = b.objects.get(p).collision;
            if let Some(c) = c {
                b.remove_collision(c);
            }
            let (px, py) = saito_battle::kinds::player::panel_coordinates(x, y);
            let o = b.objects.get_mut(p);
            o.panel.x = x;
            o.panel.y = y;
            o.future_panel = o.panel;
            o.pos.x = px;
            o.pos.y = py;
            b.update_collision_panels(p);
            if let Some(c) = c {
                b.present_collision(c);
            }
        }

        fn status_timer(&self, b: &Battle, side: usize, slot: usize) -> u16 {
            b.player(side as u8)
                .and_then(|r| b.objects.get(r).collision)
                .map(|c| b.collision.get(c).status_timers[slot])
                .unwrap_or(0)
        }

        fn first_kind(&self, b: &Battle, local_key: &str) -> Option<saito_battle::object::ObjectRef> {
            b.objects
                .in_order()
                .into_iter()
                .find(|&r| saito_match::ids::local(&self.content.defs.kind(b.objects.get(r).kind).key) == local_key)
        }

        fn set_panel_kind(&self, b: &mut Battle, x: u8, y: u8, name: &str, solid: bool) {
            let kind = self.panel(name);
            if let Some(p) = b.field.panel_mut(x, y) {
                p.kind = kind;
                p.display_kind = kind;
                if solid {
                    p.flags |= 0x10;
                } else {
                    p.flags &= !0x10;
                }
            }
        }

        fn open_dark_hole(&self, b: &mut Battle, layers: &mut saito_battle::custom::Lockstep) {
            use saito_battle::input::keys;
            self.load_hand(b, 0, &["hole"]);
            // A6BE 0x080E38E4 / 0x080AFBB0: DarkHole pauses its 300t wait during HOLE_CTRL's 90t dim, opening ~t=465.
            for t in 0..500 {
                Self::step(b, layers, if t == 2 { keys::A } else { 0 }, 0);
            }
        }
    }

    #[test]
    fn mole_submerged_does_not_panic_and_spawns_hole() {
        use saito_battle::input::keys;
        let h = Exe3Harness::new();
        for name in ["mole1", "mole2", "mole3"] {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &[name]);
            let mut saw_hole = false;
            for t in 0..180 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                saw_hole |= h.count_kind(&b, "underground-hole") > 0;
            }
            assert!(saw_hole, "{name} must spawn underground-hole (KindRole::DiveRipple) without panicking");
            assert!(!b.is_dimmed(), "{name} must exit cleanly");
        }
    }

    #[test]
    fn invis_blocks_non_piercing_navis_and_gigas() {
        use saito_battle::input::keys;
        let h = Exe3Harness::new();
        let test_vs_invis = |chip: &str, need_darkhole: bool, frames: usize| -> (u16, bool) {
            let (mut b, mut l) = h.fight();
            if need_darkhole {
                h.open_dark_hole(&mut b, &mut l);
            }
            h.load_hand(&mut b, 1, &["invis"]);
            for t in 0..16 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
            }
            h.load_hand(&mut b, 0, &[chip]);
            let mut saw_dim = false;
            for t in 0..frames {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                saw_dim |= b.is_dimmed();
            }
            assert!(!b.is_dimmed(), "{chip} must finish dimming");
            (b.objects.get(b.player(1).unwrap()).hp, saw_dim)
        };

        for (chip, need_hole, frames) in [
            ("plantman", false, 460),
            ("protoman", false, 460),
            ("bass", true, 540),
            ("deltaray", false, 460),
            ("meteors", false, 520),
        ] {
            let (hp, saw_dim) = test_vs_invis(chip, need_hole, frames);
            assert!(saw_dim, "{chip} must actually dim before hitting Invis");
            assert_eq!(hp, 1000, "Invis must block non-piercing {chip} (hp={hp})");
        }

        for (chip, frames) in [("flashman", 460), ("bassgs", 480)] {
            let (hp, _) = test_vs_invis(chip, false, frames);
            assert!(hp < 1000, "{chip} must pierce Invis (hp={hp})");
        }
    }

    #[test]
    fn bassgs_spawns_beam_cloak_and_aborts_on_hole() {
        use saito_battle::input::keys;
        let h = Exe3Harness::new();

        // A: hits submerged Mole1 target AND spawns 10-55 beam + synced cloak overlay.
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 1, &["mole1"]);
            for t in 0..180 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
            }
            h.load_hand(&mut b, 0, &["bassgs"]);
            let (mut saw_beam, mut saw_cloak) = (false, false);
            for t in 0..480 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                saw_beam |= h.count_kind(&b, "pa/bassgs-beam") > 0;
                saw_cloak |= h.count_kind(&b, "navis/synced-overlay") > 0;
            }
            assert!(saw_beam, "BassGS must spawn pa/bassgs-beam (`10-55`)");
            assert!(saw_cloak, "BassGS must spawn synced cloak overlay (`08-12`)");
            assert!(!b.is_dimmed());
            assert_eq!(
                b.objects.get(b.player(1).unwrap()).hp,
                300,
                "BassGS THROWN_PIERCING_BREAK (`0x22`) must hit submerged Mole1 P1 for 700"
            );
        }

        // B: standing on a hole aborts BassGS with 0 damage and no beam.
        {
            let (mut b, mut l) = h.fight();
            h.set_panel_kind(&mut b, 2, 2, "missing", false);
            h.load_hand(&mut b, 0, &["bassgs"]);
            let mut saw_beam = false;
            for t in 0..300 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                saw_beam |= h.count_kind(&b, "pa/bassgs-beam") > 0;
            }
            assert!(!saw_beam, "BassGS on hole must abort before firing beam");
            assert!(!b.is_dimmed());
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 1000, "BassGS on hole must deal 0 damage");
        }
    }

    #[test]
    fn version_exclusive_gigas_overlays_and_mechanics() {
        use saito_battle::battle::mode;
        use saito_battle::hud::CustomGauge;
        use saito_battle::input::keys;
        let h = Exe3Harness::new();

        // 1. Bass: cloak + vortex + 10-50 AirBurst.
        {
            let (mut b, mut l) = h.fight();
            h.open_dark_hole(&mut b, &mut l);
            h.load_hand(&mut b, 0, &["bass"]);
            let (mut saw_cloak, mut saw_vortex, mut saw_burst) = (false, false, false);
            for t in 0..320 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                saw_cloak |= h.count_kind(&b, "navis/synced-overlay") > 0;
                saw_vortex |= h.count_kind(&b, "giga/bass-vortex") > 0;
                saw_burst |= h.count_kind(&b, "giga/bass-airburst") > 0;
            }
            assert!(saw_cloak && saw_vortex && saw_burst, "Bass must spawn cloak, vortex, and airbursts");
            assert!(b.objects.get(b.player(1).unwrap()).hp < 1000, "Bass must damage opponent");
        }

        // 2. AlphArmΣ & AlphArmΩ: portal + torso overlay + damage.
        for giga in ["alpharmsg", "alpharmom"] {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &[giga]);
            let (mut saw_portal, mut saw_torso) = (false, false);
            for t in 0..560 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                saw_portal |= h.count_kind(&b, "giga/alpha-portal") > 0;
                saw_torso |= h.count_kind(&b, "navis/synced-overlay") > 0;
            }
            assert!(saw_portal && saw_torso, "{giga} must spawn portal (`10-56`) and synced torso overlay");
            assert!(b.objects.get(b.player(1).unwrap()).hp < 1000, "{giga} must damage opponent");
        }

        // 3. Serenade: HolyShock pillars (10-50) + damage when triggered.
        {
            let (mut b, mut l) = h.fight();
            h.open_dark_hole(&mut b, &mut l);
            for t in 0..10 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::DOWN } else { 0 });
            }
            h.load_hand(&mut b, 0, &["serenade"]);
            let mut saw_shock = false;
            let mut shock_panels = std::collections::BTreeSet::new();
            for t in 0..580 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                for r in b.objects.in_order() {
                    let o = b.objects.get(r);
                    if saito_match::ids::local(&h.content.defs.kind(o.kind).key) == "giga/serenade-holyshock" {
                        saw_shock = true;
                        shock_panels.insert((o.panel.x, o.panel.y));
                    }
                }
            }
            assert!(saw_shock, "Serenade must spawn giga/serenade-holyshock (`10-50`) pillars");
            let p1_hp = b.objects.get(b.player(1).unwrap()).hp;
            assert!(p1_hp < 1000, "Serenade must damage opponent (hp={p1_hp}, shock_panels={shock_panels:?}, dimmed={})", b.is_dimmed());
        }

        // 4. Balance: spawns giga/balance-storm (`Eff[0x0E]`) and halves both HPs.
        {
            let (mut b, mut l) = h.fight();
            b.objects.get_mut(b.player(0).unwrap()).hp = 101;
            b.objects.get_mut(b.player(1).unwrap()).hp = 4;
            h.load_hand(&mut b, 0, &["balance"]);
            let mut saw_storm = false;
            for t in 0..340 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                saw_storm |= h.count_kind(&b, "giga/balance-storm") > 0;
            }
            assert!(saw_storm, "Balance must spawn giga/balance-storm (`Eff[0x0E]`)");
            assert_eq!(b.objects.get(b.player(0).unwrap()).hp, 51);
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 2);
        }

        // 5. DeltaRay: spawns hit-sparks anim 6 reticle + 08-09 anim 8 triangle on 3rd chained slash.
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["deltaray"]);
            let (mut saw_reticle, mut saw_anim8) = (false, false);
            let mut prev_hp = 1000u16;
            let mut press_next = false;
            for t in 0..460 {
                let p0 = if t == 2 || press_next { keys::A } else { 0 };
                Exe3Harness::step(&mut b, &mut l, p0, 0);
                let cur_hp = b.objects.get(b.player(1).unwrap()).hp;
                press_next = cur_hp < prev_hp && cur_hp > 400;
                prev_hp = cur_hp;
                for r in b.objects.in_order() {
                    let o = b.objects.get(r);
                    match Exe3Harness::sprite_key(&b, r) {
                        Some("hit-sparks") if o.anim == 6 => saw_reticle = true,
                        Some("protoman") if o.anim == 8 => saw_anim8 = true,
                        _ => {}
                    }
                }
            }
            assert!(saw_reticle, "DeltaRay must spawn lock-on reticle (`14-05 anim 6`)");
            assert!(saw_anim8, "DeltaRay must play `08-09 anim 8` triangle pose");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 340);
        }

        // 6. FoldrBak: dimming controller + opens Custom Screen when gauge full.
        {
            let (mut b, mut l) = h.fight();
            b.gauge.value = CustomGauge::FULL;
            h.load_hand(&mut b, 0, &["foldrbak"]);
            let mut saw_ctrl = false;
            for t in 0..220 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                saw_ctrl |= h.count_kind(&b, "giga/foldrbak-controller") > 0;
            }
            assert!(saw_ctrl, "FoldrBak must run giga/foldrbak-controller");
            assert_eq!(b.round.mode, mode::CUSTOM, "FoldrBak must open Custom Screen");
        }

        // 7. NavRcycl: fizzled Dark Navi does NOT pollute last_navi_chip; spawns 0c-37 holo and replays ProtoMan.
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["protoman"]);
            for t in 0..380 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b.is_dimmed(), "ProtoMan must finish dimming");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 840);
            h.load_hand(&mut b, 0, &["bass"]);
            for t in 0..140 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b.is_dimmed(), "Fizzled Bass must not dim");
            h.load_hand(&mut b, 0, &["navrcycl"]);
            let mut saw_holo = false;
            for t in 0..760 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                saw_holo |= h.count_kind(&b, "giga/navrcycl-holo") > 0;
            }
            assert!(saw_holo, "NavRcycl must spawn `0c-37` navrcycl-holo");
            assert_eq!(
                b.objects.get(b.player(1).unwrap()).hp,
                680,
                "Fizzled Bass must not overwrite last_navi_chip (ProtoMan)"
            );
        }

        // 8. LifeAura: starts at 3000t, ticks while dimmed, pauses in Custom Screen.
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["lifeaura"]);
            for t in 0..15 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            let p0_barrier = |b: &Battle| b.collision.get(b.objects.get(b.player(0).unwrap()).collision.unwrap()).barrier_timer;
            let initial_timer = p0_barrier(&b);
            assert!(initial_timer >= 2985, "LifeAura timer must start at 3000t (got {initial_timer})");

            h.load_hand(&mut b, 1, &["areagrab"]);
            let mut dim_start_timer = None;
            let mut last_dim_timer = None;
            for t in 0..160 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
                if b.is_dimmed() {
                    let cur = p0_barrier(&b);
                    if dim_start_timer.is_none() {
                        dim_start_timer = Some(cur);
                    }
                    last_dim_timer = Some(cur);
                }
            }
            assert!(
                last_dim_timer.unwrap() < dim_start_timer.unwrap(),
                "LifeAura barrier_timer must tick down during dimming ({} -> {})",
                dim_start_timer.unwrap(),
                last_dim_timer.unwrap()
            );

            b.gauge.value = CustomGauge::FULL;
            for t in 0..20 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::L } else { 0 }, 0);
                if b.round.mode == mode::CUSTOM {
                    break;
                }
            }
            assert_eq!(b.round.mode, mode::CUSTOM, "Custom Screen must open on L");
            let cust_start = p0_barrier(&b);
            for _ in 0..60 {
                Exe3Harness::step(&mut b, &mut l, 0, 0);
            }
            assert_eq!(
                p0_barrier(&b),
                cust_start,
                "LifeAura barrier_timer must pause in Custom Screen"
            );
        }
    }

    #[test]
    fn mega_navis_and_non_navis_regressions() {
        use saito_battle::custom::builder::{Pick, ProgramAdvancesUsed, build};
        use saito_battle::custom::FolderChip;
        use saito_battle::content::ChipCode;
        use saito_battle::input::keys;
        use saito_battle::object::flags as obj_flags;
        use saito_battle::setup::PaLimit;
        let h = Exe3Harness::new();

        // 1. JapanMan: spawns synced spear-tip overlay (`08-10 anim+7`) and deals damage.
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["japanman"]);
            let mut saw_spear = false;
            for t in 0..320 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                saw_spear |= b.objects.in_order().into_iter().any(|r| {
                    saito_match::ids::local(&h.content.defs.kind(b.objects.get(r).kind).key) == "navis/synced-overlay"
                        && Exe3Harness::sprite_key(&b, r) == Some("japanman")
                });
            }
            assert!(saw_spear, "JapanMan must spawn synced spear-tip overlay");
            assert!(b.objects.get(b.player(1).unwrap()).hp < 1000);
        }

        // 2. DarkMan: bat-hole portals (`08-0f`) & indestructible DarkHole vs Cannon.
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["darkman"]);
            let mut saw_portal = false;
            for t in 0..540 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                saw_portal |= h.count_kind(&b, "navis/darkman-portal") > 0;
            }
            assert!(saw_portal, "DarkMan must spawn navis/darkman-portal (`08-0f`)");
            assert_eq!(h.count_kind(&b, "navis/darkman-hole"), 1, "DarkHole must sit on (3,2)");

            h.load_hand(&mut b, 1, &["cannon"]);
            for t in 0..40 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
            }
            assert_eq!(
                h.count_kind(&b, "navis/darkman-hole"),
                1,
                "DarkMan DarkHole has no hurtbox and must survive enemy Cannon"
            );
        }

        // 3. FlamMan: candle overlay + flamman-breath object.
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["flamman"]);
            let (mut saw_candle, mut saw_breath) = (false, false);
            for t in 0..340 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                saw_candle |= h.count_kind(&b, "navis/synced-overlay") > 0;
                saw_breath |= h.count_kind(&b, "navis/flamman-breath") > 0;
            }
            assert!(saw_candle && saw_breath, "FlamMan must spawn candle overlay and flamman-breath");
        }

        // 4. Anubis (`50 HP`, `anim 0`, paused while dimmed) vs PoisPhar (`300 HP`, `anim 1`).
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["anubis"]);
            for t in 0..220 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            let anu_r = b.objects.in_order().into_iter().find(|&r| {
                saito_match::ids::local(&h.content.defs.kind(b.objects.get(r).kind).key) == "poison/anubis-statue"
            }).expect("Anubis must spawn");
            let anu = b.objects.get(anu_r);
            assert_eq!(anu.max_hp, 50);
            assert_eq!(anu.anim, 0);

            h.load_hand(&mut b, 1, &["areagrab"]);
            let mut hp_at_dim = None;
            for t in 0..140 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
                if b.is_dimmed() {
                    let cur = b.objects.get(b.player(1).unwrap()).hp;
                    match hp_at_dim {
                        None => hp_at_dim = Some(cur),
                        Some(expected) => assert_eq!(cur, expected, "Anubis must pause poison drain during dimming"),
                    }
                }
            }
            assert!(hp_at_dim.is_some());

            let (mut bp, mut lp) = h.fight();
            h.load_hand(&mut bp, 0, &["poisphar"]);
            for t in 0..160 {
                Exe3Harness::step(&mut bp, &mut lp, if t == 2 { keys::A } else { 0 }, 0);
            }
            let pp_r = bp.objects.in_order().into_iter().find(|&r| {
                saito_match::ids::local(&h.content.defs.kind(bp.objects.get(r).kind).key) == "poison/anubis-statue"
            }).expect("PoisPhar must spawn");
            let pp = bp.objects.get(pp_r);
            assert_eq!(pp.max_hp, 300);
            assert_eq!(pp.anim, 1);
        }

        // 5. OldWood: Grass Panel count formula (`100 + 20 * grass_count`).
        {
            let (mut b, mut l) = h.fight();
            h.set_panel_kind(&mut b, 3, 2, "missing", false);
            for x in [4u8, 5, 6] {
                h.set_panel_kind(&mut b, x, 1, "grass", true);
            }
            for x in [4u8, 6] {
                h.set_panel_kind(&mut b, x, 3, "grass", true);
            }
            h.load_hand(&mut b, 0, &["oldwood"]);
            for t in 0..420 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(
                b.objects.get(b.player(1).unwrap()).hp,
                800,
                "OldWood with 5 Grass Panels must deal 100 + 20*5 = 200 dmg per spike"
            );
        }

        // 6. StandOut: full untargetability (`invulnerable`) blocks ZeusHamr Breaking during pillar!
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["standout"]);
            h.load_hand(&mut b, 1, &["zeushamr"]);
            for t in 0..90 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, if t == 6 { keys::A } else { 0 });
            }
            assert_eq!(b.objects.get(b.player(0).unwrap()).hp, 1000, "StandOut invulnerable must block ZeusHamr Breaking");
        }

        // 7. WatrLine: hides on Metal without cracking while still propagating; visible over Missing!
        {
            let (mut b1, mut l1) = h.fight();
            h.set_panel_kind(&mut b1, 4, 2, "missing", false);
            h.set_panel_kind(&mut b1, 3, 2, "metal", true);
            h.load_hand(&mut b1, 1, &["watrline"]);
            let (mut saw_metal_wave, mut metal_visible) = (false, false);
            for t in 0..90 {
                Exe3Harness::step(&mut b1, &mut l1, 0, if t == 2 { keys::A } else { 0 });
                for r in b1.objects.in_order() {
                    let o = b1.objects.get(r);
                    if saito_match::ids::local(&h.content.defs.kind(o.kind).key) == "mega/watrline-wave"
                        && o.panel.x == 3
                        && o.panel.y == 2
                    {
                        saw_metal_wave = true;
                        if o.flags & obj_flags::VISIBLE != 0 {
                            metal_visible = true;
                        }
                    }
                }
            }
            assert!(saw_metal_wave, "WatrLine wave must traverse (3,2)");
            assert!(!metal_visible, "WatrLine wave must hide over Metal panel (3,2)");
            assert_eq!(b1.field.panel(3, 2).unwrap().kind, h.panel("metal"), "Metal panel must stay uncracked");
            assert_eq!(b1.objects.get(b1.player(0).unwrap()).hp, 640, "WatrLine must still propagate past Metal onto P0");

            let (mut b2, mut l2) = h.fight();
            h.set_panel_kind(&mut b2, 4, 2, "missing", false);
            h.set_panel_kind(&mut b2, 3, 2, "missing", false);
            h.load_hand(&mut b2, 1, &["watrline"]);
            let mut missing_visible = false;
            for t in 0..90 {
                Exe3Harness::step(&mut b2, &mut l2, 0, if t == 2 { keys::A } else { 0 });
                for r in b2.objects.in_order() {
                    let o = b2.objects.get(r);
                    if saito_match::ids::local(&h.content.defs.kind(o.kind).key) == "mega/watrline-wave"
                        && o.panel.x == 3
                        && o.panel.y == 2
                        && (o.flags & obj_flags::VISIBLE != 0)
                    {
                        missing_visible = true;
                    }
                }
            }
            assert!(missing_visible, "WatrLine wave must remain VISIBLE over Missing panel (3,2)");
            assert_eq!(b2.objects.get(b2.player(0).unwrap()).hp, 640, "WatrLine must propagate across Missing onto P0");
        }

        // 8. Custom Screen builder: GaiaSwrd absorbs Cannon (140 total, 1 chip left); Muramasa rejects Atk+30!
        {
            let gaia = h.chip("gaiaswrd");
            let cannon = h.chip("cannon");
            let mura = h.chip("muramasa");
            let atk30 = h.chip("atk-30");
            let pick = |id| Pick {
                chip: FolderChip::new(id, ChipCode(0)),
                regular: false,
                marks: 0,
                listed: true,
                coded: true,
            };
            let mut pa_used = ProgramAdvancesUsed::default();
            let built_gaia = build(
                &[pick(gaia), pick(cannon)],
                1,
                &mut pa_used,
                &*h.content,
                false,
                PaLimit::Default,
                |id| h.content.defs.chip(id).record.damage,
            );
            assert_eq!(built_gaia.hand.ids[0], Some(gaia));
            assert_eq!(built_gaia.hand.ids[1], None, "Cannon must be absorbed out of hand by GaiaSwrd");
            assert_eq!(built_gaia.hand.damage[0] + built_gaia.hand.attack_bonus[0], 140);

            let built_mura = build(
                &[pick(mura), pick(atk30)],
                1,
                &mut pa_used,
                &*h.content,
                false,
                PaLimit::Default,
                |id| h.content.defs.chip(id).record.damage,
            );
            assert_eq!(built_mura.hand.ids[0], Some(mura));
            assert_eq!(built_mura.hand.attack_bonus[0], 0, "NO_PLUS_MODIFIER must reject Atk+30 on Muramasa");
        }
    }

    #[test]
    fn standard_p0_crashes_softlocks_and_drain_bug() {
        use saito_battle::input::keys;
        use saito_battle::object::flags as obj_flags;
        let h = Exe3Harness::new();

        // 1. Active `Fanfare` + `Mettaur`/`Bunny`/`Spikey`/`Jelly`: no dimming softlock and caster remains visible.
        for virus in ["mettaur", "bunny", "spikey", "jelly"] {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["fanfare"]);
            for t in 0..180 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b.is_dimmed(), "fanfare must finish dimming before {virus}");
            assert_eq!(h.count_kind(&b, "instruments/instrument-obstacle"), 1, "fanfare totem must be active");

            h.load_hand(&mut b, 0, &[virus]);
            for t in 0..700 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                let p0 = b.objects.get(b.player(0).unwrap());
                assert_ne!(p0.flags & obj_flags::VISIBLE, 0, "{virus} must keep MegaMan visible");
            }
            assert!(!b.is_dimmed(), "{virus} with active Fanfare must NOT softlock dimming");
        }

        // 2. `Needler1`: turret spawns, damages P1, and expires cleanly after ~261t deployed (not 65535t).
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["needler1"]);
            let mut saw_turret = false;
            for t in 0..520 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                saw_turret |= h.count_kind(&b, "needler/needler-turret") > 0;
            }
            assert!(saw_turret, "Needler1 must spawn utility/needler-turret");
            assert!(!b.is_dimmed(), "Needler1 must finish dimming");
            assert!(b.objects.get(b.player(1).unwrap()).hp < 1000, "Needler1 darts must damage P1");
            assert_eq!(h.count_kind(&b, "needler/needler-turret"), 0, "Needler1 deploy_life (i16) must expire cleanly");
        }

        // 3. `NrthWind`: strips opponent's Barrier with no ghost visual while preserving caster's own Barrier.
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["barr100"]);
            h.load_hand(&mut b, 1, &["barr100"]);
            for t in 0..20 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, if t == 2 { keys::A } else { 0 });
            }
            assert_eq!(h.count_kind(&b, "barrier-visual"), 2, "Both players must have barrier-visual");

            h.load_hand(&mut b, 0, &["nrthwind"]);
            for t in 0..280 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b.is_dimmed(), "NrthWind must finish dimming");
            let c0 = b.objects.get(b.player(0).unwrap()).collision.unwrap();
            let c1 = b.objects.get(b.player(1).unwrap()).collision.unwrap();
            assert_eq!(b.collision.get(c1).barrier, 0, "NrthWind must strip P1 barrier");
            assert_eq!(b.collision.get(c1).barrier_hp, 0, "NrthWind must clear P1 barrier HP");
            assert!(b.collision.get(c0).barrier > 0, "NrthWind must preserve P0 own barrier");
            assert_eq!(b.collision.get(c0).barrier_hp, 100, "NrthWind must preserve P0 own barrier HP");
            assert_eq!(h.count_kind(&b, "barrier-visual"), 1, "NrthWind must leave no ghost barrier-visual for P1");
        }
    }

    #[test]
    fn standard_push_and_occupied_mask_regressions() {
        use saito_battle::input::keys;
        let h = Exe3Harness::new();

        // 1. `AirShot1` smooth push (`collision_pushes`) + Barrier blocks AirShot push without stripping.
        {
            let (mut b, mut l) = h.fight();
            h.warp(&mut b, 1, 4, 2);
            h.load_hand(&mut b, 0, &["airshot1"]);
            for t in 0..35 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            let p1 = b.objects.get(b.player(1).unwrap());
            assert_eq!(p1.panel.x, 5, "AirShot1 must push unshielded P1 (4,2) -> (5,2)");
            assert_eq!(p1.hp, 980, "AirShot1 deals 20 dmg");

            let (mut b2, mut l2) = h.fight();
            h.warp(&mut b2, 1, 4, 2);
            h.load_hand(&mut b2, 1, &["barr100"]);
            h.load_hand(&mut b2, 0, &["airshot1"]);
            for t in 0..15 {
                Exe3Harness::step(&mut b2, &mut l2, 0, if t == 2 { keys::A } else { 0 });
            }
            for t in 0..35 {
                Exe3Harness::step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
            }
            let p1_2 = b2.objects.get(b2.player(1).unwrap());
            let c1_2 = p1_2.collision.unwrap();
            assert_eq!(p1_2.panel.x, 4, "Barr100 must block AirShot1 push");
            assert!(b2.collision.get(c1_2).barrier > 0, "AirShot1 must not strip Barr100");
            assert_eq!(b2.collision.get(c1_2).barrier_hp, 80, "AirShot1 must absorb 20 dmg into Barr100 without stripping");
        }

        // 2. `Wind` / `Fan`: do NOT strip `Barr100` (`takes_away_passes`), and push/pull THROUGH active `Guard` (`element = 5`).
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 1, &["barr100"]);
            for t in 0..15 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
            }
            h.load_hand(&mut b, 0, &["wind"]);
            for t in 0..160 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            let c1 = b.objects.get(b.player(1).unwrap()).collision.unwrap();
            assert!(b.collision.get(c1).barrier > 0, "Wind must NOT strip Barr100");
            assert_eq!(b.collision.get(c1).barrier_hp, 100, "Wind must leave Barr100 HP intact");

            // Wind vs Guard at (4,2) -> pushes P1 to (5,2) through Guard via `element = 5`.
            let (mut bw, mut lw) = h.fight();
            h.warp(&mut bw, 1, 6, 1);
            h.load_hand(&mut bw, 0, &["wind"]);
            for t in 0..160 {
                Exe3Harness::step(&mut bw, &mut lw, if t == 2 { keys::A } else { 0 }, 0);
                if !bw.is_dimmed() && h.count_kind(&bw, "wind/fan-object") > 0 && t > 10 {
                    break;
                }
            }
            for _ in 0..10 {
                Exe3Harness::step(&mut bw, &mut lw, 0, 0);
            }
            h.warp(&mut bw, 1, 4, 2);
            h.load_hand(&mut bw, 1, &["guard"]);
            for t in 0..40 {
                Exe3Harness::step(&mut bw, &mut lw, 0, if t == 12 { keys::A } else { 0 });
            }
            assert_eq!(bw.objects.get(bw.player(1).unwrap()).panel.x, 6, "Wind must push P1 (4,2)->(5,2)->(6,2) through Guard");

            // Fan vs Guard at (5,2) -> pulls P1 to (4,2) through Guard via `element = 5`.
            let (mut bf, mut lf) = h.fight();
            h.warp(&mut bf, 1, 6, 1);
            h.load_hand(&mut bf, 0, &["fan"]);
            for t in 0..160 {
                Exe3Harness::step(&mut bf, &mut lf, if t == 2 { keys::A } else { 0 }, 0);
                if !bf.is_dimmed() && h.count_kind(&bf, "wind/fan-object") > 0 && t > 10 {
                    break;
                }
            }
            for _ in 0..10 {
                Exe3Harness::step(&mut bf, &mut lf, 0, 0);
            }
            h.warp(&mut bf, 1, 5, 2);
            h.load_hand(&mut bf, 1, &["guard"]);
            for t in 0..40 {
                Exe3Harness::step(&mut bf, &mut lf, 0, if t == 12 { keys::A } else { 0 });
            }
            assert_eq!(bf.objects.get(bf.player(1).unwrap()).panel.x, 4, "Fan must pull P1 (5,2)->(4,2) through Guard");
        }

        // 3. `Rook` survives Breaking (`ObstacleCrush::SparesBreaking`), blocks `AirShot1` with Guard,
        //    is NOT pushed by `Wind` (ColRow 0x4A uses wind bits 0x1800, while `ObstacleTakeHits_Rook`
        //    `0x080AFB4E` tests physical push bits 0x0300 only), blocks a normal
        //    GutImpct punch, and `RockCube` slides full row on `AirShot1`.
        {
            let (mut b, mut l) = h.fight();
            h.warp(&mut b, 0, 1, 2);
            h.load_hand(&mut b, 0, &["rook"]);
            for t in 0..180 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b.is_dimmed(), "Rook must finish dimming");
            h.warp(&mut b, 0, 2, 1);
            h.warp(&mut b, 1, 3, 2);
            h.load_hand(&mut b, 1, &["hammer"]);
            for t in 0..50 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
            }
            let rook = h.first_kind(&b, "trap/rook-obstacle").expect("Rook must survive Breaking Hammer");
            assert_eq!(b.objects.get(rook).hp, 400, "Breaking Hammer deals 100 dmg to Rook without instant crush");
            // Non-breaking AirShot1 clangs off Rook's Guard (no push); Wind (`ColRow 0x4A`, actor-only push) also leaves Rook stationary!
            h.load_hand(&mut b, 1, &["airshot1"]);
            for t in 0..35 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
            }
            assert_eq!(b.objects.get(rook).panel.x, 2, "Non-breaking AirShot1 must clang off Rook Guard");

            h.warp(&mut b, 1, 5, 2);
            h.load_hand(&mut b, 1, &["wind"]);
            for t in 0..170 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
            }
            assert_eq!(b.objects.get(rook).panel.x, 2, "Wind (ColRow 0x4A) must NOT push Rook obstacle (0x080AFB4E checks 0x0300 only)");

            // A tapped GutImpct uses the same non-breaking row 0x07 as GutPunch.
            h.warp(&mut b, 1, 3, 2);
            h.load_hand(&mut b, 1, &["gutimpct"]);
            for t in 0..45 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
            }
            assert_eq!(b.objects.get(rook).panel.x, 2, "A normal GutImpct must respect Rook Guard");

            let (mut bc, mut lc) = h.fight();
            h.load_hand(&mut bc, 0, &["rockcube"]);
            for t in 0..190 {
                Exe3Harness::step(&mut bc, &mut lc, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!bc.is_dimmed(), "RockCube must finish dimming and rising");
            h.load_hand(&mut bc, 0, &["airshot1"]);
            for t in 0..40 {
                Exe3Harness::step(&mut bc, &mut lc, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(
                bc.objects.get(bc.player(1).unwrap()).hp,
                800,
                "AirShot1 must launch RockCube full-row slide into P1 at (5,2) for 200 dmg"
            );
        }
    }

    #[test]
    fn standard_anti_traps_and_stealth_regressions() {
        use saito_battle::collision::timer;
        use saito_battle::input::keys;
        let h = Exe3Harness::new();

        // 1. `AntiRecv`: instant non-dimming `2 * heal` trigger on `Recov30`.
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["antirecv"]);
            for t in 0..140 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b.is_dimmed(), "AntiRecv arming must finish");

            h.load_hand(&mut b, 0, &["cannon"]);
            for t in 0..60 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 960);

            h.load_hand(&mut b, 1, &["recov30"]);
            let mut saw_dim = false;
            for t in 0..40 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
                saw_dim |= b.is_dimmed();
            }
            assert!(!saw_dim, "EXE3 AntiRecv trigger must be instant and non-dimming");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 900, "AntiRecv must deal 2*30=60 dmg instead of healing (960 -> 900)");
        }

        // 2a. `Invis` persists under non-paralyzing piercing `BassGS` (`pierce_ends_flash = false`, `invis_hides_from_opponent = true`).
        {
            assert!(h.content.rules().invis_hides_from_opponent, "EXE3 must enable invis_hides_from_opponent");
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 1, &["invis"]);
            for t in 0..20 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
            }
            assert!(h.status_timer(&b, 1, timer::FLASH) > 0, "Invis must set flash timer");
            h.load_hand(&mut b, 0, &["bassgs"]);
            for t in 0..480 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b.is_dimmed(), "BassGS must finish dimming");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 300, "Piercing BassGS (700) must damage Invis target");
            assert!(h.status_timer(&b, 1, timer::FLASH) > 0, "Non-paralyzing piercing hit must NOT cancel Invis (pierce_ends_flash=false)");
        }

        // 2b. `FlashMan` hitting unbarriered `Invis` deals 100 dmg, clears `Invis` (`0x080B4E3E -> 0x080B5832`),
        //     restores visibility on P0's console, and inflicts Paralyze.
        {
            use saito_battle::collision::f1;
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 1, &["invis"]);
            for t in 0..20 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
            }
            let p1 = b.player(1).unwrap();
            let c1 = b.objects.get(p1).collision.unwrap();
            assert!(h.status_timer(&b, 1, timer::FLASH) > 0);
            assert!(!b.visible_to(p1, 0), "Invis target must be hidden on P0's console before FlashMan");
            h.load_hand(&mut b, 0, &["flashman"]);
            let mut max_para = 0u16;
            for t in 0..380 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                max_para = max_para.max(h.status_timer(&b, 1, timer::PARALYZE));
            }
            assert!(!b.is_dimmed(), "FlashMan must finish dimming");
            assert_eq!(b.objects.get(p1).hp, 900, "Piercing FlashMan V1 (50 Elec x2 vs Aqua) must damage Invis target");
            assert_eq!(h.status_timer(&b, 1, timer::FLASH), 0, "Paralyzing FlashMan must clear Invis flash timer");
            assert_eq!(b.collision.get(c1).f1 & (f1::INVISIBLE | f1::FLASHING), 0, "FlashMan must clear INVISIBLE/FLASHING");
            assert!(b.visible_to(p1, 0), "Clearing Invis on Paralyze must restore P1 visibility on P0's console");
            assert_ne!(b.collision.get(c1).f1 & f1::PARALYZED, 0, "FlashMan must inflict PARALYZED on Invis target");
            assert!((80..=90).contains(&max_para), "FlashMan V1 Paralyze timer ~90f (got {max_para})");
        }

        // 3. `Mole1` vs thrown `CannBall` (`hit_mod = 3`, A6BE `0x080D6434` / `0x080B4D50` / `0x080B0AF0`):
        //    - WITHOUT SuperArmor: flinches P1 and cancels Mole1 (`Collision_ClearStatusBits(col, 0xC0)`).
        //    - WITH SuperArmor: skips flinch (`0x080B4D56`), so Mole1 persists (`hit_ends_submerged = false`).
        for super_armor in [false, true] {
            let (mut b, mut l) = h.fight();
            b.stats[1].super_armor = super_armor;
            if super_armor {
                let p1 = b.player(1).unwrap();
                let c1 = b.objects.get(p1).collision.unwrap();
                b.collision.get_mut(c1).f1 |= saito_battle::collision::f1::SUPERARMOR;
            }
            h.load_hand(&mut b, 1, &["mole1"]);
            for t in 0..160 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
                if !b.is_dimmed() && h.status_timer(&b, 1, timer::SUBMERGED) > 0 {
                    break;
                }
            }
            assert!(h.status_timer(&b, 1, timer::SUBMERGED) > 0, "Mole1 must activate submerged timer");
            h.warp(&mut b, 1, 5, 2);
            h.load_hand(&mut b, 0, &["cannball"]);
            for t in 0..80 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 840, "Thrown CannBall must hit submerged Mole1 for 160");
            if super_armor {
                assert!(
                    h.status_timer(&b, 1, timer::SUBMERGED) > 0,
                    "With SuperArmor, CannBall skips flinch so Mole1 must persist"
                );
            } else {
                assert_eq!(
                    h.status_timer(&b, 1, timer::SUBMERGED),
                    0,
                    "Without SuperArmor, CannBall (hit_mod=3) flinches P1 and must cancel Mole1"
                );
            }
        }

        // 4. `CopyDmg` probe bypasses `Guard` (`element = 5`) without triggering retaliation.
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["copydmg"]);
            h.load_hand(&mut b, 1, &["guard"]);
            for t in 0..35 {
                let k = if t == 2 { keys::A } else { 0 };
                Exe3Harness::step(&mut b, &mut l, k, k);
            }
            assert_eq!(h.count_kind(&b, "copydmg/mark"), 1, "CopyDmg element=5 probe must bypass P1 Guard and attach mark");
            assert_eq!(b.objects.get(b.player(0).unwrap()).hp, 1000, "CopyDmg probe must NOT trigger Guard counter ShockWave");
        }
    }

    #[test]
    fn cannon_family_uses_modifier_two_and_flinches_players() {
        use saito_battle::collision::{f1, timer};
        use saito_battle::input::keys;

        let h = Exe3Harness::new();
        for (chip, damage) in [("cannon", 40), ("hicannon", 60), ("m-cannon", 80), ("zeroed", 40)] {
            let (mut b, mut layers) = h.fight();
            h.load_hand(&mut b, 0, &[chip]);
            let target = b.player(1).unwrap();
            let hp = b.objects.get(target).hp;
            let mut modifier = None;
            let mut flinched = false;
            for t in 0..40 {
                Exe3Harness::step(&mut b, &mut layers, if t == 2 { keys::A } else { 0 }, 0);
                if let Some(shot) = h.first_kind(&b, "projectile") {
                    if let Some(cid) = b.objects.get(shot).collision {
                        modifier = Some(b.collision.get(cid).hit_mod_base);
                    }
                }
                let cid = b.objects.get(target).collision.unwrap();
                flinched |= b.collision.get(cid).f1 & f1::FLINCHING != 0;
            }
            // A6BE: indices 2 and 3 look identical in PvP. Check the shot itself too.
            assert_eq!(modifier, Some(2), "{chip}");
            assert_eq!(b.objects.get(target).hp, hp - damage, "{chip}");
            assert!(flinched && h.status_timer(&b, 1, timer::FLASH) > 0, "{chip}");
        }
    }

    #[test]
    fn reflect_antidmg_back_special_and_aqua_charge_use_rom_hit_modifiers() {
        use saito_battle::collision::{f1, timer};
        use saito_battle::input::keys;

        let h = Exe3Harness::new();

        // 1. Reflect B+Left counter shot uses Atk01 row 0 (A6BE 0x080B140A..16: hit_mod = 2, z = 0x18_0000).
        {
            let (mut b, mut layers) = h.fight();
            let w = h.content.defs.weapon_by_key("megaman/reflect");
            assert!(w.is_some(), "missing megaman/reflect weapon");
            b.stats[0].weapons.back_special = w;
            let p0 = b.player(0).unwrap();
            let ai0 = b.objects.get(p0).actor.unwrap();
            b.actors.get_mut(ai0).back_special = w;
            let p1 = b.player(1).unwrap();
            let mut reflected_mod = None;
            let mut reflected_z = None;
            let mut p1_flinched = false;
            for t in 0..40 {
                let p0_in = if t == 2 { keys::B | keys::LEFT } else { 0 };
                let p1_in = if t == 4 { keys::B } else { 0 };
                Exe3Harness::step(&mut b, &mut layers, p0_in, p1_in);
                for r in b.objects.in_order() {
                    let o = b.objects.get(r);
                    if o.alliance == 0 && h.content.defs.kind(o.kind).key.ends_with("projectile") {
                        if let Some(cid) = o.collision {
                            reflected_mod = Some(b.collision.get(cid).hit_mod_base);
                            reflected_z = Some(o.pos.z);
                        }
                    }
                }
                let c1 = b.objects.get(p1).collision.unwrap();
                p1_flinched |= b.collision.get(c1).f1 & f1::FLINCHING != 0;
            }
            assert_eq!(reflected_mod, Some(2), "Reflect shot must use Atk01 row 0 hit_mod = 2");
            assert_eq!(reflected_z, Some(0x18_0000), "Reflect shot must spawn at z = 0x18_0000");
            assert_eq!(b.objects.get(p1).hp, 900, "Reflect shot must deal 100 damage");
            assert!(p1_flinched && h.status_timer(&b, 1, timer::FLASH) > 0, "Reflect must flinch and flash player");
        }

        // 2. Shadow Style / AntiDmg NCP B+Left shuriken uses Atk[0x13] (A6BE 0x080D7D60: hit_mod = 1, no flash).
        {
            let (mut b, mut layers) = h.fight();
            let w = h.content.defs.weapon_by_key("megaman/anti-dmg");
            assert!(w.is_some(), "missing megaman/anti-dmg weapon");
            b.stats[0].weapons.back_special = w;
            let p0 = b.player(0).unwrap();
            let ai0 = b.objects.get(p0).actor.unwrap();
            b.actors.get_mut(ai0).back_special = w;
            let p1 = b.player(1).unwrap();
            let mut shuriken_mod = None;
            let mut p1_flinched = false;
            let mut p1_flashed = false;
            for t in 0..70 {
                let p0_in = if t == 2 { keys::B | keys::LEFT } else { 0 };
                let p1_in = if t == 4 { keys::B } else { 0 };
                Exe3Harness::step(&mut b, &mut layers, p0_in, p1_in);
                if let Some(sh) = h.first_kind(&b, "shuriken") {
                    if let Some(cid) = b.objects.get(sh).collision {
                        shuriken_mod = Some(b.collision.get(cid).hit_mod_base);
                    }
                }
                let c1 = b.objects.get(p1).collision.unwrap();
                p1_flinched |= b.collision.get(c1).f1 & f1::FLINCHING != 0;
                p1_flashed |= h.status_timer(&b, 1, timer::FLASH) > 0;
            }
            assert_eq!(shuriken_mod, Some(1), "AntiDmg B+Left shuriken must use hit_mod = 1");
            assert_eq!(b.objects.get(p1).hp, 900, "AntiDmg B+Left shuriken must deal 100 damage");
            assert!(p1_flinched, "AntiDmg B+Left shuriken must flinch player");
            assert!(!p1_flashed, "AntiDmg B+Left shuriken must NOT trigger mercy flash");
        }

        // 3. Aqua Style Charged Shot (Bubbler) uses Atk02 (A6BE 0x080D5FE2: hit_mod = 0, no flinch / no flash).
        {
            let (mut b, mut layers) = h.fight();
            let w = h.content.defs.weapon_by_key("megaman/charged-shot/aqua");
            assert!(w.is_some(), "missing megaman/charged-shot/aqua weapon");
            b.stats[0].charge = 4; // Lv5 -> 91t full charge
            b.stats[0].weapons.charge_shot = w;
            let p0 = b.player(0).unwrap();
            let ai0 = b.objects.get(p0).actor.unwrap();
            b.actors.get_mut(ai0).charge_shot = w;
            let p1 = b.player(1).unwrap();
            Exe3Harness::step(&mut b, &mut layers, 0, 0);
            Exe3Harness::step(&mut b, &mut layers, 0, 0);
            for _ in 0..95 {
                Exe3Harness::step(&mut b, &mut layers, keys::B, 0);
            }
            let mut p1_flinched = false;
            let mut p1_flashed = false;
            for _ in 0..40 {
                Exe3Harness::step(&mut b, &mut layers, 0, 0);
                let c1 = b.objects.get(p1).collision.unwrap();
                p1_flinched |= b.collision.get(c1).f1 & f1::FLINCHING != 0;
                p1_flashed |= h.status_timer(&b, 1, timer::FLASH) > 0;
            }
            assert_eq!(b.objects.get(p1).hp, 960, "Aqua Style Wlv1 Bubbler must deal 40 damage");
            assert!(!p1_flinched, "Aqua Style Bubbler must NOT flinch player");
            assert!(!p1_flashed, "Aqua Style Bubbler must NOT trigger mercy flash");
        }
    }

    #[test]
    fn standard_attack_and_obstacle_rom_regressions() {
        use saito_battle::collision::timer;
        use saito_battle::content::ChipCode;
        use saito_battle::custom::builder::{Pick, ProgramAdvancesUsed, build};
        use saito_battle::custom::FolderChip;
        use saito_battle::input::keys;
        use saito_battle::setup::PaLimit;
        let h = Exe3Harness::new();
        let cracked = h.panel("cracked");
        let sand = h.panel("sand");
        let lava = h.panel("lava");

        // 1. `Geddon1` and `Geddon2` both crack Metal panels.
        for gchip in ["geddon1", "geddon2"] {
            let (mut b, mut l) = h.fight();
            h.set_panel_kind(&mut b, 4, 2, "metal", true);
            h.set_panel_kind(&mut b, 5, 2, "metal", true);
            h.load_hand(&mut b, 0, &[gchip]);
            for t in 0..320 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b.is_dimmed(), "{gchip} must finish dimming");
            assert_eq!(b.field.panel(4, 2).unwrap().kind, cracked, "{gchip} must crack Metal (4,2)");
            assert_eq!(b.field.panel(5, 2).unwrap().kind, cracked, "{gchip} must crack occupied Metal (5,2)");
        }

        // 2. `Lava` does NOT burn while dimmed and persists past 960t.
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["lavastge"]);
            for t in 0..180 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                if b.is_dimmed() {
                    assert_eq!(
                        b.objects.get(b.player(1).unwrap()).hp,
                        1000,
                        "LavaStge panels must NOT burn while dimmed"
                    );
                }
            }
            let (mut b2, mut l2) = h.fight();
            h.set_panel_kind(&mut b2, 4, 2, "lava", true);
            for _ in 0..1020 {
                Exe3Harness::step(&mut b2, &mut l2, 0, 0);
            }
            assert_eq!(b2.field.panel(4, 2).unwrap().kind, lava, "EXE3 Lava panel must persist beyond 960 ticks");
        }

        // 3. Boosted `LavaCan1` passes through obstacle + enemy while still blocked by `Invis`.
        {
            let (mut b, mut l) = h.fight();
            h.set_panel_kind(&mut b, 1, 2, "lava", true);
            h.load_hand(&mut b, 1, &["rockcube"]);
            for t in 0..190 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
            }
            assert!(!b.is_dimmed(), "RockCube must finish dimming and rising");
            let cube = h.first_kind(&b, "rockcube/rock").expect("P1 RockCube at (4,2)");
            h.load_hand(&mut b, 0, &["lavacan1"]);
            for t in 0..70 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(b.objects.get(cube).hp, 100, "Boosted LavaCan1 (90+10=100) hits RockCube (200 -> 100)");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 900, "Boosted LavaCan1 passes through RockCube to hit P1 for 100");

            let (mut bi, mut li) = h.fight();
            h.set_panel_kind(&mut bi, 1, 2, "lava", true);
            h.load_hand(&mut bi, 1, &["invis"]);
            for t in 0..15 {
                Exe3Harness::step(&mut bi, &mut li, 0, if t == 2 { keys::A } else { 0 });
            }
            h.load_hand(&mut bi, 0, &["lavacan1"]);
            for t in 0..70 {
                Exe3Harness::step(&mut bi, &mut li, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(bi.objects.get(bi.player(1).unwrap()).hp, 1000, "Boosted LavaCan1 must still be blocked by Invis");
        }

        // 4. `AirStrm1` on non-Sand panel: tornado hits at most once (max 50 dmg).
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["airstrm1"]);
            for t in 0..200 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            let hp = b.objects.get(b.player(1).unwrap()).hp;
            assert!(hp == 950 || hp == 1000, "AirStrm1 non-Sand tornado must hit at most once (got hp={hp})");
        }

        // 5. `Shake1`: Guard blocks non-breaking `Cannon` at landing, and survives Hole + Breaking `ZeusHamr`.
        {
            let (mut b, mut l) = h.fight();
            h.warp(&mut b, 1, 6, 2);
            h.load_hand(&mut b, 0, &["shake1"]);
            h.load_hand(&mut b, 1, &["cannon"]);
            for t in 0..70 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, if t == 48 { keys::A } else { 0 });
                if let Some(sr) = h.first_kind(&b, "shake/shake-mole") {
                    assert!(!b.objects.sprite(sr).look.white, "Non-breaking Cannon must clang off Shake1 Guard");
                }
            }
            assert_eq!(h.count_kind(&b, "shake/shake-mole"), 1, "Shake1 must remain active after Cannon");
            h.set_panel_kind(&mut b, 5, 2, "missing", false);
            h.load_hand(&mut b, 1, &["zeushamr"]);
            for t in 0..90 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
            }
            assert_eq!(h.count_kind(&b, "shake/shake-mole"), 1, "Shake1 must survive Hole + Breaking ZeusHamr");
        }

        // 6. `RockArm1` on Sand suppresses shockwave & immobilize and leaves Sand intact.
        {
            let (mut b, mut l) = h.fight();
            h.set_panel_kind(&mut b, 3, 2, "sand", true);
            h.load_hand(&mut b, 0, &["rockarm1"]);
            let mut max_imm = 0u16;
            for t in 0..80 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                max_imm = max_imm.max(h.status_timer(&b, 1, timer::IMMOBILIZE));
            }
            assert_eq!(b.field.panel(3, 2).unwrap().kind, sand, "RockArm1 must preserve Sand landing panel");
            assert_eq!(max_imm, 0, "RockArm1 on Sand must suppress field-wide Immobilize");
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 1000, "RockArm1 on Sand must suppress shockwave");
        }

        // 7. `Panic`: fails without Confusion / Lv3 move bug, inflicts 960t Confuse when P0 is Confused.
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["panic"]);
            for t in 0..25 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(h.status_timer(&b, 1, timer::CONFUSE), 0, "Panic must whiff when P0 is not Confused");

            h.set_panel_kind(&mut b, 2, 2, "grass", true);
            h.load_hand(&mut b, 1, &["spice1"]);
            for t in 0..45 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
            }
            assert!(h.status_timer(&b, 0, timer::CONFUSE) > 0, "Spice1 must confuse P0 on Grass");
            h.load_hand(&mut b, 0, &["panic"]);
            for t in 0..20 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(
                h.status_timer(&b, 1, timer::CONFUSE) >= 940,
                "Panic while Confused must inflict 960t Confuse on P1 (got {})",
                h.status_timer(&b, 1, timer::CONFUSE)
            );
        }

        // 8. `Team1` spawns moving 10-HP destructible `utility/team-shot`.
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["team1"]);
            let mut shot_hp = None;
            for t in 0..340 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                if let Some(sr) = h.first_kind(&b, "team/team-shot") {
                    shot_hp = Some(b.objects.get(sr).max_hp);
                }
            }
            assert_eq!(shot_hp, Some(10), "Team1 must spawn 10-HP utility/team-shot");
            assert!(!b.is_dimmed(), "Team1 must finish dimming");
        }

        // 9. `Mushy` sweeps clockwise across 7 panels around (3,2), skipping (-1,0) = (2,2).
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["mushy"]);
            let mut seen_ids = Vec::new();
            let mut visited = Vec::new();
            for t in 0..620 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                seen_ids.retain(|&r| {
                    b.objects.get(r).flags & saito_battle::object::flags::ACTIVE != 0
                        && Exe3Harness::sprite_key(&b, r) == Some("spice-powder")
                });
                for r in b.objects.in_order() {
                    if Exe3Harness::sprite_key(&b, r) == Some("spice-powder") && !seen_ids.contains(&r) {
                        seen_ids.push(r);
                        let o = b.objects.get(r);
                        let p = saito_battle::object::PanelPos::under(o.pos.x, o.pos.y, 0);
                        visited.push((p.x, p.y));
                    }
                }
            }
            assert!(!b.is_dimmed(), "Mushy must finish dimming");
            assert_eq!(
                visited,
                vec![(2, 1), (3, 1), (4, 1), (4, 2), (4, 3), (3, 3), (2, 3)],
                "Mushy must sweep clockwise around (3,2) skipping (-1,0)"
            );
        }

        // 10. Virus Breeder `no_plus_modifier` prevents `Atk+10` boost on `Mettaur`.
        {
            let mettaur = h.chip("mettaur");
            let atk10 = h.chip("atk-10");
            let pick = |id| Pick {
                chip: FolderChip::new(id, ChipCode(0)),
                regular: false,
                marks: 0,
                listed: true,
                coded: true,
            };
            let mut pa_used = ProgramAdvancesUsed::default();
            let built = build(
                &[pick(mettaur), pick(atk10)],
                1,
                &mut pa_used,
                &*h.content,
                false,
                PaLimit::Default,
                |id| h.content.defs.chip(id).record.damage,
            );
            assert_eq!(built.hand.ids[0], Some(mettaur));
            assert_eq!(built.hand.ids[1], Some(atk10), "NO_PLUS_MODIFIER must NOT absorb Atk+10 into Mettaur");
            assert_eq!(built.hand.attack_bonus[0], 0, "NO_PLUS_MODIFIER must reject Atk+10 damage bonus on Mettaur");
        }
    }

    #[test]
    fn exe3_audio_and_vfx_match_rom() {
        use saito_battle::sound::{SoundCue, SoundId};
        use saito_content_api::{AssetKind, Value};
        use saito_battle::input::keys;

        let h = Exe3Harness::new();
        let sound_id = |name: &str| {
            SoundId(
                h.content
                    .assets
                    .handle(AssetKind::Sound, name)
                    .unwrap_or_else(|| panic!("missing EXE3 sound {name}")),
            )
        };
        let has_sfx = |cues: &[SoundCue], name: &str| {
            let sid = sound_id(name);
            cues.iter().any(|&c| c == SoundCue::Effect(sid))
        };
        let count_sfx = |cues: &[SoundCue], name: &str| {
            let sid = sound_id(name);
            cues.iter().filter(|&&c| c == SoundCue::Effect(sid)).count()
        };

        let base_setup = || {
            let setup_line = build_setup_line(h.compat);
            let Line::Setup(setup) = parse_line(&setup_line).unwrap() else { panic!("expected setup") };
            setup_of(&setup, &h.content, h.compat).unwrap()
        };
        let start_battle_with = |round_setup: saito_battle::setup::RoundSetup, configure: &dyn Fn(&mut Battle)| {
            let mut b = Battle::new(round_setup, h.content.clone());
            configure(&mut b);
            let mut layers = saito_battle::custom::Lockstep::new(&b);
            let mut startup_cues = Vec::new();
            let mut custom_close_volume_cues = Vec::new();
            let mut saw_custom = false;
            for t in 0..400 {
                let mut raw = [PlayerTick::default(); 2];
                if b.round.mode == saito_battle::battle::mode::CUSTOM {
                    saw_custom = true;
                    if t % 8 == 0 {
                        raw[0].held = keys::START;
                        raw[1].held = keys::START;
                    } else if t % 8 == 4 {
                        raw[0].held = keys::A;
                        raw[1].held = keys::A;
                    }
                }
                let input = layers.input(&b, &raw);
                b.tick(&input, TickEvents::default());
                layers.follow(&b);
                startup_cues.extend_from_slice(b.sound_cues());
                if saw_custom
                    && b.round.mode == saito_battle::battle::mode::FIGHTING
                    && b.fight.state == saito_battle::battle::fight::FIGHTING
                {
                    for &cue in b.sound_cues() {
                        if matches!(cue, SoundCue::Volume { .. }) {
                            custom_close_volume_cues.push(cue);
                        }
                    }
                    break;
                }
            }
            assert_eq!(b.fight.state, saito_battle::battle::fight::FIGHTING);
            (b, layers, startup_cues, custom_close_volume_cues)
        };
        let start_battle = |round_setup: saito_battle::setup::RoundSetup| start_battle_with(round_setup, &|_| {});
        let warp_player = |b: &mut Battle, side: u8, x: u8, y: u8| {
            let p = b.player(side).unwrap();
            let (px, py) = saito_battle::kinds::player::panel_coordinates(x, y);
            let o = b.objects.get_mut(p);
            o.panel.x = x;
            o.panel.y = y;
            o.future_panel = o.panel;
            o.pos.x = px;
            o.pos.y = py;
            b.update_collision_panels(p);
        };

        // 1. Custom screen sound player & no close volume restore.
        {
            assert_eq!(h.content.rules().custom_screen.hover.players, [31, 8]);
            assert!(h.content.rules().custom_screen.restore_players.is_empty());
            let (_b, _l, _cues, close_vols) = start_battle(base_setup());
            assert!(close_vols.is_empty(), "EXE3 custom close must not restore volume: {close_vols:?}");
        }

        // 2. Navi deletion: `sfx-confirm` (0x73), NOT `deleted` (0x70), and single `deletion` effect.
        {
            let mut setup = base_setup();
            setup.navi_stats[1].first_barrier = None;
            let (mut b, mut l, _, _) = start_battle(setup);
            b.objects.get_mut(b.player(1).unwrap()).hp = 1;
            h.load_hand(&mut b, 0, &["cannon"]);
            let mut cues = Vec::new();
            let mut deletion_objs = std::collections::BTreeSet::new();
            let mut max_concurrent_del = 0usize;
            for t in 0..70 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                cues.extend_from_slice(b.sound_cues());
                let mut cur_del = 0usize;
                for r in b.objects.in_order() {
                    if Exe3Harness::sprite_key(&b, r) == Some("deletion") {
                        deletion_objs.insert(r);
                        cur_del += 1;
                    }
                }
                max_concurrent_del = max_concurrent_del.max(cur_del);
            }
            assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 0, "P1 must be deleted");
            assert!(has_sfx(&cues, "sfx-confirm"), "deletion must play `sfx-confirm` (0x73)");
            assert!(!has_sfx(&cues, "deleted"), "deletion must not play `deleted` (0x70)");
            assert_eq!(deletion_objs.len(), 1, "deletion must spawn a single 14-03 effect object");
            assert_eq!(max_concurrent_del, 1);
        }

        // 3. BubbleWrap barrier: `fade` (0x93) on setup, NOT `barrier` (0xA8).
        {
            let mut setup = base_setup();
            let bw = h.content.defs.record("barrier/bubble-wrap").expect("barrier/bubble-wrap");
            setup.navi_stats[0].first_barrier = Some(bw);
            setup.navi_stats[1].first_barrier = None;
            let (_b, _l, startup_cues, _) = start_battle(setup);
            assert!(has_sfx(&startup_cues, "fade"), "BubbleWrap must play `fade` (0x93)");
            assert!(!has_sfx(&startup_cues, "barrier"), "BubbleWrap must not play `barrier` (0xA8)");
        }

        // 4. Balance (0x134): 36 `lightning` (0xBB) cues from bolts only, none between Storm 1 & Storm 2 (t=90).
        {
            let (mut b, mut l, _, _) = start_battle(base_setup());
            h.load_hand(&mut b, 0, &["balance"]);
            let mut cues = Vec::new();
            let mut stage = 0u8; // 0=before storm1, 1=in storm1, 2=between storms (incl. t=90), 3=storm2+
            let mut gap_ticks = 0usize;
            let mut gap_lightning = 0usize;
            for t in 0..320 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                cues.extend_from_slice(b.sound_cues());
                let storm_active = h.count_kind(&b, "giga/balance-storm") > 0;
                match stage {
                    0 if storm_active => stage = 1,
                    1 if !storm_active => stage = 2,
                    2 if storm_active => stage = 3,
                    _ => {}
                }
                if stage == 2 {
                    gap_ticks += 1;
                    gap_lightning += count_sfx(b.sound_cues(), "lightning");
                }
            }
            assert!(stage == 3 && gap_ticks >= 20, "expected gap between Storm 1 and Storm 2 (stage={stage}, gap={gap_ticks})");
            assert_eq!(count_sfx(&cues, "lightning"), 36, "Balance must emit 0xBB only from the 36 storm bolts");
            assert_eq!(gap_lightning, 0, "Balance t=90 flash/shake must not emit `lightning`");
        }

        // 5. Weapon Bug Lv 1..3 + BrakChrg on Lv 2.
        {
            // Lv 1: RockCube, no spawn sound.
            let (mut b1, mut l1, _, _) = start_battle_with(base_setup(), &|b| {
                b.stats[0].weapons.charge_shot = h.content.defs.weapon_by_key("megaman/charged-shot/bug-rock-cube");
            });
            let mut cues1 = Vec::new();
            for _ in 0..210 {
                Exe3Harness::step(&mut b1, &mut l1, keys::B, 0);
            }
            for _ in 0..45 {
                Exe3Harness::step(&mut b1, &mut l1, 0, 0);
                cues1.extend_from_slice(b1.sound_cues());
            }
            assert!(h.count_kind(&b1, "rockcube/rock") > 0, "Weapon Bug Lv1 must spawn RockCube");
            assert!(!has_sfx(&cues1, "fade") && !has_sfx(&cues1, "shield"), "Lv1 must have no spawn sound");

            // Lv 2 (plain): `shield` (0x8C), NOT `freeze` (0xAE), `bug-water` (0c-18), 100 Aqua dmg.
            let run_lv2 = |brake_charge: bool, p1_guard: bool| {
                let mut setup2 = base_setup();
                setup2.navi_stats[1].first_barrier = None;
                let (mut b2, mut l2, _, _) = start_battle_with(setup2, &|b| {
                    b.stats[0].weapons.charge_shot = h.content.defs.weapon_by_key("megaman/charged-shot/bug-bubble");
                    if brake_charge {
                        b.stats[0].set_game_stat(&h.content, "brake_charge", Value::Bool(true)).unwrap();
                    }
                });
                warp_player(&mut b2, 0, 3, 2);
                warp_player(&mut b2, 1, 4, 2);
                if p1_guard {
                    h.load_hand(&mut b2, 1, &["guard"]);
                }
                for _ in 0..125 {
                    Exe3Harness::step(&mut b2, &mut l2, keys::B, 0);
                }
                let mut cues2 = Vec::new();
                let mut saw_bug_water = false;
                for t in 0..45 {
                    let k1 = if p1_guard && t == 0 { keys::A } else { 0 };
                    Exe3Harness::step(&mut b2, &mut l2, 0, k1);
                    cues2.extend_from_slice(b2.sound_cues());
                    for r in b2.objects.in_order() {
                        if Exe3Harness::sprite_key(&b2, r) == Some("bug-water") {
                            saw_bug_water = true;
                        }
                    }
                }
                let bug_water_left = b2.objects.in_order().into_iter().any(|r| Exe3Harness::sprite_key(&b2, r) == Some("bug-water"));
                (cues2, saw_bug_water, bug_water_left, b2.objects.get(b2.player(1).unwrap()).hp)
            };

            let (cues2, saw_water, water_left, hp_plain) = run_lv2(false, false);
            assert!(has_sfx(&cues2, "shield"), "Weapon Bug Lv2 must play `shield` (0x8C)");
            assert!(!has_sfx(&cues2, "freeze"), "Weapon Bug Lv2 must not play `freeze` (0xAE)");
            assert!(saw_water && !water_left, "Weapon Bug Lv2 must attach and detach `0c-18`");
            assert_eq!(hp_plain, 900, "Weapon Bug Lv2 must deal 100 Aqua damage");

            let (_cues_guard_block, _, _, hp_guarded) = run_lv2(false, true);
            assert_eq!(hp_guarded, 1000, "plain Weapon Bug Lv2 must bounce off Guard");

            let (_cues_guard_break, _, _, hp_broken) = run_lv2(true, true);
            assert_eq!(hp_broken, 900, "BrakChrg Weapon Bug Lv2 must break Guard and deal 100 damage");

            // Lv 3: `fade` (0x93) + `shield` (0x8C), `spice` (0c-17), 0 dmg.
            let (mut b3, mut l3, _, _) = start_battle_with(base_setup(), &|b| {
                b.stats[0].weapons.charge_shot = h.content.defs.weapon_by_key("megaman/charged-shot/bug-taunt");
            });
            warp_player(&mut b3, 0, 3, 2);
            warp_player(&mut b3, 1, 4, 2);
            for _ in 0..125 {
                Exe3Harness::step(&mut b3, &mut l3, keys::B, 0);
            }
            let mut cues3 = Vec::new();
            let mut saw_spice = false;
            for _ in 0..45 {
                Exe3Harness::step(&mut b3, &mut l3, 0, 0);
                cues3.extend_from_slice(b3.sound_cues());
                for r in b3.objects.in_order() {
                    if Exe3Harness::sprite_key(&b3, r) == Some("spice") {
                        saw_spice = true;
                    }
                }
            }
            let spice_left = b3.objects.in_order().into_iter().any(|r| Exe3Harness::sprite_key(&b3, r) == Some("spice"));
            assert!(has_sfx(&cues3, "fade") && has_sfx(&cues3, "shield"), "Lv3 must play `fade` (0x93) + `shield` (0x8C)");
            assert!(saw_spice && !spice_left, "Lv3 must attach and detach `0c-17`");
            assert_eq!(b3.objects.get(b3.player(1).unwrap()).hp, 1000, "Lv3 taunt must deal 0 damage");
        }
    }

    #[test]
    fn exe3_board_bugs_s201_s203_s204_s205_s206_regressions() {
        use saito_battle::collision::timer;
        use saito_battle::input::keys;
        use saito_battle::object::flags;
        use saito_battle::setup::Supports;
        use saito_battle::sound::{SoundCue, SoundId};
        use saito_content_api::AssetKind;

        let h = Exe3Harness::new();
        let sound_id = |name: &str| {
            SoundId(
                h.content
                    .assets
                    .handle(AssetKind::Sound, name)
                    .unwrap_or_else(|| panic!("missing EXE3 sound {name}")),
            )
        };
        let has_sfx = |cues: &[SoundCue], name: &str| {
            let sid = sound_id(name);
            cues.iter().any(|&c| c == SoundCue::Effect(sid))
        };
        let base_setup = || {
            let setup_line = build_setup_line(h.compat);
            let Line::Setup(setup) = parse_line(&setup_line).unwrap() else { panic!("expected setup") };
            setup_of(&setup, &h.content, h.compat).unwrap()
        };
        let start_battle_with = |round_setup: saito_battle::setup::RoundSetup, configure: &dyn Fn(&mut Battle)| {
            let mut b = Battle::new(round_setup, h.content.clone());
            configure(&mut b);
            let mut layers = saito_battle::custom::Lockstep::new(&b);
            for t in 0..400 {
                let mut raw = [PlayerTick::default(); 2];
                if b.round.mode == saito_battle::battle::mode::CUSTOM {
                    if t % 8 == 0 {
                        raw[0].held = keys::START;
                        raw[1].held = keys::START;
                    } else if t % 8 == 4 {
                        raw[0].held = keys::A;
                        raw[1].held = keys::A;
                    }
                }
                let input = layers.input(&b, &raw);
                b.tick(&input, TickEvents::default());
                layers.follow(&b);
                if b.round.mode == saito_battle::battle::mode::FIGHTING
                    && b.fight.state == saito_battle::battle::fight::FIGHTING
                {
                    break;
                }
            }
            assert_eq!(b.fight.state, saito_battle::battle::fight::FIGHTING);
            (b, layers)
        };

        // 1. S-201: Poison panel trail emits SFX `0xB6` (`arrive`), NOT `0x10F` (`panel-poison`),
        //    and spawns purple `Effect_RisingPuff` (`rising-bubble`: `small-puff`, anim 1, palette 1, rising z)
        //    on every solid panel stepped off (including already-Poison panels).
        {
            let mut setup = base_setup();
            setup.navi_stats[0].bugs.panel_trail_kind = 4;
            setup.navi_stats[1].first_barrier = None;
            let (mut b, mut l) = start_battle_with(setup, &|_| {});
            let poison = h.panel("poison");
            let mut cues = Vec::new();
            let mut saw_puff = false;
            let mut puff_rose = false;
            let p0 = b.player(0).unwrap();
            let (p22_x, p22_y) = (b.objects.get(p0).pos.x, b.objects.get(p0).pos.y);
            for t in 0..20 {
                Exe3Harness::step(&mut b, &mut l, if t < 6 { keys::RIGHT } else { 0 }, 0);
                cues.extend_from_slice(b.sound_cues());
                if let Some(r) = h.first_kind(&b, "rising-bubble") {
                    let o = b.objects.get(r);
                    if o.pos.x == p22_x && o.pos.y == p22_y {
                        saw_puff = true;
                        let spr = b.objects.sprite(r);
                        assert_eq!(spr.anim, 1, "poison trail puff must use small-puff anim 1");
                        assert_eq!(spr.look.palette, 1, "poison trail puff must use purple palette 1");
                        if o.pos.z > 0 {
                            puff_rose = true;
                        }
                    }
                }
            }
            assert_eq!(b.field.panel(2, 2).unwrap().kind, poison, "panel stepped off must turn Poison");
            assert!(has_sfx(&cues, "arrive"), "poison panel trail must play `arrive` (0xB6): {cues:?}");
            assert!(!has_sfx(&cues, "panel-poison"), "poison panel trail must NOT play `panel-poison` (0x10F)");
            assert!(saw_puff, "poison panel trail must spawn `rising-bubble` puff at stepped-off panel (2,2)");
            assert!(puff_rose, "poison panel trail `rising-bubble` must rise in +z");

            // Stepping back onto already-Poison (2,2) and stepping off again still triggers puff + SFX 0xB6.
            for t in 0..16 {
                Exe3Harness::step(&mut b, &mut l, if t < 6 { keys::LEFT } else { 0 }, 0);
            }
            // Wait for any previous puffs to finish.
            for _ in 0..20 {
                Exe3Harness::step(&mut b, &mut l, 0, 0);
            }
            let mut second_cues = Vec::new();
            let mut second_puff = false;
            for t in 0..16 {
                Exe3Harness::step(&mut b, &mut l, if t < 6 { keys::RIGHT } else { 0 }, 0);
                second_cues.extend_from_slice(b.sound_cues());
                if let Some(r) = h.first_kind(&b, "rising-bubble") {
                    let o = b.objects.get(r);
                    if o.pos.x == p22_x && o.pos.y == p22_y {
                        second_puff = true;
                    }
                }
            }
            assert!(has_sfx(&second_cues, "arrive"), "stepping off already-Poison panel must still play `arrive`");
            assert!(second_puff, "stepping off already-Poison panel must still spawn purple `rising-bubble`");
        }

        // 2. S-203: Rush Support intercepts Shadow / Invis / Mole1 / Z-Canon1, uses uncuttable dimming + telop,
        //    consumes opponent hand cursor, does NOT warp MegaMan, paralyzes 190t (even through existing Shadow).
        for chip_name in ["shadow", "invis", "mole1", "z-canon1"] {
            let mut setup = base_setup();
            setup.navi_stats[1].support = Some(Supports { rush: true, ..Default::default() });
            setup.navi_stats[0].first_barrier = None;
            setup.navi_stats[1].first_barrier = None;
            let (mut b, mut l) = start_battle_with(setup, &|_| {});
            h.load_hand(&mut b, 0, &[chip_name, "cannon"]);
            let p1 = b.player(1).unwrap();
            let p1_start_panel = b.objects.get(p1).panel;
            let mut cues = Vec::new();
            let mut saw_ctrl = false;
            let mut saw_rush = false;
            let mut saw_no_cut_in = false;
            let mut telop_ok = false;
            let mut max_para = 0u16;
            let mut p1_stayed_visible_on_panel = true;
            for t in 0..380 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                cues.extend_from_slice(b.sound_cues());
                if let Some(ctrl) = h.first_kind(&b, "support/controller") {
                    saw_ctrl = true;
                    saw_no_cut_in |= b.dimming[1].no_cut_in;
                    telop_ok |= b.objects.get(ctrl).telop_chip.and_then(|tc| tc.chip) == Some(h.chip("rush"));
                    let o1 = b.objects.get(p1);
                    if o1.panel != p1_start_panel || o1.flags & flags::VISIBLE == 0 {
                        p1_stayed_visible_on_panel = false;
                    }
                }
                if h.count_kind(&b, "rush") > 0 {
                    saw_rush = true;
                }
                max_para = max_para.max(h.status_timer(&b, 0, timer::PARALYZE));
            }
            assert!(!b.is_dimmed(), "Rush dimming must finish for {chip_name}");
            assert!(saw_ctrl && saw_rush, "Rush must spawn controller + actor for {chip_name}");
            assert!(saw_no_cut_in && telop_ok, "Rush dimming must be no_cut_in with Rush telop for {chip_name}");
            assert!(p1_stayed_visible_on_panel, "EXE3 Rush must NOT warp MegaMan out for {chip_name}");
            assert_eq!(b.hands[0].cursor, 1, "Rush must consume {chip_name} from P0 hand");
            assert_eq!(b.hands[0].next_chip(), Some(h.chip("cannon")));
            assert_eq!(h.status_timer(&b, 0, timer::FLASH), 0, "P0 must not gain invis from {chip_name}");
            assert_eq!(h.status_timer(&b, 0, timer::SUBMERGED), 0, "P0 must not gain mole from {chip_name}");
            assert!((180..=190).contains(&max_para), "Rush must inflict 190t paralysis for {chip_name} (got {max_para})");
            assert!(has_sfx(&cues, "fade") && has_sfx(&cues, "crsshld-bite"), "Rush must play fade (0x93) & crsshld-bite (0x111)");
            assert_eq!(b.stats[1].support, Some(Supports::default()), "Rush must be consumed after triggering");
        }
        // Rush also bites & clears an opponent who already has Shadow active when using Invis!
        {
            let mut setup = base_setup();
            setup.navi_stats[1].support = Some(Supports { rush: true, ..Default::default() });
            setup.navi_stats[0].first_barrier = None;
            let (mut b, mut l) = start_battle_with(setup, &|_| {});
            // P0 activates Shadow before P1 gets Rush armed? Wait: arm Rush AFTER Shadow is active so we test piercing Shadow.
            b.stats[1].support = None;
            h.load_hand(&mut b, 0, &["shadow", "invis"]);
            for t in 0..160 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b.is_dimmed());
            assert!(h.status_timer(&b, 0, timer::FLASH) == 0);
            let p0 = b.player(0).unwrap();
            let p0_coll = b.objects.get(p0).collision.unwrap();
            assert!(
                b.collision.get(p0_coll).f1 & saito_battle::collision::f1::SHADOW != 0,
                "P0 must currently have Shadow active"
            );
            b.stats[1].support = Some(Supports { rush: true, ..Default::default() });
            let mut max_para = 0u16;
            for t in 0..380 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                max_para = max_para.max(h.status_timer(&b, 0, timer::PARALYZE));
            }
            assert!(!b.is_dimmed());
            assert!(max_para >= 180, "Rush bite must pierce existing Shadow to paralyze (max_para={max_para})");
            assert!(
                b.collision.get(p0_coll).f1 & saito_battle::collision::f1::SHADOW == 0,
                "Rush paralysis must clear active Shadow"
            );
        }

        // 3. S-204: Beat Support intercepts Mega (`fullcust`) and Program Advance (`lifeswrd`), consumes hand, no warp.
        for chip_name in ["fullcust", "lifeswrd"] {
            let mut setup = base_setup();
            setup.navi_stats[1].support = Some(Supports { beat: true, ..Default::default() });
            let (mut b, mut l) = start_battle_with(setup, &|_| {});
            h.load_hand(&mut b, 0, &[chip_name, "cannon"]);
            let p1 = b.player(1).unwrap();
            let p1_start_panel = b.objects.get(p1).panel;
            let mut cues = Vec::new();
            let mut saw_ctrl = false;
            let mut saw_beat = false;
            let mut telop_ok = false;
            let mut no_cut_in = false;
            let mut stayed = true;
            for t in 0..340 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                cues.extend_from_slice(b.sound_cues());
                if let Some(ctrl) = h.first_kind(&b, "support/controller") {
                    saw_ctrl = true;
                    no_cut_in |= b.dimming[1].no_cut_in;
                    telop_ok |= b.objects.get(ctrl).telop_chip.and_then(|tc| tc.chip) == Some(h.chip("beat"));
                    let o1 = b.objects.get(p1);
                    if o1.panel != p1_start_panel || o1.flags & flags::VISIBLE == 0 {
                        stayed = false;
                    }
                }
                if h.count_kind(&b, "beat") > 0 {
                    saw_beat = true;
                }
            }
            assert!(!b.is_dimmed(), "Beat dimming must finish for {chip_name}");
            assert!(saw_ctrl && saw_beat && no_cut_in && telop_ok, "Beat dimming + actor + telop must run for {chip_name}");
            assert!(stayed, "EXE3 Beat must NOT warp MegaMan out");
            assert_eq!(b.hands[0].cursor, 1, "Beat must consume {chip_name} from P0 hand");
            assert_eq!(b.hands[0].next_chip(), Some(h.chip("cannon")));
            assert!(has_sfx(&cues, "claw") && has_sfx(&cues, "momogra-claw"), "Beat must play claw (0xBD) & momogra-claw (0x10B)");
            assert_eq!(b.stats[1].support, Some(Supports::default()), "Beat must be consumed");
        }

        // 4. S-205 (Tango part): activates at HP <= max_hp/4 with dimming + telop + sprites 0c-26/10-27,
        //    heals +300 HP, raises Barrier 100 when unshielded, and preserves an existing Aura!
        {
            let mut setup = base_setup();
            setup.navi_stats[0].support = Some(Supports { tango: true, ..Default::default() });
            setup.navi_stats[0].first_barrier = None;
            let (mut b, mut l) = start_battle_with(setup, &|_| {});
            let p0 = b.player(0).unwrap();
            let c0 = b.objects.get(p0).collision.unwrap();
            b.objects.get_mut(p0).hp = 220;
            let mut cues = Vec::new();
            let mut saw_ctrl = false;
            let mut saw_tango = false;
            let mut saw_heal = false;
            let mut telop_ok = false;
            let mut no_cut_in = false;
            for _ in 0..420 {
                Exe3Harness::step(&mut b, &mut l, 0, 0);
                cues.extend_from_slice(b.sound_cues());
                if let Some(ctrl) = h.first_kind(&b, "support/controller") {
                    saw_ctrl = true;
                    no_cut_in |= b.dimming[0].no_cut_in;
                    telop_ok |= b.objects.get(ctrl).telop_chip.and_then(|tc| tc.chip) == Some(h.chip("tango"));
                }
                for r in b.objects.in_order() {
                    if Exe3Harness::sprite_key(&b, r) == Some("tango") {
                        saw_tango = true;
                    }
                    if Exe3Harness::sprite_key(&b, r) == Some("tango-heal") {
                        saw_heal = true;
                    }
                }
            }
            assert!(!b.is_dimmed(), "Tango dimming must finish");
            assert!(saw_ctrl && no_cut_in && telop_ok, "Tango must run uncuttable dimming with Tango telop");
            assert!(saw_tango && saw_heal, "Tango (0c-26) and tango-heal (10-27) must spawn");
            assert_eq!(b.objects.get(p0).hp, 520, "Tango must heal +300 HP (220 -> 520)");
            assert_eq!(b.collision.get(c0).barrier, 2, "Tango must raise Barr100 (id 2)");
            assert_eq!(b.collision.get(c0).barrier_hp, 100);
            assert!(b.actors.get(b.objects.get(p0).actor.unwrap()).barrier_visual.is_some());
            assert!(has_sfx(&cues, "minibomb-throw") && has_sfx(&cues, "sfx-recover"));
            assert_eq!(b.stats[0].support, Some(Supports::default()), "Tango must be consumed");

            // Existing Aura must be preserved while still healing +300 HP.
            let mut setup2 = base_setup();
            setup2.navi_stats[0].support = Some(Supports { tango: true, ..Default::default() });
            setup2.navi_stats[0].first_barrier = Some(h.content.defs.record("barrier/aura").unwrap());
            let (mut b2, mut l2) = start_battle_with(setup2, &|_| {});
            let p0_2 = b2.player(0).unwrap();
            let c0_2 = b2.objects.get(p0_2).collision.unwrap();
            assert_eq!(b2.collision.get(c0_2).barrier, 6, "Aura id 6 must start active");
            b2.objects.get_mut(p0_2).hp = 200;
            for _ in 0..420 {
                Exe3Harness::step(&mut b2, &mut l2, 0, 0);
            }
            assert!(!b2.is_dimmed());
            assert_eq!(b2.objects.get(p0_2).hp, 500, "Tango still heals +300 HP with existing barrier");
            assert_eq!(b2.collision.get(c0_2).barrier, 6, "Tango must NOT overwrite existing Aura (id 6)");
        }

        // 5. S-206: MegaBuster animation (arm raised during HOLD), rapid chain without dropping to idle,
        //    no mid-recovery buffering, 10t HOLD chip lockout, blank recovery, obstacle scan mask, B-charge preservation.
        {
            // (a) Rapid-fire keeps `0x0C + style` without ever dropping to idle, then lowers arm after 10 idle HOLD ticks.
            let mut setup = base_setup();
            setup.navi_stats[0].rapid = 4; // Lv5 Rapid: 6 open panels -> 12t recovery
            let (mut b, mut l) = start_battle_with(setup, &|_| {});
            let p0 = b.player(0).unwrap();
            let idle_anim = b.objects.get(p0).anim;
            let shoot_anim = 0x0C + idle_anim;
            // Shot 1 at t=0..1, release at t=2; fire again right as HOLD starts (~t=19)!
            let mut anims_between = Vec::new();
            let mut buster_cues = 0usize;
            for t in 0..55 {
                let p0_key = match t {
                    0 | 1 | 19 | 20 => keys::B,
                    _ => 0,
                };
                Exe3Harness::step(&mut b, &mut l, p0_key, 0);
                buster_cues += b
                    .sound_cues()
                    .iter()
                    .filter(|&&c| c == SoundCue::Effect(sound_id("buster-shot")))
                    .count();
                if (4..=24).contains(&t) {
                    anims_between.push(b.objects.get(p0).anim);
                }
            }
            assert_eq!(buster_cues, 2, "chained rapid shots during HOLD must fire cleanly twice");
            assert!(
                anims_between.iter().all(|&a| a == shoot_anim),
                "rapid buster chain across SHOOT/RECOVER/HOLD must keep arm raised (anim {shoot_anim:#x}), got {anims_between:?}"
            );
            assert_eq!(b.objects.get(p0).anim, idle_anim, "after 10 idle HOLD ticks arm must return to idle anim {idle_anim:#x}");

            // (b) No mid-recovery B buffering and A chip blocked during RECOVER + 10t HOLD (5 open panels -> 24t recovery).
            let mut setup_buf = base_setup();
            setup_buf.navi_stats[0].rapid = 0; // Lv1 Rapid: 5+ open panels -> 24t recovery!
            let (mut b2, mut l2) = start_battle_with(setup_buf, &|_| {});
            h.warp(&mut b2, 0, 1, 2);
            h.warp(&mut b2, 1, 5, 1);
            h.load_hand(&mut b2, 0, &["cannon"]);
            let p0_2 = b2.player(0).unwrap();
            let shoot_anim_2 = 0x0C + b2.objects.get(p0_2).anim;
            let mut shot_cues = 0usize;
            for t in 0..42 {
                // Fire at t=2 (shot fires t=5 -> RECOVER 24t t=6..29 -> HOLD 10t t=30..39 -> IDLE t=40).
                // Press+release B mid-recovery at t=10..12 AND press A at t=34 (inside 10t HOLD window).
                let p0_key = match t {
                    1 | 10 => keys::B,
                    34 => keys::A,
                    _ => 0,
                };
                Exe3Harness::step(&mut b2, &mut l2, p0_key, 0);
                shot_cues += b2
                    .sound_cues()
                    .iter()
                    .filter(|&&c| c == SoundCue::Effect(sound_id("buster-shot")))
                    .count();
                if t == 36 {
                    assert_eq!(b2.hands[0].cursor, 0, "A pressed during 10t HOLD must be ignored");
                    assert_eq!(b2.objects.get(p0_2).anim, shoot_anim_2, "arm remains raised during 10t HOLD");
                }
            }
            assert_eq!(shot_cues, 1, "mid-recovery B tap must NOT buffer a second shot");
            assert_eq!(b2.hands[0].cursor, 0, "mid-HOLD chip press must remain unconsumed");
            // On t=42 (back in Idle), A fires Cannon cleanly:
            Exe3Harness::step(&mut b2, &mut l2, keys::A, 0);
            Exe3Harness::step(&mut b2, &mut l2, 0, 0);
            assert_eq!(b2.hands[0].cursor, 1, "after 10t HOLD ends, A uses Cannon immediately");

            // (c) Open-panel scan mask (`0x15800000` / `0x2A800000`): RockCube obstacle 1 panel ahead cuts recovery to 0 open (4t at Rapid 1).
            let mut setup_obs = base_setup();
            setup_obs.navi_stats[0].rapid = 0; // Rapid 1 row: {4, 8, 12, 16, 20, 24}
            setup_obs.navi_stats[0].first_barrier = None;
            setup_obs.navi_stats[1].first_barrier = None;
            let (mut bo, mut lo) = start_battle_with(setup_obs, &|_| {});
            h.warp(&mut bo, 0, 3, 2);
            h.warp(&mut bo, 1, 5, 2);
            h.load_hand(&mut bo, 1, &["rockcube"]);
            // RockCube lands 1 panel ahead of P1 at (4, 2), right in front of P0 at (3, 2) -> 0 open panels!
            for t in 0..190 {
                Exe3Harness::step(&mut bo, &mut lo, 0, if t == 2 { keys::A } else { 0 });
            }
            assert!(!bo.is_dimmed());
            assert!(h.first_kind(&bo, "rockcube/rock").is_some(), "RockCube must be on field at (4,2)");
            let p0_o = bo.player(0).unwrap();
            let idle_o = bo.objects.get(p0_o).anim;
            let mut idle_at = None;
            for t in 0..35 {
                Exe3Harness::step(&mut bo, &mut lo, if t == 1 { keys::B } else { 0 }, 0);
                if t > 5 && bo.objects.get(p0_o).anim == idle_o && idle_at.is_none() {
                    idle_at = Some(t);
                }
            }
            // Release at t=2 -> SHOOT t=2..4 -> RECOVER 4t (t=5..8) -> HOLD 10t (t=9..18) -> Idle t=19 (well under unblocked t=39!).
            let idle_tick = idle_at.expect("buster must return to idle well before unblocked 24t+10t");
            assert!(
                idle_tick <= 21,
                "enemy obstacle at (4,2) must cap recovery to 0-open-panel 4t (+3t shoot +10t hold -> idle <=21, got {idle_tick})"
            );

            // (d) Blank shot (`buster_blanks = 16`) plays `buster-blank` (`0xA5`), sets anim `0x14 + style`, and enforces open-panel recovery.
            let mut setup_blank = base_setup();
            setup_blank.navi_stats[0].rapid = 0; // 24t recovery on clear row
            setup_blank.navi_stats[0].bugs.buster_blanks = 16;
            let (mut bb, mut lb) = start_battle_with(setup_blank, &|_| {});
            h.warp(&mut bb, 0, 1, 2);
            h.warp(&mut bb, 1, 5, 1);
            let p0_b = bb.player(0).unwrap();
            let idle_b = bb.objects.get(p0_b).anim;
            let blank_anim = 0x14 + idle_b;
            let mut blank_cues = 0usize;
            let mut saw_blank_anim = false;
            let mut idle_blank_at = None;
            for t in 0..50 {
                Exe3Harness::step(&mut bb, &mut lb, if t == 1 { keys::B } else { 0 }, 0);
                blank_cues += bb
                    .sound_cues()
                    .iter()
                    .filter(|&&c| c == SoundCue::Effect(sound_id("buster-blank")))
                    .count();
                let a = bb.objects.get(p0_b).anim;
                if a == blank_anim {
                    saw_blank_anim = true;
                }
                if t > 6 && a == idle_b && idle_blank_at.is_none() {
                    idle_blank_at = Some(t);
                }
            }
            assert_eq!(blank_cues, 1, "blank shot must play buster-blank (0xA5)");
            assert!(saw_blank_anim, "blank shot must use anim {blank_anim:#x}");
            assert!(
                idle_blank_at.is_some_and(|t| t >= 35),
                "blank shot must wait full 24t recovery + 10t HOLD (idle at {idle_blank_at:?})"
            );

            // (e) Holding B during HOLD accumulates charge and preserves it across exit to Idle.
            let mut setup_chg = base_setup();
            setup_chg.navi_stats[0].rapid = 4; // 12t recovery
            let (mut bc, mut lc) = start_battle_with(setup_chg, &|_| {});
            let p0_c = bc.player(0).unwrap();
            let ai_c = bc.objects.get(p0_c).actor.unwrap();
            let mut hold_charge = 0u16;
            for t in 0..35 {
                // Tap B t=1 (release t=2 -> shot fires t=4, RECOVER t=5..16, HOLD t=17..26 -> Idle t=27).
                // Hold B again starting t=18 through IDLE boundary!
                let p0_key = if t == 1 || t >= 18 { keys::B } else { 0 };
                Exe3Harness::step(&mut bc, &mut lc, p0_key, 0);
                if t == 25 {
                    hold_charge = bc.actors.get(ai_c).charge_counter;
                    assert!(hold_charge > 0, "charge must start accumulating during HOLD");
                }
            }
            let after_hold_charge = bc.actors.get(ai_c).charge_counter;
            assert!(
                after_hold_charge > hold_charge,
                "B charge must NOT be wiped when HOLD expires into Idle (hold={hold_charge}, after={after_hold_charge})"
            );
        }
    }

    #[test]
    fn exe3_sand_panel_movement_hold_and_immunities() {
        use saito_battle::collision::{f1, timer};
        use saito_battle::input::keys;
        use saito_battle::rules::Fact;
        use saito_content_api::{Registry, Value};

        let h = Exe3Harness::new();
        let sand = h.panel("sand");
        let ice = h.panel("ice");
        let normal = h.panel("normal");

        let start_battle = |stage_key: Option<&str>, p0_ex_code: Option<&str>| {
            let setup_line = build_setup_line(h.compat);
            let Line::Setup(setup) = parse_line(&setup_line).unwrap() else { panic!("expected setup") };
            let mut round_setup = setup_of(&setup, &h.content, h.compat).unwrap();
            round_setup.navi_stats[0].first_barrier = None;
            round_setup.navi_stats[1].first_barrier = None;
            if let Some(key) = stage_key {
                round_setup.settings.stage = saito_match::ids::stage(&h.content, "exe3", key)
                    .unwrap_or_else(|| panic!("missing EXE3 stage {key}"));
            }
            if let Some(ex) = p0_ex_code {
                let entry = h
                    .content
                    .defs
                    .entry_in("navicust_ex_codes", ex)
                    .unwrap_or_else(|| panic!("missing EX code {ex}"));
                round_setup.players[0]
                    .set_fact(&h.content, "navicust_ex_code", &[Fact::Value(Value::Def(Registry::Entry, entry.0))])
                    .unwrap();
            }
            let mut b = Battle::new(round_setup, h.content.clone());
            let mut layers = saito_battle::custom::Lockstep::new(&b);
            for t in 0..400 {
                let mut raw = [PlayerTick::default(); 2];
                if b.round.mode == saito_battle::battle::mode::CUSTOM {
                    if t % 8 == 0 {
                        raw[0].held = keys::START;
                        raw[1].held = keys::START;
                    } else if t % 8 == 4 {
                        raw[0].held = keys::A;
                        raw[1].held = keys::A;
                    }
                }
                let input = layers.input(&b, &raw);
                b.tick(&input, TickEvents::default());
                layers.follow(&b);
                if b.round.mode == saito_battle::battle::mode::FIGHTING
                    && b.fight.state == saito_battle::battle::fight::FIGHTING
                {
                    break;
                }
            }
            assert_eq!(b.fight.state, saito_battle::battle::fight::FIGHTING);
            (b, layers)
        };

        let p0_f1 = |b: &Battle| -> u32 {
            let p0 = b.player(0).unwrap();
            b.collision.get(b.objects.get(p0).collision.unwrap()).f1
        };

        let sand_puffs = |b: &Battle| -> Vec<(u8, u8)> {
            b.objects
                .in_order()
                .into_iter()
                .filter(|&r| Exe3Harness::sprite_key(b, r) == Some("small-puff"))
                .map(|r| (b.objects.get(r).anim, b.objects.sprite(r).look.palette))
                .collect()
        };

        // 1. Stage `middle-59`: P0 spawns on Sand (1,2) untrapped & un-immobilized and can move off or onto Sand.
        {
            let (mut b, mut l) = start_battle(Some("middle-59"), None);
            let p0 = b.player(0).unwrap();
            assert_eq!((b.objects.get(p0).panel.x, b.objects.get(p0).panel.y), (1, 2));
            assert_eq!(b.field.panel(1, 2).unwrap().kind, sand);
            assert!(!b.trapped(p0), "EXE3 Sand must not set trapped()");
            assert_eq!(p0_f1(&b) & f1::IMMOBILIZED, 0);
            assert_eq!(h.status_timer(&b, 0, timer::IMMOBILIZE), 0);

            for t in 0..8 {
                Exe3Harness::step(&mut b, &mut l, if t == 0 { keys::DOWN } else { 0 }, 0);
            }
            assert_eq!(
                (b.objects.get(p0).panel.x, b.objects.get(p0).panel.y),
                (1, 3),
                "grounded Navi spawning on Sand (1,2) must be able to step DOWN to Normal (1,3)"
            );
            assert_eq!(b.field.panel(1, 3).unwrap().kind, normal);
            assert_eq!(p0_f1(&b) & f1::IMMOBILIZED, 0);

            // Stepping UP from Sand (1,2) to Sand (1,1) also moves freely, then lands with 14t hold.
            let (mut b2, mut l2) = start_battle(Some("middle-59"), None);
            let p0_2 = b2.player(0).unwrap();
            let mut saw_imm = false;
            for t in 0..10 {
                Exe3Harness::step(&mut b2, &mut l2, if t == 0 { keys::UP } else { 0 }, 0);
                if p0_f1(&b2) & f1::IMMOBILIZED != 0 {
                    saw_imm = true;
                }
            }
            assert_eq!((b2.objects.get(p0_2).panel.x, b2.objects.get(p0_2).panel.y), (1, 1));
            assert!(saw_imm, "stepping onto Sand (1,1) triggers 14t immobilize");
        }

        // 2. 14-tick Sand landing hold, golden small-puff (14-02 anim 1 pal 4), and automatic release.
        {
            let (mut b, mut l) = start_battle(None, None);
            h.warp(&mut b, 0, 1, 2);
            h.warp(&mut b, 1, 5, 2);
            b.set_panel_type(2, 2, sand);
            let p0 = b.player(0).unwrap();

            let mut landed_at = None;
            let mut puffs_on_land = Vec::new();
            for t in 0..12 {
                Exe3Harness::step(&mut b, &mut l, if t == 0 { keys::RIGHT } else { 0 }, 0);
                if p0_f1(&b) & f1::IMMOBILIZED != 0 {
                    landed_at = Some(t);
                    puffs_on_land = sand_puffs(&b);
                    break;
                }
            }
            assert!(landed_at.is_some(), "landing on Sand must immobilize P0");
            assert_eq!(b.objects.get(p0).panel.x, 2);
            // Landing tick sets timer=14 then tick_statuses counts down once -> 13 left after landing tick.
            assert_eq!(h.status_timer(&b, 0, timer::IMMOBILIZE), 13);
            if puffs_on_land.is_empty() {
                // Effect initializes on the tick following battle.effect spawn.
                Exe3Harness::step(&mut b, &mut l, keys::LEFT, 0);
                puffs_on_land = sand_puffs(&b);
            } else {
                Exe3Harness::step(&mut b, &mut l, keys::LEFT, 0);
            }
            assert!(
                puffs_on_land.contains(&(1, 4)),
                "Sand hold must spawn 14-02 small-puff anim 1 palette 4, got {puffs_on_land:?}"
            );

            // Remaining 12 ticks (13 ticks total after landing): movement stays blocked until tick 13 finishes.
            for _ in 0..11 {
                Exe3Harness::step(&mut b, &mut l, keys::LEFT, 0);
                assert_ne!(p0_f1(&b) & f1::IMMOBILIZED, 0, "P0 must remain immobilized during 14t Sand hold");
                assert_eq!(b.objects.get(p0).panel.x, 2, "P0 must not move while Sand-immobilized");
            }
            Exe3Harness::step(&mut b, &mut l, keys::LEFT, 0);
            assert_eq!(p0_f1(&b) & f1::IMMOBILIZED, 0, "IMMOBILIZED must clear after 14 ticks");
            assert_eq!(h.status_timer(&b, 0, timer::IMMOBILIZE), 0);

            for t in 0..8 {
                Exe3Harness::step(&mut b, &mut l, if t == 0 { keys::LEFT } else { 0 }, 0);
            }
            assert_eq!(b.objects.get(p0).panel.x, 1, "P0 must move freely once Sand hold expires");
        }

        // 3. Immunities: FlotShoe and ShdwShoe spare Sand hold; AirShoes does NOT.
        for (ex_code, expected_immune) in [("flotshoe", true), ("shdwshoe", true), ("airshoes", false)] {
            let (mut b, mut l) = start_battle(None, Some(ex_code));
            h.warp(&mut b, 0, 1, 2);
            h.warp(&mut b, 1, 5, 2);
            b.set_panel_type(2, 2, sand);
            let mut max_imm = 0u16;
            let mut saw_puff = false;
            for t in 0..12 {
                Exe3Harness::step(&mut b, &mut l, if t == 0 { keys::RIGHT } else { 0 }, 0);
                max_imm = max_imm.max(h.status_timer(&b, 0, timer::IMMOBILIZE));
                saw_puff |= !sand_puffs(&b).is_empty();
            }
            assert_eq!(b.objects.get(b.player(0).unwrap()).panel.x, 2, "{ex_code} must reach (2,2)");
            if expected_immune {
                assert_eq!(max_imm, 0, "{ex_code} must be immune to Sand immobilize");
                assert!(!saw_puff, "{ex_code} must not spawn Sand puff");
            } else {
                assert!(max_imm > 0, "{ex_code} must NOT protect against Sand immobilize");
                assert!(saw_puff, "{ex_code} must spawn Sand puff on landing");
            }
        }

        // 4. Ice-to-Sand slide stops & holds (while FlotShoe slides onto Sand without hold).
        {
            let (mut b, mut l) = start_battle(None, None);
            h.warp(&mut b, 0, 1, 2);
            h.warp(&mut b, 1, 5, 2);
            b.set_panel_type(2, 2, ice);
            b.set_panel_type(3, 2, sand);
            let p0 = b.player(0).unwrap();
            let mut max_imm = 0u16;
            let mut saw_puff = false;
            for t in 0..18 {
                Exe3Harness::step(&mut b, &mut l, if t == 0 { keys::RIGHT } else { 0 }, 0);
                max_imm = max_imm.max(h.status_timer(&b, 0, timer::IMMOBILIZE));
                saw_puff |= !sand_puffs(&b).is_empty();
            }
            assert_eq!(b.objects.get(p0).panel.x, 3, "Ice at (2,2) must slide P0 onto Sand at (3,2)");
            assert!(max_imm >= 13, "sliding onto Sand from Ice must trigger 14t hold (got {max_imm})");
            assert!(saw_puff, "sliding onto Sand from Ice must spawn Sand puff");

            // FlotShoe pushed onto Sand by AirShot1 slides onto (1,2) with 0 hold and 0 puff.
            let (mut bf, mut lf) = start_battle(None, Some("flotshoe"));
            h.warp(&mut bf, 0, 2, 2);
            h.warp(&mut bf, 1, 5, 2);
            bf.set_panel_type(1, 2, sand);
            h.load_hand(&mut bf, 1, &["airshot1"]);
            let mut max_imm_f = 0u16;
            let mut saw_puff_f = false;
            for t in 0..30 {
                Exe3Harness::step(&mut bf, &mut lf, 0, if t == 2 { keys::A } else { 0 });
                max_imm_f = max_imm_f.max(h.status_timer(&bf, 0, timer::IMMOBILIZE));
                saw_puff_f |= !sand_puffs(&bf).is_empty();
            }
            assert_eq!(bf.objects.get(bf.player(0).unwrap()).panel.x, 1, "AirShot1 push on FlotShoe must reach Sand at (1,2)");
            assert_eq!(max_imm_f, 0, "FlotShoe sliding onto Sand must not get immobilized");
            assert!(!saw_puff_f, "FlotShoe sliding onto Sand must not spawn Sand puff");
        }

        // 5. Existing longer IMMOBILIZED timer (>14t) is preserved when sliding onto Sand.
        {
            let (mut b, mut l) = start_battle(None, None);
            h.warp(&mut b, 0, 1, 2);
            h.warp(&mut b, 1, 5, 2);
            b.set_panel_type(2, 2, ice);
            b.set_panel_type(3, 2, sand);
            let p0 = b.player(0).unwrap();
            let c0 = b.objects.get(p0).collision.unwrap();
            let mut pre_immobilized = false;
            for t in 0..16 {
                Exe3Harness::step(&mut b, &mut l, if t == 0 { keys::RIGHT } else { 0 }, 0);
                // While sliding on Ice toward (3,2), apply a 60t Immobilize before arriving on Sand.
                if !pre_immobilized && b.objects.get(p0).panel.x == 2 && p0_f1(&b) & f1::SLIDING != 0 {
                    let c = b.collision.get_mut(c0);
                    c.f1 |= f1::IMMOBILIZED;
                    c.status_timers[timer::IMMOBILIZE] = 60;
                    pre_immobilized = true;
                }
            }
            assert!(pre_immobilized, "P0 must have started Ice slide toward Sand");
            assert_eq!(b.objects.get(p0).panel.x, 3, "slide must finish on Sand (3,2)");
            assert!(
                h.status_timer(&b, 0, timer::IMMOBILIZE) > 40,
                "Sand landing must preserve pre-existing longer IMMOBILIZED timer instead of overwriting with 14t (got {})",
                h.status_timer(&b, 0, timer::IMMOBILIZE)
            );
        }

        // 6. RockCube slides cleanly across Sand panels without stopping or spawning Sand puff.
        {
            let (mut b, mut l) = start_battle(None, None);
            h.warp(&mut b, 0, 1, 2);
            h.warp(&mut b, 1, 5, 2);
            b.set_panel_type(2, 2, sand);
            b.set_panel_type(3, 2, sand);
            b.set_panel_type(4, 2, sand);
            h.load_hand(&mut b, 0, &["rockcube", "airshot1"]);
            for t in 0..190 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b.is_dimmed());
            assert!(h.first_kind(&b, "rockcube/rock").is_some(), "RockCube must spawn at (2,2)");
            assert!(
                !sand_puffs(&b).contains(&(1, 4)),
                "spawning RockCube on Sand must not spawn Sand puff (1,4)"
            );

            let mut saw_sand_puff = false;
            for t in 0..45 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                saw_sand_puff |= sand_puffs(&b).contains(&(1, 4));
            }
            assert!(!saw_sand_puff, "sliding RockCube across Sand must not spawn Sand puff (1,4)");
            assert_eq!(
                b.objects.get(b.player(1).unwrap()).hp,
                800,
                "RockCube pushed across Sand (2,2)->(4,2) must slide full row into P1 at (5,2) for 200 dmg"
            );
        }
    }

    #[test]
    fn exe3_plantman_flashman_foldrbak_mole_barrier_rom_fixes() {
        use saito_battle::battle::mode;
        use saito_battle::collision::{f1, timer};
        use saito_battle::content::ChipFlags;
        use saito_battle::dimming::DimmingState;
        use saito_battle::input::keys;
        use saito_battle::object::flags;

        let h = Exe3Harness::new();

        // 1. PlantMan inflicts Vine Bind (`VINE_BOUND`, immediate `vine-visual` `14-17` while dimmed,
        //    green `0x03E0` blink — never yellow `0x03FF` — and 4f/tick button mashing).
        {
            let (mut b, mut l) = h.fight();
            h.warp(&mut b, 0, 2, 2);
            h.warp(&mut b, 1, 5, 2);
            h.load_hand(&mut b, 0, &["plantman"]);
            let p1 = b.player(1).unwrap();
            let c1 = b.objects.get(p1).collision.unwrap();
            let mut saw_vine_while_dimmed = false;
            let mut saw_vine_after_undim = false;
            let mut saw_green_shader = false;
            let mut saw_yellow_shader = false;
            let mut left_dim = false;
            for t in 0..460 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                let has_vine = h.count_kind(&b, "vine-visual") > 0;
                if b.is_dimmed() && has_vine && b.collision.get(c1).f1 & f1::VINE_BOUND != 0 {
                    saw_vine_while_dimmed = true;
                }
                if saw_vine_while_dimmed && !b.is_dimmed() {
                    left_dim = true;
                    saw_vine_after_undim |= has_vine;
                    let shader = b.objects.sprite(p1).look.color_shader;
                    if shader == 0x03E0 {
                        saw_green_shader = true;
                    }
                    if shader == 0x03FF {
                        saw_yellow_shader = true;
                    }
                    if saw_green_shader {
                        break;
                    }
                }
            }
            assert!(saw_vine_while_dimmed, "PlantMan hit 3 must spawn wood-vines overlay immediately while dimmed");
            assert!(
                left_dim && saw_vine_after_undim,
                "wood-vines overlay must persist after PlantMan undims (left_dim={left_dim}, saw_vine_after_undim={saw_vine_after_undim})"
            );
            assert!(saw_green_shader, "Vine Bind must blink green shader 0x03E0 (A6BE 0x080AD7AC)");
            assert!(!saw_yellow_shader, "Vine Bind must NOT blink yellow Paralyze shader 0x03FF");

            // Verify 4f/tick button mashing (1 normal + 3 extra on button press, A6BE 0x080B5420).
            let before = b.collision.get(c1).status_timers[timer::PARALYZE];
            assert!(before > 20, "P1 must still have Vine Bind timer remaining (got {before})");
            Exe3Harness::step(&mut b, &mut l, 0, keys::B);
            let after = b.collision.get(c1).status_timers[timer::PARALYZE];
            assert_eq!(
                before - after,
                4,
                "Vine Bind button mash must decrement timer by 4f/tick (before={before}, after={after})"
            );
        }

        // 2. FlashMan hits opponent Navi anywhere on field, and NEVER damages obstacles
        //    (`discord` = own_body, `rook` = own_object/poison_mask, `rockcube` = neutral_object).
        {
            let (mut b, mut l) = h.fight();
            h.warp(&mut b, 0, 2, 2);
            h.warp(&mut b, 1, 5, 2);
            // P1 places Discord (`own_body`, 40 HP) at (4,2), Rook (`poison_mask`, 500 HP) at (4,1),
            // and RockCube (`neutral_object`, 200 HP) at (4,3).
            h.load_hand(&mut b, 1, &["discord", "rook", "rockcube"]);
            h.load_hand(&mut b, 0, &["flashman"]);
            for t in 0..220 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
            }
            h.warp(&mut b, 1, 5, 1);
            for t in 0..220 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
            }
            h.warp(&mut b, 1, 5, 3);
            for t in 0..220 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
            }
            let discord = h.first_kind(&b, "instruments/instrument-obstacle").expect("Discord must be on field");
            let rook = h.first_kind(&b, "trap/rook-obstacle").expect("Rook must be on field");
            let cube = h.first_kind(&b, "rockcube/rock").expect("RockCube must be on field");
            let discord_hp = b.objects.get(discord).hp;
            let rook_hp = b.objects.get(rook).hp;
            let cube_hp = b.objects.get(cube).hp;
            assert!(discord_hp > 0 && rook_hp > 0 && cube_hp > 0);

            let p1_hp_before = b.objects.get(b.player(1).unwrap()).hp;
            for t in 0..320 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b.is_dimmed());
            assert!(
                b.objects.get(b.player(1).unwrap()).hp <= p1_hp_before - 50,
                "FlashMan must damage P1 (before={p1_hp_before}, after={})",
                b.objects.get(b.player(1).unwrap()).hp
            );
            assert_eq!(b.objects.get(discord).hp, discord_hp, "FlashMan must NOT damage Discord (own_body obstacle)");
            assert_eq!(b.objects.get(rook).hp, rook_hp, "FlashMan must NOT damage Rook (own_object obstacle)");
            assert_eq!(b.objects.get(cube).hp, cube_hp, "FlashMan must NOT damage RockCube (neutral_object obstacle)");
        }

        // 3. FoldrBak is a non-dimming chip (`!ChipFlags::DIMMING`, no dark screen fade, no dimming telop,
        //    no DimmingRecord/cut-in) that freezes battle time during its 70t white flash + 20t wait,
        //    restores all 30 chips, fills gauge, and opens Custom Screen.
        {
            let foldrbak = h.chip("foldrbak");
            assert!(
                !h.content.chip(foldrbak).flags.has(ChipFlags::DIMMING),
                "FoldrBak (A3XE ChipDataTable+0x0B = 0x02) must NOT have ChipFlags::DIMMING"
            );
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["foldrbak"]);
            let mut saw_freeze = false;
            let mut saw_fade = false;
            let mut saw_telop = false;
            let mut saw_dimming_record = false;
            for t in 0..140 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                saw_freeze |= b.is_dimmed();
                saw_fade |= b.fade.active();
                saw_telop |= b.banner.telop.is_some();
                saw_dimming_record |= b.dimming[0].state != DimmingState::Idle;
                if b.round.mode == mode::CUSTOM {
                    break;
                }
            }
            assert!(saw_freeze, "FoldrBak must freeze battle time during its 90t white-flash sequence");
            assert!(!saw_fade, "FoldrBak must NOT dim the screen dark");
            assert!(!saw_telop, "FoldrBak must NOT show a dimming chip telop banner");
            assert!(!saw_dimming_record, "FoldrBak must NOT enter DimmingRecord / cut-in flow");
            assert_eq!(
                b.round.mode,
                mode::CUSTOM,
                "FoldrBak must open Custom Screen immediately after its 90t sequence"
            );
            assert_eq!(
                b.custom.sides[0].folder.chips.iter().filter(|c| c.is_some()).count(),
                30,
                "FoldrBak must restore all 30 folder chips"
            );
        }

        // 4. Mole + Barrier/Aura: while submerged underground, MegaMan hides and underground-hole spawns,
        //    but Barrier/Aura visual stays visible above the hole on both consoles (A6BE 0x080B5328 / 0x080EE184).
        for barrier_chip in ["barrier", "lifeaura"] {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &[barrier_chip, "mole1"]);
            let p0 = b.player(0).unwrap();
            let c0 = b.objects.get(p0).collision.unwrap();
            // Activate barrier/aura (non-dimming instant action).
            for t in 0..10 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(h.first_kind(&b, "barrier-visual").is_some(), "{barrier_chip} must spawn barrier-visual");
            // Activate Mole1 and let dimming finish so MegaMan submerges.
            for t in 0..200 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b.is_dimmed());
            assert!(
                b.collision.get(c0).f1 & f1::SUBMERGED != 0,
                "P0 must be submerged under Mole1 with {barrier_chip}"
            );
            assert_eq!(
                b.objects.get(p0).flags & flags::VISIBLE,
                0,
                "P0 MegaMan body must be hidden while submerged under Mole1"
            );
            assert!(h.first_kind(&b, "underground-hole").is_some(), "underground-hole must be visible");
            let bv = h.first_kind(&b, "barrier-visual").expect("barrier-visual must still exist under Mole1");
            assert!(
                b.visible_to(bv, 0) && b.visible_to(bv, 1),
                "{barrier_chip} visual must stay visible on both consoles while submerged under Mole1"
            );
        }
    }

    #[test]
    fn exe3_poisphar_antidmg_and_mole_areagrab_rom_fixes() {
        use saito_battle::collision::{f1, timer};
        use saito_battle::input::keys;
        use saito_battle::object::flags;

        let h = Exe3Harness::new();

        // 1. PoisPhar (element = 5 drain) must NOT trigger AntiDmg (A6BE 0x0300705E..0x0300706E strips
        //    0xFE000000 for element == 5 before 0x080B4FFA), whereas a 1-dmg Buster hit MUST trigger AntiDmg.
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["poisphar"]);
            h.load_hand(&mut b, 1, &["antidmg"]);
            let p1 = b.player(1).unwrap();
            // Side 1 arms AntiDmg first, then Side 0 summons PoisPhar.
            for t in 0..160 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
            }
            assert!(b.linked[1].chip.is_some(), "P1 AntiDmg trap must be armed");
            let hp_before = b.objects.get(p1).hp;
            for t in 0..280 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(
                b.objects.get(p1).hp < hp_before,
                "PoisPhar must drain P1 HP ({} -> {})",
                hp_before,
                b.objects.get(p1).hp
            );
            assert!(
                b.linked[1].chip.is_some(),
                "PoisPhar drain must NOT trigger or consume P1 AntiDmg trap"
            );
            assert!(
                h.first_kind(&b, "anti/shuriken").is_none(),
                "PoisPhar drain must NOT spawn AntiDmg shuriken"
            );
            // Now a 1-dmg Buster shot from P0 MUST still trigger P1's armed AntiDmg!
            for t in 0..40 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::B } else { 0 }, 0);
            }
            assert!(
                b.linked[1].chip.is_none(),
                "1-dmg Buster hit must still trigger P1 AntiDmg in EXE3"
            );
        }

        // 2. Mole1 + AreaGrab (A6BE `0x080D6B60` CMT[0x18] thrown+dimmed `hit_mod = 1`;
        //    `0x080AEFAA` preserves `hit_mod = 1` across `IsTimeFreeze`; `0x080B4D1A` defers flinch until undim;
        //    `0x080B0AF0` clears Mole on flinch):
        //    - During dimming: deals 10 dmg, does NOT steal occupied panel, keeps P1 underground.
        //    - On undim WITHOUT SuperArmor: deferred `hit_mod = 1` flinches P1 and cancels Mole!
        //    - On undim WITH SuperArmor: skips flinch, so P1 stays underground in Mole!
        for super_armor in [false, true] {
            let (mut b, mut l) = h.fight();
            b.stats[1].super_armor = super_armor;
            let p1 = b.player(1).unwrap();
            let c1 = b.objects.get(p1).collision.unwrap();
            if super_armor {
                b.collision.get_mut(c1).f1 |= f1::SUPERARMOR;
            }
            h.load_hand(&mut b, 0, &["areagrab"]);
            h.load_hand(&mut b, 1, &["mole1"]);
            // Move P1 to front column x=4 (column AreaGrab targets) before diving with Mole1.
            for t in 0..16 {
                Exe3Harness::step(&mut b, &mut l, 0, if t < 6 { keys::RIGHT } else { 0 });
            }
            assert_eq!(b.objects.get(p1).panel.x, 4, "P1 must stand in front column x=4");
            let p1_y = b.objects.get(p1).panel.y;
            for t in 0..200 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
            }
            assert!(b.collision.get(c1).f1 & f1::SUBMERGED != 0, "P1 must be submerged under Mole1");
            let hp_before = b.objects.get(p1).hp;

            let mut stayed_underground_while_dimmed = true;
            let mut stayed_underground_after_undim = true;
            for t in 0..170 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                let under = b.collision.get(c1).f1 & f1::SUBMERGED != 0 && b.objects.get(p1).flags & flags::VISIBLE == 0;
                if b.is_dimmed() {
                    if !under {
                        stayed_underground_while_dimmed = false;
                    }
                } else if t > 40 && !under {
                    stayed_underground_after_undim = false;
                }
            }
            assert_eq!(
                b.objects.get(p1).hp,
                hp_before - 10,
                "AreaGrab (thrown) must deal 10 damage to Mole-submerged MegaMan (sa={super_armor})"
            );
            assert!(
                stayed_underground_while_dimmed,
                "P1 must stay underground while opponent's AreaGrab is dimming (sa={super_armor})"
            );
            assert_eq!(
                b.field.panel(4, p1_y).unwrap().alliance,
                1,
                "AreaGrab must NOT steal the panel occupied by Mole-submerged MegaMan (sa={super_armor})"
            );
            if super_armor {
                assert!(stayed_underground_after_undim, "With SuperArmor, AreaGrab must NOT cancel Mole");
                assert!(
                    b.collision.get(c1).status_timers[timer::SUBMERGED] > 0,
                    "With SuperArmor, AreaGrab must NOT cancel Mole timer"
                );
            } else {
                assert!(
                    !stayed_underground_after_undim,
                    "Without SuperArmor, AreaGrab's deferred hit_mod=1 flinch on undim must cancel Mole"
                );
                assert_eq!(
                    b.collision.get(c1).status_timers[timer::SUBMERGED],
                    0,
                    "Without SuperArmor, AreaGrab flinch must clear Mole timer"
                );
                assert_ne!(
                    b.objects.get(p1).flags & flags::VISIBLE,
                    0,
                    "Without SuperArmor, P1 must resurface visibly after AreaGrab flinch"
                );
                assert_eq!(h.count_kind(&b, "underground-hole"), 0, "underground-hole must vanish when Mole is canceled");
            }
        }
    }

    /// Regression tests for EXE3 board bugs S-214 (charge times & Elec ZapRing 90t paralyze),
    /// S-217 (HeatArm Flamethrower panel highlights), S-218 (StageWind back-column push),
    /// S-220 (Punk 5-move dispatch & opponent-side teleport), and S-221 (Stage Gear crush & Guard).
    #[test]
    fn exe3_board_bugs_s214_s217_s218_s220_s221_regressions() {
        use saito_battle::collision::timer;
        use saito_battle::input::keys;
        use saito_battle::object::flags;
        use saito_content_api::Value;

        let h = Exe3Harness::new();

        // 1. S-214: Exact ROM charge thresholds (`10 + ceil(0xFFFF / rate)`), `charge_start_tick = 11`,
        //    and Elec Style ZapRing 90-tick paralyze (`0x080D7190[0]` = `0x10`, not 120t).
        {
            let measure_full_ticks = |weapon_key: &str, charge_lv: u8| -> u16 {
                let (mut b, mut l) = h.fight();
                let w = h.content.defs.weapon_by_key(weapon_key);
                b.stats[0].charge = charge_lv;
                b.stats[0].weapons.charge_shot = w;
                let p0 = b.player(0).unwrap();
                let ai0 = b.objects.get(p0).actor.unwrap();
                b.actors.get_mut(ai0).charge_shot = w;
                // Step 2 idle ticks so `CONTROLLABLE` is active before holding B.
                Exe3Harness::step(&mut b, &mut l, 0, 0);
                Exe3Harness::step(&mut b, &mut l, 0, 0);
                let mut start_tick = 0u16;
                let mut full_tick = 0u16;
                for t in 1..=350u16 {
                    Exe3Harness::step(&mut b, &mut l, keys::B, 0);
                    let lvl = b.actors.get(ai0).charge_level;
                    if lvl >= 1 && start_tick == 0 {
                        start_tick = t;
                    }
                    if lvl == 2 {
                        full_tick = t;
                        break;
                    }
                }
                assert_eq!(start_tick, 11, "EXE3 charge glow must begin on tick 11 (10 startup hold ticks)");
                full_tick
            };
            assert_eq!(measure_full_ticks("megaman/charged-shot", 0), 211, "Normal Lv1 charge");
            assert_eq!(measure_full_ticks("megaman/charged-shot", 4), 91, "Normal Lv5 charge");
            assert_eq!(measure_full_ticks("megaman/charged-shot/aqua", 4), 91, "Aqua Lv5 charge");
            assert_eq!(measure_full_ticks("megaman/charged-shot/heat", 0), 271, "Heat Lv1 charge");
            assert_eq!(measure_full_ticks("megaman/charged-shot/heat", 4), 111, "Heat Lv5 charge");
            assert_eq!(measure_full_ticks("megaman/charged-shot/wood", 4), 111, "Wood Lv5 charge");
            assert_eq!(measure_full_ticks("megaman/charged-shot/elec", 0), 311, "Elec Lv1 charge");
            assert_eq!(measure_full_ticks("megaman/charged-shot/elec", 4), 141, "Elec Lv5 charge");

            // Elec Style ZapRing paralyze must be 90 ticks (0x10), never 120 ticks.
            let (mut b, mut l) = h.fight();
            let elec_w = h.content.defs.weapon_by_key("megaman/charged-shot/elec");
            b.stats[0].charge = 4; // Lv5 -> 141t charge
            b.stats[0].weapons.charge_shot = elec_w;
            let p0 = b.player(0).unwrap();
            let ai0 = b.objects.get(p0).actor.unwrap();
            b.actors.get_mut(ai0).charge_shot = elec_w;
            let p1 = b.player(1).unwrap();
            let c1 = b.objects.get(p1).collision.unwrap();
            for _ in 0..145 {
                Exe3Harness::step(&mut b, &mut l, keys::B, 0);
            }
            let mut peak_paralyze = 0u16;
            for _ in 0..60 {
                Exe3Harness::step(&mut b, &mut l, 0, 0);
                peak_paralyze = peak_paralyze.max(b.collision.get(c1).status_timers[timer::PARALYZE]);
            }
            assert!(
                (85..=90).contains(&peak_paralyze),
                "Elec Style ZapRing must inflict 90t paralyze (got {peak_paralyze})"
            );
        }

        // 2. S-217: HeatArm Flamethrower highlights each active flame tile progressively as segments chain forward.
        {
            let (mut b, mut l) = h.fight();
            let heat_w = h.content.defs.weapon_by_key("megaman/charged-shot/heat");
            b.stats[0].charge = 4; // Lv5 -> 111t
            b.stats[0].weapons.charge_shot = heat_w;
            let p0 = b.player(0).unwrap();
            let ai0 = b.objects.get(p0).actor.unwrap();
            b.actors.get_mut(ai0).charge_shot = heat_w;
            // Move P1 to row 1 so flame stream runs across all 3 tiles (3,2), (4,2), (5,2) without hitting early.
            for t in 0..16 {
                Exe3Harness::step(&mut b, &mut l, 0, if t < 4 { keys::UP } else { 0 });
            }
            for _ in 0..115 {
                Exe3Harness::step(&mut b, &mut l, keys::B, 0);
            }
            let mut first_lit = [None::<u32>; 3];
            for t in 0..60u32 {
                Exe3Harness::step(&mut b, &mut l, 0, 0);
                for (i, col) in [3u8, 4, 5].into_iter().enumerate() {
                    if b.field.panel(col, 2).unwrap().highlight != 0 && first_lit[i].is_none() {
                        first_lit[i] = Some(t);
                    }
                }
            }
            let (t0, t1, t2) = (
                first_lit[0].expect("HeatArm must highlight panel (3,2)"),
                first_lit[1].expect("HeatArm must highlight panel (4,2)"),
                first_lit[2].expect("HeatArm must highlight panel (5,2)"),
            );
            assert!(
                t0 < t1 && t1 < t2,
                "HeatArm highlights must progress tile-by-tile (got {t0}, {t1}, {t2})"
            );
        }

        // 3. S-218 Part B: StageWind blows Side 0 MegaMan forward even from back column x=1.
        {
            let (mut b, mut l) = h.fight_on_stage("heavy-1");
            let p0 = b.player(0).unwrap();
            // Step P0 left onto back column x=1 first.
            for t in 0..12 {
                Exe3Harness::step(&mut b, &mut l, if t < 4 { keys::LEFT } else { 0 }, 0);
            }
            assert_eq!(b.objects.get(p0).panel.x, 1, "P0 must stand on back column x=1");
            let mut blown_forward = false;
            for _ in 0..80 {
                Exe3Harness::step(&mut b, &mut l, 0, 0);
                if b.objects.get(p0).panel.x > 1 {
                    blown_forward = true;
                    break;
                }
            }
            assert!(blown_forward, "StageWind must blow Side 0 MegaMan forward off back column x=1");
        }

        // 4. S-220: Punk back-center + full B charge triggers Action 0x10 (standalone 2x Wide Slash)
        //    and with ↓→↓→ triggers Action 0x14 (Dual Rollers + 2x Wide Slash), warping onto opponent's side (4,2)!
        {
            // (a) Back-center (1,2) + full B charge, NO command -> standalone 2x Wide Slash (no rollers),
            //     warping onto enemy panel (4,2) in front of P1 at (5,2) and dealing 200x2 = 400 (or 200 if mercy)!
            let (mut b, mut l) = h.fight();
            let norm_w = h.content.defs.weapon_by_key("megaman/charged-shot");
            b.stats[0].charge = 4; // Normal Lv5 = 91t
            b.stats[0].weapons.charge_shot = norm_w;
            let p0 = b.player(0).unwrap();
            let ai0 = b.objects.get(p0).actor.unwrap();
            b.actors.get_mut(ai0).charge_shot = norm_w;
            h.load_hand(&mut b, 0, &["punk"]);
            // Move P0 to back-center (1,2).
            for t in 0..14 {
                Exe3Harness::step(&mut b, &mut l, if t < 4 { keys::LEFT } else { 0 }, 0);
            }
            assert_eq!((b.objects.get(b.player(0).unwrap()).panel.x, b.objects.get(b.player(0).unwrap()).panel.y), (1, 2));
            // Hold B until full charge (91t), then press A while charged.
            for _ in 0..95 {
                Exe3Harness::step(&mut b, &mut l, keys::B, 0);
            }
            let mut saw_rollers = false;
            let mut saw_punk_on_col4 = false;
            for t in 0..160 {
                Exe3Harness::step(&mut b, &mut l, if t == 0 { keys::B | keys::A } else { 0 }, 0);
                saw_rollers |= h.count_kind(&b, "navis/punk-roller") > 0;
                for r in b.objects.in_order() {
                    let o = b.objects.get(r);
                    if saito_match::ids::local(&h.content.defs.kind(o.kind).key) == "navis/punk-controller"
                        && (o.flags & flags::VISIBLE != 0)
                        && o.panel.x == 4
                    {
                        saw_punk_on_col4 = true;
                    }
                }
            }
            assert!(!saw_rollers, "Action 0x10 (no command) must NOT spawn punk-rollers");
            assert!(saw_punk_on_col4, "Punk must teleport onto opponent panel (4,2) in front of P1 at (5,2)");
            assert!(
                b.objects.get(b.player(1).unwrap()).hp <= 800,
                "Punk standalone 2x Wide Slash must hit P1 at (5,2) (hp={})",
                b.objects.get(b.player(1).unwrap()).hp
            );

            // (b) Back-center (1,2) + full B charge + ↓→↓→ -> Action 0x14 (Dual Rollers + Teleport Slash onto col 4).
            let (mut b2, mut l2) = h.fight();
            b2.stats[0].charge = 4;
            b2.stats[0].weapons.charge_shot = norm_w;
            let p0_2 = b2.player(0).unwrap();
            let ai0_2 = b2.objects.get(p0_2).actor.unwrap();
            b2.actors.get_mut(ai0_2).charge_shot = norm_w;
            h.load_hand(&mut b2, 0, &["punk"]);
            for t in 0..14 {
                Exe3Harness::step(&mut b2, &mut l2, if t < 4 { keys::LEFT } else { 0 }, 0);
            }
            for _ in 0..95 {
                Exe3Harness::step(&mut b2, &mut l2, keys::B, 0);
            }
            let mut saw_rollers2 = false;
            let mut saw_punk_on_col4_2 = false;
            let mut cmd_t = 0u32;
            for t in 0..240 {
                let punk_vis = b2.objects.in_order().into_iter().any(|r| {
                    let o = b2.objects.get(r);
                    saito_match::ids::local(&h.content.defs.kind(o.kind).key) == "navis/punk-controller"
                        && (o.flags & flags::VISIBLE != 0)
                });
                let p0_in = if t == 0 {
                    keys::B | keys::A
                } else if punk_vis && !saw_rollers2 {
                    cmd_t += 1;
                    match cmd_t {
                        2 => keys::DOWN,
                        4 => keys::RIGHT,
                        6 => keys::DOWN,
                        8 => keys::RIGHT,
                        _ => 0,
                    }
                } else {
                    0
                };
                Exe3Harness::step(&mut b2, &mut l2, p0_in, 0);
                saw_rollers2 |= h.count_kind(&b2, "navis/punk-roller") > 0;
                for r in b2.objects.in_order() {
                    let o = b2.objects.get(r);
                    if saito_match::ids::local(&h.content.defs.kind(o.kind).key) == "navis/punk-controller"
                        && (o.flags & flags::VISIBLE != 0)
                        && o.panel.x == 4
                    {
                        saw_punk_on_col4_2 = true;
                    }
                }
            }
            assert!(saw_rollers2, "Back-center + full charge + ↓→↓→ must spawn Dual Rollers");
            assert!(saw_punk_on_col4_2, "Action 0x14 must also teleport onto opponent panel (4,2)");

            // (c) Back-center (1,2) + ↓→↓→ WITHOUT full B charge -> must NOT spawn rollers (falls back to Sine-Wave).
            let (mut b3, mut l3) = h.fight();
            h.load_hand(&mut b3, 0, &["punk"]);
            for t in 0..14 {
                Exe3Harness::step(&mut b3, &mut l3, if t < 4 { keys::LEFT } else { 0 }, 0);
            }
            let mut saw_rollers3 = false;
            let mut cmd_t3 = 0u32;
            for t in 0..220 {
                let punk_vis = b3.objects.in_order().into_iter().any(|r| {
                    let o = b3.objects.get(r);
                    saito_match::ids::local(&h.content.defs.kind(o.kind).key) == "navis/punk-controller"
                        && (o.flags & flags::VISIBLE != 0)
                });
                let p0_in = if t == 2 {
                    keys::A
                } else if punk_vis {
                    cmd_t3 += 1;
                    match cmd_t3 {
                        2 => keys::DOWN,
                        4 => keys::RIGHT,
                        6 => keys::DOWN,
                        8 => keys::RIGHT,
                        _ => 0,
                    }
                } else {
                    0
                };
                Exe3Harness::step(&mut b3, &mut l3, p0_in, 0);
                saw_rollers3 |= h.count_kind(&b3, "navis/punk-roller") > 0;
            }
            assert!(!saw_rollers3, "Cmd2 without full B charge must NOT spawn rollers");
            assert_eq!(b3.objects.get(b3.player(1).unwrap()).hp, 640, "Uncharged Punk falls back to 360-dmg Sine-Wave Roll");
        }

        // 5. S-221: Stage Gear crushes Side 0 MegaMan for 20 dmg (keeps rolling), guards non-breaking hits
        //    (e.g. Sword/VarSwrd -> 0 dmg + guard SFX 0x112), and breaks on 80+ breaking dmg with NO explosion dmg.
        {
            // (a) Side 0 Gear rolls into P0 on row 1 (or move P0 onto Gear's row) and crushes P0 for 20 dmg.
            let (mut b, mut l) = h.fight_on_stage("heavy-29");
            let p0 = b.player(0).unwrap();
            let gear0 = b
                .objects
                .in_order()
                .into_iter()
                .find(|&r| {
                    let o = b.objects.get(r);
                    saito_match::ids::local(&h.content.defs.kind(o.kind).key) == "gear" && o.panel.x <= 3
                })
                .expect("heavy-29 must have a side-0 Gear");
            let gear_y = b.objects.get(gear0).panel.y;
            let move_key = if gear_y < b.objects.get(p0).panel.y {
                keys::UP
            } else if gear_y > b.objects.get(p0).panel.y {
                keys::DOWN
            } else {
                0
            };
            // Wait out TurnGuardian opening dim, then move P0 onto gear_y so Gear rolls across P0.
            let mut moved = false;
            let mut p0_crushed = false;
            for _ in 0..260 {
                let inp = if !moved && !b.is_dimmed() && b.objects.get(p0).panel.y != gear_y {
                    move_key
                } else {
                    if b.objects.get(p0).panel.y == gear_y {
                        moved = true;
                    }
                    0
                };
                Exe3Harness::step(&mut b, &mut l, inp, 0);
                if b.objects.get(p0).hp == 980 {
                    p0_crushed = true;
                    break;
                }
            }
            assert!(p0_crushed, "Side 0 Stage Gear must crush Side 0 MegaMan for 20 dmg (hp={})", b.objects.get(p0).hp);
            assert!(
                b.objects.get(gear0).flags & flags::ACTIVE != 0,
                "Gear must keep rolling after crushing MegaMan (not explode)"
            );

            // (b) Non-breaking Sword clangs off Gear's Guard (0 dmg + guard SFX), whereas Breaking Hammer destroys it
            //     with NO explosion damage to MegaMan!
            let (mut b2, mut l2) = h.fight_on_stage("heavy-29");
            let p0_2 = b2.player(0).unwrap();
            let gear0_2 = b2
                .objects
                .in_order()
                .into_iter()
                .find(|&r| {
                    let o = b2.objects.get(r);
                    saito_match::ids::local(&h.content.defs.kind(o.kind).key) == "gear" && o.panel.x <= 3
                })
                .expect("side-0 Gear");
            // Wait out TurnGuardian dim completely (at least 10t into fight and not dimmed).
            for _ in 0..160 {
                Exe3Harness::step(&mut b2, &mut l2, 0, 0);
                if b2.round.battle_time > 10 && !b2.is_dimmed() {
                    break;
                }
            }
            assert!(!b2.is_dimmed(), "TurnGuardian dim must have finished");
            // Place P0 at (1, gear_y) and Gear right in front at (2, gear_y) with 80 HP.
            let gy = b2.objects.get(gear0_2).panel.y;
            let p0_cx = (40 * 1i32 - 140) << 16;
            let p0_cy = (24 * gy as i32 - 20) << 16;
            {
                let o = b2.objects.get_mut(p0_2);
                o.panel = saito_battle::object::PanelPos { x: 1, y: gy };
                o.pos = saito_battle::object::Vec3 { x: p0_cx, y: p0_cy, z: 0 };
            }
            if let Some(c) = b2.objects.get(p0_2).collision {
                b2.collision.get_mut(c).panel = saito_battle::object::PanelPos { x: 1, y: gy };
            }
            let g_cx = (40 * 2i32 - 140) << 16;
            {
                let g = b2.objects.get_mut(gear0_2);
                g.panel = saito_battle::object::PanelPos { x: 2, y: gy };
                g.pos = saito_battle::object::Vec3 { x: g_cx, y: p0_cy, z: 0 };
                g.hp = 80;
            }
            if let Some(c) = b2.objects.get(gear0_2).collision {
                b2.collision.get_mut(c).panel = saito_battle::object::PanelPos { x: 2, y: gy };
            }
            // Step 1 idle tick so relocated collisions present on (1, gy) and (2, gy).
            Exe3Harness::step(&mut b2, &mut l2, 0, 0);
            h.load_hand(&mut b2, 0, &["sword", "hammer"]);
            let mut saw_guard_sfx = false;
            for t in 0..35 {
                Exe3Harness::step(&mut b2, &mut l2, if t == 1 { keys::A } else { 0 }, 0);
                for cue in b2.sound_cues() {
                    if let saito_battle::sound::SoundCue::Effect(sid) = cue
                        && let Some(name) = h.content.assets.sounds.get(sid.0 as usize)
                        && saito_match::ids::local(name) == "guard"
                    {
                        saw_guard_sfx = true;
                    }
                }
            }
            assert_eq!(b2.objects.get(gear0_2).hp, 80, "Non-breaking Sword must deal 0 damage to Guarded Gear");
            assert!(
                saw_guard_sfx,
                "Non-breaking Sword against Gear must play Guard clang SFX 0x112 (gear_panel={:?}, p0_panel={:?}, hand_cursor={})",
                b2.objects.get(gear0_2).panel,
                b2.objects.get(p0_2).panel,
                b2.hands[0].cursor
            );

            // Now strike with Breaking Hammer (100 dmg): Gear breaks at 0 HP with NO explosion damage to P0!
            let p0_hp_before = b2.objects.get(p0_2).hp;
            {
                let g = b2.objects.get_mut(gear0_2);
                g.panel = saito_battle::object::PanelPos { x: 2, y: gy };
                g.pos = saito_battle::object::Vec3 { x: g_cx, y: p0_cy, z: 0 };
            }
            if let Some(c) = b2.objects.get(gear0_2).collision {
                b2.collision.get_mut(c).panel = saito_battle::object::PanelPos { x: 2, y: gy };
            }
            Exe3Harness::step(&mut b2, &mut l2, 0, 0);
            for t in 0..45 {
                Exe3Harness::step(&mut b2, &mut l2, if t == 1 { keys::A } else { 0 }, 0);
            }
            assert_eq!(
                h.count_kind(&b2, "gear"),
                1,
                "100-dmg Breaking Hammer must destroy side-0 80-HP Gear (hp={})",
                b2.objects.get(gear0_2).hp
            );
            assert_eq!(b2.objects.get(p0_2).hp, p0_hp_before, "Destroyed Gear must NOT deal explosion damage");
            let _ = Value::Nil;
        }
    }

    #[test]
    fn invis_protects_barrier_from_non_piercing_attacks_and_nrthwind() {
        use saito_battle::input::keys;
        let h = Exe3Harness::new();
        let (mut b, mut l) = h.fight();

        // P1 raises Barr100 (100 HP) and activates Invis (360t).
        h.load_hand(&mut b, 1, &["barr100", "invis"]);
        for t in 0..30 {
            Exe3Harness::step(&mut b, &mut l, 0, if t == 2 || t == 12 { keys::A } else { 0 });
        }
        let c1 = b.objects.get(b.player(1).unwrap()).collision.unwrap();
        assert!(b.collision.get(c1).barrier > 0, "P1 must have Barr100 active");
        assert_eq!(b.collision.get(c1).barrier_hp, 100, "P1 Barr100 must start at 100 HP");
        assert_ne!(
            b.collision.get(c1).f1 & saito_battle::collision::f1::INVISIBLE,
            0,
            "P1 must be Invisible"
        );

        // 1. Non-piercing Cannon (40 dmg) passes through Invis without damaging Barrier.
        h.load_hand(&mut b, 0, &["cannon"]);
        for t in 0..45 {
            Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
        }
        assert!(b.collision.get(c1).barrier > 0, "Non-piercing Cannon must not remove Barrier while Invis");
        assert_eq!(b.collision.get(c1).barrier_hp, 100, "Non-piercing Cannon must not damage Barrier while Invis");

        // 2. Non-piercing NrthWind does not strip Barrier while Invis.
        h.load_hand(&mut b, 0, &["nrthwind"]);
        for t in 0..280 {
            Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
        }
        assert!(!b.is_dimmed(), "NrthWind must finish dimming");
        assert!(b.collision.get(c1).barrier > 0, "Non-piercing NrthWind must not strip Barrier while Invis");
        assert_eq!(b.collision.get(c1).barrier_hp, 100, "Barrier HP must remain 100 after NrthWind while Invis");

        // 3. Piercing FlashMan (50 dmg) still hits through Invis and wears down Barrier.
        assert_ne!(
            b.collision.get(c1).f1 & saito_battle::collision::f1::INVISIBLE,
            0,
            "P1 must still be Invisible before FlashMan"
        );
        h.load_hand(&mut b, 0, &["flashman"]);
        for t in 0..450 {
            Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
        }
        assert!(!b.is_dimmed(), "FlashMan must finish dimming");
        assert!(b.collision.get(c1).barrier > 0, "100-HP Barrier must survive 50-dmg FlashMan");
        assert_eq!(b.collision.get(c1).barrier_hp, 50, "Piercing FlashMan must deal 50 damage to Barrier while Invis");
        assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 1000, "Barrier must absorb FlashMan damage");
    }

    /// S-227: In EXE3 (`A6BE` `0x080D9104` / `0x080AF51C` rows 0x4A/0x4B vs `0x080AF9BE` mask `0x0300`),
    /// Wind/Fan `AirGust` uses actor-only wind push bits and NEVER pushes MetalCube, RockCube, or IceCube
    /// (the gust is blocked and destroyed by the cube), while still pushing MegaMan and while physical
    /// push chips (`AirShot` / `GutPunch`) still slide cubes across the row.
    #[test]
    fn exe3_wind_never_pushes_cubes_but_pushes_navis_s227() {
        use saito_battle::input::keys;

        let h = Exe3Harness::new();

        // 1. Stage `heavy-7` ("重量 4"): two MetalCubes at (2,2) and (5,2) plus periodic stage Wind on both sides.
        let setup_line = build_setup_line(h.compat);
        let Line::Setup(setup) = parse_line(&setup_line).unwrap() else { panic!("expected setup") };
        let mut round_setup = setup_of(&setup, &h.content, h.compat).unwrap();
        round_setup.settings.stage = saito_match::ids::stage(&h.content, "exe3", "heavy-7").unwrap();
        let mut b = Battle::new(round_setup, h.content.clone());
        let mut l = saito_battle::custom::Lockstep::new(&b);
        for t in 0..400 {
            let mut raw = [PlayerTick::default(); 2];
            if b.round.mode == saito_battle::battle::mode::CUSTOM {
                if t % 8 == 0 {
                    raw[0].held = keys::START;
                    raw[1].held = keys::START;
                } else if t % 8 == 4 {
                    raw[0].held = keys::A;
                    raw[1].held = keys::A;
                }
            }
            let input = l.input(&b, &raw);
            b.tick(&input, TickEvents::default());
            l.follow(&b);
            if b.round.mode == saito_battle::battle::mode::FIGHTING
                && b.fight.state == saito_battle::battle::fight::FIGHTING
            {
                break;
            }
        }
        assert_eq!(b.fight.state, saito_battle::battle::fight::FIGHTING);

        // Move both navis out of row 2 so gusts hit the MetalCubes directly for 200 ticks.
        h.warp(&mut b, 0, 1, 1);
        h.warp(&mut b, 1, 6, 3);
        let mut saw_gust = false;
        for _ in 0..200 {
            Exe3Harness::step(&mut b, &mut l, 0, 0);
            if h.count_kind(&b, "wind/air-gust") > 0 {
                saw_gust = true;
            }
        }
        assert!(saw_gust, "heavy-7 must spawn stage wind gusts");
        let mut cube_positions: Vec<(u8, u8, u16)> = b
            .objects
            .in_order()
            .into_iter()
            .filter(|&r| b.local_kind_key(r) == "rockcube/metal")
            .map(|r| {
                let o = b.objects.get(r);
                (o.panel.x, o.panel.y, o.hp)
            })
            .collect();
        cube_positions.sort();
        assert_eq!(
            cube_positions,
            vec![(2, 2, 500), (5, 2, 500)],
            "stage wind must NEVER push or damage MetalCubes on heavy-7"
        );

        // 2. RockCube hit by Wind chip stays stationary, while AirShot still slides it across the row,
        //    and Wind still pushes an unshielded Navi.
        let (mut b2, mut l2) = h.fight();
        h.warp(&mut b2, 0, 1, 2);
        h.warp(&mut b2, 1, 5, 2);
        h.load_hand(&mut b2, 1, &["rockcube"]);
        for t in 0..160 {
            Exe3Harness::step(&mut b2, &mut l2, 0, if t == 2 { keys::A } else { 0 });
        }
        let cube_ref = h.first_kind(&b2, "rockcube/rock").expect("RockCube must spawn at (4,2)");
        assert_eq!((b2.objects.get(cube_ref).panel.x, b2.objects.get(cube_ref).panel.y), (4, 2));

        // P0 places Wind at (2,2); gusts blow into RockCube at (4,2) -> RockCube MUST NOT move!
        h.load_hand(&mut b2, 0, &["wind"]);
        for t in 0..180 {
            Exe3Harness::step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
        }
        assert_eq!(
            (b2.objects.get(cube_ref).panel.x, b2.objects.get(cube_ref).panel.y),
            (4, 2),
            "Wind gusts must NOT push RockCube"
        );

        // P0 moves to row 1 and P1 moves to row 1 (no cube blocking) -> Wind still pushes P1 from x=5 to x=6!
        h.warp(&mut b2, 1, 5, 1);
        for _ in 0..120 {
            Exe3Harness::step(&mut b2, &mut l2, 0, 0);
        }
        assert_eq!(
            b2.objects.get(b2.player(1).unwrap()).panel.x,
            6,
            "Wind gusts must still push MegaMan from x=5 to x=6"
        );

        // P0 fires AirShot on row 2 -> physical push STILL slides RockCube off (4,2)!
        h.warp(&mut b2, 0, 1, 2);
        h.load_hand(&mut b2, 0, &["airshot1"]);
        for t in 0..60 {
            Exe3Harness::step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
        }
        let moved_or_broken = h.first_kind(&b2, "rockcube/rock").is_none_or(|r| b2.objects.get(r).panel.x > 4);
        assert!(moved_or_broken, "AirShot physical push must still slide RockCube forward");
    }

    #[test]
    fn exe3_poltrgst_and_prism_clear_panel_collision_masks_s229() {
        use saito_battle::input::keys;

        let h = Exe3Harness::new();

        // 1. S-229: Poltrgst throws RockCube at (3,2); its panel collision mask must be cleared
        //    so a subsequent AreaGrab steals the entire front column (3,1..=3) cleanly.
        let (mut b, mut l) = h.fight();
        h.warp(&mut b, 0, 2, 2);
        h.warp(&mut b, 1, 5, 1);
        h.load_hand(&mut b, 0, &["rockcube", "poltrgst"]);
        for t in 0..180 {
            Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
        }
        let cube_ref = h.first_kind(&b, "rockcube/rock").expect("RockCube must spawn at (3,2)");
        let cube_obj = b.objects.get(cube_ref);
        assert_eq!((cube_obj.panel.x, cube_obj.panel.y), (3, 2), "RockCube must spawn at (3,2)");
        assert_ne!(
            b.field.panel(3, 2).unwrap().flags & 0x0080_0000,
            0,
            "settled RockCube must register neutral obstacle flag on (3,2) (dimmed={} action={} flags={:#x} mask={:#x})",
            b.is_dimmed(),
            cube_obj.action,
            b.field.panel(3, 2).unwrap().flags,
            b.collision.masks[2 * 8 + 3],
        );

        // Move P0 away from column 3 so (3,1..=3) are completely empty once the cube is thrown.
        h.warp(&mut b, 0, 1, 1);
        for t in 0..240 {
            Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
        }
        assert!(!b.is_dimmed(), "Poltrgst dimming must finish");
        assert!(h.first_kind(&b, "rockcube/rock").is_none(), "Poltrgst must consume RockCube");
        assert_eq!(
            b.field.panel(3, 2).unwrap().flags & 0x0080_0000,
            0,
            "Poltrgst must remove obstacle collision flag from (3,2)"
        );
        assert_eq!(
            b.collision.masks[2 * 8 + 3],
            0,
            "no stale collision slot bits may remain on empty panel (3,2)"
        );

        h.load_hand(&mut b, 1, &["areagrab"]);
        for t in 0..180 {
            Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
        }
        for y in 1..=3 {
            assert_eq!(
                b.field.panel(3, y).unwrap().alliance,
                1,
                "AreaGrab must steal empty panel (3,{y}) after Poltrgst"
            );
        }

        // 2. Prism destroyed by panel turning into a hole must also clear its collision mask.
        let (mut b2, mut l2) = h.fight();
        h.warp(&mut b2, 0, 1, 2);
        h.warp(&mut b2, 1, 6, 1);
        h.load_hand(&mut b2, 0, &["prism"]);
        for t in 0..60 {
            Exe3Harness::step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
        }
        assert!(h.first_kind(&b2, "trap/prism").is_some(), "Prism must settle at (4,2)");
        assert_ne!(
            b2.field.panel(4, 2).unwrap().flags & 0x0080_0000,
            0,
            "settled Prism must register neutral obstacle flag on (4,2)"
        );

        let missing = saito_battle::field::PanelType(
            h.content.rules().panels.names.iter().position(|n| n == "missing").unwrap() as u8,
        );
        let p = b2.field.panel_mut(4, 2).unwrap();
        p.kind = missing;
        p.display_kind = missing;
        p.flags &= !0x10;
        for _ in 0..8 {
            Exe3Harness::step(&mut b2, &mut l2, 0, 0);
        }
        assert!(h.first_kind(&b2, "trap/prism").is_none(), "Prism must break over hole");
        assert_eq!(
            b2.field.panel(4, 2).unwrap().flags & 0x0080_0000,
            0,
            "broken Prism must clear its collision flag on (4,2)"
        );
        assert_eq!(b2.collision.masks[2 * 8 + 4], 0, "no stale collision bits may remain on (4,2)");
    }

    #[test]
    fn exe3_gelrain_rom_targeting_and_column_advance() {
        use saito_battle::input::keys;

        let h = Exe3Harness::new();

        // 1. Enemy standing on (5,2) with column 4 empty:
        //    Drops 1..3 steal (4,1..=3), then dynamic rescan advances to column 5,
        //    stealing (5,1) and (5,3) while hitting the enemy on (5,2) for 150 Aqua dmg.
        {
            let (mut b, mut l) = h.fight();
            h.warp(&mut b, 0, 2, 2);
            h.warp(&mut b, 1, 5, 2);
            h.load_hand(&mut b, 0, &["gelrain"]);
            for t in 0..400 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b.is_dimmed(), "GelRain must finish dimming");
            for y in 1..=3 {
                assert_eq!(b.field.panel(4, y).unwrap().alliance, 0, "GelRain must steal (4,{y})");
            }
            assert_eq!(b.field.panel(5, 1).unwrap().alliance, 0, "GelRain must advance and steal (5,1)");
            assert_eq!(b.field.panel(5, 2).unwrap().alliance, 1, "GelRain must not steal enemy-occupied (5,2)");
            assert_eq!(b.field.panel(5, 3).unwrap().alliance, 0, "GelRain must advance and steal (5,3)");
            assert_eq!(
                b.objects.get(b.player(1).unwrap()).hp,
                850,
                "GelRain must drop onto enemy-occupied (5,2) for 150 Aqua dmg (not skip occupied panels)"
            );
        }

        // 2. Enemy standing on (4,2):
        //    Drops 1..3 steal (4,1) and (4,3) and hit (4,2) once (150);
        //    column rescan finds (4,2) still enemy-owned and drops remaining 3 gels on (4,2) too (4x150 = 600 dmg).
        {
            let (mut b, mut l) = h.fight();
            h.warp(&mut b, 0, 2, 2);
            h.warp(&mut b, 1, 4, 2);
            h.load_hand(&mut b, 0, &["gelrain"]);
            for t in 0..400 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b.is_dimmed(), "GelRain must finish dimming");
            assert_eq!(b.field.panel(4, 1).unwrap().alliance, 0, "GelRain must steal (4,1)");
            assert_eq!(b.field.panel(4, 2).unwrap().alliance, 1, "GelRain must not steal enemy-occupied (4,2)");
            assert_eq!(b.field.panel(4, 3).unwrap().alliance, 0, "GelRain must steal (4,3)");
            for y in 1..=3 {
                assert_eq!(
                    b.field.panel(5, y).unwrap().alliance,
                    1,
                    "GelRain must keep targeting uncaptured (4,2) instead of advancing to col 5"
                );
            }
            assert_eq!(
                b.objects.get(b.player(1).unwrap()).hp,
                400,
                "GelRain must hit enemy on (4,2) 4 times (600 total Aqua dmg)"
            );
        }
    }

    /// S-251 (Vine Bind 30-dmg/60f periodic damage), S-252 (Paralyze/FlashMan clears Invis/Flash),
    /// and S-253 (HeatArm Flamethrower must not melt Ice panels).
    #[test]
    fn exe3_vine_bind_damage_flashman_invis_and_heatarm_ice_s251_s252_s253() {
        use saito_battle::collision::{f1, timer};
        use saito_battle::content::SoundRole;
        use saito_battle::input::keys;
        use saito_battle::object::flags as obj_flags;
        use saito_battle::sound::SoundCue;

        let h = Exe3Harness::new();

        // 1. S-251: PlantMan V1 (120f) -> 60 hit + 2x30 = 120 total; PlantMnV2 (180f) -> 90 hit + 3x30 = 180 total.
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["plantman"]);
            let p1 = b.player(1).unwrap();
            let mut saw_dim = false;
            let mut undimmed_ticks = 0u32;
            let mut hp_at_undim = None;
            let mut hp_at_t60 = None;
            for t in 0..480 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                saw_dim |= b.is_dimmed();
                if saw_dim && !b.is_dimmed() {
                    undimmed_ticks += 1;
                    if undimmed_ticks == 1 {
                        hp_at_undim = Some(b.objects.get(p1).hp);
                    } else if undimmed_ticks == 59 {
                        assert_eq!(b.objects.get(p1).hp, 940, "no Vine Bind tick before undimmed tick 60");
                    } else if undimmed_ticks == 60 {
                        hp_at_t60 = Some(b.objects.get(p1).hp);
                    }
                }
            }
            let c1 = b.objects.get(p1).collision.unwrap();
            assert!(undimmed_ticks >= 120, "expected >=120 undimmed ticks (got {undimmed_ticks})");
            assert_eq!(b.collision.get(c1).f1 & f1::VINE_BOUND, 0, "120f Vine Bind must have expired");
            assert_eq!(hp_at_undim, Some(940), "PlantMan V1 must deal 60 hit dmg during dimming (paused Vine Bind must not tick)");
            assert_eq!(hp_at_t60, Some(910), "Vine Bind must deal first +30 Null dmg at undimmed tick 60");
            assert_eq!(b.objects.get(p1).hp, 880, "PlantMan V1 (120f) must deal second +30 Null dmg at undimmed tick 120");

            let (mut b2, mut l2) = h.fight();
            h.load_hand(&mut b2, 0, &["plantmnv2"]);
            for t in 0..560 {
                Exe3Harness::step(&mut b2, &mut l2, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(h.status_timer(&b2, 1, timer::PARALYZE), 0, "PlantMnV2 180f Vine Bind must finish within 560 ticks");
            assert_eq!(
                b2.objects.get(b2.player(1).unwrap()).hp,
                820,
                "PlantMnV2 (3x30=90 hit + 3x30=90 over 180f) must deal 180 total"
            );
        }

        // 2. S-251: Vine Bind periodic +30 runs AFTER BarrierHandler & Holy Panel halving (never halved, never absorbed by Barrier).
        {
            let (mut b, mut l) = h.fight();
            h.set_panel_kind(&mut b, 5, 2, "holy", true);
            h.warp(&mut b, 1, 5, 2);
            h.load_hand(&mut b, 0, &["plantman"]);
            let p1 = b.player(1).unwrap();
            let c1 = b.objects.get(p1).collision.unwrap();
            let mut saw_dim = false;
            let mut barrier_given = false;
            for t in 0..480 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                saw_dim |= b.is_dimmed();
                if saw_dim && !b.is_dimmed() && !barrier_given {
                    assert_eq!(b.objects.get(p1).hp, 970, "Holy Panel must halve PlantMan hit dmg (3x10=30)");
                    let c = b.collision.get_mut(c1);
                    c.barrier = 2; // Barr100
                    c.barrier_hp = 100;
                    c.barrier_timer = 0xFFFF;
                    barrier_given = true;
                }
            }
            assert!(barrier_given);
            assert_eq!(
                b.objects.get(p1).hp,
                910,
                "Vine Bind periodic 2x30=60 must bypass Holy Panel halving and BarrierHandler (970 -> 910)"
            );
            assert_eq!(b.collision.get(c1).barrier_hp, 100, "Vine Bind damage must not consume Barrier HP");
        }

        // 3. S-251: Button mashing out before tick 60 prevents periodic damage; Rope1 also deals +30/60t; UnderShirt clamps at 1 HP.
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["plantman"]);
            let p1 = b.player(1).unwrap();
            let mut saw_dim = false;
            for t in 0..480 {
                let p1_keys = if saw_dim && !b.is_dimmed() && t % 2 == 0 { keys::B } else { 0 };
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, p1_keys);
                saw_dim |= b.is_dimmed();
            }
            assert_eq!(
                b.objects.get(p1).hp,
                940,
                "Mashing out of 120f Vine Bind in <60t must avoid periodic bind damage"
            );

            let (mut br, mut lr) = h.fight();
            h.warp(&mut br, 0, 3, 2);
            h.warp(&mut br, 1, 4, 2);
            h.load_hand(&mut br, 0, &["rope1"]);
            for t in 0..180 {
                Exe3Harness::step(&mut br, &mut lr, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(h.status_timer(&br, 1, timer::PARALYZE), 0, "Rope1 120f Vine Bind must finish within 180 ticks");
            assert_eq!(
                br.objects.get(br.player(1).unwrap()).hp,
                890,
                "Rope1 (50 Wood + 2x30 Vine Bind over 120f) must deal 110 total (890 HP)"
            );

            let (mut bu, mut lu) = h.fight();
            let pu = bu.player(1).unwrap();
            let cu = bu.objects.get(pu).collision.unwrap();
            bu.collision.get_mut(cu).f1 |= f1::UNDERSHIRT;
            bu.objects.get_mut(pu).hp = 100; // 60 hit -> 40 HP -> 10 HP at tick 60 -> 30 bind dmg at tick 120 clamped to 1 HP!
            h.load_hand(&mut bu, 0, &["plantman"]);
            for t in 0..480 {
                Exe3Harness::step(&mut bu, &mut lu, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert_eq!(bu.objects.get(pu).hp, 1, "UnderShirt must survive lethal Vine Bind tick at 1 HP");
        }

        // 4. S-252: FlashMan clears both Invis (tested on even/odd blink frames & Shadow Style 80t Invis)
        //    and mercy flash, restores visibility without Appear SFX, and applies Paralyze.
        for invis_wait in [18u32, 19u32] {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 1, &["invis"]);
            for t in 0..invis_wait {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
            }
            let p1 = b.player(1).unwrap();
            let c1 = b.objects.get(p1).collision.unwrap();
            let appear_cue = SoundCue::Effect(b.roles().sound(SoundRole::Appear));
            h.load_hand(&mut b, 0, &["flashman"]);
            let mut saw_appear = false;
            for t in 0..380 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                if b.collision.get(c1).f1 & f1::PARALYZED != 0 {
                    saw_appear |= b.sound_cues().contains(&appear_cue);
                }
            }
            assert!(!b.is_dimmed(), "wait={invis_wait}: FlashMan must finish dimming");
            assert_eq!(b.objects.get(p1).hp, 900);
            assert_eq!(h.status_timer(&b, 1, timer::FLASH), 0, "wait={invis_wait}: FlashMan must zero FLASH timer");
            assert_eq!(b.collision.get(c1).f1 & (f1::INVISIBLE | f1::FLASHING), 0);
            assert_ne!(b.objects.get(p1).flags & obj_flags::VISIBLE, 0, "wait={invis_wait}: must restore VISIBLE even from odd blink dim");
            assert!(b.visible_to(p1, 0), "wait={invis_wait}: must restore visibility to P0");
            assert_ne!(b.collision.get(c1).f1 & f1::PARALYZED, 0);
            assert!(!saw_appear, "Paralyze clearing Invis must NOT play Appear SFX (A6BE 0x080B5832 zeroes [ai+0x0D])");
        }
        {
            // Shadow Style 80t Invis charge shot + mercy flash cleared by FlashMan:
            let (mut b, mut l) = h.fight();
            let shadow_w = h.content.defs.weapon_by_key("megaman/charged-shot/shadow");
            b.stats[1].weapons.charge_shot = shadow_w;
            let p1 = b.player(1).unwrap();
            let ai1 = b.objects.get(p1).actor.unwrap();
            b.actors.get_mut(ai1).charge_shot = shadow_w;
            for _ in 0..105 {
                Exe3Harness::step(&mut b, &mut l, 0, keys::B);
            }
            for _ in 0..4 {
                Exe3Harness::step(&mut b, &mut l, 0, 0);
            }
            assert!(h.status_timer(&b, 1, timer::FLASH) > 0, "Shadow Style must activate 80t Invis");
            h.load_hand(&mut b, 0, &["flashman"]);
            for t in 0..380 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!b.is_dimmed(), "FlashMan must finish dimming");
            let c1 = b.objects.get(p1).collision.unwrap();
            assert_eq!(h.status_timer(&b, 1, timer::FLASH), 0, "FlashMan must clear Shadow Style Invis");
            assert_ne!(b.collision.get(c1).f1 & f1::PARALYZED, 0);
            assert!(b.visible_to(p1, 0));

            let (mut bm, mut lm) = h.fight();
            let pm = bm.player(1).unwrap();
            let cm = bm.objects.get(pm).collision.unwrap();
            bm.collision.get_mut(cm).status_timers[timer::FLASH] = 100;
            bm.collision.get_mut(cm).f1 |= f1::FLASHING;
            h.load_hand(&mut bm, 0, &["flashman"]);
            for t in 0..380 {
                Exe3Harness::step(&mut bm, &mut lm, if t == 2 { keys::A } else { 0 }, 0);
            }
            assert!(!bm.is_dimmed(), "FlashMan must finish dimming");
            assert_eq!(h.status_timer(&bm, 1, timer::FLASH), 0, "FlashMan must clear mercy flash");
            assert_ne!(bm.collision.get(cm).f1 & f1::PARALYZED, 0);
        }

        // 5. S-253: Heat Style charged Flamethrower (HeatArm) must NOT melt Ice panels.
        {
            let (mut b, mut l) = h.fight();
            let ice = h.panel("ice");
            h.set_panel_kind(&mut b, 3, 2, "ice", true);
            h.set_panel_kind(&mut b, 4, 2, "ice", true);
            h.set_panel_kind(&mut b, 5, 2, "ice", true);
            h.warp(&mut b, 1, 5, 2);
            let heat_w = h.content.defs.weapon_by_key("megaman/charged-shot/heat");
            b.stats[0].charge = 4; // Lv5 -> 111t
            b.stats[0].weapons.charge_shot = heat_w;
            let p0 = b.player(0).unwrap();
            let ai0 = b.objects.get(p0).actor.unwrap();
            b.actors.get_mut(ai0).charge_shot = heat_w;
            for _ in 0..115 {
                Exe3Harness::step(&mut b, &mut l, keys::B, 0);
            }
            for _ in 0..60 {
                Exe3Harness::step(&mut b, &mut l, 0, 0);
            }
            assert!(b.objects.get(b.player(1).unwrap()).hp < 1000, "HeatArm must hit P1 on Ice");
            for col in [3u8, 4, 5] {
                assert_eq!(
                    b.field.panel(col, 2).unwrap().kind,
                    ice,
                    "HeatArm Flamethrower must NOT melt Ice panel ({col},2)"
                );
            }
        }
    }

    /// Regression test for S-272 (EXE3 Mole1–3 ROM mechanics):
    /// 1. Moving while submerged plays `14-12` (`underground-hole`) `anim 1` (depart close) -> `anim 2` (arrive open) -> `anim 0` (idle).
    /// 2. Using a dimming chip while in Mole surfaces MegaMan out of the hole with 0 holes during dimming,
    ///    preserves `timer::SUBMERGED`, and re-submerges into a fresh hole when dimming ends (while opponent dimming keeps Mole hidden).
    #[test]
    fn exe3_s272_mole_move_fade_and_dimming_surface() {
        use saito_battle::collision::{f1, timer};
        use saito_battle::input::keys;
        use saito_battle::object::{ObjectRef, Pool, flags};

        let h = Exe3Harness::new();
        let hole_anim = |b: &Battle| -> Option<u8> {
            for slot in 0..32u8 {
                let r = ObjectRef { pool: Pool::Effect, slot };
                let o = b.objects.get(r);
                if o.flags & flags::ACTIVE != 0 && b.content.defs.kind(o.kind).key == "underground-hole" {
                    return Some(o.anim);
                }
            }
            None
        };

        // 1. Mole1 activation stays visible with 0 holes during Mole1's own dimming, then submerges;
        //    moving under Mole1 cycles underground-hole anim 0 -> 1 (depart) -> 2 (arrive) -> 0 (idle).
        {
            let (mut b, mut l) = h.fight();
            let p0 = b.player(0).unwrap();
            let c0 = b.objects.get(p0).collision.unwrap();
            h.load_hand(&mut b, 0, &["mole1"]);
            let mut saw_own_dim = false;
            for t in 0..200 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                if b.is_dimmed() {
                    saw_own_dim = true;
                    assert_eq!(h.count_kind(&b, "underground-hole"), 0, "Mole1 must not spawn hole while dimming");
                    assert_ne!(b.objects.get(p0).flags & flags::VISIBLE, 0, "MegaMan stays visible during Mole1 dimming");
                } else if saw_own_dim && h.status_timer(&b, 0, timer::SUBMERGED) > 0 {
                    break;
                }
            }
            assert!(saw_own_dim, "Mole1 must dim");
            Exe3Harness::step(&mut b, &mut l, 0, 0);
            assert_ne!(b.collision.get(c0).f1 & f1::SUBMERGED, 0, "P0 must submerge after Mole1 undims");
            assert_eq!(hole_anim(&b), Some(0), "Idle submerged hole must use anim 0");

            // Step right while submerged: observe depart (anim 1), arrive (anim 2), and return to idle (anim 0).
            let mut anims_seen = Vec::new();
            for t in 0..16 {
                Exe3Harness::step(&mut b, &mut l, if t == 1 { keys::RIGHT } else { 0 }, 0);
                if let Some(a) = hole_anim(&b)
                    && anims_seen.last() != Some(&a)
                {
                    anims_seen.push(a);
                }
            }
            assert_eq!(b.objects.get(p0).panel.x, 3, "P0 must move right while in Mole1");
            assert!(anims_seen.contains(&1), "underground-hole must play anim 1 (closing fade-out) on depart: {anims_seen:?}");
            assert!(anims_seen.contains(&2), "underground-hole must play anim 2 (opening fade-in) on arrive: {anims_seen:?}");
            assert_eq!(anims_seen.last(), Some(&0), "underground-hole must return to anim 0 (idle): {anims_seen:?}");
        }

        // 2. Using a non-hiding dimming chip (`areagrab`) while submerged surfaces MegaMan visibly
        //    with 0 holes during dimming, then re-submerges with a hole after dimming ends.
        {
            let (mut b, mut l) = h.fight();
            let p0 = b.player(0).unwrap();
            let c0 = b.objects.get(p0).collision.unwrap();
            h.load_hand(&mut b, 0, &["mole1", "areagrab"]);
            for t in 0..180 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                if !b.is_dimmed() && b.collision.get(c0).f1 & f1::SUBMERGED != 0 {
                    break;
                }
            }
            assert_eq!(h.count_kind(&b, "underground-hole"), 1);
            let timer_before = h.status_timer(&b, 0, timer::SUBMERGED);
            assert!(timer_before > 200);

            let mut saw_dim = false;
            let mut saw_surfaced_visible = false;
            for t in 0..200 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                if b.is_dimmed() {
                    saw_dim = true;
                    assert_eq!(h.count_kind(&b, "underground-hole"), 0, "No hole may remain during user's AreaGrab dimming (t={t})");
                    assert_eq!(b.collision.get(c0).f1 & f1::SUBMERGED, 0, "SUBMERGED must clear while user dims");
                    if b.objects.get(p0).flags & flags::VISIBLE != 0 {
                        saw_surfaced_visible = true;
                    }
                } else if saw_dim {
                    break;
                }
            }
            assert!(saw_dim && saw_surfaced_visible, "MegaMan must visibly surface during own dimming chip");
            // On the next tick after undim, MegaMan re-submerges and respawns the hole with preserved timer.
            Exe3Harness::step(&mut b, &mut l, 0, 0);
            assert!(h.status_timer(&b, 0, timer::SUBMERGED) >= timer_before - 10, "Mole timer must pause during dimming");
            assert_ne!(b.collision.get(c0).f1 & f1::SUBMERGED, 0, "MegaMan must re-submerge after dimming ends");
            assert_eq!(b.objects.get(p0).flags & flags::VISIBLE, 0, "MegaMan must hide again after dimming ends");
            assert_eq!(h.count_kind(&b, "underground-hole"), 1, "underground-hole must respawn after dimming ends");
        }

        // 3. Using a Navi dimming chip (`protoman`) while submerged hides the hole, hides MegaMan during
        //    ProtoMan's summon, and re-submerges into a hole after undim.
        {
            let (mut b, mut l) = h.fight();
            let p0 = b.player(0).unwrap();
            let c0 = b.objects.get(p0).collision.unwrap();
            h.load_hand(&mut b, 0, &["mole1", "protoman"]);
            for t in 0..180 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                if !b.is_dimmed() && b.collision.get(c0).f1 & f1::SUBMERGED != 0 {
                    break;
                }
            }
            assert_eq!(h.count_kind(&b, "underground-hole"), 1);

            let mut saw_dim = false;
            let mut saw_hidden_by_navi = false;
            for t in 0..460 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                if b.is_dimmed() {
                    saw_dim = true;
                    assert_eq!(h.count_kind(&b, "underground-hole"), 0, "No hole may remain during user's ProtoMan dimming");
                    if b.objects.get(p0).flags & flags::VISIBLE == 0 {
                        saw_hidden_by_navi = true;
                    }
                } else if saw_dim {
                    break;
                }
            }
            assert!(saw_dim && saw_hidden_by_navi, "Navi hide_user must still hide MegaMan while ProtoMan acts");
            Exe3Harness::step(&mut b, &mut l, 0, 0);
            assert_ne!(b.collision.get(c0).f1 & f1::SUBMERGED, 0, "MegaMan must re-submerge after ProtoMan ends");
            assert_eq!(h.count_kind(&b, "underground-hole"), 1, "underground-hole must respawn after ProtoMan ends");
        }

        // 4. Opponent using a dimming chip (`areagrab` on column 4, not hitting P1 at x=5) leaves Mole player underground in the hole.
        {
            let (mut b, mut l) = h.fight();
            let p1 = b.player(1).unwrap();
            let c1 = b.objects.get(p1).collision.unwrap();
            h.load_hand(&mut b, 1, &["mole1"]);
            h.load_hand(&mut b, 0, &["areagrab"]);
            for t in 0..180 {
                Exe3Harness::step(&mut b, &mut l, 0, if t == 2 { keys::A } else { 0 });
                if !b.is_dimmed() && b.collision.get(c1).f1 & f1::SUBMERGED != 0 {
                    break;
                }
            }
            assert_eq!(h.count_kind(&b, "underground-hole"), 1);
            let mut saw_dim = false;
            for t in 0..200 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                if b.is_dimmed() {
                    saw_dim = true;
                    assert_ne!(b.collision.get(c1).f1 & f1::SUBMERGED, 0, "Opponent dimming must keep Mole player submerged");
                    assert_eq!(b.objects.get(p1).flags & flags::VISIBLE, 0, "Opponent dimming must keep Mole player hidden");
                    assert_eq!(h.count_kind(&b, "underground-hole"), 1, "Opponent dimming must keep Mole player's hole");
                } else if saw_dim {
                    break;
                }
            }
            assert!(saw_dim, "Opponent areagrab must dim");
        }
    }

    #[test]
    fn exe3_s290_poison_judge_and_mine_no_stack() {
        use saito_battle::input::keys;
        let h = Exe3Harness::new();

        // 1. S-290 (EXE3): `Anubis` poison gas damage increments `total_damage_taken`.
        {
            let (mut b, mut l) = h.fight();
            let p1 = b.player(1).unwrap();
            let hp0 = b.objects.get(p1).hp;
            h.load_hand(&mut b, 0, &["anubis"]);
            for t in 0..220 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            let drained = hp0 - b.objects.get(p1).hp;
            assert!(drained > 0, "EXE3 Anubis poison gas must drain P1 HP");
            assert_eq!(
                b.actors.get(b.objects.get(p1).actor.unwrap()).total_damage_taken,
                drained,
                "S-290: EXE3 Anubis poison gas damage must be counted in total_damage_taken"
            );
        }

        // 2. S-290 (EXE3): `Geddon3` poison panel drain increments `total_damage_taken`.
        {
            let (mut b, mut l) = h.fight();
            let p1 = b.player(1).unwrap();
            let hp0 = b.objects.get(p1).hp;
            h.load_hand(&mut b, 0, &["geddon3"]);
            for t in 0..360 {
                Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
            }
            let drained = hp0 - b.objects.get(p1).hp;
            assert!(drained > 0, "EXE3 Geddon3 poison panels must drain P1 HP");
            assert_eq!(
                b.actors.get(b.objects.get(p1).actor.unwrap()).total_damage_taken,
                drained,
                "S-290: EXE3 poison panel drain must be counted in total_damage_taken"
            );
        }

        // 3. EXE3 Mine panel-stacking regression: two consecutive `Mine` chips arm on distinct panels.
        {
            let (mut b, mut l) = h.fight();
            h.load_hand(&mut b, 0, &["mine", "mine"]);
            for _ in 0..2 {
                let mut saw_dim = false;
                for t in 0..320 {
                    Exe3Harness::step(&mut b, &mut l, if t == 2 { keys::A } else { 0 }, 0);
                    if b.is_dimmed() {
                        saw_dim = true;
                    } else if saw_dim {
                        break;
                    }
                }
                assert!(saw_dim && !b.is_dimmed(), "EXE3 Mine must finish dimming cleanly");
            }
            let mine_panels: Vec<(u8, u8)> = b
                .objects
                .in_order()
                .into_iter()
                .filter(|&r| b.objects.get(r).flags != 0 && b.local_kind_key(r) == "trap/mine")
                .map(|r| {
                    let o = b.objects.get(r);
                    (o.panel.x, o.panel.y)
                })
                .collect();
            assert_eq!(mine_panels.len(), 2, "Both EXE3 Mines must be active");
            assert_ne!(mine_panels[0], mine_panels[1], "Two armed EXE3 Mines must never stack on the same panel: {mine_panels:?}");
        }
    }
}
