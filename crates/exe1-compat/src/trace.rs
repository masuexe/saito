//! EXE1 mGBA differential trace recordings: JSONL lines (`setup`, `exchange`,
//! per-frame snapshots) read from EXE1's EWRAM (`AREE` / `AREJ`), decoding into
//! engine terms ([`codec`](crate::codec)), [`RoundSetup`] construction, and
//! frame-by-frame replay comparison.

use crate::codec::{self, BATTLE_NAVI_STATS, BattleNaviStats};
use crate::{Armor, Compat, pool_of_type, pool_slots, setup::armor_fact};
use saito_battle::console::ConsoleSetup;
use saito_battle::content::ChipCode;
use saito_battle::custom::{BattleFolder, FolderChip, PlayerSetup};
use saito_battle::rules::Fact;
use saito_battle::{Battle, Content, NaviStats as EngineNaviStats, PlayerTick, RoundSetup, TickEvents};
use saito_content_api::{Pool, Registry, StageHandle, Value};
use serde::Deserialize;
use std::io::BufRead;
use std::sync::Arc;

/// Active battle folder in EXE1's EWRAM (`0x020001C0`: `30 × 2` bytes `{ id: u8, code: u8 }`).
pub const FOLDER: usize = 60;
/// EXE1 `gBattleState` (`0x02003710`) size observed by trace snapshots (`0x90` bytes).
pub const BATTLE_STATE: usize = 0x90;
/// Emulated SIO cable link delay in frames.
const LINK_DELAY: u8 = 4;

/// Global EXE1 RNG step (`AREE 0x080018BC`, state at EWRAM `0x02006CC0`).
#[inline]
pub fn next_rng(s: u32) -> u32 {
    s.rotate_left(1).wrapping_add(1) ^ 0x873C_A9E5
}

/// Static inputs of an EXE1 round from a trace's `setup` line.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    pub frame: u32,
    /// Must be `"exe1"`.
    pub game: String,
    /// Both sides' `0x70`-byte `BattleNaviStats` blocks (`0x020075F0` / `0x02007660`), hex.
    pub navi_stats: [String; 2],
    /// Both sides' `60`-byte folders (`30 × 2` bytes), hex.
    pub folders: [String; 2],
    /// Both sides' equipped Armor bytes (`0` Normal, `2` Heat, `3` Aqua, `4` Wood).
    pub armors: [u8; 2],
    /// Global RNG seed (`0x02006CC0`).
    pub rng: u32,
    /// BattleState snapshot (`>= 0x48` / `0x90` bytes), hex.
    pub battle_state: String,
    /// Both sides' regions (`"us"` or `"jp"`).
    pub game_regions: [String; 2],
    /// Stage background id (`0..=16`).
    pub background: u8,
    /// Arena index (`0..=11` from `gBattleState +0x0D`).
    pub arena: u8,
    /// Both consoles' joypad repeat phases on the setup frame.
    #[serde(default)]
    pub joypad_phases: [u8; 2],
}

/// A battle object captured from EXE1's pools (8 actors / 32 attacks / 32 effects).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Object {
    #[serde(rename = "type")]
    pub kind: u8,
    pub index: u8,
    pub flags: u8,
    pub state: [u8; 4],
    pub panel: [u8; 2],
    pub alliance: u8,
    pub element: u8,
    pub hp: u16,
    pub max_hp: u16,
    pub pos: [i32; 3],
    pub timer: u16,
    pub anim: u8,
    pub status: u16,
}

/// One battle frame captured from EXE1's EWRAM.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub frame: u32,
    /// `[gBattleState+0x00, +0x01, +0x02, +0x03]` (raw bytes divided by 4 or raw state bytes).
    pub state: [u8; 4],
    pub rng: u32,
    pub turn: u8,
    pub hand_size: u8,
    pub gauge: u16,
    pub gauge_rate: u16,
    pub paused: u8,
    /// Both sides' `0x70`-byte `BattleNaviStats` blocks this frame, hex.
    pub navi_stats: [String; 2],
    /// Per-side joypad inputs `[held, pressed, repeated]`.
    pub input: [[u16; 3]; 2],
    /// Live objects across EXE1's Pools `1..=3`.
    #[serde(default)]
    pub objects: Vec<Object>,
    /// The 18 field panels (6×3 row-major) as `[panel_type, alliance]`.
    #[serde(default)]
    pub panels: Vec<[u8; 2]>,
}

