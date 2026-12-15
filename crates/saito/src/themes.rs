//! UI theme engine and `.saitotheme` plugin loader (`docs/ui-themes.md`).
//!
//! Provides the built-in `pet-hd` (HD Vector PET) theme plus user-installed themes in `crate::paths::themes()`
//! (either `<folder>/theme.toml` or `<name>.saitotheme` ZIP archives).
//!
//! Purely presentation-layer: nothing here touches `saito-battle`, rollback state, or replay digests.

use saito_ui::{Look, PatternKind};
use serde::Deserialize;
use slint::{Color, Image, Rgba8Pixel, SharedPixelBuffer};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// Default built-in theme ID (HD Vector PET).
pub const DEFAULT_THEME: &str = "pet-hd";
/// Manifest filename inside a theme folder or `.saitotheme` archive.
pub const MANIFEST_FILE: &str = "theme.toml";
/// File extension for packaged theme archives.
pub const EXTENSION: &str = "saitotheme";
/// Current supported schema version.
pub const SCHEMA_VERSION: u32 = 1;
/// Max bytes read from a single theme asset (16 MiB).
const MAX_ASSET_BYTES: usize = 16 * 1024 * 1024;
/// Max bytes read for a `theme.toml` manifest (256 KiB).
const MAX_MANIFEST_BYTES: usize = 256 * 1024;

/// Registered external font cache so repeated theme switches never re-register the same font file.
static REGISTERED_FONTS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

/// Summary entry shown in Settings' theme picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeSummary {
    pub id: String,
    pub name: String,
    pub author: String,
    pub builtin: bool,
}

/// Optional visual assets resolved for the active theme.
#[derive(Clone, Debug, Default)]
pub struct ThemeAssets {
    pub backdrop_image: Option<Image>,
    pub backdrop_image_opacity: f32,
    pub display_font: Option<String>,
    pub body_font: Option<String>,
    pub mono_font: Option<String>,
}

/// A fully resolved theme ready to drive `Looks` and `saito_ui::Theme`.
#[derive(Clone, Debug)]
pub struct ResolvedTheme {
    pub id: String,
    pub default_look: Look,
    pub games: HashMap<String, Look>,
    pub assets: ThemeAssets,
}

/// An RGB color in `theme.toml`: accepts either `0xRRGGBB` integers or `"#RRGGBB"` strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemeRgb(pub [u8; 3]);

