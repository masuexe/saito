//! Deterministic Battle Chip GP (EXEGP) replay storage (`*.saitogpreplay`).
//!
//! Files live in Saito's unified replays folder (`crate::paths::replays()`) alongside `.saito`
//! files. Inputs are recorded by logical battle step (`ReplayInput`) so saved GP replays stay
//! 100% deterministic across future animation and VFX upgrades.

use exegp_compat::Deck;
use saito_gp_battle::{Side, Socket};
use saito_gp_render::ReplayInput;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

/// File extension for EXEGP replays.
pub const EXTENSION: &str = "saitogpreplay";

/// Strict format identifier inside `.saitogpreplay` files.
const FORMAT: &str = "top.exessrhub.saito.gp-replay.v1";

/// Schema version.
const SCHEMA: u32 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SavedSide {
    Left,
    Right,
}

impl From<Side> for SavedSide {
    fn from(s: Side) -> Self {
        match s {
            Side::Left => Self::Left,
            Side::Right => Self::Right,
        }
    }
}

impl From<SavedSide> for Side {
    fn from(s: SavedSide) -> Self {
        match s {
            SavedSide::Left => Self::Left,
            SavedSide::Right => Self::Right,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum SavedSocket {
    R,
    L,
    Redraw,
}

impl From<Socket> for SavedSocket {
    fn from(s: Socket) -> Self {
        match s {
            Socket::R => Self::R,
            Socket::L => Self::L,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SavedReplayInput {
    pub step: u32,
    pub side: SavedSide,
    pub socket: SavedSocket,
}

impl From<ReplayInput> for SavedReplayInput {
    fn from(i: ReplayInput) -> Self {
        Self {
            step: i.step,
            side: i.side.into(),
            socket: i.socket.map_or(SavedSocket::Redraw, SavedSocket::from),
        }
    }
}

impl From<SavedReplayInput> for ReplayInput {
    fn from(i: SavedReplayInput) -> Self {
        Self {
            step: i.step,
            side: i.side.into(),
            socket: match i.socket {
                SavedSocket::R => Some(Socket::R),
                SavedSocket::L => Some(Socket::L),
                SavedSocket::Redraw => None,
            },
        }
    }
}

/// On-disk JSON representation of a deterministic EXEGP battle replay.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GpReplayFile {
    pub format: String,
    pub schema: u32,
    /// Unix timestamp (seconds) when the battle finished.
    pub when: u64,
    /// Display names for `[Left (P1), Right (P2/CPU)]`.
    pub names: [String; 2],
    pub pvp: bool,
    pub seed: u16,
    pub stage: u8,
    pub bg_id: u8,
    pub decks: [Deck; 2],
    pub inputs: Vec<SavedReplayInput>,
}

impl GpReplayFile {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        when: u64,
        names: [String; 2],
        pvp: bool,
        seed: u16,
        stage: u8,
        bg_id: u8,
        decks: [Deck; 2],
        inputs: &[ReplayInput],
    ) -> Self {
        Self {
            format: FORMAT.to_string(),
            schema: SCHEMA,
            when,
            names,
            pvp,
            seed,
            stage: stage.min(6),
            bg_id: bg_id % 57,
            decks,
            inputs: inputs.iter().copied().map(SavedReplayInput::from).collect(),
        }
    }

    pub fn replay_inputs(&self) -> Vec<ReplayInput> {
        self.inputs.iter().copied().map(ReplayInput::from).collect()
    }
}

/// A discovered `.saitogpreplay` entry in the replays directory.
#[derive(Clone, Debug)]
pub struct ListedGpReplay {
    pub path: PathBuf,
    /// Fallback timestamp (file mtime or parsed `when`) used for sorting newest first.
    pub when: u64,
    pub data: Result<GpReplayFile, String>,
}

/// Read and strictly validate a `.saitogpreplay` file from disk.
pub fn read_replay(path: &Path) -> Result<GpReplayFile, String> {
    let text = saito_files::read_to_string(path).map_err(|e| e.to_string())?;
    let parsed: GpReplayFile = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if parsed.format != FORMAT || parsed.schema != SCHEMA {
        return Err("unsupported GP replay format or schema".into());
    }
    Ok(parsed)
}

/// Save a GP replay to `<dir>/<YYYYMMDD-HHMMSS>-exegp.saitogpreplay` without overwriting
/// any existing file (`create_new` + checked `sync_all`).
pub fn save_replay_in(dir: &Path, replay: &GpReplayFile) -> Result<PathBuf, String> {
    saito_files::create_dir_all(dir).map_err(|e| e.to_string())?;
    let stamp = chrono::DateTime::from_timestamp(replay.when as i64, 0)
        .map(|t| t.with_timezone(&chrono::Local).format("%Y%m%d-%H%M%S").to_string())
        .unwrap_or_else(|| "00000000-000000".to_string());
    let json = serde_json::to_string_pretty(replay).map_err(|e| e.to_string())?;

    for n in 0..1000u32 {
        let name = if n == 0 {
            format!("{stamp}-exegp.{EXTENSION}")
        } else {
            format!("{stamp}-{n}-exegp.{EXTENSION}")
        };
        let path = dir.join(name);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                file.write_all(json.as_bytes()).map_err(|e| {
                    let _ = std::fs::remove_file(&path);
                    e.to_string()
                })?;
                file.sync_all().map_err(|e| {
                    let _ = std::fs::remove_file(&path);
                    e.to_string()
                })?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("could not allocate unique GP replay filename".into())
}

/// Save a GP replay into Saito's standard replays folder.
pub fn save_replay(replay: &GpReplayFile) -> Result<PathBuf, String> {
    save_replay_in(&crate::paths::replays(), replay)
}

/// List all `.saitogpreplay` files in `dir`, newest first.
pub fn list_replays_in(dir: &Path) -> Vec<ListedGpReplay> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case(EXTENSION)) {
            continue;
        }
        let mtime = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        let data = read_replay(&path);
        let when = data.as_ref().map_or(mtime, |r| r.when);
        out.push(ListedGpReplay { path, when, data });
    }
    out.sort_by(|a, b| b.when.cmp(&a.when).then_with(|| b.path.cmp(&a.path)));
    out
}

/// Delete a `.saitogpreplay` file safely.
pub fn delete_replay(path: &Path) -> Result<(), String> {
    if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case(EXTENSION)) {
        return Err("refusing to delete non-GP replay file".into());
    }
    std::fs::remove_file(path).map_err(|e| e.to_string())
}

/// Current Unix timestamp in seconds.
pub fn now_unix_secs() -> u64 {
    web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs SAITO_EXEGP_ROM"]
    fn original_v1_slot_only_recording_still_plays() {
        // Keep this independent of today's serializer. The original v1 writer
        // (8f526a559) only knew R and L, before route redraws were recorded.
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("original.saitogpreplay");
        let data = r#"{
            "format":"top.exessrhub.saito.gp-replay.v1","schema":1,"when":1700000000,
            "names":["P1","P2"],"pvp":true,"seed":7,"stage":0,"bg_id":0,
            "decks":[
                {"slots":[200,1,0,4,0,0,23,31,0,0,4,9],"bonus_mb":160,"slot_in_mb":80},
                {"slots":[200,1,0,4,0,0,23,31,0,0,4,9],"bonus_mb":160,"slot_in_mb":80}
            ],
            "inputs":[{"step":3,"side":"left","socket":"R"},{"step":12,"side":"right","socket":"L"}]
        }"#;
        std::fs::write(&path, data).unwrap();
        let replay = read_replay(&path).unwrap();
        let rom = std::env::var_os("SAITO_EXEGP_ROM").unwrap();
        let catalog = exegp_compat::Catalog::read(&std::fs::read(rom).unwrap()).unwrap();
        let inputs = replay.replay_inputs();
        assert_eq!(inputs[0].socket, Some(Socket::R));
        assert_eq!(inputs[1].socket, Some(Socket::L));
        let summary = saito_gp_render::summarize_replay(
            &catalog, replay.decks, replay.seed, replay.stage, replay.pvp, &inputs,
        )
        .unwrap();
        assert!(summary.stop.is_some());
        assert_eq!(std::fs::read_to_string(path).unwrap(), data);
    }

