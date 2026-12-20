# GP Program Deck editor

This desktop example opens a standalone Slint window. It reads the Japanese A89J cartridge supplied by the user. It does not register GP in the playable game list, load a Saito profile, or write SRAM.

From the workspace root, set `SAITO_EXEGP_ROM` to the path of an 8 MiB Japanese dump. Choose a filename ending in `.gp.toml`. If it already exists, the editor opens it.

```sh
export SAITO_EXEGP_ROM=/path/to/exegp.gba
cargo run --locked -p exegp-compat --example deck -- practice.gp.toml
```

To start from a 32 KiB SRAM copy, give a **new** draft filename, the save path, and the file number (1 or 2, default 1). The editor imports only the equipped deck. It checks the block header and byte sum and tries the mirror if the first block fails those checks.

```sh
cargo run --locked -p exegp-compat --example deck -- imported.gp.toml /path/to/copy.sav 1
```

Select a socket and click a library entry. Selecting NAVI switches the library to operators. Click a sort key again to reverse it. An empty program socket is legal. Filling a socket selects the next empty position in the same group. Clearing chips preserves the Navi and upgrade levels. Use 保存构筑 to save, then reopen the draft with the first command.

Use the element buttons to narrow the list. 仅看可装 keeps entries that fit the selected socket and the current capacity. Hover over a candidate to compare its HP, AP, SP and MB with the equipped entry and see the projected budget. The comparison uses the raw cartridge values.

To rearrange chips, select an occupied socket, click 移动 / 互换 and choose a destination. Hover over a target to preview the resulting capacity. An occupied target exchanges the two chips. An empty target receives the chip. Click the source again to cancel. Each move or exchange is a single edit for 撤销 (undo) and 重做 (redo).

## Scope

- The board and library display Simplified Chinese names. Hover over a candidate to preview its Japanese name, hit rating and effect. Navi previews also show evasion and the special attack. Search accepts space-separated combinations of Chinese names, Japanese names, Chinese attack names, effect descriptions and numeric IDs. The draft stores only the twelve numeric IDs, the capacity bonus, and the per-slot budget. This experimental format is separate from playable `.saitotactic` files.
- New drafts use the research sample's +160 MB and 80 MB per R/L slot. Imported drafts keep their own values. The picker checks chip class, total wired capacity and separate R/L ceilings. It does not enforce inventory counts or PvP rules.
- [A89J notes](https://github.com/masuexe/rockmanexe-reverse/tree/a0f6da9/docs/exegp) document the chip tables and the reproducible 270/330 MB sample. The [Trill BCC editor](https://github.com/HCTOrganization/trill/tree/caa9b37f0be69906196f66f7e234eb6798030ee5/trill-gamesupport-bcc-ui) and its [data model](https://github.com/HCTOrganization/trill/tree/caa9b37f0be69906196f66f7e234eb6798030ee5/trill-gamesupport-bcc-dataview) informed the slot layout, ID ranges, save format and field interpretations. The wiring and SP column are displayed for reference. No battle order or targeting is simulated.

## Chinese text

The GP Simplified Chinese translation project provided these editor strings with the author's permission. The table in `locales/zh-Hans.toml` contains the 190 selectable chips and 49 Navis. It uses the supplied Chinese names and compact descriptions, expands version marks for display and preserves two short attack labels as search aliases. Ratings are descriptive text only. The Japanese names and numeric parameters still come from A89J.

To refresh the table, run this from the workspace root with the translation project's source archive. Remove `--check` to write the file. The importer reads JSON data only. No patcher, ROM, font, story script or source archive is required in the repository.

```sh
python3 crates/exegp-compat/tools/import_zh_hans.py /path/to/source.zip --check
```

## Checks

```sh
cargo test --locked -p exegp-compat --all-targets
# Optional local check with the disposable round-2 research fixture
SAITO_EXEGP_TEST_SAVE=/path/to/fixture.sav cargo test --locked -p exegp-compat --all-targets -- --ignored
```