impl ThemeRgb {
    pub const fn from_u32(v: u32) -> Self {
        Self([((v >> 16) & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, (v & 0xFF) as u8])
    }

    pub fn color(self) -> Color {
        Color::from_rgb_u8(self.0[0], self.0[1], self.0[2])
    }

    pub fn with_alpha(self, alpha: f32) -> Color {
        self.color().with_alpha(alpha.clamp(0.0, 1.0))
    }
}

impl<'de> Deserialize<'de> for ThemeRgb {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Int(i64),
            Str(String),
        }
        match Raw::deserialize(deserializer)? {
            Raw::Int(v) => u32::try_from(v)
                .ok()
                .filter(|c| *c <= 0xFF_FFFF)
                .map(ThemeRgb::from_u32)
                .ok_or_else(|| serde::de::Error::custom(format!("{v:#x} is not a 0xRRGGBB color"))),
            Raw::Str(s) => {
                let hex = s.trim().strip_prefix('#').unwrap_or(s.trim());
                if hex.len() != 6 {
                    return Err(serde::de::Error::custom(format!("{s:?} is not a #RRGGBB color")));
                }
                u32::from_str_radix(hex, 16)
                    .map(ThemeRgb::from_u32)
                    .map_err(|_| serde::de::Error::custom(format!("{s:?} is not a #RRGGBB color")))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum BackdropPattern {
    PetGrid,
    Hexagons,
    IsometricGrid,
    Starfield,
}

impl From<BackdropPattern> for PatternKind {
    fn from(p: BackdropPattern) -> Self {
        match p {
            BackdropPattern::PetGrid => PatternKind::PetGrid,
            BackdropPattern::Hexagons => PatternKind::Hexagons,
            BackdropPattern::IsometricGrid => PatternKind::IsometricGrid,
            BackdropPattern::Starfield => PatternKind::Starfield,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
struct ColorsPatch {
    ground_top: Option<ThemeRgb>,
    ground_bottom: Option<ThemeRgb>,
    glow: Option<ThemeRgb>,
    glow_strength: Option<f32>,
    panel: Option<ThemeRgb>,
    raised: Option<ThemeRgb>,
    line: Option<ThemeRgb>,
    inset: Option<ThemeRgb>,
    text: Option<ThemeRgb>,
    muted: Option<ThemeRgb>,
    dim: Option<ThemeRgb>,
    cursor: Option<ThemeRgb>,
    action: Option<ThemeRgb>,
    action_ink: Option<ThemeRgb>,
    frame_stroke: Option<ThemeRgb>,
    btn_shadow: Option<ThemeRgb>,
    active_top: Option<ThemeRgb>,
    active_bot: Option<ThemeRgb>,
    active_border: Option<ThemeRgb>,
    active_shadow: Option<ThemeRgb>,
    slot_bg: Option<ThemeRgb>,
    slot_border: Option<ThemeRgb>,
    bar_start: Option<ThemeRgb>,
    bar_end: Option<ThemeRgb>,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct BackdropPatch {
    kind: Option<BackdropPattern>,
    color: Option<ThemeRgb>,
    strength: Option<f32>,
    image: Option<String>,
    image_opacity: Option<f32>,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct FontsPatch {
    display: Option<String>,
    body: Option<String>,
    mono: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct GamePatch {
    #[serde(default)]
    colors: ColorsPatch,
    #[serde(default)]
    backdrop: BackdropPatch,
}

#[derive(Clone, Debug, Deserialize)]
struct Manifest {
    #[serde(default = "default_schema")]
    schema: u32,
    id: String,
    name: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    #[allow(dead_code)]
    version: String,
    #[serde(default)]
    colors: ColorsPatch,
    #[serde(default)]
    backdrop: BackdropPatch,
    #[serde(default)]
    fonts: FontsPatch,
    #[serde(default)]
    games: BTreeMap<String, GamePatch>,
}

fn default_schema() -> u32 {
    SCHEMA_VERSION
}

/// Source backing an installed user theme.
#[derive(Clone, Debug)]
enum Source {
    Dir(PathBuf),
    Zip { path: PathBuf, prefix: String },
}

impl Source {
    fn read_asset(&self, rel: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
        let clean = sanitize_rel_path(rel)?;
        match self {
            Source::Dir(dir) => {
                let path = dir.join(&clean);
                let data = saito_files::read(&path).map_err(|e| format!("reading {}: {e}", path.display()))?;
                if data.len() > max_bytes {
                    return Err(format!("{} exceeds {} bytes", path.display(), max_bytes));
                }
                Ok(data)
            }
            Source::Zip { path, prefix } => {
                let bytes = saito_files::read(path).map_err(|e| format!("reading {}: {e}", path.display()))?;
                let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("opening {}: {e}", path.display()))?;
                let target = if prefix.is_empty() { clean } else { format!("{prefix}/{clean}") };
                let entry = archive.by_name(&target).map_err(|_| format!("{target} not found in {}", path.display()))?;
                if entry.size() as usize > max_bytes {
                    return Err(format!("{target} exceeds {max_bytes} bytes"));
                }
                let mut out = Vec::with_capacity(entry.size() as usize);
                entry.take((max_bytes + 1) as u64).read_to_end(&mut out).map_err(|e| format!("reading {target}: {e}"))?;
                if out.len() > max_bytes {
                    return Err(format!("{target} exceeds {max_bytes} bytes"));
                }
                Ok(out)
            }
        }
    }

    fn cache_key(&self, rel: &str) -> String {
        match self {
            Source::Dir(dir) => format!("dir:{}:{}", dir.display(), rel),
            Source::Zip { path, prefix } => format!("zip:{}:{}:{}", path.display(), prefix, rel),
        }
    }
}

/// Sanitize a theme-relative path: must be relative, non-empty, and contain no `..` or root prefixes.
pub fn sanitize_rel_path(raw: &str) -> Result<String, String> {
    let normalized = raw.replace('\\', "/");
    let path = Path::new(&normalized);
    let mut parts = Vec::new();
    for c in path.components() {
        match c {
            Component::Normal(s) => {
                let s = s.to_str().ok_or_else(|| format!("non-utf8 path {raw:?}"))?;
                if s.contains(':') {
                    return Err(format!("invalid path {raw:?}"));
                }
                parts.push(s);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("unsafe relative path {raw:?}"));
            }
        }
    }
    if parts.is_empty() {
        return Err("empty asset path".to_string());
    }
    Ok(parts.join("/"))
}

/// Sanitize a theme ID into a safe filename stem.
pub fn sanitize_id(raw: &str) -> String {
    let clean: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(48)
        .collect();
    if clean.is_empty() { "custom-theme".to_string() } else { clean.to_ascii_lowercase() }
}

/// Built-in HD Vector PET look for a specific game (`exe1`, `exe2`, `exe3`, `exe4`, `exe5`, `exe6`, `oss`).
pub fn pet_hd_look(game: Option<&str>) -> Look {
    match game {
        Some("exe1") => Look {
            ground_top: ThemeRgb::from_u32(0x6E3208).color(),
            ground_bottom: ThemeRgb::from_u32(0x261005).color(),
            ground_glow: ThemeRgb::from_u32(0xFFAA38).with_alpha(0.18),
            panel: ThemeRgb::from_u32(0x30170A).color(),
            raised: ThemeRgb::from_u32(0x45210E).color(),
            line: ThemeRgb::from_u32(0xFFB648).color(),
            inset: ThemeRgb::from_u32(0x1C0C04).color(),
            text: ThemeRgb::from_u32(0xFFF8EE).color(),
            muted: ThemeRgb::from_u32(0xE8C5A0).color(),
            dim: ThemeRgb::from_u32(0x9E734E).color(),
            cursor: ThemeRgb::from_u32(0xFFB648).color(),
            action: ThemeRgb::from_u32(0xF59E2D).color(),
            action_ink: ThemeRgb::from_u32(0x210D03).color(),
            pattern: PatternKind::PetGrid,
            pattern_color: ThemeRgb::from_u32(0xFFB648).color(),
            pattern_strength: 0.11,
            frame_stroke: ThemeRgb::from_u32(0x9C4B12).color(),
            btn_shadow: ThemeRgb::from_u32(0x170903).color(),
            active_top: ThemeRgb::from_u32(0xFFD27D).color(),
            active_bot: ThemeRgb::from_u32(0xE88B1A).color(),
            active_border: ThemeRgb::from_u32(0xFFF0CF).color(),
            active_shadow: ThemeRgb::from_u32(0x7D3B0A).color(),
            slot_bg: ThemeRgb::from_u32(0x4A240E).color(),
            slot_border: ThemeRgb::from_u32(0xFFC670).color(),
            bar_start: ThemeRgb::from_u32(0xD96B14).color(),
            bar_end: ThemeRgb::from_u32(0xFFC45C).color(),
        },
        Some("exe2") => Look {
            ground_top: ThemeRgb::from_u32(0x0D4E52).color(),
            ground_bottom: ThemeRgb::from_u32(0x062025).color(),
            ground_glow: ThemeRgb::from_u32(0x32E6C4).with_alpha(0.18),
            panel: ThemeRgb::from_u32(0x0B2D31).color(),
            raised: ThemeRgb::from_u32(0x113B40).color(),
            line: ThemeRgb::from_u32(0x3AE4C2).color(),
            inset: ThemeRgb::from_u32(0x051A1D).color(),
            text: ThemeRgb::from_u32(0xEEFFFC).color(),
            muted: ThemeRgb::from_u32(0x9AD3CE).color(),
            dim: ThemeRgb::from_u32(0x558885).color(),
            cursor: ThemeRgb::from_u32(0x3AE4C2).color(),
            action: ThemeRgb::from_u32(0x2ED9B6).color(),
            action_ink: ThemeRgb::from_u32(0x041918).color(),
            pattern: PatternKind::PetGrid,
            pattern_color: ThemeRgb::from_u32(0x32E6C4).color(),
            pattern_strength: 0.11,
            frame_stroke: ThemeRgb::from_u32(0x0D736F).color(),
            btn_shadow: ThemeRgb::from_u32(0x041417).color(),
            active_top: ThemeRgb::from_u32(0x74F5DA).color(),
            active_bot: ThemeRgb::from_u32(0x24C2A3).color(),
            active_border: ThemeRgb::from_u32(0xD5FFF6).color(),
            active_shadow: ThemeRgb::from_u32(0x0D6258).color(),
            slot_bg: ThemeRgb::from_u32(0x135256).color(),
            slot_border: ThemeRgb::from_u32(0x61EDCE).color(),
            bar_start: ThemeRgb::from_u32(0x0FA296).color(),
            bar_end: ThemeRgb::from_u32(0x47EECD).color(),
        },
        Some("exe3") => Look {
            ground_top: ThemeRgb::from_u32(0x222328).color(),
            ground_bottom: ThemeRgb::from_u32(0x09090B).color(),
            ground_glow: ThemeRgb::from_u32(0xD4D8E2).with_alpha(0.16),
            panel: ThemeRgb::from_u32(0x141519).color(),
            raised: ThemeRgb::from_u32(0x1D1F25).color(),
            line: ThemeRgb::from_u32(0xD4D8E2).color(),
            inset: ThemeRgb::from_u32(0x0B0C0F).color(),
            text: ThemeRgb::from_u32(0xF5F6F8).color(),
            muted: ThemeRgb::from_u32(0xB4B8C4).color(),
            dim: ThemeRgb::from_u32(0x6F7380).color(),
            cursor: ThemeRgb::from_u32(0xE2E6F0).color(),
            action: ThemeRgb::from_u32(0xD4D8E2).color(),
            action_ink: ThemeRgb::from_u32(0x0B0C0F).color(),
            pattern: PatternKind::PetGrid,
            pattern_color: ThemeRgb::from_u32(0xD4D8E2).color(),
            pattern_strength: 0.09,
            frame_stroke: ThemeRgb::from_u32(0x464954).color(),
            btn_shadow: ThemeRgb::from_u32(0x050507).color(),
            active_top: ThemeRgb::from_u32(0xE4E8F2).color(),
            active_bot: ThemeRgb::from_u32(0xBCC2D0).color(),
            active_border: ThemeRgb::from_u32(0xF5F7FC).color(),
            active_shadow: ThemeRgb::from_u32(0x5A5F6E).color(),
            slot_bg: ThemeRgb::from_u32(0x272932).color(),
            slot_border: ThemeRgb::from_u32(0xC8CDD8).color(),
            bar_start: ThemeRgb::from_u32(0x7A7F8E).color(),
            bar_end: ThemeRgb::from_u32(0xE2E6F0).color(),
        },
        Some("exe4") => Look {
            ground_top: ThemeRgb::from_u32(0x321D78).color(),
            ground_bottom: ThemeRgb::from_u32(0x120933).color(),
            ground_glow: ThemeRgb::from_u32(0xC49BFF).with_alpha(0.18),
            panel: ThemeRgb::from_u32(0x1C1144).color(),
            raised: ThemeRgb::from_u32(0x221459).color(),
            line: ThemeRgb::from_u32(0xC49BFF).color(),
            inset: ThemeRgb::from_u32(0x10092C).color(),
            text: ThemeRgb::from_u32(0xF2F9FF).color(),
            muted: ThemeRgb::from_u32(0xC4B5EA).color(),
            dim: ThemeRgb::from_u32(0x7B69AB).color(),
            cursor: ThemeRgb::from_u32(0xC49BFF).color(),
            action: ThemeRgb::from_u32(0xB888FF).color(),
            action_ink: ThemeRgb::from_u32(0x10092C).color(),
            pattern: PatternKind::PetGrid,
            pattern_color: ThemeRgb::from_u32(0xC49AFF).color(),
            pattern_strength: 0.12,
            frame_stroke: ThemeRgb::from_u32(0x4B249E).color(),
            btn_shadow: ThemeRgb::from_u32(0x0E072B).color(),
            active_top: ThemeRgb::from_u32(0xCEAEFF).color(),
            active_bot: ThemeRgb::from_u32(0x9B6BFF).color(),
            active_border: ThemeRgb::from_u32(0xEADBFF).color(),
            active_shadow: ThemeRgb::from_u32(0x4B249E).color(),
            slot_bg: ThemeRgb::from_u32(0x3B2280).color(),
            slot_border: ThemeRgb::from_u32(0xD2B4FF).color(),
            bar_start: ThemeRgb::from_u32(0x8F5CFF).color(),
            bar_end: ThemeRgb::from_u32(0xD4B8FF).color(),
        },
        Some("exe5") => Look {
            ground_top: ThemeRgb::from_u32(0x3E4036).color(),
            ground_bottom: ThemeRgb::from_u32(0x21231D).color(),
            ground_glow: ThemeRgb::from_u32(0x92D628).with_alpha(0.15),
            panel: ThemeRgb::from_u32(0x34362D).color(),
            raised: ThemeRgb::from_u32(0x4C5E34).color(),
            line: ThemeRgb::from_u32(0x92D628).color(),
            inset: ThemeRgb::from_u32(0x20221C).color(),
            text: ThemeRgb::from_u32(0xF6F7F0).color(),
            muted: ThemeRgb::from_u32(0xCCCDBB).color(),
            dim: ThemeRgb::from_u32(0x858775).color(),
            cursor: ThemeRgb::from_u32(0x92D628).color(),
            action: ThemeRgb::from_u32(0x96D830).color(),
            action_ink: ThemeRgb::from_u32(0x161A0E).color(),
            pattern: PatternKind::PetGrid,
            pattern_color: ThemeRgb::from_u32(0x92D628).color(),
            pattern_strength: 0.10,
            frame_stroke: ThemeRgb::from_u32(0x4A6E14).color(),
            btn_shadow: ThemeRgb::from_u32(0x181C12).color(),
            active_top: ThemeRgb::from_u32(0xADE84A).color(),
            active_bot: ThemeRgb::from_u32(0x7CC422).color(),
            active_border: ThemeRgb::from_u32(0xDCF8A4).color(),
            active_shadow: ThemeRgb::from_u32(0x3B5B10).color(),
            slot_bg: ThemeRgb::from_u32(0x536639).color(),
            slot_border: ThemeRgb::from_u32(0xAEE848).color(),
            bar_start: ThemeRgb::from_u32(0x78BF24).color(),
            bar_end: ThemeRgb::from_u32(0xB8F255).color(),
        },
        Some("oss") => Look {
            ground_top: ThemeRgb::from_u32(0x0D2659).color(),
            ground_bottom: ThemeRgb::from_u32(0x050D24).color(),
            ground_glow: ThemeRgb::from_u32(0x46F0C8).with_alpha(0.20),
            panel: ThemeRgb::from_u32(0x091B3D).color(),
            raised: ThemeRgb::from_u32(0x102957).color(),
            line: ThemeRgb::from_u32(0x5AF0C8).color(),
            inset: ThemeRgb::from_u32(0x040B1C).color(),
            text: ThemeRgb::from_u32(0xF0FFF9).color(),
            muted: ThemeRgb::from_u32(0x9CC8E8).color(),
            dim: ThemeRgb::from_u32(0x587BA3).color(),
            cursor: ThemeRgb::from_u32(0x5AF0C8).color(),
            action: ThemeRgb::from_u32(0x3CE0B8).color(),
            action_ink: ThemeRgb::from_u32(0x04171A).color(),
            pattern: PatternKind::PetGrid,
            pattern_color: ThemeRgb::from_u32(0x52E8C4).color(),
            pattern_strength: 0.11,
            frame_stroke: ThemeRgb::from_u32(0x1B4B8F).color(),
            btn_shadow: ThemeRgb::from_u32(0x030917).color(),
            active_top: ThemeRgb::from_u32(0x80FFE0).color(),
            active_bot: ThemeRgb::from_u32(0x24B8B0).color(),
            active_border: ThemeRgb::from_u32(0xD6FFF5).color(),
            active_shadow: ThemeRgb::from_u32(0x0B525C).color(),
            slot_bg: ThemeRgb::from_u32(0x103063).color(),
            slot_border: ThemeRgb::from_u32(0x66F2D0).color(),
            bar_start: ThemeRgb::from_u32(0x2F7BFF).color(),
            bar_end: ThemeRgb::from_u32(0x4CF5C5).color(),
        },
        _ => Look {
            ground_top: ThemeRgb::from_u32(0x0B3C91).color(),
            ground_bottom: ThemeRgb::from_u32(0x061B47).color(),
            ground_glow: ThemeRgb::from_u32(0x5AF4FF).with_alpha(0.18),
            panel: ThemeRgb::from_u32(0x09244A).color(),
            raised: ThemeRgb::from_u32(0x092E59).color(),
            line: ThemeRgb::from_u32(0x5AF4FF).color(),
            inset: ThemeRgb::from_u32(0x051630).color(),
            text: ThemeRgb::from_u32(0xF2F9FF).color(),
            muted: ThemeRgb::from_u32(0x9BC4EE).color(),
            dim: ThemeRgb::from_u32(0x5C83B0).color(),
            cursor: ThemeRgb::from_u32(0x5AF4FF).color(),
            action: ThemeRgb::from_u32(0x4CE2F5).color(),
            action_ink: ThemeRgb::from_u32(0x04152B).color(),
            pattern: PatternKind::PetGrid,
            pattern_color: ThemeRgb::from_u32(0x60FAFF).color(),
            pattern_strength: 0.11,
            frame_stroke: ThemeRgb::from_u32(0x0A44B8).color(),
            btn_shadow: ThemeRgb::from_u32(0x051B38).color(),
            active_top: ThemeRgb::from_u32(0x74F4FF).color(),
            active_bot: ThemeRgb::from_u32(0x2CC8E8).color(),
            active_border: ThemeRgb::from_u32(0xD0FCFF).color(),
            active_shadow: ThemeRgb::from_u32(0x0A448A).color(),
            slot_bg: ThemeRgb::from_u32(0x15458A).color(),
            slot_border: ThemeRgb::from_u32(0x7AE9FF).color(),
            bar_start: ThemeRgb::from_u32(0x1A9BFF).color(),
            bar_end: ThemeRgb::from_u32(0x5AF4FF).color(),
        },
    }
}

fn apply_colors_patch(look: &mut Look, p: &ColorsPatch) {
    if let Some(c) = p.ground_top {
        look.ground_top = c.color();
    }
    if let Some(c) = p.ground_bottom {
        look.ground_bottom = c.color();
    }
    if let Some(c) = p.glow {
        let a = p.glow_strength.unwrap_or_else(|| look.ground_glow.alpha() as f32 / 255.0);
        look.ground_glow = c.with_alpha(a);
    } else if let Some(a) = p.glow_strength {
        look.ground_glow = look.ground_glow.with_alpha(a.clamp(0.0, 1.0));
    }
    if let Some(c) = p.panel {
        look.panel = c.color();
    }
    if let Some(c) = p.raised {
        look.raised = c.color();
    }
    if let Some(c) = p.line {
        look.line = c.color();
    }
    if let Some(c) = p.inset {
        look.inset = c.color();
    }
    if let Some(c) = p.text {
        look.text = c.color();
    }
    if let Some(c) = p.muted {
        look.muted = c.color();
    }
    if let Some(c) = p.dim {
        look.dim = c.color();
    }
    if let Some(c) = p.cursor {
        look.cursor = c.color();
    }
    if let Some(c) = p.action {
        look.action = c.color();
    }
    if let Some(c) = p.action_ink {
        look.action_ink = c.color();
    }
    if let Some(c) = p.frame_stroke {
        look.frame_stroke = c.color();
    }
    if let Some(c) = p.btn_shadow {
        look.btn_shadow = c.color();
    }
    if let Some(c) = p.active_top {
        look.active_top = c.color();
    }
    if let Some(c) = p.active_bot {
        look.active_bot = c.color();
    }
    if let Some(c) = p.active_border {
        look.active_border = c.color();
    }
    if let Some(c) = p.active_shadow {
        look.active_shadow = c.color();
    }
    if let Some(c) = p.slot_bg {
        look.slot_bg = c.color();
    }
    if let Some(c) = p.slot_border {
        look.slot_border = c.color();
    }
    if let Some(c) = p.bar_start {
        look.bar_start = c.color();
    }
    if let Some(c) = p.bar_end {
        look.bar_end = c.color();
    }
}

fn apply_backdrop_patch(look: &mut Look, p: &BackdropPatch) {
    if let Some(k) = p.kind {
        look.pattern = k.into();
    }
    if let Some(c) = p.color {
        look.pattern_color = c.color();
    }
    if let Some(s) = p.strength {
        look.pattern_strength = s.clamp(0.0, 1.0);
    }
}

fn parse_manifest(text: &str, label: &str) -> Result<Manifest, String> {
    let m: Manifest = toml::from_str(text).map_err(|e| format!("{label}: {}", e.message()))?;
    if m.schema != SCHEMA_VERSION {
        return Err(format!("{label}: unsupported schema {} (expected {SCHEMA_VERSION})", m.schema));
    }
    if m.id.trim().is_empty() || m.name.trim().is_empty() {
        return Err(format!("{label}: id and name are required"));
    }
    Ok(m)
}

/// Find `theme.toml` inside a ZIP archive (either at root or inside a single top-level folder).
fn find_zip_manifest(bytes: &[u8]) -> Result<(String, Manifest), String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("invalid zip: {e}"))?;
    let mut found: Option<(String, String)> = None;
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(|e| format!("zip entry {i}: {e}"))?;
        let name = entry.name().replace('\\', "/");
        if name == MANIFEST_FILE {
            found = Some((String::new(), name));
            break;
        }
        if let Some((prefix, rest)) = name.split_once('/')
            && rest == MANIFEST_FILE
            && !prefix.is_empty()
            && !prefix.contains("..")
        {
            found = Some((prefix.to_string(), name));
        }
    }
    let (prefix, entry_name) = found.ok_or_else(|| format!("{MANIFEST_FILE} not found in archive"))?;
    let entry = archive.by_name(&entry_name).map_err(|e| format!("reading {entry_name}: {e}"))?;
    if entry.size() as usize > MAX_MANIFEST_BYTES {
        return Err(format!("{entry_name} exceeds {MAX_MANIFEST_BYTES} bytes"));
    }
    let mut text = String::new();
    entry.take((MAX_MANIFEST_BYTES + 1) as u64).read_to_string(&mut text).map_err(|e| format!("reading {entry_name}: {e}"))?;
    let manifest = parse_manifest(&text, &entry_name)?;
    Ok((prefix, manifest))
}

fn decode_image(bytes: &[u8], rel: &str) -> Result<Image, String> {
    let lower = rel.to_ascii_lowercase();
    if lower.ends_with(".svg") {
        return Image::load_from_svg_data(bytes).map_err(|e| format!("svg {rel}: {e}"));
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
        let mut reader = decoder.read_info().map_err(|e| format!("png {rel}: {e}"))?;
        let mut buf = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf).map_err(|e| format!("png frame {rel}: {e}"))?;
        let raw = &buf[..info.buffer_size()];
        let rgba: Vec<u8> = match info.color_type {
            png::ColorType::Rgba => raw.to_vec(),
            png::ColorType::Rgb => raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
            png::ColorType::GrayscaleAlpha => raw.chunks_exact(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(),
            png::ColorType::Grayscale => raw.iter().flat_map(|&g| [g, g, g, 255]).collect(),
            other => return Err(format!("unsupported png color type {other:?} in {rel}")),
        };
        let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&rgba, info.width, info.height);
        return Ok(Image::from_rgba8(buffer));
    }
    Err(format!("unsupported image format {rel} (use .png or .svg)"))
}

fn register_theme_font(source: &Source, rel: &str) -> Result<String, String> {
    let key = source.cache_key(rel);
    let cache = REGISTERED_FONTS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock()
        && let Some(family) = map.get(&key)
    {
        return Ok(family.clone());
    }
    let bytes = source.read_asset(rel, MAX_ASSET_BYTES)?;
    use slint::fontique_011::fontique;
    let mut collection = slint::fontique_011::shared_collection();
    let blob = fontique::Blob::new(Arc::new(bytes));
    let registered = collection.register_fonts(blob, None);
    let (family_id, _) = registered.into_iter().next().ok_or_else(|| format!("font {rel} has no valid font faces"))?;
    let family_name = collection
        .family_name(family_id)
        .ok_or_else(|| format!("font {rel} has no family name"))?
        .to_string();
    if let Ok(mut map) = cache.lock() {
        map.insert(key, family_name.clone());
    }
    Ok(family_name)
}

/// Discover all available themes (built-in `pet-hd` first, then user themes in `dir`).
pub fn discover_in(dir: &Path, pet_name: &str) -> Vec<ThemeSummary> {
    let mut list = vec![ThemeSummary { id: DEFAULT_THEME.into(), name: pet_name.into(), author: "EXESSR Hub".into(), builtin: true }];
    let mut seen: HashSet<String> = [DEFAULT_THEME.to_string()].into_iter().collect();
    for (manifest, _) in scan_user_themes(dir) {
        if seen.insert(manifest.id.clone()) {
            list.push(ThemeSummary { id: manifest.id, name: manifest.name, author: manifest.author, builtin: false });
        }
    }
    list
}

fn scan_user_themes(dir: &Path) -> Vec<(Manifest, Source)> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return found;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            let manifest_path = path.join(MANIFEST_FILE);
            if manifest_path.is_file() {
                match saito_files::read_to_string(&manifest_path).map_err(|e| e.to_string()).and_then(|t| parse_manifest(&t, &manifest_path.display().to_string())) {
                    Ok(m) => found.push((m, Source::Dir(path))),
                    Err(why) => crate::errors::log("reading theme folder", &why),
                }
            }
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION)) {
            match saito_files::read(&path).map_err(|e| e.to_string()).and_then(|b| find_zip_manifest(&b)) {
                Ok((prefix, m)) => found.push((m, Source::Zip { path, prefix })),
                Err(why) => crate::errors::log("reading theme archive", &why),
            }
        }
    }
    found
}

