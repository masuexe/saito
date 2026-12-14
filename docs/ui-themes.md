# saito UI Themes & `.saitotheme` Plugin Specification

**Status: v1 design (2026-11-28).**

This document specifies saito's built-in **HD Vector PET (`pet-hd`)** theme and the **`.saitotheme` UI theme plugin format** (schema v1).

---

## 1. Design Principles

1. **Presentation-only isolation.** Themes and plugins alter colors, surface geometry parameters, backdrop patterns/images, and optional fonts. Nothing in a theme touches `saito-battle`, rollback simulation, netplay protocol, or replay digests.
2. **Zero external ROM dependency.** The built-in `pet-hd` theme is 100% vector-drawn in Slint so desktop, mobile, web, and first-launch screens render identically without requiring any Legacy Collection archive.
3. **Layout stability.** Themes do not change fixed control dimensions, row heights, touch target bounds (`Reach` 44px minimum), or focus geometry. Keyboard/gamepad navigation and CJK text-clipping audits remain intact across all themes.
4. **Slint build-cost discipline.** Multi-style rendering uses shared static layers driven by theme colors and numeric parameters rather than duplicating component subtrees behind `if` conditionals.

---

## 2. Built-in Theme

| Theme ID | Display Name (zh-Hans / ja / ko) | Description |
| :--- | :--- | :--- |
| `pet-hd` (default) | 高清 PET / HD PET / HD PET | HD vector PET aesthetic inspired by Battle Network Legacy Collection: dual-tone geometric frames, chamfered 3-state buttons with hard drop-offset shadows, slanted progress/slider bars, and per-game EXE2/3/4/5/6 palettes. |

### Play highlights

The UI color picker edits the primary palette and the Play screen's secondary color independently. Both use the same global or per-game scope. The secondary defaults to gold (`#FFDA79`). Its settings keys are `ui_secondary_color` and `ui_secondary_colors_by_game`. The selected row and Host button use the chosen fill, with text contrast adjusted for light and dark surfaces. The video tint follows the primary palette.

The existing `pet_grid` theme key draws a mirrored circuit board above the optional video or theme image. Turning the video off leaves the traces in place. Reduced motion freezes the pulses.

### `pet-hd` Per-Game Palettes

| Role | EXE2 (Hub Style Viridian) | EXE3 (Silver Obsidian) | EXE4 (Violet PET) | EXE5 (Colonel Olive PET) | EXE6 (Cyber-Blue PET) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `ground_top` / `ground_bottom` | `#0D4E52` / `#062025` | `#222328` / `#09090B` | `#321D78` / `#120933` | `#3E4036` / `#21231D` | `#0B3C91` / `#061B47` |
| `line` / `cursor` | `#3AE4C2` | `#D4D8E2` / `#E2E6F0` | `#C49BFF` | `#92D628` | `#5AF4FF` |
| `frame_stroke` (outer outline) | `#0D736F` | `#464954` | `#4B249E` | `#4A6E14` | `#0A44B8` |
| `panel` / `inset` | `#0B2D31` / `#051A1D` | `#141519` / `#0B0C0F` | `#1C1144` / `#10092C` | `#34362D` / `#20221C` | `#09244A` / `#051630` |
| `raised` (button normal fill) | `#113B40` | `#1D1F25` | `#221459` | `#4C5E34` | `#092E59` |
| `btn_shadow` (hard drop shadow) | `#041417` | `#050507` | `#0E072B` | `#181C12` | `#051B38` |
| `slot_bg` / `slot_border` (checkboxes & chip slots) | `#135256` / `#61EDCE` | `#272932` / `#C8CDD8` | `#3B2280` / `#D2B4FF` | `#536639` / `#AEE848` | `#15458A` / `#7AE9FF` |
| `bar_start` / `bar_end` (progress & slider fill) | `#0FA296` / `#47EECD` | `#7A7F8E` / `#E2E6F0` | `#8F5CFF` / `#D4B8FF` | `#78BF24` / `#B8F255` | `#1A9BFF` / `#5AF4FF` |
| `active_top` / `active_bot` (selected highlight) | `#74F5DA` / `#24C2A3` | `#E4E8F2` / `#BCC2D0` | `#CEAEFF` / `#9B6BFF` | `#ADE84A` / `#7CC422` | `#74F4FF` / `#2CC8E8` |
| `active_border` / `active_shadow` | `#D5FFF6` / `#0D6258` | `#F5F7FC` / `#5A5F6E` | `#EADBFF` / `#4B249E` | `#DCF8A4` / `#3B5B10` | `#D0FCFF` / `#0A448A` |
| `text` / `muted` / `dim` | `#EEFFFC` / `#9AD3CE` / `#558885` | `#F5F6F8` / `#B4B8C4` / `#6F7380` | `#F2F9FF` / `#C4B5EA` / `#7B69AB` | `#F6F7F0` / `#CCCDBB` / `#858775` | `#F2F9FF` / `#9BC4EE` / `#5C83B0` |
| `pattern.kind` | `pet_grid` | `pet_grid` | `pet_grid` | `pet_grid` | `pet_grid` |

