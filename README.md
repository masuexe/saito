<p align="center"><img src="docs/logo/saito-icon.svg" width="112" alt="彩斗 saito"></p>

<h1 align="center">彩斗 saito</h1>

<p align="center">Rollback netplay for Mega Man Battle Network (EXE) · <b>EXESSR Hub</b> community fork (<code>top.exessrhub.saito</code>).</p>

<p align="center">
  <a href="https://github.com/masuexe/saito/releases"><b>Releases</b></a> ·
  <a href="https://github.com/masuexe/saito">Repository</a>
</p>

**彩斗 saito** is a community-maintained rollback netplay client for the Mega Man Battle Network (Rockman EXE) series by **EXESSR Hub**, forked from the upstream project (`v0.26.1`) under MPL-2.0 with:

- **Strict isolation from upstream services & formats:** upstream endpoints are removed, builds/rulesets/replays use dedicated `.saitotactic` / `.saitoruleset` / `.saitoreplay` formats (`STRP`), and netplay/nearby protocols are isolated so legacy `saito` formats and peers are rejected even if renamed.
- **Bundled offline CJK game content.** The client ships with local `content/` tables for [EXE1](#exe1) through EXE6, [EXE4.5](#exe45) and [EXEOSS](#exeoss).
- **CJK-only localization:** 简体中文 (`zh-Hans`), 日本語 (`ja`), and 한국어 (`ko`, with Japanese battle-text fallback).
- **Online & Direct Connect:** make a room with a friend (with your own signaling server URL or direct IP:port), choose your input delay, reconnect dropped matches seamlessly.
- **Builds & Practice:** pick a navi, customize your folder, NaviCust, Style/Souls/Crosses, Beast Out, patch cards, or fight an AI/second-pad practice dummy.
- **Replays:** every online match is recorded to `.saitoreplay`, playable frame-by-frame or exportable to MP4.

## Roadmap

### Mainline 1v1 Battles
- **Playable** — `EXE1` (GBA) · `EXE2` *(in testing)* · `EXE3` *(ongoing ROM accuracy polish)* · `EXE4` · `EXE4.5` · `EXE5` · `EXE6` · `EXEOSS` (DS)
- **Playable in native Canary builds** — [`EXEGP`](docs/exegp-editor-integration.md)
- **[DoJa development plan](docs/pon-lon.md)** — shared groundwork for both games, then `EXEPoN` *(Phantom of Network)* → `EXELoN` *(Legend of Network)*

### Multiplayer Arena / Party Modes

Both planned minigames will run independently of story saves and player builds. Players will be able to join without importing a save or preparing a chip folder.

1. **EXEOSS — Rockman Star Colosseum (夺星小游戏, 2–6 players):** planned after EXEOSS 1v1, reusing EXEOSS NDS ROM extraction to build the shared 2D top-down multiplayer arena & item-sync framework.
2. **SSR2 — Sky-Hi Colosseum (高空竞技场, 2–8 players):** planned after `EXEOSS Star Colosseum`, reusing the multiplayer arena framework and adding the 1-turn SSR2 3×5 Wave Battle sub-engine.

## Playing

1. Use [Mega Man Battle Network Legacy Collection Vol. 1](https://store.steampowered.com/app/1798010/) (EXE1/EXE2/EXE3) or [Vol. 2](https://store.steampowered.com/app/1798020/) (EXE4/EXE5/EXE6) on Steam. For EXE4.5 or EXEOSS, use your own Japanese cartridge dump (GBA or DS, respectively).
   **saito** extracts graphics and sound directly from your legal copy at launch. No game ROMs or copyrighted assets are included.
2. Download a build from [masuexe/saito Releases](https://github.com/masuexe/saito/releases), or build from source below.
3. On the startup screen or under **Settings → Game assets**, select your `exe` folder, EXE4.5 `.gba` file or EXEOSS `.nds` file. You can keep multiple sources configured.

EXE4.5 adds 39 tracks and 7 backgrounds. You can also select an original Japanese Battle Chip GP (`A89J`) or US Battle Chip Challenge (`A89E`) image for 16 tracks and 3 backgrounds. Its title track is preview-only. Native Canary builds also offer [GP deck editing, practice, local and online battles, replays and live spectating](docs/exegp-editor-integration.md).

For [EXEPoN and EXELoN music and battles](docs/pon-lon.md), select each game’s `.sp` ScratchPad in **Settings → Game assets**. Each adds ten looping tracks to the Music Library. Native Canary builds also support folder editing, practice, invite-only battles, replays and live spectating for both games. The first LoN battle rules cover a subset of the Japanese version’s chips and all six Trance forms. Desktop builds remember the path. Temporary file pickers require reselecting the file after restart.

In **Practice**, choose a background and let the music follow it, or pick one of the three battle themes from each game. To use another looping track in Practice, star it in the **Music Library**. Each imported game has its own tab there.

### EXE1

Both players should install the same release (v0.21.0 or later) and select the `exe` folder from Legacy Collection Vol. 1. The client uses both the US and Japanese versions. Create an EXE1 build to start with a ready-to-play 30-chip folder, then host a room and share the room code.

The GBA game covers 12 link arenas, four armor choices, 176 folder chips and 36 Program Advances with 82 recipes. Simplified Chinese chip names match Legacy Collection Vol. 1.

You can also import a US or Japanese EXE1 GBA `.sav` or select an external save folder. The client reads the equipped armor and 30 folder slots, preserving their order. Unrecognized chips or invalid codes leave editable gaps. Battles use 1,000 HP and level 5 for all three Buster stats. Editing an external build creates a local `.saitotactic` copy and leaves the save untouched. Choose **Export as .sav** to create a Japanese GBA save with your folder and armor using [Trill’s completed save](crates/exe1-compat/templates/README.md).

### EXE4.5

Starting with v0.25.0, select **EXE4.5 (.gba)** on the startup screen or in **Settings → Game assets** to play *Rockman EXE 4.5 Real Operation* with the Japanese GBA image (`BR4J`) alone. If you already selected it for music and backgrounds, you can use the same file.

Choose one of 21 NetNavis and build a folder, or import an original BR4J `.sav`. Try **Practice** to learn how to give orders in the Tactics window and send chips during battle. For online play, both players should use the same release.

### EXEOSS

Select **EXEOSS (.nds)** in Settings and open your Japanese *Rockman EXE Operate Shooting Star* image (`B6XJ`). Both players should choose EXEOSS on the same release (v0.21.0 or later). The DS game has its own builds, rules, rooms and replays. You can play with the DS image alone.

Start with a ready-made folder or import an EXEOSS `.sav` or DeSmuME `.dsv` for its character and 30 slots. Import leaves the source file untouched. Select MegaMan.EXE or Star Force Mega Man in the build editor. The latter charges automatically, guards with Y and locks on with X for compatible chips. Enable **EXEOSS shield shortcut** under Controls to use the B+Back shortcut for Y as Star Force Mega Man. MAX MODE starts on turn 16.

**Export as .sav** creates a fresh 64 KiB Japanese DS battle save with your character and folder. Story progress does not transfer. Choose a new filename to protect existing saves.

In both games, open **Practice → Background** to change the backdrop and **Panel style** to choose from ten original looks. **Follow background** restores the original pairing. Changing the look preserves the current fight, including panel effects. **Arena** changes the layout and restarts the set. [简体中文操作指南](docs/exe1-oss.md)

### Controls

| Button | Keyboard | Controller |
| --- | --- | --- |
| Move | Arrow keys | D-pad |
| A | Z | East button |
| B | X | South button |
| L / R | A / S | Shoulders |
| Start / Select | Enter / Backspace | Start / Back |
| Switch navi (party battle) | C / V | West / North button |
| EXEOSS shield (Y) / lock-on (X) | C / V | West / North button |

Esc opens the menu during a battle. Everything can be rebound in Settings.

## Building from source

You need Rust (stable, edition 2024) and CMake (for SDL). To play, use one of the game sources listed above. The flags below enable the same games as the official builds.

```sh
git clone https://github.com/masuexe/saito.git
cd saito
export SAITO_ENABLE_EXE1=1 SAITO_ENABLE_OSS=1 SAITO_ENABLE_EXE45=1
cargo run --release -p saito --bin saito
```

On Linux, install development packages for ALSA, fontconfig, udev, Wayland and xkbcommon (on Debian/Ubuntu: `cmake pkg-config libasound2-dev libfontconfig1-dev libudev-dev libwayland-dev libxkbcommon-dev`).

### The ROMs

```sh
export SAITO_ROMS=~/path/to/roms
cargo run --release -p saito-content -- check exe6
```

The app also accepts two optional file paths alongside `SAITO_ROMS`. Each file selected in Settings takes priority over its environment variable. **Clear** restores that fallback and leaves the file intact.

```sh
export SAITO_EXE45_ROM=~/path/to/exe45.gba
export SAITO_EXEGP_ROM=~/path/to/exegp.gba
```

### Tests & CLI Tools

```sh
cargo test --workspace                                 # engine & workspace tests
cargo run -p saito-content-check                      # type-check and lint every content pack
cargo run --release -p saito-tools -- --match match.toml --headless 1-120 --out frames/
cargo run --release -p saito-tools -- --replay set.saitoreplay
cargo run --release -p saito-tools -- --replay set.saitoreplay --mp4 set.mp4
```

### Local signaling server

For room codes, name checks, spectating and the replay feed, use Node 22.13+
and start the [standalone service](signaling/standalone/README.md) in one terminal.

```sh
cd signaling/standalone
npm ci && npm run build
HOST=127.0.0.1 REPLAYS_DIR=./data/replays npm start
```

From the repository root in a second terminal, run

```sh
SAITO_SIGNAL=ws://127.0.0.1:8787 cargo run --release -p saito --bin saito
```

The Cloudflare Worker (`cd signaling && npm ci && npm run dev`) also supports
room codes, reconnects and built-in name checks. To use spectating, replay
storage and the standalone moderation policy through the Worker, set
`SIGNAL_EXTRAS_ORIGIN` to the HTTPS origin of a separate standalone service.
Without it, the Worker returns 503 for replay and spectator services.
Keep both versions in sync. Run `npm test` in both directories.

### In a browser

`bash packaging/web/build.sh` builds the WebAssembly bundle and `python3 packaging/web/serve.py` serves it at `http://localhost:8000/`. It requires nightly Rust, `wasm-bindgen-cli`, and the WASI SDK.

## Repository layout

| Path | What it is |
| --- | --- |
| `crates/saito-battle` | The battle engine: simulation core and the content model it runs on |
| `crates/saito-content-api`, `saito-luau` | The API content scripts call, and the sandboxed Luau runtime |
| `crates/saito-content`, `saito-content-check` | Loading content into the engine; type-checking and publishing it |
| `crates/saito-match` | Match files and builds, checked against a game's content |
| `crates/saito-extract`, `saito-assets` | Asset extraction from the ROMs, and the graphics in typed form |
| `crates/saito-render`, `saito-audio`, `m4a`, `sdat` | Drawing a battle into frames; GBA M4A and NDS SDAT audio drivers |
| `crates/saito-frontend` | Plays battles for a host app: live, online or from a replay (no window) |
| `crates/saito-netplay`, `saito-rtc`, `saito-signaling` | Rollback netplay, its WebRTC transport, and the isolated signaling client |
| `crates/saito-replay`, `saito-video` | The `.saitoreplay` (`STRP`) format; replays exported as MP4 |
| `crates/saito`, `saito-ui` | The `saito` app (Slint), and its CJK UI files |
| `crates/saito-files`, `saito-threads`, `saito-dialogs`, `saito-gamepad` | Platform abstraction crates |
| `crates/saito-updater` | App updates from `masuexe/saito` GitHub releases |
| `crates/saito-tools` | `saito-tool`, the command line |
| `crates/saito-training`, `training/` | AI opponent crate and trainer |
| `crates/exe1-compat` .. `exe6-compat` | Original IDs, save import and trace formats |
| `content/` | Bundled game content definitions (`exe1`, `exe2`, `exe3`, `exe4`, `exe5`, `exe6`, `exelib`) |
| `signaling/` | Matchmaking server (Cloudflare Worker) |
| `packaging/` | Installers and release packages (`top.exessrhub.saito`) |
| `docs/` | Logo assets and `.saitotheme` plugin specification ([ui-themes.md](docs/ui-themes.md)) |

## License

saito is licensed under the [Mozilla Public License 2.0](LICENSE), forked cleanly from the upstream MPL-2.0 project (`v0.26.1`). Bundled third-party files keep their own licenses: the fonts are under the SIL Open Font License (each folder's `OFL.txt`, including `Noto Sans KR`), and `crates/saito-luau/wasm/Unwind-wasm.c` is LLVM's, under the Apache License 2.0 with LLVM Exceptions. The app's About screen lists every package and font license.

Mega Man Battle Network is a trademark of CAPCOM CO., LTD. saito is an EXESSR Hub community fan project and is not affiliated with, funded by, or in any way associated with Capcom.