/// Resolve theme `id` against user themes in `dir`.
/// Unknown or broken themes fall back cleanly to `pet-hd`.
pub fn resolve_in(dir: &Path, id: &str) -> ResolvedTheme {
    if id == DEFAULT_THEME || id.is_empty() {
        return build_pet_hd();
    }
    for (manifest, source) in scan_user_themes(dir) {
        if manifest.id == id {
            return resolve_manifest(&manifest, &source);
        }
    }
    build_pet_hd()
}

fn build_pet_hd() -> ResolvedTheme {
    let mut games = HashMap::new();
    for g in ["exe1", "exe2", "exe3", "exe4", "exe5", "exe6", "oss"] {
        games.insert(g.to_string(), pet_hd_look(Some(g)));
    }
    ResolvedTheme { id: DEFAULT_THEME.into(), default_look: pet_hd_look(None), games, assets: ThemeAssets::default() }
}

fn resolve_manifest(m: &Manifest, source: &Source) -> ResolvedTheme {
    let mut base = build_pet_hd();
    base.id = m.id.clone();
    apply_colors_patch(&mut base.default_look, &m.colors);
    apply_backdrop_patch(&mut base.default_look, &m.backdrop);
    for look in base.games.values_mut() {
        apply_colors_patch(look, &m.colors);
        apply_backdrop_patch(look, &m.backdrop);
    }
    for (game, patch) in &m.games {
        let entry = base.games.entry(game.clone()).or_insert_with(|| base.default_look.clone());
        apply_colors_patch(entry, &patch.colors);
        apply_backdrop_patch(entry, &patch.backdrop);
    }
    if let Some(rel) = m.backdrop.image.as_deref().filter(|s| !s.trim().is_empty()) {
        match source.read_asset(rel, MAX_ASSET_BYTES).and_then(|b| decode_image(&b, rel)) {
            Ok(img) => {
                base.assets.backdrop_image = Some(img);
                base.assets.backdrop_image_opacity = m.backdrop.image_opacity.unwrap_or(0.35).clamp(0.0, 1.0);
            }
            Err(why) => crate::errors::log("loading theme backdrop image", &why),
        }
    }
    for (slot, rel) in [
        (&mut base.assets.display_font, m.fonts.display.as_deref()),
        (&mut base.assets.body_font, m.fonts.body.as_deref()),
        (&mut base.assets.mono_font, m.fonts.mono.as_deref()),
    ] {
        if let Some(rel) = rel.filter(|s| !s.trim().is_empty()) {
            match register_theme_font(source, rel) {
                Ok(family) => *slot = Some(family),
                Err(why) => crate::errors::log("registering theme font", &why),
            }
        }
    }
    base
}