    #[test]
    fn save_list_collision_and_corrupt_files_behave_cleanly() {
        let tmp = tempfile::tempdir().unwrap();
        let decks = [Deck::default(), Deck::default()];
        let inputs = [
            ReplayInput { step: 3, side: Side::Left, socket: Some(Socket::R) },
            ReplayInput { step: 12, side: Side::Left, socket: None },
        ];
        let r1 = GpReplayFile::new(
            1_700_000_000,
            ["MegaMan".into(), "ColoredMan".into()],
            false,
            0xe2ea,
            2,
            17,
            decks,
            &inputs,
        );
        let p1 = save_replay_in(tmp.path(), &r1).unwrap();
        // Same-second collision creates a distinct second file without overwriting p1.
        let p2 = save_replay_in(tmp.path(), &r1).unwrap();
        assert_ne!(p1, p2);
        assert_eq!(read_replay(&p1).unwrap().replay_inputs(), inputs);
        assert_eq!(read_replay(&p1).unwrap(), r1);
        assert_eq!(read_replay(&p2).unwrap(), r1);

        // Corrupt replay file is listed with Err rather than crashing.
        let bad = tmp.path().join(format!("19990101-000000-exegp.{EXTENSION}"));
        std::fs::write(&bad, b"{not json").unwrap();
        // Unrelated .saito file is ignored cleanly.
        std::fs::write(tmp.path().join("other.saito"), b"binary").unwrap();

        let listed = list_replays_in(tmp.path());
        assert_eq!(listed.len(), 3);
        assert_eq!(listed.iter().filter(|e| e.data.is_ok()).count(), 2);
        assert_eq!(listed.iter().filter(|e| e.data.is_err()).count(), 1);

        delete_replay(&p1).unwrap();
        assert!(!p1.exists());
    }
}