---

## 3. `.saitotheme` Plugin Format (Schema v1)

### Storage & Discovery
- Themes are discovered from `<app_data>/themes/` (overridable via `$SAITO_THEMES`):
  - **Folder**: `<themes>/<folder>/theme.toml`
  - **Archive**: `<themes>/<name>.saitotheme` (standard ZIP containing `theme.toml` at root or inside a single top-level directory)
- Importing a `.saitotheme` file from Settings validates `theme.toml`, copies the archive into `<app_data>/themes/`, registers it, and applies it immediately.
- Any invalid or unreadable theme logs its reason to `saito.log` and falls back cleanly without breaking startup.

### Regional Availability Gate (Mainland China Only)
- Custom themes and theme switching are restricted to mainland China (`CN`) IPs verified against the fixed official endpoint `https://matchmaking.exessrhub.top/geo` (decoupled from user-configured signaling servers), with automatic fallback to `https://www.cloudflare.com/cdn-cgi/trace` and `https://myip.ipip.net/json` if the primary endpoint is unavailable.
- **Fail-closed default**: First launches without a verified cache lock to `pet-hd` and hide both theme rows in Settings until `CN` is confirmed.
- **30-day offline grace**: Confirmed `CN` verdicts are persisted in an integrity-checked cache (`<app_data>/region.cache`) so mainland users keep their themes offline for up to 30 days.
- **Soft override**: Detecting a non-`CN` IP immediately forces `pet-hd` at runtime and hides the theme UI without overwriting `settings.ui_theme` on disk, so mainland users recover their saved theme after turning off a VPN or returning to China.

### `theme.toml` Schema

All fields under `[colors]`, `[backdrop]`, `[fonts]`, and `[games.<id>]` are **optional** and inherit from `pet-hd`. Colors accept either `0xRRGGBB` integers or `"#RRGGBB"` hex strings.

```toml
schema = 1
id = "my-custom-pet"
name = "My Custom PET"
author = "Author Name"
version = "1.0.0"

[colors]
ground_top = "#0B3C91"
ground_bottom = "#061B47"
glow = "#5AF4FF"
glow_strength = 0.18
panel = "#09244A"
raised = "#092E59"
line = "#5AF4FF"
inset = "#051630"
text = "#F2F9FF"
muted = "#9BC4EE"
dim = "#5C83B0"
cursor = "#5AF4FF"
action = "#FF9400"
action_ink = "#FFFFFF"
# PET structural colors (optional; derived automatically if omitted)
frame_stroke = "#0A44B8"
btn_shadow = "#051B38"
active_top = "#FFA408"
active_bot = "#FF7800"
active_border = "#FFF4D6"
active_shadow = "#D98200"
slot_bg = "#15458A"
slot_border = "#7AE9FF"
bar_start = "#1A9BFF"
bar_end = "#5AF4FF"

[backdrop]
# Mirrored circuit traces and moving lights, layered over the optional backdrop.
kind = "pet_grid" # "pet_grid" | "hexagons" | "isometric_grid" | "starfield"
color = "#60FAFF"
strength = 0.11
# Optional custom background image relative to theme root (PNG/JPEG/SVG)
# image = "assets/bg.png"
# image_opacity = 0.35

[fonts]
# Optional custom fonts relative to theme root (TTF/OTF/WOFF2)
# display = "fonts/MyDisplay.ttf"
# body = "fonts/MyBody.ttf"
# mono = "fonts/MyMono.ttf"

# Optional per-game overrides (inherits from top-level [colors] & [backdrop])
[games.exe4.colors]
ground_top = "#321D78"
ground_bottom = "#120933"
line = "#C49BFF"
cursor = "#C49BFF"
frame_stroke = "#4B249E"

[games.exe5.colors]
ground_top = "#3E4036"
ground_bottom = "#21231D"
line = "#92D628"
cursor = "#92D628"
frame_stroke = "#4A6E14"
```