/// Validate and import a `.saitotheme` archive into `dest_dir`, returning its theme ID.
pub fn import_archive_into(source_file: &Path, dest_dir: &Path) -> Result<String, String> {
    let bytes = saito_files::read(source_file).map_err(|e| format!("reading {}: {e}", source_file.display()))?;
    let (_prefix, manifest) = find_zip_manifest(&bytes)?;
    if manifest.id == DEFAULT_THEME {
        return Err(format!("theme id {:?} is reserved", manifest.id));
    }
    saito_files::create_dir_all(dest_dir).map_err(|e| format!("creating {}: {e}", dest_dir.display()))?;
    let file_name = format!("{}.{EXTENSION}", sanitize_id(&manifest.id));
    let target = dest_dir.join(file_name);
    saito_files::write(&target, &bytes).map_err(|e| format!("writing {}: {e}", target.display()))?;
    Ok(manifest.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn parses_hex_and_int_colors_and_inherits_from_pet_hd() {
        let dir = tempfile::tempdir().unwrap();
        let theme_dir = dir.path().join("my-pet");
        std::fs::create_dir_all(&theme_dir).unwrap();
        std::fs::write(
            theme_dir.join(MANIFEST_FILE),
            r##"
schema = 1
id = "crimson-pet"
name = "Crimson PET"
author = "Tester"
extends = "pet-hd"

[colors]
line = "#FF4466"
cursor = 0xFF4466

[games.exe4.colors]
ground_top = "#441166"
"##,
        )
        .unwrap();

        let listed = discover_in(dir.path(), "HD PET");
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, DEFAULT_THEME);
        assert_eq!(listed[1].id, "crimson-pet");

        let resolved = resolve_in(dir.path(), "crimson-pet");
        assert_eq!(resolved.default_look.line, Color::from_rgb_u8(0xFF, 0x44, 0x66));
        assert_eq!(resolved.games["exe4"].ground_top, Color::from_rgb_u8(0x44, 0x11, 0x66));
        // Inherited exe5 ground_top stays PET-HD Colonel olive, while top-level line override applies.
        assert_eq!(resolved.games["exe5"].ground_top, Color::from_rgb_u8(0x3E, 0x40, 0x36));
        assert_eq!(resolved.games["exe5"].line, Color::from_rgb_u8(0xFF, 0x44, 0x66));
    }

    #[test]
    fn imports_and_resolves_zip_saitotheme_and_rejects_traversal() {
        assert!(sanitize_rel_path("../secret.png").is_err());
        assert!(sanitize_rel_path("/etc/passwd").is_err());
        assert_eq!(sanitize_rel_path("assets\\bg.png").unwrap(), "assets/bg.png");

        let src_dir = tempfile::tempdir().unwrap();
        let dest_dir = tempfile::tempdir().unwrap();
        let archive_path = src_dir.path().join("demo.saitotheme");
        {
            let file = std::fs::File::create(&archive_path).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("theme.toml", opts).unwrap();
            zw.write_all(
                br##"
schema = 1
id = "zip-pet"
name = "Zip PET"
extends = "pet-hd"

[colors]
slot_border = "#123456"
"##,
            )
            .unwrap();
            zw.finish().unwrap();
        }
        let id = import_archive_into(&archive_path, dest_dir.path()).unwrap();
        assert_eq!(id, "zip-pet");
        let resolved = resolve_in(dest_dir.path(), "zip-pet");
        assert_eq!(resolved.default_look.slot_border, Color::from_rgb_u8(0x12, 0x34, 0x56));
    }

    #[test]
    fn unknown_theme_falls_back_to_pet_hd() {
        let dir = tempfile::tempdir().unwrap();
        let resolved = resolve_in(dir.path(), "does-not-exist");
        assert_eq!(resolved.id, DEFAULT_THEME);
        assert_eq!(resolved.games["exe1"].ground_top, Color::from_rgb_u8(0x6E, 0x32, 0x08));
        assert_ne!(resolved.games["exe1"].line, resolved.games["exe6"].line);
        assert_eq!(resolved.games["exe2"].ground_top, Color::from_rgb_u8(0x0D, 0x4E, 0x52));
        assert_ne!(resolved.games["exe2"].line, resolved.games["exe6"].line);
        assert_eq!(resolved.games["exe3"].ground_bottom, Color::from_rgb_u8(0x09, 0x09, 0x0B));
        assert_eq!(resolved.games["oss"].ground_top, Color::from_rgb_u8(0x0D, 0x26, 0x59));
        assert_ne!(resolved.games["oss"].line, resolved.games["exe6"].line);
        assert_ne!(resolved.games["oss"].ground_top, resolved.games["exe2"].ground_top);
    }

    #[test]
    fn pet_hd_uses_theme_aligned_action_palette_with_dark_ink() {
        let orange = Color::from_rgb_u8(0xFF, 0x94, 0x00);
        let luma = |c: Color| (2126 * c.red() as u32 + 7152 * c.green() as u32 + 722 * c.blue() as u32) / 10000;
        for game in [None, Some("exe1"), Some("exe2"), Some("exe3"), Some("exe4"), Some("exe5"), Some("exe6"), Some("oss")] {
            let look = pet_hd_look(game);
            assert_ne!(look.action, orange, "game {game:?} should not use legacy harsh orange");
            assert!(luma(look.action_ink) < 40, "game {game:?} action_ink should be dark for legibility on bright theme fills");
            assert!(luma(look.active_top) > 170, "game {game:?} active_top should remain bright enough for dark ink contrast");
            assert!(luma(look.active_bot) > 125, "game {game:?} active_bot should remain bright enough for dark ink contrast");
        }
    }

    #[test]
    fn ui_color_presets_produce_legible_looks() {
        let base = pet_hd_look(Some("exe6"));
        assert_eq!(apply_ui_color(&base, ""), base);
        let luma = |c: Color| (2126 * c.red() as u32 + 7152 * c.green() as u32 + 722 * c.blue() as u32) / 10000;
        for preset in UI_COLOR_PRESETS.iter().filter(|p| !p.id.is_empty()) {
            let look = apply_ui_color(&base, preset.id);
            assert!(luma(look.text) > 210, "preset {} text too dark", preset.id);
            assert!(luma(look.ground_bottom) < 60, "preset {} ground_bottom too bright", preset.id);
            assert!(luma(look.action_ink) < 45, "preset {} action_ink too bright", preset.id);
            assert!(luma(look.active_top) > 160, "preset {} active_top too dark", preset.id);
        }
    }

    #[test]
    fn ui_color_supports_hex_light_mode_and_brightness_shift() {
        let base = pet_hd_look(Some("exe6"));
        let luma = |c: Color| (2126 * c.red() as u32 + 7152 * c.green() as u32 + 722 * c.blue() as u32) / 10000;
        let hex_dark = apply_ui_color_styled(&base, "#FF6633", false, 0);
        assert!(luma(hex_dark.text) > 210);
        assert!(luma(hex_dark.ground_bottom) < 60);

        let light = apply_ui_color_styled(&base, "#3388FF", true, 0);
        assert!(luma(light.ground_top) > 195, "light mode ground_top should be bright");
        assert!(luma(light.text) < 40, "light mode text should be dark ink");
        assert!(luma(light.action_ink) > 220, "light mode action_ink should be bright");

        let darker = apply_ui_color_styled(&base, "#3388FF", false, -20);
        let brighter = apply_ui_color_styled(&base, "#3388FF", false, 20);
        assert!(luma(brighter.ground_top) > luma(darker.ground_top));
    }

    #[test]
    fn custom_hex_preserves_lightness_differences_and_legible_action_ink() {
        let base = pet_hd_look(Some("exe6"));
        let luma = |c: Color| (2126 * c.red() as u32 + 7152 * c.green() as u32 + 722 * c.blue() as u32) / 10000;
        let bright_red = apply_ui_color_styled(&base, "#FF5C7A", false, 0);
        let dark_red = apply_ui_color_styled(&base, "#700015", false, 0);
        let deeper_red = apply_ui_color_styled(&base, "#4F000E", false, 0);

        assert!(luma(bright_red.action) > luma(dark_red.action) + 30);
        assert!(luma(dark_red.action) > luma(deeper_red.action) + 5);
        assert!(luma(bright_red.line) > luma(dark_red.line) + 30);
        assert!(luma(dark_red.line) > luma(deeper_red.line) + 5);
        // Deep red buttons switch to bright ink so labels remain legible.
        assert!(luma(dark_red.action_ink) > 210);
        assert!(luma(deeper_red.action_ink) > 210);
    }
}