/// An exchange line: both sides' `0x70`-byte `BattleNaviStats` after a link sync.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exchange {
    pub frame: u32,
    pub navi_stats: [String; 2],
}

/// A parsed line of an EXE1 JSONL trace.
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

/// Parse one JSONL line of an EXE1 trace.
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

/// Read all lines of an EXE1 JSONL trace file from disk.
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

/// Parse all non-empty lines of an EXE1 JSONL trace from an in-memory string.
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

fn navi_stats_hex(s: &str) -> Result<BattleNaviStats, String> {
    let b: [u8; BATTLE_NAVI_STATS] = unhex(s)?
        .try_into()
        .map_err(|b: Vec<u8>| format!("a BattleNaviStats block of {:#x} bytes, not {BATTLE_NAVI_STATS:#x}", b.len()))?;
    Ok(codec::battle_navi_stats(&b))
}

fn folder_entries(b: &[u8]) -> Result<[Option<(u8, u8)>; 30], String> {
    if b.len() != FOLDER {
        return Err(format!("an EXE1 folder of {:#x} bytes, not {FOLDER:#x}", b.len()));
    }
    Ok(std::array::from_fn(|i| {
        let id = b[2 * i];
        let code = b[2 * i + 1];
        (id != 0 && code < 26).then_some((id, code))
    }))
}

/// A decoded EXE1 trace [`Setup`].
#[derive(Clone, Debug)]
pub struct DecodedSetup {
    pub navi_stats: [BattleNaviStats; 2],
    pub armors: [Armor; 2],
    pub japanese: [bool; 2],
    pub battle_state: Vec<u8>,
    pub folders: [[Option<(u8, u8)>; 30]; 2],
}

impl DecodedSetup {
    /// Recording console's local side (`gBattleState +0x1B & 1`).
    pub fn local(&self) -> usize {
        self.battle_state.get(0x1B).copied().unwrap_or(0) as usize & 1
    }
}

/// Validate and decode an EXE1 trace [`Setup`].
pub fn decode_setup(s: &Setup) -> Result<DecodedSetup, String> {
    if s.game != crate::ROOT {
        return Err(format!("expected an {} recording, got {:?}", crate::ROOT, s.game));
    }
    let armor = |side: usize, b: u8| Armor::from_u8(b).ok_or_else(|| format!("side {side}: invalid EXE1 armor {b}"));
    let region = |r: &str| match r {
        "us" => Ok(false),
        "jp" => Ok(true),
        r => Err(format!("unknown region {r:?}")),
    };
    let battle_state = unhex(&s.battle_state)?;
    if battle_state.len() < 0x40 {
        return Err(format!("a BattleState of {:#x} bytes (< 0x40)", battle_state.len()));
    }
    Ok(DecodedSetup {
        navi_stats: [navi_stats_hex(&s.navi_stats[0])?, navi_stats_hex(&s.navi_stats[1])?],
        armors: [armor(0, s.armors[0])?, armor(1, s.armors[1])?],
        japanese: [region(&s.game_regions[0])?, region(&s.game_regions[1])?],
        battle_state,
        folders: [folder_entries(&unhex(&s.folders[0])?)?, folder_entries(&unhex(&s.folders[1])?)?],
    })
}

/// One round of an EXE1 trace recording.
#[derive(Clone, Debug)]
pub struct Round {
    pub setup: Setup,
    pub exchanges: Vec<Exchange>,
    pub frames: Vec<Frame>,
}