/// Built-in UI color preset selectable in Settings (`""` = follow active game, S-279).
#[derive(Clone, Copy, Debug)]
pub struct UiColorPreset {
    pub id: &'static str,
    pub swatch: u32,
    pub hue_deg: f32,
    pub sat: f32,
}

/// Ordered list of built-in UI color choices.
pub const UI_COLOR_PRESETS: &[UiColorPreset] = &[
    UiColorPreset { id: "", swatch: 0x5AF4FF, hue_deg: 190.0, sat: 0.90 },
    UiColorPreset { id: "cyan", swatch: 0x5AF4FF, hue_deg: 190.0, sat: 0.90 },
    UiColorPreset { id: "cobalt", swatch: 0x6EA8FF, hue_deg: 216.0, sat: 0.88 },
    UiColorPreset { id: "emerald", swatch: 0x45E0A0, hue_deg: 155.0, sat: 0.84 },
    UiColorPreset { id: "lime", swatch: 0x9AE84A, hue_deg: 92.0, sat: 0.82 },
    UiColorPreset { id: "amber", swatch: 0xFFBE42, hue_deg: 40.0, sat: 0.92 },
    UiColorPreset { id: "crimson", swatch: 0xFF5C7A, hue_deg: 348.0, sat: 0.90 },
    UiColorPreset { id: "rose", swatch: 0xFF7EC8, hue_deg: 325.0, sat: 0.84 },
    UiColorPreset { id: "violet", swatch: 0xB980FF, hue_deg: 268.0, sat: 0.86 },
    UiColorPreset { id: "silver", swatch: 0xD0DCE8, hue_deg: 210.0, sat: 0.12 },
];

/// Parse a `#RRGGBB` hex string into `(r, g, b)`.
pub fn parse_hex_rgb(spec: &str) -> Option<(u8, u8, u8)> {
    let trimmed = spec.trim();
    let hex = trimmed.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(hex, 16).ok()?;
    Some((((v >> 16) & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, (v & 0xFF) as u8))
}

/// Format `(r, g, b)` as uppercase `#RRGGBB`.
pub fn format_hex_rgb(r: u8, g: u8, b: u8) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Convert RGB (`0..=255`) to HSV (`h: 0..360`, `s: 0..=100`, `v: 0..=100`).
pub fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (u16, u8, u8) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let d = max - min;
    let h = if d <= 1e-6 {
        0.0
    } else if (max - rf).abs() <= 1e-6 {
        60.0 * (((gf - bf) / d).rem_euclid(6.0))
    } else if (max - gf).abs() <= 1e-6 {
        60.0 * (((bf - rf) / d) + 2.0)
    } else {
        60.0 * (((rf - gf) / d) + 4.0)
    };
    let s = if max <= 1e-6 { 0.0 } else { (d / max) * 100.0 };
    let v = max * 100.0;
    ((h.round() as i32).rem_euclid(360) as u16, s.round().clamp(0.0, 100.0) as u8, v.round().clamp(0.0, 100.0) as u8)
}