/// Group parsed trace lines into rounds.
pub fn rounds_from_lines(lines: Vec<Line>) -> Vec<Round> {
    let mut out: Vec<Round> = Vec::new();
    let mut pending = Vec::new();
    for line in lines {
        match line {
            Line::Setup(s) => out.push(Round { setup: *s, exchanges: std::mem::take(&mut pending), frames: Vec::new() }),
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

/// Read an EXE1 JSONL trace file and group its lines into rounds.
pub fn rounds(path: impl AsRef<std::path::Path>) -> Result<Vec<Round>, String> {
    Ok(rounds_from_lines(read(path)?))
}

impl Round {
    pub fn link_delay(&self) -> u8 {
        LINK_DELAY
    }

    pub fn local_side(&self) -> usize {
        decode_setup(&self.setup).map(|d| d.local()).unwrap_or(0)
    }

    pub fn tick_inputs(&self, i: usize, frames: &[&Frame]) -> ([PlayerTick; 2], TickEvents) {
        let f = frames[i];
        let input = std::array::from_fn(|p| PlayerTick::buttons(f.input[p][0] & 0x3FF));
        let mut events = TickEvents::default();
        if i > 0 && f.state[0] == 8 && f.state[1] == 4 && frames[i - 1].state[1] == 0 {
            events.link_closed = true;
        }
        (input, events)
    }

    pub fn round_setup(&self, content: &Content, compat: &Compat) -> Result<RoundSetup, String> {
        setup_of(&self.setup, content, compat)
    }

    pub fn start(&self, content: Arc<Content>, compat: &Compat) -> Result<Battle, String> {
        let setup = setup_of(&self.setup, &content, compat)?;
        Ok(Battle::new(setup, content))
    }

    fn custom_open_frame(&self, frame: u32) -> Option<usize> {
        let custom = |f: &Frame| f.state[0] == 4 && f.paused != 0;
        let idx = self.frames.iter().position(|f| f.frame == frame)?;
        if !custom(&self.frames[idx]) {
            return None;
        }
        let mut open = idx;
        while open > 0 && custom(&self.frames[open - 1]) {
            open -= 1;
        }
        Some(open)
    }

    pub fn ok_of(&self, frame: u32, _side: usize) -> Option<u32> {
        let open = self.custom_open_frame(frame)?;
        let f = self.frames[open..].iter().find(|f| f.paused == 0)?;
        (f.frame >= frame).then_some(f.frame)
    }

    pub fn local_ok(&self, frame: u32) -> Option<u32> {
        self.ok_of(frame, self.local_side())
    }

    pub fn first_ok_of(&self, side: usize) -> Option<u32> {
        self.frames.iter().find_map(|f| self.ok_of(f.frame, side))
    }

    pub fn first_local_ok(&self) -> Option<u32> {
        self.first_ok_of(self.local_side())
    }
}

fn resolve_stage(content: &Content, compat: &Compat, arena: u8) -> Result<StageHandle, String> {
    if let Some((_, entry)) = compat.stage_by_index(arena)
        && let Some(h) = content.defs.stage_by_key(&entry.name)
    {
        return Ok(h);
    }
    content
        .defs
        .stage_by_key("comp")
        .or_else(|| content.defs.stages.first().map(|_| StageHandle(0)))
        .ok_or_else(|| format!("EXE1 content has no stage for arena {arena}"))
}

fn battle_folder(content: &Content, compat: &Compat, entries: &[Option<(u8, u8)>; 30]) -> Result<BattleFolder, String> {
    let mut chips = [None; saito_battle::custom::folder::FOLDER_SIZE];
    for (slot, entry) in chips.iter_mut().zip(entries) {
        let Some((id, code)) = *entry else { continue };
        let key = compat.chip_key(id as u16).ok_or_else(|| format!("chip {id:#04x} has no key in EXE1 compat"))?;
        let handle = content
            .defs
            .chip_by_key(key)
            .ok_or_else(|| format!("EXE1 content has no chip {key} ({id:#04x})"))?;
        *slot = Some(FolderChip::new(handle, ChipCode(code)));
    }
    Ok(BattleFolder { chips, regular_pending: false })
}

fn reset_stats(content: &Content, hp: u16) -> Result<EngineNaviStats, String> {
    let navi = content
        .defs
        .navi_by_key("megaman")
        .ok_or_else(|| "EXE1 content has no megaman navi".to_string())?;
    let mut stats = EngineNaviStats::fresh(navi, content).ok_or_else(|| "megaman has no fresh stats".to_string())?;
    stats.max_base_hp = hp;
    stats.hp = hp;
    stats.max_hp = hp;
    Ok(stats)
}

/// Build a [`RoundSetup`] for [`saito_battle::Battle`] from an EXE1 trace [`Setup`].
pub fn setup_of(setup: &Setup, content: &Content, compat: &Compat) -> Result<RoundSetup, String> {
    if content.game() != crate::ROOT {
        return Err(format!("expected {} content, got {}", crate::ROOT, content.game()));
    }
    if content.defs.rules().is_none() {
        return Err("the content has no rules (EXE1's)".into());
    }
    let d = decode_setup(setup)?;
    let bg_name = compat
        .assets
        .backgrounds
        .iter()
        .find(|&(_, &n)| n == setup.background)
        .map(|(name, _)| name.as_str())
        .ok_or_else(|| format!("EXE1 compat has no background {:#04x}", setup.background))?;
    let background = content
        .background_handle(crate::ROOT, bg_name)
        .ok_or_else(|| format!("EXE1 content has no background {bg_name:?}"))?;
    let stage = resolve_stage(content, compat, setup.arena)?;
    let effects = content.stage(stage).effects | saito_battle::setup::effects::LINK;
    let settings = saito_battle::BattleSettings { stage, background, effects };

    let hp_of = |s: usize| d.navi_stats[s].net_max_hp.max(100);
    let stats0 = reset_stats(content, hp_of(0))?;
    let stats1 = reset_stats(content, hp_of(1))?;

    let players = [0usize, 1].map(|side| -> Result<PlayerSetup, String> {
        let folder = battle_folder(content, compat, &d.folders[side])?;
        let mut player = PlayerSetup {
            folder,
            joypad_phase: setup.joypad_phases[side],
            console: ConsoleSetup { rng: setup.rng, tag_pair: None, frames: setup.frame },
            rules: None,
        };
        let navi = content.defs.navi_by_key("megaman").expect("checked in reset_stats");
        let ns = &d.navi_stats[side];
        player.set_fact(content, "navi", &[Fact::Value(Value::Def(Registry::Navi, navi.0))])?;
        player.set_fact(content, "hp", &[Fact::Value(Value::Int(hp_of(side) as i64))])?;
        player.set_fact(content, "armor", &[armor_fact(d.armors[side])])?;
        player.set_fact(content, "attack", &[Fact::Value(Value::Int(ns.atk.min(5).max(1) as i64))])?;
        player.set_fact(content, "rapid", &[Fact::Value(Value::Int(ns.rapid.min(5).max(1) as i64))])?;
        player.set_fact(content, "charge", &[Fact::Value(Value::Int(ns.charge.min(5).max(1) as i64))])?;
        Ok(player)
    });

    let [p0, p1] = players;
    Ok(RoundSetup {
        content: content.hash(),
        settings,
        navi_stats: [stats0, stats1],
        rng: setup.rng,
        local_side: d.local() as u8,
        score: saito_battle::SetScore {
            wins: 0,
            losses: 0,
            round: 0,
            max_combo: 0,
        },
        later_stages: vec![saito_battle::Stage { stage, background }; 2],
        low_hp_music_latched: false,
        host_keys: saito_battle::setup::HostKeys::NONE,
        custom_screen_limit: None,
        cs_prob_fix: 0,
        players: [p0?, p1?],
    })
}

/// Compare [`Battle`] state against a recorded EXE1 [`Frame`], returning mismatch descriptions.
pub fn compare_frame(b: &Battle, f: &Frame, _compat: &Compat) -> Vec<String> {
    let mut diffs = Vec::new();
    let mut check = |field: &str, ours: String, theirs: String| {
        if ours != theirs {
            diffs.push(format!("frame {} {field}: ours={ours} theirs={theirs}", f.frame));
        }
    };
    let r = &b.round;
    check("turn", r.turn.to_string(), f.turn.to_string());
    check("rng", format!("{:#010x}", b.rng.state), format!("{:#010x}", f.rng));
    check("gauge", format!("{:#x}", b.gauge_for(r.local_side)), format!("{:#x}", f.gauge));
    check("gauge_rate", format!("{:#x}", b.gauge.rate), format!("{:#x}", f.gauge_rate));

    if !f.panels.is_empty() && f.panels.len() == 18 {
        let our_panels: Vec<String> = (1..=3)
            .flat_map(|y| (1..=6).map(move |x| (x, y)))
            .map(|(x, y)| {
                let p = b.field.panel(x, y).expect("a field panel");
                format!("[{},{}]", p.kind.0, p.alliance)
            })
            .collect();
        let their_panels: Vec<String> = f.panels.iter().map(|[t, a]| format!("[{t},{a}]")).collect();
        check("panels", our_panels.join(","), their_panels.join(","));
    }

    for (side, hex) in f.navi_stats.iter().enumerate() {
        if hex.is_empty() {
            continue;
        }
        if let Ok(ns) = navi_stats_hex(hex)
            && let Some(r_obj) = b.player(side as u8)
        {
            let obj = b.objects.get(r_obj);
            let _ = pool_of_type(1);
            let _ = pool_slots(Pool::Actor);
            if ns.net_cur_hp != 0 {
                check(&format!("hp[{side}]"), obj.hp.to_string(), ns.net_cur_hp.to_string());
            }
        }
    }

    let _ = b.custom.sides[0].screen.as_ref().map(|s| s.hand_size);
    diffs
}

/// Entry point called by `saito-tools`'s `Exe1TracePlayer`.
pub fn compare_at(b: &Battle, _round: &Round, frames: &[&Frame], i: usize, compat: &Compat) -> Vec<String> {
    compare_frame(b, frames[i], compat)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rng_matches_exe1_linear_congruential_rotate_xor() {
        let s0 = 0xA338_244Fu32;
        let s1 = next_rng(s0);
        assert_eq!(s1, (s0.rotate_left(1).wrapping_add(1)) ^ 0x873C_A9E5);
        assert_ne!(s1, s0);
    }

    #[test]
    fn parses_jsonl_setup_and_frame_roundtrip() {
        let stats = hex_zeros(BATTLE_NAVI_STATS);
        let folder = hex_zeros(FOLDER);
        let bs = hex_zeros(BATTLE_STATE);
        let jsonl = format!(
            "{{\"setup\":{{\"frame\":10,\"game\":\"exe1\",\"navi_stats\":[\"{stats}\",\"{stats}\"],\"folders\":[\"{folder}\",\"{folder}\"],\"armors\":[0,2],\"rng\":2738365519,\"battle_state\":\"{bs}\",\"game_regions\":[\"us\",\"jp\"],\"background\":0,\"arena\":0,\"joypad_phases\":[0,0]}}}}\n\
             {{\"frame\":10,\"state\":[4,0,0,0],\"rng\":2738365519,\"turn\":1,\"hand_size\":5,\"gauge\":0,\"gauge_rate\":32,\"paused\":0,\"navi_stats\":[\"{stats}\",\"{stats}\"],\"input\":[[0,0,0],[0,0,0]]}}\n"
        );
        let parsed = rounds_from_lines(read_str(&jsonl).unwrap());
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].frames.len(), 1);
        let dec = decode_setup(&parsed[0].setup).unwrap();
        assert_eq!(dec.armors, [Armor::Normal, Armor::Heat]);
        assert_eq!(dec.japanese, [false, true]);
    }

    fn hex_zeros(n: usize) -> String {
        "00".repeat(n)
    }
}