/// Convert HSV (`h: 0..360`, `s: 0..=100`, `v: 0..=100`) to RGB (`0..=255`).
pub fn hsv_to_rgb(h: u16, s: u8, v: u8) -> (u8, u8, u8) {
    let hf = (h % 360) as f32 / 60.0;
    let sf = (s.min(100) as f32) / 100.0;
    let vf = (v.min(100) as f32) / 100.0;
    let c = vf * sf;
    let x = c * (1.0 - ((hf % 2.0) - 1.0).abs());
    let (r1, g1, b1) = if hf < 1.0 {
        (c, x, 0.0)
    } else if hf < 2.0 {
        (x, c, 0.0)
    } else if hf < 3.0 {
        (0.0, c, x)
    } else if hf < 4.0 {
        (0.0, x, c)
    } else if hf < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let m = vf - c;
    let to_u8 = |val: f32| ((val + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    (to_u8(r1), to_u8(g1), to_u8(b1))
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let d = max - min;
    let l = (max + min) * 0.5;
    let s = if d <= 1e-6 { 0.0 } else { d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-6) };
    let h = if d <= 1e-6 {
        0.0
    } else if (max - rf).abs() <= 1e-6 {
        60.0 * (((gf - bf) / d).rem_euclid(6.0))
    } else if (max - gf).abs() <= 1e-6 {
        60.0 * (((bf - rf) / d) + 2.0)
    } else {
        60.0 * (((rf - gf) / d) + 4.0)
    };
    (h.rem_euclid(360.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

fn color_luma(c: Color) -> f32 {
    (0.2126 * c.red() as f32 + 0.7152 * c.green() as f32 + 0.0722 * c.blue() as f32) / 255.0
}

/// Return the preview swatch color for `ui_color` (or `fallback` when following the active game).
pub fn ui_color_swatch(ui_color: &str, fallback: Color) -> Color {
    if ui_color.is_empty() {
        return fallback;
    }
    if let Some(p) = UI_COLOR_PRESETS.iter().find(|p| p.id == ui_color) {
        return ThemeRgb::from_u32(p.swatch).color();
    }
    if let Some((r, g, b)) = parse_hex_rgb(ui_color) {
        return Color::from_rgb_u8(r, g, b);
    }
    if let Some((h, s)) = parse_hue_spec(ui_color) {
        return hsl_color(h, s.max(0.2), 0.65);
    }
    fallback
}

/// Derive a full [`Look`] palette from `base` when `ui_color` is non-empty (`""` = keep `base`).
#[cfg(test)]
pub fn apply_ui_color(base: &Look, ui_color: &str) -> Look {
    apply_ui_color_styled(base, ui_color, false, 0)
}

/// Derive a full [`Look`] palette from `base` with optional `ui_color` override, Dark/Light surface
/// preset (`light`), and brightness fine-tune `shift` (`-20..=20`, `S-302`).
pub fn apply_ui_color_styled(base: &Look, ui_color: &str, light: bool, shift: i8) -> Look {
    let shift = shift.clamp(-20, 20);
    if ui_color.is_empty() && !light && shift == 0 {
        return base.clone();
    }
    let (h, s, custom_l) = if ui_color.is_empty() {
        let (h, s, _) = rgb_to_hsl(base.cursor.red(), base.cursor.green(), base.cursor.blue());
        (h, s, None)
    } else if let Some(p) = UI_COLOR_PRESETS.iter().find(|p| p.id == ui_color) {
        (p.hue_deg, p.sat, None)
    } else if let Some((r, g, b)) = parse_hex_rgb(ui_color) {
        let (h, s, l) = rgb_to_hsl(r, g, b);
        (h, s, Some(l))
    } else if let Some((h, s)) = parse_hue_spec(ui_color) {
        (h, s, None)
    } else if !light && shift == 0 {
        return base.clone();
    } else {
        let (h, s, _) = rgb_to_hsl(base.cursor.red(), base.cursor.green(), base.cursor.blue());
        (h, s, None)
    };
    if light {
        derive_light_look_from_hsl(base, h, s, custom_l, shift)
    } else {
        derive_dark_look_from_hsl(base, h, s, custom_l, shift)
    }
}

fn parse_hue_spec(spec: &str) -> Option<(f32, f32)> {
    let rest = spec.strip_prefix("hue:")?;
    let deg: f32 = rest.trim().parse().ok()?;
    Some((deg.rem_euclid(360.0), 0.86))
}

fn derive_dark_look_from_hsl(base: &Look, hue: f32, sat: f32, custom_l: Option<f32>, shift: i8) -> Look {
    let s = sat.clamp(0.0, 1.0);
    let min_bg_s = if custom_l.is_some() { 0.0 } else { 0.08 };
    let min_accent_s = if custom_l.is_some() { 0.0 } else { 0.14 };
    let bg_s = (s * 0.72).clamp(min_bg_s, 0.72);
    let panel_s = (s * 0.65).clamp(min_bg_s, 0.66);
    let accent_s = (s * 0.95).clamp(min_accent_s, 0.96);
    let text_s = (s * 0.35).clamp(if custom_l.is_some() { 0.0 } else { 0.05 }, 0.35);
    // Preserve custom hex lightness across accents and subtly reflect it in surface depth (`S-310`).
    let (acc_l, surf_l_bias) = match custom_l {
        Some(l) => ((0.14 + l * 0.76).clamp(0.18, 0.88), (l - 0.58) * 0.08),
        None => (0.62, 0.0),
    };
    // Fine-tune dark surface lightness within safe legible bounds (-0.06..=+0.08).
    let dl = (shift as f32) * 0.0035 + surf_l_bias;
    let clamp_dark = |l: f32| (l + dl).clamp(0.04, 0.34);

    let action = hsl_color(hue, accent_s, acc_l);
    let active_top = hsl_color(hue, accent_s, (acc_l + 0.16).clamp(0.26, 0.92));
    let active_bot = hsl_color(hue, accent_s, (acc_l - 0.06).clamp(0.14, 0.82));
    let action_ink = if custom_l.is_some() && color_luma(action) < 0.45 {
        hsl_color(hue, text_s, 0.96)
    } else {
        hsl_color(hue, bg_s, 0.08)
    };

    Look {
        ground_top: hsl_color(hue, bg_s, clamp_dark(0.24)),
        ground_bottom: hsl_color(hue, bg_s, clamp_dark(0.10)),
        ground_glow: action.with_alpha(0.18),
        panel: hsl_color(hue, panel_s, clamp_dark(0.14)),
        raised: hsl_color(hue, panel_s, clamp_dark(0.19)),
        line: hsl_color(hue, accent_s, (acc_l + 0.04).clamp(0.22, 0.88)),
        inset: hsl_color(hue, panel_s, clamp_dark(0.09)),
        text: hsl_color(hue, text_s, 0.96),
        muted: hsl_color(hue, (s * 0.45).clamp(min_bg_s, 0.45), 0.74),
        dim: hsl_color(hue, (s * 0.38).clamp(min_bg_s, 0.38), 0.50),
        cursor: hsl_color(hue, accent_s, (acc_l + 0.06).clamp(0.26, 0.90)),
        action,
        action_ink,
        pattern: base.pattern,
        pattern_color: hsl_color(hue, accent_s, (acc_l + 0.04).clamp(0.22, 0.88)),
        pattern_strength: base.pattern_strength,
        frame_stroke: hsl_color(hue, bg_s, clamp_dark(0.34)),
        btn_shadow: hsl_color(hue, panel_s, clamp_dark(0.07)),
        active_top,
        active_bot,
        active_border: hsl_color(hue, (accent_s * 0.75).clamp(if custom_l.is_some() { 0.0 } else { 0.10 }, 0.75), (acc_l + 0.28).clamp(0.40, 0.95)),
        active_shadow: hsl_color(hue, bg_s, clamp_dark(0.26)),
        slot_bg: hsl_color(hue, panel_s, clamp_dark(0.24)),
        slot_border: hsl_color(hue, accent_s, (acc_l + 0.10).clamp(0.28, 0.90)),
        bar_start: hsl_color(hue, accent_s, (acc_l - 0.10).clamp(0.14, 0.78)),
        bar_end: hsl_color(hue, accent_s, (acc_l + 0.10).clamp(0.26, 0.90)),
    }
}

fn derive_light_look_from_hsl(base: &Look, hue: f32, sat: f32, custom_l: Option<f32>, shift: i8) -> Look {
    let s = sat.clamp(0.0, 1.0);
    let min_bg_s = if custom_l.is_some() { 0.0 } else { 0.06 };
    let min_panel_s = if custom_l.is_some() { 0.0 } else { 0.05 };
    let min_accent_s = if custom_l.is_some() { 0.0 } else { 0.22 };
    let bg_s = (s * 0.36).clamp(min_bg_s, 0.38);
    let panel_s = (s * 0.28).clamp(min_panel_s, 0.30);
    let accent_s = (s * 0.88).clamp(min_accent_s, 0.90);
    let (acc_l, surf_l_bias) = match custom_l {
        Some(l) => ((0.14 + l * 0.56).clamp(0.16, 0.70), (l - 0.50) * 0.05),
        None => (0.40, 0.0),
    };
    // Fine-tune light surface lightness within crisp high-contrast bounds.
    let dl = (shift as f32) * 0.0032 + surf_l_bias;
    let clamp_light = |l: f32| (l + dl).clamp(0.74, 0.98);

    let action = hsl_color(hue, accent_s, acc_l);
    let action_ink = if custom_l.is_some() && color_luma(action) > 0.52 {
        hsl_color(hue, (s * 0.25).clamp(0.0, 0.25), 0.10)
    } else {
        hsl_color(hue, 0.10, 0.98)
    };

    Look {
        ground_top: hsl_color(hue, bg_s, clamp_light(0.93)),
        ground_bottom: hsl_color(hue, bg_s, clamp_light(0.84)),
        ground_glow: hsl_color(hue, accent_s, (acc_l + 0.10).clamp(0.24, 0.76)).with_alpha(0.14),
        panel: hsl_color(hue, panel_s, clamp_light(0.95)),
        raised: hsl_color(hue, panel_s, clamp_light(0.88)),
        line: hsl_color(hue, accent_s, (acc_l + 0.02).clamp(0.18, 0.68)),
        inset: hsl_color(hue, panel_s, clamp_light(0.98)),
        text: hsl_color(hue, (s * 0.25).clamp(min_panel_s, 0.25), 0.10),
        muted: hsl_color(hue, (s * 0.30).clamp(min_bg_s, 0.30), 0.34),
        dim: hsl_color(hue, (s * 0.22).clamp(min_bg_s, 0.22), 0.50),
        cursor: hsl_color(hue, accent_s, (acc_l - 0.04).clamp(0.16, 0.64)),
        action,
        action_ink,
        pattern: base.pattern,
        pattern_color: action,
        pattern_strength: (base.pattern_strength * 0.85).clamp(0.05, 0.14),
        frame_stroke: hsl_color(hue, accent_s, (acc_l + 0.12).clamp(0.26, 0.74)),
        btn_shadow: hsl_color(hue, bg_s, clamp_light(0.76)),
        active_top: hsl_color(hue, accent_s, (acc_l + 0.06).clamp(0.22, 0.74)),
        active_bot: hsl_color(hue, accent_s, (acc_l - 0.04).clamp(0.14, 0.64)),
        active_border: hsl_color(hue, accent_s, (acc_l - 0.12).clamp(0.12, 0.56)),
        active_shadow: hsl_color(hue, bg_s, clamp_light(0.72)),
        slot_bg: hsl_color(hue, panel_s, clamp_light(0.86)),
        slot_border: hsl_color(hue, accent_s, (acc_l + 0.04).clamp(0.20, 0.70)),
        bar_start: hsl_color(hue, accent_s, (acc_l + 0.04).clamp(0.20, 0.70)),
        bar_end: hsl_color(hue, accent_s, (acc_l - 0.06).clamp(0.14, 0.62)),
    }
}

fn hsl_color(h_deg: f32, s: f32, l: f32) -> Color {
    let h = h_deg.rem_euclid(360.0) / 60.0;
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r1, g1, b1) = if h < 1.0 {
        (c, x, 0.0)
    } else if h < 2.0 {
        (x, c, 0.0)
    } else if h < 3.0 {
        (0.0, c, x)
    } else if h < 4.0 {
        (0.0, x, c)
    } else if h < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let m = l - c / 2.0;
    let to_u8 = |v: f32| ((v + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::from_rgb_u8(to_u8(r1), to_u8(g1), to_u8(b1))
}
